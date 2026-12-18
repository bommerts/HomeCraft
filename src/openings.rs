use crate::*;
/* The document stores a mulled unit as one cut in the wall. Material keys
continue to address each of its components independently. */

unsafe extern "C" fn compare_openings(a: *mut c_void, b: *mut c_void) -> i32 {
    let d: f64 = num(*(a as *mut *mut Json), c"offset".as_ptr().cast_mut())
        - num(*(b as *mut *mut Json), c"offset".as_ptr().cast_mut());
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

unsafe fn move_finish(materials: *mut Json, from: *mut i8, to: *mut i8) {
    let start: usize = strlen(from);
    let pending: *mut Json = node(OBJECT);
    {
        let mut i: i32 = count(materials) - 1;
        'cycle1: while i >= 0 {
            {
                let v0: *mut Json = at(materials, i);
                if (*v0).key.is_null()
                    || strncmp((*v0).key, from, start) != 0
                    || (*(*v0).key.offset(start as isize) as i32) != 58
                {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let size: usize = strlen(to) + strlen((*v0).key.offset(start as isize)) + 1usize;
                let key: *mut i8 = (resize(null_mut::<c_void>(), size) as *mut i8);
                snprintf(
                    key,
                    size,
                    c"%s%s".as_ptr().cast_mut(),
                    to,
                    (*v0).key.offset(start as isize),
                );
                put(pending, key, copy(v0));
                free(key as *mut c_void);
                remove_at(materials, i);
            }
            i -= 1;
        }
    }
    merge_fields(materials, pending);
    drop(pending);
}

unsafe fn layout_unit(o: *mut Json) {
    let a: *mut Json = property(o, c"mulled.components".as_ptr().cast_mut());
    let mut x: f64 = 0.0f64;
    let mut lo: f64 = 100000000.0f64;
    let mut hi: f64 = 0.0f64;
    let mut doors: bool = false;
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let c: *mut Json = at(a, i);
                setnum(c, c"x".as_ptr().cast_mut(), x);
                x += num(c, c"width".as_ptr().cast_mut()) + 2.0f64;
                lo = fmin(lo, num(c, c"sill".as_ptr().cast_mut()));
                hi = fmax(
                    hi,
                    num(c, c"sill".as_ptr().cast_mut()) + num(c, c"height".as_ptr().cast_mut()),
                );
                {
                    let place = &raw mut doors;
                    *place = ((*place as i32)
                        | (is(c, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) as i32))
                        != 0;
                    *place
                };
            }
            i += 1;
        }
    }
    setnum(o, c"width".as_ptr().cast_mut(), x - 2.0f64);
    setnum(o, c"height".as_ptr().cast_mut(), hi - lo);
    setnum(o, c"sill".as_ptr().cast_mut(), lo);
    setstr(
        o,
        c"kind".as_ptr().cast_mut(),
        if (doors as i32) != 0 {
            c"door".as_ptr().cast_mut()
        } else {
            c"window".as_ptr().cast_mut()
        },
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct OpeningType {
    pub key: *mut i8,
    pub label: *mut i8,
    pub style: *mut i8,
    pub families: *mut i8,
    pub width: f64,
    pub height: f64,
    pub sill: f64,
}
const INT_DOOR: i32 = 0;
const EXT_DOOR: i32 = 1;
const DOORWAY_TYPE: i32 = 2;
const INT_SLIDER: i32 = 3;
const EXT_SLIDER: i32 = 4;
const POCKET_TYPE: i32 = 5;
const BIFOLD_TYPE: i32 = 6;
const GARAGE_TYPE: i32 = 7;
const FIXED_TYPE: i32 = 8;
const BARN_TYPE: i32 = 9;
const SHOWER_TYPE: i32 = 10;
const WIN_TYPE: i32 = 11;
const PASS_TYPE: i32 = 12;
const NICHE_TYPE: i32 = 13;
const BAY_TYPE: i32 = 14;
const BOX_TYPE: i32 = 15;
const BOW_TYPE: i32 = 16;
static mut types: [OpeningType; 17] = unsafe {
    [OpeningType { key: c"door-interior".as_ptr().cast_mut(), label: c"Interior Door".as_ptr().cast_mut(), style: c"hinged".as_ptr().cast_mut(), families: c"hinged|double".as_ptr().cast_mut(), width: 32.0f64, height: 80.0f64, sill: 0.0f64 }, OpeningType { key: c"door-exterior".as_ptr().cast_mut(), label: c"Exterior Door".as_ptr().cast_mut(), style: c"door-half-lite".as_ptr().cast_mut(), families: c"hinged|double|entry".as_ptr().cast_mut(), width: 36.0f64, height: 80.0f64, sill: 0.0f64 }, OpeningType { key: c"doorway".as_ptr().cast_mut(), label: c"Doorway".as_ptr().cast_mut(), style: c"cased-opening".as_ptr().cast_mut(), families: c"cased|wrapped".as_ptr().cast_mut(), width: 36.0f64, height: 80.0f64, sill: 0.0f64 }, OpeningType { key: c"sliding-interior".as_ptr().cast_mut(), label: c"Interior Sliding Door".as_ptr().cast_mut(), style: c"door-bypass".as_ptr().cast_mut(), families: c"bypass|sliding".as_ptr().cast_mut(), width: 60.0f64, height: 80.0f64, sill: 0.0f64 }, OpeningType { key: c"sliding-exterior".as_ptr().cast_mut(), label: c"Exterior Sliding Door".as_ptr().cast_mut(), style: c"door-sliding-2".as_ptr().cast_mut(), families: c"sliding|bypass".as_ptr().cast_mut(), width: 72.0f64, height: 80.0f64, sill: 0.0f64 }, OpeningType { key: c"pocket".as_ptr().cast_mut(), label: c"Pocket Door".as_ptr().cast_mut(), style: c"door-pocket".as_ptr().cast_mut(), families: c"pocket".as_ptr().cast_mut(), width: 32.0f64, height: 80.0f64, sill: 0.0f64 }, OpeningType { key: c"bifold".as_ptr().cast_mut(), label: c"Bifold Door".as_ptr().cast_mut(), style: c"door-bifold-2".as_ptr().cast_mut(), families: c"bifold".as_ptr().cast_mut(), width: 30.0f64, height: 80.0f64, sill: 0.0f64 }, OpeningType { key: c"garage".as_ptr().cast_mut(), label: c"Garage Door".as_ptr().cast_mut(), style: c"door-garage-16".as_ptr().cast_mut(), families: c"garage".as_ptr().cast_mut(), width: 192.0f64, height: 84.0f64, sill: 0.0f64 }, OpeningType { key: c"fixed".as_ptr().cast_mut(), label: c"Fixed Door".as_ptr().cast_mut(), style: c"door-fixed".as_ptr().cast_mut(), families: c"fixed-door".as_ptr().cast_mut(), width: 14.0f64, height: 80.0f64, sill: 0.0f64 }, OpeningType { key: c"barn".as_ptr().cast_mut(), label: c"Barn Door".as_ptr().cast_mut(), style: c"door-barn".as_ptr().cast_mut(), families: c"barn".as_ptr().cast_mut(), width: 36.0f64, height: 84.0f64, sill: 0.0f64 }, OpeningType { key: c"shower".as_ptr().cast_mut(), label: c"Shower Door".as_ptr().cast_mut(), style: c"door-shower".as_ptr().cast_mut(), families: c"shower".as_ptr().cast_mut(), width: 30.0f64, height: 76.0f64, sill: 0.0f64 }, OpeningType { key: c"window".as_ptr().cast_mut(), label: c"Window".as_ptr().cast_mut(), style: c"double-hung".as_ptr().cast_mut(), families: c"double-hung|single-hung|win-fixed|casement|awning|hopper|win-sliding|shaped|garden".as_ptr().cast_mut(), width: 36.0f64, height: 48.0f64, sill: 32.0f64 }, OpeningType { key: c"pass-through".as_ptr().cast_mut(), label: c"Pass-Through".as_ptr().cast_mut(), style: c"opening-pass-through".as_ptr().cast_mut(), families: c"pass-through".as_ptr().cast_mut(), width: 48.0f64, height: 40.0f64, sill: 36.0f64 }, OpeningType { key: c"niche".as_ptr().cast_mut(), label: c"Wall Niche".as_ptr().cast_mut(), style: c"window-niche".as_ptr().cast_mut(), families: c"niche".as_ptr().cast_mut(), width: 24.0f64, height: 36.0f64, sill: 40.0f64 }, OpeningType { key: c"bay".as_ptr().cast_mut(), label: c"Bay Window".as_ptr().cast_mut(), style: c"window-bay".as_ptr().cast_mut(), families: c"bay".as_ptr().cast_mut(), width: 72.0f64, height: 54.0f64, sill: 20.0f64 }, OpeningType { key: c"box".as_ptr().cast_mut(), label: c"Box Window".as_ptr().cast_mut(), style: c"window-box".as_ptr().cast_mut(), families: c"box".as_ptr().cast_mut(), width: 50.0f64, height: 48.0f64, sill: 24.0f64 }, OpeningType { key: c"bow".as_ptr().cast_mut(), label: c"Bow Window".as_ptr().cast_mut(), style: c"window-bow".as_ptr().cast_mut(), families: c"bow".as_ptr().cast_mut(), width: 96.0f64, height: 54.0f64, sill: 20.0f64 }]
};
unsafe fn listed(mut choices: *mut i8, name: *mut i8) -> bool {
    if (*name) == 0 {
        return false;
    }
    while (*choices) != 0 {
        let n: usize = strcspn(choices, c"|".as_ptr().cast_mut());
        if strncmp(choices, name, n) == 0 && (*name.offset(n as isize)) == 0 {
            return true;
        }
        {
            let place = &raw mut choices;
            *place = (*place).offset(n as isize);
            *place
        };
        if (*choices) != 0 {
            choices = choices.add(1);
        }
    }
    return false;
}

unsafe fn family_type(style: *mut Json, exterior: bool) -> i32 {
    let family: *mut i8 = text(style, c"family".as_ptr().cast_mut());
    if listed(c"hinged|double|entry".as_ptr().cast_mut(), family) {
        return if (exterior as i32) != 0 {
            EXT_DOOR
        } else {
            INT_DOOR
        };
    }
    if listed(c"sliding|bypass".as_ptr().cast_mut(), family) {
        return if (exterior as i32) != 0 {
            EXT_SLIDER
        } else {
            INT_SLIDER
        };
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[OpeningType; 17]>() / size_of::<OpeningType>()) as i32)) {
            if listed(
                (*(&raw mut types as *mut OpeningType).offset(i as isize)).families,
                family,
            ) {
                return i;
            }
            i += 1;
        }
    }
    return WIN_TYPE;
}

unsafe fn stored_type(p: *mut Json, type_: i32) -> *mut Json {
    return get(
        get(settings(p), c"openingDefaults".as_ptr().cast_mut()),
        (*(&raw mut types as *mut OpeningType).offset(type_ as isize)).key,
    );
}

unsafe fn check_choices(o: *mut Json, key: *mut i8, values: *mut i8) {
    if !get(o, key).is_null() && !listed(values, text(o, key)) {
        unset(o, key);
    }
}

unsafe fn validate_options(o: *mut Json) {
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct OpeningsRecord119 {
        pub name: *mut i8,
        pub lo: f64,
        pub hi: f64,
        pub integer: bool,
    }
    static mut ranges: [OpeningsRecord119; 21] = unsafe {
        [
            OpeningsRecord119 {
                name: c"openAngle".as_ptr().cast_mut(),
                lo: 0.0f64,
                hi: 180.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"openPct".as_ptr().cast_mut(),
                lo: 0.0f64,
                hi: 100.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"bayDepth".as_ptr().cast_mut(),
                lo: 4.0f64,
                hi: 48.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"bowSections".as_ptr().cast_mut(),
                lo: 2.0f64,
                hi: 12.0f64,
                integer: true,
            },
            OpeningsRecord119 {
                name: c"bayAngle".as_ptr().cast_mut(),
                lo: 15.0f64,
                hi: 90.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"nicheDepth".as_ptr().cast_mut(),
                lo: 1.0f64,
                hi: 24.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"thickness".as_ptr().cast_mut(),
                lo: 0.25f64,
                hi: 4.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"undercut".as_ptr().cast_mut(),
                lo: 0.0f64,
                hi: 12.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"uFactor".as_ptr().cast_mut(),
                lo: 0.0f64,
                hi: 2.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"shgc".as_ptr().cast_mut(),
                lo: 0.0f64,
                hi: 1.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"frameWidth".as_ptr().cast_mut(),
                lo: 0.5f64,
                hi: 6.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"sashWidth".as_ptr().cast_mut(),
                lo: 0.5f64,
                hi: 6.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"liteCols".as_ptr().cast_mut(),
                lo: 1.0f64,
                hi: 12.0f64,
                integer: true,
            },
            OpeningsRecord119 {
                name: c"liteRows".as_ptr().cast_mut(),
                lo: 1.0f64,
                hi: 12.0f64,
                integer: true,
            },
            OpeningsRecord119 {
                name: c"muntinWidth".as_ptr().cast_mut(),
                lo: 0.25f64,
                hi: 3.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"bottomSash".as_ptr().cast_mut(),
                lo: 20.0f64,
                hi: 80.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"roSide".as_ptr().cast_mut(),
                lo: 0.0f64,
                hi: 12.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"roTop".as_ptr().cast_mut(),
                lo: 0.0f64,
                hi: 12.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"roBottom".as_ptr().cast_mut(),
                lo: 0.0f64,
                hi: 12.0f64,
                ..zeroed()
            },
            OpeningsRecord119 {
                name: c"trimmers".as_ptr().cast_mut(),
                lo: 0.0f64,
                hi: 4.0f64,
                integer: true,
            },
            OpeningsRecord119 {
                name: c"kings".as_ptr().cast_mut(),
                lo: 0.0f64,
                hi: 4.0f64,
                integer: true,
            },
        ]
    };
    {
        let mut i: i32 = 0;
        'cycle1: while (i
            < ((size_of::<[OpeningsRecord119; 21]>() / size_of::<OpeningsRecord119>()) as i32))
        {
            {
                let key: *mut i8 =
                    (*(&raw mut ranges as *mut OpeningsRecord119).offset(i as isize)).name;
                let v0: *mut Json = get(o, key);
                if v0.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ((*v0).kind != NUMBER
                    || !(fpclassify(2, 1, -1i32, -2i32, 0, (*v0).number as f64) <= 0))
                {
                    unset(o, key);
                } else {
                    let mut z: f64 = clamp(
                        (*v0).number,
                        (*(&raw mut ranges as *mut OpeningsRecord119).offset(i as isize)).lo,
                        (*(&raw mut ranges as *mut OpeningsRecord119).offset(i as isize)).hi,
                    );
                    if (*(&raw mut ranges as *mut OpeningsRecord119).offset(i as isize)).integer {
                        z = round(z);
                    }
                    if z != (*v0).number {
                        setnum(o, key, z);
                    }
                }
            }
            i += 1;
        }
    }
    let mut bool_keys: [*mut i8; 12] = [
        c"garageWindows".as_ptr().cast_mut(),
        c"reverseSides".as_ptr().cast_mut(),
        c"showOpen2d".as_ptr().cast_mut(),
        c"showOpen3d".as_ptr().cast_mut(),
        c"swingBoth".as_ptr().cast_mut(),
        c"swingFromCenter".as_ptr().cast_mut(),
        c"tempered".as_ptr().cast_mut(),
        c"fireDoor".as_ptr().cast_mut(),
        c"egress".as_ptr().cast_mut(),
        c"topSashOnly".as_ptr().cast_mut(),
        c"swingRight".as_ptr().cast_mut(),
        c"hingeAtB".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 12]>() / size_of::<*mut i8>()) as i32)) {
            {
                let v0: *mut Json =
                    get(o, *(&raw mut bool_keys as *mut *mut i8).offset(i as isize));
                if !v0.is_null() && (*v0).kind != J_BOOL {
                    unset(o, *(&raw mut bool_keys as *mut *mut i8).offset(i as isize));
                }
            }
            i += 1;
        }
    }
    let mut groups: [*mut i8; 5] = [
        c"arch".as_ptr().cast_mut(),
        c"casing".as_ptr().cast_mut(),
        c"lintel".as_ptr().cast_mut(),
        c"treatment".as_ptr().cast_mut(),
        c"shutters".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            {
                let v0: *mut Json = get(o, *(&raw mut groups as *mut *mut i8).offset(i as isize));
                if !v0.is_null() && (*v0).kind != OBJECT {
                    unset(o, *(&raw mut groups as *mut *mut i8).offset(i as isize));
                }
            }
            i += 1;
        }
    }
    let arch: *mut Json = get(o, c"arch".as_ptr().cast_mut());
    if !arch.is_null()
        && !listed(
            c"none|round|elliptical|segment|gothic|tudor"
                .as_ptr()
                .cast_mut(),
            text(arch, c"type".as_ptr().cast_mut()),
        )
    {
        unset(o, c"arch".as_ptr().cast_mut());
    } else if num(arch, c"rise".as_ptr().cast_mut()) < 0.0f64 {
        setnum(arch, c"rise".as_ptr().cast_mut(), 0.0f64);
    }
    check_choices(
        o,
        c"lites".as_ptr().cast_mut(),
        c"none|colonial|prairie|craftsman|diamond"
            .as_ptr()
            .cast_mut(),
    );
    check_choices(
        o,
        c"sillTrim".as_ptr().cast_mut(),
        c"auto|none|stool-apron|exterior|both".as_ptr().cast_mut(),
    );
    check_choices(
        o,
        c"glass".as_ptr().cast_mut(),
        c"clear|frosted|tinted".as_ptr().cast_mut(),
    );
    check_choices(
        o,
        c"hardware".as_ptr().cast_mut(),
        c"nickel|chrome|black|bronze|brass|stainless|galvanized"
            .as_ptr()
            .cast_mut(),
    );
    check_choices(
        o,
        c"bayCenter".as_ptr().cast_mut(),
        c"fixed|double-hung|single-hung|casement|awning"
            .as_ptr()
            .cast_mut(),
    );
    check_choices(
        o,
        c"baySides".as_ptr().cast_mut(),
        c"fixed|double-hung|single-hung|casement|awning"
            .as_ptr()
            .cast_mut(),
    );
    check_choices(
        o,
        c"bayLabel".as_ptr().cast_mut(),
        c"single|components|none".as_ptr().cast_mut(),
    );
    check_choices(
        o,
        c"pairSwing".as_ptr().cast_mut(),
        c"both|left|right".as_ptr().cast_mut(),
    );
    check_choices(
        o,
        c"opaqueGlass".as_ptr().cast_mut(),
        c"auto|opaque|transparent".as_ptr().cast_mut(),
    );
    check_choices(
        o,
        c"location".as_ptr().cast_mut(),
        c"interior|exterior".as_ptr().cast_mut(),
    );
    check_choices(
        o,
        c"doorPanels".as_ptr().cast_mut(),
        c"auto|single|double".as_ptr().cast_mut(),
    );
    check_choices(
        o,
        c"topEdge".as_ptr().cast_mut(),
        c"auto|show|hide".as_ptr().cast_mut(),
    );
    check_choices(
        o,
        c"headerSize".as_ptr().cast_mut(),
        c"2x4|2x6|2x8|2x10|2x12".as_ptr().cast_mut(),
    );
    unset(o, c"mullL".as_ptr().cast_mut());
    unset(o, c"mullR".as_ptr().cast_mut());
}

unsafe fn migrate_type(s: *mut Json, key: *mut i8, size: *mut Json, window: bool) {
    let d: *mut Json = put(
        ensure(s, c"openingDefaults".as_ptr().cast_mut(), OBJECT),
        key,
        node(OBJECT),
    );
    setnum(
        d,
        c"width".as_ptr().cast_mut(),
        number(size, c"width".as_ptr().cast_mut(), 36.0f64),
    );
    setnum(
        d,
        c"height".as_ptr().cast_mut(),
        number(
            size,
            c"height".as_ptr().cast_mut(),
            (if (window as i32) != 0 { 48 } else { 80 }) as f64,
        ),
    );
    if window {
        setnum(
            d,
            c"sill".as_ptr().cast_mut(),
            number(size, c"sill".as_ptr().cast_mut(), 32.0f64),
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_openings(p: *mut Json, loading: bool) {
    let s: *mut Json = settings(p);
    let mut all: *mut Json = get(s, c"openingDefaults".as_ptr().cast_mut());
    if !all.is_null() && (*all).kind != OBJECT {
        unset(s, c"openingDefaults".as_ptr().cast_mut());
        all = null_mut::<Json>();
    }
    if (loading as i32) != 0 && all.is_null() {
        let door: *mut Json = get(s, c"door".as_ptr().cast_mut());
        let win: *mut Json = get(s, c"window".as_ptr().cast_mut());
        if number(door, c"width".as_ptr().cast_mut(), 36.0f64) != 36.0f64
            || number(door, c"height".as_ptr().cast_mut(), 80.0f64) != 80.0f64
        {
            migrate_type(s, c"door-interior".as_ptr().cast_mut(), door, false);
            migrate_type(s, c"door-exterior".as_ptr().cast_mut(), door, false);
        }
        if number(win, c"width".as_ptr().cast_mut(), 36.0f64) != 36.0f64
            || number(win, c"height".as_ptr().cast_mut(), 48.0f64) != 48.0f64
            || number(win, c"sill".as_ptr().cast_mut(), 32.0f64) != 32.0f64
        {
            migrate_type(s, c"window".as_ptr().cast_mut(), win, true);
        }
        all = get(s, c"openingDefaults".as_ptr().cast_mut());
    }
    {
        let mut i: i32 = count(all) - 1;
        while i >= 0 {
            {
                let d: *mut Json = at(all, i);
                let mut known: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle2: while (j
                        < ((size_of::<[OpeningType; 17]>() / size_of::<OpeningType>()) as i32))
                    {
                        if strcmp(
                            (*(&raw mut types as *mut OpeningType).offset(j as isize)).key,
                            (*d).key,
                        ) == 0
                        {
                            known = true;
                            break 'cycle2;
                        }
                        j += 1;
                    }
                }
                if !known || (*d).kind != OBJECT {
                    remove_at(all, i);
                } else {
                    validate_options(d);
                }
            }
            i -= 1;
        }
    }
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let mats: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if (is(
                    o,
                    c"style".as_ptr().cast_mut(),
                    c"opening-pass-through".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"opening".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    setstr(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"window".as_ptr().cast_mut(),
                    );
                }
                if ((loading as i32) != 0 && (*id(o) as i32) != 0 && strlen(id(o)) < 900usize) {
                    let mut k: [i8; 1024] = [0; 1024];
                    snprintf(
                        &raw mut k as *mut i8,
                        size_of::<[i8; 1024]>(),
                        c"%s:trim".as_ptr().cast_mut(),
                        id(o),
                    );
                    let trim: *mut Json = get(mats, &raw mut k as *mut i8);
                    if !trim.is_null() {
                        let mut slots: [*mut i8; 2] =
                            [c"casing".as_ptr().cast_mut(), c"frame".as_ptr().cast_mut()];
                        {
                            let mut j: i32 = 0;
                            while (j
                                < (if (is(
                                    o,
                                    c"kind".as_ptr().cast_mut(),
                                    c"window".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                {
                                    1
                                } else {
                                    2
                                }))
                            {
                                {
                                    snprintf(
                                        &raw mut k as *mut i8,
                                        size_of::<[i8; 1024]>(),
                                        c"%s:%s".as_ptr().cast_mut(),
                                        id(o),
                                        *(&raw mut slots as *mut *mut i8).offset(j as isize),
                                    );
                                    if get(mats, &raw mut k as *mut i8).is_null() {
                                        put(mats, &raw mut k as *mut i8, copy(trim));
                                    }
                                }
                                j += 1;
                            }
                        }
                    }
                }
                if count(o) > 6 {
                    validate_options(o);
                }
                if get(o, c"mulled".as_ptr().cast_mut()).is_null() {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let parts: *mut Json = property(o, c"mulled.components".as_ptr().cast_mut());
                if !parts.is_null() && (*parts).kind == ARRAY && count(parts) <= 200 {
                    {
                        let mut k: i32 = count(parts) - 1;
                        while k >= 0 {
                            {
                                let part: *mut Json = at(parts, k);
                                if !listed(
                                    c"door|window|opening".as_ptr().cast_mut(),
                                    text(part, c"kind".as_ptr().cast_mut()),
                                ) || num(part, c"width".as_ptr().cast_mut()) <= 0.0f64
                                    || num(part, c"height".as_ptr().cast_mut()) <= 0.0f64
                                    || num(part, c"sill".as_ptr().cast_mut()) < 0.0f64
                                {
                                    remove_at(parts, k);
                                } else {
                                    unset(part, c"mulled".as_ptr().cast_mut());
                                    validate_options(part);
                                }
                            }
                            k -= 1;
                        }
                    }
                    if count(parts) >= 2 {
                        layout_unit(o);
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                }
                unset(o, c"mulled".as_ptr().cast_mut());
            }
            i += 1;
        }
    }
    refit_openings(p);
}

static mut dynamic_options: [*mut i8; 40] = unsafe {
    [
        c"casing".as_ptr().cast_mut(),
        c"sillTrim".as_ptr().cast_mut(),
        c"lites".as_ptr().cast_mut(),
        c"glass".as_ptr().cast_mut(),
        c"hardware".as_ptr().cast_mut(),
        c"openAngle".as_ptr().cast_mut(),
        c"openPct".as_ptr().cast_mut(),
        c"showOpen2d".as_ptr().cast_mut(),
        c"showOpen3d".as_ptr().cast_mut(),
        c"thickness".as_ptr().cast_mut(),
        c"undercut".as_ptr().cast_mut(),
        c"doorPanels".as_ptr().cast_mut(),
        c"swingBoth".as_ptr().cast_mut(),
        c"pairSwing".as_ptr().cast_mut(),
        c"swingFromCenter".as_ptr().cast_mut(),
        c"opaqueGlass".as_ptr().cast_mut(),
        c"topEdge".as_ptr().cast_mut(),
        c"lintel".as_ptr().cast_mut(),
        c"shutters".as_ptr().cast_mut(),
        c"treatment".as_ptr().cast_mut(),
        c"frameWidth".as_ptr().cast_mut(),
        c"sashWidth".as_ptr().cast_mut(),
        c"liteCols".as_ptr().cast_mut(),
        c"liteRows".as_ptr().cast_mut(),
        c"muntinWidth".as_ptr().cast_mut(),
        c"topSashOnly".as_ptr().cast_mut(),
        c"bottomSash".as_ptr().cast_mut(),
        c"tempered".as_ptr().cast_mut(),
        c"egress".as_ptr().cast_mut(),
        c"fireDoor".as_ptr().cast_mut(),
        c"uFactor".as_ptr().cast_mut(),
        c"shgc".as_ptr().cast_mut(),
        c"bayDepth".as_ptr().cast_mut(),
        c"bowSections".as_ptr().cast_mut(),
        c"bayAngle".as_ptr().cast_mut(),
        c"bayCenter".as_ptr().cast_mut(),
        c"baySides".as_ptr().cast_mut(),
        c"bayLabel".as_ptr().cast_mut(),
        c"nicheDepth".as_ptr().cast_mut(),
        c"garageWindows".as_ptr().cast_mut(),
    ]
};
#[no_mangle]
pub unsafe extern "C" fn resolve_opening(
    p: *mut Json,
    style: *mut Json,
    o: *mut Json,
) -> *mut Json {
    let type_: i32 = family_type(
        style,
        is(
            o,
            c"location".as_ptr().cast_mut(),
            c"exterior".as_ptr().cast_mut(),
        ),
    );
    let base: *mut Json = get(style, c"resolved".as_ptr().cast_mut());
    let r: *mut Json = if !base.is_null() {
        copy(base)
    } else {
        node(OBJECT)
    };
    let stored: *mut Json = stored_type(p, type_);
    let family: *mut i8 = text(style, c"family".as_ptr().cast_mut());
    let width: f64 = num(o, c"width".as_ptr().cast_mut());
    let height: f64 = num(o, c"height".as_ptr().cast_mut());
    setstr(r, c"family".as_ptr().cast_mut(), family);
    setstr(
        r,
        c"key".as_ptr().cast_mut(),
        (*(&raw mut types as *mut OpeningType).offset(type_ as isize)).key,
    );
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32)) {
            {
                let key: *mut i8 = *(&raw mut dynamic_options as *mut *mut i8).offset(i as isize);
                let mut src: *mut Json = get(o, key);
                if src.is_null() {
                    src = get(stored, key);
                }
                if src.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (*src).kind == OBJECT {
                    merge_fields(ensure(r, key, OBJECT), src);
                } else {
                    put(r, key, copy(src));
                }
            }
            i += 1;
        }
    }
    if !get(r, c"topEdge".as_ptr().cast_mut()).is_null()
        && (*get(r, c"topEdge".as_ptr().cast_mut())).kind == STRING
    {
        setbool(
            r,
            c"topEdge".as_ptr().cast_mut(),
            (is(
                r,
                c"topEdge".as_ptr().cast_mut(),
                c"show".as_ptr().cast_mut(),
            ) as i32)
                != 0
                || ((is(
                    r,
                    c"topEdge".as_ptr().cast_mut(),
                    c"auto".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"opening".as_ptr().cast_mut(),
                    ) as i32)
                        != 0),
        );
    }
    let pair: bool = strcmp(family, c"double".as_ptr().cast_mut()) == 0
        || ((listed(c"hinged|pocket".as_ptr().cast_mut(), family) as i32) != 0
            && ((is(
                r,
                c"doorPanels".as_ptr().cast_mut(),
                c"double".as_ptr().cast_mut(),
            ) as i32)
                != 0
                || width >= 48.0f64));
    setbool(
        r,
        c"pair".as_ptr().cast_mut(),
        (pair as i32) != 0
            && !is(
                r,
                c"doorPanels".as_ptr().cast_mut(),
                c"single".as_ptr().cast_mut(),
            ),
    );
    if strcmp(family, c"bifold".as_ptr().cast_mut()) == 0 {
        setnum(
            r,
            c"bifoldPanels".as_ptr().cast_mut(),
            (if (is(
                r,
                c"doorPanels".as_ptr().cast_mut(),
                c"single".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                2
            } else {
                (if (is(
                    r,
                    c"doorPanels".as_ptr().cast_mut(),
                    c"double".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || num(style, c"panels".as_ptr().cast_mut()) == 4.0f64
                    || width > 36.0f64
                {
                    4
                } else {
                    2
                })
            }) as f64,
        );
    }
    let arch: *mut Json = get(o, c"arch".as_ptr().cast_mut());
    if (*text(arch, c"type".as_ptr().cast_mut())) != 0 {
        setstr(
            r,
            c"arch".as_ptr().cast_mut(),
            text(arch, c"type".as_ptr().cast_mut()),
        );
    }
    let mut rise: f64 = number(
        arch,
        c"rise".as_ptr().cast_mut(),
        number(
            style,
            c"archRise".as_ptr().cast_mut(),
            if (is(
                r,
                c"arch".as_ptr().cast_mut(),
                c"segment".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                fmin(8.0f64, width / 4.0f64)
            } else {
                (if (is(
                    r,
                    c"arch".as_ptr().cast_mut(),
                    c"gothic".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    (width * 0.75f64)
                } else {
                    (if (is(r, c"arch".as_ptr().cast_mut(), c"tudor".as_ptr().cast_mut()) as i32)
                        != 0
                    {
                        (width / 4.0f64)
                    } else {
                        (width / 3.0f64)
                    })
                })
            },
        ),
    );
    if is(r, c"arch".as_ptr().cast_mut(), c"round".as_ptr().cast_mut()) {
        rise = width / 2.0f64;
    }
    if is(
        r,
        c"arch".as_ptr().cast_mut(),
        c"segment".as_ptr().cast_mut(),
    ) {
        rise = fmin(rise, width / 2.0f64);
    }
    if    (is(r, c"arch".as_ptr().cast_mut(), c"none".as_ptr().cast_mut()) as i32) != 0  ||  (*text(r, c"arch".as_ptr().cast_mut())) == 0   || !listed(c"hinged|double|entry|fixed-door|win-fixed|single-hung|double-hung|casement|awning|cased|wrapped|pass-through|niche".as_ptr().cast_mut(), family)  {
rise = 0.0f64;
}
    rise = fmin(rise, height - 1.0f64);
    if rise <= 0.25f64 {
        setstr(r, c"arch".as_ptr().cast_mut(), c"none".as_ptr().cast_mut());
        rise = 0.0f64;
    }
    setnum(r, c"rise".as_ptr().cast_mut(), rise);
    setnum(r, c"spring".as_ptr().cast_mut(), height - rise);
    return r;
}

/* Return only constants or pointers owned by the plan or library. */

#[no_mangle]
pub unsafe extern "C" fn opening_material(
    lib: Library,
    p: *mut Json,
    mut o: *mut Json,
    mut slot: *mut i8,
) -> *mut i8 {
    if ((*slot.offset(0isize) as i32) == 99
        && (*slot.offset(1isize) as i32) >= 48
        && (*slot.offset(1isize) as i32) <= 57
        && !get(o, c"mulled".as_ptr().cast_mut()).is_null())
    {
        let mut end: *mut i8 = null_mut::<i8>();
        let j: i32 = strtol(slot.offset(1isize), &raw mut end, 10);
        if ((*end as i32) == 58 && j >= 0 && j < 200) {
            o = at(property(o, c"mulled.components".as_ptr().cast_mut()), j);
            slot = end.offset(1isize);
        }
    }
    let style: *mut Json = definition(lib, o);
    let mut base: *mut i8 = text(get(style, c"mats".as_ptr().cast_mut()), slot);
    if (*base) == 0 {
        let window: bool = (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"window".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && !is(
                style,
                c"family".as_ptr().cast_mut(),
                c"pass-through".as_ptr().cast_mut(),
            )
            && !is(
                style,
                c"family".as_ptr().cast_mut(),
                c"niche".as_ptr().cast_mut(),
            );
        if strcmp(slot, c"leaf".as_ptr().cast_mut()) == 0 {
            base = if (is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) as i32) != 0
            {
                c"door-white".as_ptr().cast_mut()
            } else {
                c"window-frame-white".as_ptr().cast_mut()
            };
        } else if strcmp(slot, c"frame".as_ptr().cast_mut()) == 0 {
            base = if (window as i32) != 0 {
                c"window-frame-white".as_ptr().cast_mut()
            } else {
                c"trim-white".as_ptr().cast_mut()
            };
        } else if strcmp(slot, c"casing".as_ptr().cast_mut()) == 0
            || strcmp(slot, c"skirt".as_ptr().cast_mut()) == 0
        {
            base = c"trim-white".as_ptr().cast_mut();
        } else if strcmp(slot, c"lining".as_ptr().cast_mut()) == 0 {
            base = c"paint-white".as_ptr().cast_mut();
        } else if strcmp(slot, c"shutter".as_ptr().cast_mut()) == 0 {
            base = c"shutter-paint".as_ptr().cast_mut();
        } else if strcmp(slot, c"roof".as_ptr().cast_mut()) == 0 {
            base = c"roof-shingle-charcoal".as_ptr().cast_mut();
        } else if strcmp(slot, c"glass".as_ptr().cast_mut()) == 0
            || strcmp(slot, c"hardware".as_ptr().cast_mut()) == 0
        {
            let defaults: *mut Json = stored_type(
                p,
                family_type(
                    style,
                    is(
                        o,
                        c"location".as_ptr().cast_mut(),
                        c"exterior".as_ptr().cast_mut(),
                    ),
                ),
            );
            let type_: *mut i8 = text(
                if !get(o, slot).is_null() {
                    o
                } else {
                    (if !get(defaults, slot).is_null() {
                        defaults
                    } else {
                        get(style, c"resolved".as_ptr().cast_mut())
                    })
                },
                slot,
            );
            if strcmp(slot, c"glass".as_ptr().cast_mut()) == 0 {
                let opaque: bool = is(
                    if !get(o, c"opaqueGlass".as_ptr().cast_mut()).is_null() {
                        o
                    } else {
                        defaults
                    },
                    c"opaqueGlass".as_ptr().cast_mut(),
                    c"opaque".as_ptr().cast_mut(),
                );
                base = if (opaque as i32) != 0 {
                    c"glass-opaque".as_ptr().cast_mut()
                } else {
                    (if strcmp(type_, c"frosted".as_ptr().cast_mut()) == 0 {
                        c"glass-frosted".as_ptr().cast_mut()
                    } else {
                        (if strcmp(type_, c"tinted".as_ptr().cast_mut()) == 0 {
                            c"glass-tinted".as_ptr().cast_mut()
                        } else {
                            c"glass-clear".as_ptr().cast_mut()
                        })
                    })
                };
            } else {
                base = if strcmp(type_, c"black".as_ptr().cast_mut()) == 0 {
                    c"metal-black".as_ptr().cast_mut()
                } else {
                    (if strcmp(type_, c"brass".as_ptr().cast_mut()) == 0 {
                        c"metal-brass".as_ptr().cast_mut()
                    } else {
                        (if strcmp(type_, c"chrome".as_ptr().cast_mut()) == 0 {
                            c"metal-chrome".as_ptr().cast_mut()
                        } else {
                            (if strcmp(type_, c"bronze".as_ptr().cast_mut()) == 0 {
                                c"metal-bronze".as_ptr().cast_mut()
                            } else {
                                (if strcmp(type_, c"stainless".as_ptr().cast_mut()) == 0 {
                                    c"metal-stainless".as_ptr().cast_mut()
                                } else {
                                    (if strcmp(type_, c"galvanized".as_ptr().cast_mut()) == 0 {
                                        c"metal-galvanized".as_ptr().cast_mut()
                                    } else {
                                        c"metal-brushed".as_ptr().cast_mut()
                                    })
                                })
                            })
                        })
                    })
                };
            }
        }
    }
    let old: *mut i8 = if (*base as i32) != 0 {
        surface_override(p, o, base)
    } else {
        c"".as_ptr().cast_mut()
    };
    return if (*old as i32) != 0 { old } else { base };
}

#[no_mangle]
pub unsafe extern "C" fn opening_details(o: *mut Json) -> *mut Json {
    return resolve_opening(plan(), definition(app.lib, o), o);
}

#[no_mangle]
pub unsafe extern "C" fn opening_parts(o: *mut Json) -> *mut Json {
    let a: *mut Json = property(o, c"mulled.components".as_ptr().cast_mut());
    if a.is_null() || (*a).kind != ARRAY || count(a) < 2 || count(a) > 200 {
        return null_mut::<Json>();
    }
    let parts: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let c: *mut Json = at(a, i);
                if c.is_null()
                    || (*c).kind != OBJECT
                    || num(c, c"width".as_ptr().cast_mut()) <= 0.0f64
                    || num(c, c"height".as_ptr().cast_mut()) <= 0.0f64
                {
                    drop(parts);
                    return null_mut::<Json>();
                }
                let part: *mut Json = push(parts, copy(c));
                let mut key: [i8; 1024] = [0; 1024];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 1024]>(),
                    c"%s:c%d".as_ptr().cast_mut(),
                    id(o),
                    i,
                );
                setstr(part, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
                setstr(
                    part,
                    c"wallId".as_ptr().cast_mut(),
                    text(o, c"wallId".as_ptr().cast_mut()),
                );
                setnum(
                    part,
                    c"offset".as_ptr().cast_mut(),
                    (num(o, c"offset".as_ptr().cast_mut())
                        - 0.5f64 * num(o, c"width".as_ptr().cast_mut()))
                        + num(c, c"x".as_ptr().cast_mut())
                        + 0.5f64 * num(c, c"width".as_ptr().cast_mut()),
                );
                unset(part, c"x".as_ptr().cast_mut());
                unset(part, c"mulled".as_ptr().cast_mut());
                if !get(o, c"showOpen2d".as_ptr().cast_mut()).is_null() {
                    setbool(
                        part,
                        c"showOpen2d".as_ptr().cast_mut(),
                        flag(o, c"showOpen2d".as_ptr().cast_mut()),
                    );
                }
                if !get(o, c"showOpen3d".as_ptr().cast_mut()).is_null() {
                    setbool(
                        part,
                        c"showOpen3d".as_ptr().cast_mut(),
                        flag(o, c"showOpen3d".as_ptr().cast_mut()),
                    );
                }
                if i != 0 {
                    setbool(part, c"mullL".as_ptr().cast_mut(), true);
                }
                if i + 1 < count(a) {
                    setbool(part, c"mullR".as_ptr().cast_mut(), true);
                }
            }
            i += 1;
        }
    }
    return parts;
}

unsafe fn mull_draft(apply: bool) -> *mut Json {
    let n: i32 = selection_count();
    if n < 2 || n > 200 {
        return null_mut::<Json>();
    }
    let ops: *mut Json = get(plan(), c"openings".as_ptr().cast_mut());
    let w: *mut Json = host(plan(), app.sel);
    let mut list: [*mut Json; 200] = [null_mut::<Json>(); 200];
    if w.is_null() {
        return null_mut::<Json>();
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let o: *mut Json = {
                    let value = selected_at(i);
                    (*(&raw mut list as *mut *mut Json).offset(i as isize)) = value;
                    value
                };
                if !is(o, c"wallId".as_ptr().cast_mut(), id(w))
                    || !get(o, c"mulled".as_ptr().cast_mut()).is_null()
                    || (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"opening".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || find_id(ops, id(o)) != o
                    || (item_locked(o) as i32) != 0
                    || strlen(id(o)) > 900usize
                {
                    return null_mut::<Json>();
                }
            }
            i += 1;
        }
    }
    qsort(
        (&raw mut list as *mut *mut Json) as *mut c_void,
        n as usize,
        size_of::<*mut Json>(),
        compare_openings as *mut c_void,
    );
    {
        let mut i: i32 = 1;
        while i < n {
            {
                let gap: f64 = num(
                    *(&raw mut list as *mut *mut Json).offset(i as isize),
                    c"offset".as_ptr().cast_mut(),
                ) - num(
                    *(&raw mut list as *mut *mut Json).offset((i - 1) as isize),
                    c"offset".as_ptr().cast_mut(),
                ) - 0.5f64
                    * (num(
                        *(&raw mut list as *mut *mut Json).offset(i as isize),
                        c"width".as_ptr().cast_mut(),
                    ) + num(
                        *(&raw mut list as *mut *mut Json).offset((i - 1) as isize),
                        c"width".as_ptr().cast_mut(),
                    ));
                if gap > 24.000001f64 || gap < (-0.001f64) {
                    return null_mut::<Json>();
                }
            }
            i += 1;
        }
    }
    let first: *mut Json = *(&raw mut list as *mut *mut Json).offset(0isize);
    let last: *mut Json = *(&raw mut list as *mut *mut Json).offset((n - 1) as isize);
    let start: f64 = num(first, c"offset".as_ptr().cast_mut())
        - num(first, c"width".as_ptr().cast_mut()) * 0.5f64;
    let end: f64 =
        num(last, c"offset".as_ptr().cast_mut()) + num(last, c"width".as_ptr().cast_mut()) * 0.5f64;
    let mut center: f64 = (start + end) * 0.5f64;
    let mut lo: f64 = 0.0;
    let mut hi: f64 = 0.0;
    opening_span(plan(), w, center, &raw mut lo, &raw mut hi);
    if num(first, c"offset".as_ptr().cast_mut()) < lo
        || num(last, c"offset".as_ptr().cast_mut()) > hi
    {
        return null_mut::<Json>();
    }
    {
        let mut i: i32 = 0;
        while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if (!selected(o)
                    && (is(o, c"wallId".as_ptr().cast_mut(), id(w)) as i32) != 0
                    && num(o, c"offset".as_ptr().cast_mut()) > start
                    && num(o, c"offset".as_ptr().cast_mut()) < end)
                {
                    return null_mut::<Json>();
                }
            }
            i += 1;
        }
    }
    let unit0: *mut Json = node(OBJECT);
    let components: *mut Json = put(
        put(unit0, c"mulled".as_ptr().cast_mut(), node(OBJECT)),
        c"components".as_ptr().cast_mut(),
        node(ARRAY),
    );
    setstr(unit0, c"id".as_ptr().cast_mut(), id(first));
    setstr(unit0, c"wallId".as_ptr().cast_mut(), id(w));
    setstr(
        unit0,
        c"style".as_ptr().cast_mut(),
        text(first, c"style".as_ptr().cast_mut()),
    );
    setnum(unit0, c"offset".as_ptr().cast_mut(), center);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let part: *mut Json = push(
                    components,
                    copy(*(&raw mut list as *mut *mut Json).offset(i as isize)),
                );
                let mut skip: [*mut i8; 6] = [
                    c"id".as_ptr().cast_mut(),
                    c"wallId".as_ptr().cast_mut(),
                    c"offset".as_ptr().cast_mut(),
                    c"mulled".as_ptr().cast_mut(),
                    c"mullL".as_ptr().cast_mut(),
                    c"mullR".as_ptr().cast_mut(),
                ];
                {
                    let mut k: i32 = 0;
                    while (k < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                        unset(part, *(&raw mut skip as *mut *mut i8).offset(k as isize));
                        k += 1;
                    }
                }
                if (*text(part, c"style".as_ptr().cast_mut())) == 0 {
                    setstr(
                        part,
                        c"style".as_ptr().cast_mut(),
                        if (is(
                            part,
                            c"kind".as_ptr().cast_mut(),
                            c"door".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            c"hinged".as_ptr().cast_mut()
                        } else {
                            c"double-hung".as_ptr().cast_mut()
                        },
                    );
                }
            }
            i += 1;
        }
    }
    layout_unit(unit0);
    if num(unit0, c"width".as_ptr().cast_mut()) > (hi - lo) + 0.01f64 {
        drop(unit0);
        return null_mut::<Json>();
    }
    center = clamp(
        center,
        lo + num(unit0, c"width".as_ptr().cast_mut()) * 0.5f64,
        hi - num(unit0, c"width".as_ptr().cast_mut()) * 0.5f64,
    );
    setnum(unit0, c"offset".as_ptr().cast_mut(), center);
    if !apply {
        return unit0;
    }
    let mats: *mut Json = get(plan(), c"materials".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let mut key: [i8; 1024] = [0; 1024];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 1024]>(),
                    c"%s:c%d".as_ptr().cast_mut(),
                    id(first),
                    i,
                );
                move_finish(
                    mats,
                    id(*(&raw mut list as *mut *mut Json).offset(i as isize)),
                    &raw mut key as *mut i8,
                );
            }
            i += 1;
        }
    }
    select_one(null_mut::<Json>());
    {
        let mut i: i32 = 1;
        while i < n {
            erase(
                plan(),
                *(&raw mut list as *mut *mut Json).offset(i as isize),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle8: while i < count(ops) {
            if at(ops, i) == first {
                (*(*ops).child.offset(i as isize)) = unit0;
                drop(first);
                break 'cycle8;
            }
            i += 1;
        }
    }
    select_one(unit0);
    return unit0;
}

#[no_mangle]
pub unsafe extern "C" fn can_mull() -> bool {
    let candidate: *mut Json = mull_draft(false);
    if candidate.is_null() {
        return false;
    }
    drop(candidate);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn mull_selected() -> *mut Json {
    return mull_draft(true);
}

#[no_mangle]
pub unsafe extern "C" fn explode_selected() -> bool {
    let o: *mut Json = app.sel;
    let ops: *mut Json = get(plan(), c"openings".as_ptr().cast_mut());
    if o.is_null() || find_id(ops, id(o)) != o || (item_locked(o) as i32) != 0 {
        return false;
    }
    let parts: *mut Json = opening_parts(o);
    if parts.is_null() {
        return false;
    }
    let layer: *mut i8 = object_layer(plan(), o, null_mut::<i8>());
    select_one(null_mut::<Json>());
    {
        let mut i: i32 = 0;
        while i < count(parts) {
            {
                let part: *mut Json = at(parts, i);
                let fresh: *mut Json =
                    create(plan(), c"openings".as_ptr().cast_mut(), null_mut::<i8>());
                if i == 0 {
                    setstr(fresh, c"id".as_ptr().cast_mut(), id(o));
                }
                move_finish(
                    get(plan(), c"materials".as_ptr().cast_mut()),
                    id(part),
                    id(fresh),
                );
                unset(part, c"id".as_ptr().cast_mut());
                unset(part, c"mullL".as_ptr().cast_mut());
                unset(part, c"mullR".as_ptr().cast_mut());
                merge_fields(fresh, part);
                if i != 0 && !layer.is_null() {
                    assign_layer(fresh, layer);
                }
                toggle_selection(fresh);
            }
            i += 1;
        }
    }
    {
        let mut k: i32 = 0;
        'cycle2: while k < count(ops) {
            if at(ops, k) == o {
                remove_at(ops, k);
                break 'cycle2;
            }
            k += 1;
        }
    }
    drop(parts);
    return true;
}

/* The higher ranked side is inside. Equal room kinds leave the wall
direction in control of windows and the hinge side in control of doors. */

unsafe fn room_rank(lib: Library, p: *mut Json, faces: *mut Faces, index: i32) -> i32 {
    if faces.is_null() || index < 0 {
        return 0;
    }
    let kind: *mut i8 = room_kind(lib, p, (*(*faces).room.offset(index as isize)).tag);
    return if (listed(c"interior|attic|open-below".as_ptr().cast_mut(), kind) as i32) != 0 {
        2
    } else {
        1
    };
}

#[no_mangle]
pub unsafe extern "C" fn opening_side(
    lib: Library,
    p: *mut Json,
    faces: *mut Faces,
    w: *mut Json,
    o: *mut Json,
    sides: *mut i32,
    exterior: *mut bool,
) -> i32 {
    let mid: V = along(w, num(o, c"offset".as_ptr().cast_mut()));
    let d: V = mul(
        perp(unit(vec(w))),
        num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 4.0f64,
    );
    let a: i32 = if !faces.is_null() {
        room_at(faces, add(mid, d))
    } else {
        (-1i32)
    };
    let b: i32 = if !faces.is_null() {
        room_at(faces, sub(mid, d))
    } else {
        (-1i32)
    };
    if !sides.is_null() {
        (*sides.offset(0isize)) = a;
        (*sides.offset(1isize)) = b;
    }
    let left: i32 = room_rank(lib, p, faces, a);
    let right: i32 = room_rank(lib, p, faces, b);
    if !exterior.is_null() {
        (*exterior) = left != right;
        if left == 0 && right == 0 && (faces.is_null() || (*faces).n == 0) {
            (*exterior) = (is(
                w,
                c"typeAuto".as_ptr().cast_mut(),
                c"exterior".as_ptr().cast_mut(),
            ) as i32)
                != 0
                || (!is(
                    w,
                    c"typeAuto".as_ptr().cast_mut(),
                    c"interior".as_ptr().cast_mut(),
                ) && num(w, c"thickness".as_ptr().cast_mut()) > 5.0f64);
        }
    }
    let side: i32 = (if left != right {
        (if left < right { 1 } else { (-1i32) })
    } else {
        (if (is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) as i32) != 0
            && !flag(o, c"swingRight".as_ptr().cast_mut())
        {
            (-1i32)
        } else {
            1
        })
    });
    return if (flag(o, c"reverseSides".as_ptr().cast_mut()) as i32) != 0 {
        (-side)
    } else {
        side
    };
}

unsafe fn placement_type(tool: i32, variant: i32, style: *mut Json, exterior: bool) -> i32 {
    if !style.is_null() {
        return family_type(style, exterior);
    }
    if variant == SLIDING_DOOR {
        return if (exterior as i32) != 0 {
            EXT_SLIDER
        } else {
            INT_SLIDER
        };
    }
    if variant == GARAGE_DOOR {
        return GARAGE_TYPE;
    }
    if variant == BAY_WINDOW {
        return BAY_TYPE;
    }
    if variant == BOW_WINDOW {
        return BOW_TYPE;
    }
    return if tool == DOOR {
        (if (exterior as i32) != 0 {
            EXT_DOOR
        } else {
            INT_DOOR
        })
    } else {
        (if tool == WINDOW_TOOL {
            WIN_TYPE
        } else {
            DOORWAY_TYPE
        })
    };
}

unsafe fn opening_draft(
    w: *mut Json,
    offset: f64,
    tool: i32,
    variant: i32,
    mut style: *mut Json,
    options: *mut Json,
) -> *mut Json {
    let o: *mut Json = node(OBJECT);
    setnum(o, c"offset".as_ptr().cast_mut(), offset);
    setstr(o, c"wallId".as_ptr().cast_mut(), id(w));
    let mut exterior: bool = false;
    if !w.is_null() {
        opening_side(
            app.lib,
            plan(),
            &raw mut app.faces,
            w,
            o,
            null_mut::<i32>(),
            &raw mut exterior,
        );
    }
    let type_: i32 = placement_type(tool, variant, style, exterior);
    let t: *mut OpeningType = (&raw mut types as *mut OpeningType).offset(type_ as isize);
    let custom: *mut Json = stored_type(plan(), type_);
    let styles: *mut Json = get(app.lib.data, c"styles".as_ptr().cast_mut());
    let mut preset: *mut Json = find_id(styles, text(custom, c"style".as_ptr().cast_mut()));
    if preset.is_null() || !listed((*t).families, text(preset, c"family".as_ptr().cast_mut())) {
        preset = find_id(styles, (*t).style);
    }
    if   style .is_null() || ( get(options, c"library".as_ptr().cast_mut()) .is_null() &&  (listed(c"door-pocket|door-bifold-2|door-fixed|door-barn|door-shower|window-box|opening-pass-through|window-niche".as_ptr().cast_mut(), id(style)) as i32) != 0 )  {
style = preset;
}
    if style.is_null() {
        drop(o);
        return null_mut::<Json>();
    }
    let size: *mut Json = if style == preset {
        custom
    } else {
        get(style, c"defaults".as_ptr().cast_mut())
    };
    let door: bool = is(
        style,
        c"kind".as_ptr().cast_mut(),
        c"door".as_ptr().cast_mut(),
    );
    setnum(
        o,
        c"width".as_ptr().cast_mut(),
        clamp(
            number(
                options,
                c"width".as_ptr().cast_mut(),
                number(size, c"width".as_ptr().cast_mut(), (*t).width),
            ),
            0.1f64,
            10000.0f64,
        ),
    );
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        clamp(
            number(
                options,
                c"height".as_ptr().cast_mut(),
                number(size, c"height".as_ptr().cast_mut(), (*t).height),
            ),
            0.1f64,
            10000.0f64,
        ),
    );
    setnum(
        o,
        c"sill".as_ptr().cast_mut(),
        if (door as i32) != 0 {
            0.0f64
        } else {
            clamp(
                number(
                    options,
                    c"sill".as_ptr().cast_mut(),
                    number(size, c"sill".as_ptr().cast_mut(), (*t).sill),
                ),
                0.0f64,
                10000.0f64,
            )
        },
    );
    setstr(
        o,
        c"kind".as_ptr().cast_mut(),
        text(style, c"kind".as_ptr().cast_mut()),
    );
    setstr(o, c"style".as_ptr().cast_mut(), id(style));
    if door {
        setstr(
            o,
            c"location".as_ptr().cast_mut(),
            if (exterior as i32) != 0 {
                c"exterior".as_ptr().cast_mut()
            } else {
                c"interior".as_ptr().cast_mut()
            },
        );
    }
    return o;
}

unsafe fn insert_opening(draft: *mut Json) -> *mut Json {
    let o: *mut Json = create(plan(), c"openings".as_ptr().cast_mut(), null_mut::<i8>());
    merge_fields(o, draft);
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn add_opening(
    w: *mut Json,
    offset: f64,
    tool: i32,
    variant: i32,
    style: *mut Json,
) -> *mut Json {
    let o: *mut Json = opening_draft(w, offset, tool, variant, style, null_mut::<Json>());
    let entry: *mut Json = (if (place_opening(plan(), w, o, offset) as i32) != 0 {
        insert_opening(o)
    } else {
        null_mut::<Json>()
    });
    drop(o);
    return entry;
}

#[no_mangle]
pub unsafe extern "C" fn opening_tool() -> bool {
    return app.tool == DOOR || app.tool == WINDOW_TOOL || app.tool == OPENING;
}

#[no_mangle]
pub unsafe extern "C" fn opening_preset() -> *mut Json {
    return (if (opening_tool() as i32) != 0 {
        opening_draft(
            null_mut::<Json>(),
            0.0f64,
            app.tool,
            app.variant,
            app.style,
            app.tool_options,
        )
    } else {
        null_mut::<Json>()
    });
}

unsafe fn edit_opening_preset(reset: bool) {
    if !opening_tool() {
        return;
    }
    let mut prefs: *mut Json = app.tool_options;
    if reset {
        unset(prefs, c"width".as_ptr().cast_mut());
        unset(prefs, c"height".as_ptr().cast_mut());
        unset(prefs, c"sill".as_ptr().cast_mut());
    } else {
        let draft: *mut Json = opening_preset();
        if draft.is_null() {
            return;
        }
        if prefs.is_null() {
            prefs = node(OBJECT);
        }
        let choices: *mut Json = node(ARRAY);
        let styles: *mut Json = get(app.lib.data, c"styles".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(styles) {
                {
                    let item: *mut Json = at(styles, i);
                    if is(
                        item,
                        c"kind".as_ptr().cast_mut(),
                        text(draft, c"kind".as_ptr().cast_mut()),
                    ) {
                        setstr(
                            list_row(
                                choices,
                                text(item, c"label".as_ptr().cast_mut()),
                                c"".as_ptr().cast_mut(),
                            ),
                            c"id".as_ptr().cast_mut(),
                            id(item),
                        );
                    }
                }
                i += 1;
            }
        }
        let mut f: [Setting; 4] = [
            Setting {
                page: wide_ptr!("Size"),
                path: c"width".as_ptr().cast_mut(),
                label: wide_ptr!("Width"),
                type_: POSITIVE,
                initial: 36.0f64,
                min: 6.0f64,
                max: 10000.0f64,
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Size"),
                path: c"height".as_ptr().cast_mut(),
                label: wide_ptr!("Height"),
                type_: POSITIVE,
                initial: 80.0f64,
                min: 6.0f64,
                max: 10000.0f64,
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Size"),
                path: c"sill".as_ptr().cast_mut(),
                label: wide_ptr!("Sill height"),
                type_: DISTANCE,
                initial: 32.0f64,
                min: 0.0f64,
                max: 10000.0f64,
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Size"),
                path: c"style".as_ptr().cast_mut(),
                label: wide_ptr!("Style"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: null_mut::<i8>(),
                items: choices,
            },
        ];
        let mut fields: [Setting; 4] = {
            let mut values = [zeroed::<Setting>(); 4];
            values[0] = *(&raw mut f as *mut Setting).offset(0isize);
            values[1] = *(&raw mut f as *mut Setting).offset(1isize);
            values
        };
        let mut n: i32 = 2;
        if is(
            draft,
            c"kind".as_ptr().cast_mut(),
            c"window".as_ptr().cast_mut(),
        ) {
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = *(&raw mut f as *mut Setting).offset(2isize);
        }
        if !app.style.is_null() {
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = *(&raw mut f as *mut Setting).offset(3isize);
        }
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("New Opening Settings"),
            target: prefs,
            fields: &raw mut fields as *mut Setting,
            count: n,
            owner: null_mut::<c_void>(),
            initial_page: null_mut::<u16>(),
            defaults: draft,
            ..zeroed()
        };
        if (inspect_settings(&raw mut ui) as i32) != 0
            && !get(prefs, c"style".as_ptr().cast_mut()).is_null()
        {
            app.style = find_id(styles, text(prefs, c"style".as_ptr().cast_mut()));
            unset(prefs, c"style".as_ptr().cast_mut());
            setnum(prefs, c"library".as_ptr().cast_mut(), 1.0f64);
        }
        drop(choices);
        drop(draft);
        if app.tool_options.is_null() {
            if count(prefs) != 0 {
                app.tool_options = prefs;
            } else {
                drop(prefs);
            }
        }
    }
    update_ui();
    redraw();
}

unsafe fn opening_host(pos: V, reach: f64, unlocked: bool) -> *mut Json {
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let mut hit: *mut Json = null_mut::<Json>();
    let mut best: f64 = f64::INFINITY;
    let mut best_line: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !here(w)
                    || (listed(
                        c"divider|deck-railing|railing|slab-footing"
                            .as_ptr()
                            .cast_mut(),
                        text(w, c"kind".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                    || !object_visible(plan(), w, c"walls".as_ptr().cast_mut(), false)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let distance: f64 = dist(pos, closest(pos, a, pt(w, c"b".as_ptr().cast_mut())));
                if distance > reach + num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64
                    || ((unlocked as i32) != 0 && (item_locked(w) as i32) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let line: f64 = fabs(cross(unit(vec(w)), sub(pos, a)));
                if distance < best - 1e-06f64
                    || (fabs(best - distance) < 1e-06f64 && line < best_line - 1e-06f64)
                {
                    best = distance;
                    best_line = line;
                    hit = w;
                }
            }
            i += 1;
        }
    }
    return hit;
}

/* A drag may cross a junction only after the pointer is clearly closer to
the new stretch. Try the current stretch if the new one is full. */

#[no_mangle]
pub unsafe extern "C" fn move_opening(o: *mut Json, target: V, paste: bool) -> bool {
    let p: *mut Json = plan();
    let old: *mut Json = (if (paste as i32) != 0 {
        null_mut::<Json>()
    } else {
        host(p, o)
    });
    if !paste && (old.is_null() || (item_locked(o) as i32) != 0 || (item_locked(old) as i32) != 0) {
        return false;
    }
    let w: *mut Json = opening_host(
        target,
        (if (paste as i32) != 0 { 24 } else { 12 }) as f64,
        true,
    );
    let mut first: f64 = 0.0f64;
    let mut last: f64 = 0.0f64;
    if !old.is_null() {
        wall_stretch(
            p,
            old,
            num(o, c"offset".as_ptr().cast_mut()),
            &raw mut first,
            &raw mut last,
        );
    }
    if !w.is_null() {
        let mut lo: f64 = 0.0;
        let mut hi: f64 = 0.0;
        let s: f64 = dot(sub(target, pt(w, c"a".as_ptr().cast_mut())), unit(vec(w)));
        wall_stretch(p, w, s, &raw mut lo, &raw mut hi);
        if (w != old || lo != first)
            && hi - lo
                >= (num(o, c"width".as_ptr().cast_mut())
                    + num(w, c"thickness".as_ptr().cast_mut())
                    + 2.0f64)
                    - 1e-06f64
        {
            let to: f64 = dist(target, closest(target, along(w, lo), along(w, hi)));
            if ((paste as i32) != 0
                || to + 2.0f64 < dist(target, closest(target, along(old, first), along(old, last))))
            {
                let center: f64 = if (paste as i32) != 0 {
                    s
                } else {
                    (lo + floor((s - lo) + 0.5f64))
                };
                if place_opening(p, w, o, clamp(center, lo + 1e-06f64, hi - 1e-06f64)) {
                    return true;
                }
            }
        }
    }
    if old.is_null() {
        return false;
    }
    let s: f64 = dot(
        sub(target, pt(old, c"a".as_ptr().cast_mut())),
        unit(vec(old)),
    );
    return place_opening(
        p,
        old,
        o,
        clamp(
            first + floor((s - first) + 0.5f64),
            first + 1e-06f64,
            last - 1e-06f64,
        ),
    );
}

unsafe fn drag_hinge(o: *mut Json, w: *mut Json, dest: V) {
    let u: V = unit(vec(w));
    let dir: V = sub(dest, along(w, num(o, c"offset".as_ptr().cast_mut())));
    if fabs(dot(dir, u)) > fmin(3.0f64, num(o, c"width".as_ptr().cast_mut()) / 6.0f64) {
        setbool(o, c"hingeAtB".as_ptr().cast_mut(), dot(dir, u) > 0.0f64);
    }
    let depth: f64 = dot(dir, perp(u));
    if (is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) as i32) != 0
        && fabs(depth) > num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64
    {
        setbool(o, c"swingRight".as_ptr().cast_mut(), depth < 0.0f64);
    }
}

#[no_mangle]
pub unsafe extern "C" fn opening_candidate(
    host0: *mut Json,
    pos: V,
    toward: *mut V,
) -> OpeningPlacement {
    let w: *mut Json = if !host0.is_null() {
        host0
    } else {
        opening_host(pos, 24.0f64 / fmax(0.05f64, tool_zoom()) + 6.0f64, false)
    };
    let mut placement: OpeningPlacement = OpeningPlacement {
        wall: w,
        ..zeroed()
    };
    if w.is_null() {
        return placement;
    }
    let dir: V = unit(vec(w));
    let hit: V = closest(
        pos,
        pt(w, c"a".as_ptr().cast_mut()),
        pt(w, c"b".as_ptr().cast_mut()),
    );
    let offset: f64 = dot(sub(hit, pt(w, c"a".as_ptr().cast_mut())), dir);
    let right: bool = dot(sub(pos, hit), perp(dir)) < 0.0f64;
    let mut draft: *mut Json = opening_draft(
        w,
        offset,
        app.tool,
        app.variant,
        app.style,
        app.tool_options,
    );
    if draft.is_null() {
        return placement;
    }
    let ops: *mut Json = get(plan(), c"openings".as_ptr().cast_mut());
    if dist(hit, pos)
        <= num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 6.0f64 / fmax(0.05f64, tool_zoom())
    {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(ops) {
                {
                    let o: *mut Json = at(ops, i);
                    if !is(o, c"wallId".as_ptr().cast_mut(), id(w))
                        || fabs(offset - num(o, c"offset".as_ptr().cast_mut()))
                            > num(o, c"width".as_ptr().cast_mut()) * 0.5f64
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    placement.existing = o;
                    if app.style.is_null()
                        || (is(
                            draft,
                            c"kind".as_ptr().cast_mut(),
                            c"window".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || (is(
                            o,
                            c"kind".as_ptr().cast_mut(),
                            c"window".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || !get(o, c"mulled".as_ptr().cast_mut()).is_null()
                        || (item_locked(o) as i32) != 0
                        || (item_locked(w) as i32) != 0
                    {
                        drop(draft);
                        placement.fit = true;
                        return placement;
                    }
                    let fill: *mut Json = copy(o);
                    setstr(
                        fill,
                        c"style".as_ptr().cast_mut(),
                        text(draft, c"style".as_ptr().cast_mut()),
                    );
                    setstr(
                        fill,
                        c"kind".as_ptr().cast_mut(),
                        text(draft, c"kind".as_ptr().cast_mut()),
                    );
                    if is(
                        draft,
                        c"kind".as_ptr().cast_mut(),
                        c"door".as_ptr().cast_mut(),
                    ) {
                        setstr(
                            fill,
                            c"location".as_ptr().cast_mut(),
                            text(draft, c"location".as_ptr().cast_mut()),
                        );
                        setnum(fill, c"sill".as_ptr().cast_mut(), 0.0f64);
                        if !is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) {
                            setbool(fill, c"swingRight".as_ptr().cast_mut(), right);
                        }
                    }
                    drop(draft);
                    draft = fill;
                    placement.fit = true;
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
    if placement.existing.is_null() {
        let mut lo: f64 = 0.0;
        let mut hi: f64 = 0.0;
        wall_stretch(plan(), w, offset, &raw mut lo, &raw mut hi);
        let center: f64 = if !host0.is_null() {
            offset
        } else {
            clamp(
                lo + floor((offset - lo) + 0.5f64),
                lo + 1e-06f64,
                hi - 1e-06f64,
            )
        };
        let top: f64 = wall_top(w, lo) - num(draft, c"sill".as_ptr().cast_mut()) - 2.0f64;
        setnum(
            draft,
            c"height".as_ptr().cast_mut(),
            fmax(6.0f64, fmin(num(draft, c"height".as_ptr().cast_mut()), top)),
        );
        if (is(
            draft,
            c"kind".as_ptr().cast_mut(),
            c"door".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && (right as i32) != 0
        {
            setbool(draft, c"swingRight".as_ptr().cast_mut(), true);
        }
        placement.fit = !item_locked(w)
            && hi - lo
                >= (num(draft, c"width".as_ptr().cast_mut())
                    + num(w, c"thickness".as_ptr().cast_mut())
                    + 2.0f64)
                    - 1e-06f64
            && (place_opening(plan(), w, draft, center) as i32) != 0;
    }
    if !toward.is_null() && dist(pos, *toward) * tool_zoom() > 4.0f64 {
        drag_hinge(draft, w, *toward);
    }
    placement.draft = draft;
    return placement;
}

#[no_mangle]
pub unsafe extern "C" fn place_candidate(c: OpeningPlacement) -> bool {
    if !c.fit {
        drop(c.draft);
        return false;
    }
    let mut o: *mut Json = c.existing;
    if c.draft.is_null() {
        select_one(o);
        update_ui();
        redraw();
        return true;
    }
    if !o.is_null() {
        merge_fields(o, c.draft);
    } else {
        o = insert_opening(c.draft);
    }
    drop(c.draft);
    select_one(o);
    changed(true);
    return true;
}

unsafe fn swinging_door(o: *mut Json) -> bool {
    return (is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) as i32) != 0
        && get(o, c"mulled".as_ptr().cast_mut()).is_null()
        && (listed(
            c"hinged|double|entry|shower".as_ptr().cast_mut(),
            text(definition(app.lib, o), c"family".as_ptr().cast_mut()),
        ) as i32)
            != 0;
}

#[no_mangle]
pub unsafe extern "C" fn swing_grip(o: *mut Json, w: *mut Json, pos: *mut V) -> bool {
    if !swinging_door(o) {
        return false;
    }
    let r: *mut Json = opening_details(o);
    let pair: bool = flag(r, c"pair".as_ptr().cast_mut());
    let b: bool = !pair && (flag(o, c"hingeAtB".as_ptr().cast_mut()) as i32) != 0;
    let width: f64 = fmax(0.0f64, num(o, c"width".as_ptr().cast_mut()) - 1.5f64);
    let arm: f64 = (width * 0.82f64) / ((if (pair as i32) != 0 { 2 } else { 1 }) as f64);
    let th: f64 = (clamp(
        if (flag(r, c"showOpen2d".as_ptr().cast_mut()) as i32) != 0 {
            num(r, c"openAngle".as_ptr().cast_mut())
        } else {
            0.0f64
        },
        14.0f64,
        166.0f64,
    ) * 3.141592653589793f64)
        / 180.0f64;
    let u: V = unit(vec(w));
    let hinge: V = along(
        w,
        num(o, c"offset".as_ptr().cast_mut())
            + (if (b as i32) != 0 { 0.5f64 } else { (-0.5f64) }) * width,
    );
    (*pos) = add(
        add(
            hinge,
            mul(
                u,
                ((if (b as i32) != 0 { (-1i32) } else { 1 }) as f64) * arm * cos(th),
            ),
        ),
        mul(
            perp(u),
            ((if (flag(o, c"swingRight".as_ptr().cast_mut()) as i32) != 0 {
                (-1i32)
            } else {
                1
            }) as f64)
                * (num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + arm * sin(th)),
        ),
    );
    drop(r);
    return width > 0.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn swing_drag(o: *mut Json, w: *mut Json, pos: V) -> bool {
    if !swinging_door(o) || num(o, c"width".as_ptr().cast_mut()) <= 1.5f64 {
        return false;
    }
    let r: *mut Json = opening_details(o);
    let pair: bool = flag(r, c"pair".as_ptr().cast_mut());
    let mut b: bool = flag(o, c"hingeAtB".as_ptr().cast_mut());
    let u: V = unit(vec(w));
    let dir: V = sub(pos, along(w, num(o, c"offset".as_ptr().cast_mut())));
    let x: f64 = dot(dir, u);
    let y: f64 = dot(dir, perp(u));
    let half: f64 = (num(o, c"width".as_ptr().cast_mut()) - 1.5f64) * 0.5f64;
    let reach: f64 = if (pair as i32) != 0 {
        half
    } else {
        (2.0f64 * half)
    };
    if pair {
        b = x > 0.0f64;
    } else {
        let score0: f64 = fabs(hypot(x + half, y) - reach)
            - (if (b as i32) != 0 {
                0.0f64
            } else {
                (0.2f64 * reach)
            });
        let score1: f64 = fabs(hypot(x - half, y) - reach)
            - (if (b as i32) != 0 {
                (0.2f64 * reach)
            } else {
                0.0f64
            });
        b = score1 < score0;
        setbool(o, c"hingeAtB".as_ptr().cast_mut(), b);
    }
    let mut angle: f64 = (atan2(fabs(y), half + (if (b as i32) != 0 { (-x) } else { x }))
        * 180.0f64)
        / 3.141592653589793f64;
    angle = if angle < 6.0f64 {
        0.0f64
    } else {
        (if fabs(angle - 90.0f64) < 4.0f64 {
            90.0f64
        } else {
            round(angle)
        })
    };
    setnum(
        o,
        c"openAngle".as_ptr().cast_mut(),
        clamp(
            angle,
            0.0f64,
            (if (pair as i32) != 0 { 90 } else { 180 }) as f64,
        ),
    );
    setbool(o, c"swingRight".as_ptr().cast_mut(), y < 0.0f64);
    if angle > 0.0f64 && !flag(r, c"showOpen2d".as_ptr().cast_mut()) {
        setbool(o, c"showOpen2d".as_ptr().cast_mut(), true);
    }
    drop(r);
    return true;
}

/* The same stations are used for the glass, corner posts, roof and schedule. */

#[no_mangle]
pub unsafe extern "C" fn bay_profile(o: *mut Json, r: *mut Json, points: *mut V) -> i32 {
    let w: f64 = num(o, c"width".as_ptr().cast_mut());
    let mut d: f64 = clamp(
        number(r, c"bayDepth".as_ptr().cast_mut(), 16.0f64),
        4.0f64,
        48.0f64,
    );
    let bow: bool = is(r, c"family".as_ptr().cast_mut(), c"bow".as_ptr().cast_mut());
    if !bow
        && !listed(
            c"bay|box|garden".as_ptr().cast_mut(),
            text(r, c"family".as_ptr().cast_mut()),
        )
    {
        return 0;
    }
    let n: i32 = if (bow as i32) != 0 {
        (clamp(
            round(number(r, c"bowSections".as_ptr().cast_mut(), 5.0f64)),
            2.0f64,
            12.0f64,
        ) as i32)
    } else {
        3
    };
    if ((bow as i32) != 0 && w <= 4.0f64) {
        {
            let mut i: i32 = 0;
            while i <= n {
                (*points.offset(i as isize)) = v(w * ((i as f64) / (n as f64) - 0.5f64), 0.0f64);
                i += 1;
            }
        }
    } else if bow {
        let rise: f64 = clamp(d, 0.25f64, w * 0.5f64 - 1.0f64);
        let rad: f64 = (w * w) / (8.0f64 * rise) + rise * 0.5f64;
        let start: f64 = atan2(rad - rise, (-w) * 0.5f64);
        let end: f64 = 3.141592653589793f64 - start;
        {
            let mut i: i32 = 0;
            while i <= n {
                {
                    let a: f64 = start + ((end - start) * (i as f64)) / (n as f64);
                    (*points.offset(i as isize)) = v(rad * cos(a), (rise - rad) + rad * sin(a));
                }
                i += 1;
            }
        }
    } else {
        let angle: f64 = ((if (is(
            r,
            c"family".as_ptr().cast_mut(),
            c"garden".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            90.0f64
        } else {
            clamp(num(r, c"bayAngle".as_ptr().cast_mut()), 15.0f64, 90.0f64)
        }) * 3.141592653589793f64)
            / 180.0f64;
        let mut run: f64 = if angle >= 3.141592653589793f64 * 0.5f64 - 1e-06f64 {
            0.0f64
        } else {
            (d / tan(angle))
        };
        let limit: f64 = fmax(0.0f64, (w - 12.0f64) * 0.5f64);
        if run > limit {
            run = limit;
            d = run * tan(angle);
        }
        (*points.offset(1isize)) = v(run - w * 0.5f64, d);
        (*points.offset(2isize)) = v(w * 0.5f64 - run, d);
    }
    (*points.offset(0isize)) = v((-w) * 0.5f64, 0.0f64);
    (*points.offset(n as isize)) = v(w * 0.5f64, 0.0f64);
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn bay_style(r: *mut Json, i: i32, n: i32) -> *mut i8 {
    let type_: *mut i8 = if (is(
        r,
        c"family".as_ptr().cast_mut(),
        c"garden".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        c"fixed".as_ptr().cast_mut()
    } else {
        text(
            r,
            if n >= 3 && (i == 0 || i == n - 1) {
                c"baySides".as_ptr().cast_mut()
            } else {
                c"bayCenter".as_ptr().cast_mut()
            },
        )
    };
    return if strcmp(type_, c"casement".as_ptr().cast_mut()) == 0 {
        c"window-casement".as_ptr().cast_mut()
    } else {
        (if strcmp(type_, c"double-hung".as_ptr().cast_mut()) == 0 {
            c"double-hung".as_ptr().cast_mut()
        } else {
            (if strcmp(type_, c"single-hung".as_ptr().cast_mut()) == 0 {
                c"window-single-hung".as_ptr().cast_mut()
            } else {
                (if strcmp(type_, c"awning".as_ptr().cast_mut()) == 0 {
                    c"window-awning".as_ptr().cast_mut()
                } else {
                    c"window-fixed".as_ptr().cast_mut()
                })
            })
        })
    };
}

#[no_mangle]
pub unsafe extern "C" fn room_beside(p: *mut Json, w: *mut Json, o: *mut Json, side: i32) -> f64 {
    let mut lo: f64 = 0.0;
    let mut hi: f64 = 0.0;
    let center: f64 = num(o, c"offset".as_ptr().cast_mut());
    let edge: f64 = center + (side as f64) * num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
    wall_stretch(p, w, center, &raw mut lo, &raw mut hi);
    let mut room: f64 = (if side < 0 { (edge - lo) } else { (hi - edge) })
        - num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let x: *mut Json = at(ops, i);
                if !is(x, c"wallId".as_ptr().cast_mut(), id(w))
                    || (is(x, c"id".as_ptr().cast_mut(), id(o)) as i32) != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let delta: f64 = (side as f64) * (num(x, c"offset".as_ptr().cast_mut()) - edge)
                    - num(x, c"width".as_ptr().cast_mut()) * 0.5f64;
                if delta >= (-0.01f64) {
                    room = fmin(room, delta);
                }
            }
            i += 1;
        }
    }
    return fmax(room, 0.0f64);
}

/* All distances are measured from the same wall centerline for both views. */

#[no_mangle]
pub unsafe extern "C" fn opening_panels(
    p: *mut Json,
    def: *mut Json,
    w: *mut Json,
    o: *mut Json,
    r: *mut Json,
    exterior: i32,
    three: bool,
    leaves: *mut Leaf,
) -> i32 {
    let family: *mut i8 = text(def, c"family".as_ptr().cast_mut());
    let door: bool = is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut());
    let casement: bool = strcmp(family, c"casement".as_ptr().cast_mut()) == 0;
    let slider: bool = strcmp(family, c"sliding".as_ptr().cast_mut()) == 0;
    let win_slide: bool = strcmp(family, c"win-sliding".as_ptr().cast_mut()) == 0;
    let bypass: bool = strcmp(family, c"bypass".as_ptr().cast_mut()) == 0;
    let barn: bool = strcmp(family, c"barn".as_ptr().cast_mut()) == 0;
    let pocket: bool = strcmp(family, c"pocket".as_ptr().cast_mut()) == 0;
    let fold: bool = strcmp(family, c"bifold".as_ptr().cast_mut()) == 0;
    let garage: bool = strcmp(family, c"garage".as_ptr().cast_mut()) == 0;
    let shower: bool = strcmp(family, c"shower".as_ptr().cast_mut()) == 0;
    let entry: bool = strcmp(family, c"entry".as_ptr().cast_mut()) == 0;
    let fixed: bool = strcmp(family, c"fixed-door".as_ptr().cast_mut()) == 0;
    let swing: bool = listed(c"hinged|double|entry|shower".as_ptr().cast_mut(), family);
    let sash: bool = listed(c"single-hung|double-hung".as_ptr().cast_mut(), family);
    if !swing
        && !fold
        && !garage
        && !pocket
        && !slider
        && !bypass
        && !win_slide
        && !sash
        && !barn
        && !casement
        && !fixed
        && !listed(c"awning|hopper".as_ptr().cast_mut(), family)
    {
        return 0;
    }
    let open: bool = flag(
        r,
        if (three as i32) != 0 {
            c"showOpen3d".as_ptr().cast_mut()
        } else {
            c"showOpen2d".as_ptr().cast_mut()
        },
    );
    let pair: bool = flag(r, c"pair".as_ptr().cast_mut());
    let at_b: bool = flag(o, c"hingeAtB".as_ptr().cast_mut());
    let width: f64 = num(o, c"width".as_ptr().cast_mut());
    let height: f64 = num(o, c"height".as_ptr().cast_mut());
    let center: f64 = num(o, c"offset".as_ptr().cast_mut());
    let half: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
    let jamb: f64 = clamp(
        if (door as i32) != 0 {
            (if (slider as i32) != 0 {
                1.5f64
            } else {
                (if (shower as i32) != 0 {
                    1.0f64
                } else {
                    0.75f64
                })
            })
        } else {
            number(r, c"frameWidth".as_ptr().cast_mut(), 1.5f64)
        },
        0.01f64,
        fmin(width, height) * 0.24f64,
    );
    let side: f64 = (if (flag(o, c"swingRight".as_ptr().cast_mut()) as i32) != 0 {
        (-1i32)
    } else {
        1
    }) as f64;
    let pct: f64 = if (open as i32) != 0 {
        clamp(
            num(r, c"openPct".as_ptr().cast_mut()) * 0.01f64,
            0.0f64,
            1.0f64,
        )
    } else {
        0.0f64
    };
    let angle: f64 = if (open as i32) != 0 {
        ((clamp(
            num(r, c"openAngle".as_ptr().cast_mut()),
            0.0f64,
            (if (casement as i32) != 0 || (pair as i32) != 0 {
                90
            } else {
                180
            }) as f64,
        ) * 3.141592653589793f64)
            / 180.0f64)
    } else {
        0.0f64
    };
    let clear: f64 = width - 2.0f64 * jamb;
    let first: f64 = center - clear * 0.5f64;
    let u: V = unit(vec(w));
    let normal: V = perp(u);
    let mut cells: i32 = clamp(
        number(def, c"panels".as_ptr().cast_mut(), 1.0f64),
        1.0f64,
        3.0f64,
    ) as i32;
    if sash {
        cells = if width > 96.0f64 {
            3
        } else {
            (if width > 54.0f64 { 2 } else { 1 })
        };
    }
    let n: i32 = if (fold as i32) != 0 {
        (clamp(num(r, c"bifoldPanels".as_ptr().cast_mut()), 2.0f64, 4.0f64) as i32)
    } else {
        (if (sash as i32) != 0 {
            (2 * cells)
        } else {
            (if (pair as i32) != 0 { 2 } else { cells })
        })
    };
    if clear <= 0.0f64 || height <= 0.0f64 {
        return 0;
    }
    let entry_width: f64 = if clear >= 52.0f64 {
        fmin(36.0f64, clear - 25.0f64)
    } else {
        clear
    };
    let mut high: f64 = height - jamb;
    if (entry as i32) != 0 && height >= 92.0f64 {
        high = fmin(80.0f64, high - 10.0f64);
    }
    if ((sash as i32) != 0
        || (casement as i32) != 0
        || strcmp(family, c"awning".as_ptr().cast_mut()) == 0
        || (entry as i32) != 0)
        && num(r, c"rise".as_ptr().cast_mut()) > 0.0f64
    {
        high = fmin(
            high,
            fmax(jamb, num(r, c"spring".as_ptr().cast_mut()) - 1.0f64),
        );
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let mut leaf: Leaf = Leaf {
                    low: if (door as i32) != 0 {
                        num(r, c"undercut".as_ptr().cast_mut())
                    } else {
                        jamb
                    },
                    high: high,
                    glass: !door
                        || (slider as i32) != 0
                        || (shower as i32) != 0
                        || (is(
                            def,
                            c"design".as_ptr().cast_mut(),
                            c"full-lite".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || (is(
                            def,
                            c"design".as_ptr().cast_mut(),
                            c"glass-slab".as_ptr().cast_mut(),
                        ) as i32)
                            != 0,
                    ..zeroed()
                };
                let mut span: f64 = clear / (n as f64);
                let mut x: f64 = first + span * (i as f64);
                let mut z: f64 = 0.0f64;
                let mut right: bool = (if n == 1 {
                    (at_b as i32)
                } else {
                    ((i * 2 >= n) as i32)
                }) != 0;
                if fold {
                    right = (if n == 4 {
                        ((i >= 2) as i32)
                    } else {
                        (at_b as i32)
                    }) != 0;
                    let sign: f64 = (if (right as i32) != 0 { (-1i32) } else { 1 }) as f64;
                    let seg: f64 = fmax(0.01f64, span - 0.1f64);
                    let alpha: f64 = (if (!three
                        && (open as i32) != 0
                        && angle < 3.141592653589793f64 / 18.0f64)
                    {
                        (3.141592653589793f64 / 6.0f64)
                    } else {
                        fmin((85.0f64 * 3.141592653589793f64) / 180.0f64, angle)
                    });
                    let along0: f64 = sign * seg * cos(alpha);
                    let out: f64 = side * seg * sin(alpha);
                    x = (if (right as i32) != 0 {
                        (first + clear)
                    } else {
                        first
                    }) + ((i % 2) as f64) * along0;
                    z = side * (half - 1.25f64) + ((i % 2) as f64) * out;
                    leaf.a = add(along(w, x), mul(normal, z));
                    leaf.b = add(
                        add(leaf.a, mul(u, along0)),
                        mul(normal, if (i % 2) != 0 { (-out) } else { out }),
                    );
                    leaf.closed = leaf.b;
                    leaf.high = fmax(0.0f64, high - 1.25f64);
                    (*leaves.offset(i as isize)) = leaf;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (casement as i32) != 0 || (sash as i32) != 0 {
                    let cell: i32 = if (sash as i32) != 0 { (i / 2) } else { i };
                    let mull: f64 = fmin(
                        if (sash as i32) != 0 { 2.0f64 } else { 1.75f64 },
                        clear * 0.15f64,
                    );
                    span = (clear - mull * ((cells - 1) as f64)) / (cells as f64);
                    x = first + (cell as f64) * (span + mull);
                    z = (exterior as f64) * clamp(half - 2.5f64, 0.0f64, half);
                }
                if (swing as i32) != 0 || (casement as i32) != 0 {
                    if entry {
                        span = entry_width;
                        x = center - span * 0.5f64;
                    }
                    if (pair as i32) != 0
                        && (flag(r, c"swingFromCenter".as_ptr().cast_mut()) as i32) != 0
                    {
                        right = !right;
                    }
                    z = if (casement as i32) != 0 {
                        (z + (exterior as f64) * 0.9f64)
                    } else {
                        (side
                            * (if (shower as i32) != 0 {
                                0.19f64
                            } else {
                                fmax(
                                    0.0f64,
                                    half - (if (entry as i32) != 0 { 0.5f64 } else { 0.0f64 }),
                                )
                            }))
                    };
                    let sign: f64 = if (casement as i32) != 0 {
                        (exterior as f64)
                    } else {
                        side
                    };
                    let mut a: f64 = angle;
                    if (pair as i32) != 0
                        && !is(
                            r,
                            c"pairSwing".as_ptr().cast_mut(),
                            c"both".as_ptr().cast_mut(),
                        )
                        && (*text(r, c"pairSwing".as_ptr().cast_mut()) as i32) != 0
                    {
                        let left: bool = ((i == 1) as i32) == ((side > 0.0f64) as i32);
                        if (left as i32)
                            != (is(
                                r,
                                c"pairSwing".as_ptr().cast_mut(),
                                c"left".as_ptr().cast_mut(),
                            ) as i32)
                        {
                            a = 0.0f64;
                        }
                    }
                    if (casement as i32) != 0 && cells == 3 && i == 1 {
                        a = 0.0f64;
                    }
                    leaf.sweep =
                        sign * ((if (right as i32) != 0 { (-1i32) } else { 1 }) as f64) * a;
                    leaf.a = add(
                        along(w, x + (if (right as i32) != 0 { span } else { 0.0f64 })),
                        mul(normal, z),
                    );
                    leaf.closed = add(
                        along(w, x + (if (right as i32) != 0 { 0.0f64 } else { span })),
                        mul(normal, z),
                    );
                    leaf.b = add(leaf.a, rotate(sub(leaf.closed, leaf.a), leaf.sweep));
                    (*leaves.offset(i as isize)) = leaf;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if pocket {
                    let sign: i32 = if (right as i32) != 0 { 1 } else { (-1i32) };
                    x += (sign as f64)
                        * fmin(
                            span * pct,
                            fmax(0.0f64, room_beside(p, w, o, sign) - 1.0f64),
                        );
                } else if (slider as i32) != 0 || (win_slide as i32) != 0 || (bypass as i32) != 0 {
                    let overlap: f64 = fmin(
                        if (slider as i32) != 0 {
                            1.75f64
                        } else {
                            1.5f64
                        },
                        span * 0.45f64,
                    );
                    span = (clear + overlap * ((n - 1) as f64)) / (n as f64);
                    x = first + (i as f64) * (span - overlap);
                    let active: i32 = if (slider as i32) != 0 {
                        (if n == 3 || (at_b as i32) != 0 { 1 } else { 0 })
                    } else {
                        0
                    };
                    let moving: bool = (if (win_slide as i32) != 0 {
                        ((i != 1) as i32)
                    } else {
                        ((i == active) as i32)
                    }) != 0;
                    if (win_slide as i32) != 0 && n == 3 {
                        let edge: f64 = clear * 0.25f64 + overlap * 0.5f64;
                        x = first
                            + (if i == 0 {
                                0.0f64
                            } else {
                                (if i == 1 {
                                    (edge - overlap)
                                } else {
                                    (clear - edge)
                                })
                            });
                        span = if i == 1 {
                            (clear * 0.5f64 + overlap)
                        } else {
                            edge
                        };
                    }
                    if moving {
                        x += ((if i != 0 { (-1i32) } else { 1 }) as f64) * pct * (span - overlap);
                    }
                    z = (((if (moving as i32) != 0 { (-1i32) } else { 1 }) * exterior) as f64)
                        * (if (slider as i32) != 0 {
                            1.0f64
                        } else {
                            0.85f64
                        });
                } else if barn {
                    let mut lo: f64 = 0.0;
                    let mut hi: f64 = 0.0;
                    wall_stretch(p, w, center, &raw mut lo, &raw mut hi);
                    span = width + 4.0f64;
                    x = (center - span * 0.5f64)
                        + ((if (at_b as i32) != 0 { 1 } else { (-1i32) }) as f64) * pct * span;
                    z = side
                        * ((half + 3.6f64) - num(r, c"thickness".as_ptr().cast_mut()) * 0.5f64);
                    leaf.low = 0.75f64;
                    leaf.high = fmax(
                        24.0f64,
                        fmin(
                            height + 2.0f64,
                            wall_top(w, lo) - num(o, c"sill".as_ptr().cast_mut()) - 9.0f64,
                        ),
                    );
                } else if sash {
                    let mid: f64 = jamb
                        + (high - jamb)
                            * clamp(num(r, c"bottomSash".as_ptr().cast_mut()), 20.0f64, 80.0f64)
                            * 0.01f64;
                    let lift: f64 = pct
                        * fmax(
                            0.0f64,
                            fmin(
                                high - mid,
                                mid - jamb - 2.0f64 * num(r, c"sashWidth".as_ptr().cast_mut()),
                            ),
                        );
                    leaf.low = if (i % 2) != 0 {
                        (mid - 0.6f64)
                    } else {
                        (jamb + lift)
                    };
                    leaf.high = if (i % 2) != 0 {
                        high
                    } else {
                        fmin(high, mid + 0.6f64 + lift)
                    };
                    z += (exterior as f64) * (if (i % 2) != 0 { 0.85f64 } else { (-0.85f64) });
                } else if garage {
                    leaf.low = high * pct;
                    z = (-exterior as f64) * (half + 1.0f64);
                }
                leaf.a = add(along(w, x), mul(normal, z));
                leaf.b = {
                    let value = add(leaf.a, mul(u, span));
                    leaf.closed = value;
                    value
                };
                (*leaves.offset(i as isize)) = leaf;
            }
            i += 1;
        }
    }
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn opening_leaves(
    def: *mut Json,
    w: *mut Json,
    o: *mut Json,
    three: bool,
    leaves: *mut Leaf,
) -> i32 {
    let r: *mut Json = resolve_opening(plan(), def, o);
    let side: i32 = opening_side(
        app.lib,
        plan(),
        &raw mut app.faces,
        w,
        o,
        null_mut::<i32>(),
        null_mut::<bool>(),
    );
    let n: i32 = opening_panels(plan(), def, w, o, r, side, three, leaves);
    drop(r);
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn operable(o: *mut Json, three: bool) -> bool {
    if !get(o, c"mulled".as_ptr().cast_mut()).is_null() {
        let parts: *mut Json = property(o, c"mulled.components".as_ptr().cast_mut());
        {
            let mut j: i32 = 0;
            while j < count(parts) {
                if operable(at(parts, j), three) {
                    return true;
                }
                j += 1;
            }
        }
        return false;
    }
    let spec: *mut Json = definition(app.lib, o);
    let f: *mut i8 = text(spec, c"family".as_ptr().cast_mut());
    if is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) {
        return !(strcmp(f, c"fixed-door".as_ptr().cast_mut()) == 0);
    }
    if strcmp(f, c"bay".as_ptr().cast_mut()) == 0
        || strcmp(f, c"box".as_ptr().cast_mut()) == 0
        || strcmp(f, c"bow".as_ptr().cast_mut()) == 0
    {
        let def: *mut Json = opening_details(o);
        let mut units: [*mut i8; 2] = [
            c"bayCenter".as_ptr().cast_mut(),
            c"baySides".as_ptr().cast_mut(),
        ];
        let limit: i32 = if strcmp(f, c"bow".as_ptr().cast_mut()) == 0
            && number(
                o,
                c"bowSections".as_ptr().cast_mut(),
                number(def, c"bowSections".as_ptr().cast_mut(), 5.0f64),
            ) < 3.0f64
        {
            1
        } else {
            2
        };
        {
            let mut i: i32 = 0;
            while i < limit {
                {
                    let k: *mut i8 = *(&raw mut units as *mut *mut i8).offset(i as isize);
                    let unit0: *mut i8 = text(if !get(o, k).is_null() { o } else { def }, k);
                    if (if (three as i32) != 0 {
                        (((*unit0 as i32) != 0
                            && !(strcmp(unit0, c"fixed".as_ptr().cast_mut()) == 0))
                            as i32)
                    } else {
                        ((strcmp(unit0, c"casement".as_ptr().cast_mut()) == 0) as i32)
                    }) != 0
                    {
                        drop(def);
                        return true;
                    }
                }
                i += 1;
            }
        }
        drop(def);
        return false;
    }
    return strcmp(f, c"casement".as_ptr().cast_mut()) == 0
        || strcmp(f, c"awning".as_ptr().cast_mut()) == 0
        || strcmp(f, c"hopper".as_ptr().cast_mut()) == 0
        || strcmp(f, c"win-sliding".as_ptr().cast_mut()) == 0
        || ((three as i32) != 0
            && (strcmp(f, c"single-hung".as_ptr().cast_mut()) == 0
                || strcmp(f, c"double-hung".as_ptr().cast_mut()) == 0));
}

#[no_mangle]
pub unsafe extern "C" fn flip_opening(o: *mut Json, key: *mut i8, doors_only: bool) {
    setbool(o, key, !flag(o, key));
    let parts: *mut Json = property(o, c"mulled.components".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(parts) {
            {
                let part: *mut Json = at(parts, i);
                if !doors_only
                    || (is(
                        part,
                        c"kind".as_ptr().cast_mut(),
                        c"door".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    setbool(part, key, !flag(part, key));
                }
            }
            i += 1;
        }
    }
}

unsafe fn open_leaf(o: *mut Json) {
    let r: *mut Json = opening_details(o);
    let f: *mut i8 = text(r, c"family".as_ptr().cast_mut());
    let swings: bool = listed(
        c"hinged|double|entry|shower|bifold|casement|awning|hopper"
            .as_ptr()
            .cast_mut(),
        f,
    );
    let bay: bool = listed(c"bay|box|bow".as_ptr().cast_mut(), f);
    if ((swings as i32) != 0 || (bay as i32) != 0)
        && num(r, c"openAngle".as_ptr().cast_mut()) == 0.0
    {
        setnum(
            o,
            c"openAngle".as_ptr().cast_mut(),
            (if (listed(c"bifold|awning|hopper".as_ptr().cast_mut(), f) as i32) != 0
                || (bay as i32) != 0
            {
                30
            } else {
                90
            }) as f64,
        );
    }
    if !swings && num(r, c"openPct".as_ptr().cast_mut()) == 0.0 {
        setnum(o, c"openPct".as_ptr().cast_mut(), 50.0f64);
    }
    drop(r);
}

#[no_mangle]
pub unsafe extern "C" fn opening_command(cmd: i32) -> bool {
    if cmd == NEW_OPENING_OPTIONS || cmd == RESET_OPENING_OPTIONS {
        edit_opening_preset(cmd == RESET_OPENING_OPTIONS);
        return true;
    }
    if cmd >= SLIDING_DOOR && cmd <= BOW_WINDOW {
        start_variant(
            if cmd == SLIDING_DOOR || cmd == GARAGE_DOOR {
                DOOR
            } else {
                WINDOW_TOOL
            },
            cmd,
            null_mut::<Json>(),
        );
        return true;
    }
    if cmd == MAKE_UNIT {
        if !mull_selected().is_null() {
            changed(true);
        } else {
            notice(wide_ptr!("Select adjacent windows or doors on one wall. Use gaps up to 24 inches and keep them on the same side of a wall junction."));
        }
        return true;
    }
    if cmd == EXPLODE_UNIT {
        if explode_selected() {
            changed(true);
        } else {
            notice(wide_ptr!("Select a mulled window or door unit first."));
        }
        return true;
    }
    if cmd >= OPEN_2D && cmd <= CLOSE_3D {
        let key: *mut i8 = if cmd <= CLOSE_2D {
            c"showOpen2d".as_ptr().cast_mut()
        } else {
            c"showOpen3d".as_ptr().cast_mut()
        };
        let open: bool = cmd == OPEN_2D || cmd == OPEN_3D;
        let mut edited: bool = false;
        {
            let mut i: i32 = 0;
            'cycle1: while i < selection_count() {
                {
                    let o: *mut Json = selected_at(i);
                    if get(o, c"wallId".as_ptr().cast_mut()).is_null()
                        || !get(o, c"s0".as_ptr().cast_mut()).is_null()
                        || (item_locked(o) as i32) != 0
                        || !operable(o, cmd >= OPEN_3D)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    setbool(o, key, open);
                    edited = true;
                    if open {
                        let parts: *mut Json =
                            property(o, c"mulled.components".as_ptr().cast_mut());
                        if count(parts) == 0 {
                            open_leaf(o);
                        }
                        {
                            let mut j: i32 = 0;
                            while j < count(parts) {
                                if operable(at(parts, j), cmd >= OPEN_3D) {
                                    open_leaf(at(parts, j));
                                }
                                j += 1;
                            }
                        }
                    }
                }
                i += 1;
            }
        }
        if edited {
            changed(true);
        }
        return true;
    }
    if cmd == OPENING_DEFAULTS {
        opening_specification(null_mut::<Json>());
        return true;
    }
    return false;
}

unsafe fn opening_default() -> i32 {
    let rows: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[OpeningType; 17]>() / size_of::<OpeningType>()) as i32)) {
            list_row(
                rows,
                (*(&raw mut types as *mut OpeningType).offset(i as isize)).label,
                c"Choose a style, size and shared options for this type."
                    .as_ptr()
                    .cast_mut(),
            );
            i += 1;
        }
    }
    let n: i32 = choose_item(
        null_mut::<c_void>(),
        wide_ptr!("Door and Window Defaults"),
        rows,
        0,
        wide_ptr!("Edit"),
    );
    drop(rows);
    return n;
}

unsafe fn configure_opening(o: *mut Json, w: *mut Json, type_: i32) -> bool {
    let defaults: bool = type_ >= 0;
    let styles: *mut Json = get(app.lib.data, c"styles".as_ptr().cast_mut());
    let def: *mut Json = definition(app.lib, o);
    let door: bool = is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut());
    let window: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"window".as_ptr().cast_mut(),
    );
    let floor_opening: bool =
        ((door as i32) != 0 || (!window && num(o, c"sill".as_ptr().cast_mut()) < 1.0f64));
    let items: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < count(styles) {
            {
                let item: *mut Json = at(styles, i);
                if (is(
                    item,
                    c"kind".as_ptr().cast_mut(),
                    text(o, c"kind".as_ptr().cast_mut()),
                ) as i32)
                    != 0
                    && (!defaults
                        || (listed(
                            (*(&raw mut types as *mut OpeningType).offset(type_ as isize)).families,
                            text(item, c"family".as_ptr().cast_mut()),
                        ) as i32)
                            != 0)
                {
                    setstr(
                        list_row(
                            items,
                            text(item, c"label".as_ptr().cast_mut()),
                            c"".as_ptr().cast_mut(),
                        ),
                        c"id".as_ptr().cast_mut(),
                        id(item),
                    );
                }
            }
            i += 1;
        }
    }
    let mut f: [Setting; 72] = [Setting { page: wide_ptr!("General"), path: c"style".as_ptr().cast_mut(), label: wide_ptr!("Style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: items }, Setting { page: wide_ptr!("General"), path: c"width".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial: 36.0f64, min: 0.1f64, max: 10000.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"height".as_ptr().cast_mut(), label: wide_ptr!("Height"), type_: POSITIVE, initial: 80.0f64, min: 0.1f64, max: 10000.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"sill".as_ptr().cast_mut(), label: wide_ptr!("Height above floor"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: 10000.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"hingeAtB".as_ptr().cast_mut(), label: wide_ptr!("Hinge on opposite jamb"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"swingRight".as_ptr().cast_mut(), label: wide_ptr!("Reverse swing"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"reverseSides".as_ptr().cast_mut(), label: wide_ptr!("Reverse inside and outside"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"labelText".as_ptr().cast_mut(), label: wide_ptr!("Plan label"), type_: LABEL, ..zeroed() }, Setting { page: wide_ptr!("Operation"), path: c"showOpen2d".as_ptr().cast_mut(), label: wide_ptr!("Open in plan"), type_: CHECK_BOX, initial:  (( (door as i32) != 0  ||  (is(def, c"family".as_ptr().cast_mut(), c"casement".as_ptr().cast_mut()) as i32) != 0 ) as i32) as f64 , ..zeroed() }, Setting { page: wide_ptr!("Operation"), path: c"showOpen3d".as_ptr().cast_mut(), label: wide_ptr!("Open in 3D"), type_: CHECK_BOX, initial:  door as i32 as f64 , ..zeroed() }, Setting { page: wide_ptr!("Operation"), path: c"openAngle".as_ptr().cast_mut(), label: wide_ptr!("Swing angle (degrees)"), type_: REAL_VALUE, initial: number(def, c"openAngle".as_ptr().cast_mut(), 90.0f64), min: 0.0f64, max: 180.0f64, ..zeroed() }, Setting { page: wide_ptr!("Operation"), path: c"openPct".as_ptr().cast_mut(), label: wide_ptr!("Slide open (%)"), type_: REAL_VALUE, initial: number(def, c"openPct".as_ptr().cast_mut(), 50.0f64), min: 0.0f64, max: 100.0f64, ..zeroed() }, Setting { page: wide_ptr!("Operation"), path: c"doorPanels".as_ptr().cast_mut(), label: wide_ptr!("Door panels"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|single=Single|double=Double".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Operation"), path: c"pairSwing".as_ptr().cast_mut(), label: wide_ptr!("Swing leaves"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"both=Both|left=Left|right=Right".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Operation"), path: c"swingFromCenter".as_ptr().cast_mut(), label: wide_ptr!("Hinge at center"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Operation"), path: c"thickness".as_ptr().cast_mut(), label: wide_ptr!("Panel thickness"), type_: POSITIVE, initial: 1.75f64, min: 0.25f64, max: 4.0f64, ..zeroed() }, Setting { page: wide_ptr!("Operation"), path: c"undercut".as_ptr().cast_mut(), label: wide_ptr!("Bottom gap"), type_: DISTANCE, initial: 0.5f64, min: 0.0f64, max: 12.0f64, ..zeroed() }, Setting { page: wide_ptr!("Operation"), path: c"swingBoth".as_ptr().cast_mut(), label: wide_ptr!("Swing both ways"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Operation"), path: c"topEdge".as_ptr().cast_mut(), label: wide_ptr!("Top edge in plan"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|show=Show|hide=Hide".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Operation"), path: c"bottomSash".as_ptr().cast_mut(), label: wide_ptr!("Bottom sash (%)"), type_: REAL_VALUE, initial: 50.0f64, min: 20.0f64, max: 80.0f64, ..zeroed() }, Setting { page: wide_ptr!("Frame and trim"), path: c"frameWidth".as_ptr().cast_mut(), label: wide_ptr!("Frame width"), type_: POSITIVE, initial: 1.5f64, min: 0.5f64, max: 6.0f64, ..zeroed() }, Setting { page: wide_ptr!("Frame and trim"), path: c"sashWidth".as_ptr().cast_mut(), label: wide_ptr!("Sash width"), type_: POSITIVE, initial: 1.75f64, min: 0.5f64, max: 6.0f64, ..zeroed() }, Setting { page: wide_ptr!("Frame and trim"), path: c"casing.style".as_ptr().cast_mut(), label: wide_ptr!("Casing"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"flat=Flat|none=None|colonial=Colonial|craftsman=Craftsman|brickmould=Brickmould".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Frame and trim"), path: c"casing.width".as_ptr().cast_mut(), label: wide_ptr!("Casing width"), type_: POSITIVE, initial: 3.5f64, min: 0.5f64, max: 16.0f64, ..zeroed() }, Setting { page: wide_ptr!("Frame and trim"), path: c"casing.interior".as_ptr().cast_mut(), label: wide_ptr!("Interior casing"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Frame and trim"), path: c"casing.exterior".as_ptr().cast_mut(), label: wide_ptr!("Exterior casing"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Frame and trim"), path: c"casing.extStyle".as_ptr().cast_mut(), label: wide_ptr!("Exterior profile"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"flat=Flat|none=None|colonial=Colonial|craftsman=Craftsman|brickmould=Brickmould".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Frame and trim"), path: c"casing.extWidth".as_ptr().cast_mut(), label: wide_ptr!("Exterior casing width"), type_: POSITIVE, initial: 2.0f64, min: 0.5f64, max: 16.0f64, ..zeroed() }, Setting { page: wide_ptr!("Frame and trim"), path: c"sillTrim".as_ptr().cast_mut(), label: wide_ptr!("Sill trim"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|none=None|stool-apron=Stool and apron|exterior=Exterior|both=Both".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Frame and trim"), path: c"arch.type".as_ptr().cast_mut(), label: wide_ptr!("Arch"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|round=Round|elliptical=Elliptical|gothic=Gothic|tudor=Tudor|segment=Segmental".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Frame and trim"), path: c"arch.rise".as_ptr().cast_mut(), label: wide_ptr!("Arch rise"), type_: POSITIVE, initial: 12.0f64, min: 0.1f64, max: 1000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"glass".as_ptr().cast_mut(), label: wide_ptr!("Glass"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"clear=Clear|frosted=Frosted|tinted=Tinted".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"opaqueGlass".as_ptr().cast_mut(), label: wide_ptr!("Opaque glass"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|opaque=Always|transparent=Never".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"lites".as_ptr().cast_mut(), label: wide_ptr!("Grid pattern"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|colonial=Colonial|prairie=Prairie|craftsman=Craftsman|diamond=Diamond".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"liteCols".as_ptr().cast_mut(), label: wide_ptr!("Columns"), type_: INTEGER, initial: 3.0f64, min: 1.0f64, max: 12.0f64, ..zeroed() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"liteRows".as_ptr().cast_mut(), label: wide_ptr!("Rows"), type_: INTEGER, initial: 2.0f64, min: 1.0f64, max: 12.0f64, ..zeroed() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"muntinWidth".as_ptr().cast_mut(), label: wide_ptr!("Divider width"), type_: POSITIVE, initial: 0.75f64, min: 0.25f64, max: 3.0f64, ..zeroed() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"topSashOnly".as_ptr().cast_mut(), label: wide_ptr!("Top sash only"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"hardware".as_ptr().cast_mut(), label: wide_ptr!("Hardware finish"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"nickel=Nickel|chrome=Chrome|black=Black|bronze=Bronze|brass=Brass|stainless=Stainless|galvanized=Galvanized".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Treatments"), path: c"shutters.style".as_ptr().cast_mut(), label: wide_ptr!("Shutters"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|louvered=Louvered|panel=Panel|board=Board".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Treatments"), path: c"shutters.width".as_ptr().cast_mut(), label: wide_ptr!("Shutter width (0 = auto)"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Treatments"), path: c"treatment.kind".as_ptr().cast_mut(), label: wide_ptr!("Window treatment"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|curtains=Curtains|curtains-valance=Curtains with valance|blinds=Blinds|shade=Shade|valance=Valance".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Treatments"), path: c"treatment.color".as_ptr().cast_mut(), label: wide_ptr!("Color (#RRGGBB)"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#DDD9CD".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Treatments"), path: c"lintel.interior".as_ptr().cast_mut(), label: wide_ptr!("Interior lintel"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Treatments"), path: c"lintel.exterior".as_ptr().cast_mut(), label: wide_ptr!("Exterior lintel"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Treatments"), path: c"lintel.width".as_ptr().cast_mut(), label: wide_ptr!("Lintel height"), type_: POSITIVE, initial: 4.0f64, min: 0.01f64, max: 100.0f64, ..zeroed() }, Setting { page: wide_ptr!("Treatments"), path: c"lintel.extend".as_ptr().cast_mut(), label: wide_ptr!("Lintel extension"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: 100.0f64, ..zeroed() }, Setting { page: wide_ptr!("Curtains and blinds"), path: c"treatments.curtains".as_ptr().cast_mut(), label: wide_ptr!("Curtains"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|panels=Drapery panels (open)|panels-closed=Drapery panels (closed)|valance=Drapes with valance|sheers=Sheers with drapes|cafe=Cafe curtains".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Curtains and blinds"), path: c"treatments.floor".as_ptr().cast_mut(), label: wide_ptr!("Height off floor"), type_: DISTANCE, initial: 0.5f64, min: 0.0f64, max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Curtains and blinds"), path: c"treatments.above".as_ptr().cast_mut(), label: wide_ptr!("Height above casing"), type_: DISTANCE, initial: 4.0f64, min: 0.0f64, max: 48.0f64, ..zeroed() }, Setting { page: wide_ptr!("Curtains and blinds"), path: c"treatments.blinds".as_ptr().cast_mut(), label: wide_ptr!("Blinds"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|mini-blinds=Mini blinds|blinds=Faux wood blinds|vertical=Vertical blinds|roller=Roller shade|roman=Roman shade|cellular=Cellular shade".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Curtains and blinds"), path: c"treatments.lowered".as_ptr().cast_mut(), label: wide_ptr!("Lowered or closed (%)"), type_: REAL_VALUE, initial: blind_default(o), min: 0.0f64, max: 100.0f64, ..zeroed() }, Setting { page: wide_ptr!("Rough opening"), path: c"roSide".as_ptr().cast_mut(), label: wide_ptr!("Clearance per jamb"), type_: DISTANCE, initial:  if  (floor_opening as i32) != 0  { 1.0f64 } else { 0.5f64 } , min: 0.0f64, max: 12.0f64, ..zeroed() }, Setting { page: wide_ptr!("Rough opening"), path: c"roTop".as_ptr().cast_mut(), label: wide_ptr!("Clearance above"), type_: DISTANCE, initial: number(o, c"roSide".as_ptr().cast_mut(),  if  (floor_opening as i32) != 0  { 1.0f64 } else { 0.5f64 } ), min: 0.0f64, max: 12.0f64, ..zeroed() }, Setting { page: wide_ptr!("Rough opening"), path: c"roBottom".as_ptr().cast_mut(), label: wide_ptr!("Clearance below"), type_: DISTANCE, initial:  if  (floor_opening as i32) != 0  { 0.0f64 } else { 0.5f64 } , min: 0.0f64, max: 12.0f64, ..zeroed() }, Setting { page: wide_ptr!("Rough opening"), path: c"headerSize".as_ptr().cast_mut(), label: wide_ptr!("Header lumber"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"=Automatic|2x4|2x6|2x8|2x10|2x12".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Rough opening"), path: c"trimmers".as_ptr().cast_mut(), label: wide_ptr!("Trimmers per side"), type_: INTEGER, initial:  (if  num(o, c"width".as_ptr().cast_mut()) > 72.0f64  { 2 } else { 1 }) as f64 , min: 0.0f64, max: 4.0f64, ..zeroed() }, Setting { page: wide_ptr!("Rough opening"), path: c"kings".as_ptr().cast_mut(), label: wide_ptr!("King studs per side"), type_: INTEGER, initial: 1.0f64, min: 0.0f64, max: 4.0f64, ..zeroed() }, Setting { page: wide_ptr!("Schedule"), path: c"tempered".as_ptr().cast_mut(), label: wide_ptr!("Tempered glass"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Schedule"), path: c"fireDoor".as_ptr().cast_mut(), label: wide_ptr!("Fire door"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Schedule"), path: c"egress".as_ptr().cast_mut(), label: wide_ptr!("Egress window"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Schedule"), path: c"uFactor".as_ptr().cast_mut(), label: wide_ptr!("U-factor"), type_: REAL_VALUE, initial: 0.3f64, min: 0.0f64, max: 2.0f64, ..zeroed() }, Setting { page: wide_ptr!("Schedule"), path: c"shgc".as_ptr().cast_mut(), label: wide_ptr!("Solar heat gain coefficient"), type_: REAL_VALUE, initial: 0.4f64, min: 0.0f64, max: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Specialty"), path: c"bayDepth".as_ptr().cast_mut(), label: wide_ptr!("Bay depth"), type_: POSITIVE, initial: 18.0f64, min: 4.0f64, max: 48.0f64, ..zeroed() }, Setting { page: wide_ptr!("Specialty"), path: c"bayAngle".as_ptr().cast_mut(), label: wide_ptr!("Bay angle (degrees)"), type_: REAL_VALUE, initial: 45.0f64, min: 15.0f64, max: 90.0f64, ..zeroed() }, Setting { page: wide_ptr!("Specialty"), path: c"bowSections".as_ptr().cast_mut(), label: wide_ptr!("Bow sections"), type_: INTEGER, initial: 5.0f64, min: 2.0f64, max: 12.0f64, ..zeroed() }, Setting { page: wide_ptr!("Specialty"), path: c"bayLabel".as_ptr().cast_mut(), label: wide_ptr!("Bay and bow labels"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"single=Whole unit|components=Each window|none=No labels".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Specialty"), path: c"bayCenter".as_ptr().cast_mut(), label: wide_ptr!("Center windows"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"fixed=Fixed|double-hung=Double hung|single-hung=Single hung|casement=Casement|awning=Awning".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Specialty"), path: c"baySides".as_ptr().cast_mut(), label: wide_ptr!("Side windows"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"double-hung=Double hung|fixed=Fixed|single-hung=Single hung|casement=Casement|awning=Awning".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Specialty"), path: c"nicheDepth".as_ptr().cast_mut(), label: wide_ptr!("Niche depth"), type_: POSITIVE, initial: 3.0f64, min: 1.0f64, max: 24.0f64, ..zeroed() }, Setting { page: wide_ptr!("Specialty"), path: c"garageWindows".as_ptr().cast_mut(), label: wide_ptr!("Garage windows"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Placement"), path: c"offset".as_ptr().cast_mut(), label: wide_ptr!("Center from wall start"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: length(vec(w)), ..zeroed() }];
    let resolved: *mut Json = opening_details(o);
    let kind: *mut i8 = text(resolved, c"arch".as_ptr().cast_mut());
    let arch: *mut Json = node(OBJECT);
    setstr(arch, c"type".as_ptr().cast_mut(), kind);
    setnum(
        arch,
        c"rise".as_ptr().cast_mut(),
        if num(resolved, c"rise".as_ptr().cast_mut()) > 0.0f64 {
            num(resolved, c"rise".as_ptr().cast_mut())
        } else {
            12.0f64
        },
    );
    put(resolved, c"arch".as_ptr().cast_mut(), arch);
    setstr(resolved, c"style".as_ptr().cast_mut(), id(def));
    setstr(
        resolved,
        c"topEdge".as_ptr().cast_mut(),
        c"auto".as_ptr().cast_mut(),
    );
    if num(resolved, c"liteRows".as_ptr().cast_mut()) == 0.0 {
        unset(resolved, c"liteRows".as_ptr().cast_mut());
    }
    if num(resolved, c"liteCols".as_ptr().cast_mut()) == 0.0 {
        unset(resolved, c"liteCols".as_ptr().cast_mut());
    }
    let mut fields: i32 = 0;
    {
        let mut j: i32 = 0;
        'cycle2: while (j < ((size_of::<[Setting; 72]>() / size_of::<Setting>()) as i32)) {
            {
                let key: *mut i8 = (*(&raw mut f as *mut Setting).offset(j as isize)).path;
                if type_ != (-1i32) && strcmp(key, c"offset".as_ptr().cast_mut()) == 0 {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                if (floor_opening as i32) != 0 && strcmp(key, c"roBottom".as_ptr().cast_mut()) == 0
                {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                if defaults {
                    let mut allowed: bool =
                        listed(c"style|width|height|sill".as_ptr().cast_mut(), key);
                    {
                        let mut k: i32 = 0;
                        while (k < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32)) {
                            {
                                let len: usize = strlen(
                                    *(&raw mut dynamic_options as *mut *mut i8).offset(k as isize),
                                );
                                if strncmp(
                                    key,
                                    *(&raw mut dynamic_options as *mut *mut i8).offset(k as isize),
                                    len,
                                ) == 0
                                    && ((*key.offset(len as isize) as i32) == 46
                                        || (*key.offset(len as isize)) == 0)
                                {
                                    allowed = true;
                                }
                            }
                            k += 1;
                        }
                    }
                    if !allowed
                        || ((door as i32) != 0 && strcmp(key, c"sill".as_ptr().cast_mut()) == 0)
                    {
                        {
                            j += 1;
                            continue 'cycle2;
                        }
                    }
                }
                if strncmp(
                    (*(&raw mut f as *mut Setting).offset(j as isize)).path,
                    c"treatments.".as_ptr().cast_mut(),
                    11usize,
                ) == 0
                    && !accepts_treatment(o)
                {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                if strncmp(
                    (*(&raw mut f as *mut Setting).offset(j as isize)).path,
                    c"treatment.".as_ptr().cast_mut(),
                    10usize,
                ) == 0
                    && !defaults
                    && (accepts_treatment(o) as i32) != 0
                    && get(o, c"treatment".as_ptr().cast_mut()).is_null()
                    && (is(
                        get(resolved, c"treatment".as_ptr().cast_mut()),
                        c"kind".as_ptr().cast_mut(),
                        c"none".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                (*(&raw mut f as *mut Setting).offset({
                    let place = &raw mut fields;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *(&raw mut f as *mut Setting).offset(j as isize);
            }
            j += 1;
        }
    }
    let mut caption: [u16; 128] = [0; 128];
    if defaults {
        let mut title: [i8; 128] = [0; 128];
        snprintf(
            &raw mut title as *mut i8,
            size_of::<[i8; 128]>(),
            c"%s Defaults".as_ptr().cast_mut(),
            (*(&raw mut types as *mut OpeningType).offset(type_ as isize)).label,
        );
        wide(
            &raw mut caption as *mut u16,
            ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32),
            &raw mut title as *mut i8,
        );
    }
    let mut ui: Inspector = Inspector {
        title: if (defaults as i32) != 0 {
            (&raw mut caption as *mut u16)
        } else {
            (if (door as i32) != 0 {
                wide_ptr!("Door Specification")
            } else {
                (if (window as i32) != 0 {
                    wide_ptr!("Window Specification")
                } else {
                    wide_ptr!("Opening Specification")
                })
            })
        },
        target: o,
        fields: &raw mut f as *mut Setting,
        count: fields,
        owner: null_mut::<c_void>(),
        initial_page: null_mut::<u16>(),
        defaults: resolved,
        ..zeroed()
    };
    let accepted: bool = inspect_settings(&raw mut ui);
    drop(items);
    if accepted {
        let mut groups: [*mut i8; 5] = [
            c"casing".as_ptr().cast_mut(),
            c"shutters".as_ptr().cast_mut(),
            c"lintel".as_ptr().cast_mut(),
            c"treatment".as_ptr().cast_mut(),
            c"arch".as_ptr().cast_mut(),
        ];
        {
            let mut j: i32 = 0;
            while (j < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let key: *mut i8 = *(&raw mut groups as *mut *mut i8).offset(j as isize);
                    let edited: *mut Json = get(o, key);
                    let initial: *mut Json = get(resolved, key);
                    if !edited.is_null()
                        && !initial.is_null()
                        && (*edited).kind == OBJECT
                        && (*initial).kind == OBJECT
                    {
                        {
                            let mut i: i32 = 0;
                            while i < count(initial) {
                                {
                                    let field0: *mut Json = at(initial, i);
                                    if get(edited, (*field0).key).is_null() {
                                        put(edited, (*field0).key, copy(field0));
                                    }
                                }
                                i += 1;
                            }
                        }
                    }
                }
                j += 1;
            }
        }
    }
    drop(resolved);
    return accepted;
}

#[no_mangle]
pub unsafe extern "C" fn opening_defaults_for(cmd: i32) {
    let mut i: i32 = 0;
    if cmd == 0 {
        i = opening_default();
    } else {
        let style: *mut Json = if cmd >= STYLES && cmd < UNITS_MENU {
            at(
                get(app.lib.data, c"styles".as_ptr().cast_mut()),
                cmd - STYLES,
            )
        } else {
            null_mut::<Json>()
        };
        i = placement_type(cmd, cmd, style, false);
        let other: i32 = placement_type(cmd, cmd, style, true);
        if other != i {
            let rows: *mut Json = node(ARRAY);
            list_row(
                rows,
                (*(&raw mut types as *mut OpeningType).offset(i as isize)).label,
                c"For doors in interior walls.".as_ptr().cast_mut(),
            );
            list_row(
                rows,
                (*(&raw mut types as *mut OpeningType).offset(other as isize)).label,
                c"For doors in exterior walls.".as_ptr().cast_mut(),
            );
            let which: i32 = choose_item(
                null_mut::<c_void>(),
                wide_ptr!("Door Defaults"),
                rows,
                0,
                wide_ptr!("Edit"),
            );
            drop(rows);
            if which < 0 {
                return;
            }
            i = if which != 0 { other } else { i };
        }
    }
    edit_opening_type(i);
}

#[no_mangle]
pub unsafe extern "C" fn opening_defaults_named(key: *mut i8) {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[OpeningType; 17]>() / size_of::<OpeningType>()) as i32)) {
            if strcmp(
                key,
                (*(&raw mut types as *mut OpeningType).offset(i as isize)).key,
            ) == 0
            {
                edit_opening_type(i);
                return;
            }
            i += 1;
        }
    }
}

unsafe fn edit_opening_type(i: i32) {
    if (i < 0 || i >= ((size_of::<[OpeningType; 17]>() / size_of::<OpeningType>()) as i32)) {
        return;
    }
    let s: *mut Json = settings(plan());
    let def: *mut Json = find_id(
        get(app.lib.data, c"styles".as_ptr().cast_mut()),
        (*(&raw mut types as *mut OpeningType).offset(i as isize)).style,
    );
    let temp: *mut Json = node(OBJECT);
    setnum(
        temp,
        c"width".as_ptr().cast_mut(),
        (*(&raw mut types as *mut OpeningType).offset(i as isize)).width,
    );
    setnum(
        temp,
        c"height".as_ptr().cast_mut(),
        (*(&raw mut types as *mut OpeningType).offset(i as isize)).height,
    );
    setnum(
        temp,
        c"sill".as_ptr().cast_mut(),
        (*(&raw mut types as *mut OpeningType).offset(i as isize)).sill,
    );
    setstr(temp, c"style".as_ptr().cast_mut(), id(def));
    merge_fields(temp, stored_type(plan(), i));
    setstr(
        temp,
        c"kind".as_ptr().cast_mut(),
        text(def, c"kind".as_ptr().cast_mut()),
    );
    if i == EXT_DOOR || i == EXT_SLIDER {
        setstr(
            temp,
            c"location".as_ptr().cast_mut(),
            c"exterior".as_ptr().cast_mut(),
        );
    }
    if configure_opening(temp, null_mut::<Json>(), i) {
        unset(temp, c"kind".as_ptr().cast_mut());
        unset(temp, c"location".as_ptr().cast_mut());
        put(
            ensure(s, c"openingDefaults".as_ptr().cast_mut(), OBJECT),
            (*(&raw mut types as *mut OpeningType).offset(i as isize)).key,
            temp,
        );
        changed(true);
    } else {
        drop(temp);
    }
}

#[no_mangle]
pub unsafe extern "C" fn opening_specification(o: *mut Json) -> bool {
    if !o.is_null() && find_id(get(plan(), c"openings".as_ptr().cast_mut()), id(o)) != o {
        return false;
    }
    if o.is_null() {
        opening_defaults_for(0);
        return true;
    }
    let w: *mut Json = host(plan(), o);
    let draft: *mut Json = copy(o);
    if w.is_null() {
        drop(draft);
        return true;
    }
    let mut apply: bool = false;
    let parts: *mut Json = property(draft, c"mulled.components".as_ptr().cast_mut());
    if count(parts) > 1 {
        let rows: *mut Json = node(ARRAY);
        let styles: *mut Json = get(app.lib.data, c"styles".as_ptr().cast_mut());
        list_row(
            rows,
            c"Unit position".as_ptr().cast_mut(),
            c"Move the entire unit along its wall.".as_ptr().cast_mut(),
        );
        {
            let mut i: i32 = 0;
            while i < count(parts) {
                {
                    let part: *mut Json = at(parts, i);
                    list_row(
                        rows,
                        text(
                            find_id(styles, text(part, c"style".as_ptr().cast_mut())),
                            c"label".as_ptr().cast_mut(),
                        ),
                        c"Edit this component and refit the surrounding unit."
                            .as_ptr()
                            .cast_mut(),
                    );
                }
                i += 1;
            }
        }
        let n: i32 = (if (visiting_specs() as i32) != 0 {
            0
        } else {
            choose_item(
                null_mut::<c_void>(),
                wide_ptr!("Mulled Unit"),
                rows,
                0,
                wide_ptr!("Edit"),
            )
        });
        drop(rows);
        if n == 0 {
            let mut f: [Setting; 1] = [Setting {
                page: wide_ptr!("Placement"),
                path: c"offset".as_ptr().cast_mut(),
                label: wide_ptr!("Center from wall start"),
                type_: DISTANCE,
                initial: 0.0f64,
                min: 0.0f64,
                max: length(vec(w)),
                ..zeroed()
            }];
            let mut ui: Inspector = Inspector {
                title: wide_ptr!("Mulled Unit"),
                target: draft,
                fields: &raw mut f as *mut Setting,
                count: 1,
                ..zeroed()
            };
            apply = inspect_settings(&raw mut ui);
        } else if n > 0 {
            apply = configure_opening(at(parts, n - 1), w, -2i32);
            if apply {
                layout_unit(draft);
            }
        }
    } else {
        apply = configure_opening(draft, w, -1i32);
    }
    if apply {
        let mut lo: f64 = 0.0;
        let mut hi: f64 = 0.0;
        wall_stretch(
            plan(),
            w,
            num(o, c"offset".as_ptr().cast_mut()),
            &raw mut lo,
            &raw mut hi,
        );
        let width: f64 = num(draft, c"width".as_ptr().cast_mut());
        let height: f64 = num(draft, c"height".as_ptr().cast_mut());
        let sill: f64 = num(draft, c"sill".as_ptr().cast_mut());
        let mut fit: bool = clamp_opening(w, draft, lo, hi);
        if (visiting_specs() as i32) != 0
            && (fabs(width - num(draft, c"width".as_ptr().cast_mut())) > 0.001f64
                || fabs(height - num(draft, c"height".as_ptr().cast_mut())) > 0.001f64
                || fabs(sill - num(draft, c"sill".as_ptr().cast_mut())) > 0.001f64)
        {
            fit = false;
        }
        fit = (fit as i32) != 0
            && (place_opening(plan(), w, draft, num(draft, c"offset".as_ptr().cast_mut())) as i32)
                != 0;
        if fit {
            let old: *mut Json = get(o, c"treatments".as_ptr().cast_mut());
            let next: *mut Json = get(draft, c"treatments".as_ptr().cast_mut());
            if (!next.is_null()
                && !old.is_null()
                && !(strcmp(
                    text(old, c"blinds".as_ptr().cast_mut()),
                    text(next, c"blinds".as_ptr().cast_mut()),
                ) == 0)
                && fabs(
                    number(old, c"lowered".as_ptr().cast_mut(), -1i32 as f64)
                        - number(next, c"lowered".as_ptr().cast_mut(), -1i32 as f64),
                ) < 1e-06f64)
            {
                unset(next, c"lowered".as_ptr().cast_mut());
            }
            if !next.is_null()
                && ((*text(next, c"blinds".as_ptr().cast_mut())) == 0
                    || (is(
                        next,
                        c"blinds".as_ptr().cast_mut(),
                        c"none".as_ptr().cast_mut(),
                    ) as i32)
                        != 0)
                && ((*text(next, c"curtains".as_ptr().cast_mut())) == 0
                    || (is(
                        next,
                        c"curtains".as_ptr().cast_mut(),
                        c"none".as_ptr().cast_mut(),
                    ) as i32)
                        != 0)
            {
                unset(draft, c"treatments".as_ptr().cast_mut());
            }
            unset(o, c"treatments".as_ptr().cast_mut());
            merge_fields(o, draft);
        }
        changed(fit);
    }
    drop(draft);
    return true;
}
