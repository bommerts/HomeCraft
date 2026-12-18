use crate::*;
unsafe fn age(years: f64) -> f64 {
    return (if (fpclassify(2, 1, -1i32, -2i32, 0, years as f64) <= 0) {
        clamp(round(years), 0.0f64, 20.0f64)
    } else {
        5.0f64
    });
}

unsafe fn plant_size(sp: *mut Json, years: f64) -> V {
    let life: f64 = num(sp, c"years".as_ptr().cast_mut());
    let f: f64 = if years <= 0.0f64 {
        0.0f64
    } else {
        (if life <= 0.0f64 {
            1.0f64
        } else {
            ((1.0f64 - exp((-2.5f64) * fmin(years / life, 1.0f64))) / (1.0f64 - exp(-2.5f64)))
        })
    };
    let start: *mut Json = get(sp, c"start".as_ptr().cast_mut());
    let a: V = v(
        num(start, c"spread".as_ptr().cast_mut()),
        num(start, c"height".as_ptr().cast_mut()),
    );
    let b: V = v(
        num(sp, c"spread".as_ptr().cast_mut()),
        num(sp, c"height".as_ptr().cast_mut()),
    );
    return add(a, mul(sub(b, a), f));
}

#[no_mangle]
pub unsafe extern "C" fn plant_grow(o: *mut Json, sp: *mut Json, mut years: f64) {
    if sp.is_null() || o.is_null() {
        return;
    }
    years = age(years);
    let props: *mut Json = ensure(o, c"props".as_ptr().cast_mut(), OBJECT);
    let current: *mut Json = get(props, c"age".as_ptr().cast_mut());
    let scaled: bool = !current.is_null() && (*current).kind == NUMBER;
    let before: V = plant_size(
        sp,
        if (scaled as i32) != 0 {
            (*current).number
        } else {
            years
        },
    );
    let after: V = plant_size(sp, years);
    let mut keys: [*mut i8; 3] = [
        c"width".as_ptr().cast_mut(),
        c"depth".as_ptr().cast_mut(),
        c"height".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        while k < 3 {
            {
                let ratio: f64 = if (scaled as i32) != 0 {
                    (number(
                        o,
                        *(&raw mut keys as *mut *mut i8).offset(k as isize),
                        if k == 2 { before.y } else { before.x },
                    ) / fmax(1e-06f64, if k == 2 { before.y } else { before.x }))
                } else {
                    1.0f64
                };
                setnum(
                    o,
                    *(&raw mut keys as *mut *mut i8).offset(k as isize),
                    fmax(
                        1.0f64,
                        round(
                            (if k == 2 { after.y } else { after.x }) * clamp(ratio, 0.2f64, 5.0f64),
                        ),
                    ),
                );
            }
            k += 1;
        }
    }
    setnum(props, c"age".as_ptr().cast_mut(), years);
}

#[no_mangle]
pub unsafe extern "C" fn plant_initial(p: *mut Json, o: *mut Json, sp: *mut Json) {
    if sp.is_null() {
        return;
    }
    let props: *mut Json = ensure(o, c"props".as_ptr().cast_mut(), OBJECT);
    let a: *mut Json = get(props, c"age".as_ptr().cast_mut());
    if a.is_null() || (*a).kind != NUMBER {
        plant_grow(
            o,
            sp,
            number(p, c"plantGrowthYears".as_ptr().cast_mut(), 5.0f64),
        );
        setnum(o, c"elevation".as_ptr().cast_mut(), 0.0f64);
        if (is(
            p,
            c"plantRender".as_ptr().cast_mut(),
            c"image".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && get(props, c"render".as_ptr().cast_mut()).is_null()
        {
            setstr(
                props,
                c"render".as_ptr().cast_mut(),
                c"image".as_ptr().cast_mut(),
            );
        }
    } else if (*a).number != age((*a).number) {
        setnum(props, c"age".as_ptr().cast_mut(), age((*a).number));
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_plants(p: *mut Json) {
    let items: *mut Json = get(app.lib.data, c"items".as_ptr().cast_mut());
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if strncmp(
                    text(o, c"catalogId".as_ptr().cast_mut()),
                    c"plant-".as_ptr().cast_mut(),
                    6usize,
                ) == 0
                {
                    plant_initial(
                        p,
                        o,
                        get(
                            get(items, text(o, c"catalogId".as_ptr().cast_mut())),
                            c"plant".as_ptr().cast_mut(),
                        ),
                    );
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn plant_price(sp: *mut Json) -> f64 {
    return (if (is(
        sp,
        c"type".as_ptr().cast_mut(),
        c"deciduous-tree".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        250
    } else {
        (if (is(
            sp,
            c"type".as_ptr().cast_mut(),
            c"evergreen-tree".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            220
        } else {
            (if (is(sp, c"type".as_ptr().cast_mut(), c"palm".as_ptr().cast_mut()) as i32) != 0 {
                400
            } else {
                (if (is(
                    sp,
                    c"type".as_ptr().cast_mut(),
                    c"shrub".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    45
                } else {
                    (if (is(
                        sp,
                        c"type".as_ptr().cast_mut(),
                        c"perennial".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        15
                    } else {
                        (if (is(
                            sp,
                            c"type".as_ptr().cast_mut(),
                            c"grass".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            20
                        } else {
                            8
                        })
                    })
                })
            })
        })
    }) as f64;
}

unsafe fn match_any(
    sp: *mut Json,
    key: *mut i8,
    filter: *mut Json,
    group: *mut i8,
    all: bool,
) -> bool {
    let values: *mut Json = get(sp, key);
    let options: *mut Json = get(filter, group);
    let mut requested: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(options) {
            {
                let name: *mut i8 = (*at(options, i)).key;
                if name.is_null() || !flag(options, name) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                requested = true;
                let mut found: bool = strcmp(name, str(values)) == 0;
                {
                    let mut j: i32 = 0;
                    while j < count(values) {
                        if strcmp(name, str(at(values, j))) == 0 {
                            found = true;
                        }
                        j += 1;
                    }
                }
                if (all as i32) != 0 && !found {
                    return false;
                }
                if !all && (found as i32) != 0 {
                    return true;
                }
            }
            i += 1;
        }
    }
    return (all as i32) != 0 || !requested;
}

unsafe fn zone(sp: *mut Json, j: i32) -> f64 {
    let n: *mut Json = at(get(sp, c"zones".as_ptr().cast_mut()), j);
    return if !n.is_null() { (*n).number } else { 0.0f64 };
}

#[no_mangle]
pub unsafe extern "C" fn plant_matches(sp: *mut Json, filter: *mut Json) -> bool {
    if sp.is_null() {
        return false;
    }
    let lo: f64 = num(filter, c"zoneFrom".as_ptr().cast_mut());
    let hi: f64 = num(filter, c"zoneTo".as_ptr().cast_mut());
    let h: f64 = num(sp, c"height".as_ptr().cast_mut());
    if ((lo != 0.0 && zone(sp, 0) > lo)
        || (hi != 0.0 && zone(sp, 1) < hi)
        || h < num(filter, c"heightFrom".as_ptr().cast_mut())
        || (num(filter, c"heightTo".as_ptr().cast_mut()) > 0.0f64
            && h > num(filter, c"heightTo".as_ptr().cast_mut()))
        || ((flag(filter, c"evergreen".as_ptr().cast_mut()) as i32) != 0
            && !flag(sp, c"evergreen".as_ptr().cast_mut()))
        || ((*text(filter, c"water".as_ptr().cast_mut()) as i32) != 0
            && !is(
                filter,
                c"water".as_ptr().cast_mut(),
                c"any".as_ptr().cast_mut(),
            )
            && !is(
                sp,
                c"water".as_ptr().cast_mut(),
                text(filter, c"water".as_ptr().cast_mut()),
            )))
    {
        return false;
    }
    let query: *mut i8 = text(filter, c"query".as_ptr().cast_mut());
    if (*query) != 0 {
        let mut search: [i8; 1536] = [0; 1536];
        snprintf(
            &raw mut search as *mut i8,
            size_of::<[i8; 1536]>(),
            c"%s %s %s".as_ptr().cast_mut(),
            text(sp, c"name".as_ptr().cast_mut()),
            text(sp, c"botanical".as_ptr().cast_mut()),
            text(sp, c"description".as_ptr().cast_mut()),
        );
        let mut src: [u16; 1536] = [0; 1536];
        let mut q: [u16; 1024] = [0; 1024];
        wide(
            &raw mut src as *mut u16,
            ((size_of::<[u16; 1536]>() / size_of::<u16>()) as i32),
            &raw mut search as *mut i8,
        );
        wide(
            &raw mut q as *mut u16,
            ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
            query,
        );
        let mut term: *mut u16 = &raw mut q as *mut u16;
        while iswctype(*term, 8u16) != 0 {
            term = term.add(1);
        }
        let mut n: usize = wcslen(term);
        while n != 0 && iswctype(*term.offset((n - 1usize) as isize), 8u16) != 0 {
            (*term.offset({
                let place = &raw mut n;
                *place -= 1;
                *place
            } as isize)) = 0u16;
        }
        if ((*term as i32) != 0
            && FindNLSStringEx(
                wide_ptr!(""),
                (4194304 | 1) as u32,
                &raw mut src as *mut u16,
                -1i32,
                term,
                -1i32,
                null_mut::<i32>(),
                null_mut::<_nlsversioninfo>(),
                null_mut::<c_void>(),
                0i64,
            ) < 0)
        {
            return false;
        }
    }
    return (match_any(
        sp,
        c"type".as_ptr().cast_mut(),
        filter,
        c"types".as_ptr().cast_mut(),
        false,
    ) as i32)
        != 0
        && (match_any(
            sp,
            c"sun".as_ptr().cast_mut(),
            filter,
            c"sun".as_ptr().cast_mut(),
            false,
        ) as i32)
            != 0
        && (match_any(
            sp,
            c"flowerColors".as_ptr().cast_mut(),
            filter,
            c"flower".as_ptr().cast_mut(),
            false,
        ) as i32)
            != 0
        && (match_any(
            sp,
            c"leafColor".as_ptr().cast_mut(),
            filter,
            c"leaves".as_ptr().cast_mut(),
            false,
        ) as i32)
            != 0
        && (match_any(
            sp,
            c"blooms".as_ptr().cast_mut(),
            filter,
            c"bloom".as_ptr().cast_mut(),
            false,
        ) as i32)
            != 0
        && (match_any(
            sp,
            c"traits".as_ptr().cast_mut(),
            filter,
            c"traits".as_ptr().cast_mut(),
            true,
        ) as i32)
            != 0;
}

static mut plant_search: *mut Json = unsafe { null_mut::<Json>() };
#[no_mangle]
pub unsafe extern "C" fn reset_plant_search() {
    drop(plant_search);
    plant_search = null_mut::<Json>();
}

unsafe fn criteria() -> *mut Json {
    if plant_search.is_null() {
        plant_search = node(OBJECT);
    }
    return plant_search;
}

#[no_mangle]
pub unsafe extern "C" fn format_plant_size(out: *mut i8, inches: f64, u: i32) {
    if u >= MM {
        snprintf(
            out,
            64usize,
            c"%.1f m".as_ptr().cast_mut(),
            round(inches * 0.254f64) / 10.0f64,
        );
    } else {
        format_length(out, round(inches / 6.0f64) * 6.0f64, FEET, 8);
        let z: *mut i8 = strstr(out, c" 0\"".as_ptr().cast_mut());
        if !z.is_null() && (*z.offset(3isize) as i32) == 0 {
            (*z) = 0 as i8;
        }
    }
}

unsafe fn plant_size_text(out: *mut i8, inches: f64) {
    format_plant_size(out, inches, units(plan()));
}

unsafe fn light_name(s: *mut i8) -> *mut i8 {
    return if strcmp(s, c"full".as_ptr().cast_mut()) == 0 {
        c"Full sun".as_ptr().cast_mut()
    } else {
        (if strcmp(s, c"part".as_ptr().cast_mut()) == 0 {
            c"Part shade".as_ptr().cast_mut()
        } else {
            c"Shade".as_ptr().cast_mut()
        })
    };
}

unsafe fn sun_names(sp: *mut Json, out: *mut i8) {
    let a: *mut Json = get(sp, c"sun".as_ptr().cast_mut());
    (*out.offset(0isize)) = 0 as i8;
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let n: usize = strlen(out);
                snprintf(
                    out.offset(n as isize),
                    96usize - n,
                    c"%s%s".as_ptr().cast_mut(),
                    if n != 0 {
                        c", ".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    light_name(str(at(a, i))),
                );
            }
            i += 1;
        }
    }
}

unsafe fn plant_hint(sp: *mut Json, out: *mut i8) {
    let mut h: [i8; 64] = [0; 64];
    let mut w: [i8; 64] = [0; 64];
    let mut sun: [i8; 96] = [0; 96];
    let mut extra: [i8; 192] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    plant_size_text(
        &raw mut h as *mut i8,
        num(sp, c"height".as_ptr().cast_mut()),
    );
    plant_size_text(
        &raw mut w as *mut i8,
        num(sp, c"spread".as_ptr().cast_mut()),
    );
    sun_names(sp, &raw mut sun as *mut i8);
    let bloom: *mut Json = get(sp, c"bloom".as_ptr().cast_mut());
    if !bloom.is_null() {
        snprintf(
            &raw mut extra as *mut i8,
            size_of::<[i8; 192]>(),
            c"   %s, %s".as_ptr().cast_mut(),
            text(bloom, c"season".as_ptr().cast_mut()),
            text(bloom, c"color".as_ptr().cast_mut()),
        );
    }
    snprintf(out,  1536usize , c"%s (%s)\r\n%s%s, zones %.0f to %.0f. %s. %s water.\r\n%s tall, %s wide in %.0f years.%s\r\n%s".as_ptr().cast_mut(), text(sp, c"name".as_ptr().cast_mut()), text(sp, c"botanical".as_ptr().cast_mut()), text(get(  app .lib .data, c"plantTypes".as_ptr().cast_mut()), text(sp, c"type".as_ptr().cast_mut())),  if  (flag(sp, c"evergreen".as_ptr().cast_mut()) as i32) != 0  { c", evergreen".as_ptr().cast_mut() } else { c"".as_ptr().cast_mut() } , zone(sp, 0), zone(sp, 1),   &raw mut sun  as *mut i8 , text(sp, c"water".as_ptr().cast_mut()),   &raw mut h  as *mut i8 ,   &raw mut w  as *mut i8 , num(sp, c"years".as_ptr().cast_mut()),   &raw mut extra  as *mut i8 , text(sp, c"description".as_ptr().cast_mut()));
}

unsafe fn add_column(h: *mut c_void, list: *mut c_void, index: i32, title: *mut u16, width: i32) {
    let mut r: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: width,
        bottom: 0,
    };
    MapDialogRect(h, &raw mut r);
    let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
        mask: (4 | 2) as u32,
        cx: r.right,
        pszText: title,
        ..zeroed()
    };
    (SendMessageW(list, (4096 + 97) as u32, index as u64, &raw mut col as i64) as i32);
}

unsafe fn add_option(h: *mut c_void, ctrl: i32, label: *mut u16) {
    SendDlgItemMessageW(h, ctrl, 323u32, 0u64, label as i64);
}

unsafe fn combo_selection(h: *mut c_void, ctrl: i32) -> i32 {
    return SendDlgItemMessageW(h, ctrl, 327u32, 0u64, 0i64) as i32;
}

unsafe fn set_option(h: *mut c_void, ctrl: i32, n: i32) {
    SendDlgItemMessageW(h, ctrl, 334u32, n as u64, 0i64);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Criterion {
    pub group: *mut i8,
    pub value: *mut i8,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct PlantRow {
    pub item: *mut Json,
    pub image: i32,
    pub sort: [u16; 128],
}
#[repr(C)]
#[derive(Copy, Clone)]
struct PlantChooser {
    pub layout: DialogLayout,
    pub check: [Criterion; 64],
    pub n: i32,
    pub count0: i32,
    pub matches: i32,
    pub all: *mut PlantRow,
    pub rows: *mut PlantRow,
    pub selected: *mut Json,
    pub busy: bool,
    pub image: bool,
    pub preview: SpecPreview,
}
static mut water_choices: [*mut i8; 4] = unsafe {
    [
        c"any".as_ptr().cast_mut(),
        c"low".as_ptr().cast_mut(),
        c"medium".as_ptr().cast_mut(),
        c"high".as_ptr().cast_mut(),
    ]
};
unsafe fn add_filter(
    h: *mut c_void,
    d: *mut PlantChooser,
    group: *mut i8,
    key: *mut i8,
    label: *mut i8,
) {
    if ((*d).n >= ((size_of::<[Criterion; 64]>() / size_of::<Criterion>()) as i32)) {
        return;
    }
    let mut buf: [i8; 256] = [0; 256];
    let mut title: [u16; 256] = [0; 256];
    let name: *mut i8 = if strcmp(group, c"types".as_ptr().cast_mut()) == 0 {
        c"Type".as_ptr().cast_mut()
    } else {
        (if strcmp(group, c"sun".as_ptr().cast_mut()) == 0 {
            c"Sun".as_ptr().cast_mut()
        } else {
            (if strcmp(group, c"bloom".as_ptr().cast_mut()) == 0 {
                c"Bloom".as_ptr().cast_mut()
            } else {
                (if strcmp(group, c"leaves".as_ptr().cast_mut()) == 0 {
                    c"Leaves".as_ptr().cast_mut()
                } else {
                    (if strcmp(group, c"traits".as_ptr().cast_mut()) == 0 {
                        c"Trait".as_ptr().cast_mut()
                    } else {
                        (if strcmp(group, c"flower".as_ptr().cast_mut()) == 0 {
                            c"Flower".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        })
                    })
                })
            })
        })
    };
    snprintf(
        &raw mut buf as *mut i8,
        size_of::<[i8; 256]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        name,
        if (*name as i32) != 0 {
            c"  /  ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        if !label.is_null() { label } else { key },
    );
    wide(
        &raw mut title as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        &raw mut buf as *mut i8,
    );
    let mut entry: tagLVITEMW = tagLVITEMW {
        mask: 1u32,
        iItem: (*d).n,
        pszText: &raw mut title as *mut u16,
        ..zeroed()
    };
    if (SendMessageW(
        GetDlgItem(h, 16),
        (4096 + 77) as u32,
        0u64,
        &raw mut entry as i64,
    ) as i32)
        >= 0
    {
        (*(&raw mut (*d).check as *mut Criterion).offset({
            let place = &raw mut (*d).n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Criterion {
            group: group,
            value: key,
        };
    }
}

unsafe fn make_filters(h: *mut c_void, d: *mut PlantChooser) {
    let list: *mut c_void = GetDlgItem(h, 16);
    (SendMessageW(
        list,
        (4096 + 54) as u32,
        0u64,
        (((4 | 32) | 65536) | 16384) as i64,
    ) as u32);
    add_column(h, list, 0, wide_ptr!("Search criteria"), 155);
    let types: *mut Json = get(app.lib.data, c"plantTypes".as_ptr().cast_mut());
    let traits: *mut Json = get(app.lib.data, c"plantTraits".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(types) {
            add_filter(
                h,
                d,
                c"types".as_ptr().cast_mut(),
                (*at(types, i)).key,
                str(at(types, i)),
            );
            i += 1;
        }
    }
    add_filter(
        h,
        d,
        c"".as_ptr().cast_mut(),
        c"evergreen".as_ptr().cast_mut(),
        c"Evergreen only".as_ptr().cast_mut(),
    );
    let mut suns: [*mut i8; 3] = [
        c"full".as_ptr().cast_mut(),
        c"part".as_ptr().cast_mut(),
        c"shade".as_ptr().cast_mut(),
    ];
    let mut times0: [*mut i8; 4] = [
        c"Winter".as_ptr().cast_mut(),
        c"Spring".as_ptr().cast_mut(),
        c"Summer".as_ptr().cast_mut(),
        c"Fall".as_ptr().cast_mut(),
    ];
    let mut colors: [*mut i8; 7] = [
        c"White".as_ptr().cast_mut(),
        c"Pink".as_ptr().cast_mut(),
        c"Red".as_ptr().cast_mut(),
        c"Purple".as_ptr().cast_mut(),
        c"Blue".as_ptr().cast_mut(),
        c"Yellow".as_ptr().cast_mut(),
        c"Orange".as_ptr().cast_mut(),
    ];
    let mut leaves: [*mut i8; 5] = [
        c"Green".as_ptr().cast_mut(),
        c"Dark green".as_ptr().cast_mut(),
        c"Light green".as_ptr().cast_mut(),
        c"Blue-green".as_ptr().cast_mut(),
        c"Red/purple".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            add_filter(
                h,
                d,
                c"sun".as_ptr().cast_mut(),
                *(&raw mut suns as *mut *mut i8).offset(i as isize),
                light_name(*(&raw mut suns as *mut *mut i8).offset(i as isize)),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            add_filter(
                h,
                d,
                c"bloom".as_ptr().cast_mut(),
                *(&raw mut times0 as *mut *mut i8).offset(i as isize),
                null_mut::<i8>(),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
            add_filter(
                h,
                d,
                c"flower".as_ptr().cast_mut(),
                *(&raw mut colors as *mut *mut i8).offset(i as isize),
                null_mut::<i8>(),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            add_filter(
                h,
                d,
                c"leaves".as_ptr().cast_mut(),
                *(&raw mut leaves as *mut *mut i8).offset(i as isize),
                null_mut::<i8>(),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(traits) {
            add_filter(
                h,
                d,
                c"traits".as_ptr().cast_mut(),
                str(at(traits, i)),
                null_mut::<i8>(),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let mut title: [u16; 32] = [0; 32];
                wide(
                    &raw mut title as *mut u16,
                    ((size_of::<[u16; 32]>() / size_of::<u16>()) as i32),
                    *(&raw mut water_choices as *mut *mut i8).offset(i as isize),
                );
                (*(&raw mut title as *mut u16).offset(0isize)) =
                    towupper(*(&raw mut title as *mut u16).offset(0isize));
                add_option(h, 11, &raw mut title as *mut u16);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i <= 13 {
            {
                let mut label: [u16; 24] = [0; 24];
                swprintf(
                    &raw mut label as *mut u16,
                    (((size_of::<[u16; 24]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%d"),
                    i,
                );
                {
                    let mut j: i32 = 12;
                    while j <= 13 {
                        add_option(
                            h,
                            j,
                            if i != 0 {
                                (&raw mut label as *mut u16)
                            } else {
                                wide_ptr!("Any")
                            },
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let mut ft: [i32; 11] = [0, 1, 2, 4, 6, 10, 15, 20, 30, 50, 80];
    let mut m: [f64; 11] = [
        0.0f64, 0.3f64, 0.6f64, 1.0f64, 2.0f64, 3.0f64, 5.0f64, 8.0f64, 10.0f64, 15.0f64, 25.0f64,
    ];
    let metric: bool = units(plan()) >= MM;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 11]>() / size_of::<i32>()) as i32)) {
            {
                let mut label: [u16; 32] = [0; 32];
                if metric {
                    swprintf(
                        &raw mut label as *mut u16,
                        (((size_of::<[u16; 32]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%g m"),
                        *(&raw mut m as *mut f64).offset(i as isize),
                    );
                } else {
                    swprintf(
                        &raw mut label as *mut u16,
                        (((size_of::<[u16; 32]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%d'"),
                        *(&raw mut ft as *mut i32).offset(i as isize),
                    );
                }
                {
                    let mut j: i32 = 14;
                    while j <= 15 {
                        add_option(
                            h,
                            j,
                            if i != 0 {
                                (&raw mut label as *mut u16)
                            } else {
                                wide_ptr!("Any")
                            },
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    add_option(h, 25, wide_ptr!("3D plant"));
    add_option(h, 25, wide_ptr!("Plant image"));
    SendDlgItemMessageW(h, 10, 197u32, 255u64, 0i64);
    SendDlgItemMessageW(
        h,
        10,
        (5376 + 1) as u32,
        0u64,
        wide_ptr!("Name or description") as i64,
    );
}

unsafe fn load_filters(h: *mut c_void, d: *mut PlantChooser) {
    (*d).busy = true;
    let f: *mut Json = criteria();
    let mut value: [u16; 256] = [0; 256];
    wide(
        &raw mut value as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        text(f, c"query".as_ptr().cast_mut()),
    );
    SetDlgItemTextW(h, 10, &raw mut value as *mut u16);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            if (is(
                f,
                c"water".as_ptr().cast_mut(),
                *(&raw mut water_choices as *mut *mut i8).offset(i as isize),
            ) as i32)
                != 0
                || i == 0
            {
                set_option(h, 11, i);
            }
            i += 1;
        }
    }
    set_option(
        h,
        12,
        clamp(num(f, c"zoneFrom".as_ptr().cast_mut()), 0.0f64, 13.0f64) as i32,
    );
    set_option(
        h,
        13,
        clamp(num(f, c"zoneTo".as_ptr().cast_mut()), 0.0f64, 13.0f64) as i32,
    );
    set_option(h, 14, num(f, c"heightLow".as_ptr().cast_mut()) as i32);
    set_option(h, 15, num(f, c"heightHigh".as_ptr().cast_mut()) as i32);
    set_option(h, 25, if ((*d).image as i32) != 0 { 1 } else { 0 });
    CheckDlgButton(
        h,
        18,
        (if (flag(f, c"scientific".as_ptr().cast_mut()) as i32) != 0 {
            1
        } else {
            0
        }) as u32,
    );
    {
        let mut i: i32 = 0;
        while i < (*d).n {
            {
                let c: Criterion = *(&raw mut (*d).check as *mut Criterion).offset(i as isize);
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.stateMask = 61440u32;
                    _macro_lvi.state = (((if (flag(
                        if (*c.group as i32) != 0 {
                            get(f, c.group)
                        } else {
                            f
                        },
                        c.value,
                    ) as i32)
                        != 0
                    {
                        2
                    } else {
                        1
                    }) << 12) as u32);
                    SendMessageW(
                        GetDlgItem(h, 16),
                        (4096 + 43) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
            }
            i += 1;
        }
    }
    (*d).busy = false;
}

unsafe fn read_filters(h: *mut c_void, d: *mut PlantChooser) {
    let f: *mut Json = criteria();
    let mut query: [u16; 256] = [0; 256];
    let mut buf: [i8; 1024] = [0; 1024];
    GetDlgItemTextW(
        h,
        10,
        &raw mut query as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
    );
    WideCharToMultiByte(
        65001u32,
        0u32,
        &raw mut query as *mut u16,
        -1i32,
        &raw mut buf as *mut i8,
        (size_of::<[i8; 1024]>() as i32),
        null_mut::<i8>(),
        null_mut::<i32>(),
    );
    setstr(f, c"query".as_ptr().cast_mut(), &raw mut buf as *mut i8);
    let w: i32 = combo_selection(h, 11);
    setstr(
        f,
        c"water".as_ptr().cast_mut(),
        (*(&raw mut water_choices as *mut *mut i8).offset(
            (if (w > 0 && w < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                w
            } else {
                0
            }) as isize,
        )),
    );
    setnum(
        f,
        c"zoneFrom".as_ptr().cast_mut(),
        combo_selection(h, 12) as f64,
    );
    setnum(
        f,
        c"zoneTo".as_ptr().cast_mut(),
        combo_selection(h, 13) as f64,
    );
    setbool(
        f,
        c"scientific".as_ptr().cast_mut(),
        IsDlgButtonChecked(h, 18) == 1u32,
    );
    {
        let mut i: i32 = 0;
        while i < (*d).n {
            {
                let c: Criterion = *(&raw mut (*d).check as *mut Criterion).offset(i as isize);
                let group: *mut Json = if (*c.group as i32) != 0 {
                    ensure(f, c.group, OBJECT)
                } else {
                    f
                };
                if ((SendMessageW(GetDlgItem(h, 16), (4096 + 44) as u32, i as u64, 61440i64)
                    as u32)
                    >> 12)
                    - 1u32
                    != 0
                {
                    setbool(group, c.value, true);
                } else {
                    unset(group, c.value);
                }
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 14;
        while j <= 15 {
            {
                let k: i32 = combo_selection(h, j);
                let mut title: [u16; 32] = [0; 32];
                if k > 0 {
                    SendDlgItemMessageW(
                        h,
                        j,
                        328u32,
                        k as u64,
                        (&raw mut title as *mut u16) as i64,
                    );
                }
                let value: f64 = _wtof(&raw mut title as *mut u16);
                setnum(
                    f,
                    if j == 14 {
                        c"heightLow".as_ptr().cast_mut()
                    } else {
                        c"heightHigh".as_ptr().cast_mut()
                    },
                    (if k > 0 { k } else { 0 }) as f64,
                );
                setnum(
                    f,
                    if j == 14 {
                        c"heightFrom".as_ptr().cast_mut()
                    } else {
                        c"heightTo".as_ptr().cast_mut()
                    },
                    if units(plan()) >= MM {
                        (value / 0.0254f64)
                    } else {
                        (value * 12.0f64)
                    },
                );
            }
            j += 1;
        }
    }
    (*d).image = combo_selection(h, 25) == 1;
}

unsafe fn load_plant_icons(h: *mut c_void, d: *mut PlantChooser) {
    let list: *mut c_void = GetDlgItem(h, 20);
    (SendMessageW(
        list,
        (4096 + 54) as u32,
        0u64,
        ((32 | 65536) | 16384) as i64,
    ) as u32);
    add_column(h, list, 0, wide_ptr!("Common name"), 180);
    add_column(h, list, 1, wide_ptr!("Scientific name"), 174);
    add_column(h, list, 2, wide_ptr!("Zones"), 46);
    let items: *mut Json = get(app.lib.data, c"items".as_ptr().cast_mut());
    (*d).all = (resize(
        null_mut::<c_void>(),
        ((count(items) as usize) * size_of::<PlantRow>()),
    ) as *mut PlantRow);
    (*d).rows = (resize(
        null_mut::<c_void>(),
        ((count(items) as usize) * size_of::<PlantRow>()),
    ) as *mut PlantRow);
    let sz: i32 = clamp(
        MulDiv(40, GetDpiForWindow(h) as i32, 96) as f64,
        28.0f64,
        96.0f64,
    ) as i32;
    let images: *mut c_void = ImageList_Create(sz, sz, (24 | 1) as u32, 98, 4);
    if !images.is_null() {
        (SendMessageW(list, (4096 + 3) as u32, 1u64, images as i64) as *mut c_void);
    }
    let dc: *mut c_void = GetDC(h);
    let mem: *mut c_void = if !dc.is_null() {
        CreateCompatibleDC(dc)
    } else {
        null_mut::<c_void>()
    };
    let bmp: *mut c_void = if !mem.is_null() {
        CreateCompatibleBitmap(dc, sz, sz)
    } else {
        null_mut::<c_void>()
    };
    let old: *mut c_void = if !bmp.is_null() {
        SelectObject(mem, bmp)
    } else {
        null_mut::<c_void>()
    };
    let mut rect: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: sz,
        bottom: sz,
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let item: *mut Json = at(items, i);
                let sp: *mut Json = get(item, c"plant".as_ptr().cast_mut());
                if sp.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut image: i32 = -1i32;
                if !images.is_null() && !old.is_null() {
                    FillRect(mem, &raw mut rect, GetStockObject(0));
                    plant_icon(mem, rect, item, sp);
                    SelectObject(mem, old);
                    image = ImageList_AddMasked(
                        images,
                        bmp,
                        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                            | ((255u8 as u32) << 16)),
                    );
                    SelectObject(mem, bmp);
                }
                (*(*d).all.offset({
                    let place = &raw mut (*d).count0;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = PlantRow {
                    item: item,
                    image: image,
                    ..zeroed()
                };
            }
            i += 1;
        }
    }
    if !old.is_null() {
        SelectObject(mem, old);
    }
    if !bmp.is_null() {
        DeleteObject(bmp);
    }
    if !mem.is_null() {
        DeleteDC(mem);
    }
    if !dc.is_null() {
        ReleaseDC(h, dc);
    }
}

unsafe extern "C" fn compare_plants(a: *mut c_void, b: *mut c_void) -> i32 {
    let p: *mut PlantRow = a as *mut PlantRow;
    let q: *mut PlantRow = b as *mut PlantRow;
    let order: i32 = CompareStringOrdinal(
        &raw mut (*p).sort as *mut u16,
        -1i32,
        &raw mut (*q).sort as *mut u16,
        -1i32,
        1,
    );
    return if order == 2 {
        strcmp(id((*p).item), id((*q).item))
    } else {
        (order - 2)
    };
}

unsafe fn select_plant(h: *mut c_void, d: *mut PlantChooser) {
    let i: i32 = (SendMessageW(
        GetDlgItem(h, 20),
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    (*d).selected = (if i >= 0 && i < (*d).matches {
        (*(*d).rows.offset(i as isize)).item
    } else {
        null_mut::<Json>()
    });
    EnableWindow(
        GetDlgItem(h, 1),
        (((*d).selected != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    EnableWindow(
        GetDlgItem(h, 23),
        (((*d).selected != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    preview_dispose(&raw mut (*d).preview);
    if !(*d).selected.is_null() {
        let mut hint: [i8; 1536] = [0; 1536];
        let mut title: [u16; 1536] = [0; 1536];
        plant_hint(
            get((*d).selected, c"plant".as_ptr().cast_mut()),
            &raw mut hint as *mut i8,
        );
        wide(
            &raw mut title as *mut u16,
            ((size_of::<[u16; 1536]>() / size_of::<u16>()) as i32),
            &raw mut hint as *mut i8,
        );
        SetDlgItemTextW(h, 22, &raw mut title as *mut u16);
        preview_asset(&raw mut (*d).preview, (*d).selected, LIB_OBJECT);
    } else {
        SetDlgItemTextW(
            h,
            22,
            if (*d).matches != 0 {
                wide_ptr!("Choose a plant.")
            } else {
                wide_ptr!("No plants match. Try clearing a search criterion.")
            },
        );
    }
    InvalidateRect(GetDlgItem(h, 21), null_mut::<tagRECT>(), 0);
}

unsafe fn fill_plants(h: *mut c_void, d: *mut PlantChooser) {
    (*d).busy = true;
    read_filters(h, d);
    let f: *mut Json = criteria();
    let list: *mut c_void = GetDlgItem(h, 20);
    SendMessageW(list, 11u32, 0u64, 0i64);
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    let scientific: bool = flag(f, c"scientific".as_ptr().cast_mut());
    (*d).matches = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*d).count0 {
            {
                let sp: *mut Json = get(
                    (*(*d).all.offset(i as isize)).item,
                    c"plant".as_ptr().cast_mut(),
                );
                if !plant_matches(sp, f) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let p: *mut PlantRow = (*d).rows.offset({
                    let place = &raw mut (*d).matches;
                    let old = *place;
                    *place += 1;
                    old
                } as isize);
                (*p) = *(*d).all.offset(i as isize);
                wide(
                    &raw mut (*p).sort as *mut u16,
                    ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32),
                    text(
                        sp,
                        if (scientific as i32) != 0 {
                            c"botanical".as_ptr().cast_mut()
                        } else {
                            c"name".as_ptr().cast_mut()
                        },
                    ),
                );
            }
            i += 1;
        }
    }
    qsort(
        (*d).rows as *mut c_void,
        (*d).matches as usize,
        size_of::<PlantRow>(),
        compare_plants as *mut c_void,
    );
    let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
        mask: 4u32,
        pszText: if (scientific as i32) != 0 {
            wide_ptr!("Scientific name")
        } else {
            wide_ptr!("Common name")
        },
        ..zeroed()
    };
    (SendMessageW(list, (4096 + 96) as u32, 0u64, &raw mut col as i64) as i32);
    col.pszText = if (scientific as i32) != 0 {
        wide_ptr!("Common name")
    } else {
        wide_ptr!("Scientific name")
    };
    (SendMessageW(list, (4096 + 96) as u32, 1u64, &raw mut col as i64) as i32);
    let mut start: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*d).matches {
            {
                let row: *mut PlantRow = (*d).rows.offset(i as isize);
                let sp: *mut Json = get((*row).item, c"plant".as_ptr().cast_mut());
                if (*d).selected == (*row).item {
                    start = i;
                }
                let mut item: tagLVITEMW = tagLVITEMW {
                    mask: (1 | 2) as u32,
                    iItem: i,
                    pszText: &raw mut (*row).sort as *mut u16,
                    iImage: (*row).image,
                    ..zeroed()
                };
                (SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut item as i64) as i32);
                let mut title: [u16; 180] = [0; 180];
                wide(
                    &raw mut title as *mut u16,
                    ((size_of::<[u16; 180]>() / size_of::<u16>()) as i32),
                    text(
                        sp,
                        if (scientific as i32) != 0 {
                            c"name".as_ptr().cast_mut()
                        } else {
                            c"botanical".as_ptr().cast_mut()
                        },
                    ),
                );
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = 1;
                    _macro_lvi.pszText = &raw mut title as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                swprintf(
                    &raw mut title as *mut u16,
                    (((size_of::<[u16; 180]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%.0f - %.0f"),
                    zone(sp, 0),
                    zone(sp, 1),
                );
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = 2;
                    _macro_lvi.pszText = &raw mut title as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
            }
            i += 1;
        }
    }
    if (*d).matches != 0 {
        {
            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                start as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        (SendMessageW(
            list,
            (4096 + 19) as u32,
            start as u64,
            (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    }
    let mut label: [u16; 80] = [0; 80];
    swprintf(
        &raw mut label as *mut u16,
        (((size_of::<[u16; 80]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d of %d plants match"),
        (*d).matches,
        (*d).count0,
    );
    SetDlgItemTextW(h, 19, &raw mut label as *mut u16);
    SendMessageW(list, 11u32, 1u64, 0i64);
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
    select_plant(h, d);
    (*d).busy = false;
}

unsafe extern "C" fn plant_chooser(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut PlantChooser = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut PlantChooser);
    if msg == 272u32 {
        d = lp as *mut PlantChooser;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).busy = true;
        if (*d).image {
            SetWindowTextW(h, wide_ptr!("Create Plant Image"));
        }
        static mut anchors: [DialogAnchor; 11] = unsafe {
            [
                DialogAnchor {
                    id: 16,
                    flags: GROW_Y,
                },
                DialogAnchor {
                    id: 17,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 19,
                    flags: GROW_X,
                },
                DialogAnchor {
                    id: 20,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 21,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 22,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 23,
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
                    id: 1,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 2,
                    flags: MOVE_X | MOVE_Y,
                },
            ]
        };
        init_dialog_layout(
            h,
            &raw mut (*d).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 11]>() / size_of::<DialogAnchor>()) as i32),
        );
        make_filters(h, d);
        load_plant_icons(h, d);
        load_filters(h, d);
        fill_plants(h, d);
        return 1i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*d).layout, msg, wp, lp) {
        return 1i64;
    }
    if msg == 43u32 && wp == 21u64 {
        let di: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        if (*d).preview.plan.is_null()
            || !preview_paint(&raw mut (*d).preview, (*di).hDC, (*di).rcItem)
        {
            FillRect((*di).hDC, &raw mut (*di).rcItem, GetSysColorBrush(5));
        }
        return 1i64;
    }
    if (*d).busy {
        return 0i64;
    }
    if msg == 78u32 {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).code == (-101i32 as u32) {
            let lv: *mut tagNMLISTVIEW = lp as *mut tagNMLISTVIEW;
            let delta: u32 = (*lv).uNewState ^ (*lv).uOldState;
            if (*n).idFrom == 16u64 && (delta & 61440u32) != 0 {
                fill_plants(h, d);
            }
            if (*n).idFrom == 20u64 && (delta & 2u32) != 0 {
                select_plant(h, d);
            }
        }
        if (*n).idFrom == 20u64
            && (*n).code == (-3i32 as u32)
            && (*(lp as *mut tagNMITEMACTIVATE)).iItem >= 0
            && !(*d).selected.is_null()
        {
            EndDialog(h, 1i64);
            return 1i64;
        }
        return 0i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    let event: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    if cmd == 2 || (cmd == 1 && !(*d).selected.is_null()) {
        EndDialog(h, cmd as i64);
    } else if cmd == 25 && event == 1 {
        (*d).image = combo_selection(h, 25) == 1;
    } else if cmd == 23 && !(*d).selected.is_null() {
        plant_info(
            h,
            (*d).selected,
            get((*d).selected, c"plant".as_ptr().cast_mut()),
            false,
        );
    } else if cmd == 17 {
        let scientific: bool = flag(criteria(), c"scientific".as_ptr().cast_mut());
        reset_plant_search();
        setbool(criteria(), c"scientific".as_ptr().cast_mut(), scientific);
        load_filters(h, d);
        fill_plants(h, d);
        SetFocus(GetDlgItem(h, 10));
    } else if (cmd == 10 && event == 768) || (cmd >= 11 && cmd <= 15 && event == 1) || cmd == 18 {
        fill_plants(h, d);
    } else {
        return 0i64;
    }
    return 1i64;
}

unsafe fn choose_plant(cmd: i32) {
    let p: *mut Json = plan();
    let f: *mut Json = criteria();
    let hardiness: f64 = num(p, c"plantZone".as_ptr().cast_mut());
    if num(f, c"zoneFrom".as_ptr().cast_mut()) == 0.0 && hardiness != 0.0 {
        setnum(f, c"zoneFrom".as_ptr().cast_mut(), hardiness);
        setnum(f, c"zoneTo".as_ptr().cast_mut(), hardiness);
    }
    let mut d: PlantChooser = PlantChooser {
        selected: app.item,
        image: cmd == PLANT_IMAGE
            || (is(
                p,
                c"plantRender".as_ptr().cast_mut(),
                c"image".as_ptr().cast_mut(),
            ) as i32)
                != 0,
        ..zeroed()
    };
    let result: i64 = native_dialog(
        app.instance,
        (216u16 as u64) as *mut u16,
        app.main,
        plant_chooser as *mut c_void,
        &raw mut d as i64,
    );
    preview_dispose(&raw mut d.preview);
    free(d.all as *mut c_void);
    free(d.rows as *mut c_void);
    if result != 1i64 || d.selected.is_null() {
        return;
    }
    let site: *mut Json = site_floor(p);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            if at(levels, i) == site && i != app.level {
                change_floor(i);
                break 'cycle1;
            }
            i += 1;
        }
    }
    app.item = d.selected;
    let opts: *mut Json = node(OBJECT);
    setstr(
        opts,
        c"render".as_ptr().cast_mut(),
        if (d.image as i32) != 0 {
            c"image".as_ptr().cast_mut()
        } else {
            c"3d".as_ptr().cast_mut()
        },
    );
    start_variant(PLACE, cmd, opts);
}

unsafe fn hardiness_dialog() {
    let zones: *mut Json = get(app.lib.data, c"plantZones".as_ptr().cast_mut());
    let items: *mut Json = get(app.lib.data, c"items".as_ptr().cast_mut());
    let rows: *mut Json = node(ARRAY);
    let current: i32 = clamp(
        num(plan(), c"plantZone".as_ptr().cast_mut()),
        0.0f64,
        13.0f64,
    ) as i32;
    list_row(rows, c"Not set".as_ptr().cast_mut(), c"Clear the site's hardiness zone. The Plant Chooser uses this zone as its starting filter.".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(zones) {
            {
                let z: *mut Json = at(zones, i);
                let lo: f64 = num(z, c"minF".as_ptr().cast_mut());
                let hi: f64 = num(z, c"maxF".as_ptr().cast_mut());
                let mut compatible: i32 = 0;
                {
                    let mut j: i32 = 0;
                    while j < count(items) {
                        {
                            let sp: *mut Json = get(at(items, j), c"plant".as_ptr().cast_mut());
                            if (!sp.is_null()
                                && zone(sp, 0) <= ((i + 1) as f64)
                                && zone(sp, 1) >= ((i + 1) as f64))
                            {
                                compatible += 1;
                            }
                        }
                        j += 1;
                    }
                }
                let mut label: [i8; 192] = [0; 192];
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 192]>(),
                    c"Zone %d     %.0f to %.0f F    (%.1f to %.1f C)     %d plants"
                        .as_ptr()
                        .cast_mut(),
                    i + 1,
                    lo,
                    hi,
                    (lo - 32.0f64) / 1.8f64,
                    (hi - 32.0f64) / 1.8f64,
                    compatible,
                );
                list_row(rows,   &raw mut label  as *mut i8 , c"Average annual extreme minimum temperature. Set this site's zone to filter plants that tolerate its winter lows.".as_ptr().cast_mut());
            }
            i += 1;
        }
    }
    let k: i32 = choose_item(
        null_mut::<c_void>(),
        wide_ptr!("Plant Hardiness Zones"),
        rows,
        current,
        wide_ptr!("Set site zone"),
    );
    drop(rows);
    if k < 0 || k > 13 {
        return;
    }
    setnum(criteria(), c"zoneFrom".as_ptr().cast_mut(), k as f64);
    setnum(criteria(), c"zoneTo".as_ptr().cast_mut(), k as f64);
    if k == current {
        return;
    }
    if k != 0 {
        setnum(plan(), c"plantZone".as_ptr().cast_mut(), k as f64);
    } else {
        unset(plan(), c"plantZone".as_ptr().cast_mut());
    }
    changed(true);
}

static mut render_choices: [i8; 30] = unsafe {
    [
        51i8, 100, 61, 51, 68, 32, 112, 108, 97, 110, 116, 124, 105, 109, 97, 103, 101, 61, 80,
        108, 97, 110, 116, 32, 105, 109, 97, 103, 101, 0,
    ]
};
#[repr(C)]
#[derive(Copy, Clone)]
struct GrowDialog {
    pub sample: [*mut Json; 6],
    pub n: i32,
    pub plants: i32,
    pub years: i32,
    pub season: i32,
    pub busy: bool,
}
static mut seasons: [*mut i8; 5] = unsafe {
    [
        c"growing".as_ptr().cast_mut(),
        c"spring".as_ptr().cast_mut(),
        c"summer".as_ptr().cast_mut(),
        c"fall".as_ptr().cast_mut(),
        c"winter".as_ptr().cast_mut(),
    ]
};
unsafe fn grow_sample(g: *mut GrowDialog, sp: *mut Json) {
    if (sp.is_null() || (*g).n >= ((size_of::<[*mut Json; 6]>() / size_of::<*mut Json>()) as i32)) {
        return;
    }
    {
        let mut j: i32 = 0;
        while j < (*g).n {
            if (*(&raw mut (*g).sample as *mut *mut Json).offset(j as isize)) == sp {
                return;
            }
            j += 1;
        }
    }
    (*(&raw mut (*g).sample as *mut *mut Json).offset({
        let place = &raw mut (*g).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = sp;
}

unsafe fn grow_examples(h: *mut c_void, g: *mut GrowDialog, years: i32, input: bool) {
    (*g).busy = true;
    (*g).years = age(years as f64) as i32;
    SendDlgItemMessageW(h, 10, (1024 + 5) as u32, 1u64, (*g).years as i64);
    if !input {
        SetDlgItemInt(h, 11, (*g).years as u32, 0);
    }
    let list: *mut c_void = GetDlgItem(h, 13);
    {
        let mut i: i32 = 0;
        while i < (*g).n {
            {
                let sp: *mut Json = *(&raw mut (*g).sample as *mut *mut Json).offset(i as isize);
                let mut buf: [u16; 160] = [0; 160];
                if ((SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32) <= i) {
                    wide(
                        &raw mut buf as *mut u16,
                        ((size_of::<[u16; 160]>() / size_of::<u16>()) as i32),
                        text(sp, c"name".as_ptr().cast_mut()),
                    );
                    let mut entry: tagLVITEMW = tagLVITEMW {
                        mask: 1u32,
                        iItem: i,
                        pszText: &raw mut buf as *mut u16,
                        ..zeroed()
                    };
                    (SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut entry as i64) as i32);
                }
                let s: V = plant_size(sp, (*g).years as f64);
                let mut size: [i8; 64] = [0; 64];
                plant_size_text(&raw mut size as *mut i8, s.y);
                wide(
                    &raw mut buf as *mut u16,
                    ((size_of::<[u16; 160]>() / size_of::<u16>()) as i32),
                    &raw mut size as *mut i8,
                );
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = 1;
                    _macro_lvi.pszText = &raw mut buf as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                plant_size_text(&raw mut size as *mut i8, s.x);
                wide(
                    &raw mut buf as *mut u16,
                    ((size_of::<[u16; 160]>() / size_of::<u16>()) as i32),
                    &raw mut size as *mut i8,
                );
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = 2;
                    _macro_lvi.pszText = &raw mut buf as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
            }
            i += 1;
        }
    }
    (*g).busy = false;
}

unsafe extern "C" fn grow_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut g: *mut GrowDialog = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut GrowDialog);
    if msg == 272u32 {
        g = lp as *mut GrowDialog;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        let list: *mut c_void = GetDlgItem(h, 13);
        (SendMessageW(
            list,
            (4096 + 54) as u32,
            0u64,
            (((32 | 65536) | 16384) | 1) as i64,
        ) as u32);
        add_column(h, list, 0, wide_ptr!("Species"), 178);
        add_column(h, list, 1, wide_ptr!("Height"), 73);
        add_column(h, list, 2, wide_ptr!("Spread"), 73);
        SendDlgItemMessageW(
            h,
            10,
            (1024 + 6) as u32,
            1u64,
            (((((((0u64 & 65535u64) as u16) as u32) | ((((20u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        );
        SendDlgItemMessageW(h, 10, (1024 + 20) as u32, 5u64, 0i64);
        SendDlgItemMessageW(h, 11, 197u32, 2u64, 0i64);
        let mut labels: [*mut u16; 5] = [
            wide_ptr!("Growing season, all in leaf and flower"),
            wide_ptr!("Spring"),
            wide_ptr!("Summer"),
            wide_ptr!("Fall"),
            wide_ptr!("Winter"),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut u16; 5]>() / size_of::<*mut u16>()) as i32)) {
                add_option(
                    h,
                    12,
                    *(&raw mut labels as *mut *mut u16).offset(i as isize),
                );
                i += 1;
            }
        }
        set_option(h, 12, (*g).season);
        let mut label: [u16; 64] = [
            79u16, 75, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0,
        ];
        if (*g).plants != 0 {
            swprintf(
                &raw mut label as *mut u16,
                (((size_of::<[u16; 64]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!("Grow %d plant%s"),
                (*g).plants,
                if (*g).plants == 1 {
                    wide_ptr!("")
                } else {
                    wide_ptr!("s")
                },
            );
        }
        SetDlgItemTextW(h, 1, &raw mut label as *mut u16);
        grow_examples(h, g, (*g).years, false);
        return 1i64;
    }
    if g.is_null() || ((*g).busy as i32) != 0 {
        return 0i64;
    }
    if msg == 276u32 && (lp as *mut c_void) == GetDlgItem(h, 10) {
        grow_examples(
            h,
            g,
            SendDlgItemMessageW(h, 10, 1024u32, 0u64, 0i64) as i32,
            false,
        );
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 11
        && (((((wp >> 16) & 65535u64) as u16) as i32) == 768
            || ((((wp >> 16) & 65535u64) as u16) as i32) == 512)
    {
        let mut ok: i32 = 0;
        let n: i32 = GetDlgItemInt(h, 11, &raw mut ok, 0) as i32;
        if ok != 0 || ((((wp >> 16) & 65535u64) as u16) as i32) == 512 {
            grow_examples(
                h,
                g,
                if ok != 0 { n } else { (*g).years },
                (((((wp >> 16) & 65535u64) as u16) as i32) == 768 && n <= 20),
            );
        }
    } else if cmd == 12 && ((((wp >> 16) & 65535u64) as u16) as i32) == 1 {
        let n: i32 = combo_selection(h, 12);
        if (n >= 0 && n < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            (*g).season = n;
        }
    } else if cmd == 1 || cmd == 2 {
        EndDialog(h, cmd as i64);
    } else {
        return 0i64;
    }
    return 1i64;
}

unsafe fn grow_dialog() {
    let p: *mut Json = plan();
    let mut g: GrowDialog = GrowDialog {
        years: age(number(p, c"plantGrowthYears".as_ptr().cast_mut(), 5.0f64)) as i32,
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            if is(
                p,
                c"plantSeason".as_ptr().cast_mut(),
                *(&raw mut seasons as *mut *mut i8).offset(i as isize),
            ) {
                g.season = i;
            }
            i += 1;
        }
    }
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let items: *mut Json = get(app.lib.data, c"items".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(objects) {
            {
                let sp: *mut Json = get(
                    get(
                        items,
                        text(at(objects, i), c"catalogId".as_ptr().cast_mut()),
                    ),
                    c"plant".as_ptr().cast_mut(),
                );
                if !sp.is_null() {
                    g.plants += 1;
                    grow_sample(&raw mut g, sp);
                }
            }
            i += 1;
        }
    }
    if g.n == 0 {
        grow_sample(
            &raw mut g,
            get(
                get(items, c"plant-red-oak".as_ptr().cast_mut()),
                c"plant".as_ptr().cast_mut(),
            ),
        );
        grow_sample(
            &raw mut g,
            get(
                get(items, c"plant-boxwood".as_ptr().cast_mut()),
                c"plant".as_ptr().cast_mut(),
            ),
        );
    }
    if native_dialog(
        app.instance,
        (217u16 as u64) as *mut u16,
        app.main,
        grow_proc as *mut c_void,
        &raw mut g as i64,
    ) != 1i64
    {
        return;
    }
    setnum(p, c"plantGrowthYears".as_ptr().cast_mut(), g.years as f64);
    if g.season != 0 {
        setstr(
            p,
            c"plantSeason".as_ptr().cast_mut(),
            *(&raw mut seasons as *mut *mut i8).offset(g.season as isize),
        );
    } else {
        unset(p, c"plantSeason".as_ptr().cast_mut());
    }
    {
        let mut i: i32 = 0;
        while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                plant_grow(
                    o,
                    get(
                        get(items, text(o, c"catalogId".as_ptr().cast_mut())),
                        c"plant".as_ptr().cast_mut(),
                    ),
                    g.years as f64,
                );
            }
            i += 1;
        }
    }
    changed(true);
}

unsafe extern "C" fn plant_card(
    dc: *mut c_void,
    mut r: tagRECT,
    draft: *mut Json,
    ctx: *mut c_void,
) {
    draft;
    let item: *mut Json = ctx as *mut Json;
    let sp: *mut Json = get(item, c"plant".as_ptr().cast_mut());
    FillRect(dc, &raw mut r, GetStockObject(0));
    let mut top: tagRECT = r;
    top.bottom = top.top + (r.bottom - r.top) / 2;
    plant_icon(dc, top, item, sp);
    r.top = top.bottom + 6;
    InflateRect(&raw mut r, -8i32, -4i32);
    let mut body: [u16; 1024] = [0; 1024];
    wide(
        &raw mut body as *mut u16,
        ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
        text(sp, c"description".as_ptr().cast_mut()),
    );
    SetTextColor(
        dc,
        ((((43u8 as i32) | (((42u8 as u16) as i32) << 8)) as u32) | ((38u8 as u32) << 16)),
    );
    SetBkMode(dc, 1);
    DrawTextW(
        dc,
        &raw mut body as *mut u16,
        -1i32,
        &raw mut r,
        ((16 | 2048) | 8192) as u32,
    );
}

unsafe fn plant_info(owner: *mut c_void, o: *mut Json, sp: *mut Json, editable: bool) -> bool {
    if sp.is_null() {
        return false;
    }
    let draft: *mut Json = if (editable as i32) != 0 {
        copy(o)
    } else {
        node(OBJECT)
    };
    let props: *mut Json = ensure(draft, c"props".as_ptr().cast_mut(), OBJECT);
    let fill: *mut i8 = text(props, c"fill".as_ptr().cast_mut());
    setstr(
        draft,
        c"fillMode".as_ptr().cast_mut(),
        if (is(
            props,
            c"fill".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"none".as_ptr().cast_mut()
        } else {
            (if (*fill as i32) == 35 {
                c"color".as_ptr().cast_mut()
            } else {
                c"default".as_ptr().cast_mut()
            })
        },
    );
    setstr(
        draft,
        c"fillColor".as_ptr().cast_mut(),
        if (*fill as i32) == 35 {
            fill
        } else {
            c"#7aa35c".as_ptr().cast_mut()
        },
    );
    let mut h: [i8; 64] = [0; 64];
    let mut w: [i8; 64] = [0; 64];
    let mut mature: [i8; 240] = [0; 240];
    let mut zones: [i8; 128] = [0; 128];
    let mut traits: [i8; 384] = [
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
    let mut sun: [i8; 96] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0,
    ];
    plant_size_text(
        &raw mut h as *mut i8,
        num(sp, c"height".as_ptr().cast_mut()),
    );
    plant_size_text(
        &raw mut w as *mut i8,
        num(sp, c"spread".as_ptr().cast_mut()),
    );
    snprintf(
        &raw mut mature as *mut i8,
        size_of::<[i8; 240]>(),
        c"%s x %s in %.0f years".as_ptr().cast_mut(),
        &raw mut h as *mut i8,
        &raw mut w as *mut i8,
        num(sp, c"years".as_ptr().cast_mut()),
    );
    snprintf(
        &raw mut zones as *mut i8,
        size_of::<[i8; 128]>(),
        c"%.0f to %.0f".as_ptr().cast_mut(),
        zone(sp, 0),
        zone(sp, 1),
    );
    let t: *mut Json = get(sp, c"traits".as_ptr().cast_mut());
    let s: *mut Json = get(sp, c"sun".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(t) {
            {
                let k: usize = strlen(&raw mut traits as *mut i8);
                snprintf(
                    (&raw mut traits as *mut i8).offset(k as isize),
                    size_of::<[i8; 384]>() - k,
                    c"%s%s".as_ptr().cast_mut(),
                    if k != 0 {
                        c", ".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    str(at(t, i)),
                );
            }
            i += 1;
        }
    }
    sun_names(sp, &raw mut sun as *mut i8);
    let mut lighting: [i8; 256] = [0; 256];
    let mut hardy: [i8; 192] = [0; 192];
    let mut bloom: [i8; 192] = [0; 192];
    let mut type_: [i8; 128] = [0; 128];
    let low: f64 = num(
        at(
            get(app.lib.data, c"plantZones".as_ptr().cast_mut()),
            (zone(sp, 0) as i32) - 1,
        ),
        c"minF".as_ptr().cast_mut(),
    );
    snprintf(
        &raw mut hardy as *mut i8,
        size_of::<[i8; 192]>(),
        c"USDA zones %s, winter lows to %.0f %s."
            .as_ptr()
            .cast_mut(),
        &raw mut zones as *mut i8,
        if units(plan()) >= MM {
            round((low - 32.0f64) / 1.8f64)
        } else {
            low
        },
        if units(plan()) >= MM {
            c"C".as_ptr().cast_mut()
        } else {
            c"F".as_ptr().cast_mut()
        },
    );
    snprintf(
        &raw mut lighting as *mut i8,
        size_of::<[i8; 256]>(),
        c"%s".as_ptr().cast_mut(),
        if count(s) > 1 {
            (&raw mut sun as *mut i8)
        } else {
            (if strcmp(str(at(s, 0)), c"full".as_ptr().cast_mut()) == 0 {
                c"At least 6 hours of direct sun daily.".as_ptr().cast_mut()
            } else {
                (if strcmp(str(at(s, 0)), c"part".as_ptr().cast_mut()) == 0 {
                    c"Morning sun and afternoon shade.".as_ptr().cast_mut()
                } else {
                    c"Grows in full shade.".as_ptr().cast_mut()
                })
            })
        },
    );
    snprintf(
        &raw mut type_ as *mut i8,
        size_of::<[i8; 128]>(),
        c"%s%s".as_ptr().cast_mut(),
        text(
            get(app.lib.data, c"plantTypes".as_ptr().cast_mut()),
            text(sp, c"type".as_ptr().cast_mut()),
        ),
        if (flag(sp, c"evergreen".as_ptr().cast_mut()) as i32) != 0 {
            c", evergreen".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
    );
    let b: *mut Json = get(sp, c"bloom".as_ptr().cast_mut());
    snprintf(
        &raw mut bloom as *mut i8,
        size_of::<[i8; 192]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        text(b, c"season".as_ptr().cast_mut()),
        if !b.is_null() {
            c", ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        text(b, c"color".as_ptr().cast_mut()),
    );
    let mut fields: [Setting; 38] = [Setting { page: wide_ptr!("Plant"), path: c"props.age".as_ptr().cast_mut(), label: wide_ptr!("Years after planting"), type_: INTEGER, initial: 5.0f64, min: 0.0f64, max: 20.0f64, ..zeroed() }, Setting { page: wide_ptr!("Plant"), path: c"width".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial: 1.0f64, min: 1.0f64, max: 12000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Plant"), path: c"depth".as_ptr().cast_mut(), label: wide_ptr!("Depth"), type_: POSITIVE, initial: 1.0f64, min: 1.0f64, max: 12000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Plant"), path: c"height".as_ptr().cast_mut(), label: wide_ptr!("Height"), type_: POSITIVE, initial: 1.0f64, min: 1.0f64, max: 12000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Plant"), path: c"rotation".as_ptr().cast_mut(), label: wide_ptr!("Rotation (degrees)"), type_: DEGREES, ..zeroed() }, Setting { page: wide_ptr!("Plant"), path: c"props.followTerrain".as_ptr().cast_mut(), label: wide_ptr!("Sits on terrain"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Plant"), path: c"elevation".as_ptr().cast_mut(), label: wide_ptr!("Height above ground"), type_: DISTANCE, ..zeroed() }, Setting { page: wide_ptr!("Plant"), path: c"x".as_ptr().cast_mut(), label: wide_ptr!("X position"), type_: DISTANCE, ..zeroed() }, Setting { page: wide_ptr!("Plant"), path: c"y".as_ptr().cast_mut(), label: wide_ptr!("Y position"), type_: DISTANCE, ..zeroed() }, Setting { page: wide_ptr!("Plant information"), path: c"_common".as_ptr().cast_mut(), label: wide_ptr!("Common name"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: text(sp, c"name".as_ptr().cast_mut()), ..zeroed() }, Setting { page: wide_ptr!("Plant information"), path: c"_botanical".as_ptr().cast_mut(), label: wide_ptr!("Botanical name"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: text(sp, c"botanical".as_ptr().cast_mut()), ..zeroed() }, Setting { page: wide_ptr!("Plant information"), path: c"_type".as_ptr().cast_mut(), label: wide_ptr!("Type"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut type_  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Plant information"), path: c"_size".as_ptr().cast_mut(), label: wide_ptr!("Mature height x spread"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut mature  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Plant information"), path: c"_zones".as_ptr().cast_mut(), label: wide_ptr!("Hardiness zones"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut zones  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Plant information"), path: c"_sun".as_ptr().cast_mut(), label: wide_ptr!("Sun"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut sun  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Plant information"), path: c"_water".as_ptr().cast_mut(), label: wide_ptr!("Water"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: text(sp, c"water".as_ptr().cast_mut()), ..zeroed() }, Setting { page: wide_ptr!("Plant information"), path: c"_traits".as_ptr().cast_mut(), label: wide_ptr!("Traits"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut traits  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Plant information"), path: c"_growth".as_ptr().cast_mut(), label: wide_ptr!("Growth rate"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: text(sp, c"growth".as_ptr().cast_mut()), ..zeroed() }, Setting { page: wide_ptr!("Plant description"), path: c"_description".as_ptr().cast_mut(), label: wide_ptr!("Description"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: text(sp, c"description".as_ptr().cast_mut()), ..zeroed() }, Setting { page: wide_ptr!("Plant description"), path: c"_lighting".as_ptr().cast_mut(), label: wide_ptr!("Lighting"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut lighting  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Plant description"), path: c"_hardiness".as_ptr().cast_mut(), label: wide_ptr!("Hardiness"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut hardy  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Plant description"), path: c"_leaf".as_ptr().cast_mut(), label: wide_ptr!("Leaf color"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: text(sp, c"leafColor".as_ptr().cast_mut()), ..zeroed() }, Setting { page: wide_ptr!("Plant description"), path: c"_fall".as_ptr().cast_mut(), label: wide_ptr!("Fall color"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: text(sp, c"fall".as_ptr().cast_mut()), ..zeroed() }, Setting { page: wide_ptr!("Plant description"), path: c"_bloom".as_ptr().cast_mut(), label: wide_ptr!("Bloom"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut bloom  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Image and symbol"), path: c"props.render".as_ptr().cast_mut(), label: wide_ptr!("Object type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut render_choices  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Image and symbol"), path: c"props.facesCamera".as_ptr().cast_mut(), label: wide_ptr!("Image faces camera"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Image and symbol"), path: c"props.reverse".as_ptr().cast_mut(), label: wide_ptr!("Reverse image"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Image and symbol"), path: c"props.symbol".as_ptr().cast_mut(), label: wide_ptr!("Plan symbol"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=By plant type|deciduous=Deciduous tree|conifer=Conifer|palm=Palm|shrub=Shrub|perennial=Perennial|grass=Ornamental grass|groundcover=Groundcover|circle=Circle".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Image and symbol"), path: c"fillMode".as_ptr().cast_mut(), label: wide_ptr!("Symbol fill"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"default=Default|none=Transparent|color=Custom color".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Image and symbol"), path: c"fillColor".as_ptr().cast_mut(), label: wide_ptr!("Custom fill color"), type_: HEX_COLOR, ..zeroed() }, Setting { page: wide_ptr!("Image and symbol"), path: c"props.label".as_ptr().cast_mut(), label: wide_ptr!("Show label"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Image and symbol"), path: c"props.labelText".as_ptr().cast_mut(), label: wide_ptr!("Custom label"), type_: LABEL, ..zeroed() }, Setting { page: wide_ptr!("Components"), path: c"props.schedule".as_ptr().cast_mut(), label: wide_ptr!("Include in schedule"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Components"), path: c"props.inList".as_ptr().cast_mut(), label: wide_ptr!("Include in materials list"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Components"), path: c"props.price".as_ptr().cast_mut(), label: wide_ptr!("Price each"), type_: REAL_VALUE, initial: plant_price(sp), min: 0.0f64, max: 100000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Components"), path: c"props.supplier".as_ptr().cast_mut(), label: wide_ptr!("Supplier"), type_: LABEL, ..zeroed() }, Setting { page: wide_ptr!("Components"), path: c"props.code".as_ptr().cast_mut(), label: wide_ptr!("Code"), type_: LABEL, ..zeroed() }, Setting { page: wide_ptr!("Components"), path: c"props.comments".as_ptr().cast_mut(), label: wide_ptr!("Comments"), type_: LABEL, ..zeroed() }];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Plant Specification"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 38]>() / size_of::<Setting>()) as i32),
        owner: owner,
        ..zeroed()
    };
    if !editable {
        let mut start: i32 = 0;
        while (start < ((size_of::<[Setting; 38]>() / size_of::<Setting>()) as i32)
            && (*(&raw mut fields as *mut Setting).offset(start as isize)).type_ != READ_FIELD)
        {
            start += 1;
        }
        let mut n: i32 = start;
        while (n < ((size_of::<[Setting; 38]>() / size_of::<Setting>()) as i32)
            && (*(&raw mut fields as *mut Setting).offset(n as isize)).type_ == READ_FIELD)
        {
            n += 1;
        }
        ui.title = wide_ptr!("Plant Information");
        ui.fields = (&raw mut fields as *mut Setting).offset(start as isize);
        ui.count = n - start;
        ui.diagram = plant_card as *mut c_void;
        ui.context = o as *mut c_void;
    }
    if (inspect_settings(&raw mut ui) as i32) != 0 && (editable as i32) != 0 {
        let years: f64 = num(props, c"age".as_ptr().cast_mut());
        let before: f64 = num(
            get(o, c"props".as_ptr().cast_mut()),
            c"age".as_ptr().cast_mut(),
        );
        if years != before {
            let projection: *mut Json = copy(o);
            plant_grow(projection, sp, years);
            let mut dims: [*mut i8; 3] = [
                c"width".as_ptr().cast_mut(),
                c"depth".as_ptr().cast_mut(),
                c"height".as_ptr().cast_mut(),
            ];
            {
                let mut k: i32 = 0;
                while k < 3 {
                    if num(o, *(&raw mut dims as *mut *mut i8).offset(k as isize))
                        == num(draft, *(&raw mut dims as *mut *mut i8).offset(k as isize))
                    {
                        setnum(
                            draft,
                            *(&raw mut dims as *mut *mut i8).offset(k as isize),
                            num(
                                projection,
                                *(&raw mut dims as *mut *mut i8).offset(k as isize),
                            ),
                        );
                    }
                    k += 1;
                }
            }
            drop(projection);
        }
        setstr(
            props,
            c"fill".as_ptr().cast_mut(),
            if (is(
                draft,
                c"fillMode".as_ptr().cast_mut(),
                c"color".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                text(draft, c"fillColor".as_ptr().cast_mut())
            } else {
                text(draft, c"fillMode".as_ptr().cast_mut())
            },
        );
        unset(draft, c"fillMode".as_ptr().cast_mut());
        unset(draft, c"fillColor".as_ptr().cast_mut());
        merge_fields(o, draft);
        changed(true);
    }
    drop(draft);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn plant_specification(o: *mut Json) -> bool {
    return plant_info(
        null_mut::<c_void>(),
        o,
        get(definition(app.lib, o), c"plant".as_ptr().cast_mut()),
        true,
    );
}

#[no_mangle]
pub unsafe extern "C" fn plant_schedule(
    p: *mut Json,
    level: *mut i8,
    estimate0: bool,
) -> *mut Json {
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let items: *mut Json = get(app.lib.data, c"items".as_ptr().cast_mut());
    let rows: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
                if (!level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level))
                    || !option(
                        props,
                        if (estimate0 as i32) != 0 {
                            c"inList".as_ptr().cast_mut()
                        } else {
                            c"schedule".as_ptr().cast_mut()
                        },
                        true,
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let item: *mut Json = get(items, text(o, c"catalogId".as_ptr().cast_mut()));
                let sp: *mut Json = get(item, c"plant".as_ptr().cast_mut());
                if sp.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let price: f64 = number(props, c"price".as_ptr().cast_mut(), plant_price(sp));
                let mut key: [i8; 160] = [0; 160];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 160]>(),
                    c"%s".as_ptr().cast_mut(),
                    id(item),
                );
                let mut r: *mut Json = get(rows, &raw mut key as *mut i8);
                if !r.is_null() && price != num(r, c"price".as_ptr().cast_mut()) {
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 160]>(),
                        c"%s/%.17g".as_ptr().cast_mut(),
                        id(item),
                        price,
                    );
                    r = get(rows, &raw mut key as *mut i8);
                }
                if r.is_null() {
                    if count(rows) >= 10000 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    r = put(rows, &raw mut key as *mut i8, node(OBJECT));
                    setstr(r, c"id".as_ptr().cast_mut(), id(item));
                    setnum(r, c"price".as_ptr().cast_mut(), price);
                }
                setnum(
                    r,
                    c"qty".as_ptr().cast_mut(),
                    num(r, c"qty".as_ptr().cast_mut()) + 1.0f64,
                );
                setnum(
                    r,
                    c"height".as_ptr().cast_mut(),
                    fmax(
                        num(r, c"height".as_ptr().cast_mut()),
                        num(o, c"height".as_ptr().cast_mut()),
                    ),
                );
                setnum(
                    r,
                    c"spread".as_ptr().cast_mut(),
                    fmax(
                        num(r, c"spread".as_ptr().cast_mut()),
                        fmax(
                            num(o, c"width".as_ptr().cast_mut()),
                            num(o, c"depth".as_ptr().cast_mut()),
                        ),
                    ),
                );
            }
            i += 1;
        }
    }
    return rows;
}

#[no_mangle]
pub unsafe extern "C" fn plant_command(cmd: i32) -> bool {
    if cmd == PLANT_GROW {
        grow_dialog();
    } else if cmd == PLANT_DEFAULTS {
        plan_defaults(wide_ptr!("Plants"));
    } else if cmd == PLANT_CHOOSE || cmd == PLANT_IMAGE {
        choose_plant(cmd);
    } else if cmd == PLANT_LIBRARY {
        panel_reveal(P_BROWSER, c"core/Exteriors/Plants".as_ptr().cast_mut());
    } else if cmd == PLANT_SCHEDULE {
        open_schedule_key(c"plants".as_ptr().cast_mut());
    } else if cmd == PLANT_ZONES {
        hardiness_dialog();
    } else {
        return false;
    }
    return true;
}
