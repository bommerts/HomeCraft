use crate::*;
unsafe fn value(o: *mut Json, key: *mut i8, def: *mut i8) -> *mut i8 {
    let s: *mut i8 = text(o, key);
    return if (*s as i32) != 0 { s } else { def };
}

unsafe fn setting(s: *mut Json, key: *mut i8, initial: f64, lo: f64, hi: f64) -> f64 {
    let d: f64 = number(s, key, initial);
    return if d >= lo && d <= hi { d } else { initial };
}

unsafe fn prefix(s: *mut i8, key: *mut i8) -> bool {
    let n: usize = strlen(key);
    return n != 0
        && _strnicmp(s, key, n) == 0
        && ((*s.offset(n as isize)) == 0
            || !strchr(c"/-_:.".as_ptr().cast_mut(), *s.offset(n as isize) as i32).is_null()
            || !strchr(
                c"/-_:.".as_ptr().cast_mut(),
                *key.offset((n - 1usize) as isize) as i32,
            )
            .is_null());
}

unsafe fn word(mut s: *mut i8, key: *mut i8) -> bool {
    let n: usize = strlen(key);
    while (*s) != 0 {
        while (*s as i32) != 0 && isalnum((*s as u8) as i32) == 0 {
            s = s.add(1);
        }
        if _strnicmp(s, key, n) == 0 {
            let mut end: *mut i8 = s.offset(n as isize);
            if (*end as i32) == 115 {
                end = end.add(1);
            }
            if isalnum((*end as u8) as i32) == 0 {
                return true;
            }
        }
        while isalnum((*s as u8) as i32) != 0 {
            s = s.add(1);
        }
    }
    return false;
}

unsafe fn lookup(list: *mut Json, code: *mut i8, unit: *mut i8, item: *mut i8) -> *mut Json {
    let mut best: *mut Json = null_mut::<Json>();
    let mut score: usize = 0usize;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            {
                let a: *mut Json = at(list, i);
                let k: *mut i8 = if !unit.is_null() {
                    text(a, c"code".as_ptr().cast_mut())
                } else {
                    (*a).key
                };
                if k.is_null() || (!unit.is_null() && !is(a, c"unit".as_ptr().cast_mut(), unit)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if _stricmp(k, code) == 0 {
                    return a;
                }
                let mut rank: usize = 0usize;
                if prefix(code, k) {
                    rank = 100000usize + strlen(k);
                } else if !unit.is_null() && score < 100000usize {
                    let words: *mut Json = get(a, c"keywords".as_ptr().cast_mut());
                    {
                        let mut j: i32 = 0;
                        'cycle2: while j < count(words) {
                            {
                                let kw: *mut i8 = str(at(words, j));
                                if !word(code, kw) && !word(item, kw) {
                                    rank = 0usize;
                                    break 'cycle2;
                                }
                                rank += 1000usize + strlen(kw);
                            }
                            j += 1;
                        }
                    }
                }
                if rank > score {
                    best = a;
                    score = rank;
                }
            }
            i += 1;
        }
    }
    return best;
}

#[no_mangle]
pub unsafe extern "C" fn quantity(
    rows: *mut Json,
    category: *mut i8,
    code: *mut i8,
    name: *mut i8,
    unit: *mut i8,
    q: f64,
) -> *mut Json {
    if (!(q > 1e-08f64) || !(fpclassify(2, 1, -1i32, -2i32, 0, q as f64) <= 0)) {
        return null_mut::<Json>();
    }
    let mut r: *mut Json = get(rows, code);
    if r.is_null() {
        if count(rows) >= 4096 {
            return null_mut::<Json>();
        }
        r = put(rows, code, node(OBJECT));
        setstr(r, c"code".as_ptr().cast_mut(), code);
        setstr(r, c"category".as_ptr().cast_mut(), category);
        setstr(r, c"description".as_ptr().cast_mut(), name);
        setstr(r, c"unit".as_ptr().cast_mut(), unit);
    }
    setnum(
        r,
        c"qty".as_ptr().cast_mut(),
        num(r, c"qty".as_ptr().cast_mut()) + q,
    );
    return r;
}

#[no_mangle]
pub unsafe extern "C" fn cost_ref(line: *mut Json, o: *mut Json) {
    if line.is_null() || (*id(o)) == 0 || strlen(id(o)) > 512usize {
        return;
    }
    let refs: *mut Json = ensure(line, c"refs".as_ptr().cast_mut(), ARRAY);
    if count(refs) < 256 && !(strcmp(str(at(refs, count(refs) - 1)), id(o)) == 0) {
        push(refs, string_value(id(o)));
    }
    if (*text(o, c"label".as_ptr().cast_mut()) as i32) != 0
        && (*text(line, c"label".as_ptr().cast_mut())) == 0
    {
        setstr(
            line,
            c"label".as_ptr().cast_mut(),
            text(o, c"label".as_ptr().cast_mut()),
        );
    }
}

unsafe fn rate(r: *mut Json, amount: f64) {
    if !r.is_null() {
        setnum(r, c"unitCost".as_ptr().cast_mut(), amount);
    }
}

unsafe fn finish_name(p: *mut Json, a: *mut Json, slot: *mut i8, fallback: *mut i8) -> *mut i8 {
    let mut key: [i8; 512] = [0; 512];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 512]>(),
        c"%s:%s".as_ptr().cast_mut(),
        id(a),
        slot,
    );
    return value(
        get(p, c"materials".as_ptr().cast_mut()),
        &raw mut key as *mut i8,
        fallback,
    );
}

unsafe fn polygon_area(pts: *mut Json) -> f64 {
    let mut a: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(pts) {
            a += cross(xy(at(pts, i)), xy(at(pts, (i + 1) % count(pts))));
            i += 1;
        }
    }
    return fabs(a) * 0.5f64;
}

unsafe fn paint_finish(p: *mut Json, mat: *mut i8) -> bool {
    let def: *mut Json = material_def(app.lib, p, mat);
    return (prefix(mat, c"paint".as_ptr().cast_mut()) as i32) != 0
        || (prefix(
            text(def, c"basedOn".as_ptr().cast_mut()),
            c"paint".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (prefix(
            text(def, c"category".as_ptr().cast_mut()),
            c"Paint".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (!def.is_null()
            && (*text(def, c"texture".as_ptr().cast_mut())) == 0
            && strncmp(mat, c"custom:".as_ptr().cast_mut(), 7usize) == 0);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct CostDetails {
    pub parts: *mut Json,
    pub level: *mut Json,
    pub room: i32,
    pub used: i32,
    pub limited: bool,
}
unsafe fn record_part(
    d: *mut CostDetails,
    p: *mut Json,
    code: *mut i8,
    tag: *mut Json,
    item: *mut Json,
    qty: f64,
    area: f64,
    mut label: *mut i8,
) {
    if d.is_null() || (*d).parts.is_null() || !(qty > 1e-08f64) {
        return;
    }
    if label.is_null() {
        label = if (*d).room >= 0 {
            room_name(app.lib, p, tag)
        } else {
            c"Exterior".as_ptr().cast_mut()
        };
    }
    let list: *mut Json = ensure((*d).parts, code, ARRAY);
    let mut part: *mut Json = null_mut::<Json>();
    {
        let mut k: i32 = 0;
        'cycle1: while k < count(list) {
            {
                let test: *mut Json = at(list, k);
                if (is(test, c"levelId".as_ptr().cast_mut(), id((*d).level)) as i32) != 0
                    && num(test, c"index".as_ptr().cast_mut()) == ((*d).room as f64)
                    && (is(test, c"label".as_ptr().cast_mut(), label) as i32) != 0
                {
                    part = test;
                    break 'cycle1;
                }
            }
            k += 1;
        }
    }
    if part.is_null() {
        if (*d).used >= 4096 {
            (*d).limited = true;
            return;
        }
        part = push(list, node(OBJECT));
        setstr(part, c"levelId".as_ptr().cast_mut(), id((*d).level));
        setstr(
            part,
            c"floor".as_ptr().cast_mut(),
            text((*d).level, c"name".as_ptr().cast_mut()),
        );
        setnum(part, c"index".as_ptr().cast_mut(), (*d).room as f64);
        setstr(part, c"label".as_ptr().cast_mut(), label);
        if (*id(tag)) != 0 {
            setstr(part, c"roomId".as_ptr().cast_mut(), id(tag));
        }
        (*d).used += 1;
    }
    setnum(
        part,
        c"qty".as_ptr().cast_mut(),
        num(part, c"qty".as_ptr().cast_mut()) + qty,
    );
    if area > 0.0f64 {
        setnum(
            part,
            c"area".as_ptr().cast_mut(),
            num(part, c"area".as_ptr().cast_mut()) + area,
        );
    }
    cost_ref(part, item);
    if !prefix(code, c"object/".as_ptr().cast_mut()) {
        cost_ref(part, tag);
    }
}

unsafe fn object_parts(d: *mut CostDetails, p: *mut Json, scope: *mut Json, faces: *mut Faces) {
    if d.is_null() {
        return;
    }
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id((*d).level))
                    || (*text(o, c"catalogId".as_ptr().cast_mut())) == 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let item: *mut Json = definition(app.lib, o);
                if !cabinet_type(o).is_null()
                    || !get(item, c"plant".as_ptr().cast_mut()).is_null()
                    || !get(item, c"fx".as_ptr().cast_mut()).is_null()
                    || !get(item, c"mep".as_ptr().cast_mut()).is_null()
                    || !get(item, c"electrical".as_ptr().cast_mut()).is_null()
                    || structure_kind(o) != 0
                    || (prefix(
                        text(item, c"category".as_ptr().cast_mut()),
                        c"Shapes".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let index: i32 = room_at(faces, xy(o));
                let tag: *mut Json = (if index >= 0 {
                    (*(*faces).room.offset(index as isize)).tag
                } else {
                    null_mut::<Json>()
                });
                if !scope.is_null()
                    && !includes_item(
                        scope,
                        if (is(
                            scope,
                            c"kind".as_ptr().cast_mut(),
                            c"room".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            tag
                        } else {
                            o
                        },
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*d).room = index;
                let mut code: [i8; 256] = [0; 256];
                snprintf(
                    &raw mut code as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"object/%s".as_ptr().cast_mut(),
                    text(o, c"catalogId".as_ptr().cast_mut()),
                );
                let label: *mut i8 = value(
                    o,
                    c"label".as_ptr().cast_mut(),
                    if !tag.is_null() {
                        room_name(app.lib, p, tag)
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                );
                record_part(
                    d,
                    p,
                    &raw mut code as *mut i8,
                    tag,
                    o,
                    1.0f64,
                    0.0f64,
                    label,
                );
            }
            i += 1;
        }
    }
}

unsafe fn paint_note(p: *mut Json, r: *mut Json, total: f64) {
    let s: *mut Json = get(p, c"estimateSettings".as_ptr().cast_mut());
    let primer: bool = is(
        r,
        c"code".as_ptr().cast_mut(),
        c"primer/interior".as_ptr().cast_mut(),
    );
    let coverage: f64 = if (primer as i32) != 0 {
        300.0f64
    } else {
        setting(
            s,
            c"paintCoverage".as_ptr().cast_mut(),
            350.0f64,
            50.0f64,
            2000.0f64,
        )
    };
    let coats: f64 = if (primer as i32) != 0 {
        1.0f64
    } else {
        setting(s, c"paintCoats".as_ptr().cast_mut(), 2.0f64, 1.0f64, 6.0f64)
    };
    setnum(r, c"area".as_ptr().cast_mut(), total);
    let mut note: [i8; 160] = [0; 160];
    if units(p) == MM {
        snprintf(
            &raw mut note as *mut i8,
            size_of::<[i8; 160]>(),
            c"%.2f m2 at %.1f m2/L, %g coat%s".as_ptr().cast_mut(),
            total * 0.09290304f64,
            (coverage * 0.09290304f64) / 3.785411784f64,
            coats,
            if coats > 1.0f64 {
                c"s".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
        );
    } else {
        snprintf(
            &raw mut note as *mut i8,
            size_of::<[i8; 160]>(),
            c"%.2f sq ft at %g sq ft/gal, %g coat%s".as_ptr().cast_mut(),
            total,
            coverage,
            coats,
            if coats > 1.0f64 {
                c"s".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
        );
    }
    setstr(r, c"notes".as_ptr().cast_mut(), &raw mut note as *mut i8);
}

unsafe fn paint_line(
    d: *mut CostDetails,
    p: *mut Json,
    rows: *mut Json,
    wall: *mut Json,
    tag: *mut Json,
    mat: *mut i8,
    where_: *mut i8,
    area: f64,
) {
    if area <= 0.0f64 || !paint_finish(p, mat) {
        return;
    }
    let s: *mut Json = get(p, c"estimateSettings".as_ptr().cast_mut());
    let exterior: bool = strcmp(where_, c"exterior".as_ptr().cast_mut()) == 0;
    let ceiling: bool = strcmp(where_, c"ceiling".as_ptr().cast_mut()) == 0;
    let prime: bool = !exterior && (option(s, c"primer".as_ptr().cast_mut(), true) as i32) != 0;
    {
        let mut pass: i32 = 0;
        'cycle1: while (pass <= (prime as i32)) {
            {
                let mut code: [i8; 384] = [0; 384];
                let mut desc: [i8; 512] = [0; 512];
                let coverage: f64 = if pass != 0 {
                    300.0f64
                } else {
                    setting(
                        s,
                        c"paintCoverage".as_ptr().cast_mut(),
                        350.0f64,
                        50.0f64,
                        2000.0f64,
                    )
                };
                let coats: f64 = if pass != 0 {
                    1.0f64
                } else {
                    setting(s, c"paintCoats".as_ptr().cast_mut(), 2.0f64, 1.0f64, 6.0f64)
                };
                if pass != 0 {
                    strcpy(
                        &raw mut code as *mut i8,
                        c"primer/interior".as_ptr().cast_mut(),
                    );
                    strcpy(
                        &raw mut desc as *mut i8,
                        c"Drywall primer (PVA)".as_ptr().cast_mut(),
                    );
                } else {
                    snprintf(
                        &raw mut code as *mut i8,
                        size_of::<[i8; 384]>(),
                        c"paint/%s/%s".as_ptr().cast_mut(),
                        where_,
                        mat,
                    );
                    snprintf(
                        &raw mut desc as *mut i8,
                        size_of::<[i8; 512]>(),
                        c"%s - %s".as_ptr().cast_mut(),
                        value(
                            material_def(app.lib, p, mat),
                            c"name".as_ptr().cast_mut(),
                            mat,
                        ),
                        if (ceiling as i32) != 0 {
                            c"ceilings".as_ptr().cast_mut()
                        } else {
                            (if (exterior as i32) != 0 {
                                c"exterior walls".as_ptr().cast_mut()
                            } else {
                                c"interior walls".as_ptr().cast_mut()
                            })
                        },
                    );
                }
                let r: *mut Json = quantity(
                    rows,
                    if (exterior as i32) != 0 {
                        c"Siding".as_ptr().cast_mut()
                    } else {
                        c"Interior Trim".as_ptr().cast_mut()
                    },
                    &raw mut code as *mut i8,
                    &raw mut desc as *mut i8,
                    c"gal".as_ptr().cast_mut(),
                    (area * coats) / coverage,
                );
                if r.is_null() {
                    {
                        pass += 1;
                        continue 'cycle1;
                    }
                }
                cost_ref(r, wall);
                cost_ref(r, tag);
                setstr(
                    r,
                    c"subcategory".as_ptr().cast_mut(),
                    c"Paint".as_ptr().cast_mut(),
                );
                paint_note(p, r, num(r, c"area".as_ptr().cast_mut()) + area);
                record_part(
                    d,
                    p,
                    &raw mut code as *mut i8,
                    (if (exterior as i32) != 0 {
                        null_mut::<Json>()
                    } else {
                        tag
                    }),
                    wall,
                    (area * coats) / coverage,
                    area,
                    null_mut::<i8>(),
                );
            }
            pass += 1;
        }
    }
}

unsafe fn room_lines(
    d: *mut CostDetails,
    p: *mut Json,
    rows: *mut Json,
    room: Room,
    measured: RoomMeasure,
    construction: bool,
) {
    let tag: *mut Json = room.tag;
    let s: *mut Json = get(p, c"estimateSettings".as_ptr().cast_mut());
    let kind: *mut i8 = room_kind(app.lib, p, tag);
    if strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0
        || ((flag(tag, c"foundationAuto".as_ptr().cast_mut()) as i32) != 0
            && (is(
                tag,
                c"name".as_ptr().cast_mut(),
                c"Garage Slab".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        return;
    }
    let mut sf: f64 = measured.floor / 144.0f64;
    let mut code: [i8; 256] = [0; 256];
    let mut mat: *mut i8 = finish_name(
        p,
        tag,
        c"floor".as_ptr().cast_mut(),
        value(
            get(tag, c"typeApplied".as_ptr().cast_mut()),
            c"floor".as_ptr().cast_mut(),
            c"floor-oak".as_ptr().cast_mut(),
        ),
    );
    let mut exclude: [*mut i8; 11] = [
        c"concrete".as_ptr().cast_mut(),
        c"asphalt".as_ptr().cast_mut(),
        c"gravel".as_ptr().cast_mut(),
        c"mulch".as_ptr().cast_mut(),
        c"dirt".as_ptr().cast_mut(),
        c"sand".as_ptr().cast_mut(),
        c"ground".as_ptr().cast_mut(),
        c"water".as_ptr().cast_mut(),
        c"pavers".as_ptr().cast_mut(),
        c"flagstone".as_ptr().cast_mut(),
        c"block".as_ptr().cast_mut(),
    ];
    let mut floor: bool = !(strcmp(kind, c"open-below".as_ptr().cast_mut()) == 0);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 11]>() / size_of::<*mut i8>()) as i32)) {
            if prefix(mat, *(&raw mut exclude as *mut *mut i8).offset(i as isize)) {
                floor = false;
            }
            i += 1;
        }
    }
    if (floor as i32) != 0 && !construction {
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 256]>(),
            c"flooring/%s".as_ptr().cast_mut(),
            mat,
        );
        let r: *mut Json = quantity(
            rows,
            c"Flooring".as_ptr().cast_mut(),
            &raw mut code as *mut i8,
            value(
                material_def(app.lib, p, mat),
                c"name".as_ptr().cast_mut(),
                mat,
            ),
            c"sf".as_ptr().cast_mut(),
            sf,
        );
        cost_ref(r, tag);
        if !r.is_null() {
            record_part(
                d,
                p,
                &raw mut code as *mut i8,
                tag,
                null_mut::<Json>(),
                sf,
                0.0f64,
                null_mut::<i8>(),
            );
        }
        if !r.is_null() {
            setnum(
                r,
                c"waste".as_ptr().cast_mut(),
                setting(
                    s,
                    c"flooringWaste".as_ptr().cast_mut(),
                    10.0f64,
                    0.0f64,
                    100.0f64,
                ),
            );
        }
    }
    if strcmp(kind, c"attic".as_ptr().cast_mut()) == 0 || measured.ceiling <= 0.0f64 {
        return;
    }
    sf = measured.ceiling / 144.0f64;
    let type_: *mut i8 = value(
        get(tag, c"ceiling".as_ptr().cast_mut()),
        c"type".as_ptr().cast_mut(),
        c"flat".as_ptr().cast_mut(),
    );
    let price: f64 = if strcmp(type_, c"flat".as_ptr().cast_mut()) == 0 {
        1.9f64
    } else {
        (if strcmp(type_, c"coffered".as_ptr().cast_mut()) == 0 {
            3.1f64
        } else {
            (if strcmp(type_, c"tray".as_ptr().cast_mut()) == 0 {
                2.7f64
            } else {
                2.4f64
            })
        })
    };
    snprintf(
        &raw mut code as *mut i8,
        size_of::<[i8; 256]>(),
        c"drywall-ceiling-%s".as_ptr().cast_mut(),
        type_,
    );
    let mut label: [i8; 192] = [0; 192];
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 192]>(),
        c"Ceiling drywall 1/2 in, %s".as_ptr().cast_mut(),
        type_,
    );
    rate(
        quantity(
            rows,
            c"Wallboard".as_ptr().cast_mut(),
            &raw mut code as *mut i8,
            &raw mut label as *mut i8,
            c"sf".as_ptr().cast_mut(),
            measured.board / 144.0f64,
        ),
        price,
    );
    cost_ref(get(rows, &raw mut code as *mut i8), tag);
    rate(
        quantity(
            rows,
            c"Interior Trim".as_ptr().cast_mut(),
            c"crown-tray".as_ptr().cast_mut(),
            c"Crown molding, tray ceilings".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            measured.crown / 12.0f64,
        ),
        4.5f64,
    );
    rate(
        quantity(
            rows,
            c"Interior Trim".as_ptr().cast_mut(),
            c"coffer-beam".as_ptr().cast_mut(),
            c"Coffer box beams".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            measured.beams / 12.0f64,
        ),
        28.0f64,
    );
    if construction {
        return;
    }
    mat = finish_name(
        p,
        tag,
        c"ceiling".as_ptr().cast_mut(),
        c"paint-ceiling".as_ptr().cast_mut(),
    );
    if paint_finish(p, mat) {
        paint_line(
            d,
            p,
            rows,
            null_mut::<Json>(),
            tag,
            mat,
            c"ceiling".as_ptr().cast_mut(),
            sf,
        );
    } else {
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 256]>(),
            c"ceiling-finish/%s".as_ptr().cast_mut(),
            mat,
        );
        cost_ref(
            quantity(
                rows,
                c"Wallboard".as_ptr().cast_mut(),
                &raw mut code as *mut i8,
                value(
                    material_def(app.lib, p, mat),
                    c"name".as_ptr().cast_mut(),
                    mat,
                ),
                c"sf".as_ptr().cast_mut(),
                sf,
            ),
            tag,
        );
        record_part(
            d,
            p,
            &raw mut code as *mut i8,
            tag,
            null_mut::<Json>(),
            sf,
            0.0f64,
            null_mut::<i8>(),
        );
    }
}

unsafe fn rail_cost(rows: *mut Json, list: *mut RailList, level: bool) {
    let mut posts: i32 = 0;
    let mut pickets: i32 = 0;
    let mut hand: f64 = 0.0f64;
    {
        let mut j: i32 = 0;
        'cycle1: while j < (*list).n {
            {
                let r: RailRun = *(*list).runs.offset(j as isize);
                let run0: f64 = dist(r.a, r.b);
                if level {
                    static mut names: [*mut i8; 6] = unsafe {
                        [
                            c"balusters".as_ptr().cast_mut(),
                            c"open".as_ptr().cast_mut(),
                            c"middle".as_ptr().cast_mut(),
                            c"solid".as_ptr().cast_mut(),
                            c"glass".as_ptr().cast_mut(),
                            c"cable".as_ptr().cast_mut(),
                        ]
                    };
                    static mut costs: [f64; 6] =
                        unsafe { [55.0f64, 30.0f64, 36.0f64, 40.0f64, 180.0f64, 95.0f64] };
                    let mut k: i32 = 0;
                    {
                        let mut i: i32 = 0;
                        while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                            if strcmp(
                                *(&raw mut names as *mut *mut i8).offset(i as isize),
                                r.style,
                            ) == 0
                            {
                                k = i;
                            }
                            i += 1;
                        }
                    }
                    let mut code: [i8; 64] = [0; 64];
                    let mut label: [i8; 80] = [0; 80];
                    snprintf(
                        &raw mut code as *mut i8,
                        size_of::<[i8; 64]>(),
                        c"railing-%s".as_ptr().cast_mut(),
                        *(&raw mut names as *mut *mut i8).offset(k as isize),
                    );
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 80]>(),
                        c"Railing, %s".as_ptr().cast_mut(),
                        *(&raw mut names as *mut *mut i8).offset(k as isize),
                    );
                    rate(
                        quantity(
                            rows,
                            c"Interior Trim".as_ptr().cast_mut(),
                            &raw mut code as *mut i8,
                            &raw mut label as *mut i8,
                            c"lf".as_ptr().cast_mut(),
                            run0 / 12.0f64,
                        ),
                        *(&raw mut costs as *mut f64).offset(k as isize),
                    );
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                posts += (r.start as i32) + (r.end as i32) + r.posts;
                pickets += r.pickets;
                hand += hypot(run0, r.zb - r.za) / 12.0f64;
            }
            j += 1;
        }
    }
    rate(
        quantity(
            rows,
            c"Interior Trim".as_ptr().cast_mut(),
            c"stair-newel".as_ptr().cast_mut(),
            c"Newel post".as_ptr().cast_mut(),
            c"ea".as_ptr().cast_mut(),
            posts as f64,
        ),
        135.0f64,
    );
    rate(
        quantity(
            rows,
            c"Interior Trim".as_ptr().cast_mut(),
            c"stair-baluster".as_ptr().cast_mut(),
            c"Baluster".as_ptr().cast_mut(),
            c"ea".as_ptr().cast_mut(),
            pickets as f64,
        ),
        9.0f64,
    );
    rate(
        quantity(
            rows,
            c"Interior Trim".as_ptr().cast_mut(),
            c"stair-handrail".as_ptr().cast_mut(),
            c"Handrail".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            hand,
        ),
        14.0f64,
    );
    free((*list).runs as *mut c_void);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct StringerCost {
    pub runs: i32,
    pub length: f64,
}
unsafe extern "C" fn count_stringers(ctx: *mut c_void, t: *mut Tread) {
    if (*t).flight == 0 {
        return;
    }
    let cost: *mut StringerCost = ctx as *mut StringerCost;
    if (*t).first_step {
        (*cost).runs += 1;
        (*cost).length += 12.0f64;
    }
    (*cost).length += hypot(
        dist(
            *(&raw mut (*t).front as *mut V).offset(0isize),
            *(&raw mut (*t).back as *mut V).offset(0isize),
        ),
        (*t).step,
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WallTakeoff {
    pub p: *mut Json,
    pub rows: *mut Json,
    pub wall: *mut Json,
}
unsafe fn add_wall_quantity(
    cost: *mut WallTakeoff,
    category: *mut i8,
    code: *mut i8,
    description: *mut i8,
    area: f64,
    amount: f64,
    sheets: bool,
) {
    let r: *mut Json = quantity(
        (*cost).rows,
        category,
        code,
        description,
        if (sheets as i32) != 0 {
            c"ea".as_ptr().cast_mut()
        } else {
            c"sf".as_ptr().cast_mut()
        },
        area,
    );
    if r.is_null() {
        return;
    }
    rate(r, amount);
    cost_ref(r, (*cost).wall);
    setbool(r, c"wallArea".as_ptr().cast_mut(), true);
}

unsafe fn batt_value(stud: *mut i8) -> *mut i8 {
    if strcmp(stud, c"2x3".as_ptr().cast_mut()) == 0 {
        return c"R-11".as_ptr().cast_mut();
    }
    if strcmp(stud, c"2x4".as_ptr().cast_mut()) == 0 {
        return c"R-15".as_ptr().cast_mut();
    }
    if strcmp(stud, c"2x6".as_ptr().cast_mut()) == 0 {
        return c"R-21".as_ptr().cast_mut();
    }
    if strcmp(stud, c"2x8".as_ptr().cast_mut()) == 0 {
        return c"R-30".as_ptr().cast_mut();
    }
    if strcmp(stud, c"2x10".as_ptr().cast_mut()) == 0
        || strcmp(stud, c"2x12".as_ptr().cast_mut()) == 0
    {
        return c"R-38".as_ptr().cast_mut();
    }
    return c"".as_ptr().cast_mut();
}

unsafe extern "C" fn measure_layer(context: *mut c_void, type_: *mut Json, i: i32, area: f64) {
    let cost: *mut WallTakeoff = context as *mut WallTakeoff;
    let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
    let l: *mut Json = at(layers, i);
    if ((is(l, c"role".as_ptr().cast_mut(), c"air".as_ptr().cast_mut()) as i32) != 0
        || area <= 0.0f64)
    {
        return;
    }
    let mat: *mut i8 = text(l, c"material".as_ptr().cast_mut());
    let name: *mut i8 = text(l, c"name".as_ptr().cast_mut());
    let stud: *mut i8 = text(l, c"stud".as_ptr().cast_mut());
    let mut code: [i8; 512] = [0; 512];
    let mut desc: [i8; 800] = [0; 800];
    let mut thick: [i8; 64] = [0; 64];
    let mut size: [i8; 64] = [0; 64];
    format_length(
        &raw mut thick as *mut i8,
        num(l, c"thickness".as_ptr().cast_mut()),
        INCHES,
        16,
    );
    snprintf(
        &raw mut size as *mut i8,
        size_of::<[i8; 64]>(),
        c"%.10g".as_ptr().cast_mut(),
        num(l, c"thickness".as_ptr().cast_mut()),
    );
    if is(
        l,
        c"role".as_ptr().cast_mut(),
        c"framing".as_ptr().cast_mut(),
    ) {
        if !flag(l, c"insulation".as_ptr().cast_mut()) {
            return;
        }
        let r: *mut i8 = batt_value(stud);
        if (*r) != 0 {
            snprintf(
                &raw mut desc as *mut i8,
                size_of::<[i8; 800]>(),
                c"%s batt insulation, %s walls".as_ptr().cast_mut(),
                r,
                stud,
            );
        } else {
            snprintf(
                &raw mut desc as *mut i8,
                size_of::<[i8; 800]>(),
                c"Batt insulation, %s walls".as_ptr().cast_mut(),
                &raw mut thick as *mut i8,
            );
        }
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 512]>(),
            c"wall-insulation-%s".as_ptr().cast_mut(),
            if (*stud as i32) != 0 {
                stud
            } else {
                (&raw mut size as *mut i8)
            },
        );
        add_wall_quantity(
            cost,
            c"Insulation".as_ptr().cast_mut(),
            &raw mut code as *mut i8,
            &raw mut desc as *mut i8,
            area,
            1.1f64,
            false,
        );
    } else if (flag(l, c"insulation".as_ptr().cast_mut()) as i32) != 0
        || strcmp(mat, c"insulation".as_ptr().cast_mut()) == 0
    {
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 512]>(),
            c"wall-insulation-rigid-%s".as_ptr().cast_mut(),
            &raw mut size as *mut i8,
        );
        snprintf(
            &raw mut desc as *mut i8,
            size_of::<[i8; 800]>(),
            c"%s rigid insulation (%s)".as_ptr().cast_mut(),
            &raw mut thick as *mut i8,
            name,
        );
        add_wall_quantity(
            cost,
            c"Insulation".as_ptr().cast_mut(),
            &raw mut code as *mut i8,
            &raw mut desc as *mut i8,
            area,
            1.6f64,
            false,
        );
    } else if strcmp(mat, c"drywall".as_ptr().cast_mut()) == 0 {
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 512]>(),
            c"drywall-%s".as_ptr().cast_mut(),
            &raw mut size as *mut i8,
        );
        snprintf(
            &raw mut desc as *mut i8,
            size_of::<[i8; 800]>(),
            c"%s drywall, 4' x 8' sheets".as_ptr().cast_mut(),
            &raw mut thick as *mut i8,
        );
        add_wall_quantity(
            cost,
            c"Wallboard".as_ptr().cast_mut(),
            &raw mut code as *mut i8,
            &raw mut desc as *mut i8,
            area,
            16.0f64,
            true,
        );
    } else if strcmp(mat, c"osb".as_ptr().cast_mut()) == 0
        || strcmp(mat, c"plywood".as_ptr().cast_mut()) == 0
    {
        let osb: bool = strcmp(mat, c"osb".as_ptr().cast_mut()) == 0;
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 512]>(),
            c"wall-sheathing-%s-%s".as_ptr().cast_mut(),
            mat,
            &raw mut size as *mut i8,
        );
        snprintf(
            &raw mut desc as *mut i8,
            size_of::<[i8; 800]>(),
            c"%s %s wall sheathing, 4' x 8' sheets".as_ptr().cast_mut(),
            &raw mut thick as *mut i8,
            if (osb as i32) != 0 {
                c"OSB".as_ptr().cast_mut()
            } else {
                c"plywood".as_ptr().cast_mut()
            },
        );
        add_wall_quantity(
            cost,
            c"Siding".as_ptr().cast_mut(),
            &raw mut code as *mut i8,
            &raw mut desc as *mut i8,
            area,
            (if (osb as i32) != 0 { 22 } else { 38 }) as f64,
            true,
        );
        let mut wrap: bool = false;
        let mut veneer: bool = false;
        {
            let mut j: i32 = 0;
            while j < count(layers) {
                {
                    let other: *mut Json = at(layers, j);
                    let m: *mut i8 = text(other, c"material".as_ptr().cast_mut());
                    {
                        let place = &raw mut wrap;
                        *place = ((*place as i32)
                            | ((strcmp(m, c"house-wrap".as_ptr().cast_mut()) == 0) as i32))
                            != 0;
                        *place
                    };
                    if j < i {
                        {
                            let place = &raw mut veneer;
                            *place = ((*place as i32)
                                | (((is(
                                    other,
                                    c"role".as_ptr().cast_mut(),
                                    c"cladding".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                    || (prefix(m, c"brick".as_ptr().cast_mut()) as i32) != 0
                                    || (prefix(m, c"stone".as_ptr().cast_mut()) as i32) != 0
                                    || strcmp(m, c"flagstone".as_ptr().cast_mut()) == 0
                                    || (prefix(m, c"stucco".as_ptr().cast_mut()) as i32) != 0
                                    || (prefix(m, c"siding".as_ptr().cast_mut()) as i32) != 0
                                    || (prefix(m, c"log".as_ptr().cast_mut()) as i32) != 0)
                                    as i32))
                                != 0;
                            *place
                        };
                    }
                }
                j += 1;
            }
        }
        if ((i as f64) < num(type_, c"main".as_ptr().cast_mut()) && (veneer as i32) != 0 && !wrap) {
            add_wall_quantity(
                cost,
                c"Siding".as_ptr().cast_mut(),
                c"house-wrap".as_ptr().cast_mut(),
                c"House wrap".as_ptr().cast_mut(),
                area,
                0.25f64,
                false,
            );
        }
    } else if strcmp(mat, c"house-wrap".as_ptr().cast_mut()) == 0 {
        add_wall_quantity(
            cost,
            c"Siding".as_ptr().cast_mut(),
            c"house-wrap".as_ptr().cast_mut(),
            c"House wrap".as_ptr().cast_mut(),
            area,
            0.25f64,
            false,
        );
    } else if prefix(mat, c"concrete".as_ptr().cast_mut()) {
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 512]>(),
            c"masonry-concrete-%s".as_ptr().cast_mut(),
            &raw mut size as *mut i8,
        );
        snprintf(
            &raw mut desc as *mut i8,
            size_of::<[i8; 800]>(),
            c"%s concrete wall".as_ptr().cast_mut(),
            &raw mut thick as *mut i8,
        );
        add_wall_quantity(
            cost,
            c"Masonry".as_ptr().cast_mut(),
            &raw mut code as *mut i8,
            &raw mut desc as *mut i8,
            area,
            18.0f64,
            false,
        );
    } else {
        let label: *mut i8 = value(
            material_def(app.lib, (*cost).p, mat),
            c"name".as_ptr().cast_mut(),
            mat,
        );
        let brick: bool = prefix(mat, c"brick".as_ptr().cast_mut());
        let stone: bool = (prefix(mat, c"stone".as_ptr().cast_mut()) as i32) != 0
            || strcmp(mat, c"flagstone".as_ptr().cast_mut()) == 0;
        if (brick as i32) != 0
            || (stone as i32) != 0
            || (prefix(mat, c"block".as_ptr().cast_mut()) as i32) != 0
        {
            snprintf(
                &raw mut code as *mut i8,
                size_of::<[i8; 512]>(),
                c"masonry-%s".as_ptr().cast_mut(),
                mat,
            );
            snprintf(
                &raw mut desc as *mut i8,
                size_of::<[i8; 800]>(),
                c"%s (%s), %s".as_ptr().cast_mut(),
                name,
                label,
                &raw mut thick as *mut i8,
            );
            add_wall_quantity(
                cost,
                c"Masonry".as_ptr().cast_mut(),
                &raw mut code as *mut i8,
                &raw mut desc as *mut i8,
                area,
                (if (brick as i32) != 0 {
                    14
                } else {
                    (if (stone as i32) != 0 { 22 } else { 12 })
                }) as f64,
                false,
            );
        } else if (prefix(mat, c"siding".as_ptr().cast_mut()) as i32) != 0
            || (prefix(mat, c"log".as_ptr().cast_mut()) as i32) != 0
            || (prefix(mat, c"stucco".as_ptr().cast_mut()) as i32) != 0
            || (is(
                l,
                c"role".as_ptr().cast_mut(),
                c"cladding".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            snprintf(
                &raw mut code as *mut i8,
                size_of::<[i8; 512]>(),
                c"siding-%s".as_ptr().cast_mut(),
                mat,
            );
            snprintf(
                &raw mut desc as *mut i8,
                size_of::<[i8; 800]>(),
                c"%s (%s)".as_ptr().cast_mut(),
                name,
                label,
            );
            add_wall_quantity(
                cost,
                c"Siding".as_ptr().cast_mut(),
                &raw mut code as *mut i8,
                &raw mut desc as *mut i8,
                area,
                if (prefix(mat, c"stucco".as_ptr().cast_mut()) as i32) != 0 {
                    9.0f64
                } else {
                    (if !strstr(mat, c"shake".as_ptr().cast_mut()).is_null() {
                        7.0f64
                    } else {
                        (if (prefix(mat, c"siding".as_ptr().cast_mut()) as i32) != 0
                            || (prefix(mat, c"log".as_ptr().cast_mut()) as i32) != 0
                        {
                            4.5f64
                        } else {
                            5.0f64
                        })
                    })
                },
                false,
            );
        }
    }
}

unsafe fn finish_wall_counts(rows: *mut Json) {
    {
        let mut i: i32 = count(rows) - 1;
        'cycle1: while i >= 0 {
            {
                let r: *mut Json = at(rows, i);
                if !flag(r, c"wallArea".as_ptr().cast_mut()) {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                unset(r, c"wallArea".as_ptr().cast_mut());
                let area: f64 = num(r, c"qty".as_ptr().cast_mut());
                let net: f64 = round(round(area * 10.0f64) / 10.0f64);
                if is(r, c"unit".as_ptr().cast_mut(), c"ea".as_ptr().cast_mut()) {
                    let mut note: [i8; 150] = [0; 150];
                    snprintf(
                        &raw mut note as *mut i8,
                        size_of::<[i8; 150]>(),
                        c"%.0f sq ft net of openings, +10%% waste"
                            .as_ptr()
                            .cast_mut(),
                        net,
                    );
                    setstr(r, c"notes".as_ptr().cast_mut(), &raw mut note as *mut i8);
                    setnum(
                        r,
                        c"qty".as_ptr().cast_mut(),
                        ceil((area * 1.1f64) / 32.0f64 - 1e-08f64),
                    );
                } else if net > 0.0f64 {
                    setnum(r, c"qty".as_ptr().cast_mut(), net);
                    setstr(
                        r,
                        c"notes".as_ptr().cast_mut(),
                        c"Net of openings".as_ptr().cast_mut(),
                    );
                } else {
                    remove_at(rows, i);
                }
            }
            i -= 1;
        }
    }
}

unsafe fn paint_area(w: *mut Json, ops: *mut Json, x: f64, y: f64) -> f64 {
    return wall_net_area(w, ops, x, y, 0.0f64, f64::INFINITY);
}

unsafe fn base_cost(
    rows: *mut Json,
    item: *mut Json,
    code: *mut i8,
    description: *mut i8,
    unit: *mut i8,
    qty: f64,
    price: f64,
) -> *mut Json {
    let r: *mut Json = quantity(
        rows,
        c"Foundation".as_ptr().cast_mut(),
        code,
        description,
        unit,
        qty,
    );
    rate(r, price);
    if !item.is_null() {
        cost_ref(r, item);
    }
    return r;
}

unsafe fn concrete_run(
    rows: *mut Json,
    item: *mut Json,
    code: *mut i8,
    description: *mut i8,
    length0: f64,
    volume: f64,
    price: f64,
) {
    let r: *mut Json = base_cost(
        rows,
        item,
        code,
        description,
        c"cy".as_ptr().cast_mut(),
        volume / 46656.0f64,
        price,
    );
    if !r.is_null() {
        setnum(
            r,
            c"span".as_ptr().cast_mut(),
            num(r, c"span".as_ptr().cast_mut()) + length0,
        );
    }
}

unsafe fn reinforcement(rows: *mut Json, item: *mut Json, inches: f64) {
    base_cost(
        rows,
        item,
        c"rebar-4".as_ptr().cast_mut(),
        c"Rebar #4 (1/2\")".as_ptr().cast_mut(),
        c"lf".as_ptr().cast_mut(),
        (inches * 1.1f64) / 12.0f64,
        0.85f64,
    );
}

unsafe fn stem_cost(p: *mut Json, rows: *mut Json, w: *mut Json, faces: *mut Faces) {
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let len: f64 = length(vec(w));
    let sill: f64 = sill_depth(p, w);
    let h: f64 = fmax(0.0f64, num(w, c"height".as_ptr().cast_mut()) - sill);
    let mut spans: i32 = 0;
    let mut bolts: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*faces).edges {
            {
                let e: Stretch = *(*faces).edge.offset(i as isize);
                if e.wall != w {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                spans += 1;
                bolts += ceil((dist(e.a, e.b) - 24.0f64) / 72.0f64 - 1e-08f64) + 1.0f64;
            }
            i += 1;
        }
    }
    if spans == 0 {
        spans = 1;
        bolts = ceil((len - 24.0f64) / 72.0f64 - 1e-08f64) + 1.0f64;
    }
    let mut bar: f64 = fmax(1.0f64, ceil(h / 24.0f64)) * len + (len / 48.0f64 + (spans as f64)) * h;
    concrete_run(
        rows,
        w,
        c"concrete-wall".as_ptr().cast_mut(),
        c"Concrete, foundation walls".as_ptr().cast_mut(),
        len,
        len * num(w, c"thickness".as_ptr().cast_mut()) * h,
        175.0f64,
    );
    if has_footing(p, w) {
        let width: f64 = number(
            w,
            c"footingWidth".as_ptr().cast_mut(),
            number(f, c"footingWidth".as_ptr().cast_mut(), 16.0f64),
        );
        let depth: f64 = number(
            w,
            c"footingDepth".as_ptr().cast_mut(),
            number(f, c"footingDepth".as_ptr().cast_mut(), 8.0f64),
        );
        concrete_run(
            rows,
            w,
            c"concrete-footing".as_ptr().cast_mut(),
            c"Concrete, wall footings".as_ptr().cast_mut(),
            len,
            len * width * depth,
            165.0f64,
        );
        bar += 2.0f64 * len;
    }
    reinforcement(rows, w, bar);
    if sill > 0.0f64 {
        let width: f64 = number(w, c"sillWidth".as_ptr().cast_mut(), 5.5f64);
        let qty: f64 = clamp(
            round(number(w, c"sillCount".as_ptr().cast_mut(), 1.0f64)),
            1.0f64,
            4.0f64,
        );
        static mut sizes: [f64; 5] = unsafe { [3.5f64, 5.5f64, 7.25f64, 9.25f64, 11.25f64] };
        static mut prices: [f64; 5] = unsafe { [1.35f64, 1.85f64, 2.6f64, 3.4f64, 4.3f64] };
        let mut size: i32 = 0;
        while (size < ((size_of::<[f64; 5]>() / size_of::<f64>()) as i32) - 1
            && width > (*(&raw mut sizes as *mut f64).offset(size as isize)) + 0.01f64)
        {
            size += 1;
        }
        let mut name: [i8; 64] = [0; 64];
        let mut code: [i8; 40] = [0; 40];
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 64]>(),
            c"Sill plate, treated 2x%d".as_ptr().cast_mut(),
            4 + 2 * size,
        );
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 40]>(),
            c"sill-pt-2x%d".as_ptr().cast_mut(),
            4 + 2 * size,
        );
        base_cost(
            rows,
            w,
            &raw mut code as *mut i8,
            &raw mut name as *mut i8,
            c"lf".as_ptr().cast_mut(),
            (len * qty * 1.05f64) / 12.0f64,
            *(&raw mut prices as *mut f64).offset(size as isize),
        );
        base_cost(
            rows,
            w,
            c"sill-gasket".as_ptr().cast_mut(),
            c"Sill seal gasket".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            len / 12.0f64,
            0.3f64,
        );
        base_cost(
            rows,
            w,
            c"anchor-bolt".as_ptr().cast_mut(),
            c"Anchor bolt 1/2\" x 10\" with nut and washer"
                .as_ptr()
                .cast_mut(),
            c"ea".as_ptr().cast_mut(),
            bolts,
            2.75f64,
        );
    }
    base_cost(
        rows,
        w,
        c"foundation-vent".as_ptr().cast_mut(),
        c"Foundation vent, 8\" x 16\"".as_ptr().cast_mut(),
        c"ea".as_ptr().cast_mut(),
        (foundation_vents(p, w, faces, null_mut::<c_void>(), null_mut::<c_void>()) as f64),
        18.0f64,
    );
}

unsafe fn foundation_cost(
    p: *mut Json,
    rows: *mut Json,
    level: *mut i8,
    mut slab_area: f64,
    crawl_area: f64,
) {
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let slab: bool = is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut());
    let piers: bool = is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut());
    if !flag(f, c"built".as_ptr().cast_mut()) {
        return;
    }
    let t: f64 = number(f, c"slabThickness".as_ptr().cast_mut(), 4.0f64);
    if ((slab as i32) != 0 || (piers as i32) != 0)
        && (level.is_null()
            || strcmp(
                level,
                if (slab as i32) != 0 {
                    id(site_floor(p))
                } else {
                    text(f, c"levelId".as_ptr().cast_mut())
                },
            ) == 0)
    {
        let layout: *mut Json = foundation_layout(p);
        let loops: *mut Json = get(layout, c"loops".as_ptr().cast_mut());
        if slab {
            let mut run: f64 = 0.0f64;
            let mut volume: f64 = 0.0f64;
            {
                let mut i: i32 = 0;
                while i < count(loops) {
                    {
                        let loop_: *mut Json = at(loops, i);
                        let piece: *mut Json = monolithic_slab(p, loop_);
                        let holes: *mut Json = slab_cuts(p, piece);
                        let area: f64 = sheet_area(loop_, holes);
                        drop(holes);
                        slab_area += area;
                        volume += fmax(0.0f64, slab_volume(p, piece) - t * area);
                        {
                            let mut j: i32 = 0;
                            while j < count(loop_) {
                                run +=
                                    dist(xy(at(loop_, j)), xy(at(loop_, (j + 1) % count(loop_))));
                                j += 1;
                            }
                        }
                        drop(piece);
                    }
                    i += 1;
                }
            }
            let bearing: *mut Json = get(layout, c"bearing".as_ptr().cast_mut());
            let width: f64 = number(f, c"footingWidth".as_ptr().cast_mut(), 16.0f64);
            let depth: f64 = fmax(
                0.0f64,
                number(f, c"slabEdgeDepth".as_ptr().cast_mut(), 20.0f64) - t,
            );
            {
                let mut i: i32 = 0;
                while i < count(bearing) {
                    {
                        let span: f64 = length(vec(at(bearing, i)));
                        run += span;
                        volume += span * width * depth;
                    }
                    i += 1;
                }
            }
            concrete_run(
                rows,
                f,
                c"concrete-slab-edge".as_ptr().cast_mut(),
                c"Concrete, thickened slab edge".as_ptr().cast_mut(),
                run,
                volume,
                165.0f64,
            );
            reinforcement(rows, f, 2.0f64 * run);
        } else {
            let beams: *mut Json = get(layout, c"beams".as_ptr().cast_mut());
            let n: i32 = count(get(layout, c"piers".as_ptr().cast_mut()));
            let pad: f64 = pier_pad(f);
            let d: f64 = number(f, c"pierDiameter".as_ptr().cast_mut(), 12.0f64);
            let mut run: f64 = 0.0f64;
            let volume: f64 = (n as f64)
                * (pad * pad * number(f, c"footingDepth".as_ptr().cast_mut(), 8.0f64)
                    + 3.141592653589793f64 * d * d * 0.25f64 * 20.0f64);
            let concrete: *mut Json = base_cost(
                rows,
                f,
                c"concrete-pier".as_ptr().cast_mut(),
                c"Concrete, piers and pads".as_ptr().cast_mut(),
                c"cy".as_ptr().cast_mut(),
                volume / 46656.0f64,
                175.0f64,
            );
            let mut note: [i8; 96] = [0; 96];
            let mut tube: [i8; 96] = [0; 96];
            snprintf(
                &raw mut note as *mut i8,
                size_of::<[i8; 96]>(),
                c"%d piers on %.0f\" x %.0f\" pads".as_ptr().cast_mut(),
                n,
                pad,
                pad,
            );
            if !concrete.is_null() {
                setstr(
                    concrete,
                    c"notes".as_ptr().cast_mut(),
                    &raw mut note as *mut i8,
                );
            }
            snprintf(
                &raw mut tube as *mut i8,
                size_of::<[i8; 96]>(),
                c"Pier form tube, %g\"".as_ptr().cast_mut(),
                d,
            );
            base_cost(
                rows,
                f,
                c"pier-form".as_ptr().cast_mut(),
                &raw mut tube as *mut i8,
                c"ea".as_ptr().cast_mut(),
                n as f64,
                22.0f64,
            );
            base_cost(
                rows,
                f,
                c"post-pt-6x6".as_ptr().cast_mut(),
                c"Post, 6x6 treated".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                n as f64,
                38.0f64,
            );
            {
                let mut i: i32 = 0;
                while i < count(beams) {
                    run += length(vec(at(beams, i)));
                    i += 1;
                }
            }
            base_cost(
                rows,
                f,
                c"beam-pt-3-2x10".as_ptr().cast_mut(),
                c"Beam, 3-ply 2x10 treated".as_ptr().cast_mut(),
                c"lf".as_ptr().cast_mut(),
                ceil(run / 12.0f64 - 1e-08f64),
                9.5f64,
            );
            reinforcement(rows, f, ((n * 4) as f64) * pad);
        }
        drop(layout);
    }
    let mut label: [i8; 96] = [0; 96];
    let mut note: [i8; 96] = [0; 96];
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 96]>(),
        c"Concrete, slab (%g\")".as_ptr().cast_mut(),
        t,
    );
    let mut line: *mut Json = base_cost(
        rows,
        f,
        c"concrete-slab".as_ptr().cast_mut(),
        &raw mut label as *mut i8,
        c"cy".as_ptr().cast_mut(),
        (slab_area * t) / 46656.0f64,
        150.0f64,
    );
    snprintf(
        &raw mut note as *mut i8,
        size_of::<[i8; 96]>(),
        c"%.0f sf".as_ptr().cast_mut(),
        ceil(slab_area / 144.0f64),
    );
    if !line.is_null() {
        setstr(line, c"notes".as_ptr().cast_mut(), &raw mut note as *mut i8);
    }
    base_cost(
        rows,
        f,
        c"gravel-base".as_ptr().cast_mut(),
        c"Gravel base under slab (4\")".as_ptr().cast_mut(),
        c"cy".as_ptr().cast_mut(),
        (slab_area * 4.0f64) / 46656.0f64,
        48.0f64,
    );
    base_cost(
        rows,
        f,
        c"wire-mesh".as_ptr().cast_mut(),
        c"Welded wire mesh, 6x6 W1.4".as_ptr().cast_mut(),
        c"sf".as_ptr().cast_mut(),
        ceil((slab_area * 1.1f64) / 144.0f64 - 1e-08f64),
        0.32f64,
    );
    line = base_cost(
        rows,
        f,
        c"vapor-barrier-6mil".as_ptr().cast_mut(),
        c"Vapor barrier, 6 mil poly".as_ptr().cast_mut(),
        c"sf".as_ptr().cast_mut(),
        ceil(((slab_area + crawl_area) * 1.1f64) / 144.0f64 - 1e-08f64),
        0.18f64,
    );
    if !line.is_null() && crawl_area > 0.0f64 {
        snprintf(
            &raw mut note as *mut i8,
            size_of::<[i8; 96]>(),
            c"%.0f sf of crawlspace floor".as_ptr().cast_mut(),
            ceil(crawl_area / 144.0f64),
        );
        setstr(line, c"notes".as_ptr().cast_mut(), &raw mut note as *mut i8);
    }
}

unsafe fn finish_foundation_counts(rows: *mut Json) {
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                if !is(
                    r,
                    c"category".as_ptr().cast_mut(),
                    c"Foundation".as_ptr().cast_mut(),
                ) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !get(r, c"span".as_ptr().cast_mut()).is_null() {
                    let mut note: [i8; 100] = [0; 100];
                    snprintf(
                        &raw mut note as *mut i8,
                        size_of::<[i8; 100]>(),
                        c"%.0f lf of %s".as_ptr().cast_mut(),
                        ceil(num(r, c"span".as_ptr().cast_mut()) / 12.0f64),
                        if (is(
                            r,
                            c"code".as_ptr().cast_mut(),
                            c"concrete-wall".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            c"wall".as_ptr().cast_mut()
                        } else {
                            c"footing".as_ptr().cast_mut()
                        },
                    );
                    unset(r, c"span".as_ptr().cast_mut());
                    setstr(r, c"notes".as_ptr().cast_mut(), &raw mut note as *mut i8);
                }
                if is(
                    r,
                    c"code".as_ptr().cast_mut(),
                    c"rebar-4".as_ptr().cast_mut(),
                ) {
                    setstr(
                        r,
                        c"notes".as_ptr().cast_mut(),
                        c"Includes 10% for laps".as_ptr().cast_mut(),
                    );
                }
                if (is(r, c"unit".as_ptr().cast_mut(), c"cy".as_ptr().cast_mut()) as i32) != 0
                    && (strncmp(
                        text(r, c"code".as_ptr().cast_mut()),
                        c"concrete-".as_ptr().cast_mut(),
                        9usize,
                    ) == 0
                        || (is(
                            r,
                            c"code".as_ptr().cast_mut(),
                            c"gravel-base".as_ptr().cast_mut(),
                        ) as i32)
                            != 0)
                {
                    setnum(
                        r,
                        c"qty".as_ptr().cast_mut(),
                        ceil(num(r, c"qty".as_ptr().cast_mut()) * 10.0f64 - 1e-08f64) / 10.0f64,
                    );
                }
                if (is(r, c"unit".as_ptr().cast_mut(), c"lf".as_ptr().cast_mut()) as i32) != 0
                    && ((is(
                        r,
                        c"code".as_ptr().cast_mut(),
                        c"rebar-4".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        || strncmp(
                            text(r, c"code".as_ptr().cast_mut()),
                            c"sill-".as_ptr().cast_mut(),
                            5usize,
                        ) == 0)
                {
                    setnum(
                        r,
                        c"qty".as_ptr().cast_mut(),
                        ceil(num(r, c"qty".as_ptr().cast_mut()) - 1e-08f64),
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn wall_lines(
    p: *mut Json,
    rows: *mut Json,
    neighbors: *mut Json,
    w: *mut Json,
    faces: *mut Faces,
) {
    if is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"railing".as_ptr().cast_mut(),
    ) {
        let mut list: RailList = zeroed::<RailList>();
        railing_runs(p, w, &raw mut list);
        rail_cost(rows, &raw mut list, true);
        return;
    }
    if (is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"divider".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"deck-railing".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return;
    }
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let len: f64 = length(vec(w));
    if is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"slab-footing".as_ptr().cast_mut(),
    ) {
        concrete_run(
            rows,
            w,
            c"concrete-slab-footing".as_ptr().cast_mut(),
            c"Concrete, slab footings".as_ptr().cast_mut(),
            len,
            len * num(w, c"thickness".as_ptr().cast_mut())
                * fmax(0.0f64, num(w, c"height".as_ptr().cast_mut())),
            165.0f64,
        );
        reinforcement(rows, w, 2.0f64 * len);
        return;
    }
    if is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"foundation".as_ptr().cast_mut(),
    ) {
        stem_cost(p, rows, w, faces);
        return;
    }
    let exterior: bool = (*text(w, c"extSide".as_ptr().cast_mut()) as i32) != 0
        || num(w, c"thickness".as_ptr().cast_mut()) > 5.0f64;
    let sf: f64 = paint_area(w, ops, 0.0f64, len);
    let layers: *mut Json = get(
        find_id(
            get(p, c"wallTypes".as_ptr().cast_mut()),
            text(w, c"typeId".as_ptr().cast_mut()),
        ),
        c"layers".as_ptr().cast_mut(),
    );
    if count(layers) != 0 {
        let mut context: WallTakeoff = WallTakeoff {
            p: p,
            rows: rows,
            wall: w,
        };
        measure_wall_layers(
            p,
            neighbors,
            w,
            measure_layer as *mut c_void,
            &raw mut context as *mut c_void,
        );
    } else {
        if exterior {
            quantity(
                rows,
                c"Insulation".as_ptr().cast_mut(),
                c"insulation".as_ptr().cast_mut(),
                c"Wall insulation".as_ptr().cast_mut(),
                c"sf".as_ptr().cast_mut(),
                sf,
            );
        }
        cost_ref(
            quantity(
                rows,
                c"Wallboard".as_ptr().cast_mut(),
                c"drywall".as_ptr().cast_mut(),
                c"Wall drywall".as_ptr().cast_mut(),
                c"sf".as_ptr().cast_mut(),
                sf * ((if (exterior as i32) != 0 { 1 } else { 2 }) as f64),
            ),
            w,
        );
    }
}

unsafe fn roof_supplies(p: *mut Json, rows: *mut Json, level: *mut i8) {
    let s: *mut Json = settings(p);
    let sup: *mut Json = get(s, c"roofSupply".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let mut len: [f64; 8] = [0.0; 8];
    let mut shadow: f64 = 0.0f64;
    let mut frieze: f64 = 0.0f64;
    let mut gutter: f64 = 0.0f64;
    let mut cap: f64 = 0.0f64;
    let mut soffit: f64 = 0.0f64;
    let mut spouts: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                if !level.is_null() && !(strcmp(level, id(l)) == 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut lines: *mut RoofLine = null_mut::<RoofLine>();
                let n: i32 = roof_lines(p, l, &raw mut lines);
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            let e: RoofLine = *lines.offset(j as isize);
                            let o: *mut Json = e.plane;
                            let feet: f64 = e.span / 12.0f64;
                            *(&raw mut len as *mut f64).offset(e.kind as isize) += feet;
                            if e.gutter {
                                gutter += feet;
                                spouts += (e.down_a as i32) + (e.down_b as i32);
                            }
                            if (e.kind == EDGE_HIP || e.kind == EDGE_RIDGE)
                                && (roof_option(s, o, c"ridgeCaps".as_ptr().cast_mut()) as i32) != 0
                            {
                                cap += feet;
                            }
                            if (e.kind == EDGE_EAVE || e.kind == EDGE_RAKE)
                                && (roof_option(s, o, c"shadowBoards".as_ptr().cast_mut()) as i32)
                                    != 0
                            {
                                shadow += feet;
                            }
                            if e.kind == EDGE_EAVE
                                && (roof_option(s, o, c"frieze".as_ptr().cast_mut()) as i32) != 0
                                && get(o, c"dormerId".as_ptr().cast_mut()).is_null()
                                && !flag(
                                    get(e.wall, c"roof".as_ptr().cast_mut()),
                                    c"noFrieze".as_ptr().cast_mut(),
                                )
                            {
                                frieze += feet;
                            }
                        }
                        j += 1;
                    }
                }
                free(lines as *mut c_void);
                let mut area: f64 = 0.0f64;
                {
                    let mut j: i32 = 0;
                    while j < count(planes) {
                        {
                            let o: *mut Json = at(planes, j);
                            if (is(o, c"levelId".as_ptr().cast_mut(), id(l)) as i32) != 0
                                && get(o, c"dormerId".as_ptr().cast_mut()).is_null()
                            {
                                area += polygon_area(get(o, c"outline".as_ptr().cast_mut()));
                            }
                        }
                        j += 1;
                    }
                }
                if area > 0.0f64 {
                    soffit += fmax(0.0f64, area - roof_covered(p, i)) / 144.0f64;
                }
            }
            i += 1;
        }
    }
    let drip: f64 = (if (option(sup, c"dripEdgeEave".as_ptr().cast_mut(), true) as i32) != 0 {
        (*(&raw mut len as *mut f64).offset(EDGE_EAVE as isize))
    } else {
        0.0f64
    }) + (if (option(sup, c"dripEdgeGable".as_ptr().cast_mut(), true) as i32) != 0 {
        (*(&raw mut len as *mut f64).offset(EDGE_RAKE as isize))
    } else {
        0.0f64
    });
    let roof: *mut i8 = c"Roofing".as_ptr().cast_mut();
    let trim: *mut i8 = c"Exterior Trim".as_ptr().cast_mut();
    rate(
        quantity(
            rows,
            roof,
            c"roof-drip-edge-lf".as_ptr().cast_mut(),
            c"Metal drip edge".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            ceil(drip * 1.05f64 - 1e-09f64),
        ),
        1.35f64,
    );
    rate(
        quantity(
            rows,
            roof,
            c"roof-ridge-cap-lf".as_ptr().cast_mut(),
            c"Ridge and hip cap".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            ceil(cap - 1e-09f64),
        ),
        3.25f64,
    );
    if flag(sup, c"ridgeVent".as_ptr().cast_mut()) {
        rate(
            quantity(
                rows,
                roof,
                c"roof-ridge-vent-lf".as_ptr().cast_mut(),
                c"Ridge vent".as_ptr().cast_mut(),
                c"lf".as_ptr().cast_mut(),
                ceil((*(&raw mut len as *mut f64).offset(EDGE_RIDGE as isize)) - 1e-09f64),
            ),
            4.75f64,
        );
    }
    if option(sup, c"valleyFlashing".as_ptr().cast_mut(), true) {
        rate(
            quantity(
                rows,
                roof,
                c"roof-valley-lf".as_ptr().cast_mut(),
                c"Valley flashing".as_ptr().cast_mut(),
                c"lf".as_ptr().cast_mut(),
                ceil((*(&raw mut len as *mut f64).offset(EDGE_VALLEY as isize)) - 1e-09f64),
            ),
            4.5f64,
        );
    }
    if option(sup, c"edgeFlashing".as_ptr().cast_mut(), true) {
        rate(
            quantity(
                rows,
                roof,
                c"roof-wall-flashing-lf".as_ptr().cast_mut(),
                c"Step and wall flashing".as_ptr().cast_mut(),
                c"lf".as_ptr().cast_mut(),
                ceil((*(&raw mut len as *mut f64).offset(EDGE_WALL as isize)) - 1e-09f64),
            ),
            3.0f64,
        );
    }
    let half: bool = is(
        s,
        c"roofGutterStyle".as_ptr().cast_mut(),
        c"half-round".as_ptr().cast_mut(),
    );
    rate(
        quantity(
            rows,
            trim,
            if (half as i32) != 0 {
                c"gutter-hr6-lf".as_ptr().cast_mut()
            } else {
                c"gutter-k5-lf".as_ptr().cast_mut()
            },
            if (half as i32) != 0 {
                c"Half-round gutter, 6 in".as_ptr().cast_mut()
            } else {
                c"K-style gutter, 5 in".as_ptr().cast_mut()
            },
            c"lf".as_ptr().cast_mut(),
            ceil(gutter - 1e-09f64),
        ),
        if (half as i32) != 0 { 11.0f64 } else { 7.5f64 },
    );
    rate(
        quantity(
            rows,
            trim,
            c"downspout-ea".as_ptr().cast_mut(),
            c"Downspout with elbows".as_ptr().cast_mut(),
            c"ea".as_ptr().cast_mut(),
            spouts as f64,
        ),
        55.0f64,
    );
    rate(
        quantity(
            rows,
            trim,
            c"fascia-lf".as_ptr().cast_mut(),
            c"Fascia board".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            ceil(
                ((*(&raw mut len as *mut f64).offset(EDGE_EAVE as isize))
                    + (*(&raw mut len as *mut f64).offset(EDGE_RAKE as isize))
                    + (*(&raw mut len as *mut f64).offset(EDGE_TOP as isize)))
                    * 1.05f64
                    - 1e-09f64,
            ),
        ),
        4.25f64,
    );
    rate(
        quantity(
            rows,
            trim,
            c"shadow-board-lf".as_ptr().cast_mut(),
            c"Shadow board".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            ceil(shadow * 1.05f64 - 1e-09f64),
        ),
        3.1f64,
    );
    rate(
        quantity(
            rows,
            trim,
            c"frieze-lf".as_ptr().cast_mut(),
            c"Frieze board".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            ceil(frieze - 1e-09f64),
        ),
        3.6f64,
    );
    rate(
        quantity(
            rows,
            trim,
            c"soffit-sf".as_ptr().cast_mut(),
            if (is(
                s,
                c"soffit".as_ptr().cast_mut(),
                c"sloped".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"Sloped soffit, vented".as_ptr().cast_mut()
            } else {
                c"Boxed soffit, vented".as_ptr().cast_mut()
            },
            c"sf".as_ptr().cast_mut(),
            ceil(soffit - 1e-09f64),
        ),
        5.5f64,
    );
    let sky: *mut Json = get(p, c"skylights".as_ptr().cast_mut());
    let dm: *mut Json = get(p, c"dormers".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(sky) {
            {
                let o: *mut Json = at(sky, i);
                if (flag(o, c"hole".as_ptr().cast_mut()) as i32) != 0
                    || (!level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level))
                {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                rate(
                    quantity(
                        rows,
                        roof,
                        c"skylight-ea".as_ptr().cast_mut(),
                        c"Skylight with flashing kit".as_ptr().cast_mut(),
                        c"ea".as_ptr().cast_mut(),
                        1.0f64,
                    ),
                    680.0f64,
                );
                if flag(o, c"shaft".as_ptr().cast_mut()) {
                    rate(
                        quantity(
                            rows,
                            roof,
                            c"skylight-shaft-ea".as_ptr().cast_mut(),
                            c"Light shaft framing and drywall".as_ptr().cast_mut(),
                            c"ea".as_ptr().cast_mut(),
                            1.0f64,
                        ),
                        450.0f64,
                    );
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(dm) {
            if level.is_null() || (is(at(dm, i), c"levelId".as_ptr().cast_mut(), level) as i32) != 0
            {
                rate(
                    quantity(
                        rows,
                        roof,
                        c"dormer-ea".as_ptr().cast_mut(),
                        c"Dormer framing, sheathing and flashing"
                            .as_ptr()
                            .cast_mut(),
                        c"ea".as_ptr().cast_mut(),
                        1.0f64,
                    ),
                    2400.0f64,
                );
            }
            i += 1;
        }
    }
}

unsafe fn stock_feet(inches: f64) -> f64 {
    return clamp(ceil(inches / 24.0f64) * 2.0f64, 8.0f64, 20.0f64);
}

unsafe fn deck_cost(p: *mut Json, rows: *mut Json, mut d: Deck) {
    let mut code: [i8; 256] = [0; 256];
    let mut label: [i8; 512] = [0; 512];
    let mat: *mut i8 = if !d.material.is_null() {
        d.material
    } else {
        c"".as_ptr().cast_mut()
    };
    let name: *mut i8 = value(
        material_def(app.lib, p, mat),
        c"name".as_ptr().cast_mut(),
        mat,
    );
    if d.slab {
        let area: f64 = fabs(ring_area(d.outline, d.n));
        if d.patio {
            if strncmp(mat, c"concrete".as_ptr().cast_mut(), 8usize) == 0 {
                rate(
                    quantity(
                        rows,
                        c"Foundation".as_ptr().cast_mut(),
                        c"concrete-patio".as_ptr().cast_mut(),
                        c"Concrete, patio slab".as_ptr().cast_mut(),
                        c"cy".as_ptr().cast_mut(),
                        ceil((area * d.thickness * 10.0f64) / 46656.0f64) / 10.0f64,
                    ),
                    150.0f64,
                );
            } else {
                snprintf(
                    &raw mut code as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"paving-%s".as_ptr().cast_mut(),
                    mat,
                );
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 512]>(),
                    c"%s paving".as_ptr().cast_mut(),
                    name,
                );
                rate(
                    quantity(
                        rows,
                        c"Foundation".as_ptr().cast_mut(),
                        &raw mut code as *mut i8,
                        &raw mut label as *mut i8,
                        c"sf".as_ptr().cast_mut(),
                        ceil((area / 144.0f64) * 1.05f64),
                    ),
                    if !strstr(mat, c"flagstone".as_ptr().cast_mut()).is_null() {
                        9.5f64
                    } else {
                        5.5f64
                    },
                );
            }
            rate(
                quantity(
                    rows,
                    c"Foundation".as_ptr().cast_mut(),
                    c"gravel-base".as_ptr().cast_mut(),
                    c"Gravel base under patio (4 in)".as_ptr().cast_mut(),
                    c"cy".as_ptr().cast_mut(),
                    ceil((area * 40.0f64) / 46656.0f64) / 10.0f64,
                ),
                48.0f64,
            );
        } else {
            rate(
                quantity(
                    rows,
                    c"Foundation".as_ptr().cast_mut(),
                    c"concrete-porch".as_ptr().cast_mut(),
                    c"Concrete, porch slab and fill".as_ptr().cast_mut(),
                    c"cy".as_ptr().cast_mut(),
                    ceil((area * d.thickness * 10.0f64) / 46656.0f64) / 10.0f64,
                ),
                150.0f64,
            );
            rate(
                quantity(
                    rows,
                    c"Foundation".as_ptr().cast_mut(),
                    c"concrete-steps".as_ptr().cast_mut(),
                    c"Concrete steps".as_ptr().cast_mut(),
                    c"ea".as_ptr().cast_mut(),
                    *(&raw mut d.counts as *mut i32).offset(DK_STEP_BLOCK as isize) as f64,
                ),
                95.0f64,
            );
        }
    } else if d.n >= 3 {
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 256]>(),
            c"decking-%s".as_ptr().cast_mut(),
            mat,
        );
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 512]>(),
            c"Decking, %s 5/4 x %.0f".as_ptr().cast_mut(),
            name,
            floor(number(d.cfg, c"boardWidth".as_ptr().cast_mut(), 5.5f64) + 1.0f64),
        );
        let boards: *mut Json = quantity(
            rows,
            c"Framing".as_ptr().cast_mut(),
            &raw mut code as *mut i8,
            &raw mut label as *mut i8,
            c"lf".as_ptr().cast_mut(),
            ceil(
                (d.plank_length * 1.1f64
                    + (*(&raw mut d.lengths as *mut f64).offset(DK_STEP as isize)))
                    / 12.0f64,
            ),
        );
        if !boards.is_null() {
            setstr(
                boards,
                c"notes".as_ptr().cast_mut(),
                c"Includes 10% waste".as_ptr().cast_mut(),
            );
        }
        rate(boards, 3.6f64);
        let stock: *mut i8 = if d.post_width < 4.0f64 {
            c"4x4".as_ptr().cast_mut()
        } else {
            c"6x6".as_ptr().cast_mut()
        };
        {
            let mut i: i32 = 0;
            while i < d.used {
                {
                    let t: DeckPart = *d.parts.offset(i as isize);
                    if t.type_ == DK_JOIST {
                        let ft: f64 = stock_feet(t.length);
                        snprintf(
                            &raw mut code as *mut i8,
                            size_of::<[i8; 256]>(),
                            c"joist-pt-%s-%.0f".as_ptr().cast_mut(),
                            d.joist_size,
                            ft,
                        );
                        snprintf(
                            &raw mut label as *mut i8,
                            size_of::<[i8; 512]>(),
                            c"Joist, %s treated, %.0f ft".as_ptr().cast_mut(),
                            d.joist_size,
                            ft,
                        );
                        rate(
                            quantity(
                                rows,
                                c"Framing".as_ptr().cast_mut(),
                                &raw mut code as *mut i8,
                                &raw mut label as *mut i8,
                                c"ea".as_ptr().cast_mut(),
                                1.0f64,
                            ),
                            ((ft * d.joist_depth) / 7.25f64) * 1.9f64,
                        );
                    } else if t.type_ == DK_POST {
                        let ft: f64 = stock_feet(t.depth + 12.0f64);
                        snprintf(
                            &raw mut code as *mut i8,
                            size_of::<[i8; 256]>(),
                            c"post-pt-%s-%.0f".as_ptr().cast_mut(),
                            stock,
                            ft,
                        );
                        snprintf(
                            &raw mut label as *mut i8,
                            size_of::<[i8; 512]>(),
                            c"Post, %s treated, %.0f ft".as_ptr().cast_mut(),
                            stock,
                            ft,
                        );
                        rate(
                            quantity(
                                rows,
                                c"Framing".as_ptr().cast_mut(),
                                &raw mut code as *mut i8,
                                &raw mut label as *mut i8,
                                c"ea".as_ptr().cast_mut(),
                                1.0f64,
                            ),
                            ft * (if d.post_width < 4.0f64 {
                                2.2f64
                            } else {
                                4.5f64
                            }),
                        );
                    }
                }
                i += 1;
            }
        }
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 256]>(),
            c"post-base-%s".as_ptr().cast_mut(),
            stock,
        );
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 512]>(),
            c"Post base, %s".as_ptr().cast_mut(),
            stock,
        );
        rate(
            quantity(
                rows,
                c"Hardware".as_ptr().cast_mut(),
                &raw mut code as *mut i8,
                &raw mut label as *mut i8,
                c"ea".as_ptr().cast_mut(),
                *(&raw mut d.counts as *mut i32).offset(DK_POST as isize) as f64,
            ),
            ((if d.post_width < 4.0f64 { 14 } else { 22 }) as f64),
        );
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 256]>(),
            c"joist-hanger-%s".as_ptr().cast_mut(),
            d.joist_size,
        );
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 512]>(),
            c"Joist hanger, %s".as_ptr().cast_mut(),
            d.joist_size,
        );
        rate(
            quantity(
                rows,
                c"Hardware".as_ptr().cast_mut(),
                &raw mut code as *mut i8,
                &raw mut label as *mut i8,
                c"ea".as_ptr().cast_mut(),
                (2 * (*(&raw mut d.counts as *mut i32).offset(DK_JOIST as isize))) as f64,
            ),
            1.6f64,
        );
        {
            let mut i: i32 = 0;
            while i < 2 {
                {
                    snprintf(
                        &raw mut code as *mut i8,
                        size_of::<[i8; 256]>(),
                        c"%s-pt-%s".as_ptr().cast_mut(),
                        if i != 0 {
                            c"ledger".as_ptr().cast_mut()
                        } else {
                            c"rim".as_ptr().cast_mut()
                        },
                        d.joist_size,
                    );
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 512]>(),
                        c"%s, %s treated".as_ptr().cast_mut(),
                        if i != 0 {
                            c"Ledger".as_ptr().cast_mut()
                        } else {
                            c"Rim joist".as_ptr().cast_mut()
                        },
                        d.joist_size,
                    );
                    rate(
                        quantity(
                            rows,
                            c"Framing".as_ptr().cast_mut(),
                            &raw mut code as *mut i8,
                            &raw mut label as *mut i8,
                            c"lf".as_ptr().cast_mut(),
                            ceil(
                                (*(&raw mut d.lengths as *mut f64)
                                    .offset((if i != 0 { DK_LEDGER } else { DK_RIM }) as isize))
                                    / 12.0f64,
                            ),
                        ),
                        2.1f64,
                    );
                }
                i += 1;
            }
        }
        rate(
            quantity(
                rows,
                c"Hardware".as_ptr().cast_mut(),
                c"ledger-lag".as_ptr().cast_mut(),
                c"Ledger lag screws 1/2 x 4 in".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                2.0f64
                    * ceil(
                        (*(&raw mut d.lengths as *mut f64).offset(DK_LEDGER as isize)) / 16.0f64,
                    ),
            ),
            1.2f64,
        );
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 256]>(),
            c"beam-pt-%d-%s".as_ptr().cast_mut(),
            d.plies,
            d.beam_size,
        );
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 512]>(),
            c"Beam, %d-ply %s treated".as_ptr().cast_mut(),
            d.plies,
            d.beam_size,
        );
        rate(
            quantity(
                rows,
                c"Framing".as_ptr().cast_mut(),
                &raw mut code as *mut i8,
                &raw mut label as *mut i8,
                c"lf".as_ptr().cast_mut(),
                ceil((*(&raw mut d.lengths as *mut f64).offset(DK_BEAM as isize)) / 12.0f64),
            ),
            (3.25f64 * (d.plies as f64) * d.beam_depth) / 9.25f64,
        );
        let pads: *mut Json = quantity(
            rows,
            c"Foundation".as_ptr().cast_mut(),
            c"footing-deck".as_ptr().cast_mut(),
            c"Deck footing, 16 in diameter x 42 in".as_ptr().cast_mut(),
            c"ea".as_ptr().cast_mut(),
            *(&raw mut d.counts as *mut i32).offset(DK_FOOT as isize) as f64,
        );
        if !pads.is_null() {
            snprintf(
                &raw mut label as *mut i8,
                size_of::<[i8; 512]>(),
                c"%.1f cy of concrete".as_ptr().cast_mut(),
                ceil(
                    ((3.141592653589793f64
                        * 64.0f64
                        * 42.0f64
                        * num(pads, c"qty".as_ptr().cast_mut()))
                        / 46656.0f64)
                        * 10.0f64,
                ) / 10.0f64,
            );
            setstr(
                pads,
                c"notes".as_ptr().cast_mut(),
                &raw mut label as *mut i8,
            );
        }
        rate(pads, 12.0f64);
        rate(
            quantity(
                rows,
                c"Framing".as_ptr().cast_mut(),
                c"stringer-pt-2x12".as_ptr().cast_mut(),
                c"Stair stringer, 2x12 treated".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                *(&raw mut d.counts as *mut i32).offset(DK_STRINGER as isize) as f64,
            ),
            28.0f64,
        );
        rate(
            quantity(
                rows,
                c"Foundation".as_ptr().cast_mut(),
                c"landing-pad".as_ptr().cast_mut(),
                c"Concrete landing pad".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                *(&raw mut d.counts as *mut i32).offset(DK_PAD as isize) as f64,
            ),
            140.0f64,
        );
        rate(
            quantity(
                rows,
                c"Framing".as_ptr().cast_mut(),
                c"deck-skirt".as_ptr().cast_mut(),
                c"Skirt boards".as_ptr().cast_mut(),
                c"lf".as_ptr().cast_mut(),
                ceil((*(&raw mut d.lengths as *mut f64).offset(DK_SKIRT as isize)) / 12.0f64),
            ),
            6.0f64,
        );
    }
    rate(
        quantity(
            rows,
            c"Framing".as_ptr().cast_mut(),
            c"deck-gate".as_ptr().cast_mut(),
            c"Deck gate with hardware".as_ptr().cast_mut(),
            c"ea".as_ptr().cast_mut(),
            *(&raw mut d.counts as *mut i32).offset(DK_GATE as isize) as f64,
        ),
        180.0f64,
    );
    rate(
        quantity(
            rows,
            c"Framing".as_ptr().cast_mut(),
            c"porch-beam".as_ptr().cast_mut(),
            c"Porch beam, 3-ply 2x10 wrapped".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            ceil((*(&raw mut d.lengths as *mut f64).offset(DK_LINTEL as isize)) / 12.0f64),
        ),
        14.0f64,
    );
    if (*(&raw mut d.counts as *mut i32).offset(DK_LINTEL as isize)) != 0 {
        rate(
            quantity(
                rows,
                c"Framing".as_ptr().cast_mut(),
                c"porch-post".as_ptr().cast_mut(),
                c"Porch post, 6x6 wrapped".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                *(&raw mut d.counts as *mut i32).offset(DK_COLUMN as isize) as f64,
            ),
            85.0f64,
        );
    }
    if d.rails.n != 0 && (*(&raw mut d.counts as *mut i32).offset(DK_GATE as isize)) == 0 {
        let mut len: f64 = 0.0f64;
        {
            let mut i: i32 = 0;
            while i < d.rails.n {
                if ((*d.rails.runs.offset(i as isize)).step <= 0.001f64) {
                    len += dist(
                        (*d.rails.runs.offset(i as isize)).a,
                        (*d.rails.runs.offset(i as isize)).b,
                    );
                }
                i += 1;
            }
        }
        let style: *mut i8 = (*d.rails.runs.offset(0isize)).style;
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 256]>(),
            c"railing-%s".as_ptr().cast_mut(),
            style,
        );
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 512]>(),
            c"Deck railing, %s".as_ptr().cast_mut(),
            style,
        );
        rate(
            quantity(
                rows,
                c"Framing".as_ptr().cast_mut(),
                &raw mut code as *mut i8,
                &raw mut label as *mut i8,
                c"lf".as_ptr().cast_mut(),
                ceil(len / 12.0f64),
            ),
            (if strcmp(style, c"glass".as_ptr().cast_mut()) == 0 {
                120
            } else {
                (if strcmp(style, c"cable".as_ptr().cast_mut()) == 0 {
                    85
                } else {
                    (if strcmp(style, c"metal".as_ptr().cast_mut()) == 0 {
                        60
                    } else {
                        42
                    })
                })
            }) as f64,
        );
    }
    free_deck(&raw mut d);
}

unsafe fn cost_code(out: *mut i8, cap: usize, key: *mut i8) {
    let mut n: usize = 0usize;
    {
        let mut p: *mut u8 = key as *mut u8;
        while ((*p as i32) != 0 && n + 1usize < cap) {
            {
                if isalnum(*p as i32) != 0 {
                    (*out.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = tolower(*p as i32) as i8;
                } else if n == 0 || (*out.offset((n - 1usize) as isize) as i32) != 45 {
                    (*out.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = 45 as i8;
                }
            }
            p = p.add(1);
        }
    }
    (*out.offset(n as isize)) = 0 as i8;
}

unsafe fn cost_alias(line: *mut Json, key: *mut i8) {
    if !line.is_null() && !is(line, c"code".as_ptr().cast_mut(), key) {
        setstr(line, c"legacyCode".as_ptr().cast_mut(), key);
    }
}

unsafe fn equipment_cost(rows: *mut Json, o: *mut Json, item: *mut Json) {
    let def: *mut Json = get(item, c"mep".as_ptr().cast_mut());
    if num(def, c"cost".as_ptr().cast_mut()) <= 0.0f64 {
        return;
    }
    let rating: *mut Json = node(OBJECT);
    mep_capacity(rating, o, item);
    let cap: *mut i8 = if (is(
        rating,
        c"rating".as_ptr().cast_mut(),
        c"-".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        c"".as_ptr().cast_mut()
    } else {
        text(rating, c"rating".as_ptr().cast_mut())
    };
    let mut code: [i8; 512] = [0; 512];
    let mut name: [i8; 640] = [0; 640];
    let mut key: [i8; 640] = [0; 640];
    let mut extra: [i8; 384] = [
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
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut old: [i8; 256] = [0; 256];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 640]>(),
        c"%s|%s".as_ptr().cast_mut(),
        id(item),
        cap,
    );
    cost_code(
        &raw mut code as *mut i8,
        size_of::<[i8; 512]>(),
        &raw mut key as *mut i8,
    );
    let title: *mut i8 = text(item, c"name".as_ptr().cast_mut());
    {
        let mut part: *mut i8 = cap;
        'cycle1: while (*part) != 0 {
            let end: *mut i8 = strstr(part, c", ".as_ptr().cast_mut());
            let len: usize = if !end.is_null() {
                (end.offset_from(part) as usize)
            } else {
                strlen(part)
            };
            let mut shown: bool = false;
            {
                let mut p: *mut i8 = title;
                while (*p as i32) != 0 && !shown {
                    shown = _strnicmp(p, part, len) == 0;
                    p = p.add(1);
                }
            }
            let n: usize = strlen(&raw mut extra as *mut i8);
            if !shown && n + len + 3usize <= size_of::<[i8; 384]>() {
                format_utf8!(
                    ((&raw mut extra) as *mut i8).offset((n as isize)),
                    (size_of::<[i8; 384]>() - n),
                    c"%s%.*s".as_ptr().cast_mut(),
                    (if (n != 0) {
                        c", ".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    }),
                    (len as i32),
                    part
                );
            }
            if end.is_null() {
                break 'cycle1;
            }
            part = end.offset(2isize);
        }
    }
    snprintf(
        &raw mut name as *mut i8,
        size_of::<[i8; 640]>(),
        c"%s%s%s%s".as_ptr().cast_mut(),
        title,
        if (*(&raw mut extra as *mut i8) as i32) != 0 {
            c" (".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        &raw mut extra as *mut i8,
        if (*(&raw mut extra as *mut i8) as i32) != 0 {
            c")".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
    );
    let category: *mut i8 = if (prefix(
        text(item, c"category".as_ptr().cast_mut()),
        c"Mechanical/HVAC".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        c"HVAC".as_ptr().cast_mut()
    } else {
        c"Plumbing".as_ptr().cast_mut()
    };
    let line: *mut Json = quantity(
        rows,
        category,
        &raw mut code as *mut i8,
        &raw mut name as *mut i8,
        c"ea".as_ptr().cast_mut(),
        1.0f64,
    );
    rate(line, num(def, c"cost".as_ptr().cast_mut()));
    cost_ref(line, o);
    snprintf(
        &raw mut old as *mut i8,
        size_of::<[i8; 256]>(),
        c"equipment-%s".as_ptr().cast_mut(),
        id(item),
    );
    cost_alias(line, &raw mut old as *mut i8);
    drop(rating);
}

unsafe fn cabinet_price(c: Cabinet) -> f64 {
    let w: f64 = c.width;
    if c.filler {
        return round(
            25.0f64
                + 4.0f64 * w
                + ((if strcmp(c.family, c"tall".as_ptr().cast_mut()) == 0 {
                    30
                } else {
                    0
                }) as f64),
        );
    }
    if strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0 {
        return round(20.0f64 + 1.5f64 * w);
    }
    if strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0 {
        return round(40.0f64 + 2.0f64 * c.depth);
    }
    if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0 {
        return 520.0f64;
    }
    if strcmp(c.type_, c"oven".as_ptr().cast_mut()) == 0 {
        return 1150.0f64;
    }
    if strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0 {
        return 780.0f64;
    }
    if c.island {
        return round(420.0f64 + 16.0f64 * w);
    }
    if strcmp(c.type_, c"sink".as_ptr().cast_mut()) == 0 {
        return round(140.0f64 + 11.0f64 * w);
    }
    if strcmp(c.type_, c"drawer".as_ptr().cast_mut()) == 0 {
        return round(160.0f64 + 15.0f64 * w);
    }
    if c.wall {
        return round(70.0f64 + 9.0f64 * w + 2.5f64 * fmax(0.0f64, c.height - 30.0f64));
    }
    if strcmp(c.family, c"tall".as_ptr().cast_mut()) == 0 {
        return round(260.0f64 + 24.0f64 * w);
    }
    if c.vanity {
        return round(160.0f64 + 13.0f64 * w);
    }
    return round(110.0f64 + 12.0f64 * w);
}

unsafe fn counter_price(mat: *mut i8) -> f64 {
    let mut codes: [*mut i8; 9] = [
        c"counter-quartz-white".as_ptr().cast_mut(),
        c"counter-quartz-gray".as_ptr().cast_mut(),
        c"counter-granite-black".as_ptr().cast_mut(),
        c"counter-granite-brown".as_ptr().cast_mut(),
        c"counter-marble".as_ptr().cast_mut(),
        c"counter-butcher-block".as_ptr().cast_mut(),
        c"counter-laminate".as_ptr().cast_mut(),
        c"counter-concrete".as_ptr().cast_mut(),
        c"counter-soapstone".as_ptr().cast_mut(),
    ];
    let mut price: [f64; 9] = [
        75.0f64, 75.0f64, 62.0f64, 58.0f64, 95.0f64, 48.0f64, 28.0f64, 85.0f64, 90.0f64,
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(mat, *(&raw mut codes as *mut *mut i8).offset(i as isize)) == 0 {
                return *(&raw mut price as *mut f64).offset(i as isize);
            }
            i += 1;
        }
    }
    return 60.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_takeoff(p: *mut Json, rows: *mut Json, level: *mut i8) {
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let mut code: [i8; 512] = [0; 512];
    let mut name: [i8; 512] = [0; 512];
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if cabinet_type(o).is_null()
                    || (!level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let c: Cabinet = cabinet(p, o);
                let mut label: [i8; 128] = [0; 128];
                cabinet_label(p, o, &raw mut label as *mut i8);
                let style: *mut i8 = str(cabinet_setting(p, o, c"doorStyle".as_ptr().cast_mut()));
                let finish0: *mut i8 = cabinet_material(p, o, c"door".as_ptr().cast_mut());
                let mut legacy: [i8; 320] = [0; 320];
                snprintf(
                    &raw mut legacy as *mut i8,
                    size_of::<[i8; 320]>(),
                    c"cabinet-%s-%s".as_ptr().cast_mut(),
                    if (*(&raw mut label as *mut i8) as i32) != 0 {
                        (&raw mut label as *mut i8)
                    } else {
                        c.type_
                    },
                    c.type_,
                );
                snprintf(
                    &raw mut code as *mut i8,
                    size_of::<[i8; 512]>(),
                    c"cabinet-%s".as_ptr().cast_mut(),
                    &raw mut label as *mut i8,
                );
                {
                    let mut q: *mut i8 = &raw mut code as *mut i8;
                    while (*q) != 0 {
                        (*q) = tolower((*q as u8) as i32) as i8;
                        q = q.add(1);
                    }
                }
                let style_name: *mut i8 = if strcmp(style, c"raised".as_ptr().cast_mut()) == 0 {
                    c"Raised panel".as_ptr().cast_mut()
                } else {
                    (if strcmp(style, c"slab".as_ptr().cast_mut()) == 0 {
                        c"Slab".as_ptr().cast_mut()
                    } else {
                        (if strcmp(style, c"glass".as_ptr().cast_mut()) == 0 {
                            c"Glass".as_ptr().cast_mut()
                        } else {
                            (if strcmp(style, c"open".as_ptr().cast_mut()) == 0 {
                                c"Open".as_ptr().cast_mut()
                            } else {
                                c"Shaker".as_ptr().cast_mut()
                            })
                        })
                    })
                };
                let finish_label: *mut i8 = value(
                    material_def(app.lib, p, finish0),
                    c"name".as_ptr().cast_mut(),
                    finish0,
                );
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 512]>(),
                    c"%s%s%s, %s, %s".as_ptr().cast_mut(),
                    &raw mut label as *mut i8,
                    if (*(&raw mut label as *mut i8) as i32) != 0 {
                        c" - ".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    text(c.kind, c"typeLabel".as_ptr().cast_mut()),
                    style_name,
                    finish_label,
                );
                let entry: *mut Json = quantity(
                    rows,
                    c"Cabinets".as_ptr().cast_mut(),
                    if (*(&raw mut label as *mut i8) as i32) != 0 {
                        (&raw mut code as *mut i8)
                    } else {
                        (&raw mut legacy as *mut i8)
                    },
                    &raw mut name as *mut i8,
                    c"ea".as_ptr().cast_mut(),
                    1.0f64,
                );
                if !entry.is_null() {
                    setstr(entry, c"code".as_ptr().cast_mut(), &raw mut code as *mut i8);
                    cost_alias(entry, &raw mut legacy as *mut i8);
                    cost_ref(entry, o);
                    if get(entry, c"unitCost".as_ptr().cast_mut()).is_null() {
                        rate(entry, cabinet_price(c));
                    }
                }
                let hw: *mut i8 = str(cabinet_setting(p, o, c"hardware".as_ptr().cast_mut()));
                if !(strcmp(hw, c"none".as_ptr().cast_mut()) == 0) {
                    let mut count0: i32 = 0;
                    let mut n: i32 = 0;
                    let faces: *mut CabinetFace = all_cabinet_faces(p, c, &raw mut count0);
                    {
                        let mut j: i32 = 0;
                        while j < count0 {
                            {
                                let f: CabinetFace = *faces.offset(j as isize);
                                if strcmp(f.kind, c"door".as_ptr().cast_mut()) == 0 {
                                    n += 1;
                                } else if strcmp(f.kind, c"drawer".as_ptr().cast_mut()) == 0 {
                                    n += if strcmp(hw, c"knob".as_ptr().cast_mut()) == 0
                                        && dist(f.a, f.b) > 24.0f64
                                    {
                                        2
                                    } else {
                                        1
                                    };
                                }
                            }
                            j += 1;
                        }
                    }
                    free(faces as *mut c_void);
                    let mat: *mut i8 = cabinet_material(p, o, c"hardware".as_ptr().cast_mut());
                    snprintf(
                        &raw mut code as *mut i8,
                        size_of::<[i8; 512]>(),
                        c"cabinet-hw-%s-%s".as_ptr().cast_mut(),
                        hw,
                        mat,
                    );
                    snprintf(
                        &raw mut name as *mut i8,
                        size_of::<[i8; 512]>(),
                        c"Cabinet %s, %s".as_ptr().cast_mut(),
                        hw,
                        mat,
                    );
                    if n != 0 {
                        rate(
                            quantity(
                                rows,
                                c"Hardware".as_ptr().cast_mut(),
                                &raw mut code as *mut i8,
                                &raw mut name as *mut i8,
                                c"ea".as_ptr().cast_mut(),
                                n as f64,
                            ),
                            (if strcmp(hw, c"knob".as_ptr().cast_mut()) == 0 {
                                6
                            } else {
                                (if strcmp(hw, c"cup".as_ptr().cast_mut()) == 0 {
                                    8
                                } else {
                                    9
                                })
                            }) as f64,
                        );
                    }
                }
                let mut bs: [Basin; 2] = [zeroed::<Basin>(); 2];
                let count0: i32 = cabinet_basins(c, &raw mut bs as *mut Basin);
                if count0 != 0
                    && ((*(&raw mut bs as *mut Basin).offset(0isize)).cooktop as i32) != 0
                {
                    rate(
                        quantity(
                            rows,
                            c"Appliance".as_ptr().cast_mut(),
                            c"cooktop-30".as_ptr().cast_mut(),
                            c"Island cooktop".as_ptr().cast_mut(),
                            c"ea".as_ptr().cast_mut(),
                            1.0f64,
                        ),
                        1100.0f64,
                    );
                } else if count0 != 0 {
                    let type_: *mut i8 = if (c.vanity as i32) != 0 {
                        (if ((*(&raw mut bs as *mut Basin).offset(0isize)).vessel as i32) != 0 {
                            c"Vessel".as_ptr().cast_mut()
                        } else {
                            (if ((*(&raw mut bs as *mut Basin).offset(0isize)).oval as i32) != 0 {
                                c"Undermount".as_ptr().cast_mut()
                            } else {
                                c"Integrated".as_ptr().cast_mut()
                            })
                        })
                    } else {
                        (if ((*(&raw mut bs as *mut Basin).offset(0isize)).apron as i32) != 0 {
                            c"Farmhouse".as_ptr().cast_mut()
                        } else {
                            (if count0 == 2 {
                                c"Double bowl".as_ptr().cast_mut()
                            } else {
                                (if (is(
                                    c.props,
                                    c"sink".as_ptr().cast_mut(),
                                    c"drop-in".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                {
                                    c"Drop-in".as_ptr().cast_mut()
                                } else {
                                    c"Undermount".as_ptr().cast_mut()
                                })
                            })
                        })
                    };
                    let kind: *mut i8 = if (c.vanity as i32) != 0 {
                        c"vanity".as_ptr().cast_mut()
                    } else {
                        c"kitchen".as_ptr().cast_mut()
                    };
                    let variant: *mut i8 = if (c.vanity as i32) != 0 {
                        (if ((*(&raw mut bs as *mut Basin).offset(0isize)).vessel as i32) != 0 {
                            c"vessel".as_ptr().cast_mut()
                        } else {
                            (if ((*(&raw mut bs as *mut Basin).offset(0isize)).oval as i32) != 0 {
                                c"undermount".as_ptr().cast_mut()
                            } else {
                                c"integrated".as_ptr().cast_mut()
                            })
                        })
                    } else {
                        (if ((*(&raw mut bs as *mut Basin).offset(0isize)).apron as i32) != 0 {
                            c"farmhouse".as_ptr().cast_mut()
                        } else {
                            (if count0 == 2 {
                                c"double".as_ptr().cast_mut()
                            } else {
                                (if (is(
                                    c.props,
                                    c"sink".as_ptr().cast_mut(),
                                    c"single".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                    || (is(
                                        c.props,
                                        c"sink".as_ptr().cast_mut(),
                                        c"drop-in".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0
                                {
                                    c"single".as_ptr().cast_mut()
                                } else {
                                    c"undermount".as_ptr().cast_mut()
                                })
                            })
                        })
                    };
                    snprintf(
                        &raw mut legacy as *mut i8,
                        size_of::<[i8; 320]>(),
                        c"sink-%s-%s".as_ptr().cast_mut(),
                        kind,
                        type_,
                    );
                    snprintf(
                        &raw mut code as *mut i8,
                        size_of::<[i8; 512]>(),
                        c"sink-%s-%s".as_ptr().cast_mut(),
                        kind,
                        variant,
                    );
                    let desc: *mut i8 = if (c.vanity as i32) != 0 {
                        (if ((*(&raw mut bs as *mut Basin).offset(0isize)).vessel as i32) != 0 {
                            c"Vessel lavatory sink".as_ptr().cast_mut()
                        } else {
                            (if ((*(&raw mut bs as *mut Basin).offset(0isize)).oval as i32) != 0 {
                                c"Undermount lavatory sink".as_ptr().cast_mut()
                            } else {
                                c"Integrated vanity top bowl".as_ptr().cast_mut()
                            })
                        })
                    } else {
                        (if ((*(&raw mut bs as *mut Basin).offset(0isize)).apron as i32) != 0 {
                            c"Farmhouse (apron) sink".as_ptr().cast_mut()
                        } else {
                            (if count0 == 2 {
                                c"Double bowl kitchen sink".as_ptr().cast_mut()
                            } else {
                                (if strcmp(variant, c"single".as_ptr().cast_mut()) == 0 {
                                    c"Drop-in kitchen sink".as_ptr().cast_mut()
                                } else {
                                    c"Undermount kitchen sink".as_ptr().cast_mut()
                                })
                            })
                        })
                    };
                    let bowl: *mut Json = quantity(
                        rows,
                        c"Fixtures".as_ptr().cast_mut(),
                        &raw mut code as *mut i8,
                        desc,
                        c"ea".as_ptr().cast_mut(),
                        (if (c.vanity as i32) != 0 { count0 } else { 1 }) as f64,
                    );
                    rate(
                        bowl,
                        (if (c.vanity as i32) != 0 {
                            140
                        } else {
                            (if ((*(&raw mut bs as *mut Basin).offset(0isize)).apron as i32) != 0 {
                                650
                            } else {
                                320
                            })
                        }) as f64,
                    );
                    cost_alias(bowl, &raw mut legacy as *mut i8);
                    cost_ref(bowl, o);
                    if (*(&raw mut bs as *mut Basin).offset(0isize)).show_faucet {
                        rate(
                            quantity(
                                rows,
                                c"Fixtures".as_ptr().cast_mut(),
                                if (c.vanity as i32) != 0 {
                                    c"faucet-vanity".as_ptr().cast_mut()
                                } else {
                                    c"faucet-kitchen".as_ptr().cast_mut()
                                },
                                if (c.vanity as i32) != 0 {
                                    c"Lavatory faucet".as_ptr().cast_mut()
                                } else {
                                    c"Kitchen faucet".as_ptr().cast_mut()
                                },
                                c"ea".as_ptr().cast_mut(),
                                (if (c.vanity as i32) != 0 { count0 } else { 1 }) as f64,
                            ),
                            (if (c.vanity as i32) != 0 { 160 } else { 260 }) as f64,
                        );
                    }
                }
                if strcmp(c.type_, c"oven".as_ptr().cast_mut()) == 0 {
                    rate(
                        quantity(
                            rows,
                            c"Appliance".as_ptr().cast_mut(),
                            c"wall-oven-double".as_ptr().cast_mut(),
                            c"Double wall oven".as_ptr().cast_mut(),
                            c"ea".as_ptr().cast_mut(),
                            1.0f64,
                        ),
                        2800.0f64,
                    );
                }
                if strcmp(c.type_, c"wall-microwave".as_ptr().cast_mut()) == 0
                    && (option(c.props, c"microwave".as_ptr().cast_mut(), true) as i32) != 0
                {
                    rate(
                        quantity(
                            rows,
                            c"Appliance".as_ptr().cast_mut(),
                            c"microwave-otr".as_ptr().cast_mut(),
                            c"Over-the-range microwave".as_ptr().cast_mut(),
                            c"ea".as_ptr().cast_mut(),
                            1.0f64,
                        ),
                        420.0f64,
                    );
                }
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        'cycle4: while j < count(levels) {
            {
                let l: *mut Json = at(levels, j);
                if !level.is_null() && !(strcmp(id(l), level) == 0) {
                    {
                        j += 1;
                        continue 'cycle4;
                    }
                }
                let mut kit: Kitchen = counter_runs(p, l);
                {
                    let mut i: i32 = 0;
                    while i < kit.n {
                        {
                            let t: Counter = *kit.tops.offset(i as isize);
                            let m: *mut i8 = t.material;
                            let mut area: f64 = t.area;
                            let edges: i32 = count(t.outline);
                            {
                                let mut x: i32 = 0;
                                while !t.waterfall.is_null() && x < edges {
                                    if *t.waterfall.offset(x as isize) {
                                        area += dist(
                                            xy(at(t.outline, x)),
                                            xy(at(t.outline, (x + 1) % edges)),
                                        ) * t.bottom;
                                    }
                                    x += 1;
                                }
                            }
                            let custom: bool = cabinet_type(t.owner).is_null();
                            snprintf(
                                &raw mut code as *mut i8,
                                size_of::<[i8; 512]>(),
                                if (custom as i32) != 0 {
                                    c"countertop-custom-%s".as_ptr().cast_mut()
                                } else {
                                    c"countertop-%s".as_ptr().cast_mut()
                                },
                                m,
                            );
                            snprintf(
                                &raw mut name as *mut i8,
                                size_of::<[i8; 512]>(),
                                c"%sountertop, %s".as_ptr().cast_mut(),
                                if (custom as i32) != 0 {
                                    c"Custom c".as_ptr().cast_mut()
                                } else {
                                    c"C".as_ptr().cast_mut()
                                },
                                value(material_def(app.lib, p, m), c"name".as_ptr().cast_mut(), m),
                            );
                            let row: *mut Json = quantity(
                                rows,
                                c"Countertops".as_ptr().cast_mut(),
                                &raw mut code as *mut i8,
                                &raw mut name as *mut i8,
                                c"sf".as_ptr().cast_mut(),
                                area / 144.0f64,
                            );
                            rate(
                                row,
                                if (custom as i32) != 0 {
                                    75.0f64
                                } else {
                                    counter_price(m)
                                },
                            );
                            cost_ref(row, t.owner);
                            if custom {
                                snprintf(
                                    &raw mut code as *mut i8,
                                    size_of::<[i8; 512]>(),
                                    c"countertop-%s".as_ptr().cast_mut(),
                                    m,
                                );
                                cost_alias(row, &raw mut code as *mut i8);
                            }
                        }
                        i += 1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    while i < kit.ns {
                        {
                            let sp: Splash = *kit.splash.offset(i as isize);
                            let m: *mut i8 = sp.material;
                            let custom: bool = cabinet_type(sp.owner).is_null();
                            snprintf(
                                &raw mut code as *mut i8,
                                size_of::<[i8; 512]>(),
                                if (custom as i32) != 0 {
                                    c"backsplash-custom-%s".as_ptr().cast_mut()
                                } else {
                                    c"backsplash-%s".as_ptr().cast_mut()
                                },
                                m,
                            );
                            snprintf(
                                &raw mut name as *mut i8,
                                size_of::<[i8; 512]>(),
                                c"%sacksplash, %s".as_ptr().cast_mut(),
                                if (custom as i32) != 0 {
                                    c"Custom b".as_ptr().cast_mut()
                                } else {
                                    c"B".as_ptr().cast_mut()
                                },
                                value(material_def(app.lib, p, m), c"name".as_ptr().cast_mut(), m),
                            );
                            let row: *mut Json = quantity(
                                rows,
                                c"Countertops".as_ptr().cast_mut(),
                                &raw mut code as *mut i8,
                                &raw mut name as *mut i8,
                                c"sf".as_ptr().cast_mut(),
                                ((sp.top - sp.bottom) * dist(sp.a, sp.b)) / 144.0f64,
                            );
                            rate(
                                row,
                                if !custom
                                    && strncmp(m, c"counter-".as_ptr().cast_mut(), 8usize) == 0
                                {
                                    counter_price(m)
                                } else {
                                    22.0f64
                                },
                            );
                            cost_ref(row, sp.owner);
                            if custom {
                                snprintf(
                                    &raw mut code as *mut i8,
                                    size_of::<[i8; 512]>(),
                                    c"backsplash-%s".as_ptr().cast_mut(),
                                    m,
                                );
                                cost_alias(row, &raw mut code as *mut i8);
                            }
                        }
                        i += 1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    while i < kit.nf {
                        {
                            let owner: *mut Json = (*kit.fill.offset(i as isize)).owner;
                            let box_: Cabinet = cabinet(p, owner);
                            let family: *mut i8 = if (box_.wall as i32) != 0 {
                                c"wall".as_ptr().cast_mut()
                            } else {
                                (if strcmp(box_.family, c"tall".as_ptr().cast_mut()) == 0 {
                                    c"tall".as_ptr().cast_mut()
                                } else {
                                    c"base".as_ptr().cast_mut()
                                })
                            };
                            snprintf(
                                &raw mut code as *mut i8,
                                size_of::<[i8; 512]>(),
                                c"cabinet-filler-%s".as_ptr().cast_mut(),
                                family,
                            );
                            snprintf(
                                &raw mut name as *mut i8,
                                size_of::<[i8; 512]>(),
                                c"Cabinet filler (%s, automatic)".as_ptr().cast_mut(),
                                if strcmp(family, c"tall".as_ptr().cast_mut()) == 0 {
                                    c"full height".as_ptr().cast_mut()
                                } else {
                                    family
                                },
                            );
                            let row: *mut Json = quantity(
                                rows,
                                c"Cabinets".as_ptr().cast_mut(),
                                &raw mut code as *mut i8,
                                &raw mut name as *mut i8,
                                c"ea".as_ptr().cast_mut(),
                                1.0f64,
                            );
                            cost_ref(row, owner);
                            rate(row, 45.0f64);
                        }
                        i += 1;
                    }
                }
                free_kitchen(&raw mut kit);
            }
            j += 1;
        }
    }
    {
        let mut k: i32 = 0;
        while k < count(rows) {
            {
                let r: *mut Json = at(rows, k);
                if (is(
                    r,
                    c"category".as_ptr().cast_mut(),
                    c"Countertops".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && (is(r, c"unit".as_ptr().cast_mut(), c"sf".as_ptr().cast_mut()) as i32) != 0
                {
                    setnum(
                        r,
                        c"qty".as_ptr().cast_mut(),
                        round(num(r, c"qty".as_ptr().cast_mut()) * 10.0f64) / 10.0f64,
                    );
                }
            }
            k += 1;
        }
    }
}

unsafe fn landscape_description(p: *mut Json, r: *mut Json) {
    let mut note: [i8; 640] = [0; 640];
    let mut name: [i8; 384] = [0; 384];
    let code: *mut i8 = text(r, c"code".as_ptr().cast_mut());
    let n: i32 = num(r, c"areas".as_ptr().cast_mut()) as i32;
    if n != 0 {
        let mut count0: [i8; 56] = [0; 56];
        snprintf(
            &raw mut count0 as *mut i8,
            size_of::<[i8; 56]>(),
            c"%d area%s".as_ptr().cast_mut(),
            n,
            if n == 1 {
                c"".as_ptr().cast_mut()
            } else {
                c"s".as_ptr().cast_mut()
            },
        );
        if strcmp(code, c"mulch-beds".as_ptr().cast_mut()) == 0 {
            snprintf(
                &raw mut note as *mut i8,
                size_of::<[i8; 640]>(),
                c"%s, %.0f sf, includes 10%% settlement".as_ptr().cast_mut(),
                &raw mut count0 as *mut i8,
                round(num(r, c"area".as_ptr().cast_mut()) / 144.0f64),
            );
        } else if strcmp(code, c"pond-lined".as_ptr().cast_mut()) == 0
            || strcmp(code, c"sod-region".as_ptr().cast_mut()) == 0
        {
            snprintf(
                &raw mut note as *mut i8,
                size_of::<[i8; 640]>(),
                c"%s".as_ptr().cast_mut(),
                &raw mut count0 as *mut i8,
            );
        } else {
            let mat: *mut i8 = text(r, c"surface".as_ptr().cast_mut());
            let mut kinds: [i8; 384] = [
                0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ];
            let mut volume: [i8; 100] = [
                0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ];
            let types: *mut Json = get(r, c"kinds".as_ptr().cast_mut());
            let defs: *mut Json = property(app.lib.data, c"site.paved".as_ptr().cast_mut());
            {
                let mut k: i32 = 0;
                while k < count(types) {
                    {
                        let label: *mut i8 = value(
                            get(defs, (*at(types, k)).key),
                            c"label".as_ptr().cast_mut(),
                            (*at(types, k)).key,
                        );
                        let used: usize = strlen(&raw mut kinds as *mut i8);
                        snprintf(
                            (&raw mut kinds as *mut i8).offset(used as isize),
                            size_of::<[i8; 384]>() - used,
                            c"%s%s".as_ptr().cast_mut(),
                            if used != 0 {
                                c", ".as_ptr().cast_mut()
                            } else {
                                c"".as_ptr().cast_mut()
                            },
                            label,
                        );
                    }
                    k += 1;
                }
            }
            {
                let mut q: *mut i8 = &raw mut kinds as *mut i8;
                while (*q) != 0 {
                    (*q) = tolower((*q as u8) as i32) as i8;
                    q = q.add(1);
                }
            }
            if (prefix(mat, c"concrete".as_ptr().cast_mut()) as i32) != 0
                || strcmp(mat, c"gravel".as_ptr().cast_mut()) == 0
                || strcmp(mat, c"asphalt".as_ptr().cast_mut()) == 0
            {
                let inches: f64 = num(r, c"volume".as_ptr().cast_mut())
                    * (if strcmp(mat, c"gravel".as_ptr().cast_mut()) == 0 {
                        1.1f64
                    } else {
                        1.05f64
                    });
                let metric: bool = units(p) >= MM;
                snprintf(
                    &raw mut volume as *mut i8,
                    size_of::<[i8; 100]>(),
                    c", about %.2f %s".as_ptr().cast_mut(),
                    if (metric as i32) != 0 {
                        (inches * pow(0.0254f64, 3.0f64))
                    } else {
                        (inches / 46656.0f64)
                    },
                    if (metric as i32) != 0 {
                        c"m\xc2\xb3".as_ptr().cast_mut()
                    } else {
                        c"cu yd".as_ptr().cast_mut()
                    },
                );
            }
            snprintf(
                &raw mut note as *mut i8,
                size_of::<[i8; 640]>(),
                c"%s, %s%s".as_ptr().cast_mut(),
                &raw mut count0 as *mut i8,
                &raw mut kinds as *mut i8,
                &raw mut volume as *mut i8,
            );
        }
        setstr(r, c"notes".as_ptr().cast_mut(), &raw mut note as *mut i8);
        unset(r, c"areas".as_ptr().cast_mut());
        unset(r, c"surface".as_ptr().cast_mut());
        unset(r, c"kinds".as_ptr().cast_mut());
        unset(r, c"area".as_ptr().cast_mut());
        unset(r, c"volume".as_ptr().cast_mut());
    } else if !get(r, c"posts".as_ptr().cast_mut()).is_null() {
        snprintf(
            &raw mut note as *mut i8,
            size_of::<[i8; 640]>(),
            c"%.0f posts included".as_ptr().cast_mut(),
            num(r, c"posts".as_ptr().cast_mut()),
        );
        setstr(r, c"notes".as_ptr().cast_mut(), &raw mut note as *mut i8);
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 384]>(),
            c"Fence, %s, %.0f\" high (installed)".as_ptr().cast_mut(),
            text(r, c"style".as_ptr().cast_mut()),
            round(num(r, c"height".as_ptr().cast_mut())),
        );
        setstr(
            r,
            c"description".as_ptr().cast_mut(),
            &raw mut name as *mut i8,
        );
        unset(r, c"style".as_ptr().cast_mut());
        unset(r, c"height".as_ptr().cast_mut());
    } else if !get(r, c"run".as_ptr().cast_mut()).is_null() {
        snprintf(
            &raw mut note as *mut i8,
            size_of::<[i8; 640]>(),
            c"%g lf".as_ptr().cast_mut(),
            round((num(r, c"run".as_ptr().cast_mut()) * 100.0f64) / 12.0f64) / 100.0f64,
        );
        setstr(r, c"notes".as_ptr().cast_mut(), &raw mut note as *mut i8);
        unset(r, c"run".as_ptr().cast_mut());
    }
    if !get(r, c"unitCost".as_ptr().cast_mut()).is_null() {
        setnum(r, c"labor".as_ptr().cast_mut(), 0.0f64);
    }
    setnum(
        r,
        c"qty".as_ptr().cast_mut(),
        round(num(r, c"qty".as_ptr().cast_mut()) * 100.0f64) / 100.0f64,
    );
}

unsafe fn selected_landscape(p: *mut Json, rows: *mut Json, scope: *mut Json) {
    let paved: *mut Json = get(p, c"paved".as_ptr().cast_mut());
    let fences: *mut Json = get(p, c"fences".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"terrainWalls".as_ptr().cast_mut());
    let t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    let refs: *mut Json = get(scope, c"refs".as_ptr().cast_mut());
    let mut terrain: bool = scope.is_null();
    {
        let mut i: i32 = 0;
        while i < count(refs) {
            if is(
                at(refs, i),
                c"type".as_ptr().cast_mut(),
                c"terrain".as_ptr().cast_mut(),
            ) {
                terrain = true;
            }
            i += 1;
        }
    }
    terrain = (terrain as i32) != 0 && !t.is_null() && (*t).kind == OBJECT;
    let cat: *mut i8 = c"Landscaping".as_ptr().cast_mut();
    let mut name: [i8; 256] = [0; 256];
    let mut code: [i8; 256] = [0; 256];
    let mut covered: f64 = 0.0f64;
    let start: i32 = count(rows);
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(paved) {
            {
                let o: *mut Json = at(paved, i);
                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                let selected: bool = includes_item(scope, o);
                if !selected && !terrain {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let ring: *mut Json = site_polygon(o);
                let area: f64 = polygon_area(ring);
                let sf: f64 = area / 144.0f64;
                drop(ring);
                if terrain {
                    let mut within: bool = count(get(t, c"perimeter".as_ptr().cast_mut())) < 3;
                    {
                        let mut j: i32 = 0;
                        'cycle3: while j < count(pts) {
                            if in_outline(get(t, c"perimeter".as_ptr().cast_mut()), xy(at(pts, j)))
                            {
                                within = true;
                                break 'cycle3;
                            }
                            j += 1;
                        }
                    }
                    if within {
                        covered += area;
                    }
                }
                if !selected {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let volume: f64 = area * number(o, c"thickness".as_ptr().cast_mut(), 3.0f64);
                let mat: *mut i8 = site_surface(p, o);
                let mut r: *mut Json = null_mut::<Json>();
                if (is(o, c"kind".as_ptr().cast_mut(), c"pond".as_ptr().cast_mut()) as i32) != 0
                    || strcmp(mat, c"water".as_ptr().cast_mut()) == 0
                {
                    r = quantity(
                        rows,
                        cat,
                        c"pond-lined".as_ptr().cast_mut(),
                        c"Pond, excavated and lined".as_ptr().cast_mut(),
                        c"sf".as_ptr().cast_mut(),
                        sf,
                    );
                    rate(r, 14.0f64);
                } else if (is(o, c"kind".as_ptr().cast_mut(), c"grass".as_ptr().cast_mut()) as i32)
                    != 0
                    || strcmp(mat, c"ground-grass".as_ptr().cast_mut()) == 0
                {
                    r = quantity(
                        rows,
                        cat,
                        c"sod-region".as_ptr().cast_mut(),
                        c"Sod (grass regions)".as_ptr().cast_mut(),
                        c"sf".as_ptr().cast_mut(),
                        sf,
                    );
                } else if strcmp(mat, c"mulch".as_ptr().cast_mut()) == 0 {
                    r = quantity(
                        rows,
                        cat,
                        c"mulch-beds".as_ptr().cast_mut(),
                        c"Mulch (garden beds and paths)".as_ptr().cast_mut(),
                        c"cy".as_ptr().cast_mut(),
                        (volume * 1.1f64) / 46656.0f64,
                    );
                } else {
                    let cost: f64 = if strcmp(mat, c"concrete-broom".as_ptr().cast_mut()) == 0 {
                        8.5f64
                    } else {
                        (if strcmp(mat, c"concrete-stamped".as_ptr().cast_mut()) == 0 {
                            14.0f64
                        } else {
                            (if strcmp(mat, c"asphalt".as_ptr().cast_mut()) == 0 {
                                5.0f64
                            } else {
                                (if strcmp(mat, c"pavers-brick".as_ptr().cast_mut()) == 0 {
                                    20.0f64
                                } else {
                                    (if strcmp(mat, c"pavers-gray".as_ptr().cast_mut()) == 0 {
                                        17.0f64
                                    } else {
                                        (if strcmp(mat, c"gravel".as_ptr().cast_mut()) == 0 {
                                            2.5f64
                                        } else {
                                            (if strcmp(mat, c"flagstone".as_ptr().cast_mut()) == 0 {
                                                24.0f64
                                            } else {
                                                (if strcmp(mat, c"sand".as_ptr().cast_mut()) == 0 {
                                                    2.0f64
                                                } else {
                                                    (if strcmp(mat, c"dirt".as_ptr().cast_mut())
                                                        == 0
                                                    {
                                                        1.5f64
                                                    } else {
                                                        8.0f64
                                                    })
                                                })
                                            })
                                        })
                                    })
                                })
                            })
                        })
                    };
                    let label: *mut i8 = value(
                        find_id(
                            property(app.lib.data, c"site.materials".as_ptr().cast_mut()),
                            mat,
                        ),
                        c"label".as_ptr().cast_mut(),
                        mat,
                    );
                    snprintf(
                        &raw mut name as *mut i8,
                        size_of::<[i8; 256]>(),
                        c"%s paving (installed)".as_ptr().cast_mut(),
                        label,
                    );
                    snprintf(
                        &raw mut code as *mut i8,
                        size_of::<[i8; 256]>(),
                        c"paving-%s".as_ptr().cast_mut(),
                        mat,
                    );
                    r = quantity(
                        rows,
                        cat,
                        &raw mut code as *mut i8,
                        &raw mut name as *mut i8,
                        c"sf".as_ptr().cast_mut(),
                        sf,
                    );
                    rate(r, cost);
                }
                if !r.is_null() {
                    cost_ref(r, o);
                    setnum(
                        r,
                        c"areas".as_ptr().cast_mut(),
                        num(r, c"areas".as_ptr().cast_mut()) + 1.0f64,
                    );
                    setnum(
                        r,
                        c"area".as_ptr().cast_mut(),
                        num(r, c"area".as_ptr().cast_mut()) + area,
                    );
                    setnum(
                        r,
                        c"volume".as_ptr().cast_mut(),
                        num(r, c"volume".as_ptr().cast_mut()) + volume,
                    );
                    setstr(r, c"surface".as_ptr().cast_mut(), mat);
                    setbool(
                        ensure(r, c"kinds".as_ptr().cast_mut(), OBJECT),
                        text(o, c"kind".as_ptr().cast_mut()),
                        true,
                    );
                }
                if (is(o, c"shape".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0
                    && (flag(o, c"curb".as_ptr().cast_mut()) as i32) != 0
                {
                    let curb: *mut Json = quantity(
                        rows,
                        cat,
                        c"curb-6".as_ptr().cast_mut(),
                        c"Concrete curb, 6\" (installed)".as_ptr().cast_mut(),
                        c"lf".as_ptr().cast_mut(),
                        (2.0f64 * site_run_length(o)) / 12.0f64,
                    );
                    rate(curb, 22.0f64);
                    cost_ref(curb, o);
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(fences) {
            {
                let o: *mut Json = at(fences, i);
                if !includes_item(scope, o) {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let style: *mut i8 = text(o, c"style".as_ptr().cast_mut());
                let type_: *mut Json = get(
                    property(app.lib.data, c"site.styles".as_ptr().cast_mut()),
                    style,
                );
                let mut f: FenceLayout = fence_layout(o);
                let cost: f64 = (if strcmp(style, c"picket".as_ptr().cast_mut()) == 0 {
                    30
                } else {
                    (if strcmp(style, c"horizontal".as_ptr().cast_mut()) == 0 {
                        55
                    } else {
                        (if strcmp(style, c"split-rail".as_ptr().cast_mut()) == 0 {
                            18
                        } else {
                            (if strcmp(style, c"chain-link".as_ptr().cast_mut()) == 0 {
                                20
                            } else {
                                (if strcmp(style, c"wrought-iron".as_ptr().cast_mut()) == 0 {
                                    60
                                } else {
                                    38
                                })
                            })
                        })
                    })
                }) as f64;
                let mut label: [i8; 112] = [0; 112];
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 112]>(),
                    c"%s".as_ptr().cast_mut(),
                    value(type_, c"label".as_ptr().cast_mut(), style),
                );
                {
                    let mut q: *mut i8 = &raw mut label as *mut i8;
                    while (*q) != 0 {
                        (*q) = tolower((*q as u8) as i32) as i8;
                        q = q.add(1);
                    }
                }
                snprintf(
                    &raw mut code as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"fence-%s".as_ptr().cast_mut(),
                    style,
                );
                let line: *mut Json = quantity(
                    rows,
                    cat,
                    &raw mut code as *mut i8,
                    &raw mut label as *mut i8,
                    c"lf".as_ptr().cast_mut(),
                    f.length / 12.0f64,
                );
                rate(line, cost);
                if !line.is_null() {
                    setnum(
                        line,
                        c"posts".as_ptr().cast_mut(),
                        num(line, c"posts".as_ptr().cast_mut()) + (f.n as f64),
                    );
                    setnum(
                        line,
                        c"height".as_ptr().cast_mut(),
                        fmax(
                            num(line, c"height".as_ptr().cast_mut()),
                            num(o, c"height".as_ptr().cast_mut()),
                        ),
                    );
                    setstr(
                        line,
                        c"style".as_ptr().cast_mut(),
                        &raw mut label as *mut i8,
                    );
                    cost_ref(line, o);
                }
                snprintf(
                    &raw mut code as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"fence-gate-%s".as_ptr().cast_mut(),
                    style,
                );
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"Gate (%s, installed)".as_ptr().cast_mut(),
                    &raw mut label as *mut i8,
                );
                let gate: *mut Json = quantity(
                    rows,
                    cat,
                    &raw mut code as *mut i8,
                    &raw mut name as *mut i8,
                    c"ea".as_ptr().cast_mut(),
                    count(get(o, c"gates".as_ptr().cast_mut())) as f64,
                );
                rate(gate, 350.0f64);
                cost_ref(gate, o);
                free_fence(&raw mut f);
            }
            i += 1;
        }
    }
    let field: *mut TerrainField = (if (terrain as i32) != 0 && count(walls) != 0 {
        terrain_field(p)
    } else {
        null_mut::<TerrainField>()
    });
    {
        let mut i: i32 = 0;
        'cycle6: while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                let selected: bool = includes_item(scope, o);
                let retaining: bool = is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"retaining".as_ptr().cast_mut(),
                );
                if !selected && !((terrain as i32) != 0 && (retaining as i32) != 0) {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                let run: f64 = site_run_length(o);
                let mut r: *mut Json = null_mut::<Json>();
                if is(o, c"kind".as_ptr().cast_mut(), c"curb".as_ptr().cast_mut()) {
                    r = quantity(
                        rows,
                        cat,
                        c"curb-landscape".as_ptr().cast_mut(),
                        c"Landscape curb, concrete (installed)".as_ptr().cast_mut(),
                        c"lf".as_ptr().cast_mut(),
                        run / 12.0f64,
                    );
                    rate(r, 18.0f64);
                } else {
                    let mut sf: f64 =
                        terrain_wall(null_mut::<Scene>(), field, o, grade_height(p)) / 144.0f64;
                    if !selected {
                        sf = round(sf * 100.0f64) / 100.0f64
                            - round(
                                (terrain_wall(
                                    null_mut::<Scene>(),
                                    null_mut::<TerrainField>(),
                                    o,
                                    grade_height(p),
                                ) / 144.0f64)
                                    * 100.0f64,
                            ) / 100.0f64;
                    }
                    if retaining {
                        r = quantity(
                            rows,
                            cat,
                            c"retaining-wall".as_ptr().cast_mut(),
                            c"Retaining wall".as_ptr().cast_mut(),
                            c"sf".as_ptr().cast_mut(),
                            sf,
                        );
                    } else {
                        r = quantity(
                            rows,
                            cat,
                            c"terrain-wall".as_ptr().cast_mut(),
                            c"Terrain Wall, concrete (installed)".as_ptr().cast_mut(),
                            c"sf".as_ptr().cast_mut(),
                            sf,
                        );
                        rate(r, 32.0f64);
                    }
                    if !r.is_null() {
                        setnum(
                            r,
                            c"run".as_ptr().cast_mut(),
                            num(r, c"run".as_ptr().cast_mut()) + run,
                        );
                    }
                }
                cost_ref(r, o);
            }
            i += 1;
        }
    }
    terrain_free(field);
    if terrain {
        let b: Bounds = site_bounds(p);
        let wh: V = sub(b.hi, b.lo);
        let mut area: f64 = if count(get(t, c"perimeter".as_ptr().cast_mut())) >= 3 {
            polygon_area(get(t, c"perimeter".as_ptr().cast_mut()))
        } else {
            (wh.x * wh.y)
        };
        let loops: *mut Json = site_footprints(p);
        {
            let mut i: i32 = 0;
            while i < count(loops) {
                area -= polygon_area(at(loops, i));
                i += 1;
            }
        }
        drop(loops);
        rate(
            quantity(
                rows,
                cat,
                c"grading-rough".as_ptr().cast_mut(),
                c"Rough grading".as_ptr().cast_mut(),
                c"sf".as_ptr().cast_mut(),
                area / 144.0f64,
            ),
            0.6f64,
        );
        let soil: *mut Json = quantity(
            rows,
            cat,
            c"topsoil-4in".as_ptr().cast_mut(),
            c"Topsoil, 4\"".as_ptr().cast_mut(),
            c"cy".as_ptr().cast_mut(),
            ((area - covered) * 4.0f64 * 1.1f64) / 46656.0f64,
        );
        if !soil.is_null() {
            setstr(
                soil,
                c"notes".as_ptr().cast_mut(),
                c"Includes 10% settlement".as_ptr().cast_mut(),
            );
        }
        quantity(
            rows,
            cat,
            c"lawn-sod".as_ptr().cast_mut(),
            c"Sod / seeded lawn".as_ptr().cast_mut(),
            c"sf".as_ptr().cast_mut(),
            (area - covered) / 144.0f64,
        );
    }
    {
        let mut i: i32 = count(rows) - 1;
        while i >= start {
            {
                landscape_description(p, at(rows, i));
                if num(at(rows, i), c"qty".as_ptr().cast_mut()) <= 0.0f64 {
                    remove_at(rows, i);
                }
            }
            i -= 1;
        }
    }
}

unsafe fn run_cost(p: *mut Json, rows: *mut Json, o: *mut Json, tees: i32) {
    let info: *mut Json = run_info(o);
    let mat: *mut Json = run_material(o);
    let duct: bool = is(
        info,
        c"family".as_ptr().cast_mut(),
        c"duct".as_ptr().cast_mut(),
    );
    let rect: bool = (duct as i32) != 0
        && (is(o, c"shape".as_ptr().cast_mut(), c"rect".as_ptr().cast_mut()) as i32) != 0
        && !is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"flex-duct".as_ptr().cast_mut(),
        );
    let cat: *mut i8 = if (duct as i32) != 0 {
        c"HVAC".as_ptr().cast_mut()
    } else {
        c"Plumbing".as_ptr().cast_mut()
    };
    let material: *mut i8 = text(mat, c"label".as_ptr().cast_mut());
    let size: f64 = num(o, c"size".as_ptr().cast_mut());
    let height: f64 = number(o, c"ductHeight".as_ptr().cast_mut(), 8.0f64);
    if info.is_null() || mat.is_null() || size <= 0.0f64 {
        return;
    }
    let scale: f64 = if (rect as i32) != 0 {
        ((run_width(o) + height) / 14.0f64)
    } else {
        (if (duct as i32) != 0 {
            (size / 6.0f64)
        } else {
            pow(size / 0.5f64, 0.85f64)
        })
    };
    let mut nominal: [i8; 64] = [0; 64];
    let mut display: [i8; 80] = [0; 80];
    let mut name: [i8; 512] = [0; 512];
    let mut raw: [i8; 320] = [0; 320];
    let mut legacy: [i8; 320] = [0; 320];
    let mut code: [i8; 320] = [0; 320];
    let mut fitting: [i8; 384] = [0; 384];
    run_size(o, false, &raw mut display as *mut i8);
    if rect {
        snprintf(
            &raw mut nominal as *mut i8,
            size_of::<[i8; 64]>(),
            c"%.6gx%.6g".as_ptr().cast_mut(),
            run_width(o),
            height,
        );
    } else {
        snprintf(
            &raw mut nominal as *mut i8,
            size_of::<[i8; 64]>(),
            c"%.6g".as_ptr().cast_mut(),
            size,
        );
    }
    if duct {
        snprintf(
            &raw mut raw as *mut i8,
            size_of::<[i8; 320]>(),
            c"duct|%s|%s".as_ptr().cast_mut(),
            id(info),
            &raw mut display as *mut i8,
        );
        cost_code(
            &raw mut code as *mut i8,
            size_of::<[i8; 320]>(),
            &raw mut raw as *mut i8,
        );
        let mut title: [i8; 128] = [0; 128];
        snprintf(
            &raw mut title as *mut i8,
            size_of::<[i8; 128]>(),
            c"%s".as_ptr().cast_mut(),
            text(info, c"title".as_ptr().cast_mut()),
        );
        {
            let mut s: *mut i8 = &raw mut title as *mut i8;
            while (*s) != 0 {
                (*s) = tolower((*s as u8) as i32) as i8;
                s = s.add(1);
            }
        }
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 512]>(),
            c"%s %s (%s)".as_ptr().cast_mut(),
            &raw mut display as *mut i8,
            &raw mut title as *mut i8,
            material,
        );
        snprintf(
            &raw mut legacy as *mut i8,
            size_of::<[i8; 320]>(),
            c"duct-%s-%s-%s".as_ptr().cast_mut(),
            id(info),
            id(mat),
            &raw mut nominal as *mut i8,
        );
    } else {
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 320]>(),
            c"pipe-%s-%s-%s".as_ptr().cast_mut(),
            id(info),
            id(mat),
            &raw mut nominal as *mut i8,
        );
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 512]>(),
            c"%s %s pipe - %s".as_ptr().cast_mut(),
            &raw mut display as *mut i8,
            material,
            text(info, c"label".as_ptr().cast_mut()),
        );
        snprintf(
            &raw mut legacy as *mut i8,
            size_of::<[i8; 320]>(),
            c"pipe-%s-%.4g".as_ptr().cast_mut(),
            id(info),
            size,
        );
    }
    let line: *mut Json = quantity(
        rows,
        cat,
        &raw mut code as *mut i8,
        &raw mut name as *mut i8,
        c"lf".as_ptr().cast_mut(),
        run_length(p, o) / 12.0f64,
    );
    if !line.is_null() {
        setbool(line, c"roundRun".as_ptr().cast_mut(), true);
        cost_alias(line, &raw mut legacy as *mut i8);
        if duct {
            snprintf(
                &raw mut legacy as *mut i8,
                size_of::<[i8; 320]>(),
                c"duct-%s-%.4g".as_ptr().cast_mut(),
                id(info),
                size,
            );
            setstr(
                line,
                c"olderCode".as_ptr().cast_mut(),
                &raw mut legacy as *mut i8,
            );
        }
        cost_ref(line, o);
        rate(
            line,
            round(num(mat, c"costPerFt".as_ptr().cast_mut()) * scale * 100.0f64) / 100.0f64,
        );
    }
    snprintf(
        &raw mut legacy as *mut i8,
        size_of::<[i8; 320]>(),
        c"elbow-%s-%s".as_ptr().cast_mut(),
        id(mat),
        &raw mut nominal as *mut i8,
    );
    if duct {
        snprintf(
            &raw mut fitting as *mut i8,
            size_of::<[i8; 384]>(),
            c"%s-elbow".as_ptr().cast_mut(),
            &raw mut code as *mut i8,
        );
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 512]>(),
            c"%s duct elbow".as_ptr().cast_mut(),
            &raw mut display as *mut i8,
        );
    } else {
        strcpy(&raw mut fitting as *mut i8, &raw mut legacy as *mut i8);
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 512]>(),
            c"%s %s 90\xc2\xb0 elbow - %s".as_ptr().cast_mut(),
            &raw mut display as *mut i8,
            material,
            text(info, c"label".as_ptr().cast_mut()),
        );
    }
    let elbow: *mut Json = quantity(
        rows,
        cat,
        &raw mut fitting as *mut i8,
        &raw mut name as *mut i8,
        c"ea".as_ptr().cast_mut(),
        run_elbows(o) as f64,
    );
    cost_alias(elbow, &raw mut legacy as *mut i8);
    cost_ref(elbow, o);
    rate(
        elbow,
        round(
            (if (duct as i32) != 0 {
                (((if (rect as i32) != 0 { 22 } else { 9 }) as f64) * scale)
            } else {
                (1.6f64 * pow(size / 0.5f64, 1.1f64))
            }) * 100.0f64,
        ) / 100.0f64,
    );
    snprintf(
        &raw mut legacy as *mut i8,
        size_of::<[i8; 320]>(),
        c"tee-%s-%s".as_ptr().cast_mut(),
        id(mat),
        &raw mut nominal as *mut i8,
    );
    if duct {
        snprintf(
            &raw mut raw as *mut i8,
            size_of::<[i8; 320]>(),
            c"duct-tee-%s".as_ptr().cast_mut(),
            &raw mut display as *mut i8,
        );
        cost_code(
            &raw mut fitting as *mut i8,
            size_of::<[i8; 384]>(),
            &raw mut raw as *mut i8,
        );
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 512]>(),
            c"%s duct takeoff / tee".as_ptr().cast_mut(),
            &raw mut display as *mut i8,
        );
    } else {
        strcpy(&raw mut fitting as *mut i8, &raw mut legacy as *mut i8);
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 512]>(),
            c"%s %s tee".as_ptr().cast_mut(),
            &raw mut display as *mut i8,
            material,
        );
    }
    let tee: *mut Json = quantity(
        rows,
        cat,
        &raw mut fitting as *mut i8,
        &raw mut name as *mut i8,
        c"ea".as_ptr().cast_mut(),
        tees as f64,
    );
    cost_alias(tee, &raw mut legacy as *mut i8);
    cost_ref(tee, o);
    rate(
        tee,
        if (duct as i32) != 0 {
            14.0f64
        } else {
            (round(240.0f64 * pow(size / 0.5f64, 1.1f64)) / 100.0f64)
        },
    );
}

unsafe fn other_lines(p: *mut Json, rows: *mut Json, level: *mut i8) {
    let mut groups: [*mut i8; 7] = [
        c"objects".as_ptr().cast_mut(),
        c"roofPlanes".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"mepRuns".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"slabs".as_ptr().cast_mut(),
    ];
    let mut steep: f64 = 0.0f64;
    let mut low: f64 = 0.0f64;
    let mut wrap: f64 = 0.0f64;
    let mut soffit: f64 = 0.0f64;
    let mut gravel: bool = false;
    roof_supplies(p, rows, level);
    cabinet_takeoff(p, rows, level);
    let plants: *mut Json = plant_schedule(p, level, true);
    {
        let mut j: i32 = 0;
        while j < count(plants) {
            {
                let line: *mut Json = at(plants, j);
                let sp: *mut Json = get(
                    get(get(app.lib.data, c"items".as_ptr().cast_mut()), id(line)),
                    c"plant".as_ptr().cast_mut(),
                );
                let mut label: [i8; 384] = [0; 384];
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 384]>(),
                    c"%s (%s)".as_ptr().cast_mut(),
                    text(sp, c"name".as_ptr().cast_mut()),
                    text(sp, c"botanical".as_ptr().cast_mut()),
                );
                let row: *mut Json = quantity(
                    rows,
                    c"Landscaping".as_ptr().cast_mut(),
                    (*line).key,
                    &raw mut label as *mut i8,
                    c"ea".as_ptr().cast_mut(),
                    num(line, c"qty".as_ptr().cast_mut()),
                );
                rate(row, num(line, c"price".as_ptr().cast_mut()));
                if !row.is_null() {
                    setstr(
                        row,
                        c"notes".as_ptr().cast_mut(),
                        text(
                            get(app.lib.data, c"plantTypes".as_ptr().cast_mut()),
                            text(sp, c"type".as_ptr().cast_mut()),
                        ),
                    );
                }
            }
            j += 1;
        }
    }
    drop(plants);
    let junctions: *mut u8 = run_junctions(p, level);
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json = get(p, *(&raw mut groups as *mut *mut i8).offset(k as isize));
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(a) {
                        {
                            let o: *mut Json = at(a, i);
                            if !level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level) {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let mut code: [i8; 256] = [0; 256];
                            let mut name: [i8; 256] = [0; 256];
                            'cases4: {
                                match k {
                                    0 => {
                                        if !cabinet_type(o).is_null() {
                                            break 'cases4;
                                        }
                                        let item: *mut Json = definition(app.lib, o);
                                        let cost: *mut Json =
                                            get(item, c"price".as_ptr().cast_mut());
                                        if !get(item, c"plant".as_ptr().cast_mut()).is_null()
                                            || !get(item, c"electrical".as_ptr().cast_mut())
                                                .is_null()
                                        {
                                            break 'cases4;
                                        }
                                        let cat: *mut i8 =
                                            text(item, c"category".as_ptr().cast_mut());
                                        if !get(item, c"fx".as_ptr().cast_mut()).is_null() {
                                            let fx: *mut Json =
                                                get(item, c"fx".as_ptr().cast_mut());
                                            let category: *mut i8 = if (is(
                                                fx,
                                                c"kind".as_ptr().cast_mut(),
                                                c"Appliance".as_ptr().cast_mut(),
                                            )
                                                as i32)
                                                != 0
                                            {
                                                c"Appliance".as_ptr().cast_mut()
                                            } else {
                                                (if (is(
                                                    fx,
                                                    c"kind".as_ptr().cast_mut(),
                                                    c"Lighting".as_ptr().cast_mut(),
                                                )
                                                    as i32)
                                                    != 0
                                                {
                                                    c"Electrical".as_ptr().cast_mut()
                                                } else {
                                                    c"Fixtures".as_ptr().cast_mut()
                                                })
                                            };
                                            let line: *mut Json = quantity(
                                                rows,
                                                category,
                                                id(item),
                                                text(item, c"name".as_ptr().cast_mut()),
                                                c"ea".as_ptr().cast_mut(),
                                                1.0f64,
                                            );
                                            cost_ref(line, o);
                                            rate(line, num(fx, c"cost".as_ptr().cast_mut()));
                                            if !line.is_null() {
                                                setstr(
                                                    line,
                                                    c"notes".as_ptr().cast_mut(),
                                                    text(fx, c"spec".as_ptr().cast_mut()),
                                                );
                                            }
                                            break 'cases4;
                                        }
                                        if !get(item, c"mep".as_ptr().cast_mut()).is_null() {
                                            equipment_cost(rows, o, item);
                                            break 'cases4;
                                        }
                                        if structure_kind(o) == 2 {
                                            soffit += fmax(
                                                num(o, c"width".as_ptr().cast_mut()),
                                                num(o, c"depth".as_ptr().cast_mut()),
                                            );
                                            break 'cases4;
                                        }
                                        if structure_kind(o) == 1 {
                                            let key: *mut i8 =
                                                text(o, c"catalogId".as_ptr().cast_mut());
                                            let cost0: f64 = (if strcmp(
                                                key,
                                                c"col-square-post".as_ptr().cast_mut(),
                                            ) == 0
                                            {
                                                48
                                            } else {
                                                (if strcmp(key, c"col-round".as_ptr().cast_mut())
                                                    == 0
                                                {
                                                    185
                                                } else {
                                                    (if strcmp(
                                                        key,
                                                        c"col-craftsman".as_ptr().cast_mut(),
                                                    ) == 0
                                                    {
                                                        340
                                                    } else {
                                                        (if strcmp(
                                                            key,
                                                            c"col-tuscan".as_ptr().cast_mut(),
                                                        ) == 0
                                                        {
                                                            420
                                                        } else {
                                                            150
                                                        })
                                                    })
                                                })
                                            })
                                                as f64;
                                            let mut height: [i8; 64] = [0; 64];
                                            plan_length(
                                                &raw mut height as *mut i8,
                                                num(o, c"height".as_ptr().cast_mut()),
                                                p,
                                            );
                                            format_utf8!(
                                                ((&raw mut name) as *mut i8),
                                                size_of::<[i8; 256]>(),
                                                c"%.164s, %s tall".as_ptr().cast_mut(),
                                                value(
                                                    item,
                                                    c"name".as_ptr().cast_mut(),
                                                    c"Column".as_ptr().cast_mut()
                                                ),
                                                ((&raw mut height) as *mut i8)
                                            );
                                            format_utf8!(
                                                ((&raw mut code) as *mut i8),
                                                size_of::<[i8; 256]>(),
                                                c"column-%.204s".as_ptr().cast_mut(),
                                                key
                                            );
                                            rate(
                                                quantity(
                                                    rows,
                                                    c"Structure".as_ptr().cast_mut(),
                                                    &raw mut code as *mut i8,
                                                    &raw mut name as *mut i8,
                                                    c"ea".as_ptr().cast_mut(),
                                                    1.0f64,
                                                ),
                                                cost0,
                                            );
                                            break 'cases4;
                                        }
                                        format_utf8!(
                                            ((&raw mut name) as *mut i8),
                                            size_of::<[i8; 256]>(),
                                            c"%.*s".as_ptr().cast_mut(),
                                            (clamp(
                                                (strcspn(cat, c"/".as_ptr().cast_mut()) as f64),
                                                0.0f64,
                                                240.0f64
                                            ) as i32),
                                            cat
                                        );
                                        if strcmp(
                                            &raw mut name as *mut i8,
                                            c"Shapes".as_ptr().cast_mut(),
                                        ) == 0
                                        {
                                            {
                                                i += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        snprintf(
                                            &raw mut code as *mut i8,
                                            size_of::<[i8; 256]>(),
                                            c"object/%s".as_ptr().cast_mut(),
                                            text(o, c"catalogId".as_ptr().cast_mut()),
                                        );
                                        let r: *mut Json = quantity(
                                            rows,
                                            if (*(&raw mut name as *mut i8) as i32) != 0 {
                                                (&raw mut name as *mut i8)
                                            } else {
                                                c"Objects".as_ptr().cast_mut()
                                            },
                                            &raw mut code as *mut i8,
                                            value(
                                                item,
                                                c"name".as_ptr().cast_mut(),
                                                text(o, c"catalogId".as_ptr().cast_mut()),
                                            ),
                                            c"ea".as_ptr().cast_mut(),
                                            1.0f64,
                                        );
                                        cost_ref(r, o);
                                        if !r.is_null() && !cost.is_null() {
                                            rate(r, num(cost, c"unitCost".as_ptr().cast_mut()));
                                            setnum(
                                                r,
                                                c"labor".as_ptr().cast_mut(),
                                                num(cost, c"labor".as_ptr().cast_mut()),
                                            );
                                        }
                                        break 'cases4;
                                    }
                                    1 => {
                                        let pitch: f64 = num(o, c"pitch".as_ptr().cast_mut());
                                        let sq: f64 = ((roof_footprint_area(o)
                                            * hypot(1.0f64, pitch / 12.0f64))
                                            / 14400.0f64)
                                            * 1.1f64;
                                        if pitch < 2.0f64 {
                                            low += sq;
                                            {
                                                let place = &raw mut gravel;
                                                *place = ((*place as i32)
                                                    | (is(
                                                        o,
                                                        c"material".as_ptr().cast_mut(),
                                                        c"roof-gravel".as_ptr().cast_mut(),
                                                    )
                                                        as i32))
                                                    != 0;
                                                *place
                                            };
                                        } else {
                                            steep += sq;
                                        }
                                        break 'cases4;
                                    }
                                    2 => {
                                        let mut cost: StringerCost = zeroed::<StringerCost>();
                                        let layout: StairLayout = stair_layout(
                                            p,
                                            o,
                                            count_stringers as *mut c_void,
                                            &raw mut cost as *mut c_void,
                                        );
                                        let mut list: RailList = zeroed::<RailList>();
                                        stair_rails(p, o, &raw mut list);
                                        rail_cost(rows, &raw mut list, false);
                                        if layout.risers > 0 {
                                            let n: i32 = if (is(
                                                o,
                                                c"stringers".as_ptr().cast_mut(),
                                                c"center".as_ptr().cast_mut(),
                                            )
                                                as i32)
                                                != 0
                                            {
                                                1
                                            } else {
                                                (if num(o, c"width".as_ptr().cast_mut()) > 30.0f64 {
                                                    3
                                                } else {
                                                    2
                                                })
                                            };
                                            let r: *mut Json = quantity(
                                                rows,
                                                c"Framing".as_ptr().cast_mut(),
                                                c"stair-stringer-2x12".as_ptr().cast_mut(),
                                                c"Stair stringer, 2x12".as_ptr().cast_mut(),
                                                c"ea".as_ptr().cast_mut(),
                                                (n * cost.runs) as f64,
                                            );
                                            if !r.is_null() {
                                                rate(r, 38.0f64);
                                                setnum(
                                                    r,
                                                    c"length".as_ptr().cast_mut(),
                                                    num(r, c"length".as_ptr().cast_mut())
                                                        + (cost.length * (n as f64)) / 12.0f64,
                                                );
                                                let mut note: [i8; 80] = [0; 80];
                                                snprintf(
                                                    &raw mut note as *mut i8,
                                                    size_of::<[i8; 80]>(),
                                                    c"%.1f lf total".as_ptr().cast_mut(),
                                                    num(r, c"length".as_ptr().cast_mut()),
                                                );
                                                setstr(
                                                    r,
                                                    c"notes".as_ptr().cast_mut(),
                                                    &raw mut note as *mut i8,
                                                );
                                            }
                                            if !is(
                                                o,
                                                c"stringers".as_ptr().cast_mut(),
                                                c"center".as_ptr().cast_mut(),
                                            ) && !is(
                                                o,
                                                c"stringers".as_ptr().cast_mut(),
                                                c"open".as_ptr().cast_mut(),
                                            ) {
                                                rate(
                                                    quantity(
                                                        rows,
                                                        c"Interior Trim".as_ptr().cast_mut(),
                                                        c"stair-skirt".as_ptr().cast_mut(),
                                                        c"Stair skirt board".as_ptr().cast_mut(),
                                                        c"lf".as_ptr().cast_mut(),
                                                        cost.length / 6.0f64,
                                                    ),
                                                    6.0f64,
                                                );
                                            }
                                            if !flag(o, c"openRisers".as_ptr().cast_mut()) {
                                                rate(
                                                    quantity(
                                                        rows,
                                                        c"Interior Trim".as_ptr().cast_mut(),
                                                        c"stair-riser".as_ptr().cast_mut(),
                                                        c"Primed stair riser".as_ptr().cast_mut(),
                                                        c"ea".as_ptr().cast_mut(),
                                                        layout.risers as f64,
                                                    ),
                                                    14.0f64,
                                                );
                                            }
                                            rate(
                                                quantity(
                                                    rows,
                                                    c"Interior Trim".as_ptr().cast_mut(),
                                                    c"stair-tread-oak".as_ptr().cast_mut(),
                                                    c"Oak stair tread".as_ptr().cast_mut(),
                                                    c"ea".as_ptr().cast_mut(),
                                                    layout.treads as f64,
                                                ),
                                                48.0f64,
                                            );
                                        }
                                        rate(
                                            quantity(
                                                rows,
                                                c"Framing".as_ptr().cast_mut(),
                                                c"stair-landing-framing".as_ptr().cast_mut(),
                                                c"Stair landing framing".as_ptr().cast_mut(),
                                                c"sf".as_ptr().cast_mut(),
                                                layout.landing_area / 144.0f64,
                                            ),
                                            9.0f64,
                                        );
                                        rate(
                                            quantity(
                                                rows,
                                                c"Framing".as_ptr().cast_mut(),
                                                c"ramp".as_ptr().cast_mut(),
                                                c"Ramp".as_ptr().cast_mut(),
                                                c"sf".as_ptr().cast_mut(),
                                                layout.ramp_area / 144.0f64,
                                            ),
                                            16.0f64,
                                        );
                                        break 'cases4;
                                    }
                                    3 => {
                                        let d: f64 = num(o, c"depth".as_ptr().cast_mut());
                                        let plies: f64 = num(o, c"plies".as_ptr().cast_mut());
                                        let size: i32 = beam_size(o);
                                        let mut price: [f64; 5] =
                                            [0.7f64, 1.05f64, 1.35f64, 1.75f64, 2.4f64];
                                        if size != 0 {
                                            snprintf(
                                                &raw mut code as *mut i8,
                                                size_of::<[i8; 256]>(),
                                                c"beam-%.0f-2x%d".as_ptr().cast_mut(),
                                                plies,
                                                size,
                                            );
                                        } else {
                                            snprintf(
                                                &raw mut code as *mut i8,
                                                size_of::<[i8; 256]>(),
                                                c"beam-%.6gx%.6g".as_ptr().cast_mut(),
                                                num(o, c"width".as_ptr().cast_mut()),
                                                d,
                                            );
                                        }
                                        beam_label(o, false, &raw mut name as *mut i8);
                                        rate(
                                            quantity(
                                                rows,
                                                c"Framing".as_ptr().cast_mut(),
                                                &raw mut code as *mut i8,
                                                &raw mut name as *mut i8,
                                                c"lf".as_ptr().cast_mut(),
                                                ceil(length(vec(o)) / 12.0f64 - 1e-06f64),
                                            ),
                                            if size != 0 {
                                                (plies
                                                    * (*(&raw mut price as *mut f64)
                                                        .offset((size / 2 - 2) as isize)))
                                            } else {
                                                (round(
                                                    num(o, c"width".as_ptr().cast_mut())
                                                        * d
                                                        * 7.5f64,
                                                ) / 100.0f64)
                                            },
                                        );
                                        if is(
                                            o,
                                            c"material".as_ptr().cast_mut(),
                                            c"drywall".as_ptr().cast_mut(),
                                        ) {
                                            wrap += (length(vec(o))
                                                * (num(o, c"width".as_ptr().cast_mut())
                                                    + 2.0f64 * d))
                                                / 144.0f64;
                                        }
                                        break 'cases4;
                                    }
                                    4 => {
                                        run_cost(
                                            p,
                                            rows,
                                            o,
                                            tee_count(*junctions.offset(i as isize)),
                                        );
                                    }
                                    5 => {
                                        deck_cost(
                                            p,
                                            rows,
                                            deck_layout(p, o, null_mut::<Faces>(), -1i32),
                                        );
                                    }
                                    6 => {
                                        base_cost(
                                            rows,
                                            o,
                                            c"concrete-slab-custom".as_ptr().cast_mut(),
                                            c"Concrete, slabs and slab footings"
                                                .as_ptr()
                                                .cast_mut(),
                                            c"cy".as_ptr().cast_mut(),
                                            slab_volume(p, o) / 46656.0f64,
                                            150.0f64,
                                        );
                                    }
                                    _ => {}
                                }
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    free(junctions as *mut c_void);
    {
        let mut k: i32 = 0;
        while k < count(rows) {
            {
                let r: *mut Json = at(rows, k);
                if flag(r, c"roundRun".as_ptr().cast_mut()) {
                    setnum(
                        r,
                        c"qty".as_ptr().cast_mut(),
                        ceil(num(r, c"qty".as_ptr().cast_mut()) * 10.0f64 - 1e-09f64) / 10.0f64,
                    );
                    unset(r, c"roundRun".as_ptr().cast_mut());
                }
            }
            k += 1;
        }
    }
    rate(
        quantity(
            rows,
            c"Drywall".as_ptr().cast_mut(),
            c"drywall-beam-wrap".as_ptr().cast_mut(),
            c"Drywall wrap on beams".as_ptr().cast_mut(),
            c"sf".as_ptr().cast_mut(),
            ceil(wrap),
        ),
        2.6f64,
    );
    rate(
        quantity(
            rows,
            c"Drywall".as_ptr().cast_mut(),
            c"soffit-drywall".as_ptr().cast_mut(),
            c"Framed drywall soffit".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            ceil(soffit / 12.0f64),
        ),
        24.0f64,
    );
    rate(
        quantity(
            rows,
            c"Roofing".as_ptr().cast_mut(),
            c"roofing-sq".as_ptr().cast_mut(),
            c"Roofing incl. 10% waste".as_ptr().cast_mut(),
            c"sq".as_ptr().cast_mut(),
            round((ceil(steep * 3.0f64 - 1e-07f64) * 100.0f64) / 3.0f64) / 100.0f64,
        ),
        135.0f64,
    );
    rate(
        quantity(
            rows,
            c"Roofing".as_ptr().cast_mut(),
            c"roof-underlayment-sq".as_ptr().cast_mut(),
            c"Synthetic underlayment incl. 10% waste"
                .as_ptr()
                .cast_mut(),
            c"sq".as_ptr().cast_mut(),
            round((ceil(steep * 3.0f64 - 1e-07f64) * 100.0f64) / 3.0f64) / 100.0f64,
        ),
        28.0f64,
    );
    rate(
        quantity(
            rows,
            c"Roofing".as_ptr().cast_mut(),
            c"roofing-low-slope-sq".as_ptr().cast_mut(),
            if (gravel as i32) != 0 {
                c"Built-up gravel roofing incl. 10% waste"
                    .as_ptr()
                    .cast_mut()
            } else {
                c"Low slope roofing incl. 10% waste".as_ptr().cast_mut()
            },
            c"sq".as_ptr().cast_mut(),
            round((ceil(low * 3.0f64 - 1e-07f64) * 100.0f64) / 3.0f64) / 100.0f64,
        ),
        (if (gravel as i32) != 0 { 260 } else { 190 }) as f64,
    );
}

#[no_mangle]
pub unsafe extern "C" fn line_amounts(r: *mut Json) {
    let n: f64 = num(r, c"qty".as_ptr().cast_mut()) + num(r, c"extra".as_ptr().cast_mut());
    let mat: f64 = n * num(r, c"unitCost".as_ptr().cast_mut());
    let markup: f64 = (mat * num(r, c"markup".as_ptr().cast_mut())) / 100.0f64;
    let labor: f64 = n * num(r, c"labor".as_ptr().cast_mut());
    let equipment: f64 = n * num(r, c"equipment".as_ptr().cast_mut());
    setnum(r, c"material".as_ptr().cast_mut(), mat);
    setnum(r, c"markupAmount".as_ptr().cast_mut(), markup);
    setnum(r, c"laborAmount".as_ptr().cast_mut(), labor);
    setnum(r, c"equipmentAmount".as_ptr().cast_mut(), equipment);
    setnum(
        r,
        c"subtotal".as_ptr().cast_mut(),
        mat + markup + labor + equipment,
    );
}

static mut categories: [*mut i8; 22] = unsafe {
    [
        c"Subfloor".as_ptr().cast_mut(),
        c"Framing".as_ptr().cast_mut(),
        c"Roofing".as_ptr().cast_mut(),
        c"Siding".as_ptr().cast_mut(),
        c"Insulation".as_ptr().cast_mut(),
        c"Wallboard".as_ptr().cast_mut(),
        c"Flooring".as_ptr().cast_mut(),
        c"Foundation".as_ptr().cast_mut(),
        c"Doors".as_ptr().cast_mut(),
        c"Windows".as_ptr().cast_mut(),
        c"Cabinets".as_ptr().cast_mut(),
        c"Appliance".as_ptr().cast_mut(),
        c"Fixtures".as_ptr().cast_mut(),
        c"Furniture".as_ptr().cast_mut(),
        c"Electrical".as_ptr().cast_mut(),
        c"Hardware".as_ptr().cast_mut(),
        c"Interior Trim".as_ptr().cast_mut(),
        c"Exterior Trim".as_ptr().cast_mut(),
        c"Decks-Walks".as_ptr().cast_mut(),
        c"Landscaping".as_ptr().cast_mut(),
        c"Masonry".as_ptr().cast_mut(),
        c"General".as_ptr().cast_mut(),
    ]
};
#[no_mangle]
pub unsafe extern "C" fn cost_category(index: i32) -> *mut i8 {
    return (if (index >= 0 && index < ((size_of::<[*mut i8; 22]>() / size_of::<*mut i8>()) as i32))
    {
        (*(&raw mut categories as *mut *mut i8).offset(index as isize))
    } else {
        null_mut::<i8>()
    });
}

unsafe fn category_index(s: *mut i8) -> i32 {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 22]>() / size_of::<*mut i8>()) as i32)) {
            if _stricmp(s, *(&raw mut categories as *mut *mut i8).offset(i as isize)) == 0 {
                return i;
            }
            i += 1;
        }
    }
    return (((size_of::<[*mut i8; 22]>() / size_of::<*mut i8>()) as i32) - 1);
}

unsafe fn classify_line(r: *mut Json) {
    let s: *mut i8 = text(r, c"category".as_ptr().cast_mut());
    let code: *mut i8 = text(r, c"code".as_ptr().cast_mut());
    let mut mapped: *mut i8 =
        *(&raw mut categories as *mut *mut i8).offset(category_index(s) as isize);
    let mut aliases: [[*mut i8; 2]; 20] = [
        [
            c"Appliances".as_ptr().cast_mut(),
            c"Appliance".as_ptr().cast_mut(),
        ],
        [
            c"Lighting".as_ptr().cast_mut(),
            c"Electrical".as_ptr().cast_mut(),
        ],
        [
            c"Plumbing".as_ptr().cast_mut(),
            c"Fixtures".as_ptr().cast_mut(),
        ],
        [c"HVAC".as_ptr().cast_mut(), c"Fixtures".as_ptr().cast_mut()],
        [
            c"Mechanical".as_ptr().cast_mut(),
            c"Fixtures".as_ptr().cast_mut(),
        ],
        [
            c"Fireplaces".as_ptr().cast_mut(),
            c"Fixtures".as_ptr().cast_mut(),
        ],
        [
            c"Drywall".as_ptr().cast_mut(),
            c"Wallboard".as_ptr().cast_mut(),
        ],
        [
            c"Structure".as_ptr().cast_mut(),
            c"Framing".as_ptr().cast_mut(),
        ],
        [
            c"Stairs".as_ptr().cast_mut(),
            c"Framing".as_ptr().cast_mut(),
        ],
        [
            c"Railings".as_ptr().cast_mut(),
            c"Framing".as_ptr().cast_mut(),
        ],
        [
            c"Sheathing".as_ptr().cast_mut(),
            c"Siding".as_ptr().cast_mut(),
        ],
        [
            c"Countertops".as_ptr().cast_mut(),
            c"Cabinets".as_ptr().cast_mut(),
        ],
        [
            c"Decor".as_ptr().cast_mut(),
            c"Furniture".as_ptr().cast_mut(),
        ],
        [
            c"Outdoor".as_ptr().cast_mut(),
            c"Furniture".as_ptr().cast_mut(),
        ],
        [
            c"Decks".as_ptr().cast_mut(),
            c"Decks-Walks".as_ptr().cast_mut(),
        ],
        [
            c"Decking".as_ptr().cast_mut(),
            c"Decks-Walks".as_ptr().cast_mut(),
        ],
        [
            c"Site".as_ptr().cast_mut(),
            c"Landscaping".as_ptr().cast_mut(),
        ],
        [
            c"Plants".as_ptr().cast_mut(),
            c"Landscaping".as_ptr().cast_mut(),
        ],
        [
            c"Moldings".as_ptr().cast_mut(),
            c"Interior Trim".as_ptr().cast_mut(),
        ],
        [
            c"Trim".as_ptr().cast_mut(),
            c"Interior Trim".as_ptr().cast_mut(),
        ],
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[[*mut i8; 2]; 20]>() / size_of::<[*mut i8; 2]>()) as i32)) {
            if _stricmp(
                s,
                *((&raw mut aliases as *mut [*mut i8; 2]).offset(k as isize) as *mut *mut i8)
                    .offset(0isize),
            ) == 0
            {
                mapped = *((&raw mut aliases as *mut [*mut i8; 2]).offset(k as isize)
                    as *mut *mut i8)
                    .offset(1isize);
            }
            k += 1;
        }
    }
    if strcmp(s, c"Framing".as_ptr().cast_mut()) == 0
        && !prefix(code, c"joist-pt".as_ptr().cast_mut())
    {
        let mut floor_codes: [*mut i8; 5] = [
            c"joist".as_ptr().cast_mut(),
            c"cj".as_ptr().cast_mut(),
            c"fhdr".as_ptr().cast_mut(),
            c"rim".as_ptr().cast_mut(),
            c"block".as_ptr().cast_mut(),
        ];
        let mut roof_codes: [*mut i8; 7] = [
            c"truss".as_ptr().cast_mut(),
            c"rafter".as_ptr().cast_mut(),
            c"ridge".as_ptr().cast_mut(),
            c"hip".as_ptr().cast_mut(),
            c"valley".as_ptr().cast_mut(),
            c"ctie".as_ptr().cast_mut(),
            c"subfascia".as_ptr().cast_mut(),
        ];
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
                if prefix(
                    code,
                    *(&raw mut floor_codes as *mut *mut i8).offset(k as isize),
                ) {
                    mapped = c"Subfloor".as_ptr().cast_mut();
                }
                k += 1;
            }
        }
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
                if prefix(
                    code,
                    *(&raw mut roof_codes as *mut *mut i8).offset(k as isize),
                ) {
                    mapped = c"Roofing".as_ptr().cast_mut();
                }
                k += 1;
            }
        }
    }
    if !(strcmp(s, mapped) == 0) {
        setstr(r, c"subcategory".as_ptr().cast_mut(), s);
        setstr(r, c"category".as_ptr().cast_mut(), mapped);
    }
}

unsafe fn price_line(p: *mut Json, r: *mut Json, catalog: bool) {
    let s: *mut Json = (if (catalog as i32) != 0 {
        null_mut::<Json>()
    } else {
        get(p, c"estimateSettings".as_ptr().cast_mut())
    });
    let costs: *mut Json = (if (catalog as i32) != 0 {
        null_mut::<Json>()
    } else {
        get(p, c"costs".as_ptr().cast_mut())
    });
    let master: *mut Json = (if (catalog as i32) != 0 {
        null_mut::<Json>()
    } else {
        get(app.prefs, c"estimatingMasterList".as_ptr().cast_mut())
    });
    let code: *mut i8 = text(r, c"code".as_ptr().cast_mut());
    let unit: *mut i8 = text(r, c"unit".as_ptr().cast_mut());
    let manual: bool =
        (get(r, c"manualIndex".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    let mut entry: *mut Json = (if (manual as i32) != 0 {
        null_mut::<Json>()
    } else {
        lookup(costs, code, null_mut::<i8>(), null_mut::<i8>())
    });
    let mut exact: *mut Json = (if (manual as i32) != 0 {
        null_mut::<Json>()
    } else {
        get(costs, code)
    });
    if exact.is_null() && !manual && !get(r, c"legacyCode".as_ptr().cast_mut()).is_null() {
        let mut legacy: *mut Json = get(costs, text(r, c"legacyCode".as_ptr().cast_mut()));
        if legacy.is_null() && !get(r, c"olderCode".as_ptr().cast_mut()).is_null() {
            legacy = get(costs, text(r, c"olderCode".as_ptr().cast_mut()));
        }
        if !legacy.is_null() {
            entry = {
                let value = legacy;
                exact = value;
                value
            };
        }
    }
    let mut shared: *mut Json = (if (manual as i32) != 0 {
        null_mut::<Json>()
    } else {
        lookup(master, code, null_mut::<i8>(), null_mut::<i8>())
    });
    let mut shared_exact: *mut Json = (if (manual as i32) != 0 {
        null_mut::<Json>()
    } else {
        get(master, code)
    });
    if shared_exact.is_null() && !manual && !get(r, c"legacyCode".as_ptr().cast_mut()).is_null() {
        let mut old: *mut Json = get(master, text(r, c"legacyCode".as_ptr().cast_mut()));
        if old.is_null() && !get(r, c"olderCode".as_ptr().cast_mut()).is_null() {
            old = get(master, text(r, c"olderCode".as_ptr().cast_mut()));
        }
        if !old.is_null() {
            shared = {
                let value = old;
                shared_exact = value;
                value
            };
        }
    }
    let base: *mut Json = (if (manual as i32) != 0 {
        null_mut::<Json>()
    } else {
        lookup(
            get(app.lib.data, c"prices".as_ptr().cast_mut()),
            code,
            unit,
            text(r, c"description".as_ptr().cast_mut()),
        )
    });
    let mut fields: [*mut i8; 5] = [
        c"unitCost".as_ptr().cast_mut(),
        c"labor".as_ptr().cast_mut(),
        c"equipment".as_ptr().cast_mut(),
        c"markup".as_ptr().cast_mut(),
        c"waste".as_ptr().cast_mut(),
    ];
    let source: *mut i8 = (if (manual as i32) != 0 {
        c"Manual".as_ptr().cast_mut()
    } else {
        (if (fpclassify(
            2,
            1,
            -1i32,
            -2i32,
            0,
            number(entry, c"unitCost".as_ptr().cast_mut(), f32::NAN as f64) as f64,
        ) <= 0)
        {
            c"Plan".as_ptr().cast_mut()
        } else {
            (if (fpclassify(
                2,
                1,
                -1i32,
                -2i32,
                0,
                number(shared, c"unitCost".as_ptr().cast_mut(), f32::NAN as f64) as f64,
            ) <= 0)
            {
                c"Master".as_ptr().cast_mut()
            } else {
                (if (fpclassify(
                    2,
                    1,
                    -1i32,
                    -2i32,
                    0,
                    number(r, c"unitCost".as_ptr().cast_mut(), f32::NAN as f64) as f64,
                ) <= 0)
                {
                    c"Item".as_ptr().cast_mut()
                } else {
                    (if !base.is_null() {
                        c"Built-in".as_ptr().cast_mut()
                    } else {
                        c"Missing".as_ptr().cast_mut()
                    })
                })
            })
        })
    });
    setstr(r, c"source".as_ptr().cast_mut(), source);
    if !entry.is_null() {
        setstr(r, c"overrideKey".as_ptr().cast_mut(), (*entry).key);
    }
    if !shared.is_null() {
        setstr(r, c"masterKey".as_ptr().cast_mut(), (*shared).key);
    }
    if !manual {
        classify_line(r);
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            {
                let k: *mut i8 = *(&raw mut fields as *mut *mut i8).offset(i as isize);
                let initial: f64 = if i == 3 {
                    setting(
                        s,
                        c"markup".as_ptr().cast_mut(),
                        0.0f64,
                        -100i32 as f64,
                        1000.0f64,
                    )
                } else {
                    num(base, k)
                };
                let n: f64 = number(entry, k, number(shared, k, number(r, k, initial)));
                setnum(r, k, n);
            }
            i += 1;
        }
    }
    if strcmp(source, c"Missing".as_ptr().cast_mut()) == 0
        || ((manual as i32) != 0
            && get(
                at(
                    get(p, c"materialsListRows".as_ptr().cast_mut()),
                    num(r, c"manualIndex".as_ptr().cast_mut()) as i32,
                ),
                c"unitCost".as_ptr().cast_mut(),
            )
            .is_null())
    {
        setbool(r, c"missing".as_ptr().cast_mut(), true);
    }
    let mut qty: f64 = num(r, c"qty".as_ptr().cast_mut());
    let mut extra: f64 = if (manual as i32) != 0 {
        num(r, c"extra".as_ptr().cast_mut())
    } else {
        ((qty * num(r, c"waste".as_ptr().cast_mut())) / 100.0f64)
    };
    if !manual && strcmp(unit, c"ea".as_ptr().cast_mut()) == 0 {
        qty = ceil(qty - 1e-06f64);
        extra = ceil(extra - 1e-06f64);
    }
    if !get(exact, c"extra".as_ptr().cast_mut()).is_null() {
        extra = fmax(0.0f64, number(exact, c"extra".as_ptr().cast_mut(), extra));
        if strcmp(unit, c"ea".as_ptr().cast_mut()) == 0 {
            extra = round(extra);
        }
    }
    setnum(r, c"qty".as_ptr().cast_mut(), qty);
    setnum(r, c"extra".as_ptr().cast_mut(), extra);
    let mut keys: [*mut i8; 9] = [
        c"descriptionEdit".as_ptr().cast_mut(),
        c"category".as_ptr().cast_mut(),
        c"subcategory".as_ptr().cast_mut(),
        c"label".as_ptr().cast_mut(),
        c"supplier".as_ptr().cast_mut(),
        c"manufacturer".as_ptr().cast_mut(),
        c"sku".as_ptr().cast_mut(),
        c"size".as_ptr().cast_mut(),
        c"notes".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
            {
                let k: *mut i8 = *(&raw mut keys as *mut *mut i8).offset(i as isize);
                let v: *mut i8 = value(
                    exact,
                    k,
                    if i >= 4 {
                        text(shared_exact, k)
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                );
                if (*v) != 0 {
                    setstr(
                        r,
                        if i != 0 {
                            k
                        } else {
                            c"description".as_ptr().cast_mut()
                        },
                        v,
                    );
                }
            }
            i += 1;
        }
    }
    line_amounts(r);
}

#[no_mangle]
pub unsafe extern "C" fn list_summary(report: *mut Json, tax: f64) {
    let rows: *mut Json = get(report, c"rows".as_ptr().cast_mut());
    let mut keys: [*mut i8; 5] = [
        c"material".as_ptr().cast_mut(),
        c"markupAmount".as_ptr().cast_mut(),
        c"laborAmount".as_ptr().cast_mut(),
        c"equipmentAmount".as_ptr().cast_mut(),
        c"subtotal".as_ptr().cast_mut(),
    ];
    let mut total: [f64; 5] = [0.0; 5];
    let mut missing: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                if flag(r, c"missing".as_ptr().cast_mut()) {
                    missing += 1;
                }
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
                        *(&raw mut total as *mut f64).offset(j as isize) +=
                            num(r, *(&raw mut keys as *mut *mut i8).offset(j as isize));
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            {
                if !(fpclassify(
                    2,
                    1,
                    -1i32,
                    -2i32,
                    0,
                    *(&raw mut total as *mut f64).offset(j as isize) as f64,
                ) <= 0)
                {
                    setbool(report, c"limited".as_ptr().cast_mut(), true);
                }
                setnum(
                    report,
                    *(&raw mut keys as *mut *mut i8).offset(j as isize),
                    *(&raw mut total as *mut f64).offset(j as isize),
                );
            }
            j += 1;
        }
    }
    setnum(report, c"missing".as_ptr().cast_mut(), missing as f64);
    setnum(report, c"taxRate".as_ptr().cast_mut(), tax);
    setnum(
        report,
        c"tax".as_ptr().cast_mut(),
        ((*(&raw mut total as *mut f64).offset(0isize)) * tax) / 100.0f64,
    );
    setnum(
        report,
        c"total".as_ptr().cast_mut(),
        num(report, c"subtotal".as_ptr().cast_mut()) + num(report, c"tax".as_ptr().cast_mut()),
    );
    if !(fpclassify(
        2,
        1,
        -1i32,
        -2i32,
        0,
        num(report, c"total".as_ptr().cast_mut()) as f64,
    ) <= 0)
    {
        setbool(report, c"limited".as_ptr().cast_mut(), true);
    }
}

unsafe extern "C" fn category_order(x: *mut c_void, y: *mut c_void) -> i32 {
    let a: *mut Json = *(x as *mut *mut Json);
    let b: *mut Json = *(y as *mut *mut Json);
    let mut c: i32 = category_index(text(a, c"category".as_ptr().cast_mut()))
        - category_index(text(b, c"category".as_ptr().cast_mut()));
    if c == 0 {
        c = _stricmp(
            text(a, c"category".as_ptr().cast_mut()),
            text(b, c"category".as_ptr().cast_mut()),
        );
    }
    return if c != 0 {
        c
    } else {
        _stricmp(
            text(a, c"description".as_ptr().cast_mut()),
            text(b, c"description".as_ptr().cast_mut()),
        )
    };
}

unsafe fn board_rate(stock: *mut Lumber, inches: f64) -> f64 {
    return round(
        100.0f64
            * (if (*stock).nominal != 0 {
                (((((*stock).nominal * 2) as f64) * inches * 1.15f64) / 144.0f64)
            } else {
                ((inches * 3.4f64) / 12.0f64)
            }),
    ) / 100.0f64;
}

unsafe fn stock_length(length0: f64, min: i32, max: i32, pieces: *mut f64) -> i32 {
    (*pieces) = fmax(1.0f64, ceil((length0 - 0.01f64) / ((max as f64) * 12.0f64)));
    return clamp(
        ceil((length0 / (*pieces) - 0.01f64) / 24.0f64) * 2.0f64,
        min as f64,
        max as f64,
    ) as i32;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Takeoff {
    pub role: *mut i8,
    pub code: *mut i8,
    pub description: *mut i8,
    pub board: i32,
}
static mut timber_items: [Takeoff; 24] = unsafe {
    [
        Takeoff {
            role: c"stud".as_ptr().cast_mut(),
            code: c"stud".as_ptr().cast_mut(),
            description: c"stud".as_ptr().cast_mut(),
            board: -1i32,
        },
        Takeoff {
            role: c"end-stud".as_ptr().cast_mut(),
            code: c"stud".as_ptr().cast_mut(),
            description: c"stud".as_ptr().cast_mut(),
            board: -1i32,
        },
        Takeoff {
            role: c"corner-stud".as_ptr().cast_mut(),
            code: c"stud".as_ptr().cast_mut(),
            description: c"stud".as_ptr().cast_mut(),
            board: -1i32,
        },
        Takeoff {
            role: c"king".as_ptr().cast_mut(),
            code: c"stud".as_ptr().cast_mut(),
            description: c"stud".as_ptr().cast_mut(),
            board: -1i32,
        },
        Takeoff {
            role: c"jack".as_ptr().cast_mut(),
            code: c"stud".as_ptr().cast_mut(),
            description: c"stud".as_ptr().cast_mut(),
            board: -1i32,
        },
        Takeoff {
            role: c"cripple".as_ptr().cast_mut(),
            code: c"cripple".as_ptr().cast_mut(),
            description: c"stud".as_ptr().cast_mut(),
            board: 1,
        },
        Takeoff {
            role: c"bottom-plate".as_ptr().cast_mut(),
            code: c"plate".as_ptr().cast_mut(),
            description: c"plate".as_ptr().cast_mut(),
            board: 16,
        },
        Takeoff {
            role: c"top-plate".as_ptr().cast_mut(),
            code: c"plate".as_ptr().cast_mut(),
            description: c"plate".as_ptr().cast_mut(),
            board: 16,
        },
        Takeoff {
            role: c"rough-sill".as_ptr().cast_mut(),
            code: c"plate".as_ptr().cast_mut(),
            description: c"plate".as_ptr().cast_mut(),
            board: 16,
        },
        Takeoff {
            role: c"floor-joist".as_ptr().cast_mut(),
            code: c"joist".as_ptr().cast_mut(),
            description: c"floor joist".as_ptr().cast_mut(),
            ..zeroed()
        },
        Takeoff {
            role: c"trimmer-joist".as_ptr().cast_mut(),
            code: c"joist".as_ptr().cast_mut(),
            description: c"floor joist".as_ptr().cast_mut(),
            ..zeroed()
        },
        Takeoff {
            role: c"hole-header".as_ptr().cast_mut(),
            code: c"fhdr".as_ptr().cast_mut(),
            description: c"floor header".as_ptr().cast_mut(),
            ..zeroed()
        },
        Takeoff {
            role: c"rim-joist".as_ptr().cast_mut(),
            code: c"rim".as_ptr().cast_mut(),
            description: c"rim board".as_ptr().cast_mut(),
            board: 16,
        },
        Takeoff {
            role: c"blocking".as_ptr().cast_mut(),
            code: c"block".as_ptr().cast_mut(),
            description: c"blocking".as_ptr().cast_mut(),
            board: 8,
        },
        Takeoff {
            role: c"ceiling-joist".as_ptr().cast_mut(),
            code: c"cj".as_ptr().cast_mut(),
            description: c"ceiling joist".as_ptr().cast_mut(),
            ..zeroed()
        },
        Takeoff {
            role: c"rafter".as_ptr().cast_mut(),
            code: c"rafter".as_ptr().cast_mut(),
            description: c"rafter".as_ptr().cast_mut(),
            ..zeroed()
        },
        Takeoff {
            role: c"roof-beam".as_ptr().cast_mut(),
            code: c"rbeam".as_ptr().cast_mut(),
            description: c"roof beam ply".as_ptr().cast_mut(),
            ..zeroed()
        },
        Takeoff {
            role: c"lookout".as_ptr().cast_mut(),
            code: c"lookout".as_ptr().cast_mut(),
            description: c"lookout".as_ptr().cast_mut(),
            board: 8,
        },
        Takeoff {
            role: c"general-framing".as_ptr().cast_mut(),
            code: c"gen".as_ptr().cast_mut(),
            description: c"framing".as_ptr().cast_mut(),
            ..zeroed()
        },
        Takeoff {
            role: c"ridge".as_ptr().cast_mut(),
            code: c"ridge".as_ptr().cast_mut(),
            description: c"ridge board".as_ptr().cast_mut(),
            ..zeroed()
        },
        Takeoff {
            role: c"hip".as_ptr().cast_mut(),
            code: c"hip".as_ptr().cast_mut(),
            description: c"hip rafter".as_ptr().cast_mut(),
            ..zeroed()
        },
        Takeoff {
            role: c"valley".as_ptr().cast_mut(),
            code: c"valley".as_ptr().cast_mut(),
            description: c"valley rafter".as_ptr().cast_mut(),
            ..zeroed()
        },
        Takeoff {
            role: c"collar-tie".as_ptr().cast_mut(),
            code: c"ctie".as_ptr().cast_mut(),
            description: c"collar tie".as_ptr().cast_mut(),
            ..zeroed()
        },
        Takeoff {
            role: c"subfascia".as_ptr().cast_mut(),
            code: c"subfascia".as_ptr().cast_mut(),
            description: c"subfascia".as_ptr().cast_mut(),
            board: 16,
        },
    ]
};
unsafe fn takeoff_member(rows: *mut Json, m: *mut Timber) {
    let len: f64 = timber_length(m);
    let mut pieces: f64 = 1.0f64;
    let stock: *mut Lumber = lumber((*m).size);
    let mut code: [i8; 128] = [0; 128];
    let mut name: [i8; 160] = [0; 160];
    if (*m).span > 0.0f64 && (*(&raw mut (*m).label as *mut i8).offset(0isize) as i32) != 0 {
        strcpy(&raw mut code as *mut i8, c"truss-".as_ptr().cast_mut());
        let mut j: usize = 6usize;
        {
            let mut x: *mut u8 = (&raw mut (*m).label as *mut i8) as *mut u8;
            while ((*x as i32) != 0 && j + 1usize < size_of::<[i8; 128]>()) {
                {
                    if isalnum(*x as i32) != 0 {
                        (*(&raw mut code as *mut i8).offset({
                            let place = &raw mut j;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = tolower(*x as i32) as i8;
                    } else if (*(&raw mut code as *mut i8).offset((j - 1usize) as isize) as i32)
                        != 45
                    {
                        (*(&raw mut code as *mut i8).offset({
                            let place = &raw mut j;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = 45 as i8;
                    }
                }
                x = x.add(1);
            }
        }
        (*(&raw mut code as *mut i8).offset(j as isize)) = 0 as i8;
        rate(
            quantity(
                rows,
                c"Framing".as_ptr().cast_mut(),
                &raw mut code as *mut i8,
                &raw mut (*m).label as *mut i8,
                c"ea".as_ptr().cast_mut(),
                1.0f64,
            ),
            round((*m).span * 50.0f64) / 100.0f64,
        );
        return;
    }
    let mut ft: i32 = stock_length(
        len,
        8,
        if (*stock).nominal != 0 { 20 } else { 48 },
        &raw mut pieces,
    );
    if strcmp((*m).role, c"header".as_ptr().cast_mut()) == 0 {
        let n: i32 = if (*m).plies > 0 { (*m).plies } else { 1 };
        ft = stock_length(len, 4, 20, &raw mut pieces);
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 128]>(),
            c"hdr-%d-%s-%d".as_ptr().cast_mut(),
            n,
            (*stock).size,
            ft,
        );
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 160]>(),
            c"%d-%s header, %d'".as_ptr().cast_mut(),
            n,
            (*stock).size,
            ft,
        );
        rate(
            quantity(
                rows,
                c"Framing".as_ptr().cast_mut(),
                &raw mut code as *mut i8,
                &raw mut name as *mut i8,
                c"ea".as_ptr().cast_mut(),
                pieces / (n as f64),
            ),
            board_rate(stock, (ft as f64) * 12.0f64) * (n as f64),
        );
        return;
    }
    {
        let mut i: i32 = 0;
        'cycle2: while (i < ((size_of::<[Takeoff; 24]>() / size_of::<Takeoff>()) as i32)) {
            {
                let item: Takeoff = *(&raw mut timber_items as *mut Takeoff).offset(i as isize);
                if !(strcmp((*m).role, item.role) == 0) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if item.board < 0 {
                    {
                        let mut k: i32 = 0;
                        'cycle3: while k < 3 {
                            {
                                let length0: f64 = 92.625f64 + ((k * 12) as f64);
                                if len > length0 + 0.01f64 {
                                    {
                                        k += 1;
                                        continue 'cycle3;
                                    }
                                }
                                snprintf(
                                    &raw mut code as *mut i8,
                                    size_of::<[i8; 128]>(),
                                    c"stud-%s-pc%d".as_ptr().cast_mut(),
                                    (*stock).size,
                                    k + 8,
                                );
                                snprintf(
                                    &raw mut name as *mut i8,
                                    size_of::<[i8; 160]>(),
                                    c"%s stud, %d 5/8\" precut".as_ptr().cast_mut(),
                                    (*stock).size,
                                    92 + 12 * k,
                                );
                                rate(
                                    quantity(
                                        rows,
                                        c"Framing".as_ptr().cast_mut(),
                                        &raw mut code as *mut i8,
                                        &raw mut name as *mut i8,
                                        c"ea".as_ptr().cast_mut(),
                                        1.0f64,
                                    ),
                                    board_rate(stock, length0),
                                );
                                return;
                            }
                            k += 1;
                        }
                    }
                }
                if item.board > 0 {
                    ft = item.board;
                    if ft == 1 {
                        snprintf(
                            &raw mut code as *mut i8,
                            size_of::<[i8; 128]>(),
                            c"cripple-%s".as_ptr().cast_mut(),
                            (*stock).size,
                        );
                        snprintf(
                            &raw mut name as *mut i8,
                            size_of::<[i8; 160]>(),
                            c"%s stud, 92 5/8\" precut (cripples)".as_ptr().cast_mut(),
                            (*stock).size,
                        );
                    } else {
                        snprintf(
                            &raw mut code as *mut i8,
                            size_of::<[i8; 128]>(),
                            c"%s-%s-%d".as_ptr().cast_mut(),
                            item.code,
                            (*stock).size,
                            ft,
                        );
                        snprintf(
                            &raw mut name as *mut i8,
                            size_of::<[i8; 160]>(),
                            c"%s %s, %d'".as_ptr().cast_mut(),
                            stock_label(stock),
                            item.description,
                            ft,
                        );
                    }
                    let inches: f64 = if ft == 1 {
                        92.625f64
                    } else {
                        ((ft as f64) * 12.0f64)
                    };
                    let r: *mut Json = quantity(
                        rows,
                        c"Framing".as_ptr().cast_mut(),
                        &raw mut code as *mut i8,
                        &raw mut name as *mut i8,
                        c"ea".as_ptr().cast_mut(),
                        len / inches,
                    );
                    if !r.is_null() {
                        let mut note: [i8; 72] = [0; 72];
                        snprintf(
                            &raw mut note as *mut i8,
                            size_of::<[i8; 72]>(),
                            c"%.0f lf%s".as_ptr().cast_mut(),
                            (num(r, c"qty".as_ptr().cast_mut()) * inches) / 12.0f64,
                            if ft == 1 {
                                c" of cripples".as_ptr().cast_mut()
                            } else {
                                c"".as_ptr().cast_mut()
                            },
                        );
                        setstr(r, c"notes".as_ptr().cast_mut(), &raw mut note as *mut i8);
                        rate(r, board_rate(stock, inches));
                    }
                    return;
                }
                snprintf(
                    &raw mut code as *mut i8,
                    size_of::<[i8; 128]>(),
                    c"%s-%s-%d".as_ptr().cast_mut(),
                    item.code,
                    (*stock).size,
                    ft,
                );
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 160]>(),
                    c"%s %s, %d'".as_ptr().cast_mut(),
                    stock_label(stock),
                    item.description,
                    ft,
                );
                if strcmp(item.role, c"roof-beam".as_ptr().cast_mut()) == 0 {
                    pieces *= fmax(1.0f64, (*m).plies as f64);
                }
                rate(
                    quantity(
                        rows,
                        c"Framing".as_ptr().cast_mut(),
                        &raw mut code as *mut i8,
                        &raw mut name as *mut i8,
                        c"ea".as_ptr().cast_mut(),
                        pieces,
                    ),
                    board_rate(stock, (ft as f64) * 12.0f64),
                );
                return;
            }
            i += 1;
        }
    }
}

unsafe fn frame_costs(
    report: *mut Json,
    p: *mut Json,
    level: *mut i8,
    by_floor: bool,
    frame: *mut HouseFrame,
) {
    let mut f: HouseFrame = (if !frame.is_null() {
        (*frame)
    } else {
        build_frame(p, FRAME_EVERY as u32, false, null_mut::<i8>())
    });
    let rows: *mut Json = get(report, c"rows".as_ptr().cast_mut());
    if f.limited {
        setbool(report, c"limited".as_ptr().cast_mut(), true);
    }
    let orders: *mut Json = (if (by_floor as i32) != 0 && level.is_null() {
        node(OBJECT)
    } else {
        null_mut::<Json>()
    });
    {
        let mut i: i32 = 0;
        while i < f.n {
            {
                let m: *mut Timber = f.items.offset(i as isize);
                let l: *mut Json = if !(*m).parent.is_null()
                    && ((*m).group == FRAME_FLOOR || (*m).group == FRAME_CEILING)
                {
                    (*m).parent
                } else {
                    (*m).level
                };
                if level.is_null() || strcmp(id(l), level) == 0 {
                    takeoff_member(
                        if !orders.is_null() {
                            ensure(orders, id(l), OBJECT)
                        } else {
                            rows
                        },
                        m,
                    );
                }
            }
            i += 1;
        }
    }
    {
        let mut k: i32 = 0;
        while k < count(orders) {
            {
                let floor_rows: *mut Json = at(orders, k);
                if count(floor_rows) >= 4096 {
                    setbool(report, c"limited".as_ptr().cast_mut(), true);
                }
                {
                    let mut j: i32 = 0;
                    while j < count(floor_rows) {
                        {
                            let entry: *mut Json = at(floor_rows, j);
                            let qty: f64 = ceil(num(entry, c"qty".as_ptr().cast_mut()) - 1e-06f64);
                            let line: *mut Json = get(rows, (*entry).key);
                            if !line.is_null() {
                                setnum(
                                    line,
                                    c"qty".as_ptr().cast_mut(),
                                    num(line, c"qty".as_ptr().cast_mut()) + qty,
                                );
                            } else if count(rows) < 4096 {
                                setnum(entry, c"qty".as_ptr().cast_mut(), qty);
                                put(rows, (*entry).key, copy(entry));
                            }
                        }
                        j += 1;
                    }
                }
            }
            k += 1;
        }
    }
    drop(orders);
    let mut floor_sf: f64 = f.subfloor / 144.0f64;
    let mut roof_sf: f64 = f.sheathing / 144.0f64;
    if !level.is_null() {
        floor_sf = {
            let value = 0.0f64;
            roof_sf = value;
            value
        };
        let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle4: while i < count(levels) {
                if (i
                    < ((size_of::<[HouseFramePart0; 256]>() / size_of::<HouseFramePart0>()) as i32)
                    && (is(at(levels, i), c"id".as_ptr().cast_mut(), level) as i32) != 0)
                {
                    floor_sf = (*(&raw mut f.areas as *mut HouseFramePart0).offset(i as isize))
                        .subfloor
                        / 144.0f64;
                    roof_sf = (*(&raw mut f.areas as *mut HouseFramePart0).offset(i as isize))
                        .sheathing
                        / 144.0f64;
                    break 'cycle4;
                }
                i += 1;
            }
        }
    }
    {
        let mut pass: i32 = 0;
        'cycle5: while pass < 2 {
            {
                let area: f64 = if pass != 0 { roof_sf } else { floor_sf };
                if area <= 1.0f64 {
                    {
                        pass += 1;
                        continue 'cycle5;
                    }
                }
                let mut qty: f64 =
                    ceil((area * (if pass != 0 { 1.1f64 } else { 1.08f64 })) / 32.0f64);
                if (pass == 0
                    && (by_floor as i32) != 0
                    && level.is_null()
                    && count(get(p, c"levels".as_ptr().cast_mut()))
                        <= ((size_of::<[HouseFramePart0; 256]>() / size_of::<HouseFramePart0>())
                            as i32))
                {
                    qty = 0.0f64;
                    {
                        let mut k: i32 = 0;
                        while (k
                            < ((size_of::<[HouseFramePart0; 256]>() / size_of::<HouseFramePart0>())
                                as i32))
                        {
                            if (*(&raw mut f.areas as *mut HouseFramePart0).offset(k as isize))
                                .subfloor
                                > 144.0f64
                            {
                                qty += ceil(
                                    (((*(&raw mut f.areas as *mut HouseFramePart0)
                                        .offset(k as isize))
                                    .subfloor
                                        / 144.0f64)
                                        * 1.08f64)
                                        / 32.0f64,
                                );
                            }
                            k += 1;
                        }
                    }
                }
                let r: *mut Json = quantity(
                    rows,
                    if pass != 0 {
                        c"Roofing".as_ptr().cast_mut()
                    } else {
                        c"Subfloor".as_ptr().cast_mut()
                    },
                    if pass != 0 {
                        c"roof-sheathing-osb-7-16".as_ptr().cast_mut()
                    } else {
                        c"subfloor-osb-3-4".as_ptr().cast_mut()
                    },
                    if pass != 0 {
                        c"7/16\" OSB roof sheathing, 4x8 sheet".as_ptr().cast_mut()
                    } else {
                        c"3/4\" T&G OSB subfloor, 4x8 sheet".as_ptr().cast_mut()
                    },
                    c"ea".as_ptr().cast_mut(),
                    qty,
                );
                if !r.is_null() {
                    let mut label: [i8; 48] = [0; 48];
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 48]>(),
                        c"%.0f sf".as_ptr().cast_mut(),
                        area,
                    );
                    setstr(r, c"notes".as_ptr().cast_mut(), &raw mut label as *mut i8);
                    rate(r, (if pass != 0 { 16 } else { 38 }) as f64);
                }
            }
            pass += 1;
        }
    }
    if frame.is_null() {
        free_frame(&raw mut f);
    }
}

/* Use the real floor topology for finishes, even when only one face is
selected. A shared wall can border several rooms on the same side. */

unsafe fn includes_item(scope: *mut Json, o: *mut Json) -> bool {
    if scope.is_null() {
        return true;
    }
    let key: *mut i8 = id(o);
    if (*key) == 0 {
        return false;
    }
    return ((if (is(
        scope,
        c"kind".as_ptr().cast_mut(),
        c"room".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        (is(scope, c"roomId".as_ptr().cast_mut(), key) as i32)
    } else {
        ((find_id(get(scope, c"refs".as_ptr().cast_mut()), key)
            != (null_mut::<c_void>() as *mut Json)) as i32)
    }) != 0);
}

#[no_mangle]
pub unsafe extern "C" fn selected_room_walls(
    scope: *mut Json,
    faces: *mut Faces,
    room: i32,
) -> bool {
    if !is(
        scope,
        c"kind".as_ptr().cast_mut(),
        c"selection".as_ptr().cast_mut(),
    ) || room < 0
        || room >= (*faces).n
    {
        return false;
    }
    let r: Room = *(*faces).room.offset(room as isize);
    if r.edges.is_null() || r.n < 3 || count(get(scope, c"refs".as_ptr().cast_mut())) < 3 {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < r.n {
            if !includes_item(
                scope,
                (*(*faces)
                    .edge
                    .offset(((*r.edges.offset(i as isize)) / 2) as isize))
                .wall,
            ) {
                return false;
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn paint_span_area(
    wall: *mut Json,
    openings: *mut Json,
    parts: *mut WallFinishSpan,
    n: i32,
    index: i32,
    bottom: f64,
    top: f64,
) -> f64 {
    let face: WallFinishSpan = *parts.offset(index as isize);
    let width: f64 = face.to - face.from;
    let mut area: f64 = width * (top - bottom);
    if width <= 0.0f64 || area <= 0.0f64 {
        return 0.0f64;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(openings) {
            {
                let o: *mut Json = at(openings, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(wall)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let x: f64 = num(o, c"offset".as_ptr().cast_mut());
                let sill: f64 = num(o, c"sill".as_ptr().cast_mut());
                if x > face.stop + 1e-06f64 || (face.start > 1e-06f64 && x <= face.start + 1e-06f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut chosen: i32 = -1i32;
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < n {
                        {
                            let f: WallFinishSpan = *parts.offset(k as isize);
                            if f.edge != face.edge || (f.left as i32) != (face.left as i32) {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if chosen < 0 {
                                chosen = k;
                            }
                            if x >= f.from && x <= f.to {
                                chosen = k;
                                break 'cycle2;
                            }
                        }
                        k += 1;
                    }
                }
                if chosen == index {
                    area -= fmin(width, num(o, c"width".as_ptr().cast_mut()))
                        * fmax(
                            0.0f64,
                            fmin(sill + num(o, c"height".as_ptr().cast_mut()), top)
                                - fmax(bottom, sill),
                        );
                }
            }
            i += 1;
        }
    }
    return fmax(0.0f64, area) / 144.0f64;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct FinishRooms {
    pub plan: *mut Json,
    pub ceilings: *mut Json,
    pub facing: f64,
    pub interior: f64,
    pub floor_area: f64,
    pub other_floor_area: f64,
}
/* A shared wall can adjoin several rooms along its length. Recreate only
the stretches that touch a selected room so layer joins stay local. */

unsafe fn finish_piece(
    room: *mut FinishRooms,
    p: *mut Json,
    w: *mut Json,
    a: f64,
    b: f64,
    first: bool,
) {
    if b <= a + 0.001f64 {
        return;
    }
    let walls: *mut Json = ensure((*room).plan, c"walls".as_ptr().cast_mut(), ARRAY);
    let ops: *mut Json = ensure((*room).plan, c"openings".as_ptr().cast_mut(), ARRAY);
    let piece: *mut Json = push(walls, node(OBJECT));
    let mut keys: [*mut i8; 8] = [
        c"levelId".as_ptr().cast_mut(),
        c"thickness".as_ptr().cast_mut(),
        c"kind".as_ptr().cast_mut(),
        c"typeId".as_ptr().cast_mut(),
        c"extSide".as_ptr().cast_mut(),
        c"reverseLayers".as_ptr().cast_mut(),
        c"pony".as_ptr().cast_mut(),
        c"mainLayer".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            if !get(w, *(&raw mut keys as *mut *mut i8).offset(i as isize)).is_null() {
                put(
                    piece,
                    *(&raw mut keys as *mut *mut i8).offset(i as isize),
                    copy(get(w, *(&raw mut keys as *mut *mut i8).offset(i as isize))),
                );
            }
            i += 1;
        }
    }
    let mut key: [i8; 40] = [0; 40];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 40]>(),
        c"face-%d".as_ptr().cast_mut(),
        count(walls),
    );
    setstr(piece, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
    let u: V = unit(vec(w));
    let origin: V = pt(w, c"a".as_ptr().cast_mut());
    setpt(piece, c"a".as_ptr().cast_mut(), add(origin, mul(u, a)));
    setpt(piece, c"b".as_ptr().cast_mut(), add(origin, mul(u, b)));
    let h: f64 = wall_top(w, a);
    let end: f64 = wall_top(w, b);
    setnum(piece, c"height".as_ptr().cast_mut(), h);
    if fabs(end - h) > 0.01f64 {
        setnum(piece, c"heightB".as_ptr().cast_mut(), end);
    }
    let openings: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(openings) {
            {
                let o: *mut Json = at(openings, i);
                let x: f64 = num(o, c"offset".as_ptr().cast_mut());
                if !is(o, c"wallId".as_ptr().cast_mut(), id(w))
                    || x < a - 1e-06f64
                    || x > b + 1e-06f64
                    || (!first && x <= a + 1e-06f64)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let cut: *mut Json = push(ops, node(OBJECT));
                setstr(cut, c"wallId".as_ptr().cast_mut(), &raw mut key as *mut i8);
                setnum(cut, c"offset".as_ptr().cast_mut(), x - a);
                setnum(
                    cut,
                    c"sill".as_ptr().cast_mut(),
                    num(o, c"sill".as_ptr().cast_mut()),
                );
                setnum(
                    cut,
                    c"height".as_ptr().cast_mut(),
                    num(o, c"height".as_ptr().cast_mut()),
                );
                setnum(
                    cut,
                    c"width".as_ptr().cast_mut(),
                    num(o, c"width".as_ptr().cast_mut()),
                );
            }
            i += 1;
        }
    }
}

unsafe fn finish_sheets(room: *mut FinishRooms, p: *mut Json, rows: *mut Json, scope: *mut Json) {
    if (*room).plan.is_null() || (*room).facing <= 0.0f64 || (*room).interior <= 0.0f64 {
        return;
    }
    let parts: *mut Json = node(OBJECT);
    let walls: *mut Json = get((*room).plan, c"walls".as_ptr().cast_mut());
    if !get(p, c"wallTypes".as_ptr().cast_mut()).is_null() {
        put(
            (*room).plan,
            c"wallTypes".as_ptr().cast_mut(),
            copy(get(p, c"wallTypes".as_ptr().cast_mut())),
        );
    }
    let index: *mut WallIndex = wall_index(walls);
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                let mut cost: WallTakeoff = WallTakeoff {
                    p: p,
                    rows: parts,
                    wall: w,
                };
                measure_wall_layers(
                    (*room).plan,
                    nearby_walls(index, w),
                    w,
                    measure_layer as *mut c_void,
                    &raw mut cost as *mut c_void,
                );
            }
            i += 1;
        }
    }
    free_wall_index(index);
    finish_wall_counts(parts);
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(parts) {
            {
                let line: *mut Json = at(parts, i);
                if !is(
                    line,
                    c"category".as_ptr().cast_mut(),
                    c"Wallboard".as_ptr().cast_mut(),
                ) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let r: *mut Json = quantity(
                    rows,
                    c"Wallboard".as_ptr().cast_mut(),
                    text(line, c"code".as_ptr().cast_mut()),
                    text(line, c"description".as_ptr().cast_mut()),
                    text(line, c"unit".as_ptr().cast_mut()),
                    (num(line, c"qty".as_ptr().cast_mut()) * (*room).facing) / (*room).interior,
                );
                if r.is_null() {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                rate(r, num(line, c"unitCost".as_ptr().cast_mut()));
                setstr(
                    r,
                    c"notes".as_ptr().cast_mut(),
                    text(line, c"notes".as_ptr().cast_mut()),
                );
                let tags: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
                {
                    let mut k: i32 = 0;
                    while k < count(tags) {
                        if includes_item(scope, at(tags, k)) {
                            cost_ref(r, at(tags, k));
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    drop(parts);
}

unsafe fn room_share(
    room: *mut FinishRooms,
    rows: *mut Json,
    p: *mut Json,
    scope: *mut Json,
    w: *mut Json,
    f: *mut Faces,
    spans: *mut WallFinishSpan,
    n: i32,
    level: *mut Json,
) {
    if (*room).plan.is_null() || n == 0 {
        return;
    }
    let mut start: i32 = (*spans.offset(0isize)).edge;
    let mut last: i32 = start;
    {
        let mut k: i32 = 1;
        while k < n {
            {
                if ((*spans.offset(k as isize)).edge < start) {
                    start = (*spans.offset(k as isize)).edge;
                }
                if (*spans.offset(k as isize)).edge > last {
                    last = (*spans.offset(k as isize)).edge;
                }
            }
            k += 1;
        }
    }
    if start < 0 || last >= (*f).edges {
        return;
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct Share {
        pub a: f64,
        pub b: f64,
        pub selected: f64,
        pub area: f64,
    }
    let shares: *mut Share =
        (calloc(((last - start) + 1) as usize, size_of::<Share>()) as *mut Share);
    if shares.is_null() {
        return;
    }
    {
        let mut k: i32 = 0;
        'cycle2: while k < n {
            {
                let span: WallFinishSpan = *spans.offset(k as isize);
                if span.room < 0 {
                    {
                        k += 1;
                        continue 'cycle2;
                    }
                }
                let tag: *mut Json = (*(*f).room.offset(span.room as isize)).tag;
                let kind: *mut i8 = room_kind(app.lib, p, tag);
                if strcmp(kind, c"attic".as_ptr().cast_mut()) == 0
                    || strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0
                {
                    {
                        k += 1;
                        continue 'cycle2;
                    }
                }
                let h: f64 = fmin(
                    wall_top(w, span.start),
                    room_wall_height(f, span.room, num(level, c"height".as_ptr().cast_mut())),
                );
                let area: f64 = paint_span_area(
                    w,
                    get(p, c"openings".as_ptr().cast_mut()),
                    spans,
                    n,
                    k,
                    0.0f64,
                    h,
                );
                if area < 1.0f64 / 144.0f64 {
                    {
                        k += 1;
                        continue 'cycle2;
                    }
                }
                let part: *mut Share = shares.offset((span.edge - start) as isize);
                (*part).a = span.start;
                (*part).b = span.stop;
                (*part).area += area;
                if includes_item(scope, tag) {
                    (*part).selected += area;
                }
            }
            k += 1;
        }
    }
    let typed: bool = count(get(
        find_id(
            get(p, c"wallTypes".as_ptr().cast_mut()),
            text(w, c"typeId".as_ptr().cast_mut()),
        ),
        c"layers".as_ptr().cast_mut(),
    )) > 0;
    let mut previous: f64 = -1i32 as f64;
    {
        let mut k: i32 = 0;
        'cycle3: while k <= last - start {
            {
                let part: Share = *shares.offset(k as isize);
                if part.selected <= 0.0f64 {
                    {
                        k += 1;
                        continue 'cycle3;
                    }
                }
                if typed {
                    (*room).facing += part.selected;
                    (*room).interior += part.area;
                    finish_piece(room, p, w, part.a, part.b, previous < part.a - 1e-06f64);
                    previous = part.b;
                } else {
                    cost_ref(
                        quantity(
                            rows,
                            c"Wallboard".as_ptr().cast_mut(),
                            c"drywall".as_ptr().cast_mut(),
                            c"Wall drywall".as_ptr().cast_mut(),
                            c"sf".as_ptr().cast_mut(),
                            part.selected,
                        ),
                        w,
                    );
                }
            }
            k += 1;
        }
    }
    free(shares as *mut c_void);
}

/* A room's contribution is the reduction in the combined purchase order.
This keeps fractional leftovers from adding a sheet to every room. */

unsafe fn ceiling_share(room: *mut FinishRooms, tag: *mut Json, m: RoomMeasure) {
    if ((*room).ceilings.is_null()
        || m.ceiling <= 0.0f64
        || ((flag(tag, c"foundationAuto".as_ptr().cast_mut()) as i32) != 0
            && (is(
                tag,
                c"name".as_ptr().cast_mut(),
                c"Garage Slab".as_ptr().cast_mut(),
            ) as i32)
                != 0))
    {
        return;
    }
    let mut key: [i8; 256] = [0; 256];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 256]>(),
        c"drywall-ceiling-%s".as_ptr().cast_mut(),
        value(
            get(tag, c"ceiling".as_ptr().cast_mut()),
            c"type".as_ptr().cast_mut(),
            c"flat".as_ptr().cast_mut(),
        ),
    );
    setnum(
        (*room).ceilings,
        &raw mut key as *mut i8,
        num((*room).ceilings, &raw mut key as *mut i8) + m.board / 144.0f64,
    );
    setnum(
        (*room).ceilings,
        c"crown-tray".as_ptr().cast_mut(),
        num((*room).ceilings, c"crown-tray".as_ptr().cast_mut()) + m.crown / 12.0f64,
    );
    setnum(
        (*room).ceilings,
        c"coffer-beam".as_ptr().cast_mut(),
        num((*room).ceilings, c"coffer-beam".as_ptr().cast_mut()) + m.beams / 12.0f64,
    );
}

unsafe fn sheets(area: f64) -> f64 {
    return if area > 144.0f64 {
        ceil((area * 1.08f64) / ((144 * 32) as f64))
    } else {
        0.0f64
    };
}

unsafe fn subfloor_share(
    room: *mut FinishRooms,
    p: *mut Json,
    level: i32,
    faces: *mut Faces,
    scope: *mut Json,
) {
    {
        let mut i: i32 = 0;
        while i < (*faces).n {
            {
                let area: f64 = room_subfloor_area(p, level, faces, i);
                (*room).floor_area += area;
                if !includes_item(scope, (*(*faces).room.offset(i as isize)).tag)
                    || (selected_room_walls(scope, faces, i) as i32) != 0
                {
                    (*room).other_floor_area += area;
                }
            }
            i += 1;
        }
    }
}

unsafe fn wall_paint(
    d: *mut CostDetails,
    room: *mut FinishRooms,
    p: *mut Json,
    rows: *mut Json,
    neighbors: *mut Json,
    w: *mut Json,
    f: *mut Faces,
    level: *mut Json,
    below: bool,
    scope: *mut Json,
    include: bool,
) {
    if !carries_region(w)
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"foundation".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"slab-footing".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return;
    }
    let mut spans: *mut WallFinishSpan = null_mut::<WallFinishSpan>();
    let n: i32 = wall_face_spans(neighbors, w, f, &raw mut spans);
    if !include {
        room_share(room, rows, p, scope, w, f, spans, n, level);
    }
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let span: WallFinishSpan = *spans.offset(i as isize);
                let tag: *mut Json = (if span.room >= 0 {
                    (*(*f).room.offset(span.room as isize)).tag
                } else {
                    null_mut::<Json>()
                });
                let kind: *mut i8 = room_kind(app.lib, p, tag);
                let exterior: bool =
                    span.room < 0 || strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0;
                if strcmp(kind, c"attic".as_ptr().cast_mut()) == 0
                    || (!include && ((exterior as i32) != 0 || !includes_item(scope, tag)))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut top: f64 = wall_top(w, span.start);
                let split: f64 = num(
                    get(w, c"pony".as_ptr().cast_mut()),
                    c"height".as_ptr().cast_mut(),
                );
                if exterior {
                    top += if (below as i32) != 0 {
                        num(level, c"floorThickness".as_ptr().cast_mut())
                    } else {
                        0.0f64
                    };
                } else {
                    top = fmin(
                        top,
                        room_wall_height(f, span.room, num(level, c"height".as_ptr().cast_mut())),
                    );
                }
                let where_: *mut i8 = if (exterior as i32) != 0 {
                    c"exterior".as_ptr().cast_mut()
                } else {
                    c"interior".as_ptr().cast_mut()
                };
                {
                    let mut pass: i32 = 0;
                    while (pass <= ((split > 0.0f64) as i32)) {
                        {
                            let slot: *mut i8 = if pass != 0 {
                                (if (span.left as i32) != 0 {
                                    c"lower-left".as_ptr().cast_mut()
                                } else {
                                    c"lower-right".as_ptr().cast_mut()
                                })
                            } else {
                                (if (span.left as i32) != 0 {
                                    c"left".as_ptr().cast_mut()
                                } else {
                                    c"right".as_ptr().cast_mut()
                                })
                            };
                            let material0: *mut i8 =
                                finish_name(p, w, slot, surface_default(app.lib, p, w, slot));
                            let mut key: [i8; 300] = [0; 300];
                            snprintf(
                                &raw mut key as *mut i8,
                                size_of::<[i8; 300]>(),
                                c"%s@%s".as_ptr().cast_mut(),
                                slot,
                                if span.room < 0 {
                                    c"outside".as_ptr().cast_mut()
                                } else {
                                    id(tag)
                                },
                            );
                            let mat: *mut i8 =
                                finish_name(p, w, &raw mut key as *mut i8, material0);
                            let area: f64 = paint_span_area(
                                w,
                                ops,
                                spans,
                                n,
                                i,
                                if pass != 0 { 0.0f64 } else { split },
                                if pass != 0 { fmin(split, top) } else { top },
                            );
                            if !d.is_null() {
                                (*d).room = if (exterior as i32) != 0 {
                                    (-1i32)
                                } else {
                                    span.room
                                };
                            }
                            if area >= 1.0f64 / 144.0f64 {
                                paint_line(
                                    d,
                                    p,
                                    rows,
                                    w,
                                    (if (exterior as i32) != 0 {
                                        null_mut::<Json>()
                                    } else {
                                        tag
                                    }),
                                    mat,
                                    where_,
                                    area,
                                );
                            }
                        }
                        pass += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(spans as *mut c_void);
}

unsafe fn in_room(o: *mut Json, room: Room, level: *mut i8) -> bool {
    if !is(o, c"levelId".as_ptr().cast_mut(), level)
        || (*text(o, c"wallId".as_ptr().cast_mut()) as i32) != 0
    {
        return false;
    }
    let mut points: [*mut i8; 5] = [
        c"at".as_ptr().cast_mut(),
        c"p".as_ptr().cast_mut(),
        c"position".as_ptr().cast_mut(),
        c"center".as_ptr().cast_mut(),
        c"centre".as_ptr().cast_mut(),
    ];
    let mut v0: *mut Json = o;
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)
            && (get(v0, c"x".as_ptr().cast_mut()).is_null()
                || get(v0, c"y".as_ptr().cast_mut()).is_null()))
        {
            v0 = get(o, *(&raw mut points as *mut *mut i8).offset(j as isize));
            j += 1;
        }
    }
    let mut pos: V = zeroed::<V>();
    if !get(v0, c"x".as_ptr().cast_mut()).is_null() && !get(v0, c"y".as_ptr().cast_mut()).is_null()
    {
        pos = xy(v0);
    } else if !get(o, c"a".as_ptr().cast_mut()).is_null()
        && !get(o, c"b".as_ptr().cast_mut()).is_null()
    {
        pos = mul(
            add(
                pt(o, c"a".as_ptr().cast_mut()),
                pt(o, c"b".as_ptr().cast_mut()),
            ),
            0.5f64,
        );
    } else {
        let mut keys: [*mut i8; 6] = [
            c"points".as_ptr().cast_mut(),
            c"outline".as_ptr().cast_mut(),
            c"pts".as_ptr().cast_mut(),
            c"polygon".as_ptr().cast_mut(),
            c"poly".as_ptr().cast_mut(),
            c"path".as_ptr().cast_mut(),
        ];
        let mut n: i32 = 0;
        pos = zeroed::<V>();
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32) && n == 0) {
                {
                    let a: *mut Json = get(o, *(&raw mut keys as *mut *mut i8).offset(k as isize));
                    {
                        let mut i: i32 = 0;
                        while i < count(a) {
                            {
                                let item: *mut Json = at(a, i);
                                if !get(item, c"x".as_ptr().cast_mut()).is_null()
                                    && !get(item, c"y".as_ptr().cast_mut()).is_null()
                                {
                                    pos = add(pos, xy(item));
                                    n += 1;
                                }
                            }
                            i += 1;
                        }
                    }
                }
                k += 1;
            }
        }
        if n == 0 {
            return false;
        }
        pos = mul(pos, 1.0f64 / (n as f64));
    }
    return inside(pos, room.p, room.n);
}

/* A working plan contains selected entities and hosted children. Exclude
bulky pictures, snapshots and layouts, which have no bearing on costs. */

unsafe fn takeoff_subset(p: *mut Json, scope: *mut Json) -> *mut Json {
    let work: *mut Json = node(OBJECT);
    let mut groups: [*mut i8; 24] = [
        c"walls".as_ptr().cast_mut(),
        c"openings".as_ptr().cast_mut(),
        c"objects".as_ptr().cast_mut(),
        c"roofPlanes".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"mepRuns".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"slabs".as_ptr().cast_mut(),
        c"piers".as_ptr().cast_mut(),
        c"paved".as_ptr().cast_mut(),
        c"fences".as_ptr().cast_mut(),
        c"terrainWalls".as_ptr().cast_mut(),
        c"skylights".as_ptr().cast_mut(),
        c"dormers".as_ptr().cast_mut(),
        c"countertops".as_ptr().cast_mut(),
        c"backsplashes".as_ptr().cast_mut(),
        c"framingLines".as_ptr().cast_mut(),
        c"framingMembers".as_ptr().cast_mut(),
        c"wires".as_ptr().cast_mut(),
        c"ceilingPlanes".as_ptr().cast_mut(),
        c"cornerTrims".as_ptr().cast_mut(),
        c"moldingPolylines".as_ptr().cast_mut(),
        c"roomTags".as_ptr().cast_mut(),
    ];
    let by_room: bool = is(
        scope,
        c"kind".as_ptr().cast_mut(),
        c"room".as_ptr().cast_mut(),
    );
    let tag: *mut Json = (if (by_room as i32) != 0 {
        find_id(
            get(p, c"roomTags".as_ptr().cast_mut()),
            text(scope, c"roomId".as_ptr().cast_mut()),
        )
    } else {
        null_mut::<Json>()
    });
    let level: *mut i8 = text(tag, c"levelId".as_ptr().cast_mut());
    let mut f: Faces = if !tag.is_null() {
        detect(p, level)
    } else {
        zeroed::<Faces>()
    };
    let ri: i32 = if !tag.is_null() {
        room_at(&raw mut f, pt(tag, c"at".as_ptr().cast_mut()))
    } else {
        (-1i32)
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(p) {
            {
                let item: *mut Json = at(p, i);
                let key: *mut i8 = (*item).key;
                if strcmp(key, c"materialsLists".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"materialsListRows".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"textures".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"layout".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"framing".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"cameras".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"walkPaths".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"cadBlocks".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"cadBlockDefs".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"annotations".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"cadShapes".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"dimensions".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"cadImports".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"cadData".as_ptr().cast_mut()) == 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if strcmp(key, c"terrain".as_ptr().cast_mut()) == 0 {
                    let mut keep: bool = false;
                    let refs: *mut Json = get(scope, c"refs".as_ptr().cast_mut());
                    {
                        let mut j: i32 = 0;
                        while j < count(refs) {
                            if is(
                                at(refs, j),
                                c"type".as_ptr().cast_mut(),
                                c"terrain".as_ptr().cast_mut(),
                            ) {
                                keep = true;
                            }
                            j += 1;
                        }
                    }
                    if !keep {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                }
                let mut filter: bool = false;
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[*mut i8; 24]>() / size_of::<*mut i8>()) as i32)) {
                        if strcmp(key, *(&raw mut groups as *mut *mut i8).offset(j as isize)) == 0 {
                            filter = true;
                        }
                        j += 1;
                    }
                }
                if !filter {
                    put(work, key, copy(item));
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let arr: *mut Json = put(work, key, node(ARRAY));
                {
                    let mut j: i32 = 0;
                    while j < count(item) {
                        {
                            let o: *mut Json = at(item, j);
                            let include: bool = (if (by_room as i32) != 0 {
                                ((ri >= 0
                                    && !(strcmp(key, c"walls".as_ptr().cast_mut()) == 0)
                                    && !(strcmp(key, c"roomTags".as_ptr().cast_mut()) == 0)
                                    && (in_room(o, *f.room.offset(ri as isize), level) as i32) != 0)
                                    as i32)
                            } else {
                                (((includes_item(scope, o) as i32) != 0
                                    || ((*text(o, c"wallId".as_ptr().cast_mut()) as i32) != 0
                                        && !find_id(
                                            get(scope, c"refs".as_ptr().cast_mut()),
                                            text(o, c"wallId".as_ptr().cast_mut()),
                                        )
                                        .is_null())
                                    || ((*text(o, c"dormerId".as_ptr().cast_mut()) as i32) != 0
                                        && !find_id(
                                            get(scope, c"refs".as_ptr().cast_mut()),
                                            text(o, c"dormerId".as_ptr().cast_mut()),
                                        )
                                        .is_null())) as i32)
                            }) != 0;
                            if include {
                                push(arr, copy(o));
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free_faces(&raw mut f);
    return work;
}

/* An opening needs its host to calculate the header, jacks and short
studs. Compare the same walls with and without those openings. Charge
only the extra stock. A selected wall already owns its full framing. */

unsafe fn opening_frame_costs(report: *mut Json, plan0: *mut Json, work: *mut Json) {
    let ops: *mut Json = get(work, c"openings".as_ptr().cast_mut());
    let walls: *mut Json = get(work, c"walls".as_ptr().cast_mut());
    let mut local: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if !find_id(walls, text(o, c"wallId".as_ptr().cast_mut())).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let w: *mut Json = host(plan0, o);
                if !framed_wall(plan0, w) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if local.is_null() {
                    local = node(OBJECT);
                    let mut keys: [*mut i8; 3] = [
                        c"levels".as_ptr().cast_mut(),
                        c"settings".as_ptr().cast_mut(),
                        c"wallTypes".as_ptr().cast_mut(),
                    ];
                    {
                        let mut k: i32 = 0;
                        while (k < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                            if !get(plan0, *(&raw mut keys as *mut *mut i8).offset(k as isize))
                                .is_null()
                            {
                                put(
                                    local,
                                    *(&raw mut keys as *mut *mut i8).offset(k as isize),
                                    copy(get(
                                        plan0,
                                        *(&raw mut keys as *mut *mut i8).offset(k as isize),
                                    )),
                                );
                            }
                            k += 1;
                        }
                    }
                }
                let hosts: *mut Json = ensure(local, c"walls".as_ptr().cast_mut(), ARRAY);
                if find_id(hosts, id(w)).is_null() {
                    push(hosts, copy(w));
                }
                push(
                    ensure(local, c"openings".as_ptr().cast_mut(), ARRAY),
                    copy(o),
                );
            }
            i += 1;
        }
    }
    if local.is_null() {
        return;
    }
    let with: *mut Json = node(OBJECT);
    let before: *mut Json = node(OBJECT);
    {
        let mut pass: i32 = 0;
        while pass < 2 {
            {
                if pass != 0 {
                    unset(local, c"openings".as_ptr().cast_mut());
                }
                let mut frame: HouseFrame =
                    build_frame(local, FRAME_WALL as u32, false, null_mut::<i8>());
                if frame.limited {
                    setbool(report, c"limited".as_ptr().cast_mut(), true);
                }
                {
                    let mut i: i32 = 0;
                    while i < frame.n {
                        takeoff_member(
                            if pass != 0 { before } else { with },
                            frame.items.offset(i as isize),
                        );
                        i += 1;
                    }
                }
                free_frame(&raw mut frame);
            }
            pass += 1;
        }
    }
    let rows: *mut Json = get(report, c"rows".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle5: while i < count(with) {
            {
                let r: *mut Json = at(with, i);
                let diff: f64 = ceil(num(r, c"qty".as_ptr().cast_mut()) - 1e-06f64)
                    - ceil(num(get(before, (*r).key), c"qty".as_ptr().cast_mut()) - 1e-06f64);
                let line: *mut Json = quantity(
                    rows,
                    text(r, c"category".as_ptr().cast_mut()),
                    (*r).key,
                    text(r, c"description".as_ptr().cast_mut()),
                    text(r, c"unit".as_ptr().cast_mut()),
                    diff,
                );
                if line.is_null() {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                rate(line, num(r, c"unitCost".as_ptr().cast_mut()));
                {
                    let mut k: i32 = 0;
                    while k < count(ops) {
                        if find_id(walls, text(at(ops, k), c"wallId".as_ptr().cast_mut())).is_null()
                        {
                            cost_ref(line, at(ops, k));
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    drop(before);
    drop(with);
    drop(local);
}

unsafe fn calculate(
    p: *mut Json,
    level: *mut i8,
    scope: *mut Json,
    details: *mut CostDetails,
    frame: *mut HouseFrame,
    catalog: bool,
) -> *mut Json {
    let report: *mut Json = node(OBJECT);
    let rows: *mut Json = put(report, c"rows".as_ptr().cast_mut(), node(OBJECT));
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let manual: *mut Json = get(p, c"materialsListRows".as_ptr().cast_mut());
    let base: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let floor1: *mut Json = site_floor(p);
    let by_room: bool = is(
        scope,
        c"kind".as_ptr().cast_mut(),
        c"room".as_ptr().cast_mut(),
    );
    let refs: *mut Json = get(scope, c"refs".as_ptr().cast_mut());
    let mut has_rooms: bool = by_room;
    let enclosed: *mut Json = if !scope.is_null() {
        node(ARRAY)
    } else {
        null_mut::<Json>()
    };
    let mut has_perimeter: bool = false;
    let selected_base: bool = !scope.is_null()
        && (flag(base, c"built".as_ptr().cast_mut()) as i32) != 0
        && (includes_item(scope, base) as i32) != 0;
    {
        let mut k: i32 = 0;
        while k < count(refs) {
            if is(
                at(refs, k),
                c"type".as_ptr().cast_mut(),
                c"room".as_ptr().cast_mut(),
            ) {
                has_rooms = true;
            }
            k += 1;
        }
    }
    let index: *mut WallIndex = wall_index(walls);
    let mut room: FinishRooms = zeroed::<FinishRooms>();
    if has_rooms {
        room.plan = node(OBJECT);
        room.ceilings = node(OBJECT);
    }
    let mut slab_area: f64 = 0.0f64;
    let mut crawl_area: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(levels) {
            {
                let l: *mut i8 = id(at(levels, i));
                if !has_rooms && !level.is_null() && !(strcmp(level, l) == 0) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut faces: Faces = detect(p, l);
                if faces.limited {
                    setbool(report, c"limited".as_ptr().cast_mut(), true);
                }
                if !details.is_null() {
                    (*details).level = at(levels, i);
                }
                object_parts(details, p, scope, &raw mut faces);
                let measures: *mut RoomMeasure = measure_rooms(app.lib, p, i, &raw mut faces);
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < faces.n {
                        {
                            let r: Room = *faces.room.offset(j as isize);
                            if (has_rooms as i32) != 0 && !is_platform(p, r.tag) {
                                ceiling_share(&raw mut room, r.tag, *measures.offset(j as isize));
                            }
                            let included: bool = includes_item(scope, r.tag);
                            let perimeter: bool = selected_room_walls(scope, &raw mut faces, j);
                            if perimeter {
                                has_perimeter = true;
                                if !r.tag.is_null() && !included {
                                    push(enclosed, copy(r.tag));
                                }
                            }
                            if (scope.is_null()
                                || (perimeter as i32) != 0
                                || (selected_base as i32) != 0)
                                && (flag(base, c"built".as_ptr().cast_mut()) as i32) != 0
                                && !is(
                                    base,
                                    c"type".as_ptr().cast_mut(),
                                    c"slab".as_ptr().cast_mut(),
                                )
                            {
                                if at(levels, i) == floor1
                                    && strcmp(
                                        room_kind(app.lib, p, r.tag),
                                        c"garage".as_ptr().cast_mut(),
                                    ) == 0
                                {
                                    slab_area += fabs(r.area);
                                }
                                if (is(base, c"levelId".as_ptr().cast_mut(), l) as i32) != 0
                                    && !is(
                                        r.tag,
                                        c"name".as_ptr().cast_mut(),
                                        c"Garage Slab".as_ptr().cast_mut(),
                                    )
                                {
                                    if is(
                                        base,
                                        c"type".as_ptr().cast_mut(),
                                        c"basement".as_ptr().cast_mut(),
                                    ) {
                                        slab_area += fabs(r.area);
                                    } else {
                                        crawl_area += fabs(r.area);
                                    }
                                }
                            }
                            if !included && !perimeter {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            if is_platform(p, r.tag) {
                                if scope.is_null() || (perimeter as i32) != 0 {
                                    deck_cost(p, rows, deck_layout(p, r.tag, &raw mut faces, j));
                                }
                            } else {
                                if !details.is_null() {
                                    (*details).room = j;
                                }
                                room_lines(
                                    details,
                                    p,
                                    rows,
                                    r,
                                    *measures.offset(j as isize),
                                    !included,
                                );
                            }
                        }
                        j += 1;
                    }
                }
                if has_rooms {
                    subfloor_share(&raw mut room, p, i, &raw mut faces, scope);
                }
                if !level.is_null() && !(strcmp(level, l) == 0) {
                    free(measures as *mut c_void);
                    free_faces(&raw mut faces);
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                {
                    let mut k: i32 = 0;
                    'cycle4: while k < count(walls) {
                        {
                            let w: *mut Json = at(walls, k);
                            if !is(w, c"levelId".as_ptr().cast_mut(), l) {
                                {
                                    k += 1;
                                    continue 'cycle4;
                                }
                            }
                            let include: bool = (includes_item(scope, w) as i32) != 0
                                || ((selected_base as i32) != 0
                                    && (flag(w, c"foundationAuto".as_ptr().cast_mut()) as i32)
                                        != 0
                                    && (is(base, c"levelId".as_ptr().cast_mut(), l) as i32) != 0);
                            let neighbors: *mut Json = nearby_walls(index, w);
                            wall_paint(
                                details,
                                &raw mut room,
                                p,
                                rows,
                                neighbors,
                                w,
                                &raw mut faces,
                                at(levels, i),
                                i > 0,
                                scope,
                                include,
                            );
                            if !include {
                                {
                                    k += 1;
                                    continue 'cycle4;
                                }
                            }
                            if is(
                                w,
                                c"kind".as_ptr().cast_mut(),
                                c"deck-railing".as_ptr().cast_mut(),
                            ) {
                                deck_cost(p, rows, deck_railing(p, w, &raw mut faces));
                            } else {
                                wall_lines(p, rows, neighbors, w, &raw mut faces);
                            }
                        }
                        k += 1;
                    }
                }
                let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    while j < count(ops) {
                        {
                            let o: *mut Json = at(ops, j);
                            let w: *mut Json = host(p, o);
                            if (is(w, c"levelId".as_ptr().cast_mut(), l) as i32) != 0
                                && ((includes_item(scope, w) as i32) != 0
                                    || (includes_item(scope, o) as i32) != 0)
                            {
                                opening_costs(rows, w, o, &raw mut faces);
                            }
                        }
                        j += 1;
                    }
                }
                if scope.is_null() {
                    let mut list: RailList = zeroed::<RailList>();
                    well_guards(p, i, &raw mut faces, &raw mut list);
                    rail_cost(rows, &raw mut list, true);
                }
                free(measures as *mut c_void);
                corner_costs(p, at(levels, i), &raw mut faces, rows, scope);
                free_faces(&raw mut faces);
            }
            i += 1;
        }
    }
    finish_wall_counts(rows);
    if has_rooms {
        rate(
            quantity(
                rows,
                c"Subfloor".as_ptr().cast_mut(),
                c"subfloor-osb-3-4".as_ptr().cast_mut(),
                c"3/4\" T&G OSB subfloor, 4x8 sheet".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                sheets(room.floor_area) - sheets(room.other_floor_area),
            ),
            38.0f64,
        );
    }
    free_wall_index(index);
    finish_sheets(&raw mut room, p, rows, scope);
    drop(room.plan);
    {
        let mut k: i32 = 0;
        'cycle6: while k < count(room.ceilings) {
            {
                let key: *mut i8 = (*at(room.ceilings, k)).key;
                let r: *mut Json = get(rows, key);
                if r.is_null() {
                    {
                        k += 1;
                        continue 'cycle6;
                    }
                }
                let full: f64 = num(room.ceilings, key);
                let qty: f64 = ceil(full - 1e-07f64)
                    - ceil(fmax(0.0f64, full - num(r, c"qty".as_ptr().cast_mut())) - 1e-07f64);
                if qty > 0.0f64 {
                    setnum(r, c"qty".as_ptr().cast_mut(), qty);
                } else {
                    unset(rows, key);
                }
            }
            k += 1;
        }
    }
    drop(room.ceilings);
    let all_trim: *mut Json = (if (has_rooms as i32) != 0 {
        molding_totals(p, null_mut::<i8>(), null_mut::<Json>())
    } else {
        null_mut::<Json>()
    });
    let trim: *mut Json = molding_totals(p, level, scope);
    {
        let mut i: i32 = 0;
        while i < count(trim) {
            {
                let r: *mut Json = at(trim, i);
                let mut order: f64 = num(r, c"order".as_ptr().cast_mut());
                {
                    let mut k: i32 = 0;
                    'cycle8: while k < count(all_trim) {
                        {
                            let total: *mut Json = at(all_trim, k);
                            if !is(
                                total,
                                c"code".as_ptr().cast_mut(),
                                text(r, c"code".as_ptr().cast_mut()),
                            ) || !is(
                                total,
                                c"label".as_ptr().cast_mut(),
                                text(r, c"label".as_ptr().cast_mut()),
                            ) {
                                {
                                    k += 1;
                                    continue 'cycle8;
                                }
                            }
                            let rest: f64 = fmax(
                                0.0f64,
                                num(total, c"length".as_ptr().cast_mut())
                                    - num(r, c"length".as_ptr().cast_mut()),
                            );
                            order = num(total, c"order".as_ptr().cast_mut())
                                - ceil((rest / 12.0f64) * 1.1f64 - 1e-06f64);
                            break 'cycle8;
                        }
                        k += 1;
                    }
                }
                let line: *mut Json = quantity(
                    rows,
                    c"Interior Trim".as_ptr().cast_mut(),
                    text(r, c"code".as_ptr().cast_mut()),
                    text(r, c"label".as_ptr().cast_mut()),
                    c"lf".as_ptr().cast_mut(),
                    order,
                );
                if !line.is_null() {
                    rate(line, num(r, c"unitCost".as_ptr().cast_mut()));
                    setstr(
                        line,
                        c"notes".as_ptr().cast_mut(),
                        text(r, c"hint".as_ptr().cast_mut()),
                    );
                }
            }
            i += 1;
        }
    }
    drop(all_trim);
    drop(trim);
    let work: *mut Json = if !scope.is_null() {
        takeoff_subset(p, scope)
    } else {
        p
    };
    {
        let mut i: i32 = 0;
        while i < count(enclosed) {
            push(
                ensure(work, c"roomTags".as_ptr().cast_mut(), ARRAY),
                copy(at(enclosed, i)),
            );
            i += 1;
        }
    }
    drop(enclosed);
    if !by_room && (level.is_null() || strcmp(level, id(floor1)) == 0) {
        selected_landscape(p, rows, scope);
    }
    other_lines(work, rows, level);
    electrical_costs(work, level, report);
    frame_costs(report, work, level, scope.is_null(), frame);
    if is(
        scope,
        c"kind".as_ptr().cast_mut(),
        c"selection".as_ptr().cast_mut(),
    ) {
        opening_frame_costs(report, p, work);
    }
    let posts: *mut Json = get(work, c"piers".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let mut volume: f64 = 0.0f64;
                let mut line: *mut Json = null_mut::<Json>();
                {
                    let mut j: i32 = 0;
                    'cycle11: while j < count(posts) {
                        {
                            let pier: *mut Json = at(posts, j);
                            if (!level.is_null()
                                && !is(pier, c"levelId".as_ptr().cast_mut(), level))
                                || (is(
                                    pier,
                                    c"shape".as_ptr().cast_mut(),
                                    c"square".as_ptr().cast_mut(),
                                ) as i32)
                                    != ((k != 0) as i32)
                            {
                                {
                                    j += 1;
                                    continue 'cycle11;
                                }
                            }
                            let w: f64 = number(
                                pier,
                                c"width".as_ptr().cast_mut(),
                                (if k != 0 { 24 } else { 12 }) as f64,
                            );
                            let h: f64 = number(
                                pier,
                                c"height".as_ptr().cast_mut(),
                                (if k != 0 { 8 } else { 24 }) as f64,
                            );
                            volume += (if k != 0 {
                                1.0f64
                            } else {
                                (3.141592653589793f64 * 0.25f64)
                            }) * w
                                * w
                                * h;
                            line = base_cost(
                                rows,
                                pier,
                                if k != 0 {
                                    c"pier-square".as_ptr().cast_mut()
                                } else {
                                    c"pier-round".as_ptr().cast_mut()
                                },
                                if k != 0 {
                                    c"Square pad".as_ptr().cast_mut()
                                } else {
                                    c"Round pier".as_ptr().cast_mut()
                                },
                                c"ea".as_ptr().cast_mut(),
                                1.0f64,
                                (if k != 0 { 60 } else { 45 }) as f64,
                            );
                        }
                        j += 1;
                    }
                }
                if !line.is_null() {
                    let mut note: [i8; 96] = [0; 96];
                    snprintf(
                        &raw mut note as *mut i8,
                        size_of::<[i8; 96]>(),
                        c"%.1f cy of concrete".as_ptr().cast_mut(),
                        ceil(volume / 4665.6f64 - 1e-08f64) / 10.0f64,
                    );
                    setstr(line, c"notes".as_ptr().cast_mut(), &raw mut note as *mut i8);
                }
            }
            k += 1;
        }
    }
    if scope.is_null() || (has_perimeter as i32) != 0 || (selected_base as i32) != 0 {
        foundation_cost(
            if (selected_base as i32) != 0 { p } else { work },
            rows,
            level,
            slab_area,
            crawl_area,
        );
    }
    finish_foundation_counts(rows);
    if !scope.is_null() {
        drop(work);
    }
    if scope.is_null() && !catalog {
        {
            let mut i: i32 = 0;
            'cycle12: while i < count(manual) {
                {
                    let m: *mut Json = at(manual, i);
                    if (*m).kind != OBJECT
                        || (!level.is_null() && !is(m, c"levelId".as_ptr().cast_mut(), level))
                    {
                        {
                            i += 1;
                            continue 'cycle12;
                        }
                    }
                    if count(rows) >= 4096 {
                        break 'cycle12;
                    }
                    let mut key: [i8; 40] = [0; 40];
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 40]>(),
                        c"#manual%d".as_ptr().cast_mut(),
                        i,
                    );
                    let r: *mut Json = put(rows, &raw mut key as *mut i8, copy(m));
                    setnum(r, c"manualIndex".as_ptr().cast_mut(), i as f64);
                }
                i += 1;
            }
        }
    }
    if count(rows) >= 4096 {
        setbool(report, c"limited".as_ptr().cast_mut(), true);
    }
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                let lid: *mut i8 = if !get(r, c"manualIndex".as_ptr().cast_mut()).is_null() {
                    text(r, c"levelId".as_ptr().cast_mut())
                } else {
                    (if !level.is_null() {
                        level
                    } else {
                        (if count(levels) == 1 {
                            id(at(levels, 0))
                        } else {
                            c"".as_ptr().cast_mut()
                        })
                    })
                };
                let l: *mut Json = find_id(levels, lid);
                if !l.is_null() && get(r, c"manualIndex".as_ptr().cast_mut()).is_null() {
                    setstr(r, c"levelId".as_ptr().cast_mut(), id(l));
                }
                setstr(
                    r,
                    c"floor".as_ptr().cast_mut(),
                    if !l.is_null() {
                        text(l, c"name".as_ptr().cast_mut())
                    } else {
                        (if !get(r, c"manualIndex".as_ptr().cast_mut()).is_null() {
                            c"".as_ptr().cast_mut()
                        } else {
                            c"All floors".as_ptr().cast_mut()
                        })
                    },
                );
                if get(r, c"manualIndex".as_ptr().cast_mut()).is_null()
                    && ((prefix(
                        text(r, c"code".as_ptr().cast_mut()),
                        c"drywall-ceiling".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        || (is(
                            r,
                            c"code".as_ptr().cast_mut(),
                            c"crown-tray".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || (is(
                            r,
                            c"code".as_ptr().cast_mut(),
                            c"coffer-beam".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || (is(
                            r,
                            c"code".as_ptr().cast_mut(),
                            c"trim-corner-board".as_ptr().cast_mut(),
                        ) as i32)
                            != 0)
                {
                    setnum(
                        r,
                        c"qty".as_ptr().cast_mut(),
                        ceil(num(r, c"qty".as_ptr().cast_mut()) - 1e-07f64),
                    );
                }
                price_line(p, r, catalog);
            }
            i += 1;
        }
    }
    if count(rows) > 1 {
        qsort(
            (*rows).child as *mut c_void,
            count(rows) as usize,
            size_of::<*mut Json>(),
            category_order as *mut c_void,
        );
    }
    list_summary(
        report,
        setting(
            get(p, c"estimateSettings".as_ptr().cast_mut()),
            c"taxRate".as_ptr().cast_mut(),
            0.0f64,
            0.0f64,
            100.0f64,
        ),
    );
    return report;
}

#[no_mangle]
pub unsafe extern "C" fn estimate(p: *mut Json, level: *mut i8) -> *mut Json {
    return calculate(
        p,
        level,
        null_mut::<Json>(),
        null_mut::<CostDetails>(),
        null_mut::<HouseFrame>(),
        false,
    );
}

#[no_mangle]
pub unsafe extern "C" fn catalog_estimate(p: *mut Json) -> *mut Json {
    return calculate(
        p,
        null_mut::<i8>(),
        null_mut::<Json>(),
        null_mut::<CostDetails>(),
        null_mut::<HouseFrame>(),
        true,
    );
}

unsafe fn report_copy(p: *mut Json, src: *mut Json) -> *mut Json {
    let report: *mut Json = node(OBJECT);
    let rows: *mut Json = put(report, c"rows".as_ptr().cast_mut(), node(ARRAY));
    let saved: *mut Json = get(src, c"rows".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(saved) {
            {
                let a: *mut Json = at(saved, i);
                if (*a).kind != OBJECT {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if count(rows) >= 4096 {
                    setbool(report, c"limited".as_ptr().cast_mut(), true);
                    break 'cycle1;
                }
                let r: *mut Json = push(rows, copy(a));
                setstr(
                    r,
                    c"description".as_ptr().cast_mut(),
                    text(a, c"item".as_ptr().cast_mut()),
                );
                setstr(
                    r,
                    c"source".as_ptr().cast_mut(),
                    c"Report".as_ptr().cast_mut(),
                );
                setnum(r, c"reportIndex".as_ptr().cast_mut(), i as f64);
                line_amounts(r);
            }
            i += 1;
        }
    }
    list_summary(
        report,
        setting(
            get(p, c"estimateSettings".as_ptr().cast_mut()),
            c"taxRate".as_ptr().cast_mut(),
            0.0f64,
            0.0f64,
            100.0f64,
        ),
    );
    return report;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct OrderFraction {
    pub part: *mut Json,
    pub fraction: f64,
    pub order: i32,
}
unsafe extern "C" fn order_fraction(x: *mut c_void, y: *mut c_void) -> i32 {
    let a: *mut OrderFraction = x as *mut OrderFraction;
    let b: *mut OrderFraction = y as *mut OrderFraction;
    let delta: f64 = (*a).fraction - (*b).fraction;
    return if fabs(delta) < 1e-12f64 {
        ((*a).order - (*b).order)
    } else {
        (if delta > 0.0f64 { (-1i32) } else { 1 })
    };
}

/* Keep the plan order authoritative. Round whole pieces only after the
shares are known, with matching fractions awarded in level order. */

unsafe fn allocate_order(g: *mut Json, line: *mut Json) {
    let n: i32 = count(g);
    if n == 0 {
        return;
    }
    let total: f64 = num(line, c"qty".as_ptr().cast_mut());
    let mut raw: f64 = 0.0f64;
    let mut largest: *mut Json = at(g, 0);
    {
        let mut i: i32 = 0;
        while i < count(g) {
            {
                let part: *mut Json = at(g, i);
                raw += num(part, c"qty".as_ptr().cast_mut());
                if num(part, c"qty".as_ptr().cast_mut()) > num(largest, c"qty".as_ptr().cast_mut())
                {
                    largest = part;
                }
            }
            i += 1;
        }
    }
    if total > raw {
        setnum(
            largest,
            c"qty".as_ptr().cast_mut(),
            (num(largest, c"qty".as_ptr().cast_mut()) + total) - raw,
        );
        raw = total;
    }
    let pieces: bool = is(line, c"unit".as_ptr().cast_mut(), c"ea".as_ptr().cast_mut());
    let order: *mut OrderFraction = ((if (pieces as i32) != 0 {
        resize(
            null_mut::<c_void>(),
            ((n as usize) * size_of::<OrderFraction>()),
        )
    } else {
        null_mut::<c_void>()
    }) as *mut OrderFraction);
    {
        let mut pass: i32 = 0;
        while pass < 2 {
            {
                let key: *mut i8 = if pass != 0 {
                    c"extra".as_ptr().cast_mut()
                } else {
                    c"qty".as_ptr().cast_mut()
                };
                let budget: f64 = num(line, key);
                let den: f64 = if pass != 0 { total } else { raw };
                let mut left: f64 = budget;
                {
                    let mut k: i32 = 0;
                    while k < count(g) {
                        {
                            let part: *mut Json = at(g, k);
                            let q: f64 = if den > 0.0f64 {
                                ((budget * num(part, c"qty".as_ptr().cast_mut())) / den)
                            } else {
                                (if k == 0 { budget } else { 0.0f64 })
                            };
                            let given: f64 = if (pieces as i32) != 0 {
                                floor(q + 1e-06f64)
                            } else {
                                (if k == n - 1 { left } else { q })
                            };
                            setnum(part, key, given);
                            left -= given;
                            if pieces {
                                (*order.offset(k as isize)) = OrderFraction {
                                    part: part,
                                    fraction: q - given,
                                    order: k,
                                };
                            }
                        }
                        k += 1;
                    }
                }
                if (pieces as i32) != 0 && left > 0.5f64 {
                    qsort(
                        order as *mut c_void,
                        n as usize,
                        size_of::<OrderFraction>(),
                        order_fraction as *mut c_void,
                    );
                    {
                        let mut k: i32 = 0;
                        while k < n && left > 0.5f64 {
                            {
                                let part: *mut Json = (*order.offset(k as isize)).part;
                                setnum(part, key, num(part, key) + 1.0f64);
                            }
                            {
                                k += 1;
                                left -= 1.0
                            };
                        }
                    }
                }
            }
            pass += 1;
        }
    }
    free(order as *mut c_void);
}

unsafe fn apply_order(p: *mut Json, r: *mut Json, part: *mut Json) {
    setnum(
        r,
        c"qty".as_ptr().cast_mut(),
        num(part, c"qty".as_ptr().cast_mut()),
    );
    setnum(
        r,
        c"extra".as_ptr().cast_mut(),
        num(part, c"extra".as_ptr().cast_mut()),
    );
    setstr(
        r,
        c"floor".as_ptr().cast_mut(),
        text(part, c"floor".as_ptr().cast_mut()),
    );
    if (*text(part, c"levelId".as_ptr().cast_mut())) != 0 {
        setstr(
            r,
            c"levelId".as_ptr().cast_mut(),
            text(part, c"levelId".as_ptr().cast_mut()),
        );
    }
    if (*text(part, c"roomId".as_ptr().cast_mut())) != 0 {
        setstr(
            r,
            c"roomId".as_ptr().cast_mut(),
            text(part, c"roomId".as_ptr().cast_mut()),
        );
    }
    let edit: *mut Json = get(
        get(p, c"costs".as_ptr().cast_mut()),
        text(r, c"code".as_ptr().cast_mut()),
    );
    if (*text(part, c"label".as_ptr().cast_mut()) as i32) != 0
        && get(edit, c"label".as_ptr().cast_mut()).is_null()
    {
        setstr(
            r,
            c"label".as_ptr().cast_mut(),
            text(part, c"label".as_ptr().cast_mut()),
        );
    }
    if get(edit, c"notes".as_ptr().cast_mut()).is_null() {
        if num(part, c"area".as_ptr().cast_mut()) > 0.0f64 {
            paint_note(p, r, num(part, c"area".as_ptr().cast_mut()));
        } else if (*text(part, c"notes".as_ptr().cast_mut())) != 0 {
            setstr(
                r,
                c"notes".as_ptr().cast_mut(),
                text(part, c"notes".as_ptr().cast_mut()),
            );
        }
    }
    if !get(part, c"refs".as_ptr().cast_mut()).is_null() {
        put(
            r,
            c"refs".as_ptr().cast_mut(),
            copy(get(part, c"refs".as_ptr().cast_mut())),
        );
    }
    line_amounts(r);
}

unsafe fn floor_orders(p: *mut Json, report: *mut Json, frame: *mut HouseFrame) -> *mut Json {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let out: *mut Json = node(OBJECT);
    let rows: *mut Json = get(report, c"rows".as_ptr().cast_mut());
    let mut allocations: i32 = 0;
    {
        let mut k: i32 = 0;
        'cycle1: while k < count(levels) {
            {
                let l: *mut Json = at(levels, k);
                let part: *mut Json = calculate(
                    p,
                    id(l),
                    null_mut::<Json>(),
                    null_mut::<CostDetails>(),
                    frame,
                    false,
                );
                let lines: *mut Json = get(part, c"rows".as_ptr().cast_mut());
                if flag(part, c"limited".as_ptr().cast_mut()) {
                    setbool(report, c"limited".as_ptr().cast_mut(), true);
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(lines) {
                        {
                            let line: *mut Json = at(lines, j);
                            if !get(line, c"manualIndex".as_ptr().cast_mut()).is_null()
                                || get(rows, (*line).key).is_null()
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if {
                                let place = &raw mut allocations;
                                *place += 1;
                                *place
                            } > 4096 * 4
                            {
                                setbool(report, c"limited".as_ptr().cast_mut(), true);
                                break 'cycle2;
                            }
                            let g: *mut Json = ensure(out, (*line).key, ARRAY);
                            let share: *mut Json = push(g, node(OBJECT));
                            setstr(share, c"levelId".as_ptr().cast_mut(), id(l));
                            setstr(
                                share,
                                c"floor".as_ptr().cast_mut(),
                                text(l, c"name".as_ptr().cast_mut()),
                            );
                            setnum(
                                share,
                                c"qty".as_ptr().cast_mut(),
                                num(line, c"qty".as_ptr().cast_mut()),
                            );
                            if !get(line, c"notes".as_ptr().cast_mut()).is_null() {
                                setstr(
                                    share,
                                    c"notes".as_ptr().cast_mut(),
                                    text(line, c"notes".as_ptr().cast_mut()),
                                );
                            }
                            if !get(line, c"area".as_ptr().cast_mut()).is_null() {
                                setnum(
                                    share,
                                    c"area".as_ptr().cast_mut(),
                                    num(line, c"area".as_ptr().cast_mut()),
                                );
                            }
                            if !get(line, c"refs".as_ptr().cast_mut()).is_null() {
                                put(
                                    share,
                                    c"refs".as_ptr().cast_mut(),
                                    copy(get(line, c"refs".as_ptr().cast_mut())),
                                );
                            }
                        }
                        j += 1;
                    }
                }
                drop(part);
                if allocations > 4096 * 4 {
                    break 'cycle1;
                }
            }
            k += 1;
        }
    }
    return out;
}

unsafe fn describe_floors(line: *mut Json, g: *mut Json) {
    let mut first: *mut Json = null_mut::<Json>();
    let mut second: *mut Json = null_mut::<Json>();
    let mut n: i32 = 0;
    {
        let mut k: i32 = 0;
        'cycle1: while k < count(g) {
            {
                let x: *mut Json = at(g, k);
                if num(x, c"qty".as_ptr().cast_mut()) <= 1e-08f64
                    && num(x, c"extra".as_ptr().cast_mut()) <= 1e-08f64
                {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                if n == 0 {
                    first = x;
                }
                if n == 1 {
                    second = x;
                }
                n += 1;
            }
            k += 1;
        }
    }
    if first.is_null() {
        return;
    }
    if n == 1 {
        setstr(
            line,
            c"floor".as_ptr().cast_mut(),
            text(first, c"floor".as_ptr().cast_mut()),
        );
        setstr(
            line,
            c"levelId".as_ptr().cast_mut(),
            text(first, c"levelId".as_ptr().cast_mut()),
        );
    } else {
        let mut label: [i8; 384] = [0; 384];
        if n == 2 {
            snprintf(
                &raw mut label as *mut i8,
                size_of::<[i8; 384]>(),
                c"%s, %s".as_ptr().cast_mut(),
                text(first, c"floor".as_ptr().cast_mut()),
                text(second, c"floor".as_ptr().cast_mut()),
            );
        } else {
            snprintf(
                &raw mut label as *mut i8,
                size_of::<[i8; 384]>(),
                c"%d floors".as_ptr().cast_mut(),
                n,
            );
        }
        setstr(
            line,
            c"_firstLevel".as_ptr().cast_mut(),
            text(first, c"levelId".as_ptr().cast_mut()),
        );
        setstr(
            line,
            c"floor".as_ptr().cast_mut(),
            &raw mut label as *mut i8,
        );
    }
}

unsafe fn build_list(p: *mut Json, source: *mut Json, sum: bool) -> *mut Json {
    if is(
        source,
        c"kind".as_ptr().cast_mut(),
        c"report".as_ptr().cast_mut(),
    ) {
        return report_copy(p, source);
    }
    let scope: *mut Json = get(source, c"scope".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let level: bool = is(
        scope,
        c"kind".as_ptr().cast_mut(),
        c"level".as_ptr().cast_mut(),
    );
    let room: bool = is(
        scope,
        c"kind".as_ptr().cast_mut(),
        c"room".as_ptr().cast_mut(),
    );
    let selected: bool = (room as i32) != 0
        || (is(
            scope,
            c"kind".as_ptr().cast_mut(),
            c"selection".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let wanted: *mut i8 = (if (level as i32) != 0 {
        text(scope, c"levelId".as_ptr().cast_mut())
    } else {
        null_mut::<i8>()
    });
    let tag: *mut Json = (if (room as i32) != 0 {
        find_id(
            get(p, c"roomTags".as_ptr().cast_mut()),
            text(scope, c"roomId".as_ptr().cast_mut()),
        )
    } else {
        null_mut::<Json>()
    });
    if ((room as i32) != 0 && tag.is_null())
        || ((level as i32) != 0 && find_id(levels, wanted).is_null())
    {
        return report_copy(p, null_mut::<Json>());
    }
    let mut detail: CostDetails = CostDetails {
        parts: (if (sum as i32) != 0 {
            null_mut::<Json>()
        } else {
            node(OBJECT)
        }),
        ..zeroed()
    };
    let split_floors: bool = !selected && count(levels) > 1;
    let mut frame: HouseFrame = zeroed::<HouseFrame>();
    if split_floors {
        frame = build_frame(p, FRAME_EVERY as u32, false, null_mut::<i8>());
    }
    let all: *mut Json = calculate(
        p,
        (if (room as i32) != 0 {
            text(tag, c"levelId".as_ptr().cast_mut())
        } else {
            null_mut::<i8>()
        }),
        (if (selected as i32) != 0 {
            scope
        } else {
            null_mut::<Json>()
        }),
        (if (sum as i32) != 0 {
            null_mut::<CostDetails>()
        } else {
            (&raw mut detail)
        }),
        (if (split_floors as i32) != 0 {
            (&raw mut frame)
        } else {
            null_mut::<HouseFrame>()
        }),
        false,
    );
    let rows: *mut Json = get(all, c"rows".as_ptr().cast_mut());
    let shares: *mut Json = (if (split_floors as i32) != 0 {
        floor_orders(p, all, &raw mut frame)
    } else {
        null_mut::<Json>()
    });
    if split_floors {
        free_frame(&raw mut frame);
    }
    if detail.limited {
        setbool(all, c"limited".as_ptr().cast_mut(), true);
    }
    let split: *mut Json = (if (sum as i32) != 0 {
        null_mut::<Json>()
    } else {
        node(ARRAY)
    });
    let base: *mut Json = site_floor(p);
    {
        let mut j: i32 = 0;
        'cycle1: while j < count(rows) {
            let line: *mut Json = at(rows, j);
            let mut g: *mut Json = get(shares, (*line).key);
            let parts: *mut Json = get(detail.parts, (*line).key);
            let manual: bool = (get(line, c"manualIndex".as_ptr().cast_mut())
                != (null_mut::<c_void>() as *mut Json));
            if (split_floors as i32) != 0 && !manual && g.is_null() {
                g = ensure(shares, (*line).key, ARRAY);
                let x: *mut Json = push(g, node(OBJECT));
                setstr(x, c"levelId".as_ptr().cast_mut(), id(base));
                setstr(
                    x,
                    c"floor".as_ptr().cast_mut(),
                    text(base, c"name".as_ptr().cast_mut()),
                );
                setnum(
                    x,
                    c"qty".as_ptr().cast_mut(),
                    num(line, c"qty".as_ptr().cast_mut()),
                );
            }
            if !g.is_null() {
                allocate_order(g, line);
            }
            if level {
                let mut part: *mut Json = null_mut::<Json>();
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < count(g) {
                        if is(at(g, k), c"levelId".as_ptr().cast_mut(), wanted) {
                            part = at(g, k);
                            break 'cycle2;
                        }
                        k += 1;
                    }
                }
                if (((manual as i32) != 0 && !is(line, c"levelId".as_ptr().cast_mut(), wanted))
                    || (!g.is_null()
                        && (part.is_null()
                            || (num(part, c"qty".as_ptr().cast_mut()) <= 1e-08f64
                                && num(part, c"extra".as_ptr().cast_mut()) <= 1e-08f64))))
                {
                    remove_at(rows, j);
                    {
                        continue 'cycle1;
                    }
                }
                if !part.is_null() {
                    apply_order(p, line, part);
                }
                g = null_mut::<Json>();
                {
                    let mut k: i32 = count(parts) - 1;
                    while k >= 0 {
                        if !is(at(parts, k), c"levelId".as_ptr().cast_mut(), wanted) {
                            remove_at(parts, k);
                        }
                        k -= 1;
                    }
                }
            } else if !g.is_null() {
                describe_floors(line, g);
            }
            if !sum {
                if count(parts) != 0 && !detail.limited {
                    g = parts;
                    allocate_order(g, line);
                }
                let n: i32 = count(g);
                {
                    let mut k: i32 = 0;
                    'cycle4: while k < (if n != 0 { n } else { 1 }) {
                        {
                            let part: *mut Json = at(g, k);
                            if !part.is_null()
                                && num(part, c"qty".as_ptr().cast_mut()) <= 1e-08f64
                                && num(part, c"extra".as_ptr().cast_mut()) <= 1e-08f64
                            {
                                {
                                    k += 1;
                                    continue 'cycle4;
                                }
                            }
                            if count(split) >= 4096 {
                                setbool(all, c"limited".as_ptr().cast_mut(), true);
                                break 'cycle4;
                            }
                            let r: *mut Json = push(split, copy(line));
                            if !part.is_null() {
                                apply_order(p, r, part);
                            }
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
    drop(detail.parts);
    drop(shares);
    if !split.is_null() {
        put(all, c"rows".as_ptr().cast_mut(), split);
    }
    if (level as i32) != 0 || !sum {
        list_summary(all, num(all, c"taxRate".as_ptr().cast_mut()));
    }
    return all;
}

/* Calculating a room list must not create a persistent tag or an undo
step. Resolve automatic rooms by the saved point on a temporary view. */

#[no_mangle]
pub unsafe extern "C" fn materials_list(p: *mut Json, source: *mut Json, sum: bool) -> *mut Json {
    let scope: *mut Json = get(source, c"scope".as_ptr().cast_mut());
    let refs: *mut Json = get(scope, c"refs".as_ptr().cast_mut());
    let single: bool = is(
        scope,
        c"kind".as_ptr().cast_mut(),
        c"room".as_ptr().cast_mut(),
    );
    let mut resolve: bool =
        (single as i32) != 0 && !get(scope, c"at".as_ptr().cast_mut()).is_null();
    {
        let mut k: i32 = 0;
        while k < count(refs) {
            if (is(
                at(refs, k),
                c"type".as_ptr().cast_mut(),
                c"room".as_ptr().cast_mut(),
            ) as i32)
                != 0
                && !get(at(refs, k), c"at".as_ptr().cast_mut()).is_null()
            {
                resolve = true;
            }
            k += 1;
        }
    }
    let tags: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
    if !resolve
        || tags.is_null()
        || (is(
            source,
            c"kind".as_ptr().cast_mut(),
            c"report".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return build_list(p, source, sum);
    }
    let local: *mut Json = node(OBJECT);
    let spec: *mut Json = put(local, c"scope".as_ptr().cast_mut(), copy(scope));
    let mut view: Json = *p;
    view.cap = view.n;
    view.child = (resize(
        null_mut::<c_void>(),
        ((view.n as usize) * size_of::<*mut Json>()),
    ) as *mut *mut Json);
    let temp: *mut Json = copy(tags);
    {
        let mut i: i32 = 0;
        while i < count(p) {
            (*view.child.offset(i as isize)) = if at(p, i) == tags { temp } else { at(p, i) };
            i += 1;
        }
    }
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let selected: *mut Json = get(spec, c"refs".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        while k < count(levels) {
            {
                let level: *mut Json = at(levels, k);
                let mut f: Faces = zeroed::<Faces>();
                let mut scanned: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle4: while (j
                        < (if (single as i32) != 0 {
                            1
                        } else {
                            count(selected)
                        }))
                    {
                        {
                            let ref_: *mut Json = if (single as i32) != 0 {
                                spec
                            } else {
                                at(selected, j)
                            };
                            let key: *mut i8 = if (single as i32) != 0 {
                                c"roomId".as_ptr().cast_mut()
                            } else {
                                c"id".as_ptr().cast_mut()
                            };
                            if (!single
                                && !is(
                                    ref_,
                                    c"type".as_ptr().cast_mut(),
                                    c"room".as_ptr().cast_mut(),
                                ))
                                || !is(ref_, c"levelId".as_ptr().cast_mut(), id(level))
                                || get(ref_, c"at".as_ptr().cast_mut()).is_null()
                                || (*text(ref_, key)) == 0
                                || !find_id(temp, text(ref_, key)).is_null()
                            {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            if !scanned {
                                f = detect(&raw mut view, id(level));
                                scanned = true;
                            }
                            let index: i32 =
                                room_at(&raw mut f, pt(ref_, c"at".as_ptr().cast_mut()));
                            if index < 0 {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            let r: *mut Room = f.room.offset(index as isize);
                            if !(*r).tag.is_null() {
                                setstr(ref_, key, id((*r).tag));
                            } else {
                                (*r).tag = push(temp, node(OBJECT));
                                setstr((*r).tag, c"id".as_ptr().cast_mut(), text(ref_, key));
                                setstr((*r).tag, c"levelId".as_ptr().cast_mut(), id(level));
                                setpt((*r).tag, c"at".as_ptr().cast_mut(), (*r).label);
                            }
                        }
                        j += 1;
                    }
                }
                free_faces(&raw mut f);
            }
            k += 1;
        }
    }
    let list: *mut Json = build_list(&raw mut view, local, sum);
    drop(temp);
    free(view.child as *mut c_void);
    drop(local);
    return list;
}

#[no_mangle]
pub unsafe extern "C" fn estimate_csv(f: *mut c_void) -> bool {
    let report: *mut Json = estimate(plan(), null_mut::<i8>());
    let rows: *mut Json = get(report, c"rows".as_ptr().cast_mut());
    if flag(report, c"limited".as_ptr().cast_mut()) {
        drop(report);
        return false;
    }
    fputs(c"\xef\xbb\xbfCategory,Code,Item,Supplier,Unit,Count,Extra,Price,Markup %,Labor,Equipment,Material total,Markup total,Labor total,Equipment total,Line total,Status\r\n".as_ptr().cast_mut(), f);
    let mut columns: [*mut i8; 16] = [
        c"category".as_ptr().cast_mut(),
        c"code".as_ptr().cast_mut(),
        c"description".as_ptr().cast_mut(),
        c"supplier".as_ptr().cast_mut(),
        c"unit".as_ptr().cast_mut(),
        c"qty".as_ptr().cast_mut(),
        c"extra".as_ptr().cast_mut(),
        c"unitCost".as_ptr().cast_mut(),
        c"markup".as_ptr().cast_mut(),
        c"labor".as_ptr().cast_mut(),
        c"equipment".as_ptr().cast_mut(),
        c"material".as_ptr().cast_mut(),
        c"markupAmount".as_ptr().cast_mut(),
        c"laborAmount".as_ptr().cast_mut(),
        c"equipmentAmount".as_ptr().cast_mut(),
        c"subtotal".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[*mut i8; 16]>() / size_of::<*mut i8>()) as i32)) {
                        {
                            if j != 0 {
                                fputc(44, f);
                            }
                            if j < 5 {
                                csv_cell(
                                    f,
                                    text(r, *(&raw mut columns as *mut *mut i8).offset(j as isize)),
                                );
                            } else {
                                fprintf(
                                    f,
                                    if j < 7 {
                                        c"%.6f".as_ptr().cast_mut()
                                    } else {
                                        c"%.2f".as_ptr().cast_mut()
                                    },
                                    num(r, *(&raw mut columns as *mut *mut i8).offset(j as isize)),
                                );
                            }
                        }
                        j += 1;
                    }
                }
                fprintf(
                    f,
                    c",%s\r\n".as_ptr().cast_mut(),
                    if (flag(r, c"missing".as_ptr().cast_mut()) as i32) != 0 {
                        c"Missing price".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                );
            }
            i += 1;
        }
    }
    fprintf(f, c"Subtotal,,,,,,,,,,,,,,,%.2f\r\nTax on materials,,,,,,,,,,,,,,,%.2f\r\nTotal (USD),,,,,,,,,,,,,,,%.2f\r\n".as_ptr().cast_mut(), num(report, c"subtotal".as_ptr().cast_mut()), num(report, c"tax".as_ptr().cast_mut()), num(report, c"total".as_ptr().cast_mut()));
    drop(report);
    return ferror(f) == 0;
}
