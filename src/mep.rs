use crate::*;
unsafe fn mep(group: *mut i8) -> *mut Json {
    return get(get(app.lib.data, c"mep".as_ptr().cast_mut()), group);
}

#[no_mangle]
pub unsafe extern "C" fn run_info(o: *mut Json) -> *mut Json {
    return get(
        mep(c"kinds".as_ptr().cast_mut()),
        text(o, c"kind".as_ptr().cast_mut()),
    );
}

unsafe fn air(o: *mut Json) -> bool {
    return is(
        run_info(o),
        c"family".as_ptr().cast_mut(),
        c"duct".as_ptr().cast_mut(),
    );
}

unsafe fn rectangular(o: *mut Json) -> bool {
    return (air(o) as i32) != 0
        && !is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"flex-duct".as_ptr().cast_mut(),
        )
        && (is(o, c"shape".as_ptr().cast_mut(), c"rect".as_ptr().cast_mut()) as i32) != 0;
}

unsafe fn compatible(mat: *mut Json, kind: *mut i8) -> bool {
    let systems: *mut Json = get(mat, c"kinds".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(systems) {
            if strcmp(str(at(systems, i)), kind) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn run_material(o: *mut Json) -> *mut Json {
    let list: *mut Json = mep(c"materials".as_ptr().cast_mut());
    let mat: *mut Json = find_id(list, text(o, c"material".as_ptr().cast_mut()));
    return if (compatible(mat, text(o, c"kind".as_ptr().cast_mut())) as i32) != 0 {
        mat
    } else {
        find_id(
            list,
            text(run_info(o), c"defaultMaterial".as_ptr().cast_mut()),
        )
    };
}

#[no_mangle]
pub unsafe extern "C" fn run_width(o: *mut Json) -> f64 {
    let s: f64 = num(o, c"size".as_ptr().cast_mut());
    if air(o) {
        return if (rectangular(o) as i32) != 0 {
            number(o, c"ductWidth".as_ptr().cast_mut(), 12.0f64)
        } else {
            s
        };
    }
    let mat: *mut Json = run_material(o);
    if (is(mat, c"id".as_ptr().cast_mut(), c"abs".as_ptr().cast_mut()) as i32) != 0
        || (is(mat, c"id".as_ptr().cast_mut(), c"pvc".as_ptr().cast_mut()) as i32) != 0
        || (is(
            mat,
            c"id".as_ptr().cast_mut(),
            c"black-iron".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            mat,
            c"id".as_ptr().cast_mut(),
            c"cast-iron".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let mut nominal: [f64; 9] = [
            0.5f64, 0.75f64, 1.0f64, 1.25f64, 1.5f64, 2.0f64, 2.5f64, 3.0f64, 4.0f64,
        ];
        let mut diameter: [f64; 9] = [
            0.84f64, 1.05f64, 1.315f64, 1.66f64, 1.9f64, 2.375f64, 2.875f64, 3.5f64, 4.5f64,
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[f64; 9]>() / size_of::<f64>()) as i32)) {
                if (fabs((*(&raw mut nominal as *mut f64).offset(i as isize)) - s) < 1e-05f64) {
                    return *(&raw mut diameter as *mut f64).offset(i as isize);
                }
                i += 1;
            }
        }
        return s * 1.15f64;
    }
    return s + 0.125f64;
}

#[no_mangle]
pub unsafe extern "C" fn run_size(o: *mut Json, metric: bool, out: *mut i8) {
    let size: f64 = clamp(num(o, c"size".as_ptr().cast_mut()), 0.0f64, 1000000.0f64);
    if !air(o) {
        let ticks: i32 = round(size * 8.0f64) as i32;
        let whole: i32 = ticks / 8;
        let n: i32 = ticks % 8;
        let divisor: i32 = if (n % 4) == 0 {
            4
        } else {
            (if (n % 2) == 0 { 2 } else { 1 })
        };
        if n == 0 {
            snprintf(out, 80usize, c"%d\"".as_ptr().cast_mut(), whole);
        } else if whole == 0 {
            snprintf(
                out,
                80usize,
                c"%d/%d\"".as_ptr().cast_mut(),
                n / divisor,
                8 / divisor,
            );
        } else {
            snprintf(
                out,
                80usize,
                c"%d-%d/%d\"".as_ptr().cast_mut(),
                whole,
                n / divisor,
                8 / divisor,
            );
        }
    } else if rectangular(o) {
        let w: f64 = run_width(o);
        let h: f64 = number(o, c"ductHeight".as_ptr().cast_mut(), 8.0f64);
        if metric {
            snprintf(
                out,
                80usize,
                c"%.0fx%.0f".as_ptr().cast_mut(),
                round(w * 25.4f64),
                round(h * 25.4f64),
            );
        } else {
            snprintf(
                out,
                80usize,
                c"%gx%g".as_ptr().cast_mut(),
                round(w * 100.0f64) * 0.01f64,
                round(h * 100.0f64) * 0.01f64,
            );
        }
    } else if metric {
        snprintf(
            out,
            80usize,
            c"\xc3\x98%.0f".as_ptr().cast_mut(),
            round(size * 25.4f64),
        );
    } else {
        snprintf(
            out,
            80usize,
            c"%g\" \xc3\x98".as_ptr().cast_mut(),
            round(size * 100.0f64) * 0.01f64,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn run_label(o: *mut Json, out: *mut i8) {
    let mut size: [i8; 80] = [0; 80];
    run_size(o, units(plan()) >= MM, &raw mut size as *mut i8);
    if (*text(o, c"label".as_ptr().cast_mut())) != 0 {
        snprintf(
            out,
            160usize,
            c"%s".as_ptr().cast_mut(),
            text(o, c"label".as_ptr().cast_mut()),
        );
    } else {
        snprintf(
            out,
            160usize,
            c"%s %s".as_ptr().cast_mut(),
            &raw mut size as *mut i8,
            text(run_info(o), c"abbr".as_ptr().cast_mut()),
        );
    }
}

unsafe fn clean_run(pts: *mut Json) {
    if pts.is_null() || (*pts).kind != ARRAY {
        return;
    }
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(pts) {
            {
                let j: *mut Json = at(pts, i);
                let q: V = xy(j);
                if (!(fpclassify(
                    2,
                    1,
                    -1i32,
                    -2i32,
                    0,
                    number(j, c"x".as_ptr().cast_mut(), f32::NAN as f64) as f64,
                ) <= 0)
                    || !(fpclassify(
                        2,
                        1,
                        -1i32,
                        -2i32,
                        0,
                        number(j, c"y".as_ptr().cast_mut(), f32::NAN as f64) as f64,
                    ) <= 0)
                    || (n != 0 && dist(xy(at(pts, n - 1)), q) <= 0.05f64))
                {
                    drop(j);
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if n >= 2 {
                    let b: V = xy(at(pts, n - 1));
                    let u: V = sub(b, xy(at(pts, n - 2)));
                    let w: V = sub(q, b);
                    if dot(u, w) > 0.0f64 && fabs(cross(u, w)) <= 1e-06f64 * length(u) * length(w) {
                        drop(at(pts, n - 1));
                        n -= 1;
                    }
                }
                (*(*pts).child.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = j;
            }
            i += 1;
        }
    }
    (*pts).n = n;
}

unsafe fn clean_spec(r: *mut Json) {
    if run_info(r).is_null() {
        setstr(r, c"kind".as_ptr().cast_mut(), c"cold".as_ptr().cast_mut());
    }
    let k: *mut Json = run_info(r);
    if num(r, c"size".as_ptr().cast_mut()) <= 0.0f64 {
        setnum(
            r,
            c"size".as_ptr().cast_mut(),
            num(k, c"defaultSize".as_ptr().cast_mut()),
        );
    }
    if !is(
        r,
        c"elevation".as_ptr().cast_mut(),
        c"custom".as_ptr().cast_mut(),
    ) && !is(
        r,
        c"elevation".as_ptr().cast_mut(),
        c"joists".as_ptr().cast_mut(),
    ) && !is(
        r,
        c"elevation".as_ptr().cast_mut(),
        c"ceiling".as_ptr().cast_mut(),
    ) {
        setstr(
            r,
            c"elevation".as_ptr().cast_mut(),
            text(k, c"defaultElevation".as_ptr().cast_mut()),
        );
    }
    if !air(r) {
        unset(r, c"shape".as_ptr().cast_mut());
        unset(r, c"ductWidth".as_ptr().cast_mut());
        unset(r, c"ductHeight".as_ptr().cast_mut());
    } else if rectangular(r) {
        if num(r, c"ductWidth".as_ptr().cast_mut()) <= 0.0f64 {
            setnum(r, c"ductWidth".as_ptr().cast_mut(), 12.0f64);
        }
        if num(r, c"ductHeight".as_ptr().cast_mut()) <= 0.0f64 {
            setnum(r, c"ductHeight".as_ptr().cast_mut(), 8.0f64);
        }
    } else if is(
        r,
        c"kind".as_ptr().cast_mut(),
        c"flex-duct".as_ptr().cast_mut(),
    ) {
        setstr(
            r,
            c"shape".as_ptr().cast_mut(),
            c"round".as_ptr().cast_mut(),
        );
    }
    if !is(r, c"kind".as_ptr().cast_mut(), c"drain".as_ptr().cast_mut())
        || num(r, c"slope".as_ptr().cast_mut()) < 0.0f64
    {
        unset(r, c"slope".as_ptr().cast_mut());
    }
    if !is(r, c"material".as_ptr().cast_mut(), id(run_material(r))) {
        unset(r, c"material".as_ptr().cast_mut());
    }
    let mut numbers: [*mut i8; 4] = [
        c"riseStart".as_ptr().cast_mut(),
        c"riseEnd".as_ptr().cast_mut(),
        c"z".as_ptr().cast_mut(),
        c"slope".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            if !(fpclassify(
                2,
                1,
                -1i32,
                -2i32,
                0,
                number(
                    r,
                    *(&raw mut numbers as *mut *mut i8).offset(i as isize),
                    f32::NAN as f64,
                ) as f64,
            ) <= 0)
            {
                unset(r, *(&raw mut numbers as *mut *mut i8).offset(i as isize));
            }
            i += 1;
        }
    }
    if (*text(r, c"startAt".as_ptr().cast_mut())) == 0 {
        unset(r, c"startAt".as_ptr().cast_mut());
    }
    if (*text(r, c"endAt".as_ptr().cast_mut())) == 0 {
        unset(r, c"endAt".as_ptr().cast_mut());
    }
}

unsafe fn run_spec(p: *mut Json, kind: *mut i8, automatic: bool) -> *mut Json {
    let mut spec: *mut Json = copy(get(mep(c"defaults".as_ptr().cast_mut()), kind));
    if spec.is_null() {
        spec = node(OBJECT);
    }
    if !automatic {
        merge_fields(
            spec,
            get(get(settings(p), c"mepDefaults".as_ptr().cast_mut()), kind),
        );
    }
    setstr(spec, c"kind".as_ptr().cast_mut(), kind);
    clean_spec(spec);
    return spec;
}

#[no_mangle]
pub unsafe extern "C" fn new_run(
    p: *mut Json,
    level: *mut i8,
    kind: *mut i8,
    pts: *mut Json,
    automatic: bool,
) -> *mut Json {
    if get(mep(c"kinds".as_ptr().cast_mut()), kind).is_null()
        || pts.is_null()
        || (*pts).kind != ARRAY
        || find_id(get(p, c"levels".as_ptr().cast_mut()), level).is_null()
    {
        return null_mut::<Json>();
    }
    let q: *mut Json = copy(pts);
    clean_run(q);
    if count(q) < 2 {
        drop(q);
        return null_mut::<Json>();
    }
    let r: *mut Json = create(p, c"mepRuns".as_ptr().cast_mut(), level);
    let spec: *mut Json = run_spec(p, kind, automatic);
    merge_fields(r, spec);
    drop(spec);
    put(r, c"pts".as_ptr().cast_mut(), q);
    if automatic {
        setbool(r, c"auto".as_ptr().cast_mut(), true);
    }
    return r;
}

#[no_mangle]
pub unsafe extern "C" fn run_move_end(o: *mut Json, start: bool, q: V) {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let n: i32 = count(pts);
    if n < 2 {
        return;
    }
    let first: *mut Json = at(pts, if (start as i32) != 0 { 0 } else { (n - 1) });
    let next: *mut Json = at(pts, if (start as i32) != 0 { 1 } else { (n - 2) });
    let a: V = xy(first);
    let b: V = xy(next);
    let h: bool = fabs(a.y - b.y) < 1e-06f64;
    let vert: bool = fabs(a.x - b.x) < 1e-06f64;
    setxy(first, q);
    if n > 2 {
        if h {
            setnum(next, c"y".as_ptr().cast_mut(), q.y);
        } else if vert {
            setnum(next, c"x".as_ptr().cast_mut(), q.x);
        }
    } else if ((h as i32) != 0 || (vert as i32) != 0)
        && fabs(q.x - b.x) > 1e-06f64
        && fabs(q.y - b.y) > 1e-06f64
    {
        let c: *mut Json = push(
            pts,
            point(if (h as i32) != 0 {
                v(q.x, b.y)
            } else {
                v(b.x, q.y)
            }),
        );
        (*(*pts).child.offset(2isize)) = *(*pts).child.offset(1isize);
        (*(*pts).child.offset(1isize)) = c;
    }
    clean_run(pts);
}

unsafe fn clean_defaults(o: *mut Json, kind: *mut i8) {
    let info: *mut Json = get(mep(c"kinds".as_ptr().cast_mut()), kind);
    let duct: bool = is(
        info,
        c"family".as_ptr().cast_mut(),
        c"duct".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = count(o) - 1;
        'cycle1: while i >= 0 {
            {
                let j: *mut Json = at(o, i);
                let key: *mut i8 = (*j).key;
                if key.is_null() {
                    remove_at(o, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let finite: bool = ((*j).kind == NUMBER
                    && fpclassify(2, 1, -1i32, -2i32, 0, (*j).number as f64) <= 0);
                if (strcmp(key, c"size".as_ptr().cast_mut()) == 0
                    || ((duct as i32) != 0
                        && (strcmp(key, c"ductWidth".as_ptr().cast_mut()) == 0
                            || strcmp(key, c"ductHeight".as_ptr().cast_mut()) == 0)))
                    && (finite as i32) != 0
                    && (*j).number > 0.0f64
                {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if strcmp(key, c"elevation".as_ptr().cast_mut()) == 0
                    && ((is(o, key, c"ceiling".as_ptr().cast_mut()) as i32) != 0
                        || (is(o, key, c"custom".as_ptr().cast_mut()) as i32) != 0
                        || (is(o, key, c"joists".as_ptr().cast_mut()) as i32) != 0)
                {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if strcmp(key, c"shape".as_ptr().cast_mut()) == 0
                    && (duct as i32) != 0
                    && ((is(o, key, c"round".as_ptr().cast_mut()) as i32) != 0
                        || (!(strcmp(kind, c"flex-duct".as_ptr().cast_mut()) == 0)
                            && (is(o, key, c"rect".as_ptr().cast_mut()) as i32) != 0))
                {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if strcmp(key, c"slope".as_ptr().cast_mut()) == 0
                    && strcmp(kind, c"drain".as_ptr().cast_mut()) == 0
                    && (finite as i32) != 0
                    && (*j).number >= 0.0f64
                {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if strcmp(key, c"z".as_ptr().cast_mut()) == 0 && (finite as i32) != 0 {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if strcmp(key, c"material".as_ptr().cast_mut()) == 0
                    && (compatible(
                        find_id(mep(c"materials".as_ptr().cast_mut()), text(o, key)),
                        kind,
                    ) as i32)
                        != 0
                {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                remove_at(o, i);
            }
            i -= 1;
        }
    }
}

unsafe fn migrate_mep(p: *mut Json) {
    let sets: *mut Json = get(p, c"layerSets".as_ptr().cast_mut());
    let cfg: *mut Json = settings(p);
    let defs: *mut Json = get(cfg, c"mepDefaults".as_ptr().cast_mut());
    let base: *mut Json = get(
        at(get(app.lib.data, c"templates".as_ptr().cast_mut()), 0),
        c"plan".as_ptr().cast_mut(),
    );
    let originals: *mut Json = get(base, c"layerSets".as_ptr().cast_mut());
    let mut names: [*mut i8; 4] = [
        c"electrical-plan".as_ptr().cast_mut(),
        c"framing-plan".as_ptr().cast_mut(),
        c"plumbing-plan".as_ptr().cast_mut(),
        c"hvac-plan".as_ptr().cast_mut(),
    ];
    let first: bool = !flag(p, c"mepLayerSets".as_ptr().cast_mut());
    let upgrade: bool = num(p, c"mepLayerSetsVersion".as_ptr().cast_mut()) < 3.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let mut set: *mut Json =
                    find_id(sets, *(&raw mut names as *mut *mut i8).offset(i as isize));
                if set.is_null() && i >= 2 && (first as i32) != 0 {
                    set = push(
                        sets,
                        copy(find_id(
                            originals,
                            *(&raw mut names as *mut *mut i8).offset(i as isize),
                        )),
                    );
                }
                if set.is_null() || !upgrade {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let over: *mut Json = ensure(set, c"overrides".as_ptr().cast_mut(), OBJECT);
                let mut layers: [*mut i8; 6] = [
                    c"plumbing".as_ptr().cast_mut(),
                    c"hvac".as_ptr().cast_mut(),
                    c"electrical".as_ptr().cast_mut(),
                    c"electrical-wiring".as_ptr().cast_mut(),
                    c"roof".as_ptr().cast_mut(),
                    c"roof-trim".as_ptr().cast_mut(),
                ];
                {
                    let mut j: i32 = 0;
                    'cycle2: while (j
                        < (if i < 2 {
                            2
                        } else {
                            ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)
                        }))
                    {
                        {
                            if (i == 2 && j == 0)
                                || (i == 3 && j == 1)
                                || !get(over, *(&raw mut layers as *mut *mut i8).offset(j as isize))
                                    .is_null()
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            setbool(
                                over,
                                *(&raw mut layers as *mut *mut i8).offset(j as isize),
                                false,
                            );
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if first {
        setbool(p, c"mepLayerSets".as_ptr().cast_mut(), true);
    }
    if upgrade {
        setnum(p, c"mepLayerSetsVersion".as_ptr().cast_mut(), 3.0f64);
    }
    if !defs.is_null() && (*defs).kind != OBJECT {
        unset(cfg, c"mepDefaults".as_ptr().cast_mut());
    } else {
        {
            let mut i: i32 = count(defs) - 1;
            while i >= 0 {
                {
                    let d: *mut Json = at(defs, i);
                    if (*d).key.is_null()
                        || get(mep(c"kinds".as_ptr().cast_mut()), (*d).key).is_null()
                        || (*d).kind != OBJECT
                    {
                        remove_at(defs, i);
                    } else {
                        clean_defaults(d, (*d).key);
                    }
                }
                i -= 1;
            }
        }
    }
    let auto0: *mut Json = get(p, c"mepAuto".as_ptr().cast_mut());
    if !auto0.is_null() && (*auto0).kind != OBJECT {
        unset(p, c"mepAuto".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_mep(p: *mut Json, migration: bool) {
    if mep(c"kinds".as_ptr().cast_mut()).is_null() {
        return;
    }
    if migration {
        migrate_mep(p);
    }
    let runs: *mut Json = get(p, c"mepRuns".as_ptr().cast_mut());
    {
        let mut i: i32 = count(runs) - 1;
        'cycle1: while i >= 0 {
            {
                let r: *mut Json = at(runs, i);
                let pts: *mut Json = get(r, c"pts".as_ptr().cast_mut());
                clean_run(pts);
                if find_id(
                    get(p, c"levels".as_ptr().cast_mut()),
                    text(r, c"levelId".as_ptr().cast_mut()),
                )
                .is_null()
                    || pts.is_null()
                    || (*pts).kind != ARRAY
                    || count(pts) < 2
                {
                    clear_entity_bindings(p, r);
                    remove_at(runs, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                clean_spec(r);
            }
            i -= 1;
        }
    }
    follow_systems(p, migration);
}

#[no_mangle]
pub unsafe extern "C" fn run_height(p: *mut Json, o: *mut Json) -> f64 {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if is(
                    o,
                    c"elevation".as_ptr().cast_mut(),
                    c"ceiling".as_ptr().cast_mut(),
                ) {
                    return num(l, c"height".as_ptr().cast_mut())
                        + 0.5f64
                            * number(
                                at(levels, i + 1),
                                c"floorThickness".as_ptr().cast_mut(),
                                number(settings(p), c"floorThickness".as_ptr().cast_mut(), 12.0f64),
                            );
                }
                return if (is(
                    o,
                    c"elevation".as_ptr().cast_mut(),
                    c"custom".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    number(o, c"z".as_ptr().cast_mut(), 48.0f64)
                } else {
                    ((-0.5f64) * number(l, c"floorThickness".as_ptr().cast_mut(), 12.0f64))
                };
            }
            i += 1;
        }
    }
    return 0.0f64;
}

unsafe fn run_path(p: *mut Json, o: *mut Json, path: *mut *mut V3) -> i32 {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let l: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(o, c"levelId".as_ptr().cast_mut()),
    );
    (*path) = null_mut::<V3>();
    if l.is_null() || count(pts) < 2 {
        return 0;
    }
    let base: f64 = num(l, c"elevation".as_ptr().cast_mut());
    let mut y: f64 = base + run_height(p, o);
    let slope: f64 =
        if (is(o, c"kind".as_ptr().cast_mut(), c"drain".as_ptr().cast_mut()) as i32) != 0 {
            (fmax(0.0f64, number(o, c"slope".as_ptr().cast_mut(), 0.0f64)) / 12.0f64)
        } else {
            0.0f64
        };
    let out: *mut V3 = (resize(
        null_mut::<c_void>(),
        (((count(pts) as usize) + 2usize) * size_of::<V3>()),
    ) as *mut V3);
    let mut n: i32 = 0;
    {
        let mut i: i32 = -1i32;
        'cycle1: while i <= count(pts) {
            {
                let q: V = xy(at(
                    pts,
                    if i < 0 {
                        0
                    } else {
                        (if i >= count(pts) { (count(pts) - 1) } else { i })
                    },
                ));
                let mut z: f64 = 0.0;
                if i < 0 {
                    z = base + number(o, c"riseStart".as_ptr().cast_mut(), f32::NAN as f64);
                } else if i >= count(pts) {
                    z = base + number(o, c"riseEnd".as_ptr().cast_mut(), f32::NAN as f64);
                } else {
                    if i != 0 {
                        y -= dist(xy(at(pts, i - 1)), q) * slope;
                    }
                    z = y;
                }
                if !(fpclassify(2, 1, -1i32, -2i32, 0, z as f64) <= 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let b: V3 = V3 {
                    x: q.x,
                    y: z,
                    z: q.y,
                };
                if n != 0 {
                    let delta: V3 = plus(b, times(*out.offset((n - 1) as isize), -1i32 as f64));
                    if dot3(delta, delta) < 0.0001f64 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                }
                (*out.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = b;
            }
            i += 1;
        }
    }
    (*path) = out;
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn run_length(p: *mut Json, o: *mut Json) -> f64 {
    let mut path: *mut V3 = null_mut::<V3>();
    let n: i32 = run_path(p, o, &raw mut path);
    let mut total: f64 = 0.0f64;
    {
        let mut i: i32 = 1;
        while i < n {
            {
                let d: V3 = plus(
                    *path.offset(i as isize),
                    times(*path.offset((i - 1) as isize), -1i32 as f64),
                );
                total += sqrt(dot3(d, d));
            }
            i += 1;
        }
    }
    free(path as *mut c_void);
    return total;
}

#[no_mangle]
pub unsafe extern "C" fn run_elbows(o: *mut Json) -> i32 {
    let mut n: i32 = (((get(o, c"riseStart".as_ptr().cast_mut())
        != (null_mut::<c_void>() as *mut Json)) as i32)
        + ((get(o, c"riseEnd".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)) as i32));
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    {
        let mut i: i32 = 1;
        while i < count(pts) - 1 {
            {
                let b: V = xy(at(pts, i));
                let u: V = unit(sub(b, xy(at(pts, i - 1))));
                let w: V = unit(sub(xy(at(pts, i + 1)), b));
                if dot(u, w) < cos(3.141592653589793f64 / 180.0f64) {
                    n += 1;
                }
            }
            i += 1;
        }
    }
    return n;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RunTip {
    pub i: i32,
    pub bit: i32,
    pub level: *mut i8,
    pub system: *mut i8,
    pub q: V,
    pub coordinate: f64,
}
unsafe extern "C" fn compare_tip(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = (*(a as *mut RunTip)).coordinate;
    let y: f64 = (*(b as *mut RunTip)).coordinate;
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn first_tip(a: *mut RunTip, mut n: i32, value: f64) -> i32 {
    let mut lo: i32 = 0;
    while lo < n {
        let mid: i32 = lo + (n - lo) / 2;
        if ((*a.offset(mid as isize)).coordinate < value) {
            lo = mid + 1;
        } else {
            n = mid;
        }
    }
    return lo;
}

// Bit 0 marks a tee at the start and bit 1 at the end. Scan the narrower axis
// of each main segment so drawing a network does not compare every pair of runs.

unsafe fn junctions(p: *mut Json, level: *mut i8, host0: *mut Json, tees: *mut i32) -> *mut u8 {
    let runs: *mut Json = get(p, c"mepRuns".as_ptr().cast_mut());
    let size: i32 = count(runs);
    let mut n: i32 = 0;
    let mask: *mut u8 = (resize(null_mut::<c_void>(), size as usize) as *mut u8);
    memset(mask as *mut c_void, 0, size as usize);
    if size < 2 {
        return mask;
    }
    let tips: *mut RunTip = (resize(
        null_mut::<c_void>(),
        ((size as usize) * 2usize * size_of::<RunTip>()),
    ) as *mut RunTip);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(runs) {
            {
                let o: *mut Json = at(runs, i);
                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                if count(pts) < 2
                    || (!level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < 2 {
                        {
                            if !get(
                                o,
                                if k != 0 {
                                    c"riseEnd".as_ptr().cast_mut()
                                } else {
                                    c"riseStart".as_ptr().cast_mut()
                                },
                            )
                            .is_null()
                            {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            (*tips.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = RunTip {
                                i: i,
                                bit: 1 << k,
                                level: text(o, c"levelId".as_ptr().cast_mut()),
                                system: text(run_info(o), c"system".as_ptr().cast_mut()),
                                q: xy(at(pts, if k != 0 { (count(pts) - 1) } else { 0 })),
                                ..zeroed()
                            };
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut axis0: i32 = 0;
        while axis0 < 2 && n != 0 {
            {
                {
                    let mut k: i32 = 0;
                    while k < n {
                        (*tips.offset(k as isize)).coordinate = if axis0 != 0 {
                            (*tips.offset(k as isize)).q.y
                        } else {
                            (*tips.offset(k as isize)).q.x
                        };
                        k += 1;
                    }
                }
                qsort(
                    tips as *mut c_void,
                    n as usize,
                    size_of::<RunTip>(),
                    compare_tip as *mut c_void,
                );
                {
                    let mut i: i32 = 0;
                    'cycle5: while i < count(runs) {
                        {
                            let o: *mut Json = at(runs, i);
                            let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                            if count(pts) < 2
                                || (!level.is_null()
                                    && !is(o, c"levelId".as_ptr().cast_mut(), level))
                            {
                                {
                                    i += 1;
                                    continue 'cycle5;
                                }
                            }
                            let system: *mut i8 = text(run_info(o), c"system".as_ptr().cast_mut());
                            let start: V = xy(at(pts, 0));
                            let end: V = xy(at(pts, count(pts) - 1));
                            {
                                let mut j: i32 = 1;
                                'cycle6: while j < count(pts) {
                                    {
                                        let a: V = xy(at(pts, j - 1));
                                        let b: V = xy(at(pts, j));
                                        if ((fabs(a.x - b.x) > fabs(a.y - b.y)) as i32) != axis0 {
                                            {
                                                j += 1;
                                                continue 'cycle6;
                                            }
                                        }
                                        let x: f64 = if axis0 != 0 { a.y } else { a.x };
                                        let y: f64 = if axis0 != 0 { b.y } else { b.x };
                                        {
                                            let mut k: i32 =
                                                first_tip(tips, n, fmin(x, y) - 0.5f64);
                                            'cycle7: while (k < n
                                                && (*tips.offset(k as isize)).coordinate
                                                    <= fmax(x, y) + 0.5f64)
                                            {
                                                {
                                                    let t: RunTip = *tips.offset(k as isize);
                                                    if i == t.i
                                                        || ((*mask.offset(t.i as isize) as i32)
                                                            & t.bit)
                                                            != 0
                                                        || !(strcmp(system, t.system) == 0)
                                                        || !is(
                                                            o,
                                                            c"levelId".as_ptr().cast_mut(),
                                                            t.level,
                                                        )
                                                    {
                                                        {
                                                            k += 1;
                                                            continue 'cycle7;
                                                        }
                                                    }
                                                    if dist(t.q, start) > 0.5f64
                                                        && dist(t.q, end) > 0.5f64
                                                        && dist(t.q, closest(t.q, a, b)) <= 0.5f64
                                                    {
                                                        {
                                                            let place = mask.offset(t.i as isize);
                                                            *place = ((*place as i32)
                                                                | ((t.bit as u8) as i32))
                                                                as u8;
                                                            *place
                                                        };
                                                        if o == host0 && !tees.is_null() {
                                                            *tees += 1;
                                                        }
                                                    }
                                                }
                                                k += 1;
                                            }
                                        }
                                    }
                                    j += 1;
                                }
                            }
                        }
                        i += 1;
                    }
                }
            }
            axis0 += 1;
        }
    }
    free(tips as *mut c_void);
    return mask;
}

#[no_mangle]
pub unsafe extern "C" fn run_junctions(p: *mut Json, level: *mut i8) -> *mut u8 {
    return junctions(p, level, null_mut::<Json>(), null_mut::<i32>());
}

#[no_mangle]
pub unsafe extern "C" fn run_tees(p: *mut Json, o: *mut Json) -> i32 {
    let runs: *mut Json = get(p, c"mepRuns".as_ptr().cast_mut());
    let mask: *mut u8 = run_junctions(p, text(o, c"levelId".as_ptr().cast_mut()));
    let mut result: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(runs) {
            if at(runs, i) == o {
                result = tee_count(*mask.offset(i as isize));
                break 'cycle1;
            }
            i += 1;
        }
    }
    free(mask as *mut c_void);
    return result;
}

unsafe fn rectangular_leg(s: *mut Scene, a: V3, b: V3, side: V3, w: f64, h: f64, rgb: u32) {
    let dir: V3 = normalized(plus(b, times(a, -1i32 as f64)));
    let mut x: V3 = side;
    let y: V3 = times(normal3(dir, x), h * 0.5f64);
    x = times(x, w * 0.5f64);
    let v0: V3 = plus(x, y);
    let v1: V3 = plus(x, times(y, -1i32 as f64));
    let mut shift: [V3; 4] = [v0, v1, times(v0, -1i32 as f64), times(v1, -1i32 as f64)];
    let mut lo: [V3; 4] = [zeroed::<V3>(); 4];
    let mut hi: [V3; 4] = [zeroed::<V3>(); 4];
    {
        let mut k: i32 = 0;
        while k < 4 {
            {
                (*(&raw mut lo as *mut V3).offset(k as isize)) =
                    plus(a, *(&raw mut shift as *mut V3).offset(k as isize));
                (*(&raw mut hi as *mut V3).offset(k as isize)) =
                    plus(b, *(&raw mut shift as *mut V3).offset(k as isize));
            }
            k += 1;
        }
    }
    model_quad(
        s,
        *(&raw mut lo as *mut V3).offset(0isize),
        *(&raw mut lo as *mut V3).offset(1isize),
        *(&raw mut lo as *mut V3).offset(2isize),
        *(&raw mut lo as *mut V3).offset(3isize),
        rgb,
    );
    model_quad(
        s,
        *(&raw mut hi as *mut V3).offset(3isize),
        *(&raw mut hi as *mut V3).offset(2isize),
        *(&raw mut hi as *mut V3).offset(1isize),
        *(&raw mut hi as *mut V3).offset(0isize),
        rgb,
    );
    {
        let mut k: i32 = 0;
        while k < 4 {
            {
                let j: i32 = (k + 1) % 4;
                model_quad(
                    s,
                    *(&raw mut lo as *mut V3).offset(k as isize),
                    *(&raw mut hi as *mut V3).offset(k as isize),
                    *(&raw mut hi as *mut V3).offset(j as isize),
                    *(&raw mut lo as *mut V3).offset(j as isize),
                    rgb,
                );
            }
            k += 1;
        }
    }
}

unsafe fn run_direction(path: *mut V3, i: i32) -> V3 {
    return normalized(plus(
        *path.offset((i + 1) as isize),
        times(*path.offset(i as isize), -1i32 as f64),
    ));
}

unsafe fn duct_legs(s: *mut Scene, path: *mut V3, n: i32, w: f64, h: f64, rgb: u32) {
    {
        let mut i: i32 = 0;
        while i < n - 1 {
            {
                let d: V3 = run_direction(path, i);
                let prior: V3 = if i != 0 {
                    run_direction(path, i - 1)
                } else {
                    d
                };
                let next: V3 = if i + 2 < n {
                    run_direction(path, i + 1)
                } else {
                    d
                };
                let vertical: bool = fabs(d.y) > 0.9999f64;
                let horizontal: V3 = (if (vertical as i32) != 0 {
                    (if fabs(prior.y) < 0.9999f64 {
                        prior
                    } else {
                        next
                    })
                } else {
                    d
                });
                let side: V3 = if fabs(horizontal.y) > 0.9999f64 {
                    V3 {
                        x: 0.0f64,
                        y: 0.0f64,
                        z: 1.0f64,
                    }
                } else {
                    normalized(normal3(
                        horizontal,
                        V3 {
                            x: 0.0f64,
                            y: 1.0f64,
                            z: 0.0f64,
                        },
                    ))
                };
                let before: f64 = if (vertical as i32) != 0 || fabs(prior.y) > 0.9999f64 {
                    (h / 2.0f64)
                } else {
                    (w / 2.0f64)
                };
                let after: f64 = if (vertical as i32) != 0 || fabs(next.y) > 0.9999f64 {
                    (h / 2.0f64)
                } else {
                    (w / 2.0f64)
                };
                let a: V3 = if i != 0 {
                    plus(*path.offset(i as isize), times(d, -before))
                } else {
                    (*path.offset(i as isize))
                };
                let b: V3 = (if i + 2 < n {
                    plus(*path.offset((i + 1) as isize), times(d, after))
                } else {
                    (*path.offset((i + 1) as isize))
                });
                rectangular_leg(s, a, b, side, w, h, rgb);
            }
            i += 1;
        }
    }
}

unsafe fn run_fitting(s: *mut Scene, center: V3, r: f64, sides: i32, rgb: u32) {
    let bands: i32 = sides / 2;
    let mut ring: [[V3; 16]; 2] = [[zeroed::<V3>(); 16]; 2];
    {
        let mut i: i32 = 0;
        'cycle1: while i <= bands {
            {
                let a: f64 = 3.141592653589793f64 * ((i as f64) / (bands as f64) - 0.5f64);
                let z: f64 = r * sin(a);
                let radius: f64 = r * cos(a);
                let lower: *mut V3 =
                    (&raw mut ring as *mut [V3; 16]).offset(((i + 1) % 2) as isize) as *mut V3;
                let upper: *mut V3 =
                    (&raw mut ring as *mut [V3; 16]).offset((i % 2) as isize) as *mut V3;
                {
                    let mut k: i32 = 0;
                    while k < sides {
                        {
                            let angle: f64 =
                                (2.0f64 * 3.141592653589793f64 * (k as f64)) / (sides as f64);
                            (*upper.offset(k as isize)) = plus(
                                center,
                                V3 {
                                    x: radius * cos(angle),
                                    y: z,
                                    z: radius * sin(angle),
                                },
                            );
                        }
                        k += 1;
                    }
                }
                if i == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    while k < sides {
                        {
                            let j: i32 = (k + 1) % sides;
                            if i < bands {
                                transmute::<
                                    *mut c_void,
                                    unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32),
                                >((*s).triangle)(
                                    (*s).user,
                                    *lower.offset(k as isize),
                                    *upper.offset(k as isize),
                                    *upper.offset(j as isize),
                                    rgb,
                                );
                            }
                            if i > 1 {
                                transmute::<
                                    *mut c_void,
                                    unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32),
                                >((*s).triangle)(
                                    (*s).user,
                                    *lower.offset(k as isize),
                                    *upper.offset(j as isize),
                                    *lower.offset(j as isize),
                                    rgb,
                                );
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn round_legs(s: *mut Scene, path: *mut V3, n: i32, radius: f64, duct: bool, rgb: u32) {
    let sides: i32 = if (duct as i32) != 0 {
        16
    } else {
        (if radius > 1.0f64 { 12 } else { 10 })
    };
    {
        let mut i: i32 = 1;
        while i < n {
            {
                let axis: V3 = run_direction(path, i - 1);
                let a: V3 = *path.offset((i - 1) as isize);
                let b: V3 = *path.offset(i as isize);
                let u: V3 = normalized(normal3(
                    axis,
                    if fabs(axis.y) < 0.8f64 {
                        V3 {
                            x: 0.0f64,
                            y: 1.0f64,
                            z: 0.0f64,
                        }
                    } else {
                        V3 {
                            x: 1.0f64,
                            y: 0.0f64,
                            z: 0.0f64,
                        }
                    },
                ));
                let v0: V3 = normal3(axis, u);
                let mut prev: V3 = times(u, radius);
                {
                    let mut j: i32 = 1;
                    while j <= sides {
                        {
                            let angle: f64 =
                                (2.0f64 * 3.141592653589793f64 * (j as f64)) / (sides as f64);
                            let next: V3 = plus(
                                times(u, radius * cos(angle)),
                                times(v0, radius * sin(angle)),
                            );
                            model_quad(
                                s,
                                plus(a, prev),
                                plus(a, next),
                                plus(b, next),
                                plus(b, prev),
                                rgb,
                            );
                            prev = next;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let end: bool = i == 0 || i + 1 == n;
                if !duct || !end {
                    run_fitting(
                        s,
                        *path.offset(i as isize),
                        if (duct as i32) != 0 || (end as i32) != 0 {
                            radius
                        } else {
                            (radius * 1.18f64)
                        },
                        sides,
                        rgb,
                    );
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn run_model(s: *mut Scene, o: *mut Json, overlay: bool) {
    let mut path: *mut V3 = null_mut::<V3>();
    let n: i32 = run_path((*s).plan, o, &raw mut path);
    if n >= 2 {
        let duct: bool = air(o);
        let slot: *mut i8 = if (duct as i32) != 0 {
            c"duct".as_ptr().cast_mut()
        } else {
            c"pipe".as_ptr().cast_mut()
        };
        let color0: u32 = color(text(run_info(o), c"color".as_ptr().cast_mut()), 6710886u32);
        let mut rgb: u32 = surface_finish(
            s,
            o,
            slot,
            surface_default((*s).lib, (*s).plan, o, slot),
            color0,
        );
        if overlay {
            rgb = 268435456u32
                | (if (rgb & 1073741824u32) != 0 {
                    rgb
                } else {
                    color0
                });
        }
        let w: f64 = run_width(o);
        if rectangular(o) {
            duct_legs(
                s,
                path,
                n,
                w,
                number(o, c"ductHeight".as_ptr().cast_mut(), 8.0f64),
                rgb,
            );
        } else {
            let r: f64 = if (overlay as i32) != 0 && !duct {
                fmax(1.6f64, w * 0.5f64)
            } else {
                (w * 0.5f64)
            };
            if (overlay as i32) != 0 && !duct {
                round_legs(s, path, n, r + 0.6f64, false, rgb | 134217728u32);
            }
            round_legs(s, path, n, r, duct, rgb);
        }
    }
    free(path as *mut c_void);
}

/* Pipe and duct tools use the same sketch editor as open trim paths. */

#[no_mangle]
pub unsafe extern "C" fn mep_tool_kind(cmd: i32) -> *mut i8 {
    'cases1: {
        match cmd {
            COLD => {
                return c"cold".as_ptr().cast_mut();
            }
            HOT => {
                return c"hot".as_ptr().cast_mut();
            }
            DRAIN => {
                return c"drain".as_ptr().cast_mut();
            }
            PIPE_VENT => {
                return c"vent".as_ptr().cast_mut();
            }
            PIPE_GAS => {
                return c"gas".as_ptr().cast_mut();
            }
            DUCT => {
                return c"supply-duct".as_ptr().cast_mut();
            }
            DUCT_RETURN => {
                return c"return-duct".as_ptr().cast_mut();
            }
            DUCT_FLEX => {
                return c"flex-duct".as_ptr().cast_mut();
            }
            _ => {
                return c"".as_ptr().cast_mut();
            }
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Target {
    pub raw: V,
    pub q: V,
    pub base: V,
    pub vertex: V,
    pub aligned: V,
    pub segment: V,
    pub nearest: f64,
    pub align_distance: f64,
    pub segment_distance: f64,
    pub horizontal: bool,
    pub guided: bool,
    pub axis: bool,
    pub key: [i8; 256],
}
unsafe fn point_target(s: *mut Target, q: V, key: *mut i8) {
    let mut d: f64 = dist(q, (*s).raw);
    if d < (*s).nearest {
        (*s).nearest = d;
        (*s).vertex = q;
        snprintf(
            &raw mut (*s).key as *mut i8,
            size_of::<[i8; 256]>(),
            c"%s".as_ptr().cast_mut(),
            if !key.is_null() {
                key
            } else {
                c"".as_ptr().cast_mut()
            },
        );
    }
    if !(*s).guided || !(*s).axis {
        return;
    }
    d = fabs(if ((*s).horizontal as i32) != 0 {
        (q.x - (*s).q.x)
    } else {
        (q.y - (*s).q.y)
    });
    if d < (*s).align_distance {
        (*s).align_distance = d;
        (*s).aligned = if ((*s).horizontal as i32) != 0 {
            v(q.x, (*s).base.y)
        } else {
            v((*s).base.x, q.y)
        };
    }
}

unsafe fn line_target(s: *mut Target, a: V, b: V) {
    let mut d: f64 = 0.0;
    let mut q: V = zeroed::<V>();
    if !(*s).guided {
        q = closest((*s).raw, a, b);
        d = dist(q, (*s).raw);
    } else {
        let u: V = unit(sub((*s).q, (*s).base));
        let seg: V = sub(b, a);
        let diff: V = sub(a, (*s).base);
        let den: f64 = cross(u, seg);
        if fabs(den) < 1e-09f64 {
            return;
        }
        let k: f64 = cross(diff, u) / den;
        let t: f64 = cross(diff, seg) / den;
        if k < (-1e-09f64) || k > 1.0f64 + 1e-09f64 || t < 0.5f64 {
            return;
        }
        q = add((*s).base, mul(u, t));
        d = dist(q, (*s).q);
    }
    if d < (*s).segment_distance {
        (*s).segment_distance = d;
        (*s).segment = v(
            round(q.x * 100.0f64) / 100.0f64,
            round(q.y * 100.0f64) / 100.0f64,
        );
    }
}

unsafe fn guide_point(from: V, raw: V, diagonal: bool, grid: f64) -> V {
    let delta: V = sub(raw, from);
    if diagonal {
        let a: f64 = floor((atan2(delta.y, delta.x) * 4.0f64) / 3.141592653589793f64 + 0.5f64)
            * 3.141592653589793f64
            * 0.25f64;
        let u: V = v(round(cos(a)), round(sin(a)));
        if u.x != 0.0 && u.y != 0.0 {
            return add(
                from,
                mul(u, grid * floor((dot(delta, u) * 0.5f64) / grid + 0.5f64)),
            );
        }
    }
    if fabs(delta.x) >= fabs(delta.y) {
        return v(from.x + grid * floor(delta.x / grid + 0.5f64), from.y);
    }
    return v(from.x, from.y + grid * floor(delta.y / grid + 0.5f64));
}

unsafe fn target_snap(
    p: *mut Json,
    level: *mut i8,
    kind: *mut i8,
    q: *mut V,
    tol: f64,
    key: *mut i8,
    except: *mut Json,
    from: *mut V,
    diagonal: bool,
) -> bool {
    let mut s: Target = Target {
        raw: *q,
        q: *q,
        nearest: tol,
        align_distance: tol,
        segment_distance: tol,
        guided: (from != (null_mut::<c_void>() as *mut V)),
        ..zeroed()
    };
    if !from.is_null() {
        s.base = *from;
        let grid: f64 = if (option(app.prefs, c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0 {
            clamp(
                number(
                    app.prefs,
                    c"grid".as_ptr().cast_mut(),
                    if units(p) >= MM {
                        (10.0f64 / 25.4f64)
                    } else {
                        1.0f64
                    },
                ),
                0.001f64,
                12000.0f64,
            )
        } else {
            0.001f64
        };
        s.q = guide_point(*from, s.raw, diagonal, grid);
        s.horizontal = fabs(s.q.y - (*from).y) < 1e-08f64;
        s.axis = ((s.horizontal as i32) != 0 || fabs(s.q.x - (*from).x) < 1e-08f64);
    }
    let objs: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let runs: *mut Json = get(p, c"mepRuns".as_ptr().cast_mut());
    let system: *mut i8 = text(
        get(mep(c"kinds".as_ptr().cast_mut()), kind),
        c"system".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(runs) {
            {
                let r: *mut Json = at(runs, i);
                let pts: *mut Json = get(r, c"pts".as_ptr().cast_mut());
                if r == except
                    || !is(r, c"levelId".as_ptr().cast_mut(), level)
                    || !is(run_info(r), c"system".as_ptr().cast_mut(), system)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < count(pts) {
                        {
                            let b: V = xy(at(pts, j));
                            point_target(&raw mut s, b, null_mut::<i8>());
                            if j != 0 {
                                line_target(&raw mut s, xy(at(pts, j - 1)), b);
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(objs) {
            {
                let o: *mut Json = at(objs, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), level) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let diff: V = sub(xy(o), s.raw);
                let reach: f64 =
                    tol + length(v(
                        num(o, c"depth".as_ptr().cast_mut()),
                        num(o, c"width".as_ptr().cast_mut()),
                    )) + 6.0f64;
                if (if !s.guided || !s.axis {
                    ((length(diff) > reach) as i32)
                } else {
                    ((fabs(if (s.horizontal as i32) != 0 {
                        diff.x
                    } else {
                        diff.y
                    }) > reach) as i32)
                }) != 0
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let ports: *mut Json = mep_ports(p, o);
                {
                    let mut j: i32 = 0;
                    while j < count(ports) {
                        {
                            let port: *mut Json = at(ports, j);
                            if is(port, c"system".as_ptr().cast_mut(), system) {
                                point_target(&raw mut s, xy(port), id(port));
                            }
                        }
                        j += 1;
                    }
                }
                if count(ports) == 0
                    && !get(definition(app.lib, o), c"mep".as_ptr().cast_mut()).is_null()
                {
                    point_target(&raw mut s, xy(o), null_mut::<i8>());
                }
                drop(ports);
            }
            i += 1;
        }
    }
    (*key.offset(0isize)) = 0 as i8;
    if s.nearest < tol {
        snprintf(
            key,
            256usize,
            c"%s".as_ptr().cast_mut(),
            &raw mut s.key as *mut i8,
        );
        (*q) = s.vertex;
    } else if ((s.guided as i32) != 0 && dist(s.base, s.q) < 1e-06f64) {
        (*q) = s.q;
        return false;
    } else if s.segment_distance < tol {
        (*q) = s.segment;
    } else if s.align_distance < tol {
        (*q) = s.aligned;
    } else {
        (*q) = s.q;
        return false;
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn run_snap(
    p: *mut Json,
    level: *mut i8,
    kind: *mut i8,
    q: *mut V,
    tol: f64,
    key: *mut i8,
    except: *mut Json,
) -> bool {
    return target_snap(p, level, kind, q, tol, key, except, null_mut::<V>(), false);
}

#[no_mangle]
pub unsafe extern "C" fn edit_run_handle(
    o: *mut Json,
    handle: i32,
    from: V,
    to: V,
    free_move: bool,
) -> bool {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let leg: bool = (handle & 1) != 0;
    let i: i32 = (handle - 100) / 2;
    let last: i32 = count(pts) - 1;
    if (run_info(o).is_null()
        || handle < 100
        || last < 1
        || i + (leg as i32) > last
        || !(fpclassify(
            2,
            1,
            -1i32,
            -2i32,
            0,
            (from.x + from.y + to.x + to.y) as f64,
        ) <= 0))
    {
        return false;
    }
    let grid: f64 = clamp(
        number(
            app.prefs,
            c"grid".as_ptr().cast_mut(),
            if units(plan()) >= MM {
                (10.0f64 / 25.4f64)
            } else {
                1.0f64
            },
        ),
        0.001f64,
        12000.0f64,
    );
    let snap: bool =
        !free_move && (option(app.prefs, c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0;
    let a: V = xy(at(pts, i));
    let b: V = xy(at(pts, i + 1));
    let mut dest: V = to;
    let mut key: [i8; 256] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if leg {
        let normal: V = perp(unit(sub(b, a)));
        let mut step: f64 = dot(normal, sub(to, from));
        if snap {
            step = grid * floor(step / grid + 0.5f64);
        }
        if fabs(step) < 0.001f64 {
            return false;
        }
        dest = add(a, mul(normal, step));
    } else {
        let tol: f64 = clamp(8.0f64 / fmax(tool_zoom(), 0.01f64), 0.1f64, 48.0f64);
        let source: *mut Json = find_id(get(plan(), c"mepRuns".as_ptr().cast_mut()), id(o));
        if (keydown(83) as i32) != 0
            || !option(app.prefs, c"objectSnaps".as_ptr().cast_mut(), true)
            || !run_snap(
                plan(),
                text(o, c"levelId".as_ptr().cast_mut()),
                text(o, c"kind".as_ptr().cast_mut()),
                &raw mut dest,
                tol,
                &raw mut key as *mut i8,
                source,
            )
        {
            if snap {
                dest = mul(v(round(to.x / grid), round(to.y / grid)), grid);
            }
            {
                let mut k: i32 = i - 1;
                'cycle1: while !free_move && k <= i + 1 {
                    {
                        if k < 0 || k > last {
                            {
                                k += 2;
                                continue 'cycle1;
                            }
                        }
                        let other: V = xy(at(pts, k));
                        if fabs(dest.x - other.x) < tol {
                            dest.x = other.x;
                        }
                        if fabs(dest.y - other.y) < tol {
                            dest.y = other.y;
                        }
                    }
                    k += 2;
                }
            }
        }
    }
    let edited: *mut Json = copy(pts);
    setxy(at(edited, i), dest);
    if leg {
        setxy(at(edited, i + 1), add(b, sub(dest, a)));
    }
    clean_run(edited);
    if count(edited) < 2 {
        drop(edited);
        return false;
    }
    put(o, c"pts".as_ptr().cast_mut(), edited);
    {
        let mut end: i32 = 0;
        'cycle2: while end < 2 {
            {
                if (if end != 0 {
                    ((i + (leg as i32) != last) as i32)
                } else {
                    ((i != 0) as i32)
                }) != 0
                {
                    {
                        end += 1;
                        continue 'cycle2;
                    }
                }
                let field: *mut i8 = if end != 0 {
                    c"endAt".as_ptr().cast_mut()
                } else {
                    c"startAt".as_ptr().cast_mut()
                };
                if (*(&raw mut key as *mut i8)) != 0 {
                    setstr(o, field, &raw mut key as *mut i8);
                } else {
                    unset(o, field);
                }
            }
            end += 1;
        }
    }
    return true;
}

unsafe fn same_spec(o: *mut Json, spec: *mut Json) -> bool {
    if !is(
        o,
        c"kind".as_ptr().cast_mut(),
        text(spec, c"kind".as_ptr().cast_mut()),
    ) || !is(
        o,
        c"elevation".as_ptr().cast_mut(),
        text(spec, c"elevation".as_ptr().cast_mut()),
    ) || !(strcmp(id(run_material(o)), id(run_material(spec))) == 0)
        || (rectangular(o) as i32) != (rectangular(spec) as i32)
    {
        return false;
    }
    if (is(
        o,
        c"elevation".as_ptr().cast_mut(),
        c"custom".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && fabs(
            number(o, c"z".as_ptr().cast_mut(), 48.0f64)
                - number(spec, c"z".as_ptr().cast_mut(), 48.0f64),
        ) > 0.001f64
    {
        return false;
    }
    if (is(o, c"kind".as_ptr().cast_mut(), c"drain".as_ptr().cast_mut()) as i32) != 0
        && fabs(num(o, c"slope".as_ptr().cast_mut()) - num(spec, c"slope".as_ptr().cast_mut()))
            > 1e-06f64
    {
        return false;
    }
    return ((if (rectangular(o) as i32) != 0 {
        ((fabs(run_width(o) - run_width(spec)) < 0.001f64
            && fabs(
                num(o, c"ductHeight".as_ptr().cast_mut())
                    - num(spec, c"ductHeight".as_ptr().cast_mut()),
            ) < 0.001f64) as i32)
    } else {
        ((fabs(num(o, c"size".as_ptr().cast_mut()) - num(spec, c"size".as_ptr().cast_mut()))
            < 1e-06f64) as i32)
    }) != 0);
}

unsafe fn append_run_point(pts: *mut Json, p: V, shift: bool, ctrl: bool, key: *mut i8) {
    let n: i32 = count(pts);
    if n > 2045 {
        return;
    }
    if n != 0 {
        let prev: *mut Json = at(pts, n - 1);
        let a: V = xy(prev);
        let d: V = sub(p, a);
        if length(d) < 0.05f64 {
            return;
        }
        if !ctrl && fabs(d.x) > 0.01f64 && fabs(d.y) > 0.01f64 {
            if shift {
                if fabs(fabs(d.x) - fabs(d.y)) > 0.01f64 {
                    push(
                        pts,
                        point(if fabs(d.x) > fabs(d.y) {
                            v(p.x - copysign(fabs(d.y), d.x), a.y)
                        } else {
                            v(a.x, p.y - copysign(fabs(d.x), d.y))
                        }),
                    );
                }
            } else {
                let dir: V = if n > 1 {
                    sub(a, xy(at(pts, n - 2)))
                } else {
                    (if !get(prev, c"direction".as_ptr().cast_mut()).is_null() {
                        pt(prev, c"direction".as_ptr().cast_mut())
                    } else {
                        d
                    })
                };
                push(
                    pts,
                    point(if fabs(dir.x) >= fabs(dir.y) {
                        v(p.x, a.y)
                    } else {
                        v(a.x, p.y)
                    }),
                );
            }
        }
    }
    let j: *mut Json = push(pts, point(p));
    if !key.is_null() && (*key as i32) != 0 {
        setstr(j, c"attachment".as_ptr().cast_mut(), key);
    }
}

#[no_mangle]
pub unsafe extern "C" fn run_point(mut p: V, shift: bool, ctrl: bool) {
    if app.sketch.is_null() {
        app.sketch = node(ARRAY);
    }
    let mut key: [i8; 256] = [0; 256];
    if !ctrl {
        run_snap(
            plan(),
            level_id(),
            mep_tool_kind(app.variant),
            &raw mut p,
            clamp(9.0f64 / tool_zoom(), 0.5f64, 12.0f64),
            &raw mut key as *mut i8,
            null_mut::<Json>(),
        );
    }
    append_run_point(app.sketch, p, shift, ctrl, &raw mut key as *mut i8);
    app.start = p;
    redraw();
}

unsafe fn matching_run(pos: V, spec: *mut Json, prepend: *mut bool) -> *mut Json {
    let runs: *mut Json = get(plan(), c"mepRuns".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(runs) {
            {
                let r: *mut Json = at(runs, i);
                let pts: *mut Json = get(r, c"pts".as_ptr().cast_mut());
                if !here(r)
                    || (flag(r, c"auto".as_ptr().cast_mut()) as i32) != 0
                    || (item_locked(r) as i32) != 0
                    || !same_spec(r, spec)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < 2 {
                        {
                            if dist(pos, xy(at(pts, if j != 0 { 0 } else { (count(pts) - 1) })))
                                >= 0.5f64
                                || !get(
                                    r,
                                    if j != 0 {
                                        c"riseStart".as_ptr().cast_mut()
                                    } else {
                                        c"riseEnd".as_ptr().cast_mut()
                                    },
                                )
                                .is_null()
                                || !get(
                                    r,
                                    if j != 0 {
                                        c"startAt".as_ptr().cast_mut()
                                    } else {
                                        c"endAt".as_ptr().cast_mut()
                                    },
                                )
                                .is_null()
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            (*prepend) = j != 0;
                            return r;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

unsafe fn run_anchor(point0: *mut Json, r: *mut Json, at_start: bool) {
    let pts: *mut Json = get(r, c"pts".as_ptr().cast_mut());
    if r.is_null() || count(pts) < 2 {
        return;
    }
    let anchor: V = xy(at(
        pts,
        if (at_start as i32) != 0 {
            0
        } else {
            (count(pts) - 1)
        },
    ));
    let prev: V = xy(at(
        pts,
        if (at_start as i32) != 0 {
            1
        } else {
            (count(pts) - 2)
        },
    ));
    setxy(point0, anchor);
    setpt(point0, c"direction".as_ptr().cast_mut(), sub(anchor, prev));
    setstr(point0, c"continue".as_ptr().cast_mut(), id(r));
    setbool(point0, c"first".as_ptr().cast_mut(), at_start);
}

unsafe fn run_install(pts: *mut Json, keep: bool) {
    let p: *mut Json = plan();
    let runs: *mut Json = get(p, c"mepRuns".as_ptr().cast_mut());
    let kind: *mut i8 = mep_tool_kind(app.variant);
    let first: *mut Json = at(pts, 0);
    let last: *mut Json = at(pts, count(pts) - 1);
    if count(pts) < 2 {
        return;
    }
    let mut keys: [[i8; 256]; 2] = [[0; 256]; 2];
    snprintf(
        (&raw mut keys as *mut [i8; 256]).offset(0isize) as *mut i8,
        256usize,
        c"%s".as_ptr().cast_mut(),
        text(first, c"attachment".as_ptr().cast_mut()),
    );
    snprintf(
        (&raw mut keys as *mut [i8; 256]).offset(1isize) as *mut i8,
        256usize,
        c"%s".as_ptr().cast_mut(),
        text(last, c"attachment".as_ptr().cast_mut()),
    );
    let mut r: *mut Json = null_mut::<Json>();
    let spec: *mut Json = run_spec(p, kind, false);
    let mut prepend: bool = false;
    if !get(first, c"continue".as_ptr().cast_mut()).is_null() {
        r = find_id(runs, text(first, c"continue".as_ptr().cast_mut()));
        prepend = flag(first, c"first".as_ptr().cast_mut());
        let seq: *mut Json = get(r, c"pts".as_ptr().cast_mut());
        if r.is_null()
            || !here(r)
            || (item_locked(r) as i32) != 0
            || !is(r, c"kind".as_ptr().cast_mut(), kind)
            || dist(
                xy(first),
                xy(at(
                    seq,
                    if (prepend as i32) != 0 {
                        0
                    } else {
                        (count(seq) - 1)
                    },
                )),
            ) > 0.01f64
        {
            drop(spec);
            cancel_drag();
            return;
        }
    } else if (*((&raw mut keys as *mut [i8; 256]).offset(0isize) as *mut i8).offset(0isize)) == 0 {
        r = matching_run(xy(first), spec, &raw mut prepend);
    }
    drop(spec);
    {
        let mut i: i32 = 0;
        while i < count(pts) {
            {
                let v0: *mut Json = at(pts, i);
                unset(v0, c"attachment".as_ptr().cast_mut());
                unset(v0, c"continue".as_ptr().cast_mut());
                unset(v0, c"first".as_ptr().cast_mut());
                unset(v0, c"direction".as_ptr().cast_mut());
            }
            i += 1;
        }
    }
    if !r.is_null() {
        let seq: *mut Json = get(r, c"pts".as_ptr().cast_mut());
        let newpts: *mut Json = node(ARRAY);
        if prepend {
            {
                let mut j: i32 = count(pts) - 1;
                while j > 0 {
                    push(newpts, copy(at(pts, j)));
                    j -= 1;
                }
            }
        }
        {
            let mut i: i32 = 0;
            while i < count(seq) {
                push(newpts, copy(at(seq, i)));
                i += 1;
            }
        }
        if !prepend {
            {
                let mut j: i32 = 1;
                while j < count(pts) {
                    push(newpts, copy(at(pts, j)));
                    j += 1;
                }
            }
        }
        clean_run(newpts);
        if count(newpts) < 2 {
            drop(newpts);
            return;
        }
        put(r, c"pts".as_ptr().cast_mut(), newpts);
        unset(
            r,
            if (prepend as i32) != 0 {
                c"startAt".as_ptr().cast_mut()
            } else {
                c"endAt".as_ptr().cast_mut()
            },
        );
    } else {
        r = new_run(p, level_id(), kind, pts, false);
        if !r.is_null()
            && (*((&raw mut keys as *mut [i8; 256]).offset(0isize) as *mut i8) as i32) != 0
        {
            setstr(
                r,
                c"startAt".as_ptr().cast_mut(),
                (&raw mut keys as *mut [i8; 256]).offset(0isize) as *mut i8,
            );
        }
    }
    if r.is_null() {
        return;
    }
    if (*((&raw mut keys as *mut [i8; 256]).offset(1isize) as *mut i8)) != 0 {
        setstr(
            r,
            if (prepend as i32) != 0 {
                c"startAt".as_ptr().cast_mut()
            } else {
                c"endAt".as_ptr().cast_mut()
            },
            (&raw mut keys as *mut [i8; 256]).offset(1isize) as *mut i8,
        );
    }
    if keep {
        let anchor: *mut Json = point(xy(last));
        run_anchor(anchor, r, prepend);
        app.sketch = node(ARRAY);
        push(app.sketch, anchor);
        app.start = {
            let value = {
                let value = xy(anchor);
                app.snapped = value;
                value
            };
            app.end = value;
            value
        };
    }
    select_one(r);
    (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
    changed(true);
}

unsafe extern "C" fn finish_run(pts: *mut Json) {
    run_install(pts, false);
}

#[no_mangle]
pub unsafe extern "C" fn run_drawing() -> bool {
    return app.sketch_done == (finish_run as *mut c_void)
        && app.view == PLAN_VIEW
        && (*mep_tool_kind(app.variant) as i32) != 0
        && app.edit_mode == 0;
}

unsafe fn run_cursor(raw: V, shift: bool, ctrl: bool, key: *mut i8) -> V {
    let origin: *mut Json = at(app.sketch, 0);
    let mut q: V = raw;
    let mut from: V = xy(origin);
    let tol: f64 = if (option(app.prefs, c"objectSnaps".as_ptr().cast_mut(), true) as i32) != 0
        && !keydown(83)
    {
        clamp(8.0f64 / fmax(tool_zoom(), 0.01f64), 0.1f64, 48.0f64)
    } else {
        0.0f64
    };
    let hit: bool = target_snap(
        plan(),
        level_id(),
        mep_tool_kind(app.variant),
        &raw mut q,
        tol,
        key,
        null_mut::<Json>(),
        if !origin.is_null() && !ctrl {
            (&raw mut from)
        } else {
            null_mut::<V>()
        },
        shift,
    );
    if !hit && origin.is_null() && !ctrl {
        q = snap_position(raw, false, false, keydown(83), false);
    }
    app.snapped = q;
    app.snap_active = (option(app.prefs, c"showSnap".as_ptr().cast_mut(), true) as i32) != 0
        && ((hit as i32) != 0 || dist(raw, q) > 0.001f64);
    app.snap_kind = SNAP_END;
    app.end = q;
    return q;
}

#[no_mangle]
pub unsafe extern "C" fn run_motion(raw: V, keys: u64) {
    let mut key: [i8; 256] = [0; 256];
    app.drag_ctrl = (keys & 8u64) != 0u64 || (keydown(17) as i32) != 0;
    app.drag_shift = (keys & 4u64) != 0u64 || (keydown(16) as i32) != 0;
    run_cursor(raw, app.drag_shift, app.drag_ctrl, &raw mut key as *mut i8);
}

unsafe fn build_leg(q: V, shift: bool, ctrl: bool, key: *mut i8) {
    if app.sketch.is_null() || dist(xy(at(app.sketch, 0)), q) < 0.25f64 {
        return;
    }
    let pts: *mut Json = app.sketch;
    app.sketch = null_mut::<Json>();
    append_run_point(pts, q, shift, ctrl, key);
    run_install(pts, true);
    drop(pts);
}

#[no_mangle]
pub unsafe extern "C" fn run_click(raw: V, keys: u64) {
    let shift: bool = (keys & 4u64) != 0u64 || (keydown(16) as i32) != 0;
    let ctrl: bool = (keys & 8u64) != 0u64 || (keydown(17) as i32) != 0;
    let mut key: [i8; 256] = [0; 256];
    let q: V = run_cursor(raw, shift, ctrl, &raw mut key as *mut i8);
    if !app.sketch.is_null() {
        build_leg(q, shift, ctrl, &raw mut key as *mut i8);
    } else {
        app.sketch = node(ARRAY);
        append_run_point(app.sketch, q, shift, ctrl, &raw mut key as *mut i8);
        if (*(&raw mut key as *mut i8)) == 0 {
            let spec: *mut Json = run_spec(plan(), mep_tool_kind(app.variant), false);
            let mut prepend: bool = false;
            let r: *mut Json = matching_run(q, spec, &raw mut prepend);
            if !r.is_null() {
                run_anchor(at(app.sketch, 0), r, prepend);
            }
            drop(spec);
        }
        app.start = {
            let value = {
                let value = xy(at(app.sketch, 0));
                app.snapped = value;
                value
            };
            app.end = value;
            value
        };
    }
    (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
    status();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn run_key(key: i32) -> bool {
    if !run_drawing() || app.sketch.is_null() {
        return false;
    }
    if key == 27 {
        cancel_drag();
        status();
        return true;
    }
    if key == 8 || key == 46 {
        if (*(&raw mut app.typed as *mut i8)) != 0 {
            (*(&raw mut app.typed as *mut i8)
                .offset((strlen(&raw mut app.typed as *mut i8) - 1usize) as isize)) = 0 as i8;
        }
        status();
        return true;
    }
    if key != 13 {
        return false;
    }
    if (*(&raw mut app.typed as *mut i8)) == 0 {
        if count(app.sketch) > 1 {
            return false;
        }
        cancel_drag();
        status();
        return true;
    }
    let mut len: f64 = 0.0;
    if ((read_field_number(
        &raw mut app.typed as *mut i8,
        DISTANCE,
        units(plan()),
        &raw mut len,
    ) as i32)
        != 0
        && len > 0.0f64
        && len < 10000000.0f64)
    {
        let a: V = xy(at(app.sketch, 0));
        let d: V = sub(app.end, a);
        let mut angle: f64 = if length(d) < 1e-06f64 {
            0.0f64
        } else {
            atan2(d.y, d.x)
        };
        if !app.drag_ctrl {
            if app.drag_shift {
                angle = (floor((angle * 4.0f64) / 3.141592653589793f64 + 0.5f64)
                    * 3.141592653589793f64)
                    / 4.0f64;
            } else {
                angle = if fabs(d.x) >= fabs(d.y) {
                    (if d.x < 0.0f64 {
                        3.141592653589793f64
                    } else {
                        0.0f64
                    })
                } else {
                    copysign(3.141592653589793f64 / 2.0f64, d.y)
                };
            }
        }
        let mut b: V = add(a, mul(v(cos(angle), sin(angle)), len));
        b = v(
            round(b.x * 1000.0f64) / 1000.0f64,
            round(b.y * 1000.0f64) / 1000.0f64,
        );
        build_leg(b, false, true, null_mut::<i8>());
    }
    (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
    redraw();
    status();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn run_preview() -> *mut Json {
    if !run_drawing() || app.sketch.is_null() || dist(xy(at(app.sketch, 0)), app.end) < 0.25f64 {
        return null_mut::<Json>();
    }
    let r: *mut Json = run_spec(plan(), mep_tool_kind(app.variant), false);
    let pts: *mut Json = copy(app.sketch);
    append_run_point(
        pts,
        app.end,
        app.drag_shift,
        app.drag_ctrl,
        null_mut::<i8>(),
    );
    put(r, c"pts".as_ptr().cast_mut(), pts);
    setstr(r, c"levelId".as_ptr().cast_mut(), level_id());
    return r;
}

unsafe fn default_rise(r: *mut Json) -> f64 {
    if is(
        r,
        c"elevation".as_ptr().cast_mut(),
        c"ceiling".as_ptr().cast_mut(),
    ) {
        let l: *mut Json = find_id(
            get(plan(), c"levels".as_ptr().cast_mut()),
            text(r, c"levelId".as_ptr().cast_mut()),
        );
        return round(
            number(l, c"height".as_ptr().cast_mut(), 96.0f64)
                - ((if (air(r) as i32) != 0 { 0 } else { 12 }) as f64),
        );
    }
    if is(
        r,
        c"elevation".as_ptr().cast_mut(),
        c"joists".as_ptr().cast_mut(),
    ) {
        return (if (air(r) as i32) != 0 { 0 } else { 18 }) as f64;
    }
    return round(run_height(plan(), r) + 24.0f64);
}

unsafe fn reverse_run(r: *mut Json) {
    let a: *mut Json = get(r, c"pts".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        let mut j: i32 = count(a) - 1;
        while i < j {
            {
                let x: *mut Json = at(a, i);
                (*(*a).child.offset(i as isize)) = at(a, j);
                (*(*a).child.offset(j as isize)) = x;
            }
            {
                i += 1;
                j -= 1
            };
        }
    }
    let mut keys: [[*mut i8; 2]; 2] = [
        [c"startAt".as_ptr().cast_mut(), c"endAt".as_ptr().cast_mut()],
        [
            c"riseStart".as_ptr().cast_mut(),
            c"riseEnd".as_ptr().cast_mut(),
        ],
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[[*mut i8; 2]; 2]>() / size_of::<[*mut i8; 2]>()) as i32)) {
            {
                let u: *mut i8 = *((&raw mut keys as *mut [*mut i8; 2]).offset(k as isize)
                    as *mut *mut i8)
                    .offset(0isize);
                let v0: *mut i8 = *((&raw mut keys as *mut [*mut i8; 2]).offset(k as isize)
                    as *mut *mut i8)
                    .offset(1isize);
                let first: *mut Json = copy(get(r, u));
                assign_property(r, u, copy(get(r, v0)));
                assign_property(r, v0, first);
            }
            k += 1;
        }
    }
}

unsafe fn run_summary(
    r: *mut Json,
    length0: *mut i8,
    length2: *mut i8,
    height: *mut i8,
    fit: *mut i8,
) {
    let pts: *mut Json = get(r, c"pts".as_ptr().cast_mut());
    let mut total: f64 = 0.0f64;
    let z: f64 = run_height(plan(), r);
    {
        let mut i: i32 = 1;
        while i < count(pts) {
            total += dist(xy(at(pts, i - 1)), xy(at(pts, i)));
            i += 1;
        }
    }
    let mut above: [i8; 64] = [0; 64];
    plan_length(length0, run_length(plan(), r), plan());
    plan_length(length2, total, plan());
    plan_length(&raw mut above as *mut i8, fabs(z), plan());
    if fabs(z) < 0.05f64 {
        strcpy(height, c"At floor level".as_ptr().cast_mut());
    } else {
        snprintf(
            height,
            96usize,
            c"%s %s floor".as_ptr().cast_mut(),
            &raw mut above as *mut i8,
            if z < 0.0f64 {
                c"below".as_ptr().cast_mut()
            } else {
                c"above".as_ptr().cast_mut()
            },
        );
    }
    let elbows: i32 = run_elbows(r);
    let mut tees: i32 = 0;
    free(junctions(
        plan(),
        text(r, c"levelId".as_ptr().cast_mut()),
        r,
        &raw mut tees,
    ) as *mut c_void);
    snprintf(
        fit,
        80usize,
        c"%d elbow%s, %d tee%s".as_ptr().cast_mut(),
        elbows,
        if elbows == 1 {
            c"".as_ptr().cast_mut()
        } else {
            c"s".as_ptr().cast_mut()
        },
        tees,
        if tees == 1 {
            c"".as_ptr().cast_mut()
        } else {
            c"s".as_ptr().cast_mut()
        },
    );
}

unsafe fn edit_spec(target: *mut Json, defaults: bool) {
    let draft: *mut Json = copy(target);
    let materials: *mut Json = node(ARRAY);
    let list: *mut Json = mep(c"materials".as_ptr().cast_mut());
    let kinds: *mut Json = mep(c"kinds".as_ptr().cast_mut());
    let types: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < count(kinds) {
            if is(
                at(kinds, i),
                c"family".as_ptr().cast_mut(),
                text(run_info(target), c"family".as_ptr().cast_mut()),
            ) {
                push(types, copy(at(kinds, i)));
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(list) {
            if compatible(at(list, i), text(draft, c"kind".as_ptr().cast_mut())) {
                push(materials, copy(at(list, i)));
            }
            i += 1;
        }
    }
    setstr(
        draft,
        c"material".as_ptr().cast_mut(),
        id(run_material(draft)),
    );
    let duct: bool = air(draft);
    let mut length0: [i8; 64] = [0; 64];
    let mut length2: [i8; 64] = [0; 64];
    let mut height: [i8; 96] = [0; 96];
    let mut fit: [i8; 80] = [0; 80];
    let mut f: [Setting; 25] = [zeroed::<Setting>(); 25];
    let mut n: i32 = 0;
    if !defaults {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"kind".as_ptr().cast_mut(),
            label: if (duct as i32) != 0 {
                wide_ptr!("Duct type")
            } else {
                wide_ptr!("System")
            },
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: types,
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("General"),
        path: c"size".as_ptr().cast_mut(),
        label: if (duct as i32) != 0 {
            wide_ptr!("Round diameter")
        } else {
            wide_ptr!("Nominal size")
        },
        type_: POSITIVE,
        initial: 1.0f64,
        min: 0.01f64,
        max: 240.0f64,
        ..zeroed()
    };
    if !duct {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: materials,
        };
    }
    if (duct as i32) != 0
        && !is(
            draft,
            c"kind".as_ptr().cast_mut(),
            c"flex-duct".as_ptr().cast_mut(),
        )
    {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"shape".as_ptr().cast_mut(),
            label: wide_ptr!("Duct shape"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"round=Round|rect=Rectangular".as_ptr().cast_mut(),
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"ductWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Rectangular width"),
            type_: POSITIVE,
            initial: 14.0f64,
            min: 2.0f64,
            max: 240.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"ductHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Rectangular height"),
            type_: POSITIVE,
            initial: 8.0f64,
            min: 2.0f64,
            max: 240.0f64,
            ..zeroed()
        };
    }
    if is(
        draft,
        c"kind".as_ptr().cast_mut(),
        c"drain".as_ptr().cast_mut(),
    ) {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"slope".as_ptr().cast_mut(),
            label: wide_ptr!("Fall in inches per foot"),
            type_: REAL_VALUE,
            initial: 0.25f64,
            min: 0.0f64,
            max: 12.0f64,
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("General"),
        path: c"elevation".as_ptr().cast_mut(),
        label: wide_ptr!("Route"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"joists=Floor joists|ceiling=Ceiling|custom=Custom"
            .as_ptr()
            .cast_mut(),
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("General"),
        path: c"z".as_ptr().cast_mut(),
        label: wide_ptr!("Custom center height"),
        type_: DISTANCE,
        initial: (if (duct as i32) != 0 { 84 } else { 48 }) as f64,
        min: -10000i32 as f64,
        max: 10000.0f64,
        ..zeroed()
    };
    if defaults {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"_reset".as_ptr().cast_mut(),
            label: wide_ptr!("Restore original defaults"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    } else {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Plan label"),
            type_: LABEL,
            ..zeroed()
        };
        let rise: f64 = default_rise(draft);
        setbool(
            draft,
            c"startRise".as_ptr().cast_mut(),
            (get(draft, c"riseStart".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
        );
        setbool(
            draft,
            c"endRise".as_ptr().cast_mut(),
            (get(draft, c"riseEnd".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
        );
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connections"),
            path: c"startRise".as_ptr().cast_mut(),
            label: wide_ptr!("Vertical leg at start"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connections"),
            path: c"riseStart".as_ptr().cast_mut(),
            label: wide_ptr!("Start height above floor"),
            type_: DISTANCE,
            initial: rise,
            min: -10000i32 as f64,
            max: 10000.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connections"),
            path: c"endRise".as_ptr().cast_mut(),
            label: wide_ptr!("Vertical leg at end"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connections"),
            path: c"riseEnd".as_ptr().cast_mut(),
            label: wide_ptr!("End height above floor"),
            type_: DISTANCE,
            initial: rise,
            min: -10000i32 as f64,
            max: 10000.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connections"),
            path: c"_reverse".as_ptr().cast_mut(),
            label: if (is(
                draft,
                c"kind".as_ptr().cast_mut(),
                c"drain".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                wide_ptr!("Reverse flow direction")
            } else {
                wide_ptr!("Reverse direction")
            },
            type_: CHECK_BOX,
            ..zeroed()
        };
        if flag(draft, c"auto".as_ptr().cast_mut()) {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Connections"),
                path: c"auto".as_ptr().cast_mut(),
                label: wide_ptr!("Allow automatic rerouting"),
                type_: CHECK_BOX,
                initial: 1.0f64,
                ..zeroed()
            };
        }
        if !visiting_specs() {
            run_summary(
                target,
                &raw mut length0 as *mut i8,
                &raw mut length2 as *mut i8,
                &raw mut height as *mut i8,
                &raw mut fit as *mut i8,
            );
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Measurements"),
                path: c"_total".as_ptr().cast_mut(),
                label: wide_ptr!("Length"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut length0 as *mut i8,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Measurements"),
                path: c"_plan".as_ptr().cast_mut(),
                label: wide_ptr!("Plan length"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut length2 as *mut i8,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Measurements"),
                path: c"_height".as_ptr().cast_mut(),
                label: wide_ptr!("Centerline"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut height as *mut i8,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Measurements"),
                path: c"_fittings".as_ptr().cast_mut(),
                label: wide_ptr!("Fittings"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut fit as *mut i8,
                ..zeroed()
            };
            if flag(draft, c"auto".as_ptr().cast_mut()) {
                (*(&raw mut f as *mut Setting).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Setting {
                    page: wide_ptr!("Measurements"),
                    path: c"_origin".as_ptr().cast_mut(),
                    label: wide_ptr!("Origin"),
                    type_: READ_FIELD,
                    initial: 0.0f64,
                    min: 0.0f64,
                    max: 0.0f64,
                    options: if (duct as i32) != 0 {
                        c"Connect Registers".as_ptr().cast_mut()
                    } else {
                        c"Connect Fixtures".as_ptr().cast_mut()
                    },
                    ..zeroed()
                };
            }
        }
    }
    let mut title: [u16; 96] = [0; 96];
    wide(
        &raw mut title as *mut u16,
        ((size_of::<[u16; 96]>() / size_of::<u16>()) as i32),
        text(run_info(draft), c"title".as_ptr().cast_mut()),
    );
    let mut ui: Inspector = Inspector {
        title: &raw mut title as *mut u16,
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        if (is(
            draft,
            c"kind".as_ptr().cast_mut(),
            c"drain".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && get(draft, c"slope".as_ptr().cast_mut()).is_null()
            && !is(
                target,
                c"kind".as_ptr().cast_mut(),
                c"drain".as_ptr().cast_mut(),
            )
        {
            setnum(draft, c"slope".as_ptr().cast_mut(), 0.25f64);
        }
        if (rectangular(draft) as i32) != 0
            && get(draft, c"ductWidth".as_ptr().cast_mut()).is_null()
        {
            setnum(draft, c"ductWidth".as_ptr().cast_mut(), 14.0f64);
        }
        if (is(
            draft,
            c"elevation".as_ptr().cast_mut(),
            c"custom".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && get(draft, c"z".as_ptr().cast_mut()).is_null()
        {
            setnum(
                draft,
                c"z".as_ptr().cast_mut(),
                (if (duct as i32) != 0 { 84 } else { 48 }) as f64,
            );
        }
        {
            let mut i: i32 = 0;
            while i < 2 {
                {
                    let use_: *mut i8 = if i != 0 {
                        c"endRise".as_ptr().cast_mut()
                    } else {
                        c"startRise".as_ptr().cast_mut()
                    };
                    let h: *mut i8 = if i != 0 {
                        c"riseEnd".as_ptr().cast_mut()
                    } else {
                        c"riseStart".as_ptr().cast_mut()
                    };
                    if !flag(draft, use_) {
                        unset(draft, h);
                    } else if get(draft, h).is_null() {
                        setnum(draft, h, default_rise(draft));
                    }
                    unset(draft, use_);
                }
                i += 1;
            }
        }
        clean_spec(draft);
        if defaults {
            let all: *mut Json =
                ensure(settings(plan()), c"mepDefaults".as_ptr().cast_mut(), OBJECT);
            if flag(draft, c"_reset".as_ptr().cast_mut()) {
                unset(all, text(target, c"kind".as_ptr().cast_mut()));
                if count(all) == 0 {
                    unset(settings(plan()), c"mepDefaults".as_ptr().cast_mut());
                }
            } else {
                clean_defaults(draft, text(target, c"kind".as_ptr().cast_mut()));
                put(all, text(target, c"kind".as_ptr().cast_mut()), copy(draft));
            }
        } else {
            if flag(draft, c"_reverse".as_ptr().cast_mut()) {
                reverse_run(draft);
            }
            unset(draft, c"_reverse".as_ptr().cast_mut());
            let label: *mut Json = get(draft, c"label".as_ptr().cast_mut());
            if !label.is_null() && (*label).kind == STRING {
                let mut first: *mut i8 = (*label).value;
                {
                    let place = &raw mut first;
                    *place =
                        (*place).offset(strspn(first, c" \r\n\t".as_ptr().cast_mut()) as isize);
                    *place
                };
                let mut len: usize = strlen(first);
                while len != 0
                    && !strchr(
                        c" \r\n\t".as_ptr().cast_mut(),
                        *first.offset((len - 1usize) as isize) as i32,
                    )
                    .is_null()
                {
                    len -= 1;
                }
                memmove((*label).value as *mut c_void, first as *mut c_void, len);
                (*(*label).value.offset(len as isize)) = 0 as i8;
                if len == 0 {
                    unset(draft, c"label".as_ptr().cast_mut());
                }
            }
            {
                let mut i: i32 = count(target) - 1;
                while i >= 0 {
                    {
                        let old: *mut Json = at(target, i);
                        if get(draft, (*old).key).is_null() {
                            remove_at(target, i);
                        }
                    }
                    i -= 1;
                }
            }
            merge_fields(target, draft);
        }
        changed(true);
    }
    drop(types);
    drop(materials);
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn mep_specification(o: *mut Json) -> bool {
    if o.is_null() || !(strcmp(entity_group(plan(), o), c"mepRuns".as_ptr().cast_mut()) == 0) {
        return false;
    }
    edit_spec(o, false);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn mep_defaults_for(kind: *mut i8) {
    if find_id(mep(c"kinds".as_ptr().cast_mut()), kind).is_null() {
        return;
    }
    let r: *mut Json = run_spec(plan(), kind, false);
    edit_spec(r, true);
    drop(r);
}

unsafe fn edit_defaults() {
    let kind: *mut i8 = mep_tool_kind(app.variant);
    let mut key: [i8; 64] = [0; 64];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 64]>(),
        c"mep-defaults-%s".as_ptr().cast_mut(),
        if (*kind as i32) != 0 {
            kind
        } else {
            c"cold".as_ptr().cast_mut()
        },
    );
    default_settings(&raw mut key as *mut i8);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RunGroup {
    pub level: *mut i8,
    pub type_: *mut i8,
    pub mat: *mut i8,
    pub width: f64,
    pub height: f64,
    pub index: i32,
}
unsafe extern "C" fn compare_runs(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut RunGroup = a as *mut RunGroup;
    let y: *mut RunGroup = b as *mut RunGroup;
    let mut c: i32 = strcmp((*x).level, (*y).level);
    if c == 0 {
        c = strcmp((*x).type_, (*y).type_);
    }
    if c == 0 {
        c = strcmp((*x).mat, (*y).mat);
    }
    if c == 0 {
        c = ((((*x).width > (*y).width) as i32) - (((*x).width < (*y).width) as i32));
    }
    if c == 0 {
        c = ((((*x).height > (*y).height) as i32) - (((*x).height < (*y).height) as i32));
    }
    return c;
}

#[no_mangle]
pub unsafe extern "C" fn mep_schedule(p: *mut Json, level: *mut i8, hvac: bool) -> *mut Json {
    let mut columns: [*mut i8; 8] = [
        c"Floor".as_ptr().cast_mut(),
        c"System".as_ptr().cast_mut(),
        c"Material".as_ptr().cast_mut(),
        c"Size".as_ptr().cast_mut(),
        c"Runs".as_ptr().cast_mut(),
        c"Total length".as_ptr().cast_mut(),
        c"Elbows".as_ptr().cast_mut(),
        c"Tees".as_ptr().cast_mut(),
    ];
    let t: *mut Json = report_table(
        if (hvac as i32) != 0 {
            c"Ducts and Fittings".as_ptr().cast_mut()
        } else {
            c"Pipes and Fittings".as_ptr().cast_mut()
        },
        &raw mut columns as *mut *mut i8,
        ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32),
        4,
    );
    let runs: *mut Json = get(p, c"mepRuns".as_ptr().cast_mut());
    let rows: *mut Json = get(t, c"rows".as_ptr().cast_mut());
    let groups: *mut RunGroup = (resize(
        null_mut::<c_void>(),
        ((count(runs) as usize) * size_of::<RunGroup>()),
    ) as *mut RunGroup);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(runs) {
            {
                let r: *mut Json = at(runs, i);
                if (!level.is_null() && !is(r, c"levelId".as_ptr().cast_mut(), level))
                    || (air(r) as i32) != (hvac as i32)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*groups.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = RunGroup {
                    level: text(r, c"levelId".as_ptr().cast_mut()),
                    type_: text(run_info(r), c"label".as_ptr().cast_mut()),
                    mat: text(run_material(r), c"label".as_ptr().cast_mut()),
                    width: if (rectangular(r) as i32) != 0 {
                        run_width(r)
                    } else {
                        num(r, c"size".as_ptr().cast_mut())
                    },
                    height: if (rectangular(r) as i32) != 0 {
                        num(r, c"ductHeight".as_ptr().cast_mut())
                    } else {
                        0.0f64
                    },
                    index: i,
                };
            }
            i += 1;
        }
    }
    qsort(
        groups as *mut c_void,
        n as usize,
        size_of::<RunGroup>(),
        compare_runs as *mut c_void,
    );
    let junction: *mut u8 = run_junctions(p, level);
    {
        let mut i: i32 = 0;
        'cycle2: while i < n {
            if count(rows) >= 8192 {
                setbool(t, c"limited".as_ptr().cast_mut(), true);
                break 'cycle2;
            }
            let mut g: RunGroup = *groups.offset(i as isize);
            let mut total: f64 = 0.0f64;
            let mut elbows: i32 = 0;
            let mut tees: i32 = 0;
            let mut j: i32 = i;
            loop {
                {
                    let r: *mut Json = at(runs, (*groups.offset(j as isize)).index);
                    total += run_length(p, r);
                    elbows += run_elbows(r);
                    tees +=
                        tee_count(*junction.offset((*groups.offset(j as isize)).index as isize));
                    j += 1;
                }
                if !(j < n
                    && compare_runs(
                        groups.offset(j as isize) as *mut c_void,
                        &raw mut g as *mut c_void,
                    ) == 0)
                {
                    break;
                }
            }
            let mut size: [i8; 80] = [0; 80];
            let mut length0: [i8; 64] = [0; 64];
            let mut qty: [i8; 32] = [0; 32];
            let mut bend: [i8; 32] = [0; 32];
            let mut tee: [i8; 32] = [0; 32];
            run_size(at(runs, g.index), units(p) >= MM, &raw mut size as *mut i8);
            plan_length(&raw mut length0 as *mut i8, total, p);
            snprintf(
                &raw mut qty as *mut i8,
                size_of::<[i8; 32]>(),
                c"%d".as_ptr().cast_mut(),
                j - i,
            );
            snprintf(
                &raw mut bend as *mut i8,
                size_of::<[i8; 32]>(),
                c"%d".as_ptr().cast_mut(),
                elbows,
            );
            snprintf(
                &raw mut tee as *mut i8,
                size_of::<[i8; 32]>(),
                c"%d".as_ptr().cast_mut(),
                tees,
            );
            let mut values: [*mut i8; 8] = [
                text(
                    find_id(get(p, c"levels".as_ptr().cast_mut()), g.level),
                    c"name".as_ptr().cast_mut(),
                ),
                g.type_,
                g.mat,
                &raw mut size as *mut i8,
                &raw mut qty as *mut i8,
                &raw mut length0 as *mut i8,
                &raw mut bend as *mut i8,
                &raw mut tee as *mut i8,
            ];
            let row: *mut Json = push(rows, node(ARRAY));
            {
                let mut k: i32 = 0;
                while (k < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
                    push(
                        row,
                        string_value(*(&raw mut values as *mut *mut i8).offset(k as isize)),
                    );
                    k += 1;
                }
            }
            i = j;
        }
    }
    free(junction as *mut c_void);
    free(groups as *mut c_void);
    return t;
}

unsafe fn removable_run(run: *mut Json) -> bool {
    return (here(run) as i32) != 0
        && (flag(run, c"auto".as_ptr().cast_mut()) as i32) != 0
        && !item_locked(run);
}

#[no_mangle]
pub unsafe extern "C" fn can_remove_runs() -> bool {
    let runs: *mut Json = get(plan(), c"mepRuns".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(runs) {
            if removable_run(at(runs, i)) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn mep_command(cmd: i32) -> bool {
    if (*mep_tool_kind(cmd)) != 0 {
        let base: i32 = if cmd == DUCT_FLEX || cmd == DUCT_RETURN {
            DUCT
        } else {
            (if cmd == PIPE_GAS || cmd == PIPE_VENT {
                COLD
            } else {
                cmd
            })
        };
        start_sketch(
            base,
            cmd,
            false,
            finish_run as *mut c_void,
            null_mut::<Json>(),
        );
        return true;
    }
    if cmd < PIPE_CONNECT || cmd > MEP_XRAY {
        return false;
    }
    let p: *mut Json = plan();
    if cmd == MEP_DEFAULTS {
        edit_defaults();
    } else if cmd == PIPE_CONNECT || cmd == DUCT_CONNECT {
        connect_dialog(cmd == DUCT_CONNECT);
    } else if cmd == PIPE_SCHEDULE || cmd == DUCT_SCHEDULE {
        return open_schedule_key(if cmd == DUCT_SCHEDULE {
            c"hvac-schedule".as_ptr().cast_mut()
        } else {
            c"plumbing-fixture-schedule".as_ptr().cast_mut()
        });
    } else if cmd == MEP_REMOVE {
        let runs: *mut Json = get(p, c"mepRuns".as_ptr().cast_mut());
        if !can_remove_runs() {
            return true;
        }
        select_one(null_mut::<Json>());
        let mut keep: bool = false;
        {
            let mut i: i32 = count(runs) - 1;
            while i >= 0 {
                {
                    let run: *mut Json = at(runs, i);
                    if removable_run(run) {
                        clear_entity_bindings(p, run);
                        remove_at(runs, i);
                    } else if (here(run) as i32) != 0
                        && (flag(run, c"auto".as_ptr().cast_mut()) as i32) != 0
                    {
                        keep = true;
                    }
                }
                i -= 1;
            }
        }
        if !keep {
            unset(get(p, c"mepAuto".as_ptr().cast_mut()), level_id());
        }
        changed(true);
    } else {
        let layers: *mut Json = ensure(p, c"layers3d".as_ptr().cast_mut(), OBJECT);
        if cmd == MEP_XRAY {
            app.mep_xray = !app.mep_xray;
            if (app.mep_xray as i32) != 0
                && (!visible(p, c"plumbing".as_ptr().cast_mut(), true)
                    || !visible(p, c"hvac".as_ptr().cast_mut(), true))
            {
                setbool(layers, c"plumbing".as_ptr().cast_mut(), true);
                setbool(layers, c"hvac".as_ptr().cast_mut(), true);
                changed(true);
            }
            app.rebuild = true;
            redraw();
            update_ui();
        } else {
            let layer: *mut i8 = if cmd == DUCT_SHOW {
                c"hvac".as_ptr().cast_mut()
            } else {
                c"plumbing".as_ptr().cast_mut()
            };
            setbool(layers, layer, !visible(p, layer, true));
            changed(true);
        }
    }
    return true;
}
