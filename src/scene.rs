use crate::*;
unsafe fn parse_color(hex: *mut i8, fallback: u32, allow_short: bool) -> u32 {
    if hex.is_null() || (*hex as i32) != 35 {
        return fallback;
    }
    let mut value: u32 = 0u32;
    {
        let mut i: i32 = 1;
        while i <= 6 {
            {
                let mut c: u32 = (*hex.offset(i as isize) as u8) as u32;
                if c >= 48u32 && c <= 57u32 {
                    c -= 48u32;
                } else if c >= 97u32 && c <= 102u32 {
                    c -= (97 - 10) as u32;
                } else if c >= 65u32 && c <= 70u32 {
                    c -= (65 - 10) as u32;
                } else if c == 0 && i == 4 && (allow_short as i32) != 0 {
                    return ((((value & 3840u32) << 8) | ((value & 240u32) << 4))
                        | (value & 15u32))
                        * 17u32;
                } else {
                    return fallback;
                }
                value = value * 16u32 + c;
            }
            i += 1;
        }
    }
    return if (*hex.offset(7isize) as i32) != 0 {
        fallback
    } else {
        value
    };
}

#[no_mangle]
pub unsafe extern "C" fn color(hex: *mut i8, fallback: u32) -> u32 {
    return parse_color(hex, fallback, true);
}

#[no_mangle]
pub unsafe extern "C" fn valid_color(hex: *mut i8) -> bool {
    return parse_color(hex, 4294967295u32, false) != 4294967295u32;
}

#[no_mangle]
pub unsafe extern "C" fn material(lib: Library, name: *mut i8, fallback: u32) -> u32 {
    return color(
        text(
            get(get(lib.data, c"materials".as_ptr().cast_mut()), name),
            c"color".as_ptr().cast_mut(),
        ),
        fallback,
    );
}

#[no_mangle]
pub unsafe extern "C" fn definition(lib: Library, o: *mut Json) -> *mut Json {
    if !get(o, c"catalogId".as_ptr().cast_mut()).is_null() {
        return get(
            get(lib.data, c"items".as_ptr().cast_mut()),
            text(o, c"catalogId".as_ptr().cast_mut()),
        );
    }
    let styles: *mut Json = get(lib.data, c"styles".as_ptr().cast_mut());
    let style: *mut Json = find_id(styles, text(o, c"style".as_ptr().cast_mut()));
    return if !style.is_null()
        && ((*text(o, c"kind".as_ptr().cast_mut())) == 0
            || (is(
                style,
                c"kind".as_ptr().cast_mut(),
                text(o, c"kind".as_ptr().cast_mut()),
            ) as i32)
                != 0)
    {
        style
    } else {
        at(
            styles,
            if (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"window".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                1
            } else {
                (if (is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"opening".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    2
                } else {
                    0
                })
            },
        )
    };
}

#[no_mangle]
pub unsafe extern "C" fn footprint(p: V, angle: f64, w: f64, d: f64, corners: *mut V) {
    let a: V = rotate(v(w / 2.0f64, 0.0f64), angle);
    let b: V = rotate(v(0.0f64, d / 2.0f64), angle);
    (*corners.offset(0isize)) = sub(sub(p, a), b);
    (*corners.offset(1isize)) = sub(add(p, a), b);
    (*corners.offset(2isize)) = add(add(p, a), b);
    (*corners.offset(3isize)) = add(sub(p, a), b);
}

#[no_mangle]
pub unsafe extern "C" fn item_variant(def: *mut Json, o: *mut Json) -> *mut Json {
    let variants: *mut Json = get(def, c"variants".as_ptr().cast_mut());
    let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
    if props.is_null() {
        return def;
    }
    {
        let mut i: i32 = 0;
        while i < count(variants) {
            {
                let variant: *mut Json = at(variants, i);
                let when: *mut Json = get(variant, c"when".as_ptr().cast_mut());
                let mut match_: bool = true;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(when) {
                        {
                            let want: *mut Json = at(when, j);
                            let mut actual: *mut Json = get(props, (*want).key);
                            if actual.is_null() {
                                actual =
                                    get(get(def, c"defaultProps".as_ptr().cast_mut()), (*want).key);
                            }
                            if actual.is_null()
                                || (*want).kind != (*actual).kind
                                || !(strcmp(str(want), str(actual)) == 0)
                                || (*want).number != (*actual).number
                            {
                                match_ = false;
                                break 'cycle2;
                            }
                        }
                        j += 1;
                    }
                }
                if match_ {
                    return variant;
                }
            }
            i += 1;
        }
    }
    return def;
}

#[no_mangle]
pub unsafe extern "C" fn model_symbol(
    w: *mut Json,
    o: *mut Json,
    def: *mut Json,
    center: *mut V,
    rot: *mut f64,
    sx: *mut f64,
    sy: *mut f64,
) {
    if !w.is_null() {
        (*center) = along(w, num(o, c"offset".as_ptr().cast_mut()));
        (*rot) = atan2(vec(w).y, vec(w).x);
        (*sx) = (num(o, c"width".as_ptr().cast_mut())
            / fmax(
                1.0f64,
                num(
                    get(def, c"defaults".as_ptr().cast_mut()),
                    c"width".as_ptr().cast_mut(),
                ),
            ))
            * ((if (flag(o, c"hingeAtB".as_ptr().cast_mut()) as i32) != 0 {
                (-1i32)
            } else {
                1
            }) as f64);
        (*sy) = ((if (flag(o, c"swingRight".as_ptr().cast_mut()) as i32) != 0 {
            (-1i32)
        } else {
            1
        }) as f64)
            * (if (is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) as i32) != 0 {
                fabs(*sx)
            } else {
                (num(w, c"thickness".as_ptr().cast_mut()) / 6.0f64)
            });
    } else {
        (*center) = xy(o);
        (*rot) = num(o, c"rotation".as_ptr().cast_mut());
        (*sx) = (num(o, c"width".as_ptr().cast_mut())
            / fmax(0.01f64, num(def, c"width".as_ptr().cast_mut())))
            * ((if (flag(o, c"mirrored".as_ptr().cast_mut()) as i32) != 0 {
                (-1i32)
            } else {
                1
            }) as f64);
        (*sy) = num(o, c"depth".as_ptr().cast_mut())
            / fmax(0.01f64, num(def, c"depth".as_ptr().cast_mut()));
    }
}

unsafe fn finish(s: *mut Scene, o: *mut Json, slot: *mut i8, fallback: u32) -> u32 {
    return surface_finish(s, o, slot, null_mut::<i8>(), fallback);
}

unsafe fn xyz(p: V, h: f64) -> V3 {
    return V3 {
        x: p.x,
        y: h,
        z: p.y,
    };
}

unsafe fn tri(s: *mut Scene, a: V3, b: V3, c: V3, rgb: u32) {
    transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>((*s).triangle)(
        (*s).user,
        a,
        b,
        c,
        rgb,
    );
}

unsafe fn quad(s: *mut Scene, a: V3, b: V3, c: V3, d: V3, rgb: u32) {
    tri(s, a, b, c, rgb);
    tri(s, c, d, a, rgb);
}

unsafe fn block(s: *mut Scene, p: *mut V, low: f64, high: f64, rgb: u32, side: u32) {
    if high <= low {
        return;
    }
    if (*s).section_solid {
        (*s).cut_index += 1;
    }
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let j: i32 = (i + 1) % 4;
                quad(
                    s,
                    xyz(*p.offset(i as isize), low),
                    xyz(*p.offset(j as isize), low),
                    xyz(*p.offset(j as isize), high),
                    xyz(*p.offset(i as isize), high),
                    if i == 2 { side } else { rgb },
                );
            }
            i += 1;
        }
    }
    quad(
        s,
        xyz(*p.offset(0isize), high),
        xyz(*p.offset(1isize), high),
        xyz(*p.offset(2isize), high),
        xyz(*p.offset(3isize), high),
        rgb,
    );
    quad(
        s,
        xyz(*p.offset(3isize), low),
        xyz(*p.offset(2isize), low),
        xyz(*p.offset(1isize), low),
        xyz(*p.offset(0isize), low),
        rgb,
    );
}

unsafe fn beam(s: *mut Scene, a: V, b: V, w: f64, lo: f64, hi: f64, rgb: u32) {
    let mut q: [V; 4] = [zeroed::<V>(); 4];
    footprint(
        mul(add(a, b), 0.5f64),
        atan2(b.y - a.y, b.x - a.x),
        dist(a, b),
        w,
        &raw mut q as *mut V,
    );
    block(s, &raw mut q as *mut V, lo, hi, rgb, rgb);
}

#[no_mangle]
pub unsafe extern "C" fn roof_z(r: *mut Json, p: V) -> f64 {
    return num(r, c"baseHeight".as_ptr().cast_mut())
        + (num(r, c"pitch".as_ptr().cast_mut()) / 12.0f64)
            * dot(
                sub(p, pt(r, c"baseA".as_ptr().cast_mut())),
                pt(r, c"up".as_ptr().cast_mut()),
            );
}

unsafe fn under_material(s: *mut Scene, roof: *mut Json, fallback: u32) -> u32 {
    if s.is_null() || roof.is_null() {
        return fallback;
    }
    let owner: *mut Json = if !get(roof, c"dormerId".as_ptr().cast_mut()).is_null() {
        find_id(
            get((*s).plan, c"dormers".as_ptr().cast_mut()),
            text(roof, c"dormerId".as_ptr().cast_mut()),
        )
    } else {
        roof
    };
    return finish(
        s,
        owner,
        c"soffit".as_ptr().cast_mut(),
        plan_color(
            (*s).lib,
            (*s).plan,
            text(
                settings((*s).plan),
                c"roofSoffitMaterial".as_ptr().cast_mut(),
            ),
            15856105u32,
        ),
    );
}

/* Ear clipping also handles L-shaped room floors and manual roof outlines. */

unsafe fn slab(s: *mut Scene, q: *mut V, n: i32, top: f64, depth: f64, roof: *mut Json, rgb: u32) {
    if n < 3 || n > 8192 {
        return;
    }
    if (*s).section_solid {
        (*s).cut_index += 1;
    }
    let under: u32 = under_material(s, roof, rgb);
    let a: *mut V3 = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V3>())) as *mut V3);
    let idx: *mut i32 =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<i32>())) as *mut i32);
    let mut area: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*a.offset(i as isize)) = xyz(
                    *q.offset(i as isize),
                    if !roof.is_null() {
                        roof_z(roof, *q.offset(i as isize))
                    } else {
                        top
                    },
                );
                area += cross(*q.offset(i as isize), *q.offset(((i + 1) % n) as isize));
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*idx.offset(i as isize)) = if area >= 0.0f64 { i } else { (n - 1 - i) };
                let j: i32 = (i + 1) % n;
                let mut b: V3 = *a.offset(i as isize);
                let mut c: V3 = *a.offset(j as isize);
                b.y -= depth;
                c.y -= depth;
                quad(s, *a.offset(i as isize), b, c, *a.offset(j as isize), rgb);
            }
            i += 1;
        }
    }
    let mut m: i32 = n;
    'cycle3: while m >= 3 {
        let mut i: i32 = 0;
        let old_count: i32 = m;
        {
            i = 0;
            'cycle4: while i < m {
                {
                    let x: i32 = *idx.offset((((i + m) - 1) % m) as isize);
                    let y: i32 = *idx.offset(i as isize);
                    let z: i32 = *idx.offset(((i + 1) % m) as isize);
                    let u: V = *q.offset(x as isize);
                    let v0: V = *q.offset(y as isize);
                    let w: V = *q.offset(z as isize);
                    let turn: f64 = cross(sub(v0, u), sub(w, u));
                    if turn < (-1e-07f64) {
                        {
                            i += 1;
                            continue 'cycle4;
                        }
                    }
                    let mut blocked: bool = false;
                    if turn > 1e-07f64 {
                        {
                            let mut j: i32 = 0;
                            'cycle5: while j < m {
                                {
                                    let t: i32 = *idx.offset(j as isize);
                                    if t == x || t == y || t == z {
                                        {
                                            j += 1;
                                            continue 'cycle5;
                                        }
                                    }
                                    let p: V = *q.offset(t as isize);
                                    if cross(sub(v0, u), sub(p, u)) > 0.0f64
                                        && cross(sub(w, v0), sub(p, v0)) > 0.0f64
                                        && cross(sub(u, w), sub(p, w)) > 0.0f64
                                    {
                                        blocked = true;
                                        break 'cycle5;
                                    }
                                }
                                j += 1;
                            }
                        }
                        if blocked {
                            {
                                i += 1;
                                continue 'cycle4;
                            }
                        }
                        tri(
                            s,
                            *a.offset(x as isize),
                            *a.offset(y as isize),
                            *a.offset(z as isize),
                            rgb,
                        );
                        let mut b: V3 = *a.offset(x as isize);
                        let mut c: V3 = *a.offset(y as isize);
                        let mut d: V3 = *a.offset(z as isize);
                        b.y -= depth;
                        c.y -= depth;
                        d.y -= depth;
                        tri(s, d, c, b, under);
                    }
                    m -= 1;
                    memmove(
                        idx.offset(i as isize) as *mut c_void,
                        idx.offset(i as isize).offset(1isize) as *mut c_void,
                        (((m - i) as usize) * size_of::<i32>()),
                    );
                    break 'cycle4;
                }
                i += 1;
            }
        }
        if old_count == m {
            break 'cycle3;
        }
    }
    free(a as *mut c_void);
    free(idx as *mut c_void);
}

/* Each model is a local signed 16-bit XYZ vertex array, followed by
unsigned 16-bit triples of vertex indices and a material slot per face. */

unsafe fn model(s: *mut Scene, o: *mut Json, w: *mut Json, base: f64) {
    if w.is_null() && !cabinet_type(o).is_null() {
        cabinet_model(s, o, base);
        return;
    }
    if w.is_null() && (item_mesh(s, o, base) as i32) != 0 {
        return;
    }
    catalog_mesh(s, o, w, base);
}

#[no_mangle]
pub unsafe extern "C" fn object_model(s: *mut Scene, o: *mut Json, base: f64) {
    model(s, o, null_mut::<Json>(), base);
}

#[no_mangle]
pub unsafe extern "C" fn catalog_mesh(s: *mut Scene, o: *mut Json, w: *mut Json, mut base: f64) {
    let def: *mut Json = definition((*s).lib, o);
    let variant: *mut Json = item_variant(def, o);
    let m: *mut Json = get(variant, c"mesh".as_ptr().cast_mut());
    let slots: *mut Json = get(m, c"slots".as_ptr().cast_mut());
    if w.is_null()
        && (is(
            def,
            c"layer".as_ptr().cast_mut(),
            c"plants".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && (*s).level == site_floor((*s).plan)
        && (option(
            get(o, c"props".as_ptr().cast_mut()),
            c"followTerrain".as_ptr().cast_mut(),
            true,
        ) as i32)
            != 0
    {
        base = landscape_height(
            (*s).ground,
            xy(o),
            number(
                settings((*s).plan),
                c"grade".as_ptr().cast_mut(),
                grade_height((*s).plan),
            ),
        ) + num(o, c"elevation".as_ptr().cast_mut());
    }
    if w.is_null() && !get(def, c"plant".as_ptr().cast_mut()).is_null() {
        plant_model(s, o, def, base);
        return;
    }
    let n: i32 = num(m, c"count".as_ptr().cast_mut()) as i32;
    let nt: i32 = num(m, c"triangles".as_ptr().cast_mut()) as i32;
    let stock: bool =
        (get(m, c"stockOffset".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    let models: *mut u8 = if (stock as i32) != 0 {
        (*s).lib.stock
    } else {
        (*s).lib.models
    };
    let bytes: usize = if (stock as i32) != 0 {
        (*s).lib.stock_bytes
    } else {
        (*s).lib.bytes
    };
    let offset: usize = num(
        m,
        if (stock as i32) != 0 {
            c"stockOffset".as_ptr().cast_mut()
        } else {
            c"offset".as_ptr().cast_mut()
        },
    ) as usize;
    if (models.is_null()
        || n <= 0
        || nt <= 0
        || offset > bytes
        || (offset & 1usize) != 0
        || (6u32 as usize) * (n as usize) + (8u32 as usize) * (nt as usize) > bytes - offset)
    {
        if w.is_null() && def.is_null() {
            let mut q: [V; 4] = [zeroed::<V>(); 4];
            footprint(
                xy(o),
                num(o, c"rotation".as_ptr().cast_mut()),
                num(o, c"width".as_ptr().cast_mut()),
                num(o, c"depth".as_ptr().cast_mut()),
                &raw mut q as *mut V,
            );
            block(
                s,
                &raw mut q as *mut V,
                base,
                base + num(o, c"height".as_ptr().cast_mut()),
                12168337u32,
                12168337u32,
            );
        }
        return;
    }
    let mut center: V = zeroed::<V>();
    let mut r: f64 = 0.0;
    let mut sx: f64 = 0.0;
    let mut sy: f64 = 0.0;
    model_symbol(
        w,
        o,
        variant,
        &raw mut center,
        &raw mut r,
        &raw mut sx,
        &raw mut sy,
    );
    let sz: f64 = num(o, c"height".as_ptr().cast_mut())
        / fmax(
            0.01f64,
            num(
                if !w.is_null() {
                    get(def, c"defaults".as_ptr().cast_mut())
                } else {
                    variant
                },
                c"height".as_ptr().cast_mut(),
            ),
        );
    if !w.is_null() {
        sy = ((((if sy < 0.0f64 { (-1i32) } else { 1 }) as f64)
            * num(w, c"thickness".as_ptr().cast_mut()))
            / 6.0f64);
    }
    let Some(mesh) = crate::files::mesh(
        models as *const u8,
        stock,
        offset,
        6 * (n as usize) + 8 * (nt as usize),
    ) else {
        return;
    };
    let mut data = mesh.as_ptr() as *mut i16;
    let scale: f64 = num(m, c"scale".as_ptr().cast_mut());
    let verts: *mut V3 =
        (resize(null_mut::<c_void>(), (size_of::<V3>() * (n as usize))) as *mut V3);
    let u: V = rotate(v(1.0f64, 0.0f64), r);
    let d: V = perp(u);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let q: V = add(
                    center,
                    add(
                        mul(u, ((*data.offset(0isize) as i32) as f64) * scale * sx),
                        mul(d, ((*data.offset(2isize) as i32) as f64) * scale * sy),
                    ),
                );
                (*verts.offset(i as isize)) = xyz(
                    q,
                    base + ((*data.offset(1isize) as i32) as f64) * scale * sz,
                );
            }
            {
                i += 1;
                {
                    let place = &raw mut data;
                    *place = (*place).offset(3isize);
                    *place
                }
            };
        }
    }
    let dark: bool = w.is_null()
        && !get(def, c"lights".as_ptr().cast_mut()).is_null()
        && !light_state((*s).plan, o, null_mut::<f64>());
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct Finish {
        pub rgb: u32,
        pub glass: bool,
    }
    let colors: *mut Finish = (resize(
        null_mut::<c_void>(),
        ((count(slots) as usize) * size_of::<Finish>()),
    ) as *mut Finish);
    {
        let mut i: i32 = 0;
        while i < count(slots) {
            {
                let mut slot: *mut i8 = str(at(slots, i));
                if strcmp(slot, c"flame-glow".as_ptr().cast_mut()) == 0 {
                    slot = c"flame".as_ptr().cast_mut();
                }
                if strcmp(slot, c"flameCore-glow".as_ptr().cast_mut()) == 0 {
                    slot = c"flameCore".as_ptr().cast_mut();
                }
                if (dark as i32) != 0
                    && (strcmp(slot, c"bulb".as_ptr().cast_mut()) == 0
                        || strcmp(slot, c"lens".as_ptr().cast_mut()) == 0)
                {
                    slot = if strcmp(slot, c"bulb".as_ptr().cast_mut()) == 0 {
                        c"bulbOff".as_ptr().cast_mut()
                    } else {
                        c"lensOff".as_ptr().cast_mut()
                    };
                }
                let mut mat: *mut i8 = if !w.is_null() {
                    slot
                } else {
                    text(get(def, c"slots".as_ptr().cast_mut()), slot)
                };
                if (dark as i32) != 0
                    && ((*mat) == 0
                        || strcmp(mat, c"light-bulb".as_ptr().cast_mut()) == 0
                        || strcmp(mat, c"light-diffuser".as_ptr().cast_mut()) == 0)
                {
                    mat = c"glass-frosted".as_ptr().cast_mut();
                }
                (*colors.offset(i as isize)).rgb = surface_finish(s, o, slot, mat, 13153436u32);
                let replacement: *mut i8 = surface_override(
                    (*s).plan,
                    if !(*s).proxy.is_null() { (*s).proxy } else { o },
                    slot,
                );
                (*colors.offset(i as isize)).glass = strcmp(
                    if (*replacement as i32) != 0 {
                        replacement
                    } else {
                        mat
                    },
                    c"glass-clear".as_ptr().cast_mut(),
                ) == 0;
            }
            i += 1;
        }
    }
    let mut t: *mut u16 = data as *mut u16;
    {
        let mut i: i32 = 0;
        'cycle3: while i < nt {
            {
                if ((*t.offset(0isize) as i32) < n
                    && (*t.offset(1isize) as i32) < n
                    && (*t.offset(2isize) as i32) < n
                    && (*t.offset(3isize) as i32) < count(slots))
                {
                    if (*colors.offset(*t.offset(3isize) as isize)).rgb == 4294967295u32 {
                        {
                            {
                                i += 1;
                                {
                                    let place = &raw mut t;
                                    *place = (*place).offset(4isize);
                                    *place
                                }
                            };
                            continue 'cycle3;
                        }
                    }
                    if (*id(get(o, c"host".as_ptr().cast_mut())) as i32) != 0
                        && strcmp(
                            str(at(slots, *t.offset(3isize) as i32)),
                            c"fixtures-countertop-mask".as_ptr().cast_mut(),
                        ) == 0
                    {
                        {
                            {
                                i += 1;
                                {
                                    let place = &raw mut t;
                                    *place = (*place).offset(4isize);
                                    *place
                                }
                            };
                            continue 'cycle3;
                        }
                    }
                    if !get(def, c"fx".as_ptr().cast_mut()).is_null() {
                        let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
                        let slot: *mut i8 = str(at(slots, *t.offset(3isize) as i32));
                        if (!option(props, c"fire".as_ptr().cast_mut(), true)
                            && (strncmp(slot, c"flame".as_ptr().cast_mut(), 5usize) == 0
                                || strcmp(slot, c"embers".as_ptr().cast_mut()) == 0))
                            || (!option(props, c"pad".as_ptr().cast_mut(), true)
                                && strcmp(slot, c"pad".as_ptr().cast_mut()) == 0)
                            || (!option(props, c"mantel".as_ptr().cast_mut(), true)
                                && strcmp(slot, c"mantel".as_ptr().cast_mut()) == 0)
                        {
                            {
                                {
                                    i += 1;
                                    {
                                        let place = &raw mut t;
                                        *place = (*place).offset(4isize);
                                        *place
                                    }
                                };
                                continue 'cycle3;
                            }
                        }
                    }
                    let face: Finish = *colors.offset(*t.offset(3isize) as isize);
                    let emit: *mut c_void = if (face.glass as i32) != 0 && !(*s).glass.is_null() {
                        (*s).glass
                    } else {
                        (*s).triangle
                    };
                    let reverse: bool = sx * sy * sz < 0.0f64;
                    transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                        emit,
                    )(
                        (*s).user,
                        *verts.offset(*t.offset(0isize) as isize),
                        *verts.offset(
                            *t.offset((if (reverse as i32) != 0 { 2 } else { 1 }) as isize)
                                as isize,
                        ),
                        *verts.offset(
                            *t.offset((if (reverse as i32) != 0 { 1 } else { 2 }) as isize)
                                as isize,
                        ),
                        face.rgb,
                    );
                }
            }
            {
                i += 1;
                {
                    let place = &raw mut t;
                    *place = (*place).offset(4isize);
                    *place
                }
            };
        }
    }
    free(verts as *mut c_void);
    free(colors as *mut c_void);
}

unsafe extern "C" fn by_offset(a: *mut c_void, b: *mut c_void) -> i32 {
    let diff: f64 = num(*(a as *mut *mut Json), c"offset".as_ptr().cast_mut())
        - num(*(b as *mut *mut Json), c"offset".as_ptr().cast_mut());
    return (((diff > 0.0f64) as i32) - ((diff < 0.0f64) as i32));
}

unsafe fn wall_wedge(
    s: *mut Scene,
    q: *mut V,
    low: f64,
    mut high0: f64,
    mut high1: f64,
    left: u32,
    right: u32,
) {
    high0 = fmax(high0, low);
    high1 = fmax(high1, low);
    if fabs(high0 - high1) < 1e-06f64 {
        block(s, q, low, high0, left, right);
        return;
    }
    let mut high: [f64; 4] = [high0, high1, high1, high0];
    if (*s).section_solid {
        (*s).cut_index += 1;
    }
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let j: i32 = (i + 1) % 4;
                quad(
                    s,
                    xyz(*q.offset(i as isize), low),
                    xyz(*q.offset(j as isize), low),
                    xyz(
                        *q.offset(j as isize),
                        *(&raw mut high as *mut f64).offset(j as isize),
                    ),
                    xyz(
                        *q.offset(i as isize),
                        *(&raw mut high as *mut f64).offset(i as isize),
                    ),
                    if i == 2 { right } else { left },
                );
            }
            i += 1;
        }
    }
    quad(
        s,
        xyz(*q.offset(0isize), high0),
        xyz(*q.offset(1isize), high1),
        xyz(*q.offset(2isize), high1),
        xyz(*q.offset(3isize), high0),
        left,
    );
    quad(
        s,
        xyz(*q.offset(3isize), low),
        xyz(*q.offset(2isize), low),
        xyz(*q.offset(1isize), low),
        xyz(*q.offset(0isize), low),
        left,
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WallQuery {
    pub region: *mut Json,
    pub area: f64,
}
unsafe fn wall_piece(
    s: *mut Scene,
    query: *mut WallQuery,
    w: *mut Json,
    q: *mut V,
    base: f64,
    a: f64,
    b: f64,
    low: f64,
    high: f64,
    left: u32,
    right: u32,
    height0: f64,
    height1: f64,
) {
    if b <= a || high <= low {
        return;
    }
    let width: f64 = num(w, c"thickness".as_ptr().cast_mut());
    let mut nl: f64 = width * 0.5f64;
    let mut nr: f64 = (-width) * 0.5f64;
    let normal: V = perp(unit(vec(w)));
    if query.is_null() {
        let sill0: f64 = sill_depth((*s).plan, w);
        let h0: f64 = base + fmin(high, height0 - sill0);
        let h1: f64 = base + fmin(high, height1 - sill0);
        let bottom: f64 = base + low;
        let mut upper: f64 = bottom;
        let pony: *mut Json = get(w, c"pony".as_ptr().cast_mut());
        if !pony.is_null() && num(pony, c"height".as_ptr().cast_mut()) > low {
            let top: f64 = base + num(pony, c"height".as_ptr().cast_mut());
            let lower: Range1 = wall_band((*s).plan, w, WALL_LOWER);
            let reverse: bool = flag(w, c"reverseLayers".as_ptr().cast_mut());
            nl = lower.hi;
            nr = lower.lo;
            let mut p: [V; 4] = [zeroed::<V>(); 4];
            section_outline(
                (*s).plan,
                (*s).neighbor_walls,
                w,
                WALL_LOWER,
                a,
                b,
                &raw mut p as *mut V,
            );
            let lower_left: u32 = finish(
                s,
                w,
                c"lower-left".as_ptr().cast_mut(),
                (if (reverse as i32) != 0 {
                    15131095
                } else {
                    11964541
                }) as u32,
            );
            let lower_right: u32 = finish(
                s,
                w,
                c"lower-right".as_ptr().cast_mut(),
                (if (reverse as i32) != 0 {
                    11964541
                } else {
                    15131095
                }) as u32,
            );
            wall_wedge(
                s,
                &raw mut p as *mut V,
                bottom,
                fmin(h0, top),
                fmin(h1, top),
                lower_left,
                lower_right,
            );
            if (flag(pony, c"cap".as_ptr().cast_mut()) as i32) != 0 && fmin(h0, h1) > top {
                section_outline(
                    (*s).plan,
                    (*s).neighbor_walls,
                    w,
                    WALL_CAP,
                    a,
                    b,
                    &raw mut p as *mut V,
                );
                let cap0: u32 = finish(s, w, c"cap".as_ptr().cast_mut(), 13551023u32);
                block(
                    s,
                    &raw mut p as *mut V,
                    top,
                    fmin(top + 1.5f64, fmin(h0, h1)),
                    cap0,
                    cap0,
                );
            }
            upper = top;
        }
        let saved: *mut c_void = (*s).triangle;
        if (is(
            w,
            c"typeId".as_ptr().cast_mut(),
            c"glass-wall".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && !(*s).glass.is_null()
        {
            (*s).triangle = (*s).glass;
        }
        wall_wedge(s, q, upper, h0, h1, left, right);
        (*s).triangle = saved;
    }
    let regions: *mut Json = get((*s).plan, c"wallRegions".as_ptr().cast_mut());
    let region_count: i32 = if !query.is_null() { 1 } else { count(regions) };
    {
        let mut i: i32 = 0;
        'cycle1: while i < region_count {
            {
                let r: *mut Json = if !query.is_null() {
                    (*query).region
                } else {
                    at(regions, i)
                };
                if query.is_null()
                    && (!is(r, c"wallId".as_ptr().cast_mut(), id(w))
                        || !object_visible((*s).plan, r, c"wall-regions".as_ptr().cast_mut(), true))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let full: bool = flag(r, c"full".as_ptr().cast_mut());
                let right0: bool = is(r, c"side".as_ptr().cast_mut(), c"right".as_ptr().cast_mut());
                let lo: f64 = fmax(
                    low,
                    if (full as i32) != 0 {
                        0.0f64
                    } else {
                        fmin(
                            num(r, c"y0".as_ptr().cast_mut()),
                            num(r, c"y1".as_ptr().cast_mut()),
                        )
                    },
                );
                let hi: f64 = fmin(
                    high,
                    if (full as i32) != 0 {
                        high
                    } else {
                        fmax(
                            num(r, c"y0".as_ptr().cast_mut()),
                            num(r, c"y1".as_ptr().cast_mut()),
                        )
                    },
                );
                if hi <= lo {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut spans: *mut Range1 = null_mut::<Range1>();
                let n: i32 = region_spans((*s).plan, w, r, q, &raw mut spans);
                if n == 0 {
                    free(spans as *mut c_void);
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mat: u32 = if !query.is_null() {
                    0u32
                } else {
                    surface_finish(
                        s,
                        r,
                        c"face".as_ptr().cast_mut(),
                        c"stone-ledgestone".as_ptr().cast_mut(),
                        11377024u32,
                    )
                };
                let face_offset: f64 = if (right0 as i32) != 0 {
                    fmin(nr, (-width) * 0.5f64)
                } else {
                    fmax(nl, width * 0.5f64)
                };
                let back: V = mul(normal, face_offset);
                let front: V = add(
                    back,
                    mul(
                        normal,
                        if (right0 as i32) != 0 {
                            (-0.25f64)
                        } else {
                            0.25f64
                        },
                    ),
                );
                let slope: f64 = (height1 - height0) / (b - a);
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            let mut cuts: [f64; 4] = {
                                let mut values = [0.0; 4];
                                values[0] = (*spans.offset(j as isize)).lo;
                                values[1] = (*spans.offset(j as isize)).hi;
                                values
                            };
                            let mut count0: i32 = 2;
                            if fabs(slope) > 1e-09f64 {
                                let bottom_cut: f64 = a + (lo - height0) / slope;
                                let top_cut: f64 = a + (hi - height0) / slope;
                                if (bottom_cut > (*(&raw mut cuts as *mut f64).offset(0isize))
                                    && bottom_cut < (*(&raw mut cuts as *mut f64).offset(1isize)))
                                {
                                    (*(&raw mut cuts as *mut f64).offset({
                                        let place = &raw mut count0;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    }
                                        as isize)) = bottom_cut;
                                }
                                if (top_cut > (*(&raw mut cuts as *mut f64).offset(0isize))
                                    && top_cut < (*(&raw mut cuts as *mut f64).offset(1isize)))
                                {
                                    (*(&raw mut cuts as *mut f64).offset({
                                        let place = &raw mut count0;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    }
                                        as isize)) = top_cut;
                                }
                                {
                                    let mut k: i32 = 2;
                                    while k < count0 {
                                        {
                                            let mut t: i32 = k;
                                            while (t > 0
                                                && (*(&raw mut cuts as *mut f64)
                                                    .offset(t as isize))
                                                    < (*(&raw mut cuts as *mut f64)
                                                        .offset((t - 1) as isize)))
                                            {
                                                {
                                                    let swap: f64 = *(&raw mut cuts as *mut f64)
                                                        .offset((t - 1) as isize);
                                                    (*(&raw mut cuts as *mut f64)
                                                        .offset((t - 1) as isize)) =
                                                        *(&raw mut cuts as *mut f64)
                                                            .offset(t as isize);
                                                    (*(&raw mut cuts as *mut f64)
                                                        .offset(t as isize)) = swap;
                                                }
                                                t -= 1;
                                            }
                                        }
                                        k += 1;
                                    }
                                }
                            }
                            {
                                let mut k: i32 = 1;
                                'cycle5: while k < count0 {
                                    {
                                        let x: f64 =
                                            *(&raw mut cuts as *mut f64).offset((k - 1) as isize);
                                        let y: f64 =
                                            *(&raw mut cuts as *mut f64).offset(k as isize);
                                        let z: f64 = base + lo;
                                        let top0: f64 = base
                                            + clamp(height0 + slope * (clamp(x, a, b) - a), lo, hi);
                                        let top1: f64 = base
                                            + clamp(height0 + slope * (clamp(y, a, b) - a), lo, hi);
                                        if fmax(top0, top1) <= z + 0.001f64 || y - x < 0.001f64 {
                                            {
                                                k += 1;
                                                continue 'cycle5;
                                            }
                                        }
                                        if !query.is_null() {
                                            (*query).area +=
                                                (y - x) * ((top0 - z) + (top1 - z)) * 0.5f64;
                                            {
                                                k += 1;
                                                continue 'cycle5;
                                            }
                                        }
                                        let u: V = along(w, x);
                                        let v0: V = along(w, y);
                                        let fl: V3 = xyz(add(u, front), z);
                                        let fr: V3 = xyz(add(v0, front), z);
                                        let tl: V3 = xyz(add(u, front), top0);
                                        let tr: V3 = xyz(add(v0, front), top1);
                                        let bl: V3 = xyz(add(u, back), z);
                                        let br: V3 = xyz(add(v0, back), z);
                                        let hl: V3 = xyz(add(u, back), top0);
                                        let hr: V3 = xyz(add(v0, back), top1);
                                        if right0 {
                                            quad(s, fr, fl, tl, tr, mat);
                                        } else {
                                            quad(s, fl, fr, tr, tl, mat);
                                        }
                                        quad(s, fl, tl, hl, bl, mat);
                                        quad(s, fr, br, hr, tr, mat);
                                        quad(s, fl, bl, br, fr, mat);
                                        quad(s, tl, tr, hr, hl, mat);
                                    }
                                    k += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                free(spans as *mut c_void);
            }
            i += 1;
        }
    }
}

unsafe fn add_profile(
    all: *mut Profiles,
    wall: *mut Json,
    a: f64,
    b: f64,
    za: f64,
    zb: f64,
    rule: i32,
) {
    if b < a {
        add_profile(all, wall, b, a, zb, za, rule);
        return;
    }
    if b - a < 1e-06f64
        || (rule == 0 && za <= wall_top(wall, a) + 0.0001f64 && zb <= wall_top(wall, b) + 0.0001f64)
        || (*all).n >= 65536
    {
        return;
    }
    if (*all).n >= (*all).capacity {
        (*all).capacity = if (*all).capacity != 0 {
            (2 * (*all).capacity)
        } else {
            64
        };
        (*all).items = (resize(
            (*all).items as *mut c_void,
            (size_of::<Rise>() * ((*all).capacity as usize)),
        ) as *mut Rise);
    }
    (*(*all).items.offset({
        let place = &raw mut (*all).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Rise {
        wall: wall,
        a: a,
        b: b,
        start: za,
        end: zb,
        rule: rule,
    };
}

unsafe fn wall_rise(all: *mut Profiles, wall: *mut Json, a: f64, b: f64, za: f64, zb: f64) {
    add_profile(all, wall, a, b, za, zb, 0);
}

unsafe fn roof_profiles(p: *mut Json, index: i32, f: *mut Faces, rises: *mut Profiles) {
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let level: *mut Json = at(levels, index);
    if count(planes) == 0 {
        return;
    }
    let mut own: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(planes) {
            {
                let r: *mut Json = at(planes, i);
                if (is(r, c"levelId".as_ptr().cast_mut(), id(level)) as i32) != 0
                    && get(r, c"dormerId".as_ptr().cast_mut()).is_null()
                    && get(r, c"returnOf".as_ptr().cast_mut()).is_null()
                {
                    own = true;
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    let rooflevel: *mut Json = if (own as i32) != 0 {
        level
    } else {
        at(levels, index - 1)
    };
    if rooflevel.is_null() {
        return;
    }
    let mut ranges: [Range1; 256] = [zeroed::<Range1>(); 256];
    {
        let mut i: i32 = 0;
        'cycle2: while i < (*f).edges {
            {
                let e: Stretch = *(*f).edge.offset(i as isize);
                let w: *mut Json = e.wall;
                let opt: *mut Json = get(w, c"roof".as_ptr().cast_mut());
                let exterior: bool = (((e.left < 0) as i32) != ((e.right < 0) as i32));
                let knee: bool = flag(opt, c"knee".as_ptr().cast_mut());
                if (w.is_null()
                    || !get(w, c"heightB".as_ptr().cast_mut()).is_null()
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"foundation".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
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
                    || (!knee
                        && (!own
                            || !exterior
                            || num(w, c"height".as_ptr().cast_mut())
                                < num(level, c"height".as_ptr().cast_mut()) - 1.0f64)))
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let u: V = unit(vec(w));
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let normal: V = mul(perp(u), num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64);
                let xa: f64 = dot(sub(e.a, a), u);
                let xb: f64 = dot(sub(e.b, a), u);
                let lo: f64 = fmin(xa, xb);
                let hi: f64 = fmax(xa, xb);
                let start: i32 = (*rises).n;
                let mut cut: bool = (knee as i32) != 0
                    || (flag(opt, c"extendDown".as_ptr().cast_mut()) as i32) != 0;
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < count(planes) {
                        {
                            let r: *mut Json = at(planes, j);
                            if !is(r, c"levelId".as_ptr().cast_mut(), id(rooflevel))
                                || !get(r, c"returnOf".as_ptr().cast_mut()).is_null()
                                || !get(r, c"dormerId".as_ptr().cast_mut()).is_null()
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let clip: *mut Json = get(r, c"clipWalls".as_ptr().cast_mut());
                            {
                                let mut k: i32 = 0;
                                while k < count(clip) {
                                    if strcmp(str(at(clip, k)), id(w)) == 0 {
                                        cut = true;
                                    }
                                    k += 1;
                                }
                            }
                            {
                                let mut side: i32 = -1i32;
                                while side <= 1 {
                                    {
                                        let origin: V = add(a, mul(normal, side as f64));
                                        let n: i32 = ring_spans(
                                            get(r, c"outline".as_ptr().cast_mut()),
                                            origin,
                                            u,
                                            lo,
                                            hi,
                                            &raw mut ranges as *mut Range1,
                                            ((size_of::<[Range1; 256]>() / size_of::<Range1>())
                                                as i32),
                                        );
                                        {
                                            let mut k: i32 = 0;
                                            while k < n {
                                                {
                                                    let x: f64 = (*(&raw mut ranges
                                                        as *mut Range1)
                                                        .offset(k as isize))
                                                    .lo;
                                                    let y: f64 = (*(&raw mut ranges
                                                        as *mut Range1)
                                                        .offset(k as isize))
                                                    .hi;
                                                    let base: f64 = num(
                                                        level,
                                                        c"elevation".as_ptr().cast_mut(),
                                                    ) + num(
                                                        r,
                                                        c"thickness".as_ptr().cast_mut(),
                                                    );
                                                    let z0: f64 =
                                                        roof_z(r, add(origin, mul(u, x))) - base;
                                                    let z1: f64 =
                                                        roof_z(r, add(origin, mul(u, y))) - base;
                                                    add_profile(rises, w, x, y, z0, z1, 1);
                                                }
                                                k += 1;
                                            }
                                        }
                                    }
                                    side += 2;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                if cut {
                    {
                        let mut j: i32 = start;
                        while j < (*rises).n {
                            (*(*rises).items.offset(j as isize)).rule = 2;
                            j += 1;
                        }
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn rise_at(r: Rise, x: f64) -> f64 {
    return r.start + ((r.end - r.start) * (x - r.a)) / (r.b - r.a);
}

unsafe extern "C" fn wall_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let r: *mut Rise = a as *mut Rise;
    let s: *mut Rise = b as *mut Rise;
    if (*r).wall != (*s).wall {
        return (if (((*r).wall as usize) < ((*s).wall as usize)) {
            (-1i32)
        } else {
            1
        });
    }
    return by_distance(
        &raw mut (*r).a as *mut c_void,
        &raw mut (*s).a as *mut c_void,
    );
}

#[no_mangle]
pub unsafe extern "C" fn wall_profile(all: Profiles, w: *mut Json) -> Profiles {
    let mut lo: i32 = 0;
    let mut hi: i32 = all.n;
    while lo < hi {
        let i: i32 = (lo + hi) / 2;
        if (((*all.items.offset(i as isize)).wall as usize) < (w as usize)) {
            lo = i + 1;
        } else {
            hi = i;
        }
    }
    let mut j: i32 = lo;
    while (j < all.n && (*all.items.offset(j as isize)).wall == w) {
        j += 1;
    }
    return Profiles {
        items: (if j > lo {
            all.items.offset(lo as isize)
        } else {
            null_mut::<Rise>()
        }),
        n: j - lo,
        capacity: 0,
    };
}

#[no_mangle]
pub unsafe extern "C" fn top_at(w: *mut Json, profile: Profiles, x: f64, region: f64) -> f64 {
    let mut result: f64 = wall_top(w, x);
    let mut roof: f64 = f64::INFINITY;
    let mut cut: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < profile.n {
            {
                let r: Rise = *profile.items.offset(i as isize);
                if r.a > region {
                    break 'cycle1;
                }
                if r.b < region {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if r.rule != 0 {
                    roof = fmin(roof, rise_at(r, x));
                    {
                        let place = &raw mut cut;
                        *place = ((*place as i32) | ((r.rule == 2) as i32)) != 0;
                        *place
                    };
                } else {
                    result = fmax(result, rise_at(r, x));
                }
            }
            i += 1;
        }
    }
    return (if !(fpclassify(2, 1, -1i32, -2i32, 0, roof as f64) <= 0) {
        result
    } else {
        (if (cut as i32) != 0 {
            fmax(12.0f64, roof)
        } else {
            fmax(result, roof)
        })
    });
}

unsafe fn profiled_wall(
    s: *mut Scene,
    query: *mut WallQuery,
    w: *mut Json,
    profile: Profiles,
    q: *mut V,
    base: f64,
    a: f64,
    b: f64,
    low: f64,
    high: f64,
    left: u32,
    right: u32,
) {
    if b - a < 1e-06f64 || high <= low {
        return;
    }
    let sections: bool = (shared_side((*s).faces, w, true) as i32) != 0
        || (shared_side((*s).faces, w, false) as i32) != 0;
    if profile.n == 0 && !sections {
        wall_piece(
            s,
            query,
            w,
            q,
            base,
            a,
            b,
            low,
            high,
            left,
            right,
            wall_top(w, a),
            wall_top(w, b),
        );
        return;
    }
    let capacity: i32 = profile.n * 4
        + 2
        + (if (sections as i32) != 0 {
            ((*(*s).faces).edges * 2)
        } else {
            0
        });
    let cuts: *mut f64 = (resize(
        null_mut::<c_void>(),
        (size_of::<f64>() * (capacity as usize)),
    ) as *mut f64);
    let mut n: i32 = 2;
    (*cuts.offset(0isize)) = a;
    (*cuts.offset(1isize)) = b;
    if sections {
        let dir: V = unit(vec(w));
        let start: V = pt(w, c"a".as_ptr().cast_mut());
        {
            let mut k: i32 = 0;
            'cycle1: while k < (*(*s).faces).edges {
                {
                    let e: Stretch = *(*(*s).faces).edge.offset(k as isize);
                    if e.wall != w {
                        {
                            k += 1;
                            continue 'cycle1;
                        }
                    }
                    let t: f64 = dot(sub(e.a, start), dir);
                    let u: f64 = dot(sub(e.b, start), dir);
                    if t > a && t < b {
                        (*cuts.offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = t;
                    }
                    if u > a && u < b {
                        (*cuts.offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = u;
                    }
                }
                k += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < profile.n {
            {
                let r: Rise = *profile.items.offset(i as isize);
                if r.a >= b {
                    break 'cycle2;
                }
                if r.b <= a {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if r.a > a {
                    (*cuts.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = r.a;
                }
                if r.b < b {
                    (*cuts.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = r.b;
                }
                {
                    let mut j: i32 = i;
                    'cycle3: while j >= 0 && n < capacity - 2 * (profile.n - i) {
                        {
                            let t: Rise = if j == i {
                                Rise {
                                    wall: w,
                                    a: a,
                                    b: b,
                                    start: wall_top(w, a),
                                    end: wall_top(w, b),
                                    ..zeroed()
                                }
                            } else {
                                (*profile.items.offset(j as isize))
                            };
                            let x: f64 = fmax(a, fmax(r.a, t.a));
                            let y: f64 = fmin(b, fmin(r.b, t.b));
                            if y <= x {
                                {
                                    j -= 1;
                                    continue 'cycle3;
                                }
                            }
                            let dx: f64 = rise_at(r, x) - rise_at(t, x);
                            let dy: f64 = rise_at(r, y) - rise_at(t, y);
                            if dx * dy < 0.0f64 {
                                (*cuts.offset({
                                    let place = &raw mut n;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = x + (dx * (y - x)) / (dx - dy);
                            }
                        }
                        j -= 1;
                    }
                }
            }
            i += 1;
        }
    }
    qsort(
        cuts as *mut c_void,
        n as usize,
        size_of::<f64>(),
        by_distance as *mut c_void,
    );
    let side: V = mul(
        perp(unit(vec(w))),
        num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64,
    );
    {
        let mut i: i32 = 1;
        'cycle4: while i < n {
            {
                let x: f64 = *cuts.offset((i - 1) as isize);
                let y: f64 = *cuts.offset(i as isize);
                let mid: f64 = (x + y) * 0.5f64;
                if y - x < 1e-06f64 {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let h0: f64 = top_at(w, profile, x, mid);
                let h1: f64 = top_at(w, profile, y, mid);
                let start: V = along(w, x);
                let end: V = along(w, y);
                let mut part: [V; 4] = [
                    if x == a {
                        (*q.offset(0isize))
                    } else {
                        add(start, side)
                    },
                    if y == b {
                        (*q.offset(1isize))
                    } else {
                        add(end, side)
                    },
                    if y == b {
                        (*q.offset(2isize))
                    } else {
                        sub(end, side)
                    },
                    if x == a {
                        (*q.offset(3isize))
                    } else {
                        sub(start, side)
                    },
                ];
                let mut pair: [u32; 2] = [left, right];
                if (sections as i32) != 0 && query.is_null() {
                    {
                        let mut side0: i32 = 0;
                        while side0 < 2 {
                            {
                                let is_left: bool = side0 == 0;
                                let mut slot: [i8; 128] = [0; 128];
                                let room: i32 = side_room((*s).faces, w, is_left, along(w, mid));
                                face_slot((*s).faces, w, is_left, room, &raw mut slot as *mut i8);
                                let mut section: Scene = *s;
                                section.room = room;
                                (*(&raw mut pair as *mut u32).offset(side0 as isize)) = finish(
                                    &raw mut section,
                                    w,
                                    &raw mut slot as *mut i8,
                                    (if (is(
                                        w,
                                        c"kind".as_ptr().cast_mut(),
                                        c"foundation".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0
                                    {
                                        11184294
                                    } else {
                                        16052454
                                    }) as u32,
                                );
                            }
                            side0 += 1;
                        }
                    }
                }
                wall_piece(
                    s,
                    query,
                    w,
                    &raw mut part as *mut V,
                    base,
                    x,
                    y,
                    low,
                    high,
                    *(&raw mut pair as *mut u32).offset(0isize),
                    *(&raw mut pair as *mut u32).offset(1isize),
                    h0,
                    h1,
                );
            }
            i += 1;
        }
    }
    free(cuts as *mut c_void);
}

unsafe extern "C" fn vent_model(ctx: *mut c_void, c: V, u: V, normal: V, top: f64, height: f64) {
    let s: *mut Scene = ctx as *mut Scene;
    let mut p: V = add(c, mul(normal, 0.1f64));
    beam(
        s,
        sub(p, mul(u, 8.0f64)),
        add(p, mul(u, 8.0f64)),
        0.4f64,
        top - height,
        top,
        2566699u32,
    );
    p = add(c, mul(normal, 0.35f64));
    {
        let mut i: i32 = 0;
        while i <= 4 {
            {
                let y: f64 = top - (height * (i as f64)) / 4.0f64;
                let half: V = mul(u, (if i == 0 || i == 4 { 8 } else { 7 }) as f64);
                beam(
                    s,
                    sub(p, half),
                    add(p, half),
                    0.3f64,
                    fmax(top - height, y - 0.35f64),
                    fmin(top, y + 0.35f64),
                    10659497u32,
                );
            }
            i += 1;
        }
    }
}

unsafe fn foundation_sills(s: *mut Scene, w: *mut Json, ends: *mut V, top: f64, depth: f64) {
    let u: V = unit(vec(w));
    let normal: V = perp(u);
    let len: f64 = length(vec(w));
    let th: f64 = num(w, c"thickness".as_ptr().cast_mut());
    let width: f64 = fmin(
        th,
        clamp(
            number(w, c"sillWidth".as_ptr().cast_mut(), 5.5f64),
            0.5f64,
            48.0f64,
        ),
    );
    let count0: i32 = clamp(
        round(number(w, c"sillCount".as_ptr().cast_mut(), 1.0f64)),
        1.0f64,
        4.0f64,
    ) as i32;
    let color: u32 = finish(s, w, c"sill".as_ptr().cast_mut(), 11833185u32);
    let mut made: i32 = 0;
    {
        let mut j: i32 = 0;
        'cycle1: while j <= (*(*s).faces).edges {
            {
                let fallback: bool = j == (*(*s).faces).edges;
                if (fallback as i32) != 0 && made != 0 {
                    break 'cycle1;
                }
                let e: Stretch = if (fallback as i32) != 0 {
                    Stretch {
                        a: pt(w, c"a".as_ptr().cast_mut()),
                        b: pt(w, c"b".as_ptr().cast_mut()),
                        wall: w,
                        left: -1i32,
                        right: -1i32,
                    }
                } else {
                    (*(*(*s).faces).edge.offset(j as isize))
                };
                if e.wall != w {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                made += 1;
                let mut a: [V; 12] = [zeroed::<V>(); 12];
                let mut b: [V; 12] = [zeroed::<V>(); 12];
                memcpy(
                    (&raw mut a as *mut V) as *mut c_void,
                    ends as *mut c_void,
                    4usize * size_of::<V>(),
                );
                let mut n: i32 = 4;
                if dist(e.a, pt(w, c"a".as_ptr().cast_mut())) > 0.51f64 {
                    n = clip_polygon(
                        &raw mut a as *mut V,
                        n,
                        u,
                        dot(e.a, u),
                        &raw mut b as *mut V,
                        ((size_of::<[V; 12]>() / size_of::<V>()) as i32),
                    );
                    memcpy(
                        (&raw mut a as *mut V) as *mut c_void,
                        (&raw mut b as *mut V) as *mut c_void,
                        ((n as usize) * size_of::<V>()),
                    );
                }
                if dot(sub(e.b, pt(w, c"a".as_ptr().cast_mut())), u) < len - 0.51f64 {
                    n = clip_polygon(
                        &raw mut a as *mut V,
                        n,
                        mul(u, -1i32 as f64),
                        -dot(e.b, u),
                        &raw mut b as *mut V,
                        ((size_of::<[V; 12]>() / size_of::<V>()) as i32),
                    );
                    memcpy(
                        (&raw mut a as *mut V) as *mut c_void,
                        (&raw mut b as *mut V) as *mut c_void,
                        ((n as usize) * size_of::<V>()),
                    );
                }
                let mid: f64 = dot(pt(w, c"a".as_ptr().cast_mut()), normal)
                    + ((outside_span(e) as f64) * (th - width)) / 2.0f64;
                n = clip_polygon(
                    &raw mut a as *mut V,
                    n,
                    normal,
                    mid - width / 2.0f64,
                    &raw mut b as *mut V,
                    ((size_of::<[V; 12]>() / size_of::<V>()) as i32),
                );
                n = clip_polygon(
                    &raw mut b as *mut V,
                    n,
                    mul(normal, -1i32 as f64),
                    (-mid) - width / 2.0f64,
                    &raw mut a as *mut V,
                    ((size_of::<[V; 12]>() / size_of::<V>()) as i32),
                );
                if n < 3 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    while k < count0 {
                        {
                            let gap: f64 = if k == count0 - 1 {
                                0.0f64
                            } else {
                                fmin((depth / (count0 as f64)) * 0.15f64, 0.02f64)
                            };
                            slab(
                                s,
                                &raw mut a as *mut V,
                                n,
                                ((top - depth) + (((k + 1) as f64) * depth) / (count0 as f64))
                                    - gap,
                                depth / (count0 as f64) - gap,
                                null_mut::<Json>(),
                                color,
                            );
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
}

unsafe fn wall_model(
    s: *mut Scene,
    query: *mut WallQuery,
    w: *mut Json,
    base: f64,
    floor_thickness: f64,
    profile: Profiles,
) {
    if is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"divider".as_ptr().cast_mut(),
    ) {
        return;
    }
    if is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"railing".as_ptr().cast_mut(),
    ) {
        if !(*s).framing {
            let mut rails: RailList = zeroed::<RailList>();
            railing_runs((*s).plan, w, &raw mut rails);
            render_rails(s, &raw mut rails);
        }
        return;
    }
    let height: f64 = num(w, c"height".as_ptr().cast_mut());
    let len: f64 = length(vec(w));
    let th: f64 = num(w, c"thickness".as_ptr().cast_mut());
    if is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"slab-footing".as_ptr().cast_mut(),
    ) {
        let mut corners: [V; 4] = [zeroed::<V>(); 4];
        outline((*s).neighbor_walls, w, &raw mut corners as *mut V);
        block(
            s,
            &raw mut corners as *mut V,
            base - fmax(1.0f64, height),
            base - 0.0625f64,
            finish(s, w, c"left".as_ptr().cast_mut(), 11184294u32),
            finish(s, w, c"right".as_ptr().cast_mut(), 11184294u32),
        );
        return;
    }
    let ops: *mut Json = get((*s).plan, c"openings".as_ptr().cast_mut());
    let insets: *mut Json = masonry_cuts(s, w);
    let items: *mut *mut Json = (resize(
        null_mut::<c_void>(),
        (((count(ops) as usize) + (count(insets) as usize)) * size_of::<*mut Json>()),
    ) as *mut *mut Json);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(ops) {
            if is(at(ops, i), c"wallId".as_ptr().cast_mut(), id(w)) {
                (*items.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = at(ops, i);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(insets) {
            (*items.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = at(insets, i);
            i += 1;
        }
    }
    qsort(
        items as *mut c_void,
        n as usize,
        size_of::<*mut Json>(),
        by_offset as *mut c_void,
    );
    let mut ends: [V; 4] = [zeroed::<V>(); 4];
    outline((*s).neighbor_walls, w, &raw mut ends as *mut V);
    let mut left: u32 = 0u32;
    let mut right: u32 = 0u32;
    if query.is_null() {
        let c: u32 = (if (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"foundation".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            11184294
        } else {
            16052454
        }) as u32;
        left = finish(s, w, c"left".as_ptr().cast_mut(), c);
        right = finish(s, w, c"right".as_ptr().cast_mut(), c);
        let foundation: *mut Json = get((*s).plan, c"foundation".as_ptr().cast_mut());
        if is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"foundation".as_ptr().cast_mut(),
        ) {
            let sill0: f64 = sill_depth((*s).plan, w);
            if (has_footing((*s).plan, w) as i32) != 0
                && (visible((*s).plan, c"footings".as_ptr().cast_mut(), true) as i32) != 0
            {
                let mut corners: [V; 4] = [zeroed::<V>(); 4];
                footing_corners((*s).plan, w, (*s).faces, &raw mut corners as *mut V);
                let concrete: u32 = finish(s, w, c"footing".as_ptr().cast_mut(), 11184294u32);
                block(
                    s,
                    &raw mut corners as *mut V,
                    base - number(
                        w,
                        c"footingDepth".as_ptr().cast_mut(),
                        number(foundation, c"footingDepth".as_ptr().cast_mut(), 8.0f64),
                    ),
                    base - 0.05f64,
                    concrete,
                    concrete,
                );
            }
            if sill0 > 0.0f64
                && (visible((*s).plan, c"foundation".as_ptr().cast_mut(), true) as i32) != 0
            {
                foundation_sills(s, w, &raw mut ends as *mut V, base + height, sill0);
            }
            if !(*s).framing {
                foundation_vents(
                    (*s).plan,
                    w,
                    (*s).faces,
                    vent_model as *mut c_void,
                    s as *mut c_void,
                );
            }
        } else if !(*s).framing
            && (visible((*s).plan, c"floors".as_ptr().cast_mut(), true) as i32) != 0
        {
            let on_slab: bool = (flag(foundation, c"built".as_ptr().cast_mut()) as i32) != 0
                && (is(
                    foundation,
                    c"type".as_ptr().cast_mut(),
                    c"slab".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                && (is(w, c"levelId".as_ptr().cast_mut(), id(site_floor((*s).plan))) as i32) != 0;
            if !on_slab {
                block(
                    s,
                    &raw mut ends as *mut V,
                    base - floor_thickness,
                    base,
                    11839897u32,
                    11839897u32,
                );
            }
        }
    }
    let normal: V = mul(perp(unit(vec(w))), th / 2.0f64);
    let mut start: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i <= n {
            {
                let o: *mut Json = (if i < n {
                    (*items.offset(i as isize))
                } else {
                    null_mut::<Json>()
                });
                let a: f64 = if i < n {
                    clamp(
                        num(o, c"offset".as_ptr().cast_mut())
                            - num(o, c"width".as_ptr().cast_mut()) / 2.0f64,
                        start,
                        len,
                    )
                } else {
                    len
                };
                let b: f64 = if i < n {
                    clamp(
                        num(o, c"offset".as_ptr().cast_mut())
                            + num(o, c"width".as_ptr().cast_mut()) / 2.0f64,
                        a,
                        len,
                    )
                } else {
                    len
                };
                let x: V = along(w, start);
                let y: V = along(w, a);
                let z: V = along(w, b);
                if a > start {
                    let mut q: [V; 4] = [
                        add(x, normal),
                        add(y, normal),
                        sub(y, normal),
                        sub(x, normal),
                    ];
                    if start == 0.0f64 {
                        (*(&raw mut q as *mut V).offset(0isize)) =
                            *(&raw mut ends as *mut V).offset(0isize);
                        (*(&raw mut q as *mut V).offset(3isize)) =
                            *(&raw mut ends as *mut V).offset(3isize);
                    }
                    if i == n {
                        (*(&raw mut q as *mut V).offset(1isize)) =
                            *(&raw mut ends as *mut V).offset(1isize);
                        (*(&raw mut q as *mut V).offset(2isize)) =
                            *(&raw mut ends as *mut V).offset(2isize);
                    }
                    profiled_wall(
                        s,
                        query,
                        w,
                        profile,
                        &raw mut q as *mut V,
                        base,
                        start,
                        a,
                        0.0f64,
                        1000000.0f64,
                        left,
                        right,
                    );
                }
                if !o.is_null() {
                    let sill: f64 = base + num(o, c"sill".as_ptr().cast_mut());
                    let top: f64 = sill + num(o, c"height".as_ptr().cast_mut());
                    let mut q: [V; 4] = [
                        add(y, normal),
                        add(z, normal),
                        sub(z, normal),
                        sub(y, normal),
                    ];
                    profiled_wall(
                        s,
                        query,
                        w,
                        profile,
                        &raw mut q as *mut V,
                        base,
                        a,
                        b,
                        0.0f64,
                        sill - base,
                        left,
                        right,
                    );
                    profiled_wall(
                        s,
                        query,
                        w,
                        profile,
                        &raw mut q as *mut V,
                        base,
                        a,
                        b,
                        top - base,
                        1000000.0f64,
                        left,
                        right,
                    );
                    if query.is_null()
                        && !flag(o, c"masonryCut".as_ptr().cast_mut())
                        && (object_visible(
                            (*s).plan,
                            o,
                            if (is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"window".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                            {
                                c"windows".as_ptr().cast_mut()
                            } else {
                                c"doors".as_ptr().cast_mut()
                            },
                            true,
                        ) as i32)
                            != 0
                    {
                        let solid: bool = (*s).section_solid;
                        (*s).section_solid = false;
                        scene_part(
                            s,
                            o,
                            if (is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"window".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                            {
                                c"windows".as_ptr().cast_mut()
                            } else {
                                c"doors".as_ptr().cast_mut()
                            },
                        );
                        opening_model(s, o, w, sill);
                        scene_part(s, w, c"walls".as_ptr().cast_mut());
                        (*s).section_solid = solid;
                    }
                }
                start = b;
            }
            i += 1;
        }
    }
    drop(insets);
    free(items as *mut c_void);
}

/* Run the same face clipping as the 3D wall. Only the visible front of
the finish counts, excluding returns around the perimeter and openings. */

#[no_mangle]
pub unsafe extern "C" fn wall_region_area(
    lib: Library,
    p: *mut Json,
    region: *mut Json,
    faces: *mut Faces,
    profile: Profiles,
) -> f64 {
    let w: *mut Json = host(p, region);
    if !carries_region(w)
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"slab-footing".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return 0.0f64;
    }
    let mut query: WallQuery = WallQuery {
        region: region,
        ..zeroed()
    };
    let mut s: Scene = Scene {
        lib: lib,
        plan: p,
        level: find_id(
            get(p, c"levels".as_ptr().cast_mut()),
            text(w, c"levelId".as_ptr().cast_mut()),
        ),
        faces: faces,
        ..zeroed()
    };
    chimney_list(&raw mut s);
    s.neighbor_walls = get(p, c"walls".as_ptr().cast_mut());
    wall_model(
        &raw mut s,
        &raw mut query,
        w,
        num(s.level, c"elevation".as_ptr().cast_mut()),
        0.0f64,
        profile,
    );
    free(s.stacks as *mut c_void);
    return query.area;
}

unsafe extern "C" fn by_distance(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = *(a as *mut f64);
    let y: f64 = *(b as *mut f64);
    return (((x > y) as i32) - ((x < y) as i32));
}

#[no_mangle]
pub unsafe extern "C" fn roof_openings(plane: *mut Json) -> *mut Json {
    let holes: *mut Json = get(plane, c"holes".as_ptr().cast_mut());
    return if count(holes) != 0 {
        holes
    } else {
        get(plane, c"cutouts".as_ptr().cast_mut())
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct CutEdge {
    pub a: V,
    pub b: V,
    pub ring: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Crossing {
    pub mid: f64,
    pub x0: f64,
    pub x1: f64,
    pub ring: i32,
}
unsafe extern "C" fn by_x(a: *mut c_void, b: *mut c_void) -> i32 {
    let d: f64 = (*(a as *mut Crossing)).mid - (*(b as *mut Crossing)).mid;
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

unsafe fn x_at(e: CutEdge, y: f64) -> f64 {
    return e.a.x + (e.b.x - e.a.x) * ((y - e.a.y) / (e.b.y - e.a.y));
}

unsafe fn shear(q: V) -> f64 {
    return q.y + q.x * 0.23716349f64;
}

unsafe fn emit_strip(
    s: *mut Scene,
    top: f64,
    depth: f64,
    roof: *mut Json,
    rgb: u32,
    under: u32,
    left: Crossing,
    right: Crossing,
    y0: f64,
    y1: f64,
) {
    let mut q: [V; 4] = [
        V { x: left.x0, y: y0 },
        V { x: right.x0, y: y0 },
        V { x: right.x1, y: y1 },
        V { x: left.x1, y: y1 },
    ];
    let mut a: [V3; 4] = [zeroed::<V3>(); 4];
    let mut b: [V3; 4] = [zeroed::<V3>(); 4];
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                (*(&raw mut q as *mut V).offset(i as isize)).y -=
                    shear(v((*(&raw mut q as *mut V).offset(i as isize)).x, 0.0f64));
                (*(&raw mut a as *mut V3).offset(i as isize)) = {
                    let value = xyz(
                        *(&raw mut q as *mut V).offset(i as isize),
                        if !roof.is_null() {
                            roof_z(roof, *(&raw mut q as *mut V).offset(i as isize))
                        } else {
                            top
                        },
                    );
                    (*(&raw mut b as *mut V3).offset(i as isize)) = value;
                    value
                };
                (*(&raw mut b as *mut V3).offset(i as isize)).y -= depth;
            }
            i += 1;
        }
    }
    if right.x0 - left.x0 > 1e-08f64 {
        tri(
            s,
            *(&raw mut a as *mut V3).offset(0isize),
            *(&raw mut a as *mut V3).offset(1isize),
            *(&raw mut a as *mut V3).offset(2isize),
            rgb,
        );
        tri(
            s,
            *(&raw mut b as *mut V3).offset(2isize),
            *(&raw mut b as *mut V3).offset(1isize),
            *(&raw mut b as *mut V3).offset(0isize),
            under,
        );
    }
    if right.x1 - left.x1 > 1e-08f64 {
        tri(
            s,
            *(&raw mut a as *mut V3).offset(2isize),
            *(&raw mut a as *mut V3).offset(3isize),
            *(&raw mut a as *mut V3).offset(0isize),
            rgb,
        );
        tri(
            s,
            *(&raw mut b as *mut V3).offset(0isize),
            *(&raw mut b as *mut V3).offset(3isize),
            *(&raw mut b as *mut V3).offset(2isize),
            under,
        );
    }
    quad(
        s,
        *(&raw mut a as *mut V3).offset(1isize),
        *(&raw mut b as *mut V3).offset(1isize),
        *(&raw mut b as *mut V3).offset(2isize),
        *(&raw mut a as *mut V3).offset(2isize),
        rgb,
    );
    quad(
        s,
        *(&raw mut a as *mut V3).offset(3isize),
        *(&raw mut b as *mut V3).offset(3isize),
        *(&raw mut b as *mut V3).offset(0isize),
        *(&raw mut a as *mut V3).offset(0isize),
        rgb,
    );
}

const MAX_PLANES: i32 = 96;
#[repr(C)]
#[derive(Copy, Clone)]
struct HeightPlane {
    pub slope: V,
    pub offset: f64,
    pub zone: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Envelope {
    pub n: i32,
    pub holes: i32,
    pub low: f64,
    pub rises: *mut Profiles,
    pub room: *mut Room,
    pub faces: *mut Faces,
    pub level: f64,
    pub emit: bool,
    pub measure: *mut RoomMeasure,
    pub planes: [HeightPlane; 96],
}
unsafe fn ceiling_facet(
    s: *mut Scene,
    env: *mut Envelope,
    points: *mut V,
    n: i32,
    plane: HeightPlane,
    thickness: f64,
    rgb: u32,
) {
    if n < 3 {
        return;
    }
    if !(*env).measure.is_null() {
        (*(*env).measure).board += fabs(ring_area(points, n)) * hypot(1.0f64, length(plane.slope));
        {
            let mut k: i32 = 0;
            while k < n {
                (*(*env).measure).peak = fmax(
                    (*(*env).measure).peak,
                    (plane.offset + dot(*points.offset(k as isize), plane.slope)) - (*env).level,
                );
                k += 1;
            }
        }
    }
    if !(*env).rises.is_null() {
        {
            let mut i: i32 = 0;
            'cycle2: while i < n {
                {
                    let x: V = *points.offset(i as isize);
                    let y: V = *points.offset(((i + 1) % n) as isize);
                    if dist(x, y) < 1e-06f64 {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let room: *mut Room = (*env).room;
                    {
                        let mut j: i32 = 0;
                        'cycle3: while j < (*room).n {
                            {
                                let a0: V = *(*room).p.offset(j as isize);
                                let b0: V = *(*room).p.offset(((j + 1) % (*room).n) as isize);
                                if dist(closest(x, a0, b0), x) > 0.0001f64
                                    || dist(closest(y, a0, b0), y) > 0.0001f64
                                {
                                    {
                                        j += 1;
                                        continue 'cycle3;
                                    }
                                }
                                let e: Stretch = *(*(*env).faces)
                                    .edge
                                    .offset(((*(*room).edges.offset(j as isize)) / 2) as isize);
                                let w: *mut Json = e.wall;
                                if !get(w, c"heightB".as_ptr().cast_mut()).is_null()
                                    || (is(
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
                                    || (is(
                                        w,
                                        c"kind".as_ptr().cast_mut(),
                                        c"divider".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0
                                    || (is(
                                        w,
                                        c"kind".as_ptr().cast_mut(),
                                        c"half".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0
                                {
                                    break 'cycle3;
                                }
                                let origin: V = pt(w, c"a".as_ptr().cast_mut());
                                let axis: V = unit(vec(w));
                                let a: V = if ((*(*room).edges.offset(j as isize)) & 1) != 0 {
                                    e.b
                                } else {
                                    e.a
                                };
                                let b: V = if ((*(*room).edges.offset(j as isize)) & 1) != 0 {
                                    e.a
                                } else {
                                    e.b
                                };
                                let sx: f64 = dot(
                                    sub(
                                        if dist(x, a0) < 0.0001f64 {
                                            a
                                        } else {
                                            (if dist(x, b0) < 0.0001f64 { b } else { x })
                                        },
                                        origin,
                                    ),
                                    axis,
                                );
                                let sy: f64 = dot(
                                    sub(
                                        if dist(y, a0) < 0.0001f64 {
                                            a
                                        } else {
                                            (if dist(y, b0) < 0.0001f64 { b } else { y })
                                        },
                                        origin,
                                    ),
                                    axis,
                                );
                                wall_rise(
                                    (*env).rises,
                                    w,
                                    sx,
                                    sy,
                                    (plane.offset - (*env).level) + dot(x, plane.slope),
                                    (plane.offset - (*env).level) + dot(y, plane.slope),
                                );
                                break 'cycle3;
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    }
    if !(*env).emit {
        return;
    }
    let mut a: [V3; 200] = [zeroed::<V3>(); 200];
    let mut b: [V3; 200] = [zeroed::<V3>(); 200];
    {
        let mut k: i32 = 0;
        while k < n {
            {
                let z: f64 = plane.offset + dot(*points.offset(k as isize), plane.slope);
                (*(&raw mut a as *mut V3).offset(k as isize)) = xyz(*points.offset(k as isize), z);
                (*(&raw mut b as *mut V3).offset(k as isize)) =
                    xyz(*points.offset(k as isize), z + thickness);
                if k >= 2 {
                    tri(
                        s,
                        *(&raw mut a as *mut V3).offset(0isize),
                        *(&raw mut a as *mut V3).offset((k - 1) as isize),
                        *(&raw mut a as *mut V3).offset(k as isize),
                        rgb,
                    );
                    tri(
                        s,
                        *(&raw mut b as *mut V3).offset(0isize),
                        *(&raw mut b as *mut V3).offset(k as isize),
                        *(&raw mut b as *mut V3).offset((k - 1) as isize),
                        rgb,
                    );
                }
            }
            k += 1;
        }
    }
    {
        let mut k: i32 = 0;
        while k < n {
            {
                let j: i32 = (k + 1) % n;
                quad(
                    s,
                    *(&raw mut a as *mut V3).offset(k as isize),
                    *(&raw mut b as *mut V3).offset(k as isize),
                    *(&raw mut b as *mut V3).offset(j as isize),
                    *(&raw mut a as *mut V3).offset(j as isize),
                    rgb,
                );
            }
            k += 1;
        }
    }
}

// Each strip has a constant set of overlying roofs and floors. Clip their
// planes against one another so ridges and changes of height stay sharp.

unsafe fn envelope_strip(
    s: *mut Scene,
    field0: *mut Envelope,
    state: *mut bool,
    left: Crossing,
    right: Crossing,
    y0: f64,
    y1: f64,
    depth: f64,
    rgb: u32,
) {
    let mut corners: [V; 4] = [
        V { x: left.x0, y: y0 },
        V { x: right.x0, y: y0 },
        V { x: right.x1, y: y1 },
        V { x: left.x1, y: y1 },
    ];
    {
        let mut k: i32 = 0;
        while k < 4 {
            (*(&raw mut corners as *mut V).offset(k as isize)).y -= shear(v(
                (*(&raw mut corners as *mut V).offset(k as isize)).x,
                0.0f64,
            ));
            k += 1;
        }
    }
    let mut active: [HeightPlane; 96] = [zeroed::<HeightPlane>(); 96];
    let base: HeightPlane = HeightPlane {
        slope: zeroed::<V>(),
        offset: (*field0).low,
        zone: 0,
    };
    let mut count0: i32 = 0;
    {
        let mut k: i32 = 0;
        while k < (*field0).n {
            {
                let plane: HeightPlane =
                    *(&raw mut (*field0).planes as *mut HeightPlane).offset(k as isize);
                if plane.zone == 0 || (*state.offset(plane.zone as isize) as i32) != 0 {
                    (*(&raw mut active as *mut HeightPlane).offset({
                        let place = &raw mut count0;
                        let old = *place;
                        *place += 1;
                        old
                    }
                        as isize)) = plane;
                }
            }
            k += 1;
        }
    }
    if count0 == 0 {
        ceiling_facet(s, field0, &raw mut corners as *mut V, 4, base, depth, rgb);
        return;
    }
    {
        let mut k: i32 = 0;
        'cycle3: while k < count0 {
            {
                let best: HeightPlane = *(&raw mut active as *mut HeightPlane).offset(k as isize);
                let mut a: [V; 200] = [zeroed::<V>(); 200];
                let mut b: [V; 200] = [zeroed::<V>(); 200];
                let mut n: i32 = 4;
                memcpy(
                    (&raw mut a as *mut V) as *mut c_void,
                    (&raw mut corners as *mut V) as *mut c_void,
                    size_of::<[V; 4]>(),
                );
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < count0 && n >= 3 {
                        {
                            if k == j {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            let normal: V = sub(
                                (*(&raw mut active as *mut HeightPlane).offset(j as isize)).slope,
                                best.slope,
                            );
                            let delta: f64 = best.offset
                                - (*(&raw mut active as *mut HeightPlane).offset(j as isize))
                                    .offset;
                            if length(normal) < 1e-09f64 {
                                if delta > 1e-07f64 || (fabs(delta) <= 1e-07f64 && j < k) {
                                    n = 0;
                                }
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            n = clip_polygon(
                                &raw mut a as *mut V,
                                n,
                                normal,
                                delta,
                                &raw mut b as *mut V,
                                ((size_of::<[V; 200]>() / size_of::<V>()) as i32),
                            );
                            memcpy(
                                (&raw mut a as *mut V) as *mut c_void,
                                (&raw mut b as *mut V) as *mut c_void,
                                ((n as usize) * size_of::<V>()),
                            );
                        }
                        j += 1;
                    }
                }
                if n < 3 {
                    {
                        k += 1;
                        continue 'cycle3;
                    }
                }
                if length(best.slope) < 1e-09f64 {
                    ceiling_facet(
                        s,
                        field0,
                        &raw mut a as *mut V,
                        n,
                        if best.offset < base.offset {
                            base
                        } else {
                            best
                        },
                        depth,
                        rgb,
                    );
                    {
                        k += 1;
                        continue 'cycle3;
                    }
                }
                let mut m: i32 = clip_polygon(
                    &raw mut a as *mut V,
                    n,
                    best.slope,
                    base.offset - best.offset,
                    &raw mut b as *mut V,
                    ((size_of::<[V; 200]>() / size_of::<V>()) as i32),
                );
                ceiling_facet(s, field0, &raw mut b as *mut V, m, best, depth, rgb);
                m = clip_polygon(
                    &raw mut a as *mut V,
                    n,
                    mul(best.slope, -1i32 as f64),
                    best.offset - base.offset,
                    &raw mut b as *mut V,
                    ((size_of::<[V; 200]>() / size_of::<V>()) as i32),
                );
                ceiling_facet(s, field0, &raw mut b as *mut V, m, base, depth, rgb);
            }
            k += 1;
        }
    }
}

unsafe fn sweep_sheet(
    s: *mut Scene,
    q: *mut V,
    n: i32,
    top: f64,
    depth: f64,
    roof: *mut Json,
    rgb: u32,
    holes: *mut Json,
    field0: *mut Envelope,
) -> f64 {
    let under: u32 = under_material(s, roof, rgb);
    const CUT_LIMIT: i32 = 2048;
    const BAND_LIMIT: i32 = 8192;
    if (field0.is_null() && count(holes) == 0) || n < 3 || n > CUT_LIMIT || count(holes) > CUT_LIMIT
    {
        return -1i32 as f64;
    }
    let mut box_: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < n {
            include(&raw mut box_, *q.offset(i as isize));
            i += 1;
        }
    }
    let mut capacity: i32 = n;
    {
        let mut i: i32 = 0;
        while i < count(holes) {
            {
                capacity += count(at(holes, i));
                if capacity > CUT_LIMIT {
                    return -1i32 as f64;
                }
            }
            i += 1;
        }
    }
    let edges: *mut CutEdge = (resize(
        null_mut::<c_void>(),
        ((capacity as usize) * size_of::<CutEdge>()),
    ) as *mut CutEdge);
    let hits: *mut Crossing = (resize(
        null_mut::<c_void>(),
        ((capacity as usize) * size_of::<Crossing>()),
    ) as *mut Crossing);
    let ys: *mut f64 = (resize(
        null_mut::<c_void>(),
        ((BAND_LIMIT as usize) * size_of::<f64>()),
    ) as *mut f64);
    let state: *mut bool = (resize(
        null_mut::<c_void>(),
        ((1usize + (count(holes) as usize)) * size_of::<bool>()),
    ) as *mut bool);
    let mut m: i32 = 0;
    let mut rows: i32 = 0;
    let mut area: f64 = -1i32 as f64;
    {
        let mut i: i32 = 0;
        'cycle3: while i <= count(holes) {
            {
                let ring: *mut Json = if i != 0 {
                    at(holes, i - 1)
                } else {
                    null_mut::<Json>()
                };
                let len: i32 = if i != 0 { count(ring) } else { n };
                if len < 3 {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if i != 0 {
                    let mut b: Bounds = zeroed::<Bounds>();
                    {
                        let mut j: i32 = 0;
                        while j < count(ring) {
                            include(&raw mut b, xy(at(ring, j)));
                            j += 1;
                        }
                    }
                    if !b.valid
                        || b.hi.x <= box_.lo.x
                        || b.hi.y <= box_.lo.y
                        || b.lo.x >= box_.hi.x
                        || b.lo.y >= box_.hi.y
                    {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                }
                let mut a: V = if i != 0 {
                    xy(at(ring, len - 1))
                } else {
                    (*q.offset((n - 1) as isize))
                };
                a.y = shear(a);
                {
                    let mut k: i32 = 0;
                    while k < len {
                        {
                            let mut b: V = if i != 0 {
                                xy(at(ring, k))
                            } else {
                                (*q.offset(k as isize))
                            };
                            b.y = shear(b);
                            (*ys.offset({
                                let place = &raw mut rows;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = b.y;
                            if fabs(a.y - b.y) > 1e-10f64 {
                                (*edges.offset({
                                    let place = &raw mut m;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = CutEdge {
                                    a: a,
                                    b: b,
                                    ring: i,
                                };
                            }
                            a = b;
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    'to_done: {
        if rows == n && field0.is_null() {
            break 'to_done;
        }
        {
            let mut i: i32 = 0;
            while i < m {
                {
                    let mut j: i32 = 0;
                    'cycle7: while j < i {
                        {
                            let a: CutEdge = *edges.offset(i as isize);
                            let b: CutEdge = *edges.offset(j as isize);
                            if a.ring == b.ring {
                                {
                                    j += 1;
                                    continue 'cycle7;
                                }
                            }
                            let u: V = sub(a.b, a.a);
                            let d: V = sub(b.b, b.a);
                            let delta: V = sub(b.a, a.a);
                            let det: f64 = cross(u, d);
                            if fabs(det) < 1e-10f64 {
                                {
                                    j += 1;
                                    continue 'cycle7;
                                }
                            }
                            let x: f64 = cross(delta, d) / det;
                            let y: f64 = cross(delta, u) / det;
                            if x > 0.0f64 && x < 1.0f64 && y > 0.0f64 && y < 1.0f64 {
                                if rows == BAND_LIMIT {
                                    break 'to_done;
                                }
                                (*ys.offset({
                                    let place = &raw mut rows;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = a.a.y + x * u.y;
                            }
                        }
                        j += 1;
                    }
                }
                i += 1;
            }
        }
        area = 0.0f64;
        qsort(
            ys as *mut c_void,
            rows as usize,
            size_of::<f64>(),
            by_distance as *mut c_void,
        );
        {
            let mut row: i32 = 1;
            'cycle8: while row < rows {
                {
                    let y0: f64 = *ys.offset((row - 1) as isize);
                    let y1: f64 = *ys.offset(row as isize);
                    let mid: f64 = (y0 + y1) / 2.0f64;
                    if y1 - y0 < 1e-08f64 {
                        {
                            row += 1;
                            continue 'cycle8;
                        }
                    }
                    let mut k: i32 = 0;
                    {
                        let mut i: i32 = 0;
                        'cycle9: while i < m {
                            {
                                let e: CutEdge = *edges.offset(i as isize);
                                if ((e.a.y > mid) as i32) == ((e.b.y > mid) as i32) {
                                    {
                                        i += 1;
                                        continue 'cycle9;
                                    }
                                }
                                (*hits.offset({
                                    let place = &raw mut k;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = Crossing {
                                    mid: x_at(e, mid),
                                    x0: x_at(e, y0),
                                    x1: x_at(e, y1),
                                    ring: e.ring,
                                };
                            }
                            i += 1;
                        }
                    }
                    qsort(
                        hits as *mut c_void,
                        k as usize,
                        size_of::<Crossing>(),
                        by_x as *mut c_void,
                    );
                    memset(
                        state as *mut c_void,
                        0,
                        ((1usize + (count(holes) as usize)) * size_of::<bool>()),
                    );
                    let mut blocked: i32 = 0;
                    let mut left: Crossing = zeroed::<Crossing>();
                    {
                        let mut i: i32 = 0;
                        while i < k {
                            let h: Crossing = *hits.offset(i as isize);
                            let before: bool = (*state.offset(0isize) as i32) != 0 && blocked == 0;
                            if !field0.is_null()
                                && (before as i32) != 0
                                && h.mid - left.mid > 1e-08f64
                            {
                                envelope_strip(s, field0, state, left, h, y0, y1, depth, rgb);
                            }
                            loop {
                                {
                                    let ring: i32 = (*hits.offset({
                                        let place = &raw mut i;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    }
                                        as isize))
                                    .ring;
                                    (*state.offset(ring as isize)) =
                                        !(*state.offset(ring as isize));
                                    if ring != 0 && (field0.is_null() || ring <= (*field0).holes) {
                                        blocked += if (*state.offset(ring as isize) as i32) != 0 {
                                            1
                                        } else {
                                            (-1i32)
                                        };
                                    }
                                }
                                if !(i < k
                                    && fabs((*hits.offset(i as isize)).mid - h.mid) < 1e-08f64)
                                {
                                    break;
                                }
                            }
                            let after: bool = (*state.offset(0isize) as i32) != 0 && blocked == 0;
                            if (!before || !field0.is_null()) && (after as i32) != 0 {
                                left = h;
                            }
                            if (before as i32) != 0 && !after && field0.is_null() {
                                area += (h.mid - left.mid) * (y1 - y0);
                                if !s.is_null() {
                                    emit_strip(s, top, depth, roof, rgb, under, left, h, y0, y1);
                                }
                            }
                        }
                    }
                }
                row += 1;
            }
        }
    }
    free(state as *mut c_void);
    free(edges as *mut c_void);
    free(hits as *mut c_void);
    free(ys as *mut c_void);
    return area;
}

unsafe fn cut_sheet(
    s: *mut Scene,
    q: *mut V,
    n: i32,
    top: f64,
    depth: f64,
    roof: *mut Json,
    rgb: u32,
    holes: *mut Json,
) -> f64 {
    return sweep_sheet(
        s,
        q,
        n,
        top,
        depth,
        roof,
        rgb,
        holes,
        null_mut::<Envelope>(),
    );
}

unsafe fn surface(
    s: *mut Scene,
    q: *mut V,
    n: i32,
    top: f64,
    depth: f64,
    roof: *mut Json,
    rgb: u32,
    holes: *mut Json,
) {
    let previous: bool = (*s).section_solid;
    (*s).cut_index += 1;
    (*s).section_solid = depth > 0.001f64;
    if cut_sheet(s, q, n, top, depth, roof, rgb, holes) < 0.0f64 {
        slab(s, q, n, top, depth, roof, rgb);
    }
    (*s).section_solid = previous;
}

#[no_mangle]
pub unsafe extern "C" fn sheet_area(ring: *mut Json, cuts: *mut Json) -> f64 {
    let n: i32 = count(ring);
    if n < 3 || n > 8192 {
        return 0.0f64;
    }
    let q: *mut V = (resize(null_mut::<c_void>(), (size_of::<V>() * (n as usize))) as *mut V);
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            (*q.offset(i as isize)) = xy(at(ring, i));
            i += 1;
        }
    }
    let mut value: f64 = cut_sheet(
        null_mut::<Scene>(),
        q,
        n,
        0.0f64,
        0.0f64,
        null_mut::<Json>(),
        0u32,
        cuts,
    );
    if value < 0.0f64 {
        value = fabs(ring_area(q, n));
    }
    free(q as *mut c_void);
    return value;
}

#[no_mangle]
pub unsafe extern "C" fn roof_footprint_area(r: *mut Json) -> f64 {
    let outline: *mut Json = get(r, c"outline".as_ptr().cast_mut());
    let n: i32 = count(outline);
    let q: *mut V = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V>())) as *mut V);
    let mut area: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(outline) {
            (*q.offset(i as isize)) = xy(at(outline, i));
            i += 1;
        }
    }
    let cut: f64 = cut_sheet(
        null_mut::<Scene>(),
        q,
        n,
        0.0f64,
        0.0f64,
        null_mut::<Json>(),
        0u32,
        roof_openings(r),
    );
    if cut < 0.0f64 {
        {
            let mut i: i32 = 0;
            while i < n {
                area += cross(*q.offset(i as isize), *q.offset(((i + 1) % n) as isize));
                i += 1;
            }
        }
    }
    free(q as *mut c_void);
    return if cut >= 0.0f64 {
        cut
    } else {
        (fabs(area) * 0.5f64)
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct StairModel {
    pub s: *mut Scene,
    pub o: *mut Json,
    pub wood: u32,
    pub side: u32,
    pub trim: u32,
    pub carpet: u32,
    pub base: f64,
}
unsafe fn tapered_beam(
    s: *mut Scene,
    a: V,
    b: V,
    from: f64,
    to: f64,
    w: f64,
    ha: f64,
    hb: f64,
    rgb: u32,
) {
    if dist(a, b) < 1e-05f64 || fmax(ha, hb) < 1e-05f64 {
        return;
    }
    if (*s).section_solid {
        (*s).cut_index += 1;
    }
    let offset: V = mul(perp(unit(sub(b, a))), w / 2.0f64);
    let mut upper: [V3; 4] = [
        xyz(add(a, offset), from),
        xyz(sub(a, offset), from),
        xyz(sub(b, offset), to),
        xyz(add(b, offset), to),
    ];
    let mut lower: [V3; 4] = [zeroed::<V3>(); 4];
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                (*(&raw mut lower as *mut V3).offset(i as isize)) =
                    *(&raw mut upper as *mut V3).offset(i as isize);
                (*(&raw mut lower as *mut V3).offset(i as isize)).y -=
                    fmax(0.0f64, if i < 2 { ha } else { hb });
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let j: i32 = (i + 1) % 4;
                quad(
                    s,
                    *(&raw mut upper as *mut V3).offset(i as isize),
                    *(&raw mut upper as *mut V3).offset(j as isize),
                    *(&raw mut lower as *mut V3).offset(j as isize),
                    *(&raw mut lower as *mut V3).offset(i as isize),
                    rgb,
                );
            }
            i += 1;
        }
    }
    quad(
        s,
        *(&raw mut upper as *mut V3).offset(0isize),
        *(&raw mut upper as *mut V3).offset(1isize),
        *(&raw mut upper as *mut V3).offset(2isize),
        *(&raw mut upper as *mut V3).offset(3isize),
        rgb,
    );
    quad(
        s,
        *(&raw mut lower as *mut V3).offset(3isize),
        *(&raw mut lower as *mut V3).offset(2isize),
        *(&raw mut lower as *mut V3).offset(1isize),
        *(&raw mut lower as *mut V3).offset(0isize),
        rgb,
    );
}

unsafe fn pitched_beam(s: *mut Scene, a: V, b: V, from: f64, to: f64, w: f64, h: f64, rgb: u32) {
    tapered_beam(s, a, b, from, to, w, h, h, rgb);
}

unsafe fn lower_rail(r: RailRun, t: f64) -> f64 {
    return if (r.follows as i32) != 0 {
        (r.lower_a + (r.lower_b - r.lower_a) * t)
    } else {
        (-(1e+300f64 as f32) as f64)
    };
}

unsafe fn rail_crossbar(s: *mut Scene, r: RailRun, above: f64, width: f64, height: f64, rgb: u32) {
    let mut a: V = r.a;
    let mut b: V = r.b;
    if r.follows {
        let low: f64 = (r.za + above) - height;
        if fmin(r.lower_a, r.lower_b) >= low {
            return;
        }
        if fmax(r.lower_a, r.lower_b) > low {
            let mid: V = add(
                a,
                mul(sub(b, a), (low - r.lower_a) / (r.lower_b - r.lower_a)),
            );
            if r.lower_a > low {
                a = mid;
            } else {
                b = mid;
            }
        }
    }
    pitched_beam(s, a, b, r.za + above, r.zb + above, width, height, rgb);
}

unsafe fn rail_panel(
    s: *mut Scene,
    r: RailRun,
    mut a: f64,
    b: f64,
    top: f64,
    bottom: f64,
    width: f64,
    rgb: u32,
) {
    let d: V = sub(r.b, r.a);
    let dz: f64 = r.zb - r.za;
    if (r.follows as i32) != 0 && fabs(r.lower_b - r.lower_a) > 0.0001f64 {
        let mid: f64 = ((r.za + bottom) - r.lower_a) / (r.lower_b - r.lower_a);
        if mid > a + 1e-06f64 && mid < b - 1e-06f64 {
            rail_panel(s, r, a, mid, top, bottom, width, rgb);
            a = mid;
        }
    }
    let ha: f64 = top + r.za + dz * a;
    let hb: f64 = top + r.za + dz * b;
    tapered_beam(
        s,
        add(r.a, mul(d, a)),
        add(r.a, mul(d, b)),
        ha,
        hb,
        width,
        ha - fmax(bottom + r.za + dz * a, lower_rail(r, a)),
        hb - fmax(bottom + r.za + dz * b, lower_rail(r, b)),
        rgb,
    );
}

#[no_mangle]
pub unsafe extern "C" fn deck_rail_material(o: *mut Json, style: *mut i8) -> *mut i8 {
    if (*text(o, c"railingMaterial".as_ptr().cast_mut())) != 0 {
        return text(o, c"railingMaterial".as_ptr().cast_mut());
    }
    let dark: bool = strcmp(style, c"metal".as_ptr().cast_mut()) == 0
        || strcmp(style, c"glass".as_ptr().cast_mut()) == 0
        || strcmp(style, c"cable".as_ptr().cast_mut()) == 0;
    return if (dark as i32) != 0
        && !is(o, c"kind".as_ptr().cast_mut(), c"porch".as_ptr().cast_mut())
    {
        c"metal-black".as_ptr().cast_mut()
    } else {
        c"trim-white".as_ptr().cast_mut()
    };
}

unsafe fn deck_infill(
    s: *mut Scene,
    o: *mut Json,
    a: V,
    b: V,
    base: f64,
    top: f64,
    style: *mut i8,
) {
    let len: f64 = dist(a, b);
    if len < 1.0f64 || top - base <= 6.5f64 {
        return;
    }
    let u: V = unit(sub(b, a));
    if strcmp(style, c"glass".as_ptr().cast_mut()) == 0 {
        let mut pane: Scene = *s;
        if !(*s).glass.is_null() {
            pane.triangle = (*s).glass;
        }
        beam(
            &raw mut pane,
            add(a, mul(u, 0.5f64)),
            sub(b, mul(u, 0.5f64)),
            0.5f64,
            base + 4.0f64,
            top - 2.5f64,
            plan_color(
                (*s).lib,
                (*s).plan,
                c"glass-clear".as_ptr().cast_mut(),
                11521498u32,
            ),
        );
        return;
    }
    if strcmp(style, c"cable".as_ptr().cast_mut()) == 0 {
        let steel: u32 = plan_color(
            (*s).lib,
            (*s).plan,
            c"metal-stainless".as_ptr().cast_mut(),
            13225166u32,
        );
        {
            let mut i: i32 = 0;
            'cycle1: while i < 100 {
                {
                    let z: f64 = base + 7.5f64 + ((3 * i) as f64);
                    if z >= top - 3.0f64 {
                        break 'cycle1;
                    }
                    beam(s, a, b, 0.25f64, z, z + 0.25f64, steel);
                }
                i += 1;
            }
        }
        return;
    }
    let metal: bool = strcmp(style, c"metal".as_ptr().cast_mut()) == 0;
    let paint: u32 = surface_finish(
        s,
        o,
        c"balusters".as_ptr().cast_mut(),
        if (metal as i32) != 0 {
            c"metal-black".as_ptr().cast_mut()
        } else {
            deck_rail_material(o, style)
        },
        15986919u32,
    );
    if strcmp(style, c"horizontal".as_ptr().cast_mut()) == 0 {
        {
            let mut i: i32 = 0;
            'cycle2: while i < 60 {
                {
                    let z: f64 = base + 6.5f64 + ((5 * i) as f64);
                    if z + 3.5f64 >= top - 2.0f64 {
                        break 'cycle2;
                    }
                    beam(s, a, b, 0.75f64, z, z + 3.5f64, paint);
                }
                i += 1;
            }
        }
        return;
    }
    let size: f64 = if (metal as i32) != 0 { 0.75f64 } else { 1.5f64 };
    let n: i32 = clamp(
        round(len / (if (metal as i32) != 0 { 4.5f64 } else { 5.5f64 })) - 1.0f64,
        1.0f64,
        4096.0f64,
    ) as i32;
    {
        let mut i: i32 = 1;
        while i <= n {
            {
                let c: V = add(a, mul(u, (len * (i as f64)) / ((n + 1) as f64)));
                beam(
                    s,
                    sub(c, mul(u, size * 0.5f64)),
                    add(c, mul(u, size * 0.5f64)),
                    size,
                    base + 5.0f64,
                    top - 1.5f64,
                    paint,
                );
            }
            i += 1;
        }
    }
}

unsafe fn deck_rail_model(s: *mut Scene, r: RailRun) {
    let len: f64 = dist(r.a, r.b);
    let height: f64 = clamp(r.height, 1.0f64, 300.0f64);
    let stairs: bool = r.step > 0.001f64;
    if len < 0.05f64 {
        return;
    }
    let o: *mut Json = r.owner;
    let u: V = unit(sub(r.b, r.a));
    let material: *mut i8 = deck_rail_material(o, r.style);
    let frame: u32 = surface_finish(s, o, c"railing".as_ptr().cast_mut(), material, 15986919u32);
    let spans: i32 = if r.columns != 0 {
        (r.columns - 1)
    } else {
        (r.posts + 1)
    };
    let size: f64 = if r.columns != 0 { 5.5f64 } else { 3.5f64 };
    pitched_beam(
        s,
        r.a,
        r.b,
        r.za + height,
        r.zb + height,
        if (stairs as i32) != 0 { 3.5f64 } else { 5.5f64 },
        1.5f64,
        frame,
    );
    if !stairs && !(strcmp(r.style, c"glass".as_ptr().cast_mut()) == 0) {
        beam(s, r.a, r.b, 3.5f64, r.za + 3.5f64, r.za + 5.0f64, frame);
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i <= spans {
            {
                let p: V = add(r.a, mul(u, (len * (i as f64)) / (spans as f64)));
                if !stairs && i < spans {
                    deck_infill(
                        s,
                        o,
                        add(p, mul(u, size * 0.5f64)),
                        add(p, mul(u, len / (spans as f64) - size * 0.5f64)),
                        r.za,
                        r.za + height,
                        r.style,
                    );
                }
                if r.columns != 0 || (i == 0 && !r.start) || (i == spans && !r.end) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let base: f64 = if i == spans { r.zb } else { r.za };
                beam(
                    s,
                    sub(p, mul(u, size * 0.5f64)),
                    add(p, mul(u, size * 0.5f64)),
                    size,
                    base - 0.5f64,
                    base + height + 1.0f64,
                    frame,
                );
            }
            i += 1;
        }
    }
    let metal: bool = strcmp(r.style, c"metal".as_ptr().cast_mut()) == 0;
    if !stairs || (!metal && !(strcmp(r.style, c"balusters".as_ptr().cast_mut()) == 0)) {
        return;
    }
    let paint: u32 = surface_finish(
        s,
        o,
        c"balusters".as_ptr().cast_mut(),
        if (metal as i32) != 0 {
            c"metal-black".as_ptr().cast_mut()
        } else {
            material
        },
        15986919u32,
    );
    let width: f64 = if (metal as i32) != 0 { 0.75f64 } else { 1.5f64 };
    let n: i32 = clamp(
        round(len / (if (metal as i32) != 0 { 4.5f64 } else { 5.5f64 })) - 1.0f64,
        1.0f64,
        4096.0f64,
    ) as i32;
    {
        let mut i: i32 = 1;
        'cycle2: while i <= n {
            {
                let t: f64 = (i as f64) / ((n + 1) as f64);
                let d: f64 = t * len - 2.25f64;
                if d < 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let c: V = add(r.a, mul(u, len * t));
                let base: f64 = fmax(r.zb, r.za - (floor(d / 11.0f64) + 1.0f64) * r.step);
                let top: f64 = (r.za + height + (r.zb - r.za) * t) - 1.5f64;
                if top > base + 2.0f64 {
                    beam(
                        s,
                        sub(c, mul(u, width * 0.5f64)),
                        add(c, mul(u, width * 0.5f64)),
                        width,
                        base,
                        top,
                        paint,
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn rail_model(s: *mut Scene, r: RailRun) {
    let o: *mut Json = r.owner;
    if (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"deck-railing".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(o, c"kind".as_ptr().cast_mut(), c"deck".as_ptr().cast_mut()) as i32) != 0
        || (is(o, c"kind".as_ptr().cast_mut(), c"porch".as_ptr().cast_mut()) as i32) != 0
    {
        deck_rail_model(s, r);
        return;
    }
    let glass: bool = strcmp(r.style, c"glass".as_ptr().cast_mut()) == 0;
    let solid: bool = strcmp(r.style, c"solid".as_ptr().cast_mut()) == 0 && !r.wall;
    let cable: bool = strcmp(r.style, c"cable".as_ptr().cast_mut()) == 0;
    let spiral: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    );
    let h: f64 = clamp(r.height, 1.0f64, 300.0f64);
    let w: f64 = clamp(
        number(o, c"handrailWidth".as_ptr().cast_mut(), 2.5f64),
        0.5f64,
        24.0f64,
    );
    let depth: f64 = clamp(
        number(o, c"handrailHeight".as_ptr().cast_mut(), 1.75f64),
        0.5f64,
        h,
    );
    let post: f64 = rail_post_width(o);
    let picket: f64 = clamp(
        number(o, c"balusterWidth".as_ptr().cast_mut(), 1.25f64),
        0.25f64,
        10.0f64,
    );
    let angle: f64 = atan2(r.b.y - r.a.y, r.b.x - r.a.x);
    let len: f64 = dist(r.a, r.b);
    let paint: u32 = (if (spiral as i32) != 0 {
        2434341
    } else {
        16118763
    }) as u32;
    let hand: u32 = finish(s, o, c"rail".as_ptr().cast_mut(), 12093530u32);
    let baluster: u32 = finish(
        s,
        o,
        c"baluster".as_ptr().cast_mut(),
        if (cable as i32) != 0 {
            13225166u32
        } else {
            paint
        },
    );
    let posts: u32 = finish(s, o, c"newel".as_ptr().cast_mut(), paint);
    let panel: u32 = finish(
        s,
        o,
        c"panel".as_ptr().cast_mut(),
        if (glass as i32) != 0 {
            11521498u32
        } else {
            finish(s, o, c"left".as_ptr().cast_mut(), paint)
        },
    );
    if solid {
        let width: f64 = clamp(
            number(o, c"thickness".as_ptr().cast_mut(), 4.5f64),
            1.0f64,
            48.0f64,
        );
        rail_panel(
            s,
            r,
            0.0f64,
            1.0f64,
            h - 1.5f64,
            (if r.step > 0.0f64 { (-10i32) } else { 0 }) as f64,
            width,
            panel,
        );
        pitched_beam(
            s,
            r.a,
            r.b,
            r.za + h,
            r.zb + h,
            width + 1.5f64,
            1.5f64,
            hand,
        );
        return;
    }
    pitched_beam(s, r.a, r.b, r.za + h, r.zb + h, w, depth, hand);
    if r.wall {
        return;
    }
    let low: f64 = (if (((r.guard as i32) != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        ) as i32)
            != 0)
        && fabs(r.za - r.zb) < 0.001f64)
    {
        3.5f64
    } else {
        0.0f64
    });
    if low != 0.0 {
        rail_crossbar(s, r, low, 2.5f64, 1.5f64, hand);
    }
    let d: V = sub(r.b, r.a);
    let dz: f64 = r.zb - r.za;
    {
        let mut j: i32 = 0;
        'cycle1: while j <= r.posts + 1 {
            {
                let t: f64 = (j as f64) / ((r.posts + 1) as f64);
                let bottom: f64 = r.za + dz * t;
                if ((glass as i32) != 0 && j < r.posts + 1) {
                    let gap: f64 = (post * 0.5f64 + 0.25f64) / len;
                    let a: f64 = t + gap;
                    let b: f64 = (t + 1.0f64 / ((r.posts + 1) as f64)) - gap;
                    if b > a {
                        let mut front: Scene = *s;
                        if !(*s).glass.is_null() {
                            front.triangle = (*s).glass;
                        }
                        rail_panel(
                            &raw mut front,
                            r,
                            a,
                            b,
                            h - depth - 1.0f64,
                            fmax(low, 2.0f64) + 1.0f64,
                            0.5f64,
                            panel,
                        );
                    }
                }
                if (j == 0 && !r.start) || (j == r.posts + 1 && !r.end) {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                footprint(add(r.a, mul(d, t)), angle, post, post, &raw mut q as *mut V);
                let foot: f64 = fmax(
                    bottom - (if j == 0 { r.step } else { 0.0f64 }),
                    lower_rail(r, t),
                );
                if foot < bottom + h {
                    block(
                        s,
                        &raw mut q as *mut V,
                        foot,
                        bottom + h + 3.0f64,
                        posts,
                        posts,
                    );
                }
            }
            j += 1;
        }
    }
    if (cable as i32) != 0
        || strcmp(r.style, c"middle".as_ptr().cast_mut()) == 0
        || strcmp(r.style, c"horizontal".as_ptr().cast_mut()) == 0
    {
        let start: f64 = fmax(low, 2.0f64);
        let span: f64 = h - depth - start;
        let n: i32 = if (cable as i32) != 0 {
            (clamp(floor(span / 3.0f64), 2.0f64, 32.0f64) as i32)
        } else {
            (if strcmp(r.style, c"middle".as_ptr().cast_mut()) == 0 {
                1
            } else {
                4
            })
        };
        let width: f64 = if (cable as i32) != 0 {
            0.25f64
        } else {
            fmax(0.5f64, w - 1.0f64)
        };
        {
            let mut i: i32 = 1;
            while i <= n {
                {
                    let ref_: f64 = start + (span * (i as f64)) / ((n + 1) as f64) + width * 0.5f64;
                    rail_crossbar(
                        s,
                        r,
                        ref_,
                        width,
                        width,
                        if (cable as i32) != 0 { baluster } else { hand },
                    );
                }
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < r.pickets {
            {
                let t: f64 = ((i as f64) + 0.5f64) / (r.pickets as f64);
                let z: f64 = r.za + dz * t;
                let mut base: f64 = z + low;
                let nearest: i32 = round(t * ((r.posts + 1) as f64)) as i32;
                let paired: bool = (if nearest == 0 {
                    (r.start as i32)
                } else {
                    (if nearest == r.posts + 1 {
                        (r.end as i32)
                    } else {
                        1
                    })
                }) != 0;
                if ((paired as i32) != 0
                    && fabs(t - (nearest as f64) / ((r.posts + 1) as f64)) * len
                        < post * 0.5f64 + picket * 0.5f64)
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if r.step > 0.001f64 {
                    base = r.za + r.step * floor((t * dz) / r.step);
                }
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                footprint(
                    add(r.a, mul(d, t)),
                    angle,
                    picket,
                    picket,
                    &raw mut q as *mut V,
                );
                base = fmax(base, lower_rail(r, t));
                if base < (z + h) - depth {
                    block(
                        s,
                        &raw mut q as *mut V,
                        base,
                        (z + h) - depth,
                        baluster,
                        baluster,
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn render_rails(s: *mut Scene, rails: *mut RailList) {
    let before: bool = (*s).section_solid;
    (*s).section_solid = true;
    {
        let mut i: i32 = 0;
        while i < (*rails).n {
            {
                let r: RailRun = *(*rails).runs.offset(i as isize);
                if !r.guard
                    || (object_visible((*s).plan, r.owner, c"stairs".as_ptr().cast_mut(), true)
                        as i32)
                        != 0
                {
                    rail_model(s, r);
                }
            }
            i += 1;
        }
    }
    free((*rails).runs as *mut c_void);
    (*rails) = zeroed::<RailList>();
    (*s).section_solid = before;
}

unsafe fn step_nose(
    s: *mut Scene,
    a: V,
    b: V,
    travel0: V,
    z: f64,
    thick: f64,
    nose: f64,
    wood: u32,
) {
    if nose <= 0.01f64 {
        return;
    }
    let offset: V = mul(travel0, -nose);
    let mut q: [V; 4] = [a, b, add(b, offset), add(a, offset)];
    block(s, &raw mut q as *mut V, z - thick, z, wood, wood);
}

unsafe extern "C" fn stair_piece(ctx: *mut c_void, t: *mut Tread) {
    let m: *mut StairModel = ctx as *mut StairModel;
    let o: *mut Json = (*m).o;
    let s: *mut Scene = (*m).s;
    let spiral: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    );
    let solid: bool = !flag(o, c"openRisers".as_ptr().cast_mut());
    let closed: bool = !option(o, c"openUnderneath".as_ptr().cast_mut(), true);
    let z: f64 = (*t).top;
    let h: f64 = (*t).step;
    let thick: f64 = clamp(
        number(o, c"treadThickness".as_ptr().cast_mut(), 1.0f64),
        0.125f64,
        8.0f64,
    );
    let w: f64 = num(o, c"width".as_ptr().cast_mut());
    let nose: f64 = clamp(num(o, c"nosing".as_ptr().cast_mut()), 0.0f64, 3.0f64);
    let runner: f64 = clamp(num(o, c"runnerWidth".as_ptr().cast_mut()), 0.0f64, w);
    let a: V = mul(
        add(
            *(&raw mut (*t).front as *mut V).offset(0isize),
            *(&raw mut (*t).front as *mut V).offset(1isize),
        ),
        0.5f64,
    );
    let b: V = mul(
        add(
            *(&raw mut (*t).back as *mut V).offset(0isize),
            *(&raw mut (*t).back as *mut V).offset(1isize),
        ),
        0.5f64,
    );
    let axis: V = unit(sub(b, a));
    let across: V = unit(sub(
        *(&raw mut (*t).front as *mut V).offset(1isize),
        *(&raw mut (*t).front as *mut V).offset(0isize),
    ));
    if (*t).ramp {
        pitched_beam(s, a, b, z - h, z, w, 4.0f64, (*m).wood);
    } else {
        slab(
            s,
            (*t).points,
            (*t).count,
            z,
            if ((*t).landing as i32) != 0 {
                6.0f64
            } else {
                thick
            },
            null_mut::<Json>(),
            (*m).wood,
        );
        if !(*t).landing {
            step_nose(
                s,
                *(&raw mut (*t).front as *mut V).offset(0isize),
                *(&raw mut (*t).front as *mut V).offset(1isize),
                axis,
                z,
                thick,
                nose,
                (*m).wood,
            );
            if solid {
                beam(
                    s,
                    *(&raw mut (*t).front as *mut V).offset(0isize),
                    *(&raw mut (*t).front as *mut V).offset(1isize),
                    0.75f64,
                    z - h,
                    z - thick,
                    (*m).side,
                );
            }
            if ((*t).last as i32) != 0 || ((*t).last_step as i32) != 0 {
                if !(*t).last || (option(o, c"nosingAtTop".as_ptr().cast_mut(), true) as i32) != 0 {
                    step_nose(
                        s,
                        *(&raw mut (*t).back as *mut V).offset(0isize),
                        *(&raw mut (*t).back as *mut V).offset(1isize),
                        axis,
                        z + h,
                        thick,
                        nose,
                        (*m).wood,
                    );
                }
                if (solid as i32) != 0
                    && (!(*t).last
                        || (option(o, c"riserAtTop".as_ptr().cast_mut(), true) as i32) != 0)
                {
                    beam(
                        s,
                        *(&raw mut (*t).back as *mut V).offset(0isize),
                        *(&raw mut (*t).back as *mut V).offset(1isize),
                        0.75f64,
                        z,
                        (z + h) - thick,
                        (*m).side,
                    );
                }
            }
        }
        if (solid as i32) != 0 && runner > 0.01f64 && !spiral {
            if (*t).landing {
                let mut inset: [V; 32] = [zeroed::<V>(); 32];
                if ((*t).count <= ((size_of::<[V; 32]>() / size_of::<V>()) as i32)
                    && (offset_ring(
                        (*t).points,
                        (*t).count,
                        fmax(0.0f64, (w - runner) * 0.5f64),
                        &raw mut inset as *mut V,
                    ) as i32)
                        != 0)
                {
                    slab(
                        s,
                        &raw mut inset as *mut V,
                        (*t).count,
                        z + 0.25f64,
                        0.25f64,
                        null_mut::<Json>(),
                        (*m).carpet,
                    );
                }
            } else {
                let shift: V = mul(axis, -nose);
                let mut center: V =
                    if (option(o, c"runnerTucked".as_ptr().cast_mut(), true) as i32) != 0 {
                        a
                    } else {
                        add(a, shift)
                    };
                beam(s, add(a, shift), b, runner, z, z + 0.25f64, (*m).carpet);
                let side: V = mul(across, runner * 0.5f64);
                center = sub(center, mul(axis, 0.5f64));
                beam(
                    s,
                    sub(center, side),
                    add(center, side),
                    0.25f64,
                    z - h,
                    z + 0.25f64,
                    (*m).carpet,
                );
            }
        }
    }
    if spiral {
        return;
    }
    if (*t).landing {
        if is(
            o,
            c"type".as_ptr().cast_mut(),
            c"landing".as_ptr().cast_mut(),
        ) {
            {
                let mut i: i32 = 0;
                while i < (*t).count {
                    {
                        let mut q: [V; 4] = [zeroed::<V>(); 4];
                        footprint(
                            add(
                                *(*t).points.offset(i as isize),
                                mul(unit(sub(xy(o), *(*t).points.offset(i as isize))), 3.0f64),
                            ),
                            num(o, c"rotation".as_ptr().cast_mut()),
                            3.5f64,
                            3.5f64,
                            &raw mut q as *mut V,
                        );
                        block(
                            s,
                            &raw mut q as *mut V,
                            (*m).base,
                            z - 6.0f64,
                            (*m).trim,
                            (*m).trim,
                        );
                    }
                    i += 1;
                }
            }
        }
        if closed {
            {
                let mut i: i32 = 0;
                while i < (*t).count {
                    beam(
                        s,
                        *(*t).points.offset(i as isize),
                        *(*t).points.offset(((i + 1) % (*t).count) as isize),
                        1.0f64,
                        (*m).base,
                        z - 6.0f64,
                        (*m).trim,
                    );
                    i += 1;
                }
            }
        }
        return;
    }
    let center: bool = (*t).flight != 0
        && (is(
            o,
            c"stringers".as_ptr().cast_mut(),
            c"center".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let above: f64 = number(o, c"stringerAbove".as_ptr().cast_mut(), 2.0f64);
    let below: f64 = number(o, c"stringerBelow".as_ptr().cast_mut(), 11.0f64);
    if center {
        pitched_beam(s, a, b, z - h - thick, z - thick, 3.5f64, below, (*m).trim);
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < 2 {
            {
                let mut start: V = *(&raw mut (*t).front as *mut V).offset(i as isize);
                let mut end: V = *(&raw mut (*t).back as *mut V).offset(i as isize);
                if dist(start, end) < 0.01f64 {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let inward: V = mul(across, (if i != 0 { (-1i32) } else { 1 }) as f64);
                let departure: f64 = if ((*t).ramp as i32) != 0 { (z - h) } else { z };
                let arrival: f64 = departure + h;
                if !center {
                    if (is(
                        o,
                        c"stringers".as_ptr().cast_mut(),
                        c"open".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        && (*t).flight != 0
                    {
                        let x: V = add(start, inward);
                        let y: V = add(end, inward);
                        quad(
                            s,
                            xyz(x, z - thick),
                            xyz(y, z - thick),
                            xyz(y, z - thick - fmax(2.0f64, below - h)),
                            xyz(x, z - thick - below),
                            (*m).trim,
                        );
                        pitched_beam(
                            s,
                            x,
                            y,
                            z - thick - h,
                            z - thick,
                            1.5f64,
                            fmax(2.0f64, below - h),
                            (*m).trim,
                        );
                        beam(s, x, y, 1.5f64, z - h - thick, z - thick, (*m).trim);
                    } else {
                        pitched_beam(
                            s,
                            start,
                            end,
                            departure + above,
                            arrival + above,
                            1.5f64,
                            above + below,
                            (*m).trim,
                        );
                    }
                }
                if closed {
                    let inset: V = mul(inward, num(o, c"skirtInset".as_ptr().cast_mut()));
                    start = add(start, inset);
                    end = add(end, inset);
                    quad(
                        s,
                        xyz(start, (*m).base),
                        xyz(end, (*m).base),
                        xyz(end, arrival - thick),
                        xyz(start, departure - thick),
                        (*m).trim,
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn deck_gate(s: *mut Scene, owner: *mut Json, part: *mut DeckPart, frame: u32) {
    let mut hinge: [V; 2] = [zeroed::<V>(); 2];
    let mut latch: [V; 2] = [zeroed::<V>(); 2];
    let n: i32 = gate_leaves(part, &raw mut hinge as *mut V, &raw mut latch as *mut V);
    let style: *mut i8 = text(
        get(owner, c"deckRail".as_ptr().cast_mut()),
        c"style".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: V = *(&raw mut hinge as *mut V).offset(i as isize);
                let b: V = *(&raw mut latch as *mut V).offset(i as isize);
                let u: V = unit(sub(b, a));
                let top: f64 = (*part).z;
                let base: f64 = top - (*part).depth;
                let left: V = add(a, mul(u, 3.5f64));
                let right: V = sub(b, mul(u, 3.5f64));
                beam(s, a, left, 3.5f64, base, top, frame);
                beam(s, b, right, 3.5f64, base, top, frame);
                beam(s, left, right, 3.5f64, top - 3.5f64, top, frame);
                beam(s, left, right, 3.5f64, base, base + 3.5f64, frame);
                pitched_beam(
                    s,
                    left,
                    right,
                    base + 5.5f64,
                    top - 3.5f64,
                    3.5f64,
                    3.0f64,
                    frame,
                );
                deck_infill(
                    s,
                    owner,
                    left,
                    right,
                    base,
                    top,
                    if strcmp(style, c"glass".as_ptr().cast_mut()) == 0 {
                        c"balusters".as_ptr().cast_mut()
                    } else {
                        style
                    },
                );
                beam(
                    s,
                    sub(b, mul(u, 2.75f64)),
                    sub(b, mul(u, 1.25f64)),
                    4.25f64,
                    top - 9.0f64,
                    top - 6.0f64,
                    3420979u32,
                );
            }
            i += 1;
        }
    }
}

// A stringer has a sloping lower edge and level seats under the treads.
// Clip the body at grade so the foot rests on the landing.

unsafe fn deck_stringer(s: *mut Scene, part: *mut DeckPart, grade: f64, wood: u32) {
    let q: *mut V = &raw mut (*part).q as *mut V;
    let a: V = mul(add(*q.offset(0isize), *q.offset(3isize)), 0.5f64);
    let b: V = mul(add(*q.offset(1isize), *q.offset(2isize)), 0.5f64);
    let u: V = unit(sub(b, a));
    let n: i32 = clamp(round((*part).length / 11.0f64), 1.0f64, 512.0f64) as i32;
    let rise: f64 = (-(*part).slope) / (n as f64);
    let h: f64 = (*part).z - grade;
    if rise <= 0.01f64 || h <= 0.0f64 {
        return;
    }
    let len: f64 = (h * 11.0f64) / rise;
    let low: f64 = fmax(0.0f64, ((h - (*part).depth) * 11.0f64) / rise);
    let mid: V = add(a, mul(u, low));
    let end: V = add(a, mul(u, len));
    let depth: f64 = fmin((*part).depth, h);
    pitched_beam(s, a, mid, (*part).z, grade + depth, 1.5f64, depth, wood);
    tapered_beam(
        s,
        mid,
        end,
        grade + depth,
        grade,
        1.5f64,
        depth,
        0.0f64,
        wood,
    );
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let top: f64 = (*part).z - (i as f64) * rise;
                let start: V = add(a, mul(u, (11 * i) as f64));
                tapered_beam(
                    s,
                    start,
                    add(start, mul(u, 11.0f64)),
                    top,
                    top,
                    1.5f64,
                    0.0f64,
                    rise,
                    wood,
                );
            }
            i += 1;
        }
    }
}

unsafe fn deck_model(s: *mut Scene, mut d: Deck) {
    let before: bool = (*s).section_solid;
    (*s).section_solid = true;
    let wood: u32 = surface_finish(
        s,
        d.owner,
        c"framing".as_ptr().cast_mut(),
        c"lumber-treated".as_ptr().cast_mut(),
        12031080u32,
    );
    let trim: u32 = surface_finish(
        s,
        d.owner,
        c"trim".as_ptr().cast_mut(),
        c"trim-white".as_ptr().cast_mut(),
        16052712u32,
    );
    let surface0: u32 = if !d.surface_slot.is_null() {
        surface_finish(
            s,
            d.owner,
            d.surface_slot,
            d.material,
            (if (d.slab as i32) != 0 {
                11973549
            } else {
                11964002
            }) as u32,
        )
    } else {
        trim
    };
    let concrete: u32 = if (d.slab as i32) != 0 && !d.patio {
        surface_finish(
            s,
            d.owner,
            c"slab".as_ptr().cast_mut(),
            c"concrete".as_ptr().cast_mut(),
            11315615u32,
        )
    } else {
        plan_color(
            (*s).lib,
            (*s).plan,
            c"concrete".as_ptr().cast_mut(),
            11315615u32,
        )
    };
    if (d.slab as i32) != 0 && d.n >= 3 && !(*s).framing {
        if !d.patio {
            slab(
                s,
                d.outline,
                d.n,
                d.top - 0.5f64,
                d.thickness - 0.5f64,
                null_mut::<Json>(),
                concrete,
            );
        }
        slab(
            s,
            d.outline,
            d.n,
            d.top,
            if (d.patio as i32) != 0 {
                d.thickness
            } else {
                0.5f64
            },
            null_mut::<Json>(),
            surface0,
        );
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < d.used {
            {
                let part: *mut DeckPart = d.parts.offset(i as isize);
                let q: *mut V = &raw mut (*part).q as *mut V;
                let top: f64 = (*part).z;
                let depth: f64 = (*part).depth;
                if (*part).type_ == DK_JOINT || depth <= 0.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut rgb: u32 = wood;
                'cases2: {
                    match (*part).type_ {
                        DK_PLANK | DK_BORDER | DK_STEP => {
                            if (*s).framing {
                                {
                                    i += 1;
                                    continue 'cycle1;
                                }
                            }
                            rgb = surface0;
                        }
                        DK_STEP_BLOCK | DK_PAD => {
                            if (*s).framing {
                                {
                                    i += 1;
                                    continue 'cycle1;
                                }
                            }
                            rgb = concrete;
                        }
                        DK_STRINGER => {
                            deck_stringer(s, part, d.grade, wood);
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        DK_RIM => {
                            if !(*s).framing {
                                let off: V =
                                    mul(unit(sub(*q.offset(0isize), *q.offset(3isize))), 0.375f64);
                                beam(
                                    s,
                                    add(*q.offset(0isize), off),
                                    add(*q.offset(1isize), off),
                                    0.75f64,
                                    top - depth - 0.5f64,
                                    top,
                                    surface_finish(
                                        s,
                                        d.owner,
                                        c"fascia".as_ptr().cast_mut(),
                                        d.material,
                                        surface0,
                                    ),
                                );
                            }
                        }
                        DK_GATE => {
                            if !(*s).framing {
                                deck_gate(
                                    s,
                                    d.owner,
                                    part,
                                    surface_finish(
                                        s,
                                        d.owner,
                                        c"railing".as_ptr().cast_mut(),
                                        deck_rail_material(
                                            d.owner,
                                            text(
                                                get(d.owner, c"deckRail".as_ptr().cast_mut()),
                                                c"style".as_ptr().cast_mut(),
                                            ),
                                        ),
                                        trim,
                                    ),
                                );
                            }
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        DK_SKIRT => {
                            if (*s).framing {
                                {
                                    i += 1;
                                    continue 'cycle1;
                                }
                            }
                            rgb = surface_finish(
                                s,
                                d.owner,
                                c"skirt".as_ptr().cast_mut(),
                                if (d.porch as i32) != 0 {
                                    c"trim-white".as_ptr().cast_mut()
                                } else {
                                    c"lumber-treated".as_ptr().cast_mut()
                                },
                                trim,
                            );
                        }
                        DK_LINTEL => {
                            rgb = finish(s, d.owner, c"beam".as_ptr().cast_mut(), trim);
                        }
                        DK_COLUMN => {
                            rgb = finish(s, d.owner, c"posts".as_ptr().cast_mut(), trim);
                        }
                        DK_FOOT => {
                            let center: V = mul(add(*q.offset(0isize), *q.offset(2isize)), 0.5f64);
                            let mut ring: [V; 20] = [zeroed::<V>(); 20];
                            {
                                let mut j: i32 = 0;
                                while (j < ((size_of::<[V; 20]>() / size_of::<V>()) as i32)) {
                                    (*(&raw mut ring as *mut V).offset(j as isize)) = add(
                                        center,
                                        rotate(
                                            v(8.0f64, 0.0f64),
                                            ((((j * 2) as f64) * 3.141592653589793f64)
                                                / (((size_of::<[V; 20]>() / size_of::<V>()) as i32)
                                                    as f64)),
                                        ),
                                    );
                                    j += 1;
                                }
                            }
                            slab(
                                s,
                                &raw mut ring as *mut V,
                                ((size_of::<[V; 20]>() / size_of::<V>()) as i32),
                                top,
                                depth,
                                null_mut::<Json>(),
                                concrete,
                            );
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        DK_BEAM => {
                            {
                                let mut j: i32 = 0;
                                while j < d.plies {
                                    {
                                        let start: V = add(
                                            *q.offset(0isize),
                                            mul(
                                                sub(*q.offset(3isize), *q.offset(0isize)),
                                                ((j as f64) + 0.5f64) / (d.plies as f64),
                                            ),
                                        );
                                        beam(
                                            s,
                                            start,
                                            add(start, sub(*q.offset(1isize), *q.offset(0isize))),
                                            1.49f64,
                                            top - depth,
                                            top,
                                            wood,
                                        );
                                    }
                                    j += 1;
                                }
                            }
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        _ => {}
                    }
                }
                if fabs((*part).slope) > 0.001f64 {
                    let a: V = mul(add(*q.offset(0isize), *q.offset(3isize)), 0.5f64);
                    let b: V = mul(add(*q.offset(1isize), *q.offset(2isize)), 0.5f64);
                    pitched_beam(
                        s,
                        a,
                        b,
                        top,
                        top + (*part).slope,
                        dist(*q.offset(0isize), *q.offset(3isize)),
                        depth,
                        rgb,
                    );
                } else {
                    block(s, q, top - depth, top, rgb, rgb);
                }
            }
            i += 1;
        }
    }
    if !(*s).framing {
        render_rails(s, &raw mut d.rails);
    }
    free_deck(&raw mut d);
    (*s).section_solid = before;
}

unsafe fn extras(s: *mut Scene, l: *mut Json, f: *mut Faces) {
    let p: *mut Json = (*s).plan;
    let base: f64 = num(l, c"elevation".as_ptr().cast_mut());
    let mut sets: [*mut i8; 5] = [
        c"roofPlanes".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"mepRuns".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
    ];
    let mut layers: [*mut i8; 5] = [
        c"roof".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"plumbing".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        'cycle1: while (k < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            {
                if (((*s).omit_roofs as i32) != 0 && k == 0)
                    || (((*s).framing as i32) != 0 && k != 1 && k != 2)
                {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                (*s).section_solid = k != 3;
                let a: *mut Json = get(p, *(&raw mut sets as *mut *mut i8).offset(k as isize));
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(a) {
                        {
                            let o: *mut Json = at(a, i);
                            let duct: bool = (strstr(
                                text(o, c"kind".as_ptr().cast_mut()),
                                c"duct".as_ptr().cast_mut(),
                            ) != (null_mut::<c_void>() as *mut i8));
                            if !object_visible(
                                p,
                                o,
                                if (duct as i32) != 0 {
                                    c"hvac".as_ptr().cast_mut()
                                } else {
                                    (*(&raw mut layers as *mut *mut i8).offset(k as isize))
                                },
                                true,
                            ) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            scene_part(
                                s,
                                o,
                                if (duct as i32) != 0 {
                                    c"hvac".as_ptr().cast_mut()
                                } else {
                                    (*(&raw mut layers as *mut *mut i8).offset(k as isize))
                                },
                            );
                            if k == 1 {
                                deck_model(s, deck_layout(p, o, null_mut::<Faces>(), -1i32));
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if k == 0 {
                                let pts: *mut Json = get(o, c"outline".as_ptr().cast_mut());
                                let n: i32 = count(pts);
                                let q: *mut V =
                                    (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V>()))
                                        as *mut V);
                                {
                                    let mut j: i32 = 0;
                                    while j < count(pts) {
                                        (*q.offset(j as isize)) = xy(at(pts, j));
                                        j += 1;
                                    }
                                }
                                let rgb: u32 = finish(
                                    s,
                                    o,
                                    c"surface".as_ptr().cast_mut(),
                                    plan_color(
                                        (*s).lib,
                                        (*s).plan,
                                        text(o, c"material".as_ptr().cast_mut()),
                                        6510161u32,
                                    ),
                                );
                                let cuts: *mut Json = stack_roof_cuts(s, o, roof_openings(o));
                                surface(
                                    s,
                                    q,
                                    n,
                                    base + num(o, c"height".as_ptr().cast_mut()),
                                    number(o, c"thickness".as_ptr().cast_mut(), 4.0f64),
                                    o,
                                    rgb,
                                    cuts,
                                );
                                drop(cuts);
                                free(q as *mut c_void);
                            } else if k == 2 {
                                let top: f64 = base + beam_top((*s).lib, p, l, f, o);
                                let wrap: bool = (is(
                                    o,
                                    c"material".as_ptr().cast_mut(),
                                    c"drywall".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                    && !(*s).framing;
                                let boards: i32 = if (wrap as i32) != 0 || beam_size(o) == 0 {
                                    1
                                } else {
                                    (clamp(
                                        round(num(o, c"plies".as_ptr().cast_mut())),
                                        1.0f64,
                                        8.0f64,
                                    ) as i32)
                                };
                                let normal: V = perp(unit(vec(o)));
                                let width: f64 =
                                    num(o, c"width".as_ptr().cast_mut()) / (boards as f64);
                                let rgb: u32 = finish(
                                    s,
                                    o,
                                    c"body".as_ptr().cast_mut(),
                                    plan_color(
                                        (*s).lib,
                                        (*s).plan,
                                        if (wrap as i32) != 0 {
                                            c"paint-ceiling".as_ptr().cast_mut()
                                        } else {
                                            c"lumber-spf".as_ptr().cast_mut()
                                        },
                                        (if (wrap as i32) != 0 {
                                            16776437
                                        } else {
                                            13939330
                                        }) as u32,
                                    ),
                                );
                                {
                                    let mut k0: i32 = 0;
                                    while k0 < boards {
                                        {
                                            let shift: V = mul(
                                                normal,
                                                width
                                                    * (((k0 as f64) + 0.5f64)
                                                        - (boards as f64) * 0.5f64),
                                            );
                                            beam(
                                                s,
                                                add(pt(o, c"a".as_ptr().cast_mut()), shift),
                                                add(pt(o, c"b".as_ptr().cast_mut()), shift),
                                                width,
                                                top - num(o, c"depth".as_ptr().cast_mut()),
                                                top,
                                                rgb,
                                            );
                                        }
                                        k0 += 1;
                                    }
                                }
                            } else if k == 3 {
                                run_model(s, o, (*s).xray);
                            } else {
                                let mut model0: StairModel = StairModel {
                                    s: s,
                                    o: o,
                                    wood: finish(
                                        s,
                                        o,
                                        c"tread".as_ptr().cast_mut(),
                                        finish(
                                            s,
                                            o,
                                            c"treads".as_ptr().cast_mut(),
                                            (if (is(
                                                o,
                                                c"type".as_ptr().cast_mut(),
                                                c"ramp".as_ptr().cast_mut(),
                                            )
                                                as i32)
                                                != 0
                                            {
                                                11381413
                                            } else {
                                                12093530
                                            }) as u32,
                                        ),
                                    ),
                                    side: finish(
                                        s,
                                        o,
                                        c"riser".as_ptr().cast_mut(),
                                        finish(s, o, c"risers".as_ptr().cast_mut(), 16117732u32),
                                    ),
                                    trim: finish(
                                        s,
                                        o,
                                        c"stringer".as_ptr().cast_mut(),
                                        16118763u32,
                                    ),
                                    carpet: finish(
                                        s,
                                        o,
                                        c"runner".as_ptr().cast_mut(),
                                        10065292u32,
                                    ),
                                    base: base,
                                };
                                let stairs: StairLayout = stair_layout(
                                    p,
                                    o,
                                    stair_piece as *mut c_void,
                                    &raw mut model0 as *mut c_void,
                                );
                                let mut rails: RailList = zeroed::<RailList>();
                                stair_rails(p, o, &raw mut rails);
                                render_rails(s, &raw mut rails);
                                if is(
                                    o,
                                    c"type".as_ptr().cast_mut(),
                                    c"spiral".as_ptr().cast_mut(),
                                ) {
                                    let mut q: [V; 24] = [zeroed::<V>(); 24];
                                    {
                                        let mut j: i32 = 0;
                                        while j < 24 {
                                            (*(&raw mut q as *mut V).offset(j as isize)) = add(
                                                xy(o),
                                                rotate(
                                                    v(
                                                        number(
                                                            o,
                                                            c"innerRadius".as_ptr().cast_mut(),
                                                            2.25f64,
                                                        ),
                                                        0.0f64,
                                                    ),
                                                    (2.0f64 * 3.141592653589793f64 * (j as f64))
                                                        / 24.0f64,
                                                ),
                                            );
                                            j += 1;
                                        }
                                    }
                                    slab(
                                        s,
                                        &raw mut q as *mut V,
                                        24,
                                        stairs.base + stairs.rise,
                                        stairs.rise,
                                        null_mut::<Json>(),
                                        6908262u32,
                                    );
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
    (*s).section_solid = false;
}

#[no_mangle]
pub unsafe extern "C" fn span_axis(room: *mut Room, axis: V, lo: *mut f64, hi: *mut f64) {
    (*lo) = {
        let value = dot(*(*room).p.offset(0isize), axis);
        (*hi) = value;
        value
    };
    {
        let mut i: i32 = 1;
        while i < (*room).n {
            {
                let a: f64 = dot(*(*room).p.offset(i as isize), axis);
                (*lo) = fmin(*lo, a);
                (*hi) = fmax(*hi, a);
            }
            i += 1;
        }
    }
}

unsafe fn ceiling_axis(room: *mut Room, c: *mut Json) -> V {
    let mut axis: V = v(1.0f64, 0.0f64);
    let mut length0: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < (*room).n {
            {
                let e: V = sub(
                    *(*room).p.offset(((i + 1) % (*room).n) as isize),
                    *(*room).p.offset(i as isize),
                );
                if length(e) > length0 + 1e-06f64 {
                    axis = unit(e);
                    length0 = length(e);
                }
            }
            i += 1;
        }
    }
    if fabs(axis.x) < fabs(axis.y) - 1e-09f64 {
        axis = perp(axis);
    }
    let size: V = room_dimensions(room);
    if (is(
        c,
        c"direction".as_ptr().cast_mut(),
        c"y".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (!is(
            c,
            c"direction".as_ptr().cast_mut(),
            c"x".as_ptr().cast_mut(),
        ) && size.y > size.x + 1e-06f64)
    {
        axis = perp(axis);
    }
    axis = perp(axis);
    return (if axis.x + axis.y < 0.0f64 {
        mul(axis, -1i32 as f64)
    } else {
        axis
    });
}

#[no_mangle]
pub unsafe extern "C" fn rise_axis(r: *mut Room, c: *mut Json, f: *mut Faces, vault: bool) -> V {
    let axis: V = ceiling_axis(r, c);
    if !vault {
        return axis;
    }
    let mut low: f64 = 0.0f64;
    let mut high: f64 = 0.0f64;
    let mut lo: f64 = 0.0;
    let mut hi: f64 = 0.0;
    span_axis(r, axis, &raw mut lo, &raw mut hi);
    {
        let mut k: i32 = 0;
        'cycle1: while k < (*r).n {
            {
                let e: Stretch = *(*f)
                    .edge
                    .offset(((*(*r).edges.offset(k as isize)) / 2) as isize);
                if e.left >= 0 && e.right >= 0 {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let a: f64 = dot(e.a, axis);
                let b: f64 = dot(e.b, axis);
                let tolerance: f64 =
                    num(e.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 2.0f64;
                if fabs(a - lo) <= tolerance && fabs(b - lo) <= tolerance {
                    low += dist(e.a, e.b);
                }
                if fabs(a - hi) <= tolerance && fabs(b - hi) <= tolerance {
                    high += dist(e.a, e.b);
                }
            }
            k += 1;
        }
    }
    return if ((high > low + 0.01f64) as i32) != (flag(c, c"flip".as_ptr().cast_mut()) as i32) {
        mul(axis, -1i32 as f64)
    } else {
        axis
    };
}

/* Local vertical coordinates are measured from the level datum. A room can
raise or lower its finished floor independently of adjacent rooms. */

#[no_mangle]
pub unsafe extern "C" fn room_offset(
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    pos: V,
) -> f64 {
    let i: i32 = room_at(faces, pos);
    if i < 0 {
        return 0.0f64;
    }
    let tag: *mut Json = (*(*faces).room.offset(i as isize)).tag;
    let foundation: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if is_platform(p, tag) {
        return platform_height(p, tag);
    }
    let mut z: f64 = room_floor_offset(tag);
    if (level == site_floor(p)
        && (flag(foundation, c"built".as_ptr().cast_mut()) as i32) != 0
        && strcmp(
            room_kind(zeroed::<Library>(), p, tag),
            c"garage".as_ptr().cast_mut(),
        ) == 0)
    {
        z -= number(foundation, c"garageDrop".as_ptr().cast_mut(), 4.0f64);
    }
    return z;
}

#[no_mangle]
pub unsafe extern "C" fn ceiling_at(
    lib: Library,
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    pos: V,
    floor: *mut f64,
) -> f64 {
    let i: i32 = room_at(faces, pos);
    if !floor.is_null() {
        (*floor) = room_offset(p, level, faces, pos);
    }
    if i < 0 {
        return number(level, c"height".as_ptr().cast_mut(), 96.0f64);
    }
    let r: *mut Room = (*faces).room.offset(i as isize);
    let c: *mut Json = get((*r).tag, c"ceiling".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let cathedral: bool = is(
        c,
        c"type".as_ptr().cast_mut(),
        c"cathedral".as_ptr().cast_mut(),
    );
    let vault: bool = is(
        c,
        c"type".as_ptr().cast_mut(),
        c"vaulted".as_ptr().cast_mut(),
    );
    let mut z: f64 = ceiling_base(faces, i, num(level, c"height".as_ptr().cast_mut()));
    let base: f64 = num(level, c"elevation".as_ptr().cast_mut());
    let mut cap: f64 = f64::INFINITY;
    {
        let mut k: i32 = 0;
        'cycle1: while k < count(levels) {
            if at(levels, k) == level && k + 1 < count(levels) {
                let above: *mut Json = at(levels, k + 1);
                let mut upper: Faces = detect(p, id(above));
                let j: i32 = room_at(&raw mut upper, pos);
                if j >= 0
                    && !(strcmp(
                        room_kind(lib, p, (*upper.room.offset(j as isize)).tag),
                        c"open-below".as_ptr().cast_mut(),
                    ) == 0)
                {
                    cap = (num(above, c"elevation".as_ptr().cast_mut())
                        - base
                        - num(above, c"floorThickness".as_ptr().cast_mut()))
                        + room_floor_offset((*upper.room.offset(j as isize)).tag);
                }
                free_faces(&raw mut upper);
                break 'cycle1;
            }
            k += 1;
        }
    }
    if (cathedral as i32) != 0 || (vault as i32) != 0 {
        let follow: bool = (cathedral as i32) != 0
            && (option(c, c"followRoof".as_ptr().cast_mut(), true) as i32) != 0;
        let mut roof: f64 = f64::INFINITY;
        let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
        {
            let mut j: i32 = 0;
            'cycle2: while j < count(planes) {
                {
                    let o: *mut Json = at(planes, j);
                    if !is(o, c"levelId".as_ptr().cast_mut(), id(level))
                        || !get(o, c"dormerId".as_ptr().cast_mut()).is_null()
                        || !get(o, c"returnOf".as_ptr().cast_mut()).is_null()
                        || !in_outline(get(o, c"outline".as_ptr().cast_mut()), pos)
                    {
                        {
                            j += 1;
                            continue 'cycle2;
                        }
                    }
                    roof = fmin(
                        roof,
                        roof_z(o, pos) - num(o, c"thickness".as_ptr().cast_mut()) - base,
                    );
                }
                j += 1;
            }
        }
        if follow {
            let a: *mut Json = get(p, c"ceilingPlanes".as_ptr().cast_mut());
            {
                let mut j: i32 = 0;
                'cycle3: while j < count(a) {
                    {
                        let o: *mut Json = at(a, j);
                        if !is(o, c"levelId".as_ptr().cast_mut(), id(level)) {
                            {
                                j += 1;
                                continue 'cycle3;
                            }
                        }
                        let mut q: [V; 4] = [zeroed::<V>(); 4];
                        let mut grown: [V; 4] = [zeroed::<V>(); 4];
                        ceiling_corners(o, &raw mut q as *mut V);
                        if inside(
                            pos,
                            if (offset_ring(
                                &raw mut q as *mut V,
                                4,
                                -12i32 as f64,
                                &raw mut grown as *mut V,
                            ) as i32)
                                != 0
                            {
                                (&raw mut grown as *mut V)
                            } else {
                                (&raw mut q as *mut V)
                            },
                            4,
                        ) {
                            roof = fmin(
                                roof,
                                num(o, c"height".as_ptr().cast_mut())
                                    + (dot(
                                        sub(pos, *(&raw mut q as *mut V).offset(0isize)),
                                        unit(pt(o, c"up".as_ptr().cast_mut())),
                                    ) * num(o, c"pitch".as_ptr().cast_mut()))
                                        / 12.0f64,
                            );
                        }
                    }
                    j += 1;
                }
            }
        }
        if (!follow || !(fpclassify(2, 1, -1i32, -2i32, 0, roof as f64) <= 0)) {
            let axis: V = rise_axis(r, c, faces, vault);
            let mut lo: f64 = 0.0;
            let mut hi: f64 = 0.0;
            span_axis(r, axis, &raw mut lo, &raw mut hi);
            let x: f64 = dot(pos, axis);
            let run: f64 = if (cathedral as i32) != 0 {
                fmin(x - lo, hi - x)
            } else {
                (x - lo)
            };
            z +=
                (run * clamp(
                    number(c, c"pitch".as_ptr().cast_mut(), 6.0f64),
                    0.0f64,
                    120.0f64,
                )) / 12.0f64;
        } else {
            z = roof;
        }
        z = fmin(z, roof);
    }
    return fmin(z, cap)
        - fmax(
            0.0f64,
            number(c, c"finish".as_ptr().cast_mut(), 0.5f64) - 0.5f64,
        );
}

unsafe fn ring_points(q: *mut V, n: i32) -> *mut Json {
    let ring: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < n {
            push(ring, point(*q.offset(i as isize)));
            i += 1;
        }
    }
    return ring;
}

#[no_mangle]
pub unsafe extern "C" fn overlaps_room(room: *mut Room, q: *mut V, n: i32) -> bool {
    if n < 3 || n > 2048 {
        return false;
    }
    if inside((*room).label, q, n) {
        return true;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            if inside(*q.offset(i as isize), (*room).p, (*room).n) {
                return true;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*room).n {
            if inside(*(*room).p.offset(i as isize), q, n) {
                return true;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*room).n {
            {
                let a: V = *(*room).p.offset(i as isize);
                let u: V = sub(*(*room).p.offset(((i + 1) % (*room).n) as isize), a);
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < n {
                        {
                            let b: V = *q.offset(j as isize);
                            let w: V = sub(*q.offset(((j + 1) % n) as isize), b);
                            let det: f64 = cross(u, w);
                            if fabs(det) < 1e-09f64 {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            let t: f64 = cross(sub(b, a), w) / det;
                            let r: f64 = cross(sub(b, a), u) / det;
                            if t > 0.0f64 && t < 1.0f64 && r > 0.0f64 && r < 1.0f64 {
                                return true;
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn add_zone(e: *mut Envelope, zones: *mut Json, ring: *mut Json, height: f64, gradient: V) {
    if (*e).n >= MAX_PLANES - 2 {
        drop(ring);
        return;
    }
    if !ring.is_null() {
        push(zones, ring);
    }
    (*(&raw mut (*e).planes as *mut HeightPlane).offset({
        let place = &raw mut (*e).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = HeightPlane {
        slope: gradient,
        offset: height,
        zone: if !ring.is_null() { count(zones) } else { 0 },
    };
}

unsafe fn coffer_beams(
    s: *mut Scene,
    room: *mut Room,
    c: *mut Json,
    inset: *mut V,
    z: f64,
    width: f64,
    depth: f64,
    rgb: u32,
    holes: *mut Json,
) -> f64 {
    let cap: i32 = (*room).n * 2 + 8;
    let a: *mut V = (resize(null_mut::<c_void>(), ((cap as usize) * size_of::<V>())) as *mut V);
    let b: *mut V = (resize(null_mut::<c_void>(), ((cap as usize) * size_of::<V>())) as *mut V);
    let mut axis: V = ceiling_axis(room, c);
    let mut grid: f64 = 0.0f64;
    let spacing: f64 = clamp(
        number(c, c"cofferSpacing".as_ptr().cast_mut(), 48.0f64),
        4.0f64,
        1200.0f64,
    );
    let cuts: *mut Json = if !holes.is_null() {
        copy(holes)
    } else {
        node(ARRAY)
    };
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let mut lo: f64 = 0.0;
                let mut hi: f64 = 0.0;
                span_axis(room, axis, &raw mut lo, &raw mut hi);
                let divisions: i32 = clamp(round((hi - lo) / spacing), 1.0f64, 40.0f64) as i32;
                {
                    let mut j: i32 = 1;
                    while j < divisions {
                        {
                            let x: f64 = lo + ((hi - lo) * (j as f64)) / (divisions as f64);
                            let mut n: i32 =
                                clip_polygon(inset, (*room).n, axis, x - width / 2.0f64, a, cap);
                            n = clip_polygon(
                                a,
                                n,
                                mul(axis, -1i32 as f64),
                                (-x) - width / 2.0f64,
                                b,
                                cap,
                            );
                            if n >= 3 {
                                if !s.is_null() {
                                    surface(
                                        s,
                                        b,
                                        n,
                                        z,
                                        depth,
                                        null_mut::<Json>(),
                                        rgb,
                                        if k != 0 { cuts } else { holes },
                                    );
                                } else {
                                    grid += fmax(
                                        0.0f64,
                                        cut_sheet(
                                            null_mut::<Scene>(),
                                            b,
                                            n,
                                            0.0f64,
                                            0.0f64,
                                            null_mut::<Json>(),
                                            0u32,
                                            holes,
                                        ),
                                    ) / width;
                                }
                                if k == 0 && n < 256 {
                                    push(cuts, ring_points(b, n));
                                }
                            }
                        }
                        j += 1;
                    }
                }
                axis = perp(axis);
            }
            k += 1;
        }
    }
    drop(cuts);
    free(a as *mut c_void);
    free(b as *mut c_void);
    return grid;
}

unsafe fn detailed_ceiling(
    s: *mut Scene,
    room: *mut Room,
    c: *mut Json,
    z: f64,
    thick: f64,
    under: bool,
    rgb: u32,
    holes: *mut Json,
    measure: *mut RoomMeasure,
) {
    let tray: bool = is(c, c"type".as_ptr().cast_mut(), c"tray".as_ptr().cast_mut());
    let width: f64 = clamp(
        number(
            c,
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
    let rise: f64 = clamp(
        number(
            c,
            if (tray as i32) != 0 {
                c"trayRise".as_ptr().cast_mut()
            } else {
                c"beamDepth".as_ptr().cast_mut()
            },
            (if (tray as i32) != 0 { 12 } else { 6 }) as f64,
        ),
        0.1f64,
        1200.0f64,
    );
    let top: f64 = z
        + (if (tray as i32) != 0
            && (option(c, c"trayRecess".as_ptr().cast_mut(), true) as i32) != 0
            && !under
        {
            rise
        } else {
            0.0f64
        });
    let lower: f64 = top - rise;
    let n: i32 = (*room).n;
    let band: *mut V = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V>())) as *mut V);
    let center: *mut V = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V>())) as *mut V);
    if !measure.is_null() {
        if (*measure).ceiling > 0.0f64 && (offset_ring((*room).p, n, width, band) as i32) != 0 {
            let mut perimeter: f64 = 0.0f64;
            {
                let mut k: i32 = 0;
                while k < n {
                    perimeter += dist(
                        *band.offset(k as isize),
                        *band.offset(((k + 1) % n) as isize),
                    );
                    k += 1;
                }
            }
            if tray {
                if (is(
                    c,
                    c"traySides".as_ptr().cast_mut(),
                    c"sloped".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && (offset_ring((*room).p, n, width + rise, center) as i32) != 0
                {
                    let band_area: f64 = fabs(ring_area(band, n)) - fabs(ring_area(center, n));
                    (*measure).board += fmax(0.0f64, band_area) * (sqrt(2.0f64) - 1.0f64);
                } else {
                    (*measure).board += perimeter * rise;
                    if flag(c, c"trayCrown".as_ptr().cast_mut()) {
                        (*measure).crown = perimeter;
                    }
                }
            } else {
                let grid: f64 = coffer_beams(
                    null_mut::<Scene>(),
                    room,
                    c,
                    band,
                    top,
                    width,
                    rise,
                    rgb,
                    holes,
                );
                (*measure).board += rise * (perimeter + 2.0f64 * grid);
                (*measure).beams = grid + perimeter;
            }
        }
    } else if !offset_ring((*room).p, n, width, band) {
        surface(
            s,
            (*room).p,
            n,
            z + thick,
            thick,
            null_mut::<Json>(),
            rgb,
            holes,
        );
    } else {
        if !tray
            || !is(
                c,
                c"traySides".as_ptr().cast_mut(),
                c"sloped".as_ptr().cast_mut(),
            )
            || !offset_ring((*room).p, n, width + rise, center)
        {
            memcpy(
                center as *mut c_void,
                band as *mut c_void,
                ((n as usize) * size_of::<V>()),
            );
        }
        let cut: *mut Json = if !holes.is_null() {
            copy(holes)
        } else {
            node(ARRAY)
        };
        push(cut, ring_points(band, n));
        surface(
            s,
            (*room).p,
            n,
            if (tray as i32) != 0 {
                (lower + thick)
            } else {
                top
            },
            if (tray as i32) != 0 { thick } else { rise },
            null_mut::<Json>(),
            rgb,
            cut,
        );
        drop(cut);
        if tray {
            {
                let mut i: i32 = 0;
                while i < n {
                    {
                        let j: i32 = (i + 1) % n;
                        quad(
                            s,
                            xyz(*band.offset(i as isize), lower),
                            xyz(*band.offset(j as isize), lower),
                            xyz(*center.offset(j as isize), top),
                            xyz(*center.offset(i as isize), top),
                            rgb,
                        );
                        if flag(c, c"trayCrown".as_ptr().cast_mut()) {
                            beam(
                                s,
                                *center.offset(i as isize),
                                *center.offset(j as isize),
                                2.0f64,
                                top - 3.0f64,
                                top,
                                rgb,
                            );
                        }
                    }
                    i += 1;
                }
            }
        }
        surface(
            s,
            center,
            n,
            top + thick,
            thick,
            null_mut::<Json>(),
            rgb,
            holes,
        );
        if !tray {
            coffer_beams(s, room, c, band, top, width, rise, rgb, holes);
        }
    }
    free(band as *mut c_void);
    free(center as *mut c_void);
}

unsafe fn ceiling_model(
    s: *mut Scene,
    l: *mut Json,
    faces: *mut Faces,
    index: i32,
    upper: *mut Faces,
    next: *mut Json,
    holes: *mut Json,
    rises: *mut Profiles,
    emit: bool,
    measure: *mut RoomMeasure,
) {
    let room: *mut Room = (*faces).room.offset(index as isize);
    let tag: *mut Json = (*room).tag;
    let c: *mut Json = get(tag, c"ceiling".as_ptr().cast_mut());
    let p: *mut Json = (*s).plan;
    let kind: *mut i8 = room_kind((*s).lib, p, tag);
    if ((is(c, c"type".as_ptr().cast_mut(), c"none".as_ptr().cast_mut()) as i32) != 0
        || strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0
        || strcmp(kind, c"attic".as_ptr().cast_mut()) == 0
        || (*room).n < 3)
    {
        return;
    }
    let base: f64 = num(l, c"elevation".as_ptr().cast_mut());
    let z: f64 = base + ceiling_base(faces, index, num(l, c"height".as_ptr().cast_mut()));
    let thickness: f64 = clamp(
        number(c, c"finish".as_ptr().cast_mut(), 0.5f64),
        0.01f64,
        120.0f64,
    );
    if !measure.is_null() {
        let area: f64 = cut_sheet(
            null_mut::<Scene>(),
            (*room).p,
            (*room).n,
            0.0f64,
            0.0f64,
            null_mut::<Json>(),
            0u32,
            holes,
        );
        (*measure).board = {
            let value = if area < 0.0f64 { (*room).area } else { area };
            (*measure).ceiling = value;
            value
        };
    }
    let rgb: u32 = if !measure.is_null() {
        0u32
    } else {
        finish(s, tag, c"ceiling".as_ptr().cast_mut(), 16776437u32)
    };
    let mut e: Envelope = Envelope {
        holes: count(holes),
        low: z,
        rises: (if (is(
            c,
            c"type".as_ptr().cast_mut(),
            c"cathedral".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                c,
                c"type".as_ptr().cast_mut(),
                c"vaulted".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            rises
        } else {
            null_mut::<Profiles>()
        }),
        room: room,
        faces: faces,
        level: base,
        emit: emit,
        measure: measure,
        ..zeroed()
    };
    let zones: *mut Json = if !holes.is_null() {
        copy(holes)
    } else {
        node(ARRAY)
    };
    let underside: f64 = num(next, c"elevation".as_ptr().cast_mut())
        - num(next, c"floorThickness".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*upper).n && e.n < MAX_PLANES - 2 {
            {
                let r: *mut Room = (*upper).room.offset(i as isize);
                if strcmp(
                    room_kind((*s).lib, p, (*r).tag),
                    c"open-below".as_ptr().cast_mut(),
                ) == 0
                    || !overlaps_room(room, (*r).p, (*r).n)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let h: f64 = underside + room_floor_offset((*r).tag);
                add_zone(
                    &raw mut e,
                    zones,
                    ring_points((*r).p, (*r).n),
                    h,
                    v(0.0f64, 0.0f64),
                );
                e.low = fmin(e.low, h);
            }
            i += 1;
        }
    }
    let caps: i32 = e.n;
    if (emit as i32) != 0
        && !(*s).cut_only.is_null()
        && !is(
            c,
            c"type".as_ptr().cast_mut(),
            c"cathedral".as_ptr().cast_mut(),
        )
        && !is(
            c,
            c"type".as_ptr().cast_mut(),
            c"vaulted".as_ptr().cast_mut(),
        )
    {
        let saved: *mut c_void = (*s).triangle;
        (*s).triangle = (*s).cut_only;
        surface(
            s,
            (*room).p,
            (*room).n,
            e.low,
            thickness,
            null_mut::<Json>(),
            rgb,
            holes,
        );
        let joist: f64 = (*joist_stock(p, l, true)).depth;
        if joist > thickness {
            surface(
                s,
                (*room).p,
                (*room).n,
                z + joist,
                joist - thickness,
                null_mut::<Json>(),
                rgb,
                zones,
            );
        }
        (*s).triangle = saved;
    }
    if !measure.is_null() {
        (*measure).peak = e.low - base;
    }
    if (is(c, c"type".as_ptr().cast_mut(), c"tray".as_ptr().cast_mut()) as i32) != 0
        || (is(
            c,
            c"type".as_ptr().cast_mut(),
            c"coffered".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        if !measure.is_null()
            && (is(c, c"type".as_ptr().cast_mut(), c"tray".as_ptr().cast_mut()) as i32) != 0
            && (option(c, c"trayRecess".as_ptr().cast_mut(), true) as i32) != 0
            && caps == 0
        {
            (*measure).peak += number(c, c"trayRise".as_ptr().cast_mut(), 12.0f64);
        }
        detailed_ceiling(s, room, c, e.low, thickness, caps > 0, rgb, holes, measure);
        drop(zones);
        return;
    }
    let cathedral: bool = is(
        c,
        c"type".as_ptr().cast_mut(),
        c"cathedral".as_ptr().cast_mut(),
    );
    let vault: bool = is(
        c,
        c"type".as_ptr().cast_mut(),
        c"vaulted".as_ptr().cast_mut(),
    );
    if !cathedral && !vault && e.low >= z - 0.001f64 {
        if emit {
            surface(
                s,
                (*room).p,
                (*room).n,
                z + thickness,
                thickness,
                null_mut::<Json>(),
                rgb,
                holes,
            );
        }
        drop(zones);
        return;
    }
    if (cathedral as i32) != 0 || (vault as i32) != 0 {
        let roofs: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(roofs) {
                {
                    let r: *mut Json = at(roofs, i);
                    let ring: *mut Json = get(r, c"outline".as_ptr().cast_mut());
                    let n: i32 = count(ring);
                    if !is(r, c"levelId".as_ptr().cast_mut(), id(l))
                        || n < 3
                        || n > 2048
                        || get(r, c"baseA".as_ptr().cast_mut()).is_null()
                        || get(r, c"up".as_ptr().cast_mut()).is_null()
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let q: *mut V =
                        (resize(null_mut::<c_void>(), (size_of::<V>() * (n as usize))) as *mut V);
                    {
                        let mut j: i32 = 0;
                        while j < n {
                            (*q.offset(j as isize)) = xy(at(ring, j));
                            j += 1;
                        }
                    }
                    if overlaps_room(room, q, n) {
                        add_zone(
                            &raw mut e,
                            zones,
                            copy(ring),
                            roof_z(r, v(0.0f64, 0.0f64)) - num(r, c"thickness".as_ptr().cast_mut()),
                            mul(
                                pt(r, c"up".as_ptr().cast_mut()),
                                num(r, c"pitch".as_ptr().cast_mut()) / 12.0f64,
                            ),
                        );
                    }
                    free(q as *mut c_void);
                    if e.n >= MAX_PLANES - 2 {
                        break 'cycle2;
                    }
                }
                i += 1;
            }
        }
        let follow: bool = (cathedral as i32) != 0
            && (option(c, c"followRoof".as_ptr().cast_mut(), true) as i32) != 0;
        if follow {
            let planes: *mut Json = get(p, c"ceilingPlanes".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                'cycle4: while i < count(planes) {
                    {
                        let o: *mut Json = at(planes, i);
                        if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                            {
                                i += 1;
                                continue 'cycle4;
                            }
                        }
                        let mut q: [V; 4] = [zeroed::<V>(); 4];
                        let mut grown: [V; 4] = [zeroed::<V>(); 4];
                        ceiling_corners(o, &raw mut q as *mut V);
                        if !overlaps_room(room, &raw mut q as *mut V, 4) {
                            {
                                i += 1;
                                continue 'cycle4;
                            }
                        }
                        let g: V = mul(
                            unit(pt(o, c"up".as_ptr().cast_mut())),
                            num(o, c"pitch".as_ptr().cast_mut()) / 12.0f64,
                        );
                        add_zone(
                            &raw mut e,
                            zones,
                            ring_points(
                                if (offset_ring(
                                    &raw mut q as *mut V,
                                    4,
                                    -12i32 as f64,
                                    &raw mut grown as *mut V,
                                ) as i32)
                                    != 0
                                {
                                    (&raw mut grown as *mut V)
                                } else {
                                    (&raw mut q as *mut V)
                                },
                                4,
                            ),
                            (base + num(o, c"height".as_ptr().cast_mut()))
                                - dot(g, *(&raw mut q as *mut V).offset(0isize)),
                            g,
                        );
                        if e.n >= MAX_PLANES - 2 {
                            break 'cycle4;
                        }
                    }
                    i += 1;
                }
            }
        }
        if !follow || e.n == caps {
            let axis: V = rise_axis(room, c, faces, vault);
            let mut start: f64 = 0.0;
            let mut end: f64 = 0.0;
            span_axis(room, axis, &raw mut start, &raw mut end);
            let pitch: f64 = clamp(
                number(c, c"pitch".as_ptr().cast_mut(), 6.0f64),
                0.0f64,
                120.0f64,
            ) / 12.0f64;
            (*(&raw mut e.planes as *mut HeightPlane).offset({
                let place = &raw mut e.n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = HeightPlane {
                slope: mul(axis, pitch),
                offset: z - pitch * start,
                zone: 0,
            };
            if cathedral {
                (*(&raw mut e.planes as *mut HeightPlane).offset({
                    let place = &raw mut e.n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = HeightPlane {
                    slope: mul(axis, -pitch),
                    offset: z + pitch * end,
                    zone: 0,
                };
            }
        }
    } else {
        add_zone(&raw mut e, zones, null_mut::<Json>(), z, v(0.0f64, 0.0f64));
    }
    if !measure.is_null() {
        (*measure).board = 0.0f64;
    }
    if sweep_sheet(
        s,
        (*room).p,
        (*room).n,
        z,
        thickness,
        null_mut::<Json>(),
        rgb,
        zones,
        &raw mut e,
    ) < 0.0f64
    {
        if emit {
            surface(
                s,
                (*room).p,
                (*room).n,
                e.low + thickness,
                thickness,
                null_mut::<Json>(),
                rgb,
                holes,
            );
        }
        if !measure.is_null() {
            (*measure).board = (*measure).ceiling;
        }
    }
    drop(zones);
}

#[no_mangle]
pub unsafe extern "C" fn ceiling_peak(
    lib: Library,
    p: *mut Json,
    level: i32,
    rooms: *mut Faces,
    index: i32,
) -> f64 {
    let l: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), level);
    let next: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), level + 1);
    if l.is_null() || index < 0 || index >= (*rooms).n {
        return 0.0f64;
    }
    let mut s: Scene = Scene {
        lib: lib,
        plan: p,
        level: l,
        faces: rooms,
        room: index,
        ..zeroed()
    };
    let mut upper: Faces = if !next.is_null() {
        detect(p, id(next))
    } else {
        zeroed::<Faces>()
    };
    let mut m: RoomMeasure = zeroed::<RoomMeasure>();
    ceiling_model(
        &raw mut s,
        l,
        rooms,
        index,
        &raw mut upper,
        next,
        null_mut::<Json>(),
        null_mut::<Profiles>(),
        false,
        &raw mut m,
    );
    free_faces(&raw mut upper);
    return m.peak;
}

#[no_mangle]
pub unsafe extern "C" fn measure_rooms(
    lib: Library,
    p: *mut Json,
    index: i32,
    rooms: *mut Faces,
) -> *mut RoomMeasure {
    if (*rooms).n == 0 {
        return null_mut::<RoomMeasure>();
    }
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let l: *mut Json = at(levels, index);
    let next: *mut Json = at(levels, index + 1);
    let mut scene: Scene = Scene {
        lib: lib,
        plan: p,
        level: l,
        faces: rooms,
        ..zeroed()
    };
    let mut upper: Faces = if !next.is_null() {
        detect(p, id(next))
    } else {
        zeroed::<Faces>()
    };
    let mut below: *mut Json = stair_openings(p, index);
    let mut above: *mut Json = stair_openings(p, index + 1);
    chimney_list(&raw mut scene);
    stack_holes(&raw mut scene, &raw mut below, &raw mut above);
    free(scene.stacks as *mut c_void);
    scene.stacks = null_mut::<Chimney>();
    scene.nstacks = 0;
    {
        let mut j: i32 = 0;
        while j < upper.n {
            {
                let r: *mut Room = upper.room.offset(j as isize);
                if strcmp(
                    room_kind(lib, p, (*r).tag),
                    c"open-below".as_ptr().cast_mut(),
                ) == 0
                {
                    if above.is_null() {
                        above = node(ARRAY);
                    }
                    push(above, ring_points((*r).p, (*r).n));
                }
            }
            j += 1;
        }
    }
    let measures: *mut RoomMeasure = (resize(
        null_mut::<c_void>(),
        (size_of::<RoomMeasure>() * ((*rooms).n as usize)),
    ) as *mut RoomMeasure);
    {
        let mut j: i32 = 0;
        'cycle2: while j < (*rooms).n {
            {
                let r: *mut Room = (*rooms).room.offset(j as isize);
                let m: *mut RoomMeasure = measures.offset(j as isize);
                (*m) = zeroed::<RoomMeasure>();
                if (*r).n < 3 {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                let a: f64 = cut_sheet(
                    null_mut::<Scene>(),
                    (*r).p,
                    (*r).n,
                    0.0f64,
                    0.0f64,
                    null_mut::<Json>(),
                    0u32,
                    below,
                );
                (*m).floor = if a >= 0.0f64 { a } else { (*r).area };
                scene.room = j;
                ceiling_model(
                    &raw mut scene,
                    l,
                    rooms,
                    j,
                    &raw mut upper,
                    next,
                    above,
                    null_mut::<Profiles>(),
                    false,
                    m,
                );
            }
            j += 1;
        }
    }
    free_faces(&raw mut upper);
    drop(below);
    drop(above);
    return measures;
}

#[no_mangle]
pub unsafe extern "C" fn build_wall_profiles(
    lib: Library,
    p: *mut Json,
    index: i32,
    f: *mut Faces,
) -> Profiles {
    let mut values: Profiles = zeroed::<Profiles>();
    let mut scene: Scene = Scene {
        lib: lib,
        plan: p,
        ..zeroed()
    };
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let l: *mut Json = at(levels, index);
    let next: *mut Json = at(levels, index + 1);
    let mut upper: Faces = zeroed::<Faces>();
    let mut checked: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*f).n {
            {
                let c: *mut Json = get(
                    (*(*f).room.offset(i as isize)).tag,
                    c"ceiling".as_ptr().cast_mut(),
                );
                if !is(
                    c,
                    c"type".as_ptr().cast_mut(),
                    c"cathedral".as_ptr().cast_mut(),
                ) && !is(
                    c,
                    c"type".as_ptr().cast_mut(),
                    c"vaulted".as_ptr().cast_mut(),
                ) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !checked && !next.is_null() {
                    upper = detect(p, id(next));
                    checked = true;
                }
                ceiling_model(
                    &raw mut scene,
                    l,
                    f,
                    i,
                    &raw mut upper,
                    next,
                    null_mut::<Json>(),
                    &raw mut values,
                    false,
                    null_mut::<RoomMeasure>(),
                );
            }
            i += 1;
        }
    }
    free_faces(&raw mut upper);
    roof_profiles(p, index, f, &raw mut values);
    if values.n != 0 {
        qsort(
            values.items as *mut c_void,
            values.n as usize,
            size_of::<Rise>(),
            wall_order as *mut c_void,
        );
    }
    return values;
}

unsafe fn slab_model(s: *mut Scene, o: *mut Json, base: f64, added_cuts: *mut Json) {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let f: *mut Json = get(o, c"footing".as_ptr().cast_mut());
    let n: i32 = count(pts);
    if ((flag(o, c"hole".as_ptr().cast_mut()) as i32) != 0 || n < 3 || n > 2048) {
        return;
    }
    let thick: f64 = clamp(
        number(o, c"thickness".as_ptr().cast_mut(), 4.0f64),
        0.01f64,
        12000.0f64,
    );
    let z: f64 = base + num(o, c"top".as_ptr().cast_mut());
    let q: *mut V = (resize(
        null_mut::<c_void>(),
        (size_of::<V>() * (n as usize) * (4u64 as usize)),
    ) as *mut V);
    let outer: *mut V = q.offset(n as isize);
    let inner: *mut V = outer.offset(n as isize);
    let taper: *mut V = inner.offset(n as isize);
    {
        let mut i: i32 = 0;
        while i < count(pts) {
            (*q.offset(i as isize)) = xy(at(pts, i));
            i += 1;
        }
    }
    let rgb: u32 = finish(
        s,
        if !added_cuts.is_null() {
            get((*s).plan, c"foundation".as_ptr().cast_mut())
        } else {
            o
        },
        c"surface".as_ptr().cast_mut(),
        12894648u32,
    );
    let holes: *mut Json = slab_cuts((*s).plan, o);
    {
        let mut i: i32 = 0;
        while i < count(added_cuts) {
            push(holes, copy(at(added_cuts, i)));
            i += 1;
        }
    }
    surface(s, q, n, z, thick, null_mut::<Json>(), rgb, holes);
    drop(holes);
    let d: f64 = num(f, c"depth".as_ptr().cast_mut()) - thick;
    if d > 0.0f64
        && num(f, c"width".as_ptr().cast_mut()) > 0.0f64
        && (visible((*s).plan, c"footings".as_ptr().cast_mut(), true) as i32) != 0
    {
        if !offset_ring(q, n, -num(f, c"offset".as_ptr().cast_mut()), outer) {
            memcpy(
                outer as *mut c_void,
                q as *mut c_void,
                ((n as usize) * size_of::<V>()),
            );
        }
        let cut: bool = offset_ring(
            q,
            n,
            num(f, c"width".as_ptr().cast_mut()) - num(f, c"offset".as_ptr().cast_mut()),
            inner,
        );
        let voids: *mut Json = node(ARRAY);
        if cut {
            push(voids, ring_points(inner, n));
        }
        surface(s, outer, n, z - thick, d, null_mut::<Json>(), rgb, voids);
        drop(voids);
        let cw: f64 = num(f, c"chamferWidth".as_ptr().cast_mut());
        let ch: f64 = clamp(num(f, c"chamferHeight".as_ptr().cast_mut()), 0.0f64, d);
        if (cut as i32) != 0
            && cw > 0.01f64
            && ch > 0.01f64
            && (offset_ring(inner, n, cw, taper) as i32) != 0
        {
            {
                let mut i: i32 = 0;
                while i < n {
                    {
                        let j: i32 = (i + 1) % n;
                        quad(
                            s,
                            xyz(*inner.offset(i as isize), z - thick - ch),
                            xyz(*inner.offset(j as isize), z - thick - ch),
                            xyz(*taper.offset(j as isize), z - thick),
                            xyz(*taper.offset(i as isize), z - thick),
                            rgb,
                        );
                    }
                    i += 1;
                }
            }
        }
    }
    free(q as *mut c_void);
}

/* The floor elevation denotes the walking surface. A raised finish builds up
from the original subfloor. A sunken platform drops the structure too. */

unsafe fn room_platform(
    s: *mut Scene,
    r: *mut Room,
    holes: *mut Json,
    top: f64,
    upper: bool,
    slab0: bool,
    garage: bool,
) {
    let base: f64 = num((*s).level, c"elevation".as_ptr().cast_mut());
    let below: f64 = fmin(top, base);
    let thickness: f64 = fmax(
        0.125f64,
        number(
            get((*r).tag, c"structure".as_ptr().cast_mut()),
            c"floorFinish".as_ptr().cast_mut(),
            0.75f64,
        ),
    );
    let bottom: f64 = below - number((*s).level, c"floorThickness".as_ptr().cast_mut(), 12.0f64);
    let finish0: u32 = finish(
        s,
        (*r).tag,
        c"floor".as_ptr().cast_mut(),
        (if (garage as i32) != 0 {
            12368562
        } else {
            14137487
        }) as u32,
    );
    if (garage as i32) != 0 || (slab0 as i32) != 0 {
        let mut depth: f64 = number(
            get((*s).plan, c"foundation".as_ptr().cast_mut()),
            c"slabThickness".as_ptr().cast_mut(),
            4.0f64,
        );
        if !garage && top >= base - 0.001f64 {
            depth = 0.0625f64;
        }
        surface(
            s,
            (*r).p,
            (*r).n,
            top,
            (top - below) + depth,
            null_mut::<Json>(),
            finish0,
            holes,
        );
    } else if !upper {
        surface(
            s,
            (*r).p,
            (*r).n,
            top,
            (top - below) + 4.0f64,
            null_mut::<Json>(),
            finish0,
            holes,
        );
    } else {
        let joist_top: f64 = below - (if top > base { 0.75f64 } else { thickness });
        if joist_top > bottom + 0.01f64 {
            let lumber: u32 = surface_finish(
                s,
                (*r).tag,
                c"structure".as_ptr().cast_mut(),
                c"floor-structure".as_ptr().cast_mut(),
                14270618u32,
            );
            surface(
                s,
                (*r).p,
                (*r).n,
                joist_top,
                joist_top - bottom,
                null_mut::<Json>(),
                lumber,
                holes,
            );
        }
        surface(
            s,
            (*r).p,
            (*r).n,
            top,
            top - joist_top,
            null_mut::<Json>(),
            finish0,
            holes,
        );
    }
    let wall_bottom: f64 = if (upper as i32) != 0 {
        (base - num((*s).level, c"floorThickness".as_ptr().cast_mut()))
    } else {
        base
    };
    if (*r).edges.is_null() || top >= wall_bottom - 0.01f64 {
        return;
    }
    {
        let mut j: i32 = 0;
        'cycle1: while j < (*r).n {
            {
                let edge: Stretch = *(*(*s).faces)
                    .edge
                    .offset(((*(*r).edges.offset(j as isize)) / 2) as isize);
                let wall: *mut Json = edge.wall;
                let a: V = *(*r).p.offset(j as isize);
                let b: V = *(*r).p.offset(((j + 1) % (*r).n) as isize);
                if dist(a, b) < 0.01f64
                    || !object_visible((*s).plan, wall, c"walls".as_ptr().cast_mut(), true)
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let divider: bool = (is(
                    wall,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || (is(
                        wall,
                        c"kind".as_ptr().cast_mut(),
                        c"railing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        wall,
                        c"kind".as_ptr().cast_mut(),
                        c"deck-railing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0;
                let mut slot: [i8; 128] = [0; 128];
                face_slot(
                    (*s).faces,
                    wall,
                    edge.left == (*s).room,
                    (*s).room,
                    &raw mut slot as *mut i8,
                );
                let mat: u32 = if (divider as i32) != 0 {
                    finish0
                } else {
                    finish(s, wall, &raw mut slot as *mut i8, 16052454u32)
                };
                quad(
                    s,
                    xyz(a, top),
                    xyz(b, top),
                    xyz(b, wall_bottom),
                    xyz(a, wall_bottom),
                    mat,
                );
            }
            j += 1;
        }
    }
}

unsafe fn foundation_objects(s: *mut Scene, l: *mut Json, rooms: *mut Faces) {
    let p: *mut Json = (*s).plan;
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let base: f64 = num(l, c"elevation".as_ptr().cast_mut());
    let slabs: *mut Json = get(p, c"slabs".as_ptr().cast_mut());
    let piers: *mut Json = get(p, c"piers".as_ptr().cast_mut());
    if !(*s).framing {
        {
            let mut i: i32 = 0;
            while i < count(slabs) {
                {
                    let o: *mut Json = at(slabs, i);
                    if (is(o, c"levelId".as_ptr().cast_mut(), id(l)) as i32) != 0
                        && (object_visible(p, o, c"slabs".as_ptr().cast_mut(), true) as i32) != 0
                    {
                        scene_part(s, o, c"slabs".as_ptr().cast_mut());
                        slab_model(s, o, base, null_mut::<Json>());
                    }
                }
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(piers) {
                {
                    let o: *mut Json = at(piers, i);
                    if !is(o, c"levelId".as_ptr().cast_mut(), id(l))
                        || !object_visible(p, o, c"footings".as_ptr().cast_mut(), true)
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    scene_part(s, o, c"footings".as_ptr().cast_mut());
                    let mut q: [V; 32] = [zeroed::<V>(); 32];
                    let n: i32 = pier_outline(o, &raw mut q as *mut V);
                    surface(
                        s,
                        &raw mut q as *mut V,
                        n,
                        base + num(o, c"top".as_ptr().cast_mut()),
                        number(
                            o,
                            c"height".as_ptr().cast_mut(),
                            (if (is(
                                o,
                                c"shape".as_ptr().cast_mut(),
                                c"square".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                            {
                                8
                            } else {
                                24
                            }) as f64,
                        ),
                        null_mut::<Json>(),
                        finish(
                            s,
                            o,
                            c"body".as_ptr().cast_mut(),
                            finish(s, o, c"surface".as_ptr().cast_mut(), 12368562u32),
                        ),
                        null_mut::<Json>(),
                    );
                }
                i += 1;
            }
        }
    }
    if !flag(f, c"built".as_ptr().cast_mut())
        || !object_visible(p, f, c"foundation".as_ptr().cast_mut(), true)
    {
        return;
    }
    scene_part(s, f, c"foundation".as_ptr().cast_mut());
    if (is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut()) as i32) != 0
        && !(*s).framing
        && l == site_floor(p)
    {
        let layout: *mut Json = foundation_layout(p);
        let rings: *mut Json = get(layout, c"loops".as_ptr().cast_mut());
        let garages: *mut Json = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < (*rooms).n {
                {
                    let r: *mut Room = (*rooms).room.offset(i as isize);
                    if (strcmp(
                        room_kind((*s).lib, p, (*r).tag),
                        c"garage".as_ptr().cast_mut(),
                    ) == 0
                        && number(f, c"garageDrop".as_ptr().cast_mut(), 4.0f64) > 0.0f64)
                        || room_floor_offset((*r).tag) < (-0.001f64)
                    {
                        push(garages, ring_points((*r).p, (*r).n));
                    }
                }
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < count(rings) {
                {
                    let o: *mut Json = monolithic_slab(p, at(rings, i));
                    slab_model(
                        s,
                        o,
                        base - (if (visible(p, c"floors".as_ptr().cast_mut(), true) as i32) != 0 {
                            0.0625f64
                        } else {
                            0.0f64
                        }),
                        garages,
                    );
                    drop(o);
                }
                i += 1;
            }
        }
        let bearing: *mut Json = get(layout, c"bearing".as_ptr().cast_mut());
        if visible(p, c"footings".as_ptr().cast_mut(), true) {
            {
                let mut k: i32 = 0;
                while k < count(bearing) {
                    {
                        let line: *mut Json = at(bearing, k);
                        beam(
                            s,
                            pt(line, c"a".as_ptr().cast_mut()),
                            pt(line, c"b".as_ptr().cast_mut()),
                            number(f, c"footingWidth".as_ptr().cast_mut(), 16.0f64),
                            base - number(f, c"slabEdgeDepth".as_ptr().cast_mut(), 20.0f64),
                            base - number(f, c"slabThickness".as_ptr().cast_mut(), 4.0f64),
                            finish(s, f, c"surface".as_ptr().cast_mut(), 11184294u32),
                        );
                    }
                    k += 1;
                }
            }
        }
        drop(garages);
        drop(layout);
    } else if (is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut()) as i32) != 0
        && (is(f, c"levelId".as_ptr().cast_mut(), id(l)) as i32) != 0
    {
        let layout: *mut Json = foundation_layout(p);
        let beams: *mut Json = get(layout, c"beams".as_ptr().cast_mut());
        let pads: *mut Json = get(layout, c"piers".as_ptr().cast_mut());
        let z: f64 = base + num(l, c"height".as_ptr().cast_mut());
        let d: f64 = number(f, c"pierDiameter".as_ptr().cast_mut(), 12.0f64);
        let concrete: f64 = fmin(
            number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p)) + 8.0f64,
            z - 11.25f64,
        );
        {
            let mut i: i32 = 0;
            while i < count(beams) {
                {
                    let o: *mut Json = at(beams, i);
                    beam(
                        s,
                        pt(o, c"a".as_ptr().cast_mut()),
                        pt(o, c"b".as_ptr().cast_mut()),
                        4.5f64,
                        z - 9.25f64,
                        z,
                        finish(s, f, c"beam".as_ptr().cast_mut(), 12360046u32),
                    );
                }
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < count(pads) {
                {
                    let o: *mut Json = at(pads, i);
                    let mut q: [V; 32] = [zeroed::<V>(); 32];
                    setnum(o, c"width".as_ptr().cast_mut(), d);
                    footprint(
                        xy(o),
                        0.0f64,
                        pier_pad(f),
                        pier_pad(f),
                        &raw mut q as *mut V,
                    );
                    if visible(p, c"footings".as_ptr().cast_mut(), true) {
                        let pad: u32 = finish(s, f, c"footing".as_ptr().cast_mut(), 12039339u32);
                        block(
                            s,
                            &raw mut q as *mut V,
                            base - number(f, c"footingDepth".as_ptr().cast_mut(), 8.0f64),
                            base,
                            pad,
                            pad,
                        );
                    }
                    let n: i32 = pier_outline(o, &raw mut q as *mut V);
                    if concrete > base {
                        surface(
                            s,
                            &raw mut q as *mut V,
                            n,
                            concrete,
                            concrete - base,
                            null_mut::<Json>(),
                            finish(s, f, c"pier".as_ptr().cast_mut(), 12236462u32),
                            null_mut::<Json>(),
                        );
                    }
                    footprint(xy(o), 0.0f64, 5.5f64, 5.5f64, &raw mut q as *mut V);
                    let post: u32 = finish(s, f, c"post".as_ptr().cast_mut(), 12031593u32);
                    block(s, &raw mut q as *mut V, concrete, z - 9.25f64, post, post);
                }
                i += 1;
            }
        }
        drop(layout);
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Vertical {
    pub s: *mut Scene,
    pub origin: V,
    pub along: V,
    pub in_: V,
}
unsafe fn local_vertical(frame: *mut Vertical, q: V3) -> V3 {
    return xyz(
        add(
            (*frame).origin,
            add(mul((*frame).along, q.x), mul((*frame).in_, q.y)),
        ),
        q.z,
    );
}

unsafe extern "C" fn local_face(ctx: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    let v0: *mut Vertical = ctx as *mut Vertical;
    tri(
        (*v0).s,
        local_vertical(v0, a),
        local_vertical(v0, b),
        local_vertical(v0, c),
        rgb,
    );
}

unsafe fn vertical_panel(
    s: *mut Scene,
    c: V,
    axis: V,
    normal: V,
    q: *mut V,
    n: i32,
    holes: *mut Json,
    depth: f64,
    rgb: u32,
) {
    let mut transform: Vertical = Vertical {
        s: s,
        origin: c,
        along: axis,
        in_: normal,
    };
    if (*s).section_solid {
        (*s).cut_index += 1;
    }
    let mut copy0: Scene = *s;
    copy0.user = &raw mut transform as *mut c_void;
    copy0.triangle = local_face as *mut c_void;
    surface(
        &raw mut copy0,
        q,
        n,
        depth,
        depth,
        null_mut::<Json>(),
        rgb,
        holes,
    );
}

unsafe fn local_box(f: Vertical, x: f64, x1: f64, y: f64, y1: f64, z: f64, z1: f64, rgb: u32) {
    let c: V = add(f.origin, mul(f.in_, (z + z1) * 0.5f64));
    beam(
        f.s,
        add(c, mul(f.along, x)),
        add(c, mul(f.along, x1)),
        z1 - z,
        y,
        y1,
        rgb,
    );
}

unsafe fn dormer_body(s: *mut Scene, r: *mut Json, o: *mut Json, data: *mut Json) {
    let front: *mut Json = get(data, c"front".as_ptr().cast_mut());
    let n: i32 = count(front);
    if n < 3 || n > 32 {
        return;
    }
    let c: V = pt(o, c"at".as_ptr().cast_mut());
    let u: V = unit(pt(r, c"up".as_ptr().cast_mut()));
    let a: V = perp(u);
    let h: f64 = num(data, c"base".as_ptr().cast_mut());
    let plate: f64 = num(data, c"plate".as_ptr().cast_mut());
    let span: f64 = num(data, c"cheek".as_ptr().cast_mut());
    let edge: f64 = roof_z(r, add(c, mul(u, span)));
    let half: f64 = fmax(12.0f64, number(o, c"width".as_ptr().cast_mut(), 66.0f64)) * 0.5f64;
    let ww: f64 = num(data, c"windowWidth".as_ptr().cast_mut()) * 0.5f64;
    let wh: f64 = num(data, c"windowHeight".as_ptr().cast_mut());
    let mut f: [V; 32] = [zeroed::<V>(); 32];
    let mut side: [V; 4] = [
        V {
            x: 0.0f64,
            y: h - 1.5f64,
        },
        V {
            x: span,
            y: edge - 1.5f64,
        },
        V { x: span, y: edge },
        V {
            x: 0.0f64,
            y: plate,
        },
    ];
    {
        let mut j: i32 = 0;
        while j < count(front) {
            (*(&raw mut f as *mut V).offset(j as isize)) = xy(at(front, j));
            j += 1;
        }
    }
    let paint: u32 = surface_finish(
        s,
        o,
        c"walls".as_ptr().cast_mut(),
        exterior_finish((*s).lib, (*s).plan, (*s).faces),
        15657180u32,
    );
    let sill: f64 = num(data, c"sill".as_ptr().cast_mut());
    let top: f64 = sill + wh;
    let mut holes: *mut Json = null_mut::<Json>();
    if ww > 0.0f64 {
        let mut opening: [V; 4] = [
            V { x: -ww, y: sill },
            V { x: ww, y: sill },
            V { x: ww, y: top },
            V { x: -ww, y: top },
        ];
        holes = node(ARRAY);
        push(holes, ring_points(&raw mut opening as *mut V, 4));
    }
    vertical_panel(s, c, a, u, &raw mut f as *mut V, n, holes, 4.5f64, paint);
    drop(holes);
    {
        let mut sign: i32 = -1i32;
        while sign <= 1 {
            vertical_panel(
                s,
                add(c, mul(a, (sign as f64) * half)),
                u,
                mul(a, -sign as f64),
                &raw mut side as *mut V,
                4,
                null_mut::<Json>(),
                4.5f64,
                paint,
            );
            sign += 2;
        }
    }
    if ww <= 0.0f64 {
        return;
    }
    let frame: u32 = finish(s, o, c"frame".as_ptr().cast_mut(), 16052972u32);
    let trim: u32 = finish(s, o, c"trim".as_ptr().cast_mut(), 16645111u32);
    let mut v0: Vertical = Vertical {
        s: s,
        origin: c,
        along: a,
        in_: u,
    };
    local_box(v0, -ww, (-ww) + 2.0f64, sill, top, 0.5f64, 3.0f64, frame);
    local_box(v0, ww - 2.0f64, ww, sill, top, 0.5f64, 3.0f64, frame);
    local_box(
        v0,
        (-ww) + 2.0f64,
        ww - 2.0f64,
        sill,
        sill + 2.0f64,
        0.5f64,
        3.0f64,
        frame,
    );
    local_box(
        v0,
        (-ww) + 2.0f64,
        ww - 2.0f64,
        top - 2.0f64,
        top,
        0.5f64,
        3.0f64,
        frame,
    );
    local_box(
        v0,
        (-ww) + 2.0f64,
        ww - 2.0f64,
        (sill + wh * 0.5f64) - 0.75f64,
        sill + wh * 0.5f64 + 0.75f64,
        0.3f64,
        2.5f64,
        frame,
    );
    local_box(
        v0,
        (-ww) - 3.0f64,
        -ww,
        sill - 1.0f64,
        top + 3.0f64,
        -0.75f64,
        0.0f64,
        trim,
    );
    local_box(
        v0,
        ww,
        ww + 3.0f64,
        sill - 1.0f64,
        top + 3.0f64,
        -0.75f64,
        0.0f64,
        trim,
    );
    local_box(v0, -ww, ww, top, top + 3.0f64, -0.75f64, 0.0f64, trim);
    local_box(
        v0,
        (-ww) - 4.0f64,
        ww + 4.0f64,
        sill - 1.5f64,
        sill,
        -1.75f64,
        1.0f64,
        trim,
    );
    let mut glass: Scene = *s;
    if !(*s).glass.is_null() {
        glass.triangle = (*s).glass;
    }
    v0.s = &raw mut glass;
    local_box(
        v0,
        (-ww) + 2.0f64,
        ww - 2.0f64,
        sill + 2.0f64,
        top - 2.0f64,
        1.6f64,
        1.85f64,
        finish(s, o, c"glass".as_ptr().cast_mut(), 11388626u32),
    );
}

unsafe fn skylight_point(r: *mut Json, p: V, z: f64) -> V3 {
    let slope: f64 = num(r, c"pitch".as_ptr().cast_mut()) / 12.0f64;
    let d: f64 = z / hypot(1.0f64, slope);
    return xyz(
        sub(p, mul(pt(r, c"up".as_ptr().cast_mut()), slope * d)),
        roof_z(r, p) + d,
    );
}

unsafe fn skylight_rim(
    s: *mut Scene,
    r: *mut Json,
    q: *mut V,
    n: i32,
    thickness: f64,
    lo: f64,
    hi: f64,
    color0: u32,
) {
    let mut out: [V; 24] = [zeroed::<V>(); 24];
    if !offset_ring(q, n, -thickness, &raw mut out as *mut V) {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let j: i32 = (i + 1) % n;
                let mut pts: [V; 4] = [
                    *q.offset(i as isize),
                    *q.offset(j as isize),
                    *(&raw mut out as *mut V).offset(j as isize),
                    *(&raw mut out as *mut V).offset(i as isize),
                ];
                let mut a: [V3; 4] = [zeroed::<V3>(); 4];
                let mut b: [V3; 4] = [zeroed::<V3>(); 4];
                {
                    let mut k: i32 = 0;
                    while k < 4 {
                        {
                            (*(&raw mut a as *mut V3).offset(k as isize)) =
                                skylight_point(r, *(&raw mut pts as *mut V).offset(k as isize), lo);
                            (*(&raw mut b as *mut V3).offset(k as isize)) =
                                skylight_point(r, *(&raw mut pts as *mut V).offset(k as isize), hi);
                        }
                        k += 1;
                    }
                }
                quad(
                    s,
                    *(&raw mut b as *mut V3).offset(0isize),
                    *(&raw mut b as *mut V3).offset(1isize),
                    *(&raw mut b as *mut V3).offset(2isize),
                    *(&raw mut b as *mut V3).offset(3isize),
                    color0,
                );
                quad(
                    s,
                    *(&raw mut a as *mut V3).offset(0isize),
                    *(&raw mut a as *mut V3).offset(3isize),
                    *(&raw mut a as *mut V3).offset(2isize),
                    *(&raw mut a as *mut V3).offset(1isize),
                    color0,
                );
                quad(
                    s,
                    *(&raw mut a as *mut V3).offset(0isize),
                    *(&raw mut a as *mut V3).offset(1isize),
                    *(&raw mut b as *mut V3).offset(1isize),
                    *(&raw mut b as *mut V3).offset(0isize),
                    color0,
                );
                quad(
                    s,
                    *(&raw mut a as *mut V3).offset(3isize),
                    *(&raw mut b as *mut V3).offset(3isize),
                    *(&raw mut b as *mut V3).offset(2isize),
                    *(&raw mut a as *mut V3).offset(2isize),
                    color0,
                );
            }
            i += 1;
        }
    }
}

unsafe fn roof_windows(
    s: *mut Scene,
    level: *mut Json,
    rooms: *mut Faces,
    ceiling_holes: *mut *mut Json,
) {
    let p: *mut Json = (*s).plan;
    let dormers: *mut Json = get(p, c"dormers".as_ptr().cast_mut());
    let sky: *mut Json = get(p, c"skylights".as_ptr().cast_mut());
    if (*s).framing {
        return;
    }
    if !(*s).omit_roofs {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(dormers) {
                {
                    let dm: *mut Json = at(dormers, i);
                    if !is(dm, c"levelId".as_ptr().cast_mut(), id(level))
                        || !object_visible(p, dm, c"roof".as_ptr().cast_mut(), true)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let r: *mut Json = roof_at(
                        p,
                        id(level),
                        pt(dm, c"at".as_ptr().cast_mut()),
                        text(dm, c"planeId".as_ptr().cast_mut()),
                    );
                    let data: *mut Json = dormer_model(p, dm, r);
                    scene_part(s, dm, c"roof".as_ptr().cast_mut());
                    if !data.is_null() {
                        dormer_body(s, r, dm, data);
                    }
                    drop(data);
                }
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(sky) {
            {
                let o: *mut Json = at(sky, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let c: V = pt(o, c"center".as_ptr().cast_mut());
                let mut q: [V; 24] = [zeroed::<V>(); 24];
                let mut inset: [V; 24] = [zeroed::<V>(); 24];
                let r: *mut Json =
                    roof_at(p, id(level), c, text(o, c"planeId".as_ptr().cast_mut()));
                if r.is_null() {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let n: i32 = sky_outline(o, r, &raw mut q as *mut V);
                scene_part(s, o, c"roof".as_ptr().cast_mut());
                if !(*s).omit_roofs
                    && !flag(o, c"hole".as_ptr().cast_mut())
                    && (object_visible(p, o, c"roof".as_ptr().cast_mut(), true) as i32) != 0
                {
                    let z: f64 = clamp(
                        number(o, c"curb".as_ptr().cast_mut(), 5.0f64),
                        0.25f64,
                        96.0f64,
                    );
                    let frame: u32 = finish(s, o, c"frame".as_ptr().cast_mut(), 4801080u32);
                    if !offset_ring(&raw mut q as *mut V, n, 1.25f64, &raw mut inset as *mut V) {
                        memcpy(
                            (&raw mut inset as *mut V) as *mut c_void,
                            (&raw mut q as *mut V) as *mut c_void,
                            ((n as usize) * size_of::<V>()),
                        );
                    }
                    skylight_rim(s, r, &raw mut q as *mut V, n, 1.5f64, -0.5f64, z, frame);
                    skylight_rim(
                        s,
                        r,
                        &raw mut inset as *mut V,
                        n,
                        3.25f64,
                        z,
                        z + 1.5f64,
                        frame,
                    );
                    let mut glass: Scene = *s;
                    if !(*s).glass.is_null() {
                        glass.triangle = (*s).glass;
                    }
                    {
                        let mut j: i32 = 0;
                        while j < n {
                            tri(
                                &raw mut glass,
                                skylight_point(r, c, z + 0.9f64),
                                skylight_point(
                                    r,
                                    *(&raw mut inset as *mut V).offset(j as isize),
                                    z + 0.9f64,
                                ),
                                skylight_point(
                                    r,
                                    *(&raw mut inset as *mut V).offset(((j + 1) % n) as isize),
                                    z + 0.9f64,
                                ),
                                finish(s, o, c"glass".as_ptr().cast_mut(), 8888236u32),
                            );
                            j += 1;
                        }
                    }
                }
                if !(*s).ceilings
                    || !visible(p, c"ceilings".as_ptr().cast_mut(), true)
                    || !flag(o, c"shaft".as_ptr().cast_mut())
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if (*ceiling_holes).is_null() {
                    (*ceiling_holes) = node(ARRAY);
                }
                push(*ceiling_holes, ring_points(&raw mut q as *mut V, n));
                let at0: i32 = room_at(rooms, c);
                let base: f64 = num(level, c"elevation".as_ptr().cast_mut())
                    + ceiling_base(rooms, at0, num(level, c"height".as_ptr().cast_mut()));
                let paint: u32 = finish(
                    s,
                    o,
                    c"shaft".as_ptr().cast_mut(),
                    plan_color(
                        (*s).lib,
                        (*s).plan,
                        text(settings(p), c"roofCeilingMaterial".as_ptr().cast_mut()),
                        16776437u32,
                    ),
                );
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < n {
                        {
                            let a: V = *(&raw mut q as *mut V).offset(j as isize);
                            let b: V = *(&raw mut q as *mut V).offset(((j + 1) % n) as isize);
                            let za: f64 = roof_z(r, a) - num(r, c"thickness".as_ptr().cast_mut());
                            let zb: f64 = roof_z(r, b) - num(r, c"thickness".as_ptr().cast_mut());
                            if fmax(za, zb) <= base {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            quad(
                                s,
                                xyz(a, base),
                                xyz(b, base),
                                xyz(b, fmax(zb, base)),
                                xyz(a, fmax(za, base)),
                                paint,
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

unsafe fn gutter_pipe(s: *mut Scene, e: RoofLine, end: bool, grade: f64, paint: u32) {
    let along0: V = perp(e.out);
    let corner: V = if (end as i32) != 0 { e.b } else { e.a };
    let mut inset: f64 = fmin(dist(e.a, e.b) * 0.4f64, 12.0f64);
    if !e.wall.is_null() {
        let u: V = unit(vec(e.wall));
        let x: f64 = dot(sub(corner, pt(e.wall, c"a".as_ptr().cast_mut())), u);
        inset = fmin(
            dist(e.a, e.b) * 0.4f64,
            fmax(0.0f64, fmax(-x, x - length(vec(e.wall)))) + 4.0f64,
        );
    }
    let p: V = add(
        corner,
        mul(along0, if (end as i32) != 0 { (-inset) } else { inset }),
    );
    let a: V = add(p, mul(e.out, 3.5f64));
    let b: V = add(p, mul(e.out, 2.0f64 - e.overhang));
    let z: f64 = (e.ha + e.hb) * 0.5f64 - 4.0f64;
    let h: f64 = z - fmax(8.0f64, 0.4f64 * e.overhang);
    if h <= grade + 9.0f64 {
        return;
    }
    beam(
        s,
        sub(a, along0),
        add(a, along0),
        3.0f64,
        z - 4.0f64,
        z,
        paint,
    );
    pitched_beam(s, a, b, z - 2.0f64, h, 3.0f64, 3.0f64, paint);
    beam(
        s,
        sub(b, along0),
        add(b, along0),
        3.0f64,
        grade + 6.0f64,
        h,
        paint,
    );
    pitched_beam(
        s,
        b,
        add(b, mul(e.out, 8.0f64)),
        grade + 9.0f64,
        grade + 5.0f64,
        3.0f64,
        3.0f64,
        paint,
    );
}

unsafe fn gutter_model(s: *mut Scene, e: RoofLine, paint: u32) {
    let cfg: *mut Json = settings((*s).plan);
    let mut section: [V; 32] = [zeroed::<V>(); 32];
    let mut n: i32 = 0;
    if is(
        cfg,
        c"roofGutterStyle".as_ptr().cast_mut(),
        c"half-round".as_ptr().cast_mut(),
    ) {
        {
            let mut k: i32 = 0;
            while k <= 16 {
                {
                    let a: f64 = (3.141592653589793f64 * (k as f64)) / 16.0f64;
                    (*(&raw mut section as *mut V).offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = v(4.0f64 - 3.0f64 * cos(a), (-1.25f64) - 3.0f64 * sin(a));
                }
                k += 1;
            }
        }
    } else {
        let mut kstyle: [V; 11] = [
            V {
                x: 1.0f64,
                y: -0.75f64,
            },
            V {
                x: 1.0f64,
                y: -5i32 as f64,
            },
            V {
                x: 4.1f64,
                y: -5i32 as f64,
            },
            V {
                x: 4.1f64,
                y: -4.4f64,
            },
            V {
                x: 4.6f64,
                y: -4.2f64,
            },
            V {
                x: 4.75f64,
                y: -3.4f64,
            },
            V {
                x: 5.5f64,
                y: -2.8f64,
            },
            V {
                x: 5.7f64,
                y: -2.25f64,
            },
            V {
                x: 6.1f64,
                y: -2.25f64,
            },
            V {
                x: 6.1f64,
                y: -1.1f64,
            },
            V {
                x: 5.25f64,
                y: -1.1f64,
            },
        ];
        n = ((size_of::<[V; 11]>() / size_of::<V>()) as i32);
        memcpy(
            (&raw mut section as *mut V) as *mut c_void,
            (&raw mut kstyle as *mut V) as *mut c_void,
            size_of::<[V; 11]>(),
        );
    }
    let mut prev: [V3; 2] = [zeroed::<V3>(); 2];
    {
        let mut j: i32 = 0;
        while j < n {
            {
                let v0: V = *(&raw mut section as *mut V).offset(j as isize);
                let x: V3 = xyz(add(e.a, mul(e.ma, v0.x)), e.ha + v0.y);
                let y: V3 = xyz(add(e.b, mul(e.mb, v0.x)), e.hb + v0.y);
                if j != 0 {
                    quad(
                        s,
                        *(&raw mut prev as *mut V3).offset(0isize),
                        *(&raw mut prev as *mut V3).offset(1isize),
                        y,
                        x,
                        paint,
                    );
                    if e.down_a {
                        tri(
                            s,
                            xyz(add(e.a, mul(e.ma, 3.5f64)), e.ha - 2.5f64),
                            *(&raw mut prev as *mut V3).offset(0isize),
                            x,
                            paint,
                        );
                    }
                    if e.down_b {
                        tri(
                            s,
                            xyz(add(e.b, mul(e.mb, 3.5f64)), e.hb - 2.5f64),
                            y,
                            *(&raw mut prev as *mut V3).offset(1isize),
                            paint,
                        );
                    }
                }
                (*(&raw mut prev as *mut V3).offset(0isize)) = x;
                (*(&raw mut prev as *mut V3).offset(1isize)) = y;
            }
            j += 1;
        }
    }
    let grade: f64 = number(
        cfg,
        c"grade".as_ptr().cast_mut(),
        number(
            get((*s).plan, c"foundation".as_ptr().cast_mut()),
            c"grade".as_ptr().cast_mut(),
            -12i32 as f64,
        ),
    );
    if e.down_a {
        gutter_pipe(s, e, false, grade, paint);
    }
    if e.down_b {
        gutter_pipe(s, e, true, grade, paint);
    }
}

unsafe fn roof_trim(s: *mut Scene, level: *mut Json) {
    if ((*s).omit_roofs as i32) != 0 || ((*s).framing as i32) != 0 {
        return;
    }
    let p: *mut Json = (*s).plan;
    let cfg: *mut Json = settings(p);
    let mut lines: *mut RoofLine = null_mut::<RoofLine>();
    let n: i32 = roof_lines(p, level, &raw mut lines);
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let e: RoofLine = *lines.offset(i as isize);
                let r: *mut Json = e.plane;
                let opt: *mut Json = get(r, c"options".as_ptr().cast_mut());
                let owner: *mut Json = if !get(r, c"dormerId".as_ptr().cast_mut()).is_null() {
                    find_id(
                        get(p, c"dormers".as_ptr().cast_mut()),
                        text(r, c"dormerId".as_ptr().cast_mut()),
                    )
                } else {
                    r
                };
                if !object_visible(p, owner, c"roof".as_ptr().cast_mut(), true) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let u: V = e.out;
                let axis: V = perp(u);
                let fascia: u32 = finish(
                    s,
                    owner,
                    c"fascia".as_ptr().cast_mut(),
                    plan_color(
                        (*s).lib,
                        (*s).plan,
                        text(cfg, c"roofFasciaMaterial".as_ptr().cast_mut()),
                        16118764u32,
                    ),
                );
                let soffit: u32 = finish(
                    s,
                    owner,
                    c"soffit".as_ptr().cast_mut(),
                    plan_color(
                        (*s).lib,
                        (*s).plan,
                        text(cfg, c"roofSoffitMaterial".as_ptr().cast_mut()),
                        15856105u32,
                    ),
                );
                let cover: u32 = finish(
                    s,
                    r,
                    c"surface".as_ptr().cast_mut(),
                    plan_color(
                        (*s).lib,
                        (*s).plan,
                        text(r, c"material".as_ptr().cast_mut()),
                        6510161u32,
                    ),
                );
                if e.kind == EDGE_RIDGE || e.kind == EDGE_HIP {
                    if !roof_option(cfg, r, c"ridgeCaps".as_ptr().cast_mut()) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    {
                        let mut k: i32 = -1i32;
                        while k <= 1 {
                            {
                                let face: *mut Json = if k < 0 { r } else { e.other };
                                let a: V = add(e.a, mul(u, (k as f64) * 5.5f64));
                                let b: V = add(e.b, mul(u, (k as f64) * 5.5f64));
                                quad(
                                    s,
                                    xyz(e.a, e.ha + 1.0f64),
                                    xyz(e.b, e.hb + 1.0f64),
                                    xyz(b, roof_z(face, b) + 0.25f64),
                                    xyz(a, roof_z(face, a) + 0.25f64),
                                    cover,
                                );
                            }
                            k += 2;
                        }
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if e.kind > EDGE_TOP {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let h: f64 = clamp(
                    number(cfg, c"fasciaHeight".as_ptr().cast_mut(), 7.25f64),
                    1.0f64,
                    120.0f64,
                );
                let square: bool = is(
                    if !get(opt, c"cut".as_ptr().cast_mut()).is_null() {
                        opt
                    } else {
                        cfg
                    },
                    if !get(opt, c"cut".as_ptr().cast_mut()).is_null() {
                        c"cut".as_ptr().cast_mut()
                    } else {
                        c"roofCut".as_ptr().cast_mut()
                    },
                    c"square".as_ptr().cast_mut(),
                );
                let swing: f64 = if (square as i32) != 0 && e.kind == EDGE_EAVE {
                    ((h * num(r, c"pitch".as_ptr().cast_mut())) / 12.0f64)
                } else {
                    0.0f64
                };
                let dh: f64 = if swing > 0.0f64 {
                    (h / hypot(1.0f64, num(r, c"pitch".as_ptr().cast_mut()) / 12.0f64))
                } else {
                    h
                };
                let a: V = add(e.a, mul(u, 0.5f64));
                let b: V = add(e.b, mul(u, 0.5f64));
                if swing == 0.0 {
                    pitched_beam(s, a, b, e.ha, e.hb, 1.0f64, dh, fascia);
                } else {
                    let ha: V = add(e.a, u);
                    let hb: V = add(e.b, u);
                    let shift: V = mul(u, ((-dh) * num(r, c"pitch".as_ptr().cast_mut())) / 12.0f64);
                    let mut q: [V; 4] = [e.a, e.b, hb, ha];
                    let mut z: [f64; 4] = [e.ha, e.hb, e.hb, e.ha];
                    {
                        let mut k: i32 = 0;
                        while k < 4 {
                            {
                                let j: i32 = (k + 1) % 4;
                                quad(
                                    s,
                                    xyz(
                                        *(&raw mut q as *mut V).offset(k as isize),
                                        *(&raw mut z as *mut f64).offset(k as isize),
                                    ),
                                    xyz(
                                        *(&raw mut q as *mut V).offset(j as isize),
                                        *(&raw mut z as *mut f64).offset(j as isize),
                                    ),
                                    xyz(
                                        add(*(&raw mut q as *mut V).offset(j as isize), shift),
                                        (*(&raw mut z as *mut f64).offset(j as isize)) - dh,
                                    ),
                                    xyz(
                                        add(*(&raw mut q as *mut V).offset(k as isize), shift),
                                        (*(&raw mut z as *mut f64).offset(k as isize)) - dh,
                                    ),
                                    fascia,
                                );
                            }
                            k += 1;
                        }
                    }
                    quad(
                        s,
                        xyz(add(ha, shift), e.ha - dh),
                        xyz(add(hb, shift), e.hb - dh),
                        xyz(add(e.b, shift), e.hb - dh),
                        xyz(add(e.a, shift), e.ha - dh),
                        fascia,
                    );
                }
                if e.kind != EDGE_TOP
                    && (roof_option(cfg, r, c"shadowBoards".as_ptr().cast_mut()) as i32) != 0
                {
                    pitched_beam(
                        s,
                        add(a, u),
                        add(b, u),
                        e.ha + 0.5f64,
                        e.hb + 0.5f64,
                        1.0f64,
                        number(cfg, c"roofShadowBoardHeight".as_ptr().cast_mut(), 3.5f64),
                        fascia,
                    );
                }
                if e.kind == EDGE_TOP && get(r, c"dormerId".as_ptr().cast_mut()).is_null() {
                    let mut spans: [Range1; 64] = [zeroed::<Range1>(); 64];
                    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
                    {
                        let mut j: i32 = 0;
                        'cycle4: while j < count(planes) {
                            {
                                let other: *mut Json = at(planes, j);
                                if r == other
                                    || !is(other, c"levelId".as_ptr().cast_mut(), id(level))
                                    || !get(other, c"dormerId".as_ptr().cast_mut()).is_null()
                                {
                                    {
                                        j += 1;
                                        continue 'cycle4;
                                    }
                                }
                                let m: i32 = ring_spans(
                                    get(other, c"outline".as_ptr().cast_mut()),
                                    e.a,
                                    axis,
                                    0.0f64,
                                    dist(e.a, e.b),
                                    &raw mut spans as *mut Range1,
                                    ((size_of::<[Range1; 64]>() / size_of::<Range1>()) as i32),
                                );
                                {
                                    let mut k: i32 = 0;
                                    while k < m {
                                        {
                                            let x: V = add(
                                                e.a,
                                                mul(
                                                    axis,
                                                    (*(&raw mut spans as *mut Range1)
                                                        .offset(k as isize))
                                                    .lo,
                                                ),
                                            );
                                            let y: V = add(
                                                e.a,
                                                mul(
                                                    axis,
                                                    (*(&raw mut spans as *mut Range1)
                                                        .offset(k as isize))
                                                    .hi,
                                                ),
                                            );
                                            let h0: f64 = roof_z(other, x)
                                                - num(other, c"thickness".as_ptr().cast_mut());
                                            let h1: f64 = roof_z(other, y)
                                                - num(other, c"thickness".as_ptr().cast_mut());
                                            if fmax(h0, h1) > e.ha + 0.5f64 {
                                                quad(
                                                    s,
                                                    xyz(x, e.ha),
                                                    xyz(y, e.ha),
                                                    xyz(y, fmax(h1, e.ha)),
                                                    xyz(x, fmax(h0, e.ha)),
                                                    15657180u32,
                                                );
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
                if e.kind != EDGE_EAVE {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if e.gutter {
                    gutter_model(
                        s,
                        e,
                        finish(
                            s,
                            owner,
                            c"gutter".as_ptr().cast_mut(),
                            plan_color(
                                (*s).lib,
                                (*s).plan,
                                text(cfg, c"roofGutterMaterial".as_ptr().cast_mut()),
                                16185078u32,
                            ),
                        ),
                    );
                }
                if e.overhang < 0.05f64 || !get(r, c"dormerId".as_ptr().cast_mut()).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut start: V = e.a;
                let mut end: V = e.b;
                if (roof_option(cfg, r, c"flushEave".as_ptr().cast_mut()) as i32) != 0
                    && !e.wall.is_null()
                {
                    let lo: V = pt(e.wall, c"a".as_ptr().cast_mut());
                    let hi: V = pt(e.wall, c"b".as_ptr().cast_mut());
                    let x: f64 = dot(sub(lo, e.a), axis);
                    let y: f64 = dot(sub(hi, e.a), axis);
                    start = add(
                        start,
                        mul(
                            axis,
                            fmax(
                                0.0f64,
                                fmin(x, y) - num(e.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64,
                            ),
                        ),
                    );
                    end = sub(
                        end,
                        mul(
                            axis,
                            fmax(
                                0.0f64,
                                dist(e.a, e.b)
                                    - fmax(x, y)
                                    - num(e.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64,
                            ),
                        ),
                    );
                }
                let x: V = sub(start, mul(u, e.overhang));
                let y: V = sub(end, mul(u, e.overhang));
                let boxed: bool = !is(
                    if !get(opt, c"soffit".as_ptr().cast_mut()).is_null() {
                        opt
                    } else {
                        cfg
                    },
                    c"soffit".as_ptr().cast_mut(),
                    c"sloped".as_ptr().cast_mut(),
                );
                let edge: f64 = e.ha - fmax(num(r, c"thickness".as_ptr().cast_mut()), h);
                let wall: f64 = if (boxed as i32) != 0 {
                    edge
                } else {
                    (roof_z(r, x) - num(r, c"thickness".as_ptr().cast_mut()))
                };
                if !roof_option(cfg, r, c"rafterTails".as_ptr().cast_mut()) || (boxed as i32) != 0 {
                    quad(
                        s,
                        xyz(start, edge),
                        xyz(end, edge),
                        xyz(y, wall),
                        xyz(x, wall),
                        soffit,
                    );
                    if boxed {
                        let walltop: f64 = roof_z(r, x) - num(r, c"thickness".as_ptr().cast_mut());
                        tri(s, xyz(start, edge), xyz(x, wall), xyz(x, walltop), soffit);
                        tri(s, xyz(end, edge), xyz(y, walltop), xyz(y, wall), soffit);
                    }
                }
                if (roof_option(cfg, r, c"frieze".as_ptr().cast_mut()) as i32) != 0
                    && !flag(
                        get(e.wall, c"roof".as_ptr().cast_mut()),
                        c"noFrieze".as_ptr().cast_mut(),
                    )
                {
                    let side: V = mul(u, 0.5f64);
                    pitched_beam(
                        s,
                        add(x, side),
                        add(y, side),
                        wall,
                        wall,
                        1.0f64,
                        number(cfg, c"roofFriezeHeight".as_ptr().cast_mut(), 7.25f64),
                        fascia,
                    );
                }
                if roof_option(cfg, r, c"rafterTails".as_ptr().cast_mut()) {
                    let extra: f64 =
                        number(cfg, c"roofRafterTailLength".as_ptr().cast_mut(), 8.0f64);
                    let spacing: f64 = clamp(
                        number(cfg, c"rafterSpacing".as_ptr().cast_mut(), 24.0f64),
                        4.0f64,
                        120.0f64,
                    );
                    {
                        let mut t: f64 = spacing * 0.5f64;
                        while t < e.span && t < spacing * 2048.0f64 {
                            {
                                let from: V = add(e.a, mul(axis, t));
                                let tail: V = add(from, mul(u, extra));
                                let to: V = sub(from, mul(u, e.overhang));
                                pitched_beam(
                                    s,
                                    tail,
                                    to,
                                    roof_z(r, tail) - 1.0f64,
                                    roof_z(r, to) - 1.0f64,
                                    1.5f64,
                                    number(r, c"rafterDepth".as_ptr().cast_mut(), 7.25f64),
                                    12424810u32,
                                );
                            }
                            t += spacing;
                        }
                    }
                }
            }
            i += 1;
        }
    }
    free(lines as *mut c_void);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Hidden {
    pub items: *mut *mut Json,
    pub n: i32,
}
unsafe extern "C" fn pointer_order(first: *mut c_void, second: *mut c_void) -> i32 {
    let a: usize = *(first as *mut *mut Json) as usize;
    let b: usize = *(second as *mut *mut Json) as usize;
    return (((a > b) as i32) - ((a < b) as i32));
}

unsafe fn hidden_walls(s: *mut Scene) -> Hidden {
    let mut h: Hidden = zeroed::<Hidden>();
    if !(*s).hide_facing || (*(*s).faces).edges == 0 {
        return h;
    }
    h.items = (resize(
        null_mut::<c_void>(),
        (((*(*s).faces).edges as usize) * size_of::<*mut Json>()),
    ) as *mut *mut Json);
    {
        let mut j: i32 = 0;
        while j < (*(*s).faces).edges {
            {
                let e: Stretch = *(*(*s).faces).edge.offset(j as isize);
                if facing_span(e, (*s).camera) {
                    (*h.items.offset({
                        let place = &raw mut h.n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = e.wall;
                }
            }
            j += 1;
        }
    }
    qsort(
        h.items as *mut c_void,
        h.n as usize,
        size_of::<*mut Json>(),
        pointer_order as *mut c_void,
    );
    let mut used: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < h.n {
            if used == 0 || (*h.items.offset((used - 1) as isize)) != (*h.items.offset(i as isize))
            {
                (*h.items.offset({
                    let place = &raw mut used;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *h.items.offset(i as isize);
            }
            i += 1;
        }
    }
    h.n = used;
    return h;
}

unsafe fn object_hidden(hidden: Hidden, o: *mut Json) -> bool {
    {
        let mut i: i32 = 0;
        while i < hidden.n {
            if behind_wall(o, *hidden.items.offset(i as isize)) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn scene_build(s: *mut Scene) {
    (*s).room = -1i32;
    (*s).level = site_floor((*s).plan);
    chimney_list(s);
    let p: *mut Json = (*s).plan;
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let own_ground: bool = (*s).ground.is_null();
    if !(*s).framing && (own_ground as i32) != 0 {
        (*s).ground = terrain_field(p);
    }
    let show_site: bool = (*s).top_level.is_null()
        || num((*s).level, c"elevation".as_ptr().cast_mut())
            <= num((*s).top_level, c"elevation".as_ptr().cast_mut());
    if (show_site as i32) != 0
        && !(*s).framing
        && (*s).cut_floor.is_null()
        && !(*s).omit_roofs
        && !(*s).skip_terrain
        && ((*s).only_level.is_null() || strcmp((*s).only_level, id(site_floor(p))) == 0)
        && (visible(p, c"terrain".as_ptr().cast_mut(), true) as i32) != 0
    {
        scene_part(s, null_mut::<Json>(), c"terrain".as_ptr().cast_mut());
        terrain_mesh(p, s, null_mut::<c_void>(), null_mut::<c_void>());
        terrain_skirt(s);
    }
    if (show_site as i32) != 0
        && !(*s).framing
        && ((*s).only_level.is_null() || strcmp((*s).only_level, id(site_floor(p))) == 0)
    {
        landscape_model(s);
    }
    let joints: *mut WallIndex = wall_index(walls);
    let cut_level: *mut Json = if !(*s).cut_floor.is_null() {
        find_id(levels, (*s).cut_floor)
    } else {
        null_mut::<Json>()
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                if !(*s).top_level.is_null()
                    && num(l, c"elevation".as_ptr().cast_mut())
                        > num((*s).top_level, c"elevation".as_ptr().cast_mut())
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !cut_level.is_null() {
                    if num(l, c"elevation".as_ptr().cast_mut())
                        > num(cut_level, c"elevation".as_ptr().cast_mut())
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    (*s).omit_roofs = l == cut_level;
                }
                if !(*s).only_level.is_null() && !(strcmp((*s).only_level, id(l)) == 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let base: f64 = num(l, c"elevation".as_ptr().cast_mut());
                let mut f: Faces = detect(p, id(l));
                (*s).level = l;
                (*s).faces = &raw mut f;
                let mut through: *mut Json = stair_openings(p, i);
                let mut above: *mut Json = (if ((*s).ceilings as i32) != 0 {
                    stair_openings(p, i + 1)
                } else {
                    null_mut::<Json>()
                });
                stack_holes(s, &raw mut through, &raw mut above);
                (*s).section_solid = true;
                roof_windows(s, l, &raw mut f, &raw mut above);
                (*s).section_solid = false;
                let next: *mut Json = at(levels, i + 1);
                let mut upper: Faces = zeroed::<Faces>();
                let mut rises: Profiles = zeroed::<Profiles>();
                let mut sloped: bool = false;
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < f.n {
                        {
                            let c: *mut Json = get(
                                (*f.room.offset(k as isize)).tag,
                                c"ceiling".as_ptr().cast_mut(),
                            );
                            if (is(
                                c,
                                c"type".as_ptr().cast_mut(),
                                c"cathedral".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                                || (is(
                                    c,
                                    c"type".as_ptr().cast_mut(),
                                    c"vaulted".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                            {
                                sloped = true;
                                break 'cycle2;
                            }
                        }
                        k += 1;
                    }
                }
                if ((sloped as i32) != 0 || ((*s).ceilings as i32) != 0)
                    && !next.is_null()
                    && f.n != 0
                {
                    upper = detect(p, id(next));
                }
                if (*s).ceilings {
                    {
                        let mut j: i32 = 0;
                        while j < upper.n {
                            {
                                let r: *mut Room = upper.room.offset(j as isize);
                                if strcmp(
                                    room_kind((*s).lib, p, (*r).tag),
                                    c"open-below".as_ptr().cast_mut(),
                                ) == 0
                                {
                                    if above.is_null() {
                                        above = node(ARRAY);
                                    }
                                    push(above, ring_points((*r).p, (*r).n));
                                }
                            }
                            j += 1;
                        }
                    }
                }
                if !(*s).framing && i > 0 {
                    scene_part(s, null_mut::<Json>(), c"stairs".as_ptr().cast_mut());
                    let mut rails: RailList = zeroed::<RailList>();
                    well_guards(p, i, &raw mut f, &raw mut rails);
                    render_rails(s, &raw mut rails);
                }
                (*s).section_solid = true;
                foundation_objects(s, l, &raw mut f);
                (*s).section_solid = false;
                if !(*s).framing {
                    scene_part(s, null_mut::<Json>(), c"moldings".as_ptr().cast_mut());
                    molding_model(s);
                    scene_part(s, null_mut::<Json>(), c"corner-trim".as_ptr().cast_mut());
                    corner_model(s);
                }
                let foundation: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
                let main_floor: bool = (flag(foundation, c"built".as_ptr().cast_mut()) as i32) != 0
                    && l == site_floor(p);
                let monolithic: bool = (main_floor as i32) != 0
                    && (is(
                        foundation,
                        c"type".as_ptr().cast_mut(),
                        c"slab".as_ptr().cast_mut(),
                    ) as i32)
                        != 0;
                {
                    let mut j: i32 = 0;
                    while j < f.n {
                        {
                            (*s).room = j;
                            let mut r: Room = *f.room.offset(j as isize);
                            let mut floor_z: f64 = base + room_floor_offset(r.tag);
                            let garage: bool = (main_floor as i32) != 0
                                && strcmp(
                                    room_kind((*s).lib, p, r.tag),
                                    c"garage".as_ptr().cast_mut(),
                                ) == 0;
                            if garage {
                                floor_z -=
                                    number(foundation, c"garageDrop".as_ptr().cast_mut(), 4.0f64);
                            }
                            if is_platform(p, r.tag) {
                                scene_part(s, r.tag, c"decks".as_ptr().cast_mut());
                                if object_visible(p, r.tag, c"decks".as_ptr().cast_mut(), true) {
                                    deck_model(s, deck_layout(p, r.tag, &raw mut f, j));
                                }
                            } else if (visible(p, c"floors".as_ptr().cast_mut(), true) as i32) != 0
                                && !(strcmp(
                                    room_kind((*s).lib, p, r.tag),
                                    c"open-below".as_ptr().cast_mut(),
                                ) == 0)
                            {
                                scene_part(s, r.tag, c"floors".as_ptr().cast_mut());
                                if !(*s).framing {
                                    room_platform(
                                        s,
                                        &raw mut r,
                                        through,
                                        floor_z,
                                        i > 0,
                                        monolithic,
                                        garage,
                                    );
                                }
                            }
                            let emit: bool = ((*s).ceilings as i32) != 0
                                && !(*s).framing
                                && (visible(p, c"ceilings".as_ptr().cast_mut(), true) as i32) != 0;
                            scene_part(s, r.tag, c"ceilings".as_ptr().cast_mut());
                            let c: *mut Json = get(r.tag, c"ceiling".as_ptr().cast_mut());
                            if !(*s).framing
                                && ((emit as i32) != 0
                                    || (is(
                                        c,
                                        c"type".as_ptr().cast_mut(),
                                        c"cathedral".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0
                                    || (is(
                                        c,
                                        c"type".as_ptr().cast_mut(),
                                        c"vaulted".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0)
                            {
                                ceiling_model(
                                    s,
                                    l,
                                    &raw mut f,
                                    j,
                                    &raw mut upper,
                                    next,
                                    above,
                                    &raw mut rises,
                                    emit,
                                    null_mut::<RoomMeasure>(),
                                );
                            }
                        }
                        j += 1;
                    }
                }
                (*s).room = -1i32;
                if !(*s).framing {
                    roof_profiles(p, i, &raw mut f, &raw mut rises);
                }
                free_faces(&raw mut upper);
                drop(through);
                drop(above);
                if rises.n != 0 {
                    qsort(
                        rises.items as *mut c_void,
                        rises.n as usize,
                        size_of::<Rise>(),
                        wall_order as *mut c_void,
                    );
                }
                let hidden: Hidden = hidden_walls(s);
                {
                    let mut j: i32 = 0;
                    'cycle5: while j < count(walls) {
                        {
                            let mut w: *mut Json = at(walls, j);
                            if is(
                                w,
                                c"kind".as_ptr().cast_mut(),
                                c"deck-railing".as_ptr().cast_mut(),
                            ) {
                                scene_part(s, w, c"decks".as_ptr().cast_mut());
                                if (is(w, c"levelId".as_ptr().cast_mut(), id(l)) as i32) != 0
                                    && (object_visible(p, w, c"decks".as_ptr().cast_mut(), true)
                                        as i32)
                                        != 0
                                {
                                    deck_model(s, deck_railing(p, w, &raw mut f));
                                }
                                {
                                    j += 1;
                                    continue 'cycle5;
                                }
                            }
                            let footing: bool = is(
                                w,
                                c"kind".as_ptr().cast_mut(),
                                c"slab-footing".as_ptr().cast_mut(),
                            );
                            if ((!(*s).framing
                                || (is(
                                    w,
                                    c"kind".as_ptr().cast_mut(),
                                    c"foundation".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                || (footing as i32) != 0)
                                && (is(w, c"levelId".as_ptr().cast_mut(), id(l)) as i32) != 0
                                && (object_visible(
                                    p,
                                    w,
                                    if (footing as i32) != 0 {
                                        c"foundation".as_ptr().cast_mut()
                                    } else {
                                        c"walls".as_ptr().cast_mut()
                                    },
                                    true,
                                ) as i32)
                                    != 0
                                && (hidden.n == 0
                                    || bsearch(
                                        &raw mut w as *mut c_void,
                                        hidden.items as *mut c_void,
                                        hidden.n as usize,
                                        size_of::<*mut Json>(),
                                        pointer_order as *mut c_void,
                                    )
                                    .is_null()))
                            {
                                (*s).section_solid = true;
                                scene_part(
                                    s,
                                    w,
                                    if (footing as i32) != 0 {
                                        c"foundation".as_ptr().cast_mut()
                                    } else {
                                        c"walls".as_ptr().cast_mut()
                                    },
                                );
                                (*s).cut_index += 1;
                                if !get((*s).opening_hosts, id(w)).is_null() {
                                    (*s).section_solid = false;
                                    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
                                    {
                                        let mut k: i32 = 0;
                                        while k < count(ops) {
                                            {
                                                let o: *mut Json = at(ops, k);
                                                if is(o, c"wallId".as_ptr().cast_mut(), id(w)) {
                                                    opening_model(
                                                        s,
                                                        o,
                                                        w,
                                                        base + num(o, c"sill".as_ptr().cast_mut()),
                                                    );
                                                }
                                            }
                                            k += 1;
                                        }
                                    }
                                } else {
                                    (*s).neighbor_walls = nearby_walls(joints, w);
                                    wall_model(
                                        s,
                                        null_mut::<WallQuery>(),
                                        w,
                                        base,
                                        if i != 0 {
                                            num(l, c"floorThickness".as_ptr().cast_mut())
                                        } else {
                                            0.0f64
                                        },
                                        wall_profile(rises, w),
                                    );
                                    (*s).neighbor_walls = null_mut::<Json>();
                                }
                                (*s).section_solid = false;
                            }
                        }
                        j += 1;
                    }
                }
                free(rises.items as *mut c_void);
                if !(*s).framing {
                    {
                        let mut j: i32 = 0;
                        while j < count(objects) {
                            {
                                let o: *mut Json = at(objects, j);
                                let layer: *mut i8 =
                                    text(definition((*s).lib, o), c"layer".as_ptr().cast_mut());
                                if (is(o, c"levelId".as_ptr().cast_mut(), id(l)) as i32) != 0
                                    && (object_visible(
                                        p,
                                        o,
                                        if (*layer as i32) != 0 {
                                            layer
                                        } else {
                                            c"objects".as_ptr().cast_mut()
                                        },
                                        true,
                                    ) as i32)
                                        != 0
                                    && !object_hidden(hidden, o)
                                {
                                    scene_part(
                                        s,
                                        o,
                                        if (*layer as i32) != 0 {
                                            layer
                                        } else {
                                            c"objects".as_ptr().cast_mut()
                                        },
                                    );
                                    object_model(
                                        s,
                                        o,
                                        base + room_offset(p, l, &raw mut f, xy(o))
                                            + num(o, c"elevation".as_ptr().cast_mut()),
                                    );
                                }
                            }
                            j += 1;
                        }
                    }
                }
                free(hidden.items as *mut c_void);
                if !(*s).framing {
                    scene_part(s, null_mut::<Json>(), c"cabinets".as_ptr().cast_mut());
                    kitchen_model(s, l);
                    scene_part(s, null_mut::<Json>(), c"fireplaces".as_ptr().cast_mut());
                    chimney_model(s);
                }
                extras(s, l, &raw mut f);
                free_faces(&raw mut f);
                (*s).faces = null_mut::<Faces>();
                (*s).section_solid = true;
                scene_part(s, null_mut::<Json>(), c"roof".as_ptr().cast_mut());
                roof_trim(s, l);
                (*s).section_solid = false;
            }
            i += 1;
        }
    }
    free_wall_index(joints);
    if own_ground {
        terrain_free((*s).ground);
        (*s).ground = null_mut::<TerrainField>();
    }
    free((*s).stacks as *mut c_void);
    (*s).stacks = null_mut::<Chimney>();
    (*s).nstacks = 0;
    (*s).level = null_mut::<Json>();
    if ((*s).framing as i32) != 0 || (visible(p, c"framing".as_ptr().cast_mut(), true) as i32) != 0
    {
        framing_model(s);
    }
}

#[no_mangle]
pub unsafe extern "C" fn solid_loop(
    s: *mut Scene,
    pts: *mut Json,
    lo: f64,
    hi: f64,
    rgb: u32,
    holes: *mut Json,
) {
    let n: i32 = count(pts);
    if n < 3 || n > 8192 || hi <= lo {
        return;
    }
    let q: *mut V = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V>())) as *mut V);
    {
        let mut i: i32 = 0;
        while i < count(pts) {
            (*q.offset(i as isize)) = xy(at(pts, i));
            i += 1;
        }
    }
    surface(s, q, n, hi, hi - lo, null_mut::<Json>(), rgb, holes);
    free(q as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn bar_model(
    s: *mut Scene,
    a: V,
    b: V,
    width: f64,
    lo: f64,
    hi: f64,
    rgb: u32,
) {
    if width > 0.0001f64 && dist(a, b) > 0.0001f64 {
        beam(s, a, b, width, lo, hi, rgb);
    }
}

#[no_mangle]
pub unsafe extern "C" fn model_block(
    s: *mut Scene,
    corners: *mut V,
    bottom: f64,
    top: f64,
    rgb: u32,
) {
    block(s, corners, bottom, top, rgb, rgb);
}

#[no_mangle]
pub unsafe extern "C" fn model_quad(s: *mut Scene, a: V3, b: V3, c: V3, d: V3, rgb: u32) {
    quad(s, a, b, c, d, rgb);
}

#[no_mangle]
pub unsafe extern "C" fn cylinder_model(
    s: *mut Scene,
    a: V3,
    b: V3,
    ra: f64,
    rb: f64,
    sides: i32,
    rgb: u32,
) {
    let axis: V3 = normalized(plus(b, times(a, -1i32 as f64)));
    if sides < 3 || sides > 128 || dot3(axis, axis) < 0.5f64 || fmax(ra, rb) < 1e-05f64 {
        return;
    }
    if (*s).section_solid {
        (*s).cut_index += 1;
    }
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
    let w: V3 = normal3(axis, u);
    let mut x: V3 = plus(a, times(u, ra));
    let mut y: V3 = plus(b, times(u, rb));
    {
        let mut i: i32 = 1;
        while i <= sides {
            {
                let t: f64 = (2.0f64 * 3.141592653589793f64 * (i as f64)) / (sides as f64);
                let dir: V3 = plus(times(u, cos(t)), times(w, sin(t)));
                let p0: V3 = plus(a, times(dir, ra));
                let p1: V3 = plus(b, times(dir, rb));
                if ra > 1e-06f64 {
                    tri(s, a, p0, x, rgb);
                    tri(s, x, p0, p1, rgb);
                }
                if rb > 1e-06f64 {
                    tri(s, b, y, p1, rgb);
                    tri(s, p1, y, x, rgb);
                }
                x = p0;
                y = p1;
            }
            i += 1;
        }
    }
}
