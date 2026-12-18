use crate::*;
static mut palette: PlanPalette = unsafe {
    PlanPalette {
        line: ((((10u8 as i32) | (((100u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16)),
        ..zeroed()
    }
};
#[repr(C)]
#[derive(Copy, Clone)]
struct MarqueeEntry {
    pub object: *mut Json,
    pub box_: Bounds,
    pub next: i32,
    pub change: i32,
    pub touch: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Draw {
    pub dc: *mut c_void,
    pub writer: *mut DxfWriter,
    pub capture: *mut PasteOutline,
    pub trace_attached: bool,
    pub samples: *mut Json,
    pub sample: *mut Json,
    pub test: V,
    pub hit: *mut Json,
    pub owner: *mut Json,
    pub switches: *mut Json,
    pub selected: bool,
    pub selecting: bool,
    pub measuring: bool,
    pub fitting: bool,
    pub selection_only: bool,
    pub skip_owner: bool,
    pub overflow: bool,
    pub overlay: bool,
    pub dash: i32,
    pub entry_count: i32,
    pub capacity: i32,
    pub entries: *mut MarqueeEntry,
    pub buckets: *mut i32,
    pub crossing: bool,
    pub centers: bool,
    pub candidates: [*mut Json; 128],
    pub scores: [f64; 128],
    pub hits: i32,
    pub region: Bounds,
    pub extent: Bounds,
    pub obstacles: *mut FrameLabelBox,
    pub n_obstacles: i32,
    pub obstacle_cap: i32,
    pub note_budget: i32,
    pub hatch_budget: i32,
    pub collect: bool,
    pub openings: bool,
    pub has_roof: bool,
    pub roof_start: i32,
    pub roof_end: i32,
    pub spans: [i32; 4],
    pub label_anchor: V,
    pub label_size: f64,
    pub icon_scale: f64,
    pub icon_origin: V,
}
unsafe fn note_obstacle(d: *mut Draw, box_: FrameLabelBox) {
    if (!(*d).collect && !(*d).openings) || (*d).n_obstacles >= 8192 {
        return;
    }
    if (*d).n_obstacles == (*d).obstacle_cap {
        (*d).obstacle_cap = if (*d).obstacle_cap != 0 {
            (2 * (*d).obstacle_cap)
        } else {
            64
        };
        (*d).obstacles = (resize(
            (*d).obstacles as *mut c_void,
            (((*d).obstacle_cap as usize) * size_of::<FrameLabelBox>()),
        ) as *mut FrameLabelBox);
    }
    (*(*d).obstacles.offset({
        let place = &raw mut (*d).n_obstacles;
        let old = *place;
        *place += 1;
        old
    } as isize)) = box_;
}

unsafe fn rgb(c: u32) -> u32 {
    return ((((((c >> 16) as u8) as i32) | (((((c >> 8) as u8) as u16) as i32) << 8)) as u32)
        | (((c as u8) as u32) << 16));
}

unsafe fn display_color(d: *mut Draw, mut ink: u32) -> u32 {
    if ink == 4294967295u32 || ((*d).overlay as i32) != 0 {
        return ink;
    }
    if app.monochrome {
        ink = grayscale(ink);
    }
    return plan_ink(ink, &raw mut palette);
}

unsafe fn px(x: f64) -> i32 {
    return clamp(round(x), -8000000i32 as f64, 8000000.0f64) as i32;
}

unsafe fn pixel(q: V) -> tagPOINT {
    let a: V = screen(q);
    return tagPOINT {
        x: px(a.x),
        y: px(a.y),
    };
}

unsafe fn hit_score(d: *mut Draw, distance: f64) {
    if (*d).owner.is_null() {
        return;
    }
    let mut n: i32 = (*d).hits;
    let mut i: i32 = 0;
    while (i < n
        && (*(&raw mut (*d).candidates as *mut *mut Json).offset(i as isize)) != (*d).owner)
    {
        i += 1;
    }
    if i < n {
        if distance >= (*(&raw mut (*d).scores as *mut f64).offset(i as isize)) {
            return;
        }
        {
            let mut k: i32 = i;
            while k < n - 1 {
                {
                    (*(&raw mut (*d).candidates as *mut *mut Json).offset(k as isize)) =
                        *(&raw mut (*d).candidates as *mut *mut Json).offset((k + 1) as isize);
                    (*(&raw mut (*d).scores as *mut f64).offset(k as isize)) =
                        *(&raw mut (*d).scores as *mut f64).offset((k + 1) as isize);
                }
                k += 1;
            }
        }
        n -= 1;
    }
    i = 0;
    while (i < n && (*(&raw mut (*d).scores as *mut f64).offset(i as isize)) < distance) {
        i += 1;
    }
    if (i >= ((size_of::<[*mut Json; 128]>() / size_of::<*mut Json>()) as i32)) {
        return;
    }
    if (n < ((size_of::<[*mut Json; 128]>() / size_of::<*mut Json>()) as i32)) {
        n += 1;
    }
    {
        let mut k: i32 = n - 1;
        while k > i {
            {
                (*(&raw mut (*d).candidates as *mut *mut Json).offset(k as isize)) =
                    *(&raw mut (*d).candidates as *mut *mut Json).offset((k - 1) as isize);
                (*(&raw mut (*d).scores as *mut f64).offset(k as isize)) =
                    *(&raw mut (*d).scores as *mut f64).offset((k - 1) as isize);
            }
            k -= 1;
        }
    }
    (*(&raw mut (*d).candidates as *mut *mut Json).offset(i as isize)) = (*d).owner;
    (*(&raw mut (*d).scores as *mut f64).offset(i as isize)) = distance;
    (*d).hits = n;
    (*d).hit = *(&raw mut (*d).candidates as *mut *mut Json).offset(0isize);
}

/* Measure the same primitives the plan view uses. Colors are sampled
before display theme conversion. Weights and text heights use their
most frequent value so a single outline need not define a layer. */

unsafe fn sample_ink(s: *mut Json, key: *mut i8, color0: u32) {
    if color0 == 4294967295u32 || !get(s, key).is_null() {
        return;
    }
    let mut out: [i8; 16] = [0; 16];
    snprintf(
        &raw mut out as *mut i8,
        size_of::<[i8; 16]>(),
        c"#%02x%02x%02x".as_ptr().cast_mut(),
        (((color0 as u64) & 255u64) as u8) as i32,
        ((((((color0 as u16) as i32) >> 8) as u64) & 255u64) as u8) as i32,
        ((((color0 >> 16) as u64) & 255u64) as u8) as i32,
    );
    setstr(s, key, &raw mut out as *mut i8);
}

unsafe fn sample_mode(s: *mut Json, field: *mut i8, histogram: *mut i8, n: i32) {
    let mut key: [i8; 24] = [0; 24];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 24]>(),
        c"%d".as_ptr().cast_mut(),
        n,
    );
    let h: *mut Json = ensure(s, histogram, OBJECT);
    let mut entry: *mut Json = get(h, &raw mut key as *mut i8);
    if entry.is_null() {
        setnum(h, &raw mut key as *mut i8, 0.0f64);
        entry = get(h, &raw mut key as *mut i8);
    }
    (*entry).number += 1.0;
    if (*entry).number > num(h, c"peak".as_ptr().cast_mut()) {
        setnum(h, c"peak".as_ptr().cast_mut(), (*entry).number);
        setnum(s, field, n as f64);
    }
}

unsafe fn sample_stroke(d: *mut Draw, ink: u32, fill: u32, width: i32) {
    static mut styles: [*mut i8; 5] = unsafe {
        [
            c"Solid".as_ptr().cast_mut(),
            c"Dashed".as_ptr().cast_mut(),
            c"Dotted".as_ptr().cast_mut(),
            c"Center".as_ptr().cast_mut(),
            c"Hidden".as_ptr().cast_mut(),
        ]
    };
    let s: *mut Json = (*d).sample;
    sample_ink(s, c"color".as_ptr().cast_mut(), ink);
    sample_ink(s, c"fill".as_ptr().cast_mut(), fill);
    if ink != 4294967295u32 && width > 0 {
        if get(s, c"lineStyle".as_ptr().cast_mut()).is_null() {
            setstr(
                s,
                c"lineStyle".as_ptr().cast_mut(),
                (*(&raw mut styles as *mut *mut i8).offset(
                    (clamp(
                        (*d).dash as f64,
                        0.0f64,
                        ((((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32) - 1) as f64),
                    ) as i32) as isize,
                )),
            );
        }
        sample_mode(
            s,
            c"weight".as_ptr().cast_mut(),
            c"weights".as_ptr().cast_mut(),
            clamp(width as f64, 1.0f64, 128.0f64) as i32,
        );
    }
}

/* Collect the geometry for each object before applying a selection modifier.
Its drawing, label and callout can arrive in separate passes. */

unsafe fn marquee_hash(o: *mut Json) -> u32 {
    let key: usize = o as usize;
    return (((key >> 4) ^ (key >> 17)) as u32) * 2654435761u32;
}

unsafe fn marquee_entry(d: *mut Draw, o: *mut Json) -> *mut MarqueeEntry {
    if o.is_null() || ((*d).overflow as i32) != 0 {
        return null_mut::<MarqueeEntry>();
    }
    let hash: u32 = marquee_hash(o);
    if (*d).capacity != 0 {
        let mut index: i32 = *(*d)
            .buckets
            .offset((hash & (((*d).capacity - 1) as u32)) as isize);
        while index != 0 {
            let e: *mut MarqueeEntry = (*d).entries.offset((index - 1) as isize);
            if (*e).object == o {
                return e;
            }
            index = (*e).next;
        }
    }
    if (*d).entry_count == (*d).capacity {
        if (*d).capacity >= 262144 {
            (*d).overflow = true;
            return null_mut::<MarqueeEntry>();
        }
        (*d).capacity = if (*d).capacity != 0 {
            ((*d).capacity * 2)
        } else {
            64
        };
        (*d).entries = (resize(
            (*d).entries as *mut c_void,
            (((*d).capacity as usize) * size_of::<MarqueeEntry>()),
        ) as *mut MarqueeEntry);
        (*d).buckets = (resize(
            (*d).buckets as *mut c_void,
            (((*d).capacity as usize) * size_of::<i32>()),
        ) as *mut i32);
        memset(
            (*d).buckets as *mut c_void,
            0,
            (((*d).capacity as usize) * size_of::<i32>()),
        );
        {
            let mut i: i32 = 0;
            while i < (*d).entry_count {
                {
                    let e: *mut MarqueeEntry = (*d).entries.offset(i as isize);
                    let head: *mut i32 = (*d).buckets.offset(
                        (marquee_hash((*e).object) & (((*d).capacity - 1) as u32)) as isize,
                    );
                    (*e).next = *head;
                    (*head) = i + 1;
                }
                i += 1;
            }
        }
    }
    let head: *mut i32 = (*d)
        .buckets
        .offset((hash & (((*d).capacity - 1) as u32)) as isize);
    let e: *mut MarqueeEntry = (*d).entries.offset({
        let place = &raw mut (*d).entry_count;
        let old = *place;
        *place += 1;
        old
    } as isize);
    (*e) = MarqueeEntry {
        object: o,
        next: *head,
        ..zeroed()
    };
    (*head) = (*d).entry_count;
    return e;
}

unsafe fn overlaps_axis(
    origin: f64,
    delta: f64,
    lo: f64,
    hi: f64,
    start: *mut f64,
    end: *mut f64,
) -> bool {
    if fabs(delta) < 1e-12f64 {
        return origin >= lo && origin <= hi;
    }
    let a: f64 = (lo - origin) / delta;
    let b: f64 = (hi - origin) / delta;
    (*start) = fmax(*start, fmin(a, b));
    (*end) = fmin(*end, fmax(a, b));
    return (*start) <= (*end);
}

unsafe fn touches_box(r: Bounds, q: *mut V, n: i32, closed: bool) -> bool {
    {
        let mut i: i32 = if (closed as i32) != 0 { 0 } else { 1 };
        while i < n {
            {
                let a: V = *q.offset((if i != 0 { (i - 1) } else { (n - 1) }) as isize);
                let delta: V = sub(*q.offset(i as isize), a);
                let mut start: f64 = 0.0f64;
                let mut end: f64 = 1.0f64;
                if (overlaps_axis(a.x, delta.x, r.lo.x, r.hi.x, &raw mut start, &raw mut end)
                    as i32)
                    != 0
                    && (overlaps_axis(a.y, delta.y, r.lo.y, r.hi.y, &raw mut start, &raw mut end)
                        as i32)
                        != 0
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    return (closed as i32) != 0 && n >= 3 && (inside(r.lo, q, n) as i32) != 0;
}

unsafe fn marquee_geometry(d: *mut Draw, q: *mut V, n: i32, closed: bool) {
    let e: *mut MarqueeEntry = marquee_entry(d, (*d).owner);
    if e.is_null() {
        return;
    }
    if (*d).crossing {
        if !(*e).touch {
            (*e).touch = touches_box((*d).region, q, n, closed);
        }
    } else {
        {
            let mut i: i32 = 0;
            while i < n {
                include(&raw mut (*e).box_, *q.offset(i as isize));
                i += 1;
            }
        }
    }
}

// Store linework at copy time, including after a cut or a floor change.
// Limit it to 1 MiB and use the full bounds for larger selections.

unsafe fn trace_path(outline: *mut PasteOutline, q: *mut V, n: i32, closed: bool) {
    if (*outline).limited {
        return;
    }
    let limit: i32 = 65536;
    let lines: i32 = (n - 1) + (closed as i32);
    if lines > (limit - (*outline).n) / 2 {
        (*outline).limited = true;
        return;
    }
    if (*outline).n + lines * 2 > (*outline).capacity {
        let mut cap: i32 = if (*outline).capacity != 0 {
            (*outline).capacity
        } else {
            64
        };
        while cap < (*outline).n + lines * 2 {
            cap *= 2;
        }
        (*outline).points = (resize(
            (*outline).points as *mut c_void,
            ((cap as usize) * size_of::<V>()),
        ) as *mut V);
        (*outline).capacity = cap;
    }
    {
        let mut i: i32 = 0;
        while i < lines {
            {
                (*(*outline).points.offset({
                    let place = &raw mut (*outline).n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *q.offset(i as isize);
                (*(*outline).points.offset({
                    let place = &raw mut (*outline).n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *q.offset(((i + 1) % n) as isize);
            }
            i += 1;
        }
    }
}

unsafe fn path(
    d: *mut Draw,
    q: *mut V,
    n: i32,
    closed: bool,
    mut ink: u32,
    mut fill: u32,
    mut width: i32,
) {
    if n < 2 {
        return;
    }
    if !(*d).sample.is_null() {
        sample_stroke(d, ink, fill, width);
    }
    if (*d).measuring {
        if !(*d).capture.is_null() && (!(*d).skip_owner || ((*d).trace_attached as i32) != 0) {
            trace_path((*d).capture, q, n, closed);
        }
        if (*d).skip_owner {
            return;
        }
        {
            let mut i: i32 = 0;
            while i < n {
                include(&raw mut (*d).extent, *q.offset(i as isize));
                i += 1;
            }
        }
        return;
    }
    if !(*d).writer.is_null() {
        dxf_path(
            (*d).writer,
            q,
            n,
            closed,
            ink,
            fill,
            width as f64,
            (*d).dash,
        );
        return;
    }
    if (*d).dc.is_null() {
        if (*d).owner.is_null() && !(*d).measuring {
            return;
        }
        if (*d).selecting {
            marquee_geometry(d, q, n, closed);
            return;
        }
        if (closed as i32) != 0 && fill != 4294967295u32 && (inside((*d).test, q, n) as i32) != 0 {
            hit_score(d, 0.0f64);
        }
        {
            let mut i: i32 = if (closed as i32) != 0 { 0 } else { 1 };
            while i < n {
                {
                    let c: V = closest(
                        (*d).test,
                        *q.offset(i as isize),
                        *q.offset((((i + n) - 1) % n) as isize),
                    );
                    let distance: f64 = dist(c, (*d).test) * tool_zoom();
                    if (distance
                        <= fmax(
                            clamp(
                                number(app.prefs, c"snapRadius".as_ptr().cast_mut(), 12.0f64),
                                1.0f64,
                                80.0f64,
                            ),
                            (width as f64) * 0.5f64,
                        ))
                    {
                        hit_score(d, distance);
                    }
                }
                i += 1;
            }
        }
        return;
    }
    let mut small: [tagPOINT; 96] = [zeroed::<tagPOINT>(); 96];
    let p: *mut tagPOINT =
        ((if (n <= ((size_of::<[tagPOINT; 96]>() / size_of::<tagPOINT>()) as i32)) {
            ((&raw mut small as *mut tagPOINT) as *mut c_void)
        } else {
            resize(null_mut::<c_void>(), ((n as usize) * size_of::<tagPOINT>()))
        }) as *mut tagPOINT);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                if (*d).icon_scale > 0.0f64 {
                    let z: V = add(
                        (*d).icon_origin,
                        mul(*q.offset(i as isize), (*d).icon_scale),
                    );
                    (*p.offset(i as isize)) = tagPOINT {
                        x: px(z.x),
                        y: px(z.y),
                    };
                } else {
                    (*p.offset(i as isize)) = pixel(*q.offset(i as isize));
                }
            }
            i += 1;
        }
    }
    let dc: *mut c_void = (*d).dc;
    ink = display_color(d, ink);
    fill = display_color(d, fill);
    if ((*d).selected as i32) != 0 && fill != 4294967295u32 {
        fill = blend_color(fill, palette.fill, palette.fill_alpha);
    }
    let mut pen: *mut c_void = null_mut::<c_void>();
    if !app.printing && (*d).icon_scale == 0.0 {
        width = ui_px(width);
    }
    if (app.thin_lines as i32) != 0 && !app.printing {
        width = 1;
    }
    if (*d).dash != 0 && !(*d).selected {
        static mut lengths: [[u32; 4]; 5] = unsafe {
            [
                [0; 4],
                {
                    let mut values = [0; 4];
                    values[0] = 9u32;
                    values[1] = 5u32;
                    values
                },
                {
                    let mut values = [0; 4];
                    values[0] = 2u32;
                    values[1] = 3u32;
                    values
                },
                [16u32, 4u32, 3u32, 4u32],
                {
                    let mut values = [0; 4];
                    values[0] = 5u32;
                    values[1] = 4u32;
                    values
                },
            ]
        };
        let mut lb: tagLOGBRUSH = tagLOGBRUSH {
            lbStyle: 0u32,
            lbColor: ink,
            lbHatch: 0u64,
        };
        let mut pattern: [u32; 4] = [0; 4];
        let count0: i32 = if (*d).dash == 3 { 4 } else { 2 };
        {
            let mut i: i32 = 0;
            while i < count0 {
                (*(&raw mut pattern as *mut u32).offset(i as isize)) = if (app.printing as i32) != 0
                {
                    (*((&raw mut lengths as *mut [u32; 4]).offset((*d).dash as isize) as *mut u32)
                        .offset(i as isize))
                } else {
                    (ui_px(
                        *((&raw mut lengths as *mut [u32; 4]).offset((*d).dash as isize)
                            as *mut u32)
                            .offset(i as isize) as i32,
                    ) as u32)
                };
                i += 1;
            }
        }
        pen = ExtCreatePen(
            (((65536 | 7) | 512) | 0) as u32,
            width as u32,
            &raw mut lb,
            count0 as u32,
            &raw mut pattern as *mut u32,
        );
    }
    if pen.is_null() {
        pen = CreatePen(
            if ink == 4294967295u32 && !(*d).selected {
                5
            } else {
                0
            },
            if ((*d).selected as i32) != 0 {
                ui_px(2)
            } else {
                width
            },
            if ((*d).selected as i32) != 0 {
                palette.line
            } else {
                ink
            },
        );
    }
    let brush: *mut c_void = if fill == 4294967295u32 {
        null_mut::<c_void>()
    } else {
        CreateSolidBrush(fill)
    };
    let prev: *mut c_void = SelectObject(dc, pen);
    let prevBrush: *mut c_void = SelectObject(
        dc,
        if !brush.is_null() {
            brush
        } else {
            GetStockObject(5)
        },
    );
    if closed {
        Polygon(dc, p, n);
    } else {
        Polyline(dc, p, n);
    }
    SelectObject(dc, prevBrush);
    SelectObject(dc, prev);
    DeleteObject(pen);
    if !brush.is_null() {
        DeleteObject(brush);
    }
    if p != (&raw mut small as *mut tagPOINT) {
        free(p as *mut c_void);
    }
}

unsafe fn segment(d: *mut Draw, a: V, b: V, ink: u32, width: i32) {
    let mut q: [V; 2] = [a, b];
    path(d, &raw mut q as *mut V, 2, false, ink, 4294967295u32, width);
}

unsafe fn aligned_caption(
    d: *mut Draw,
    mut at0: V,
    s: *mut i8,
    mut size: i32,
    ink: u32,
    angle: f64,
    bold: bool,
    italic: bool,
    fill: bool,
    align: u32,
) {
    if (*s) == 0 || ((*d).fitting as i32) != 0 {
        return;
    }
    if !(*d).sample.is_null() {
        sample_ink((*d).sample, c"color".as_ptr().cast_mut(), ink);
        sample_mode(
            (*d).sample,
            c"textSize".as_ptr().cast_mut(),
            c"textSizes".as_ptr().cast_mut(),
            clamp(size as f64, 1.0f64, 512.0f64) as i32,
        );
    }
    if ((*d).selecting as i32) != 0 && !(*d).measuring && ((*d).centers as i32) != 0 {
        marquee_geometry(d, &raw mut at0, 1, false);
        return;
    }
    if ((*d).measuring as i32) != 0 || ((*d).selecting as i32) != 0 {
        if !(*d).dc.is_null() || !(*d).measuring {
            let w: f64 = fmax(
                size as f64,
                ((strlen(s) * (size as usize)) as f64) * 0.59f64,
            ) / tool_zoom();
            let h: f64 = ((size as f64) * 1.25f64) / tool_zoom();
            let c: V = add(
                at0,
                rotate(
                    v(
                        if align == 0u32 {
                            (w * 0.5f64)
                        } else {
                            (if align == 2u32 {
                                ((-w) * 0.5f64)
                            } else {
                                0.0f64
                            })
                        },
                        0.0f64,
                    ),
                    angle,
                ),
            );
            let mut box_: [V; 4] = [zeroed::<V>(); 4];
            footprint(c, angle, w, h, &raw mut box_ as *mut V);
            if !(*d).measuring {
                marquee_geometry(d, &raw mut box_ as *mut V, 4, true);
            } else {
                {
                    let mut i: i32 = 0;
                    while i < 4 {
                        include(
                            &raw mut (*d).extent,
                            *(&raw mut box_ as *mut V).offset(i as isize),
                        );
                        i += 1;
                    }
                }
            }
        }
        return;
    }
    if !(*d).writer.is_null() {
        dxf_caption(
            (*d).writer,
            at0,
            s,
            ((size as f64) * 0.72f64) / tool_zoom(),
            angle,
            ink,
            align,
            1,
        );
        if ((*d).collect as i32) != 0 && !(*d).openings {
            note_obstacle(
                d,
                FrameLabelBox {
                    center: at0,
                    axis: rotate(v(1.0f64, 0.0f64), angle),
                    half_width: (((strlen(s) * (size as usize)) as f64) * 0.3f64) / tool_zoom(),
                    half_height: ((size as f64) * 0.55f64) / tool_zoom(),
                    wall: false,
                },
            );
        }
        return;
    }
    if (*d).dc.is_null() {
        let mut diff: V = rotate(mul(sub(at0, (*d).test), tool_zoom()), -angle);
        let half: f64 = fmax(10.0f64, ((strlen(s) * (size as usize)) as f64) * 0.3f64);
        if align != 6u32 {
            diff.x += if align == 0u32 { (-half) } else { half };
        }
        if (!(*d).owner.is_null() && fabs(diff.y) < (size as f64) * 0.75f64 && fabs(diff.x) < half)
        {
            hit_score(
                d,
                if !get((*d).owner, c"name".as_ptr().cast_mut()).is_null()
                    && !get((*d).owner, c"at".as_ptr().cast_mut()).is_null()
                {
                    100000.0f64
                } else {
                    0.0f64
                },
            );
        }
        return;
    }
    let mut buf: [u16; 1024] = [0; 1024];
    wide(
        &raw mut buf as *mut u16,
        ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
        s,
    );
    if !app.printing {
        size = ui_px(size);
    }
    let a: tagPOINT = pixel(add(
        at0,
        rotate(v(0.0f64, (-size as f64) / (2.0f64 * app.zoom)), angle),
    ));
    let rotation: i32 =
        round(((-fmod(angle, 2.0f64 * 3.141592653589793f64)) * 1800.0f64) / 3.141592653589793f64)
            as i32;
    let font: *mut c_void = CreateFontW(
        -size,
        0,
        rotation,
        rotation,
        if (bold as i32) != 0 { 700 } else { 400 },
        italic as u32,
        0u32,
        0u32,
        1u32,
        0u32,
        0u32,
        (if (app.printing as i32) != 0 { 4 } else { 5 }) as u32,
        0u32,
        wide_ptr!("Segoe UI"),
    );
    let old: *mut c_void = SelectObject((*d).dc, font);
    if ((*d).collect as i32) != 0 && !(*d).openings {
        let mut measure: tagSIZE = zeroed::<tagSIZE>();
        if GetTextExtentPoint32W(
            (*d).dc,
            &raw mut buf as *mut u16,
            wcslen(&raw mut buf as *mut u16) as i32,
            &raw mut measure,
        ) != 0
        {
            note_obstacle(
                d,
                FrameLabelBox {
                    center: at0,
                    axis: rotate(v(1.0f64, 0.0f64), angle),
                    half_width: ((measure.cx as f64) * 0.5f64) / app.zoom + 1.5f64,
                    half_height: ((measure.cy as f64) * 0.5f64) / app.zoom + 1.5f64,
                    wall: false,
                },
            );
        }
    }
    SetTextColor(
        (*d).dc,
        if ((*d).selected as i32) != 0 {
            palette.line
        } else {
            display_color(d, ink)
        },
    );
    let old_align: u32 = SetTextAlign((*d).dc, align | 0u32);
    let mut previous: i32 = 0;
    let mut bg: u32 = 0u32;
    if fill {
        previous = SetBkMode((*d).dc, 2);
        bg = SetBkColor((*d).dc, palette.background);
    }
    TextOutW(
        (*d).dc,
        a.x,
        a.y,
        &raw mut buf as *mut u16,
        wcslen(&raw mut buf as *mut u16) as i32,
    );
    SetTextAlign((*d).dc, old_align);
    if fill {
        SetBkColor((*d).dc, bg);
        SetBkMode((*d).dc, previous);
    }
    SelectObject((*d).dc, old);
    DeleteObject(font);
}

unsafe fn styled_caption(
    d: *mut Draw,
    at0: V,
    s: *mut i8,
    size: i32,
    ink: u32,
    angle: f64,
    bold: bool,
    italic: bool,
    fill: bool,
) {
    aligned_caption(d, at0, s, size, ink, angle, bold, italic, fill, 6u32);
}

unsafe fn rotated_caption(d: *mut Draw, at0: V, s: *mut i8, size: i32, ink: u32, angle: f64) {
    styled_caption(d, at0, s, size, ink, angle, false, false, false);
}

unsafe fn caption(d: *mut Draw, at0: V, s: *mut i8, size: i32, ink: u32) {
    rotated_caption(d, at0, s, size, ink, 0.0f64);
}

unsafe fn owner_layer(d: *mut Draw, o: *mut Json, layer: *mut i8) {
    (*d).owner = (if (*d).dc.is_null()
        && !(*d).measuring
        && ((item_locked(o) as i32) != 0
            || (!layer.is_null() && (layer_locked(object_layer(plan(), o, layer)) as i32) != 0))
    {
        null_mut::<Json>()
    } else {
        o
    });
    if !(*d).samples.is_null() {
        let key: *mut i8 = if !o.is_null() || !layer.is_null() {
            object_layer(
                plan(),
                o,
                if !layer.is_null() {
                    layer
                } else {
                    default_layer(o)
                },
            )
        } else {
            null_mut::<i8>()
        };
        (*d).sample = (if !key.is_null() && (*key as i32) != 0 {
            ensure((*d).samples, key, OBJECT)
        } else {
            null_mut::<Json>()
        });
    }
    if !(*d).writer.is_null() {
        let src: *mut i8 = text(o, c"dxfLayer".as_ptr().cast_mut());
        if (*src) != 0 {
            dxf_layer((*d).writer, src, true);
        } else if !o.is_null() || !layer.is_null() {
            dxf_layer(
                (*d).writer,
                object_layer(
                    plan(),
                    o,
                    if !layer.is_null() {
                        layer
                    } else {
                        default_layer(o)
                    },
                ),
                false,
            );
        } else {
            dxf_layer((*d).writer, c"0".as_ptr().cast_mut(), false);
        }
    }
    if (*d).selection_only {
        (*d).skip_owner = !selected(o);
        (*d).trace_attached = ((*d).skip_owner as i32) != 0
            && !(*d).capture.is_null()
            && !o.is_null()
            && ((!get(o, c"wallId".as_ptr().cast_mut()).is_null()
                && !find_id(
                    get(app.clipboard, c"walls".as_ptr().cast_mut()),
                    text(o, c"wallId".as_ptr().cast_mut()),
                )
                .is_null())
                || (!get(o, c"a".as_ptr().cast_mut()).is_null()
                    && !get(o, c"thickness".as_ptr().cast_mut()).is_null()
                    && !find_id(get(app.clipboard, c"walls".as_ptr().cast_mut()), id(o))
                        .is_null())
                || (!get(o, c"elecWall".as_ptr().cast_mut()).is_null()
                    && !find_id(get(app.clipboard, c"objects".as_ptr().cast_mut()), id(o))
                        .is_null())
                || (!get(o, c"planeId".as_ptr().cast_mut()).is_null()
                    && (!find_id(get(app.clipboard, c"skylights".as_ptr().cast_mut()), id(o))
                        .is_null()
                        || !find_id(get(app.clipboard, c"dormers".as_ptr().cast_mut()), id(o))
                            .is_null()))
                || (!get(o, c"from".as_ptr().cast_mut()).is_null()
                    && !get(o, c"to".as_ptr().cast_mut()).is_null()
                    && !find_id(get(app.clipboard, c"wires".as_ptr().cast_mut()), id(o))
                        .is_null()
                    && !flag(
                        get(app.clipboard, c"externalDevices".as_ptr().cast_mut()),
                        text(o, c"from".as_ptr().cast_mut()),
                    )
                    && !flag(
                        get(app.clipboard, c"externalDevices".as_ptr().cast_mut()),
                        text(o, c"to".as_ptr().cast_mut()),
                    ))
                || ((*id(get(o, c"host".as_ptr().cast_mut())) as i32) != 0
                    && (selected(find_id(
                        get(plan(), c"objects".as_ptr().cast_mut()),
                        id(get(o, c"host".as_ptr().cast_mut())),
                    )) as i32)
                        != 0));
    }
    (*d).selected = !(*d).selecting
        && !app.printing
        && ((selected(o) as i32) != 0
            || ((flag(o, c"foundationAuto".as_ptr().cast_mut()) as i32) != 0
                && (is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"foundation".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                && (selected(get(plan(), c"foundation".as_ptr().cast_mut())) as i32) != 0));
}

unsafe fn owner(d: *mut Draw, o: *mut Json) {
    owner_layer(d, o, null_mut::<i8>());
}

unsafe fn points(a: *mut Json) -> *mut V {
    let q: *mut V =
        (resize(null_mut::<c_void>(), ((count(a) as usize) * size_of::<V>())) as *mut V);
    {
        let mut i: i32 = 0;
        while i < count(a) {
            (*q.offset(i as isize)) = xy(at(a, i));
            i += 1;
        }
    }
    return q;
}

/* Translucent catalog colors are composited against the paper before GDI drawing. */

unsafe fn symbol_color(s: *mut i8, fallback: u32) -> u32 {
    let mut r: i32 = 0;
    let mut g: i32 = 0;
    let mut b: i32 = 0;
    let mut opacity: f64 = 0.0;
    if sscanf(
        s,
        c"rgba(%d,%d,%d,%lf)".as_ptr().cast_mut(),
        &raw mut r,
        &raw mut g,
        &raw mut b,
        &raw mut opacity,
    ) == 4
    {
        opacity = clamp(opacity, 0.0f64, 1.0f64);
        return (((((round(255.0f64 - ((255 - r) as f64) * opacity) as u8) as i32)
            | ((((round(255.0f64 - ((255 - g) as f64) * opacity) as u8) as u16) as i32) << 8))
            as u32)
            | (((round(255.0f64 - ((255 - b) as f64) * opacity) as u8) as u32) << 16));
    }
    return rgb(color(s, fallback));
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Canopy {
    pub center: V,
    pub x: V,
    pub y: V,
    pub radius: f64,
    pub rot: f64,
    pub seed: u32,
}
unsafe fn canopy_point(c: *mut Canopy, a: f64, r: f64) -> V {
    return add(
        (*c).center,
        add(mul((*c).x, cos(a) * r), mul((*c).y, sin(a) * r)),
    );
}

unsafe fn plant_fill(props: *mut Json, mut base: u32, mut opacity: f64) -> u32 {
    let fill: *mut i8 = text(props, c"fill".as_ptr().cast_mut());
    if strcmp(fill, c"none".as_ptr().cast_mut()) == 0 {
        return 4294967295u32;
    }
    if (*fill as i32) == 35 {
        base = rgb(color(fill, 8037212u32));
        opacity = 0.32f64;
    }
    return blend_color(
        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16)),
        base,
        opacity,
    );
}

unsafe fn flower_ink(sp: *mut Json) -> u32 {
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct PlanRecord475 {
        pub key: *mut i8,
        pub color: u32,
    }
    static mut colors: [PlanRecord475; 8] = unsafe {
        [
            PlanRecord475 {
                key: c"flower-white".as_ptr().cast_mut(),
                color: 15921127u32,
            },
            PlanRecord475 {
                key: c"flower-pink".as_ptr().cast_mut(),
                color: 14978993u32,
            },
            PlanRecord475 {
                key: c"flower-red".as_ptr().cast_mut(),
                color: 13117498u32,
            },
            PlanRecord475 {
                key: c"flower-purple".as_ptr().cast_mut(),
                color: 9200826u32,
            },
            PlanRecord475 {
                key: c"flower-blue".as_ptr().cast_mut(),
                color: 7114712u32,
            },
            PlanRecord475 {
                key: c"flower-yellow".as_ptr().cast_mut(),
                color: 15711788u32,
            },
            PlanRecord475 {
                key: c"flower-orange".as_ptr().cast_mut(),
                color: 15501868u32,
            },
            PlanRecord475 {
                key: c"grass-plume".as_ptr().cast_mut(),
                color: 13480831u32,
            },
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[PlanRecord475; 8]>() / size_of::<PlanRecord475>()) as i32)) {
            if is(
                sp,
                c"flower".as_ptr().cast_mut(),
                (*(&raw mut colors as *mut PlanRecord475).offset(i as isize)).key,
            ) {
                return rgb((*(&raw mut colors as *mut PlanRecord475).offset(i as isize)).color);
            }
            i += 1;
        }
    }
    return 4294967295u32;
}

unsafe fn flower_dots(d: *mut Draw, c: *mut Canopy, ink: u32, n: i32, reach: f64, size: f64) {
    if ink == 4294967295u32 {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: f64 = mulberry_next(&raw mut (*c).seed) * 2.0f64 * 3.141592653589793f64;
                let r: f64 = sqrt(mulberry_next(&raw mut (*c).seed)) * reach;
                disk_plan(
                    d,
                    canopy_point(c, a, r),
                    size * (*c).radius,
                    ((((191u8 as i32) | (((191u8 as u16) as i32) << 8)) as u32)
                        | ((191u8 as u32) << 16)),
                    ink,
                    1,
                );
            }
            i += 1;
        }
    }
}

unsafe fn plant_symbol(d: *mut Draw, o: *mut Json, sp: *mut Json) {
    let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
    let kind: *mut i8 = text(props, c"symbol".as_ptr().cast_mut());
    let mut type_: *mut i8 = text(sp, c"type".as_ptr().cast_mut());
    let mut form: *mut i8 = text(sp, c"form".as_ptr().cast_mut());
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct PlanRecord498 {
        pub key: *mut i8,
        pub type_: *mut i8,
        pub form: *mut i8,
    }
    static mut shapes: [PlanRecord498; 7] = unsafe {
        [
            PlanRecord498 {
                key: c"deciduous".as_ptr().cast_mut(),
                type_: c"deciduous-tree".as_ptr().cast_mut(),
                form: c"round".as_ptr().cast_mut(),
            },
            PlanRecord498 {
                key: c"conifer".as_ptr().cast_mut(),
                type_: c"evergreen-tree".as_ptr().cast_mut(),
                form: c"conical".as_ptr().cast_mut(),
            },
            PlanRecord498 {
                key: c"palm".as_ptr().cast_mut(),
                type_: c"palm".as_ptr().cast_mut(),
                form: c"palm-fan".as_ptr().cast_mut(),
            },
            PlanRecord498 {
                key: c"shrub".as_ptr().cast_mut(),
                type_: c"shrub".as_ptr().cast_mut(),
                form: c"mound".as_ptr().cast_mut(),
            },
            PlanRecord498 {
                key: c"perennial".as_ptr().cast_mut(),
                type_: c"perennial".as_ptr().cast_mut(),
                form: c"hosta".as_ptr().cast_mut(),
            },
            PlanRecord498 {
                key: c"grass".as_ptr().cast_mut(),
                type_: c"grass".as_ptr().cast_mut(),
                form: c"grass".as_ptr().cast_mut(),
            },
            PlanRecord498 {
                key: c"groundcover".as_ptr().cast_mut(),
                type_: c"groundcover".as_ptr().cast_mut(),
                form: c"mat".as_ptr().cast_mut(),
            },
        ]
    };
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[PlanRecord498; 7]>() / size_of::<PlanRecord498>()) as i32))
        {
            if strcmp(
                kind,
                (*(&raw mut shapes as *mut PlanRecord498).offset(i as isize)).key,
            ) == 0
            {
                type_ = (*(&raw mut shapes as *mut PlanRecord498).offset(i as isize)).type_;
                form = (*(&raw mut shapes as *mut PlanRecord498).offset(i as isize)).form;
                break 'cycle1;
            }
            i += 1;
        }
    }
    let rx: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
    let ry: f64 = num(o, c"depth".as_ptr().cast_mut()) * 0.5f64;
    let r: f64 = fmin(rx, ry);
    if rx <= 0.0f64 || ry <= 0.0f64 {
        return;
    }
    let center: V = xy(o);
    let axis: V = rotate(v(1.0f64, 0.0f64), num(o, c"rotation".as_ptr().cast_mut()));
    let key: *mut i8 = if (*id(o)) == 0
        || (is(o, c"id".as_ptr().cast_mut(), c"thumb".as_ptr().cast_mut()) as i32) != 0
        || (is(o, c"id".as_ptr().cast_mut(), c"preview".as_ptr().cast_mut()) as i32) != 0
    {
        id(sp)
    } else {
        id(o)
    };
    let mut c: Canopy = Canopy {
        center: center,
        x: mul(
            axis,
            if (flag(o, c"mirrored".as_ptr().cast_mut()) as i32) != 0 {
                (-rx)
            } else {
                rx
            },
        ),
        y: mul(perp(axis), ry),
        radius: r,
        rot: 0.0f64,
        seed: plant_seed(key) ^ 1540483477u32,
    };
    if c.seed == 0 {
        c.seed = 2654435769u32;
    }
    let mut p: [V; 128] = [zeroed::<V>(); 128];
    let tree: u32 = rgb(4944692u32);
    let conifer: u32 = rgb(3103290u32);
    let shrub: u32 = rgb(5405242u32);
    let trunk: u32 = rgb(5981750u32);
    let detail: u32 = blend_color(
        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16)),
        ((((60u8 as i32) | (((90u8 as u16) as i32) << 8)) as u32) | ((45u8 as u32) << 16)),
        0.55f64,
    );
    let green: u32 = rgb(8037212u32);
    let fill: u32 = plant_fill(props, green, 0.2f64);
    if strcmp(kind, c"circle".as_ptr().cast_mut()) == 0 {
        disk_plan(d, center, r, tree, fill, 1);
        segment(
            d,
            sub(center, mul(c.x, 0.15f64)),
            add(center, mul(c.x, 0.15f64)),
            tree,
            1,
        );
        segment(
            d,
            sub(center, mul(c.y, 0.15f64)),
            add(center, mul(c.y, 0.15f64)),
            tree,
            1,
        );
        return;
    }
    if (*d).dc.is_null() {
        {
            let mut i: i32 = 0;
            while i < 48 {
                (*(&raw mut p as *mut V).offset(i as isize)) = canopy_point(
                    &raw mut c,
                    (2.0f64 * 3.141592653589793f64 * (i as f64)) / 48.0f64,
                    1.0f64,
                );
                i += 1;
            }
        }
        path(d, &raw mut p as *mut V, 48, true, tree, green, 1);
        return;
    }
    c.rot = mulberry_next(&raw mut c.seed) * 3.141592653589793f64 * 2.0f64;
    let needle: u32 = plant_fill(
        props,
        ((((74u8 as i32) | (((112u8 as u16) as i32) << 8)) as u32) | ((78u8 as u32) << 16)),
        0.24f64,
    );
    let bush: u32 = plant_fill(props, green, 0.3f64);
    let mut flower: u32 = flower_ink(sp);
    let evergreen: bool = strcmp(type_, c"evergreen-tree".as_ptr().cast_mut()) == 0;
    if strcmp(type_, c"deciduous-tree".as_ptr().cast_mut()) == 0
        || ((evergreen as i32) != 0 && strcmp(form, c"oval".as_ptr().cast_mut()) == 0)
    {
        let n: i32 = if (evergreen as i32) != 0 {
            12
        } else {
            (clamp(round(9.0f64 + fmax(rx, ry) / 60.0f64), 9.0f64, 16.0f64) as i32)
        };
        {
            let mut i: i32 = 0;
            while i < 8 * n {
                {
                    let a: f64 = ((i as f64) / ((8 * n) as f64)) * 2.0f64 * 3.141592653589793f64;
                    let k: f64 = (if (evergreen as i32) != 0 {
                        0.84f64
                    } else {
                        0.86f64
                    }) + (if (evergreen as i32) != 0 {
                        0.16f64
                    } else {
                        0.14f64
                    }) * fabs(sin((n as f64) * a * 0.5f64));
                    (*(&raw mut p as *mut V).offset(i as isize)) =
                        canopy_point(&raw mut c, c.rot + a, k);
                }
                i += 1;
            }
        }
        path(
            d,
            &raw mut p as *mut V,
            8 * n,
            true,
            if (evergreen as i32) != 0 {
                conifer
            } else {
                tree
            },
            if (evergreen as i32) != 0 {
                needle
            } else {
                fill
            },
            1,
        );
        if !evergreen {
            let arms: i32 = 5 + ((mulberry_next(&raw mut c.seed) * 3.0f64) as i32);
            {
                let mut i: i32 = 0;
                while i < arms {
                    {
                        let a: f64 = c.rot
                            + ((i as f64) / (arms as f64)) * 2.0f64 * 3.141592653589793f64
                            + (mulberry_next(&raw mut c.seed) - 0.5f64) * 0.5f64;
                        let mid: f64 = a + (mulberry_next(&raw mut c.seed) - 0.5f64) * 0.35f64;
                        (*(&raw mut p as *mut V).offset(0isize)) = center;
                        (*(&raw mut p as *mut V).offset(1isize)) =
                            canopy_point(&raw mut c, mid, 0.3f64);
                        (*(&raw mut p as *mut V).offset(2isize)) = canopy_point(
                            &raw mut c,
                            a + (mulberry_next(&raw mut c.seed) - 0.5f64) * 0.3f64,
                            0.58f64,
                        );
                        path(d, &raw mut p as *mut V, 3, false, detail, 4294967295u32, 1);
                    }
                    i += 1;
                }
            }
        }
        disk_plan(d, center, fmax(1.5f64, r * 0.05f64), trunk, trunk, 1);
        if evergreen {
            flower_dots(d, &raw mut c, flower, 8, 0.75f64, 0.06f64);
        } else {
            flower_dots(
                d,
                &raw mut c,
                flower,
                clamp(round(10.0f64 + r / 12.0f64), 10.0f64, 256.0f64) as i32,
                0.8f64,
                0.045f64,
            );
        }
    } else if (evergreen as i32) != 0 && strcmp(form, c"columnar".as_ptr().cast_mut()) == 0 {
        {
            let mut i: i32 = 0;
            while i < 48 {
                {
                    let a: f64 = ((i as f64) / 48.0f64) * 2.0f64 * 3.141592653589793f64;
                    (*(&raw mut p as *mut V).offset(i as isize)) = canopy_point(
                        &raw mut c,
                        c.rot + a,
                        0.9f64 + 0.1f64 * fabs(sin(4.0f64 * a)),
                    );
                }
                i += 1;
            }
        }
        path(d, &raw mut p as *mut V, 48, true, conifer, needle, 1);
        {
            let mut i: i32 = 0;
            while i < 6 {
                {
                    let a: f64 = c.rot + ((i as f64) / 6.0f64) * 2.0f64 * 3.141592653589793f64;
                    segment(
                        d,
                        canopy_point(&raw mut c, a, 0.15f64),
                        canopy_point(&raw mut c, a + 0.3f64, 0.75f64),
                        detail,
                        1,
                    );
                }
                i += 1;
            }
        }
    } else if (evergreen as i32) != 0
        || (strcmp(type_, c"shrub".as_ptr().cast_mut()) == 0
            && strcmp(form, c"conical".as_ptr().cast_mut()) == 0)
    {
        let n: i32 = if (evergreen as i32) != 0 {
            (if strcmp(form, c"pine".as_ptr().cast_mut()) == 0 {
                14
            } else {
                18
            })
        } else {
            12
        };
        {
            let mut i: i32 = 0;
            while i < 2 * n {
                {
                    let a: f64 =
                        c.rot + ((i as f64) / ((2 * n) as f64)) * 2.0f64 * 3.141592653589793f64;
                    let k: f64 = if (i % 2) == 0 {
                        1.0f64
                    } else {
                        (if (evergreen as i32) != 0 {
                            (0.68f64 + mulberry_next(&raw mut c.seed) * 0.06f64)
                        } else {
                            0.72f64
                        })
                    };
                    (*(&raw mut p as *mut V).offset(i as isize)) = canopy_point(&raw mut c, a, k);
                }
                i += 1;
            }
        }
        path(d, &raw mut p as *mut V, 2 * n, true, conifer, needle, 1);
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let a: f64 = c.rot + ((i as f64) / (n as f64)) * 2.0f64 * 3.141592653589793f64;
                    segment(
                        d,
                        canopy_point(
                            &raw mut c,
                            a,
                            if (evergreen as i32) != 0 {
                                0.08f64
                            } else {
                                0.1f64
                            },
                        ),
                        canopy_point(
                            &raw mut c,
                            a,
                            if (evergreen as i32) != 0 {
                                0.92f64
                            } else {
                                0.9f64
                            },
                        ),
                        detail,
                        1,
                    );
                }
                i += 1;
            }
        }
        if evergreen {
            disk_plan(d, center, fmax(1.5f64, r * 0.05f64), trunk, trunk, 1);
        }
    } else if strcmp(type_, c"shrub".as_ptr().cast_mut()) == 0 {
        let n: i32 = 7 + ((mulberry_next(&raw mut c.seed) * 3.0f64) as i32);
        let mut jitter: [f64; 9] = [0.0; 9];
        {
            let mut i: i32 = 0;
            while i < n {
                (*(&raw mut jitter as *mut f64).offset(i as isize)) =
                    0.9f64 + mulberry_next(&raw mut c.seed) * 0.1f64;
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < n * 9 {
                {
                    let a: f64 = ((i as f64) / ((n * 9) as f64)) * 2.0f64 * 3.141592653589793f64;
                    let k: i32 = fmod(
                        (a / (2.0f64 * 3.141592653589793f64)) * (n as f64) + (n as f64),
                        n as f64,
                    ) as i32;
                    (*(&raw mut p as *mut V).offset(i as isize)) = canopy_point(
                        &raw mut c,
                        c.rot + a,
                        (*(&raw mut jitter as *mut f64).offset(k as isize))
                            * (0.84f64 + 0.16f64 * fabs(sin((n as f64) * a * 0.5f64))),
                    );
                }
                i += 1;
            }
        }
        path(d, &raw mut p as *mut V, n * 9, true, shrub, bush, 1);
        disk_plan(d, center, fmax(0.8f64, r * 0.06f64), detail, detail, 1);
        let hydrangea: bool = is(
            sp,
            c"id".as_ptr().cast_mut(),
            c"hydrangea".as_ptr().cast_mut(),
        );
        flower_dots(
            d,
            &raw mut c,
            flower,
            if (hydrangea as i32) != 0 { 6 } else { 9 },
            0.7f64,
            if (hydrangea as i32) != 0 {
                0.13f64
            } else {
                0.07f64
            },
        );
    } else if strcmp(type_, c"grass".as_ptr().cast_mut()) == 0
        || strcmp(form, c"strappy".as_ptr().cast_mut()) == 0
        || strcmp(form, c"spiky".as_ptr().cast_mut()) == 0
    {
        disk_plan(d, center, r, shrub, plant_fill(props, green, 0.16f64), 1);
        {
            let mut i: i32 = 0;
            while i < 16 {
                {
                    let a: f64 = c.rot + ((i as f64) / 16.0f64) * 2.0f64 * 3.141592653589793f64;
                    (*(&raw mut p as *mut V).offset(0isize)) = canopy_point(&raw mut c, a, 0.06f64);
                    (*(&raw mut p as *mut V).offset(1isize)) =
                        canopy_point(&raw mut c, a + 0.15f64, 0.55f64);
                    (*(&raw mut p as *mut V).offset(2isize)) =
                        canopy_point(&raw mut c, a + 0.05f64, 0.95f64);
                    path(d, &raw mut p as *mut V, 3, false, shrub, 4294967295u32, 1);
                }
                i += 1;
            }
        }
        flower_dots(d, &raw mut c, flower, 6, 0.65f64, 0.08f64);
    } else if strcmp(type_, c"palm".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"perennial".as_ptr().cast_mut()) == 0
    {
        let palm: bool = strcmp(type_, c"palm".as_ptr().cast_mut()) == 0;
        let fan: bool = strcmp(form, c"palm-fan".as_ptr().cast_mut()) == 0;
        let fern: bool = strcmp(form, c"fern".as_ptr().cast_mut()) == 0;
        let n: i32 = if (palm as i32) != 0 {
            (if (fan as i32) != 0 { 11 } else { 9 })
        } else {
            (if (fern as i32) != 0 { 9 } else { 7 })
        };
        let steps: i32 = if (palm as i32) != 0 { 7 } else { 8 };
        let w: f64 = if (palm as i32) != 0 {
            (if (fan as i32) != 0 { 0.32f64 } else { 0.16f64 })
        } else {
            (if (fern as i32) != 0 { 0.18f64 } else { 0.35f64 })
        };
        if palm {
            let old: i32 = (*d).dash;
            (*d).dash = 4;
            disk_plan(
                d,
                center,
                r,
                blend_color(
                    ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                        | ((255u8 as u32) << 16)),
                    tree,
                    0.35f64,
                ),
                4294967295u32,
                1,
            );
            (*d).dash = old;
        }
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let a: f64 = c.rot + ((i as f64) / (n as f64)) * 2.0f64 * 3.141592653589793f64;
                    (*(&raw mut p as *mut V).offset(0isize)) = canopy_point(
                        &raw mut c,
                        a,
                        if (palm as i32) != 0 { 0.08f64 } else { 0.05f64 },
                    );
                    (*(&raw mut p as *mut V).offset(steps as isize)) = canopy_point(
                        &raw mut c,
                        a,
                        if (palm as i32) != 0 { 1.0f64 } else { 0.98f64 },
                    );
                    {
                        let mut k: i32 = 1;
                        while k < steps {
                            {
                                let t: f64 = (k as f64) / (steps as f64);
                                let delta: f64 = w
                                    * sin(3.141592653589793f64 * t)
                                    * (if (fan as i32) != 0 { t } else { 1.0f64 });
                                (*(&raw mut p as *mut V).offset(k as isize)) = canopy_point(
                                    &raw mut c,
                                    a + delta,
                                    t * (if (palm as i32) != 0 { 1.0f64 } else { 0.98f64 }),
                                );
                                (*(&raw mut p as *mut V).offset((2 * steps - k) as isize)) =
                                    canopy_point(
                                        &raw mut c,
                                        a - delta,
                                        t * (if (palm as i32) != 0 { 1.0f64 } else { 0.98f64 }),
                                    );
                            }
                            k += 1;
                        }
                    }
                    path(
                        d,
                        &raw mut p as *mut V,
                        2 * steps,
                        true,
                        if (palm as i32) != 0 { tree } else { shrub },
                        if (palm as i32) != 0 { fill } else { bush },
                        1,
                    );
                    if palm {
                        segment(
                            d,
                            *(&raw mut p as *mut V).offset(0isize),
                            *(&raw mut p as *mut V).offset(steps as isize),
                            detail,
                            1,
                        );
                    }
                }
                i += 1;
            }
        }
        if palm {
            disk_plan(d, center, fmax(2.0f64, r * 0.08f64), trunk, trunk, 1);
        } else {
            flower_dots(d, &raw mut c, flower, 5, 0.6f64, 0.1f64);
        }
    } else {
        {
            let mut i: i32 = 0;
            while i < 60 {
                {
                    let a: f64 = ((i as f64) / 60.0f64) * 2.0f64 * 3.141592653589793f64;
                    (*(&raw mut p as *mut V).offset(i as isize)) = canopy_point(
                        &raw mut c,
                        c.rot + a,
                        0.82f64
                            + 0.12f64 * fabs(sin(5.0f64 * a))
                            + 0.06f64 * sin(3.0f64 * a + c.rot),
                    );
                }
                i += 1;
            }
        }
        let old: i32 = (*d).dash;
        (*d).dash = 4;
        path(
            d,
            &raw mut p as *mut V,
            60,
            true,
            shrub,
            plant_fill(props, green, 0.24f64),
            1,
        );
        (*d).dash = old;
        if flower == 4294967295u32 {
            flower = blend_color(
                ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                    | ((255u8 as u32) << 16)),
                ((((70u8 as i32) | (((110u8 as u16) as i32) << 8)) as u32) | ((55u8 as u32) << 16)),
                0.6f64,
            );
        }
        flower_dots(d, &raw mut c, flower, 12, 0.75f64, 0.035f64);
    }
}

#[no_mangle]
pub unsafe extern "C" fn plant_icon(dc: *mut c_void, r: tagRECT, o: *mut Json, sp: *mut Json) {
    if sp.is_null() || o.is_null() || dc.is_null() {
        return;
    }
    let center: V = v(
        ((r.left + r.right) as f64) * 0.5f64,
        ((r.top + r.bottom) as f64) * 0.5f64,
    );
    let size: f64 = fmax(
        1.0f64,
        fmax(
            num(o, c"width".as_ptr().cast_mut()),
            num(o, c"depth".as_ptr().cast_mut()),
        ),
    );
    let scale: f64 = fmax(
        1.0f64,
        fmin((r.right - r.left) as f64, (r.bottom - r.top) as f64) - 4.0f64,
    ) / size;
    let mut d: Draw = Draw {
        dc: dc,
        overlay: true,
        icon_scale: scale,
        icon_origin: sub(center, mul(xy(o), scale)),
        ..zeroed()
    };
    let save: i32 = SaveDC(dc);
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    plant_symbol(&raw mut d, o, sp);
    if save != 0 {
        RestoreDC(dc, save);
    }
}

unsafe fn panel_mark(d: *mut Draw, a: V, b: V, width: f64, fill: u32) {
    let mut q: [V; 4] = [zeroed::<V>(); 4];
    let u: V = sub(b, a);
    if length(u) < 0.001f64 {
        return;
    }
    footprint(
        mul(add(a, b), 0.5f64),
        atan2(u.y, u.x),
        length(u),
        width,
        &raw mut q as *mut V,
    );
    path(
        d,
        &raw mut q as *mut V,
        4,
        true,
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
        fill,
        1,
    );
}

unsafe fn swing_mark(d: *mut Draw, hinge: V, closed: V, sweep: f64, hidden: bool) {
    let mut arc: [V; 25] = [zeroed::<V>(); 25];
    let arm: V = sub(closed, hinge);
    if fabs(sweep) < 1e-06f64 {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < 25 {
            (*(&raw mut arc as *mut V).offset(i as isize)) =
                add(hinge, rotate(arm, (sweep * (i as f64)) / 24.0f64));
            i += 1;
        }
    }
    if ((*d).collect as i32) != 0 || ((*d).openings as i32) != 0 {
        {
            let mut i: i32 = 0;
            while (i + 4 < ((size_of::<[V; 25]>() / size_of::<V>()) as i32)) {
                {
                    let x: V = *(&raw mut arc as *mut V).offset(i as isize);
                    let y: V = *(&raw mut arc as *mut V).offset((i + 4) as isize);
                    note_obstacle(
                        d,
                        FrameLabelBox {
                            center: mul(add(x, y), 0.5f64),
                            axis: unit(sub(y, x)),
                            half_width: dist(x, y) * 0.5f64 + 1.0f64,
                            half_height: 2.0f64,
                            wall: false,
                        },
                    );
                }
                i += 4;
            }
        }
        note_obstacle(
            d,
            FrameLabelBox {
                center: mul(
                    add(hinge, *(&raw mut arc as *mut V).offset(24isize)),
                    0.5f64,
                ),
                axis: unit(sub(*(&raw mut arc as *mut V).offset(24isize), hinge)),
                half_width: length(arm) * 0.5f64,
                half_height: 1.5f64,
                wall: false,
            },
        );
    }
    let save: i32 = (*d).dash;
    if hidden {
        (*d).dash = 4;
        segment(
            d,
            hinge,
            *(&raw mut arc as *mut V).offset(24isize),
            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
            1,
        );
    }
    path(
        d,
        &raw mut arc as *mut V,
        25,
        false,
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
        4294967295u32,
        1,
    );
    (*d).dash = save;
}

unsafe fn bay_plan(d: *mut Draw, r: *mut Json, points: *mut V, n: i32, center: V, axis: V, out: V) {
    let saved: i32 = (*d).dash;
    let garden: bool = is(
        r,
        c"family".as_ptr().cast_mut(),
        c"garden".as_ptr().cast_mut(),
    );
    let mut edge: [V; 13] = [zeroed::<V>(); 13];
    let mut roof: [V; 13] = [zeroed::<V>(); 13];
    {
        let mut i: i32 = 0;
        while i <= n {
            (*(&raw mut edge as *mut V).offset(i as isize)) = add(
                center,
                add(
                    mul(axis, (*points.offset(i as isize)).x),
                    mul(out, (*points.offset(i as isize)).y),
                ),
            );
            i += 1;
        }
    }
    let sign: f64 = ((if cross(axis, out) < 0.0f64 {
        (-1i32)
    } else {
        1
    }) as f64);
    {
        let mut i: i32 = 0;
        'cycle2: while i < n {
            {
                let a: V = *(&raw mut edge as *mut V).offset(i as isize);
                let b: V = *(&raw mut edge as *mut V).offset((i + 1) as isize);
                let u: V = unit(sub(b, a));
                let normal: V = mul(perp(u), sign);
                let style: *mut i8 = bay_style(r, i, n);
                panel_mark(
                    d,
                    a,
                    b,
                    if (garden as i32) != 0 { 2.0f64 } else { 3.5f64 },
                    ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                        | ((255u8 as u32) << 16)),
                );
                (*(&raw mut roof as *mut V).offset(i as isize)) = add(a, mul(normal, 3.25f64));
                if i != 0 {
                    (*(&raw mut roof as *mut V).offset(i as isize)) = add(
                        *(&raw mut roof as *mut V).offset(i as isize),
                        mul(
                            perp(unit(sub(
                                *(&raw mut edge as *mut V).offset(i as isize),
                                *(&raw mut edge as *mut V).offset((i - 1) as isize),
                            ))),
                            1.35f64 * sign,
                        ),
                    );
                } else {
                    (*(&raw mut roof as *mut V).offset(0isize)) = sub(a, mul(axis, 3.0f64));
                }
                if i + 1 == n {
                    (*(&raw mut roof as *mut V).offset(n as isize)) = add(b, mul(axis, 3.0f64));
                }
                if dist(a, b) < 4.0f64 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let first: V = add(a, mul(u, 2.0f64));
                let end: V = sub(b, mul(u, 2.0f64));
                let hung: bool = strcmp(style, c"double-hung".as_ptr().cast_mut()) == 0
                    || strcmp(style, c"window-single-hung".as_ptr().cast_mut()) == 0;
                {
                    let mut k: i32 = 0;
                    while (k < (if (hung as i32) != 0 { 2 } else { 1 })) {
                        {
                            let shift: V = mul(
                                normal,
                                if (hung as i32) != 0 {
                                    (if k != 0 { 0.7f64 } else { (-0.7f64) })
                                } else {
                                    0.0f64
                                },
                            );
                            segment(
                                d,
                                add(first, shift),
                                add(end, shift),
                                ((((84u8 as i32) | (((141u8 as u16) as i32) << 8)) as u32)
                                    | ((166u8 as u32) << 16)),
                                1,
                            );
                        }
                        k += 1;
                    }
                }
                if strcmp(style, c"window-casement".as_ptr().cast_mut()) == 0
                    && (flag(r, c"showOpen2d".as_ptr().cast_mut()) as i32) != 0
                {
                    let right: bool = i + 1 == n;
                    let from: f64 = if i != 0 { 1.75f64 } else { 0.5f64 };
                    let to: f64 = if (right as i32) != 0 { 0.5f64 } else { 1.75f64 };
                    let start: V = add(a, mul(u, from));
                    let finish: V = sub(b, mul(u, to));
                    let sweep: f64 =
                        ((clamp(num(r, c"openAngle".as_ptr().cast_mut()), 5.0f64, 90.0f64)
                            * 3.141592653589793f64)
                            / 180.0f64)
                            * sign;
                    swing_mark(
                        d,
                        if (right as i32) != 0 { finish } else { start },
                        if (right as i32) != 0 { start } else { finish },
                        if (right as i32) != 0 { (-sweep) } else { sweep },
                        true,
                    );
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 1;
        while i < n {
            {
                let s: f64 = if (garden as i32) != 0 { 0.9f64 } else { 1.6f64 };
                panel_mark(
                    d,
                    sub(*(&raw mut edge as *mut V).offset(i as isize), mul(axis, s)),
                    add(*(&raw mut edge as *mut V).offset(i as isize), mul(axis, s)),
                    2.0f64 * s,
                    ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                        | ((255u8 as u32) << 16)),
                );
            }
            i += 1;
        }
    }
    if !garden {
        (*d).dash = 4;
        path(
            d,
            &raw mut roof as *mut V,
            n + 1,
            false,
            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
            4294967295u32,
            1,
        );
        (*d).dash = saved;
    }
}

unsafe fn opening_plan(d: *mut Draw, o: *mut Json, w: *mut Json, def: *mut Json) {
    let parts: *mut Json = opening_parts(o);
    if !parts.is_null() {
        {
            let mut i: i32 = 0;
            while i < count(parts) {
                {
                    let sub0: *mut Json = at(parts, i);
                    opening_plan(d, sub0, w, definition(app.lib, sub0));
                    if i != 0 {
                        let x: f64 = num(sub0, c"offset".as_ptr().cast_mut())
                            - num(sub0, c"width".as_ptr().cast_mut()) * 0.5f64;
                        panel_mark(
                            d,
                            along(w, x - 2.0f64),
                            along(w, x),
                            num(w, c"thickness".as_ptr().cast_mut()),
                            ((((206u8 as i32) | (((202u8 as u16) as i32) << 8)) as u32)
                                | ((194u8 as u32) << 16)),
                        );
                    }
                }
                i += 1;
            }
        }
        drop(parts);
        return;
    }
    let r: *mut Json = opening_details(o);
    let casing: *mut Json = get(r, c"casing".as_ptr().cast_mut());
    let f: *mut i8 = text(r, c"family".as_ptr().cast_mut());
    let mut exterior: bool = false;
    let win: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"window".as_ptr().cast_mut(),
    );
    let side: i32 = opening_side(
        app.lib,
        plan(),
        &raw mut app.faces,
        w,
        o,
        null_mut::<i32>(),
        &raw mut exterior,
    );
    let width: f64 = num(o, c"width".as_ptr().cast_mut());
    let off: f64 = num(o, c"offset".as_ptr().cast_mut());
    let th: f64 = num(w, c"thickness".as_ptr().cast_mut());
    let half: f64 = th * 0.5f64;
    let center: V = along(w, off);
    let axis: V = unit(vec(w));
    let out: V = mul(perp(axis), side as f64);
    let a: V = along(w, off - width * 0.5f64);
    let b: V = along(w, off + width * 0.5f64);
    let mut points0: [V; 13] = [zeroed::<V>(); 13];
    let stations: i32 = bay_profile(o, r, &raw mut points0 as *mut V);
    let saved: i32 = (*d).dash;
    let white: u32 =
        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16));
    let glass: u32 =
        ((((201u8 as i32) | (((225u8 as u16) as i32) << 8)) as u32) | ((235u8 as u32) << 16));
    let jamb: f64 = clamp(
        if (win as i32) != 0 {
            num(r, c"frameWidth".as_ptr().cast_mut())
        } else {
            (if strcmp(f, c"sliding".as_ptr().cast_mut()) == 0 {
                1.5f64
            } else {
                0.75f64
            })
        },
        0.05f64,
        width * 0.24f64,
    );
    if !(strcmp(f, c"wrapped".as_ptr().cast_mut()) == 0)
        && !(strcmp(f, c"niche".as_ptr().cast_mut()) == 0)
    {
        panel_mark(
            d,
            a,
            add(a, mul(axis, jamb)),
            th,
            ((((210u8 as i32) | (((207u8 as u16) as i32) << 8)) as u32) | ((198u8 as u32) << 16)),
        );
        panel_mark(
            d,
            sub(b, mul(axis, jamb)),
            b,
            th,
            ((((210u8 as i32) | (((207u8 as u16) as i32) << 8)) as u32) | ((198u8 as u32) << 16)),
        );
    }
    {
        let mut k: i32 = 0;
        'cycle2: while k < 2 {
            {
                let ext: bool = k != 0 && (exterior as i32) != 0;
                if !flag(
                    casing,
                    if (ext as i32) != 0 {
                        c"exterior".as_ptr().cast_mut()
                    } else {
                        c"interior".as_ptr().cast_mut()
                    },
                ) || (is(
                    casing,
                    if (ext as i32) != 0 {
                        c"extStyle".as_ptr().cast_mut()
                    } else {
                        c"style".as_ptr().cast_mut()
                    },
                    c"none".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    {
                        k += 1;
                        continue 'cycle2;
                    }
                }
                let cw: f64 = clamp(
                    num(
                        casing,
                        if (ext as i32) != 0 {
                            c"extWidth".as_ptr().cast_mut()
                        } else {
                            c"width".as_ptr().cast_mut()
                        },
                    ),
                    0.0f64,
                    16.0f64,
                );
                let depth: V = mul(
                    out,
                    ((if k != 0 { 1 } else { (-1i32) }) as f64) * (half + 0.45f64),
                );
                if !flag(o, c"mullL".as_ptr().cast_mut()) {
                    panel_mark(
                        d,
                        add(a, depth),
                        sub(add(a, depth), mul(axis, cw)),
                        0.9f64,
                        white,
                    );
                }
                if !flag(o, c"mullR".as_ptr().cast_mut()) {
                    panel_mark(
                        d,
                        add(b, depth),
                        add(add(b, depth), mul(axis, cw)),
                        0.9f64,
                        white,
                    );
                }
            }
            k += 1;
        }
    }
    if stations != 0 {
        bay_plan(
            d,
            r,
            &raw mut points0 as *mut V,
            stations,
            add(center, mul(out, half)),
            axis,
            out,
        );
    } else if strcmp(f, c"niche".as_ptr().cast_mut()) == 0 {
        let depth: f64 = clamp(
            num(r, c"nicheDepth".as_ptr().cast_mut()),
            0.0f64,
            fmax(0.0f64, th - 1.0f64),
        );
        let shift: V = mul(out, depth * 0.5f64);
        panel_mark(
            d,
            add(a, shift),
            add(b, shift),
            th - depth,
            ((((208u8 as i32) | (((205u8 as u16) as i32) << 8)) as u32) | ((200u8 as u32) << 16)),
        );
    } else if strcmp(f, c"pass-through".as_ptr().cast_mut()) == 0 {
        panel_mark(
            d,
            sub(a, mul(axis, 4.0f64)),
            add(b, mul(axis, 4.0f64)),
            th + 6.0f64,
            white,
        );
        (*d).dash = 4;
        segment(
            d,
            a,
            b,
            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
            1,
        );
        (*d).dash = saved;
    } else {
        let mut leaves: [Leaf; 8] = [zeroed::<Leaf>(); 8];
        let n: i32 = opening_panels(
            plan(),
            def,
            w,
            o,
            r,
            side,
            false,
            &raw mut leaves as *mut Leaf,
        );
        if strcmp(f, c"entry".as_ptr().cast_mut()) == 0 && n == 1 && width - 1.5f64 >= 52.0f64 {
            let delta: f64 = (width
                - 1.5f64
                - dist(
                    (*(&raw mut leaves as *mut Leaf).offset(0isize)).a,
                    (*(&raw mut leaves as *mut Leaf).offset(0isize)).b,
                ))
                * 0.5f64;
            {
                let mut k: i32 = 0;
                while k < 2 {
                    {
                        let dir: V = mul(axis, (if k != 0 { (-1i32) } else { 1 }) as f64);
                        let start: V = add(if k != 0 { b } else { a }, mul(dir, 0.75f64));
                        let end: V = add(start, mul(dir, delta));
                        panel_mark(d, start, end, 1.8f64, glass);
                        panel_mark(d, sub(end, mul(dir, 2.5f64)), end, th, white);
                    }
                    k += 1;
                }
            }
        }
        if (win as i32) != 0 && n == 0 {
            panel_mark(
                d,
                add(a, mul(axis, jamb)),
                sub(b, mul(axis, jamb)),
                fmin(th, 3.5f64),
                white,
            );
            segment(
                d,
                a,
                b,
                ((((84u8 as i32) | (((141u8 as u16) as i32) << 8)) as u32)
                    | ((166u8 as u32) << 16)),
                1,
            );
        }
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let leaf: Leaf = *(&raw mut leaves as *mut Leaf).offset(i as isize);
                    let casement: bool = strcmp(f, c"casement".as_ptr().cast_mut()) == 0;
                    let thickness: f64 = if (win as i32) != 0 {
                        1.5f64
                    } else {
                        clamp(num(r, c"thickness".as_ptr().cast_mut()), 0.25f64, 4.0f64)
                    };
                    if strcmp(f, c"pocket".as_ptr().cast_mut()) == 0 {
                        let sign: f64 = (if n == 1 {
                            (if (flag(o, c"hingeAtB".as_ptr().cast_mut()) as i32) != 0 {
                                1
                            } else {
                                (-1i32)
                            })
                        } else {
                            (if i != 0 { 1 } else { (-1i32) })
                        }) as f64;
                        let start: V = if sign < 0.0f64 { a } else { b };
                        let free0: f64 = fmin(
                            width / (n as f64),
                            fmax(0.0f64, room_beside(plan(), w, o, sign as i32) - 1.0f64),
                        );
                        (*d).dash = 4;
                        panel_mark(
                            d,
                            start,
                            add(start, mul(axis, sign * free0)),
                            thickness + 0.6f64,
                            white,
                        );
                        (*d).dash = saved;
                    }
                    let end: V = if (casement as i32) != 0 {
                        leaf.closed
                    } else {
                        leaf.b
                    };
                    panel_mark(
                        d,
                        leaf.a,
                        end,
                        thickness,
                        if (leaf.glass as i32) != 0 {
                            glass
                        } else {
                            white
                        },
                    );
                    if leaf.glass {
                        segment(
                            d,
                            leaf.a,
                            end,
                            ((((84u8 as i32) | (((141u8 as u16) as i32) << 8)) as u32)
                                | ((166u8 as u32) << 16)),
                            1,
                        );
                    }
                    swing_mark(
                        d,
                        leaf.a,
                        leaf.closed,
                        leaf.sweep,
                        (casement as i32) != 0 || strcmp(f, c"shower".as_ptr().cast_mut()) == 0,
                    );
                    if (flag(r, c"swingBoth".as_ptr().cast_mut()) as i32) != 0
                        && !win
                        && fabs(leaf.sweep) > 0.0f64
                    {
                        let shift: V = mul(
                            perp(axis),
                            if (flag(o, c"swingRight".as_ptr().cast_mut()) as i32) != 0 {
                                th
                            } else {
                                (-th)
                            },
                        );
                        swing_mark(
                            d,
                            add(leaf.a, shift),
                            add(leaf.closed, shift),
                            -leaf.sweep,
                            true,
                        );
                    }
                }
                i += 1;
            }
        }
        if strcmp(f, c"barn".as_ptr().cast_mut()) == 0
            || strcmp(f, c"garage".as_ptr().cast_mut()) == 0
            || strcmp(f, c"bifold".as_ptr().cast_mut()) == 0
        {
            (*d).dash = 4;
            segment(
                d,
                a,
                b,
                ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
                1,
            );
            (*d).dash = saved;
        }
    }
    if flag(r, c"topEdge".as_ptr().cast_mut()) {
        (*d).dash = 4;
        {
            let mut k: i32 = -1i32;
            while k <= 1 {
                segment(
                    d,
                    add(a, mul(out, half * (k as f64))),
                    add(b, mul(out, half * (k as f64))),
                    ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                        | ((38u8 as u32) << 16)),
                    1,
                );
                k += 2;
            }
        }
        (*d).dash = saved;
    }
    drop(r);
}

unsafe fn symbol(d: *mut Draw, w: *mut Json, o: *mut Json) {
    let mut def: *mut Json = definition(app.lib, o);
    let variant: *mut Json = item_variant(def, o);
    let mut prims: *mut Json = get(variant, c"symbol".as_ptr().cast_mut());
    let plant: *mut Json = get(def, c"plant".as_ptr().cast_mut());
    if !plant.is_null() && w.is_null() {
        plant_symbol(d, o, plant);
        return;
    }
    if prims.is_null() {
        prims = get(def, c"symbol".as_ptr().cast_mut());
    } else {
        def = variant;
    }
    let mut r: f64 = 0.0;
    let mut sx: f64 = 0.0;
    let mut sy: f64 = 0.0;
    let mut p: V = zeroed::<V>();
    model_symbol(w, o, def, &raw mut p, &raw mut r, &raw mut sx, &raw mut sy);
    let axis: V = rotate(v(1.0f64, 0.0f64), r);
    let normal: V = perp(axis);
    let mut corners: [V; 4] = [zeroed::<V>(); 4];
    footprint(
        p,
        r,
        num(o, c"width".as_ptr().cast_mut()),
        if !w.is_null() {
            (num(w, c"thickness".as_ptr().cast_mut()) + 1.0f64 / tool_zoom())
        } else {
            num(o, c"depth".as_ptr().cast_mut())
        },
        &raw mut corners as *mut V,
    );
    if (*d).dc.is_null() || count(prims) == 0 || !w.is_null() {
        path(
            d,
            &raw mut corners as *mut V,
            4,
            true,
            (if !w.is_null() {
                ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                    | ((255u8 as u32) << 16))
            } else {
                ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16))
            }),
            ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16)),
            1,
        );
    }
    if !w.is_null() {
        if (!(*d).dc.is_null()
            || ((*d).selecting as i32) != 0
            || dist((*d).test, p)
                < num(o, c"width".as_ptr().cast_mut()) * 1.75f64
                    + 120.0f64
                    + 16.0f64 / fmax(0.05f64, tool_zoom()))
        {
            opening_plan(d, o, w, def);
        }
        return;
    }
    if (*d).dc.is_null() {
        if !get(def, c"electrical".as_ptr().cast_mut()).is_null() {
            let center: V = device_anchor(o);
            footprint(center, 0.0f64, 8.0f64, 8.0f64, &raw mut corners as *mut V);
            path(
                d,
                &raw mut corners as *mut V,
                4,
                true,
                ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
                ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
                1,
            );
        }
        return;
    }
    {
        let mut i: i32 = 0;
        while i < count(prims) {
            {
                let a: *mut Json = at(prims, i);
                let stroke: *mut Json = get(a, c"stroke".as_ptr().cast_mut());
                let fill: u32 = if (*text(a, c"fill".as_ptr().cast_mut()) as i32) != 0 {
                    symbol_color(text(a, c"fill".as_ptr().cast_mut()), 16777215u32)
                } else {
                    4294967295u32
                };
                let line: u32 = if !stroke.is_null() {
                    symbol_color(text(stroke, c"color".as_ptr().cast_mut()), 2828838u32)
                } else {
                    fill
                };
                let mut local: [V; 65] = [zeroed::<V>(); 65];
                let mut q: *mut V = &raw mut local as *mut V;
                let mut n: i32 = 0;
                if is(a, c"k".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) {
                    let from: f64 = num(a, c"a0".as_ptr().cast_mut());
                    let mut sweep: f64 = num(a, c"a1".as_ptr().cast_mut()) - from;
                    if fabs(sweep) < 2.0f64 * 3.141592653589793f64 - 1e-05f64 {
                        if ((flag(a, c"ccw".as_ptr().cast_mut()) as i32) != 0 && sweep < 0.0f64) {
                            sweep += 2.0f64 * 3.141592653589793f64;
                        }
                        if !flag(a, c"ccw".as_ptr().cast_mut()) && sweep > 0.0f64 {
                            sweep -= 2.0f64 * 3.141592653589793f64;
                        }
                    }
                    n = 33;
                    {
                        let mut j: i32 = 0;
                        while j < n {
                            (*q.offset(j as isize)) = add(
                                pt(a, c"c".as_ptr().cast_mut()),
                                rotate(
                                    v(num(a, c"r".as_ptr().cast_mut()), 0.0f64),
                                    from + (sweep * (j as f64)) / ((n - 1) as f64),
                                ),
                            );
                            j += 1;
                        }
                    }
                } else if is(a, c"k".as_ptr().cast_mut(), c"poly".as_ptr().cast_mut()) {
                    let pts: *mut Json = get(a, c"pts".as_ptr().cast_mut());
                    n = count(pts);
                    q = points(pts);
                } else if is(a, c"k".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) {
                    let c: V = pt(a, c"at".as_ptr().cast_mut());
                    let mut label: *mut i8 = text((*d).switches, id(o));
                    if (*label) == 0 {
                        label = text(a, c"text".as_ptr().cast_mut());
                    }
                    caption(
                        d,
                        add(p, add(mul(axis, c.x * sx), mul(normal, c.y * sy))),
                        label,
                        11,
                        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                            | ((38u8 as u32) << 16)),
                    );
                }
                {
                    let mut j: i32 = 0;
                    while j < n {
                        (*q.offset(j as isize)) = add(
                            p,
                            add(
                                mul(axis, (*q.offset(j as isize)).x * sx),
                                mul(normal, (*q.offset(j as isize)).y * sy),
                            ),
                        );
                        j += 1;
                    }
                }
                path(
                    d,
                    q,
                    n,
                    (flag(a, c"closed".as_ptr().cast_mut()) as i32) != 0 || fill != 4294967295u32,
                    line,
                    fill,
                    1,
                );
                if q != (&raw mut local as *mut V) {
                    free(q as *mut c_void);
                }
            }
            i += 1;
        }
    }
    if w.is_null() && (*text(o, c"labelText".as_ptr().cast_mut()) as i32) != 0 {
        caption(
            d,
            add(p, mul(normal, (-18i32 as f64) / tool_zoom())),
            text(o, c"labelText".as_ptr().cast_mut()),
            12,
            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
        );
    } else if (*text(o, c"label".as_ptr().cast_mut())) != 0 {
        caption(
            d,
            p,
            text(o, c"label".as_ptr().cast_mut()),
            12,
            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
        );
    }
}

unsafe fn dimension(d: *mut Draw, a: V, b: V, offset: f64) {
    let n: V = perp(unit(sub(b, a)));
    let q: V = mul(n, offset);
    let x: V = add(a, q);
    let y: V = add(b, q);
    segment(
        d,
        a,
        x,
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
        1,
    );
    segment(
        d,
        b,
        y,
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
        1,
    );
    segment(
        d,
        x,
        y,
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
        1,
    );
    let tick: V = mul(
        rotate(n, 3.141592653589793f64 / 4.0f64),
        4.0f64 / tool_zoom(),
    );
    segment(
        d,
        sub(x, tick),
        add(x, tick),
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
        1,
    );
    segment(
        d,
        sub(y, tick),
        add(y, tick),
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
        1,
    );
    let mut buf: [i8; 64] = [0; 64];
    plan_length(&raw mut buf as *mut i8, dist(a, b), plan());
    caption(
        d,
        add(
            mul(add(x, y), 0.5f64),
            mul(n, (-10i32 as f64) / tool_zoom()),
        ),
        &raw mut buf as *mut i8,
        13,
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
    );
}

unsafe fn line_head(
    d: *mut Draw,
    tip: V,
    previous: V,
    type_: *mut i8,
    scale: f64,
    ink: u32,
    weight: i32,
) {
    if (*type_) == 0
        || strcmp(type_, c"none".as_ptr().cast_mut()) == 0
        || dist(tip, previous) < 1e-08f64
    {
        return;
    }
    let delta: V = mul(unit(sub(previous, tip)), scale);
    if strcmp(type_, c"dot".as_ptr().cast_mut()) == 0 {
        let mut dot0: [V; 16] = [zeroed::<V>(); 16];
        {
            let mut j: i32 = 0;
            while j < 16 {
                (*(&raw mut dot0 as *mut V).offset(j as isize)) = add(
                    tip,
                    rotate(
                        mul(delta, 0.22f64),
                        ((j as f64) * 3.141592653589793f64) / 8.0f64,
                    ),
                );
                j += 1;
            }
        }
        path(d, &raw mut dot0 as *mut V, 16, true, ink, ink, 1);
        return;
    }
    if strcmp(type_, c"tick".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"slash".as_ptr().cast_mut()) == 0
    {
        let axis: V = rotate(mul(delta, 0.52f64), 3.141592653589793f64 / 4.0f64);
        segment(d, sub(tip, axis), add(tip, axis), ink, weight);
        return;
    }
    let mut arrow: [V; 3] = [
        add(tip, rotate(delta, 0.34f64)),
        tip,
        add(tip, rotate(delta, -0.34f64)),
    ];
    let open: bool = strcmp(type_, c"open".as_ptr().cast_mut()) == 0;
    path(
        d,
        &raw mut arrow as *mut V,
        3,
        !open,
        ink,
        if (open as i32) != 0 {
            4294967295u32
        } else {
            ink
        },
        weight,
    );
}

unsafe fn center_mark(d: *mut Draw, a: V, size: f64, angle: f64, ink: u32) {
    let mut c: [V; 15] = [zeroed::<V>(); 15];
    let r: f64 = size * 0.42f64;
    {
        let mut j: i32 = 0;
        while j < 15 {
            (*(&raw mut c as *mut V).offset(j as isize)) = add(
                a,
                rotate(
                    v(r, 0.0f64),
                    angle - 3.141592653589793f64 * (0.28f64 + ((j as f64) * 1.44f64) / 14.0f64),
                ),
            );
            j += 1;
        }
    }
    path(d, &raw mut c as *mut V, 15, false, ink, 4294967295u32, 1);
    let b: V = add(a, rotate(v((-0.05f64) * r, 1.05f64 * r), angle));
    segment(
        d,
        add(a, rotate(v((-0.05f64) * r, (-1.05f64) * r), angle)),
        b,
        ink,
        1,
    );
    segment(d, b, add(b, rotate(v(0.8f64 * r, 0.0f64), angle)), ink, 1);
}

unsafe fn dim_plan(d: *mut Draw, o: *mut Json, temporary: bool) {
    let mut l: DimLayout = dim_layout(plan(), o);
    if l.n < 2 {
        free_dim_layout(&raw mut l);
        return;
    }
    let s: *mut Json = l.style;
    let ink: u32 = if (temporary as i32) != 0 {
        palette.line
    } else {
        rgb(color(text(s, c"color".as_ptr().cast_mut()), 2236702u32))
    };
    let fg: u32 = if !temporary && (*text(s, c"textColor".as_ptr().cast_mut()) as i32) != 0 {
        rgb(color(text(s, c"textColor".as_ptr().cast_mut()), 2236702u32))
    } else {
        ink
    };
    let weight: i32 = clamp(
        round(number(s, c"weight".as_ptr().cast_mut(), 0.75f64)),
        1.0f64,
        24.0f64,
    ) as i32;
    let mark: *mut i8 = text(s, c"arrow".as_ptr().cast_mut());
    let tick: bool = strcmp(mark, c"tick".as_ptr().cast_mut()) == 0;
    {
        let mut k: i32 = 0;
        while k < l.n {
            {
                let f: *mut DimFoot = l.feet.offset(k as isize);
                if (*f).extension {
                    (*d).dash = if ((*f).center as i32) != 0 { 3 } else { 0 };
                    segment(d, (*f).start, (*f).end, ink, weight);
                    (*d).dash = 0;
                    if (*f).center {
                        let at0: V = add(
                            (*f).end,
                            mul(
                                unit(sub((*f).end, (*f).start)),
                                number(s, c"centerOffset".as_ptr().cast_mut(), 2.0f64)
                                    + l.size * 0.45f64,
                            ),
                        );
                        center_mark(
                            d,
                            at0,
                            l.size,
                            if (flag(s, c"centerSameAngle".as_ptr().cast_mut()) as i32) != 0 {
                                l.angle
                            } else {
                                0.0f64
                            },
                            ink,
                        );
                    }
                }
            }
            k += 1;
        }
    }
    if l.angular {
        let mut arc: [V; 97] = [zeroed::<V>(); 97];
        {
            let mut i: i32 = 0;
            while i < 97 {
                (*(&raw mut arc as *mut V).offset(i as isize)) = add(
                    l.center,
                    rotate(
                        v(l.radius, 0.0f64),
                        l.start + (l.sweep * (i as f64)) / 96.0f64,
                    ),
                );
                i += 1;
            }
        }
        path(
            d,
            &raw mut arc as *mut V,
            97,
            false,
            ink,
            4294967295u32,
            weight,
        );
    } else {
        let extra: V = mul(
            l.u,
            if (tick as i32) != 0 {
                (l.size * 0.45f64)
            } else {
                0.0f64
            },
        );
        segment(
            d,
            sub((*l.feet.offset(0isize)).foot, extra),
            add((*l.feet.offset((l.n - 1) as isize)).foot, extra),
            ink,
            weight,
        );
    }
    {
        let mut k: i32 = 0;
        while k < l.n {
            {
                let f: *mut DimFoot = l.feet.offset(k as isize);
                let a: V = (*f).foot;
                if (l.running as i32) != 0 && k == 0 {
                    let mut ring: [V; 24] = [zeroed::<V>(); 24];
                    {
                        let mut i: i32 = 0;
                        while i < 24 {
                            (*(&raw mut ring as *mut V).offset(i as isize)) = add(
                                a,
                                rotate(
                                    v(fmax(1.0f64, l.mark * 0.4f64), 0.0f64),
                                    ((i as f64) * 3.141592653589793f64) / 12.0f64,
                                ),
                            );
                            i += 1;
                        }
                    }
                    path(
                        d,
                        &raw mut ring as *mut V,
                        24,
                        true,
                        ink,
                        4294967295u32,
                        weight,
                    );
                } else if tick {
                    let slash: V = rotate(
                        mul(
                            if (l.angular as i32) != 0 {
                                unit(sub(a, l.center))
                            } else {
                                l.u
                            },
                            l.mark * 0.5f64,
                        ),
                        if (l.angular as i32) != 0 {
                            (3.141592653589793f64 / 4.0f64)
                        } else {
                            ((-3.141592653589793f64) / 4.0f64)
                        },
                    );
                    segment(d, sub(a, slash), add(a, slash), ink, weight);
                } else if l.angular {
                    line_head(d, a, sub(a, (*f).dir), mark, l.mark, ink, weight);
                } else {
                    if k != 0 {
                        line_head(d, a, sub(a, l.u), mark, l.mark, ink, weight);
                    }
                    if k + 1 < l.n && (k == 0 || !(strcmp(mark, c"dot".as_ptr().cast_mut()) == 0)) {
                        line_head(d, a, add(a, l.u), mark, l.mark, ink, weight);
                    }
                }
            }
            k += 1;
        }
    }
    let font: i32 = px(clamp(l.size * tool_zoom(), 3.0f64, 1024.0f64));
    {
        let mut i: i32 = 0;
        while i < l.labels {
            {
                let t: *mut DimText = l.texts.offset(i as isize);
                if (*t).leader {
                    let mut bend: V = (*t).line_end;
                    if is(
                        s,
                        c"leader".as_ptr().cast_mut(),
                        c"square".as_ptr().cast_mut(),
                    ) {
                        bend = add(
                            (*t).line_start,
                            mul(l.normal, dot(sub((*t).line_end, (*t).line_start), l.normal)),
                        );
                        segment(d, bend, (*t).line_end, ink, weight);
                    }
                    segment(d, (*t).line_start, bend, ink, weight);
                    if flag(s, c"leaderArrow".as_ptr().cast_mut()) {
                        line_head(
                            d,
                            (*t).line_start,
                            bend,
                            c"arrow".as_ptr().cast_mut(),
                            l.mark * 0.65f64,
                            ink,
                            weight,
                        );
                    }
                }
                styled_caption(
                    d,
                    (*t).center,
                    &raw mut (*t).value_text as *mut i8,
                    font,
                    fg,
                    (*t).angle,
                    flag(s, c"textBold".as_ptr().cast_mut()),
                    flag(s, c"textItalic".as_ptr().cast_mut()),
                    option(s, c"textFill".as_ptr().cast_mut(), true),
                );
            }
            i += 1;
        }
    }
    free_dim_layout(&raw mut l);
}

unsafe fn shape(d: *mut Draw, o: *mut Json) {
    if (app.printing as i32) != 0 && (flag(o, c"construction".as_ptr().cast_mut()) as i32) != 0 {
        return;
    }
    let exact: bool = !(*d).writer.is_null() && (dxf_shape((*d).writer, o) as i32) != 0;
    if (exact as i32) != 0
        && (*text(o, c"label".as_ptr().cast_mut())) == 0
        && (*text(o, c"arrowStart".as_ptr().cast_mut())) == 0
        && (*text(o, c"arrowEnd".as_ptr().cast_mut())) == 0
    {
        return;
    }
    let g: CadPath = cad_path(o, if !(*d).writer.is_null() { 256 } else { 96 });
    let q: *mut V = g.p;
    let n: i32 = g.n;
    let weight: i32 = clamp(
        round(number(o, c"weight".as_ptr().cast_mut(), 1.0f64)),
        1.0f64,
        24.0f64,
    ) as i32;
    let ink: u32 = rgb(color(
        text(o, c"color".as_ptr().cast_mut()),
        (if (flag(o, c"construction".as_ptr().cast_mut()) as i32) != 0 {
            6586793
        } else {
            2828838
        }) as u32,
    ));
    let fill: u32 = if (*text(o, c"fill".as_ptr().cast_mut()) as i32) != 0 {
        rgb(color(text(o, c"fill".as_ptr().cast_mut()), 16777215u32))
    } else {
        4294967295u32
    };
    if (*d).writer.is_null()
        && !(*d).measuring
        && n == 4
        && (*text(o, c"imageId".as_ptr().cast_mut()) as i32) != 0
    {
        let picture: *mut Json = find_id(
            get(plan(), c"textures".as_ptr().cast_mut()),
            text(o, c"imageId".as_ptr().cast_mut()),
        );
        if !picture.is_null() {
            if (*d).dc.is_null() {
                path(
                    d,
                    q,
                    n,
                    true,
                    ink,
                    ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                        | ((255u8 as u32) << 16)),
                    weight,
                );
                free(q as *mut c_void);
                return;
            }
            if draw_plan_picture(
                (*d).dc,
                picture,
                screen(*q.offset(0isize)),
                screen(*q.offset(1isize)),
                screen(*q.offset(3isize)),
                app.monochrome,
            ) {
                if (*d).selected {
                    path(d, q, n, true, palette.line, 4294967295u32, 2);
                }
                free(q as *mut c_void);
                return;
            }
        }
    }
    if !exact
        && n == 1
        && (is(o, c"kind".as_ptr().cast_mut(), c"point".as_ptr().cast_mut()) as i32) != 0
    {
        {
            let mut i: i32 = 0;
            while i < 2 {
                {
                    let a: V = rotate(
                        v(5.0f64 / tool_zoom(), 0.0f64),
                        ((i as f64) * 3.141592653589793f64) / 2.0f64,
                    );
                    segment(
                        d,
                        sub(*q.offset(0isize), a),
                        add(*q.offset(0isize), a),
                        ink,
                        weight,
                    );
                }
                i += 1;
            }
        }
    } else if n >= 2 {
        if (flag(o, c"infinite".as_ptr().cast_mut()) as i32) != 0
            && n == 2
            && !(*d).selecting
            && (*d).writer.is_null()
        {
            let u: V = unit(sub(*q.offset(1isize), *q.offset(0isize)));
            let p: V = if !(*d).dc.is_null() {
                app.center
            } else {
                (*d).test
            };
            let c: V = add(*q.offset(0isize), mul(u, dot(sub(p, *q.offset(0isize)), u)));
            let e: V = mul(u, ((app.width + app.height + 64) as f64) / app.zoom);
            (*q.offset(0isize)) = sub(c, e);
            (*q.offset(1isize)) = add(c, e);
        }
        (*d).dash = if (is(
            o,
            c"dash".as_ptr().cast_mut(),
            c"center".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            3
        } else {
            (if (is(
                o,
                c"dash".as_ptr().cast_mut(),
                c"dotted".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                2
            } else {
                (if (is(
                    o,
                    c"dash".as_ptr().cast_mut(),
                    c"hidden".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    4
                } else {
                    (if (is(
                        o,
                        c"dash".as_ptr().cast_mut(),
                        c"dashed".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        || (flag(o, c"construction".as_ptr().cast_mut()) as i32) != 0
                    {
                        1
                    } else {
                        0
                    })
                })
            })
        };
        if (g.closed as i32) != 0
            && num(o, c"hatchSpacing".as_ptr().cast_mut()) > 0.0f64
            && fill == 4294967295u32
        {
            let mut e: ImportElement = ImportElement {
                points: q,
                n: n,
                angle: num(o, c"hatchAngle".as_ptr().cast_mut()),
                spacing: num(o, c"hatchSpacing".as_ptr().cast_mut()),
                ..zeroed()
            };
            draw_cad_hatch(d, &raw mut e, ink);
        } else if !exact {
            path(d, q, n, g.closed, ink, fill, weight);
        }
        (*d).dash = 0;
        if !g.closed && !dxf_centerlines((*d).writer) {
            let size: f64 = clamp(
                number(
                    get(settings(plan()), c"cadDefaults".as_ptr().cast_mut()),
                    c"arrowSize".as_ptr().cast_mut(),
                    9.0f64,
                ),
                1.0f64,
                120.0f64,
            );
            let head: *mut i8 =
                if (is(o, c"kind".as_ptr().cast_mut(), c"arrow".as_ptr().cast_mut()) as i32) != 0 {
                    (if (*text(o, c"head".as_ptr().cast_mut()) as i32) != 0 {
                        text(o, c"head".as_ptr().cast_mut())
                    } else {
                        c"arrow".as_ptr().cast_mut()
                    })
                } else {
                    text(o, c"arrowStart".as_ptr().cast_mut())
                };
            line_head(
                d,
                *q.offset(0isize),
                *q.offset(1isize),
                head,
                size,
                ink,
                weight,
            );
            line_head(
                d,
                *q.offset((n - 1) as isize),
                *q.offset((n - 2) as isize),
                text(o, c"arrowEnd".as_ptr().cast_mut()),
                size,
                ink,
                weight,
            );
        }
    }
    if n != 0 && (*text(o, c"label".as_ptr().cast_mut()) as i32) != 0 {
        caption(
            d,
            add(*q.offset(0isize), v(0.0f64, (-12i32 as f64) / tool_zoom())),
            text(o, c"label".as_ptr().cast_mut()),
            12,
            ink,
        );
    }
    free(q as *mut c_void);
}

unsafe fn arc_overlay(d: *mut Draw, draft: *mut Json) {
    let track: *mut Json = app.arc_track;
    let pts: *mut Json = get(draft, c"pts".as_ptr().cast_mut());
    let mode: i32 = cad_arc_mode();
    let n: i32 = count(track);
    let center: bool = mode == CAD_ARC_CENTER || mode == CAD_ARC_ABOUT;
    let freehand: bool =
        mode == CAD_ARC_FREE && !flag(app.tool_options, c"clicks".as_ptr().cast_mut());
    let a: V = xy(at(track, 0));
    let b: V = if n > 1 { xy(at(track, 1)) } else { app.end };
    let mut r: f64 = 0.0f64;
    (*d).dash = 1;
    if n == 1 || ((freehand as i32) != 0 && draft.is_null()) {
        segment(d, a, app.end, palette.line, 1);
        if (center as i32) != 0 && (mode != CAD_ARC_ABOUT || app.drag == DRAG_CAD) {
            r = dist(a, app.end);
            if r > 0.05f64 {
                disk_plan(d, a, r, palette.line, 4294967295u32, 1);
            }
        }
    } else if !freehand && ((center as i32) != 0 || mode == CAD_ARC_TANGENT || draft.is_null()) {
        segment(d, a, b, palette.line, 1);
    }
    (*d).dash = 0;
    if !draft.is_null() {
        let mut c: V = zeroed::<V>();
        let mut sw: f64 = 0.0;
        if arc_geometry(
            xy(at(pts, 0)),
            xy(at(pts, 1)),
            xy(at(pts, 2)),
            &raw mut c,
            &raw mut sw,
        ) {
            r = dist(c, xy(at(pts, 0)));
        }
    }
    if r > 0.05f64
        && (option(app.prefs, c"temporaryDimensions".as_ptr().cast_mut(), true) as i32) != 0
    {
        let mut size: [i8; 64] = [0; 64];
        let mut label: [i8; 72] = [0; 72];
        plan_length(&raw mut size as *mut i8, r, plan());
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 72]>(),
            c"R %s".as_ptr().cast_mut(),
            &raw mut size as *mut i8,
        );
        styled_caption(
            d,
            add(app.end, v(0.0f64, (-15i32 as f64) / tool_zoom())),
            &raw mut label as *mut i8,
            12,
            palette.line,
            0.0f64,
            true,
            false,
            true,
        );
    }
}

unsafe fn cad_overlay(d: *mut Draw) {
    let a: V = app.start;
    let b: V = app.end;
    let draft: *mut Json = cad_draft();
    if app.variant == ARC_TOOL {
        arc_overlay(d, draft);
    }
    if !draft.is_null() {
        let mut hex: [i8; 16] = [0; 16];
        snprintf(
            &raw mut hex as *mut i8,
            size_of::<[i8; 16]>(),
            c"#%02x%02x%02x".as_ptr().cast_mut(),
            (((palette.line as u64) & 255u64) as u8) as i32,
            ((((((palette.line as u16) as i32) >> 8) as u64) & 255u64) as u8) as i32,
            ((((palette.line >> 16) as u64) & 255u64) as u8) as i32,
        );
        setstr(draft, c"color".as_ptr().cast_mut(), &raw mut hex as *mut i8);
        if flag(draft, c"construction".as_ptr().cast_mut()) {
            unset(draft, c"infinite".as_ptr().cast_mut());
        }
        shape(d, draft);
        if app.variant != ARC_TOOL
            && (option(app.prefs, c"temporaryDimensions".as_ptr().cast_mut(), true) as i32) != 0
        {
            if is(
                draft,
                c"kind".as_ptr().cast_mut(),
                c"circle".as_ptr().cast_mut(),
            ) {
                let mut diameter: [V; 2] = [a, b];
                (*d).dash = 4;
                path(
                    d,
                    &raw mut diameter as *mut V,
                    2,
                    false,
                    palette.line,
                    4294967295u32,
                    1,
                );
                (*d).dash = 0;
                let mut size: [i8; 64] = [0; 64];
                let mut caption0: [i8; 80] = [0; 80];
                plan_length(&raw mut size as *mut i8, dist(a, b), plan());
                snprintf(
                    &raw mut caption0 as *mut i8,
                    size_of::<[i8; 80]>(),
                    c"%s %s".as_ptr().cast_mut(),
                    if app.variant == CAD_CIRCLE_RAD {
                        c"R".as_ptr().cast_mut()
                    } else {
                        c"\xe2\x8c\x80".as_ptr().cast_mut()
                    },
                    &raw mut size as *mut i8,
                );
                styled_caption(
                    d,
                    mul(add(a, b), 0.5f64),
                    &raw mut caption0 as *mut i8,
                    12,
                    palette.line,
                    0.0f64,
                    true,
                    false,
                    true,
                );
            } else if (is(
                draft,
                c"kind".as_ptr().cast_mut(),
                c"ellipse".as_ptr().cast_mut(),
            ) as i32)
                != 0
                || (flag(draft, c"box".as_ptr().cast_mut()) as i32) != 0
                || (flag(draft, c"rect".as_ptr().cast_mut()) as i32) != 0
            {
                let z: V = v(b.x, a.y);
                if fabs(a.x - b.x) >= 1.0f64 {
                    dimension(
                        d,
                        a,
                        z,
                        ((if b.y > a.y { (-1i32) } else { 1 }) as f64)
                            * copysign(18.0f64 / tool_zoom(), b.x - a.x),
                    );
                }
                if fabs(a.y - b.y) >= 1.0f64 {
                    dimension(
                        d,
                        z,
                        b,
                        ((if b.x > a.x { (-1i32) } else { 1 }) as f64)
                            * copysign(18.0f64 / tool_zoom(), b.y - a.y),
                    );
                }
            } else if dist(a, b) > 0.05f64 {
                dimension(d, a, b, (-18i32 as f64) / tool_zoom());
            }
        }
        drop(draft);
    }
    if app.variant == ARC_TOOL
        && cad_arc_mode() == CAD_ARC_FREE
        && !flag(app.tool_options, c"clicks".as_ptr().cast_mut())
    {
        return;
    }
    let track: *mut Json = if !app.sketch.is_null() {
        app.sketch
    } else {
        app.arc_track
    };
    {
        let mut i: i32 = 0;
        while i < count(track) {
            {
                let mut square: [V; 4] = [zeroed::<V>(); 4];
                footprint(
                    xy(at(track, i)),
                    0.0f64,
                    7.0f64 / tool_zoom(),
                    7.0f64 / tool_zoom(),
                    &raw mut square as *mut V,
                );
                path(
                    d,
                    &raw mut square as *mut V,
                    4,
                    true,
                    palette.line,
                    (if i != 0 {
                        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                            | ((255u8 as u32) << 16))
                    } else {
                        palette.line
                    }),
                    1,
                );
            }
            i += 1;
        }
    }
}

unsafe fn text_note(d: *mut Draw, o: *mut Json) {
    let mut b: NoteBox = note_box(plan(), o);
    let ink: u32 = rgb(color(b.ink, 2236702u32));
    let mut rect: [V; 4] = [
        note_location(&raw mut b, b.left, 0.0f64),
        note_location(&raw mut b, b.left + b.width, 0.0f64),
        note_location(&raw mut b, b.left + b.width, b.height),
        note_location(&raw mut b, b.left, b.height),
    ];
    if (*d).dc.is_null()
        || ((*d).measuring as i32) != 0
        || ((*d).selected as i32) != 0
        || (flag(o, c"border".as_ptr().cast_mut()) as i32) != 0
        || (*b.fill as i32) != 0
    {
        let fill: u32 = if (*b.fill as i32) != 0 {
            rgb(color(b.fill, 16777215u32))
        } else {
            4294967295u32
        };
        path(
            d,
            &raw mut rect as *mut V,
            4,
            true,
            if (flag(o, c"border".as_ptr().cast_mut()) as i32) != 0 {
                ink
            } else {
                fill
            },
            (if !(*d).dc.is_null() {
                fill
            } else {
                ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                    | ((255u8 as u32) << 16))
            }),
            1,
        );
    }
    if !(*d).writer.is_null() {
        let mut capacity: usize = 1usize;
        {
            let mut j: i32 = 0;
            while j < b.n {
                capacity += wcslen(*b.lines.offset(j as isize)) * 3usize + 1usize;
                j += 1;
            }
        }
        let label: *mut i8 = (resize(null_mut::<c_void>(), capacity) as *mut i8);
        let mut end: *mut i8 = label;
        {
            let mut j: i32 = 0;
            while j < b.n {
                {
                    if j != 0 {
                        (*{
                            let place = &raw mut end;
                            let old = *place;
                            *place = (*place).add(1);
                            old
                        }) = 10 as i8;
                    }
                    let n: i32 = WideCharToMultiByte(
                        65001u32,
                        0u32,
                        *b.lines.offset(j as isize),
                        -1i32,
                        end,
                        (capacity - (end.offset_from(label) as usize)) as i32,
                        null_mut::<i8>(),
                        null_mut::<i32>(),
                    );
                    if n != 0 {
                        {
                            let place = &raw mut end;
                            *place = (*place).offset((n - 1) as isize);
                            *place
                        };
                    }
                }
                j += 1;
            }
        }
        (*end) = 0 as i8;
        dxf_caption(
            (*d).writer,
            b.at,
            label,
            b.size,
            b.angle,
            ink,
            (if (is(
                o,
                c"align".as_ptr().cast_mut(),
                c"center".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                6
            } else {
                (if (is(
                    o,
                    c"align".as_ptr().cast_mut(),
                    c"right".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    2
                } else {
                    0
                })
            }) as u32,
            2,
        );
        free(label as *mut c_void);
    } else if !(*d).dc.is_null() && !(*d).measuring {
        let height: i32 = px(clamp(b.size * app.zoom, 2.0f64, 1024.0f64));
        let angle: i32 = px(((-b.angle) * 1800.0f64) / 3.141592653589793f64);
        let font: *mut c_void = CreateFontW(
            -height,
            0,
            angle,
            angle,
            if (b.bold as i32) != 0 { 700 } else { 400 },
            b.italic as u32,
            b.underline as u32,
            0u32,
            1u32,
            0u32,
            0u32,
            (if (app.printing as i32) != 0 { 4 } else { 5 }) as u32,
            0u32,
            wide_ptr!("Segoe UI"),
        );
        let old: *mut c_void = SelectObject((*d).dc, font);
        SetTextColor(
            (*d).dc,
            if ((*d).selected as i32) != 0 {
                palette.line
            } else {
                display_color(d, ink)
            },
        );
        SetTextAlign(
            (*d).dc,
            (0 | (if (is(
                o,
                c"align".as_ptr().cast_mut(),
                c"center".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                6
            } else {
                (if (is(
                    o,
                    c"align".as_ptr().cast_mut(),
                    c"right".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    2
                } else {
                    0
                })
            })) as u32,
        );
        {
            let mut j: i32 = 0;
            while j < b.n {
                {
                    let start: tagPOINT = pixel(note_location(
                        &raw mut b,
                        0.0f64,
                        (j as f64) * 1.2f64 * b.size,
                    ));
                    let s: *mut u16 = *b.lines.offset(j as isize);
                    TextOutW((*d).dc, start.x, start.y, s, wcslen(s) as i32);
                }
                j += 1;
            }
        }
        SelectObject((*d).dc, old);
        DeleteObject(font);
    }
    let leaders: *mut Json = get(o, c"leaders".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(leaders) {
            {
                let l: *mut Json = at(leaders, i);
                let pts: *mut Json = get(l, c"pts".as_ptr().cast_mut());
                if count(pts) == 0 {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let at0: V = note_leader(&raw mut b, xy(at(pts, 0)));
                let draft: *mut Json = node(OBJECT);
                let points0: *mut Json = put(draft, c"pts".as_ptr().cast_mut(), node(ARRAY));
                push(points0, point(at0));
                {
                    let mut j: i32 = 0;
                    while j < count(pts) {
                        push(points0, copy(at(pts, j)));
                        j += 1;
                    }
                }
                if flag(l, c"curved".as_ptr().cast_mut()) {
                    setstr(
                        draft,
                        c"kind".as_ptr().cast_mut(),
                        c"spline".as_ptr().cast_mut(),
                    );
                }
                let g: CadPath = cad_path(draft, 96);
                path(d, g.p, g.n, false, ink, 4294967295u32, 1);
                if g.n > 1 {
                    line_head(
                        d,
                        *g.p.offset((g.n - 1) as isize),
                        *g.p.offset((g.n - 2) as isize),
                        if (*text(l, c"head".as_ptr().cast_mut()) as i32) != 0 {
                            text(l, c"head".as_ptr().cast_mut())
                        } else {
                            c"arrow".as_ptr().cast_mut()
                        },
                        b.size * 1.3f64,
                        ink,
                        1,
                    );
                }
                free(g.p as *mut c_void);
                drop(draft);
            }
            i += 1;
        }
    }
    free_note_box(&raw mut b);
}

unsafe fn draw_block(d: *mut Draw, b: *mut Json) {
    let def: *mut Json = find_id(
        get(plan(), c"cadBlockDefs".as_ptr().cast_mut()),
        text(b, c"def".as_ptr().cast_mut()),
    );
    let mut item: *mut Json = null_mut::<Json>();
    {
        let mut k: i32 = 0;
        while ({
            let value = placed_member(def, b, k);
            item = value;
            value
        } != (null_mut::<c_void>() as *mut Json))
        {
            {
                if is(
                    item,
                    c"kind".as_ptr().cast_mut(),
                    c"text".as_ptr().cast_mut(),
                ) {
                    text_note(d, item);
                } else {
                    shape(d, item);
                }
                drop(item);
            }
            k += 1;
        }
    }
    let mut q: [V; 4] = [zeroed::<V>(); 4];
    if !(*d).dc.is_null()
        && ((*d).selected as i32) != 0
        && (cad_block_outline(b, &raw mut q as *mut V) as i32) != 0
    {
        let was: bool = (*d).selected;
        (*d).selected = false;
        (*d).dash = 1;
        path(
            d,
            &raw mut q as *mut V,
            4,
            true,
            palette.line,
            4294967295u32,
            1,
        );
        (*d).dash = 0;
        (*d).selected = was;
    }
}

unsafe fn disk_plan(d: *mut Draw, c: V, radius: f64, ink: u32, fill: u32, width: i32) {
    if !(*d).writer.is_null() {
        dxf_circle(
            (*d).writer,
            c,
            radius,
            0.0f64,
            2.0f64 * 3.141592653589793f64,
            ink,
            fill,
            width as f64,
            (*d).dash,
        );
        return;
    }
    let mut q: [V; 40] = [zeroed::<V>(); 40];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[V; 40]>() / size_of::<V>()) as i32)) {
            (*(&raw mut q as *mut V).offset(i as isize)) = add(
                c,
                rotate(
                    v(radius, 0.0f64),
                    ((((i * 2) as f64) * 3.141592653589793f64)
                        / (((size_of::<[V; 40]>() / size_of::<V>()) as i32) as f64)),
                ),
            );
            i += 1;
        }
    }
    path(
        d,
        &raw mut q as *mut V,
        ((size_of::<[V; 40]>() / size_of::<V>()) as i32),
        true,
        ink,
        fill,
        width,
    );
}

unsafe fn cloud_plan(d: *mut Draw, o: *mut Json, ink: u32) {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    if count(pts) < 2 {
        return;
    }
    let sign: f64 = (if polygon_signed_area(pts) > 0.0f64 {
        (-1i32)
    } else {
        1
    }) as f64;
    let step: f64 = fmax(2.0f64, number(o, c"arc".as_ptr().cast_mut(), 15.0f64));
    let mut budget: i32 = 8192;
    let weight: i32 = clamp(
        number(o, c"weight".as_ptr().cast_mut(), 1.0f64),
        1.0f64,
        24.0f64,
    ) as i32;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(pts) {
            {
                let p: V = xy(at(pts, i));
                let q: V = xy(at(pts, (i + 1) % count(pts)));
                if dist(p, q) < 0.05f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if budget <= 0 {
                    segment(d, p, q, ink, weight);
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let n: i32 = clamp(round(dist(p, q) / step), 1.0f64, budget as f64) as i32;
                budget -= n;
                let chord: V = mul(sub(q, p), 1.0f64 / (n as f64));
                let normal: V = mul(perp(unit(chord)), sign);
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < n {
                        {
                            let a: V = add(p, mul(chord, k as f64));
                            let b: V = add(a, chord);
                            let mid: V =
                                add(mul(add(a, b), 0.5f64), mul(normal, length(chord) * 0.32f64));
                            let mut c: V = zeroed::<V>();
                            let mut sweep: f64 = 0.0;
                            if !arc_geometry(a, mid, b, &raw mut c, &raw mut sweep) {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut curve: [V; 9] = [zeroed::<V>(); 9];
                            {
                                let mut j: i32 = 0;
                                while j < 9 {
                                    (*(&raw mut curve as *mut V).offset(j as isize)) =
                                        add(c, rotate(sub(a, c), (sweep * (j as f64)) / 8.0f64));
                                    j += 1;
                                }
                            }
                            path(
                                d,
                                &raw mut curve as *mut V,
                                9,
                                false,
                                ink,
                                4294967295u32,
                                weight,
                            );
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if (*text(o, c"tag".as_ptr().cast_mut())) != 0 {
        let label: *mut i8 = expand_text(
            plan(),
            text(o, c"levelId".as_ptr().cast_mut()),
            text(o, c"tag".as_ptr().cast_mut()),
        );
        caption(
            d,
            add(xy(at(pts, 0)), v(0.0f64, -step)),
            label,
            px(clamp(step * 0.6f64 * tool_zoom(), 5.0f64, 200.0f64)),
            ink,
        );
        free(label as *mut c_void);
    }
}

unsafe fn north_plan(d: *mut Draw, o: *mut Json, ink: u32) {
    let r: f64 = clamp(
        number(o, c"size".as_ptr().cast_mut(), 48.0f64) * 0.5f64,
        1.0f64,
        1200.0f64,
    );
    let angle: f64 = (number(
        o,
        c"_north".as_ptr().cast_mut(),
        num(settings(plan()), c"northAngle".as_ptr().cast_mut()),
    ) * 3.141592653589793f64)
        / 180.0f64;
    let c: V = pt(o, c"at".as_ptr().cast_mut());
    let n: V = rotate(v(0.0f64, -r), angle);
    let e: V = perp(n);
    let white: u32 =
        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16));
    let rose: bool = is(
        o,
        c"style".as_ptr().cast_mut(),
        c"compass".as_ptr().cast_mut(),
    );
    if !is(
        o,
        c"style".as_ptr().cast_mut(),
        c"simple".as_ptr().cast_mut(),
    ) {
        disk_plan(d, c, r * 0.72f64, ink, 4294967295u32, 1);
    }
    if rose {
        let mut names: [*mut i8; 4] = [
            c"N".as_ptr().cast_mut(),
            c"E".as_ptr().cast_mut(),
            c"S".as_ptr().cast_mut(),
            c"W".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while i < 4 {
                {
                    let axis: V = rotate(n, ((i as f64) * 3.141592653589793f64) / 2.0f64);
                    let side: V = mul(perp(axis), 0.16f64);
                    let mut left: [V; 3] = [c, add(c, mul(axis, 0.95f64)), sub(c, side)];
                    let mut right: [V; 3] =
                        [c, *(&raw mut left as *mut V).offset(1isize), add(c, side)];
                    path(
                        d,
                        &raw mut left as *mut V,
                        3,
                        true,
                        ink,
                        if i != 0 { white } else { ink },
                        1,
                    );
                    path(
                        d,
                        &raw mut right as *mut V,
                        3,
                        true,
                        ink,
                        if i != 0 { ink } else { white },
                        1,
                    );
                    caption(
                        d,
                        add(c, mul(axis, 1.22f64)),
                        *(&raw mut names as *mut *mut i8).offset(i as isize),
                        px(clamp(
                            r * tool_zoom() * (if i != 0 { 0.29f64 } else { 0.42f64 }),
                            4.0f64,
                            300.0f64,
                        )),
                        ink,
                    );
                }
                i += 1;
            }
        }
    } else {
        let tip: V = add(c, n);
        let bottom: V = sub(c, n);
        segment(d, bottom, tip, ink, 1);
        let mut triangle: [V; 4] = [tip, sub(c, mul(e, 0.26f64)), c, add(c, mul(e, 0.26f64))];
        path(d, &raw mut triangle as *mut V, 4, true, ink, ink, 1);
        caption(
            d,
            add(c, mul(n, 1.3f64)),
            c"N".as_ptr().cast_mut(),
            px(clamp(r * 0.42f64 * tool_zoom(), 4.0f64, 300.0f64)),
            ink,
        );
    }
}

unsafe fn marker_plan(d: *mut Draw, o: *mut Json, ink: u32, size: f64) {
    let c: V = pt(o, c"at".as_ptr().cast_mut());
    let r: f64 = size / 2.0f64;
    let white: u32 =
        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16));
    if is(
        o,
        c"style".as_ptr().cast_mut(),
        c"level".as_ptr().cast_mut(),
    ) {
        let len: f64 = number(o, c"length".as_ptr().cast_mut(), size * 4.0f64);
        let mut tri: [V; 3] = [c, add(c, v(-r, -size)), add(c, v(r, -size))];
        path(d, &raw mut tri as *mut V, 3, true, ink, ink, 1);
        segment(
            d,
            sub(c, v(len * 0.5f64, 0.0f64)),
            add(c, v(len * 0.5f64, 0.0f64)),
            ink,
            1,
        );
    } else {
        if !is(
            o,
            c"style".as_ptr().cast_mut(),
            c"point".as_ptr().cast_mut(),
        ) {
            disk_plan(d, c, r, ink, white, 1);
        }
        if is(
            o,
            c"style".as_ptr().cast_mut(),
            c"target".as_ptr().cast_mut(),
        ) {
            disk_plan(d, c, r * 0.42f64, ink, 4294967295u32, 1);
        }
        if is(
            o,
            c"style".as_ptr().cast_mut(),
            c"boring".as_ptr().cast_mut(),
        ) {
            {
                let mut side: i32 = 0;
                while side < 2 {
                    {
                        let mut wedge: [V; 14] = [zeroed::<V>(); 14];
                        (*(&raw mut wedge as *mut V).offset(0isize)) = c;
                        {
                            let mut i: i32 = 0;
                            while i <= 12 {
                                (*(&raw mut wedge as *mut V).offset((i + 1) as isize)) = add(
                                    c,
                                    rotate(
                                        v(r, 0.0f64),
                                        (side as f64) * 3.141592653589793f64
                                            + ((i as f64) * 3.141592653589793f64) / 24.0f64,
                                    ),
                                );
                                i += 1;
                            }
                        }
                        path(d, &raw mut wedge as *mut V, 14, true, ink, ink, 1);
                    }
                    side += 1;
                }
            }
        }
        let mut axis: V = v(1.4f64 * r, 0.0f64);
        {
            let mut j: i32 = 0;
            while j < 2 {
                segment(d, sub(c, axis), add(c, axis), ink, 1);
                {
                    j += 1;
                    axis = perp(axis)
                };
            }
        }
    }
    let font: i32 = px(clamp(size * 0.48f64 * tool_zoom(), 5.0f64, 220.0f64));
    let upper: *mut i8 = note_text(plan(), o);
    let lower: *mut i8 = expand_text(
        plan(),
        text(o, c"levelId".as_ptr().cast_mut()),
        text(o, c"lower".as_ptr().cast_mut()),
    );
    caption(d, add(c, v(0.0f64, (-size) * 1.4f64)), upper, font, ink);
    caption(d, add(c, v(0.0f64, size)), lower, font, ink);
    free(upper as *mut c_void);
    free(lower as *mut c_void);
}

unsafe fn outline_exit(center: V, target: V, q: *mut V, n: i32) -> V {
    let dir: V = unit(sub(target, center));
    let mut best: f64 = 1e+30f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let start: V = *q.offset(i as isize);
                let u: V = sub(*q.offset(((i + 1) % n) as isize), start);
                let v0: V = sub(start, center);
                let det: f64 = cross(dir, u);
                if fabs(det) < 1e-08f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: f64 = cross(v0, u) / det;
                let s: f64 = cross(v0, dir) / det;
                if t >= 0.0f64 && s >= (-1e-08f64) && s <= 1.0f64 + 1e-08f64 {
                    best = fmin(t, best);
                }
            }
            i += 1;
        }
    }
    return if best < 1e+30f64 {
        add(center, mul(dir, best))
    } else {
        center
    };
}

unsafe fn callout_plan(d: *mut Draw, o: *mut Json, nums: *mut Json, ink: u32, size: f64) {
    let note: bool = is(o, c"kind".as_ptr().cast_mut(), c"note".as_ptr().cast_mut());
    let def: *mut Json = find_id(note_types(plan()), text(o, c"type".as_ptr().cast_mut()));
    let kind: *mut i8 = if (note as i32) != 0 {
        (if !def.is_null() {
            text(def, c"shape".as_ptr().cast_mut())
        } else {
            c"hexagon".as_ptr().cast_mut()
        })
    } else {
        text(o, c"shape".as_ptr().cast_mut())
    };
    let mut number0: [i8; 64] = [0; 64];
    let mut sheet: [i8; 64] = [0; 64];
    let up: *mut i8 = note_text(plan(), o);
    let lo: *mut i8 = expand_text(
        plan(),
        text(o, c"levelId".as_ptr().cast_mut()),
        text(o, c"lower".as_ptr().cast_mut()),
    );
    let mut upper: *mut i8 = up;
    let mut lower: *mut i8 = lo;
    if note {
        snprintf(
            &raw mut number0 as *mut i8,
            size_of::<[i8; 64]>(),
            c"%.0f".as_ptr().cast_mut(),
            num(nums, id(o)),
        );
        upper = &raw mut number0 as *mut i8;
        lower = c"".as_ptr().cast_mut();
    } else if (*text(o, c"linkPage".as_ptr().cast_mut())) != 0 {
        let pages: *mut Json = property(plan(), c"layout.sheets".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(pages) {
                if is(o, c"linkPage".as_ptr().cast_mut(), id(at(pages, i))) {
                    snprintf(
                        &raw mut sheet as *mut i8,
                        size_of::<[i8; 64]>(),
                        c"%d".as_ptr().cast_mut(),
                        i + 1,
                    );
                    lower = &raw mut sheet as *mut i8;
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
    let len1: i32 = MultiByteToWideChar(65001u32, 0u32, upper, -1i32, null_mut::<u16>(), 0);
    let len2: i32 = MultiByteToWideChar(65001u32, 0u32, lower, -1i32, null_mut::<u16>(), 0);
    let mut w: f64 =
        size * (0.5f64 + 0.3f64 * fmax(1.0f64, fmax(len1 as f64, len2 as f64) - 1.0f64));
    let h: f64 = size * (if (*lower as i32) != 0 { 1.5f64 } else { 0.9f64 });
    let center: V = pt(o, c"at".as_ptr().cast_mut());
    let tip: V = pt(o, c"tip".as_ptr().cast_mut());
    let mut q: [V; 40] = [zeroed::<V>(); 40];
    let mut n: i32 = 0;
    if strcmp(kind, c"box".as_ptr().cast_mut()) == 0 {
        footprint(center, 0.0f64, w * 2.0f64, h * 2.0f64, &raw mut q as *mut V);
        n = 4;
    } else if strcmp(kind, c"hexagon".as_ptr().cast_mut()) == 0 {
        let mut hex: [V; 6] = [
            V {
                x: (-w) - h * 0.6f64,
                y: 0.0f64,
            },
            V { x: -w, y: -h },
            V { x: w, y: -h },
            V {
                x: w + h * 0.6f64,
                y: 0.0f64,
            },
            V { x: w, y: h },
            V { x: -w, y: h },
        ];
        {
            let mut i: i32 = 0;
            while i < 6 {
                (*(&raw mut q as *mut V).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = add(center, *(&raw mut hex as *mut V).offset(i as isize));
                i += 1;
            }
        }
    } else if strcmp(kind, c"bubble".as_ptr().cast_mut()) == 0 {
        let r: f64 = 0.9f64 * fmin(w, h);
        {
            let mut j: i32 = 0;
            while j < 4 {
                {
                    let v0: V = v(
                        ((if j == 0 || j == 3 { 1 } else { (-1i32) }) as f64) * (w - r),
                        (((if j < 2 { 1 } else { (-1i32) }) as f64) * (h - r)),
                    );
                    {
                        let mut k: i32 = 0;
                        while k <= 6 {
                            (*(&raw mut q as *mut V).offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            }
                                as isize)) = add(
                                center,
                                add(
                                    v0,
                                    rotate(
                                        v(r, 0.0f64),
                                        ((j as f64) + (k as f64) / 6.0f64)
                                            * 3.141592653589793f64
                                            * 0.5f64,
                                    ),
                                ),
                            );
                            k += 1;
                        }
                    }
                }
                j += 1;
            }
        }
    } else {
        w = fmax(w, h) * 1.02f64;
        {
            let mut i: i32 = 0;
            while i < 40 {
                (*(&raw mut q as *mut V).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = add(
                    center,
                    rotate(v(w, 0.0f64), ((i as f64) * 3.141592653589793f64) / 20.0f64),
                );
                i += 1;
            }
        }
    }
    if !get(o, c"hat".as_ptr().cast_mut()).is_null() {
        let hat: f64 = num(o, c"hat".as_ptr().cast_mut());
        let mut tri: [V; 3] = [
            outline_exit(
                center,
                add(center, rotate(v(1.0f64, 0.0f64), hat - 0.62f64)),
                &raw mut q as *mut V,
                n,
            ),
            add(center, rotate(v(fmax(w, h) * 1.75f64, 0.0f64), hat)),
            outline_exit(
                center,
                add(center, rotate(v(1.0f64, 0.0f64), hat + 0.62f64)),
                &raw mut q as *mut V,
                n,
            ),
        ];
        path(d, &raw mut tri as *mut V, 3, true, ink, ink, 1);
    }
    path(
        d,
        &raw mut q as *mut V,
        n,
        true,
        ink,
        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16)),
        1,
    );
    let font: i32 = px(clamp(size * tool_zoom(), 3.0f64, 512.0f64));
    if (*lower) != 0 {
        segment(
            d,
            sub(center, v(w, 0.0f64)),
            add(center, v(w, 0.0f64)),
            ink,
            1,
        );
        caption(
            d,
            add(center, v(0.0f64, (-size) * 0.7f64)),
            upper,
            font,
            ink,
        );
        caption(d, add(center, v(0.0f64, size * 0.7f64)), lower, font, ink);
    } else {
        caption(d, center, upper, font, ink);
    }
    if !get(o, c"tip".as_ptr().cast_mut()).is_null()
        && dist(center, tip) > 1.0f64
        && !inside(tip, &raw mut q as *mut V, n)
    {
        let start: V = outline_exit(center, tip, &raw mut q as *mut V, n);
        segment(d, start, tip, ink, 1);
        line_head(
            d,
            tip,
            start,
            if (*text(o, c"arrow".as_ptr().cast_mut()) as i32) != 0 {
                text(o, c"arrow".as_ptr().cast_mut())
            } else {
                c"arrow".as_ptr().cast_mut()
            },
            size * 1.3f64,
            ink,
            1,
        );
    }
    free(up as *mut c_void);
    free(lo as *mut c_void);
}

unsafe fn note_table(d: *mut Draw, o: *mut Json, nums: *mut Json, ink: u32, size: f64) {
    let rows: *mut Json = note_rows(plan(), o, nums);
    let mut longest: f64 = 12.0f64;
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            longest = fmax(
                longest,
                strlen(text(at(rows, i), c"text".as_ptr().cast_mut())) as f64,
            );
            i += 1;
        }
    }
    let numw: f64 = 4.0f64 * size;
    let textw: f64 = (0.6f64 * fmin(longest, 56.0f64) + 1.2f64) * size;
    let w: f64 = numw + textw;
    let a: V = pt(o, c"at".as_ptr().cast_mut());
    let right: V = add(a, v(w, 0.0f64));
    let font: i32 = px(clamp(size * tool_zoom(), 3.0f64, 512.0f64));
    let title: *mut i8 = expand_text(
        plan(),
        text(o, c"levelId".as_ptr().cast_mut()),
        if (*text(o, c"title".as_ptr().cast_mut()) as i32) != 0 {
            text(o, c"title".as_ptr().cast_mut())
        } else {
            c"Notes".as_ptr().cast_mut()
        },
    );
    caption(d, add(a, v(w * 0.5f64, size * 1.2f64)), title, font, ink);
    free(title as *mut c_void);
    segment(d, a, right, ink, 1);
    let mut y: f64 = 2.4f64 * size;
    segment(d, add(a, v(0.0f64, y)), add(right, v(0.0f64, y)), ink, 1);
    caption(
        d,
        add(a, v(numw * 0.5f64, y + size)),
        c"No.".as_ptr().cast_mut(),
        font,
        ink,
    );
    caption(
        d,
        add(a, v(numw + textw * 0.5f64, y + size)),
        c"Description".as_ptr().cast_mut(),
        font,
        ink,
    );
    y += 2.0f64 * size;
    segment(d, add(a, v(0.0f64, y)), add(right, v(0.0f64, y)), ink, 1);
    let draft: *mut Json = node(OBJECT);
    setbool(draft, c"rich".as_ptr().cast_mut(), true);
    setnum(draft, c"size".as_ptr().cast_mut(), size);
    setnum(draft, c"width".as_ptr().cast_mut(), textw - size * 1.2f64);
    setstr(
        draft,
        c"color".as_ptr().cast_mut(),
        if (*text(o, c"color".as_ptr().cast_mut()) as i32) != 0 {
            text(o, c"color".as_ptr().cast_mut())
        } else {
            c"#22211e".as_ptr().cast_mut()
        },
    );
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                let mut number0: [i8; 64] = [0; 64];
                snprintf(
                    &raw mut number0 as *mut i8,
                    size_of::<[i8; 64]>(),
                    c"%.0f".as_ptr().cast_mut(),
                    num(r, c"num".as_ptr().cast_mut()),
                );
                setpt(
                    draft,
                    c"at".as_ptr().cast_mut(),
                    add(a, v(numw + size * 0.6f64, y + size * 0.4f64)),
                );
                setstr(
                    draft,
                    c"text".as_ptr().cast_mut(),
                    text(r, c"text".as_ptr().cast_mut()),
                );
                let mut box_: NoteBox = note_box(plan(), draft);
                let height: f64 = box_.height + 0.8f64 * size;
                free_note_box(&raw mut box_);
                caption(
                    d,
                    add(a, v(numw * 0.5f64, y + height * 0.5f64)),
                    &raw mut number0 as *mut i8,
                    font,
                    ink,
                );
                text_note(d, draft);
                y += height;
                segment(d, add(a, v(0.0f64, y)), add(right, v(0.0f64, y)), ink, 1);
            }
            i += 1;
        }
    }
    segment(
        d,
        add(a, v(numw, 2.4f64 * size)),
        add(a, v(numw, y)),
        ink,
        1,
    );
    segment(d, a, add(a, v(0.0f64, y)), ink, 1);
    segment(d, right, add(right, v(0.0f64, y)), ink, 1);
    drop(draft);
    drop(rows);
}

unsafe fn annotation_plan(d: *mut Draw, o: *mut Json, nums: *mut Json) {
    let ink: u32 = rgb(color(text(o, c"color".as_ptr().cast_mut()), 2236702u32));
    let size: f64 = clamp(
        number(o, c"size".as_ptr().cast_mut(), 6.0f64),
        0.1f64,
        10000.0f64,
    );
    if is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) {
        text_note(d, o);
    } else if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"marker".as_ptr().cast_mut(),
    ) {
        marker_plan(d, o, ink, size);
    } else if is(o, c"kind".as_ptr().cast_mut(), c"north".as_ptr().cast_mut()) {
        north_plan(d, o, ink);
    } else if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"note-schedule".as_ptr().cast_mut(),
    ) {
        note_table(d, o, nums, ink, size);
    } else if (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"callout".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(o, c"kind".as_ptr().cast_mut(), c"note".as_ptr().cast_mut()) as i32) != 0
    {
        callout_plan(d, o, nums, ink, size);
    } else if is(o, c"kind".as_ptr().cast_mut(), c"cloud".as_ptr().cast_mut()) {
        cloud_plan(d, o, ink);
    } else if is(o, c"kind".as_ptr().cast_mut(), c"label".as_ptr().cast_mut()) {
        let a: V = pt(o, c"at".as_ptr().cast_mut());
        let tip: V = label_tip(plan(), o);
        let label: *mut i8 = note_text(plan(), o);
        if dist(a, tip) > size {
            let q: V = add(a, mul(unit(sub(tip, a)), size * 0.7f64));
            segment(d, q, tip, ink, 1);
            line_head(
                d,
                tip,
                q,
                if (*text(o, c"arrow".as_ptr().cast_mut()) as i32) != 0 {
                    text(o, c"arrow".as_ptr().cast_mut())
                } else {
                    c"arrow".as_ptr().cast_mut()
                },
                size,
                ink,
                1,
            );
        }
        caption(
            d,
            a,
            label,
            px(clamp(size * tool_zoom(), 3.0f64, 512.0f64)),
            ink,
        );
        free(label as *mut c_void);
    } else if is(o, c"kind".as_ptr().cast_mut(), c"arrow".as_ptr().cast_mut()) {
        let mut draft: *mut Json = null_mut::<Json>();
        if flag(o, c"curved".as_ptr().cast_mut()) {
            draft = copy(o);
            setstr(
                draft,
                c"kind".as_ptr().cast_mut(),
                c"spline".as_ptr().cast_mut(),
            );
        }
        let g: CadPath = cad_path(if !draft.is_null() { draft } else { o }, 96);
        drop(draft);
        let weight: i32 = clamp(
            number(o, c"weight".as_ptr().cast_mut(), 1.0f64),
            1.0f64,
            24.0f64,
        ) as i32;
        path(d, g.p, g.n, false, ink, 4294967295u32, weight);
        if g.n >= 2 {
            line_head(
                d,
                *g.p.offset(0isize),
                *g.p.offset(1isize),
                if (*text(o, c"head".as_ptr().cast_mut()) as i32) != 0 {
                    text(o, c"head".as_ptr().cast_mut())
                } else {
                    c"arrow".as_ptr().cast_mut()
                },
                size,
                ink,
                weight,
            );
            line_head(
                d,
                *g.p.offset((g.n - 1) as isize),
                *g.p.offset((g.n - 2) as isize),
                text(o, c"tail".as_ptr().cast_mut()),
                size,
                ink,
                weight,
            );
        }
        free(g.p as *mut c_void);
    } else if !get(o, c"at".as_ptr().cast_mut()).is_null() {
        caption(
            d,
            pt(o, c"at".as_ptr().cast_mut()),
            text(o, c"text".as_ptr().cast_mut()),
            px(clamp(size * tool_zoom(), 3.0f64, 512.0f64)),
            ink,
        );
    } else {
        shape(d, o);
    }
}

unsafe fn dashed(d: *mut Draw, a: V, b: V, ink: u32) {
    if !(*d).sample.is_null() {
        let dash: i32 = (*d).dash;
        (*d).dash = 1;
        segment(d, a, b, ink, 1);
        (*d).dash = dash;
        return;
    }
    if !(*d).writer.is_null() {
        let mut q: [V; 2] = [a, b];
        dxf_path(
            (*d).writer,
            &raw mut q as *mut V,
            2,
            false,
            ink,
            4294967295u32,
            1.0f64,
            1,
        );
        return;
    }
    if (*d).dc.is_null() || ((*d).selected as i32) != 0 || ((*d).measuring as i32) != 0 {
        segment(d, a, b, ink, 1);
        return;
    }
    let pen: *mut c_void = CreatePen(1, 1, display_color(d, ink));
    let old: *mut c_void = SelectObject((*d).dc, pen);
    let mut p: [tagPOINT; 2] = [pixel(a), pixel(b)];
    Polyline((*d).dc, &raw mut p as *mut tagPOINT, 2);
    SelectObject((*d).dc, old);
    DeleteObject(pen);
}

unsafe fn plan_rails(d: *mut Draw, list: *mut RailList, ghost: bool) {
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*list).n {
            {
                let r: RailRun = *(*list).runs.offset(i as isize);
                let o: *mut Json = r.owner;
                if (r.guard as i32) != 0
                    && !object_visible(plan(), o, c"stairs".as_ptr().cast_mut(), false)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let angle: f64 = atan2(r.b.y - r.a.y, r.b.x - r.a.x);
                let mut w: f64 = number(o, c"handrailWidth".as_ptr().cast_mut(), 2.5f64);
                if strcmp(r.style, c"solid".as_ptr().cast_mut()) == 0 {
                    w = number(o, c"thickness".as_ptr().cast_mut(), 4.5f64);
                }
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                let ink: u32 = (if (ghost as i32) != 0 {
                    ((((113u8 as i32) | (((116u8 as u16) as i32) << 8)) as u32)
                        | ((122u8 as u32) << 16))
                } else {
                    ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                        | ((38u8 as u32) << 16))
                });
                footprint(
                    mul(add(r.a, r.b), 0.5f64),
                    angle,
                    dist(r.a, r.b),
                    w,
                    &raw mut q as *mut V,
                );
                path(
                    d,
                    &raw mut q as *mut V,
                    4,
                    true,
                    ink,
                    ((((245u8 as i32) | (((244u8 as u16) as i32) << 8)) as u32)
                        | ((239u8 as u32) << 16)),
                    1,
                );
                if (*d).dc.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while j <= r.posts + 1 {
                        {
                            if (j == 0 && !r.start) || (j == r.posts + 1 && !r.end) {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let x: V =
                                add(r.a, mul(sub(r.b, r.a), (j as f64) / ((r.posts + 1) as f64)));
                            let sz: f64 = rail_post_width(o);
                            footprint(x, angle, sz, sz, &raw mut q as *mut V);
                            path(
                                d,
                                &raw mut q as *mut V,
                                4,
                                true,
                                ink,
                                ((((215u8 as i32) | (((212u8 as u16) as i32) << 8)) as u32)
                                    | ((204u8 as u32) << 16)),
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
    free((*list).runs as *mut c_void);
    (*list) = zeroed::<RailList>();
}

#[repr(C)]
#[derive(Copy, Clone)]
struct StairPlan {
    pub d: *mut Draw,
    pub o: *mut Json,
    pub layout: StairLayout,
    pub ghost: bool,
    pub arrow: bool,
    pub start: [V; 2],
    pub end: [V; 2],
}
unsafe fn stair_mode(st: *mut StairPlan, after: bool) -> *mut i8 {
    if !(*st).layout.has_break || ((*st).ghost as i32) == (after as i32) {
        return c"normal".as_ptr().cast_mut();
    }
    let v0: *mut i8 = text(
        (*st).o,
        if (after as i32) != 0 {
            c"breakAfter".as_ptr().cast_mut()
        } else {
            c"breakBefore".as_ptr().cast_mut()
        },
    );
    return if (*v0 as i32) != 0 {
        v0
    } else {
        (if (after as i32) != 0 {
            c"outline".as_ptr().cast_mut()
        } else {
            c"nothing".as_ptr().cast_mut()
        })
    };
}

unsafe extern "C" fn draw_tread(ctx: *mut c_void, step: *mut Tread) {
    let st: *mut StairPlan = ctx as *mut StairPlan;
    let d: *mut Draw = (*st).d;
    let l: StairLayout = (*st).layout;
    let mut a: V = mul(
        add(
            *(&raw mut (*step).front as *mut V).offset(0isize),
            *(&raw mut (*step).front as *mut V).offset(1isize),
        ),
        0.5f64,
    );
    let mut b: V = mul(
        add(
            *(&raw mut (*step).back as *mut V).offset(0isize),
            *(&raw mut (*step).back as *mut V).offset(1isize),
        ),
        0.5f64,
    );
    let mut normal: V = perp(unit(sub(l.break_b, l.break_a)));
    if dot(normal, sub(b, a)) < 0.0f64 {
        normal = mul(normal, -1i32 as f64);
    }
    let cut: bool =
        (l.has_break as i32) != 0 && (*step).flight != 0 && (*step).flight == l.break_flight;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < (if (cut as i32) != 0 { 2 } else { 1 })) {
            {
                let after: bool = (if (cut as i32) != 0 {
                    ((i != 0) as i32)
                } else {
                    (((*step).index >= l.break_index) as i32)
                }) != 0;
                let mode: *mut i8 = stair_mode(st, after);
                if strcmp(mode, c"nothing".as_ptr().cast_mut()) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut clipped: [V; 36] = [zeroed::<V>(); 36];
                let mut q: *mut V = (*step).points;
                let mut n: i32 = (*step).count;
                if cut {
                    let norm: V = mul(
                        normal,
                        (if (after as i32) != 0 { 1 } else { (-1i32) }) as f64,
                    );
                    n = clip_polygon(
                        q,
                        n,
                        norm,
                        dot(l.break_a, norm),
                        &raw mut clipped as *mut V,
                        ((size_of::<[V; 36]>() / size_of::<V>()) as i32),
                    );
                    q = &raw mut clipped as *mut V;
                }
                if n < 3 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if strcmp(mode, c"outline".as_ptr().cast_mut()) == 0 && !(*d).dc.is_null() {
                    {
                        let mut j: i32 = 0;
                        while j < n {
                            dashed(
                                d,
                                *q.offset(j as isize),
                                *q.offset(((j + 1) % n) as isize),
                                ((((119u8 as i32) | (((117u8 as u16) as i32) << 8)) as u32)
                                    | ((110u8 as u32) << 16)),
                            );
                            j += 1;
                        }
                    }
                } else {
                    path(
                        d,
                        q,
                        n,
                        true,
                        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                            | ((38u8 as u32) << 16)),
                        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                            | ((255u8 as u32) << 16)),
                        1,
                    );
                }
            }
            i += 1;
        }
    }
    if (*step).ramp {
        segment(
            d,
            *(&raw mut (*step).front as *mut V).offset(0isize),
            b,
            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
            1,
        );
        segment(
            d,
            *(&raw mut (*step).front as *mut V).offset(1isize),
            b,
            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
            1,
        );
    }
    if (*d).dc.is_null() || ((*step).landing as i32) != 0 {
        return;
    }
    let after: bool = (l.has_break as i32) != 0 && (*step).start >= l.break_at;
    if strcmp(stair_mode(st, after), c"nothing".as_ptr().cast_mut()) == 0
        && (!l.has_break || (*step).end <= l.break_at)
    {
        return;
    }
    if ((l.has_break as i32) != 0 && l.break_at > (*step).start && l.break_at < (*step).end) {
        let cut0: V = add(
            a,
            mul(
                sub(b, a),
                (l.break_at - (*step).start) / ((*step).end - (*step).start),
            ),
        );
        if strcmp(stair_mode(st, true), c"nothing".as_ptr().cast_mut()) == 0 {
            b = cut0;
        }
        if strcmp(stair_mode(st, false), c"nothing".as_ptr().cast_mut()) == 0 {
            a = cut0;
        }
    }
    if !(*st).arrow {
        (*(&raw mut (*st).start as *mut V).offset(0isize)) = a;
        (*(&raw mut (*st).start as *mut V).offset(1isize)) = b;
        (*st).arrow = true;
    }
    (*(&raw mut (*st).end as *mut V).offset(0isize)) = a;
    (*(&raw mut (*st).end as *mut V).offset(1isize)) = b;
    if !(strcmp(stair_mode(st, after), c"outline".as_ptr().cast_mut()) == 0) {
        segment(
            d,
            a,
            b,
            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
            1,
        );
    }
    if flag((*st).o, c"showWalkline".as_ptr().cast_mut()) {
        let off: f64 = clamp(
            number((*st).o, c"walkline".as_ptr().cast_mut(), 12.0f64)
                / fmax(1.0f64, num((*st).o, c"width".as_ptr().cast_mut())),
            0.0f64,
            1.0f64,
        );
        let inner: i32 = if (is(
            (*st).o,
            c"turn".as_ptr().cast_mut(),
            c"left".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            0
        } else {
            1
        };
        let x: V = add(
            *(&raw mut (*step).front as *mut V).offset(inner as isize),
            mul(
                sub(
                    *(&raw mut (*step).front as *mut V).offset((1 - inner) as isize),
                    *(&raw mut (*step).front as *mut V).offset(inner as isize),
                ),
                off,
            ),
        );
        let y: V = add(
            *(&raw mut (*step).back as *mut V).offset(inner as isize),
            mul(
                sub(
                    *(&raw mut (*step).back as *mut V).offset((1 - inner) as isize),
                    *(&raw mut (*step).back as *mut V).offset(inner as isize),
                ),
                off,
            ),
        );
        dashed(
            d,
            x,
            y,
            ((((91u8 as i32) | (((103u8 as u16) as i32) << 8)) as u32) | ((120u8 as u32) << 16)),
        );
    }
}

unsafe fn draw_stair_layout(
    d: *mut Draw,
    p: *mut Json,
    o: *mut Json,
    above: bool,
    layout: StairLayout,
) {
    let mut st: StairPlan = StairPlan {
        d: d,
        o: o,
        layout: layout,
        ghost: above,
        ..zeroed()
    };
    if (is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (flag(o, c"down".as_ptr().cast_mut()) as i32) != 0
    {
        st.layout.has_break = false;
    }
    let l: StairLayout = st.layout;
    stair_layout(p, o, draw_tread as *mut c_void, &raw mut st as *mut c_void);
    if (*d).dc.is_null() {
        return;
    }
    let mut rails: RailList = zeroed::<RailList>();
    stair_rails(p, o, &raw mut rails);
    if l.has_break {
        let mut m: i32 = 0;
        {
            let mut j: i32 = 0;
            'cycle1: while j < rails.n {
                {
                    let mut r: RailRun = *rails.runs.offset(j as isize);
                    let z: f64 = l.base + l.riser * ((l.break_index as f64) + 1.5f64);
                    if r.step > 0.001f64 && r.za < z && r.zb > z {
                        let point0: V = add(r.a, mul(sub(r.b, r.a), (z - r.za) / (r.zb - r.za)));
                        if above {
                            r.a = point0;
                            r.start = false;
                        } else {
                            r.b = point0;
                            r.end = false;
                        }
                    } else if ((r.za >= z) as i32) != (above as i32) {
                        {
                            j += 1;
                            continue 'cycle1;
                        }
                    }
                    (*rails.runs.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = r;
                }
                j += 1;
            }
        }
        rails.n = m;
    }
    plan_rails(d, &raw mut rails, above);
    if l.has_break {
        segment(
            d,
            l.break_a,
            l.break_b,
            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
            2,
        );
    }
    let down: bool = (above as i32) != 0 || (flag(o, c"down".as_ptr().cast_mut()) as i32) != 0;
    if st.arrow {
        let tip: V = if (down as i32) != 0 {
            (*(&raw mut st.start as *mut V).offset(0isize))
        } else {
            (*(&raw mut st.end as *mut V).offset(1isize))
        };
        let back: V = unit(sub(
            if (down as i32) != 0 {
                (*(&raw mut st.start as *mut V).offset(1isize))
            } else {
                (*(&raw mut st.end as *mut V).offset(0isize))
            },
            tip,
        ));
        let dir: V = mul(back, clamp(10.0f64 / tool_zoom(), 2.0f64, 12.0f64));
        let mut head: [V; 3] = [
            add(tip, rotate(dir, 0.4f64)),
            tip,
            add(tip, rotate(dir, -0.4f64)),
        ];
        path(
            d,
            &raw mut head as *mut V,
            3,
            true,
            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
            1,
        );
    }
    let mut label: *mut i8 = text(o, c"label".as_ptr().cast_mut());
    if (*label) == 0 {
        label = if (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"landing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"LANDING".as_ptr().cast_mut()
        } else {
            (if (down as i32) != 0 {
                c"DN".as_ptr().cast_mut()
            } else {
                c"UP".as_ptr().cast_mut()
            })
        };
    }
    let mut pos: V = l.label;
    if st.arrow {
        let x: V = if (down as i32) != 0 {
            (*(&raw mut st.end as *mut V).offset(1isize))
        } else {
            (*(&raw mut st.start as *mut V).offset(0isize))
        };
        let y: V = if (down as i32) != 0 {
            (*(&raw mut st.end as *mut V).offset(0isize))
        } else {
            (*(&raw mut st.start as *mut V).offset(1isize))
        };
        pos = add(
            x,
            mul(
                unit(sub(y, x)),
                clamp(12.0f64 / tool_zoom(), 3.0f64, 18.0f64),
            ),
        );
    }
    caption(
        d,
        pos,
        label,
        12,
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
    );
}

unsafe fn stair_plan(d: *mut Draw, o: *mut Json, above: bool) {
    draw_stair_layout(
        d,
        plan(),
        o,
        above,
        stair_layout(plan(), o, null_mut::<c_void>(), null_mut::<c_void>()),
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PlanExample {
    pub save: i32,
    pub width: i32,
    pub height: i32,
    pub center: V,
    pub zoom: f64,
    pub colors: PlanPalette,
}
unsafe fn begin_example(
    before: *mut PlanExample,
    dc: *mut c_void,
    r: tagRECT,
    box_: Bounds,
) -> bool {
    if !box_.valid || r.right - r.left < 32 || r.bottom - r.top < 32 {
        return false;
    }
    (*before) = PlanExample {
        save: SaveDC(dc),
        width: app.width,
        height: app.height,
        center: app.center,
        zoom: app.zoom,
        colors: palette,
    };
    if (*before).save == 0 {
        return false;
    }
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    SetViewportOrgEx(dc, r.left, r.top, null_mut::<tagPOINT>());
    SetBkMode(dc, 1);
    app.width = r.right - r.left;
    app.height = r.bottom - r.top;
    app.center = mul(add(box_.lo, box_.hi), 0.5f64);
    app.zoom = fmin(
        ((app.width as f64) - 28.0f64) / fmax(1.0f64, box_.hi.x - box_.lo.x),
        ((app.height as f64) - 28.0f64) / fmax(1.0f64, box_.hi.y - box_.lo.y),
    );
    palette = drawing_colors(app.prefs);
    let mut area: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: app.width,
        bottom: app.height,
    };
    theme_fill(dc, &raw mut area, palette.background);
    return true;
}

unsafe fn end_example(before: PlanExample, dc: *mut c_void) {
    app.width = before.width;
    app.height = before.height;
    app.center = before.center;
    app.zoom = before.zoom;
    palette = before.colors;
    RestoreDC(dc, before.save);
}

#[no_mangle]
pub unsafe extern "C" fn draw_stair_example(
    dc: *mut c_void,
    r: tagRECT,
    p: *mut Json,
    o: *mut Json,
    layout: StairLayout,
) {
    let mut before: PlanExample = zeroed::<PlanExample>();
    if !begin_example(&raw mut before, dc, r, layout.box_) {
        return;
    }
    let mut d: Draw = Draw { dc: dc, ..zeroed() };
    draw_stair_layout(&raw mut d, p, o, false, layout);
    end_example(before, dc);
}

unsafe fn below_stairs(d: *mut Draw, stairs: *mut Json) {
    if (*d).dc.is_null() || app.level <= 0 {
        return;
    }
    let l: *mut Json = at(get(plan(), c"levels".as_ptr().cast_mut()), app.level - 1);
    owner(d, null_mut::<Json>());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(stairs) {
            {
                let o: *mut Json = at(stairs, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(l))
                    || (flag(o, c"down".as_ptr().cast_mut()) as i32) != 0
                    || !option(o, c"displayAbove".as_ptr().cast_mut(), true)
                    || !object_visible(plan(), o, c"stairs".as_ptr().cast_mut(), false)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !is(
                    o,
                    c"displayAbove".as_ptr().cast_mut(),
                    c"always".as_ptr().cast_mut(),
                ) {
                    let mut layout: StairLayout =
                        stair_layout(plan(), o, null_mut::<c_void>(), null_mut::<c_void>());
                    let x: V = mul(
                        add(
                            *(&raw mut layout.top as *mut V).offset(0isize),
                            *(&raw mut layout.top as *mut V).offset(1isize),
                        ),
                        0.5f64,
                    );
                    if room_at(&raw mut app.faces, x) < 0
                        && room_at(&raw mut app.faces, layout.label) < 0
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                }
                stair_plan(d, o, true);
            }
            i += 1;
        }
    }
    let mut guards: RailList = zeroed::<RailList>();
    well_guards(plan(), app.level, &raw mut app.faces, &raw mut guards);
    plan_rails(d, &raw mut guards, true);
}

unsafe fn roof_owner(o: *mut Json) -> *mut Json {
    let dm: *mut Json = if !get(o, c"dormerId".as_ptr().cast_mut()).is_null() {
        find_id(
            get(plan(), c"dormers".as_ptr().cast_mut()),
            text(o, c"dormerId".as_ptr().cast_mut()),
        )
    } else {
        null_mut::<Json>()
    };
    return if !dm.is_null() { dm } else { o };
}

unsafe fn pitch_position(d: *mut Draw, c: V, u: V, q: *mut V, n: i32, size: f64, span: f64) -> V {
    let mut ring: FrameNote = FrameNote {
        region: q,
        points: n,
        ..zeroed()
    };
    let mut shifts: [i32; 13] = [
        0, 1, -1i32, 2, -2i32, 3, -3i32, 4, -4i32, 5, -5i32, 6, -6i32,
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 13]>() / size_of::<i32>()) as i32)) {
            {
                {
                    let mut j: i32 = 0;
                    while j <= i {
                        {
                            {
                                let mut flip: i32 = 0;
                                'cycle3: while (flip <= ((i != j) as i32)) {
                                    {
                                        let at0: V = add(
                                            c,
                                            add(
                                                mul(
                                                    u,
                                                    ((*(&raw mut shifts as *mut i32).offset(
                                                        (if flip != 0 { i } else { j }) as isize,
                                                    )) * 16)
                                                        as f64,
                                                ),
                                                mul(
                                                    perp(u),
                                                    ((*(&raw mut shifts as *mut i32).offset(
                                                        (if flip != 0 { j } else { i }) as isize,
                                                    )) * 16)
                                                        as f64,
                                                ),
                                            ),
                                        );
                                        let label: FrameLabelBox = FrameLabelBox {
                                            center: at0,
                                            axis: v(1.0f64, 0.0f64),
                                            half_width: size * 1.65f64 + 1.5f64,
                                            half_height: size * 0.75f64 + 1.0f64,
                                            wall: false,
                                        };
                                        let arrow: FrameLabelBox = FrameLabelBox {
                                            center: add(at0, mul(u, span * 0.5f64)),
                                            axis: u,
                                            half_width: span * 0.5f64,
                                            half_height: 3.5f64,
                                            wall: false,
                                        };
                                        if {
                                            let place = &raw mut (*d).note_budget;
                                            *place = (*place) - (1 + 2 * n);
                                            *place
                                        } < 0
                                        {
                                            return c;
                                        }
                                        if !note_inside(label, &raw mut ring)
                                            || (span != 0.0 && !note_inside(arrow, &raw mut ring))
                                        {
                                            {
                                                flip += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let mut hit: bool = false;
                                        {
                                            let mut k: i32 = 0;
                                            'cycle4: while k < (*d).n_obstacles {
                                                {
                                                    if {
                                                        let place = &raw mut (*d).note_budget;
                                                        *place -= 1;
                                                        *place
                                                    } <= 0
                                                    {
                                                        return c;
                                                    }
                                                    let other: FrameLabelBox =
                                                        *(*d).obstacles.offset(k as isize);
                                                    if (note_overlap(label, other) as i32) != 0
                                                        || (span != 0.0
                                                            && (note_overlap(arrow, other) as i32)
                                                                != 0)
                                                    {
                                                        hit = true;
                                                        break 'cycle4;
                                                    }
                                                }
                                                k += 1;
                                            }
                                        }
                                        if !hit {
                                            if span != 0.0 {
                                                note_obstacle(d, arrow);
                                            }
                                            return at0;
                                        }
                                    }
                                    flip += 1;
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
    return c;
}

unsafe fn pitch_arrow(d: *mut Draw, r: *mut Json, q: *mut V, n: i32, ink: u32, degrees: bool) {
    if (n < 3
        || fabs(ring_area(q, n)) < ((16 * 144) as f64)
        || !get(r, c"dormerId".as_ptr().cast_mut()).is_null())
    {
        return;
    }
    let mut c: V = zeroed::<V>();
    let u: V = unit(pt(r, c"up".as_ptr().cast_mut()));
    {
        let mut i: i32 = 0;
        while i < n {
            c = add(c, mul(*q.offset(i as isize), 1.0f64 / (n as f64)));
            i += 1;
        }
    }
    if !inside(c, q, n) {
        {
            let mut i: i32 = 0;
            'cycle2: while i < n {
                {
                    let p: V = mul(
                        add(
                            add(*q.offset(i as isize), *q.offset(((i + 1) % n) as isize)),
                            *q.offset(((i + 2) % n) as isize),
                        ),
                        1.0f64 / 3.0f64,
                    );
                    if inside(p, q, n) {
                        c = p;
                        break 'cycle2;
                    }
                }
                i += 1;
            }
        }
        if !inside(c, q, n) {
            return;
        }
    }
    let pitch: f64 = num(r, c"pitch".as_ptr().cast_mut());
    let mut buf: [i8; 64] = [0; 64];
    if pitch < 0.01f64 {
        strcpy(&raw mut buf as *mut i8, c"FLAT".as_ptr().cast_mut());
    } else if degrees {
        snprintf(
            &raw mut buf as *mut i8,
            size_of::<[i8; 64]>(),
            c"%.1f\xc2\xb0".as_ptr().cast_mut(),
            (atan(pitch / 12.0f64) * 180.0f64) / 3.141592653589793f64,
        );
    } else {
        snprintf(
            &raw mut buf as *mut i8,
            size_of::<[i8; 64]>(),
            c"%.4g : 12".as_ptr().cast_mut(),
            pitch,
        );
    }
    let px_height: i32 = px(clamp(7.0f64 * tool_zoom(), 8.0f64, 48.0f64));
    c = pitch_position(
        d,
        c,
        u,
        q,
        n,
        (px_height as f64) / fmax(0.001f64, tool_zoom()),
        ((if pitch < 0.01f64 { 0 } else { 33 }) as f64),
    );
    caption(d, c, &raw mut buf as *mut i8, px_height, ink);
    if pitch < 0.01f64 {
        return;
    }
    let mut span: f64 = 38.0f64;
    {
        let mut i: i32 = 0;
        'cycle3: while i < n {
            {
                let dir: V = sub(*q.offset(((i + 1) % n) as isize), *q.offset(i as isize));
                let det: f64 = cross(u, dir);
                if fabs(det) < 1e-07f64 {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let t: f64 = cross(sub(*q.offset(i as isize), c), dir) / det;
                let w: f64 = cross(sub(*q.offset(i as isize), c), u) / det;
                if t > 0.0f64 && w >= 0.0f64 && w <= 1.0f64 {
                    span = fmin(span, t);
                }
            }
            i += 1;
        }
    }
    let font: f64 = (px_height as f64) / fmax(0.001f64, tool_zoom());
    let gap: f64 = fmax(
        7.0f64,
        font * (fabs(u.x) * paper_text_width(&raw mut buf as *mut i8, false, false) * 0.53f64
            + fabs(u.y) * 0.65f64)
            + 1.5f64,
    );
    if span < fmax(20.0f64, gap + 12.0f64) {
        return;
    }
    let end: V = add(c, mul(u, span - 5.0f64));
    let base: V = sub(end, mul(u, 6.0f64));
    let side: V = mul(perp(u), 2.8f64);
    let mut a: [V; 3] = [end, add(base, side), sub(base, side)];
    segment(d, add(c, mul(u, gap)), end, ink, 1);
    path(d, &raw mut a as *mut V, 3, true, ink, ink, 1);
}

#[no_mangle]
pub unsafe extern "C" fn draw_roof_example(
    dc: *mut c_void,
    r: tagRECT,
    p: *mut Json,
    level: *mut i8,
) {
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let mut box_: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < count(planes) {
            {
                let plane: *mut Json = at(planes, i);
                let outline: *mut Json = get(plane, c"outline".as_ptr().cast_mut());
                if is(plane, c"levelId".as_ptr().cast_mut(), level) {
                    {
                        let mut j: i32 = 0;
                        while j < count(outline) {
                            include(&raw mut box_, xy(at(outline, j)));
                            j += 1;
                        }
                    }
                }
            }
            i += 1;
        }
    }
    let mut before: PlanExample = zeroed::<PlanExample>();
    if !begin_example(&raw mut before, dc, r, box_) {
        return;
    }
    let mut d: Draw = Draw { dc: dc, ..zeroed() };
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let wall: *mut Json = at(walls, i);
                if is(wall, c"levelId".as_ptr().cast_mut(), level) {
                    segment(
                        &raw mut d,
                        pt(wall, c"a".as_ptr().cast_mut()),
                        pt(wall, c"b".as_ptr().cast_mut()),
                        ((((194u8 as i32) | (((194u8 as u16) as i32) << 8)) as u32)
                            | ((194u8 as u32) << 16)),
                        clamp(
                            round(num(wall, c"thickness".as_ptr().cast_mut()) * tool_zoom()),
                            1.0f64,
                            12.0f64,
                        ) as i32,
                    );
                }
            }
            i += 1;
        }
    }
    let degrees: bool = flag(settings(p), c"roofPitchDegrees".as_ptr().cast_mut());
    let ink: u32 =
        ((((77u8 as i32) | (((91u8 as u16) as i32) << 8)) as u32) | ((120u8 as u32) << 16));
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(planes) {
            {
                let plane: *mut Json = at(planes, i);
                let outline: *mut Json = get(plane, c"outline".as_ptr().cast_mut());
                let holes: *mut Json = roof_openings(plane);
                if !is(plane, c"levelId".as_ptr().cast_mut(), level) {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let mut q: *mut V = points(outline);
                path(&raw mut d, q, count(outline), true, ink, 4294967295u32, 1);
                if count(outline) < 256 && count(planes) < 256 {
                    pitch_arrow(&raw mut d, plane, q, count(outline), ink, degrees);
                }
                free(q as *mut c_void);
                {
                    let mut j: i32 = 0;
                    while j < count(holes) {
                        {
                            let loop_: *mut Json = at(holes, j);
                            q = points(loop_);
                            path(&raw mut d, q, count(loop_), true, ink, 4294967295u32, 1);
                            free(q as *mut c_void);
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    end_example(before, dc);
}

unsafe fn roof_plan(d: *mut Draw, planes: *mut Json) {
    let p: *mut Json = plan();
    let ink: u32 =
        ((((77u8 as i32) | (((91u8 as u16) as i32) << 8)) as u32) | ((120u8 as u32) << 16));
    let trim: u32 =
        ((((61u8 as i32) | (((74u8 as u16) as i32) << 8)) as u32) | ((99u8 as u32) << 16));
    let wall: u32 =
        ((((109u8 as i32) | (((112u8 as u16) as i32) << 8)) as u32) | ((128u8 as u32) << 16));
    let err: u32 =
        ((((192u8 as i32) | (((57u8 as u16) as i32) << 8)) as u32) | ((43u8 as u32) << 16));
    if !(*d).dc.is_null() {
        let mut lines: *mut RoofLine = null_mut::<RoofLine>();
        let n: i32 = roof_lines(p, floor_data(), &raw mut lines);
        (*d).roof_start = (*d).n_obstacles;
        {
            let mut i: i32 = 0;
            'cycle1: while i < n {
                {
                    let e: RoofLine = *lines.offset(i as isize);
                    let a: *mut Json = roof_owner(e.plane);
                    let b: *mut Json = roof_owner(e.other);
                    if !object_visible(p, a, c"roof".as_ptr().cast_mut(), false)
                        && (b.is_null()
                            || !object_visible(p, b, c"roof".as_ptr().cast_mut(), false))
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    owner_layer(
                        d,
                        if !b.is_null() && (selected(b) as i32) != 0 {
                            b
                        } else {
                            a
                        },
                        c"roof".as_ptr().cast_mut(),
                    );
                    (*d).has_roof = true;
                    note_obstacle(
                        d,
                        FrameLabelBox {
                            center: mul(add(e.a, e.b), 0.5f64),
                            axis: unit(sub(e.b, e.a)),
                            half_width: dist(e.a, e.b) * 0.5f64,
                            half_height: 0.5f64,
                            wall: false,
                        },
                    );
                    if e.kind <= EDGE_TOP || e.kind == EDGE_WALL {
                        dashed(d, e.a, e.b, ink);
                    } else {
                        segment(d, e.a, e.b, ink, 1);
                    }
                }
                i += 1;
            }
        }
        free(lines as *mut c_void);
        (*d).roof_end = (*d).n_obstacles;
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(planes) {
            {
                let r: *mut Json = at(planes, i);
                let o: *mut Json = roof_owner(r);
                if !here(r) || !object_visible(p, o, c"roof".as_ptr().cast_mut(), false) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                owner(d, o);
                let pts: *mut Json = get(r, c"outline".as_ptr().cast_mut());
                let q: *mut V = points(pts);
                if (*d).dc.is_null() {
                    path(d, q, count(pts), true, ink, 4294967295u32, 1);
                } else {
                    (*d).has_roof = true;
                    if (*d).selected {
                        segment(
                            d,
                            pt(r, c"baseA".as_ptr().cast_mut()),
                            pt(r, c"baseB".as_ptr().cast_mut()),
                            palette.line,
                            2,
                        );
                        let center: V = mul(
                            add(
                                pt(r, c"baseA".as_ptr().cast_mut()),
                                pt(r, c"baseB".as_ptr().cast_mut()),
                            ),
                            0.5f64,
                        );
                        segment(
                            d,
                            center,
                            add(
                                center,
                                mul(pt(r, c"up".as_ptr().cast_mut()), 14.0f64 / tool_zoom()),
                            ),
                            palette.line,
                            2,
                        );
                    }
                }
                free(q as *mut c_void);
                let holes: *mut Json = if !get(r, c"childCuts".as_ptr().cast_mut()).is_null() {
                    get(r, c"cutouts".as_ptr().cast_mut())
                } else {
                    roof_openings(r)
                };
                {
                    let mut j: i32 = 0;
                    while j < count(holes) {
                        {
                            let loop_: *mut Json = at(holes, j);
                            let cut: *mut V = points(loop_);
                            path(d, cut, count(loop_), true, ink, 4294967295u32, 1);
                            free(cut as *mut c_void);
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let lines: *mut Json = get(p, c"gableLines".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(lines) {
            {
                let g: *mut Json = at(lines, i);
                if !here(g) || !object_visible(p, g, c"roof-gable-lines".as_ptr().cast_mut(), false)
                {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                owner(d, g);
                let a: V = pt(g, c"a".as_ptr().cast_mut());
                let b: V = pt(g, c"b".as_ptr().cast_mut());
                let side: V = mul(perp(unit(vec(g))), 5.0f64);
                dashed(d, a, b, ink);
                segment(d, sub(a, side), add(a, side), ink, 1);
                segment(d, sub(b, side), add(b, side), ink, 1);
            }
            i += 1;
        }
    }
    let skies: *mut Json = get(p, c"skylights".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle5: while i < count(skies) {
            {
                let o: *mut Json = at(skies, i);
                if !here(o) || !object_visible(p, o, c"roof".as_ptr().cast_mut(), false) {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                let r: *mut Json = roof_at(
                    p,
                    level_id(),
                    pt(o, c"center".as_ptr().cast_mut()),
                    text(o, c"planeId".as_ptr().cast_mut()),
                );
                owner(d, o);
                let mut q: [V; 24] = [zeroed::<V>(); 24];
                let n: i32 = sky_outline(o, r, &raw mut q as *mut V);
                let hole: bool = flag(o, c"hole".as_ptr().cast_mut());
                let col: u32 = if !r.is_null() { trim } else { err };
                path(
                    d,
                    &raw mut q as *mut V,
                    n,
                    true,
                    col,
                    (if (hole as i32) != 0 {
                        ((((245u8 as i32) | (((245u8 as u16) as i32) << 8)) as u32)
                            | ((245u8 as u32) << 16))
                    } else {
                        ((((218u8 as i32) | (((235u8 as u16) as i32) << 8)) as u32)
                            | ((248u8 as u32) << 16))
                    }),
                    1,
                );
                if !hole {
                    let j: i32 = if n == 4 { 0 } else { 3 };
                    segment(
                        d,
                        *(&raw mut q as *mut V).offset(j as isize),
                        *(&raw mut q as *mut V).offset((j + n / 2) as isize),
                        col,
                        1,
                    );
                    segment(
                        d,
                        *(&raw mut q as *mut V).offset((j + n / 4) as isize),
                        *(&raw mut q as *mut V).offset((j + (3 * n) / 4) as isize),
                        col,
                        1,
                    );
                }
            }
            i += 1;
        }
    }
    let dormers: *mut Json = get(p, c"dormers".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle6: while i < count(dormers) {
            {
                let o: *mut Json = at(dormers, i);
                if !here(o) || !object_visible(p, o, c"roof".as_ptr().cast_mut(), false) {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                owner(d, o);
                let c: V = pt(o, c"at".as_ptr().cast_mut());
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                let r: *mut Json =
                    roof_at(p, level_id(), c, text(o, c"planeId".as_ptr().cast_mut()));
                let data: *mut Json = dormer_model(p, o, r);
                if data.is_null() {
                    footprint(
                        c,
                        3.141592653589793f64 / 4.0f64,
                        12.0f64,
                        12.0f64,
                        &raw mut q as *mut V,
                    );
                    path(d, &raw mut q as *mut V, 4, true, err, 4294967295u32, 2);
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                let u: V = pt(r, c"up".as_ptr().cast_mut());
                let x: V = perp(u);
                let width: f64 = fmax(12.0f64, number(o, c"width".as_ptr().cast_mut(), 66.0f64));
                let angle: f64 = atan2(x.y, x.x);
                let span: f64 = num(data, c"cheek".as_ptr().cast_mut());
                let front: V = add(c, mul(u, 2.25f64));
                footprint(front, angle, width, 4.5f64, &raw mut q as *mut V);
                path(d, &raw mut q as *mut V, 4, true, wall, wall, 1);
                {
                    let mut k: i32 = -1i32;
                    while k <= 1 {
                        {
                            footprint(
                                add(
                                    add(c, mul(x, (width - 4.5f64) * 0.5f64 * (k as f64))),
                                    mul(u, span * 0.5f64),
                                ),
                                angle,
                                4.5f64,
                                span,
                                &raw mut q as *mut V,
                            );
                            path(d, &raw mut q as *mut V, 4, true, wall, wall, 1);
                        }
                        k += 2;
                    }
                }
                let ww: f64 = num(data, c"windowWidth".as_ptr().cast_mut());
                if ww > 0.0f64 {
                    footprint(front, angle, ww, 4.5f64, &raw mut q as *mut V);
                    path(
                        d,
                        &raw mut q as *mut V,
                        4,
                        true,
                        trim,
                        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                            | ((255u8 as u32) << 16)),
                        1,
                    );
                    segment(
                        d,
                        add(front, mul(x, ww * 0.5f64)),
                        sub(front, mul(x, ww * 0.5f64)),
                        trim,
                        1,
                    );
                }
                drop(data);
            }
            i += 1;
        }
    }
}

unsafe fn deck_plan(d: *mut Draw, mut deck: Deck) {
    let edge: u32 =
        ((((135u8 as i32) | (((113u8 as u16) as i32) << 8)) as u32) | ((86u8 as u32) << 16));
    let rail: u32 =
        ((((106u8 as i32) | (((87u8 as u16) as i32) << 8)) as u32) | ((68u8 as u32) << 16));
    if deck.n != 0 {
        path(
            d,
            deck.outline,
            deck.n,
            true,
            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
            (if (deck.slab as i32) != 0 {
                ((((221u8 as i32) | (((219u8 as u16) as i32) << 8)) as u32)
                    | ((215u8 as u32) << 16))
            } else {
                ((((237u8 as i32) | (((224u8 as u16) as i32) << 8)) as u32)
                    | ((207u8 as u32) << 16))
            }),
            1,
        );
    }
    if deck.n == 0 && deck.rails.n == 0 && deck.used == 0 && !deck.owner.is_null() {
        dashed(
            d,
            pt(deck.owner, c"a".as_ptr().cast_mut()),
            pt(deck.owner, c"b".as_ptr().cast_mut()),
            rail,
        );
    }
    {
        let mut i: i32 = 0;
        while i < deck.used {
            {
                let part: *mut DeckPart = deck.parts.offset(i as isize);
                let q: *mut V = &raw mut (*part).q as *mut V;
                'cases2: {
                    match (*part).type_ {
                        DK_PLANK | DK_BORDER => {
                            if !(*d).dc.is_null() && tool_zoom() > 0.32f64 {
                                path(d, q, 4, true, edge, 4294967295u32, 1);
                            }
                        }
                        DK_JOINT => {
                            segment(d, *q.offset(0isize), *q.offset(3isize), edge, 1);
                        }
                        DK_STEP | DK_STEP_BLOCK | DK_PAD => {
                            path(
                                d,
                                q,
                                4,
                                true,
                                ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                                    | ((38u8 as u32) << 16)),
                                (if (*part).type_ == DK_STEP {
                                    ((((243u8 as i32) | (((237u8 as u16) as i32) << 8)) as u32)
                                        | ((225u8 as u32) << 16))
                                } else {
                                    ((((225u8 as i32) | (((223u8 as u16) as i32) << 8)) as u32)
                                        | ((219u8 as u32) << 16))
                                }),
                                1,
                            );
                        }
                        DK_COLUMN => {
                            path(
                                d,
                                q,
                                4,
                                true,
                                ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                                    | ((38u8 as u32) << 16)),
                                ((((252u8 as i32) | (((249u8 as u16) as i32) << 8)) as u32)
                                    | ((242u8 as u32) << 16)),
                                1,
                            );
                        }
                        DK_LINTEL => {
                            dashed(d, *q.offset(0isize), *q.offset(1isize), rail);
                            dashed(d, *q.offset(2isize), *q.offset(3isize), rail);
                        }
                        DK_GATE => {
                            let mut hinge: [V; 2] = [zeroed::<V>(); 2];
                            let mut latch: [V; 2] = [zeroed::<V>(); 2];
                            let n: i32 = gate_leaves(
                                part,
                                &raw mut hinge as *mut V,
                                &raw mut latch as *mut V,
                            );
                            {
                                let mut k: i32 = 0;
                                while k < n {
                                    {
                                        let arm: V = sub(
                                            *(&raw mut latch as *mut V).offset(k as isize),
                                            *(&raw mut hinge as *mut V).offset(k as isize),
                                        );
                                        let mut a: V =
                                            *(&raw mut latch as *mut V).offset(k as isize);
                                        {
                                            let mut j: i32 = 1;
                                            while j <= 18 {
                                                {
                                                    let b: V = add(
                                                        *(&raw mut hinge as *mut V)
                                                            .offset(k as isize),
                                                        rotate(
                                                            arm,
                                                            ((((if k != 0 { (-1i32) } else { 1 })
                                                                * j)
                                                                as f64)
                                                                * 3.141592653589793f64)
                                                                / 36.0f64,
                                                        ),
                                                    );
                                                    segment(d, a, b, rail, 1);
                                                    a = b;
                                                }
                                                j += 1;
                                            }
                                        }
                                        segment(
                                            d,
                                            *(&raw mut hinge as *mut V).offset(k as isize),
                                            a,
                                            rail,
                                            2,
                                        );
                                    }
                                    k += 1;
                                }
                            }
                            break 'cases2;
                        }
                        _ => {}
                    }
                }
            }
            i += 1;
        }
    }
    plan_rails(d, &raw mut deck.rails, false);
    free_deck(&raw mut deck);
}

#[no_mangle]
pub unsafe extern "C" fn run_offsets(q: *mut V, n: i32, half: f64, left: *mut V, right: *mut V) {
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let mut off: V = zeroed::<V>();
                if n > 1 {
                    let j: i32 = if i != 0 { (i - 1) } else { 0 };
                    let k: i32 = if i + 1 < n { i } else { (n - 2) };
                    let a: V = perp(unit(sub(
                        *q.offset((j + 1) as isize),
                        *q.offset(j as isize),
                    )));
                    let b: V = perp(unit(sub(
                        *q.offset((k + 1) as isize),
                        *q.offset(k as isize),
                    )));
                    let sum: V = add(a, b);
                    if length(sum) < 1e-06f64 {
                        off = mul(a, half);
                    } else {
                        let m: V = unit(sum);
                        off = mul(m, half / fmax(0.25f64, dot(a, m)));
                    }
                }
                (*left.offset(i as isize)) = add(*q.offset(i as isize), off);
                (*right.offset(i as isize)) = sub(*q.offset(i as isize), off);
            }
            i += 1;
        }
    }
}

unsafe fn flex_edge(d: *mut Draw, a: V, b: V, width: f64, col: u32) {
    let len: f64 = dist(a, b);
    if len * tool_zoom() < 6.0f64 || tool_zoom() < 0.25f64 {
        segment(d, a, b, col, 1);
        return;
    }
    let n: i32 = (clamp(
        round(len / clamp(width * 0.45f64, 2.0f64, 6.0f64)),
        1.0f64,
        256.0f64,
    ) as i32)
        * 8;
    let amplitude: f64 = clamp(width * 0.07f64, 0.3f64, 1.2f64);
    let mut q: [V; 2049] = [zeroed::<V>(); 2049];
    let dir: V = sub(b, a);
    let normal: V = perp(unit(dir));
    {
        let mut i: i32 = 0;
        while i <= n {
            (*(&raw mut q as *mut V).offset(i as isize)) = add(
                add(a, mul(dir, (i as f64) / (n as f64))),
                mul(
                    normal,
                    amplitude * sin((i as f64) * 3.141592653589793f64 * 0.25f64),
                ),
            );
            i += 1;
        }
    }
    path(d, &raw mut q as *mut V, n + 1, false, col, 4294967295u32, 1);
}

unsafe fn duct_hatch(
    d: *mut Draw,
    corners: *mut V,
    u: V,
    mut spacing: f64,
    supply: bool,
    col: u32,
) {
    if (*d).writer.is_null() && spacing * tool_zoom() < 2.5f64 {
        return;
    }
    let normal: V = rotate(
        u,
        ((if (supply as i32) != 0 { 1 } else { (-1i32) }) as f64) * 3.141592653589793f64 * 0.25f64,
    );
    if !(*d).writer.is_null() {
        dxf_pattern(
            (*d).writer,
            corners,
            4,
            col,
            atan2(normal.y, normal.x) + 3.141592653589793f64 / 2.0f64,
            spacing,
            false,
        );
        return;
    }
    let mut lo: f64 = f64::INFINITY;
    let mut hi: f64 = -(1e+300f64 as f32) as f64;
    let mut distances: [f64; 4] = [0.0; 4];
    {
        let mut k: i32 = 0;
        while k < 4 {
            {
                (*(&raw mut distances as *mut f64).offset(k as isize)) = dot(
                    sub(*corners.offset(k as isize), *corners.offset(0isize)),
                    normal,
                );
                lo = fmin(lo, *(&raw mut distances as *mut f64).offset(k as isize));
                hi = fmax(hi, *(&raw mut distances as *mut f64).offset(k as isize));
            }
            k += 1;
        }
    }
    spacing = fmax(spacing, (hi - lo) / 512.0f64);
    let pen: *mut c_void = CreatePen(
        0,
        1,
        blend_color(palette.background, display_color(d, col), 0.45f64),
    );
    let old: *mut c_void = SelectObject((*d).dc, pen);
    {
        let mut step: i32 = 0;
        'cycle2: while step < 512 {
            {
                let mark: f64 = lo + ((step as f64) + 0.5f64) * spacing;
                if mark >= hi {
                    break 'cycle2;
                }
                let mut line: [tagPOINT; 4] = [zeroed::<tagPOINT>(); 4];
                let mut n: i32 = 0;
                {
                    let mut k: i32 = 0;
                    'cycle3: while k < 4 {
                        {
                            let next: i32 = (k + 1) % 4;
                            let a: f64 = *(&raw mut distances as *mut f64).offset(k as isize);
                            let b: f64 = *(&raw mut distances as *mut f64).offset(next as isize);
                            if ((a > mark) as i32) == ((b > mark) as i32) {
                                {
                                    k += 1;
                                    continue 'cycle3;
                                }
                            }
                            let t: f64 = (mark - a) / (b - a);
                            (*(&raw mut line as *mut tagPOINT).offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            }
                                as isize)) = pixel(add(
                                *corners.offset(k as isize),
                                mul(
                                    sub(
                                        *corners.offset(next as isize),
                                        *corners.offset(k as isize),
                                    ),
                                    t,
                                ),
                            ));
                        }
                        k += 1;
                    }
                }
                if n == 2 {
                    Polyline((*d).dc, &raw mut line as *mut tagPOINT, 2);
                }
            }
            step += 1;
        }
    }
    SelectObject((*d).dc, old);
    DeleteObject(pen);
}

unsafe fn duct_plan(d: *mut Draw, o: *mut Json, q: *mut V, n: i32, col: u32) {
    let width: f64 = run_width(o);
    let half: f64 = width * 0.5f64;
    let flex: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"flex-duct".as_ptr().cast_mut(),
    );
    let left: *mut V = (resize(
        null_mut::<c_void>(),
        ((n as usize) * 2usize * size_of::<V>()),
    ) as *mut V);
    let right: *mut V = left.offset(n as isize);
    run_offsets(q, n, half, left, right);
    {
        let mut i: i32 = 1;
        while i < n {
            {
                let mut corners: [V; 4] = [
                    *left.offset((i - 1) as isize),
                    *left.offset(i as isize),
                    *right.offset(i as isize),
                    *right.offset((i - 1) as isize),
                ];
                if (*d).dc.is_null() {
                    path(d, &raw mut corners as *mut V, 4, true, col, col, 1);
                } else {
                    if !flex {
                        duct_hatch(
                            d,
                            &raw mut corners as *mut V,
                            unit(sub(*q.offset(i as isize), *q.offset((i - 1) as isize))),
                            clamp(width * 0.45f64, 2.5f64, 8.0f64),
                            is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"supply-duct".as_ptr().cast_mut(),
                            ),
                            col,
                        );
                    } else {
                        flex_edge(
                            d,
                            *left.offset((i - 1) as isize),
                            *left.offset(i as isize),
                            width,
                            col,
                        );
                        flex_edge(
                            d,
                            *right.offset((i - 1) as isize),
                            *right.offset(i as isize),
                            width,
                            col,
                        );
                    }
                }
            }
            i += 1;
        }
    }
    if !flex && !(*d).dc.is_null() {
        path(d, left, n, false, col, 4294967295u32, 1);
        path(d, right, n, false, col, 4294967295u32, 1);
        if !is(o, c"shape".as_ptr().cast_mut(), c"rect".as_ptr().cast_mut()) {
            let save: i32 = (*d).dash;
            (*d).dash = 3;
            path(d, q, n, false, col, 4294967295u32, 1);
            (*d).dash = save;
        }
    }
    segment(d, *left.offset(0isize), *right.offset(0isize), col, 1);
    segment(
        d,
        *left.offset((n - 1) as isize),
        *right.offset((n - 1) as isize),
        col,
        1,
    );
    free(left as *mut c_void);
}

unsafe fn run_plan(d: *mut Draw, o: *mut Json, tees: i32, preview: bool) {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let info: *mut Json = run_info(o);
    let n: i32 = count(pts);
    if n < 2 {
        return;
    }
    let q: *mut V = points(pts);
    let duct: bool = is(
        info,
        c"family".as_ptr().cast_mut(),
        c"duct".as_ptr().cast_mut(),
    );
    let col: u32 = if (preview as i32) != 0 {
        palette.line
    } else {
        rgb(color(text(info, c"color".as_ptr().cast_mut()), 2254506u32))
    };
    if duct {
        duct_plan(d, o, q, n, col);
    } else {
        let save: i32 = (*d).dash;
        if !get(info, c"dash".as_ptr().cast_mut()).is_null() {
            (*d).dash = if (is(o, c"kind".as_ptr().cast_mut(), c"gas".as_ptr().cast_mut()) as i32)
                != 0
            {
                3
            } else {
                (if (is(o, c"kind".as_ptr().cast_mut(), c"vent".as_ptr().cast_mut()) as i32) != 0 {
                    4
                } else {
                    1
                })
            };
        }
        path(
            d,
            q,
            n,
            false,
            col,
            4294967295u32,
            clamp(
                round(num(info, c"width".as_ptr().cast_mut())),
                1.0f64,
                6.0f64,
            ) as i32,
        );
        (*d).dash = save;
        if !(*d).dc.is_null() {
            let radius: f64 = clamp(2.2f64 / fmax(tool_zoom(), 0.01f64), 0.6f64, 3.0f64);
            {
                let mut i: i32 = 1;
                while i < n - 1 {
                    disk_plan(d, *q.offset(i as isize), radius, col, col, 1);
                    i += 1;
                }
            }
            {
                let mut i: i32 = 0;
                while i < 2 {
                    if (tees & (1 << i)) != 0 {
                        disk_plan(
                            d,
                            *q.offset((if i != 0 { (n - 1) } else { 0 }) as isize),
                            radius * 1.15f64,
                            col,
                            col,
                            1,
                        );
                    }
                    i += 1;
                }
            }
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < 2 {
            {
                let at0: V = *q.offset((if i != 0 { (n - 1) } else { 0 }) as isize);
                let rise: *mut i8 = if i != 0 {
                    c"riseEnd".as_ptr().cast_mut()
                } else {
                    c"riseStart".as_ptr().cast_mut()
                };
                if get(o, rise).is_null() {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let up: bool = num(o, rise) > run_height(plan(), o);
                let radius: f64 = if (duct as i32) != 0 {
                    (run_width(o) * 0.5f64)
                } else {
                    fmax(1.5f64, run_width(o) * 0.62f64)
                };
                let rect: bool = (duct as i32) != 0
                    && (is(o, c"shape".as_ptr().cast_mut(), c"rect".as_ptr().cast_mut()) as i32)
                        != 0
                    && !is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"flex-duct".as_ptr().cast_mut(),
                    );
                if rect {
                    let mut box_: [V; 4] = [zeroed::<V>(); 4];
                    footprint(
                        at0,
                        0.0f64,
                        radius * 2.0f64,
                        radius * 2.0f64,
                        &raw mut box_ as *mut V,
                    );
                    path(
                        d,
                        &raw mut box_ as *mut V,
                        4,
                        true,
                        col,
                        palette.background,
                        1,
                    );
                } else {
                    disk_plan(d, at0, radius, col, palette.background, 1);
                }
                let k: f64 = if (rect as i32) != 0 {
                    radius
                } else {
                    (radius * 0.7071f64)
                };
                if duct {
                    segment(d, sub(at0, v(k, k)), add(at0, v(k, k)), col, 1);
                }
                if !duct && (up as i32) != 0 {
                    disk_plan(d, at0, radius * 0.38f64, col, col, 1);
                } else if !duct || (up as i32) != 0 {
                    segment(d, sub(at0, v(k, -k)), add(at0, v(k, -k)), col, 1);
                }
            }
            i += 1;
        }
    }
    let mut longest: i32 = 1;
    let mut len: f64 = 0.0f64;
    let mut total: f64 = 0.0f64;
    {
        let mut i: i32 = 1;
        while i < n {
            {
                let a: f64 = dist(*q.offset((i - 1) as isize), *q.offset(i as isize));
                total += a;
                if a > len {
                    len = a;
                    longest = i;
                }
            }
            i += 1;
        }
    }
    let mut label: [i8; 160] = [0; 160];
    run_label(o, &raw mut label as *mut i8);
    let size: f64 = if (duct as i32) != 0 {
        clamp(run_width(o) * 0.42f64, 3.0f64, 5.5f64)
    } else {
        4.5f64
    };
    let height: i32 = px(clamp(size * tool_zoom(), 8.0f64, 128.0f64));
    let margin: f64 = (((strlen(&raw mut label as *mut i8) * (height as usize)) as f64) * 0.31f64)
        / fmax(0.01f64, tool_zoom())
        + ((if (duct as i32) != 0 { 3 } else { 5 }) as f64);
    if len > 2.0f64 * margin {
        let a: V = *q.offset((longest - 1) as isize);
        let mut u: V = unit(sub(*q.offset(longest as isize), a));
        let frac: f64 = if (is(o, c"kind".as_ptr().cast_mut(), c"hot".as_ptr().cast_mut()) as i32)
            != 0
        {
            0.3f64
        } else {
            (if (is(o, c"kind".as_ptr().cast_mut(), c"gas".as_ptr().cast_mut()) as i32) != 0 {
                0.7f64
            } else {
                (if (is(o, c"kind".as_ptr().cast_mut(), c"drain".as_ptr().cast_mut()) as i32) != 0 {
                    0.4f64
                } else {
                    (if (is(o, c"kind".as_ptr().cast_mut(), c"vent".as_ptr().cast_mut()) as i32)
                        != 0
                    {
                        0.62f64
                    } else {
                        0.5f64
                    })
                })
            })
        };
        let center: V = add(a, mul(u, clamp(frac * len, margin, len - margin)));
        if u.x < 0.0f64 {
            u = mul(u, -1i32 as f64);
        }
        styled_caption(
            d,
            center,
            &raw mut label as *mut i8,
            height,
            col,
            atan2(u.y, u.x),
            !duct,
            false,
            !preview,
        );
    }
    if preview {
        let mut length0: [i8; 64] = [0; 64];
        plan_length(&raw mut length0 as *mut i8, total, plan());
        caption(
            d,
            add(
                *q.offset((n - 1) as isize),
                v(20.0f64 / tool_zoom(), (-16i32 as f64) / tool_zoom()),
            ),
            &raw mut length0 as *mut i8,
            12,
            palette.line,
        );
    }
    free(q as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn draw_run_example(dc: *mut c_void, r: tagRECT, runs: *mut Json) {
    let mut box_: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < count(runs) {
            {
                let pts: *mut Json = get(at(runs, i), c"pts".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    while j < count(pts) {
                        include(&raw mut box_, xy(at(pts, j)));
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if box_.valid {
        box_.lo = sub(box_.lo, v(12.0f64, 12.0f64));
        box_.hi = add(box_.hi, v(12.0f64, 12.0f64));
    }
    let mut before: PlanExample = zeroed::<PlanExample>();
    if !begin_example(&raw mut before, dc, r, box_) {
        return;
    }
    let mut d: Draw = Draw { dc: dc, ..zeroed() };
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let wall: *mut Json = at(walls, i);
                if here(wall) {
                    segment(
                        &raw mut d,
                        pt(wall, c"a".as_ptr().cast_mut()),
                        pt(wall, c"b".as_ptr().cast_mut()),
                        ((((194u8 as i32) | (((194u8 as u16) as i32) << 8)) as u32)
                            | ((194u8 as u32) << 16)),
                        clamp(
                            round(num(wall, c"thickness".as_ptr().cast_mut()) * tool_zoom()),
                            1.0f64,
                            12.0f64,
                        ) as i32,
                    );
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(runs) {
            run_plan(&raw mut d, at(runs, i), 0, false);
            i += 1;
        }
    }
    end_example(before, dc);
}

unsafe fn connection_plan(d: *mut Draw, o: *mut Json) {
    let mut q: [V; 25] = [zeroed::<V>(); 25];
    let n: i32 = wire_curve(plan(), o, &raw mut q as *mut V, true);
    if n < 2 {
        return;
    }
    let cfg: *mut Json = get(settings(plan()), c"electrical".as_ptr().cast_mut());
    let ink: u32 = rgb(color(
        text(cfg, c"lineColor".as_ptr().cast_mut()),
        3815218u32,
    ));
    if !(*d).writer.is_null() {
        dxf_path(
            (*d).writer,
            &raw mut q as *mut V,
            n,
            false,
            ink,
            4294967295u32,
            1.0f64,
            if (is(
                cfg,
                c"lineStyle".as_ptr().cast_mut(),
                c"solid".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                0
            } else {
                (if (is(
                    cfg,
                    c"lineStyle".as_ptr().cast_mut(),
                    c"dotted".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    2
                } else {
                    1
                })
            },
        );
    } else if (*d).dc.is_null()
        || ((*d).selected as i32) != 0
        || ((*d).measuring as i32) != 0
        || (is(
            cfg,
            c"lineStyle".as_ptr().cast_mut(),
            c"solid".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        path(d, &raw mut q as *mut V, n, false, ink, 4294967295u32, 1);
    } else {
        let pen: *mut c_void = CreatePen(
            if (is(
                cfg,
                c"lineStyle".as_ptr().cast_mut(),
                c"dotted".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                2
            } else {
                1
            },
            1,
            display_color(d, ink),
        );
        let old: *mut c_void = SelectObject((*d).dc, pen);
        let mut pts: [tagPOINT; 25] = [zeroed::<tagPOINT>(); 25];
        {
            let mut i: i32 = 0;
            while i < n {
                (*(&raw mut pts as *mut tagPOINT).offset(i as isize)) =
                    pixel(*(&raw mut q as *mut V).offset(i as isize));
                i += 1;
            }
        }
        let bk: i32 = SetBkMode((*d).dc, 1);
        Polyline((*d).dc, &raw mut pts as *mut tagPOINT, n);
        SetBkMode((*d).dc, bk);
        SelectObject((*d).dc, old);
        DeleteObject(pen);
    }
    if !(*d).dc.is_null()
        && (option(cfg, c"showLabels".as_ptr().cast_mut(), true) as i32) != 0
        && (*text(o, c"label".as_ptr().cast_mut()) as i32) != 0
        && wire_curve(plan(), o, &raw mut q as *mut V, false) == 25
    {
        caption(
            d,
            *(&raw mut q as *mut V).offset(12isize),
            text(o, c"label".as_ptr().cast_mut()),
            clamp(4.5f64 * tool_zoom(), 9.0f64, 128.0f64) as i32,
            ink,
        );
    }
}

unsafe fn circuit_overlay(d: *mut Draw) {
    let mut targets: *mut *mut Json = null_mut::<*mut Json>();
    let n: i32 = circuit_targets(plan(), app.sel, &raw mut targets);
    let wire: bool = !get(app.sel, c"from".as_ptr().cast_mut()).is_null()
        && !get(app.sel, c"to".as_ptr().cast_mut()).is_null();
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let o: *mut Json = *targets.offset(i as isize);
                if !object_visible(plan(), o, default_layer(o), false) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let pos: V = device_anchor(o);
                let radius: f64 = wire_radius(o) + 2.5f64 / fmax(tool_zoom(), 0.05f64);
                if wire {
                    disk_plan(d, pos, radius, palette.line, 4294967295u32, 2);
                } else {
                    let a: tagPOINT = pixel(sub(pos, v(radius, radius)));
                    let b: tagPOINT = pixel(add(pos, v(radius, radius)));
                    let pen: *mut c_void = CreatePen(
                        1,
                        1,
                        display_color(
                            d,
                            ((((217u8 as i32) | (((119u8 as u16) as i32) << 8)) as u32)
                                | ((6u8 as u32) << 16)),
                        ),
                    );
                    let old: *mut c_void = SelectObject((*d).dc, pen);
                    let brush: *mut c_void = SelectObject((*d).dc, GetStockObject(5));
                    let bk: i32 = SetBkMode((*d).dc, 1);
                    Ellipse((*d).dc, a.x, a.y, b.x, b.y);
                    SetBkMode((*d).dc, bk);
                    SelectObject((*d).dc, brush);
                    SelectObject((*d).dc, old);
                    DeleteObject(pen);
                }
            }
            i += 1;
        }
    }
    free(targets as *mut c_void);
}

unsafe fn beam_plan(d: *mut Draw, o: *mut Json, preview: bool) {
    if length(vec(o)) < 0.5f64 {
        return;
    }
    let a: V = pt(o, c"a".as_ptr().cast_mut());
    let b: V = pt(o, c"b".as_ptr().cast_mut());
    let u: V = unit(vec(o));
    let n: V = mul(perp(u), num(o, c"width".as_ptr().cast_mut()) * 0.5f64);
    let mut q: [V; 4] = [add(a, n), add(b, n), sub(b, n), sub(a, n)];
    let col: u32 = (if (preview as i32) != 0 {
        palette.line
    } else {
        ((((125u8 as i32) | (((89u8 as u16) as i32) << 8)) as u32) | ((58u8 as u32) << 16))
    });
    if (*d).dc.is_null() {
        path(d, &raw mut q as *mut V, 4, true, col, col, 1);
    } else {
        {
            let mut j: i32 = 0;
            while j < 4 {
                dashed(
                    d,
                    *(&raw mut q as *mut V).offset(j as isize),
                    *(&raw mut q as *mut V).offset(((j + 1) % 4) as isize),
                    col,
                );
                j += 1;
            }
        }
        let mut angle: f64 = atan2(u.y, u.x);
        if angle > 3.141592653589793f64 / 2.0f64 || angle < (-3.141592653589793f64) / 2.0f64 {
            angle += 3.141592653589793f64;
        }
        let mut title: [i8; 256] = [0; 256];
        beam_label(o, true, &raw mut title as *mut i8);
        let pos: V = add(
            mul(add(a, b), 0.5f64),
            mul(
                v(sin(angle), -cos(angle)),
                num(o, c"width".as_ptr().cast_mut()) * 0.5f64 + 5.0f64,
            ),
        );
        rotated_caption(
            d,
            pos,
            &raw mut title as *mut i8,
            px(clamp(6.0f64 * tool_zoom(), 8.0f64, 60.0f64)),
            col,
            angle,
        );
    }
}

unsafe extern "C" fn compare_intersections(a: *mut c_void, b: *mut c_void) -> i32 {
    let diff: f64 = (*(a as *mut f64)) - (*(b as *mut f64));
    return (((diff > 0.0f64) as i32) - ((diff < 0.0f64) as i32));
}

unsafe fn draw_cad_hatch(d: *mut Draw, e: *mut ImportElement, ink: u32) {
    if !(*d).sample.is_null() {
        setbool((*d).sample, c"hatch".as_ptr().cast_mut(), true);
    }
    if !(*d).writer.is_null() {
        dxf_pattern(
            (*d).writer,
            (*e).points,
            (*e).n,
            ink,
            (*e).angle,
            (*e).spacing,
            false,
        );
        return;
    }
    if ((*d).dc.is_null() || ((*d).measuring as i32) != 0 || (*e).n < 3) {
        path(d, (*e).points, (*e).n, true, ink, 4294967295u32, 1);
        return;
    }
    let axis: V = rotate(v(1.0f64, 0.0f64), (*e).angle);
    let normal: V = perp(axis);
    let mut lo: f64 = dot(*(*e).points.offset(0isize), normal);
    let mut hi: f64 = lo;
    {
        let mut i: i32 = 1;
        while i < (*e).n {
            {
                let y: f64 = dot(*(*e).points.offset(i as isize), normal);
                lo = fmin(lo, y);
                hi = fmax(hi, y);
            }
            i += 1;
        }
    }
    let limit: i32 = fmin(8192.0f64, ((*d).hatch_budget / (*e).n) as f64) as i32;
    if limit == 0 {
        path(d, (*e).points, (*e).n, true, ink, 4294967295u32, 1);
        return;
    }
    let step: f64 = fmax(
        fmax(1.0f64 / fmax(0.001f64, tool_zoom()), (*e).spacing),
        (hi - lo) / (limit as f64),
    );
    let start: f64 = ceil(lo / step) * step;
    let cuts: *mut f64 =
        (resize(null_mut::<c_void>(), (((*e).n as usize) * size_of::<f64>())) as *mut f64);
    {
        let mut k: i32 = 0;
        'cycle2: while k < limit {
            {
                let y: f64 = start + (k as f64) * step;
                if y >= hi {
                    break 'cycle2;
                }
                (*d).hatch_budget -= (*e).n;
                let mut count0: i32 = 0;
                {
                    let mut i: i32 = 0;
                    let mut j: i32 = (*e).n - 1;
                    'cycle3: while i < (*e).n {
                        {
                            let a: V = *(*e).points.offset(i as isize);
                            let b: V = *(*e).points.offset(j as isize);
                            let a0: f64 = dot(a, normal);
                            let b0: f64 = dot(b, normal);
                            if (((a0 <= y) as i32) == ((b0 <= y) as i32)) {
                                {
                                    j = {
                                        let place = &raw mut i;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    };
                                    continue 'cycle3;
                                }
                            }
                            (*cuts.offset({
                                let place = &raw mut count0;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) =
                                dot(a, axis) + ((y - a0) / (b0 - a0)) * dot(sub(b, a), axis);
                        }
                        j = {
                            let place = &raw mut i;
                            let old = *place;
                            *place += 1;
                            old
                        };
                    }
                }
                qsort(
                    cuts as *mut c_void,
                    count0 as usize,
                    size_of::<f64>(),
                    compare_intersections as *mut c_void,
                );
                let origin: V = mul(normal, y);
                {
                    let mut i: i32 = 1;
                    while i < count0 {
                        segment(
                            d,
                            add(origin, mul(axis, *cuts.offset((i - 1) as isize))),
                            add(origin, mul(axis, *cuts.offset(i as isize))),
                            ink,
                            1,
                        );
                        i += 2;
                    }
                }
            }
            k += 1;
        }
    }
    free(cuts as *mut c_void);
}

unsafe extern "C" fn imported_primitive(ctx: *mut c_void, e: *mut ImportElement) -> bool {
    let d: *mut Draw = ctx as *mut Draw;
    if !(*d).writer.is_null() {
        return dxf_primitive((*d).writer, e);
    }
    if !(*d).samples.is_null() && !(*e).mapped.is_null() && (*(*e).mapped as i32) != 0 {
        (*d).sample = ensure((*d).samples, (*e).mapped, OBJECT);
    }
    if (*d).dc.is_null() && !(*d).measuring && (layer_locked((*e).mapped) as i32) != 0 {
        return true;
    }
    let ink: u32 = rgb(cad_paper_color(
        (*e).color,
        (*e).fill,
        flag((*e).owner, c"mono".as_ptr().cast_mut()),
    ));
    let style: *mut i8 = (*e).dash;
    let weight: i32 = clamp(round((*e).weight / 25.0f64), 1.0f64, 3.0f64) as i32;
    let saved: i32 = (*d).dash;
    (*d).dash = if ((*e).fill as i32) != 0 {
        0
    } else {
        (if strcmp(style, c"dashed".as_ptr().cast_mut()) == 0 {
            1
        } else {
            (if strcmp(style, c"dot".as_ptr().cast_mut()) == 0 {
                2
            } else {
                (if strcmp(style, c"center".as_ptr().cast_mut()) == 0 {
                    3
                } else {
                    (if strcmp(style, c"hidden".as_ptr().cast_mut()) == 0 {
                        4
                    } else {
                        0
                    })
                })
            })
        })
    };
    'cases1: {
        match (*e).kind {
            IMPORT_PATH => {
                if (*e).hatch {
                    draw_cad_hatch(d, e, ink);
                } else {
                    path(
                        d,
                        (*e).points,
                        (*e).n,
                        ((*e).closed as i32) != 0 || ((*e).fill as i32) != 0,
                        if ((*e).fill as i32) != 0 {
                            4294967295u32
                        } else {
                            ink
                        },
                        if ((*e).fill as i32) != 0 {
                            ink
                        } else {
                            4294967295u32
                        },
                        weight,
                    );
                }
            }
            IMPORT_CIRCLE | IMPORT_ARC => {
                let full: bool = (*e).kind == IMPORT_CIRCLE;
                let mut q: [V; 257] = [zeroed::<V>(); 257];
                let sweep: f64 = if (full as i32) != 0 {
                    (2.0f64 * 3.141592653589793f64)
                } else {
                    (*e).sweep
                };
                let mut n: i32 = clamp(
                    ceil(fabs(sweep) * sqrt((*e).radius * app.zoom * 0.5f64)),
                    (if (full as i32) != 0 { 24 } else { 4 }) as f64,
                    256.0f64,
                ) as i32;
                if full {
                    n = (n + 3) & (!3);
                }
                {
                    let mut i: i32 = 0;
                    while i <= n {
                        (*(&raw mut q as *mut V).offset(i as isize)) = add(
                            (*e).anchor,
                            rotate(
                                v((*e).radius, 0.0f64),
                                (*e).angle + (sweep * (i as f64)) / (n as f64),
                            ),
                        );
                        i += 1;
                    }
                }
                path(
                    d,
                    &raw mut q as *mut V,
                    if (full as i32) != 0 { n } else { (n + 1) },
                    full,
                    if ((*e).fill as i32) != 0 {
                        4294967295u32
                    } else {
                        ink
                    },
                    if ((*e).fill as i32) != 0 {
                        ink
                    } else {
                        4294967295u32
                    },
                    weight,
                );
                break 'cases1;
            }
            IMPORT_LABEL => {
                let height: f64 = (*e).height / 0.72f64;
                if (height * tool_zoom() < 2.5f64 && !app.printing) || height <= 0.0f64 {
                    break 'cases1;
                }
                let align: u32 = (if (is(
                    (*e).source,
                    c"ha".as_ptr().cast_mut(),
                    c"c".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    6
                } else {
                    (if (is(
                        (*e).source,
                        c"ha".as_ptr().cast_mut(),
                        c"r".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        2
                    } else {
                        0
                    })
                }) as u32;
                let offset: f64 = if (is(
                    (*e).source,
                    c"va".as_ptr().cast_mut(),
                    c"t".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    0.5f64
                } else {
                    (if (is(
                        (*e).source,
                        c"va".as_ptr().cast_mut(),
                        c"m".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        0.0f64
                    } else {
                        (-0.5f64)
                    })
                };
                let mut t: *mut i8 = text((*e).source, c"s".as_ptr().cast_mut());
                let size: i32 = clamp(round(height * tool_zoom()), 1.0f64, 4096.0f64) as i32;
                {
                    let mut line: i32 = 0;
                    while ((*t as i32) != 0 && line < 512) {
                        {
                            let n: usize = strcspn(t, c"\r\n".as_ptr().cast_mut());
                            let mut label: [i8; 1024] = [0; 1024];
                            let mut bytes: usize = if n >= size_of::<[i8; 1024]>() {
                                (size_of::<[i8; 1024]>() - 1usize)
                            } else {
                                n
                            };
                            while bytes != 0 && ((*t.offset(bytes as isize) as i32) & 192) == 128 {
                                bytes -= 1;
                            }
                            memcpy(
                                (&raw mut label as *mut i8) as *mut c_void,
                                t as *mut c_void,
                                bytes,
                            );
                            (*(&raw mut label as *mut i8).offset(bytes as isize)) = 0 as i8;
                            let pos: V = add(
                                (*e).anchor,
                                rotate(
                                    v(0.0f64, ((line as f64) * 1.2f64 + offset) * height),
                                    (*e).angle,
                                ),
                            );
                            aligned_caption(
                                d,
                                pos,
                                &raw mut label as *mut i8,
                                size,
                                ink,
                                (*e).angle,
                                false,
                                false,
                                false,
                                align,
                            );
                            {
                                let place = &raw mut t;
                                *place = (*place).offset(n as isize);
                                *place
                            };
                            if (*t as i32) == 13 {
                                t = t.add(1);
                            }
                            if (*t as i32) == 10 {
                                t = t.add(1);
                            }
                        }
                        line += 1;
                    }
                }
                break 'cases1;
            }
            IMPORT_POINT => {
                disk_plan(d, (*e).anchor, (*e).radius, ink, ink, 1);
            }
            _ => {}
        }
    }
    (*d).dash = saved;
    return true;
}

unsafe fn draw_import(d: *mut Draw, o: *mut Json, remaining: *mut i32) -> bool {
    let complete: bool = visit_import(
        plan(),
        o,
        true,
        remaining,
        imported_primitive as *mut c_void,
        d as *mut c_void,
    );
    let mut q: [V; 4] = [zeroed::<V>(); 4];
    if !(*d).dc.is_null()
        && ((*d).selected as i32) != 0
        && (import_outline(plan(), o, &raw mut q as *mut V) as i32) != 0
    {
        let selected0: bool = (*d).selected;
        (*d).selected = false;
        (*d).dash = 1;
        path(
            d,
            &raw mut q as *mut V,
            4,
            true,
            palette.line,
            4294967295u32,
            1,
        );
        (*d).dash = 0;
        (*d).selected = selected0;
    }
    return complete;
}

unsafe fn linework(d: *mut Draw) {
    let nums: *mut Json = note_numbers(plan());
    let mut remaining: i32 = IMPORT_DRAW_LIMIT;
    let imports: *mut Json = get(plan(), c"cadImports".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(imports) {
            {
                let o: *mut Json = at(imports, i);
                if !here(o) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                owner(d, o);
                if !draw_import(
                    d,
                    o,
                    (if (app.printing as i32) != 0 {
                        null_mut::<i32>()
                    } else {
                        (&raw mut remaining)
                    }),
                ) {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    let blocks: *mut Json = get(plan(), c"cadBlocks".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        while k < count(blocks) {
            {
                let b: *mut Json = at(blocks, k);
                if (here(b) as i32) != 0
                    && (object_visible(
                        plan(),
                        b,
                        if (*text(b, c"layer".as_ptr().cast_mut()) as i32) != 0 {
                            text(b, c"layer".as_ptr().cast_mut())
                        } else {
                            c"cad".as_ptr().cast_mut()
                        },
                        false,
                    ) as i32)
                        != 0
                {
                    owner(d, b);
                    let preview: *mut Json = if !(*d).dc.is_null() && !app.printing {
                        cad_stretch_preview(b)
                    } else {
                        null_mut::<Json>()
                    };
                    draw_block(d, if !preview.is_null() { preview } else { b });
                    drop(preview);
                }
            }
            k += 1;
        }
    }
    {
        let mut j: i32 = 0;
        'cycle3: while j < app.faces.n {
            {
                let t: *mut Json = (*app.faces.room.offset(j as isize)).tag;
                if !is_platform(plan(), t)
                    || !object_visible(plan(), t, c"decks".as_ptr().cast_mut(), false)
                {
                    {
                        j += 1;
                        continue 'cycle3;
                    }
                }
                owner(d, t);
                deck_plan(d, deck_layout(plan(), t, &raw mut app.faces, j));
            }
            j += 1;
        }
    }
    let mut sets: [*mut i8; 9] = [
        c"decks".as_ptr().cast_mut(),
        c"roofPlanes".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"mepRuns".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
        c"wires".as_ptr().cast_mut(),
        c"cadShapes".as_ptr().cast_mut(),
        c"dimensions".as_ptr().cast_mut(),
        c"annotations".as_ptr().cast_mut(),
    ];
    let mut layers: [*mut i8; 9] = [
        c"decks".as_ptr().cast_mut(),
        c"roof".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"plumbing".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
        c"electrical-wiring".as_ptr().cast_mut(),
        c"cad".as_ptr().cast_mut(),
        c"dimensions".as_ptr().cast_mut(),
        c"text".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        'cycle4: while (k < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
            {
                let arr: *mut Json =
                    get(plan(), *(&raw mut sets as *mut *mut i8).offset(k as isize));
                if k == 4 {
                    below_stairs(d, arr);
                }
                if k == 1 {
                    roof_plan(d, arr);
                    {
                        k += 1;
                        continue 'cycle4;
                    }
                }
                if k == 3 {
                    let tees: *mut u8 = if !(*d).dc.is_null() {
                        run_junctions(plan(), level_id())
                    } else {
                        null_mut::<u8>()
                    };
                    {
                        let mut group: i32 = 0;
                        while group < 2 {
                            {
                                {
                                    let mut i: i32 = 0;
                                    'cycle6: while i < count(arr) {
                                        {
                                            let o: *mut Json = at(arr, i);
                                            let info: *mut Json = run_info(o);
                                            if !here(o)
                                                || (is(
                                                    info,
                                                    c"family".as_ptr().cast_mut(),
                                                    c"pipe".as_ptr().cast_mut(),
                                                )
                                                    as i32)
                                                    != group
                                                || !object_visible(
                                                    plan(),
                                                    o,
                                                    text(info, c"layer".as_ptr().cast_mut()),
                                                    false,
                                                )
                                            {
                                                {
                                                    i += 1;
                                                    continue 'cycle6;
                                                }
                                            }
                                            owner(d, o);
                                            run_plan(
                                                d,
                                                o,
                                                if !tees.is_null() {
                                                    (*tees.offset(i as isize) as i32)
                                                } else {
                                                    0
                                                },
                                                false,
                                            );
                                        }
                                        i += 1;
                                    }
                                }
                            }
                            group += 1;
                        }
                    }
                    free(tees as *mut c_void);
                    {
                        k += 1;
                        continue 'cycle4;
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle7: while i < count(arr) {
                        {
                            let o: *mut Json = at(arr, i);
                            if !here(o)
                                && !(k == 8
                                    && (is(
                                        o,
                                        c"kind".as_ptr().cast_mut(),
                                        c"north".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0)
                            {
                                {
                                    i += 1;
                                    continue 'cycle7;
                                }
                            }
                            let layer: *mut i8 =
                                if (*text(o, c"layer".as_ptr().cast_mut()) as i32) != 0 {
                                    text(o, c"layer".as_ptr().cast_mut())
                                } else {
                                    (if !get(o, c"dxfLayer".as_ptr().cast_mut()).is_null() {
                                        c"cad-import".as_ptr().cast_mut()
                                    } else {
                                        (if k == 8 {
                                            note_layer(o)
                                        } else {
                                            (if k == 7 {
                                                dim_layer(plan(), o)
                                            } else {
                                                (if k == 6
                                                    && (flag(o, c"construction".as_ptr().cast_mut())
                                                        as i32)
                                                        != 0
                                                {
                                                    c"cad-construction".as_ptr().cast_mut()
                                                } else {
                                                    (*(&raw mut layers as *mut *mut i8)
                                                        .offset(k as isize))
                                                })
                                            })
                                        })
                                    })
                                };
                            if !object_visible(plan(), o, layer, false) {
                                {
                                    i += 1;
                                    continue 'cycle7;
                                }
                            }
                            owner_layer(d, o, layer);
                            if k == 0 {
                                deck_plan(d, deck_layout(plan(), o, null_mut::<Faces>(), -1i32));
                                {
                                    i += 1;
                                    continue 'cycle7;
                                }
                            }
                            if k == 2 {
                                beam_plan(d, o, false);
                            } else if k == 4 {
                                stair_plan(d, o, false);
                            } else if k == 5 {
                                connection_plan(d, o);
                            } else if k == 7 {
                                dim_plan(d, o, false);
                            } else {
                                let preview: *mut Json = if !(*d).dc.is_null() && !app.printing {
                                    cad_stretch_preview(o)
                                } else {
                                    null_mut::<Json>()
                                };
                                if k == 8 {
                                    annotation_plan(
                                        d,
                                        if !preview.is_null() { preview } else { o },
                                        nums,
                                    );
                                } else {
                                    shape(d, if !preview.is_null() { preview } else { o });
                                }
                                drop(preview);
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    drop(nums);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Contours {
    pub draw: *mut Draw,
    pub terrain: *mut Json,
    pub labels: [V; 128],
    pub count: i32,
}
unsafe extern "C" fn contour_line(ctx: *mut c_void, pts: *mut V, n: i32, z: f64, primary: bool) {
    let c: *mut Contours = ctx as *mut Contours;
    let d: *mut Draw = (*c).draw;
    let t: *mut Json = (*c).terrain;
    let mut ink: u32 = (if (primary as i32) != 0 {
        ((((125u8 as i32) | (((114u8 as u16) as i32) << 8)) as u32) | ((78u8 as u32) << 16))
    } else {
        ((((179u8 as i32) | (((171u8 as u16) as i32) << 8)) as u32) | ((149u8 as u32) << 16))
    });
    {
        let mut i: i32 = 0;
        while i < n - 1 {
            path(
                d,
                pts.offset(i as isize),
                if n - i < 4096 { (n - i) } else { 4096 },
                false,
                ink,
                4294967295u32,
                if (primary as i32) != 0 { 2 } else { 1 },
            );
            i += 4095;
        }
    }
    let show: bool = (if (primary as i32) != 0 {
        (option(t, c"labelContours".as_ptr().cast_mut(), true) as i32)
    } else {
        (flag(t, c"labelSecondary".as_ptr().cast_mut()) as i32)
    }) != 0;
    if (!show || (*c).count >= ((size_of::<[V; 128]>() / size_of::<V>()) as i32)) {
        return;
    }
    let mut length0: f64 = 0.0f64;
    {
        let mut i: i32 = 1;
        while i < n {
            length0 += dist(*pts.offset((i - 1) as isize), *pts.offset(i as isize));
            i += 1;
        }
    }
    let pxs: f64 = 1.0f64 / fmax(0.02f64, tool_zoom());
    let size: f64 = fmax(
        7.0f64,
        (if (primary as i32) != 0 {
            9.0f64
        } else {
            7.5f64
        }) * pxs,
    );
    if length0 < size * 6.0f64 {
        return;
    }
    let labels: i32 = clamp(
        floor(length0 / fmax(480.0f64, 260.0f64 * pxs)),
        1.0f64,
        2048.0f64,
    ) as i32;
    let mut label: [i8; 64] = [0; 64];
    contour_label(&raw mut label as *mut i8, t, units(plan()), z);
    if (z < (-1e-06f64) && (flag(t, c"highlightNegative".as_ptr().cast_mut()) as i32) != 0) {
        ink = ((((211u8 as i32) | (((47u8 as u16) as i32) << 8)) as u32) | ((47u8 as u32) << 16));
    }
    let mut start: f64 = 0.0f64;
    let mut j: i32 = 1;
    {
        let mut k: i32 = 0;
        'cycle3: while (k < labels
            && (*c).count < ((size_of::<[V; 128]>() / size_of::<V>()) as i32))
        {
            {
                let wanted: f64 = (length0 * ((k as f64) + 0.5f64)) / (labels as f64);
                while (j < n - 1
                    && start + dist(*pts.offset((j - 1) as isize), *pts.offset(j as isize))
                        < wanted)
                {
                    start += dist(*pts.offset((j - 1) as isize), *pts.offset(j as isize));
                    j += 1;
                }
                let mut u: V = unit(sub(*pts.offset(j as isize), *pts.offset((j - 1) as isize)));
                let mid: V = add(*pts.offset((j - 1) as isize), mul(u, wanted - start));
                let p: V = screen(mid);
                if (p.x < 24.0f64
                    || p.y < 12.0f64
                    || p.x > ((app.width - 24) as f64)
                    || p.y > ((app.height - 12) as f64))
                {
                    {
                        k += 1;
                        continue 'cycle3;
                    }
                }
                let mut clear: bool = true;
                {
                    let mut i: i32 = 0;
                    'cycle5: while i < (*c).count {
                        if (dist(*(&raw mut (*c).labels as *mut V).offset(i as isize), p)
                            < ((if (primary as i32) != 0 { 70 } else { 52 }) as f64))
                        {
                            clear = false;
                            break 'cycle5;
                        }
                        i += 1;
                    }
                }
                if !clear {
                    {
                        k += 1;
                        continue 'cycle3;
                    }
                }
                (*(&raw mut (*c).labels as *mut V).offset({
                    let place = &raw mut (*c).count;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = p;
                if u.x < 0.0f64 {
                    u = mul(u, -1i32 as f64);
                }
                rotated_caption(
                    d,
                    mid,
                    &raw mut label as *mut i8,
                    clamp(round(size * tool_zoom()), 8.0f64, 96.0f64) as i32,
                    ink,
                    atan2(u.y, u.x),
                );
            }
            k += 1;
        }
    }
}

unsafe fn hatch_polygon(d: *mut Draw, vertices: *mut V, n: i32, pattern: i32, c: u32) {
    if !(*d).sample.is_null() {
        setbool((*d).sample, c"hatch".as_ptr().cast_mut(), true);
        return;
    }
    if n < 3 || (*d).dc.is_null() {
        return;
    }
    if !(*d).writer.is_null() {
        let angle: f64 = if pattern == 4 || pattern == 0 {
            0.0f64
        } else {
            (if pattern == 1 {
                (3.141592653589793f64 / 2.0f64)
            } else {
                (if pattern == 2 {
                    (3.141592653589793f64 * 0.25f64)
                } else {
                    ((-3.141592653589793f64) * 0.25f64)
                })
            })
        };
        dxf_pattern(
            (*d).writer,
            vertices,
            n,
            c,
            angle,
            8.0f64 / tool_zoom(),
            pattern == 5 || pattern == 4,
        );
        return;
    }
    let mut small: [tagPOINT; 96] = [zeroed::<tagPOINT>(); 96];
    let p: *mut tagPOINT =
        ((if (n <= ((size_of::<[tagPOINT; 96]>() / size_of::<tagPOINT>()) as i32)) {
            ((&raw mut small as *mut tagPOINT) as *mut c_void)
        } else {
            resize(null_mut::<c_void>(), ((n as usize) * size_of::<tagPOINT>()))
        }) as *mut tagPOINT);
    {
        let mut j: i32 = 0;
        while j < n {
            (*p.offset(j as isize)) = pixel(*vertices.offset(j as isize));
            j += 1;
        }
    }
    let brush: *mut c_void = CreateHatchBrush(pattern, display_color(d, c));
    let old: *mut c_void = SelectObject((*d).dc, brush);
    let pen: *mut c_void = SelectObject((*d).dc, GetStockObject(8));
    Polygon((*d).dc, p, n);
    SelectObject((*d).dc, old);
    SelectObject((*d).dc, pen);
    DeleteObject(brush);
    if p != (&raw mut small as *mut tagPOINT) {
        free(p as *mut c_void);
    }
}

unsafe fn elevation_mark(d: *mut Draw, p: V, radius: f64, c: u32, reference: bool) {
    let mut ring: [V; 16] = [zeroed::<V>(); 16];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[V; 16]>() / size_of::<V>()) as i32)) {
            (*(&raw mut ring as *mut V).offset(i as isize)) = add(
                p,
                rotate(
                    v(radius, 0.0f64),
                    ((2.0f64 * 3.141592653589793f64 * (i as f64))
                        / (((size_of::<[V; 16]>() / size_of::<V>()) as i32) as f64)),
                ),
            );
            i += 1;
        }
    }
    path(
        d,
        &raw mut ring as *mut V,
        ((size_of::<[V; 16]>() / size_of::<V>()) as i32),
        true,
        c,
        if (reference as i32) != 0 {
            4294967295u32
        } else {
            palette.background
        },
        if (reference as i32) != 0 { 2 } else { 1 },
    );
    let u: V = v(radius * 1.7f64, 0.0f64);
    segment(d, sub(p, u), add(p, u), c, 1);
    segment(d, sub(p, perp(u)), add(p, perp(u)), c, 1);
}

unsafe fn modifier_plan(d: *mut Draw, o: *mut Json, q: *mut V, n: i32) {
    if n < 3 {
        return;
    }
    let hole: bool = is(o, c"kind".as_ptr().cast_mut(), c"hole".as_ptr().cast_mut());
    let flat: bool = is(o, c"kind".as_ptr().cast_mut(), c"flat".as_ptr().cast_mut());
    let hill: bool = is(o, c"kind".as_ptr().cast_mut(), c"hill".as_ptr().cast_mut());
    let valley: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"valley".as_ptr().cast_mut(),
    );
    let col: u32 = rgb(9069104u32);
    let center: V = if !get(o, c"c".as_ptr().cast_mut()).is_null() {
        pt(o, c"c".as_ptr().cast_mut())
    } else {
        polygon_label(q, n, ring_area(q, n))
    };
    let dash: i32 = (*d).dash;
    (*d).dash = if (hole as i32) != 0 { 0 } else { 4 };
    path(
        d,
        q,
        n,
        true,
        col,
        blend_color(
            palette.background,
            col,
            if (hole as i32) != 0 { 0.1f64 } else { 0.06f64 },
        ),
        1,
    );
    (*d).dash = dash;
    if hole {
        hatch_polygon(d, q, n, 3, blend_color(palette.background, col, 0.4f64));
    } else if ((hill as i32) != 0 || (valley as i32) != 0) && !(*d).dc.is_null() {
        {
            let mut i: i32 = 0;
            while i < 2 {
                {
                    let scale: f64 = if i != 0 { 0.5f64 } else { 0.66f64 };
                    {
                        let mut j: i32 = 0;
                        while j < n {
                            (*q.offset(j as isize)) =
                                add(center, mul(sub(*q.offset(j as isize), center), scale));
                            j += 1;
                        }
                    }
                    path(d, q, n, true, col, 4294967295u32, 1);
                }
                i += 1;
            }
        }
    }
    let mut z: [i8; 64] = [0; 64];
    let mut label: [i8; 100] = [0; 100];
    if !hole
        && (!flat
            || (!get(o, c"elevation".as_ptr().cast_mut()).is_null()
                && (*get(o, c"elevation".as_ptr().cast_mut())).kind == NUMBER))
    {
        plan_length(
            &raw mut z as *mut i8,
            if (flat as i32) != 0 {
                num(o, c"elevation".as_ptr().cast_mut())
            } else {
                fabs(num(o, c"height".as_ptr().cast_mut()))
            },
            plan(),
        );
    }
    let name: *mut i8 = if (hole as i32) != 0 {
        c"Terrain Hole".as_ptr().cast_mut()
    } else {
        (if (flat as i32) != 0 {
            c"Flat".as_ptr().cast_mut()
        } else {
            (if (hill as i32) != 0 {
                c"Hill".as_ptr().cast_mut()
            } else {
                (if (valley as i32) != 0 {
                    c"Valley".as_ptr().cast_mut()
                } else {
                    (if (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"raised".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        c"Raised".as_ptr().cast_mut()
                    } else {
                        c"Lowered".as_ptr().cast_mut()
                    })
                })
            })
        })
    };
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 100]>(),
        c"%s%s%s%s".as_ptr().cast_mut(),
        name,
        if (*(&raw mut z as *mut i8) as i32) != 0 {
            c" ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        if (flat as i32) != 0 || (hole as i32) != 0 {
            c"".as_ptr().cast_mut()
        } else {
            (if (hill as i32) != 0
                || (is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"raised".as_ptr().cast_mut(),
                ) as i32)
                    != 0
            {
                c"+".as_ptr().cast_mut()
            } else {
                c"-".as_ptr().cast_mut()
            })
        },
        &raw mut z as *mut i8,
    );
    styled_caption(
        d,
        center,
        &raw mut label as *mut i8,
        px(clamp(6.0f64 * tool_zoom(), 10.0f64, 96.0f64)),
        col,
        0.0f64,
        false,
        true,
        true,
    );
}

unsafe fn terrain_plan(d: *mut Draw, t: *mut Json) {
    if t.is_null() || (*t).kind != OBJECT {
        return;
    }
    let per: *mut Json = get(t, c"perimeter".as_ptr().cast_mut());
    let b: Bounds = site_perimeter_bounds(plan());
    let mut c: u32 = rgb(color(text(t, c"lineColor".as_ptr().cast_mut()), 6387527u32));
    let cleared: bool = flag(t, c"cleared".as_ptr().cast_mut());
    let mut box_: [V; 4] = [b.lo, v(b.hi.x, b.lo.y), b.hi, v(b.lo.x, b.hi.y)];
    let show: bool = object_visible(plan(), t, c"terrain".as_ptr().cast_mut(), false);
    if (show as i32) != 0 && (count(per) >= 3 || (b.valid as i32) != 0) {
        let q: *mut V = if count(per) >= 3 {
            points(per)
        } else {
            (&raw mut box_ as *mut V)
        };
        let n: i32 = if q == (&raw mut box_ as *mut V) {
            4
        } else {
            count(per)
        };
        owner(d, t);
        let dash: i32 = (*d).dash;
        (*d).dash = if (is(
            t,
            c"linePattern".as_ptr().cast_mut(),
            c"solid".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            0
        } else {
            (if (is(
                t,
                c"linePattern".as_ptr().cast_mut(),
                c"dashed".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                1
            } else {
                3
            })
        };
        let mut fill: u32 = 4294967295u32;
        if !(*d).dc.is_null() && (option(t, c"fill".as_ptr().cast_mut(), true) as i32) != 0 {
            fill = blend_color(
                palette.background,
                rgb(color(text(t, c"fillColor".as_ptr().cast_mut()), 6391611u32)),
                0.12f64,
            );
        }
        path(
            d,
            q,
            n,
            true,
            c,
            fill,
            clamp(
                number(t, c"lineWeight".as_ptr().cast_mut(), 2.0f64),
                1.0f64,
                12.0f64,
            ) as i32,
        );
        (*d).dash = dash;
        if flag(t, c"showLabel".as_ptr().cast_mut()) {
            let pos: V = add(
                b.lo,
                v(
                    24.0f64 + 12.0f64 / tool_zoom(),
                    24.0f64 + 12.0f64 / tool_zoom(),
                ),
            );
            caption(
                d,
                pos,
                if (*text(t, c"labelText".as_ptr().cast_mut()) as i32) != 0 {
                    text(t, c"labelText".as_ptr().cast_mut())
                } else {
                    c"Terrain".as_ptr().cast_mut()
                },
                13,
                c,
            );
        }
        if q != (&raw mut box_ as *mut V) {
            free(q as *mut c_void);
        }
    }
    if !cleared
        && !(*d).dc.is_null()
        && (option(t, c"showContours".as_ptr().cast_mut(), true) as i32) != 0
        && (visible(plan(), c"contours".as_ptr().cast_mut(), false) as i32) != 0
    {
        owner_layer(d, null_mut::<Json>(), c"contours".as_ptr().cast_mut());
        (*d).selected = false;
        let mut contours: Contours = Contours {
            draw: d,
            terrain: t,
            ..zeroed()
        };
        let field: *mut TerrainField = terrain_field(plan());
        let dash: i32 = (*d).dash;
        (*d).dash = 0;
        terrain_contours(
            field,
            t,
            units(plan()),
            contour_line as *mut c_void,
            &raw mut contours as *mut c_void,
        );
        (*d).dash = dash;
        terrain_free(field);
    }
    if !show {
        return;
    }
    let mut groups: [*mut i8; 3] = [
        c"modifiers".as_ptr().cast_mut(),
        c"lines".as_ptr().cast_mut(),
        c"breaks".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            {
                let list: *mut Json = get(t, *(&raw mut groups as *mut *mut i8).offset(k as isize));
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(list) {
                        {
                            let o: *mut Json = at(list, i);
                            if !object_visible(plan(), o, c"terrain".as_ptr().cast_mut(), false) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            owner(d, o);
                            let closed: bool =
                                k == 0 || (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0;
                            let pts: *mut Json = site_path(o, closed);
                            if !get(o, c"c".as_ptr().cast_mut()).is_null()
                                && num(o, c"r".as_ptr().cast_mut()) > 0.0f64
                            {
                                {
                                    let mut j: i32 = 0;
                                    while j < 48 {
                                        push(
                                            pts,
                                            point(add(
                                                pt(o, c"c".as_ptr().cast_mut()),
                                                rotate(
                                                    v(num(o, c"r".as_ptr().cast_mut()), 0.0f64),
                                                    (2.0f64 * 3.141592653589793f64 * (j as f64))
                                                        / 48.0f64,
                                                ),
                                            )),
                                        );
                                        j += 1;
                                    }
                                }
                            }
                            let q: *mut V = points(pts);
                            let n: i32 = count(pts);
                            let col: u32 = rgb(7031334u32);
                            if k == 0 {
                                modifier_plan(d, o, q, n);
                            } else if n >= 2 {
                                let total: f64 = site_path_length(pts, closed);
                                let dash: i32 = (*d).dash;
                                (*d).dash = if k == 2 { 2 } else { 3 };
                                path(
                                    d,
                                    q,
                                    n,
                                    closed,
                                    col,
                                    if (closed as i32) != 0 {
                                        blend_color(palette.background, col, 0.06f64)
                                    } else {
                                        4294967295u32
                                    },
                                    if k == 2 { 2 } else { 1 },
                                );
                                (*d).dash = dash;
                                if k == 1 {
                                    let mut dir: V = zeroed::<V>();
                                    let pos: V =
                                        site_path_at(pts, closed, total / 2.0f64, &raw mut dir);
                                    let mut label: [i8; 64] = [0; 64];
                                    plan_length(
                                        &raw mut label as *mut i8,
                                        num(o, c"z".as_ptr().cast_mut()),
                                        plan(),
                                    );
                                    if dir.x < 0.0f64 {
                                        dir = mul(dir, -1i32 as f64);
                                    }
                                    styled_caption(
                                        d,
                                        pos,
                                        &raw mut label as *mut i8,
                                        px(clamp(6.0f64 * tool_zoom(), 10.0f64, 96.0f64)),
                                        col,
                                        atan2(dir.y, dir.x),
                                        true,
                                        false,
                                        true,
                                    );
                                } else if !(*d).dc.is_null() {
                                    let m: i32 = clamp(
                                        floor(total / fmax(36.0f64, 30.0f64 / tool_zoom())),
                                        1.0f64,
                                        2048.0f64,
                                    ) as i32;
                                    {
                                        let mut j: i32 = 0;
                                        while j <= m {
                                            {
                                                let mut dir: V = zeroed::<V>();
                                                let pos: V = site_path_at(
                                                    pts,
                                                    false,
                                                    (total * (j as f64)) / (m as f64),
                                                    &raw mut dir,
                                                );
                                                let u: V = mul(perp(dir), 4.0f64 / tool_zoom());
                                                segment(d, sub(pos, u), add(pos, u), col, 1);
                                            }
                                            j += 1;
                                        }
                                    }
                                }
                            }
                            free(q as *mut c_void);
                            drop(pts);
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    let pts: *mut Json = get(t, c"points".as_ptr().cast_mut());
    c = rgb(7031334u32);
    {
        let mut i: i32 = 0;
        'cycle5: while i < count(pts) {
            {
                let sample: *mut Json = at(pts, i);
                let pos: V = pt(sample, c"p".as_ptr().cast_mut());
                if !(*d).dc.is_null() {
                    let screen0: V = screen(pos);
                    if (screen0.x < (-100i32 as f64)
                        || screen0.y < (-30i32 as f64)
                        || screen0.x > ((app.width + 100) as f64)
                        || screen0.y > ((app.height + 30) as f64))
                    {
                        {
                            i += 1;
                            continue 'cycle5;
                        }
                    }
                }
                owner(d, sample);
                let r: f64 = 5.0f64 / tool_zoom();
                elevation_mark(d, pos, r, c, false);
                if (count(pts) < 800 || ((*d).selected as i32) != 0 || tool_zoom() > 4.0f64) {
                    let mut s: [i8; 64] = [0; 64];
                    plan_length(
                        &raw mut s as *mut i8,
                        num(sample, c"z".as_ptr().cast_mut()),
                        plan(),
                    );
                    caption(
                        d,
                        add(pos, v(0.0f64, (-13i32 as f64) / tool_zoom())),
                        &raw mut s as *mut i8,
                        12,
                        c,
                    );
                }
            }
            i += 1;
        }
    }
    if !(*d).dc.is_null() && (selected(t) as i32) != 0 && !cleared && !app.printing {
        let field: *mut TerrainField = terrain_field(plan());
        let manual: bool =
            (get(t, c"refPoint".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
        if !field.is_null() || (manual as i32) != 0 {
            (*d).selected = false;
            let pos: V = if (manual as i32) != 0 {
                pt(t, c"refPoint".as_ptr().cast_mut())
            } else {
                (*field).reference
            };
            let r: f64 = 6.0f64 / tool_zoom();
            let ink: u32 = rgb(12730636u32);
            elevation_mark(d, pos, r, ink, true);
            styled_caption(
                d,
                add(pos, v(0.0f64, (-3.1f64) * r)),
                if (manual as i32) != 0 {
                    c"Reference Point".as_ptr().cast_mut()
                } else {
                    c"Reference Point (automatic)".as_ptr().cast_mut()
                },
                11,
                ink,
                0.0f64,
                false,
                false,
                true,
            );
        }
        terrain_free(field);
    }
}

unsafe fn parcel_clearance(q: *mut V, n: i32, pos: V) -> f64 {
    if !inside(pos, q, n) {
        return -(1e+300f64 as f32) as f64;
    }
    let mut best: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        while i < n {
            best = fmin(
                best,
                dist(
                    pos,
                    closest(
                        pos,
                        *q.offset(i as isize),
                        *q.offset(((i + 1) % n) as isize),
                    ),
                ),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < app.faces.n {
            {
                let r: *mut Room = app.faces.room.offset(i as isize);
                if !building_room(plan(), r) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if inside(pos, (*r).p, (*r).n) {
                    return -1i32 as f64;
                }
                {
                    let mut j: i32 = 0;
                    while j < (*r).n {
                        best = fmin(
                            best,
                            dist(
                                pos,
                                closest(
                                    pos,
                                    *(*r).p.offset(j as isize),
                                    *(*r).p.offset(((j + 1) % (*r).n) as isize),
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
    return best;
}

unsafe fn parcel_label(q: *mut V, n: i32, area: f64, size: f64) -> V {
    let mut center: V = polygon_label(q, n, area);
    let mut best: f64 = parcel_clearance(q, n, center);
    if best > 4.0f64 * size {
        return center;
    }
    let mut b: Bounds = zeroed::<Bounds>();
    {
        let mut j: i32 = 0;
        while j < n {
            include(&raw mut b, *q.offset(j as isize));
            j += 1;
        }
    }
    let step: V = mul(sub(b.hi, b.lo), 1.0f64 / 14.0f64);
    {
        let mut i: i32 = 1;
        while i < 14 {
            {
                let mut j: i32 = 1;
                while j < 14 {
                    {
                        let p: V = add(b.lo, v((i as f64) * step.x, (j as f64) * step.y));
                        let score: f64 = parcel_clearance(q, n, p);
                        if score > best + 1e-06f64 {
                            best = score;
                            center = p;
                        }
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }
    return center;
}

unsafe fn property_plan(d: *mut Draw, o: *mut Json) {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let n: i32 = count(pts);
    if n < 2 {
        return;
    }
    let closed: bool = (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0 && n >= 3;
    let q: *mut V = points(pts);
    let ink: u32 = rgb(9190186u32);
    let dash: i32 = (*d).dash;
    (*d).dash = 3;
    path(d, q, n, closed, ink, 4294967295u32, 2);
    (*d).dash = dash;
    let area: f64 = if (closed as i32) != 0 {
        ring_area(q, n)
    } else {
        0.0f64
    };
    let size: i32 = px(clamp(7.0f64 * tool_zoom(), 10.0f64, 96.0f64));
    let space: f64 = (size as f64) / tool_zoom();
    if (closed as i32) != 0 && num(o, c"setback".as_ptr().cast_mut()) > 0.0f64 {
        let sign: f64 = ((if area < 0.0f64 { (-1i32) } else { 1 }) as f64);
        let inner: *mut Json =
            site_offset(pts, num(o, c"setback".as_ptr().cast_mut()) * sign, true);
        let mut best: f64 = 0.0f64;
        let mut a0: V = zeroed::<V>();
        let mut b0: V = zeroed::<V>();
        let col: u32 = rgb(9405818u32);
        if polygon_signed_area(inner) * sign > 1.0f64 {
            {
                let mut i: i32 = 0;
                while i < count(inner) {
                    {
                        let a: V = xy(at(inner, i));
                        let b: V = xy(at(inner, (i + 1) % count(inner)));
                        if dist(a, b) > best {
                            best = dist(a, b);
                            a0 = a;
                            b0 = b;
                        }
                        dashed(d, a, b, col);
                    }
                    i += 1;
                }
            }
            if best > space * 6.0f64 {
                let mut u: V = unit(sub(b0, a0));
                let pos: V = add(
                    mul(add(a0, b0), 0.5f64),
                    mul(perp(u), sign * 0.9f64 * space),
                );
                let mut value: [i8; 64] = [0; 64];
                let mut label: [i8; 84] = [0; 84];
                plan_length(
                    &raw mut value as *mut i8,
                    num(o, c"setback".as_ptr().cast_mut()),
                    plan(),
                );
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 84]>(),
                    c"%s SETBACK".as_ptr().cast_mut(),
                    &raw mut value as *mut i8,
                );
                if u.x < 0.0f64 {
                    u = mul(u, -1i32 as f64);
                }
                styled_caption(
                    d,
                    pos,
                    &raw mut label as *mut i8,
                    px((size as f64) * 0.85f64),
                    col,
                    atan2(u.y, u.x),
                    false,
                    true,
                    true,
                );
            }
        }
        drop(inner);
    }
    {
        let mut j: i32 = 0;
        'cycle2: while j < n {
            {
                let mut mark: [V; 12] = [zeroed::<V>(); 12];
                {
                    let mut k: i32 = 0;
                    while (k < ((size_of::<[V; 12]>() / size_of::<V>()) as i32)) {
                        (*(&raw mut mark as *mut V).offset(k as isize)) = add(
                            *q.offset(j as isize),
                            rotate(
                                v(3.2f64 / tool_zoom(), 0.0f64),
                                ((2.0f64 * 3.141592653589793f64 * (k as f64))
                                    / (((size_of::<[V; 12]>() / size_of::<V>()) as i32) as f64)),
                            ),
                        );
                        k += 1;
                    }
                }
                path(
                    d,
                    &raw mut mark as *mut V,
                    ((size_of::<[V; 12]>() / size_of::<V>()) as i32),
                    true,
                    ink,
                    palette.background,
                    1,
                );
                if j == n - 1 && !closed {
                    break 'cycle2;
                }
                let a: V = *q.offset(j as isize);
                let b: V = *q.offset(((j + 1) % n) as isize);
                let mut u: V = unit(sub(b, a));
                let len: f64 = dist(a, b);
                if !option(o, c"showBearings".as_ptr().cast_mut(), true) || len < 1.0f64 {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                let mut az: [i8; 64] = [0; 64];
                let mut label: [i8; 80] = [0; 80];
                format_bearing(
                    sub(b, a),
                    num(settings(plan()), c"northAngle".as_ptr().cast_mut()),
                    &raw mut az as *mut i8,
                );
                if (len * tool_zoom() < ((strlen(&raw mut az as *mut i8) * 4usize) as f64)) {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                let metric: bool = units(plan()) >= MM;
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 80]>(),
                    c"%.2f %s".as_ptr().cast_mut(),
                    len * (if (metric as i32) != 0 {
                        0.0254f64
                    } else {
                        (1.0f64 / 12.0f64)
                    }),
                    if (metric as i32) != 0 {
                        c"m".as_ptr().cast_mut()
                    } else {
                        c"ft".as_ptr().cast_mut()
                    },
                );
                let normal: V = mul(
                    perp(u),
                    ((if area > 0.0f64 { (-1i32) } else { 1 }) as f64) * space * 0.95f64,
                );
                let mid: V = mul(add(a, b), 0.5f64);
                if u.x < 0.0f64 {
                    u = mul(u, -1i32 as f64);
                }
                let angle: f64 = atan2(u.y, u.x);
                rotated_caption(
                    d,
                    add(mid, normal),
                    &raw mut az as *mut i8,
                    size,
                    ink,
                    angle,
                );
                rotated_caption(
                    d,
                    sub(mid, normal),
                    &raw mut label as *mut i8,
                    size,
                    ink,
                    angle,
                );
            }
            j += 1;
        }
    }
    styled_caption(
        d,
        add(*q.offset(0isize), v(space * 2.0f64, (-space) * 1.1f64)),
        c"P.O.B.".as_ptr().cast_mut(),
        px((size as f64) * 0.85f64),
        ink,
        0.0f64,
        true,
        false,
        false,
    );
    if closed {
        let center: V = parcel_label(q, n, area, space);
        let mut measure: [i8; 64] = [0; 64];
        let mut land: [i8; 64] = [0; 64];
        format_area(&raw mut measure as *mut i8, fabs(area), units(plan()));
        parcel_area(&raw mut land as *mut i8, area, units(plan()));
        let mut lines: [*mut i8; 3] = [
            if (*text(o, c"label".as_ptr().cast_mut()) as i32) != 0 {
                text(o, c"label".as_ptr().cast_mut())
            } else {
                c"Parcel".as_ptr().cast_mut()
            },
            &raw mut measure as *mut i8,
            &raw mut land as *mut i8,
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                styled_caption(
                    d,
                    add(center, v(0.0f64, ((i - 1) as f64) * space * 1.35f64)),
                    *(&raw mut lines as *mut *mut i8).offset(i as isize),
                    px((size as f64) * 1.1f64),
                    ink,
                    0.0f64,
                    true,
                    false,
                    true,
                );
                i += 1;
            }
        }
    } else if (*text(o, c"label".as_ptr().cast_mut())) != 0 {
        let pos: V = site_path_at(
            pts,
            false,
            site_path_length(pts, false) * 0.5f64,
            null_mut::<V>(),
        );
        styled_caption(
            d,
            pos,
            text(o, c"label".as_ptr().cast_mut()),
            size,
            ink,
            0.0f64,
            true,
            false,
            true,
        );
    }
    free(q as *mut c_void);
}

unsafe fn site_preview_plan(d: *mut Draw, pts: *mut Json) {
    let outline: *mut Json = site_preview(pts);
    let q: *mut V = points(outline);
    let closed: bool = (site_shape_tool(app.variant) as i32) != 0
        || app.variant == DRIVE
        || app.variant == SIDEWALK
        || app.variant == SITE_PATH
        || app.variant == SITE_DRIVE_CURVE
        || app.variant == SITE_WALK_CURVE;
    let dash: i32 = (*d).dash;
    (*d).dash = 4;
    path(
        d,
        q,
        count(outline),
        closed,
        palette.line,
        if (closed as i32) != 0 {
            blend_color(palette.background, palette.line, 0.1f64)
        } else {
            4294967295u32
        },
        1,
    );
    (*d).dash = dash;
    free(q as *mut c_void);
    drop(outline);
}

unsafe fn fence_plan(d: *mut Draw, o: *mut Json) {
    let mut layout: FenceLayout = fence_layout(o);
    let col: u32 = rgb(4143924u32);
    let split: bool = is(
        o,
        c"style".as_ptr().cast_mut(),
        c"split-rail".as_ptr().cast_mut(),
    );
    let chain: bool = is(
        o,
        c"style".as_ptr().cast_mut(),
        c"chain-link".as_ptr().cast_mut(),
    );
    let r: f64 = if (split as i32) != 0 {
        7.0f64
    } else {
        (if (chain as i32) != 0 {
            2.4f64
        } else {
            (if (is(
                o,
                c"style".as_ptr().cast_mut(),
                c"wrought-iron".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                2.0f64
            } else {
                (if (is(
                    o,
                    c"style".as_ptr().cast_mut(),
                    c"horizontal".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    2.5f64
                } else {
                    3.5f64
                })
            })
        })
    };
    if layout.n == 0 {
        let p: *mut V = points(get(o, c"pts".as_ptr().cast_mut()));
        path(
            d,
            p,
            count(get(o, c"pts".as_ptr().cast_mut())),
            flag(o, c"closed".as_ptr().cast_mut()),
            col,
            4294967295u32,
            1,
        );
        free(p as *mut c_void);
    }
    {
        let mut j: i32 = 0;
        while j < layout.n {
            {
                let post: FencePost = *layout.post.offset(j as isize);
                let a: V = post.p;
                let b: V = (*layout.post.offset(((j + 1) % layout.n) as isize)).p;
                let span: V = sub(b, a);
                if (j + 1 < layout.n || (layout.closed as i32) != 0) {
                    if post.gate {
                        let mut swing: [V; 17] = [zeroed::<V>(); 17];
                        {
                            let mut k: i32 = 0;
                            while (k < ((size_of::<[V; 17]>() / size_of::<V>()) as i32)) {
                                (*(&raw mut swing as *mut V).offset(k as isize)) = add(
                                    a,
                                    rotate(
                                        span,
                                        ((3.141592653589793f64 * 0.5f64 * (k as f64))
                                            / ((((size_of::<[V; 17]>() / size_of::<V>()) as i32)
                                                - 1)
                                                as f64)),
                                    ),
                                );
                                k += 1;
                            }
                        }
                        segment(
                            d,
                            a,
                            (*(&raw mut swing as *mut V).offset(
                                (((size_of::<[V; 17]>() / size_of::<V>()) as i32) - 1) as isize,
                            )),
                            col,
                            2,
                        );
                        let dash: i32 = (*d).dash;
                        (*d).dash = 4;
                        path(
                            d,
                            &raw mut swing as *mut V,
                            ((size_of::<[V; 17]>() / size_of::<V>()) as i32),
                            false,
                            col,
                            4294967295u32,
                            1,
                        );
                        (*d).dash = dash;
                    } else if split {
                        let w: i32 = px(clamp(tool_zoom() * 2.0f64, 1.0f64, 150.0f64));
                        segment(d, a, b, col, w * 2);
                        if !(*d).dc.is_null() && !(*d).selected {
                            segment(d, a, b, palette.background, w);
                        }
                    } else {
                        segment(d, a, b, col, if (chain as i32) != 0 { 1 } else { 2 });
                        if (chain as i32) != 0 && !(*d).dc.is_null() {
                            let marks: i32 =
                                clamp(floor(length(span) / 48.0f64), 1.0f64, 32.0f64) as i32;
                            let u: V = mul(unit(span), fmax(2.0f64, 3.5f64 / tool_zoom()));
                            let v0: V = perp(u);
                            {
                                let mut k: i32 = 0;
                                while k < marks {
                                    {
                                        let mid: V = add(
                                            a,
                                            mul(span, ((k as f64) + 0.5f64) / (marks as f64)),
                                        );
                                        segment(
                                            d,
                                            sub(mid, add(u, v0)),
                                            add(mid, add(u, v0)),
                                            col,
                                            1,
                                        );
                                        segment(
                                            d,
                                            sub(mid, sub(u, v0)),
                                            add(mid, sub(u, v0)),
                                            col,
                                            1,
                                        );
                                    }
                                    k += 1;
                                }
                            }
                        }
                    }
                }
                let mut q: [V; 12] = [zeroed::<V>(); 12];
                let size: f64 = fmax(
                    r * (if (post.end as i32) != 0 && (chain as i32) != 0 {
                        1.25f64
                    } else {
                        1.0f64
                    }),
                    2.2f64 / tool_zoom(),
                );
                if (chain as i32) != 0 || (split as i32) != 0 {
                    {
                        let mut k: i32 = 0;
                        while (k < ((size_of::<[V; 12]>() / size_of::<V>()) as i32)) {
                            (*(&raw mut q as *mut V).offset(k as isize)) = add(
                                a,
                                rotate(
                                    v(size / 2.0f64, 0.0f64),
                                    ((2.0f64 * 3.141592653589793f64 * (k as f64))
                                        / (((size_of::<[V; 12]>() / size_of::<V>()) as i32)
                                            as f64)),
                                ),
                            );
                            k += 1;
                        }
                    }
                    path(
                        d,
                        &raw mut q as *mut V,
                        ((size_of::<[V; 12]>() / size_of::<V>()) as i32),
                        true,
                        col,
                        col,
                        1,
                    );
                } else {
                    footprint(
                        a,
                        atan2(post.dir.y, post.dir.x),
                        size,
                        size,
                        &raw mut q as *mut V,
                    );
                    path(d, &raw mut q as *mut V, 4, true, col, col, 1);
                }
            }
            j += 1;
        }
    }
    free_fence(&raw mut layout);
}

unsafe fn site_plan(d: *mut Draw) {
    if floor_data() != site_floor(plan()) {
        return;
    }
    terrain_plan(d, get(plan(), c"terrain".as_ptr().cast_mut()));
    let mut sets: [*mut i8; 4] = [
        c"paved".as_ptr().cast_mut(),
        c"terrainWalls".as_ptr().cast_mut(),
        c"propertyLines".as_ptr().cast_mut(),
        c"fences".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json = get(plan(), *(&raw mut sets as *mut *mut i8).offset(k as isize));
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(a) {
                        {
                            let o: *mut Json = at(a, i);
                            if !object_visible(plan(), o, c"site".as_ptr().cast_mut(), false) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            owner(d, o);
                            if k == 0 {
                                let ring: *mut Json = site_polygon(o);
                                let q: *mut V = points(ring);
                                let base: u32 = plan_color(
                                    app.lib,
                                    plan(),
                                    site_surface(plan(), o),
                                    13289924u32,
                                );
                                let fill: u32 = rgb(((base >> 1) & 8355711u32) + 8355711u32);
                                path(
                                    d,
                                    q,
                                    count(ring),
                                    true,
                                    ((((111u8 as i32) | (((104u8 as u16) as i32) << 8)) as u32)
                                        | ((89u8 as u32) << 16)),
                                    fill,
                                    if (flag(o, c"curb".as_ptr().cast_mut()) as i32) != 0 {
                                        3
                                    } else {
                                        1
                                    },
                                );
                                if count(ring) != 0 {
                                    caption(
                                        d,
                                        *q.offset(0isize),
                                        text(o, c"label".as_ptr().cast_mut()),
                                        12,
                                        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                                            | ((38u8 as u32) << 16)),
                                    );
                                }
                                free(q as *mut c_void);
                                drop(ring);
                            } else if k == 1 {
                                let line: *mut Json = site_path(o, false);
                                let q: *mut V = points(line);
                                let w: i32 = px(clamp(
                                    num(o, c"thickness".as_ptr().cast_mut()) * tool_zoom(),
                                    1.0f64,
                                    512.0f64,
                                ));
                                path(
                                    d,
                                    q,
                                    count(line),
                                    false,
                                    ((((98u8 as i32) | (((85u8 as u16) as i32) << 8)) as u32)
                                        | ((68u8 as u32) << 16)),
                                    4294967295u32,
                                    w + 2,
                                );
                                if !(*d).dc.is_null() {
                                    path(
                                        d,
                                        q,
                                        count(line),
                                        false,
                                        ((((216u8 as i32) | (((211u8 as u16) as i32) << 8))
                                            as u32)
                                            | ((201u8 as u32) << 16)),
                                        4294967295u32,
                                        w,
                                    );
                                }
                                if is(
                                    o,
                                    c"kind".as_ptr().cast_mut(),
                                    c"retaining".as_ptr().cast_mut(),
                                ) {
                                    let len: f64 = site_path_length(line, false);
                                    let marks: i32 =
                                        clamp(floor(len / 24.0f64), 1.0f64, 2048.0f64) as i32;
                                    {
                                        let mut j: i32 = 0;
                                        while j <= marks {
                                            {
                                                let mut dir: V = zeroed::<V>();
                                                let p: V = site_path_at(
                                                    line,
                                                    false,
                                                    (len * (j as f64)) / (marks as f64),
                                                    &raw mut dir,
                                                );
                                                let to: V = add(
                                                    p,
                                                    mul(
                                                        perp(dir),
                                                        num(o, c"thickness".as_ptr().cast_mut())
                                                            * 0.5f64,
                                                    ),
                                                );
                                                segment(
                                                    d,
                                                    to,
                                                    add(to, mul(perp(dir), 5.0f64)),
                                                    ((((43u8 as i32)
                                                        | (((42u8 as u16) as i32) << 8))
                                                        as u32)
                                                        | ((38u8 as u32) << 16)),
                                                    1,
                                                );
                                            }
                                            j += 1;
                                        }
                                    }
                                }
                                free(q as *mut c_void);
                                drop(line);
                            } else if k == 3 {
                                fence_plan(d, o);
                            } else {
                                property_plan(d, o);
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    owner(d, null_mut::<Json>());
}

unsafe fn locate_living(f: *mut Faces) {
    (*f).living_ready = true;
    let rings: *mut Json = level_footprints(plan(), f);
    let mut largest: *mut Json = null_mut::<Json>();
    let mut area: f64 = 0.0f64;
    {
        let mut k: i32 = 0;
        while k < count(rings) {
            {
                let a: f64 = polygon_signed_area(at(rings, k));
                if fabs(a) > fabs(area) {
                    largest = at(rings, k);
                    area = a;
                }
            }
            k += 1;
        }
    }
    if !largest.is_null() && fabs(area) > 1e-06f64 {
        let q: *mut V = points(largest);
        let n: i32 = count(largest);
        let c: V = polygon_label(q, n, area);
        let mut d: Draw = caption_obstacles();
        d.collect = true;
        {
            let mut i: i32 = 0;
            while i < (*f).edges {
                {
                    let e: Stretch = *(*f).edge.offset(i as isize);
                    note_obstacle(
                        &raw mut d,
                        FrameLabelBox {
                            center: mul(add(e.a, e.b), 0.5f64),
                            axis: unit(sub(e.b, e.a)),
                            half_width: dist(e.a, e.b) * 0.5f64,
                            half_height: num(e.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64
                                + 1.0f64,
                            wall: true,
                        },
                    );
                }
                i += 1;
            }
        }
        let mut dx: [f64; 5] = [0.0f64, 48.0f64, -48i32 as f64, 96.0f64, -96i32 as f64];
        let mut dy: [f64; 7] = [
            0.0f64,
            30.0f64,
            -30i32 as f64,
            60.0f64,
            -60i32 as f64,
            90.0f64,
            -90i32 as f64,
        ];
        let mut best: f64 = -(1e+300f64 as f32) as f64;
        (*f).living_spot = c;
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[f64; 7]>() / size_of::<f64>()) as i32)) {
                {
                    let mut j: i32 = 0;
                    'cycle4: while (j < ((size_of::<[f64; 5]>() / size_of::<f64>()) as i32)) {
                        {
                            let p: V = add(
                                c,
                                v(
                                    *(&raw mut dx as *mut f64).offset(j as isize),
                                    *(&raw mut dy as *mut f64).offset(i as isize),
                                ),
                            );
                            if !inside(p, q, n) {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            let mut clear: f64 = 40.0f64;
                            {
                                let mut k: i32 = 0;
                                while k < (*f).n {
                                    {
                                        let r: *mut Room = (*f).room.offset(k as isize);
                                        let spec: *mut Json =
                                            get((*r).tag, c"labelSpec".as_ptr().cast_mut());
                                        let other: V =
                                            if (flag(spec, c"absolute".as_ptr().cast_mut()) as i32)
                                                != 0
                                            {
                                                xy(spec)
                                            } else {
                                                add((*r).label, xy(spec))
                                            };
                                        clear = fmin(
                                            clear,
                                            hypot((p.x - other.x) / 2.0f64, p.y - other.y),
                                        );
                                    }
                                    k += 1;
                                }
                            }
                            let box_: FrameLabelBox = FrameLabelBox {
                                center: p,
                                axis: v(1.0f64, 0.0f64),
                                half_width: 30.0f64,
                                half_height: 12.0f64,
                                wall: false,
                            };
                            let mut overlap: bool = false;
                            {
                                let mut j0: i32 = 0;
                                'cycle6: while j0 < d.n_obstacles {
                                    if note_overlap(box_, *d.obstacles.offset(j0 as isize)) {
                                        overlap = true;
                                        break 'cycle6;
                                    }
                                    j0 += 1;
                                }
                            }
                            let score: f64 = clear
                                - 0.05f64 * dist(p, c)
                                - ((if (overlap as i32) != 0 { 80 } else { 0 }) as f64);
                            if score > best {
                                best = score;
                                (*f).living_spot = p;
                            }
                        }
                        j += 1;
                    }
                }
                i += 1;
            }
        }
        (*f).living_valid = true;
        free(d.obstacles as *mut c_void);
        free(q as *mut c_void);
    }
    drop(rings);
}

#[no_mangle]
pub unsafe extern "C" fn living_area(pos: *mut V, area: *mut f64) -> bool {
    let f: *mut Faces = &raw mut app.faces;
    (*area) = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < (*f).n {
            {
                let r: Room = *(*f).room.offset(i as isize);
                if living_room_area(f, i, floor_data()) {
                    *area += r.standard_area;
                }
            }
            i += 1;
        }
    }
    if !((*area) > 0.0f64) {
        return false;
    }
    if !(*f).living_ready {
        locate_living(f);
    }
    if !(*f).living_valid {
        return false;
    }
    let label: *mut Json = living_label();
    (*pos) = add(
        (*f).living_spot,
        v(
            num(label, c"dx".as_ptr().cast_mut()),
            num(label, c"dy".as_ptr().cast_mut()),
        ),
    );
    return true;
}

unsafe fn living_caption(d: *mut Draw) {
    let o: *mut Json = living_label();
    let mut pos: V = zeroed::<V>();
    let mut area: f64 = 0.0;
    if !object_visible(plan(), o, c"living-area".as_ptr().cast_mut(), false)
        || (flag(o, c"hidden".as_ptr().cast_mut()) as i32) != 0
        || !living_area(&raw mut pos, &raw mut area)
    {
        return;
    }
    owner(d, o);
    let mut line: [i8; 64] = [0; 64];
    format_area(&raw mut line as *mut i8, area, units(plan()));
    let size: i32 = px(clamp(9.0f64 * tool_zoom(), 3.0f64, 512.0f64));
    styled_caption(
        d,
        sub(pos, v(0.0f64, 5.25f64)),
        c"Living Area".as_ptr().cast_mut(),
        size,
        rgb(4143664u32),
        0.0f64,
        true,
        false,
        true,
    );
    styled_caption(
        d,
        add(pos, v(0.0f64, 5.25f64)),
        &raw mut line as *mut i8,
        size,
        rgb(4143664u32),
        0.0f64,
        true,
        false,
        true,
    );
}

unsafe fn header_lines(d: *mut Draw, ops: *mut Json) {
    if (*d).dc.is_null() || !visible(plan(), c"opening-headers".as_ptr().cast_mut(), false) {
        return;
    }
    owner_layer(
        d,
        null_mut::<Json>(),
        c"opening-headers".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                let w: *mut Json = host(plan(), o);
                if w.is_null() || !here(w) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let u: V = unit(vec(w));
                let off: V = mul(perp(u), num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64);
                let center: V = along(w, num(o, c"offset".as_ptr().cast_mut()));
                let arm: V = mul(u, num(o, c"width".as_ptr().cast_mut()) * 0.5f64);
                let a: V = sub(center, arm);
                let b: V = add(center, arm);
                dashed(
                    d,
                    add(a, off),
                    add(b, off),
                    ((((0u8 as i32) | (((0u8 as u16) as i32) << 8)) as u32) | ((0u8 as u32) << 16)),
                );
                dashed(
                    d,
                    sub(a, off),
                    sub(b, off),
                    ((((0u8 as i32) | (((0u8 as u16) as i32) << 8)) as u32) | ((0u8 as u32) << 16)),
                );
            }
            i += 1;
        }
    }
}

/* Use the same direction, inset and beam spacing as the 3D ceiling. */

unsafe fn ceiling_span(d: *mut Draw, q: *mut V, n: i32, normal: V, offset: f64, half_width: f64) {
    let dir: V = perp(normal);
    let origin: V = mul(normal, offset);
    let ring: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < n {
            push(ring, point(*q.offset(i as isize)));
            i += 1;
        }
    }
    let spans: *mut Range1 =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<Range1>())) as *mut Range1);
    let runs: i32 = ring_spans(
        ring,
        origin,
        dir,
        -1000000000.0f64,
        1000000000.0f64,
        spans,
        n,
    );
    (*d).dash = if half_width > 0.0f64 { 1 } else { 3 };
    {
        let mut i: i32 = 0;
        while i < runs {
            {
                let a: V = add(origin, mul(dir, (*spans.offset(i as isize)).lo));
                let b: V = add(origin, mul(dir, (*spans.offset(i as isize)).hi));
                let off: V = mul(normal, half_width);
                segment(d, add(a, off), add(b, off), rgb(7104347u32), 1);
                if half_width > 0.0f64 {
                    segment(d, sub(a, off), sub(b, off), rgb(7104347u32), 1);
                }
            }
            i += 1;
        }
    }
    (*d).dash = 0;
    free(spans as *mut c_void);
    drop(ring);
}

unsafe fn ceiling_grid(d: *mut Draw, r: *mut Room, spec: *mut Json, tray: bool) {
    let n: i32 = (*r).n;
    let width: f64 = clamp(
        number(
            spec,
            if (tray as i32) != 0 {
                c"trayInset".as_ptr().cast_mut()
            } else {
                c"beamWidth".as_ptr().cast_mut()
            },
            (if (tray as i32) != 0 { 18 } else { 6 }) as f64,
        ),
        0.1f64,
        1200.0f64,
    );
    let q: *mut V = (resize(
        null_mut::<c_void>(),
        ((n as usize) * 2usize * size_of::<V>()),
    ) as *mut V);
    let top: *mut V = q.offset(n as isize);
    let ink: u32 = rgb(7104347u32);
    if offset_ring((*r).p, n, width, q) {
        (*d).dash = 1;
        path(d, q, n, true, ink, 4294967295u32, 1);
        (*d).dash = 0;
        if (tray as i32) != 0
            && (is(
                spec,
                c"traySides".as_ptr().cast_mut(),
                c"sloped".as_ptr().cast_mut(),
            ) as i32)
                != 0
            && (offset_ring(
                (*r).p,
                n,
                width
                    + clamp(
                        number(spec, c"trayRise".as_ptr().cast_mut(), 12.0f64),
                        0.1f64,
                        1200.0f64,
                    ),
                top,
            ) as i32)
                != 0
        {
            (*d).dash = 1;
            path(d, top, n, true, ink, 4294967295u32, 1);
            (*d).dash = 0;
            {
                let mut j: i32 = 0;
                while j < n {
                    segment(d, *q.offset(j as isize), *top.offset(j as isize), ink, 1);
                    j += 1;
                }
            }
        } else if !tray {
            let mut axis: V = rise_axis(r, spec, &raw mut app.faces, false);
            let spacing: f64 = clamp(
                number(spec, c"cofferSpacing".as_ptr().cast_mut(), 48.0f64),
                4.0f64,
                1200.0f64,
            );
            {
                let mut k: i32 = 0;
                while k < 2 {
                    {
                        let mut lo: f64 = 0.0;
                        let mut hi: f64 = 0.0;
                        span_axis(r, axis, &raw mut lo, &raw mut hi);
                        let divisions: i32 =
                            clamp(round((hi - lo) / spacing), 1.0f64, 40.0f64) as i32;
                        {
                            let mut j: i32 = 1;
                            while j < divisions {
                                ceiling_span(
                                    d,
                                    q,
                                    n,
                                    axis,
                                    lo + ((hi - lo) * (j as f64)) / (divisions as f64),
                                    width * 0.5f64,
                                );
                                j += 1;
                            }
                        }
                        axis = perp(axis);
                    }
                    k += 1;
                }
            }
        }
    }
    free(q as *mut c_void);
}

unsafe fn ceiling_arrow(d: *mut Draw, r: *mut Room, a: V, b: V, head: f64) {
    if dist(a, b) < head * 2.0f64 || !inside(a, (*r).p, (*r).n) || !inside(b, (*r).p, (*r).n) {
        return;
    }
    let u: V = unit(sub(b, a));
    let base: V = sub(b, mul(u, head));
    let side: V = mul(perp(u), head * 0.35f64);
    let mut tri: [V; 3] = [b, add(base, side), sub(base, side)];
    segment(d, a, base, rgb(7104347u32), 1);
    path(
        d,
        &raw mut tri as *mut V,
        3,
        true,
        rgb(7104347u32),
        rgb(7104347u32),
        1,
    );
}

unsafe fn vault_guides(d: *mut Draw, r: *mut Room, spec: *mut Json, vaulted: bool, pitch: *mut i8) {
    let axis: V = rise_axis(r, spec, &raw mut app.faces, vaulted);
    let mut u: V = perp(axis);
    if u.x + u.y < 0.0f64 {
        u = mul(u, -1i32 as f64);
    }
    let mut a: f64 = 0.0;
    let mut b: f64 = 0.0;
    let mut lo: f64 = 0.0;
    let mut hi: f64 = 0.0;
    span_axis(r, u, &raw mut a, &raw mut b);
    span_axis(r, axis, &raw mut lo, &raw mut hi);
    let t: f64 = hi - lo;
    let head: f64 = fmin(9.0f64, t * 0.08f64);
    if b - a < 24.0f64 || t < 24.0f64 {
        return;
    }
    let mid: V = add(mul(u, a + (b - a) * 0.22f64), mul(axis, lo + t * 0.5f64));
    if vaulted {
        let p: V = sub(mid, mul(axis, t * 0.3f64));
        let q: V = add(mid, mul(axis, t * 0.3f64));
        if !inside(p, (*r).p, (*r).n) || !inside(q, (*r).p, (*r).n) {
            return;
        }
        ceiling_arrow(d, r, p, q, head);
        let mut angle: f64 = atan2(axis.y, axis.x);
        if angle > 3.141592653589793f64 * 0.5f64 + 1e-06f64 {
            angle -= 3.141592653589793f64;
        }
        if angle <= (-3.141592653589793f64) * 0.5f64 + 1e-06f64 {
            angle += 3.141592653589793f64;
        }
        styled_caption(
            d,
            add(mid, mul(u, 6.0f64)),
            pitch,
            px(clamp(5.0f64 * tool_zoom(), 3.0f64, 512.0f64)),
            rgb(6051659u32),
            angle,
            false,
            true,
            false,
        );
    } else {
        ceiling_span(d, (*r).p, (*r).n, axis, lo + t * 0.5f64, 0.0f64);
        {
            let mut j: i32 = -1i32;
            while j <= 1 {
                ceiling_arrow(
                    d,
                    r,
                    add(mid, mul(axis, (j as f64) * t * 0.38f64)),
                    add(mid, mul(axis, (j as f64) * t * 0.08f64)),
                    head,
                );
                j += 2;
            }
        }
    }
}

unsafe fn ceiling_source(r: *mut Room) -> *mut i8 {
    let mut planes: *mut Json = get(plan(), c"ceilingPlanes".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                if !here(o) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                ceiling_corners(o, &raw mut q as *mut V);
                if overlaps_room(r, &raw mut q as *mut V, 4) {
                    return c"VAULTED CLG (CLG PLANES)".as_ptr().cast_mut();
                }
            }
            i += 1;
        }
    }
    planes = get(plan(), c"roofPlanes".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                let ring: *mut Json = get(o, c"outline".as_ptr().cast_mut());
                if !here(o)
                    || count(ring) < 3
                    || count(ring) > 2048
                    || get(o, c"baseA".as_ptr().cast_mut()).is_null()
                    || get(o, c"up".as_ptr().cast_mut()).is_null()
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let q: *mut V = points(ring);
                let hit: bool = overlaps_room(r, q, count(ring));
                free(q as *mut c_void);
                if hit {
                    return c"CATHEDRAL CLG (ROOF)".as_ptr().cast_mut();
                }
            }
            i += 1;
        }
    }
    return null_mut::<i8>();
}

unsafe fn ceiling_guides(d: *mut Draw) {
    if (*d).dc.is_null() || !visible(plan(), c"ceiling-lines".as_ptr().cast_mut(), false) {
        return;
    }
    owner_layer(d, null_mut::<Json>(), c"ceiling-lines".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < app.faces.n {
            {
                let r: *mut Room = app.faces.room.offset(i as isize);
                let spec: *mut Json = get((*r).tag, c"ceiling".as_ptr().cast_mut());
                if spec.is_null() || (*r).n < 3 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let kind: *mut i8 = room_kind(app.lib, plan(), (*r).tag);
                if strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0
                    || strcmp(kind, c"attic".as_ptr().cast_mut()) == 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut note: [i8; 128] = [0; 128];
                let mut height: [i8; 64] = [0; 64];
                let base: f64 = ceiling_base(
                    &raw mut app.faces,
                    i,
                    num(floor_data(), c"height".as_ptr().cast_mut()),
                );
                if fabs(base - num(floor_data(), c"height".as_ptr().cast_mut())) > 0.01f64 {
                    plan_length(&raw mut height as *mut i8, base, plan());
                }
                let tray: bool = is(
                    spec,
                    c"type".as_ptr().cast_mut(),
                    c"tray".as_ptr().cast_mut(),
                );
                let vaulted: bool = is(
                    spec,
                    c"type".as_ptr().cast_mut(),
                    c"vaulted".as_ptr().cast_mut(),
                );
                if (tray as i32) != 0
                    || (is(
                        spec,
                        c"type".as_ptr().cast_mut(),
                        c"coffered".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    ceiling_grid(d, r, spec, tray);
                    snprintf(
                        &raw mut note as *mut i8,
                        size_of::<[i8; 128]>(),
                        c"%s CLG%s%s".as_ptr().cast_mut(),
                        if (tray as i32) != 0 {
                            c"TRAY".as_ptr().cast_mut()
                        } else {
                            c"COFFERED".as_ptr().cast_mut()
                        },
                        if (*(&raw mut height as *mut i8) as i32) != 0 {
                            c" ".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        &raw mut height as *mut i8,
                    );
                } else if (vaulted as i32) != 0
                    || (is(
                        spec,
                        c"type".as_ptr().cast_mut(),
                        c"cathedral".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    let follow: *mut i8 = (if !vaulted
                        && (option(spec, c"followRoof".as_ptr().cast_mut(), true) as i32) != 0
                    {
                        ceiling_source(r)
                    } else {
                        null_mut::<i8>()
                    });
                    if !follow.is_null() {
                        snprintf(
                            &raw mut note as *mut i8,
                            size_of::<[i8; 128]>(),
                            c"%s".as_ptr().cast_mut(),
                            follow,
                        );
                    } else {
                        let mut pitch: [i8; 32] = [0; 32];
                        snprintf(
                            &raw mut pitch as *mut i8,
                            size_of::<[i8; 32]>(),
                            c"%g/12".as_ptr().cast_mut(),
                            round(
                                clamp(
                                    number(spec, c"pitch".as_ptr().cast_mut(), 6.0f64),
                                    0.0f64,
                                    120.0f64,
                                ) * 100.0f64,
                            ) / 100.0f64,
                        );
                        vault_guides(d, r, spec, vaulted, &raw mut pitch as *mut i8);
                        snprintf(
                            &raw mut note as *mut i8,
                            size_of::<[i8; 128]>(),
                            c"%s CLG %s".as_ptr().cast_mut(),
                            if (vaulted as i32) != 0 {
                                c"VAULTED".as_ptr().cast_mut()
                            } else {
                                c"CATHEDRAL".as_ptr().cast_mut()
                            },
                            &raw mut pitch as *mut i8,
                        );
                    }
                } else if is(
                    spec,
                    c"type".as_ptr().cast_mut(),
                    c"none".as_ptr().cast_mut(),
                ) {
                    snprintf(
                        &raw mut note as *mut i8,
                        size_of::<[i8; 128]>(),
                        c"NO CEILING".as_ptr().cast_mut(),
                    );
                } else if (*(&raw mut height as *mut i8)) != 0 {
                    snprintf(
                        &raw mut note as *mut i8,
                        size_of::<[i8; 128]>(),
                        c"CLG %s".as_ptr().cast_mut(),
                        &raw mut height as *mut i8,
                    );
                }
                if (*r).area >= 576.0f64 && (*(&raw mut note as *mut i8) as i32) != 0 {
                    styled_caption(
                        d,
                        add((*r).label, v(0.0f64, 16.0f64)),
                        &raw mut note as *mut i8,
                        px(clamp(5.5f64 * tool_zoom(), 3.0f64, 512.0f64)),
                        rgb(6051659u32),
                        0.0f64,
                        false,
                        true,
                        false,
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn draw_ceiling_slope(d: *mut Draw, q: *mut V, pitch: f64, c: u32) {
    segment(d, *q.offset(0isize), *q.offset(1isize), c, 2);
    {
        let mut j: i32 = 1;
        while j < 4 {
            dashed(
                d,
                *q.offset(j as isize),
                *q.offset(((j + 1) % 4) as isize),
                c,
            );
            j += 1;
        }
    }
    let span: f64 = dist(*q.offset(0isize), *q.offset(1isize));
    let depth: f64 = dist(*q.offset(0isize), *q.offset(3isize));
    if span < 12.0f64 || depth < 12.0f64 {
        return;
    }
    let up: V = unit(sub(*q.offset(3isize), *q.offset(0isize)));
    let n: V = perp(up);
    let a: V = add(
        add(
            *q.offset(0isize),
            mul(
                unit(sub(*q.offset(1isize), *q.offset(0isize))),
                fmin(48.0f64, span * 0.5f64),
            ),
        ),
        mul(up, depth * 0.18f64),
    );
    let tip: V = add(a, mul(up, depth * 0.6f64));
    let head: f64 = fmin(9.0f64, depth * 0.08f64);
    let base: V = sub(tip, mul(up, head));
    let wing: V = mul(n, head * 0.35f64);
    let mut arrow: [V; 3] = [tip, add(base, wing), sub(base, wing)];
    segment(d, a, base, c, 1);
    path(d, &raw mut arrow as *mut V, 3, true, c, c, 1);
    let mut label: [i8; 64] = [0; 64];
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 64]>(),
        c"CLG %g/12".as_ptr().cast_mut(),
        round(pitch * 100.0f64) / 100.0f64,
    );
    let mut angle: f64 = atan2(up.y, up.x);
    if angle > 3.141592653589793f64 / 2.0f64 + 1e-06f64 {
        angle -= 3.141592653589793f64;
    }
    if angle <= (-3.141592653589793f64) / 2.0f64 + 1e-06f64 {
        angle += 3.141592653589793f64;
    }
    styled_caption(
        d,
        add(mul(add(a, tip), 0.5f64), mul(n, 7.0f64)),
        &raw mut label as *mut i8,
        px(clamp(5.0f64 * tool_zoom(), 3.0f64, 512.0f64)),
        c,
        angle,
        false,
        true,
        false,
    );
}

unsafe fn ceiling_lines(d: *mut Draw) {
    let planes: *mut Json = get(plan(), c"ceilingPlanes".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                if !here(o)
                    || !object_visible(plan(), o, c"ceiling-planes".as_ptr().cast_mut(), false)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                owner(d, o);
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                ceiling_corners(o, &raw mut q as *mut V);
                let c: u32 = ((((103u8 as i32) | (((98u8 as u16) as i32) << 8)) as u32)
                    | ((143u8 as u32) << 16));
                draw_ceiling_slope(
                    d,
                    &raw mut q as *mut V,
                    num(o, c"pitch".as_ptr().cast_mut()),
                    c,
                );
            }
            i += 1;
        }
    }
}

unsafe fn opening_symbols(d: *mut Draw, p: *mut Json, ops: *mut Json) {
    (*d).openings = true;
    (*(&raw mut (*d).spans as *mut i32).offset(0isize)) = (*d).n_obstacles;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                let w: *mut Json = host(p, o);
                let layer: *mut i8 = if (is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"window".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    c"windows".as_ptr().cast_mut()
                } else {
                    c"doors".as_ptr().cast_mut()
                };
                if w.is_null() || !here(w) || !object_visible(p, o, layer, false) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                owner_layer(d, o, layer);
                symbol(d, w, o);
            }
            i += 1;
        }
    }
    (*(&raw mut (*d).spans as *mut i32).offset(1isize)) = (*d).n_obstacles;
    (*d).openings = false;
}

unsafe fn clear_caption(
    box_: FrameLabelBox,
    ring: *mut FrameNote,
    nearby: *mut FrameLabelBox,
    n: i32,
) -> bool {
    if !note_inside(box_, ring) {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            if note_overlap(box_, *nearby.offset(i as isize)) {
                return false;
            }
            i += 1;
        }
    }
    return true;
}

/* Only move automatic labels. Use the same swing arcs and schedule marks
for printing, picking and dragging. No coordinates are saved on redraw. */

unsafe fn place_caption(
    d: *mut Draw,
    room: *mut Room,
    anchor: *mut V,
    angle: f64,
    width: f64,
    height: f64,
    fixed_size: bool,
) -> f64 {
    let b: Bounds = room_bounds(room);
    let half: V = mul(sub(b.hi, b.lo), 0.5f64);
    let center: V = mul(add(b.lo, b.hi), 0.5f64);
    let bounds0: FrameLabelBox = FrameLabelBox {
        center: center,
        axis: v(1.0f64, 0.0f64),
        half_width: half.x,
        half_height: half.y,
        wall: false,
    };
    let mut nearby: [FrameLabelBox; 128] = [zeroed::<FrameLabelBox>(); 128];
    let mut n: i32 = 0;
    {
        let mut k: i32 = 0;
        while k < 4 {
            {
                let mut i: i32 = *(&raw mut (*d).spans as *mut i32).offset(k as isize);
                while (i < (*(&raw mut (*d).spans as *mut i32).offset((k + 1) as isize))
                    && n < ((size_of::<[FrameLabelBox; 128]>() / size_of::<FrameLabelBox>())
                        as i32))
                {
                    if note_overlap(bounds0, *(*d).obstacles.offset(i as isize)) {
                        (*(&raw mut nearby as *mut FrameLabelBox).offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        }
                            as isize)) = *(*d).obstacles.offset(i as isize);
                    }
                    i += 1;
                }
            }
            k += 2;
        }
    }
    let mut ring: FrameNote = FrameNote {
        region: (*room).p,
        points: (*room).n,
        ..zeroed()
    };
    let mut box_: FrameLabelBox = FrameLabelBox {
        center: *anchor,
        axis: rotate(v(1.0f64, 0.0f64), angle),
        half_width: width * 0.5f64 + 1.5f64,
        half_height: height * 0.5f64 + 1.0f64,
        wall: false,
    };
    if clear_caption(
        box_,
        &raw mut ring,
        &raw mut nearby as *mut FrameLabelBox,
        n,
    ) {
        return 1.0f64;
    }
    let mut chosen: V = *anchor;
    let mut best: f64 = f64::INFINITY;
    let mut scale: f64 = 1.0f64;
    let mut budget: i32 = 500000;
    'to_done: {
        {
            let mut k: i32 = 0;
            'cycle3: while (k <= (if (fixed_size as i32) != 0 { 0 } else { 7 })) {
                {
                    let f: f64 = 1.0f64 - (k as f64) * 0.065f64;
                    let loss: f64 = (1.0f64 - f) * fmax(24.0f64, width);
                    if loss >= best {
                        break 'cycle3;
                    }
                    box_.half_width = width * f * 0.5f64 + 1.5f64;
                    box_.half_height = height * f * 0.5f64 + 1.0f64;
                    {
                        let mut i: i32 = -6i32;
                        while i <= 6 {
                            {
                                {
                                    let mut j: i32 = -6i32;
                                    'cycle5: while j <= 6 {
                                        {
                                            let c: V = add(
                                                center,
                                                v(
                                                    (half.x * (j as f64)) / 7.0f64,
                                                    (half.y * (i as f64)) / 7.0f64,
                                                ),
                                            );
                                            let cost: f64 = loss + dist(c, *anchor);
                                            if cost >= best {
                                                {
                                                    j += 1;
                                                    continue 'cycle5;
                                                }
                                            }
                                            if {
                                                let place = &raw mut budget;
                                                *place = (*place) - (4 * (*room).n + n);
                                                *place
                                            } < 0
                                            {
                                                break 'to_done;
                                            }
                                            box_.center = c;
                                            if !clear_caption(
                                                box_,
                                                &raw mut ring,
                                                &raw mut nearby as *mut FrameLabelBox,
                                                n,
                                            ) {
                                                {
                                                    j += 1;
                                                    continue 'cycle5;
                                                }
                                            }
                                            best = cost;
                                            chosen = c;
                                            scale = f;
                                        }
                                        j += 1;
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
    }
    (*anchor) = chosen;
    return scale;
}

unsafe fn room_back(tag: *mut Json) -> u32 {
    let type_: *mut Json = get(
        get(plan(), c"roomTypeEdits".as_ptr().cast_mut()),
        text(tag, c"type".as_ptr().cast_mut()),
    );
    return color(
        text(
            if !get(tag, c"fill".as_ptr().cast_mut()).is_null() {
                tag
            } else {
                type_
            },
            c"fill".as_ptr().cast_mut(),
        ),
        16513783u32,
    );
}

unsafe fn room_caption(d: *mut Draw, room: *mut Room) {
    if (*room).area < 288.0f64 {
        return;
    }
    let mut label: RoomCaption = zeroed::<RoomCaption>();
    room_caption_lines(room, false, &raw mut label);
    let mut n: i32 = label.n;
    if n == 0 {
        return;
    }
    let tag: *mut Json = (*room).tag;
    let spec: *mut Json = get(tag, c"labelSpec".as_ptr().cast_mut());
    let lines: *mut *mut i8 = &raw mut label.lines as *mut *mut i8;
    let size: V = room_dimensions(room);
    let mut anchor: V = label.anchor;
    let mut sizes: [f64; 12] = [0.0; 12];
    let height: f64 = label.height;
    {
        let mut i: i32 = 0;
        while i < n {
            (*(&raw mut sizes as *mut f64).offset(i as isize)) = if i < label.names {
                height
            } else {
                (height * 0.72f64)
            };
            i += 1;
        }
    }
    let mut total: f64 = 0.0;
    let mut span: f64 = 0.0;
    let mut scale: f64 = 0.0;
    'cycle2: loop {
        total = {
            let value = 0.0f64;
            span = value;
            value
        };
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    total += (*(&raw mut sizes as *mut f64).offset(i as isize)) * 1.35f64;
                    span = fmax(
                        span,
                        (paper_text_width(*lines.offset(i as isize), i < label.names, false)
                            * (*(&raw mut sizes as *mut f64).offset(i as isize))
                            * 1.04f64),
                    );
                }
                i += 1;
            }
        }
        scale = fmin(
            1.0f64,
            fmin(
                (size.x * 0.92f64) / fmax(1.0f64, span),
                (size.y * 0.9f64) / total,
            ),
        );
        if !get(spec, c"x".as_ptr().cast_mut()).is_null()
            || !get(spec, c"y".as_ptr().cast_mut()).is_null()
            || !get(spec, c"size".as_ptr().cast_mut()).is_null()
        {
            scale = 1.0f64;
        }
        if scale >= 0.55f64 || n == 1 {
            break 'cycle2;
        }
        n -= 1;
    }
    scale = fmax(0.55f64, scale);
    let angle: f64 =
        (fmod(num(spec, c"angle".as_ptr().cast_mut()), 360.0f64) * 3.141592653589793f64) / 180.0f64;
    if get(spec, c"x".as_ptr().cast_mut()).is_null()
        && get(spec, c"y".as_ptr().cast_mut()).is_null()
        && (*room).n >= 3
    {
        scale *= place_caption(
            d,
            room,
            &raw mut anchor,
            angle,
            span * scale,
            total * scale,
            (get(spec, c"size".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
        );
    }
    (*d).label_anchor = anchor;
    (*d).label_size = height * scale;
    span *= scale;
    total *= scale;
    owner_layer(d, tag, c"room-labels".as_ptr().cast_mut());
    let mut mask: bool = false;
    if ((*d).has_roof as i32) != 0
        && !(*d).dc.is_null()
        && get(spec, c"x".as_ptr().cast_mut()).is_null()
        && get(spec, c"y".as_ptr().cast_mut()).is_null()
        && (*text(spec, c"fill".as_ptr().cast_mut())) == 0
    {
        let box_: FrameLabelBox = FrameLabelBox {
            center: anchor,
            axis: rotate(v(1.0f64, 0.0f64), angle),
            half_width: span * 0.5f64,
            half_height: total * 0.5f64,
            wall: false,
        };
        {
            let mut i: i32 = (*d).roof_start;
            'cycle4: while i < (*d).roof_end {
                if note_overlap(box_, *(*d).obstacles.offset(i as isize)) {
                    mask = true;
                    break 'cycle4;
                }
                i += 1;
            }
        }
    }
    if (flag(spec, c"border".as_ptr().cast_mut()) as i32) != 0
        || (*text(spec, c"fill".as_ptr().cast_mut()) as i32) != 0
        || (mask as i32) != 0
    {
        let mut corners: [V; 4] = [zeroed::<V>(); 4];
        footprint(
            anchor,
            angle,
            span + 6.0f64,
            total + 3.0f64,
            &raw mut corners as *mut V,
        );
        let mut back: u32 = if (*text(spec, c"fill".as_ptr().cast_mut()) as i32) != 0 {
            rgb(color(text(spec, c"fill".as_ptr().cast_mut()), 16777215u32))
        } else {
            4294967295u32
        };
        if mask {
            back = if (visible(plan(), c"rooms".as_ptr().cast_mut(), false) as i32) != 0 {
                rgb(room_back(tag))
            } else {
                palette.background
            };
        }
        path(
            d,
            &raw mut corners as *mut V,
            4,
            true,
            (if (flag(spec, c"border".as_ptr().cast_mut()) as i32) != 0 {
                ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16))
            } else {
                4294967295u32
            }),
            back,
            1,
        );
    }
    let mut y: f64 = (-total) * 0.5f64;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                owner_layer(
                    d,
                    tag,
                    if (*lines.offset(i as isize)) == (&raw mut label.measure as *mut i8) {
                        c"room-dims".as_ptr().cast_mut()
                    } else {
                        c"room-labels".as_ptr().cast_mut()
                    },
                );
                let h0: f64 = (*(&raw mut sizes as *mut f64).offset(i as isize)) * scale;
                let pos: V = add(anchor, rotate(v(0.0f64, y + h0 * 0.675f64), angle));
                styled_caption(
                    d,
                    pos,
                    *lines.offset(i as isize),
                    px(clamp(h0 * tool_zoom(), 3.0f64, 512.0f64)),
                    if i < label.names {
                        rgb(2959908u32)
                    } else {
                        rgb(5985350u32)
                    },
                    angle,
                    i < label.names,
                    false,
                    false,
                );
                y += h0 * 1.35f64;
            }
            i += 1;
        }
    }
}

unsafe fn caption_obstacles() -> Draw {
    let mut d: Draw = Draw {
        selecting: true,
        measuring: true,
        ..zeroed()
    };
    let p: *mut Json = plan();
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    opening_symbols(&raw mut d, p, ops);
    opening_labels(&raw mut d, p, ops);
    d.selecting = {
        let value = false;
        d.measuring = value;
        value
    };
    return d;
}

#[no_mangle]
pub unsafe extern "C" fn move_room_label(tag: *mut Json, target: *mut Json, delta: V) {
    let spec: *mut Json = get(tag, c"labelSpec".as_ptr().cast_mut());
    let mut start: V = xy(spec);
    let mut size: f64 = 0.0f64;
    if get(spec, c"x".as_ptr().cast_mut()).is_null()
        && get(spec, c"y".as_ptr().cast_mut()).is_null()
    {
        let index: i32 = room_index(tag);
        if index >= 0 {
            let room: *mut Room = app.faces.room.offset(index as isize);
            let mut d: Draw = caption_obstacles();
            d.measuring = true;
            room_caption(&raw mut d, room);
            if d.label_size > 0.0f64 {
                start = sub(d.label_anchor, (*room).label);
                if d.label_size + 1e-06f64
                    < number(
                        get(settings(plan()), c"roomLabels".as_ptr().cast_mut()),
                        c"size".as_ptr().cast_mut(),
                        9.0f64,
                    )
                {
                    size = d.label_size;
                }
            }
            free(d.obstacles as *mut c_void);
        }
    }
    let dest: *mut Json = ensure(target, c"labelSpec".as_ptr().cast_mut(), OBJECT);
    if size > 0.0f64 && get(spec, c"size".as_ptr().cast_mut()).is_null() {
        setnum(dest, c"size".as_ptr().cast_mut(), size);
    }
    setxy(dest, add(start, delta));
}

#[no_mangle]
pub unsafe extern "C" fn room_label_hit(tag: *mut Json, pos: V) -> bool {
    let index: i32 = room_index(tag);
    if index < 0 || tag.is_null() {
        return false;
    }
    let mut d: Draw = caption_obstacles();
    d.test = pos;
    room_caption(&raw mut d, app.faces.room.offset(index as isize));
    free(d.obstacles as *mut c_void);
    return d.hit == tag;
}

unsafe fn foundation_plan(d: *mut Draw) {
    let p: *mut Json = plan();
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let slabs: *mut Json = get(p, c"slabs".as_ptr().cast_mut());
    let piers: *mut Json = get(p, c"piers".as_ptr().cast_mut());
    if (flag(f, c"built".as_ptr().cast_mut()) as i32) != 0
        && (object_visible(p, f, c"foundation".as_ptr().cast_mut(), false) as i32) != 0
        && (((is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut()) as i32) != 0
            && (is(f, c"levelId".as_ptr().cast_mut(), level_id()) as i32) != 0)
            || ((is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut()) as i32) != 0
                && site_floor(p) == floor_data()))
    {
        let layout: *mut Json = foundation_layout(p);
        let beams: *mut Json = get(layout, c"beams".as_ptr().cast_mut());
        let pads: *mut Json = get(layout, c"piers".as_ptr().cast_mut());
        let rings: *mut Json = get(layout, c"loops".as_ptr().cast_mut());
        owner(d, f);
        {
            let mut i: i32 = 0;
            while i < count(rings) {
                {
                    let ring: *mut Json = at(rings, i);
                    let q: *mut V = points(ring);
                    path(
                        d,
                        q,
                        count(ring),
                        true,
                        ((((131u8 as i32) | (((127u8 as u16) as i32) << 8)) as u32)
                            | ((118u8 as u32) << 16)),
                        4294967295u32,
                        1,
                    );
                    if (is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut()) as i32) != 0
                        && (visible(p, c"footings".as_ptr().cast_mut(), false) as i32) != 0
                    {
                        let inner: *mut V = (resize(
                            null_mut::<c_void>(),
                            ((count(ring) as usize) * size_of::<V>()),
                        ) as *mut V);
                        if offset_ring(
                            q,
                            count(ring),
                            number(f, c"footingWidth".as_ptr().cast_mut(), 16.0f64),
                            inner,
                        ) {
                            path(
                                d,
                                inner,
                                count(ring),
                                true,
                                ((((148u8 as i32) | (((145u8 as u16) as i32) << 8)) as u32)
                                    | ((135u8 as u32) << 16)),
                                4294967295u32,
                                1,
                            );
                        }
                        free(inner as *mut c_void);
                    }
                    free(q as *mut c_void);
                }
                i += 1;
            }
        }
        let bearing: *mut Json = get(layout, c"bearing".as_ptr().cast_mut());
        if visible(p, c"footings".as_ptr().cast_mut(), false) {
            {
                let mut i: i32 = 0;
                while i < count(bearing) {
                    {
                        let line: *mut Json = at(bearing, i);
                        let mut q: [V; 4] = [zeroed::<V>(); 4];
                        let a: V = pt(line, c"a".as_ptr().cast_mut());
                        let b: V = pt(line, c"b".as_ptr().cast_mut());
                        footprint(
                            mul(add(a, b), 0.5f64),
                            atan2(b.y - a.y, b.x - a.x),
                            dist(a, b),
                            number(f, c"footingWidth".as_ptr().cast_mut(), 16.0f64),
                            &raw mut q as *mut V,
                        );
                        path(
                            d,
                            &raw mut q as *mut V,
                            4,
                            true,
                            ((((148u8 as i32) | (((145u8 as u16) as i32) << 8)) as u32)
                                | ((135u8 as u32) << 16)),
                            4294967295u32,
                            1,
                        );
                    }
                    i += 1;
                }
            }
        }
        {
            let mut i: i32 = 0;
            while i < count(beams) {
                segment(
                    d,
                    pt(at(beams, i), c"a".as_ptr().cast_mut()),
                    pt(at(beams, i), c"b".as_ptr().cast_mut()),
                    ((((144u8 as i32) | (((120u8 as u16) as i32) << 8)) as u32)
                        | ((91u8 as u32) << 16)),
                    px(clamp(4.5f64 * tool_zoom(), 1.0f64, 256.0f64)),
                );
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < count(pads) {
                {
                    let pad: *mut Json = at(pads, i);
                    let mut q: [V; 32] = [zeroed::<V>(); 32];
                    footprint(
                        xy(pad),
                        0.0f64,
                        pier_pad(f),
                        pier_pad(f),
                        &raw mut q as *mut V,
                    );
                    path(
                        d,
                        &raw mut q as *mut V,
                        4,
                        true,
                        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                            | ((38u8 as u32) << 16)),
                        ((((231u8 as i32) | (((226u8 as u16) as i32) << 8)) as u32)
                            | ((216u8 as u32) << 16)),
                        1,
                    );
                    setnum(
                        pad,
                        c"width".as_ptr().cast_mut(),
                        number(f, c"pierDiameter".as_ptr().cast_mut(), 12.0f64),
                    );
                    pier_outline(pad, &raw mut q as *mut V);
                    path(
                        d,
                        &raw mut q as *mut V,
                        32,
                        true,
                        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                            | ((38u8 as u32) << 16)),
                        ((((181u8 as i32) | (((178u8 as u16) as i32) << 8)) as u32)
                            | ((172u8 as u32) << 16)),
                        1,
                    );
                }
                i += 1;
            }
        }
        drop(layout);
    }
    if visible(p, c"footings".as_ptr().cast_mut(), false) {
        let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle5: while i < count(walls) {
                {
                    let w: *mut Json = at(walls, i);
                    if !here(w) || !has_footing(p, w) {
                        {
                            i += 1;
                            continue 'cycle5;
                        }
                    }
                    let mut q: [V; 4] = [zeroed::<V>(); 4];
                    footing_corners(p, w, &raw mut app.faces, &raw mut q as *mut V);
                    owner(d, w);
                    path(
                        d,
                        &raw mut q as *mut V,
                        4,
                        true,
                        ((((148u8 as i32) | (((145u8 as u16) as i32) << 8)) as u32)
                            | ((135u8 as u32) << 16)),
                        4294967295u32,
                        1,
                    );
                }
                i += 1;
            }
        }
    }
    {
        let mut pass: i32 = 0;
        while pass < 2 {
            {
                let mut i: i32 = 0;
                'cycle7: while i < count(slabs) {
                    {
                        let o: *mut Json = at(slabs, i);
                        let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                        if (!here(o)
                            || !object_visible(p, o, c"slabs".as_ptr().cast_mut(), false)
                            || (flag(o, c"hole".as_ptr().cast_mut()) as i32)
                                != ((pass == 1) as i32)
                            || count(pts) < 3)
                        {
                            {
                                i += 1;
                                continue 'cycle7;
                            }
                        }
                        owner(d, o);
                        let q: *mut V = points(pts);
                        let n: i32 = count(pts);
                        path(
                            d,
                            q,
                            n,
                            true,
                            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                                | ((38u8 as u32) << 16)),
                            (if pass != 0 {
                                ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                                    | ((255u8 as u32) << 16))
                            } else {
                                ((((228u8 as i32) | (((224u8 as u16) as i32) << 8)) as u32)
                                    | ((214u8 as u32) << 16))
                            }),
                            1,
                        );
                        let foot: *mut Json = get(o, c"footing".as_ptr().cast_mut());
                        if pass == 0
                            && !foot.is_null()
                            && (visible(p, c"footings".as_ptr().cast_mut(), false) as i32) != 0
                        {
                            let edge: *mut V =
                                (resize(null_mut::<c_void>(), (size_of::<V>() * (n as usize)))
                                    as *mut V);
                            if offset_ring(
                                q,
                                n,
                                num(foot, c"width".as_ptr().cast_mut())
                                    - num(foot, c"offset".as_ptr().cast_mut()),
                                edge,
                            ) {
                                path(
                                    d,
                                    edge,
                                    n,
                                    true,
                                    ((((137u8 as i32) | (((132u8 as u16) as i32) << 8)) as u32)
                                        | ((122u8 as u32) << 16)),
                                    4294967295u32,
                                    1,
                                );
                            }
                            if num(foot, c"offset".as_ptr().cast_mut()) != 0.0
                                && (offset_ring(
                                    q,
                                    n,
                                    -num(foot, c"offset".as_ptr().cast_mut()),
                                    edge,
                                ) as i32)
                                    != 0
                            {
                                path(
                                    d,
                                    edge,
                                    n,
                                    true,
                                    ((((137u8 as i32) | (((132u8 as u16) as i32) << 8)) as u32)
                                        | ((122u8 as u32) << 16)),
                                    4294967295u32,
                                    1,
                                );
                            }
                            free(edge as *mut c_void);
                        }
                        free(q as *mut c_void);
                    }
                    i += 1;
                }
            }
            pass += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle8: while i < count(piers) {
            {
                let o: *mut Json = at(piers, i);
                if !here(o) || !object_visible(p, o, c"footings".as_ptr().cast_mut(), false) {
                    {
                        i += 1;
                        continue 'cycle8;
                    }
                }
                let mut q: [V; 32] = [zeroed::<V>(); 32];
                let n: i32 = pier_outline(o, &raw mut q as *mut V);
                owner(d, o);
                path(
                    d,
                    &raw mut q as *mut V,
                    n,
                    true,
                    ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                        | ((38u8 as u32) << 16)),
                    ((((228u8 as i32) | (((224u8 as u16) as i32) << 8)) as u32)
                        | ((214u8 as u32) << 16)),
                    1,
                );
            }
            i += 1;
        }
    }
    owner(d, null_mut::<Json>());
}

unsafe fn arrow_head(d: *mut Draw, tip: V, dir: V, size: f64, ink: u32) {
    let back: V = sub(tip, mul(dir, size));
    let off: V = mul(perp(dir), size * 0.36f64);
    let mut q: [V; 3] = [tip, add(back, off), sub(back, off)];
    path(d, &raw mut q as *mut V, 3, true, ink, ink, 1);
}

unsafe fn upright_angle(dir: V) -> f64 {
    let mut r: f64 = atan2(dir.y, dir.x);
    if r > 3.141592653589793f64 * 0.5f64 {
        r -= 3.141592653589793f64;
    }
    if r < (-3.141592653589793f64) * 0.5f64 {
        r += 3.141592653589793f64;
    }
    return r;
}

unsafe fn note_axis_gap(a: FrameLabelBox, b: FrameLabelBox, u: V) -> bool {
    let sa: f64 = fabs(dot(a.axis, u)) * a.half_width + fabs(cross(a.axis, u)) * a.half_height;
    let sb: f64 = fabs(dot(b.axis, u)) * b.half_width + fabs(cross(b.axis, u)) * b.half_height;
    return fabs(dot(sub(a.center, b.center), u)) >= sa + sb;
}

#[no_mangle]
pub unsafe extern "C" fn note_overlap(a: FrameLabelBox, b: FrameLabelBox) -> bool {
    return !note_axis_gap(a, b, a.axis)
        && !note_axis_gap(a, b, perp(a.axis))
        && !note_axis_gap(a, b, b.axis)
        && !note_axis_gap(a, b, perp(b.axis));
}

unsafe fn note_inside(box_: FrameLabelBox, note: *mut FrameNote) -> bool {
    if (*note).points == 0 {
        return true;
    }
    let u: V = mul(box_.axis, box_.half_width);
    let n: V = mul(perp(box_.axis), box_.half_height);
    {
        let mut i: i32 = -1i32;
        while i <= 1 {
            {
                let end: V = add(box_.center, mul(u, i as f64));
                if !inside(add(end, n), (*note).region, (*note).points)
                    || !inside(sub(end, n), (*note).region, (*note).points)
                {
                    return false;
                }
            }
            i += 2;
        }
    }
    return true;
}

unsafe fn note_offset(zoom: f64) -> f64 {
    return 6.0f64 + (round(clamp(5.5f64 * zoom, 10.0f64, 32.0f64)) * 0.65f64) / zoom;
}

unsafe fn note_boxes(note: *mut FrameNote, at0: V, zoom: f64, out: *mut FrameLabelBox) {
    let u: V = unit((*note).u);
    let axis: V = rotate(v(1.0f64, 0.0f64), upright_angle(u));
    let size: f64 = round(clamp(5.5f64 * zoom, 10.0f64, 32.0f64)) / zoom;
    (*out.offset(0isize)) = FrameLabelBox {
        center: at0,
        axis: u,
        half_width: (*note).length * 0.5f64,
        half_height: 4.0f64,
        wall: false,
    };
    (*out.offset(1isize)) = FrameLabelBox {
        center: sub(at0, mul(perp(axis), note_offset(zoom))),
        axis: axis,
        half_width: (strlen(&raw mut (*note).label as *mut i8) as f64) * size * 0.28f64 + 1.5f64,
        half_height: size * 0.68f64 + 1.5f64,
        wall: false,
    };
}

#[no_mangle]
pub unsafe extern "C" fn frame_note_position(
    note: *mut FrameNote,
    obstacles: *mut FrameLabelBox,
    count0: i32,
    mut zoom: f64,
    budget: *mut i32,
    boxes: *mut FrameLabelBox,
) -> V {
    static mut along0: [f64; 5] = unsafe { [0.0f64, 0.3f64, -0.3f64, 0.6f64, -0.6f64] };
    static mut steps: [i32; 9] = unsafe { [0, 1, -1i32, 2, -2i32, 3, -3i32, 4, -4i32] };
    let axis: V = unit((*note).u);
    let mut fallback: V = (*note).pos;
    let mut found: bool = false;
    zoom = fmax(0.001f64, zoom);
    'to_done: {
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[f64; 5]>() / size_of::<f64>()) as i32)) {
                {
                    let mut j: i32 = 0;
                    'cycle2: while (j < ((size_of::<[i32; 9]>() / size_of::<i32>()) as i32)) {
                        {
                            if (*budget) <= 0 {
                                break 'to_done;
                            }
                            let c: V = add(
                                (*note).pos,
                                add(
                                    mul(
                                        axis,
                                        (*(&raw mut along0 as *mut f64).offset(i as isize))
                                            * (*note).length,
                                    ),
                                    mul(
                                        perp(axis),
                                        ((*(&raw mut steps as *mut i32).offset(j as isize)) * 16)
                                            as f64,
                                    ),
                                ),
                            );
                            note_boxes(note, c, zoom, boxes);
                            *budget -= 1 + (*note).points;
                            if !note_inside(*boxes.offset(0isize), note)
                                || !note_inside(*boxes.offset(1isize), note)
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !found {
                                fallback = c;
                                found = true;
                            }
                            let mut hit: bool = false;
                            {
                                let mut k: i32 = 0;
                                'cycle3: while k < count0 {
                                    {
                                        if {
                                            let place = budget;
                                            *place -= 1;
                                            *place
                                        } <= 0
                                        {
                                            break 'to_done;
                                        }
                                        if (note_overlap(
                                            *obstacles.offset(k as isize),
                                            *boxes.offset(1isize),
                                        ) as i32)
                                            != 0
                                            || (!(*obstacles.offset(k as isize)).wall
                                                && (note_overlap(
                                                    *obstacles.offset(k as isize),
                                                    *boxes.offset(0isize),
                                                )
                                                    as i32)
                                                    != 0)
                                        {
                                            hit = true;
                                            break 'cycle3;
                                        }
                                    }
                                    k += 1;
                                }
                            }
                            if !hit {
                                return c;
                            }
                        }
                        j += 1;
                    }
                }
                i += 1;
            }
        }
    }
    note_boxes(note, fallback, zoom, boxes);
    return fallback;
}

unsafe fn framing_arrow(d: *mut Draw, a: V, b: V, text0: *mut i8, group: i32, ink: u32) {
    let u: V = unit(sub(b, a));
    let angle: f64 = upright_angle(u);
    if group == FRAME_CEILING {
        dashed(d, a, b, ink);
    } else {
        segment(d, a, b, ink, 1);
    }
    let size: f64 = fmin(
        dist(a, b) * 0.25f64,
        clamp(9.0f64 / tool_zoom(), 3.0f64, 9.0f64),
    );
    arrow_head(d, b, u, size, ink);
    if group != FRAME_ROOF {
        arrow_head(d, a, mul(u, -1i32 as f64), size, ink);
    }
    let font: i32 = px(clamp(5.5f64 * tool_zoom(), 10.0f64, 32.0f64));
    let pos: V = add(
        mul(add(a, b), 0.5f64),
        rotate(v(0.0f64, -note_offset(tool_zoom())), angle),
    );
    styled_caption(d, pos, text0, font, ink, angle, false, false, true);
}

unsafe fn frame_line_plan(d: *mut Draw, line: *mut Json, labels: bool) {
    let a: V = pt(line, c"a".as_ptr().cast_mut());
    let b: V = pt(line, c"b".as_ptr().cast_mut());
    let mut ink: u32 = rgb(3108767u32);
    if is(
        line,
        c"kind".as_ptr().cast_mut(),
        c"reference-marker".as_ptr().cast_mut(),
    ) {
        let mut q: [V; 18] = [zeroed::<V>(); 18];
        let radius: f64 = fmax(5.0f64, 4.0f64 / tool_zoom());
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[V; 18]>() / size_of::<V>()) as i32)) {
                (*(&raw mut q as *mut V).offset(i as isize)) = add(
                    a,
                    rotate(
                        v(radius, 0.0f64),
                        ((((i * 2) as f64) * 3.141592653589793f64)
                            / (((size_of::<[V; 18]>() / size_of::<V>()) as i32) as f64)),
                    ),
                );
                i += 1;
            }
        }
        path(
            d,
            &raw mut q as *mut V,
            ((size_of::<[V; 18]>() / size_of::<V>()) as i32),
            true,
            ink,
            rgb(15068660u32),
            1,
        );
        segment(
            d,
            sub(a, v(1.6f64 * radius, 0.0f64)),
            add(a, v(1.6f64 * radius, 0.0f64)),
            ink,
            1,
        );
        segment(
            d,
            sub(a, v(0.0f64, 1.6f64 * radius)),
            add(a, v(0.0f64, 1.6f64 * radius)),
            ink,
            1,
        );
        caption(
            d,
            add(
                a,
                v(
                    radius + 9.0f64 / tool_zoom(),
                    (-radius) - 5.0f64 / tool_zoom(),
                ),
            ),
            c"FR".as_ptr().cast_mut(),
            px(clamp(5.0f64 * tool_zoom(), 10.0f64, 32.0f64)),
            ink,
        );
        return;
    }
    if dist(a, b) < 0.5f64 {
        return;
    }
    if is(
        line,
        c"kind".as_ptr().cast_mut(),
        c"joist-direction".as_ptr().cast_mut(),
    ) {
        let mut label: [i8; 88] = [0; 88];
        joist_line_label(line, &raw mut label as *mut i8);
        framing_arrow(
            d,
            a,
            b,
            if (labels as i32) != 0 {
                (&raw mut label as *mut i8)
            } else {
                c"".as_ptr().cast_mut()
            },
            FRAME_FLOOR,
            ink,
        );
        return;
    }
    let bearing: bool = is(
        line,
        c"kind".as_ptr().cast_mut(),
        c"bearing-line".as_ptr().cast_mut(),
    );
    if !bearing {
        ink = rgb(7226144u32);
    }
    dashed(d, a, b, ink);
    if labels {
        let title: *mut i8 = if (bearing as i32) != 0 {
            c"BEARING LINE".as_ptr().cast_mut()
        } else {
            (if (is(
                line,
                c"kind".as_ptr().cast_mut(),
                c"floor-truss".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"FLOOR TRUSS".as_ptr().cast_mut()
            } else {
                (if (is(
                    line,
                    c"kind".as_ptr().cast_mut(),
                    c"roof-truss".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    c"ROOF TRUSS".as_ptr().cast_mut()
                } else {
                    (if (is(
                        line,
                        c"kind".as_ptr().cast_mut(),
                        c"girder-truss".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        c"GIRDER TRUSS".as_ptr().cast_mut()
                    } else {
                        c"BLOCKING".as_ptr().cast_mut()
                    })
                })
            })
        };
        let angle: f64 = upright_angle(sub(b, a));
        let size: i32 = px(clamp(5.0f64 * tool_zoom(), 10.0f64, 32.0f64));
        rotated_caption(
            d,
            add(
                mul(add(a, b), 0.5f64),
                rotate(v(0.0f64, (-size as f64) / tool_zoom()), angle),
            ),
            title,
            size,
            ink,
            angle,
        );
    }
}

unsafe fn note_clear(d: *mut Draw, box_: FrameLabelBox) -> bool {
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*d).n_obstacles {
            {
                if (*d).note_budget <= 0 {
                    break 'cycle1;
                }
                (*d).note_budget -= 1;
                if !(*(*d).obstacles.offset(i as isize)).wall
                    && (note_overlap(box_, *(*d).obstacles.offset(i as isize)) as i32) != 0
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn member_label(d: *mut Draw, m: *mut Timber) {
    let a: V = v((*m).a.x, (*m).a.z);
    let b: V = v((*m).b.x, (*m).b.z);
    let angle: f64 = upright_angle(sub(b, a));
    let axis: V = rotate(v(1.0f64, 0.0f64), angle);
    let mut at0: V = mul(add(a, b), 0.5f64);
    let size: i32 = px(clamp(4.5f64 * tool_zoom(), 9.0f64, 32.0f64));
    let height: f64 = (size as f64) / tool_zoom();
    let mut half: f64 = (*m).width * 0.5f64;
    if !(*m).parent.is_null() && strcmp((*m).role, c"header".as_ptr().cast_mut()) == 0 {
        at0 = closest(
            at0,
            pt((*m).parent, c"a".as_ptr().cast_mut()),
            pt((*m).parent, c"b".as_ptr().cast_mut()),
        );
        half = num((*m).parent, c"thickness".as_ptr().cast_mut()) * 0.5f64;
    }
    let delta: V = mul(perp(axis), half + 1.5f64 + height * 0.65f64);
    let mut box_: FrameLabelBox = FrameLabelBox {
        center: sub(at0, delta),
        axis: axis,
        half_width: (strlen(&raw mut (*m).label as *mut i8) as f64) * height * 0.28f64 + 1.5f64,
        half_height: height * 0.68f64 + 1.5f64,
        wall: false,
    };
    let mut center: V = box_.center;
    if !note_clear(d, box_) {
        box_.center = add(at0, delta);
        if note_clear(d, box_) {
            center = box_.center;
        }
    }
    styled_caption(
        d,
        center,
        &raw mut (*m).label as *mut i8,
        size,
        rgb(6044188u32),
        angle,
        false,
        false,
        true,
    );
}

unsafe fn framing_plan(d: *mut Draw) {
    let p: *mut Json = plan();
    let lines: *mut Json = get(p, c"framingLines".as_ptr().cast_mut());
    let labels: bool = visible(p, c"framing-labels".as_ptr().cast_mut(), false);
    if (visible(p, c"framing".as_ptr().cast_mut(), false) as i32) != 0
        || (labels as i32) != 0
        || count(get(p, c"framingMembers".as_ptr().cast_mut())) != 0
    {
        let mut f: HouseFrame = build_frame(p, FRAME_EVERY as u32, false, level_id());
        let mut current: Timber = zeroed::<Timber>();
        let active: bool = !app.preview_member.is_null()
            && (selected(app.preview_member) as i32) != 0
            && (read_timber(p, app.preview_member, &raw mut current) as i32) != 0;
        {
            let mut i: i32 = 0;
            'cycle1: while i < f.n {
                {
                    let mut m: Timber = *f.items.offset(i as isize);
                    let live: bool = (active as i32) != 0
                        && m.source.is_null()
                        && (timber_matches(&raw mut m, &raw mut current) as i32) != 0;
                    if (*d).dc.is_null() && m.source.is_null() && !live {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if !frame_plan_member(&raw mut m) || !frame_visible(p, &raw mut m, true) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if !m.source.is_null()
                        && !get(m.source, c"a".as_ptr().cast_mut()).is_null()
                        && (*d).dc.is_null()
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    owner_layer(
                        d,
                        if (live as i32) != 0 {
                            app.preview_member
                        } else {
                            m.source
                        },
                        if !m.source.is_null() {
                            null_mut::<i8>()
                        } else {
                            c"framing".as_ptr().cast_mut()
                        },
                    );
                    if !(*d).writer.is_null() && m.source.is_null() {
                        dxf_layer((*d).writer, c"framing".as_ptr().cast_mut(), false);
                    }
                    let mut q: [V; 8] = [zeroed::<V>(); 8];
                    let n: i32 = timber_outline(&raw mut m, &raw mut q as *mut V);
                    if n < 3 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let header: bool = strcmp(m.role, c"header".as_ptr().cast_mut()) == 0;
                    let stud: bool =
                        m.group == FRAME_WALL && fabs(m.b.y - m.a.y) > 1.0f64 && !m.plumb;
                    let ink: u32 = rgb((if (header as i32) != 0 || (stud as i32) != 0 {
                        7226144
                    } else {
                        (if m.group == FRAME_ROOF {
                            9065776
                        } else {
                            10118452
                        })
                    }) as u32);
                    if !(*d).dc.is_null()
                        && !(*d).selected
                        && ((header as i32) != 0
                            || strcmp(m.role, c"ceiling-joist".as_ptr().cast_mut()) == 0)
                    {
                        {
                            let mut j: i32 = 0;
                            while j < n {
                                dashed(
                                    d,
                                    *(&raw mut q as *mut V).offset(j as isize),
                                    *(&raw mut q as *mut V).offset(((j + 1) % n) as isize),
                                    ink,
                                );
                                j += 1;
                            }
                        }
                    } else {
                        path(
                            d,
                            &raw mut q as *mut V,
                            n,
                            true,
                            ink,
                            if ((*d).selected as i32) != 0 {
                                rgb(11784191u32)
                            } else {
                                (if (stud as i32) != 0 {
                                    rgb(16052976u32)
                                } else {
                                    (if !(*d).dc.is_null() {
                                        4294967295u32
                                    } else {
                                        ink
                                    })
                                })
                            },
                            1,
                        );
                    }
                    if (stud as i32) != 0 && n == 4 && tool_zoom() * m.width > 2.5f64 {
                        segment(
                            d,
                            *(&raw mut q as *mut V).offset(0isize),
                            *(&raw mut q as *mut V).offset(2isize),
                            ink,
                            1,
                        );
                        segment(
                            d,
                            *(&raw mut q as *mut V).offset(1isize),
                            *(&raw mut q as *mut V).offset(3isize),
                            ink,
                            1,
                        );
                    }
                }
                i += 1;
            }
        }
        owner(d, null_mut::<Json>());
        if !(*d).dc.is_null() && (labels as i32) != 0 {
            if !(*d).samples.is_null() {
                (*d).sample = ensure((*d).samples, c"framing-labels".as_ptr().cast_mut(), OBJECT);
            }
            if !(*d).writer.is_null() {
                dxf_layer((*d).writer, c"framing-labels".as_ptr().cast_mut(), false);
            }
            {
                let mut i: i32 = 0;
                while i < f.n {
                    {
                        let m: *mut Timber = f.items.offset(i as isize);
                        if ((*(&raw mut (*m).label as *mut i8).offset(0isize) as i32) != 0
                            && (*m).span <= 0.0f64
                            && (frame_plan_member(m) as i32) != 0)
                        {
                            member_label(d, m);
                        }
                    }
                    i += 1;
                }
            }
            {
                let mut pass: i32 = 0;
                while pass < 2 {
                    {
                        let mut i: i32 = 0;
                        'cycle5: while i < f.count {
                            {
                                let note: *mut FrameNote = f.notes.offset(i as isize);
                                if (((*note).group == FRAME_ROOF) as i32) != ((pass == 0) as i32) {
                                    {
                                        i += 1;
                                        continue 'cycle5;
                                    }
                                }
                                let arm: V = mul((*note).u, (*note).length * 0.5f64);
                                let mut boxes: [FrameLabelBox; 2] = [zeroed::<FrameLabelBox>(); 2];
                                let pos: V = frame_note_position(
                                    note,
                                    (*d).obstacles,
                                    (*d).n_obstacles,
                                    tool_zoom(),
                                    &raw mut (*d).note_budget,
                                    &raw mut boxes as *mut FrameLabelBox,
                                );
                                note_obstacle(
                                    d,
                                    *(&raw mut boxes as *mut FrameLabelBox).offset(0isize),
                                );
                                framing_arrow(
                                    d,
                                    sub(pos, arm),
                                    add(pos, arm),
                                    &raw mut (*note).label as *mut i8,
                                    (*note).group,
                                    rgb(6044188u32),
                                );
                            }
                            i += 1;
                        }
                    }
                    pass += 1;
                }
            }
        }
        free_frame(&raw mut f);
    }
    {
        let mut j: i32 = 0;
        'cycle6: while j < count(lines) {
            {
                let line: *mut Json = at(lines, j);
                if !here(line) || !object_visible(p, line, framing_line_layer(line), false) {
                    {
                        j += 1;
                        continue 'cycle6;
                    }
                }
                owner(d, line);
                frame_line_plan(
                    d,
                    line,
                    (labels as i32) != 0 || !visible(p, c"framing".as_ptr().cast_mut(), false),
                );
            }
            j += 1;
        }
    }
    owner(d, null_mut::<Json>());
}

unsafe fn cabinet_plan(d: *mut Draw, o: *mut Json) {
    let c: Cabinet = cabinet(plan(), o);
    let mut fp: Footprint = cabinet_outline(c, false);
    let ink: u32 =
        ((((73u8 as i32) | (((67u8 as u16) as i32) << 8)) as u32) | ((59u8 as u32) << 16));
    let fill: u32 = (if (c.wall as i32) != 0 {
        4294967295u32
    } else {
        (if (c.filler as i32) != 0 {
            ((((214u8 as i32) | (((203u8 as u16) as i32) << 8)) as u32) | ((185u8 as u32) << 16))
        } else {
            ((((243u8 as i32) | (((239u8 as u16) as i32) << 8)) as u32) | ((231u8 as u32) << 16))
        })
    });
    path(
        d,
        &raw mut fp.pt as *mut V,
        fp.n,
        true,
        ink,
        (if !(*d).dc.is_null() {
            fill
        } else {
            ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16))
        }),
        1,
    );
    {
        let mut i: i32 = 0;
        while i < fp.n {
            if (*(&raw mut fp.edge as *mut i32).offset(i as isize)) == CAB_FRONT {
                let a: V = *(&raw mut fp.pt as *mut V).offset(i as isize);
                let b: V = *(&raw mut fp.pt as *mut V).offset(((i + 1) % fp.n) as isize);
                let off: V = mul(perp(unit(sub(b, a))), 0.8f64);
                segment(d, add(a, off), add(b, off), ink, 1);
            }
            i += 1;
        }
    }
    if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
        && (is(
            c.props,
            c"cornerType".as_ptr().cast_mut(),
            c"lazy-susan".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let mut arc: [V; 28] = [zeroed::<V>(); 28];
        let radius: f64 = 0.37f64 * fmin(c.width, c.depth);
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[V; 28]>() / size_of::<V>()) as i32)) {
                (*(&raw mut arc as *mut V).offset(i as isize)) = add(
                    c.center,
                    rotate(
                        v(radius, 0.0f64),
                        ((2.0f64 * 3.141592653589793f64 * (i as f64))
                            / (((size_of::<[V; 28]>() / size_of::<V>()) as i32) as f64)),
                    ),
                );
                i += 1;
            }
        }
        path(
            d,
            &raw mut arc as *mut V,
            ((size_of::<[V; 28]>() / size_of::<V>()) as i32),
            true,
            ((((153u8 as i32) | (((142u8 as u16) as i32) << 8)) as u32) | ((125u8 as u32) << 16)),
            4294967295u32,
            1,
        );
    }
    if (c.island as i32) != 0 && c.seat > 0.0f64 {
        segment(
            d,
            cabinet_xy(c, (-c.width) * 0.5f64, c.seat - c.depth * 0.5f64),
            cabinet_xy(c, c.width * 0.5f64, c.seat - c.depth * 0.5f64),
            ink,
            1,
        );
    }
    let mut basins: [Basin; 2] = [zeroed::<Basin>(); 2];
    let n: i32 = cabinet_basins(c, &raw mut basins as *mut Basin);
    {
        let mut j: i32 = 0;
        while j < n {
            {
                let b: Basin = *(&raw mut basins as *mut Basin).offset(j as isize);
                let pts: *mut Json = basin_outline(c, b, 0.0f64);
                let q: *mut V = points(pts);
                path(
                    d,
                    q,
                    count(pts),
                    true,
                    ink,
                    ((((220u8 as i32) | (((226u8 as u16) as i32) << 8)) as u32)
                        | ((227u8 as u32) << 16)),
                    1,
                );
                free(q as *mut c_void);
                drop(pts);
                if b.show_faucet {
                    let tap: V = cabinet_xy(c, b.faucet.x, b.faucet.y);
                    segment(
                        d,
                        tap,
                        add(
                            tap,
                            mul(c.d, (if (c.vanity as i32) != 0 { 4 } else { 6 }) as f64),
                        ),
                        ink,
                        2,
                    );
                }
                {
                    let mut k: i32 = 0;
                    while (k < (if (b.cooktop as i32) != 0 { 4 } else { 1 })) {
                        {
                            let center: V = cabinet_xy(
                                c,
                                b.center.x
                                    + (if (b.cooktop as i32) != 0 {
                                        (((if (k & 1) != 0 { 1 } else { (-1i32) }) as f64)
                                            * b.w
                                            * 0.25f64)
                                    } else {
                                        0.0f64
                                    }),
                                b.center.y
                                    + (if (b.cooktop as i32) != 0 {
                                        (((if (k & 2) != 0 { 1 } else { (-1i32) }) as f64)
                                            * b.d
                                            * 0.24f64)
                                    } else {
                                        0.0f64
                                    }),
                            );
                            let mut ring: [V; 18] = [zeroed::<V>(); 18];
                            {
                                let mut i: i32 = 0;
                                while (i < ((size_of::<[V; 18]>() / size_of::<V>()) as i32)) {
                                    (*(&raw mut ring as *mut V).offset(i as isize)) = add(
                                        center,
                                        rotate(
                                            v(
                                                if (b.cooktop as i32) != 0 {
                                                    (b.d * 0.16f64)
                                                } else {
                                                    0.7f64
                                                },
                                                0.0f64,
                                            ),
                                            ((2.0f64 * 3.141592653589793f64 * (i as f64))
                                                / (((size_of::<[V; 18]>() / size_of::<V>()) as i32)
                                                    as f64)),
                                        ),
                                    );
                                    i += 1;
                                }
                            }
                            path(
                                d,
                                &raw mut ring as *mut V,
                                ((size_of::<[V; 18]>() / size_of::<V>()) as i32),
                                true,
                                ink,
                                4294967295u32,
                                1,
                            );
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
    let doors: bool = flag(c.props, c"openDoors".as_ptr().cast_mut());
    let drawers0: bool = flag(c.props, c"openDrawers".as_ptr().cast_mut());
    let closed: bool = flag(
        get(settings(plan()), c"cabinets".as_ptr().cast_mut()),
        c"showClosedFronts".as_ptr().cast_mut(),
    );
    if (doors as i32) != 0 || (drawers0 as i32) != 0 || (closed as i32) != 0 {
        let mut size: i32 = 0;
        let faces: *mut CabinetFace = all_cabinet_faces(plan(), c, &raw mut size);
        {
            let mut i: i32 = 0;
            while i < size {
                {
                    let item: CabinetFace = *faces.offset(i as isize);
                    let a: V = item.a;
                    let b: V = item.b;
                    if closed {
                        segment(d, a, b, ink, 2);
                    }
                    let mut sign: f64 =
                        ((if cross(c.u, c.d) < 0.0f64 { (-1i32) } else { 1 }) as f64);
                    if strcmp(c.type_, c"wall-corner".as_ptr().cast_mut()) == 0
                        || strcmp(c.type_, c"end".as_ptr().cast_mut()) == 0
                        || (strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
                            && !is(
                                c.props,
                                c"cornerType".as_ptr().cast_mut(),
                                c"blind".as_ptr().cast_mut(),
                            ))
                    {
                        sign = 1.0f64;
                    }
                    if (doors as i32) != 0 && strcmp(item.kind, c"door".as_ptr().cast_mut()) == 0 {
                        let hinge: V = if (item.left as i32) != 0 { a } else { b };
                        let arm: V = sub(if (item.left as i32) != 0 { b } else { a }, hinge);
                        let mut sweep: [V; 17] = [zeroed::<V>(); 17];
                        let angle: f64 = ((clamp(
                            number(c.props, c"swingAngle".as_ptr().cast_mut(), 90.0f64),
                            0.0f64,
                            180.0f64,
                        ) * 3.141592653589793f64)
                            / 180.0f64)
                            * ((if (item.left as i32) != 0 { 1 } else { (-1i32) }) as f64)
                            * sign;
                        {
                            let mut j: i32 = 0;
                            while (j < ((size_of::<[V; 17]>() / size_of::<V>()) as i32)) {
                                (*(&raw mut sweep as *mut V).offset(j as isize)) = add(
                                    hinge,
                                    rotate(
                                        arm,
                                        (((j as f64) * angle)
                                            / ((((size_of::<[V; 17]>() / size_of::<V>()) as i32)
                                                - 1)
                                                as f64)),
                                    ),
                                );
                                j += 1;
                            }
                        }
                        segment(
                            d,
                            hinge,
                            (*(&raw mut sweep as *mut V).offset(
                                (((size_of::<[V; 17]>() / size_of::<V>()) as i32) - 1) as isize,
                            )),
                            ink,
                            2,
                        );
                        path(
                            d,
                            &raw mut sweep as *mut V,
                            ((size_of::<[V; 17]>() / size_of::<V>()) as i32),
                            false,
                            ((((129u8 as i32) | (((124u8 as u16) as i32) << 8)) as u32)
                                | ((119u8 as u32) << 16)),
                            4294967295u32,
                            1,
                        );
                    }
                    if (drawers0 as i32) != 0
                        && strcmp(item.kind, c"drawer".as_ptr().cast_mut()) == 0
                    {
                        let reach: V = mul(
                            perp(unit(sub(b, a))),
                            sign * fmax(1.0f64, c.depth - 4.0f64) * 0.75f64,
                        );
                        let mut drawer: [V; 4] = [a, b, add(b, reach), add(a, reach)];
                        path(d, &raw mut drawer as *mut V, 4, true, ink, 4294967295u32, 1);
                    }
                }
                i += 1;
            }
        }
        free(faces as *mut c_void);
    }
    if (object_visible(plan(), o, c"cabinet-labels".as_ptr().cast_mut(), false) as i32) != 0
        && (!(*d).samples.is_null() || tool_zoom() * c.width > 22.0f64)
    {
        owner_layer(d, o, c"cabinet-labels".as_ptr().cast_mut());
        let mut label: [i8; 128] = [0; 128];
        cabinet_label(plan(), o, &raw mut label as *mut i8);
        let angle: f64 = remainder(
            num(o, c"rotation".as_ptr().cast_mut()),
            3.141592653589793f64,
        );
        let at0: V = cabinet_xy(
            c,
            0.0f64,
            if n != 0 {
                ((-c.depth) * 0.35f64)
            } else {
                0.0f64
            },
        );
        rotated_caption(
            d,
            at0,
            &raw mut label as *mut i8,
            clamp(3.0f64 * tool_zoom(), 9.0f64, 22.0f64) as i32,
            ink,
            angle,
        );
    }
}

unsafe fn kitchen_plan(d: *mut Draw) {
    let mut k: Kitchen = counter_runs(plan(), floor_data());
    let edge: u32 =
        ((((105u8 as i32) | (((95u8 as u16) as i32) << 8)) as u32) | ((81u8 as u32) << 16));
    {
        let mut i: i32 = 0;
        'cycle1: while i < k.nf {
            {
                let mut f: Filler = *k.fill.offset(i as isize);
                if !object_visible(plan(), f.owner, c"cabinets".as_ptr().cast_mut(), false) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                owner(
                    d,
                    (if ((*d).selecting as i32) != 0 {
                        null_mut::<Json>()
                    } else {
                        f.owner
                    }),
                );
                path(
                    d,
                    &raw mut f.pts as *mut V,
                    4,
                    true,
                    edge,
                    ((((214u8 as i32) | (((205u8 as u16) as i32) << 8)) as u32)
                        | ((191u8 as u32) << 16)),
                    1,
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < k.n {
            {
                let t: *mut Counter = k.tops.offset(i as isize);
                let o: *mut Json = (*t).owner;
                if !object_visible(plan(), o, c"cabinets".as_ptr().cast_mut(), false) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let automatic: bool = (cabinet_type(o) != (null_mut::<c_void>() as *mut Json));
                owner(
                    d,
                    (if (automatic as i32) != 0 {
                        null_mut::<Json>()
                    } else {
                        o
                    }),
                );
                let q: *mut V = points((*t).outline);
                let n: i32 = count((*t).outline);
                path(
                    d,
                    q,
                    n,
                    true,
                    edge,
                    (if (*d).dc.is_null() && !automatic {
                        ((((250u8 as i32) | (((246u8 as u16) as i32) << 8)) as u32)
                            | ((238u8 as u32) << 16))
                    } else {
                        4294967295u32
                    }),
                    1,
                );
                {
                    let mut j: i32 = 0;
                    while !(*t).waterfall.is_null() && j < n {
                        if *(*t).waterfall.offset(j as isize) {
                            segment(
                                d,
                                *q.offset(j as isize),
                                *q.offset(((j + 1) % n) as isize),
                                edge,
                                3,
                            );
                        }
                        j += 1;
                    }
                }
                if !automatic && (*text(o, c"label".as_ptr().cast_mut()) as i32) != 0 {
                    let mut box_: Bounds = zeroed::<Bounds>();
                    {
                        let mut j: i32 = 0;
                        while j < n {
                            include(&raw mut box_, *q.offset(j as isize));
                            j += 1;
                        }
                    }
                    caption(
                        d,
                        mul(add(box_.lo, box_.hi), 0.5f64),
                        text(o, c"label".as_ptr().cast_mut()),
                        12,
                        edge,
                    );
                }
                free(q as *mut c_void);
            }
            i += 1;
        }
    }
    let custom: *mut Json = get(plan(), c"countertops".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle5: while i < count(custom) {
            {
                let o: *mut Json = at(custom, i);
                if !here(o)
                    || !flag(o, c"hole".as_ptr().cast_mut())
                    || !object_visible(plan(), o, c"cabinets".as_ptr().cast_mut(), false)
                {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                owner(d, o);
                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                let q: *mut V = points(pts);
                path(
                    d,
                    q,
                    count(pts),
                    true,
                    edge,
                    ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                        | ((255u8 as u32) << 16)),
                    1,
                );
                free(q as *mut c_void);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle6: while i < k.ns {
            {
                let sp: Splash = *k.splash.offset(i as isize);
                if !object_visible(plan(), sp.owner, c"cabinets".as_ptr().cast_mut(), false) {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                owner(
                    d,
                    if !cabinet_type(sp.owner).is_null() {
                        null_mut::<Json>()
                    } else {
                        sp.owner
                    },
                );
                let shift: V = mul(sp.n, -sp.thickness);
                let mut pts: [V; 4] = [sp.a, sp.b, add(sp.b, shift), add(sp.a, shift)];
                path(
                    d,
                    &raw mut pts as *mut V,
                    4,
                    true,
                    edge,
                    ((((214u8 as i32) | (((208u8 as u16) as i32) << 8)) as u32)
                        | ((196u8 as u32) << 16)),
                    1,
                );
            }
            i += 1;
        }
    }
    free_kitchen(&raw mut k);
}

unsafe fn molding_paths(d: *mut Draw, include_locked: bool) {
    let p: *mut Json = plan();
    let lines: *mut Json = get(p, c"moldingPolylines".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(lines) {
            {
                let o: *mut Json = at(lines, i);
                let q: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                let skip: *mut Json = get(o, c"skip".as_ptr().cast_mut());
                if !here(o) || !object_visible(p, o, c"moldings".as_ptr().cast_mut(), false) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let n: i32 = count(q);
                let mut depth: f64 = molding_depth(o);
                let hidden: *mut bool = if count(skip) != 0 {
                    edge_flags(skip, n)
                } else {
                    null_mut::<bool>()
                };
                if ((((flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0
                    && polygon_signed_area(q) < 0.0f64) as i32)
                    != (flag(o, c"flip".as_ptr().cast_mut()) as i32))
                {
                    depth = -depth;
                }
                if include_locked {
                    (*d).owner = o;
                } else {
                    owner(d, o);
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while (j < n
                        - (if (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0 {
                            0
                        } else {
                            1
                        }))
                    {
                        {
                            let a: V = xy(at(q, j));
                            let b: V = xy(at(q, (j + 1) % n));
                            if !hidden.is_null() && (*hidden.offset(j as isize) as i32) != 0 {
                                if (*d).selected {
                                    dashed(d, a, b, palette.line);
                                }
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let off: V = mul(perp(unit(sub(b, a))), depth);
                            let mut band: [V; 4] = [a, b, add(b, off), add(a, off)];
                            path(
                                d,
                                &raw mut band as *mut V,
                                4,
                                true,
                                4294967295u32,
                                blend_color(
                                    palette.background,
                                    ((((176u8 as i32) | (((138u8 as u16) as i32) << 8)) as u32)
                                        | ((88u8 as u32) << 16)),
                                    0.28f64,
                                ),
                                1,
                            );
                            segment(
                                d,
                                a,
                                b,
                                ((((107u8 as i32) | (((79u8 as u16) as i32) << 8)) as u32)
                                    | ((46u8 as u32) << 16)),
                                2,
                            );
                        }
                        j += 1;
                    }
                }
                free(hidden as *mut c_void);
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pick_molding(pos: V) -> *mut Json {
    let mut d: Draw = Draw {
        test: pos,
        ..zeroed()
    };
    molding_paths(&raw mut d, true);
    return d.hit;
}

unsafe fn molding_plan(d: *mut Draw) {
    let p: *mut Json = plan();
    let trim: *mut Json = get(p, c"cornerTrims".as_ptr().cast_mut());
    molding_paths(d, false);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(trim) {
            {
                let o: *mut Json = at(trim, i);
                let mut q: [V; 6] = [zeroed::<V>(); 6];
                if !here(o)
                    || !object_visible(p, o, c"corner-trim".as_ptr().cast_mut(), false)
                    || !corner_outline(p, o, &raw mut app.faces, &raw mut q as *mut V)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                owner(d, o);
                path(
                    d,
                    &raw mut q as *mut V,
                    6,
                    true,
                    ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                        | ((38u8 as u32) << 16)),
                    (if (is(o, c"kind".as_ptr().cast_mut(), c"quoin".as_ptr().cast_mut()) as i32)
                        != 0
                    {
                        ((((195u8 as i32) | (((189u8 as u16) as i32) << 8)) as u32)
                            | ((173u8 as u32) << 16))
                    } else {
                        ((((248u8 as i32) | (((246u8 as u16) as i32) << 8)) as u32)
                            | ((238u8 as u32) << 16))
                    }),
                    1,
                );
            }
            i += 1;
        }
    }
}

unsafe fn camera_marker(d: *mut Draw, c: *mut Json, live: bool) {
    let s: *mut Json = get(c, c"section".as_ptr().cast_mut());
    let ink: u32 = (if (live as i32) != 0 {
        palette.line
    } else {
        ((((48u8 as i32) | (((86u8 as u16) as i32) << 8)) as u32) | ((126u8 as u32) << 16))
    });
    let mut a: V = if !s.is_null() {
        pt(s, c"a".as_ptr().cast_mut())
    } else {
        camera_xz(c, c"position".as_ptr().cast_mut())
    };
    let mut b: V = if !s.is_null() {
        pt(s, c"b".as_ptr().cast_mut())
    } else {
        camera_xz(c, c"target".as_ptr().cast_mut())
    };
    let u: V = unit(sub(b, a));
    let mut n: V = perp(u);
    let scale: f64 = camera_scale();
    if !s.is_null() {
        n = mul(
            n,
            (if num(s, c"look".as_ptr().cast_mut()) == (-1i32 as f64) {
                (-1i32)
            } else {
                1
            }) as f64,
        );
        if is(
            c,
            c"view".as_ptr().cast_mut(),
            c"wall-elevation".as_ptr().cast_mut(),
        ) {
            let mid: V = mul(add(a, b), 0.5f64);
            if (*d).selected {
                dashed(d, a, b, ink);
            }
            a = {
                let value = mid;
                b = value;
                value
            };
        } else {
            dashed(d, a, b, ink);
        }
        {
            let mut i: i32 = 0;
            while i < (if dist(a, b) < 0.01f64 { 1 } else { 2 }) {
                {
                    let q: V = if i != 0 { b } else { a };
                    let r: V = add(q, mul(n, scale * 17.0f64));
                    let mut tri: [V; 3] = [
                        r,
                        add(q, mul(u, scale * 6.0f64)),
                        sub(q, mul(u, scale * 6.0f64)),
                    ];
                    path(d, &raw mut tri as *mut V, 3, true, ink, ink, 1);
                    if (*text(c, c"label".as_ptr().cast_mut())) != 0 {
                        let mut ring: [V; 24] = [zeroed::<V>(); 24];
                        let center: V = sub(q, mul(n, 10.0f64 * scale));
                        {
                            let mut k: i32 = 0;
                            while k < 24 {
                                (*(&raw mut ring as *mut V).offset(k as isize)) = add(
                                    center,
                                    rotate(
                                        v(10.0f64 * scale, 0.0f64),
                                        ((k as f64) * 3.141592653589793f64) / 12.0f64,
                                    ),
                                );
                                k += 1;
                            }
                        }
                        path(
                            d,
                            &raw mut ring as *mut V,
                            24,
                            true,
                            ink,
                            ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                                | ((255u8 as u32) << 16)),
                            1,
                        );
                        caption(
                            d,
                            center,
                            text(c, c"label".as_ptr().cast_mut()),
                            px(clamp(11.0f64 * scale * tool_zoom(), 7.0f64, 25.0f64)),
                            ink,
                        );
                    }
                }
                i += 1;
            }
        }
        if !flag(c, c"noLabel".as_ptr().cast_mut())
            && (*text(c, c"name".as_ptr().cast_mut()) as i32) != 0
        {
            let center: V = mul(add(a, b), 0.5f64);
            let offset: f64 = (if (is(
                c,
                c"view".as_ptr().cast_mut(),
                c"wall-elevation".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                27
            } else {
                10
            }) as f64;
            styled_caption(
                d,
                sub(center, mul(n, offset * scale)),
                text(c, c"name".as_ptr().cast_mut()),
                px(clamp(6.0f64 * scale * tool_zoom(), 9.0f64, 24.0f64)),
                ink,
                0.0f64,
                false,
                false,
                true,
            );
        }
        if ((*d).selected as i32) != 0 && num(s, c"backClip".as_ptr().cast_mut()) > 0.0f64 {
            let z: V = mul(n, num(s, c"backClip".as_ptr().cast_mut()));
            dashed(
                d,
                add(pt(s, c"a".as_ptr().cast_mut()), z),
                add(pt(s, c"b".as_ptr().cast_mut()), z),
                ink,
            );
            dashed(
                d,
                pt(s, c"a".as_ptr().cast_mut()),
                add(pt(s, c"a".as_ptr().cast_mut()), z),
                ink,
            );
            dashed(
                d,
                pt(s, c"b".as_ptr().cast_mut()),
                add(pt(s, c"b".as_ptr().cast_mut()), z),
                ink,
            );
        }
    } else {
        let focal: f64 = (clamp(
            number(c, c"fov".as_ptr().cast_mut(), 55.0f64),
            5.0f64,
            140.0f64,
        ) * 3.141592653589793f64)
            / 360.0f64;
        let reach: f64 = fmin(dist(a, b), scale * 45.0f64);
        let mut fan: [V; 3] = [
            add(a, mul(rotate(u, focal), reach)),
            a,
            add(a, mul(rotate(u, -focal), reach)),
        ];
        path(d, &raw mut fan as *mut V, 3, false, ink, 4294967295u32, 1);
        let mut q: [V; 4] = [zeroed::<V>(); 4];
        footprint(
            a,
            atan2(u.y, u.x),
            14.0f64 * scale,
            10.0f64 * scale,
            &raw mut q as *mut V,
        );
        path(d, &raw mut q as *mut V, 4, true, ink, ink, 1);
        dashed(d, a, b, ink);
        if !flag(c, c"noLabel".as_ptr().cast_mut()) {
            caption(
                d,
                add(a, v(0.0f64, (-16i32 as f64) * scale)),
                text(c, c"name".as_ptr().cast_mut()),
                12,
                ink,
            );
        }
    }
    if ((*d).selected as i32) != 0 && !live && s.is_null() && !app.printing {
        let mut height: [i8; 64] = [0; 64];
        let mut label: [i8; 128] = [0; 128];
        plan_length(
            &raw mut height as *mut i8,
            num(c, c"eyeHeight".as_ptr().cast_mut()),
            plan(),
        );
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 128]>(),
            c"Eye %s   FOV %.0f\xc2\xb0".as_ptr().cast_mut(),
            &raw mut height as *mut i8,
            number(c, c"fov".as_ptr().cast_mut(), 55.0f64),
        );
        styled_caption(
            d,
            add(b, v(0.0f64, 17.0f64 / fmax(0.02f64, tool_zoom()))),
            &raw mut label as *mut i8,
            11,
            palette.line,
            0.0f64,
            true,
            false,
            true,
        );
    }
}

unsafe fn camera_plan(d: *mut Draw) {
    let cams: *mut Json = get(plan(), c"cameras".as_ptr().cast_mut());
    let walks: *mut Json = get(plan(), c"walkPaths".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(cams) {
            {
                let c: *mut Json = at(cams, i);
                if !camera_on_floor(c)
                    || (get(c, c"section".as_ptr().cast_mut()).is_null()
                        && (!is(
                            c,
                            c"view".as_ptr().cast_mut(),
                            c"camera".as_ptr().cast_mut(),
                        ) || (app.printing as i32) != 0
                            || (is(
                                c,
                                c"kind".as_ptr().cast_mut(),
                                c"orthographic".as_ptr().cast_mut(),
                            ) as i32)
                                != 0))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !object_visible(
                    plan(),
                    c,
                    if !get(c, c"section".as_ptr().cast_mut()).is_null() {
                        c"section-markers".as_ptr().cast_mut()
                    } else {
                        c"cameras".as_ptr().cast_mut()
                    },
                    false,
                ) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                owner(d, c);
                camera_marker(d, c, false);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(walks) {
            {
                let w: *mut Json = at(walks, i);
                if !here(w) || !object_visible(plan(), w, c"walk-paths".as_ptr().cast_mut(), false)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                owner(d, w);
                draw_walk(d, w, false);
            }
            i += 1;
        }
    }
    owner(d, null_mut::<Json>());
    if (*d).fitting {
        return;
    }
    if !(*d).dc.is_null() && !app.printing {
        let frame: *mut Json = walk_panel_camera();
        if !frame.is_null() && (here(frame) as i32) != 0 {
            camera_marker(d, frame, true);
        }
    }
    if (app.tiled as i32) != 0 && !(*d).dc.is_null() && !app.printing && !app.lens.is_null() {
        let old: i32 = app.view;
        if old == PLAN_VIEW {
            app.view = app.tiled_view;
        }
        if walker_view() {
            let ink: u32 =
                ((((224u8 as i32) | (((85u8 as u16) as i32) << 8)) as u32) | ((47u8 as u32) << 16));
            let u: V = rotate(v(0.0f64, (-1i32 as f64) / tool_zoom()), -app.yaw);
            let n: V = perp(u);
            let q: V = app.target;
            let mut tips: [V; 3] = [
                add(q, mul(u, 10.0f64)),
                add(q, mul(sub(n, u), 6.0f64)),
                sub(q, mul(add(u, n), 6.0f64)),
            ];
            let mut sector: [V; 26] = {
                let mut values = [zeroed::<V>(); 26];
                values[0] = q;
                values
            };
            {
                let mut i: i32 = -12i32;
                while i <= 12 {
                    (*(&raw mut sector as *mut V).offset((i + 13) as isize)) =
                        add(q, mul(rotate(u, (i as f64) / 24.0f64), 60.0f64));
                    i += 1;
                }
            }
            path(
                d,
                &raw mut sector as *mut V,
                ((size_of::<[V; 26]>() / size_of::<V>()) as i32),
                true,
                4294967295u32,
                blend_color(palette.background, ink, 0.18f64),
                1,
            );
            path(
                d,
                &raw mut tips as *mut V,
                ((size_of::<[V; 3]>() / size_of::<V>()) as i32),
                true,
                ink,
                ink,
                1,
            );
        } else if option(
            camera_defaults(plan()),
            c"alwaysShowActive".as_ptr().cast_mut(),
            true,
        ) {
            let cam: *mut Json = node(OBJECT);
            capture_camera(cam);
            if (is(
                cam,
                c"view".as_ptr().cast_mut(),
                c"camera".as_ptr().cast_mut(),
            ) as i32)
                != 0
                || !get(cam, c"section".as_ptr().cast_mut()).is_null()
            {
                camera_marker(d, cam, true);
            }
            drop(cam);
        }
        app.view = old;
    }
}

unsafe fn solar_plan(d: *mut Draw, shadows: bool) {
    let angles: *mut Json = get(plan(), c"sunAngles".as_ptr().cast_mut());
    let s: *mut Json = settings(plan());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(angles) {
            {
                let o: *mut Json = at(angles, i);
                if !here(o)
                    || (!shadows
                        && !object_visible(plan(), o, c"sun-angles".as_ptr().cast_mut(), false))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if shadows {
                    let loops: *mut Json =
                        get(get(plan(), c"sunShadows".as_ptr().cast_mut()), id(o));
                    if count(loops) == 0
                        || !object_visible(plan(), loops, c"sun-angles".as_ptr().cast_mut(), false)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    owner(d, loops);
                    if !(*d).sample.is_null() {
                        setbool((*d).sample, c"hatch".as_ptr().cast_mut(), true);
                    }
                    let shade: u32 =
                        rgb(color(text(o, c"fillColor".as_ptr().cast_mut()), 7042694u32));
                    let fill: u32 = ((((((224 + ((((shade as u64) & 255u64) as u8) as i32) / 9)
                        as u8) as i32)
                        | (((((224
                            + (((((((shade as u16) as i32) >> 8) as u64) & 255u64) as u8) as i32)
                                / 9) as u8) as u16) as i32)
                            << 8)) as u32)
                        | ((((224 + (((((shade >> 16) as u64) & 255u64) as u8) as i32) / 9) as u8)
                            as u32)
                            << 16));
                    {
                        let mut j: i32 = 0;
                        'cycle2: while j < count(loops) {
                            {
                                let loop_: *mut Json = at(loops, j);
                                let n: i32 = count(loop_);
                                if n < 3 || n > 65536 {
                                    {
                                        j += 1;
                                        continue 'cycle2;
                                    }
                                }
                                let q: *mut V = points(loop_);
                                path(d, q, n, true, shade, fill, 1);
                                if !(*d).writer.is_null() {
                                    dxf_pattern(
                                        (*d).writer,
                                        q,
                                        n,
                                        shade,
                                        (-3.141592653589793f64) * 0.25f64,
                                        8.0f64 / tool_zoom(),
                                        false,
                                    );
                                } else if !(*d).dc.is_null() && !(*d).measuring && !(*d).selected {
                                    let poly: *mut tagPOINT = (resize(
                                        null_mut::<c_void>(),
                                        ((n as usize) * size_of::<tagPOINT>()),
                                    )
                                        as *mut tagPOINT);
                                    {
                                        let mut k: i32 = 0;
                                        while k < n {
                                            (*poly.offset(k as isize)) =
                                                pixel(*q.offset(k as isize));
                                            k += 1;
                                        }
                                    }
                                    let br: *mut c_void = CreateHatchBrush(
                                        3,
                                        (if (app.monochrome as i32) != 0 {
                                            ((((150u8 as i32) | (((150u8 as u16) as i32) << 8))
                                                as u32)
                                                | ((150u8 as u32) << 16))
                                        } else {
                                            shade
                                        }),
                                    );
                                    let old: *mut c_void = SelectObject((*d).dc, br);
                                    let pen: *mut c_void = SelectObject((*d).dc, GetStockObject(8));
                                    let mode: i32 = SetBkMode((*d).dc, 1);
                                    Polygon((*d).dc, poly, n);
                                    SetBkMode((*d).dc, mode);
                                    SelectObject((*d).dc, pen);
                                    SelectObject((*d).dc, old);
                                    DeleteObject(br);
                                    free(poly as *mut c_void);
                                }
                                free(q as *mut c_void);
                            }
                            j += 1;
                        }
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                owner(d, o);
                let angle: V = solar_at(s, o);
                let a: V = pt(o, c"at".as_ptr().cast_mut());
                let rad: f64 = ((num(s, c"northAngle".as_ptr().cast_mut()) + angle.x)
                    * 3.141592653589793f64)
                    / 180.0f64;
                let len: f64 = num(o, c"length".as_ptr().cast_mut());
                let zoom: f64 = fmax(0.01f64, tool_zoom());
                let size: f64 = fmax(4.0f64, fmin(len * 0.22f64, 14.0f64 / zoom));
                let radius: f64 = size * 0.38f64;
                let u: V = v(sin(rad), -cos(rad));
                let head: V = add(a, mul(u, len));
                let foot: V = sub(head, mul(u, size));
                let center: V = add(head, mul(u, radius * 2.4f64));
                let side: V = mul(perp(u), size * 0.45f64);
                let ink: u32 = rgb(color(
                    text(o, c"lineColor".as_ptr().cast_mut()),
                    13073674u32,
                ));
                if angle.y <= 0.0f64 {
                    dashed(d, a, foot, ink);
                } else {
                    segment(d, a, foot, ink, 2);
                }
                let mut tip: [V; 3] = [head, add(foot, side), sub(foot, side)];
                path(d, &raw mut tip as *mut V, 3, true, ink, ink, 1);
                disk_plan(d, a, size * 0.12f64, ink, ink, 1);
                disk_plan(
                    d,
                    center,
                    radius,
                    ink,
                    (if angle.y > 0.0f64 {
                        ((((245u8 as i32) | (((197u8 as u16) as i32) << 8)) as u32)
                            | ((66u8 as u32) << 16))
                    } else {
                        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                            | ((255u8 as u32) << 16))
                    }),
                    1,
                );
                {
                    let mut k: i32 = 0;
                    while k < 8 {
                        {
                            let dir: V = rotate(
                                v(radius, 0.0f64),
                                ((k as f64) * 3.141592653589793f64) / 4.0f64,
                            );
                            segment(
                                d,
                                add(center, mul(dir, 1.35f64)),
                                add(center, mul(dir, 1.9f64)),
                                ink,
                                1,
                            );
                        }
                        k += 1;
                    }
                }
                if flag(o, c"showDate".as_ptr().cast_mut()) {
                    let mut label: [i8; 96] = [0; 96];
                    let t: i32 = num(o, c"minutes".as_ptr().cast_mut()) as i32;
                    let h: i32 = t / 60;
                    let metric: bool = units(plan()) >= MM;
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 96]>(),
                        c"%s  %d:%02d%s".as_ptr().cast_mut(),
                        text(o, c"date".as_ptr().cast_mut()),
                        if (metric as i32) != 0 {
                            h
                        } else {
                            (((h + 11) % 12) + 1)
                        },
                        t % 60,
                        (if (metric as i32) != 0 {
                            c"".as_ptr().cast_mut()
                        } else {
                            (if h < 12 {
                                c" AM".as_ptr().cast_mut()
                            } else {
                                c" PM".as_ptr().cast_mut()
                            })
                        }),
                    );
                    let font: i32 = px(clamp(8.0f64 * sqrt(zoom), 9.0f64, 96.0f64));
                    let mut at0: V = add(center, mul(u, radius * 2.4f64));
                    if fabs(u.x) > 0.35f64 {
                        at0.x += copysign(
                            (((strlen(&raw mut label as *mut i8) * (font as usize)) as f64)
                                * 0.27f64)
                                / zoom,
                            u.x,
                        );
                    }
                    if fabs(u.y) > 0.35f64 {
                        at0.y += copysign(((font as f64) * 0.65f64) / zoom, u.y);
                    }
                    caption(d, at0, &raw mut label as *mut i8, font, ink);
                }
            }
            i += 1;
        }
    }
    owner(d, null_mut::<Json>());
}

unsafe fn window_abbr(o: *mut Json) -> *mut i8 {
    static mut types: [[*mut i8; 2]; 14] = unsafe {
        [
            [c"win-fixed".as_ptr().cast_mut(), c"FX".as_ptr().cast_mut()],
            [c"shaped".as_ptr().cast_mut(), c"FX".as_ptr().cast_mut()],
            [
                c"single-hung".as_ptr().cast_mut(),
                c"SH".as_ptr().cast_mut(),
            ],
            [
                c"double-hung".as_ptr().cast_mut(),
                c"DH".as_ptr().cast_mut(),
            ],
            [c"casement".as_ptr().cast_mut(), c"CS".as_ptr().cast_mut()],
            [c"awning".as_ptr().cast_mut(), c"AW".as_ptr().cast_mut()],
            [c"hopper".as_ptr().cast_mut(), c"HP".as_ptr().cast_mut()],
            [
                c"win-sliding".as_ptr().cast_mut(),
                c"SL".as_ptr().cast_mut(),
            ],
            [c"bay".as_ptr().cast_mut(), c"BAY".as_ptr().cast_mut()],
            [c"box".as_ptr().cast_mut(), c"BOX".as_ptr().cast_mut()],
            [c"bow".as_ptr().cast_mut(), c"BOW".as_ptr().cast_mut()],
            [c"garden".as_ptr().cast_mut(), c"GDN".as_ptr().cast_mut()],
            [
                c"pass-through".as_ptr().cast_mut(),
                c"PT".as_ptr().cast_mut(),
            ],
            [c"niche".as_ptr().cast_mut(), c"NICHE".as_ptr().cast_mut()],
        ]
    };
    if !is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"window".as_ptr().cast_mut(),
    ) {
        return c"".as_ptr().cast_mut();
    }
    let mut def: *mut Json = definition(app.lib, o);
    let parts: *mut Json = property(o, c"mulled.components".as_ptr().cast_mut());
    if count(parts) > 1 {
        def = definition(app.lib, at(parts, 0));
        {
            let mut i: i32 = 0;
            while i < count(parts) {
                if !is(
                    definition(app.lib, at(parts, i)),
                    c"family".as_ptr().cast_mut(),
                    text(def, c"family".as_ptr().cast_mut()),
                ) {
                    return c"".as_ptr().cast_mut();
                }
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[[*mut i8; 2]; 14]>() / size_of::<[*mut i8; 2]>()) as i32)) {
            if is(
                def,
                c"family".as_ptr().cast_mut(),
                *((&raw mut types as *mut [*mut i8; 2]).offset(i as isize) as *mut *mut i8)
                    .offset(0isize),
            ) {
                return *((&raw mut types as *mut [*mut i8; 2]).offset(i as isize) as *mut *mut i8)
                    .offset(1isize);
            }
            i += 1;
        }
    }
    return c"".as_ptr().cast_mut();
}

unsafe fn opening_code(d: *mut Draw, o: *mut Json, pos: V, axis: V, size: f64) {
    let mut buf: [i8; 160] = [0; 160];
    let mut code: [i8; 80] = [0; 80];
    opening_size(plan(), o, &raw mut code as *mut i8);
    let abbr: *mut i8 = window_abbr(o);
    snprintf(
        &raw mut buf as *mut i8,
        size_of::<[i8; 160]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        &raw mut code as *mut i8,
        if (*abbr as i32) != 0 {
            c" ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        abbr,
    );
    let mut a: f64 = atan2(axis.y, axis.x);
    if a >= 3.141592653589793f64 * 0.5f64 - 1e-06f64 {
        a -= 3.141592653589793f64;
    } else if a < (-3.141592653589793f64) * 0.5f64 - 1e-06f64 {
        a += 3.141592653589793f64;
    }
    let code0: *mut i8 = if (*text(o, c"labelText".as_ptr().cast_mut()) as i32) != 0 {
        text(o, c"labelText".as_ptr().cast_mut())
    } else {
        (&raw mut buf as *mut i8)
    };
    note_obstacle(
        d,
        FrameLabelBox {
            center: pos,
            axis: axis,
            half_width: paper_text_width(code0, false, false) * size * 0.53f64 + 1.5f64,
            half_height: size * 0.67f64 + 1.5f64,
            wall: false,
        },
    );
    styled_caption(
        d,
        pos,
        code0,
        px(clamp(size * tool_zoom(), 3.0f64, 512.0f64)),
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
        a,
        false,
        false,
        true,
    );
}

unsafe fn opening_callout(d: *mut Draw, o: *mut Json, pos: V, marks: *mut Json) {
    let s: *mut i8 = text(marks, id(o));
    if (*s) == 0 {
        return;
    }
    let mut q: [V; 32] = [zeroed::<V>(); 32];
    let n: i32 = if (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"window".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        6
    } else {
        32
    };
    let r: f64 = fmax(6.5f64, 2.4f64 + (strlen(s) as f64) * 2.1f64);
    note_obstacle(
        d,
        FrameLabelBox {
            center: pos,
            axis: v(1.0f64, 0.0f64),
            half_width: r + 1.0f64,
            half_height: r + 1.0f64,
            wall: false,
        },
    );
    {
        let mut j: i32 = 0;
        while j < n {
            (*(&raw mut q as *mut V).offset(j as isize)) = add(
                pos,
                mul(
                    v(
                        cos((2.0f64 * 3.141592653589793f64 * (j as f64)) / (n as f64)),
                        sin((2.0f64 * 3.141592653589793f64 * (j as f64)) / (n as f64)),
                    ),
                    r,
                ),
            );
            j += 1;
        }
    }
    path(
        d,
        &raw mut q as *mut V,
        n,
        true,
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16)),
        1,
    );
    styled_caption(
        d,
        pos,
        s,
        px(clamp(4.6f64 * tool_zoom(), 3.0f64, 512.0f64)),
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
        0.0f64,
        true,
        false,
        false,
    );
}

unsafe fn opening_labels(d: *mut Draw, p: *mut Json, ops: *mut Json) {
    (*(&raw mut (*d).spans as *mut i32).offset(2isize)) = (*d).n_obstacles;
    (*d).openings = true;
    let mut marks: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                let w: *mut Json = host(p, o);
                let spec: *mut Json = definition(app.lib, o);
                if w.is_null() || !here(w) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let window: bool = is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"window".as_ptr().cast_mut(),
                );
                let layer: *mut i8 = opening_label_layer(o);
                if !object_visible(p, o, layer, false) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let cfg: *mut Json = get(
                    get(settings(p), c"scheduleLabels".as_ptr().cast_mut()),
                    if (window as i32) != 0 {
                        c"window".as_ptr().cast_mut()
                    } else {
                        c"door".as_ptr().cast_mut()
                    },
                );
                let label: bool = !is(
                    cfg,
                    c"format".as_ptr().cast_mut(),
                    c"callout".as_ptr().cast_mut(),
                );
                let callout: bool = !is(
                    cfg,
                    c"format".as_ptr().cast_mut(),
                    c"label".as_ptr().cast_mut(),
                );
                let projects: bool = (is(
                    spec,
                    c"family".as_ptr().cast_mut(),
                    c"bay".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || (is(
                        spec,
                        c"family".as_ptr().cast_mut(),
                        c"bow".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        spec,
                        c"family".as_ptr().cast_mut(),
                        c"box".as_ptr().cast_mut(),
                    ) as i32)
                        != 0;
                let r: *mut Json = (if (projects as i32) != 0
                    || (is(
                        spec,
                        c"family".as_ptr().cast_mut(),
                        c"garden".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    opening_details(o)
                } else {
                    null_mut::<Json>()
                });
                if (projects as i32) != 0
                    && (is(
                        r,
                        c"bayLabel".as_ptr().cast_mut(),
                        c"none".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    drop(r);
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (callout as i32) != 0 && marks.is_null() {
                    if app.doc.schedule_cache.is_null() {
                        app.doc.schedule_cache = node(OBJECT);
                    }
                    let cache: *mut Json = app.doc.schedule_cache;
                    let sum: bool = option(
                        get(app.prefs, c"doorWindowLibrary".as_ptr().cast_mut()),
                        c"sumSimilar".as_ptr().cast_mut(),
                        option(
                            app.prefs,
                            c"doorWindowLibrary.sumSimilar".as_ptr().cast_mut(),
                            true,
                        ),
                    );
                    marks = get(cache, c"marks".as_ptr().cast_mut());
                    if marks.is_null()
                        || (flag(cache, c"sum".as_ptr().cast_mut()) as i32) != (sum as i32)
                    {
                        marks = put(cache, c"marks".as_ptr().cast_mut(), opening_marks(p));
                        setbool(cache, c"sum".as_ptr().cast_mut(), sum);
                    }
                }
                owner_layer(d, o, layer);
                let c: V = along(w, num(o, c"offset".as_ptr().cast_mut()));
                let axis: V = unit(vec(w));
                let normal: V = perp(axis);
                let away: i32 = if (flag(o, c"swingRight".as_ptr().cast_mut()) as i32) != 0 {
                    1
                } else {
                    (-1i32)
                };
                let exterior: i32 = opening_side(
                    app.lib,
                    p,
                    &raw mut app.faces,
                    w,
                    o,
                    null_mut::<i32>(),
                    null_mut::<bool>(),
                );
                let side: i32 = if (window as i32) != 0
                    || (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"opening".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        spec,
                        c"family".as_ptr().cast_mut(),
                        c"garage".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    (-exterior)
                } else {
                    away
                };
                let half: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
                let parts: *mut Json = (if (projects as i32) != 0 {
                    bay_components(o)
                } else {
                    null_mut::<Json>()
                });
                if count(parts) != 0 {
                    let n: V = mul(normal, exterior as f64);
                    {
                        let mut j: i32 = 0;
                        while j < count(parts) {
                            {
                                let part: *mut Json = at(parts, j);
                                let a: V = pt(part, c"a".as_ptr().cast_mut());
                                let b: V = pt(part, c"b".as_ptr().cast_mut());
                                let mid: V = mul(add(a, b), 0.5f64);
                                let u: V = unit(sub(b, a));
                                let dir: V = add(mul(axis, u.x), mul(n, u.y));
                                let out: V = mul(perp(dir), exterior as f64);
                                let center: V = add(c, add(mul(axis, mid.x), mul(n, half + mid.y)));
                                if label {
                                    opening_code(
                                        d,
                                        part,
                                        add(center, mul(out, 9.0f64)),
                                        dir,
                                        5.0f64,
                                    );
                                }
                                if callout {
                                    opening_callout(
                                        d,
                                        part,
                                        add(
                                            center,
                                            mul(
                                                out,
                                                (if (label as i32) != 0 { 21 } else { 9 }) as f64,
                                            ),
                                        ),
                                        marks,
                                    );
                                }
                            }
                            j += 1;
                        }
                    }
                } else {
                    if label {
                        opening_code(
                            d,
                            o,
                            add(c, mul(normal, (side as f64) * (half + 8.0f64))),
                            axis,
                            5.5f64,
                        );
                    }
                    let extra: f64 = if (projects as i32) != 0
                        || (is(
                            spec,
                            c"family".as_ptr().cast_mut(),
                            c"garden".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                    {
                        (num(r, c"bayDepth".as_ptr().cast_mut()) + 4.0f64)
                    } else {
                        0.0f64
                    };
                    let off: f64 = if (window as i32) != 0 {
                        ((exterior as f64) * (half + 12.0f64 + extra))
                    } else {
                        ((side as f64)
                            * (half + ((if (label as i32) != 0 { 23 } else { 10 }) as f64)))
                    };
                    if callout {
                        opening_callout(d, o, add(c, mul(normal, off)), marks);
                    }
                }
                drop(parts);
                drop(r);
            }
            i += 1;
        }
    }
    (*d).openings = false;
    (*(&raw mut (*d).spans as *mut i32).offset(3isize)) = (*d).n_obstacles;
}

unsafe fn plan_tables(d: *mut Draw, p: *mut Json) {
    let a: *mut Json = get(p, c"planSchedules".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(a) {
            {
                let o: *mut Json = at(a, i);
                if !here(o) || !object_visible(p, o, c"schedules".as_ptr().cast_mut(), false) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                owner(d, o);
                let t: *mut Json = schedule_content(p, o);
                let pos: V = pt(o, c"at".as_ptr().cast_mut());
                let end: V = add(pos, schedule_dimensions(t, o, false));
                let mut q: [V; 4] = [pos, v(end.x, pos.y), end, v(pos.x, end.y)];
                path(
                    d,
                    &raw mut q as *mut V,
                    4,
                    true,
                    ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                        | ((38u8 as u32) << 16)),
                    ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                        | ((255u8 as u32) << 16)),
                    1,
                );
                if !(*d).writer.is_null() {
                    schedule_dxf(
                        (*d).writer,
                        t,
                        o,
                        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                            | ((38u8 as u32) << 16)),
                    );
                } else if !(*d).dc.is_null() && !(*d).measuring {
                    let a0: tagPOINT = pixel(pos);
                    let b: tagPOINT = pixel(end);
                    schedule_draw(
                        (*d).dc,
                        tagRECT {
                            left: a0.x,
                            top: a0.y,
                            right: b.x,
                            bottom: b.y,
                        },
                        t,
                        o,
                        (if ((*d).selected as i32) != 0 {
                            palette.line
                        } else {
                            (if (app.monochrome as i32) != 0 {
                                ((((0u8 as i32) | (((0u8 as u16) as i32) << 8)) as u32)
                                    | ((0u8 as u32) << 16))
                            } else {
                                ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                                    | ((38u8 as u32) << 16))
                            })
                        }),
                        false,
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn layer_pattern(d: *mut Draw, q: *mut V, dir: V, mut spacing: f64) {
    if (*d).measuring {
        if !(*d).sample.is_null() {
            setbool((*d).sample, c"hatch".as_ptr().cast_mut(), true);
            sample_stroke(d, rgb(11381151u32), 4294967295u32, 1);
        }
        return;
    }
    if !(*d).writer.is_null() {
        dxf_pattern(
            (*d).writer,
            q,
            4,
            rgb(11381151u32),
            atan2(dir.y, dir.x),
            spacing,
            false,
        );
        return;
    }
    let axis: V = perp(dir);
    let mut lo: f64 = f64::INFINITY;
    let mut hi: f64 = -(1e+300f64 as f32) as f64;
    {
        let mut k: i32 = 0;
        while k < 4 {
            {
                lo = fmin(lo, dot(*q.offset(k as isize), axis));
                hi = fmax(hi, dot(*q.offset(k as isize), axis));
            }
            k += 1;
        }
    }
    if !app.printing && app.width > 0 && app.height > 0 {
        let mid: V = world(v((app.width as f64) * 0.5f64, (app.height as f64) * 0.5f64));
        let extent: f64 =
            ((fabs(axis.x) * (app.width as f64) + fabs(axis.y) * (app.height as f64)) * 0.5f64)
                / fmax(0.0001f64, app.zoom);
        lo = fmax(lo, dot(mid, axis) - extent - 1.0f64);
        hi = fmin(hi, dot(mid, axis) + extent + 1.0f64);
    }
    spacing = fmax(
        spacing,
        fmax(3.0f64 / fmax(0.0001f64, tool_zoom()), (hi - lo) / 4096.0f64),
    );
    let mut t: f64 = ceil(lo / spacing) * spacing;
    let pen: *mut c_void = CreatePen(0, 1, display_color(d, rgb(11381151u32)));
    let old: *mut c_void = SelectObject((*d).dc, pen);
    {
        let mut k: i32 = 0;
        while k <= 4096 && t < hi {
            {
                let mut intervals: [Range1; 2] = [zeroed::<Range1>(); 2];
                let n: i32 =
                    line_intervals(q, 4, dir, axis, t, &raw mut intervals as *mut Range1, 2);
                let c: V = mul(axis, t);
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let mut line: [tagPOINT; 2] = [
                                pixel(add(
                                    c,
                                    mul(
                                        dir,
                                        (*(&raw mut intervals as *mut Range1).offset(i as isize))
                                            .lo,
                                    ),
                                )),
                                pixel(add(
                                    c,
                                    mul(
                                        dir,
                                        (*(&raw mut intervals as *mut Range1).offset(i as isize))
                                            .hi,
                                    ),
                                )),
                            ];
                            Polyline((*d).dc, &raw mut line as *mut tagPOINT, 2);
                        }
                        i += 1;
                    }
                }
            }
            {
                k += 1;
                t += spacing
            };
        }
    }
    SelectObject((*d).dc, old);
    DeleteObject(pen);
}

unsafe extern "C" fn draw_layer_strip(
    context: *mut c_void,
    q: *mut V,
    layer: *mut Json,
    line: bool,
) {
    let d: *mut Draw = context as *mut Draw;
    if layer.is_null() {
        if line {
            dashed(d, *q.offset(0isize), *q.offset(1isize), rgb(7892313u32));
        }
        return;
    }
    let material0: *mut i8 = text(layer, c"material".as_ptr().cast_mut());
    if (is(
        app.prefs,
        c"wallFill".as_ptr().cast_mut(),
        c"solid".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && (!(*d).writer.is_null() || ((*d).measuring as i32) != 0)
    {
        path(
            d,
            q,
            4,
            true,
            4294967295u32,
            rgb(plan_color(app.lib, plan(), material0, 14868438u32)),
            1,
        );
    } else if is(
        app.prefs,
        c"wallFill".as_ptr().cast_mut(),
        c"solid".as_ptr().cast_mut(),
    ) {
        let mut polygon: [tagPOINT; 4] = [zeroed::<tagPOINT>(); 4];
        {
            let mut k: i32 = 0;
            while k < 4 {
                (*(&raw mut polygon as *mut tagPOINT).offset(k as isize)) =
                    pixel(*q.offset(k as isize));
                k += 1;
            }
        }
        let brush: *mut c_void = CreateSolidBrush(display_color(
            d,
            rgb(plan_color(app.lib, plan(), material0, 14868438u32)),
        ));
        let old: *mut c_void = SelectObject((*d).dc, brush);
        let pen: *mut c_void = SelectObject((*d).dc, GetStockObject(8));
        Polygon((*d).dc, &raw mut polygon as *mut tagPOINT, 4);
        SelectObject((*d).dc, old);
        SelectObject((*d).dc, pen);
        DeleteObject(brush);
    }
    if !is(
        layer,
        c"role".as_ptr().cast_mut(),
        c"air".as_ptr().cast_mut(),
    ) {
        let hatch: f64 = wall_layer_hatch(material0);
        if hatch != 0.0 {
            let u: V = unit(vec((*d).owner));
            layer_pattern(
                d,
                q,
                rotate(
                    u,
                    if hatch < 0.0f64 {
                        (3.141592653589793f64 * 0.25f64)
                    } else {
                        ((-3.141592653589793f64) * 0.25f64)
                    },
                ),
                fabs(hatch),
            );
            if hatch == 3.0f64 {
                layer_pattern(d, q, rotate(u, 3.141592653589793f64 * 0.25f64), 3.0f64);
            }
        }
    }
    if line {
        segment(d, *q.offset(0isize), *q.offset(1isize), rgb(6512730u32), 1);
    }
}

unsafe extern "C" fn frame_edge_plan(context: *mut c_void, a: V, b: V) {
    segment(context as *mut Draw, a, b, rgb(3881526u32), 1);
}

unsafe fn region_linework(d: *mut Draw, w: *mut Json, r: *mut Json, ink: u32) {
    let mut corners: [V; 4] = [zeroed::<V>(); 4];
    outline(
        get(plan(), c"walls".as_ptr().cast_mut()),
        w,
        &raw mut corners as *mut V,
    );
    let mut spans: *mut Range1 = null_mut::<Range1>();
    let n: i32 = region_spans(plan(), w, r, &raw mut corners as *mut V, &raw mut spans);
    let shift: V = mul(
        perp(unit(vec(w))),
        ((if (is(r, c"side".as_ptr().cast_mut(), c"right".as_ptr().cast_mut()) as i32) != 0 {
            (-1i32)
        } else {
            1
        }) as f64)
            * (num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 1.0f64 / tool_zoom()),
    );
    {
        let mut j: i32 = 0;
        while j < n {
            segment(
                d,
                add(along(w, (*spans.offset(j as isize)).lo), shift),
                add(along(w, (*spans.offset(j as isize)).hi), shift),
                ink,
                3,
            );
            j += 1;
        }
    }
    free(spans as *mut c_void);
}

unsafe fn reference_walls(
    d: *mut Draw,
    walls: *mut Json,
    index: *mut WallIndex,
    level: *mut Json,
    ink: u32,
) {
    if level.is_null() {
        return;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
                ) {
                    let dash: i32 = (*d).dash;
                    (*d).dash = 1;
                    segment(
                        d,
                        pt(w, c"a".as_ptr().cast_mut()),
                        pt(w, c"b".as_ptr().cast_mut()),
                        ink,
                        1,
                    );
                    (*d).dash = dash;
                } else {
                    let mut q: [V; 4] = [zeroed::<V>(); 4];
                    outline(nearby_walls(index, w), w, &raw mut q as *mut V);
                    if (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"railing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        || (is(
                            w,
                            c"kind".as_ptr().cast_mut(),
                            c"deck-railing".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                    {
                        segment(
                            d,
                            *(&raw mut q as *mut V).offset(0isize),
                            *(&raw mut q as *mut V).offset(1isize),
                            ink,
                            1,
                        );
                        segment(
                            d,
                            *(&raw mut q as *mut V).offset(3isize),
                            *(&raw mut q as *mut V).offset(2isize),
                            ink,
                            1,
                        );
                    } else {
                        path(d, &raw mut q as *mut V, 4, true, ink, 4294967295u32, 1);
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn draw_all(d: *mut Draw) {
    (*d).collect = !(*d).dc.is_null()
        && ((visible(plan(), c"framing-labels".as_ptr().cast_mut(), false) as i32) != 0
            || count(get(plan(), c"roofPlanes".as_ptr().cast_mut())) != 0);
    (*d).note_budget = 4000000;
    (*d).hatch_budget = 4000000;
    if !(*d).dc.is_null() && count(get(plan(), c"wires".as_ptr().cast_mut())) != 0 {
        (*d).switches = switch_labels(plan(), level_id());
    }
    site_plan(d);
    solar_plan(d, true);
    let p: *mut Json = plan();
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    if !(*d).dc.is_null() {
        {
            let mut i: i32 = 0;
            'cycle1: while i < app.faces.n {
                {
                    let r: Room = *app.faces.room.offset(i as isize);
                    if !object_visible(p, r.tag, c"rooms".as_ptr().cast_mut(), false) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    owner_layer(d, r.tag, c"rooms".as_ptr().cast_mut());
                    let mut shade: u32 = room_back(r.tag);
                    if app.tool == PAINT_TOOL && !app.printing {
                        let slot: *mut i8 = if (is(
                            get(app.prefs, c"materials".as_ptr().cast_mut()),
                            c"roomSlot".as_ptr().cast_mut(),
                            c"ceiling".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            c"ceiling".as_ptr().cast_mut()
                        } else {
                            c"floor".as_ptr().cast_mut()
                        };
                        let mut selected_mat: *mut i8 = surface_override(p, r.tag, slot);
                        if (*selected_mat) == 0 {
                            selected_mat = surface_default(app.lib, p, r.tag, slot);
                        }
                        shade = plan_color(app.lib, p, selected_mat, shade);
                    }
                    let highlight: bool = !app.printing && (room_selected(i) as i32) != 0;
                    path(
                        d,
                        r.p,
                        r.n,
                        true,
                        (if (highlight as i32) != 0 {
                            palette.line
                        } else {
                            ((((240u8 as i32) | (((238u8 as u16) as i32) << 8)) as u32)
                                | ((233u8 as u32) << 16))
                        }),
                        if (highlight as i32) != 0 {
                            blend_color(rgb(shade), palette.line, 0.13f64)
                        } else {
                            rgb(shade)
                        },
                        if (highlight as i32) != 0 { 2 } else { 1 },
                    );
                }
                i += 1;
            }
        }
    }
    let index: *mut WallIndex = if !(*d).dc.is_null() {
        wall_index(walls)
    } else {
        null_mut::<WallIndex>()
    };
    if !(*d).dc.is_null()
        && !app.printing
        && !(*d).fitting
        && ((app.ghost as i32) != 0 || (app.above as i32) != 0)
        && (visible(p, c"walls-ghost".as_ptr().cast_mut(), false) as i32) != 0
    {
        let ref_: *mut Json = reference_floor();
        let higher: *mut Json = (if (app.above as i32) != 0 {
            at(get(p, c"levels".as_ptr().cast_mut()), app.level + 1)
        } else {
            null_mut::<Json>()
        });
        let mut faded: Draw = Draw {
            dc: (*d).dc,
            overlay: true,
            ..zeroed()
        };
        reference_walls(&raw mut faded, walls, index, ref_, palette.reference);
        if higher != ref_ {
            reference_walls(
                &raw mut faded,
                walls,
                index,
                higher,
                blend_color(palette.background, palette.extension, 0.55f64),
            );
        }
    }
    foundation_plan(d);
    ceiling_guides(d);
    linework(d);
    ceiling_lines(d);
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if ((*d).collect as i32) != 0 && (here(w) as i32) != 0 && length(vec(w)) > 0.01f64 {
                    note_obstacle(
                        d,
                        FrameLabelBox {
                            center: mul(
                                add(
                                    pt(w, c"a".as_ptr().cast_mut()),
                                    pt(w, c"b".as_ptr().cast_mut()),
                                ),
                                0.5f64,
                            ),
                            axis: unit(vec(w)),
                            half_width: length(vec(w)) * 0.5f64,
                            half_height: num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64,
                            wall: true,
                        },
                    );
                }
                if is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"deck-railing".as_ptr().cast_mut(),
                ) {
                    if (here(w) as i32) != 0
                        && (object_visible(p, w, c"decks".as_ptr().cast_mut(), false) as i32) != 0
                    {
                        owner(d, w);
                        deck_plan(d, deck_railing(p, w, &raw mut app.faces));
                    }
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let footing: bool = is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"slab-footing".as_ptr().cast_mut(),
                );
                let show_frame: bool = !(*d).dc.is_null()
                    && (here(w) as i32) != 0
                    && (visible(p, c"framing".as_ptr().cast_mut(), false) as i32) != 0
                    && (framed_wall(p, w) as i32) != 0;
                if !here(w)
                    || (!show_frame
                        && !object_visible(
                            p,
                            w,
                            if (footing as i32) != 0 {
                                c"foundation".as_ptr().cast_mut()
                            } else {
                                c"walls".as_ptr().cast_mut()
                            },
                            false,
                        ))
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                owner_layer(
                    d,
                    w,
                    if (footing as i32) != 0 {
                        c"foundation".as_ptr().cast_mut()
                    } else {
                        c"walls".as_ptr().cast_mut()
                    },
                );
                if dxf_centerlines((*d).writer) {
                    segment(
                        d,
                        pt(w, c"a".as_ptr().cast_mut()),
                        pt(w, c"b".as_ptr().cast_mut()),
                        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                            | ((38u8 as u32) << 16)),
                        1,
                    );
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                let neighbors: *mut Json = if !index.is_null() {
                    nearby_walls(index, w)
                } else {
                    walls
                };
                if footing {
                    outline(neighbors, w, &raw mut q as *mut V);
                    let basement: bool = is(
                        floor_data(),
                        c"kind".as_ptr().cast_mut(),
                        c"basement".as_ptr().cast_mut(),
                    );
                    let previous: i32 = (*d).dash;
                    if !basement {
                        (*d).dash = 1;
                    }
                    path(
                        d,
                        &raw mut q as *mut V,
                        4,
                        true,
                        rgb(5591627u32),
                        rgb((if (basement as i32) != 0 {
                            14999766
                        } else {
                            15790060
                        }) as u32),
                        1,
                    );
                    (*d).dash = previous;
                    if (basement as i32) != 0 && !(*d).dc.is_null() {
                        layer_pattern(
                            d,
                            &raw mut q as *mut V,
                            rotate(unit(vec(w)), (-3.141592653589793f64) * 0.25f64),
                            4.0f64,
                        );
                    }
                } else if is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"railing".as_ptr().cast_mut(),
                ) {
                    let mut list: RailList = zeroed::<RailList>();
                    railing_runs(p, w, &raw mut list);
                    plan_rails(d, &raw mut list, false);
                } else if is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
                ) {
                    segment(
                        d,
                        pt(w, c"a".as_ptr().cast_mut()),
                        pt(w, c"b".as_ptr().cast_mut()),
                        ((((104u8 as i32) | (((148u8 as u16) as i32) << 8)) as u32)
                            | ((182u8 as u32) << 16)),
                        1,
                    );
                } else {
                    if !(*d).dc.is_null() {
                        outline(neighbors, w, &raw mut q as *mut V);
                    } else {
                        footprint(
                            mul(
                                add(
                                    pt(w, c"a".as_ptr().cast_mut()),
                                    pt(w, c"b".as_ptr().cast_mut()),
                                ),
                                0.5f64,
                            ),
                            atan2(vec(w).y, vec(w).x),
                            length(vec(w)),
                            num(w, c"thickness".as_ptr().cast_mut()),
                            &raw mut q as *mut V,
                        );
                    }
                    if show_frame {
                        path(
                            d,
                            &raw mut q as *mut V,
                            4,
                            true,
                            4294967295u32,
                            rgb(16052976u32),
                            1,
                        );
                        framing_edges(
                            p,
                            neighbors,
                            w,
                            &raw mut q as *mut V,
                            frame_edge_plan as *mut c_void,
                            d as *mut c_void,
                        );
                        if flag(w, c"bearing".as_ptr().cast_mut()) {
                            let dash: i32 = (*d).dash;
                            (*d).dash = 3;
                            segment(
                                d,
                                pt(w, c"a".as_ptr().cast_mut()),
                                pt(w, c"b".as_ptr().cast_mut()),
                                rgb(7226144u32),
                                1,
                            );
                            (*d).dash = dash;
                        }
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let solid: bool = is(
                        app.prefs,
                        c"wallFill".as_ptr().cast_mut(),
                        c"solid".as_ptr().cast_mut(),
                    );
                    path(
                        d,
                        &raw mut q as *mut V,
                        4,
                        true,
                        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                            | ((38u8 as u32) << 16)),
                        (if (solid as i32) != 0 {
                            ((((120u8 as i32) | (((118u8 as u16) as i32) << 8)) as u32)
                                | ((113u8 as u32) << 16))
                        } else {
                            ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                                | ((255u8 as u32) << 16))
                        }),
                        1,
                    );
                    if !(*d).dc.is_null()
                        && (visible(p, c"framing".as_ptr().cast_mut(), false) as i32) != 0
                        && (flag(w, c"bearing".as_ptr().cast_mut()) as i32) != 0
                    {
                        dashed(
                            d,
                            pt(w, c"a".as_ptr().cast_mut()),
                            pt(w, c"b".as_ptr().cast_mut()),
                            rgb(7226144u32),
                        );
                    }
                    if !(*d).dc.is_null()
                        && !(*d).selected
                        && (visible(p, c"wall-layers".as_ptr().cast_mut(), false) as i32) != 0
                    {
                        owner_layer(d, null_mut::<Json>(), c"wall-layers".as_ptr().cast_mut());
                        (*d).owner = w;
                        let spacing: f64 = 1.4f64 / fmax(0.001f64, tool_zoom());
                        let upper: bool =
                            num(w, c"thickness".as_ptr().cast_mut()) >= spacing * 2.0f64;
                        if upper {
                            wall_strips(
                                p,
                                neighbors,
                                w,
                                WALL_UPPER,
                                spacing,
                                draw_layer_strip as *mut c_void,
                                d as *mut c_void,
                            );
                        }
                        if !get(w, c"pony".as_ptr().cast_mut()).is_null() {
                            wall_strips(
                                p,
                                neighbors,
                                w,
                                WALL_LOWER,
                                spacing,
                                draw_layer_strip as *mut c_void,
                                d as *mut c_void,
                            );
                        }
                        owner_layer(d, w, c"walls".as_ptr().cast_mut());
                        if (solid as i32) != 0 && (upper as i32) != 0 {
                            path(
                                d,
                                &raw mut q as *mut V,
                                4,
                                true,
                                ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                                    | ((38u8 as u32) << 16)),
                                4294967295u32,
                                1,
                            );
                        }
                    }
                    if !(*d).dc.is_null()
                        && (*text(w, c"hatch".as_ptr().cast_mut()) as i32) != 0
                        && (visible(p, c"wall-hatching".as_ptr().cast_mut(), false) as i32) != 0
                    {
                        let pattern: i32 = if (is(
                            w,
                            c"hatch".as_ptr().cast_mut(),
                            c"cross".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            5
                        } else {
                            (if (is(
                                w,
                                c"hatch".as_ptr().cast_mut(),
                                c"dense".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                            {
                                4
                            } else {
                                3
                            })
                        };
                        owner_layer(d, null_mut::<Json>(), c"wall-hatching".as_ptr().cast_mut());
                        hatch_polygon(
                            d,
                            &raw mut q as *mut V,
                            4,
                            pattern,
                            ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                                | ((38u8 as u32) << 16)),
                        );
                        owner_layer(d, w, c"walls".as_ptr().cast_mut());
                    }
                }
            }
            i += 1;
        }
    }
    let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(regions) {
            {
                let r: *mut Json = at(regions, i);
                let w: *mut Json = host(p, r);
                if w.is_null()
                    || !here(w)
                    || !object_visible(p, r, c"wall-regions".as_ptr().cast_mut(), false)
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                owner(d, r);
                let finish0: *mut i8 = surface_override(p, r, c"face".as_ptr().cast_mut());
                region_linework(
                    d,
                    w,
                    r,
                    rgb(plan_color(
                        app.lib,
                        p,
                        if (*finish0 as i32) != 0 {
                            finish0
                        } else {
                            c"stone-ledgestone".as_ptr().cast_mut()
                        },
                        11377024u32,
                    )),
                );
            }
            i += 1;
        }
    }
    opening_symbols(d, p, ops);
    header_lines(d, ops);
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if !here(o) {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let layer: *mut i8 = text(definition(app.lib, o), c"layer".as_ptr().cast_mut());
                if !object_visible(
                    p,
                    o,
                    if (*layer as i32) != 0 {
                        layer
                    } else {
                        c"objects".as_ptr().cast_mut()
                    },
                    false,
                ) {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                owner(d, o);
                if !cabinet_type(o).is_null() {
                    cabinet_plan(d, o);
                } else {
                    symbol(d, null_mut::<Json>(), o);
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle5: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
                if !here(o)
                    || !flag(props, c"label".as_ptr().cast_mut())
                    || !object_visible(p, o, c"plant-labels".as_ptr().cast_mut(), false)
                {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                let sp: *mut Json = get(definition(app.lib, o), c"plant".as_ptr().cast_mut());
                if sp.is_null() {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                owner_layer(d, o, c"plant-labels".as_ptr().cast_mut());
                let height: i32 = clamp(round(6.0f64 * tool_zoom()), 9.0f64, 1024.0f64) as i32;
                let here0: V = add(
                    xy(o),
                    v(
                        0.0f64,
                        fmax(
                            num(o, c"width".as_ptr().cast_mut()),
                            num(o, c"depth".as_ptr().cast_mut()),
                        ) * 0.5f64
                            + (9.0f64 + (height as f64) * 0.5f64) / fmax(0.02f64, tool_zoom()),
                    ),
                );
                styled_caption(
                    d,
                    here0,
                    if (*text(props, c"labelText".as_ptr().cast_mut()) as i32) != 0 {
                        text(props, c"labelText".as_ptr().cast_mut())
                    } else {
                        text(sp, c"name".as_ptr().cast_mut())
                    },
                    height,
                    rgb(3103272u32),
                    0.0f64,
                    false,
                    false,
                    true,
                );
            }
            i += 1;
        }
    }
    kitchen_plan(d);
    molding_plan(d);
    {
        let mut i: i32 = 0;
        'cycle6: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if get(
                    get(definition(app.lib, o), c"fx".as_ptr().cast_mut()),
                    c"chimney".as_ptr().cast_mut(),
                )
                .is_null()
                    || !object_visible(p, o, c"fireplaces".as_ptr().cast_mut(), false)
                {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                let mut c: Chimney = zeroed::<Chimney>();
                if !chimney_info(p, o, &raw mut c) {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                let h: f64 = num(floor_data(), c"elevation".as_ptr().cast_mut());
                if (((here(o) as i32) != 0 && (c.exterior as i32) != 0)
                    || (!here(o) && c.base < h - 0.5f64 && c.top > h + 0.5f64))
                {
                    owner(
                        d,
                        (if (here(o) as i32) != 0 {
                            o
                        } else {
                            null_mut::<Json>()
                        }),
                    );
                    path(
                        d,
                        &raw mut c.q as *mut V,
                        c.n,
                        true,
                        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                            | ((38u8 as u32) << 16)),
                        ((((213u8 as i32) | (((204u8 as u16) as i32) << 8)) as u32)
                            | ((195u8 as u32) << 16)),
                        1,
                    );
                    if !c.pipe {
                        {
                            let mut k: i32 = 0;
                            while k < 2 {
                                segment(
                                    d,
                                    *(&raw mut c.q as *mut V).offset(k as isize),
                                    *(&raw mut c.q as *mut V).offset((k + 2) as isize),
                                    ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32)
                                        | ((38u8 as u32) << 16)),
                                    1,
                                );
                                k += 1;
                            }
                        }
                    }
                }
            }
            i += 1;
        }
    }
    opening_labels(d, p, ops);
    {
        let mut i: i32 = 0;
        'cycle8: while i < app.faces.n {
            {
                let mut r: Room = *app.faces.room.offset(i as isize);
                if !object_visible(p, r.tag, c"rooms".as_ptr().cast_mut(), false)
                    && !object_visible(p, r.tag, c"room-labels".as_ptr().cast_mut(), false)
                    && !object_visible(p, r.tag, c"room-dims".as_ptr().cast_mut(), false)
                {
                    {
                        i += 1;
                        continue 'cycle8;
                    }
                }
                if (*d).dc.is_null()
                    && !(*d).selecting
                    && !r.tag.is_null()
                    && (object_visible(p, r.tag, c"rooms".as_ptr().cast_mut(), false) as i32) != 0
                    && (inside((*d).test, r.p, r.n) as i32) != 0
                {
                    owner_layer(d, r.tag, c"rooms".as_ptr().cast_mut());
                    hit_score(d, 1000000.0f64);
                }
                room_caption(d, &raw mut r);
            }
            i += 1;
        }
    }
    living_caption(d);
    if ((*d).has_roof as i32) != 0 && !(*d).dc.is_null() {
        let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle9: while i < count(planes) {
                {
                    let r: *mut Json = at(planes, i);
                    let o: *mut Json = roof_owner(r);
                    if !here(r) || !object_visible(p, o, c"roof".as_ptr().cast_mut(), false) {
                        {
                            i += 1;
                            continue 'cycle9;
                        }
                    }
                    owner_layer(d, o, c"roof".as_ptr().cast_mut());
                    let pts: *mut Json = get(r, c"outline".as_ptr().cast_mut());
                    let q: *mut V = points(pts);
                    pitch_arrow(
                        d,
                        r,
                        q,
                        count(pts),
                        ((((77u8 as i32) | (((91u8 as u16) as i32) << 8)) as u32)
                            | ((120u8 as u32) << 16)),
                        flag(settings(plan()), c"roofPitchDegrees".as_ptr().cast_mut()),
                    );
                    free(q as *mut c_void);
                }
                i += 1;
            }
        }
    }
    free_wall_index(index);
    framing_plan(d);
    (*d).collect = false;
    free((*d).obstacles as *mut c_void);
    (*d).obstacles = null_mut::<FrameLabelBox>();
    (*d).obstacle_cap = {
        let value = 0;
        (*d).n_obstacles = value;
        value
    };
    (*d).has_roof = false;
    memset(
        (&raw mut (*d).spans as *mut i32) as *mut c_void,
        0,
        size_of::<[i32; 4]>(),
    );
    plan_tables(d, p);
    camera_plan(d);
    solar_plan(d, false);
    drop((*d).switches);
    (*d).switches = null_mut::<Json>();
    owner(d, null_mut::<Json>());
}

#[no_mangle]
pub unsafe extern "C" fn begin_plan_output(
    level: i32,
    options: *mut Json,
    center: V,
    zoom: f64,
    width: i32,
    height: i32,
) -> PlanWindow {
    let active: *mut Json = get(plan(), c"activeLayerSet".as_ptr().cast_mut());
    let layer: *mut Json = get(options, c"layerSetId".as_ptr().cast_mut());
    let state: PlanWindow = PlanWindow {
        faces: app.faces,
        colors: palette,
        center: app.center,
        zoom: app.zoom,
        level: app.level,
        width: app.width,
        height: app.height,
        printing: app.printing,
        ghost: app.ghost,
        above: app.above,
        monochrome: app.monochrome,
        active: active,
        value: if !active.is_null() {
            (*active).value
        } else {
            null_mut::<i8>()
        },
    };
    if !active.is_null()
        && (*active).kind == STRING
        && !layer.is_null()
        && (*layer).kind == STRING
        && !find_id(get(plan(), c"layerSets".as_ptr().cast_mut()), str(layer)).is_null()
    {
        (*active).value = (*layer).value;
    }
    app.level = level;
    app.center = center;
    app.zoom = zoom;
    app.width = width;
    app.height = height;
    app.printing = true;
    app.ghost = {
        let value = false;
        app.above = value;
        value
    };
    app.monochrome = flag(options, c"mono".as_ptr().cast_mut());
    palette = drawing_colors(null_mut::<Json>());
    app.faces = detect(plan(), level_id());
    return state;
}

#[no_mangle]
pub unsafe extern "C" fn end_plan_output(state: PlanWindow) {
    free_faces(&raw mut app.faces);
    app.faces = state.faces;
    palette = state.colors;
    app.level = state.level;
    app.center = state.center;
    app.zoom = state.zoom;
    app.width = state.width;
    app.height = state.height;
    app.printing = state.printing;
    app.ghost = state.ghost;
    app.above = state.above;
    app.monochrome = state.monochrome;
    if !state.active.is_null() {
        (*state.active).value = state.value;
    }
}

#[no_mangle]
pub unsafe extern "C" fn dxf_floor_plan(
    writer: *mut DxfWriter,
    index: i32,
    options: *mut Json,
) -> bool {
    let dc: *mut c_void = CreateCompatibleDC(null_mut::<c_void>());
    if dc.is_null() {
        return false;
    }
    let state: PlanWindow = begin_plan_output(
        index,
        options,
        v(0.0f64, 0.0f64),
        clamp(
            number(options, c"zoom".as_ptr().cast_mut(), 2.0f64),
            0.01f64,
            256.0f64,
        ),
        0,
        0,
    );
    let mut d: Draw = Draw {
        dc: dc,
        writer: writer,
        ..zeroed()
    };
    draw_all(&raw mut d);
    end_plan_output(state);
    DeleteDC(dc);
    return dxf_ready(writer);
}

#[no_mangle]
pub unsafe extern "C" fn plan_layer_styles(room_uses: *mut Json) -> *mut Json {
    let p: *mut Json = plan();
    let result: *mut Json = node(OBJECT);
    let sets: *mut Json = get(p, c"layerSets".as_ptr().cast_mut());
    let active: *mut Json = find_id(sets, text(p, c"activeLayerSet".as_ptr().cast_mut()));
    let old: *mut Json = visibility(p, false);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if active.is_null() || old.is_null() || count(levels) == 0 {
        return result;
    }
    let dc: *mut c_void = CreateCompatibleDC(null_mut::<c_void>());
    if dc.is_null() {
        return result;
    }
    let temp: *mut Json = node(OBJECT);
    let all: *mut Json = put(temp, c"overrides".as_ptr().cast_mut(), node(OBJECT));
    let users: *mut Json = get(p, c"userLayers".as_ptr().cast_mut());
    setbool(all, c"framing".as_ptr().cast_mut(), true);
    setbool(all, c"framing-labels".as_ptr().cast_mut(), true);
    setbool(all, c"opening-headers".as_ptr().cast_mut(), true);
    {
        let mut i: i32 = 0;
        while i < count(users) {
            {
                let mut key: [i8; 512] = [0; 512];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 512]>(),
                    c"user:%s".as_ptr().cast_mut(),
                    id(at(users, i)),
                );
                setbool(all, &raw mut key as *mut i8, true);
            }
            i += 1;
        }
    }
    let mut slot: i32 = -1i32;
    {
        let mut i: i32 = 0;
        while i < count(active) {
            if at(active, i) == old {
                slot = i;
            }
            i += 1;
        }
    }
    if slot >= 0 {
        (*(*active).child.offset(slot as isize)) = all;
        {
            let mut i: i32 = 0;
            while i < count(levels) {
                {
                    let saved: PlanWindow =
                        begin_plan_output(i, null_mut::<Json>(), v(0.0f64, 0.0f64), 1.0f64, 0, 0);
                    if !room_uses.is_null() {
                        put(room_uses, level_id(), floor_room_layers());
                    }
                    let mut d: Draw = Draw {
                        dc: dc,
                        samples: result,
                        selecting: true,
                        measuring: true,
                        ..zeroed()
                    };
                    draw_all(&raw mut d);
                    end_plan_output(saved);
                }
                i += 1;
            }
        }
        (*(*active).child.offset(slot as isize)) = old;
    }
    drop(temp);
    DeleteDC(dc);
    {
        let mut i: i32 = 0;
        while i < count(result) {
            {
                unset(at(result, i), c"weights".as_ptr().cast_mut());
                unset(at(result, i), c"textSizes".as_ptr().cast_mut());
            }
            i += 1;
        }
    }
    return result;
}

#[no_mangle]
pub unsafe extern "C" fn measure_output() -> Bounds {
    let dc: *mut c_void = CreateCompatibleDC(null_mut::<c_void>());
    let mut d: Draw = Draw {
        dc: dc,
        selecting: true,
        measuring: true,
        ..zeroed()
    };
    draw_all(&raw mut d);
    if !dc.is_null() {
        DeleteDC(dc);
    }
    return d.extent;
}

#[no_mangle]
pub unsafe extern "C" fn measure_plan() -> Bounds {
    let mut d: Draw = Draw {
        selecting: true,
        measuring: true,
        ..zeroed()
    };
    draw_all(&raw mut d);
    return d.extent;
}

#[no_mangle]
pub unsafe extern "C" fn pick_plan(pos: V, walls_only: bool, foreground: bool) -> *mut Json {
    let mut d: Draw = zeroed::<Draw>();
    d.test = pos;
    draw_all(&raw mut d);
    {
        let mut i: i32 = 0;
        'cycle1: while i < d.hits {
            {
                if (foreground as i32) != 0
                    && (*(&raw mut d.scores as *mut f64).offset(i as isize)) >= 100000.0f64
                {
                    break 'cycle1;
                }
                if !walls_only
                    || strcmp(
                        entity_group(
                            plan(),
                            *(&raw mut d.candidates as *mut *mut Json).offset(i as isize),
                        ),
                        c"walls".as_ptr().cast_mut(),
                    ) == 0
                {
                    return *(&raw mut d.candidates as *mut *mut Json).offset(i as isize);
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn cad_target(p: V) -> *mut Json {
    let mut d: Draw = Draw {
        test: p,
        ..zeroed()
    };
    let items: *mut Json = get(plan(), c"cadShapes".as_ptr().cast_mut());
    let boundaries: *mut Json = get(app.tool_options, c"boundaries".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                if !here(o)
                    || (is(app.tool_options, c"first".as_ptr().cast_mut(), id(o)) as i32) != 0
                    || !find_id(boundaries, id(o)).is_null()
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let layer: *mut i8 = if (*text(o, c"layer".as_ptr().cast_mut()) as i32) != 0 {
                    text(o, c"layer".as_ptr().cast_mut())
                } else {
                    (if !get(o, c"dxfLayer".as_ptr().cast_mut()).is_null() {
                        c"cad-import".as_ptr().cast_mut()
                    } else {
                        (if (flag(o, c"construction".as_ptr().cast_mut()) as i32) != 0 {
                            c"cad-construction".as_ptr().cast_mut()
                        } else {
                            c"cad".as_ptr().cast_mut()
                        })
                    })
                };
                if !object_visible(plan(), o, layer, false) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                owner(&raw mut d, o);
                if !d.owner.is_null() {
                    shape(&raw mut d, o);
                }
            }
            i += 1;
        }
    }
    return d.hit;
}

#[no_mangle]
pub unsafe extern "C" fn pick(pos: V) -> *mut Json {
    return pick_plan(pos, false, false);
}

#[no_mangle]
pub unsafe extern "C" fn pick_next(pos: V, previous: *mut Json) -> *mut Json {
    let mut d: Draw = Draw {
        test: pos,
        ..zeroed()
    };
    draw_all(&raw mut d);
    {
        let mut i: i32 = 0;
        while i < d.hits {
            if (*(&raw mut d.candidates as *mut *mut Json).offset(i as isize)) == previous {
                return *(&raw mut d.candidates as *mut *mut Json)
                    .offset(((i + 1) % d.hits) as isize);
            }
            i += 1;
        }
    }
    return d.hit;
}

#[no_mangle]
pub unsafe extern "C" fn select_region(a: V, b: V) {
    marquee_select(a, b, 0);
}

#[no_mangle]
pub unsafe extern "C" fn marquee_select(a: V, b: V, mode: i32) {
    let pref: *mut i8 = text(app.prefs, c"marquee".as_ptr().cast_mut());
    let mut d: Draw = Draw {
        selecting: true,
        crossing: strcmp(pref, c"intersected".as_ptr().cast_mut()) == 0,
        centers: strcmp(pref, c"center".as_ptr().cast_mut()) == 0,
        ..zeroed()
    };
    include(&raw mut d.region, a);
    include(&raw mut d.region, b);
    draw_all(&raw mut d);
    {
        let mut i: i32 = 0;
        'cycle1: while i < app.faces.n && !d.overflow {
            {
                let r: *mut Room = app.faces.room.offset(i as isize);
                if !object_visible(plan(), (*r).tag, c"rooms".as_ptr().cast_mut(), false)
                    || (item_locked((*r).tag) as i32) != 0
                    || (layer_locked(object_layer(plan(), (*r).tag, c"rooms".as_ptr().cast_mut()))
                        as i32)
                        != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut box_: Bounds = zeroed::<Bounds>();
                {
                    let mut k: i32 = 0;
                    while k < (*r).n {
                        include(&raw mut box_, *(*r).p.offset(k as isize));
                        k += 1;
                    }
                }
                if marquee_match(d.region, box_, c"contained".as_ptr().cast_mut()) {
                    let e: *mut MarqueeEntry = marquee_entry(&raw mut d, room_reference(i));
                    if !e.is_null() {
                        (*e).touch = true;
                    }
                }
            }
            i += 1;
        }
    }
    let mut added: i32 = 0;
    let mut removed: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle3: while i < d.entry_count {
            {
                let e: *mut MarqueeEntry = d.entries.offset(i as isize);
                if !(((*e).touch as i32) != 0
                    || (!d.crossing && (marquee_match(d.region, (*e).box_, pref) as i32) != 0))
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if mode != 0 && (selected((*e).object) as i32) != 0 {
                    if mode == 2 {
                        (*e).change = -1i32;
                        removed += 1;
                    }
                } else {
                    (*e).change = 1;
                    added += 1;
                }
            }
            i += 1;
        }
    }
    if ((d.overflow as i32) != 0
        || ((if mode != 0 { selection_count() } else { 0 }) - removed) + added
            > ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32) + 1)
    {
        notice(wide_ptr!("Select a smaller area, up to 4,096 objects."));
    } else {
        if mode == 0 {
            select_one(null_mut::<Json>());
        }
        {
            let mut pass: i32 = -1i32;
            while pass <= 1 {
                {
                    let mut i: i32 = 0;
                    while i < d.entry_count {
                        if (*d.entries.offset(i as isize)).change == pass {
                            toggle_selection((*d.entries.offset(i as isize)).object);
                        }
                        i += 1;
                    }
                }
                pass += 2;
            }
        }
    }
    free(d.buckets as *mut c_void);
    free(d.entries as *mut c_void);
    update_ui();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn nearest_wall(pos: V, mut tolerance: f64, skip: *mut Json) -> *mut Json {
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let mut hit: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if w == skip
                    || !here(w)
                    || !object_visible(
                        plan(),
                        w,
                        c"walls".as_ptr().cast_mut(),
                        app.view != PLAN_VIEW,
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let delta: f64 = dist(
                    pos,
                    closest(
                        pos,
                        pt(w, c"a".as_ptr().cast_mut()),
                        pt(w, c"b".as_ptr().cast_mut()),
                    ),
                );
                if delta < tolerance {
                    tolerance = delta;
                    hit = w;
                }
            }
            i += 1;
        }
    }
    return hit;
}

unsafe fn walk_arrow(d: *mut Draw, route: *mut Route, at0: f64, end: bool, scale: f64, color: u32) {
    let mut tangent: V = zeroed::<V>();
    let p: V = route_position(route, at0, &raw mut tangent);
    let back: V = sub(
        p,
        mul(
            tangent,
            (if (end as i32) != 0 { 9.0f64 } else { 4.5f64 }) * scale,
        ),
    );
    let half: V = mul(
        perp(tangent),
        (if (end as i32) != 0 { 4.0f64 } else { 4.5f64 }) * scale,
    );
    let mut head: [V; 3] = [add(back, half), p, sub(back, half)];
    path(
        d,
        &raw mut head as *mut V,
        3,
        end,
        color,
        if (end as i32) != 0 {
            color
        } else {
            4294967295u32
        },
        1,
    );
}

unsafe fn key_marker(d: *mut Draw, r: *mut Route, index: i32, scale: f64, color: u32) {
    let k: *mut Key = (*r).keys.offset(index as isize);
    let mut u: V = zeroed::<V>();
    let c: V = xy((*k).point);
    route_position(r, fmin((*k).distance + 0.5f64, (*r).length), &raw mut u);
    u = mul(
        rotate(
            u,
            ((-(*(&raw mut (*k).value as *mut f64).offset(HEADING as isize)))
                * 3.141592653589793f64)
                / 180.0f64,
        ),
        scale,
    );
    let n: V = perp(u);
    let back: V = sub(c, mul(u, 11.0f64));
    let end: V = add(c, mul(u, 5.0f64));
    let mut body: [V; 4] = [
        sub(back, mul(n, 5.0f64)),
        sub(c, mul(n, 5.0f64)),
        add(c, mul(n, 5.0f64)),
        add(back, mul(n, 5.0f64)),
    ];
    let mut lens: [V; 4] = [
        sub(c, mul(n, 2.0f64)),
        sub(end, mul(n, 4.5f64)),
        add(end, mul(n, 4.5f64)),
        add(c, mul(n, 2.0f64)),
    ];
    path(
        d,
        &raw mut body as *mut V,
        4,
        true,
        color,
        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16)),
        1,
    );
    path(d, &raw mut lens as *mut V, 4, true, color, color, 1);
    let mut label: [i8; 20] = [0; 20];
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 20]>(),
        c"%d".as_ptr().cast_mut(),
        index + 1,
    );
    styled_caption(
        d,
        sub(c, mul(u, 5.5f64)),
        &raw mut label as *mut i8,
        px(clamp(6.0f64 * scale * tool_zoom(), 7.0f64, 26.0f64)),
        color,
        0.0f64,
        true,
        false,
        false,
    );
}

unsafe fn draw_walk(d: *mut Draw, walk: *mut Json, draft: bool) {
    if !here(walk) {
        return;
    }
    let pts: *mut Json = get(walk, c"points".as_ptr().cast_mut());
    if count(pts) == 0 || count(pts) > 4096 {
        return;
    }
    let mut r: Route = zeroed::<Route>();
    let show: bool = path_curve(walk, &raw mut r);
    let scale: f64 = camera_scale();
    let px0: f64 = 1.0f64 / fmax(0.02f64, tool_zoom());
    let ink: u32 = (if (draft as i32) != 0 {
        palette.line
    } else {
        ((((40u8 as i32) | (((119u8 as u16) as i32) << 8)) as u32) | ((155u8 as u32) << 16))
    });
    if show {
        let dash: i32 = (*d).dash;
        if draft {
            (*d).dash = 4;
        }
        path(d, r.pts, r.n, false, ink, 4294967295u32, 2);
        (*d).dash = dash;
        if !(*d).dc.is_null() {
            let spacing: f64 = fmax(48.0f64, 60.0f64 * scale);
            {
                let mut s: f64 = spacing;
                while s < r.length - 0.4f64 * spacing {
                    walk_arrow(d, &raw mut r, s, false, scale, ink);
                    s += spacing;
                }
            }
            if !r.closed {
                walk_arrow(d, &raw mut r, r.length, true, scale, ink);
            }
        }
    } else {
        {
            let mut i: i32 = 1;
            while i < count(pts) {
                segment(d, xy(at(pts, i - 1)), xy(at(pts, i)), ink, 2);
                i += 1;
            }
        }
    }
    let details: bool =
        !(*d).dc.is_null() && ((*d).selected as i32) != 0 && !app.printing && !draft;
    {
        let mut i: i32 = 0;
        while i < count(pts) {
            {
                let c: V = xy(at(pts, i));
                disk_plan(
                    d,
                    c,
                    (if i != 0 { 1.8f64 } else { 3.5f64 }) * scale,
                    (if i != 0 {
                        ink
                    } else {
                        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                            | ((255u8 as u32) << 16))
                    }),
                    (if i != 0 {
                        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                            | ((255u8 as u32) << 16))
                    } else {
                        ink
                    }),
                    1,
                );
                if (details as i32) != 0
                    && i != 0
                    && get(at(pts, i), c"key".as_ptr().cast_mut()).is_null()
                {
                    let mut label: [i8; 24] = [0; 24];
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 24]>(),
                        c"%d".as_ptr().cast_mut(),
                        i + 1,
                    );
                    styled_caption(
                        d,
                        add(c, v(10.0f64 * px0, (-10i32 as f64) * px0)),
                        &raw mut label as *mut i8,
                        10,
                        palette.line,
                        0.0f64,
                        false,
                        false,
                        true,
                    );
                }
            }
            i += 1;
        }
    }
    if (show as i32) != 0 && get(walk, c"focus".as_ptr().cast_mut()).is_null() {
        {
            let mut i: i32 = 0;
            while i < r.controls {
                if count(get(
                    (*r.keys.offset(i as isize)).point,
                    c"key".as_ptr().cast_mut(),
                )) != 0
                {
                    key_marker(d, &raw mut r, i, scale, ink);
                }
                i += 1;
            }
        }
    }
    let start: V = xy(at(pts, 0));
    if !(*d).dc.is_null() && !draft {
        styled_caption(
            d,
            sub(start, v(0.0f64, 9.0f64 * scale)),
            text(walk, c"name".as_ptr().cast_mut()),
            px(clamp(6.0f64 * scale * tool_zoom(), 9.0f64, 24.0f64)),
            ink,
            0.0f64,
            false,
            false,
            true,
        );
    }
    if (details as i32) != 0 && (show as i32) != 0 {
        let mut length0: [i8; 64] = [0; 64];
        let mut label: [i8; 160] = [0; 160];
        plan_length(&raw mut length0 as *mut i8, r.length, plan());
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 160]>(),
            c"%s    %.1f s".as_ptr().cast_mut(),
            &raw mut length0 as *mut i8,
            r.duration,
        );
        styled_caption(
            d,
            add(start, v(0.0f64, 15.0f64 * px0)),
            &raw mut label as *mut i8,
            11,
            palette.line,
            0.0f64,
            true,
            false,
            true,
        );
        let mut hover: V = zeroed::<V>();
        if walk == app.sel
            && (is(app.tool_options, c"id".as_ptr().cast_mut(), id(walk)) as i32) != 0
            && (walk_key_preview(&raw mut r, &raw mut hover) as i32) != 0
        {
            (*d).selected = false;
            disk_plan(
                d,
                hover,
                5.0f64 * px0,
                ((((224u8 as i32) | (((85u8 as u16) as i32) << 8)) as u32) | ((47u8 as u32) << 16)),
                ((((248u8 as i32) | (((213u8 as u16) as i32) << 8)) as u32)
                    | ((203u8 as u32) << 16)),
                2,
            );
            (*d).selected = true;
        }
        if walk == app.sel && !at(pts, app.picked_frame).is_null() {
            (*d).selected = false;
            disk_plan(
                d,
                xy(at(pts, app.picked_frame)),
                8.0f64 * px0,
                ((((255u8 as i32) | (((140u8 as u16) as i32) << 8)) as u32) | ((0u8 as u32) << 16)),
                4294967295u32,
                2,
            );
            (*d).selected = true;
        }
    }
    release_route(&raw mut r);
}

unsafe fn draft_walk(d: *mut Draw) {
    let walk: *mut Json = app.draft_path;
    let pts: *mut Json = get(walk, c"points".as_ptr().cast_mut());
    let n: i32 = count(pts);
    if n < 1 || n >= 4096 || dist(xy(at(pts, n - 1)), app.end) <= 1.0f64 {
        draw_walk(d, walk, true);
        return;
    }
    let mut placed: Route = zeroed::<Route>();
    if path_curve(walk, &raw mut placed) {
        path(
            d,
            placed.pts,
            placed.n,
            false,
            ((((40u8 as i32) | (((119u8 as u16) as i32) << 8)) as u32) | ((155u8 as u32) << 16)),
            4294967295u32,
            1,
        );
    }
    release_route(&raw mut placed);
    let draft: *mut Json = copy(walk);
    push(get(draft, c"points".as_ptr().cast_mut()), point(app.end));
    draw_walk(d, draft, true);
    drop(draft);
}

unsafe fn plan_axes(d: *mut Draw, base: V) {
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let ink: u32 = (if k != 0 {
                    ((((46u8 as i32) | (((154u8 as u16) as i32) << 8)) as u32)
                        | ((58u8 as u32) << 16))
                } else {
                    ((((216u8 as i32) | (((57u8 as u16) as i32) << 8)) as u32)
                        | ((43u8 as u32) << 16))
                });
                let u: V = if k != 0 {
                    v(0.0f64, 1.0f64 / tool_zoom())
                } else {
                    v(1.0f64 / tool_zoom(), 0.0f64)
                };
                let tip: V = add(base, mul(u, 40.0f64));
                let a: V = sub(tip, mul(u, 7.0f64));
                let n: V = mul(perp(u), 3.5f64);
                let mut pts: [V; 3] = [tip, add(a, n), sub(a, n)];
                segment(d, base, tip, ink, 2);
                path(d, &raw mut pts as *mut V, 3, true, ink, ink, 1);
                styled_caption(
                    d,
                    add(tip, mul(u, 10.0f64)),
                    if k != 0 {
                        c"Y".as_ptr().cast_mut()
                    } else {
                        c"X".as_ptr().cast_mut()
                    },
                    11,
                    ink,
                    0.0f64,
                    true,
                    false,
                    false,
                );
            }
            k += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sheet_outline(dc: *mut c_void) {
    if (app.printing as i32) != 0
        || !flag(app.prefs, c"layoutDrawingSheet".as_ptr().cast_mut())
        || !visible(plan(), c"drawing-sheet".as_ptr().cast_mut(), false)
    {
        return;
    }
    let mut outer: Bounds = zeroed::<Bounds>();
    let mut printable: Bounds = zeroed::<Bounds>();
    let mut name: [i8; 128] = [0; 128];
    if !drawing_outline(
        plan(),
        level_id(),
        &raw mut outer,
        &raw mut printable,
        &raw mut name as *mut i8,
    ) {
        return;
    }
    let mut d: Draw = Draw { dc: dc, ..zeroed() };
    let color0: u32 =
        ((((47u8 as i32) | (((111u8 as u16) as i32) << 8)) as u32) | ((214u8 as u32) << 16));
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let b: Bounds = if i != 0 { printable } else { outer };
                let mut q: [V; 4] = [b.lo, v(b.hi.x, b.lo.y), b.hi, v(b.lo.x, b.hi.y)];
                d.dash = i;
                path(
                    &raw mut d,
                    &raw mut q as *mut V,
                    4,
                    true,
                    color0,
                    4294967295u32,
                    if i != 0 { 1 } else { 2 },
                );
            }
            i += 1;
        }
    }
    caption(
        &raw mut d,
        v(
            (outer.lo.x + outer.hi.x) * 0.5f64,
            outer.lo.y - 11.0f64 / tool_zoom(),
        ),
        &raw mut name as *mut i8,
        11,
        color0,
    );
}

unsafe extern "C" fn ghost_wall(ctx: *mut c_void, w: *mut Json, a: V, b: V, moving: bool) {
    let d: *mut Draw = ctx as *mut Draw;
    if !moving
        && dist(a, pt(w, c"a".as_ptr().cast_mut())) < 0.001f64
        && dist(b, pt(w, c"b".as_ptr().cast_mut())) < 0.001f64
    {
        return;
    }
    let mut q: [V; 4] = [zeroed::<V>(); 4];
    let n: V = mul(
        perp(unit(sub(b, a))),
        num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64,
    );
    (*(&raw mut q as *mut V).offset(0isize)) = add(a, n);
    (*(&raw mut q as *mut V).offset(1isize)) = add(b, n);
    (*(&raw mut q as *mut V).offset(2isize)) = sub(b, n);
    (*(&raw mut q as *mut V).offset(3isize)) = sub(a, n);
    path(
        d,
        &raw mut q as *mut V,
        4,
        true,
        palette.line,
        4294967295u32,
        if (moving as i32) != 0 { 2 } else { 1 },
    );
}

unsafe fn wall_preview(d: *mut Draw, a: V, b: V) {
    let mut w: *mut Json = app.sel;
    let x: V = pt(w, c"a".as_ptr().cast_mut());
    let y: V = pt(w, c"b".as_ptr().cast_mut());
    if app.handle == 1 || app.handle == 2 {
        stretch_wall(
            plan(),
            w,
            if app.handle == 1 { b } else { x },
            if app.handle == 2 { b } else { y },
            true,
            ghost_wall as *mut c_void,
            d as *mut c_void,
        );
    } else if app.drag_copy {
        ghost_wall(
            d as *mut c_void,
            w,
            add(x, sub(b, a)),
            add(y, sub(b, a)),
            true,
        );
    } else {
        let mut t: Transform = Transform {
            delta: sub(b, a),
            ..zeroed()
        };
        if app.handle == GRIP_ROTATE {
            t = Transform {
                center: mul(add(x, y), 0.5f64),
                angle: wall_grip_angle(w, a, b, app.drag_ctrl, app.drag_shift),
                ..zeroed()
            };
            dashed(d, t.center, b, palette.line);
        }
        transform_walls(
            plan(),
            &raw mut w,
            1,
            t,
            ghost_wall as *mut c_void,
            d as *mut c_void,
        );
    }
}

unsafe fn preview_supported_items(d: *mut Draw, parent: *mut Json) {
    if (*id(parent)) == 0 || get(parent, c"catalogId".as_ptr().cast_mut()).is_null() {
        return;
    }
    let objects: *mut Json = get(plan(), c"objects".as_ptr().cast_mut());
    let selected0: bool = (*d).selected;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if !is(
                    get(o, c"host".as_ptr().cast_mut()),
                    c"id".as_ptr().cast_mut(),
                    id(parent),
                ) || !object_visible(plan(), o, default_layer(o), false)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let draft: *mut Json = copy(o);
                if follow_support(plan(), draft, parent) {
                    (*d).selected = true;
                    symbol(d, null_mut::<Json>(), draft);
                }
                drop(draft);
            }
            i += 1;
        }
    }
    (*d).selected = selected0;
}

unsafe fn group_preview(d: *mut Draw, g: *mut PlanGrips, start: V, end: V) {
    let c: V = (*g).center;
    let turn: bool = app.handle == GRIP_ROTATE;
    let angle: f64 = if (turn as i32) != 0 {
        grip_angle(c, start, end, app.drag_ctrl, app.drag_shift)
    } else {
        0.0f64
    };
    let shift: V = if (turn as i32) != 0 {
        v(0.0f64, 0.0f64)
    } else {
        sub(end, start)
    };
    let mut walls: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                if !app.drag_copy
                    && !get(o, c"thickness".as_ptr().cast_mut()).is_null()
                    && !get(o, c"a".as_ptr().cast_mut()).is_null()
                    && find_id(get(plan(), c"walls".as_ptr().cast_mut()), id(o)) == o
                {
                    if !walls {
                        shift_walls(
                            Transform {
                                delta: shift,
                                center: c,
                                angle: angle,
                                reflect: false,
                            },
                            ghost_wall as *mut c_void,
                            d as *mut c_void,
                        );
                    }
                    walls = true;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                let mut n: i32 = 4;
                if !get(o, c"catalogId".as_ptr().cast_mut()).is_null() {
                    footprint(
                        xy(o),
                        num(o, c"rotation".as_ptr().cast_mut()),
                        num(o, c"width".as_ptr().cast_mut()),
                        num(o, c"depth".as_ptr().cast_mut()),
                        &raw mut q as *mut V,
                    );
                } else if !get(o, c"a".as_ptr().cast_mut()).is_null()
                    && !get(o, c"b".as_ptr().cast_mut()).is_null()
                {
                    (*(&raw mut q as *mut V).offset(0isize)) = pt(o, c"a".as_ptr().cast_mut());
                    (*(&raw mut q as *mut V).offset(1isize)) = pt(o, c"b".as_ptr().cast_mut());
                    n = 2;
                } else {
                    let box_: Bounds = item_bounds(o);
                    if !box_.valid {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let size: V = sub(box_.hi, box_.lo);
                    footprint(
                        mul(add(box_.lo, box_.hi), 0.5f64),
                        0.0f64,
                        size.x,
                        size.y,
                        &raw mut q as *mut V,
                    );
                }
                {
                    let mut j: i32 = 0;
                    while j < n {
                        (*(&raw mut q as *mut V).offset(j as isize)) = add(
                            add(c, shift),
                            rotate(sub(*(&raw mut q as *mut V).offset(j as isize), c), angle),
                        );
                        j += 1;
                    }
                }
                path(
                    d,
                    &raw mut q as *mut V,
                    n,
                    n == 4,
                    palette.line,
                    4294967295u32,
                    2,
                );
            }
            i += 1;
        }
    }
    if turn {
        dashed(d, c, end, palette.line);
    }
}

unsafe fn arc_readout(d: *mut Draw, center: V, first: V, sweep: f64, width: f64) {
    let unit0: f64 = 1.0f64 / fmax(0.02f64, tool_zoom());
    let radius: f64 = dist(first, center);
    if radius <= 0.0f64 || fabs(sweep) < 1e-06f64 {
        return;
    }
    let axis: V = rotate(unit(sub(first, center)), sweep * 0.5f64);
    let on: V = add(center, mul(axis, radius));
    segment(
        d,
        sub(center, v(6.0f64 * unit0, 0.0f64)),
        add(center, v(6.0f64 * unit0, 0.0f64)),
        palette.line,
        1,
    );
    segment(
        d,
        sub(center, v(0.0f64, 6.0f64 * unit0)),
        add(center, v(0.0f64, 6.0f64 * unit0)),
        palette.line,
        1,
    );
    dashed(d, center, on, palette.line);
    let mut r: [i8; 64] = [0; 64];
    let mut len: [i8; 64] = [0; 64];
    let mut result: [i8; 160] = [0; 160];
    plan_length(&raw mut r as *mut i8, radius, plan());
    plan_length(&raw mut len as *mut i8, radius * fabs(sweep), plan());
    snprintf(
        &raw mut result as *mut i8,
        size_of::<[i8; 160]>(),
        c"R %s   Arc %s".as_ptr().cast_mut(),
        &raw mut r as *mut i8,
        &raw mut len as *mut i8,
    );
    styled_caption(
        d,
        add(on, mul(axis, width * 0.5f64 + 22.0f64 * unit0)),
        &raw mut result as *mut i8,
        12,
        palette.line,
        0.0f64,
        true,
        false,
        true,
    );
}

// Limit the translucent fill to the band. Content under the wall, including
// doors, grid lines and intersections, stays visible during a drag.

unsafe fn preview_wall_band(d: *mut Draw, band: *mut V, n: i32) {
    let mut pixels: [tagPOINT; 722] = [zeroed::<tagPOINT>(); 722];
    if (n < 3 || n > ((size_of::<[tagPOINT; 722]>() / size_of::<tagPOINT>()) as i32)) {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            (*(&raw mut pixels as *mut tagPOINT).offset(i as isize)) =
                pixel(*band.offset(i as isize));
            i += 1;
        }
    }
    let mut filled: bool = false;
    let mask: *mut c_void = CreatePolygonRgn(&raw mut pixels as *mut tagPOINT, n, 1);
    let state: i32 = if !mask.is_null() { SaveDC((*d).dc) } else { 0 };
    if state != 0 {
        let mut r: tagRECT = zeroed::<tagRECT>();
        if ExtSelectClipRgn((*d).dc, mask, 1) > 1 && GetClipBox((*d).dc, &raw mut r) > 1 {
            let color0: *mut c_void = CreateCompatibleDC((*d).dc);
            let dot0: *mut c_void = CreateCompatibleBitmap((*d).dc, 1, 1);
            let old: *mut c_void = if !color0.is_null() && !dot0.is_null() {
                SelectObject(color0, dot0)
            } else {
                null_mut::<c_void>()
            };
            if !old.is_null() {
                SetPixelV(color0, 0, 0, palette.line);
                filled = AlphaBlend(
                    (*d).dc,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    color0,
                    0,
                    0,
                    1,
                    1,
                    _BLENDFUNCTION {
                        BlendOp: 0u8,
                        BlendFlags: 0u8,
                        SourceConstantAlpha: 89u8,
                        AlphaFormat: 0u8,
                    },
                ) != 0;
                SelectObject(color0, old);
            }
            if !dot0.is_null() {
                DeleteObject(dot0);
            }
            if !color0.is_null() {
                DeleteDC(color0);
            }
        }
        RestoreDC((*d).dc, state);
    }
    if !mask.is_null() {
        DeleteObject(mask);
    }
    path(
        d,
        band,
        n,
        true,
        palette.line,
        if (filled as i32) != 0 {
            4294967295u32
        } else {
            blend_color(palette.background, palette.line, 0.35f64)
        },
        1,
    );
}

unsafe fn pending_wall(d: *mut Draw, a: V, b: V, chord: bool) {
    if dist(a, b) < 0.5f64 {
        return;
    }
    let width: f64 = drawing_width(app.tool, app.variant);
    let n: V = mul(perp(unit(sub(b, a))), width / 2.0f64);
    if (chord as i32) != 0 || drawing_kind(app.tool, app.variant) == DIVIDER {
        dashed(d, a, b, palette.line);
    } else {
        let mut band: [V; 4] = [add(a, n), add(b, n), sub(b, n), sub(a, n)];
        preview_wall_band(
            d,
            &raw mut band as *mut V,
            ((size_of::<[V; 4]>() / size_of::<V>()) as i32),
        );
    }
    if dist(a, b) >= 1.0f64 {
        dimension(
            d,
            a,
            b,
            width / 2.0f64 + 18.0f64 / fmax(0.02f64, tool_zoom()),
        );
    }
}

unsafe fn bending_wall(d: *mut Draw) {
    let a: V = app.bend_a;
    let b: V = app.bend_b;
    let mut pts: [V; 361] = [zeroed::<V>(); 361];
    let mut center: V = zeroed::<V>();
    let n: i32 = arc_points(
        a,
        b,
        app.mouse,
        2.0f64,
        &raw mut pts as *mut V,
        &raw mut center,
    );
    let mut sweep: f64 = 0.0;
    if n == 0
        || dist(a, center) > 100000.0f64
        || !arc_geometry(a, app.mouse, b, &raw mut center, &raw mut sweep)
    {
        pending_wall(d, a, b, false);
        return;
    }
    let width: f64 = drawing_width(app.tool, app.variant);
    let mut band: [V; 722] = [zeroed::<V>(); 722];
    {
        let mut i: i32 = 0;
        while i <= n {
            {
                let half: V = mul(
                    unit(sub(*(&raw mut pts as *mut V).offset(i as isize), center)),
                    width / 2.0f64,
                );
                (*(&raw mut band as *mut V).offset(i as isize)) =
                    add(*(&raw mut pts as *mut V).offset(i as isize), half);
                (*(&raw mut band as *mut V).offset(((2 * n + 1) - i) as isize)) =
                    sub(*(&raw mut pts as *mut V).offset(i as isize), half);
            }
            i += 1;
        }
    }
    preview_wall_band(d, &raw mut band as *mut V, 2 * (n + 1));
    arc_readout(d, center, a, sweep, width);
}

unsafe fn stair_dimensions(d: *mut Draw, o: *mut Json) {
    let l: StairLayout = stair_layout(plan(), o, null_mut::<c_void>(), null_mut::<c_void>());
    let r: f64 = num(o, c"rotation".as_ptr().cast_mut());
    let lo: V = l.local.lo;
    let hi: V = l.local.hi;
    let corner: V = add(xy(o), rotate(hi, r));
    dimension(
        d,
        add(xy(o), rotate(v(lo.x, hi.y), r)),
        corner,
        16.0f64 / tool_zoom(),
    );
    dimension(
        d,
        corner,
        add(xy(o), rotate(v(hi.x, lo.y), r)),
        16.0f64 / tool_zoom(),
    );
    let grip: V = add(xy(o), rotate(v((lo.x + hi.x) / 2.0f64, hi.y + 24.0f64), r));
    let mut label: [i8; 256] = [0; 256];
    stair_summary(o, &raw mut label as *mut i8);
    caption(
        d,
        v(
            (l.box_.lo.x + l.box_.hi.x) * 0.5f64,
            fmax(
                l.box_.hi.y + 38.0f64 / tool_zoom(),
                grip.y + 22.0f64 / tool_zoom(),
            ),
        ),
        &raw mut label as *mut i8,
        11,
        (if (l.short_tread as i32) != 0 || (l.high_riser as i32) != 0 {
            ((((194u8 as i32) | (((65u8 as u16) as i32) << 8)) as u32) | ((45u8 as u32) << 16))
        } else {
            palette.line
        }),
    );
}

unsafe extern "C" fn draw_dim_handle(data: *mut c_void, code: i32, p: V) {
    let d: *mut Draw = data as *mut Draw;
    let mut size: f64 = ((2 * palette.handle_size + 1) as f64) / tool_zoom();
    if code >= DIM_ROTATE_GRIP && code < DIM_GAP_GRIP {
        disk_plan(d, p, size * 0.52f64, palette.line, palette.secondary, 1);
        return;
    }
    let point0: bool = code < DIM_LABEL_GRIP;
    let label: bool = code >= DIM_LABEL_GRIP && code < DIM_ROTATE_GRIP;
    let mut q: [V; 4] = [zeroed::<V>(); 4];
    if !point0 {
        size *= if (label as i32) != 0 { 0.7f64 } else { 0.85f64 };
    }
    footprint(
        p,
        if (point0 as i32) != 0 || code == DIM_ADD_GRIP {
            0.0f64
        } else {
            (3.141592653589793f64 / 4.0f64)
        },
        size,
        size,
        &raw mut q as *mut V,
    );
    path(
        d,
        &raw mut q as *mut V,
        4,
        true,
        palette.line,
        if (point0 as i32) != 0 {
            palette.handle
        } else {
            (if (label as i32) != 0 {
                palette.selected_edge
            } else {
                palette.secondary
            })
        },
        1,
    );
    if code == DIM_ADD_GRIP {
        let u: V = v(size * 0.38f64, 0.0f64);
        segment(d, sub(p, u), add(p, u), palette.line, 1);
        segment(d, sub(p, perp(u)), add(p, perp(u)), palette.line, 1);
    }
}

unsafe fn draw_grips(d: *mut Draw, g: *mut PlanGrips, size: f64) {
    if (*g).box_.valid {
        let mut corners: [V; 4] = [zeroed::<V>(); 4];
        let span: V = sub((*g).box_.hi, (*g).box_.lo);
        footprint(
            (*g).center,
            0.0f64,
            span.x,
            span.y,
            &raw mut corners as *mut V,
        );
        {
            let mut i: i32 = 0;
            while i < 4 {
                dashed(
                    d,
                    *(&raw mut corners as *mut V).offset(i as isize),
                    *(&raw mut corners as *mut V).offset(((i + 1) % 4) as isize),
                    palette.line,
                );
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < count((*g).leaders) {
            {
                let pts: *mut Json = get(at((*g).leaders, i), c"pts".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    while j < count(pts) {
                        {
                            let mut q: [V; 4] = [zeroed::<V>(); 4];
                            footprint(xy(at(pts, j)), 0.0f64, size, size, &raw mut q as *mut V);
                            path(
                                d,
                                &raw mut q as *mut V,
                                4,
                                true,
                                palette.line,
                                palette.handle,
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
    let gates: i32 = count(get((*g).fence, c"gates".as_ptr().cast_mut()));
    {
        let mut i: i32 = 0;
        while i < (*g).n + gates {
            {
                let p: V = (if i < (*g).n {
                    (*(&raw mut (*g).at as *mut V).offset(i as isize))
                } else {
                    gate_position((*g).fence, i - (*g).n)
                });
                let mut q: [V; 16] = [zeroed::<V>(); 16];
                let code: i32 = (if i < (*g).n {
                    (*(&raw mut (*g).code as *mut i32).offset(i as isize))
                } else {
                    GRIP_SITE_GATE
                });
                if code == GRIP_ROTATE {
                    let start: V = if ((*g).box_.valid as i32) != 0 {
                        v(p.x, (*g).box_.lo.y)
                    } else {
                        sub(
                            p,
                            mul(
                                unit(sub(p, (*g).center)),
                                6.0f64 + 18.0f64 / fmax(tool_zoom(), 0.05f64),
                            ),
                        )
                    };
                    segment(d, start, p, palette.line, 1);
                    {
                        let mut j: i32 = 0;
                        while (j < ((size_of::<[V; 16]>() / size_of::<V>()) as i32)) {
                            (*(&raw mut q as *mut V).offset(j as isize)) = add(
                                p,
                                rotate(
                                    v(size * 0.66f64, 0.0f64),
                                    ((2.0f64 * 3.141592653589793f64 * (j as f64))
                                        / (((size_of::<[V; 16]>() / size_of::<V>()) as i32)
                                            as f64)),
                                ),
                            );
                            j += 1;
                        }
                    }
                    path(
                        d,
                        &raw mut q as *mut V,
                        ((size_of::<[V; 16]>() / size_of::<V>()) as i32),
                        true,
                        palette.line,
                        palette.secondary,
                        1,
                    );
                } else {
                    let wire: bool = code == GRIP_MOVE
                        && !get(app.sel, c"from".as_ptr().cast_mut()).is_null()
                        && !get(app.sel, c"to".as_ptr().cast_mut()).is_null();
                    let moving: bool = (code == GRIP_MOVE && !wire)
                        || code == GRIP_SITE_REFERENCE
                        || code == GRIP_SITE_GATE;
                    footprint(
                        p,
                        if (wire as i32) != 0 || code == GRIP_SWING || code == GRIP_CONNECT {
                            (3.141592653589793f64 / 4.0f64)
                        } else {
                            0.0f64
                        },
                        size,
                        size,
                        &raw mut q as *mut V,
                    );
                    path(
                        d,
                        &raw mut q as *mut V,
                        4,
                        true,
                        palette.line,
                        if (moving as i32) != 0 {
                            palette.selected_edge
                        } else {
                            (if code == GRIP_SWING || code == GRIP_CONNECT {
                                palette.secondary
                            } else {
                                palette.handle
                            })
                        },
                        1,
                    );
                    if moving {
                        let u: V = v(size * 0.4f64, 0.0f64);
                        segment(d, sub(p, u), add(p, u), palette.line, 1);
                        segment(d, sub(p, perp(u)), add(p, perp(u)), palette.line, 1);
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn paint_overlay(d: *mut Draw) {
    let set: *mut PaintSet = paint_preview();
    if set.is_null() || (*set).n == 0 || ((*set).limited as i32) != 0 {
        return;
    }
    let l: *mut Json = floor_data();
    {
        let mut i: i32 = 0;
        while i < app.faces.edges {
            {
                let e: Stretch = *app.faces.edge.offset(i as isize);
                let half: V = mul(
                    perp(unit(vec(e.wall))),
                    num(e.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64,
                );
                {
                    let mut right: i32 = 0;
                    'cycle2: while right <= 1 {
                        {
                            let mut h: PaintHit = PaintHit {
                                owner: e.wall,
                                level: l,
                                room: if right != 0 { e.right } else { e.left },
                                ..zeroed()
                            };
                            strcpy(
                                &raw mut h.slot as *mut i8,
                                if right != 0 {
                                    c"right".as_ptr().cast_mut()
                                } else {
                                    c"left".as_ptr().cast_mut()
                                },
                            );
                            if !paint_contains(set, &raw mut h) {
                                {
                                    right += 1;
                                    continue 'cycle2;
                                }
                            }
                            let off: V = mul(half, (if right != 0 { (-1i32) } else { 1 }) as f64);
                            segment(d, add(e.a, off), add(e.b, off), palette.line, 4);
                        }
                        right += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let mut last: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle3: while i < (*set).n {
            {
                let mut h: PaintHit = *(*set).items.offset(i as isize);
                let owner: *mut Json = h.owner;
                if h.level != l || (!owner.is_null() && owner == last) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if (strncmp(
                    &raw mut h.slot as *mut i8,
                    c"left".as_ptr().cast_mut(),
                    4usize,
                ) == 0
                    || strncmp(
                        &raw mut h.slot as *mut i8,
                        c"right".as_ptr().cast_mut(),
                        5usize,
                    ) == 0)
                    && !get(owner, c"thickness".as_ptr().cast_mut()).is_null()
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if (h.room >= 0
                    && h.room < app.faces.n
                    && (owner.is_null() || owner == (*app.faces.room.offset(h.room as isize)).tag))
                {
                    let room: Room = *app.faces.room.offset(h.room as isize);
                    path(d, room.p, room.n, true, palette.line, 4294967295u32, 3);
                } else if !get(owner, c"pts".as_ptr().cast_mut()).is_null()
                    && !run_info(owner).is_null()
                {
                    let pts: *mut Json = get(owner, c"pts".as_ptr().cast_mut());
                    {
                        let mut k: i32 = 1;
                        while k < count(pts) {
                            segment(d, xy(at(pts, k - 1)), xy(at(pts, k)), palette.line, 4);
                            k += 1;
                        }
                    }
                } else if !get(owner, c"catalogId".as_ptr().cast_mut()).is_null() {
                    let mut q: [V; 4] = [zeroed::<V>(); 4];
                    footprint(
                        xy(owner),
                        num(owner, c"rotation".as_ptr().cast_mut()),
                        num(owner, c"width".as_ptr().cast_mut()),
                        num(owner, c"depth".as_ptr().cast_mut()),
                        &raw mut q as *mut V,
                    );
                    path(
                        d,
                        &raw mut q as *mut V,
                        4,
                        true,
                        palette.line,
                        4294967295u32,
                        3,
                    );
                } else {
                    let b: Bounds = item_bounds(owner);
                    if b.valid {
                        let mut q: [V; 4] = [b.lo, v(b.hi.x, b.lo.y), b.hi, v(b.lo.x, b.hi.y)];
                        path(
                            d,
                            &raw mut q as *mut V,
                            4,
                            true,
                            palette.line,
                            4294967295u32,
                            3,
                        );
                    }
                }
                last = owner;
            }
            i += 1;
        }
    }
    let s: *mut i8 = paint_readout_text();
    let w: f64 = fmin(
        (app.width as f64) / 2.0f64,
        (strlen(s) as f64) * 3.2f64 + 6.0f64,
    );
    let a: tagPOINT = pixel(app.mouse);
    let q: V = world(v(
        clamp((a.x as f64) + w + 16.0f64, w, (app.width as f64) - w),
        clamp((a.y + 22) as f64, 10.0f64, (app.height - 10) as f64),
    ));
    styled_caption(
        d,
        q,
        s,
        12,
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
        0.0f64,
        false,
        false,
        true,
    );
}

unsafe fn draw_paste(d: *mut Draw) {
    let s: *mut PasteOutline = &raw mut app.paste;
    if !(*s).placed || !(*s).box_.valid || app.drag != 0 || (app.chorded as i32) != 0 {
        return;
    }
    if (*s).n == 0 || ((*s).limited as i32) != 0 {
        let mut q: [V; 4] = [zeroed::<V>(); 4];
        let size: V = sub((*s).box_.hi, (*s).box_.lo);
        footprint(
            add(mul(add((*s).box_.lo, (*s).box_.hi), 0.5f64), (*s).delta),
            0.0f64,
            size.x,
            size.y,
            &raw mut q as *mut V,
        );
        {
            let mut i: i32 = 0;
            while i < 4 {
                dashed(
                    d,
                    *(&raw mut q as *mut V).offset(i as isize),
                    *(&raw mut q as *mut V).offset(((i + 1) % 4) as isize),
                    palette.line,
                );
                i += 1;
            }
        }
        return;
    }
    let pen: *mut c_void = CreatePen(0, 1, palette.line);
    if pen.is_null() {
        return;
    }
    let old: *mut c_void = SelectObject((*d).dc, pen);
    let mut pts: [tagPOINT; 512] = [zeroed::<tagPOINT>(); 512];
    let mut lengths: [u32; 256] = [0; 256];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[u32; 256]>() / size_of::<u32>()) as i32)) {
            (*(&raw mut lengths as *mut u32).offset(i as isize)) = 2u32;
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*s).n {
            {
                let n: i32 = (if ((*s).n - i
                    < ((size_of::<[tagPOINT; 512]>() / size_of::<tagPOINT>()) as i32))
                {
                    ((*s).n - i)
                } else {
                    ((size_of::<[tagPOINT; 512]>() / size_of::<tagPOINT>()) as i32)
                });
                {
                    let mut j: i32 = 0;
                    while j < n {
                        (*(&raw mut pts as *mut tagPOINT).offset(j as isize)) =
                            pixel(add(*(*s).points.offset((i + j) as isize), (*s).delta));
                        j += 1;
                    }
                }
                PolyPolyline(
                    (*d).dc,
                    &raw mut pts as *mut tagPOINT,
                    &raw mut lengths as *mut u32,
                    (n / 2) as u32,
                );
            }
            i += ((size_of::<[tagPOINT; 512]>() / size_of::<tagPOINT>()) as i32);
        }
    }
    SelectObject((*d).dc, old);
    DeleteObject(pen);
}

#[no_mangle]
pub unsafe extern "C" fn render_plan(dc: *mut c_void) {
    let mut rect: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: app.width,
        bottom: app.height,
    };
    palette = drawing_colors(
        (if (app.printing as i32) != 0 {
            null_mut::<Json>()
        } else {
            app.prefs
        }),
    );
    let previous_bg: u32 = SetDCBrushColor(dc, palette.background);
    FillRect(dc, &raw mut rect, GetStockObject(18));
    SetDCBrushColor(dc, previous_bg);
    SetBkMode(dc, 1);
    let mut d: Draw = zeroed::<Draw>();
    d.dc = dc;
    d.overlay = true;
    if (app.grid as i32) != 0 && !app.printing {
        let mut step: f64 = clamp(
            number(
                app.prefs,
                c"displayGrid".as_ptr().cast_mut(),
                if units(plan()) >= MM {
                    (1000.0f64 / 25.4f64)
                } else {
                    48.0f64
                },
            ),
            0.01f64,
            12000.0f64,
        );
        while step * tool_zoom() < 16.0f64 {
            step *= 2.0f64;
        }
        let a: V = world(v(0.0f64, 0.0f64));
        let b: V = world(v(app.width as f64, app.height as f64));
        {
            let mut x: f64 = ceil(a.x / step) * step;
            while x <= b.x && x + step > x {
                segment(
                    &raw mut d,
                    v(x, a.y),
                    v(x, b.y),
                    if fmod(fabs(round(x / step)), 4.0f64) < 0.1f64 {
                        palette.grid_major
                    } else {
                        palette.grid
                    },
                    1,
                );
                x += step;
            }
        }
        {
            let mut y: f64 = ceil(a.y / step) * step;
            while y <= b.y && y + step > y {
                segment(
                    &raw mut d,
                    v(a.x, y),
                    v(b.x, y),
                    if fmod(fabs(round(y / step)), 4.0f64) < 0.1f64 {
                        palette.grid_major
                    } else {
                        palette.grid
                    },
                    1,
                );
                y += step;
            }
        }
    }
    d.overlay = false;
    sheet_outline(dc);
    draw_all(&raw mut d);
    d.overlay = true;
    if app.printing {
        return;
    }
    d.selected = false;
    if app.tool == PAINT_TOOL {
        paint_overlay(&raw mut d);
    }
    if (app.corner_hover as i32) != 0 && app.drag == 0 {
        let mut q: [V; 6] = [zeroed::<V>(); 6];
        if corner_preview(app.mouse, &raw mut q as *mut V) {
            d.dash = 1;
            path(
                &raw mut d,
                &raw mut q as *mut V,
                6,
                true,
                palette.line,
                4294967295u32,
                1,
            );
            d.dash = 0;
            disk_plan(
                &raw mut d,
                *(&raw mut q as *mut V).offset(1isize),
                fmax(2.0f64, 5.0f64 / tool_zoom()),
                palette.line,
                4294967295u32,
                2,
            );
        }
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(app.cad_points) {
            {
                let o: *mut Json = at(app.cad_points, i);
                if !here(o) {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let c: V = xy(o);
                let mut a: V = v(4.0f64 / tool_zoom(), 4.0f64 / tool_zoom());
                segment(&raw mut d, sub(c, a), add(c, a), palette.line, 1);
                a.x = -a.x;
                segment(&raw mut d, sub(c, a), add(c, a), palette.line, 1);
            }
            i += 1;
        }
    }
    if dim_tool(app.variant) {
        let opts: *mut Json = app.tool_options;
        let q: V = if app.drag == 1 {
            app.end
        } else {
            (if !get(opts, c"b".as_ptr().cast_mut()).is_null()
                || get(opts, c"cursor".as_ptr().cast_mut()).is_null()
            {
                app.mouse
            } else {
                pt(opts, c"cursor".as_ptr().cast_mut())
            })
        };
        let rows: *mut Json = dim_preview(q);
        {
            let mut j: i32 = 0;
            while j < count(rows) {
                dim_plan(&raw mut d, at(rows, j), true);
                j += 1;
            }
        }
        drop(rows);
    }
    if ((note_sketch() as i32) != 0
        || (note_body(app.variant) as i32) != 0
        || app.variant == NOTE_POINT
        || app.variant == NOTE_MARK
        || app.variant == NOTE_LIST)
        && app.edit_mode == 0
    {
        let draft: *mut Json = note_preview();
        if !draft.is_null() {
            let numbers: *mut Json = node(OBJECT);
            setnum(numbers, id(draft), 1.0f64);
            d.selected = true;
            annotation_plan(&raw mut d, draft, numbers);
            d.selected = false;
            drop(numbers);
            drop(draft);
        }
    }
    if (cad_picking() as i32) != 0 && !get(app.tool_options, c"hover".as_ptr().cast_mut()).is_null()
    {
        let target: *mut Json = find_id(
            get(plan(), c"cadShapes".as_ptr().cast_mut()),
            text(app.tool_options, c"hover".as_ptr().cast_mut()),
        );
        if !target.is_null() && (here(target) as i32) != 0 && !item_locked(target) {
            let preview: *mut Json = copy(target);
            setstr(
                preview,
                c"color".as_ptr().cast_mut(),
                c"#d97706".as_ptr().cast_mut(),
            );
            setstr(
                preview,
                c"dash".as_ptr().cast_mut(),
                c"dashed".as_ptr().cast_mut(),
            );
            setnum(
                preview,
                c"weight".as_ptr().cast_mut(),
                fmax(
                    2.0f64,
                    number(target, c"weight".as_ptr().cast_mut(), 1.0f64) + 1.0f64,
                ),
            );
            unset(preview, c"fill".as_ptr().cast_mut());
            unset(preview, c"imageId".as_ptr().cast_mut());
            shape(&raw mut d, preview);
            drop(preview);
        }
    }
    if (cad_drawing() as i32) != 0 && (!app.sketch.is_null() || !app.arc_track.is_null()) {
        cad_overlay(&raw mut d);
    }
    if app.variant == CAD_STRETCH
        && (!get(app.tool_options, c"a".as_ptr().cast_mut()).is_null() || app.drag == DRAG_CAD)
    {
        let box_: bool = (get(app.tool_options, c"a".as_ptr().cast_mut())
            != (null_mut::<c_void>() as *mut Json));
        let delta: V = if app.drag == DRAG_CAD {
            sub(app.end, app.start)
        } else {
            v(0.0f64, 0.0f64)
        };
        let a: V = if (box_ as i32) != 0 {
            add(pt(app.tool_options, c"a".as_ptr().cast_mut()), delta)
        } else {
            app.start
        };
        let b: V = if (box_ as i32) != 0 {
            add(pt(app.tool_options, c"b".as_ptr().cast_mut()), delta)
        } else {
            app.end
        };
        let mut q: [V; 4] = [a, v(a.x, b.y), b, v(b.x, a.y)];
        d.dash = 1;
        path(
            &raw mut d,
            &raw mut q as *mut V,
            4,
            true,
            palette.line,
            4294967295u32,
            1,
        );
        d.dash = 0;
        if box_ {
            let c: V = mul(add(a, b), 0.5f64);
            let step: f64 = 1.0f64 / tool_zoom();
            footprint(
                c,
                0.0f64,
                11.0f64 * step,
                11.0f64 * step,
                &raw mut q as *mut V,
            );
            path(
                &raw mut d,
                &raw mut q as *mut V,
                4,
                true,
                palette.line,
                ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                    | ((255u8 as u32) << 16)),
                1,
            );
            {
                let mut i: i32 = 0;
                while i < 2 {
                    {
                        let u: V = if i != 0 {
                            v(0.0f64, 3.0f64 * step)
                        } else {
                            v(3.0f64 * step, 0.0f64)
                        };
                        segment(&raw mut d, sub(c, u), add(c, u), palette.line, 1);
                    }
                    i += 1;
                }
            }
            if length(delta) > 0.05f64
                && (option(app.prefs, c"temporaryDimensions".as_ptr().cast_mut(), true) as i32) != 0
            {
                dimension(&raw mut d, app.start, app.end, (-18i32 as f64) * step);
            }
        }
    }
    if app.variant == CAD_INSERT_BLOCK {
        let draft: *mut Json = copy(app.tool_options);
        setpt(
            draft,
            c"at".as_ptr().cast_mut(),
            if (app.snap_active as i32) != 0 {
                app.snapped
            } else {
                app.mouse
            },
        );
        d.selected = true;
        draw_block(&raw mut d, draft);
        d.selected = false;
        drop(draft);
    }
    if option(app.prefs, c"axesFloating".as_ptr().cast_mut(), true) {
        plan_axes(&raw mut d, world(v(16.5f64, (app.height as f64) - 58.5f64)));
    }
    if flag(app.prefs, c"axesFixed".as_ptr().cast_mut()) {
        plan_axes(&raw mut d, v(0.0f64, 0.0f64));
    }
    if flag(app.prefs, c"axesOrigin".as_ptr().cast_mut()) {
        let arm: f64 = 10.0f64 / tool_zoom();
        segment(&raw mut d, v(-arm, 0.0f64), v(arm, 0.0f64), palette.line, 1);
        segment(&raw mut d, v(0.0f64, -arm), v(0.0f64, arm), palette.line, 1);
    }
    if app.crosshairs {
        let size: f64 = clamp(
            number(app.prefs, c"crosshairSize".as_ptr().cast_mut(), 100.0f64),
            1.0f64,
            100.0f64,
        ) / 100.0f64;
        let a: V = v(((app.width as f64) * size) / app.zoom, 0.0f64);
        let b: V = v(0.0f64, ((app.height as f64) * size) / app.zoom);
        segment(
            &raw mut d,
            sub(app.mouse, a),
            add(app.mouse, a),
            palette.crosshair,
            1,
        );
        segment(
            &raw mut d,
            sub(app.mouse, b),
            add(app.mouse, b),
            palette.crosshair,
            1,
        );
    }
    if app.snap_active {
        let c: V = app.snapped;
        let mut box_: [V; 4] = [zeroed::<V>(); 4];
        let r: f64 = 5.0f64 / tool_zoom();
        let ink: u32 = palette.snap;
        'cases7: {
            match app.snap_kind {
                SNAP_MID => {
                    (*(&raw mut box_ as *mut V).offset(0isize)) = add(c, v(0.0f64, (-1.2f64) * r));
                    (*(&raw mut box_ as *mut V).offset(1isize)) = add(c, v(1.1f64 * r, 0.8f64 * r));
                    (*(&raw mut box_ as *mut V).offset(2isize)) =
                        add(c, v((-1.1f64) * r, 0.8f64 * r));
                    path(
                        &raw mut d,
                        &raw mut box_ as *mut V,
                        3,
                        true,
                        ink,
                        4294967295u32,
                        2,
                    );
                }
                SNAP_CENTER => {
                    disk_plan(&raw mut d, c, r, ink, 4294967295u32, 2);
                }
                SNAP_QUAD => {
                    footprint(
                        c,
                        3.141592653589793f64 / 4.0f64,
                        1.7f64 * r,
                        1.7f64 * r,
                        &raw mut box_ as *mut V,
                    );
                    path(
                        &raw mut d,
                        &raw mut box_ as *mut V,
                        4,
                        true,
                        ink,
                        4294967295u32,
                        2,
                    );
                }
                SNAP_CROSS => {
                    let mut i: i32 = -1i32;
                    while i <= 1 {
                        {
                            let offset: V = v(r * (i as f64), r);
                            segment(&raw mut d, sub(c, offset), add(c, offset), ink, 2);
                        }
                        i += 2;
                    }
                }
                SNAP_PERP => {
                    segment(&raw mut d, add(c, v(-r, r)), add(c, v(r, r)), ink, 2);
                    segment(
                        &raw mut d,
                        add(c, v(0.0f64, -r)),
                        add(c, v(0.0f64, r)),
                        ink,
                        2,
                    );
                }
                _ => {
                    if app.snap_kind == SNAP_NEAR {
                        disk_plan(&raw mut d, c, 0.45f64 * r, ink, ink, 1);
                    }
                    footprint(c, 0.0f64, 2.0f64 * r, 2.0f64 * r, &raw mut box_ as *mut V);
                    path(
                        &raw mut d,
                        &raw mut box_ as *mut V,
                        4,
                        true,
                        ink,
                        4294967295u32,
                        2,
                    );
                }
            }
        }
    }
    if (app.drag == 1 || app.variant == CAM_WALL)
        && app.variant >= CAM_PLACE
        && app.variant <= CAM_WALL
    {
        let mut edge: [V; 2] = [zeroed::<V>(); 2];
        let a: V = if app.drag == 1 { app.start } else { app.mouse };
        let b: V = if app.drag == 1 { app.end } else { a };
        let preview: *mut Json = camera_preview(app.variant, a, b, &raw mut edge as *mut V);
        if !preview.is_null() {
            if app.variant == CAM_WALL {
                segment(
                    &raw mut d,
                    *(&raw mut edge as *mut V).offset(0isize),
                    *(&raw mut edge as *mut V).offset(1isize),
                    palette.line,
                    4,
                );
            }
            d.selected = true;
            camera_marker(&raw mut d, preview, true);
            d.selected = false;
            drop(preview);
        }
    }
    if (plane_pending() as i32) != 0
        && !get(app.tool_options, c"firstPt".as_ptr().cast_mut()).is_null()
    {
        let x: V = pt(app.tool_options, c"firstPt".as_ptr().cast_mut());
        let mut y: V = if (app.snap_active as i32) != 0 {
            app.snapped
        } else {
            app.mouse
        };
        if app.variant == GABLE_LINE {
            y = gable_target(x, y, keydown(17));
        }
        segment(&raw mut d, x, y, palette.line, 2);
    } else if plane_pending() {
        let a: V = pt(app.tool_options, c"a".as_ptr().cast_mut());
        let b: V = pt(app.tool_options, c"b".as_ptr().cast_mut());
        let mut u: V = perp(unit(sub(b, a)));
        let mut h: f64 = dot(
            sub(
                if (app.snap_active as i32) != 0 {
                    app.snapped
                } else {
                    app.mouse
                },
                a,
            ),
            u,
        );
        if h < 0.0f64 {
            u = mul(u, -1i32 as f64);
            h = -h;
        }
        let over: f64 = if app.variant == CEILING_PLANE {
            0.0f64
        } else {
            plane_overhang()
        };
        let mut q: [V; 4] = [
            sub(a, mul(u, over)),
            sub(b, mul(u, over)),
            add(b, mul(u, h)),
            add(a, mul(u, h)),
        ];
        if app.variant == CEILING_PLANE && h >= 6.0f64 {
            draw_ceiling_slope(
                &raw mut d,
                &raw mut q as *mut V,
                plane_pitch(),
                palette.line,
            );
        } else {
            path(
                &raw mut d,
                &raw mut q as *mut V,
                4,
                true,
                palette.line,
                4294967295u32,
                2,
            );
            dashed(&raw mut d, a, b, palette.line);
        }
    }
    if !app.sketch.is_null() && (run_drawing() as i32) != 0 {
        let preview: *mut Json = run_preview();
        if !preview.is_null() {
            run_plan(&raw mut d, preview, 0, true);
            drop(preview);
        }
        let mut box_: [V; 4] = [zeroed::<V>(); 4];
        footprint(
            xy(at(app.sketch, 0)),
            0.0f64,
            7.0f64 / tool_zoom(),
            7.0f64 / tool_zoom(),
            &raw mut box_ as *mut V,
        );
        path(
            &raw mut d,
            &raw mut box_ as *mut V,
            4,
            true,
            palette.line,
            palette.line,
            1,
        );
    } else if count(app.sketch) != 0 && !cad_drawing() && !note_sketch() {
        let mut q: [V; 1025] = [zeroed::<V>(); 1025];
        let mut n: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < count(app.sketch) {
                if n < 1024 {
                    (*(&raw mut q as *mut V).offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = xy(at(app.sketch, i));
                }
                i += 1;
            }
        }
        let site_drawing: bool = site_sketch();
        (*(&raw mut q as *mut V).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = if (site_drawing as i32) != 0 {
            app.end
        } else {
            (if (app.snap_active as i32) != 0 {
                app.snapped
            } else {
                app.mouse
            })
        };
        if site_drawing {
            let pts: *mut Json = copy(app.sketch);
            if dist(
                *(&raw mut q as *mut V).offset((n - 1) as isize),
                *(&raw mut q as *mut V).offset((n - 2) as isize),
            ) > 0.01f64
            {
                push(pts, point(*(&raw mut q as *mut V).offset((n - 1) as isize)));
            }
            if count(pts) >= 2 {
                site_preview_plan(&raw mut d, pts);
            }
            drop(pts);
            if (app.sketch_closed as i32) != 0 && n >= 3 {
                dashed(
                    &raw mut d,
                    *(&raw mut q as *mut V).offset((n - 1) as isize),
                    *(&raw mut q as *mut V).offset(0isize),
                    palette.line,
                );
            }
            if (n > 3
                && (site_closes() as i32) != 0
                && dist(
                    *(&raw mut q as *mut V).offset((n - 1) as isize),
                    *(&raw mut q as *mut V).offset(0isize),
                ) * tool_zoom()
                    < 10.0f64)
            {
                let mut ring0: [V; 16] = [zeroed::<V>(); 16];
                {
                    let mut i: i32 = 0;
                    while (i < ((size_of::<[V; 16]>() / size_of::<V>()) as i32)) {
                        (*(&raw mut ring0 as *mut V).offset(i as isize)) = add(
                            *(&raw mut q as *mut V).offset(0isize),
                            rotate(
                                v(8.0f64 / tool_zoom(), 0.0f64),
                                ((2.0f64 * 3.141592653589793f64 * (i as f64))
                                    / (((size_of::<[V; 16]>() / size_of::<V>()) as i32) as f64)),
                            ),
                        );
                        i += 1;
                    }
                }
                path(
                    &raw mut d,
                    &raw mut ring0 as *mut V,
                    ((size_of::<[V; 16]>() / size_of::<V>()) as i32),
                    true,
                    rgb(1483594u32),
                    4294967295u32,
                    2,
                );
            }
            if dist(
                *(&raw mut q as *mut V).offset((n - 1) as isize),
                *(&raw mut q as *mut V).offset((n - 2) as isize),
            ) > 1.0f64
                && (option(app.prefs, c"temporaryDimensions".as_ptr().cast_mut(), true) as i32) != 0
            {
                dimension(
                    &raw mut d,
                    *(&raw mut q as *mut V).offset((n - 2) as isize),
                    *(&raw mut q as *mut V).offset((n - 1) as isize),
                    (-15i32 as f64) / tool_zoom(),
                );
            }
        }
        path(
            &raw mut d,
            &raw mut q as *mut V,
            n,
            !site_drawing && (app.sketch_closed as i32) != 0 && n >= 3,
            palette.line,
            4294967295u32,
            2,
        );
        {
            let mut i: i32 = 0;
            while i < n - 1 {
                {
                    let mut box_: [V; 4] = [zeroed::<V>(); 4];
                    footprint(
                        *(&raw mut q as *mut V).offset(i as isize),
                        0.0f64,
                        7.0f64 / tool_zoom(),
                        7.0f64 / tool_zoom(),
                        &raw mut box_ as *mut V,
                    );
                    path(
                        &raw mut d,
                        &raw mut box_ as *mut V,
                        4,
                        true,
                        palette.line,
                        (if i != 0 {
                            ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                                | ((255u8 as u32) << 16))
                        } else {
                            palette.line
                        }),
                        1,
                    );
                }
                i += 1;
            }
        }
    }
    if !app.draft_path.is_null() {
        draft_walk(&raw mut d);
    }
    let grip: f64 = ((2 * palette.handle_size + 1) as f64) / tool_zoom();
    let ring: *mut Json = if app.tool == SELECT_TOOL && selection_count() == 1 && !app.printing {
        editable_ring(app.sel)
    } else {
        null_mut::<Json>()
    };
    let run: bool = !ring.is_null() && !run_info(app.sel).is_null();
    let site: bool = !ring.is_null() && (site_is_path(app.sel) as i32) != 0;
    let open_ring: bool = !ring.is_null() && (open_edit_path(app.sel) as i32) != 0;
    let cad_item: bool = selection_count() == 1 && (cad_selected(app.sel) as i32) != 0;
    if (cad_item as i32) != 0
        && (is(
            app.sel,
            c"kind".as_ptr().cast_mut(),
            c"line".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && count(ring) == 2
        && (option(app.prefs, c"temporaryDimensions".as_ptr().cast_mut(), true) as i32) != 0
    {
        dimension(
            &raw mut d,
            xy(at(ring, 0)),
            xy(at(ring, 1)),
            (-18i32 as f64) / tool_zoom(),
        );
    }
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            {
                let a: V = xy(at(ring, i));
                let b: V = xy(at(ring, (i + 1) % count(ring)));
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                footprint(a, 0.0f64, grip, grip, &raw mut q as *mut V);
                path(
                    &raw mut d,
                    &raw mut q as *mut V,
                    4,
                    true,
                    palette.line,
                    palette.handle,
                    1,
                );
                if ((!cad_item
                    || (is(
                        app.sel,
                        c"kind".as_ptr().cast_mut(),
                        c"polyline".as_ptr().cast_mut(),
                    ) as i32)
                        != 0)
                    && (!open_ring || i + 1 < count(ring))
                    && dist(a, b) * tool_zoom()
                        >= ((if (run as i32) != 0 {
                            36
                        } else {
                            (if (site as i32) != 0 { 28 } else { 22 })
                        }) as f64))
                {
                    footprint(
                        mul(add(a, b), 0.5f64),
                        3.141592653589793f64 * 0.25f64,
                        grip * 0.8f64,
                        grip * 0.8f64,
                        &raw mut q as *mut V,
                    );
                    path(
                        &raw mut d,
                        &raw mut q as *mut V,
                        4,
                        true,
                        palette.line,
                        palette.secondary,
                        1,
                    );
                    if (run as i32) != 0
                        && (option(app.prefs, c"temporaryDimensions".as_ptr().cast_mut(), true)
                            as i32)
                            != 0
                    {
                        let half: f64 = if (is(
                            run_info(app.sel),
                            c"family".as_ptr().cast_mut(),
                            c"duct".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            (run_width(app.sel) / 2.0f64)
                        } else {
                            0.0f64
                        };
                        dimension(&raw mut d, a, b, half + 20.0f64 / tool_zoom());
                    } else if (site as i32) != 0
                        && (option(app.prefs, c"temporaryDimensions".as_ptr().cast_mut(), true)
                            as i32)
                            != 0
                    {
                        dimension(
                            &raw mut d,
                            a,
                            b,
                            number(app.sel, c"width".as_ptr().cast_mut(), 0.0f64) * 0.5f64
                                + 18.0f64 / tool_zoom(),
                        );
                    }
                }
            }
            i += 1;
        }
    }
    if app.tool == SELECT_TOOL
        && selection_count() == 1
        && (option(app.prefs, c"temporaryDimensions".as_ptr().cast_mut(), true) as i32) != 0
    {
        let mut list: [Clearance; 8] = [zeroed::<Clearance>(); 8];
        let n: i32 = clearances(
            plan(),
            app.sel,
            tool_zoom(),
            &raw mut list as *mut Clearance,
        );
        {
            let mut j: i32 = 0;
            while j < n {
                {
                    let mut g: Clearance = *(&raw mut list as *mut Clearance).offset(j as isize);
                    let a: V = add(g.a, g.shift);
                    let b: V = add(g.b, g.shift);
                    let size: f64 = fmin(7.0f64 / tool_zoom(), g.value / 3.0f64);
                    segment(&raw mut d, a, b, palette.line, 1);
                    line_head(
                        &raw mut d,
                        a,
                        b,
                        c"arrow".as_ptr().cast_mut(),
                        size,
                        palette.line,
                        1,
                    );
                    line_head(
                        &raw mut d,
                        b,
                        a,
                        c"arrow".as_ptr().cast_mut(),
                        size,
                        palette.line,
                        1,
                    );
                    if length(g.shift) > 0.001f64 {
                        segment(&raw mut d, g.a, a, palette.line, 1);
                        segment(&raw mut d, g.b, b, palette.line, 1);
                    }
                    styled_caption(
                        &raw mut d,
                        mul(add(a, b), 0.5f64),
                        &raw mut g.label as *mut i8,
                        13,
                        palette.line,
                        0.0f64,
                        true,
                        false,
                        true,
                    );
                }
                j += 1;
            }
        }
    }
    let selected_dim: bool = selection_count() == 1
        && strcmp(
            entity_group(plan(), app.sel),
            c"dimensions".as_ptr().cast_mut(),
        ) == 0;
    let mut grip_a: V = pt(app.sel, c"a".as_ptr().cast_mut());
    let mut grip_b: V = pt(app.sel, c"b".as_ptr().cast_mut());
    if selected_dim {
        if !app.printing {
            dim_handles(
                app.sel,
                draw_dim_handle as *mut c_void,
                &raw mut d as *mut c_void,
            );
        }
    } else if selection_count() == 1
        && (!get(app.sel, c"a".as_ptr().cast_mut()).is_null()
            || (frame_endpoints(app.sel, &raw mut grip_a, &raw mut grip_b) as i32) != 0)
    {
        let a: V = grip_a;
        let b: V = grip_b;
        {
            let mut i: i32 = 0;
            while i < 2 {
                {
                    let mut q: [V; 4] = [zeroed::<V>(); 4];
                    footprint(
                        if i != 0 { a } else { b },
                        0.0f64,
                        grip,
                        grip,
                        &raw mut q as *mut V,
                    );
                    let handle: u32 =
                        if (option(app.prefs, c"startEndIndicators".as_ptr().cast_mut(), true)
                            as i32)
                            != 0
                        {
                            (if i != 0 {
                                palette.secondary
                            } else {
                                palette.selected_edge
                            })
                        } else {
                            palette.handle
                        };
                    path(
                        &raw mut d,
                        &raw mut q as *mut V,
                        4,
                        true,
                        palette.line,
                        handle,
                        1,
                    );
                }
                i += 1;
            }
        }
        if !get(app.sel, c"thickness".as_ptr().cast_mut()).is_null() {
            dimension(&raw mut d, a, b, (-20i32 as f64) / tool_zoom());
        }
    }
    let mut grips: PlanGrips = plan_grips();
    let stair_selected: bool = !app.sel.is_null()
        && selection_count() == 1
        && !get(app.sel, c"type".as_ptr().cast_mut()).is_null()
        && find_id(get(plan(), c"stairs".as_ptr().cast_mut()), id(app.sel)) == app.sel;
    if (stair_selected as i32) != 0 && !app.printing && app.drag == 0 {
        stair_dimensions(&raw mut d, app.sel);
    }
    if !app.printing && app.drag == 0 && !get(app.sel, c"curve".as_ptr().cast_mut()).is_null() {
        let mut curve: CurveChain = zeroed::<CurveChain>();
        if curve_chain(plan(), app.sel, &raw mut curve) {
            arc_readout(
                &raw mut d,
                curve.center,
                *(&raw mut curve.points as *mut V).offset(0isize),
                curve.sweep,
                num(app.sel, c"thickness".as_ptr().cast_mut()),
            );
        }
    }
    if !app.printing
        && selection_count() == 1
        && (!get(app.sel, c"from".as_ptr().cast_mut()).is_null()
            || !get(app.sel, c"catalogId".as_ptr().cast_mut()).is_null())
    {
        circuit_overlay(&raw mut d);
    }
    draw_grips(&raw mut d, &raw mut grips, grip);
    if selection_count() == 1
        && !app.printing
        && (is(
            device_meta(app.sel),
            c"mount".as_ptr().cast_mut(),
            c"wall".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let mut h: [i8; 64] = [0; 64];
        let mut label: [i8; 96] = [0; 96];
        plan_length(
            &raw mut h as *mut i8,
            num(app.sel, c"elevation".as_ptr().cast_mut())
                + 0.5f64 * num(app.sel, c"height".as_ptr().cast_mut()),
            plan(),
        );
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 96]>(),
            c"%s AFF".as_ptr().cast_mut(),
            &raw mut h as *mut i8,
        );
        let pos: V = sub(
            device_anchor(app.sel),
            rotate(
                v(0.0f64, 4.0f64 + 8.0f64 / tool_zoom()),
                num(app.sel, c"rotation".as_ptr().cast_mut()),
            ),
        );
        caption(&raw mut d, pos, &raw mut label as *mut i8, 10, palette.line);
    }
    if app.bending {
        bending_wall(&raw mut d);
    }
    if app.edit_mode == POSITION_PASTE {
        draw_paste(&raw mut d);
    } else if app.variant == FRAME_REF && app.drag == 0 && app.edit_mode == 0 {
        let marker: *mut Json = node(OBJECT);
        setstr(
            marker,
            c"kind".as_ptr().cast_mut(),
            c"reference-marker".as_ptr().cast_mut(),
        );
        setpt(
            marker,
            c"a".as_ptr().cast_mut(),
            snap_position(app.mouse, false, keydown(17), keydown(83), false),
        );
        d.selected = true;
        frame_line_plan(&raw mut d, marker, true);
        d.selected = false;
        drop(marker);
    } else if app.variant == WALL_REGION
        && app.edit_mode == 0
        && !app.chorded
        && (app.drag == 0 || app.drag == 1)
    {
        let a: V = if app.drag != 0 { app.start } else { app.mouse };
        let b: V = if app.drag != 0 { app.end } else { a };
        let w: *mut Json = region_wall_at(a);
        let draft: *mut Json = region_draft(w, a, b, dist(a, b) * tool_zoom() < 4.0f64);
        if !draft.is_null() {
            region_linework(&raw mut d, w, draft, palette.line);
            if !flag(draft, c"full".as_ptr().cast_mut()) {
                dimension(
                    &raw mut d,
                    along(w, num(draft, c"s0".as_ptr().cast_mut())),
                    along(w, num(draft, c"s1".as_ptr().cast_mut())),
                    (-18i32 as f64) / tool_zoom(),
                );
            }
            drop(draft);
        }
    } else if (roof_placement() as i32) != 0
        && app.variant != CEILING_PLANE
        && app.variant != ROOF_PLANE
        && app.edit_mode == 0
        && !app.chorded
        && (app.drag == 0 || app.drag == 1)
    {
        let a: V = if app.drag != 0 {
            app.start
        } else {
            snap_position(app.mouse, false, keydown(17), keydown(83), false)
        };
        let b: V = if app.drag != 0 { app.end } else { a };
        let mut r: *mut Json = null_mut::<Json>();
        let o: *mut Json = roof_draft(a, b, &raw mut r);
        if !o.is_null() && !get(o, c"at".as_ptr().cast_mut()).is_null() {
            let data: *mut Json = dormer_model(plan(), o, r);
            let planes: *mut Json = get(data, c"planes".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                while i < count(planes) {
                    {
                        let outline: *mut Json = get(at(planes, i), c"outline".as_ptr().cast_mut());
                        {
                            let mut j: i32 = 0;
                            while j < count(outline) {
                                dashed(
                                    &raw mut d,
                                    xy(at(outline, j)),
                                    xy(at(outline, (j + 1) % count(outline))),
                                    palette.line,
                                );
                                j += 1;
                            }
                        }
                    }
                    i += 1;
                }
            }
            let half: V = mul(
                perp(pt(r, c"up".as_ptr().cast_mut())),
                num(o, c"width".as_ptr().cast_mut()) * 0.5f64,
            );
            segment(&raw mut d, add(a, half), sub(a, half), palette.line, 2);
            drop(data);
        } else if !o.is_null() {
            let mut q: [V; 24] = [zeroed::<V>(); 24];
            let n: i32 = sky_outline(o, r, &raw mut q as *mut V);
            path(
                &raw mut d,
                &raw mut q as *mut V,
                n,
                true,
                palette.line,
                4294967295u32,
                2,
            );
        }
        drop(o);
    } else if (opening_tool() as i32) != 0
        && app.edit_mode == 0
        && !app.chorded
        && (app.drag == 0 || app.drag == 1)
    {
        let c: OpeningPlacement = opening_candidate(
            null_mut::<Json>(),
            if app.drag != 0 { app.start } else { app.mouse },
            if app.drag != 0 {
                (&raw mut app.end)
            } else {
                null_mut::<V>()
            },
        );
        let draft: *mut Json = if !c.draft.is_null() {
            c.draft
        } else {
            c.existing
        };
        if !draft.is_null() {
            let center: V = along(c.wall, num(draft, c"offset".as_ptr().cast_mut()));
            let axis: V = unit(vec(c.wall));
            let mut q: [V; 4] = [zeroed::<V>(); 4];
            footprint(
                center,
                atan2(axis.y, axis.x),
                num(draft, c"width".as_ptr().cast_mut()),
                num(c.wall, c"thickness".as_ptr().cast_mut()) + 2.0f64,
                &raw mut q as *mut V,
            );
            if (c.fit as i32) != 0 && !c.draft.is_null() {
                d.selected = true;
                symbol(&raw mut d, c.wall, draft);
                d.selected = false;
            }
            path(
                &raw mut d,
                &raw mut q as *mut V,
                4,
                true,
                (if (c.fit as i32) != 0 {
                    palette.line
                } else {
                    ((((194u8 as i32) | (((65u8 as u16) as i32) << 8)) as u32)
                        | ((45u8 as u32) << 16))
                }),
                4294967295u32,
                2,
            );
        }
        drop(c.draft);
    } else if app.tool == STAIR
        && app.edit_mode == 0
        && !app.chorded
        && (app.drag == 0 || app.drag == 1)
    {
        let a: V = if app.drag != 0 {
            app.start
        } else {
            (if (app.snap_active as i32) != 0 {
                app.snapped
            } else {
                app.mouse
            })
        };
        let b: V = if app.drag != 0 { app.end } else { a };
        let o: *mut Json = stair_draft(
            a,
            b,
            (if app.drag != 0 {
                (app.drag_ctrl as i32)
            } else {
                (keydown(17) as i32)
            }) != 0,
            app.drag != 0 && (app.press_alt as i32) != 0,
        );
        if !o.is_null() {
            let mut l: StairLayout =
                stair_layout(plan(), o, null_mut::<c_void>(), null_mut::<c_void>());
            d.selected = true;
            stair_plan(&raw mut d, o, false);
            d.selected = false;
            let mut label: [i8; 256] = [0; 256];
            stair_summary(o, &raw mut label as *mut i8);
            caption(
                &raw mut d,
                v(
                    (l.box_.lo.x + l.box_.hi.x) * 0.5f64,
                    l.box_.hi.y + 32.0f64 / tool_zoom(),
                ),
                &raw mut label as *mut i8,
                11,
                (if (l.short_tread as i32) != 0 || (l.high_riser as i32) != 0 {
                    ((((194u8 as i32) | (((65u8 as u16) as i32) << 8)) as u32)
                        | ((45u8 as u32) << 16))
                } else {
                    palette.line
                }),
            );
            if app.drag != 0
                && dist(a, b) >= 12.0f64
                && app.variant != STAIR_KIND
                && (app.stair_kind == 0 || app.stair_kind == 6)
            {
                dimension(
                    &raw mut d,
                    mul(
                        add(
                            *(&raw mut l.bottom as *mut V).offset(0isize),
                            *(&raw mut l.bottom as *mut V).offset(1isize),
                        ),
                        0.5f64,
                    ),
                    mul(
                        add(
                            *(&raw mut l.top as *mut V).offset(0isize),
                            *(&raw mut l.top as *mut V).offset(1isize),
                        ),
                        0.5f64,
                    ),
                    num(o, c"width".as_ptr().cast_mut()) * 0.5f64 + 10.0f64 / tool_zoom(),
                );
            }
            drop(o);
        }
    } else if app.drag == 1 || (app.chain as i32) != 0 {
        let a: V = app.start;
        let b: V = app.end;
        if app.tool == SELECT_TOOL
            && (app.sel.is_null() || app.marquee != 0 || app.edit_mode == ZOOM_REGION)
        {
            let mut rect0: [V; 4] = [a, v(b.x, a.y), b, v(a.x, b.y)];
            path(
                &raw mut d,
                &raw mut rect0 as *mut V,
                4,
                true,
                palette.line,
                4294967295u32,
                1,
            );
        } else if app.tool == SELECT_TOOL && !app.sel.is_null() {
            if selection_count() > 1 && (grips.box_.valid as i32) != 0 {
                group_preview(&raw mut d, &raw mut grips, a, b);
            } else if selection_count() == 1
                && !get(app.sel, c"thickness".as_ptr().cast_mut()).is_null()
                && !get(app.sel, c"a".as_ptr().cast_mut()).is_null()
                && find_id(get(plan(), c"walls".as_ptr().cast_mut()), id(app.sel)) == app.sel
            {
                wall_preview(&raw mut d, a, b);
            } else if selection_count() == 1 && solar_source(app.sel) == app.sel {
                let draft: *mut Json = copy(app.sel);
                solar_move(draft, a, b, app.handle);
                let start: V = pt(draft, c"at".as_ptr().cast_mut());
                let head: V = solar_head(draft);
                segment(&raw mut d, start, head, palette.line, 2);
                disk_plan(
                    &raw mut d,
                    head,
                    5.0f64 / fmax(0.01f64, tool_zoom()),
                    palette.line,
                    palette.handle,
                    1,
                );
                drop(draft);
            } else if selection_count() == 1
                && !get(app.sel, c"position".as_ptr().cast_mut()).is_null()
                && !get(app.sel, c"target".as_ptr().cast_mut()).is_null()
            {
                let draft: *mut Json = copy(app.sel);
                if camera_drag(draft, app.handle, a, b, app.drag_shift, true) {
                    d.selected = true;
                    camera_marker(&raw mut d, draft, true);
                    d.selected = false;
                }
                drop(draft);
            } else if selection_count() == 1 && (movable_note(app.sel) as i32) != 0 {
                let draft: *mut Json = copy(app.sel);
                let nums: *mut Json = note_numbers(plan());
                if move_note(draft, app.handle, a, b, app.drag_shift, true) {
                    d.selected = true;
                    annotation_plan(&raw mut d, draft, nums);
                    d.selected = false;
                }
                drop(nums);
                drop(draft);
            } else if stair_selected {
                let draft: *mut Json = copy(app.sel);
                if app.handle > GRIP_MOVE && app.handle < GRIP_END {
                    drag_shape(draft, app.handle, b, app.drag_ctrl, app.drag_shift);
                } else {
                    setxy(draft, add(xy(draft), sub(b, a)));
                }
                d.selected = true;
                stair_plan(&raw mut d, draft, false);
                d.selected = false;
                stair_dimensions(&raw mut d, draft);
                drop(draft);
            } else if !get(app.sel, c"src".as_ptr().cast_mut()).is_null()
                && !cad_source_data(plan(), app.sel).is_null()
            {
                let draft: *mut Json = copy(app.sel);
                if app.handle == GRIP_ROTATE || app.handle == GRIP_EDGE {
                    resize_import(draft, app.handle, a, b, app.drag_shift);
                } else {
                    translate_body(draft, sub(b, a));
                }
                d.selected = true;
                let mut remaining: i32 = IMPORT_DRAW_LIMIT;
                draw_import(&raw mut d, draft, &raw mut remaining);
                d.selected = false;
                drop(draft);
            } else if !get(app.sel, c"def".as_ptr().cast_mut()).is_null()
                && !get(app.sel, c"at".as_ptr().cast_mut()).is_null()
            {
                let draft: *mut Json = copy(app.sel);
                if app.handle == GRIP_ROTATE {
                    drag_shape(draft, app.handle, b, app.drag_ctrl, app.drag_shift);
                } else {
                    translate_body(draft, sub(b, a));
                }
                d.selected = true;
                draw_block(&raw mut d, draft);
                d.selected = false;
                drop(draft);
            } else if cad_item {
                let draft: *mut Json = copy(app.sel);
                if cad_drag_shape(draft, app.handle, a, b) {
                    d.selected = true;
                    shape(&raw mut d, draft);
                    d.selected = false;
                    let pts: *mut Json = get(draft, c"pts".as_ptr().cast_mut());
                    if option(app.prefs, c"temporaryDimensions".as_ptr().cast_mut(), true) {
                        if is(
                            draft,
                            c"kind".as_ptr().cast_mut(),
                            c"line".as_ptr().cast_mut(),
                        ) {
                            dimension(
                                &raw mut d,
                                xy(at(pts, 0)),
                                xy(at(pts, 1)),
                                (-18i32 as f64) / tool_zoom(),
                            );
                        } else if (flag(draft, c"box".as_ptr().cast_mut()) as i32) != 0
                            || (flag(draft, c"rect".as_ptr().cast_mut()) as i32) != 0
                        {
                            dimension(
                                &raw mut d,
                                xy(at(pts, 0)),
                                xy(at(pts, 1)),
                                (-18i32 as f64) / tool_zoom(),
                            );
                            dimension(
                                &raw mut d,
                                xy(at(pts, 1)),
                                xy(at(pts, 2)),
                                (-18i32 as f64) / tool_zoom(),
                            );
                        } else if app.handle >= GRIP_EDGE && app.handle < GRIP_END {
                            let c: V = xy(at(pts, 0));
                            let u: V = if app.handle == GRIP_EDGE {
                                v(
                                    number(
                                        draft,
                                        c"rx".as_ptr().cast_mut(),
                                        num(draft, c"r".as_ptr().cast_mut()),
                                    ),
                                    0.0f64,
                                )
                            } else {
                                v(0.0f64, num(draft, c"ry".as_ptr().cast_mut()))
                            };
                            dimension(
                                &raw mut d,
                                c,
                                add(c, rotate(u, num(draft, c"rot".as_ptr().cast_mut()))),
                                0.0f64,
                            );
                        }
                    }
                }
                drop(draft);
            } else if app.handle == GRIP_SITE_GATE {
                let draft: *mut Json = copy(app.sel);
                let index: i32 = gate_hit(draft, a);
                if index >= 0 && (drag_gate(draft, a, b) as i32) != 0 {
                    d.selected = true;
                    fence_plan(&raw mut d, draft);
                    d.selected = false;
                    dashed(&raw mut d, b, gate_position(draft, index), palette.line);
                }
                drop(draft);
            } else if app.handle == GRIP_SITE_REFERENCE {
                dashed(&raw mut d, a, b, palette.line);
                elevation_mark(&raw mut d, b, 6.0f64 / tool_zoom(), palette.line, true);
            } else if app.handle == GRIP_SITE_RADIUS {
                let radius: f64 = clamp(
                    round(dist(b, pt(app.sel, c"c".as_ptr().cast_mut()))),
                    6.0f64,
                    1000000.0f64,
                );
                let mut q: [V; 48] = [zeroed::<V>(); 48];
                let center: V = pt(app.sel, c"c".as_ptr().cast_mut());
                {
                    let mut i: i32 = 0;
                    while (i < ((size_of::<[V; 48]>() / size_of::<V>()) as i32)) {
                        (*(&raw mut q as *mut V).offset(i as isize)) = add(
                            center,
                            rotate(
                                v(radius, 0.0f64),
                                ((2.0f64 * 3.141592653589793f64 * (i as f64))
                                    / (((size_of::<[V; 48]>() / size_of::<V>()) as i32) as f64)),
                            ),
                        );
                        i += 1;
                    }
                }
                path(
                    &raw mut d,
                    &raw mut q as *mut V,
                    ((size_of::<[V; 48]>() / size_of::<V>()) as i32),
                    true,
                    palette.line,
                    4294967295u32,
                    2,
                );
                dimension(
                    &raw mut d,
                    center,
                    *(&raw mut q as *mut V).offset(0isize),
                    0.0f64,
                );
            } else if app.handle > GRIP_MOVE && app.handle < GRIP_END {
                let draft: *mut Json = copy(app.sel);
                if drag_shape(draft, app.handle, b, app.drag_ctrl, app.drag_shift) {
                    let w: *mut Json = host(plan(), draft);
                    if !w.is_null() {
                        symbol(&raw mut d, w, draft);
                    } else {
                        let mut q: [V; 4] = [zeroed::<V>(); 4];
                        let width: f64 = num(draft, c"width".as_ptr().cast_mut());
                        let depth: f64 = num(draft, c"depth".as_ptr().cast_mut());
                        footprint(
                            xy(draft),
                            num(draft, c"rotation".as_ptr().cast_mut()),
                            width,
                            depth,
                            &raw mut q as *mut V,
                        );
                        path(
                            &raw mut d,
                            &raw mut q as *mut V,
                            4,
                            true,
                            palette.line,
                            4294967295u32,
                            2,
                        );
                        preview_supported_items(&raw mut d, draft);
                        if app.handle == GRIP_ROTATE {
                            dashed(&raw mut d, xy(draft), b, palette.line);
                        } else {
                            dimension(
                                &raw mut d,
                                *(&raw mut q as *mut V).offset(0isize),
                                *(&raw mut q as *mut V).offset(1isize),
                                (-14i32 as f64) / tool_zoom(),
                            );
                            dimension(
                                &raw mut d,
                                *(&raw mut q as *mut V).offset(1isize),
                                *(&raw mut q as *mut V).offset(2isize),
                                (-14i32 as f64) / tool_zoom(),
                            );
                        }
                    }
                }
                drop(draft);
            } else if !app.drag_copy
                && !get(app.sel, c"from".as_ptr().cast_mut()).is_null()
                && !get(app.sel, c"to".as_ptr().cast_mut()).is_null()
                && strcmp(entity_group(plan(), app.sel), c"wires".as_ptr().cast_mut()) == 0
            {
                let draft: *mut Json = copy(app.sel);
                if wire_bend(plan(), draft, b) {
                    d.selected = true;
                    connection_plan(&raw mut d, draft);
                    d.selected = false;
                }
                drop(draft);
            } else if !app.drag_copy
                && !app.drag_ctrl
                && (is(
                    device_meta(app.sel),
                    c"mount".as_ptr().cast_mut(),
                    c"wall".as_ptr().cast_mut(),
                ) as i32)
                    != 0
            {
                let draft: *mut Json = copy(app.sel);
                if drag_device(draft, b) {
                    d.selected = true;
                    symbol(&raw mut d, null_mut::<Json>(), draft);
                    d.selected = false;
                }
                drop(draft);
            } else if !get(app.sel, c"wallId".as_ptr().cast_mut()).is_null()
                && !get(app.sel, c"s0".as_ptr().cast_mut()).is_null()
            {
                let draft: *mut Json = copy(app.sel);
                let w: *mut Json = host(plan(), draft);
                if !w.is_null() && (translate(draft, sub(b, a), 0, b) as i32) != 0 {
                    region_linework(&raw mut d, w, draft, palette.line);
                }
                drop(draft);
            } else if !get(app.sel, c"wallId".as_ptr().cast_mut()).is_null()
                && find_id(get(plan(), c"openings".as_ptr().cast_mut()), id(app.sel)) == app.sel
            {
                let draft: *mut Json = copy(app.sel);
                let w: *mut Json = host(plan(), draft);
                let target: V = if (app.drag_copy as i32) != 0 {
                    add(
                        along(w, num(draft, c"offset".as_ptr().cast_mut())),
                        sub(b, a),
                    )
                } else {
                    b
                };
                if app.drag_copy {
                    unset(draft, c"id".as_ptr().cast_mut());
                }
                if move_opening(draft, target, app.drag_copy) {
                    d.selected = true;
                    symbol(&raw mut d, host(plan(), draft), draft);
                    d.selected = false;
                }
                drop(draft);
            } else if !get(app.sel, c"at".as_ptr().cast_mut()).is_null()
                && room_index(app.sel) >= 0
                && !automatic_room(app.sel)
            {
                let mut draft: Room = *app.faces.room.offset(room_index(app.sel) as isize);
                draft.tag = copy(app.sel);
                move_room_label(app.sel, draft.tag, sub(b, a));
                room_caption(&raw mut d, &raw mut draft);
                drop(draft.tag);
            } else if selected_dim {
                let draft: *mut Json = copy(app.sel);
                if dim_drag(draft, app.handle, sub(b, a), b, true) {
                    dim_plan(&raw mut d, draft, true);
                }
                drop(draft);
            } else if run {
                let draft: *mut Json = copy(app.sel);
                if app.handle < 100 {
                    translate_body(draft, sub(b, a));
                }
                if (app.handle < 100
                    || (edit_run_handle(draft, app.handle, a, b, app.drag_ctrl) as i32) != 0)
                {
                    run_plan(&raw mut d, draft, 0, true);
                }
                drop(draft);
            } else if !ring.is_null()
                && !get(app.sel, c"speed".as_ptr().cast_mut()).is_null()
                && !get(app.sel, c"points".as_ptr().cast_mut()).is_null()
            {
                let draft: *mut Json = copy(app.sel);
                if app.handle < 100 {
                    translate_body(draft, sub(b, a));
                }
                if (app.handle < 100 || (edit_ring_vertex(draft, app.handle, b) as i32) != 0) {
                    draw_walk(&raw mut d, draft, true);
                }
                drop(draft);
            } else if !ring.is_null() {
                let mut q: *mut V = points(ring);
                let mut n: i32 = count(ring);
                if app.handle >= 100 {
                    let mut index: i32 = (app.handle - 100) / 2;
                    if index < n {
                        if (app.handle % 2) != 0 {
                            q = (resize(
                                q as *mut c_void,
                                (((n as usize) + 1usize) * size_of::<V>()),
                            ) as *mut V);
                            memmove(
                                q.offset(index as isize).offset(2isize) as *mut c_void,
                                q.offset(index as isize).offset(1isize) as *mut c_void,
                                (((n as usize) - (index as usize) - 1usize) * size_of::<V>()),
                            );
                            index += 1;
                            n += 1;
                        }
                        (*q.offset(index as isize)) = b;
                    }
                } else {
                    {
                        let mut j: i32 = 0;
                        while j < n {
                            (*q.offset(j as isize)) = add(*q.offset(j as isize), sub(b, a));
                            j += 1;
                        }
                    }
                }
                path(
                    &raw mut d,
                    q,
                    n,
                    !open_edit_path(app.sel),
                    palette.line,
                    4294967295u32,
                    2,
                );
                free(q as *mut c_void);
            } else if !app.drag_copy && (kitchen_item(app.sel) as i32) != 0 {
                let draft: *mut Json = copy(app.sel);
                let fits: bool = drag_kitchen_item(draft, sub(b, a), app.drag_ctrl, app.drag_shift);
                let mut fp: Footprint = cabinet_outline(cabinet(plan(), draft), false);
                path(
                    &raw mut d,
                    &raw mut fp.pt as *mut V,
                    fp.n,
                    true,
                    (if (fits as i32) != 0 {
                        palette.line
                    } else {
                        ((((188u8 as i32) | (((45u8 as u16) as i32) << 8)) as u32)
                            | ((31u8 as u32) << 16))
                    }),
                    4294967295u32,
                    2,
                );
                if fits {
                    preview_supported_items(&raw mut d, draft);
                }
                drop(draft);
            } else if !get(app.sel, c"width".as_ptr().cast_mut()).is_null()
                && !get(app.sel, c"x".as_ptr().cast_mut()).is_null()
            {
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                footprint(
                    add(xy(app.sel), sub(b, a)),
                    num(app.sel, c"rotation".as_ptr().cast_mut()),
                    num(app.sel, c"width".as_ptr().cast_mut()),
                    num(app.sel, c"depth".as_ptr().cast_mut()),
                    &raw mut q as *mut V,
                );
                path(
                    &raw mut d,
                    &raw mut q as *mut V,
                    4,
                    true,
                    palette.line,
                    4294967295u32,
                    2,
                );
                if !app.drag_copy && !get(app.sel, c"catalogId".as_ptr().cast_mut()).is_null() {
                    let draft: *mut Json = copy(app.sel);
                    setxy(draft, add(xy(draft), sub(b, a)));
                    preview_supported_items(&raw mut d, draft);
                    drop(draft);
                }
            } else if !get(app.sel, c"a".as_ptr().cast_mut()).is_null()
                || !get(app.sel, c"g".as_ptr().cast_mut()).is_null()
            {
                let mut x: V = grip_a;
                let mut y: V = grip_b;
                if app.handle == 1 {
                    x = b;
                } else if app.handle == 2 {
                    y = b;
                } else {
                    x = add(x, sub(b, a));
                    y = add(y, sub(b, a));
                }
                segment(&raw mut d, x, y, palette.line, 2);
            } else {
                segment(&raw mut d, a, b, palette.line, 2);
            }
        } else if app.variant >= CAM_PLACE && app.variant <= CAM_WALL {
        } else if note_body(app.variant) {
            if app.variant == NOTE_RICH {
                let mut outline0: [V; 4] = [a, v(b.x, a.y), b, v(a.x, b.y)];
                path(
                    &raw mut d,
                    &raw mut outline0 as *mut V,
                    4,
                    true,
                    palette.line,
                    4294967295u32,
                    1,
                );
            }
        } else if dim_tool(app.variant) {
            if dist(a, b) * tool_zoom() < 4.0f64 {
                segment(&raw mut d, a, b, palette.line, 1);
            }
        } else if frame_tool() {
            let kind: *mut i8 = frame_line_kind(app.variant);
            if !kind.is_null() {
                let line: *mut Json = node(OBJECT);
                setstr(line, c"kind".as_ptr().cast_mut(), kind);
                setpt(line, c"a".as_ptr().cast_mut(), a);
                setpt(line, c"b".as_ptr().cast_mut(), b);
                d.selected = true;
                frame_line_plan(&raw mut d, line, true);
                d.selected = false;
                drop(line);
            } else if dist(a, b) > 0.01f64 {
                let width: f64 = if app.variant == FRAME_BEAM {
                    (1.5f64
                        * number(
                            settings(plan()),
                            c"roofBeamPlies".as_ptr().cast_mut(),
                            2.0f64,
                        ))
                } else {
                    1.5f64
                };
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                footprint(
                    mul(add(a, b), 0.5f64),
                    atan2(b.y - a.y, b.x - a.x),
                    dist(a, b),
                    width,
                    &raw mut q as *mut V,
                );
                path(
                    &raw mut d,
                    &raw mut q as *mut V,
                    4,
                    true,
                    palette.line,
                    palette.fill,
                    1,
                );
            }
        } else if app.variant == DRAW_RAILING {
            let rail: *mut Json = railing_options();
            let mut list: RailList = zeroed::<RailList>();
            setstr(
                rail,
                c"kind".as_ptr().cast_mut(),
                c"railing".as_ptr().cast_mut(),
            );
            setstr(rail, c"levelId".as_ptr().cast_mut(), level_id());
            setpt(rail, c"a".as_ptr().cast_mut(), a);
            setpt(rail, c"b".as_ptr().cast_mut(), b);
            railing_runs(plan(), rail, &raw mut list);
            d.selected = true;
            plan_rails(&raw mut d, &raw mut list, false);
            d.selected = false;
            drop(rail);
        } else if app.tool >= EXTERIOR && app.tool <= FOUNDATION {
            pending_wall(
                &raw mut d,
                a,
                b,
                app.variant >= CURVE_EXT && app.variant <= CURVE_PONY,
            );
        } else if app.tool == BEAM {
            let draft: *mut Json = node(OBJECT);
            beam_settings(draft, a, b);
            beam_plan(&raw mut d, draft, true);
            drop(draft);
        } else if site_shape_tool(app.variant) {
            let pts: *mut Json = site_shape(app.variant, a, b);
            site_preview_plan(&raw mut d, pts);
            if !site_spline(app.variant)
                && (option(app.prefs, c"temporaryDimensions".as_ptr().cast_mut(), true) as i32) != 0
            {
                dimension(
                    &raw mut d,
                    xy(at(pts, 0)),
                    xy(at(pts, 1)),
                    (-18i32 as f64) / tool_zoom(),
                );
                dimension(
                    &raw mut d,
                    xy(at(pts, 1)),
                    xy(at(pts, 2)),
                    (-18i32 as f64) / tool_zoom(),
                );
            }
            drop(pts);
        } else if app.tool == ROOM
            || app.tool == RECT_TOOL
            || app.tool == PATIO
            || app.tool == DECK
            || app.tool == SITE_BOUNDARY
        {
            let mut box_: [V; 4] = [a, v(b.x, a.y), b, v(a.x, b.y)];
            path(
                &raw mut d,
                &raw mut box_ as *mut V,
                4,
                true,
                palette.line,
                4294967295u32,
                2,
            );
            if app.tool == ROOM && app.variant == 0 {
                if fabs(a.x - b.x) >= 1.0f64 {
                    dimension(
                        &raw mut d,
                        *(&raw mut box_ as *mut V).offset(0isize),
                        *(&raw mut box_ as *mut V).offset(1isize),
                        ((if b.y > a.y { (-1i32) } else { 1 }) as f64)
                            * copysign(18.0f64 / tool_zoom(), b.x - a.x),
                    );
                }
                if fabs(a.y - b.y) >= 1.0f64 {
                    dimension(
                        &raw mut d,
                        *(&raw mut box_ as *mut V).offset(1isize),
                        *(&raw mut box_ as *mut V).offset(2isize),
                        ((if b.x > a.x { (-1i32) } else { 1 }) as f64)
                            * copysign(18.0f64 / tool_zoom(), b.y - a.y),
                    );
                }
            }
        } else if app.tool == CIRCLE_TOOL {
            let ellipse: bool = app.variant == CAD_OVAL || app.variant == CAD_ELLIPSE;
            let center: V = if app.variant == CAD_CIRCLE_RAD {
                a
            } else {
                mul(add(a, b), 0.5f64)
            };
            let r: f64 = dist(center, b);
            let draft: *mut Json = node(OBJECT);
            let pts: *mut Json = put(draft, c"pts".as_ptr().cast_mut(), node(ARRAY));
            push(pts, point(center));
            setstr(
                draft,
                c"kind".as_ptr().cast_mut(),
                if (ellipse as i32) != 0 {
                    c"ellipse".as_ptr().cast_mut()
                } else {
                    c"circle".as_ptr().cast_mut()
                },
            );
            setnum(draft, c"r".as_ptr().cast_mut(), r);
            if ellipse {
                setnum(draft, c"rx".as_ptr().cast_mut(), fabs(a.x - b.x) / 2.0f64);
                setnum(draft, c"ry".as_ptr().cast_mut(), fabs(a.y - b.y) / 2.0f64);
                setbool(draft, c"oval".as_ptr().cast_mut(), app.variant == CAD_OVAL);
            }
            d.selected = true;
            shape(&raw mut d, draft);
            d.selected = false;
            drop(draft);
        } else if app.tool == SITE_HILL || app.tool == SITE_VALLEY {
            let mut q: [V; 64] = [zeroed::<V>(); 64];
            {
                let mut i: i32 = 0;
                while i < 64 {
                    (*(&raw mut q as *mut V).offset(i as isize)) = add(
                        a,
                        rotate(
                            sub(b, a),
                            (2.0f64 * 3.141592653589793f64 * (i as f64)) / 64.0f64,
                        ),
                    );
                    i += 1;
                }
            }
            path(
                &raw mut d,
                &raw mut q as *mut V,
                64,
                true,
                palette.line,
                4294967295u32,
                2,
            );
        } else {
            segment(&raw mut d, a, b, palette.line, 2);
        }
        if (app.tool != SELECT_TOOL
            && !dim_tool(app.variant)
            && !note_body(app.variant)
            && !site_shape_tool(app.variant)
            && (!(app.tool >= EXTERIOR && app.tool <= FOUNDATION)
                || app.variant == DRAW_RAILING
                || (frame_tool() as i32) != 0))
        {
            dimension(&raw mut d, a, b, (-18i32 as f64) / tool_zoom());
        }
        let mut q: [V; 4] = [zeroed::<V>(); 4];
        footprint(
            b,
            0.0f64,
            7.0f64 / tool_zoom(),
            7.0f64 / tool_zoom(),
            &raw mut q as *mut V,
        );
        path(
            &raw mut d,
            &raw mut q as *mut V,
            4,
            true,
            ((((255u8 as i32) | (((0u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16)),
            4294967295u32,
            2,
        );
    }
    if (app.tool == WIRE || app.drag == DRAG_CONNECTION) && !app.printing {
        let to: *mut Json = wire_target(app.mouse);
        let source: *mut Json = if ((app.wire_star as i32) != 0 || (keydown(16) as i32) != 0)
            && !app.wire_first.is_null()
        {
            app.wire_first
        } else {
            app.wire
        };
        let mut overlay: Draw = d;
        overlay.selected = false;
        overlay.dash = 0;
        if !to.is_null() && to != source {
            disk_plan(
                &raw mut overlay,
                device_anchor(to),
                wire_radius(to) + 2.0f64 / tool_zoom(),
                palette.secondary,
                4294967295u32,
                2,
            );
        }
        if !source.is_null() {
            let a: V = device_anchor(source);
            let b: V = if !to.is_null() {
                device_anchor(to)
            } else {
                app.mouse
            };
            let mut q: [V; 25] = [zeroed::<V>(); 25];
            disk_plan(
                &raw mut overlay,
                a,
                wire_radius(source) + 2.0f64 / tool_zoom(),
                palette.line,
                4294967295u32,
                2,
            );
            wire_points(
                a,
                b,
                number(
                    get(settings(plan()), c"electrical".as_ptr().cast_mut()),
                    c"curvature".as_ptr().cast_mut(),
                    0.2f64,
                ),
                &raw mut q as *mut V,
            );
            overlay.dash = 4;
            path(
                &raw mut overlay,
                &raw mut q as *mut V,
                ((size_of::<[V; 25]>() / size_of::<V>()) as i32),
                false,
                palette.line,
                4294967295u32,
                1,
            );
        }
    }
    if app.variant == EL_AUTO_OUTLET
        && !app.printing
        && !layer_locked(c"electrical".as_ptr().cast_mut())
    {
        let i: i32 = room_at(&raw mut app.faces, app.mouse);
        if i >= 0 {
            let mut overlay: Draw = d;
            overlay.selected = false;
            overlay.dash = 4;
            let r: Room = *app.faces.room.offset(i as isize);
            path(
                &raw mut overlay,
                r.p,
                r.n,
                true,
                palette.line,
                4294967295u32,
                2,
            );
        }
    }
    if app.tool == PLACE && !app.item.is_null() {
        if (app.variant >= EL_OUTLET && app.variant <= EL_ADD_LIGHT)
            || !get(app.item, c"electrical".as_ptr().cast_mut()).is_null()
        {
            let preview: *mut Json = device_at(
                plan(),
                floor_data(),
                &raw mut app.faces,
                app.mouse,
                app.variant,
                app.item,
                true,
            );
            if !preview.is_null() {
                d.selected = true;
                symbol(&raw mut d, null_mut::<Json>(), preview);
                drop(preview);
            }
            return;
        }
        let mut ok: bool = false;
        let preview: *mut Json = placement_preview(app.mouse, &raw mut ok);
        if !preview.is_null() {
            let color: u32 = (if (ok as i32) != 0 {
                palette.line
            } else {
                ((((188u8 as i32) | (((45u8 as u16) as i32) << 8)) as u32) | ((31u8 as u32) << 16))
            });
            if !cabinet_type(preview).is_null() {
                let mut fp: Footprint = cabinet_outline(cabinet(plan(), preview), false);
                path(
                    &raw mut d,
                    &raw mut fp.pt as *mut V,
                    fp.n,
                    true,
                    color,
                    4294967295u32,
                    2,
                );
            } else {
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                footprint(
                    xy(preview),
                    num(preview, c"rotation".as_ptr().cast_mut()),
                    num(preview, c"width".as_ptr().cast_mut()),
                    num(preview, c"depth".as_ptr().cast_mut()),
                    &raw mut q as *mut V,
                );
                path(
                    &raw mut d,
                    &raw mut q as *mut V,
                    4,
                    true,
                    color,
                    4294967295u32,
                    1,
                );
            }
            drop(preview);
        }
    }
}

unsafe fn fit_region(b: Bounds, padding: f64, minimum: f64) {
    app.center = mul(add(b.lo, b.hi), 0.5f64);
    let extent: V = sub(b.hi, b.lo);
    let pad: f64 = fmin(
        padding
            * (if (app.printing as i32) != 0 {
                1.0f64
            } else {
                ((ui_dpi() as f64) / 96.0f64)
            }),
        0.12f64 * fmin(app.width as f64, app.height as f64),
    );
    app.zoom = clamp(
        fmin(
            ((app.width as f64) - 2.0f64 * pad) / fmax(extent.x, minimum),
            ((app.height as f64) - 2.0f64 * pad) / fmax(extent.y, minimum),
        ),
        0.002f64,
        10.0f64,
    );
}

unsafe fn fit_geometry(selection_only: bool, capture: *mut PasteOutline) -> Bounds {
    let zoom: f64 = app.zoom;
    let center: V = app.center;
    app.zoom = if (app.printing as i32) != 0 {
        1.0f64
    } else {
        ((ui_dpi() as f64) / 96.0f64)
    };
    app.center = v(0.0f64, 0.0f64);
    let dc: *mut c_void = CreateCompatibleDC(null_mut::<c_void>());
    let mut d: Draw = Draw {
        dc: dc,
        capture: capture,
        selecting: true,
        measuring: true,
        fitting: true,
        selection_only: selection_only,
        skip_owner: selection_only,
        ..zeroed()
    };
    draw_all(&raw mut d);
    if !dc.is_null() {
        DeleteDC(dc);
    }
    app.zoom = zoom;
    app.center = center;
    return d.extent;
}

#[no_mangle]
pub unsafe extern "C" fn trace_clipboard(outline: *mut PasteOutline) {
    (*outline).box_ = fit_geometry(true, outline);
    if !(*outline).box_.valid {
        (*outline).box_ = selection_bounds();
    }
}

unsafe fn wall_limits(local: bool) -> Bounds {
    let mut b: Bounds = zeroed::<Bounds>();
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if (local as i32) != 0 && !here(w) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                include(&raw mut b, pt(w, c"a".as_ptr().cast_mut()));
                include(&raw mut b, pt(w, c"b".as_ptr().cast_mut()));
            }
            i += 1;
        }
    }
    return b;
}

#[no_mangle]
pub unsafe extern "C" fn fit_plan() {
    if app.width <= 0 || app.height <= 0 {
        return;
    }
    let mut b: Bounds = fit_geometry(false, null_mut::<PasteOutline>());
    if !b.valid {
        b = wall_limits(false);
    }
    if b.valid {
        fit_region(b, 48.0f64, 60.0f64);
    } else {
        app.center = v(0.0f64, 0.0f64);
        app.zoom = clamp(
            0.86f64
                * fmin(
                    (app.width as f64) / 600.0f64,
                    (app.height as f64) / 420.0f64,
                ),
            0.002f64,
            30.0f64,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn fit_building() {
    let b: Bounds = wall_limits(true);
    if (b.valid as i32) != 0 && app.width > 0 && app.height > 0 {
        fit_region(b, 40.0f64, 60.0f64);
    } else {
        fit_plan();
    }
}

#[no_mangle]
pub unsafe extern "C" fn remember_zoom() {
    app.wheel_tick = 0u64;
    if !(app.zoom > 0.0f64) {
        return;
    }
    if app.zoom_count != 0 {
        let i: i32 = app.zoom_count - 1;
        if (*(&raw mut app.zoom_history as *mut AppPart2).offset(i as isize)).scale == app.zoom
            && dist(
                (*(&raw mut app.zoom_history as *mut AppPart2).offset(i as isize)).center,
                app.center,
            ) == 0.0
        {
            return;
        }
    }
    if (app.zoom_count == ((size_of::<[AppPart2; 50]>() / size_of::<AppPart2>()) as i32)) {
        app.zoom_count -= 1;
        memmove(
            (&raw mut app.zoom_history as *mut AppPart2) as *mut c_void,
            (&raw mut app.zoom_history as *mut AppPart2).offset(1isize) as *mut c_void,
            ((app.zoom_count as usize) * size_of::<AppPart2>()),
        );
    }
    (*(&raw mut app.zoom_history as *mut AppPart2).offset(app.zoom_count as isize)).center =
        app.center;
    (*(&raw mut app.zoom_history as *mut AppPart2).offset({
        let place = &raw mut app.zoom_count;
        let old = *place;
        *place += 1;
        old
    } as isize))
    .scale = app.zoom;
    if app.zoom_count == 1 && !app.main.is_null() {
        EnableMenuItem(GetMenu(app.main), ZOOM_BACK as u32, (0 | 0) as u32);
    }
}

#[no_mangle]
pub unsafe extern "C" fn previous_zoom() -> bool {
    app.wheel_tick = 0u64;
    while app.zoom_count != 0 {
        let i: i32 = {
            let place = &raw mut app.zoom_count;
            *place -= 1;
            *place
        };
        if i == 0 && !app.main.is_null() {
            EnableMenuItem(GetMenu(app.main), ZOOM_BACK as u32, (0 | 1) as u32);
        }
        if (*(&raw mut app.zoom_history as *mut AppPart2).offset(i as isize)).scale != app.zoom
            || dist(
                (*(&raw mut app.zoom_history as *mut AppPart2).offset(i as isize)).center,
                app.center,
            ) != 0.0
        {
            app.zoom = (*(&raw mut app.zoom_history as *mut AppPart2).offset(i as isize)).scale;
            app.center = (*(&raw mut app.zoom_history as *mut AppPart2).offset(i as isize)).center;
            return true;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn zoom_to_selection() {
    if app.sel.is_null() || app.width <= 0 || app.height <= 0 {
        return;
    }
    let mut b: Bounds = fit_geometry(true, null_mut::<PasteOutline>());
    if !b.valid {
        b = selection_bounds();
    }
    if !b.valid {
        return;
    }
    remember_zoom();
    fit_region(b, 48.0f64, 24.0f64);
}
