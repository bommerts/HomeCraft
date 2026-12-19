use crate::*;
use std::ffi::CStr;
/* The document stores a mulled unit as one cut in the wall. Material keys
continue to address each of its components independently. */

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

#[derive(Copy, Clone)]
struct OpeningType {
    pub key: &'static CStr,
    pub label: &'static CStr,
    pub style: &'static CStr,
    pub families: &'static CStr,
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
const OPENING_TYPES: &[OpeningType; 17] = &[
    OpeningType {
        key: c"door-interior",
        label: c"Interior Door",
        style: c"hinged",
        families: c"hinged|double",
        width: 32.0f64,
        height: 80.0f64,
        sill: 0.0f64,
    },
    OpeningType {
        key: c"door-exterior",
        label: c"Exterior Door",
        style: c"door-half-lite",
        families: c"hinged|double|entry",
        width: 36.0f64,
        height: 80.0f64,
        sill: 0.0f64,
    },
    OpeningType {
        key: c"doorway",
        label: c"Doorway",
        style: c"cased-opening",
        families: c"cased|wrapped",
        width: 36.0f64,
        height: 80.0f64,
        sill: 0.0f64,
    },
    OpeningType {
        key: c"sliding-interior",
        label: c"Interior Sliding Door",
        style: c"door-bypass",
        families: c"bypass|sliding",
        width: 60.0f64,
        height: 80.0f64,
        sill: 0.0f64,
    },
    OpeningType {
        key: c"sliding-exterior",
        label: c"Exterior Sliding Door",
        style: c"door-sliding-2",
        families: c"sliding|bypass",
        width: 72.0f64,
        height: 80.0f64,
        sill: 0.0f64,
    },
    OpeningType {
        key: c"pocket",
        label: c"Pocket Door",
        style: c"door-pocket",
        families: c"pocket",
        width: 32.0f64,
        height: 80.0f64,
        sill: 0.0f64,
    },
    OpeningType {
        key: c"bifold",
        label: c"Bifold Door",
        style: c"door-bifold-2",
        families: c"bifold",
        width: 30.0f64,
        height: 80.0f64,
        sill: 0.0f64,
    },
    OpeningType {
        key: c"garage",
        label: c"Garage Door",
        style: c"door-garage-16",
        families: c"garage",
        width: 192.0f64,
        height: 84.0f64,
        sill: 0.0f64,
    },
    OpeningType {
        key: c"fixed",
        label: c"Fixed Door",
        style: c"door-fixed",
        families: c"fixed-door",
        width: 14.0f64,
        height: 80.0f64,
        sill: 0.0f64,
    },
    OpeningType {
        key: c"barn",
        label: c"Barn Door",
        style: c"door-barn",
        families: c"barn",
        width: 36.0f64,
        height: 84.0f64,
        sill: 0.0f64,
    },
    OpeningType {
        key: c"shower",
        label: c"Shower Door",
        style: c"door-shower",
        families: c"shower",
        width: 30.0f64,
        height: 76.0f64,
        sill: 0.0f64,
    },
    OpeningType {
        key: c"window",
        label: c"Window",
        style: c"double-hung",
        families:
            c"double-hung|single-hung|win-fixed|casement|awning|hopper|win-sliding|shaped|garden",
        width: 36.0f64,
        height: 48.0f64,
        sill: 32.0f64,
    },
    OpeningType {
        key: c"pass-through",
        label: c"Pass-Through",
        style: c"opening-pass-through",
        families: c"pass-through",
        width: 48.0f64,
        height: 40.0f64,
        sill: 36.0f64,
    },
    OpeningType {
        key: c"niche",
        label: c"Wall Niche",
        style: c"window-niche",
        families: c"niche",
        width: 24.0f64,
        height: 36.0f64,
        sill: 40.0f64,
    },
    OpeningType {
        key: c"bay",
        label: c"Bay Window",
        style: c"window-bay",
        families: c"bay",
        width: 72.0f64,
        height: 54.0f64,
        sill: 20.0f64,
    },
    OpeningType {
        key: c"box",
        label: c"Box Window",
        style: c"window-box",
        families: c"box",
        width: 50.0f64,
        height: 48.0f64,
        sill: 24.0f64,
    },
    OpeningType {
        key: c"bow",
        label: c"Bow Window",
        style: c"window-bow",
        families: c"bow",
        width: 96.0f64,
        height: 54.0f64,
        sill: 20.0f64,
    },
];
fn family_type(style: PlanRef<'_>, exterior: bool) -> i32 {
    let family = style.text(c"family");
    match family.to_bytes() {
        b"hinged" | b"double" | b"entry" => {
            if exterior {
                EXT_DOOR
            } else {
                INT_DOOR
            }
        }
        b"sliding" | b"bypass" => {
            if exterior {
                EXT_SLIDER
            } else {
                INT_SLIDER
            }
        }
        _ => OPENING_TYPES
            .iter()
            .position(|ty| choice_listed(ty.families, family))
            .map_or(WIN_TYPE, |index| index as i32),
    }
}

fn stored_type(plan: PlanRef<'_>, index: i32) -> PlanRef<'_> {
    let Some(ty) = OPENING_TYPES.get(index as usize) else {
        return PlanRef::empty();
    };
    plan.settings().field(c"openingDefaults").field(ty.key)
}

unsafe fn check_choices(o: *mut Json, key: *mut i8, values: *mut i8) {
    if !get(o, key).is_null()
        && !choice_listed(CStr::from_ptr(values), CStr::from_ptr(text(o, key)))
    {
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
    const ranges: &[OpeningsRecord119; 21] = &[
        OpeningsRecord119 {
            name: c"openAngle".as_ptr().cast_mut(),
            lo: 0.0f64,
            hi: 180.0f64,
            integer: false,
        },
        OpeningsRecord119 {
            name: c"openPct".as_ptr().cast_mut(),
            lo: 0.0f64,
            hi: 100.0f64,
            integer: false,
        },
        OpeningsRecord119 {
            name: c"bayDepth".as_ptr().cast_mut(),
            lo: 4.0f64,
            hi: 48.0f64,
            integer: false,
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
            integer: false,
        },
        OpeningsRecord119 {
            name: c"nicheDepth".as_ptr().cast_mut(),
            lo: 1.0f64,
            hi: 24.0f64,
            integer: false,
        },
        OpeningsRecord119 {
            name: c"thickness".as_ptr().cast_mut(),
            lo: 0.25f64,
            hi: 4.0f64,
            integer: false,
        },
        OpeningsRecord119 {
            name: c"undercut".as_ptr().cast_mut(),
            lo: 0.0f64,
            hi: 12.0f64,
            integer: false,
        },
        OpeningsRecord119 {
            name: c"uFactor".as_ptr().cast_mut(),
            lo: 0.0f64,
            hi: 2.0f64,
            integer: false,
        },
        OpeningsRecord119 {
            name: c"shgc".as_ptr().cast_mut(),
            lo: 0.0f64,
            hi: 1.0f64,
            integer: false,
        },
        OpeningsRecord119 {
            name: c"frameWidth".as_ptr().cast_mut(),
            lo: 0.5f64,
            hi: 6.0f64,
            integer: false,
        },
        OpeningsRecord119 {
            name: c"sashWidth".as_ptr().cast_mut(),
            lo: 0.5f64,
            hi: 6.0f64,
            integer: false,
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
            integer: false,
        },
        OpeningsRecord119 {
            name: c"bottomSash".as_ptr().cast_mut(),
            lo: 20.0f64,
            hi: 80.0f64,
            integer: false,
        },
        OpeningsRecord119 {
            name: c"roSide".as_ptr().cast_mut(),
            lo: 0.0f64,
            hi: 12.0f64,
            integer: false,
        },
        OpeningsRecord119 {
            name: c"roTop".as_ptr().cast_mut(),
            lo: 0.0f64,
            hi: 12.0f64,
            integer: false,
        },
        OpeningsRecord119 {
            name: c"roBottom".as_ptr().cast_mut(),
            lo: 0.0f64,
            hi: 12.0f64,
            integer: false,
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
    ];
    {
        let mut i: i32 = 0;
        'cycle1: while (i
            < ((size_of::<[OpeningsRecord119; 21]>() / size_of::<OpeningsRecord119>()) as i32))
        {
            {
                let key: *mut i8 = ranges[i as usize].name;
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
                    let mut z: f64 =
                        clamp((*v0).number, ranges[i as usize].lo, ranges[i as usize].hi);
                    if ranges[i as usize].integer {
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
                let v0: *mut Json = get(o, bool_keys[i as usize]);
                if !v0.is_null() && (*v0).kind != J_BOOL {
                    unset(o, bool_keys[i as usize]);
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
                let v0: *mut Json = get(o, groups[i as usize]);
                if !v0.is_null() && (*v0).kind != OBJECT {
                    unset(o, groups[i as usize]);
                }
            }
            i += 1;
        }
    }
    let arch: *mut Json = get(o, c"arch".as_ptr().cast_mut());
    if !arch.is_null()
        && !choice_listed(
            c"none|round|elliptical|segment|gothic|tudor",
            PlanRef::from_raw(arch).text(c"type"),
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
                let entry = PlanRef::from_raw(d);
                let known = entry
                    .key()
                    .is_some_and(|key| OPENING_TYPES.iter().any(|ty| ty.key == key));
                if !known || entry.kind() != OBJECT {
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
                                        slots[j as usize],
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
                                if !choice_listed(
                                    c"door|window|opening",
                                    PlanRef::from_raw(part).text(c"kind"),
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

const DYNAMIC_OPTIONS: [&CStr; 40] = [
    c"casing",
    c"sillTrim",
    c"lites",
    c"glass",
    c"hardware",
    c"openAngle",
    c"openPct",
    c"showOpen2d",
    c"showOpen3d",
    c"thickness",
    c"undercut",
    c"doorPanels",
    c"swingBoth",
    c"pairSwing",
    c"swingFromCenter",
    c"opaqueGlass",
    c"topEdge",
    c"lintel",
    c"shutters",
    c"treatment",
    c"frameWidth",
    c"sashWidth",
    c"liteCols",
    c"liteRows",
    c"muntinWidth",
    c"topSashOnly",
    c"bottomSash",
    c"tempered",
    c"egress",
    c"fireDoor",
    c"uFactor",
    c"shgc",
    c"bayDepth",
    c"bowSections",
    c"bayAngle",
    c"bayCenter",
    c"baySides",
    c"bayLabel",
    c"nicheDepth",
    c"garageWindows",
];
/// Merge style, plan defaults and object overrides in file order. The result
/// has its own storage, including all nested material and hardware options.
pub(crate) fn resolved_opening(
    settings: PlanRef<'_>,
    style: PlanRef<'_>,
    item: PlanRef<'_>,
) -> json::Owned {
    let index = family_type(style, item.is(c"location", c"exterior"));
    let key = OPENING_TYPES[index as usize].key;
    let stored = settings.field(c"openingDefaults").field(key);
    let mut result = style
        .field(c"resolved")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    let mut row = result.edit();
    let family = style.text(c"family");
    let width = item.num(c"width");
    let height = item.num(c"height");
    row.set_text(c"family", family);
    row.set_text(c"key", key);
    for key in DYNAMIC_OPTIONS {
        let source = if item.has(key) {
            item.field(key)
        } else {
            stored.field(key)
        };
        if source.kind() == OBJECT {
            row.ensure_object(key).merge_from(source);
        } else {
            row.copy_value(key, source);
        }
    }
    if row.view().field(c"topEdge").kind() == STRING {
        let edge = row.view().text(c"topEdge");
        let visible = edge == c"show" || (edge == c"auto" && item.is(c"kind", c"opening"));
        row.set_flag(c"topEdge", visible);
    }
    let double = row.view().is(c"doorPanels", c"double");
    let single = row.view().is(c"doorPanels", c"single");
    let pair = family == c"double"
        || (choice_listed(c"hinged|pocket", family) && (double || width >= 48.));
    row.set_flag(c"pair", pair && !single);
    if family == c"bifold" {
        let four = !single && (double || style.num(c"panels") == 4. || width > 36.);
        row.set_number(c"bifoldPanels", if four { 4. } else { 2. });
    }
    let arch = item.field(c"arch");
    if !arch.text(c"type").is_empty() {
        row.set_text(c"arch", arch.text(c"type"));
    }
    let shape = row.view().text(c"arch");
    let fallback = match shape.to_bytes() {
        b"segment" => 8f64.min(width / 4.),
        b"gothic" => width * 0.75,
        b"tudor" => width / 4.,
        _ => width / 3.,
    };
    let mut rise = arch.number(c"rise", style.number(c"archRise", fallback));
    if shape == c"round" {
        rise = width / 2.;
    }
    if shape == c"segment" {
        rise = rise.min(width / 2.);
    }
    if shape==c"none"||shape.is_empty()||!choice_listed(c"hinged|double|entry|fixed-door|win-fixed|single-hung|double-hung|casement|awning|cased|wrapped|pass-through|niche",family){rise=0.;}
    rise = rise.min(height - 1.);
    if rise <= 0.25 {
        row.set_text(c"arch", c"none");
        rise = 0.;
    }
    row.set_number(c"rise", rise);
    row.set_number(c"spring", height - rise);
    result
}

/// # Safety
/// The plan, style and opening are null or readable. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn resolve_opening(
    p: *mut Json,
    style: *mut Json,
    o: *mut Json,
) -> *mut Json {
    unsafe {
        resolved_opening(
            PlanRef::from_raw(p).settings(),
            PlanRef::from_raw(style),
            PlanRef::from_raw(o),
        )
    }
    .into_raw()
}

#[derive(Clone, Copy)]
pub(crate) struct OpeningRules<'a> {
    library: PlanRef<'a>,
    settings: PlanRef<'a>,
}

impl<'a> OpeningRules<'a> {
    pub(crate) fn new(library: PlanRef<'a>, drawing: PlanRef<'a>) -> Self {
        Self {
            library,
            settings: drawing.settings(),
        }
    }

    fn style(self, item: PlanRef<'_>) -> PlanRef<'a> {
        catalog_definition(self.library, item)
    }

    pub(crate) fn details(self, item: PlanRef<'_>) -> json::Owned {
        resolved_opening(self.settings, self.style(item), item)
    }

    pub(crate) fn operable(self, item: PlanRef<'_>, three: bool) -> bool {
        if item.has(c"mulled") {
            return item
                .property(c"mulled.components")
                .children()
                .any(|part| self.operable(part, three));
        }
        let style = self.style(item);
        let family = style.text(c"family");
        if item.is(c"kind", c"door") {
            return family != c"fixed-door";
        }
        if matches!(family.to_bytes(), b"bay" | b"box" | b"bow") {
            let details = resolved_opening(self.settings, style, item);
            let d = details.view();
            let center_only =
                family == c"bow" && item.number(c"bowSections", d.number(c"bowSections", 5.)) < 3.;
            return [c"bayCenter", c"baySides"]
                .into_iter()
                .take(if center_only { 1 } else { 2 })
                .any(|key| {
                    let unit = if item.has(key) {
                        item.text(key)
                    } else {
                        d.text(key)
                    };
                    if three {
                        !unit.is_empty() && unit != c"fixed"
                    } else {
                        unit == c"casement"
                    }
                });
        }
        matches!(
            family.to_bytes(),
            b"casement" | b"awning" | b"hopper" | b"win-sliding"
        ) || three && matches!(family.to_bytes(), b"single-hung" | b"double-hung")
    }

    fn open_leaf(self, mut part: PlanEdit<'_>) {
        let details = self.details(part.view());
        let d = details.view();
        let family = d.text(c"family");
        let swings = choice_listed(
            c"hinged|double|entry|shower|bifold|casement|awning|hopper",
            family,
        );
        let bay = choice_listed(c"bay|box|bow", family);
        if (swings || bay) && d.num(c"openAngle") == 0. {
            let small = choice_listed(c"bifold|awning|hopper", family) || bay;
            part.set_number(c"openAngle", if small { 30. } else { 90. });
        }
        if !swings && d.num(c"openPct") == 0. {
            part.set_number(c"openPct", 50.);
        }
    }

    fn set_open(self, mut item: PlanEdit<'_>, three: bool, open: bool) {
        item.set_flag(if three { c"showOpen3d" } else { c"showOpen2d" }, open);
        if !open {
            return;
        }
        if item.view().property(c"mulled.components").count() == 0 {
            self.open_leaf(item);
            return;
        }
        let mut parts = item.into_field(c"mulled").into_field(c"components");
        for i in 0..parts.view().count() {
            let part = parts.at(i);
            if self.operable(part.view(), three) {
                self.open_leaf(part);
            }
        }
    }
}

fn allowed_default(key: &CStr) -> bool {
    let field = key
        .to_bytes()
        .split(|&b| b == b'.')
        .next()
        .unwrap_or_default();
    choice_listed(c"style|width|height|sill", key)
        || DYNAMIC_OPTIONS.iter().any(|name| name.to_bytes() == field)
}

/* Return only constants or pointers owned by the plan or library. */

fn opening_slot(slot: &CStr) -> Option<(i32, &CStr)> {
    let tail = slot.to_bytes_with_nul().strip_prefix(b"c")?;
    let colon = tail.iter().position(|&b| b == b':')?;
    if colon == 0 {
        return None;
    }
    // The file format allows at most 200 parts. Check as we go, including
    // for arbitrarily long decimal inputs and leading zeroes.
    let mut index = 0;
    for &digit in &tail[..colon] {
        if !digit.is_ascii_digit() {
            return None;
        }
        index = index * 10 + i32::from(digit - b'0');
        if index >= 200 {
            return None;
        }
    }
    Some((index, CStr::from_bytes_with_nul(&tail[colon + 1..]).ok()?))
}

fn opening_trim(
    style: PlanRef<'_>,
    item: PlanRef<'_>,
    plan: PlanRef<'_>,
    slot: &CStr,
) -> &'static CStr {
    let kind = family_type(style, item.is(c"location", c"exterior"));
    let defaults = stored_type(plan, kind);
    let selected = [item, defaults, style.field(c"resolved")]
        .into_iter()
        .find(|source| !source.field(slot).is_null())
        .map_or(c"", |source| source.text(slot));
    if slot == c"glass" {
        let source = if item.field(c"opaqueGlass").is_null() {
            defaults
        } else {
            item
        };
        return match selected.to_bytes() {
            _ if source.is(c"opaqueGlass", c"opaque") => c"glass-opaque",
            b"frosted" => c"glass-frosted",
            b"tinted" => c"glass-tinted",
            _ => c"glass-clear",
        };
    }
    match selected.to_bytes() {
        b"black" => c"metal-black",
        b"brass" => c"metal-brass",
        b"chrome" => c"metal-chrome",
        b"bronze" => c"metal-bronze",
        b"stainless" => c"metal-stainless",
        b"galvanized" => c"metal-galvanized",
        _ => c"metal-brushed",
    }
}

impl<'a> SurfaceLookup<'a> {
    pub(crate) fn opening(self, owner: PlanRef<'a>, slot: &CStr) -> &'a CStr {
        let unit = owner.field(c"mulled");
        let (item, slot) =
            if let Some((index, part)) = opening_slot(slot).filter(|_| !unit.is_null()) {
                (unit.field(c"components").at(index), part)
            } else {
                (owner, slot)
            };
        let style = catalog_definition(self.library, item);
        let material = style.field(c"mats").text(slot);
        let window = item.is(c"kind", c"window")
            && !matches!(style.text(c"family").to_bytes(), b"pass-through" | b"niche");
        let base = match slot.to_bytes() {
            _ if !material.is_empty() => material,
            b"leaf" if item.is(c"kind", c"door") => c"door-white",
            b"leaf" => c"window-frame-white",
            b"frame" if window => c"window-frame-white",
            b"frame" | b"casing" | b"skirt" => c"trim-white",
            b"lining" => c"paint-white",
            b"shutter" => c"shutter-paint",
            b"roof" => c"roof-shingle-charcoal",
            b"glass" | b"hardware" => opening_trim(style, item, self.plan, slot),
            _ => return c"",
        };
        // Older plans key a component's overrides by the original material.
        let old = self.override_for(item, base);
        if old.is_empty() {
            base
        } else {
            old
        }
    }
}

/// # Safety
/// The trees are live and slot is null or terminated. The result borrows
/// from the plan or library, never from the input slot.
#[no_mangle]
pub unsafe extern "C" fn opening_material(
    lib: Library,
    p: *mut Json,
    o: *mut Json,
    slot: *mut i8,
) -> *mut i8 {
    if slot.is_null() {
        return c"".as_ptr().cast_mut();
    }
    // SAFETY: no edits or callbacks occur during this lookup.
    unsafe { SurfaceLookup::read(lib, p).opening(PlanRef::from_raw(o), CStr::from_ptr(slot)) }
        .as_ptr()
        .cast_mut()
}

#[test]
fn opening_component_names_have_checked_indices() {
    assert_eq!(opening_slot(c"c0:frame"), Some((0, c"frame")));
    assert_eq!(
        opening_slot(c"c000199:paint:red"),
        Some((199, c"paint:red"))
    );
    for invalid in [
        c"",
        c"c",
        c"c:frame",
        c"c+1:frame",
        c"c1a:glass",
        c"c2",
        c"c200:frame",
        c"c123456789012345678901234567890:glass",
    ] {
        assert_eq!(opening_slot(invalid), None);
    }
}

/// # Safety
/// The current plan, catalog and item are readable. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn opening_details(o: *mut Json) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    unsafe {
        OpeningRules::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
        .details(PlanRef::from_raw(o))
    }
    .into_raw()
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
    let w: *mut Json = host(plan(), app().sel.get());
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
                    list[i as usize] = value;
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
    crt_sort(&mut list[..n as usize], |&a, &b| {
        compare_measure(
            PlanRef::from_raw(a).num(c"offset"),
            PlanRef::from_raw(b).num(c"offset"),
        )
    });
    {
        let mut i: i32 = 1;
        while i < n {
            {
                let gap: f64 = num(list[i as usize], c"offset".as_ptr().cast_mut())
                    - num(list[(i - 1) as usize], c"offset".as_ptr().cast_mut())
                    - 0.5f64
                        * (num(list[i as usize], c"width".as_ptr().cast_mut())
                            + num(list[(i - 1) as usize], c"width".as_ptr().cast_mut()));
                if gap > 24.000001f64 || gap < (-0.001f64) {
                    return null_mut::<Json>();
                }
            }
            i += 1;
        }
    }
    let first: *mut Json = list[0];
    let last: *mut Json = list[(n - 1) as usize];
    let start: f64 = num(first, c"offset".as_ptr().cast_mut())
        - num(first, c"width".as_ptr().cast_mut()) * 0.5f64;
    let end: f64 =
        num(last, c"offset".as_ptr().cast_mut()) + num(last, c"width".as_ptr().cast_mut()) * 0.5f64;
    let mut center: f64 = (start + end) * 0.5f64;
    let (lo, hi) = opening_range(PlanRef::from_raw(plan()), PlanRef::from_raw(w), center);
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
                let part: *mut Json = push(components, copy(list[i as usize]));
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
                        unset(part, skip[k as usize]);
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
                move_finish(mats, id(list[i as usize]), &raw mut key as *mut i8);
            }
            i += 1;
        }
    }
    select_one(null_mut::<Json>());
    {
        let mut i: i32 = 1;
        while i < n {
            erase(plan(), list[i as usize]);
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
    let o: *mut Json = app().sel.get();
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

#[derive(Debug, PartialEq)]
pub(crate) struct OpeningSides {
    pub(crate) rooms: [i32; 2],
    pub(crate) exterior: bool,
    pub(crate) direction: i32,
}

impl OpeningSides {
    pub(crate) fn exterior_for(&self, opening: PlanRef<'_>) -> bool {
        match opening.text(c"location").to_bytes() {
            b"" => self.exterior,
            b"exterior" => true,
            _ => false,
        }
    }
}

pub(crate) fn opening_facing<'a>(
    faces: FaceView<'_>,
    w: PlanRef<'_>,
    o: PlanRef<'_>,
    kind: impl Fn(usize) -> &'a CStr,
) -> OpeningSides {
    let mid = w.along(o.num(c"offset"));
    let d = mul(perp(unit(w.direction())), w.num(c"thickness") * 0.5 + 4.0);
    let rooms = [faces.room_at(add(mid, d)), faces.room_at(sub(mid, d))];
    let [left, right] = rooms.map(|i| {
        let Ok(i) = usize::try_from(i) else { return 0 };
        if choice_listed(c"interior|attic|open-below", kind(i)) {
            2
        } else {
            1
        }
    });
    let exterior = if left == 0 && right == 0 && faces.room(0).is_none() {
        w.is(c"typeAuto", c"exterior")
            || (!w.is(c"typeAuto", c"interior") && w.num(c"thickness") > 5.0)
    } else {
        left != right
    };
    let direction = if left != right {
        if left < right {
            1
        } else {
            -1
        }
    } else if o.is(c"kind", c"door") && !o.flag(c"swingRight") {
        -1
    } else {
        1
    };
    OpeningSides {
        rooms,
        exterior,
        direction: if o.flag(c"reverseSides") {
            -direction
        } else {
            direction
        },
    }
}

/// # Safety
/// All input nodes, including room tags in the detected graph, must be
/// live and readable throughout this call.
pub(crate) unsafe fn read_opening_sides(
    lib: Library,
    p: *mut Json,
    f: *mut Faces,
    w: *mut Json,
    o: *mut Json,
) -> OpeningSides {
    let graph = FaceView::from_raw(f);
    opening_facing(graph, PlanRef::from_raw(w), PlanRef::from_raw(o), |i| {
        let tag = graph.room(i as i32).map_or(null_mut(), |r| r.tag);
        CStr::from_ptr(room_kind(lib, p, tag))
    })
}

/// # Safety
/// The plan, walls, openings, catalog and room graph must be readable.
/// A non-null sides buffer must accept two indices and exterior one bool.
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
    let result = read_opening_sides(lib, p, faces, w, o);
    if !sides.is_null() {
        sides.cast::<[i32; 2]>().write(result.rooms);
    }
    if !exterior.is_null() {
        exterior.write(result.exterior);
    }
    result.direction
}

#[cfg(test)]
mod facing_tests {
    use super::*;

    #[test]
    fn resolved_details_keep_nested_defaults_and_private_overrides() {
        let style=json::Owned::from_bytes(br#"{"family":"hinged","resolved":{"casing":{"width":2,"style":"flat"},"topEdge":"auto","arch":"segment"}}"#).unwrap();
        let settings = json::Owned::from_bytes(
            br#"{"openingDefaults":{"door-interior":{"casing":{"width":3},"openAngle":72}}}"#,
        )
        .unwrap();
        let item = json::Owned::from_bytes(
            br#"{"kind":"door","width":60,"height":84,"casing":{"width":4},"arch":{"rise":120}}"#,
        )
        .unwrap();
        let before = item.view().stamp(0);
        let mut details = resolved_opening(settings.view(), style.view(), item.view());
        let r = details.view();
        assert_eq!(r.num(c"openAngle"), 72.);
        assert_eq!(r.num(c"rise"), 30.);
        assert_eq!(r.num(c"spring"), 54.);
        assert!(r.flag(c"pair") && !r.flag(c"topEdge"));
        assert!(r.field(c"casing").is(c"style", c"flat"));
        assert_eq!(r.field(c"casing").num(c"width"), 4.);
        details.edit().field(c"casing").set_number(c"width", 9.);
        assert_eq!(item.view().stamp(0), before);
        assert_eq!(style.view().property(c"resolved.casing").num(c"width"), 2.);
        assert!(allowed_default(c"casing.width"));
        assert!(!allowed_default(c"casingOther"));
        assert!(!allowed_default(c"hingeAtB"));
    }

    #[test]
    fn joined_windows_only_open_the_parts_that_move() {
        let library=json::Owned::from_bytes(br#"{"styles":[{"id":"fixed","kind":"window","family":"win-fixed"},{"id":"vent","kind":"window","family":"awning"}]}"#).unwrap();
        let mut plan=json::Owned::from_bytes(br#"{"settings":{},"openings":[{"wallId":"w","mulled":{"components":[{"kind":"window","style":"fixed"},{"kind":"window","style":"vent"}]}}]}"#).unwrap();
        let old = plan.view().duplicate().unwrap();
        let selected = |p: &json::Owned| p.view().field(c"openings").at(0).as_ptr().cast_mut();
        let retired = selected(&old);
        assert!(!set_selected_openings(
            library.view(),
            plan.edit(),
            [retired, null_mut()],
            false,
            true
        ));
        let live = selected(&plan);
        assert!(set_selected_openings(
            library.view(),
            plan.edit(),
            [live],
            false,
            true
        ));
        let row = plan.view().field(c"openings").at(0);
        assert!(row.flag(c"showOpen2d"));
        let parts = row.property(c"mulled.components");
        assert!(!parts.at(0).has(c"openAngle"));
        assert_eq!(parts.at(1).num(c"openAngle"), 30.);
        assert!(set_selected_openings(
            library.view(),
            plan.edit(),
            [live],
            false,
            false
        ));
        assert!(!plan.view().field(c"openings").at(0).flag(c"showOpen2d"));
    }

    #[test]
    fn door_swings_reject_degenerate_widths_and_respect_pairs() {
        let library =
            json::Owned::from_bytes(br#"{"styles":[{"id":"s","family":"hinged","kind":"door"}]}"#)
                .unwrap();
        let rules = OpeningRules::new(library.view(), PlanRef::empty());
        let wall =
            json::Owned::from_bytes(br#"{"a":{"x":0,"y":0},"b":{"x":120,"y":0},"thickness":6}"#)
                .unwrap();
        let mut door = json::Owned::from_bytes(
            br#"{"style":"s","kind":"door","hingeAtB":true,"offset":60,"width":1.5,"height":84}"#,
        )
        .unwrap();
        assert!(DoorSwing::grip(rules, door.view(), wall.view()).is_none());
        let swing = DoorSwing::read(rules, door.view(), wall.view()).unwrap();
        assert!(!swing.drag(door.edit(), v(15., -6.)));
        door.edit().set_number(c"width", 60.);
        let swing = DoorSwing::read(rules, door.view(), wall.view()).unwrap();
        assert!(swing.drag(door.edit(), v(15., -6.)));
        assert!(door.view().flag(c"hingeAtB"));
        assert!(door.view().flag(c"showOpen2d"));
        assert!(door.view().flag(c"swingRight"));
        assert_eq!(door.view().num(c"openAngle"), 90.);
    }

    #[test]
    fn door_swing_and_explicit_location_are_separate_from_physical_sides() {
        let p = json::Owned::from_bytes(br#"{"walls":[{"levelId":"l","thickness":6}]}"#).unwrap();
        let w = p.view().field(c"walls").at(0);
        let graph = DetectedFaces::new(p.view(), c"l");
        let mut door =
            json::Owned::from_bytes(br#"{"kind":"door","location":"interior"}"#).unwrap();
        let facing = |o: &json::Owned| {
            opening_facing(FaceView::detected(&graph), w, o.view(), |_| unreachable!())
        };
        let first = facing(&door);
        assert_eq!(
            first,
            OpeningSides {
                rooms: [-1, -1],
                exterior: true,
                direction: -1
            }
        );
        assert!(!first.exterior_for(door.view()));
        door.edit().set_flag(c"reverseSides", true);
        assert_eq!(facing(&door).direction, 1);
        door.edit().set_flag(c"swingRight", true);
        assert_eq!(facing(&door).direction, -1);
        door.edit().unset(c"location");
        assert!(first.exterior_for(door.view()));
    }

    #[test]
    fn ranking_rooms_does_not_exchange_their_geometric_indices() {
        let p = json::Owned::from_bytes(
            br#"{"walls":[
            {"levelId":"l","a":{"x":0,"y":50},"b":{"x":100,"y":50},"thickness":6},
            {"levelId":"l","a":{"x":0,"y":0},"b":{"x":100,"y":0}},
            {"levelId":"l","a":{"x":100,"y":0},"b":{"x":100,"y":100}},
            {"levelId":"l","a":{"x":100,"y":100},"b":{"x":0,"y":100}},
            {"levelId":"l","a":{"x":0,"y":100},"b":{"x":0,"y":0}}]}"#,
        )
        .unwrap();
        let w = p.view().field(c"walls").at(0);
        let o = json::Owned::from_bytes(br#"{"kind":"window","offset":40}"#).unwrap();
        let graph = DetectedFaces::new(p.view(), c"l");
        let face = FaceView::detected(&graph);
        let normal = opening_facing(face, w, o.view(), |_| c"interior");
        assert!(!normal.exterior);
        assert_eq!(normal.direction, 1);
        let [left, right] = normal.rooms;
        assert!(left >= 0 && right >= 0 && left != right);
        let exposed = opening_facing(face, w, o.view(), |i| {
            if i as i32 == left {
                c"attic"
            } else {
                c"exterior"
            }
        });
        assert_eq!(
            exposed,
            OpeningSides {
                rooms: normal.rooms,
                exterior: true,
                direction: -1
            }
        );
    }
}

fn placement_type(tool: i32, variant: i32, style: PlanRef<'_>, exterior: bool) -> i32 {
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
    let exterior = !w.is_null()
        && read_opening_sides(scene_library(), plan(), app().faces.as_ptr(), w, o).exterior;
    let type_: i32 = placement_type(tool, variant, PlanRef::from_raw(style), exterior);
    let t = &OPENING_TYPES[type_ as usize];
    let custom: *mut Json = stored_type(PlanRef::from_raw(plan()), type_)
        .as_ptr()
        .cast_mut();
    let styles: *mut Json = get(scene_library().data, c"styles".as_ptr().cast_mut());
    let mut preset: *mut Json = find_id(styles, text(custom, c"style".as_ptr().cast_mut()));
    if preset.is_null() || !choice_listed(t.families, PlanRef::from_raw(preset).text(c"family")) {
        preset = find_id(styles, t.style.as_ptr().cast_mut());
    }
    if   style .is_null() || ( get(options, c"library".as_ptr().cast_mut()) .is_null() &&  (choice_listed(c"door-pocket|door-bifold-2|door-fixed|door-barn|door-shower|window-box|opening-pass-through|window-niche", PlanRef::from_raw(style).id()) as i32) != 0 )  {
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
    // SAFETY: opening_draft produces a fresh root or null. Keep ownership
    // through placement, then merge its fields into a new drawing row.
    let Some(mut draft) = (unsafe {
        json::Owned::take_root(opening_draft(w, offset, tool, variant, style, null_mut()))
    }) else {
        return null_mut();
    };
    if !position_opening_draft(
        PlanRef::from_raw(plan()),
        PlanRef::from_raw(w),
        draft.edit(),
        offset,
    ) {
        return null_mut();
    }
    let mut drawing = PlanEdit::from_raw(plan());
    let mut row = drawing.append_entity(c"openings", None);
    row.merge(draft);
    row.as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn opening_tool() -> bool {
    if !editor_available() {
        return false;
    }
    return app().tool.get() == DOOR
        || app().tool.get() == WINDOW_TOOL
        || app().tool.get() == OPENING;
}

#[no_mangle]
pub unsafe extern "C" fn opening_preset() -> *mut Json {
    return (if (opening_tool() as i32) != 0 {
        opening_draft(
            null_mut::<Json>(),
            0.0f64,
            app().tool.get(),
            app().variant.get(),
            app().style.get(),
            app().tool_options.get(),
        )
    } else {
        null_mut::<Json>()
    });
}

unsafe fn edit_opening_preset(reset: bool) {
    if !opening_tool() {
        return;
    }
    let mut prefs: *mut Json = app().tool_options.get();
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
        let styles: *mut Json = get(scene_library().data, c"styles".as_ptr().cast_mut());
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
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Size"),
                path: c"height".as_ptr().cast_mut(),
                label: wide_ptr!("Height"),
                type_: POSITIVE,
                initial: 80.0f64,
                min: 6.0f64,
                max: 10000.0f64,
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Size"),
                path: c"sill".as_ptr().cast_mut(),
                label: wide_ptr!("Sill height"),
                type_: DISTANCE,
                initial: 32.0f64,
                min: 0.0f64,
                max: 10000.0f64,
                ..Default::default()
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
            let mut values = [Setting::default(); 4];
            values[0] = f[0];
            values[1] = f[1];
            values
        };
        let mut n: i32 = 2;
        if is(
            draft,
            c"kind".as_ptr().cast_mut(),
            c"window".as_ptr().cast_mut(),
        ) {
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = f[2];
        }
        if !app().style.get().is_null() {
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = f[3];
        }
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("New Opening Settings"),
            target: prefs,
            fields: &raw mut fields as *mut Setting,
            count: n,
            owner: null_mut::<c_void>(),
            initial_page: null_mut::<u16>(),
            defaults: draft,
            ..Default::default()
        };
        if (inspect_settings(&raw mut ui) as i32) != 0
            && !get(prefs, c"style".as_ptr().cast_mut()).is_null()
        {
            app()
                .style
                .set(find_id(styles, text(prefs, c"style".as_ptr().cast_mut())));
            unset(prefs, c"style".as_ptr().cast_mut());
            setnum(prefs, c"library".as_ptr().cast_mut(), 1.0f64);
        }
        drop(choices);
        drop(draft);
        if app().tool_options.get().is_null() {
            if count(prefs) != 0 {
                app().tool_options.set(prefs);
            } else {
                drop(prefs);
            }
        }
    }
    update_ui();
    redraw();
}

fn opening_host<'a>(
    p: PlanRef<'a>,
    level: &CStr,
    pos: V,
    reach: f64,
    unlocked: bool,
) -> PlanRef<'a> {
    let mut hit = PlanRef::empty();
    let mut best = f64::INFINITY;
    let mut best_line = f64::INFINITY;
    for w in p.field(c"walls").children() {
        if !w.is(c"levelId", level)
            || choice_listed(
                c"divider|deck-railing|railing|slab-footing",
                w.text(c"kind"),
            )
            || !item_visible(p, c"walls", w, c"walls", false)
        {
            continue;
        }
        let a = w.point(c"a");
        let distance = dist(pos, closest(pos, a, w.point(c"b")));
        if distance > reach + w.num(c"thickness") * 0.5
            || (unlocked && group_locked(PlanRef::empty(), p, c"walls", w))
        {
            continue;
        }
        let line = cross(unit(w.direction()), sub(pos, a)).abs();
        if distance < best - 1e-6 || ((best - distance).abs() < 1e-6 && line < best_line - 1e-6) {
            best = distance;
            best_line = line;
            hit = w;
        }
    }
    hit
}

// Cross a junction only after the pointer is clearly closer to the new
// stretch. Try the current stretch if the new one is full.
fn dragged_opening(
    p: PlanRef<'_>,
    o: PlanRef<'_>,
    level: &CStr,
    target: V,
    paste: bool,
) -> Option<OpeningPosition> {
    if o.is_null() || !target.x.is_finite() || !target.y.is_finite() {
        return None;
    }
    let old = if paste {
        PlanRef::empty()
    } else {
        p.field(c"walls").find_id(o.text(c"wallId"))
    };
    if !paste {
        let group = entity_location(p, o).map_or(c"", |(g, _)| g);
        if old.is_null()
            || group_locked(PlanRef::empty(), p, group, o)
            || group_locked(PlanRef::empty(), p, c"walls", old)
        {
            return None;
        }
    }
    let w = opening_host(p, level, target, if paste { 24. } else { 12. }, true);
    let (first, last) = if old.is_null() {
        (0., 0.)
    } else {
        wall_stretch_at(p, old, o.num(c"offset"))
    };
    let projection = |wall: PlanRef<'_>| dot(sub(target, wall.point(c"a")), unit(wall.direction()));
    let distance =
        |wall: PlanRef<'_>, a, b| dist(target, closest(target, wall.along(a), wall.along(b)));
    if !w.is_null() {
        let s = projection(w);
        let (lo, hi) = wall_stretch_at(p, w, s);
        if (!w.same_node(old) || lo != first)
            && hi - lo >= o.num(c"width") + w.num(c"thickness") + 2. - 1e-6
            && (paste || distance(w, lo, hi) + 2. < distance(old, first, last))
        {
            let center = if paste { s } else { lo + floor(s - lo + 0.5) };
            if let Some(fit) = opening_position(p, w, o, clamp(center, lo + 1e-6, hi - 1e-6)) {
                return Some(fit);
            }
        }
    }
    if old.is_null() {
        return None;
    }
    let s = projection(old);
    opening_position(
        p,
        old,
        o,
        clamp(first + floor(s - first + 0.5), first + 1e-6, last - 1e-6),
    )
}

/// # Safety
/// Called on the editor thread. The plan and opening are readable for the
/// search and the opening is exclusively writable for the final move.
#[no_mangle]
pub unsafe extern "C" fn move_opening(o: *mut Json, target: V, paste: bool) -> bool {
    if !editor_available() {
        return false;
    }
    let p = unsafe { PlanRef::from_raw(plan()) };
    let level = p.field(c"levels").at(app().level.get()).id();
    let Some(at) = dragged_opening(p, unsafe { PlanRef::from_raw(o) }, level, target, paste) else {
        return false;
    };
    at.apply(unsafe { PlanEdit::from_raw(o) });
    true
}

fn drag_hinge(mut o: PlanEdit<'_>, w: PlanRef<'_>, dest: V) {
    let u = unit(w.direction());
    let dir = sub(dest, w.along(o.view().num(c"offset")));
    let side = dot(dir, u);
    if side.abs() > fmin(3., o.view().num(c"width") / 6.) {
        o.set_flag(c"hingeAtB", side > 0.)
    }
    let depth = dot(dir, perp(u));
    if o.view().is(c"kind", c"door") && depth.abs() > w.num(c"thickness") * 0.5 {
        o.set_flag(c"swingRight", depth < 0.)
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
        let drawing = PlanRef::from_raw(plan());
        opening_host(
            drawing,
            drawing.field(c"levels").at(app().level.get()).id(),
            pos,
            24. / fmax(0.05, tool_zoom()) + 6.,
            false,
        )
        .as_ptr()
        .cast_mut()
    };
    let mut placement: OpeningPlacement = OpeningPlacement {
        wall: w,
        ..Default::default()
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
        app().tool.get(),
        app().variant.get(),
        app().style.get(),
        app().tool_options.get(),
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
                    if app().style.get().is_null()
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
        let (lo, hi) = wall_stretch_at(PlanRef::from_raw(plan()), PlanRef::from_raw(w), offset);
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
            && position_opening_draft(
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(w),
                PlanEdit::from_raw(draft),
                center,
            );
    }
    if !toward.is_null() && dist(pos, *toward) * tool_zoom() > 4.0f64 {
        drag_hinge(PlanEdit::from_raw(draft), PlanRef::from_raw(w), *toward);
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

/// Geometry and resolved options copied before changing a door. Neither the
/// host wall nor a component of a mulled opening is borrowed by the edit.
pub(crate) struct DoorSwing {
    axis: V,
    center: V,
    thickness: f64,
    width: f64,
    pair: bool,
    hinge_b: bool,
    right: bool,
    visible: bool,
    angle: f64,
}

impl DoorSwing {
    pub(crate) fn read(
        rules: OpeningRules<'_>,
        door: PlanRef<'_>,
        wall: PlanRef<'_>,
    ) -> Option<Self> {
        if !door.is(c"kind", c"door")
            || door.has(c"mulled")
            || !choice_listed(
                c"hinged|double|entry|shower",
                rules.style(door).text(c"family"),
            )
        {
            return None;
        }
        let details = rules.details(door);
        let d = details.view();
        let axis = unit(wall.direction());
        Some(Self {
            axis,
            center: wall.along(door.num(c"offset")),
            thickness: wall.num(c"thickness"),
            width: fmax(0., door.num(c"width") - 1.5),
            pair: d.flag(c"pair"),
            hinge_b: door.flag(c"hingeAtB"),
            right: door.flag(c"swingRight"),
            visible: d.flag(c"showOpen2d"),
            angle: d.num(c"openAngle"),
        })
    }

    fn handle(&self, wall: PlanRef<'_>, offset: f64) -> V {
        let b = !self.pair && self.hinge_b;
        let arm = self.width * 0.82 / if self.pair { 2. } else { 1. };
        let angle = clamp(if self.visible { self.angle } else { 0. }, 14., 166.)
            * std::f64::consts::PI
            / 180.;
        let hinge = wall.along(offset + if b { 0.5 } else { -0.5 } * self.width);
        let parallel = mul(self.axis, if b { -1. } else { 1. } * arm * cos(angle));
        let normal = mul(
            perp(self.axis),
            if self.right { -1. } else { 1. } * (self.thickness * 0.5 + arm * sin(angle)),
        );
        add(add(hinge, parallel), normal)
    }

    pub(crate) fn grip(rules: OpeningRules<'_>, door: PlanRef<'_>, wall: PlanRef<'_>) -> Option<V> {
        let swing = Self::read(rules, door, wall)?;
        (swing.width > 0.).then(|| swing.handle(wall, door.num(c"offset")))
    }

    pub(crate) fn drag(&self, mut door: PlanEdit<'_>, pos: V) -> bool {
        if self.width <= 0. {
            return false;
        }
        let dir = sub(pos, self.center);
        let x = dot(dir, self.axis);
        let y = dot(dir, perp(self.axis));
        let half = self.width * 0.5;
        let b = if self.pair {
            x > 0.
        } else {
            let reach = 2. * half;
            let score_a =
                fabs(hypot(x + half, y) - reach) - if self.hinge_b { 0. } else { 0.2 * reach };
            let score_b =
                fabs(hypot(x - half, y) - reach) - if self.hinge_b { 0.2 * reach } else { 0. };
            let b = score_b < score_a;
            door.set_flag(c"hingeAtB", b);
            b
        };
        let angle = atan2(fabs(y), half + if b { -x } else { x }) * 180. / std::f64::consts::PI;
        let angle = if angle < 6. {
            0.
        } else if fabs(angle - 90.) < 4. {
            90.
        } else {
            round(angle)
        };
        door.set_number(
            c"openAngle",
            clamp(angle, 0., if self.pair { 90. } else { 180. }),
        );
        door.set_flag(c"swingRight", y < 0.);
        if angle > 0. && !self.visible {
            door.set_flag(c"showOpen2d", true);
        }
        true
    }
}

/// # Safety
/// The editor, opening and host are readable. Supply a writable point.
/// The ABI writes the attempted position even for a zero-width door.
#[no_mangle]
pub unsafe extern "C" fn swing_grip(o: *mut Json, w: *mut Json, pos: *mut V) -> bool {
    if pos.is_null() || !editor_available() {
        return false;
    }
    let (door, wall, rules) = unsafe {
        (
            PlanRef::from_raw(o),
            PlanRef::from_raw(w),
            OpeningRules::new(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            ),
        )
    };
    let Some(swing) = DoorSwing::read(rules, door, wall) else {
        return false;
    };
    let handle = swing.handle(wall, door.num(c"offset"));
    unsafe { pos.write(handle) };
    swing.width > 0.
}

/// # Safety
/// The opening is editable and the host, plan and library are readable on
/// the editor thread until the initial geometry has been copied.
#[no_mangle]
pub unsafe extern "C" fn swing_drag(o: *mut Json, w: *mut Json, pos: V) -> bool {
    if !editor_available() {
        return false;
    }
    let swing = unsafe {
        DoorSwing::read(
            OpeningRules::new(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            ),
            PlanRef::from_raw(o),
            PlanRef::from_raw(w),
        )
    };
    swing.is_some_and(|s| s.drag(unsafe { PlanEdit::from_raw(o) }, pos))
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
    if !bow && !choice_listed(c"bay|box|garden", PlanRef::from_raw(r).text(c"family")) {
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

pub(crate) fn opening_space(p: PlanRef<'_>, w: PlanRef<'_>, o: PlanRef<'_>, side: i32) -> f64 {
    let center = o.num(c"offset");
    let edge = center + side as f64 * o.num(c"width") * 0.5;
    let (lo, hi) = wall_stretch_at(p, w, center);
    let mut room = if side < 0 { edge - lo } else { hi - edge } - w.num(c"thickness") * 0.5;
    for other in p.field(c"openings").children() {
        if !other.is(c"wallId", w.id()) || other.is(c"id", o.id()) {
            continue;
        }
        let delta = side as f64 * (other.num(c"offset") - edge) - other.num(c"width") * 0.5;
        if delta >= -0.01 {
            room = fmin(room, delta)
        }
    }
    fmax(room, 0.)
}

/// # Safety
/// All input trees must remain readable for the calculation.
#[no_mangle]
pub unsafe extern "C" fn room_beside(p: *mut Json, w: *mut Json, o: *mut Json, side: i32) -> f64 {
    unsafe {
        opening_space(
            PlanRef::from_raw(p),
            PlanRef::from_raw(w),
            PlanRef::from_raw(o),
            side,
        )
    }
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
    let swing: bool = choice_listed(c"hinged|double|entry|shower", CStr::from_ptr(family));
    let sash: bool = choice_listed(c"single-hung|double-hung", CStr::from_ptr(family));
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
        && !choice_listed(c"awning|hopper", CStr::from_ptr(family))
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
                    ..Default::default()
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
                            fmax(
                                0.0f64,
                                opening_space(
                                    PlanRef::from_raw(p),
                                    PlanRef::from_raw(w),
                                    PlanRef::from_raw(o),
                                    sign,
                                ) - 1.0f64,
                            ),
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
                    let (lo, hi) =
                        wall_stretch_at(PlanRef::from_raw(p), PlanRef::from_raw(w), center);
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
    let details = resolved_opening(
        PlanRef::from_raw(plan()).settings(),
        PlanRef::from_raw(def),
        PlanRef::from_raw(o),
    );
    let r = details.view().as_ptr().cast_mut();
    let side = read_opening_sides(scene_library(), plan(), app().faces.as_ptr(), w, o).direction;
    let n: i32 = opening_panels(plan(), def, w, o, r, side, three, leaves);
    return n;
}

/// # Safety
/// Run with a readable opening, plan and catalog.
#[no_mangle]
pub unsafe extern "C" fn operable(o: *mut Json, three: bool) -> bool {
    if !editor_available() {
        return false;
    }
    unsafe {
        OpeningRules::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
        .operable(PlanRef::from_raw(o), three)
    }
}

pub(crate) fn reverse_opening(mut item: PlanEdit<'_>, key: &CStr, doors_only: bool) {
    item.set_flag(key, !item.view().flag(key));
    let mut parts = item.into_field(c"mulled").into_field(c"components");
    for i in 0..parts.view().count() {
        let mut part = parts.at(i);
        if !doors_only || part.view().is(c"kind", c"door") {
            part.set_flag(key, !part.view().flag(key));
        }
    }
}

/// # Safety
/// Supply an editable opening and a null or terminated option name.
#[no_mangle]
pub unsafe extern "C" fn flip_opening(o: *mut Json, key: *mut i8, doors_only: bool) {
    if key.is_null() {
        return;
    }
    let key = unsafe { CStr::from_ptr(key) }.to_owned();
    reverse_opening(unsafe { PlanEdit::from_raw(o) }, &key, doors_only);
}

fn set_selected_openings(
    lib: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    selection: impl IntoIterator<Item = *mut Json>,
    three: bool,
    open: bool,
) -> bool {
    let rules = OpeningRules::new(lib, drawing.view());
    let rows = drawing.view().field(c"openings");
    // A selection can outlive a replaced row. Resolve all identities before
    // borrowing the list for editing, and never dereference the selection.
    let indices: Vec<_> = selection
        .into_iter()
        .filter_map(|identity| {
            let index = rows.child_index(identity)?;
            let o = rows.at(index);
            (o.has(c"wallId")
                && !o.has(c"s0")
                && !group_locked(lib, drawing.view(), c"openings", o)
                && rules.operable(o, three))
            .then_some(index)
        })
        .collect();
    let (mut rows, settings) = drawing.field_with(c"openings", c"settings");
    let rules = OpeningRules {
        library: lib,
        settings,
    };
    for &index in &indices {
        rules.set_open(rows.at(index), three, open);
    }
    !indices.is_empty()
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
    if (OPEN_2D..=CLOSE_3D).contains(&cmd) {
        if !on_editor_thread() {
            return false;
        }
        let selection = (0..selection_count()).map(|i| selected_at(i));
        // SAFETY: the command owns this drawing edit until changed dispatches.
        let edited = unsafe {
            set_selected_openings(
                PlanRef::from_raw(scene_library().data),
                PlanEdit::from_raw(plan()),
                selection,
                cmd >= OPEN_3D,
                matches!(cmd, OPEN_2D | OPEN_3D),
            )
        };
        if edited {
            unsafe { changed(true) };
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
        while (i < OPENING_TYPES.len() as i32) {
            list_row(
                rows,
                OPENING_TYPES[i as usize].label.as_ptr().cast_mut(),
                c"Choose a style, size and shared options for this type."
                    .as_ptr()
                    .cast_mut(),
            );
            i += 1;
        }
    }
    let n: i32 = ChoicePrompt::read(
        wide_str!("Door and Window Defaults"),
        PlanRef::from_raw(rows),
        0,
        wide_str!("Edit"),
    )
    .show(null_mut::<c_void>());
    drop(rows);
    return n;
}

unsafe fn configure_opening(o: *mut Json, w: *mut Json, type_: i32) -> bool {
    let defaults: bool = type_ >= 0;
    let styles: *mut Json = get(scene_library().data, c"styles".as_ptr().cast_mut());
    let def: *mut Json = definition(scene_library(), o);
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
                        || (choice_listed(
                            OPENING_TYPES[type_ as usize].families,
                            PlanRef::from_raw(item).text(c"family"),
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
    let mut f: [Setting; 72] = [Setting { page: wide_ptr!("General"), path: c"style".as_ptr().cast_mut(), label: wide_ptr!("Style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: items }, Setting { page: wide_ptr!("General"), path: c"width".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial: 36.0f64, min: 0.1f64, max: 10000.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"height".as_ptr().cast_mut(), label: wide_ptr!("Height"), type_: POSITIVE, initial: 80.0f64, min: 0.1f64, max: 10000.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"sill".as_ptr().cast_mut(), label: wide_ptr!("Height above floor"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: 10000.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"hingeAtB".as_ptr().cast_mut(), label: wide_ptr!("Hinge on opposite jamb"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"swingRight".as_ptr().cast_mut(), label: wide_ptr!("Reverse swing"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"reverseSides".as_ptr().cast_mut(), label: wide_ptr!("Reverse inside and outside"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"labelText".as_ptr().cast_mut(), label: wide_ptr!("Plan label"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("Operation"), path: c"showOpen2d".as_ptr().cast_mut(), label: wide_ptr!("Open in plan"), type_: CHECK_BOX, initial:  (( (door as i32) != 0  ||  (is(def, c"family".as_ptr().cast_mut(), c"casement".as_ptr().cast_mut()) as i32) != 0 ) as i32) as f64 , ..Default::default() }, Setting { page: wide_ptr!("Operation"), path: c"showOpen3d".as_ptr().cast_mut(), label: wide_ptr!("Open in 3D"), type_: CHECK_BOX, initial:  door as i32 as f64 , ..Default::default() }, Setting { page: wide_ptr!("Operation"), path: c"openAngle".as_ptr().cast_mut(), label: wide_ptr!("Swing angle (degrees)"), type_: REAL_VALUE, initial: number(def, c"openAngle".as_ptr().cast_mut(), 90.0f64), min: 0.0f64, max: 180.0f64, ..Default::default() }, Setting { page: wide_ptr!("Operation"), path: c"openPct".as_ptr().cast_mut(), label: wide_ptr!("Slide open (%)"), type_: REAL_VALUE, initial: number(def, c"openPct".as_ptr().cast_mut(), 50.0f64), min: 0.0f64, max: 100.0f64, ..Default::default() }, Setting { page: wide_ptr!("Operation"), path: c"doorPanels".as_ptr().cast_mut(), label: wide_ptr!("Door panels"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|single=Single|double=Double".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Operation"), path: c"pairSwing".as_ptr().cast_mut(), label: wide_ptr!("Swing leaves"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"both=Both|left=Left|right=Right".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Operation"), path: c"swingFromCenter".as_ptr().cast_mut(), label: wide_ptr!("Hinge at center"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Operation"), path: c"thickness".as_ptr().cast_mut(), label: wide_ptr!("Panel thickness"), type_: POSITIVE, initial: 1.75f64, min: 0.25f64, max: 4.0f64, ..Default::default() }, Setting { page: wide_ptr!("Operation"), path: c"undercut".as_ptr().cast_mut(), label: wide_ptr!("Bottom gap"), type_: DISTANCE, initial: 0.5f64, min: 0.0f64, max: 12.0f64, ..Default::default() }, Setting { page: wide_ptr!("Operation"), path: c"swingBoth".as_ptr().cast_mut(), label: wide_ptr!("Swing both ways"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Operation"), path: c"topEdge".as_ptr().cast_mut(), label: wide_ptr!("Top edge in plan"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|show=Show|hide=Hide".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Operation"), path: c"bottomSash".as_ptr().cast_mut(), label: wide_ptr!("Bottom sash (%)"), type_: REAL_VALUE, initial: 50.0f64, min: 20.0f64, max: 80.0f64, ..Default::default() }, Setting { page: wide_ptr!("Frame and trim"), path: c"frameWidth".as_ptr().cast_mut(), label: wide_ptr!("Frame width"), type_: POSITIVE, initial: 1.5f64, min: 0.5f64, max: 6.0f64, ..Default::default() }, Setting { page: wide_ptr!("Frame and trim"), path: c"sashWidth".as_ptr().cast_mut(), label: wide_ptr!("Sash width"), type_: POSITIVE, initial: 1.75f64, min: 0.5f64, max: 6.0f64, ..Default::default() }, Setting { page: wide_ptr!("Frame and trim"), path: c"casing.style".as_ptr().cast_mut(), label: wide_ptr!("Casing"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"flat=Flat|none=None|colonial=Colonial|craftsman=Craftsman|brickmould=Brickmould".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Frame and trim"), path: c"casing.width".as_ptr().cast_mut(), label: wide_ptr!("Casing width"), type_: POSITIVE, initial: 3.5f64, min: 0.5f64, max: 16.0f64, ..Default::default() }, Setting { page: wide_ptr!("Frame and trim"), path: c"casing.interior".as_ptr().cast_mut(), label: wide_ptr!("Interior casing"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Frame and trim"), path: c"casing.exterior".as_ptr().cast_mut(), label: wide_ptr!("Exterior casing"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Frame and trim"), path: c"casing.extStyle".as_ptr().cast_mut(), label: wide_ptr!("Exterior profile"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"flat=Flat|none=None|colonial=Colonial|craftsman=Craftsman|brickmould=Brickmould".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Frame and trim"), path: c"casing.extWidth".as_ptr().cast_mut(), label: wide_ptr!("Exterior casing width"), type_: POSITIVE, initial: 2.0f64, min: 0.5f64, max: 16.0f64, ..Default::default() }, Setting { page: wide_ptr!("Frame and trim"), path: c"sillTrim".as_ptr().cast_mut(), label: wide_ptr!("Sill trim"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|none=None|stool-apron=Stool and apron|exterior=Exterior|both=Both".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Frame and trim"), path: c"arch.type".as_ptr().cast_mut(), label: wide_ptr!("Arch"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|round=Round|elliptical=Elliptical|gothic=Gothic|tudor=Tudor|segment=Segmental".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Frame and trim"), path: c"arch.rise".as_ptr().cast_mut(), label: wide_ptr!("Arch rise"), type_: POSITIVE, initial: 12.0f64, min: 0.1f64, max: 1000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"glass".as_ptr().cast_mut(), label: wide_ptr!("Glass"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"clear=Clear|frosted=Frosted|tinted=Tinted".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"opaqueGlass".as_ptr().cast_mut(), label: wide_ptr!("Opaque glass"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|opaque=Always|transparent=Never".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"lites".as_ptr().cast_mut(), label: wide_ptr!("Grid pattern"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|colonial=Colonial|prairie=Prairie|craftsman=Craftsman|diamond=Diamond".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"liteCols".as_ptr().cast_mut(), label: wide_ptr!("Columns"), type_: INTEGER, initial: 3.0f64, min: 1.0f64, max: 12.0f64, ..Default::default() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"liteRows".as_ptr().cast_mut(), label: wide_ptr!("Rows"), type_: INTEGER, initial: 2.0f64, min: 1.0f64, max: 12.0f64, ..Default::default() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"muntinWidth".as_ptr().cast_mut(), label: wide_ptr!("Divider width"), type_: POSITIVE, initial: 0.75f64, min: 0.25f64, max: 3.0f64, ..Default::default() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"topSashOnly".as_ptr().cast_mut(), label: wide_ptr!("Top sash only"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Glass and hardware"), path: c"hardware".as_ptr().cast_mut(), label: wide_ptr!("Hardware finish"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"nickel=Nickel|chrome=Chrome|black=Black|bronze=Bronze|brass=Brass|stainless=Stainless|galvanized=Galvanized".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Treatments"), path: c"shutters.style".as_ptr().cast_mut(), label: wide_ptr!("Shutters"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|louvered=Louvered|panel=Panel|board=Board".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Treatments"), path: c"shutters.width".as_ptr().cast_mut(), label: wide_ptr!("Shutter width (0 = auto)"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Treatments"), path: c"treatment.kind".as_ptr().cast_mut(), label: wide_ptr!("Window treatment"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|curtains=Curtains|curtains-valance=Curtains with valance|blinds=Blinds|shade=Shade|valance=Valance".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Treatments"), path: c"treatment.color".as_ptr().cast_mut(), label: wide_ptr!("Color (#RRGGBB)"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#DDD9CD".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Treatments"), path: c"lintel.interior".as_ptr().cast_mut(), label: wide_ptr!("Interior lintel"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Treatments"), path: c"lintel.exterior".as_ptr().cast_mut(), label: wide_ptr!("Exterior lintel"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Treatments"), path: c"lintel.width".as_ptr().cast_mut(), label: wide_ptr!("Lintel height"), type_: POSITIVE, initial: 4.0f64, min: 0.01f64, max: 100.0f64, ..Default::default() }, Setting { page: wide_ptr!("Treatments"), path: c"lintel.extend".as_ptr().cast_mut(), label: wide_ptr!("Lintel extension"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: 100.0f64, ..Default::default() }, Setting { page: wide_ptr!("Curtains and blinds"), path: c"treatments.curtains".as_ptr().cast_mut(), label: wide_ptr!("Curtains"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|panels=Drapery panels (open)|panels-closed=Drapery panels (closed)|valance=Drapes with valance|sheers=Sheers with drapes|cafe=Cafe curtains".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Curtains and blinds"), path: c"treatments.floor".as_ptr().cast_mut(), label: wide_ptr!("Height off floor"), type_: DISTANCE, initial: 0.5f64, min: 0.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Curtains and blinds"), path: c"treatments.above".as_ptr().cast_mut(), label: wide_ptr!("Height above casing"), type_: DISTANCE, initial: 4.0f64, min: 0.0f64, max: 48.0f64, ..Default::default() }, Setting { page: wide_ptr!("Curtains and blinds"), path: c"treatments.blinds".as_ptr().cast_mut(), label: wide_ptr!("Blinds"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|mini-blinds=Mini blinds|blinds=Faux wood blinds|vertical=Vertical blinds|roller=Roller shade|roman=Roman shade|cellular=Cellular shade".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Curtains and blinds"), path: c"treatments.lowered".as_ptr().cast_mut(), label: wide_ptr!("Lowered or closed (%)"), type_: REAL_VALUE, initial: blind_default(o), min: 0.0f64, max: 100.0f64, ..Default::default() }, Setting { page: wide_ptr!("Rough opening"), path: c"roSide".as_ptr().cast_mut(), label: wide_ptr!("Clearance per jamb"), type_: DISTANCE, initial:  if  (floor_opening as i32) != 0  { 1.0f64 } else { 0.5f64 } , min: 0.0f64, max: 12.0f64, ..Default::default() }, Setting { page: wide_ptr!("Rough opening"), path: c"roTop".as_ptr().cast_mut(), label: wide_ptr!("Clearance above"), type_: DISTANCE, initial: number(o, c"roSide".as_ptr().cast_mut(),  if  (floor_opening as i32) != 0  { 1.0f64 } else { 0.5f64 } ), min: 0.0f64, max: 12.0f64, ..Default::default() }, Setting { page: wide_ptr!("Rough opening"), path: c"roBottom".as_ptr().cast_mut(), label: wide_ptr!("Clearance below"), type_: DISTANCE, initial:  if  (floor_opening as i32) != 0  { 0.0f64 } else { 0.5f64 } , min: 0.0f64, max: 12.0f64, ..Default::default() }, Setting { page: wide_ptr!("Rough opening"), path: c"headerSize".as_ptr().cast_mut(), label: wide_ptr!("Header lumber"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"=Automatic|2x4|2x6|2x8|2x10|2x12".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Rough opening"), path: c"trimmers".as_ptr().cast_mut(), label: wide_ptr!("Trimmers per side"), type_: INTEGER, initial:  (if  num(o, c"width".as_ptr().cast_mut()) > 72.0f64  { 2 } else { 1 }) as f64 , min: 0.0f64, max: 4.0f64, ..Default::default() }, Setting { page: wide_ptr!("Rough opening"), path: c"kings".as_ptr().cast_mut(), label: wide_ptr!("King studs per side"), type_: INTEGER, initial: 1.0f64, min: 0.0f64, max: 4.0f64, ..Default::default() }, Setting { page: wide_ptr!("Schedule"), path: c"tempered".as_ptr().cast_mut(), label: wide_ptr!("Tempered glass"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Schedule"), path: c"fireDoor".as_ptr().cast_mut(), label: wide_ptr!("Fire door"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Schedule"), path: c"egress".as_ptr().cast_mut(), label: wide_ptr!("Egress window"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Schedule"), path: c"uFactor".as_ptr().cast_mut(), label: wide_ptr!("U-factor"), type_: REAL_VALUE, initial: 0.3f64, min: 0.0f64, max: 2.0f64, ..Default::default() }, Setting { page: wide_ptr!("Schedule"), path: c"shgc".as_ptr().cast_mut(), label: wide_ptr!("Solar heat gain coefficient"), type_: REAL_VALUE, initial: 0.4f64, min: 0.0f64, max: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Specialty"), path: c"bayDepth".as_ptr().cast_mut(), label: wide_ptr!("Bay depth"), type_: POSITIVE, initial: 18.0f64, min: 4.0f64, max: 48.0f64, ..Default::default() }, Setting { page: wide_ptr!("Specialty"), path: c"bayAngle".as_ptr().cast_mut(), label: wide_ptr!("Bay angle (degrees)"), type_: REAL_VALUE, initial: 45.0f64, min: 15.0f64, max: 90.0f64, ..Default::default() }, Setting { page: wide_ptr!("Specialty"), path: c"bowSections".as_ptr().cast_mut(), label: wide_ptr!("Bow sections"), type_: INTEGER, initial: 5.0f64, min: 2.0f64, max: 12.0f64, ..Default::default() }, Setting { page: wide_ptr!("Specialty"), path: c"bayLabel".as_ptr().cast_mut(), label: wide_ptr!("Bay and bow labels"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"single=Whole unit|components=Each window|none=No labels".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Specialty"), path: c"bayCenter".as_ptr().cast_mut(), label: wide_ptr!("Center windows"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"fixed=Fixed|double-hung=Double hung|single-hung=Single hung|casement=Casement|awning=Awning".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Specialty"), path: c"baySides".as_ptr().cast_mut(), label: wide_ptr!("Side windows"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"double-hung=Double hung|fixed=Fixed|single-hung=Single hung|casement=Casement|awning=Awning".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Specialty"), path: c"nicheDepth".as_ptr().cast_mut(), label: wide_ptr!("Niche depth"), type_: POSITIVE, initial: 3.0f64, min: 1.0f64, max: 24.0f64, ..Default::default() }, Setting { page: wide_ptr!("Specialty"), path: c"garageWindows".as_ptr().cast_mut(), label: wide_ptr!("Garage windows"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Placement"), path: c"offset".as_ptr().cast_mut(), label: wide_ptr!("Center from wall start"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: length(vec(w)), ..Default::default() }];
    let mut resolved_owner = OpeningRules::new(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(plan()),
    )
    .details(PlanRef::from_raw(o));
    let resolved = resolved_owner.as_mut_ptr();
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
                let key: *mut i8 = f[j as usize].path;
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
                    let allowed = allowed_default(CStr::from_ptr(key));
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
                    f[j as usize].path,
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
                    f[j as usize].path,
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
                f[{
                    let old = fields;
                    fields += 1;
                    old
                } as usize] = f[j as usize];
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
            OPENING_TYPES[type_ as usize].label.as_ptr().cast_mut(),
        );
        write_wide(&mut caption, fixed_cstr(&title));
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
        ..Default::default()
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
                    let key: *mut i8 = groups[j as usize];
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
                get(scene_library().data, c"styles".as_ptr().cast_mut()),
                cmd - STYLES,
            )
        } else {
            null_mut::<Json>()
        };
        i = placement_type(cmd, cmd, PlanRef::from_raw(style), false);
        let other: i32 = placement_type(cmd, cmd, PlanRef::from_raw(style), true);
        if other != i {
            let rows: *mut Json = node(ARRAY);
            list_row(
                rows,
                OPENING_TYPES[i as usize].label.as_ptr().cast_mut(),
                c"For doors in interior walls.".as_ptr().cast_mut(),
            );
            list_row(
                rows,
                OPENING_TYPES[other as usize].label.as_ptr().cast_mut(),
                c"For doors in exterior walls.".as_ptr().cast_mut(),
            );
            let which: i32 = ChoicePrompt::read(
                wide_str!("Door Defaults"),
                PlanRef::from_raw(rows),
                0,
                wide_str!("Edit"),
            )
            .show(null_mut::<c_void>());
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
        while (i < OPENING_TYPES.len() as i32) {
            if strcmp(key, OPENING_TYPES[i as usize].key.as_ptr().cast_mut()) == 0 {
                edit_opening_type(i);
                return;
            }
            i += 1;
        }
    }
}

unsafe fn edit_opening_type(i: i32) {
    if (i < 0 || i >= OPENING_TYPES.len() as i32) {
        return;
    }
    let s: *mut Json = settings(plan());
    let def: *mut Json = find_id(
        get(scene_library().data, c"styles".as_ptr().cast_mut()),
        OPENING_TYPES[i as usize].style.as_ptr().cast_mut(),
    );
    let temp: *mut Json = node(OBJECT);
    setnum(
        temp,
        c"width".as_ptr().cast_mut(),
        OPENING_TYPES[i as usize].width,
    );
    setnum(
        temp,
        c"height".as_ptr().cast_mut(),
        OPENING_TYPES[i as usize].height,
    );
    setnum(
        temp,
        c"sill".as_ptr().cast_mut(),
        OPENING_TYPES[i as usize].sill,
    );
    setstr(temp, c"style".as_ptr().cast_mut(), id(def));
    merge_fields(
        temp,
        stored_type(PlanRef::from_raw(plan()), i)
            .as_ptr()
            .cast_mut(),
    );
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
            OPENING_TYPES[i as usize].key.as_ptr().cast_mut(),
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
        let styles: *mut Json = get(scene_library().data, c"styles".as_ptr().cast_mut());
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
            ChoicePrompt::read(
                wide_str!("Mulled Unit"),
                PlanRef::from_raw(rows),
                0,
                wide_str!("Edit"),
            )
            .show(null_mut::<c_void>())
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
                ..Default::default()
            }];
            let mut ui: Inspector = Inspector {
                title: wide_ptr!("Mulled Unit"),
                target: draft,
                fields: &raw mut f as *mut Setting,
                count: 1,
                ..Default::default()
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
        let (lo, hi) = wall_stretch_at(
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(w),
            num(o, c"offset".as_ptr().cast_mut()),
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
        let center = PlanRef::from_raw(draft).num(c"offset");
        fit = fit
            && position_opening_draft(
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(w),
                PlanEdit::from_raw(draft),
                center,
            );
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
