use crate::*;
use core::cmp::Ordering;
use core::ffi::CStr;
unsafe fn mep(group: *mut i8) -> *mut Json {
    return get(get(scene_library().data, c"mep".as_ptr().cast_mut()), group);
}

pub(crate) fn run_definition<'a>(library: PlanRef<'a>, item: PlanRef<'_>) -> PlanRef<'a> {
    library
        .field(c"mep")
        .field(c"kinds")
        .field(item.text(c"kind"))
}

fn compatible(material: PlanRef<'_>, kind: &CStr) -> bool {
    material
        .field(c"kinds")
        .children()
        .any(|system| system.as_text() == kind)
}

pub(crate) fn pipe_material_spec<'a>(library: PlanRef<'a>, item: PlanRef<'_>) -> PlanRef<'a> {
    let materials = library.field(c"mep").field(c"materials");
    let requested = materials.find_id(item.text(c"material"));
    if compatible(requested, item.text(c"kind")) {
        requested
    } else {
        materials.find_id(run_definition(library, item).text(c"defaultMaterial"))
    }
}

fn is_duct(library: PlanRef<'_>, item: PlanRef<'_>) -> bool {
    run_definition(library, item).is(c"family", c"duct")
}

fn has_rectangular_section(item: PlanRef<'_>) -> bool {
    !item.is(c"kind", c"flex-duct") && item.is(c"shape", c"rect")
}

fn outside_width(library: PlanRef<'_>, item: PlanRef<'_>) -> f64 {
    let size = item.num(c"size");
    if is_duct(library, item) {
        return if has_rectangular_section(item) {
            item.number(c"ductWidth", 12.0)
        } else {
            size
        };
    }
    if !matches!(
        pipe_material_spec(library, item).id().to_bytes(),
        b"abs" | b"pvc" | b"black-iron" | b"cast-iron"
    ) {
        return size + 0.125;
    }
    const DIAMETERS: &[(f64, f64)] = &[
        (0.5, 0.84),
        (0.75, 1.05),
        (1.0, 1.315),
        (1.25, 1.66),
        (1.5, 1.9),
        (2.0, 2.375),
        (2.5, 2.875),
        (3.0, 3.5),
        (4.0, 4.5),
    ];
    DIAMETERS
        .iter()
        .find(|(nominal, _)| (nominal - size).abs() < 1e-5)
        .map_or(size * 1.15, |&(_, diameter)| diameter)
}

#[no_mangle]
pub unsafe extern "C" fn run_info(o: *mut Json) -> *mut Json {
    // SAFETY: the run and scene catalog are readable here. The result belongs to the catalog.
    unsafe {
        run_definition(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
    .as_ptr()
    .cast_mut()
}

unsafe fn air(o: *mut Json) -> bool {
    unsafe {
        is_duct(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
}

unsafe fn rectangular(o: *mut Json) -> bool {
    unsafe { air(o) && has_rectangular_section(PlanRef::from_raw(o)) }
}

#[no_mangle]
pub unsafe extern "C" fn run_material(o: *mut Json) -> *mut Json {
    // SAFETY: the run and scene catalog are readable here. The result belongs to the catalog.
    unsafe {
        pipe_material_spec(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
    .as_ptr()
    .cast_mut()
}

#[no_mangle]
pub unsafe extern "C" fn run_width(o: *mut Json) -> f64 {
    // SAFETY: the run and scene catalog remain unchanged through this calculation.
    unsafe {
        outside_width(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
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
                    let old = n;
                    n += 1;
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
                number(r, numbers[i as usize], f32::NAN as f64) as f64,
            ) <= 0)
            {
                unset(r, numbers[i as usize]);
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
                    && compatible(
                        PlanRef::from_raw(mep(c"materials".as_ptr().cast_mut()))
                            .find_id(CStr::from_ptr(text(o, key))),
                        CStr::from_ptr(kind),
                    )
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
        at(
            get(scene_library().data, c"templates".as_ptr().cast_mut()),
            0,
        ),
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
                let mut set: *mut Json = find_id(sets, names[i as usize]);
                if set.is_null() && i >= 2 && (first as i32) != 0 {
                    set = push(sets, copy(find_id(originals, names[i as usize])));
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
                                || !get(over, layers[j as usize]).is_null()
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            setbool(over, layers[j as usize], false);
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
    run_height_for(PlanRef::from_raw(p), PlanRef::from_raw(o))
}

fn run_height_for(p: PlanRef<'_>, o: PlanRef<'_>) -> f64 {
    let levels = p.field(c"levels");
    for (i, level) in levels.children().enumerate() {
        if !o.is(c"levelId", level.id()) {
            continue;
        }
        if o.is(c"elevation", c"ceiling") {
            let default = p.settings().number(c"floorThickness", 12.0);
            return level.num(c"height")
                + 0.5 * levels.at(i as i32 + 1).number(c"floorThickness", default);
        }
        return if o.is(c"elevation", c"custom") {
            o.number(c"z", 48.0)
        } else {
            -0.5 * level.number(c"floorThickness", 12.0)
        };
    }
    0.0
}

/// The 3D centerline of a run: its plan points at the run height, falling
/// along a drain, with a riser at each end that has one. A point within a
/// hundredth of an inch of the one before it is left out.
fn rise_path(plan: &[V], mut y: f64, slope: f64, start: f64, end: f64) -> Vec<V3> {
    let mut out: Vec<V3> = Vec::with_capacity(plan.len() + 2);
    let (Some(&first), Some(&last)) = (plan.first(), plan.last()) else {
        return out;
    };
    let mut place = |q: V, z: f64| {
        if !z.is_finite() {
            return;
        }
        let b = V3 {
            x: q.x,
            y: z,
            z: q.y,
        };
        if let Some(&prior) = out.last() {
            let delta = plus(b, times(prior, -1.0));
            if dot3(delta, delta) < 0.0001 {
                return;
            }
        }
        out.push(b);
    };
    place(first, start);
    for (i, &q) in plan.iter().enumerate() {
        if i != 0 {
            y -= dist(plan[i - 1], q) * slope;
        }
        place(q, y);
    }
    place(last, end);
    out
}

fn run_path(p: PlanRef<'_>, o: PlanRef<'_>) -> Vec<V3> {
    let pts = o.field(c"pts");
    let l = p.field(c"levels").find_id(o.text(c"levelId"));
    if l.is_null() || pts.count() < 2 {
        return Vec::new();
    }
    let base = l.num(c"elevation");
    let slope = if o.is(c"kind", c"drain") {
        fmax(0.0, o.number(c"slope", 0.0)) / 12.0
    } else {
        0.0
    };
    let plan: Vec<V> = (0..pts.count()).map(|i| pts.at(i).xy()).collect();
    rise_path(
        &plan,
        base + run_height_for(p, o),
        slope,
        base + o.number(c"riseStart", f64::NAN),
        base + o.number(c"riseEnd", f64::NAN),
    )
}

fn path_length(path: &[V3]) -> f64 {
    let mut total = 0.0;
    for leg in path.windows(2) {
        let d = plus(leg[1], times(leg[0], -1.0));
        total += sqrt(dot3(d, d));
    }
    total
}

#[no_mangle]
pub unsafe extern "C" fn run_length(p: *mut Json, o: *mut Json) -> f64 {
    // SAFETY: the caller passes live or null trees and does not edit them
    // during the call.
    path_length(&run_path(PlanRef::from_raw(p), PlanRef::from_raw(o)))
}

#[no_mangle]
pub unsafe extern "C" fn run_elbows(o: *mut Json) -> i32 {
    run_elbows_for(PlanRef::from_raw(o))
}

fn run_elbows_for(o: PlanRef<'_>) -> i32 {
    let mut n =
        i32::from(!o.field(c"riseStart").is_null()) + i32::from(!o.field(c"riseEnd").is_null());
    let pts = o.field(c"pts");
    for i in 1..pts.count() - 1 {
        let b = pts.at(i).xy();
        let u = unit(sub(b, pts.at(i - 1).xy()));
        let w = unit(sub(pts.at(i + 1).xy(), b));
        if dot(u, w) < cos(std::f64::consts::PI / 180.0) {
            n += 1;
        }
    }
    n
}

/// An open end of a run, which may land on another run as a tee.
#[derive(Copy, Clone)]
struct RunTip<'a> {
    i: usize,
    bit: u8,
    level: &'a CStr,
    system: &'a CStr,
    q: V,
    coordinate: f64,
}

/// The plan shape of one run, read once so the search needs no plan access.
struct RunLine<'a> {
    level: &'a CStr,
    system: &'a CStr,
    pts: Vec<V>,
    /// Whether the start and the end have no riser.
    open: [bool; 2],
    /// Tees on this run are counted for the caller.
    host: bool,
}

/// The C comparison `(x > y) - (x < y)`. A NaN is equal to every number.
fn number_order(x: f64, y: f64) -> Ordering {
    if x > y {
        Ordering::Greater
    } else if x < y {
        Ordering::Less
    } else {
        Ordering::Equal
    }
}

/// The first tip at or after `value`. The same bisection as before, so the
/// result is unchanged even when a NaN coordinate breaks the order.
fn first_tip(tips: &[RunTip<'_>], value: f64) -> usize {
    let mut lo = 0;
    let mut n = tips.len();
    while lo < n {
        let mid = lo + (n - lo) / 2;
        if tips[mid].coordinate < value {
            lo = mid + 1;
        } else {
            n = mid;
        }
    }
    lo
}

// Bit 0 marks a tee at the start and bit 1 at the end. Scan the narrower axis
// of each main segment so drawing a network does not compare every pair of runs.

/// One mask per run, and the number of tees on host runs. `None` is a run
/// that takes no part, such as one on another level.
fn tee_mask(lines: &[Option<RunLine<'_>>]) -> (Vec<u8>, i32) {
    let mut mask = vec![0u8; lines.len()];
    let mut tees = 0;
    if lines.len() < 2 {
        return (mask, tees);
    }
    let mut tips: Vec<RunTip<'_>> = Vec::with_capacity(lines.len() * 2);
    for (i, line) in lines.iter().enumerate() {
        let Some(line) = line else { continue };
        for k in 0..2 {
            if line.open[k] {
                tips.push(RunTip {
                    i,
                    bit: 1 << k,
                    level: line.level,
                    system: line.system,
                    q: line.pts[if k != 0 { line.pts.len() - 1 } else { 0 }],
                    coordinate: 0.0,
                });
            }
        }
    }
    for upright in [false, true] {
        if tips.is_empty() {
            break;
        }
        for tip in &mut tips {
            tip.coordinate = if upright { tip.q.y } else { tip.q.x };
        }
        crt_sort(&mut tips, |a, b| number_order(a.coordinate, b.coordinate));
        for (i, line) in lines.iter().enumerate() {
            let Some(line) = line else { continue };
            let start = line.pts[0];
            let end = line.pts[line.pts.len() - 1];
            for leg in line.pts.windows(2) {
                let (a, b) = (leg[0], leg[1]);
                if (fabs(a.x - b.x) > fabs(a.y - b.y)) != upright {
                    continue;
                }
                let x = if upright { a.y } else { a.x };
                let y = if upright { b.y } else { b.x };
                let mut k = first_tip(&tips, fmin(x, y) - 0.5);
                while k < tips.len() && tips[k].coordinate <= fmax(x, y) + 0.5 {
                    let t = tips[k];
                    k += 1;
                    if i == t.i
                        || (mask[t.i] & t.bit) != 0
                        || line.system != t.system
                        || line.level != t.level
                    {
                        continue;
                    }
                    if dist(t.q, start) > 0.5
                        && dist(t.q, end) > 0.5
                        && dist(t.q, closest(t.q, a, b)) <= 0.5
                    {
                        mask[t.i] |= t.bit;
                        if line.host {
                            tees += 1;
                        }
                    }
                }
            }
        }
    }
    (mask, tees)
}

/// The tee mask of every run, and the tees on `host0` when it is given.
///
/// # Safety
/// `p` must be a live plan or null, `level` a C string or null, and the
/// catalog loaded. `host0` is only compared, never read.
unsafe fn junctions(p: *mut Json, level: *mut i8, host0: *mut Json) -> (Vec<u8>, i32) {
    let runs: *mut Json = get(p, c"mepRuns".as_ptr().cast_mut());
    let size = usize::try_from(count(runs)).unwrap_or(0);
    if size < 2 {
        return (vec![0u8; size], 0);
    }
    let mut lines: Vec<Option<RunLine<'_>>> = Vec::with_capacity(size);
    for i in 0..size as i32 {
        let o: *mut Json = at(runs, i);
        // SAFETY: the plan and the catalog are not edited during this call,
        // so the texts borrowed here outlive `lines`.
        let run = PlanRef::from_raw(o);
        let pts = run.field(c"pts");
        if pts.count() < 2 || (!level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level)) {
            lines.push(None);
            continue;
        }
        lines.push(Some(RunLine {
            level: run.text(c"levelId"),
            system: PlanRef::from_raw(run_info(o)).text(c"system"),
            pts: (0..pts.count()).map(|j| pts.at(j).xy()).collect(),
            open: [
                run.field(c"riseStart").is_null(),
                run.field(c"riseEnd").is_null(),
            ],
            host: o == host0,
        }));
    }
    tee_mask(&lines)
}

/// The caller releases the mask with `free`. It has one byte per run.
#[no_mangle]
pub unsafe extern "C" fn run_junctions(p: *mut Json, level: *mut i8) -> *mut u8 {
    let (mask, _) = junctions(p, level, null_mut::<Json>());
    let out: *mut u8 = resize(null_mut::<c_void>(), mask.len()) as *mut u8;
    if !out.is_null() && !mask.is_empty() {
        // SAFETY: `out` is a fresh block of `mask.len()` bytes.
        core::ptr::copy_nonoverlapping(mask.as_ptr(), out, mask.len());
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn run_tees(p: *mut Json, o: *mut Json) -> i32 {
    let runs: *mut Json = get(p, c"mepRuns".as_ptr().cast_mut());
    let (mask, _) = junctions(
        p,
        text(o, c"levelId".as_ptr().cast_mut()),
        null_mut::<Json>(),
    );
    for (i, &bits) in mask.iter().enumerate() {
        if at(runs, i as i32) == o {
            return tee_count(bits);
        }
    }
    0
}

unsafe fn rectangular_leg(s: *mut Scene, a: V3, b: V3, side: V3, w: f64, h: f64, rgb: u32) {
    let dir: V3 = normalized(plus(b, times(a, -1i32 as f64)));
    let mut x: V3 = side;
    let y: V3 = times(normal3(dir, x), h * 0.5f64);
    x = times(x, w * 0.5f64);
    let v0: V3 = plus(x, y);
    let v1: V3 = plus(x, times(y, -1i32 as f64));
    let mut shift: [V3; 4] = [v0, v1, times(v0, -1i32 as f64), times(v1, -1i32 as f64)];
    let mut lo: [V3; 4] = [V3::default(); 4];
    let mut hi: [V3; 4] = [V3::default(); 4];
    {
        let mut k: i32 = 0;
        while k < 4 {
            {
                lo[k as usize] = plus(a, shift[k as usize]);
                hi[k as usize] = plus(b, shift[k as usize]);
            }
            k += 1;
        }
    }
    model_quad(s, lo[0], lo[1], lo[2], lo[3], rgb);
    model_quad(s, hi[3], hi[2], hi[1], hi[0], rgb);
    {
        let mut k: i32 = 0;
        while k < 4 {
            {
                let j: i32 = (k + 1) % 4;
                model_quad(
                    s,
                    lo[k as usize],
                    hi[k as usize],
                    hi[j as usize],
                    lo[j as usize],
                    rgb,
                );
            }
            k += 1;
        }
    }
}

/// The direction of leg `i`, which needs a point after it.
fn run_direction(path: &[V3], i: usize) -> V3 {
    normalized(plus(path[i + 1], times(path[i], -1.0)))
}

unsafe fn duct_legs(s: *mut Scene, path: &[V3], w: f64, h: f64, rgb: u32) {
    let n = path.len();
    {
        let mut i: usize = 0;
        while i + 1 < n {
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
                    plus(path[i], times(d, -before))
                } else {
                    path[i]
                };
                let b: V3 = if i + 2 < n {
                    plus(path[i + 1], times(d, after))
                } else {
                    path[i + 1]
                };
                rectangular_leg(s, a, b, side, w, h, rgb);
            }
            i += 1;
        }
    }
}

unsafe fn run_fitting(s: *mut Scene, center: V3, r: f64, sides: i32, rgb: u32) {
    let bands: i32 = sides / 2;
    let mut ring: [[V3; 16]; 2] = [[V3::default(); 16]; 2];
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
                                (*s).triangle.emit(
                                    (*s).user,
                                    *lower.offset(k as isize),
                                    *upper.offset(k as isize),
                                    *upper.offset(j as isize),
                                    rgb,
                                );
                            }
                            if i > 1 {
                                (*s).triangle.emit(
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

unsafe fn round_legs(s: *mut Scene, path: &[V3], radius: f64, duct: bool, rgb: u32) {
    let n = path.len();
    let sides: i32 = if (duct as i32) != 0 {
        16
    } else {
        (if radius > 1.0f64 { 12 } else { 10 })
    };
    {
        let mut i: usize = 1;
        while i < n {
            {
                let axis: V3 = run_direction(path, i - 1);
                let a: V3 = path[i - 1];
                let b: V3 = path[i];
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
        let mut i: usize = 0;
        while i < n {
            {
                let end: bool = i == 0 || i + 1 == n;
                if !duct || !end {
                    run_fitting(
                        s,
                        path[i],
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
    // SAFETY: the scene plan and the run are live and are not edited while
    // the model is built.
    let path: Vec<V3> = run_path(PlanRef::from_raw((*s).plan), PlanRef::from_raw(o));
    let path: &[V3] = &path;
    if path.len() >= 2 {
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
                round_legs(s, path, r + 0.6f64, false, rgb | 134217728u32);
            }
            round_legs(s, path, r, duct, rgb);
        }
    }
}

/* Pipe and duct tools use the same sketch editor as open trim paths. */

#[no_mangle]
pub extern "C" fn mep_tool_kind(cmd: i32) -> *mut i8 {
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
    let mut q: V = V::default();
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

fn guide_point(from: V, raw: V, diagonal: bool, grid: f64) -> V {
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
        let grid: f64 =
            if (option(app().prefs.get(), c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0 {
                clamp(
                    number(
                        app().prefs.get(),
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
                    && !get(definition(scene_library(), o), c"mep".as_ptr().cast_mut()).is_null()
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
            app().prefs.get(),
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
    let snap: bool = !free_move
        && (option(app().prefs.get(), c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0;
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
            || !option(app().prefs.get(), c"objectSnaps".as_ptr().cast_mut(), true)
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
    if app().sketch.get().is_null() {
        app().sketch.set(node(ARRAY));
    }
    let mut key: [i8; 256] = [0; 256];
    if !ctrl {
        run_snap(
            plan(),
            level_id(),
            mep_tool_kind(app().variant.get()),
            &raw mut p,
            clamp(9.0f64 / tool_zoom(), 0.5f64, 12.0f64),
            &raw mut key as *mut i8,
            null_mut::<Json>(),
        );
    }
    append_run_point(app().sketch.get(), p, shift, ctrl, &raw mut key as *mut i8);
    app().start.set(p);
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
    let kind: *mut i8 = mep_tool_kind(app().variant.get());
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
        app().sketch.set(node(ARRAY));
        push(app().sketch.get(), anchor);
        app().start.set({
            let value = {
                let value = xy(anchor);
                app().snapped.set(value);
                value
            };
            app().end.set(value);
            value
        });
    }
    select_one(r);
    app().clear_typed();
    changed(true);
}

unsafe extern "C" fn finish_run(pts: *mut Json) {
    run_install(pts, false);
}

#[no_mangle]
pub unsafe extern "C" fn run_drawing() -> bool {
    return app()
        .sketch_done
        .get()
        .is_some_and(|done| std::ptr::fn_addr_eq(done, finish_run as SketchDone))
        && app().view.get() == PLAN_VIEW
        && (*mep_tool_kind(app().variant.get()) as i32) != 0
        && app().edit_mode.get() == 0;
}

unsafe fn run_cursor(raw: V, shift: bool, ctrl: bool, key: *mut i8) -> V {
    let origin: *mut Json = at(app().sketch.get(), 0);
    let mut q: V = raw;
    let mut from: V = xy(origin);
    let tol: f64 = if (option(app().prefs.get(), c"objectSnaps".as_ptr().cast_mut(), true) as i32)
        != 0
        && !keydown(83)
    {
        clamp(8.0f64 / fmax(tool_zoom(), 0.01f64), 0.1f64, 48.0f64)
    } else {
        0.0f64
    };
    let hit: bool = target_snap(
        plan(),
        level_id(),
        mep_tool_kind(app().variant.get()),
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
    app().snapped.set(q);
    app().snap_active.set(
        (option(app().prefs.get(), c"showSnap".as_ptr().cast_mut(), true) as i32) != 0
            && ((hit as i32) != 0 || dist(raw, q) > 0.001f64),
    );
    app().snap_kind.set(SNAP_END);
    app().end.set(q);
    return q;
}

#[no_mangle]
pub unsafe extern "C" fn run_motion(raw: V, keys: u64) {
    let mut key: [i8; 256] = [0; 256];
    app()
        .drag_ctrl
        .set((keys & 8u64) != 0u64 || (keydown(17) as i32) != 0);
    app()
        .drag_shift
        .set((keys & 4u64) != 0u64 || (keydown(16) as i32) != 0);
    run_cursor(
        raw,
        app().drag_shift.get(),
        app().drag_ctrl.get(),
        &raw mut key as *mut i8,
    );
}

unsafe fn build_leg(q: V, shift: bool, ctrl: bool, key: *mut i8) {
    if app().sketch.get().is_null() || dist(xy(at(app().sketch.get(), 0)), q) < 0.25f64 {
        return;
    }
    let pts: *mut Json = app().sketch.get();
    app().sketch.set(null_mut::<Json>());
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
    if !app().sketch.get().is_null() {
        build_leg(q, shift, ctrl, &raw mut key as *mut i8);
    } else {
        app().sketch.set(node(ARRAY));
        append_run_point(app().sketch.get(), q, shift, ctrl, &raw mut key as *mut i8);
        if (*(&raw mut key as *mut i8)) == 0 {
            let spec: *mut Json = run_spec(plan(), mep_tool_kind(app().variant.get()), false);
            let mut prepend: bool = false;
            let r: *mut Json = matching_run(q, spec, &raw mut prepend);
            if !r.is_null() {
                run_anchor(at(app().sketch.get(), 0), r, prepend);
            }
            drop(spec);
        }
        app().start.set({
            let value = {
                let value = xy(at(app().sketch.get(), 0));
                app().snapped.set(value);
                value
            };
            app().end.set(value);
            value
        });
    }
    app().clear_typed();
    status();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn run_key(key: i32) -> bool {
    if !run_drawing() || app().sketch.get().is_null() {
        return false;
    }
    if key == 27 {
        cancel_drag();
        status();
        return true;
    }
    if key == 8 || key == 46 {
        if (app().typed.get()[0]) != 0 {
            app().pop_typed();
        }
        status();
        return true;
    }
    if key != 13 {
        return false;
    }
    if (app().typed.get()[0]) == 0 {
        if count(app().sketch.get()) > 1 {
            return false;
        }
        cancel_drag();
        status();
        return true;
    }
    let mut len: f64 = 0.0;
    if ((read_field_number(
        app().typed.as_ptr().cast::<i8>(),
        DISTANCE,
        units(plan()),
        &raw mut len,
    ) as i32)
        != 0
        && len > 0.0f64
        && len < 10000000.0f64)
    {
        let a: V = xy(at(app().sketch.get(), 0));
        let d: V = sub(app().end.get(), a);
        let mut angle: f64 = if length(d) < 1e-06f64 {
            0.0f64
        } else {
            atan2(d.y, d.x)
        };
        if !app().drag_ctrl.get() {
            if app().drag_shift.get() {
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
    app().clear_typed();
    redraw();
    status();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn run_preview() -> *mut Json {
    if !run_drawing()
        || app().sketch.get().is_null()
        || dist(xy(at(app().sketch.get(), 0)), app().end.get()) < 0.25f64
    {
        return null_mut::<Json>();
    }
    let r: *mut Json = run_spec(plan(), mep_tool_kind(app().variant.get()), false);
    let pts: *mut Json = copy(app().sketch.get());
    append_run_point(
        pts,
        app().end.get(),
        app().drag_shift.get(),
        app().drag_ctrl.get(),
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
    let (_, tees) = junctions(plan(), text(r, c"levelId".as_ptr().cast_mut()), r);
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
            if compatible(
                PlanRef::from_raw(list).at(i),
                PlanRef::from_raw(draft).text(c"kind"),
            ) {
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
    let mut f: [Setting; 25] = [Setting::default(); 25];
    let mut n: i32 = 0;
    if !defaults {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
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
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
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
        ..Default::default()
    };
    if !duct {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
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
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"shape".as_ptr().cast_mut(),
            label: wide_ptr!("Duct shape"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"round=Round|rect=Rectangular".as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"ductWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Rectangular width"),
            type_: POSITIVE,
            initial: 14.0f64,
            min: 2.0f64,
            max: 240.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"ductHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Rectangular height"),
            type_: POSITIVE,
            initial: 8.0f64,
            min: 2.0f64,
            max: 240.0f64,
            ..Default::default()
        };
    }
    if is(
        draft,
        c"kind".as_ptr().cast_mut(),
        c"drain".as_ptr().cast_mut(),
    ) {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"slope".as_ptr().cast_mut(),
            label: wide_ptr!("Fall in inches per foot"),
            type_: REAL_VALUE,
            initial: 0.25f64,
            min: 0.0f64,
            max: 12.0f64,
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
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
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("General"),
        path: c"z".as_ptr().cast_mut(),
        label: wide_ptr!("Custom center height"),
        type_: DISTANCE,
        initial: (if (duct as i32) != 0 { 84 } else { 48 }) as f64,
        min: -10000i32 as f64,
        max: 10000.0f64,
        ..Default::default()
    };
    if defaults {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"_reset".as_ptr().cast_mut(),
            label: wide_ptr!("Restore original defaults"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    } else {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Plan label"),
            type_: LABEL,
            ..Default::default()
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
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Connections"),
            path: c"startRise".as_ptr().cast_mut(),
            label: wide_ptr!("Vertical leg at start"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Connections"),
            path: c"riseStart".as_ptr().cast_mut(),
            label: wide_ptr!("Start height above floor"),
            type_: DISTANCE,
            initial: rise,
            min: -10000i32 as f64,
            max: 10000.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Connections"),
            path: c"endRise".as_ptr().cast_mut(),
            label: wide_ptr!("Vertical leg at end"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Connections"),
            path: c"riseEnd".as_ptr().cast_mut(),
            label: wide_ptr!("End height above floor"),
            type_: DISTANCE,
            initial: rise,
            min: -10000i32 as f64,
            max: 10000.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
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
            ..Default::default()
        };
        if flag(draft, c"auto".as_ptr().cast_mut()) {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Connections"),
                path: c"auto".as_ptr().cast_mut(),
                label: wide_ptr!("Allow automatic rerouting"),
                type_: CHECK_BOX,
                initial: 1.0f64,
                ..Default::default()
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
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Measurements"),
                path: c"_total".as_ptr().cast_mut(),
                label: wide_ptr!("Length"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut length0 as *mut i8,
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Measurements"),
                path: c"_plan".as_ptr().cast_mut(),
                label: wide_ptr!("Plan length"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut length2 as *mut i8,
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Measurements"),
                path: c"_height".as_ptr().cast_mut(),
                label: wide_ptr!("Centerline"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut height as *mut i8,
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Measurements"),
                path: c"_fittings".as_ptr().cast_mut(),
                label: wide_ptr!("Fittings"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut fit as *mut i8,
                ..Default::default()
            };
            if flag(draft, c"auto".as_ptr().cast_mut()) {
                f[{
                    let old = n;
                    n += 1;
                    old
                } as usize] = Setting {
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
                    ..Default::default()
                };
            }
        }
    }
    let mut title: [u16; 96] = [0; 96];
    write_wide(
        &mut title,
        PlanRef::from_raw(run_info(draft)).text(c"title"),
    );
    let mut ui: Inspector = Inspector {
        title: &raw mut title as *mut u16,
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        ..Default::default()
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
    let kind: *mut i8 = mep_tool_kind(app().variant.get());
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

/// The schedule columns that tell one kind of run from another. The texts
/// are borrowed from the plan and the catalog.
#[derive(Copy, Clone)]
struct RunGroup<'a> {
    level: &'a CStr,
    type_: &'a CStr,
    mat: &'a CStr,
    width: f64,
    height: f64,
    index: i32,
}

/// Byte order of the texts, as `strcmp`, then the sizes.
fn compare_runs(x: &RunGroup<'_>, y: &RunGroup<'_>) -> Ordering {
    x.level
        .cmp(y.level)
        .then_with(|| x.type_.cmp(y.type_))
        .then_with(|| x.mat.cmp(y.mat))
        .then_with(|| number_order(x.width, y.width))
        .then_with(|| number_order(x.height, y.height))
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
    let mut groups: Vec<RunGroup<'_>> = Vec::new();
    for i in 0..count(runs) {
        let r: *mut Json = at(runs, i);
        if (!level.is_null() && !is(r, c"levelId".as_ptr().cast_mut(), level)) || air(r) != hvac {
            continue;
        }
        // SAFETY: the plan and the catalog are only read until the table is
        // complete, so these texts outlive `groups`.
        groups.push(RunGroup {
            level: PlanRef::from_raw(r).text(c"levelId"),
            type_: PlanRef::from_raw(run_info(r)).text(c"label"),
            mat: PlanRef::from_raw(run_material(r)).text(c"label"),
            width: if rectangular(r) {
                run_width(r)
            } else {
                num(r, c"size".as_ptr().cast_mut())
            },
            height: if rectangular(r) {
                num(r, c"ductHeight".as_ptr().cast_mut())
            } else {
                0.0f64
            },
            index: i,
        });
    }
    crt_sort(&mut groups, compare_runs);
    let (junction, _) = junctions(p, level, null_mut::<Json>());
    let n = groups.len();
    let mut i = 0;
    while i < n {
        if count(rows) >= 8192 {
            setbool(t, c"limited".as_ptr().cast_mut(), true);
            break;
        }
        let g: RunGroup<'_> = groups[i];
        let mut total: f64 = 0.0f64;
        let mut elbows: i32 = 0;
        let mut tees: i32 = 0;
        let mut j = i;
        loop {
            let r: *mut Json = at(runs, groups[j].index);
            total += run_length(p, r);
            elbows += run_elbows(r);
            tees += tee_count(junction[groups[j].index as usize]);
            j += 1;
            if !(j < n && compare_runs(&groups[j], &g) == Ordering::Equal) {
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
            (j - i) as i32,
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
                find_id(
                    get(p, c"levels".as_ptr().cast_mut()),
                    g.level.as_ptr().cast_mut(),
                ),
                c"name".as_ptr().cast_mut(),
            ),
            g.type_.as_ptr().cast_mut(),
            g.mat.as_ptr().cast_mut(),
            &raw mut size as *mut i8,
            &raw mut qty as *mut i8,
            &raw mut length0 as *mut i8,
            &raw mut bend as *mut i8,
            &raw mut tee as *mut i8,
        ];
        let row: *mut Json = push(rows, node(ARRAY));
        for value in values {
            push(row, string_value(value));
        }
        i = j;
    }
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
        start_sketch(base, cmd, false, Some(finish_run), null_mut::<Json>());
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
            app().mep_xray.set(!app().mep_xray.get());
            if (app().mep_xray.get() as i32) != 0
                && (!visible(p, c"plumbing".as_ptr().cast_mut(), true)
                    || !visible(p, c"hvac".as_ptr().cast_mut(), true))
            {
                setbool(layers, c"plumbing".as_ptr().cast_mut(), true);
                setbool(layers, c"hvac".as_ptr().cast_mut(), true);
                changed(true);
            }
            app().rebuild.set(true);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_sizes_keep_native_diameters_and_reject_incompatible_materials() {
        let lib = json::Owned::from_bytes(
            br#"{"mep":{"kinds":{
            "heat":{"family":"duct"},"flex-duct":{"family":"duct"},
            "waste":{"defaultMaterial":"pvc"}},"materials":[
                {"id":"pvc","kinds":["waste"]},{"id":"other","kinds":["heat"]}]}}"#,
        )
        .unwrap();
        let runs = json::Owned::from_bytes(
            br#"[
            {"kind":"waste","material":"other","size":1.5},
            {"kind":"waste","size":6},{"kind":"heat","shape":"rect","size":10},
            {"kind":"flex-duct","shape":"rect","size":10},
            {"kind":"heat","material":"other","size":8}]"#,
        )
        .unwrap();
        let lib = lib.view();
        let runs = runs.view();
        assert_eq!(pipe_material_spec(lib, runs.at(0)).id(), c"pvc");
        assert_eq!(pipe_material_spec(lib, runs.at(4)).id(), c"other");
        for (index, width) in [1.9, 6.9, 12., 10., 8.].into_iter().enumerate() {
            assert!(near(outside_width(lib, runs.at(index as i32)), width));
        }
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn line(
        system: &'static CStr,
        pts: &[V],
        open: [bool; 2],
        host: bool,
    ) -> Option<RunLine<'static>> {
        Some(RunLine {
            level: c"L1",
            system,
            pts: pts.to_vec(),
            open,
            host,
        })
    }

    #[test]
    fn path_keeps_the_run_height_and_measures_its_length() {
        let plan = [v(0.0, 0.0), v(120.0, 0.0), v(120.0, 60.0)];
        let flat = rise_path(&plan, 10.0, 0.0, f64::NAN, f64::NAN);
        assert_eq!(flat.len(), 3);
        assert!(flat.iter().all(|q| near(q.y, 10.0)));
        assert!(near(flat[2].x, 120.0) && near(flat[2].z, 60.0));
        assert!(near(path_length(&flat), 180.0));
        assert!(rise_path(&[], 10.0, 0.0, 0.0, 0.0).is_empty());
        let none = path_length(&[]);
        assert!(none == 0.0 && none.is_sign_positive());
    }

    #[test]
    fn path_adds_risers_and_falls_along_a_drain() {
        let plan = [v(0.0, 0.0), v(120.0, 0.0), v(120.0, 60.0)];
        let drain = rise_path(&plan, 10.0, 0.25 / 12.0, f64::NAN, 40.0);
        assert_eq!(drain.len(), 4);
        assert!(near(drain[0].y, 10.0) && near(drain[1].y, 7.5) && near(drain[2].y, 6.25));
        assert!(near(drain[3].x, 120.0) && near(drain[3].y, 40.0) && near(drain[3].z, 60.0));
        // A riser of no height and a repeated point add nothing.
        assert_eq!(rise_path(&plan, 10.0, 0.0, 10.0, f64::INFINITY).len(), 3);
        let repeated = [v(0.0, 0.0), v(0.0, 0.0), v(5.0, 0.0)];
        assert_eq!(rise_path(&repeated, 0.0, 0.0, f64::NAN, f64::NAN).len(), 2);
    }

    #[test]
    fn branch_end_on_a_main_run_is_a_tee() {
        let main = [v(0.0, 0.0), v(100.0, 0.0)];
        let branch = [v(50.0, 0.0), v(50.0, 40.0)];
        let lines = [
            line(c"cold", &main, [true, true], true),
            line(c"cold", &branch, [true, true], false),
            None,
        ];
        let (mask, tees) = tee_mask(&lines);
        assert_eq!(mask, [0, 1, 0]);
        assert_eq!(tees, 1);

        // The far end of an upright main is found on the other axis.
        let upright = [v(50.0, 40.0), v(50.0, 140.0), v(90.0, 140.0)];
        let stub = [v(10.0, 90.0), v(50.0, 90.0)];
        let lines = [
            line(c"cold", &upright, [true, true], false),
            line(c"cold", &stub, [true, true], true),
        ];
        let (mask, tees) = tee_mask(&lines);
        assert_eq!(mask, [0, 2]);
        assert_eq!(tees, 0);
    }

    #[test]
    fn other_systems_risers_and_shared_ends_are_not_tees() {
        let main = [v(0.0, 0.0), v(100.0, 0.0)];
        let branch = [v(50.0, 0.0), v(50.0, 40.0)];
        let other = [
            line(c"cold", &main, [true, true], true),
            line(c"hot", &branch, [true, true], false),
        ];
        assert_eq!(tee_mask(&other), (vec![0, 0], 0));
        let riser = [
            line(c"cold", &main, [true, true], true),
            line(c"cold", &branch, [false, true], false),
        ];
        assert_eq!(tee_mask(&riser), (vec![0, 0], 0));
        // Two runs that meet end to end form an elbow or a coupling.
        let corner = [v(100.0, 0.0), v(100.0, 40.0)];
        let joined = [
            line(c"cold", &main, [true, true], true),
            line(c"cold", &corner, [true, true], false),
        ];
        assert_eq!(tee_mask(&joined), (vec![0, 0], 0));
        let alone = [line(c"cold", &main, [true, true], true)];
        assert_eq!(tee_mask(&alone), (vec![0], 0));
    }

    #[test]
    fn first_tip_bisects_by_coordinate() {
        let tips: Vec<RunTip<'_>> = [1.0, 2.0, 2.0, 5.0]
            .into_iter()
            .map(|coordinate| RunTip {
                i: 0,
                bit: 1,
                level: c"",
                system: c"",
                q: v(0.0, 0.0),
                coordinate,
            })
            .collect();
        assert_eq!(first_tip(&tips, 0.0), 0);
        assert_eq!(first_tip(&tips, 2.0), 1);
        assert_eq!(first_tip(&tips, 2.5), 3);
        assert_eq!(first_tip(&tips, 9.0), 4);
        assert_eq!(first_tip(&[], 1.0), 0);
    }

    #[test]
    fn schedule_groups_sort_like_strcmp_then_size() {
        let group = |level, type_, mat, width, height, index| RunGroup {
            level,
            type_,
            mat,
            width,
            height,
            index,
        };
        let mut groups = vec![
            group(c"L2", c"Cold", c"PEX", 0.75, 0.0, 0),
            group(c"L1", c"Hot", c"PEX", 0.75, 0.0, 1),
            group(c"L1", c"Cold", c"PEX", 1.0, 0.0, 2),
            group(c"L1", c"Cold", c"PEX", 0.75, 0.0, 3),
            group(c"L1", c"Cold", c"Copper", 2.0, 0.0, 4),
            group(c"L1", c"Cold", c"PEX", 0.75, 0.0, 5),
            group(c"L1", c"Duct", c"Steel", 12.0, 10.0, 6),
            group(c"L1", c"Duct", c"Steel", 12.0, 8.0, 7),
        ];
        crt_sort(&mut groups, compare_runs);
        let order: Vec<i32> = groups.iter().map(|g| g.index).collect();
        assert_eq!(&order[..1], [4]);
        assert_eq!(&order[3..], [2, 7, 6, 1, 0]);
        let mut pair = [order[1], order[2]];
        pair.sort();
        assert_eq!(pair, [3, 5]);
        assert_eq!(compare_runs(&groups[1], &groups[2]), Ordering::Equal);
        // Bytes compare unsigned, and a prefix sorts first.
        let accent = group(c"\xc3\xa9", c"", c"", 0.0, 0.0, 0);
        let plain = group(c"z", c"", c"", 0.0, 0.0, 0);
        let longer = group(c"zz", c"", c"", 0.0, 0.0, 0);
        assert_eq!(compare_runs(&accent, &plain), Ordering::Greater);
        assert_eq!(compare_runs(&plain, &longer), Ordering::Less);
        let odd = group(c"z", c"", c"", f64::NAN, 0.0, 0);
        assert_eq!(compare_runs(&odd, &plain), Ordering::Equal);
    }
}
