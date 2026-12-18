use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct Piece {
    pub shape: *mut Json,
    pub p: *mut V,
    pub n: i32,
    pub index: i32,
    pub link: [i32; 2],
    pub used: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct RunEnd {
    pub p: V,
    pub i: i32,
    pub side: i32,
    pub next: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct RunGroup {
    pub start: i32,
    pub n: i32,
    pub order: i32,
}
unsafe extern "C" fn by_end(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut RunEnd = a as *mut RunEnd;
    let y: *mut RunEnd = b as *mut RunEnd;
    if (*x).p.x != (*y).p.x {
        return if (*x).p.x < (*y).p.x { (-1i32) } else { 1 };
    }
    if (*x).p.y != (*y).p.y {
        return if (*x).p.y < (*y).p.y { (-1i32) } else { 1 };
    }
    return if (*x).i != (*y).i {
        ((*x).i - (*y).i)
    } else {
        ((*x).side - (*y).side)
    };
}

unsafe fn style_order(a: *mut Json, b: *mut Json) -> i32 {
    let mut i: i32 =
        (num(a, c"l".as_ptr().cast_mut()) as i32) - (num(b, c"l".as_ptr().cast_mut()) as i32);
    if i == 0 {
        i = strcmp(
            text(a, c"c".as_ptr().cast_mut()),
            text(b, c"c".as_ptr().cast_mut()),
        );
    }
    if i == 0 {
        i = strcmp(
            text(a, c"dash".as_ptr().cast_mut()),
            text(b, c"dash".as_ptr().cast_mut()),
        );
    }
    if i == 0 {
        i = (number(a, c"lw".as_ptr().cast_mut(), -1i32 as f64) as i32)
            - (number(b, c"lw".as_ptr().cast_mut(), -1i32 as f64) as i32);
    }
    return i;
}

unsafe extern "C" fn by_style(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut Piece = a as *mut Piece;
    let y: *mut Piece = b as *mut Piece;
    let c: i32 = style_order((*x).shape, (*y).shape);
    return if c != 0 { c } else { ((*x).index - (*y).index) };
}

unsafe extern "C" fn by_order(a: *mut c_void, b: *mut c_void) -> i32 {
    return (*(a as *mut RunGroup)).order - (*(b as *mut RunGroup)).order;
}

unsafe fn endpoint(p: V, tol: f64) -> V {
    return if tol > 0.0f64 {
        v(floor(p.x / tol + 0.5f64), floor(p.y / tol + 0.5f64))
    } else {
        p
    };
}

unsafe fn equal_v(a: V, b: V) -> bool {
    return a.x == b.x && a.y == b.y;
}

unsafe fn reverse_coords(p: *mut V, n: i32) {
    {
        let mut i: i32 = 0;
        let mut j: i32 = n - 1;
        while i < j {
            {
                let temp: V = *p.offset(i as isize);
                (*p.offset(i as isize)) = *p.offset(j as isize);
                (*p.offset(j as isize)) = temp;
            }
            {
                i += 1;
                j -= 1
            };
        }
    }
}

unsafe fn extend_run(
    pieces: *mut Piece,
    ends: *mut RunEnd,
    n: i32,
    mut from: i32,
    out: *mut V,
    mut size: i32,
) -> i32 {
    loop {
        let mut k: i32 = (*ends.offset(from as isize)).next;
        while (k < n
            && (equal_v(
                (*ends.offset(from as isize)).p,
                (*ends.offset(k as isize)).p,
            ) as i32)
                != 0
            && ((*pieces.offset((*ends.offset(k as isize)).i as isize)).used as i32) != 0)
        {
            k += 1;
        }
        (*ends.offset(from as isize)).next = k;
        if k >= n
            || !equal_v(
                (*ends.offset(from as isize)).p,
                (*ends.offset(k as isize)).p,
            )
        {
            return size;
        }
        let hit: *mut Piece = pieces.offset((*ends.offset(k as isize)).i as isize);
        (*hit).used = true;
        let back: bool = (*ends.offset(k as isize)).side != 0;
        {
            let mut i: i32 = 1;
            while i < (*hit).n {
                (*out.offset({
                    let place = &raw mut size;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *(*hit).p.offset(
                    (if (back as i32) != 0 {
                        ((*hit).n - 1 - i)
                    } else {
                        i
                    }) as isize,
                );
                i += 1;
            }
        }
        from = *(&raw mut (*hit).link as *mut i32).offset((!back as i32) as isize);
    }
}

unsafe fn join_pieces(p: *mut Piece, n: i32, tolerance: f64, emit: *mut c_void, ctx: *mut c_void) {
    if n == 0 {
        return;
    }
    let terrain: bool = tolerance > 0.0f64;
    let mut total: i32 = 0;
    let mut ng: i32 = 0;
    let groups: *mut RunGroup =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<RunGroup>())) as *mut RunGroup);
    if !terrain {
        qsort(
            p as *mut c_void,
            n as usize,
            size_of::<Piece>(),
            by_style as *mut c_void,
        );
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                total += (*p.offset(i as isize)).n;
                if i == 0
                    || (!terrain
                        && style_order(
                            (*p.offset((i - 1) as isize)).shape,
                            (*p.offset(i as isize)).shape,
                        ) != 0)
                {
                    (*groups.offset({
                        let place = &raw mut ng;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = RunGroup {
                        start: i,
                        n: 0,
                        order: (*p.offset(i as isize)).index,
                    };
                }
                (*groups.offset((ng - 1) as isize)).n += 1;
            }
            i += 1;
        }
    }
    qsort(
        groups as *mut c_void,
        ng as usize,
        size_of::<RunGroup>(),
        by_order as *mut c_void,
    );
    let ends: *mut RunEnd = (resize(
        null_mut::<c_void>(),
        ((n as usize) * 2usize * size_of::<RunEnd>()),
    ) as *mut RunEnd);
    let run: *mut V = (resize(null_mut::<c_void>(), ((total as usize) * size_of::<V>())) as *mut V);
    {
        let mut g: i32 = 0;
        while g < ng {
            {
                let parts: *mut Piece = p.offset((*groups.offset(g as isize)).start as isize);
                let m: i32 = (*groups.offset(g as isize)).n;
                {
                    let mut i: i32 = 0;
                    while i < m {
                        {
                            let mut j: i32 = 0;
                            while j < 2 {
                                (*ends.offset((i * 2 + j) as isize)) = RunEnd {
                                    p: endpoint(
                                        *(*parts.offset(i as isize)).p.offset(
                                            (if j != 0 {
                                                ((*parts.offset(i as isize)).n - 1)
                                            } else {
                                                0
                                            }) as isize,
                                        ),
                                        tolerance,
                                    ),
                                    i: i,
                                    side: j,
                                    next: 0,
                                };
                                j += 1;
                            }
                        }
                        i += 1;
                    }
                }
                qsort(
                    ends as *mut c_void,
                    (m * 2) as usize,
                    size_of::<RunEnd>(),
                    by_end as *mut c_void,
                );
                let mut start: i32 = 0;
                {
                    let mut i: i32 = 0;
                    while i < m * 2 {
                        {
                            if i == 0
                                || !equal_v(
                                    (*ends.offset(i as isize)).p,
                                    (*ends.offset((i - 1) as isize)).p,
                                )
                            {
                                start = i;
                            }
                            (*ends.offset(i as isize)).next = start;
                            (*(( &raw mut ((* parts .offset(((* ends .offset(i as isize))).i as isize))).link  as *mut i32)).offset(((* ends .offset(i as isize))).side as isize)) = start;
                        }
                        i += 1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle6: while i < m {
                        {
                            let part: *mut Piece = parts.offset(i as isize);
                            if (*part).used {
                                {
                                    i += 1;
                                    continue 'cycle6;
                                }
                            }
                            (*part).used = true;
                            memcpy(
                                run as *mut c_void,
                                (*part).p as *mut c_void,
                                (((*part).n as usize) * size_of::<V>()),
                            );
                            let mut size: i32 = extend_run(
                                parts,
                                ends,
                                2 * m,
                                *(&raw mut (*part).link as *mut i32).offset(1isize),
                                run,
                                (*part).n,
                            );
                            reverse_coords(run, size);
                            size = extend_run(
                                parts,
                                ends,
                                2 * m,
                                *(&raw mut (*part).link as *mut i32).offset(0isize),
                                run,
                                size,
                            );
                            if !terrain {
                                reverse_coords(run, size);
                            }
                            let closed: bool = size > 3
                                && (equal_v(
                                    endpoint(*run.offset(0isize), tolerance),
                                    endpoint(*run.offset((size - 1) as isize), tolerance),
                                ) as i32)
                                    != 0;
                            transmute::<
                                *mut c_void,
                                unsafe extern "C" fn(*mut c_void, *mut Json, *mut V, i32, bool),
                            >(emit)(
                                ctx, (*part).shape, run, size - (closed as i32), closed
                            );
                            (*part).shape = null_mut::<Json>();
                        }
                        i += 1;
                    }
                }
            }
            g += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            drop((*p.offset(i as isize)).shape);
            i += 1;
        }
    }
    free(groups as *mut c_void);
    free(ends as *mut c_void);
    free(run as *mut c_void);
}

unsafe fn coordinate(a: *mut Json, x: f64) {
    let value: *mut Json = push(a, node(NUMBER));
    (*value).number = x;
}

unsafe extern "C" fn chained_shape(
    ctx: *mut c_void,
    shape: *mut Json,
    pts: *mut V,
    n: i32,
    closed: bool,
) {
    let values: *mut Json = put(shape, c"p".as_ptr().cast_mut(), node(ARRAY));
    {
        let mut i: i32 = 0;
        while i < n {
            {
                coordinate(values, (*pts.offset(i as isize)).x);
                coordinate(values, (*pts.offset(i as isize)).y);
            }
            i += 1;
        }
    }
    if closed {
        setnum(shape, c"closed".as_ptr().cast_mut(), 1.0f64);
    }
    push(ctx as *mut Json, shape);
}

unsafe fn chain_lines(a: *mut Json) {
    let mut n: i32 = 0;
    let mut keep: i32 = 0;
    let lines: *mut Piece = (resize(
        null_mut::<c_void>(),
        ((count(a) as usize) * size_of::<Piece>()),
    ) as *mut Piece);
    let points: *mut V = (resize(
        null_mut::<c_void>(),
        ((count(a) as usize) * 2usize * size_of::<V>()),
    ) as *mut V);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(a) {
            {
                let o: *mut Json = at(a, i);
                let values: *mut Json = get(o, c"p".as_ptr().cast_mut());
                if count(values) == 4
                    && num(o, c"closed".as_ptr().cast_mut()) == 0.0
                    && num(o, c"fill".as_ptr().cast_mut()) == 0.0
                    && get(o, c"h".as_ptr().cast_mut()).is_null()
                {
                    let start: V = v((*at(values, 0)).number, (*at(values, 1)).number);
                    let end: V = v((*at(values, 2)).number, (*at(values, 3)).number);
                    if !equal_v(start, end) {
                        (*points.offset((2 * n) as isize)) = start;
                        (*points.offset((2 * n + 1) as isize)) = end;
                        (*lines.offset(n as isize)) = Piece {
                            shape: o,
                            p: points.offset((2 * n) as isize),
                            n: 2,
                            index: i,
                            ..zeroed()
                        };
                        n += 1;
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                }
                (*(*a).child.offset({
                    let place = &raw mut keep;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = o;
            }
            i += 1;
        }
    }
    (*a).n = keep;
    join_pieces(
        lines,
        n,
        0.0f64,
        chained_shape as *mut c_void,
        a as *mut c_void,
    );
    free(points as *mut c_void);
    free(lines as *mut c_void);
}

unsafe fn round3(x: f64) -> f64 {
    return floor(x * 1000.0f64 + 0.5f64) / 1000.0f64;
}

unsafe fn round5(x: f64) -> f64 {
    return floor(x * 100000.0f64 + 0.5f64) / 100000.0f64;
}

const SKIP: i32 = 0;
const STORE: i32 = 1;
const PERIMETER: i32 = 2;
const ELEVATION: i32 = 3;
#[repr(C)]
#[derive(Copy, Clone)]
struct Drawing {
    pub file: *mut DxfFile,
    pub options: *mut Json,
    pub indices: *mut i32,
    pub uses: *mut i32,
    pub unit: *mut DxfUnit,
    pub ext: Bounds,
    pub count: i32,
    pub budget: i32,
    pub origin: V,
    pub at: V,
    pub failed: bool,
}
unsafe fn prepare_drawing(job: *mut Drawing, file: *mut DxfFile, options: *mut Json) {
    let units: *mut i8 = text(options, c"units".as_ptr().cast_mut());
    (*job) = Drawing {
        file: file,
        options: options,
        unit: if (*units as i32) != 0 {
            dxf_unit(units)
        } else {
            dxf_guess(file)
        },
        budget: 980000,
        ..zeroed()
    };
    let layers: *mut Json = (*file).layers;
    let hidden: *mut Json = get(options, c"hidden".as_ptr().cast_mut());
    let convert: *mut Json = get(options, c"convert".as_ptr().cast_mut());
    (*job).indices = (resize(
        null_mut::<c_void>(),
        ((count(layers) as usize) * size_of::<i32>()),
    ) as *mut i32);
    (*job).uses = (resize(
        null_mut::<c_void>(),
        (((*file).count as usize) * size_of::<i32>()),
    ) as *mut i32);
    let mode: *mut i32 = (resize(
        null_mut::<c_void>(),
        ((count(layers) as usize) * size_of::<i32>()),
    ) as *mut i32);
    {
        let mut j: i32 = 0;
        while j < count(layers) {
            {
                let name: *mut i8 = text(at(layers, j), c"name".as_ptr().cast_mut());
                let key: *mut i8 = text(convert, name);
                (*mode.offset(j as isize)) = if strcmp(key, c"perimeter".as_ptr().cast_mut()) == 0 {
                    PERIMETER
                } else {
                    (if strcmp(key, c"elevation".as_ptr().cast_mut()) == 0 {
                        ELEVATION
                    } else {
                        STORE
                    })
                };
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < count(hidden) {
                        if strcmp(name, str(at(hidden, k))) == 0 {
                            (*mode.offset(j as isize)) = SKIP;
                            break 'cycle2;
                        }
                        k += 1;
                    }
                }
                (*(*job).indices.offset(j as isize)) = -1i32;
            }
            j += 1;
        }
    }
    let labels: bool = option(options, c"text".as_ptr().cast_mut(), true);
    let points: bool = option(options, c"points".as_ptr().cast_mut(), true);
    let fills: bool = option(options, c"fills".as_ptr().cast_mut(), true);
    {
        let mut i: i32 = 0;
        'cycle3: while i < (*file).count {
            {
                let e: *mut DxfItem = (*file).items.offset(i as isize);
                let mut use_: i32 = *mode.offset((*e).layer as isize);
                if use_ != SKIP && !(*e).skip {
                    let convertible: bool = ((*e).kind == IMPORT_PATH || (*e).kind == IMPORT_POINT)
                        && !(*e).fill
                        && !(*e).hatch;
                    if !convertible || use_ == STORE {
                        use_ = STORE;
                        if ((*e).kind == IMPORT_LABEL && !labels)
                            || ((*e).kind == IMPORT_POINT && !points)
                            || ((((*e).fill as i32) != 0 || ((*e).hatch as i32) != 0) && !fills)
                        {
                            use_ = SKIP;
                        }
                    }
                } else {
                    use_ = SKIP;
                }
                (*(*job).uses.offset(i as isize)) = use_;
                if use_ == SKIP {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                dxf_bounds(&raw mut (*job).ext, e);
                if use_ == STORE {
                    (*job).count += 1;
                    (*(*job).indices.offset((*e).layer as isize)) = 0;
                }
            }
            i += 1;
        }
    }
    free(mode as *mut c_void);
    (*job).origin = mul(v((*job).ext.lo.x, -(*job).ext.hi.y), (*(*job).unit).scale);
    (*job).at = (*job).origin;
    if length(mul(sub((*job).ext.hi, (*job).ext.lo), (*(*job).unit).scale)) > 10000000000.0f64 {
        (*job).failed = true;
    }
}

unsafe fn dispose_drawing(job: *mut Drawing) {
    free((*job).indices as *mut c_void);
    free((*job).uses as *mut c_void);
}

unsafe fn local_pos(job: *mut Drawing, p: V) -> V {
    let scale: f64 = (*(*job).unit).scale;
    return v(
        (p.x - (*job).ext.lo.x) * scale,
        ((*job).ext.hi.y - p.y) * scale,
    );
}

unsafe fn packed_pos(job: *mut Drawing, p: V) -> V {
    let q: V = local_pos(job, p);
    return v(round3(q.x), round3(q.y));
}

unsafe fn set_rgb(o: *mut Json, key: *mut i8, rgb: u32) {
    let mut s: [i8; 8] = [0; 8];
    snprintf(
        &raw mut s as *mut i8,
        size_of::<[i8; 8]>(),
        c"#%06x".as_ptr().cast_mut(),
        rgb & 16777215u32,
    );
    setstr(o, key, &raw mut s as *mut i8);
}

unsafe fn pack_shape(
    job: *mut Drawing,
    out: *mut Json,
    e: *mut DxfItem,
    kind: *mut i8,
) -> *mut Json {
    let l: *mut Json = at((*(*job).file).layers, (*e).layer);
    let s: *mut Json = push(out, node(OBJECT));
    setnum(
        s,
        c"l".as_ptr().cast_mut(),
        *(*job).indices.offset((*e).layer as isize) as f64,
    );
    if (*e).rgb != color(text(l, c"color".as_ptr().cast_mut()), 2039583u32) {
        set_rgb(s, c"c".as_ptr().cast_mut(), (*e).rgb);
    }
    if (*(*e).dash as i32) != 0 && !is(l, c"dash".as_ptr().cast_mut(), (*e).dash) {
        setstr(s, c"dash".as_ptr().cast_mut(), (*e).dash);
    }
    if (*e).weight >= 0
        && ((*e).weight as f64) != number(l, c"lw".as_ptr().cast_mut(), -1i32 as f64)
    {
        setnum(s, c"lw".as_ptr().cast_mut(), (*e).weight as f64);
    }
    setstr(s, c"t".as_ptr().cast_mut(), kind);
    return s;
}

unsafe fn charge(job: *mut Drawing, amount: i32) {
    (*job).budget -= amount;
    if (*job).budget < 0 {
        (*job).failed = true;
    }
}

unsafe fn pack_arc(
    job: *mut Drawing,
    out: *mut Json,
    e: *mut DxfItem,
    c: V,
    r: f64,
    end: f64,
    span0: f64,
) {
    let o: *mut Json = pack_shape(job, out, e, c"ar".as_ptr().cast_mut());
    setxy(o, packed_pos(job, c));
    setnum(
        o,
        c"r".as_ptr().cast_mut(),
        round3(r * (*(*job).unit).scale),
    );
    setnum(o, c"a0".as_ptr().cast_mut(), round5(-end));
    setnum(o, c"a1".as_ptr().cast_mut(), round5((-end) + fabs(span0)));
    charge(job, count(o) + 1);
}

unsafe fn pack_path(
    job: *mut Drawing,
    out: *mut Json,
    e: *mut DxfItem,
    first: i32,
    end: i32,
    whole: bool,
) {
    if (end <= first || ((*job).failed as i32) != 0) {
        return;
    }
    charge(job, ((end - first) + 1) * 2);
    if (*job).failed {
        return;
    }
    let o: *mut Json = pack_shape(job, out, e, c"pl".as_ptr().cast_mut());
    let path: *mut Json = put(o, c"p".as_ptr().cast_mut(), node(ARRAY));
    {
        let mut i: i32 = first;
        while i <= end {
            {
                let p: V = packed_pos(job, (*(*e).v.offset((i % (*e).n) as isize)).pos);
                coordinate(path, p.x);
                coordinate(path, p.y);
            }
            i += 1;
        }
    }
    if (whole as i32) != 0 && ((*e).closed as i32) != 0 {
        setnum(o, c"closed".as_ptr().cast_mut(), 1.0f64);
    }
    if (*e).fill {
        setnum(o, c"fill".as_ptr().cast_mut(), 1.0f64);
    }
    if (*e).hatch {
        let h: *mut Json = put(o, c"h".as_ptr().cast_mut(), node(ARRAY));
        coordinate(h, round3(((*e).angle * 180.0f64) / 3.141592653589793f64));
        coordinate(h, round3((*e).spacing * (*(*job).unit).scale));
        charge(job, 2);
    }
    charge(job, count(o) + 1);
}

unsafe fn pack_item(job: *mut Drawing, out: *mut Json, e: *mut DxfItem) {
    let scale: f64 = (*(*job).unit).scale;
    if (*e).kind == IMPORT_PATH {
        let mut start: i32 = 0;
        let n: i32 = (*e).n - (!(*e).closed as i32);
        if !(*e).fill && !(*e).hatch {
            {
                let mut i: i32 = 0;
                'cycle1: while i < n && !(*job).failed {
                    {
                        let a: DxfVertex = *(*e).v.offset(i as isize);
                        let b: DxfVertex = *(*e).v.offset(((i + 1) % (*e).n) as isize);
                        let mut c: V = zeroed::<V>();
                        let mut rad: f64 = 0.0;
                        let mut angle: f64 = 0.0;
                        let mut sweep: f64 = 0.0;
                        if !dxf_bulge(
                            a.pos,
                            b.pos,
                            a.bulge,
                            &raw mut c,
                            &raw mut rad,
                            &raw mut angle,
                            &raw mut sweep,
                        ) {
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        pack_path(job, out, e, start, i, false);
                        let arm: V = sub(if sweep < 0.0f64 { a.pos } else { b.pos }, c);
                        pack_arc(job, out, e, c, rad, atan2(arm.y, arm.x), sweep);
                        start = i + 1;
                    }
                    i += 1;
                }
            }
        }
        pack_path(
            job,
            out,
            e,
            start,
            if start != 0 { n } else { ((*e).n - 1) },
            start == 0,
        );
    } else if (*e).kind == IMPORT_ARC {
        let mut end: f64 = fmod((*e).angle + (*e).sweep, 2.0f64 * 3.141592653589793f64);
        if end > 2.0f64 * 3.141592653589793f64 - 1e-12f64 {
            end = 0.0f64;
        }
        pack_arc(job, out, e, (*e).anchor, (*e).radius, end, (*e).sweep);
    } else {
        let s: *mut Json = pack_shape(
            job,
            out,
            e,
            if (*e).kind == IMPORT_POINT {
                c"pt".as_ptr().cast_mut()
            } else {
                (if (*e).kind == IMPORT_LABEL {
                    c"tx".as_ptr().cast_mut()
                } else {
                    c"ci".as_ptr().cast_mut()
                })
            },
        );
        setxy(s, packed_pos(job, (*e).anchor));
        if (*e).kind == IMPORT_LABEL {
            setnum(s, c"h".as_ptr().cast_mut(), round3((*e).height * scale));
            setstr(s, c"s".as_ptr().cast_mut(), (*e).label);
            if (*e).angle != 0.0 {
                setnum(s, c"r".as_ptr().cast_mut(), round5(-(*e).angle));
            }
            if (*e).align != 0 {
                setstr(
                    s,
                    c"ha".as_ptr().cast_mut(),
                    if (*e).align == 1 {
                        c"c".as_ptr().cast_mut()
                    } else {
                        c"r".as_ptr().cast_mut()
                    },
                );
            }
            if (*e).baseline != 0 {
                setstr(
                    s,
                    c"va".as_ptr().cast_mut(),
                    if (*e).baseline == 1 {
                        c"m".as_ptr().cast_mut()
                    } else {
                        c"t".as_ptr().cast_mut()
                    },
                );
            }
        } else if (*e).kind == IMPORT_CIRCLE {
            setnum(s, c"r".as_ptr().cast_mut(), round3((*e).radius * scale));
            if (*e).fill {
                setnum(s, c"fill".as_ptr().cast_mut(), 1.0f64);
            }
        }
        charge(job, count(s) + 1);
    }
}

unsafe fn pack_drawing(job: *mut Drawing, key: *mut i8, name: *mut i8) -> *mut Json {
    if (*job).failed {
        return null_mut::<Json>();
    }
    let file: *mut DxfFile = (*job).file;
    let data: *mut Json = node(OBJECT);
    setnum(data, c"v".as_ptr().cast_mut(), 2.0f64);
    setstr(data, c"id".as_ptr().cast_mut(), key);
    setstr(data, c"name".as_ptr().cast_mut(), name);
    setstr(data, c"units".as_ptr().cast_mut(), (*(*job).unit).id);
    let layers: *mut Json = put(data, c"layers".as_ptr().cast_mut(), node(ARRAY));
    {
        let mut j: i32 = 0;
        'cycle1: while j < count((*file).layers) {
            {
                if ((*(*job).indices.offset(j as isize)) < 0) {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                (*(*job).indices.offset(j as isize)) = count(layers);
                let l: *mut Json = at((*file).layers, j);
                let o: *mut Json = push(layers, node(OBJECT));
                setstr(
                    o,
                    c"name".as_ptr().cast_mut(),
                    text(l, c"name".as_ptr().cast_mut()),
                );
                setstr(
                    o,
                    c"color".as_ptr().cast_mut(),
                    text(l, c"color".as_ptr().cast_mut()),
                );
                if (*text(l, c"dash".as_ptr().cast_mut())) != 0 {
                    setstr(
                        o,
                        c"dash".as_ptr().cast_mut(),
                        text(l, c"dash".as_ptr().cast_mut()),
                    );
                }
                if !get(l, c"lw".as_ptr().cast_mut()).is_null() {
                    setnum(
                        o,
                        c"lw".as_ptr().cast_mut(),
                        num(l, c"lw".as_ptr().cast_mut()),
                    );
                }
                charge(job, count(o) + 1);
            }
            j += 1;
        }
    }
    let shapes: *mut Json = put(data, c"shapes".as_ptr().cast_mut(), node(ARRAY));
    {
        let mut i: i32 = 0;
        while i < (*file).count && !(*job).failed {
            if (*(*job).uses.offset(i as isize)) == STORE {
                pack_item(job, shapes, (*file).items.offset(i as isize));
            }
            i += 1;
        }
    }
    if (*job).failed {
        drop(data);
        return null_mut::<Json>();
    }
    if option((*job).options, c"join".as_ptr().cast_mut(), true) {
        chain_lines(shapes);
    }
    setnum(data, c"count".as_ptr().cast_mut(), (*job).count as f64);
    let size: V = mul(sub((*job).ext.hi, (*job).ext.lo), (*(*job).unit).scale);
    setnum(data, c"w".as_ptr().cast_mut(), round3(size.x));
    setnum(data, c"h".as_ptr().cast_mut(), round3(size.y));
    return data;
}

#[no_mangle]
pub unsafe extern "C" fn dxf_data(
    file: *mut DxfFile,
    key: *mut i8,
    name: *mut i8,
    options: *mut Json,
    origin: *mut V,
) -> *mut Json {
    if file.is_null() {
        return null_mut::<Json>();
    }
    let mut job: Drawing = zeroed::<Drawing>();
    prepare_drawing(&raw mut job, file, options);
    if !origin.is_null() {
        (*origin) = job.origin;
    }
    let result: *mut Json = pack_drawing(&raw mut job, key, name);
    dispose_drawing(&raw mut job);
    return result;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Outline {
    pub vertices: *mut V,
    pub n: i32,
    pub score: f64,
    pub closed: bool,
}
unsafe extern "C" fn perimeter_candidate(
    ctx: *mut c_void,
    unused: *mut Json,
    pts: *mut V,
    n: i32,
    closed: bool,
) {
    let best: *mut Outline = ctx as *mut Outline;
    unused;
    if (n < 3 || (!closed && ((*best).closed as i32) != 0)) {
        return;
    }
    let area: f64 = fabs(ring_area(pts, n));
    if area <= 1.0f64 {
        return;
    }
    let mut score: f64 = area;
    if !closed {
        score = 0.0f64;
        {
            let mut i: i32 = 1;
            while i < n {
                score += dist(*pts.offset(i as isize), *pts.offset((i - 1) as isize));
                i += 1;
            }
        }
    }
    if ((closed as i32) == ((*best).closed as i32) && score <= (*best).score) {
        return;
    }
    (*best).n = n;
    (*best).closed = closed;
    (*best).score = score;
    (*best).vertices = (resize(
        (*best).vertices as *mut c_void,
        ((n as usize) * size_of::<V>()),
    ) as *mut V);
    memcpy(
        (*best).vertices as *mut c_void,
        pts as *mut c_void,
        ((n as usize) * size_of::<V>()),
    );
}

unsafe fn plan_pos(job: *mut Drawing, p: V) -> V {
    let q: V = add((*job).at, local_pos(job, p));
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, (q.x + q.y) as f64) <= 0)
        || fabs(q.x) > 10000000.0f64
        || fabs(q.y) > 10000000.0f64)
    {
        (*job).failed = true;
    }
    return q;
}

unsafe fn survey_point(job: *mut Drawing, t: *mut Json, p: V, z: f64) {
    charge(job, 6);
    if (*job).failed {
        return;
    }
    let height: f64 = round3(z * (*(*job).unit).scale);
    if fabs(height) > 10000000.0f64 {
        (*job).failed = true;
    }
    let o: *mut Json = create(t, c"points".as_ptr().cast_mut(), null_mut::<i8>());
    setpt(o, c"p".as_ptr().cast_mut(), p);
    setnum(o, c"z".as_ptr().cast_mut(), height);
}

unsafe fn survey_path(job: *mut Drawing, e: *mut DxfItem, size: *mut i32) -> *mut V {
    let mut capacity: i32 = (*e).n;
    let mut n: i32 = 0;
    let mut pts: *mut V =
        (resize(null_mut::<c_void>(), ((capacity as usize) * size_of::<V>())) as *mut V);
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*e).n && !(*job).failed {
            {
                let a: DxfVertex = *(*e).v.offset(i as isize);
                let b: DxfVertex = *(*e).v.offset(((i + 1) % (*e).n) as isize);
                let mut c: V = zeroed::<V>();
                let mut radius: f64 = 0.0f64;
                let mut start: f64 = 0.0f64;
                let mut sweep: f64 = 0.0f64;
                let mut steps: i32 = 1;
                if ((((*e).closed as i32) != 0 || i + 1 < (*e).n)
                    && (dxf_bulge(
                        a.pos,
                        b.pos,
                        a.bulge,
                        &raw mut c,
                        &raw mut radius,
                        &raw mut start,
                        &raw mut sweep,
                    ) as i32)
                        != 0)
                {
                    steps =
                        fmax(2.0f64, ceil((fabs(sweep) * 24.0f64) / 3.141592653589793f64)) as i32;
                }
                charge(job, steps * 3);
                if (*job).failed {
                    break 'cycle1;
                }
                if n + steps > capacity {
                    capacity = 2 * (n + steps);
                    pts = (resize(pts as *mut c_void, ((capacity as usize) * size_of::<V>()))
                        as *mut V);
                }
                (*pts.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = plan_pos(job, a.pos);
                {
                    let mut j: i32 = 1;
                    while j < steps {
                        (*pts.offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = plan_pos(
                            job,
                            add(
                                c,
                                rotate(
                                    v(radius, 0.0f64),
                                    start + (sweep * (j as f64)) / (steps as f64),
                                ),
                            ),
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    (*size) = n;
    return pts;
}

unsafe extern "C" fn survey_order(left: *mut c_void, right: *mut c_void) -> i32 {
    let a: *mut DxfVertex = *(left as *mut *mut DxfVertex);
    let b: *mut DxfVertex = *(right as *mut *mut DxfVertex);
    if (*a).pos.x != (*b).pos.x {
        return if (*a).pos.x < (*b).pos.x { (-1i32) } else { 1 };
    }
    if (*a).pos.y != (*b).pos.y {
        return if (*a).pos.y < (*b).pos.y { (-1i32) } else { 1 };
    }
    return ((((*a).z > (*b).z) as i32) - (((*a).z < (*b).z) as i32));
}

unsafe fn terrain_data(job: *mut Drawing) -> *mut Json {
    let file: *mut DxfFile = (*job).file;
    let mut capacity: usize = 0usize;
    let mut stations: usize = 0usize;
    {
        let mut i: i32 = 0;
        while i < (*file).count {
            if (*(*job).uses.offset(i as isize)) == ELEVATION
                && ((*(*file).items.offset(i as isize)).mesh as i32) != 0
            {
                capacity += (*(*file).items.offset(i as isize)).n as usize;
            }
            i += 1;
        }
    }
    let mesh: *mut *mut DxfVertex = ((if capacity != 0 {
        resize(null_mut::<c_void>(), capacity * size_of::<*mut DxfVertex>())
    } else {
        null_mut::<c_void>()
    }) as *mut *mut DxfVertex);
    let t: *mut Json = node(OBJECT);
    let mut open: *mut Piece = null_mut::<Piece>();
    let mut parts: i32 = 0;
    let mut best: Outline = zeroed::<Outline>();
    let mut ext: Bounds = zeroed::<Bounds>();
    let mut perimeter: bool = false;
    {
        let mut i: i32 = 0;
        'cycle2: while i < (*file).count && !(*job).failed {
            {
                let use_: i32 = *(*job).uses.offset(i as isize);
                if use_ != ELEVATION && use_ != PERIMETER {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let e: *mut DxfItem = (*file).items.offset(i as isize);
                if (*e).kind == IMPORT_POINT {
                    if use_ == ELEVATION {
                        let pos: V = plan_pos(job, (*e).anchor);
                        include(&raw mut ext, pos);
                        survey_point(job, t, pos, (*e).z);
                    }
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if use_ == ELEVATION && ((*e).mesh as i32) != 0 {
                    {
                        let mut k: i32 = 0;
                        while k < (*e).n {
                            (*mesh.offset({
                                let place = &raw mut stations;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = (*e).v.offset(k as isize);
                            k += 1;
                        }
                    }
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut flat: bool = true;
                {
                    let mut k: i32 = 1;
                    while k < (*e).n {
                        if fabs((*(*e).v.offset(k as isize)).z - (*(*e).v.offset(0isize)).z)
                            > 1e-09f64
                        {
                            flat = false;
                        }
                        k += 1;
                    }
                }
                if use_ == ELEVATION && !flat {
                    {
                        let mut k: i32 = 0;
                        while k < (*e).n && !(*job).failed {
                            {
                                let pos: V = plan_pos(job, (*(*e).v.offset(k as isize)).pos);
                                include(&raw mut ext, pos);
                                survey_point(job, t, pos, (*(*e).v.offset(k as isize)).z);
                            }
                            k += 1;
                        }
                    }
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut n: i32 = 0;
                let mut pts: *mut V = survey_path(job, e, &raw mut n);
                if (((*job).failed as i32) != 0 || n < 2) {
                    free(pts as *mut c_void);
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if use_ == PERIMETER {
                    perimeter = true;
                    if (*e).closed {
                        perimeter_candidate(
                            &raw mut best as *mut c_void,
                            null_mut::<Json>(),
                            pts,
                            n,
                            true,
                        );
                    } else {
                        if parts == 0 || (parts & (parts - 1)) == 0 {
                            open = (resize(
                                open as *mut c_void,
                                (((if parts != 0 { (parts * 2) } else { 1 }) as usize)
                                    * size_of::<Piece>()),
                            ) as *mut Piece);
                        }
                        (*open.offset({
                            let place = &raw mut parts;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = Piece {
                            shape: null_mut::<Json>(),
                            p: pts,
                            n: n,
                            index: i,
                            ..zeroed()
                        };
                        pts = null_mut::<V>();
                    }
                } else {
                    charge(job, 5);
                    let z: f64 = round3((*(*e).v.offset(0isize)).z * (*(*job).unit).scale);
                    if fabs(z) > 10000000.0f64 {
                        (*job).failed = true;
                    }
                    let o: *mut Json = create(t, c"lines".as_ptr().cast_mut(), null_mut::<i8>());
                    let path: *mut Json = put(o, c"pts".as_ptr().cast_mut(), node(ARRAY));
                    setnum(o, c"z".as_ptr().cast_mut(), z);
                    if ((*e).closed as i32) != 0 && n > 2 {
                        setbool(o, c"closed".as_ptr().cast_mut(), true);
                    }
                    {
                        let mut k: i32 = 0;
                        while k < n {
                            {
                                include(&raw mut ext, *pts.offset(k as isize));
                                push(path, point(*pts.offset(k as isize)));
                            }
                            k += 1;
                        }
                    }
                }
                free(pts as *mut c_void);
            }
            i += 1;
        }
    }
    if !(*job).failed && stations != 0 {
        qsort(
            mesh as *mut c_void,
            stations,
            size_of::<*mut DxfVertex>(),
            survey_order as *mut c_void,
        );
        {
            let mut i: usize = 0usize;
            'cycle7: while i < stations && !(*job).failed {
                {
                    if i != 0
                        && survey_order(
                            mesh.offset(i as isize).offset(-1isize) as *mut c_void,
                            mesh.offset(i as isize) as *mut c_void,
                        ) == 0
                    {
                        {
                            i += 1;
                            continue 'cycle7;
                        }
                    }
                    let pos: V = plan_pos(job, (*(*mesh.offset(i as isize))).pos);
                    include(&raw mut ext, pos);
                    survey_point(job, t, pos, (*(*mesh.offset(i as isize))).z);
                }
                i += 1;
            }
        }
    }
    free(mesh as *mut c_void);
    if !(*job).failed {
        join_pieces(
            open,
            parts,
            0.5f64,
            perimeter_candidate as *mut c_void,
            &raw mut best as *mut c_void,
        );
    }
    {
        let mut i: i32 = 0;
        while i < parts {
            free((*open.offset(i as isize)).p as *mut c_void);
            i += 1;
        }
    }
    free(open as *mut c_void);
    if best.n != 0 {
        let ring: *mut Json = put(t, c"perimeter".as_ptr().cast_mut(), node(ARRAY));
        {
            let mut i: i32 = 0;
            while i < best.n {
                push(
                    ring,
                    point(v(
                        round3((*best.vertices.offset(i as isize)).x),
                        round3((*best.vertices.offset(i as isize)).y),
                    )),
                );
                i += 1;
            }
        }
    } else if perimeter {
        (*job).failed = true;
    } else if (ext.valid as i32) != 0
        && count(property(plan(), c"terrain.perimeter".as_ptr().cast_mut())) == 0
        && ext.hi.x - ext.lo.x > 1.0f64
        && ext.hi.y - ext.lo.y > 1.0f64
    {
        let ring: *mut Json = put(t, c"perimeter".as_ptr().cast_mut(), node(ARRAY));
        let lo: V = sub(ext.lo, v(12.0f64, 12.0f64));
        let hi: V = add(ext.hi, v(12.0f64, 12.0f64));
        push(ring, point(lo));
        push(ring, point(v(hi.x, lo.y)));
        push(ring, point(hi));
        push(ring, point(v(lo.x, hi.y)));
    }
    free(best.vertices as *mut c_void);
    return t;
}

unsafe fn move_items(dst: *mut Json, src: *mut Json, key: *mut i8) {
    let values: *mut Json = get(src, key);
    if count(values) != 0 {
        let a: *mut Json = ensure(dst, key, ARRAY);
        {
            let mut i: i32 = 0;
            while i < count(values) {
                push(a, at(values, i));
                i += 1;
            }
        }
        (*values).n = 0;
    }
}

unsafe fn apply_survey(t: *mut Json) {
    if count(t) == 0 {
        return;
    }
    let terrain: *mut Json = terrain_edit();
    if !get(t, c"perimeter".as_ptr().cast_mut()).is_null() {
        put(
            terrain,
            c"perimeter".as_ptr().cast_mut(),
            copy(get(t, c"perimeter".as_ptr().cast_mut())),
        );
    }
    move_items(terrain, t, c"points".as_ptr().cast_mut());
    move_items(terrain, t, c"lines".as_ptr().cast_mut());
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Editable {
    pub job: *mut Drawing,
    pub staged: *mut Json,
    pub level: *mut i8,
    pub objects: i32,
    pub vertices: i32,
}
unsafe fn make_shape(
    ed: *mut Editable,
    e: *mut DxfItem,
    kind: *mut i8,
    vertices: i32,
) -> *mut Json {
    let job: *mut Drawing = (*ed).job;
    if vertices > 65536
        || {
            let place = &raw mut (*ed).objects;
            *place += 1;
            *place
        } > 10000
        || {
            let place = &raw mut (*ed).vertices;
            *place = (*place) + vertices;
            *place
        } > 100000
    {
        (*job).failed = true;
        return null_mut::<Json>();
    }
    charge(job, 16 + vertices * 3);
    let label: bool = strcmp(kind, c"text".as_ptr().cast_mut()) == 0;
    let o: *mut Json = create(
        (*ed).staged,
        if (label as i32) != 0 {
            c"annotations".as_ptr().cast_mut()
        } else {
            c"cadShapes".as_ptr().cast_mut()
        },
        (*ed).level,
    );
    let l: *mut Json = at((*(*job).file).layers, (*e).layer);
    let name: *mut i8 = text(l, c"name".as_ptr().cast_mut());
    let key: *mut i8 = text(get((*job).options, c"layerMap".as_ptr().cast_mut()), name);
    setstr(o, c"kind".as_ptr().cast_mut(), kind);
    setstr(
        o,
        c"layer".as_ptr().cast_mut(),
        if (*key as i32) != 0 {
            key
        } else {
            c"cad-import".as_ptr().cast_mut()
        },
    );
    setstr(o, c"dxfLayer".as_ptr().cast_mut(), name);
    set_rgb(o, c"color".as_ptr().cast_mut(), (*e).rgb);
    if !label {
        put(o, c"pts".as_ptr().cast_mut(), node(ARRAY));
        let dash: *mut i8 = if (*(*e).dash as i32) != 0 {
            (*e).dash
        } else {
            text(l, c"dash".as_ptr().cast_mut())
        };
        if (*dash) != 0 {
            setstr(
                o,
                c"dash".as_ptr().cast_mut(),
                if strcmp(dash, c"dot".as_ptr().cast_mut()) == 0 {
                    c"dotted".as_ptr().cast_mut()
                } else {
                    dash
                },
            );
        }
        let weight: f64 = if (*e).weight >= 0 {
            ((*e).weight as f64)
        } else {
            number(l, c"lw".as_ptr().cast_mut(), -1i32 as f64)
        };
        if weight >= 0.0f64 {
            setnum(
                o,
                c"weight".as_ptr().cast_mut(),
                clamp(weight / 25.0f64, 0.25f64, 24.0f64),
            );
        }
        if (*e).fill {
            set_rgb(o, c"fill".as_ptr().cast_mut(), (*e).rgb);
        }
        if (*e).hatch {
            setnum(o, c"hatchAngle".as_ptr().cast_mut(), -(*e).angle);
            setnum(
                o,
                c"hatchSpacing".as_ptr().cast_mut(),
                (*e).spacing * (*(*job).unit).scale,
            );
        }
    }
    return o;
}

unsafe fn editable_path(ed: *mut Editable, e: *mut DxfItem) {
    let job: *mut Drawing = (*ed).job;
    let edges: i32 = (*e).n - (!(*e).closed as i32);
    let mut curved: bool = false;
    {
        let mut i: i32 = 0;
        while i < edges {
            if fabs((*(*e).v.offset(i as isize)).bulge) > 1e-09f64 {
                curved = true;
            }
            i += 1;
        }
    }
    if !curved {
        let kind: *mut i8 = if !(*e).closed && (*e).n == 2 {
            c"line".as_ptr().cast_mut()
        } else {
            c"polyline".as_ptr().cast_mut()
        };
        let o: *mut Json = make_shape(ed, e, kind, (*e).n);
        if o.is_null() {
            return;
        }
        {
            let mut i: i32 = 0;
            while i < (*e).n {
                push(
                    get(o, c"pts".as_ptr().cast_mut()),
                    point(plan_pos(job, (*(*e).v.offset(i as isize)).pos)),
                );
                i += 1;
            }
        }
        if (*e).closed {
            setbool(o, c"closed".as_ptr().cast_mut(), true);
        }
    } else {
        {
            let mut i: i32 = 0;
            'cycle3: while i < edges && !(*job).failed {
                {
                    let a: V = plan_pos(job, (*(*e).v.offset(i as isize)).pos);
                    let b: V = plan_pos(job, (*(*e).v.offset(((i + 1) % (*e).n) as isize)).pos);
                    if dist(a, b) < 1e-05f64 {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    let t: f64 = (*(*e).v.offset(i as isize)).bulge;
                    let arc: bool = fabs(t) > 1e-09f64;
                    let pts: *mut Json = get(
                        make_shape(
                            ed,
                            e,
                            if (arc as i32) != 0 {
                                c"arc".as_ptr().cast_mut()
                            } else {
                                c"line".as_ptr().cast_mut()
                            },
                            if (arc as i32) != 0 { 3 } else { 2 },
                        ),
                        c"pts".as_ptr().cast_mut(),
                    );
                    if pts.is_null() {
                        return;
                    }
                    push(pts, point(a));
                    if arc {
                        let mid: V = add(mul(add(a, b), 0.5f64), mul(perp(sub(b, a)), t * 0.5f64));
                        if fabs(mid.x) > 10000000.0f64 || fabs(mid.y) > 10000000.0f64 {
                            (*job).failed = true;
                        }
                        push(pts, point(mid));
                    }
                    push(pts, point(b));
                }
                i += 1;
            }
        }
    }
}

unsafe fn editable_item(ed: *mut Editable, e: *mut DxfItem) {
    let job: *mut Drawing = (*ed).job;
    if (*e).kind == IMPORT_PATH && !(*e).ellipse {
        editable_path(ed, e);
        return;
    }
    let scale: f64 = (*(*job).unit).scale;
    if (*e).kind == IMPORT_LABEL {
        let o: *mut Json = make_shape(ed, e, c"text".as_ptr().cast_mut(), 0);
        if o.is_null() {
            return;
        }
        setpt(o, c"at".as_ptr().cast_mut(), plan_pos(job, (*e).anchor));
        setstr(o, c"text".as_ptr().cast_mut(), (*e).label);
        setnum(o, c"size".as_ptr().cast_mut(), (*e).height * scale);
        setnum(o, c"angle".as_ptr().cast_mut(), -(*e).angle);
        setstr(
            o,
            c"align".as_ptr().cast_mut(),
            if (*e).align == 1 {
                c"center".as_ptr().cast_mut()
            } else {
                (if (*e).align == 2 {
                    c"right".as_ptr().cast_mut()
                } else {
                    c"left".as_ptr().cast_mut()
                })
            },
        );
    } else if (*e).kind == IMPORT_ARC && (*e).sweep < 2.0f64 * 3.141592653589793f64 - 1e-09f64 {
        let pts: *mut Json = get(
            make_shape(ed, e, c"arc".as_ptr().cast_mut(), 3),
            c"pts".as_ptr().cast_mut(),
        );
        if pts.is_null() {
            return;
        }
        {
            let mut k: i32 = 0;
            while k < 3 {
                {
                    let p: V = add(
                        (*e).anchor,
                        rotate(
                            v((*e).radius, 0.0f64),
                            (*e).angle + (*e).sweep * (k as f64) * 0.5f64,
                        ),
                    );
                    push(pts, point(plan_pos(job, p)));
                }
                k += 1;
            }
        }
    } else {
        let o: *mut Json = make_shape(
            ed,
            e,
            if ((*e).ellipse as i32) != 0 {
                c"ellipse".as_ptr().cast_mut()
            } else {
                (if (*e).kind == IMPORT_POINT {
                    c"point".as_ptr().cast_mut()
                } else {
                    c"circle".as_ptr().cast_mut()
                })
            },
            1,
        );
        if o.is_null() {
            return;
        }
        push(
            get(o, c"pts".as_ptr().cast_mut()),
            point(plan_pos(job, (*e).anchor)),
        );
        if (*e).ellipse {
            setnum(o, c"rx".as_ptr().cast_mut(), (*e).radius * scale);
            setnum(o, c"ry".as_ptr().cast_mut(), (*e).height * scale);
            setnum(o, c"rot".as_ptr().cast_mut(), -(*e).angle);
        } else if (*e).kind != IMPORT_POINT {
            setnum(o, c"r".as_ptr().cast_mut(), (*e).radius * scale);
        }
    }
}

unsafe fn filtered_map(data: *mut Json, options: *mut Json) -> *mut Json {
    let layers: *mut Json = get(data, c"layers".as_ptr().cast_mut());
    let map: *mut Json = get(options, c"layerMap".as_ptr().cast_mut());
    let filtered: *mut Json = node(OBJECT);
    if !map.is_null() {
        {
            let mut i: i32 = 0;
            while i < count(layers) {
                {
                    let name: *mut i8 = text(at(layers, i), c"name".as_ptr().cast_mut());
                    let key: *mut i8 = text(map, name);
                    if (*key as i32) != 0 && !(strcmp(key, c"cad-import".as_ptr().cast_mut()) == 0)
                    {
                        setstr(filtered, name, key);
                    }
                }
                i += 1;
            }
        }
    }
    return filtered;
}

/* Stage drawings, annotations and site geometry together. A failed conversion
or empty layer selection cannot leave half a drawing in the plan. */

unsafe fn apply_drawing(
    file: *mut DxfFile,
    name: *mut i8,
    options: *mut Json,
    interactive: bool,
) -> bool {
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let mut target: *mut Json = if (*text(options, c"levelId".as_ptr().cast_mut()) as i32) != 0 {
        find_id(levels, text(options, c"levelId".as_ptr().cast_mut()))
    } else {
        floor_data()
    };
    if file.is_null() || target.is_null() {
        return false;
    }
    let mut job: Drawing = zeroed::<Drawing>();
    prepare_drawing(&raw mut job, file, options);
    if is(
        options,
        c"placement".as_ptr().cast_mut(),
        c"beside".as_ptr().cast_mut(),
    ) {
        let b: Bounds = drawing_bounds(plan(), id(target));
        job.at = if (b.valid as i32) != 0 {
            v(floor(b.hi.x + 120.5f64), floor(b.lo.y + 0.5f64))
        } else {
            v(0.0f64, 0.0f64)
        };
    } else if is(
        options,
        c"placement".as_ptr().cast_mut(),
        c"origin".as_ptr().cast_mut(),
    ) {
        job.at = v(0.0f64, 0.0f64);
    }
    if !job.ext.valid || fabs(job.at.x) > 10000000000.0f64 || fabs(job.at.y) > 10000000000.0f64 {
        job.failed = true;
    }
    let survey: *mut Json = terrain_data(&raw mut job);
    let mut placed: *mut Json = null_mut::<Json>();
    let mut imported: bool = false;
    if job.count != 0 && !job.failed {
        if is(
            options,
            c"mode".as_ptr().cast_mut(),
            c"editable".as_ptr().cast_mut(),
        ) {
            let mut edit: Editable = Editable {
                job: &raw mut job,
                staged: node(OBJECT),
                level: id(target),
                ..zeroed()
            };
            {
                let mut i: i32 = 0;
                while i < (*file).count && !job.failed {
                    if (*job.uses.offset(i as isize)) == STORE {
                        editable_item(&raw mut edit, (*file).items.offset(i as isize));
                    }
                    i += 1;
                }
            }
            if !job.failed && edit.objects != 0 {
                move_items(plan(), edit.staged, c"cadShapes".as_ptr().cast_mut());
                move_items(plan(), edit.staged, c"annotations".as_ptr().cast_mut());
                imported = true;
            }
            drop(edit.staged);
        } else {
            let serial: *mut Json = node(OBJECT);
            assign_entity_id(serial, c"cadData".as_ptr().cast_mut());
            let data: *mut Json = pack_drawing(&raw mut job, id(serial), name);
            drop(serial);
            if !data.is_null() {
                let map: *mut Json = filtered_map(data, options);
                placed = place_import(plan(), data, id(target), job.at, map);
                drop(map);
                if !placed.is_null() {
                    let mut title: [i8; 1024] = [0; 1024];
                    snprintf(
                        &raw mut title as *mut i8,
                        size_of::<[i8; 1024]>(),
                        c"%s".as_ptr().cast_mut(),
                        name,
                    );
                    let ext: *mut i8 = strrchr(&raw mut title as *mut i8, 46);
                    if !ext.is_null()
                        && (_stricmp(ext, c".dxf".as_ptr().cast_mut()) == 0
                            || _stricmp(ext, c".dwg".as_ptr().cast_mut()) == 0)
                    {
                        (*ext) = 0 as i8;
                    }
                    setstr(
                        placed,
                        c"name".as_ptr().cast_mut(),
                        &raw mut title as *mut i8,
                    );
                    imported = true;
                }
                drop(data);
            }
        }
        if !imported {
            job.failed = true;
        }
    }
    if !job.failed && count(survey) != 0 {
        apply_survey(survey);
        if !imported {
            target = site_floor(plan());
        }
        imported = true;
    }
    if (interactive as i32) != 0 && (imported as i32) != 0 {
        {
            let mut i: i32 = 0;
            while i < count(levels) {
                if at(levels, i) == target && i != app.level {
                    change_floor(i);
                }
                i += 1;
            }
        }
        set_tool(SELECT_TOOL);
        select_one(placed);
    }
    dispose_drawing(&raw mut job);
    drop(survey);
    return imported;
}

#[no_mangle]
pub unsafe extern "C" fn import_dxf(path: *mut u16) -> bool {
    let file: *mut DxfFile = read_dxf(path);
    if file.is_null() {
        return false;
    }
    let options: *mut Json = node(OBJECT);
    setstr(
        options,
        c"mode".as_ptr().cast_mut(),
        c"editable".as_ptr().cast_mut(),
    );
    if (*file).units == 0 {
        setstr(
            options,
            c"units".as_ptr().cast_mut(),
            c"in".as_ptr().cast_mut(),
        );
    }
    let ok: bool = apply_drawing(file, c"Drawing".as_ptr().cast_mut(), options, false);
    free_dxf(file);
    drop(options);
    return ok;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ImportOptions {
    pub file: *mut DxfFile,
    pub draft: *mut Json,
    pub layers: *mut Json,
}
unsafe extern "C" fn choose_layers(h: *mut c_void, changes: *mut Json, ctx: *mut c_void) {
    let s: *mut ImportOptions = ctx as *mut ImportOptions;
    enable_inspector_field(
        h,
        c"join".as_ptr().cast_mut(),
        !is(
            changes,
            c"mode".as_ptr().cast_mut(),
            c"editable".as_ptr().cast_mut(),
        ),
    );
    if flag(changes, c"_layers".as_ptr().cast_mut()) {
        edit_import_layers(h, (*s).layers, null_mut::<Json>(), (*s).draft, CAD_MAP_NEW);
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct DxfView {
    pub center: V,
    pub origin: V,
    pub zoom: f64,
}
unsafe fn preview_pos(view: DxfView, p: V) -> tagPOINT {
    let q: V = mul(sub(p, view.center), view.zoom);
    return tagPOINT {
        x: round(view.origin.x + q.x) as i32,
        y: round(view.origin.y - q.y) as i32,
    };
}

unsafe fn preview_shape(dc: *mut c_void, view: DxfView, e: *mut DxfItem, budget: *mut i32) {
    let c: u32 = cad_paper_color((*e).rgb, (*e).fill, false);
    let ink: u32 = ((((((c >> 16) as u8) as i32) | (((((c >> 8) as u8) as u16) as i32) << 8))
        as u32)
        | (((c as u8) as u32) << 16));
    SetDCPenColor(dc, ink);
    SetDCBrushColor(dc, ink);
    if (*e).kind == IMPORT_POINT || (*e).kind == IMPORT_LABEL {
        let anchor: tagPOINT = preview_pos(view, (*e).anchor);
        MoveToEx(dc, anchor.x - 2, anchor.y, null_mut::<tagPOINT>());
        LineTo(dc, anchor.x + 3, anchor.y);
        if (*e).kind == IMPORT_POINT {
            MoveToEx(dc, anchor.x, anchor.y - 2, null_mut::<tagPOINT>());
            LineTo(dc, anchor.x, anchor.y + 3);
        }
        *budget -= 2;
        return;
    }
    let mut pts: *mut tagPOINT = null_mut::<tagPOINT>();
    let mut n: i32 = 0;
    if (*e).kind == IMPORT_PATH {
        let mut cap: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < (*e).n && n < (*budget) {
                {
                    let a: DxfVertex = *(*e).v.offset(i as isize);
                    let b: DxfVertex = *(*e).v.offset(((i + 1) % (*e).n) as isize);
                    if n + 49 > cap {
                        cap = 2 * (n + 49);
                        pts = (resize(pts as *mut c_void, ((cap as usize) * size_of::<tagPOINT>()))
                            as *mut tagPOINT);
                    }
                    (*pts.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = preview_pos(view, a.pos);
                    let mut radius: f64 = 0.0;
                    let mut start: f64 = 0.0;
                    let mut span: f64 = 0.0;
                    let mut center: V = zeroed::<V>();
                    if ((i + 1 < (*e).n || ((*e).closed as i32) != 0)
                        && (dxf_bulge(
                            a.pos,
                            b.pos,
                            a.bulge,
                            &raw mut center,
                            &raw mut radius,
                            &raw mut start,
                            &raw mut span,
                        ) as i32)
                            != 0)
                    {
                        let segments: i32 =
                            fmax(2.0f64, ceil((fabs(span) * 24.0f64) / 3.141592653589793f64))
                                as i32;
                        {
                            let mut k: i32 = 1;
                            while k < segments {
                                (*pts.offset({
                                    let place = &raw mut n;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = preview_pos(
                                    view,
                                    add(
                                        center,
                                        rotate(
                                            v(radius, 0.0f64),
                                            start + (span * (k as f64)) / (segments as f64),
                                        ),
                                    ),
                                );
                                k += 1;
                            }
                        }
                    }
                }
                i += 1;
            }
        }
        if (((*e).closed as i32) != 0 && n > 1 && n < (*budget)) {
            (*pts.offset(n as isize)) = *pts.offset(0isize);
            n += 1;
        }
    } else {
        pts = (resize(null_mut::<c_void>(), 65usize * size_of::<tagPOINT>()) as *mut tagPOINT);
        {
            let mut i: i32 = 0;
            while i <= 64 {
                {
                    let angle: f64 = (*e).angle
                        + ((if (*e).kind == IMPORT_ARC {
                            (*e).sweep
                        } else {
                            (2.0f64 * 3.141592653589793f64)
                        }) * (i as f64))
                            / 64.0f64;
                    (*pts.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = preview_pos(
                        view,
                        add((*e).anchor, rotate(v((*e).radius, 0.0f64), angle)),
                    );
                }
                i += 1;
            }
        }
    }
    if n >= 3 && ((*e).fill as i32) != 0 {
        Polygon(dc, pts, n);
    } else if n >= 2 {
        Polyline(dc, pts, n);
    }
    *budget -= n;
    free(pts as *mut c_void);
}

unsafe extern "C" fn dxf_preview(
    dc: *mut c_void,
    mut r: tagRECT,
    draft: *mut Json,
    ctx: *mut c_void,
) {
    let s: *mut ImportOptions = ctx as *mut ImportOptions;
    let mut job: Drawing = zeroed::<Drawing>();
    prepare_drawing(&raw mut job, (*s).file, draft);
    let mut tm: tagTEXTMETRICW = zeroed::<tagTEXTMETRICW>();
    GetTextMetricsW(dc, &raw mut tm);
    FillRect(dc, &raw mut r, GetSysColorBrush(5));
    let mut status0: tagRECT = r;
    status0.top = {
        let place = &raw mut r.bottom;
        *place = (*place) - (3 * (tm.tmHeight + 2) + 4);
        *place
    };
    let size: V = sub(job.ext.hi, job.ext.lo);
    let mut budget: i32 = 60000;
    let mut converted: i32 = 0;
    let mut z: bool = false;
    if (job.ext.valid as i32) != 0 && r.bottom - r.top > 28 && r.right - r.left > 28 {
        let zoom: f64 = fmin(
            ((r.right - r.left - 22) as f64) / fmax(size.x, 0.001f64),
            ((r.bottom - r.top - 22) as f64) / fmax(size.y, 0.001f64),
        );
        let view: DxfView = DxfView {
            center: mul(add(job.ext.hi, job.ext.lo), 0.5f64),
            origin: v(
                ((r.left + r.right) as f64) * 0.5f64,
                ((r.top + r.bottom) as f64) * 0.5f64,
            ),
            zoom: zoom,
        };
        let saved: i32 = SaveDC(dc);
        SelectObject(dc, GetStockObject(19));
        SelectObject(dc, GetStockObject(18));
        {
            let mut i: i32 = 0;
            'cycle1: while i < (*(*s).file).count {
                {
                    let e: *mut DxfItem = (*(*s).file).items.offset(i as isize);
                    if (*job.uses.offset(i as isize)) == SKIP {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if (*job.uses.offset(i as isize)) == ELEVATION
                        || (*job.uses.offset(i as isize)) == PERIMETER
                    {
                        converted += 1;
                        if (*job.uses.offset(i as isize)) == ELEVATION {
                            if (*e).z != 0.0 {
                                z = true;
                            }
                            {
                                let mut j: i32 = 0;
                                while !z && j < (*e).n {
                                    z = (*(*e).v.offset(j as isize)).z != 0.0f64;
                                    j += 1;
                                }
                            }
                        }
                    }
                    if budget > 0 {
                        preview_shape(dc, view, e, &raw mut budget);
                    }
                }
                i += 1;
            }
        }
        if saved != 0 {
            RestoreDC(dc, saved);
        }
    }
    let mut label: [i8; 512] = [0; 512];
    let mut width: [i8; 64] = [0; 64];
    let mut height: [i8; 64] = [0; 64];
    plan_length(
        &raw mut width as *mut i8,
        size.x * (*job.unit).scale,
        plan(),
    );
    plan_length(
        &raw mut height as *mut i8,
        size.y * (*job.unit).scale,
        plan(),
    );
    let mut tip: *mut i8 = c"".as_ptr().cast_mut();
    if !job.ext.valid {
        tip = c"No objects selected".as_ptr().cast_mut();
    } else if (is(
        draft,
        c"placement".as_ptr().cast_mut(),
        c"keep".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && fmax(fabs(job.origin.x), fabs(job.origin.y)) > 60000.0f64
    {
        tip = c"Far from plan origin".as_ptr().cast_mut();
    } else if converted != 0 && !z {
        let map: *mut Json = get(draft, c"convert".as_ptr().cast_mut());
        {
            let mut j: i32 = 0;
            while j < count(map) {
                if strcmp(str(at(map, j)), c"elevation".as_ptr().cast_mut()) == 0 {
                    tip = c"All elevations are zero".as_ptr().cast_mut();
                }
                j += 1;
            }
        }
    }
    if (*tip) == 0 && budget <= 0 {
        tip = c"Preview simplified".as_ptr().cast_mut();
    }
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 512]>(),
        c"%s x %s\n%d CAD objects, %d for terrain\n%s"
            .as_ptr()
            .cast_mut(),
        &raw mut width as *mut i8,
        &raw mut height as *mut i8,
        job.count,
        converted,
        tip,
    );
    let mut caption: [u16; 512] = [0; 512];
    wide(
        &raw mut caption as *mut u16,
        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
        &raw mut label as *mut i8,
    );
    SetTextColor(dc, GetSysColor(8));
    SetBkMode(dc, 1);
    DrawTextW(
        dc,
        &raw mut caption as *mut u16,
        -1i32,
        &raw mut status0,
        ((1 | 2048) | 32768) as u32,
    );
    dispose_drawing(&raw mut job);
}

unsafe fn drawing_defaults(file: *mut DxfFile, layers: *mut Json) -> *mut Json {
    let options: *mut Json = node(OBJECT);
    setstr(options, c"units".as_ptr().cast_mut(), (*dxf_guess(file)).id);
    setstr(options, c"levelId".as_ptr().cast_mut(), level_id());
    setstr(
        options,
        c"mode".as_ptr().cast_mut(),
        c"group".as_ptr().cast_mut(),
    );
    setstr(
        options,
        c"placement".as_ptr().cast_mut(),
        if (drawing_bounds(plan(), level_id()).valid as i32) != 0 {
            c"beside".as_ptr().cast_mut()
        } else {
            c"origin".as_ptr().cast_mut()
        },
    );
    setbool(options, c"points".as_ptr().cast_mut(), false);
    setbool(options, c"text".as_ptr().cast_mut(), true);
    setbool(options, c"fills".as_ptr().cast_mut(), true);
    setbool(options, c"join".as_ptr().cast_mut(), true);
    let hidden: *mut Json = put(options, c"hidden".as_ptr().cast_mut(), node(ARRAY));
    {
        let mut i: i32 = 0;
        'cycle1: while i < count((*file).layers) {
            {
                let l: *mut Json = at((*file).layers, i);
                if num(l, c"count".as_ptr().cast_mut()) == 0.0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                push(layers, copy(l));
                if !option(l, c"on".as_ptr().cast_mut(), true)
                    || (flag(l, c"frozen".as_ptr().cast_mut()) as i32) != 0
                {
                    push(hidden, string_value(text(l, c"name".as_ptr().cast_mut())));
                }
            }
            i += 1;
        }
    }
    if count(hidden) == count(layers) {
        unset(options, c"hidden".as_ptr().cast_mut());
    }
    return options;
}

#[no_mangle]
pub unsafe extern "C" fn import_drawing(path: *mut u16, exe: *mut u16) -> i32 {
    let mut cursor: *mut c_void = SetCursor(LoadCursorW(
        null_mut::<c_void>(),
        (32514u16 as u64) as *mut u16,
    ));
    let file: *mut DxfFile = if !exe.is_null() {
        read_dwg(exe, path)
    } else {
        read_dxf(path)
    };
    SetCursor(cursor);
    if file.is_null() {
        return -1i32;
    }
    let mut part: *mut u16 = path;
    {
        let mut p: *mut u16 = path;
        while (*p) != 0 {
            if (*p as i32) == 92 || (*p as i32) == 47 {
                part = p.offset(1isize);
            }
            p = p.add(1);
        }
    }
    let mut name: [i8; 1024] = [0; 1024];
    let mut summary: [i8; 256] = [0; 256];
    let mut unit_labels: [i8; 320] = [0; 320];
    if (WideCharToMultiByte(
        65001u32,
        0u32,
        part,
        -1i32,
        &raw mut name as *mut i8,
        (size_of::<[i8; 1024]>() as i32),
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) == 0)
    {
        strcpy(&raw mut name as *mut i8, c"Drawing".as_ptr().cast_mut());
    }
    let layers: *mut Json = node(ARRAY);
    let options: *mut Json = drawing_defaults(file, layers);
    snprintf(
        &raw mut summary as *mut i8,
        size_of::<[i8; 256]>(),
        c"%s, %d objects on %d layers, %d skipped"
            .as_ptr()
            .cast_mut(),
        if (*(&raw mut (*file).version as *mut i8) as i32) != 0 {
            (&raw mut (*file).version as *mut i8)
        } else {
            c"DXF".as_ptr().cast_mut()
        },
        (*file).count,
        count(layers),
        (*file).skipped,
    );
    let mut unit_names0: [*mut i8; 6] = [
        c"Inches".as_ptr().cast_mut(),
        c"Feet".as_ptr().cast_mut(),
        c"Millimeters".as_ptr().cast_mut(),
        c"Centimeters".as_ptr().cast_mut(),
        c"Meters".as_ptr().cast_mut(),
        c"Yards".as_ptr().cast_mut(),
    ];
    let mut len: usize = 0usize;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[DxfUnit; 6]>() / size_of::<DxfUnit>()) as i32)) {
            {
                let u: *mut DxfUnit = (&raw mut dxf_units as *mut DxfUnit).offset(i as isize);
                len += (snprintf(
                    (&raw mut unit_labels as *mut i8).offset(len as isize),
                    size_of::<[i8; 320]>() - len,
                    c"%s%s=%s%s".as_ptr().cast_mut(),
                    if i != 0 {
                        c"|".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    (*u).id,
                    *(&raw mut unit_names0 as *mut *mut i8).offset(i as isize),
                    if u == dxf_guess(file) {
                        (if (*file).units == (*u).code {
                            c" (file units)".as_ptr().cast_mut()
                        } else {
                            c" (estimated)".as_ptr().cast_mut()
                        })
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                ) as usize);
            }
            i += 1;
        }
    }
    let mut f: [Setting; 13] = [Setting { page: wide_ptr!("Drawing"), path: c"_file".as_ptr().cast_mut(), label: wide_ptr!("Source file"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut name  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Drawing"), path: c"_contents".as_ptr().cast_mut(), label: wide_ptr!("Contents"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut summary  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Drawing"), path: c"units".as_ptr().cast_mut(), label: wide_ptr!("Drawing units"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut unit_labels  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Drawing"), path: c"levelId".as_ptr().cast_mut(), label: wide_ptr!("Floor"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: get(plan(), c"levels".as_ptr().cast_mut()) }, Setting { page: wide_ptr!("Drawing"), path: c"placement".as_ptr().cast_mut(), label: wide_ptr!("Placement"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"beside=Beside existing plan|origin=Top left at plan origin|keep=Keep source coordinates".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Drawing"), path: c"mode".as_ptr().cast_mut(), label: wide_ptr!("Import as"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"group=One movable drawing|editable=Editable CAD objects".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Drawing"), path: c"_layers".as_ptr().cast_mut(), label: wide_ptr!("Layers and terrain"), type_: ACTION_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Layer Mapping...".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Objects"), path: c"text".as_ptr().cast_mut(), label: wide_ptr!("Text and labels"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Objects"), path: c"fills".as_ptr().cast_mut(), label: wide_ptr!("Fills and hatches"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Objects"), path: c"points".as_ptr().cast_mut(), label: wide_ptr!("Points"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Objects"), path: c"join".as_ptr().cast_mut(), label: wide_ptr!("Join lines in grouped drawing"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Objects"), path: c"_terrain".as_ptr().cast_mut(), label: wide_ptr!("Terrain"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Mapped survey data goes to the first floor.".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Objects"), path: c"_limit".as_ptr().cast_mut(), label: wide_ptr!("Editable objects"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Up to 10,000 objects and 100,000 vertices.".as_ptr().cast_mut(), ..zeroed() }];
    let mut info: ImportOptions = ImportOptions {
        file: file,
        draft: options,
        layers: layers,
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Import Drawing"),
        target: options,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 13]>() / size_of::<Setting>()) as i32),
        owner: app.main,
        ..zeroed()
    };
    ui.on_edit = choose_layers as *mut c_void;
    ui.context = &raw mut info as *mut c_void;
    ui.diagram = dxf_preview as *mut c_void;
    let mut result: i32 = 0;
    if inspect_settings(&raw mut ui) {
        cursor = SetCursor(LoadCursorW(
            null_mut::<c_void>(),
            (32514u16 as u64) as *mut u16,
        ));
        result = if (apply_drawing(file, &raw mut name as *mut i8, options, true) as i32) != 0 {
            1
        } else {
            (-2i32)
        };
        SetCursor(cursor);
    }
    drop(options);
    drop(layers);
    free_dxf(file);
    return result;
}
