use crate::*;
/* Matching array slots refer to the same measured feature, even when the display is sorted. */

#[no_mangle]
pub unsafe extern "C" fn dim_count(d: *mut Json) -> i32 {
    return if (is(
        d,
        c"kind".as_ptr().cast_mut(),
        c"angular".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        3
    } else {
        (2 + count(get(d, c"mid".as_ptr().cast_mut())))
    };
}

#[no_mangle]
pub unsafe extern "C" fn dim_point(d: *mut Json, i: i32) -> V {
    return if i == 0 {
        pt(d, c"a".as_ptr().cast_mut())
    } else {
        (if i == dim_count(d) - 1 {
            pt(
                d,
                if (is(
                    d,
                    c"kind".as_ptr().cast_mut(),
                    c"angular".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    c"c".as_ptr().cast_mut()
                } else {
                    c"b".as_ptr().cast_mut()
                },
            )
        } else {
            (if (is(
                d,
                c"kind".as_ptr().cast_mut(),
                c"angular".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                pt(d, c"b".as_ptr().cast_mut())
            } else {
                xy(at(get(d, c"mid".as_ptr().cast_mut()), i - 1))
            })
        })
    };
}

#[no_mangle]
pub unsafe extern "C" fn dim_set_point(d: *mut Json, i: i32, p: V) {
    let n: i32 = dim_count(d);
    if i < 0 || i >= n {
        return;
    }
    if i == 0 {
        setpt(d, c"a".as_ptr().cast_mut(), p);
    } else if i == n - 1 {
        setpt(
            d,
            if (is(
                d,
                c"kind".as_ptr().cast_mut(),
                c"angular".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"c".as_ptr().cast_mut()
            } else {
                c"b".as_ptr().cast_mut()
            },
            p,
        );
    } else if is(
        d,
        c"kind".as_ptr().cast_mut(),
        c"angular".as_ptr().cast_mut(),
    ) {
        setpt(d, c"b".as_ptr().cast_mut(), p);
    } else {
        setxy(at(get(d, c"mid".as_ptr().cast_mut()), i - 1), p);
    }
}

unsafe fn slots(d: *mut Json, key: *mut i8, n: i32) -> *mut Json {
    let mut a: *mut Json = ensure(d, key, ARRAY);
    if a.is_null() {
        a = put(d, key, node(ARRAY));
    }
    while count(a) < n {
        push(a, node(NIL));
    }
    while count(a) > n {
        remove_at(a, count(a) - 1);
    }
    return a;
}

#[no_mangle]
pub unsafe extern "C" fn dim_set_option(d: *mut Json, key: *mut i8, i: i32, owned: *mut Json) {
    let n: i32 = dim_count(d);
    if i < 0 || i >= n || n > DIM_MAX_POINTS {
        drop(owned);
        return;
    }
    if owned.is_null() && get(d, key).is_null() {
        return;
    }
    let a: *mut Json = slots(d, key, n);
    drop(at(a, i));
    (*(*a).child.offset(i as isize)) = if !owned.is_null() { owned } else { node(NIL) };
    if owned.is_null() {
        {
            let mut k: i32 = 0;
            while k < count(a) {
                if (*at(a, k)).kind == OBJECT {
                    return;
                }
                k += 1;
            }
        }
        unset(d, key);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_extension(d: *mut Json, i: i32) -> *mut Json {
    let mut e: *mut Json = at(get(d, c"exts".as_ptr().cast_mut()), i);
    if e.is_null() || (*e).kind != OBJECT {
        dim_set_option(d, c"exts".as_ptr().cast_mut(), i, node(OBJECT));
        e = at(get(d, c"exts".as_ptr().cast_mut()), i);
    }
    return e;
}

#[no_mangle]
pub unsafe extern "C" fn dim_axis(d: *mut Json) -> V {
    if is(
        d,
        c"kind".as_ptr().cast_mut(),
        c"horizontal".as_ptr().cast_mut(),
    ) {
        return v(1.0f64, 0.0f64);
    }
    if is(
        d,
        c"kind".as_ptr().cast_mut(),
        c"vertical".as_ptr().cast_mut(),
    ) {
        return v(0.0f64, 1.0f64);
    }
    if is(
        d,
        c"kind".as_ptr().cast_mut(),
        c"linear".as_ptr().cast_mut(),
    ) {
        return rotate(v(1.0f64, 0.0f64), num(d, c"dir".as_ptr().cast_mut()));
    }
    return unit(vec(d));
}

#[no_mangle]
pub unsafe extern "C" fn dim_fix_axis(d: *mut Json) {
    if (is(
        d,
        c"kind".as_ptr().cast_mut(),
        c"angular".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (!get(d, c"kind".as_ptr().cast_mut()).is_null()
            && !is(
                d,
                c"kind".as_ptr().cast_mut(),
                c"aligned".as_ptr().cast_mut(),
            ))
    {
        return;
    }
    let u: V = dim_axis(d);
    if fabs(u.y) < 1e-09f64 {
        setstr(
            d,
            c"kind".as_ptr().cast_mut(),
            c"horizontal".as_ptr().cast_mut(),
        );
    } else if fabs(u.x) < 1e-09f64 {
        setstr(
            d,
            c"kind".as_ptr().cast_mut(),
            c"vertical".as_ptr().cast_mut(),
        );
    } else {
        setstr(
            d,
            c"kind".as_ptr().cast_mut(),
            c"linear".as_ptr().cast_mut(),
        );
        setnum(d, c"dir".as_ptr().cast_mut(), atan2(u.y, u.x));
    }
    if dot(u, dim_axis(d)) < 0.0f64 {
        setnum(
            d,
            c"offset".as_ptr().cast_mut(),
            -num(d, c"offset".as_ptr().cast_mut()),
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_insert(d: *mut Json, q: V, anchor: *mut Json) -> i32 {
    let n: i32 = dim_count(d);
    if n >= DIM_MAX_POINTS
        || (is(
            d,
            c"kind".as_ptr().cast_mut(),
            c"angular".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return -1i32;
    }
    dim_fix_axis(d);
    let mut keys: [*mut i8; 2] = [c"anchors".as_ptr().cast_mut(), c"exts".as_ptr().cast_mut()];
    {
        let mut k: i32 = 0;
        'cycle1: while k < 2 {
            {
                if get(d, *(&raw mut keys as *mut *mut i8).offset(k as isize)).is_null()
                    && (k != 0 || anchor.is_null())
                {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let a: *mut Json = slots(d, *(&raw mut keys as *mut *mut i8).offset(k as isize), n);
                push(a, at(a, n - 1));
                (*(*a).child.offset((n - 1) as isize)) = if k == 0 && !anchor.is_null() {
                    copy(anchor)
                } else {
                    node(NIL)
                };
            }
            k += 1;
        }
    }
    push(ensure(d, c"mid".as_ptr().cast_mut(), ARRAY), point(q));
    return n - 1;
}

#[no_mangle]
pub unsafe extern "C" fn dim_remove(d: *mut Json, index: i32) -> bool {
    let n: i32 = dim_count(d);
    if (n <= 2
        || index < 0
        || index >= n
        || (is(
            d,
            c"kind".as_ptr().cast_mut(),
            c"angular".as_ptr().cast_mut(),
        ) as i32)
            != 0)
    {
        return false;
    }
    dim_fix_axis(d);
    let normal: V = perp(dim_axis(d));
    let prev: V = pt(d, c"a".as_ptr().cast_mut());
    let mid: *mut Json = get(d, c"mid".as_ptr().cast_mut());
    if index == 0 {
        setpt(d, c"a".as_ptr().cast_mut(), xy(at(mid, 0)));
    } else if index == n - 1 {
        setpt(d, c"b".as_ptr().cast_mut(), xy(at(mid, n - 3)));
    }
    remove_at(
        mid,
        if index == 0 {
            0
        } else {
            (if index == n - 1 { (n - 3) } else { (index - 1) })
        },
    );
    if count(mid) == 0 {
        unset(d, c"mid".as_ptr().cast_mut());
    }
    let mut keys: [*mut i8; 2] = [c"anchors".as_ptr().cast_mut(), c"exts".as_ptr().cast_mut()];
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let a: *mut Json = get(d, *(&raw mut keys as *mut *mut i8).offset(k as isize));
                if index < count(a) {
                    remove_at(a, index);
                }
                let mut used: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(a) {
                        if (*at(a, i)).kind == OBJECT {
                            used = true;
                            break 'cycle2;
                        }
                        i += 1;
                    }
                }
                if !used {
                    unset(d, *(&raw mut keys as *mut *mut i8).offset(k as isize));
                }
            }
            k += 1;
        }
    }
    setnum(
        d,
        c"offset".as_ptr().cast_mut(),
        num(d, c"offset".as_ptr().cast_mut())
            + dot(sub(prev, pt(d, c"a".as_ptr().cast_mut())), normal),
    );
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn dim_layer(p: *mut Json, d: *mut Json) -> *mut i8 {
    if (*text(d, c"layer".as_ptr().cast_mut())) != 0 {
        return text(d, c"layer".as_ptr().cast_mut());
    }
    if flag(d, c"auto".as_ptr().cast_mut()) {
        return c"dimensions-auto".as_ptr().cast_mut();
    }
    let layer: *mut i8 = text(
        get(settings(p), c"dimStyle".as_ptr().cast_mut()),
        c"layer".as_ptr().cast_mut(),
    );
    return if (*layer as i32) != 0 {
        layer
    } else {
        c"dimensions".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn dim_defaults(p: *mut Json) -> *mut Json {
    let base: *mut Json = property(app.lib.data, c"annotation.dims".as_ptr().cast_mut());
    let s: *mut Json = if !base.is_null() {
        copy(base)
    } else {
        node(OBJECT)
    };
    merge_fields(s, get(settings(p), c"dimStyle".as_ptr().cast_mut()));
    return s;
}

unsafe fn format_unit(p: *mut Json, f: *mut Json) -> *mut i8 {
    return if (*text(f, c"units".as_ptr().cast_mut())) == 0
        || (is(
            f,
            c"units".as_ptr().cast_mut(),
            c"default".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        (*(&raw mut unit_names as *mut *mut i8).offset(units(p) as isize))
    } else {
        text(f, c"units".as_ptr().cast_mut())
    };
}

unsafe fn fraction_steps(p: *mut Json, f: *mut Json) -> i32 {
    let mut x: f64 = num(f, c"fraction".as_ptr().cast_mut());
    if x <= 0.0f64 {
        x = plan_fraction(p) as f64;
    }
    return clamp(round(x), 1.0f64, 256.0f64) as i32;
}

unsafe fn format_factor(u: *mut i8) -> f64 {
    return if strcmp(u, c"ft".as_ptr().cast_mut()) == 0 {
        (1.0f64 / 12.0f64)
    } else {
        (if strcmp(u, c"mm".as_ptr().cast_mut()) == 0 {
            25.4f64
        } else {
            (if strcmp(u, c"cm".as_ptr().cast_mut()) == 0 {
                2.54f64
            } else {
                (if strcmp(u, c"m".as_ptr().cast_mut()) == 0 {
                    0.0254f64
                } else {
                    0.0f64
                })
            })
        })
    };
}

#[no_mangle]
pub unsafe extern "C" fn dim_step(p: *mut Json, fmt: *mut Json) -> f64 {
    let u: *mut i8 = format_unit(p, fmt);
    let factor: f64 = format_factor(u);
    if factor == 0.0 {
        return 1.0f64 / (fraction_steps(p, fmt) as f64);
    }
    if (*text(fmt, c"units".as_ptr().cast_mut())) == 0
        || (is(
            fmt,
            c"units".as_ptr().cast_mut(),
            c"default".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let mut places: i32 = plan_decimals(p);
        if places < 0 {
            places = if units(p) == MM {
                0
            } else {
                (if units(p) == CM { 1 } else { 3 })
            };
        }
        return 1.0f64 / (factor * pow(10.0f64, places as f64));
    }
    return 1.0f64
        / (factor
            * pow(
                10.0f64,
                clamp(
                    round(num(fmt, c"decimals".as_ptr().cast_mut())),
                    0.0f64,
                    8.0f64,
                ),
            ));
}

#[no_mangle]
pub unsafe extern "C" fn dim_number(p: *mut Json, fmt: *mut Json, value: f64, out: *mut i8) {
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, value as f64) <= 0) || fabs(value) > 100000000.0f64) {
        strcpy(out, c"?".as_ptr().cast_mut());
        return;
    }
    let u: *mut i8 = format_unit(p, fmt);
    let sign: *mut i8 = if value < (-1e-09f64) {
        c"-".as_ptr().cast_mut()
    } else {
        c"".as_ptr().cast_mut()
    };
    let x: f64 = fabs(value);
    let factor: f64 = format_factor(u);
    let indicators: bool = option(fmt, c"indicators".as_ptr().cast_mut(), true);
    let trailing: bool = option(fmt, c"trailingZeros".as_ptr().cast_mut(), true);
    if factor > 0.0f64 {
        if (*text(fmt, c"units".as_ptr().cast_mut())) == 0
            || (is(
                fmt,
                c"units".as_ptr().cast_mut(),
                c"default".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            plan_length(out, value, p);
            return;
        }
        let places: i32 = clamp(
            round(num(fmt, c"decimals".as_ptr().cast_mut())),
            0.0f64,
            8.0f64,
        ) as i32;
        let mut digits: [i8; 40] = [0; 40];
        let scale: f64 = pow(10.0f64, places as f64);
        snprintf(
            &raw mut digits as *mut i8,
            size_of::<[i8; 40]>(),
            c"%.*f".as_ptr().cast_mut(),
            places,
            round(x * factor * scale) / scale,
        );
        if places != 0 && !trailing {
            let mut q: *mut i8 = (&raw mut digits as *mut i8)
                .offset(strlen(&raw mut digits as *mut i8) as isize)
                .offset(-1isize);
            while q > (&raw mut digits as *mut i8) && (*q as i32) == 48 {
                (*{
                    let place = &raw mut q;
                    let old = *place;
                    *place = (*place).sub(1);
                    old
                }) = 0 as i8;
            }
            if (*q as i32) == 46 {
                (*q) = 0 as i8;
            }
        }
        snprintf(
            out,
            64usize,
            c"%s%s%s%s".as_ptr().cast_mut(),
            sign,
            &raw mut digits as *mut i8,
            if (indicators as i32) != 0 && !(strcmp(u, c"ft".as_ptr().cast_mut()) == 0) {
                c" ".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
            if !indicators {
                c"".as_ptr().cast_mut()
            } else {
                (if strcmp(u, c"ft".as_ptr().cast_mut()) == 0 {
                    c"'".as_ptr().cast_mut()
                } else {
                    u
                })
            },
        );
        return;
    }
    let f: i32 = fraction_steps(p, fmt);
    let n: i64 = llround(x * (f as f64));
    let mut whole: i32 = (n / (f as i64)) as i32;
    let r: i32 = (n % (f as i64)) as i32;
    let feet: i32 = whole / 12;
    let showfeet: bool = (strcmp(u, c"ft-in".as_ptr().cast_mut()) == 0
        && (feet != 0 || (flag(fmt, c"leadingZeros".as_ptr().cast_mut()) as i32) != 0)
        && !((flag(fmt, c"asInches".as_ptr().cast_mut()) as i32) != 0
            && x <= number(fmt, c"asInchesBelow".as_ptr().cast_mut(), 12.0f64) + 1e-09f64));
    if showfeet {
        whole -= 12 * feet;
    }
    let mut g: i32 = f;
    let mut t: i32 = r;
    while t != 0 {
        let tmp: i32 = g % t;
        g = t;
        t = tmp;
    }
    let mut a: [i8; 24] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut b: [i8; 24] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut c: [i8; 16] = [0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    if showfeet {
        if whole == 0 && r == 0 && !trailing {
            snprintf(
                out,
                64usize,
                c"%s%d%s".as_ptr().cast_mut(),
                sign,
                feet,
                if (indicators as i32) != 0 {
                    c"'".as_ptr().cast_mut()
                } else {
                    c"".as_ptr().cast_mut()
                },
            );
            return;
        }
        snprintf(
            &raw mut a as *mut i8,
            size_of::<[i8; 24]>(),
            c"%d%s-".as_ptr().cast_mut(),
            feet,
            if (indicators as i32) != 0 {
                c"'".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
        );
    }
    if whole != 0 || r == 0 {
        snprintf(
            &raw mut b as *mut i8,
            size_of::<[i8; 24]>(),
            c"%d%s".as_ptr().cast_mut(),
            whole,
            if r != 0 {
                c" ".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
        );
    }
    if r != 0 {
        snprintf(
            &raw mut c as *mut i8,
            size_of::<[i8; 16]>(),
            c"%d/%d".as_ptr().cast_mut(),
            r / g,
            f / g,
        );
    }
    snprintf(
        out,
        64usize,
        c"%s%s%s%s%s".as_ptr().cast_mut(),
        sign,
        &raw mut a as *mut i8,
        &raw mut b as *mut i8,
        &raw mut c as *mut i8,
        if (indicators as i32) != 0 {
            c"\"".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
    );
}

unsafe fn upright(angle: f64) -> f64 {
    let mut r: f64 = atan2(sin(angle), cos(angle));
    if r >= 3.141592653589793f64 / 2.0f64 - 1e-09f64 {
        r -= 3.141592653589793f64;
    }
    if r < (-3.141592653589793f64) / 2.0f64 - 1e-09f64 {
        r += 3.141592653589793f64;
    }
    return r;
}

unsafe fn trim_copy(out: *mut i8, mut src: *mut i8, cap: usize) -> usize {
    while isspace((*src as u8) as i32) != 0 {
        src = src.add(1);
    }
    let mut n: usize = strlen(src);
    if n >= cap {
        n = cap - 1usize;
        while n != 0 && (((*src.offset(n as isize) as u8) as i32) & 192) == 128 {
            n -= 1;
        }
    }
    while n != 0 && isspace((*src.offset((n - 1usize) as isize) as u8) as i32) != 0 {
        n -= 1;
    }
    memcpy(out as *mut c_void, src as *mut c_void, n);
    (*out.offset(n as isize)) = 0 as i8;
    return n;
}

unsafe fn dim_label(
    p: *mut Json,
    l: *mut DimLayout,
    d: *mut Json,
    seg: *mut Json,
    t: *mut DimText,
) {
    let cfg: *mut Json = (*l).style;
    let fmt: *mut Json = get(
        cfg,
        if ((*t).secondary as i32) != 0 {
            c"fmt2".as_ptr().cast_mut()
        } else {
            c"fmt".as_ptr().cast_mut()
        },
    );
    let mut val: [i8; 64] = [0; 64];
    let mut marked: [i8; 72] = [0; 72];
    let mut label: [i8; 512] = [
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
        0, 0,
    ];
    let mut lead: [i8; 512] = [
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
        0, 0,
    ];
    let mut trail: [i8; 512] = [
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
        0, 0,
    ];
    let mut src: [i8; 512] = [0; 512];
    if (*l).angular {
        let places: i32 = clamp(
            round(number(fmt, c"angleDecimals".as_ptr().cast_mut(), 1.0f64)),
            0.0f64,
            8.0f64,
        ) as i32;
        let k: f64 = pow(10.0f64, places as f64);
        let angle: f64 = round((*t).value * k) / k;
        snprintf(
            &raw mut val as *mut i8,
            size_of::<[i8; 64]>(),
            c"%.*f\xc2\xb0".as_ptr().cast_mut(),
            if angle == floor(angle) { 0 } else { places },
            angle,
        );
    } else {
        dim_number(p, fmt, (*t).value, &raw mut val as *mut i8);
    }
    let rounded: bool =
        !(*l).angular && !(*t).secondary && fabs((*t).value - (*t).raw) >= 0.0001f64;
    snprintf(
        &raw mut marked as *mut i8,
        size_of::<[i8; 72]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        if (rounded as i32) != 0 && (flag(cfg, c"roundTilde".as_ptr().cast_mut()) as i32) != 0 {
            c"~".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        &raw mut val as *mut i8,
        if (rounded as i32) != 0 && (flag(cfg, c"roundPlus".as_ptr().cast_mut()) as i32) != 0 {
            (if (*t).raw > (*t).value {
                c"+".as_ptr().cast_mut()
            } else {
                c"-".as_ptr().cast_mut()
            })
        } else {
            c"".as_ptr().cast_mut()
        },
    );
    if (*t).secondary {
        strcpy(
            &raw mut (*t).value_text as *mut i8,
            &raw mut marked as *mut i8,
        );
        return;
    }
    if !flag(seg, c"suppress".as_ptr().cast_mut()) {
        if (trim_copy(
            &raw mut src as *mut i8,
            text(d, c"textOverride".as_ptr().cast_mut()),
            size_of::<[i8; 512]>(),
        ) != 0)
        {
            let mut n: usize = 0usize;
            {
                let mut q: *mut i8 = &raw mut src as *mut i8;
                'cycle1: while ((*q as i32) != 0 && n + 1usize < size_of::<[i8; 512]>()) {
                    {
                        if (*q.offset(0isize) as i32) == 60 && (*q.offset(1isize) as i32) == 62 {
                            let len: usize = strlen(&raw mut marked as *mut i8);
                            if n + len >= size_of::<[i8; 512]>() {
                                break 'cycle1;
                            }
                            memcpy(
                                (&raw mut label as *mut i8).offset(n as isize) as *mut c_void,
                                (&raw mut marked as *mut i8) as *mut c_void,
                                len,
                            );
                            n += len;
                            q = q.add(1);
                        } else {
                            (*(&raw mut label as *mut i8).offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            }
                                as isize)) = *q;
                        }
                    }
                    q = q.add(1);
                }
            }
            (*(&raw mut label as *mut i8).offset(n as isize)) = 0 as i8;
        } else {
            strcpy(&raw mut label as *mut i8, &raw mut marked as *mut i8);
        }
    }
    trim_copy(
        &raw mut lead as *mut i8,
        text(seg, c"lead".as_ptr().cast_mut()),
        size_of::<[i8; 512]>(),
    );
    trim_copy(
        &raw mut trail as *mut i8,
        text(seg, c"trail".as_ptr().cast_mut()),
        size_of::<[i8; 512]>(),
    );
    let mut text0: [i8; 1540] = [0; 1540];
    snprintf(
        &raw mut text0 as *mut i8,
        size_of::<[i8; 1540]>(),
        c"%s%s%s%s%s".as_ptr().cast_mut(),
        &raw mut lead as *mut i8,
        if (*(&raw mut lead as *mut i8) as i32) != 0 && (*(&raw mut label as *mut i8) as i32) != 0 {
            c" ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        &raw mut label as *mut i8,
        if ((*(&raw mut lead as *mut i8) as i32) != 0 || (*(&raw mut label as *mut i8) as i32) != 0)
            && (*(&raw mut trail as *mut i8) as i32) != 0
        {
            c" ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        &raw mut trail as *mut i8,
    );
    trim_copy(
        &raw mut (*t).value_text as *mut i8,
        &raw mut text0 as *mut i8,
        size_of::<[i8; 512]>(),
    );
}

unsafe extern "C" fn by_position(a: *mut c_void, b: *mut c_void) -> i32 {
    let aa: *mut DimFoot = a as *mut DimFoot;
    let bb: *mut DimFoot = b as *mut DimFoot;
    return if (*aa).s < (*bb).s {
        (-1i32)
    } else {
        (if (*aa).s > (*bb).s {
            1
        } else {
            ((*aa).index - (*bb).index)
        })
    };
}

unsafe fn width_pair(a: *mut Json, b: *mut Json) -> bool {
    return (*text(a, c"w".as_ptr().cast_mut()) as i32) != 0
        && (is(
            b,
            c"w".as_ptr().cast_mut(),
            text(a, c"w".as_ptr().cast_mut()),
        ) as i32)
            != 0
        && num(a, c"side".as_ptr().cast_mut()) != 0.0f64
        && num(a, c"side".as_ptr().cast_mut()) == (-num(b, c"side".as_ptr().cast_mut()));
}

unsafe fn label_width(s: *mut i8, size: f64) -> f64 {
    let n: i32 = MultiByteToWideChar(65001u32, 0u32, s, -1i32, null_mut::<u16>(), 0);
    return ((if n > 1 { (n - 1) } else { 0 }) as f64) * size * 0.6f64;
}

unsafe fn dim_arc(p: *mut Json, d: *mut Json, l: *mut DimLayout) {
    let c: V = pt(d, c"c".as_ptr().cast_mut());
    let a: V = sub(pt(d, c"a".as_ptr().cast_mut()), c);
    let b: V = sub(pt(d, c"b".as_ptr().cast_mut()), c);
    let start: f64 = atan2(a.y, a.x);
    let mut delta: f64 = atan2(cross(a, b), dot(a, b));
    if delta <= (-3.141592653589793f64) {
        delta += 2.0f64 * 3.141592653589793f64;
    }
    let mut r: f64 = fabs(num(d, c"offset".as_ptr().cast_mut()));
    if r == 0.0 {
        r = fmin(length(a), length(b)) * 0.6f64;
    }
    r = if r != 0.0 { fmax(1.0f64, r) } else { 24.0f64 };
    (*l).center = c;
    (*l).radius = r;
    (*l).start = start;
    (*l).sweep = delta;
    (*l).n = 2;
    (*l).angle = upright(start + delta * 0.5f64 + 3.141592653589793f64 / 2.0f64);
    (*l).u = rotate(v(1.0f64, 0.0f64), (*l).angle);
    (*l).normal = perp((*l).u);
    (*l).total = (fabs(delta) * 180.0f64) / 3.141592653589793f64;
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let f: *mut DimFoot = (*l).feet.offset(i as isize);
                let u: V = rotate(v(1.0f64, 0.0f64), start + (i as f64) * delta);
                (*f).index = i;
                (*f).p = dim_point(d, i);
                (*f).foot = add(c, mul(u, r));
                (*f).dir = mul(
                    perp(u),
                    (if ((delta > 0.0f64) as i32) == ((i != 0) as i32) {
                        1
                    } else {
                        (-1i32)
                    }) as f64,
                );
                let gap: f64 = number((*l).style, c"extGap".as_ptr().cast_mut(), 3.0f64);
                if dist(c, (*f).p) + gap < r {
                    (*f).extension = true;
                    (*f).start = add((*f).p, mul(u, gap));
                    (*f).end = add(
                        (*f).foot,
                        mul(
                            u,
                            number((*l).style, c"extOver".as_ptr().cast_mut(), 3.0f64),
                        ),
                    );
                }
            }
            i += 1;
        }
    }
    let t: *mut DimText = (*l).texts;
    (*l).labels = 1;
    (*t).to = 1;
    (*t).angle = (*l).angle;
    (*t).value = {
        let value = (*l).total;
        (*t).raw = value;
        value
    };
    (*t).home = {
        let value = add(
            c,
            rotate(v(r + (*l).size * 0.9f64, 0.0f64), start + delta * 0.5f64),
        );
        (*t).center = value;
        value
    };
    (*t).a = (*(*l).feet.offset(0isize)).foot;
    (*t).b = (*(*l).feet.offset(1isize)).foot;
    dim_label(p, l, d, null_mut::<Json>(), t);
}

/* Use plan defaults, then the local overrides. Keep locate settings out of the rendering loop. */

unsafe fn resolved_style(p: *mut Json, d: *mut Json) -> *mut Json {
    let s: *mut Json = node(OBJECT);
    let mut sets: [*mut Json; 3] = [
        property(app.lib.data, c"annotation.dims".as_ptr().cast_mut()),
        get(settings(p), c"dimStyle".as_ptr().cast_mut()),
        d,
    ];
    static mut keys: [*mut i8; 21] = unsafe {
        [
            c"textSize".as_ptr().cast_mut(),
            c"textPos".as_ptr().cast_mut(),
            c"arrow".as_ptr().cast_mut(),
            c"arrowSize".as_ptr().cast_mut(),
            c"extGap".as_ptr().cast_mut(),
            c"extOver".as_ptr().cast_mut(),
            c"extMode".as_ptr().cast_mut(),
            c"extToward".as_ptr().cast_mut(),
            c"color".as_ptr().cast_mut(),
            c"weight".as_ptr().cast_mut(),
            c"rounding".as_ptr().cast_mut(),
            c"roundPlus".as_ptr().cast_mut(),
            c"roundTilde".as_ptr().cast_mut(),
            c"leader".as_ptr().cast_mut(),
            c"leaderArrow".as_ptr().cast_mut(),
            c"centerOffset".as_ptr().cast_mut(),
            c"centerSameAngle".as_ptr().cast_mut(),
            c"textBold".as_ptr().cast_mut(),
            c"textItalic".as_ptr().cast_mut(),
            c"textColor".as_ptr().cast_mut(),
            c"textFill".as_ptr().cast_mut(),
        ]
    };
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 21]>() / size_of::<*mut i8>()) as i32)) {
            {
                {
                    let mut i: i32 = 2;
                    'cycle2: while i >= 0 {
                        {
                            let e: *mut Json = get(
                                *(&raw mut sets as *mut *mut Json).offset(i as isize),
                                *(&raw mut keys as *mut *mut i8).offset(k as isize),
                            );
                            if !e.is_null() {
                                put(
                                    s,
                                    *(&raw mut keys as *mut *mut i8).offset(k as isize),
                                    copy(e),
                                );
                                break 'cycle2;
                            }
                        }
                        i -= 1;
                    }
                }
            }
            k += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let key: *mut i8 = if i != 0 {
                    c"fmt2".as_ptr().cast_mut()
                } else {
                    c"fmt".as_ptr().cast_mut()
                };
                let fmt: *mut Json = put(s, key, node(OBJECT));
                {
                    let mut j: i32 = 0;
                    while j < 3 {
                        merge_fields(
                            fmt,
                            get(*(&raw mut sets as *mut *mut Json).offset(j as isize), key),
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if (*text(s, c"arrow".as_ptr().cast_mut())) == 0 {
        setstr(s, c"arrow".as_ptr().cast_mut(), c"tick".as_ptr().cast_mut());
    }
    return s;
}

unsafe fn linear_feet(d: *mut Json, l: *mut DimLayout, n: i32) {
    let s: *mut Json = (*l).style;
    let exts: *mut Json = get(d, c"exts".as_ptr().cast_mut());
    (*l).u = dim_axis(d);
    (*l).normal = perp((*l).u);
    (*l).angle = upright(atan2((*l).u.y, (*l).u.x));
    let line: f64 =
        dot(pt(d, c"a".as_ptr().cast_mut()), (*l).normal) + num(d, c"offset".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let f: *mut DimFoot = (*l).feet.offset(i as isize);
                (*f).index = i;
                (*f).p = dim_point(d, i);
                (*f).s = dot((*f).p, (*l).u);
                (*f).foot = add(mul((*l).u, (*f).s), mul((*l).normal, line));
            }
            i += 1;
        }
    }
    qsort(
        (*l).feet as *mut c_void,
        n as usize,
        size_of::<DimFoot>(),
        by_position as *mut c_void,
    );
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let f: DimFoot = *(*l).feet.offset(i as isize);
                if ((*l).n != 0
                    && fabs(f.s - (*(*l).feet.offset(((*l).n - 1) as isize)).s) < 0.001f64)
                {
                    let prev: *mut DimFoot = (*l).feet.offset(((*l).n - 1) as isize);
                    if dist(f.p, f.foot) < dist((*prev).p, (*prev).foot) {
                        (*prev) = f;
                    }
                } else {
                    (*(*l).feet.offset({
                        let place = &raw mut (*l).n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = f;
                }
            }
            i += 1;
        }
    }
    {
        let mut k: i32 = 0;
        'cycle3: while k < (*l).n {
            {
                let f: *mut DimFoot = (*l).feet.offset(k as isize);
                let e: *mut Json = at(exts, (*f).index);
                let gap: f64 = number(
                    e,
                    c"gap".as_ptr().cast_mut(),
                    number(s, c"extGap".as_ptr().cast_mut(), 3.0f64),
                );
                let over: f64 = number(
                    e,
                    c"over".as_ptr().cast_mut(),
                    number(s, c"extOver".as_ptr().cast_mut(), 3.0f64),
                );
                let dd: f64 = line - dot((*f).p, (*l).normal);
                (*f).center = flag(e, c"center".as_ptr().cast_mut());
                if fabs(dd) <= gap + 0.25f64 && !(*f).center {
                    {
                        k += 1;
                        continue 'cycle3;
                    }
                }
                let u: V = mul(
                    (*l).normal,
                    ((if dd < 0.0f64 { (-1i32) } else { 1 }) as f64),
                );
                let toward: f64 = if (is(
                    s,
                    c"extMode".as_ptr().cast_mut(),
                    c"toward".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    num(s, c"extToward".as_ptr().cast_mut())
                } else {
                    0.0f64
                };
                (*f).start = if toward > 0.0f64 && fabs(dd) - gap > toward {
                    sub((*f).foot, mul(u, toward))
                } else {
                    add((*f).p, mul(u, gap))
                };
                (*f).end = add((*f).foot, mul(u, over));
                (*f).extension = true;
            }
            k += 1;
        }
    }
}

unsafe fn snap_dist(value: f64, step: f64) -> f64 {
    return if step > 0.0f64 {
        (floor(value / step + 0.5f64) * step)
    } else {
        value
    };
}

#[no_mangle]
pub unsafe extern "C" fn dim_layout(p: *mut Json, d: *mut Json) -> DimLayout {
    let mut l: DimLayout = zeroed::<DimLayout>();
    let n: i32 = dim_count(d);
    if n < 2
        || n > DIM_MAX_POINTS
        || get(d, c"a".as_ptr().cast_mut()).is_null()
        || get(d, c"b".as_ptr().cast_mut()).is_null()
    {
        return l;
    }
    l.angular = is(
        d,
        c"kind".as_ptr().cast_mut(),
        c"angular".as_ptr().cast_mut(),
    );
    l.running = !l.angular && (flag(d, c"running".as_ptr().cast_mut()) as i32) != 0;
    l.feet = (calloc(n as usize, size_of::<DimFoot>()) as *mut DimFoot);
    l.texts = (calloc((2 * (n - 1)) as usize, size_of::<DimText>()) as *mut DimText);
    if l.feet.is_null() || l.texts.is_null() {
        free_dim_layout(&raw mut l);
        return l;
    }
    let s: *mut Json = {
        let value = resolved_style(p, d);
        l.style = value;
        value
    };
    let exts: *mut Json = get(d, c"exts".as_ptr().cast_mut());
    let anchors: *mut Json = get(d, c"anchors".as_ptr().cast_mut());
    l.size = clamp(
        number(s, c"textSize".as_ptr().cast_mut(), 6.0f64),
        0.05f64,
        10000.0f64,
    );
    l.mark = num(s, c"arrowSize".as_ptr().cast_mut());
    if l.mark <= 0.0f64 {
        l.mark = l.size
            * (if (is(s, c"arrow".as_ptr().cast_mut(), c"tick".as_ptr().cast_mut()) as i32) != 0 {
                1.0f64
            } else {
                0.75f64
            });
    }
    if l.angular {
        dim_arc(p, d, &raw mut l);
        return l;
    }
    linear_feet(d, &raw mut l, n);
    if l.n < 2 {
        return l;
    }
    let by_distance: bool = is(
        s,
        c"rounding".as_ptr().cast_mut(),
        c"distance".as_ptr().cast_mut(),
    );
    let dual: bool = flag(
        get(s, c"fmt2".as_ptr().cast_mut()),
        c"on".as_ptr().cast_mut(),
    );
    let below: bool = is(
        s,
        c"textPos".as_ptr().cast_mut(),
        c"below".as_ptr().cast_mut(),
    );
    let centered: bool = is(
        s,
        c"textPos".as_ptr().cast_mut(),
        c"centered".as_ptr().cast_mut(),
    );
    let step: f64 = dim_step(p, get(s, c"fmt".as_ptr().cast_mut()));
    let size: f64 = l.size;
    let mut last: f64 = 0.0f64;
    let mut lo: f64 = 0.0f64;
    let mut hi: f64 = 0.0f64;
    let mut tier: i32 = 0;
    let up: V = rotate(v(0.0f64, -1i32 as f64), l.angle);
    {
        let mut k: i32 = 0;
        'cycle1: while k + 1 < l.n {
            {
                let a: *mut DimFoot = l.feet.offset(k as isize);
                let b: *mut DimFoot = a.offset(1isize);
                let raw: f64 = (*b).s - (*a).s;
                let grid: f64 = snap_dist((*b).s - (*l.feet.offset(0isize)).s, step);
                let shown: f64 = if (by_distance as i32) != 0 {
                    snap_dist(raw, step)
                } else {
                    fmax(0.0f64, grid - last)
                };
                last = grid;
                l.total += shown;
                let start: i32 = if (l.running as i32) != 0 { 0 } else { k };
                let ix: i32 = if (l.running as i32) != 0 {
                    (*b).index
                } else {
                    (*a).index
                };
                let ext: *mut Json = at(exts, ix);
                let seg: *mut Json = get(ext, c"seg".as_ptr().cast_mut());
                if (flag(seg, c"blank".as_ptr().cast_mut()) as i32) != 0
                    || (!l.running
                        && !option(d, c"wallWidths".as_ptr().cast_mut(), true)
                        && (width_pair(at(anchors, (*a).index), at(anchors, (*b).index)) as i32)
                            != 0)
                {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let t: *mut DimText = l.texts.offset(l.labels as isize);
                (*t).from = (*l.feet.offset(start as isize)).index;
                (*t).to = (*b).index;
                (*t).seg = ix;
                (*t).a = (*l.feet.offset(start as isize)).foot;
                (*t).b = (*b).foot;
                (*t).value = if (l.running as i32) != 0 {
                    l.total
                } else {
                    shown
                };
                (*t).raw = if (l.running as i32) != 0 {
                    ((*b).s - (*l.feet.offset(0isize)).s)
                } else {
                    raw
                };
                (*t).angle = number(seg, c"angle".as_ptr().cast_mut(), l.angle);
                dim_label(p, &raw mut l, d, seg, t);
                let two: bool = (dual as i32) != 0 && !flag(seg, c"suppress".as_ptr().cast_mut());
                if two {
                    (*t.offset(1isize)) = *t;
                    (*t.offset(1isize)).secondary = true;
                    dim_label(p, &raw mut l, d, null_mut::<Json>(), t.offset(1isize));
                }
                let width: f64 = fmax(
                    label_width(&raw mut (*t).value_text as *mut i8, size),
                    if (two as i32) != 0 {
                        label_width(&raw mut (*t.offset(1isize)).value_text as *mut i8, size)
                    } else {
                        0.0f64
                    },
                );
                let mut shift: V = v(
                    num(seg, c"dx".as_ptr().cast_mut()),
                    num(seg, c"dy".as_ptr().cast_mut()),
                );
                let mid: V = if (l.running as i32) != 0 {
                    (*b).foot
                } else {
                    mul(add((*a).foot, (*b).foot), 0.5f64)
                };
                let manual: bool = !get(seg, c"dx".as_ptr().cast_mut()).is_null()
                    || !get(seg, c"dy".as_ptr().cast_mut()).is_null();
                if !l.running && !manual && width + size * 0.6f64 > raw {
                    if k == 0 || k == l.n - 2 {
                        let sign: f64 = (if k == 0 { (-1i32) } else { 1 }) as f64;
                        shift = mul(l.u, sign * (raw * 0.5f64 + width * 0.5f64 + size * 0.9f64));
                    } else {
                        let center: f64 = dot(mid, l.u);
                        let half: f64 = width * 0.5f64 + size * 0.3f64;
                        tier = if tier != 0 && center - half < hi && center + half > lo {
                            (tier + 1)
                        } else {
                            1
                        };
                        lo = center - half;
                        hi = center + half;
                        shift = mul(
                            up,
                            ((if (below as i32) != 0 { (-1i32) } else { 1 }) as f64)
                                * (size * 1.35f64 * (tier as f64)
                                    + (if (dual as i32) != 0 {
                                        (size * 1.3f64)
                                    } else {
                                        0.0f64
                                    })),
                        );
                        (*t).leader = !is(
                            s,
                            c"leader".as_ptr().cast_mut(),
                            c"none".as_ptr().cast_mut(),
                        );
                        (*t).line_start = add(
                            mid,
                            mul(
                                up,
                                ((if (below as i32) != 0 { (-1i32) } else { 1 }) as f64)
                                    * size
                                    * 0.15f64,
                            ),
                        );
                        (*t).line_end = add(
                            mid,
                            mul(
                                up,
                                ((if (below as i32) != 0 { (-1i32) } else { 1 }) as f64)
                                    * size
                                    * (0.6f64 + 1.35f64 * ((tier - 1) as f64)),
                            ),
                        );
                    }
                } else if !l.running
                    && (manual as i32) != 0
                    && length(shift) > size * 1.6f64
                    && !is(
                        s,
                        c"leader".as_ptr().cast_mut(),
                        c"none".as_ptr().cast_mut(),
                    )
                {
                    (*t).leader = true;
                    (*t).line_start = mid;
                    (*t).line_end = add(mid, mul(unit(shift), length(shift) - size * 0.9f64));
                }
                let lift: f64 = if (l.running as i32) != 0 {
                    (((if (below as i32) != 0 { (-1i32) } else { 1 }) as f64)
                        * (number(
                            ext,
                            c"over".as_ptr().cast_mut(),
                            number(s, c"extOver".as_ptr().cast_mut(), 3.0f64),
                        ) + 0.9f64 * size))
                } else {
                    (if (below as i32) != 0 {
                        ((-0.9f64) * size)
                    } else {
                        (if (centered as i32) != 0 && !two {
                            0.0f64
                        } else {
                            (0.9f64 * size)
                        })
                    })
                };
                (*t).home = add(mid, mul(up, lift));
                (*t).center = add((*t).home, shift);
                if two {
                    let second: f64 = if (below as i32) != 0 {
                        (lift - 1.3f64 * size)
                    } else {
                        (if (l.running as i32) != 0 {
                            (-lift)
                        } else {
                            ((-0.9f64) * size)
                        })
                    };
                    (*t.offset(1isize)).home = add(mid, mul(up, second));
                    (*t.offset(1isize)).center = add((*t.offset(1isize)).home, shift);
                }
                l.labels += if (two as i32) != 0 { 2 } else { 1 };
            }
            k += 1;
        }
    }
    return l;
}

#[no_mangle]
pub unsafe extern "C" fn free_dim_layout(l: *mut DimLayout) {
    free((*l).feet as *mut c_void);
    free((*l).texts as *mut c_void);
    drop((*l).style);
    (*l) = zeroed::<DimLayout>();
}

#[no_mangle]
pub unsafe extern "C" fn dim_bounds(p: *mut Json, d: *mut Json) -> Bounds {
    let mut l: DimLayout = dim_layout(p, d);
    let mut b: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < l.n {
            {
                let f: *mut DimFoot = l.feet.offset(i as isize);
                include(&raw mut b, (*f).p);
                include(&raw mut b, (*f).foot);
                if (*f).extension {
                    include(&raw mut b, (*f).start);
                    include(&raw mut b, (*f).end);
                }
            }
            i += 1;
        }
    }
    if l.angular {
        {
            let mut i: i32 = 0;
            while i <= 32 {
                include(
                    &raw mut b,
                    add(
                        l.center,
                        rotate(
                            v(l.radius, 0.0f64),
                            l.start + (l.sweep * (i as f64)) / 32.0f64,
                        ),
                    ),
                );
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < l.labels {
            {
                let t: *mut DimText = l.texts.offset(i as isize);
                let w: f64 = label_width(&raw mut (*t).value_text as *mut i8, l.size) * 0.5f64;
                {
                    let mut j: i32 = 0;
                    while j < 4 {
                        include(
                            &raw mut b,
                            add(
                                (*t).center,
                                rotate(
                                    v(
                                        if (j % 2) != 0 { w } else { (-w) },
                                        if j < 2 {
                                            (l.size * 0.6f64)
                                        } else {
                                            ((-l.size) * 0.6f64)
                                        },
                                    ),
                                    (*t).angle,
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
    free_dim_layout(&raw mut l);
    return b;
}
