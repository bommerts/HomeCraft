use crate::*;
use std::ffi::CStr;
/* The document stores a mulled unit as one cut in the wall. Material keys
continue to address each of its components independently. */

fn move_finish(mut materials: PlanEdit<'_>, from: &CStr, to: &CStr) {
    let mut pending = json::Owned::empty_object();
    for i in (0..materials.view().count()).rev() {
        let value = materials.view().at(i);
        let Some(suffix) = value
            .key()
            .and_then(|key| key.to_bytes().strip_prefix(from.to_bytes()))
            .filter(|s| s.starts_with(b":"))
        else {
            continue;
        };
        let key = std::ffi::CString::new([to.to_bytes(), suffix].concat())
            .expect("parts of terminated names");
        pending.edit().copy_value(&key, value);
        materials.remove(i);
    }
    materials.merge(pending);
}

fn layout_unit(mut unit: PlanEdit<'_>) {
    let mut parts = unit.field(c"mulled").into_field(c"components");
    let mut x = 0.;
    let mut lo = 100_000_000.;
    let mut hi = 0.;
    let mut doors = false;
    for index in 0..parts.view().count() {
        let mut part = parts.at(index);
        part.set_number(c"x", x);
        let row = part.view();
        x += row.num(c"width") + 2.;
        lo = fmin(lo, row.num(c"sill"));
        hi = fmax(hi, row.num(c"sill") + row.num(c"height"));
        doors |= row.is(c"kind", c"door");
    }
    unit.set_number(c"width", x - 2.);
    unit.set_number(c"height", hi - lo);
    unit.set_number(c"sill", lo);
    unit.set_text(c"kind", if doors { c"door" } else { c"window" });
}

fn component_id(owner: &CStr, index: usize) -> std::ffi::CString {
    let suffix = std::ffi::CString::new(format!(":c{index}")).expect("decimal index");
    bounded_label(&[owner, &suffix], 1023)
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
    let bool_keys: [*mut i8; 12] = [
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
    let groups: [*mut i8; 5] = [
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
        c"garagePanel".as_ptr().cast_mut(),
        c"raised|long|grooved|shaker|crossbuck|plank|flush"
            .as_ptr()
            .cast_mut(),
    );
    check_choices(
        o,
        c"garageLayout".as_ptr().cast_mut(),
        c"top|left|right|all".as_ptr().cast_mut(),
    );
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
                        let slots: [*mut i8; 2] =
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
                        layout_unit(PlanEdit::from_raw(o));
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
    refit_wall_openings(PlanEdit::from_raw(p));
}

const DYNAMIC_OPTIONS: [&CStr; 42] = [
    c"garagePanel",
    c"garageLayout",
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

/// Derive the independent openings used by drawing, schedules and explosion.
/// All components must be valid before the list is handed to a caller.
pub(crate) fn joined_openings(item: PlanRef<'_>) -> Option<json::Owned> {
    let components = item.property(c"mulled.components");
    if components.kind() != ARRAY || !(2..=200).contains(&components.count()) {
        return None;
    }
    let mut parts = json::Owned::empty_array();
    let left = item.num(c"offset") - 0.5 * item.num(c"width");
    for (index, c) in components.children().enumerate() {
        if c.kind() != OBJECT || c.num(c"width") <= 0. || c.num(c"height") <= 0. {
            return None;
        }
        let mut draft = c.duplicate()?;
        let mut part = draft.edit();
        part.set_text(c"id", &component_id(item.id(), index));
        part.set_text(c"wallId", item.text(c"wallId"));
        part.set_number(c"offset", left + c.num(c"x") + 0.5 * c.num(c"width"));
        part.unset(c"x");
        part.unset(c"mulled");
        for key in [c"showOpen2d", c"showOpen3d"] {
            if item.has(key) {
                part.set_flag(key, item.flag(key));
            }
        }
        if index != 0 {
            part.set_flag(c"mullL", true);
        }
        if index + 1 < components.count() as usize {
            part.set_flag(c"mullR", true);
        }
        if !parts.edit().append_owned(draft) {
            return None;
        }
    }
    Some(parts)
}

/// # Safety
/// The opening must be null or readable. The caller owns the resulting list.
#[no_mangle]
pub unsafe extern "C" fn opening_parts(o: *mut Json) -> *mut Json {
    joined_openings(unsafe { PlanRef::from_raw(o) }).map_or(null_mut(), json::Owned::into_raw)
}

/// Selected positions are resolved once against the current list. The
/// resulting draft remains independent while the old rows are removed.
struct MulledUnit {
    unit: json::Owned,
    rows: Vec<i32>,
}

impl MulledUnit {
    fn prepare(lib: PlanRef<'_>, drawing: PlanRef<'_>, picked: &[*mut Json]) -> Option<Self> {
        if !(2..=200).contains(&picked.len()) {
            return None;
        }
        let openings = drawing.field(c"openings");
        if openings.kind() != ARRAY {
            return None;
        }
        let first = openings.resolve_child(picked[0]);
        let wall = drawing.field(c"walls").find_id(first.text(c"wallId"));
        if wall.is_null() {
            return None;
        }
        let mut rows = Vec::with_capacity(picked.len());
        for &pointer in picked {
            let index = openings.child_index(pointer)?;
            let row = openings.at(index);
            if !row.is(c"wallId", wall.id())
                || row.has(c"mulled")
                || row.is(c"kind", c"opening")
                || !openings.find_id(row.id()).same_node(row)
                || group_locked(lib, drawing, c"openings", row)
                || row.id().count_bytes() > 900
                || rows.contains(&index)
            {
                return None;
            }
            rows.push(index);
        }
        crt_sort(&mut rows, |&a, &b| {
            compare_measure(openings.at(a).num(c"offset"), openings.at(b).num(c"offset"))
        });
        for pair in rows.windows(2) {
            let a = openings.at(pair[0]);
            let b = openings.at(pair[1]);
            let gap =
                b.num(c"offset") - a.num(c"offset") - 0.5 * (b.num(c"width") + a.num(c"width"));
            if !(-0.001..=24.000001).contains(&gap) {
                return None;
            }
        }
        let first = openings.at(*rows.first()?);
        let last = openings.at(*rows.last()?);
        let start = first.num(c"offset") - first.num(c"width") * 0.5;
        let end = last.num(c"offset") + last.num(c"width") * 0.5;
        let center = (start + end) * 0.5;
        let (lo, hi) = opening_range(drawing, wall, center);
        if first.num(c"offset") < lo || last.num(c"offset") > hi {
            return None;
        }
        if openings.children().enumerate().any(|(i, row)| {
            row.is(c"wallId", wall.id())
                && row.num(c"offset") > start
                && row.num(c"offset") < end
                && !rows.contains(&(i as i32))
        }) {
            return None;
        }
        let mut unit = json::Owned::empty_object();
        let mut edit = unit.edit();
        edit.replace_object(c"mulled");
        edit.set_text(c"id", first.id());
        edit.set_text(c"wallId", wall.id());
        edit.set_text(c"style", first.text(c"style"));
        edit.set_number(c"offset", center);
        let mut components = json::Owned::empty_array();
        for &index in &rows {
            let mut child = openings.at(index).duplicate()?;
            let mut part = child.edit();
            for key in [c"id", c"wallId", c"offset", c"mulled", c"mullL", c"mullR"] {
                part.unset(key);
            }
            if part.view().text(c"style").is_empty() {
                let door = part.view().is(c"kind", c"door");
                part.set_text(c"style", if door { c"hinged" } else { c"double-hung" });
            }
            if !components.edit().append_owned(child) {
                return None;
            }
        }
        edit.field(c"mulled").replace(c"components", components);
        layout_unit(edit.reborrow());
        let width = edit.view().num(c"width");
        if width > hi - lo + 0.01 {
            return None;
        }
        edit.set_number(c"offset", clamp(center, lo + width * 0.5, hi - width * 0.5));
        Some(Self { unit, rows })
    }

    fn install(self, lib: PlanRef<'_>, mut drawing: PlanEdit<'_>) -> Option<i32> {
        let (&first, remove) = self.rows.split_first()?;
        let (mut materials, openings) = drawing.field_with(c"materials", c"openings");
        for (i, &index) in self.rows.iter().enumerate() {
            move_finish(
                materials.reborrow(),
                openings.at(index).id(),
                &component_id(self.unit.view().id(), i),
            );
        }
        // Remove in descending order so earlier indices remain valid.
        let mut remove = remove.to_vec();
        remove.sort_unstable_by(|a, b| b.cmp(a));
        let mut slot = first;
        for index in remove {
            erase_row(lib, &mut drawing, c"openings", index);
            if index < first {
                slot -= 1;
            }
        }
        drawing.field(c"openings").exchange(slot, self.unit)?;
        Some(slot)
    }
}

fn picked_openings() -> Vec<*mut Json> {
    let n = selection_count();
    if !(2..=200).contains(&n) {
        return Vec::new();
    }
    (0..n).map(|index| selected_at(index)).collect()
}

/// # Safety
/// The session owns a readable plan and library. Retired selections are ignored.
#[no_mangle]
pub unsafe extern "C" fn can_mull() -> bool {
    if !editor_available() {
        return false;
    }
    let picked = picked_openings();
    unsafe {
        MulledUnit::prepare(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            &picked,
        )
    }
    .is_some()
}

/// # Safety
/// Run on the editor thread with exclusive access to the drawing. The
/// result belongs to its opening list and expires on removal or reload.
#[no_mangle]
pub unsafe extern "C" fn mull_selected() -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let picked = picked_openings();
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let Some(draft) = MulledUnit::prepare(lib, drawing.view(), &picked) else {
        return null_mut();
    };
    // SAFETY: clear the selection before any selected node can be released.
    // No callbacks run while the validated rows are being replaced.
    unsafe { select_one(null_mut()) };
    let Some(slot) = draft.install(lib, drawing.reborrow()) else {
        return null_mut();
    };
    let row = drawing.field(c"openings").at(slot).as_mut_ptr();
    unsafe { select_one(row) };
    row
}

struct SeparatedUnit {
    index: i32,
    parts: json::Owned,
    layer: Option<std::ffi::CString>,
}

impl SeparatedUnit {
    fn prepare(lib: PlanRef<'_>, drawing: PlanRef<'_>, picked: *mut Json) -> Option<Self> {
        let openings = drawing.field(c"openings");
        if openings.kind() != ARRAY {
            return None;
        }
        let index = openings.child_index(picked)?;
        let unit = openings.at(index);
        if !openings.find_id(unit.id()).same_node(unit)
            || group_locked(lib, drawing, c"openings", unit)
        {
            return None;
        }
        let parts = joined_openings(unit)?;
        // Validate room for the complete append before changing the first
        // material binding. Native JSON lists stop growing at this limit.
        if openings.count().checked_add(parts.view().count())? > i32::MAX / 2 {
            return None;
        }
        Some(Self {
            index,
            parts,
            layer: assigned_layer(drawing, c"openings", unit, None).map(CStr::to_owned),
        })
    }

    fn install(self, lib: PlanRef<'_>, mut drawing: PlanEdit<'_>) -> std::ops::Range<i32> {
        let rows = drawing.view().field(c"openings");
        let start = rows.count();
        let original = rows.at(self.index).id().to_owned();
        for (i, part) in self.parts.view().children().enumerate() {
            let mut fresh = drawing.append_entity(c"openings", None);
            if i == 0 {
                fresh.set_text(c"id", &original);
            }
            let name = fresh.view().id().to_owned();
            move_finish(drawing.field(c"materials"), part.id(), &name);
            let index = start + i as i32;
            let mut row = drawing.field(c"openings").into_at(index);
            for field in part.children() {
                if let Some(key) = field.key() {
                    if !matches!(key.to_bytes(), b"id" | b"mullL" | b"mullR") {
                        row.copy_value(key, field);
                    }
                }
            }
            if i != 0 {
                if let Some(layer) = self.layer.as_deref() {
                    let normal = group_layer_name(
                        lib,
                        drawing.view(),
                        c"openings",
                        drawing.view().field(c"openings").at(index),
                    );
                    let assigned = (layer != normal).then_some(layer);
                    set_row_layer(&mut drawing, c"openings", index, assigned);
                }
            }
        }
        // The first component inherits the original ID and its layer.
        drawing.field(c"openings").remove(self.index);
        start - 1..start - 1 + self.parts.view().count()
    }
}

/// # Safety
/// The editor owns the active drawing exclusively during the command.
#[no_mangle]
pub unsafe extern "C" fn explode_selected() -> bool {
    if !editor_available() {
        return false;
    }
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let Some(unit) = SeparatedUnit::prepare(lib, drawing.view(), app().sel.get()) else {
        return false;
    };
    // SAFETY: install never pumps messages. Rebuild the selection only
    // from rows in the completed list after the old unit has been removed.
    unsafe { select_one(null_mut()) };
    let slots = unit.install(lib, drawing.reborrow());
    let mut rows = drawing.field(c"openings");
    for index in slots {
        unsafe { toggle_selection(rows.at(index).as_mut_ptr()) };
    }
    true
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
    fn joining_validates_identities_and_moves_only_exact_finish_keys() {
        let mut drawing=json::Owned::from_bytes(br#"{"walls":[{"id":"w","a":{"x":0,"y":0},"b":{"x":500,"y":0},"thickness":6}],"openings":[{"id":"b","wallId":"w","kind":"window","width":30,"height":48,"offset":117},{"id":"a","wallId":"w","kind":"door","width":32,"height":80,"offset":80}],"materials":{"a:hinge":"black","aa:hinge":"keep","b:frame":"white"},"objectLayers":{"opening:a":"user:join"}}"#).unwrap();
        let lib = PlanRef::empty();
        let rows = drawing.view().field(c"openings");
        let a = rows.at(1).as_ptr().cast_mut();
        let b = rows.at(0).as_ptr().cast_mut();
        let copy = rows.at(0).duplicate().unwrap();
        let foreign = copy.view().as_ptr().cast_mut();
        assert!(MulledUnit::prepare(lib, drawing.view(), &[a, a]).is_none());
        assert!(MulledUnit::prepare(lib, drawing.view(), &[a, foreign]).is_none());
        assert!(SeparatedUnit::prepare(lib, drawing.view(), foreign).is_none());
        let draft = MulledUnit::prepare(lib, drawing.view(), &[b, a]).unwrap();
        let slot = draft.install(lib, drawing.edit()).unwrap();
        assert_eq!(slot, 0);
        let unit = drawing.view().field(c"openings").at(slot);
        let mats = drawing.view().field(c"materials");
        assert!(unit.is(c"id", c"a") && unit.is(c"kind", c"door"));
        assert!(
            mats.is(c"a:c0:hinge", c"black")
                && mats.is(c"a:c1:frame", c"white")
                && mats.is(c"aa:hinge", c"keep")
        );
        let split = SeparatedUnit::prepare(lib, drawing.view(), unit.as_ptr().cast_mut()).unwrap();
        assert_eq!(split.install(lib, drawing.edit()), 0..2);
        let rows = drawing.view().field(c"openings");
        assert_eq!(rows.count(), 2);
        let second = rows.at(1);
        assert_ne!(second.id(), c"b");
        let finish = bounded_label(&[second.id(), c":frame"], 1023);
        let mats = drawing.view().field(c"materials");
        assert!(
            mats.is(&finish, c"white")
                && mats.is(c"a:hinge", c"black")
                && mats.is(c"aa:hinge", c"keep")
        );
        assert_eq!(
            assigned_layer(drawing.view(), c"openings", second, None),
            Some(c"user:join")
        );
    }

    #[test]
    fn projected_sections_have_a_bounded_endpoint_and_one_style_per_span() {
        let item = json::Owned::from_bytes(br#"{"width":92}"#).unwrap();
        let mut details = json::Owned::from_bytes(
            br#"{"family":"bow","bowSections":2000,"baySides":"awning","bayCenter":"casement"}"#,
        )
        .unwrap();
        let profile = BayProfile::read(item.view(), details.view()).unwrap();
        assert_eq!(profile.sections(), 12);
        assert_eq!(profile.stations().len(), 13);
        assert_eq!(profile.stations()[12].x, 46.);
        assert_eq!(bay_section_style(details.view(), 11, 12), c"window-awning");
        details.edit().set_number(c"bowSections", -1.);
        let profile = BayProfile::read(item.view(), details.view()).unwrap();
        assert_eq!(profile.sections(), 2);
        assert_eq!(bay_section_style(details.view(), 0, 2), c"window-casement");
    }

    #[test]
    fn expanding_a_joined_window_is_all_or_nothing() {
        let mut unit=json::Owned::from_bytes(br#"{"id":"u","offset":100,"width":60,"wallId":"w","showOpen2d":false,"mulled":{"components":[{"x":1,"width":20,"height":40,"showOpen2d":true},{"x":24,"width":36,"height":40}]}}"#).unwrap();
        let before = unit.view().stamp(0);
        let out = joined_openings(unit.view()).unwrap();
        let first = out.view().at(0);
        assert!(first.is(c"id", c"u:c0") && first.is(c"wallId", c"w"));
        assert_eq!(first.num(c"offset"), 81.);
        assert!(!first.has(c"x") && !first.flag(c"showOpen2d") && first.flag(c"mullR"));
        assert!(out.view().at(1).flag(c"mullL"));
        assert_eq!(unit.view().stamp(0), before);
        unit.edit()
            .field(c"mulled")
            .field(c"components")
            .at(1)
            .set_number(c"width", 0.);
        assert!(joined_openings(unit.view()).is_none());
        assert_eq!(out.view().at(1).num(c"width"), 36.);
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

pub(crate) fn plan_opening_sides(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    faces: FaceView<'_>,
    wall: PlanRef<'_>,
    item: PlanRef<'_>,
) -> OpeningSides {
    let profiles = RoomProfiles::new(library, library, drawing);
    let tags = drawing.field(c"roomTags");
    opening_facing(faces, wall, item, |index| {
        let ptr = faces.rooms().get(index).map_or(null_mut(), |room| room.tag);
        profiles.kind(tags.resolve_child(ptr))
    })
}

#[derive(Clone, Copy)]
pub(crate) struct OpeningTool<'a> {
    drawing: PlanRef<'a>,
    library: PlanRef<'a>,
    faces: FaceView<'a>,
    tool: i32,
    variant: i32,
    style: PlanRef<'a>,
    options: PlanRef<'a>,
}

impl<'a> OpeningTool<'a> {
    /// # Safety
    /// The editor's drawing, graph, catalog and placement options must
    /// remain live and read-only for the borrow, with no message dispatch.
    pub(crate) unsafe fn active() -> Self {
        let editor = app();
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        Self {
            drawing: unsafe { PlanRef::from_raw(plan()) },
            library,
            faces: unsafe { FaceView::from_raw(editor.faces.as_ptr()) },
            tool: editor.tool.get(),
            variant: editor.variant.get(),
            style: library.field(c"styles").resolve_child(editor.style.get()),
            options: unsafe { PlanRef::from_raw(editor.tool_options.get()) },
        }
    }

    fn draft(self, wall: PlanRef<'_>, offset: f64) -> Option<json::Owned> {
        let mut result = json::Owned::empty_object();
        let mut row = result.edit();
        row.set_number(c"offset", offset);
        row.set_text(c"wallId", wall.id());
        let exterior = !wall.is_null()
            && plan_opening_sides(self.library, self.drawing, self.faces, wall, row.view())
                .exterior;
        let index = placement_type(self.tool, self.variant, self.style, exterior);
        let ty = OPENING_TYPES.get(usize::try_from(index).ok()?)?;
        let custom = stored_type(self.drawing, index);
        let styles = self.library.field(c"styles");
        let preset = styles.find_id(custom.text(c"style"));
        let preset = if preset.is_null() || !choice_listed(ty.families, preset.text(c"family")) {
            styles.find_id(ty.style)
        } else {
            preset
        };
        let options = self.options;
        let style = if self.style.is_null()
            || (!options.has(c"library")
                && choice_listed(c"door-pocket|door-bifold-2|door-fixed|door-barn|door-shower|window-box|opening-pass-through|window-niche", self.style.id()))
        {
            preset
        } else {
            self.style
        };
        if style.is_null() {
            return None;
        }
        let size = if style.same_node(preset) {
            custom
        } else {
            style.field(c"defaults")
        };
        let door = style.is(c"kind", c"door");
        for (key, base, min) in [
            (c"width", ty.width, 0.1),
            (c"height", ty.height, 0.1),
            (c"sill", ty.sill, 0.),
        ] {
            let value = if door && key == c"sill" {
                0.
            } else {
                clamp(options.number(key, size.number(key, base)), min, 10000.)
            };
            row.set_number(key, value);
        }
        row.set_text(c"kind", style.text(c"kind"));
        row.set_text(c"style", style.id());
        if door {
            row.set_text(
                c"location",
                if exterior { c"exterior" } else { c"interior" },
            );
        }
        Some(result)
    }

    fn settings(self, draft: PlanRef<'_>) -> InspectorFields {
        let mut fields = InspectorFields::default();
        fields
            .add(wide_str!("Size"), c"width", wide_str!("Width"), POSITIVE)
            .range(36., 6., 10000.);
        fields
            .add(wide_str!("Size"), c"height", wide_str!("Height"), POSITIVE)
            .range(80., 6., 10000.);
        if draft.is(c"kind", c"window") {
            fields
                .add(
                    wide_str!("Size"),
                    c"sill",
                    wide_str!("Sill height"),
                    DISTANCE,
                )
                .range(32., 0., 10000.);
        }
        if !self.style.is_null() {
            let choices = opening_styles(self.library, draft, None);
            fields
                .add(wide_str!("Size"), c"style", wide_str!("Style"), CHOICE)
                .items(choices);
        }
        fields
    }
}

/// # Safety
/// Edit only a live editor drawing. The optional style and host must be
/// readable until the detached placement has been computed.
#[no_mangle]
pub unsafe extern "C" fn add_opening(
    w: *mut Json,
    offset: f64,
    tool: i32,
    variant: i32,
    style: *mut Json,
) -> *mut Json {
    let setup = OpeningTool {
        tool,
        variant,
        style: unsafe { PlanRef::from_raw(style) },
        options: PlanRef::empty(),
        ..unsafe { OpeningTool::active() }
    };
    let wall = unsafe { PlanRef::from_raw(w) };
    let Some(mut draft) = setup.draft(wall, offset) else {
        return null_mut();
    };
    if !position_opening_draft(setup.drawing, wall, draft.edit(), offset) {
        return null_mut();
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let mut row = drawing.append_entity(c"openings", None);
    row.merge(draft);
    row.as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn opening_tool() -> bool {
    editor_available() && matches!(app().tool.get(), DOOR | WINDOW_TOOL | OPENING)
}

/// # Safety
/// The editor's active drawing, catalog and options must be readable.
pub(crate) unsafe fn current_opening_preset() -> Option<json::Owned> {
    if !opening_tool() {
        return None;
    }
    unsafe { OpeningTool::active() }.draft(PlanRef::empty(), 0.)
}

/// # Safety
/// Same requirements as current_opening_preset. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn opening_preset() -> *mut Json {
    unsafe { current_opening_preset() }.map_or(null_mut(), json::Owned::into_raw)
}

#[derive(PartialEq, Eq)]
struct OpeningSettingsMark {
    tool: i32,
    variant: i32,
    style: *const Json,
    styles: *const Json,
    options: *const Json,
    option_stamp: u64,
}

impl OpeningTool<'_> {
    fn mark(self) -> OpeningSettingsMark {
        OpeningSettingsMark {
            tool: self.tool,
            variant: self.variant,
            style: self.style.as_ptr(),
            styles: self.library.field(c"styles").as_ptr(),
            options: self.options.as_ptr(),
            option_stamp: self.options.stamp(0),
        }
    }
}

/// # Safety
/// Run on the editor thread with exclusive access to the current options
/// outside message dispatch. The modal editor works on its own tree.
unsafe fn edit_opening_preset(reset: bool) {
    if !opening_tool() {
        return;
    }
    if reset {
        let mut prefs = unsafe { PlanEdit::from_raw(app().tool_options.get()) };
        for key in [c"width", c"height", c"sill"] {
            prefs.unset(key);
        }
    } else {
        let Some(source) = (unsafe { PropertyMark::capture() }) else {
            return;
        };
        let (mark, mut draft, mut fields, mut prefs) = {
            let tool = unsafe { OpeningTool::active() };
            let Some(draft) = tool.draft(PlanRef::empty(), 0.) else {
                return;
            };
            let fields = tool.settings(draft.view());
            let prefs = tool
                .options
                .duplicate()
                .unwrap_or_else(json::Owned::empty_object);
            (tool.mark(), draft, fields, prefs)
        };
        let options = Inspector {
            defaults: draft.as_mut_ptr(),
            ..Default::default()
        };
        let accepted =
            unsafe { fields.edit_using(wide_str!("New Opening Settings"), &mut prefs, options) };
        // The modal loop can change the active tool or replace the plan,
        // catalog and options. Never read the previous editor pointers here.
        if !unsafe { source.current() } {
            return;
        }
        let current = unsafe { OpeningTool::active() };
        if mark != current.mark() {
            return;
        }
        if accepted {
            if prefs.view().has(c"style") {
                let style = current
                    .library
                    .field(c"styles")
                    .find_id(prefs.view().text(c"style"));
                app().style.set(style.as_ptr().cast_mut());
                prefs.edit().unset(c"style");
                prefs.edit().set_number(c"library", 1.);
            }
            if current.options.is_null() {
                if prefs.view().count() != 0 {
                    app().tool_options.set(prefs.into_raw());
                }
            } else {
                unsafe { PlanEdit::from_raw(app().tool_options.get()) }.replace_contents(prefs);
            }
        }
    }
    unsafe {
        update_ui();
        redraw();
    }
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
pub(crate) fn dragged_opening(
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

pub(crate) struct OpeningCandidate<'a> {
    drawing: PlanRef<'a>,
    pub(crate) wall: PlanRef<'a>,
    existing: PlanRef<'a>,
    draft: Option<json::Owned>,
    pub(crate) fit: bool,
}

impl OpeningCandidate<'_> {
    pub(crate) fn preview(&self) -> PlanRef<'_> {
        self.draft.as_ref().map_or(self.existing, json::Owned::view)
    }

    pub(crate) fn can_drag(&self) -> bool {
        self.fit && self.draft.is_some()
    }

    fn into_native(self) -> OpeningPlacement {
        OpeningPlacement {
            wall: self.wall.as_ptr().cast_mut(),
            existing: self.existing.as_ptr().cast_mut(),
            draft: self.draft.map_or(null_mut(), json::Owned::into_raw),
            fit: self.fit,
        }
    }

    pub(crate) fn pending(self) -> Option<PendingOpening> {
        let drawing = self.drawing;
        if !self.fit {
            return None;
        }
        let wall = DrawingRow::capture(drawing, c"walls", self.wall.as_ptr().cast_mut())?;
        let existing = if self.existing.is_null() {
            self.draft.as_ref()?;
            None
        } else {
            Some(DrawingRow::capture(
                drawing,
                c"openings",
                self.existing.as_ptr().cast_mut(),
            )?)
        };
        Some(PendingOpening {
            wall,
            existing,
            draft: self.draft,
        })
    }
}

impl<'a> OpeningTool<'a> {
    fn locked(self, group: &CStr, row: PlanRef<'_>) -> bool {
        group_locked(self.library, self.drawing, group, row)
    }

    pub(crate) fn candidate(
        self,
        host: Option<i32>,
        pos: V,
        toward: Option<V>,
        level: i32,
        zoom: f64,
    ) -> OpeningCandidate<'a> {
        let drawing = self.drawing;
        let wall = if let Some(index) = host {
            drawing.field(c"walls").at(index)
        } else {
            opening_host(
                drawing,
                drawing.field(c"levels").at(level).id(),
                pos,
                24. / zoom.max(0.05) + 6.,
                false,
            )
        };
        let mut placement = OpeningCandidate {
            drawing,
            wall,
            existing: PlanRef::empty(),
            draft: None,
            fit: false,
        };
        if wall.is_null() || !pos.x.is_finite() || !pos.y.is_finite() {
            return placement;
        }
        let a = wall.point(c"a");
        let dir = unit(wall.direction());
        let hit = closest(pos, a, wall.point(c"b"));
        let offset = dot(sub(hit, a), dir);
        let right = dot(sub(pos, hit), perp(dir)) < 0.;
        let Some(mut draft) = self.draft(wall, offset) else {
            return placement;
        };
        let thickness = wall.num(c"thickness");
        if dist(hit, pos) <= thickness * 0.5 + 6. / zoom.max(0.05) {
            if let Some(item) = drawing.field(c"openings").children().find(|item| {
                item.is(c"wallId", wall.id())
                    && (offset - item.num(c"offset")).abs() <= item.num(c"width") * 0.5
            }) {
                placement.existing = item;
                placement.fit = true;
                if self.style.is_null()
                    || draft.view().is(c"kind", c"window")
                    || item.is(c"kind", c"window")
                    || item.has(c"mulled")
                    || self.locked(c"openings", item)
                    || self.locked(c"walls", wall)
                {
                    return placement;
                }
                // Fill an existing doorway. Preserve its size and all
                // unrelated details, including its identity in the drawing.
                let Some(mut fill) = item.duplicate() else {
                    return placement;
                };
                fill.edit().set_text(c"style", draft.view().text(c"style"));
                fill.edit().set_text(c"kind", draft.view().text(c"kind"));
                if draft.view().is(c"kind", c"door") {
                    fill.edit()
                        .set_text(c"location", draft.view().text(c"location"));
                    fill.edit().set_number(c"sill", 0.);
                    if !item.is(c"kind", c"door") {
                        fill.edit().set_flag(c"swingRight", right);
                    }
                }
                draft = fill;
            }
        }
        if placement.existing.is_null() {
            let (lo, hi) = wall_stretch_at(drawing, wall, offset);
            let center = if host.is_some() {
                offset
            } else {
                clamp(lo + floor(offset - lo + 0.5), lo + 1e-6, hi - 1e-6)
            };
            let top = wall_height_at(wall, lo) - draft.view().num(c"sill") - 2.;
            let height = draft.view().num(c"height").min(top).max(6.);
            draft.edit().set_number(c"height", height);
            if draft.view().is(c"kind", c"door") && right {
                draft.edit().set_flag(c"swingRight", true);
            }
            placement.fit = !self.locked(c"walls", wall)
                && hi - lo >= draft.view().num(c"width") + thickness + 2. - 1e-6
                && position_opening_draft(drawing, wall, draft.edit(), center);
        }
        if let Some(point) = toward.filter(|&point| dist(pos, point) * zoom > 4.) {
            drag_hinge(draft.edit(), wall, point);
        }
        placement.draft = Some(draft);
        placement
    }

    pub(crate) fn plan_candidate(self, pos: V, toward: Option<V>) -> OpeningCandidate<'a> {
        self.candidate(None, pos, toward, app().level.get(), tool_zoom())
    }

    pub(crate) fn plan_placement(self, pos: V, toward: Option<V>) -> Option<PendingOpening> {
        self.plan_candidate(pos, toward).pending()
    }

    pub(crate) fn camera_candidate(
        self,
        host: Option<i32>,
        pos: V,
    ) -> Option<OpeningCandidate<'a>> {
        let index = host.or_else(|| editor_wall_slot(self.drawing, pos, 8.))?;
        let wall = self.drawing.field(c"walls").at(index);
        if wall.is_null() || self.locked(c"walls", wall) {
            return None;
        }
        let candidate = self.candidate(Some(index), pos, None, app().level.get(), tool_zoom());
        Some(candidate)
    }
}

/// Resolving the proposal consumes it. No live plan references cross
/// the change from a read-only hit test to an exclusive drawing edit.
pub(crate) struct PendingOpening {
    wall: DrawingRow,
    existing: Option<DrawingRow>,
    draft: Option<json::Owned>,
}

impl PendingOpening {
    fn apply(self, drawing: PlanEdit<'_>) -> Option<(i32, bool)> {
        let plan = drawing.view();
        let wall = plan.field(c"walls").at(self.wall.locate(plan)?);
        let index = if let Some(row) = self.existing {
            let index = row.locate(plan)?;
            if !plan.field(c"openings").at(index).is(c"wallId", wall.id()) {
                return None;
            }
            if self.draft.is_none() {
                return Some((index, false));
            }
            if group_locked(
                PlanRef::empty(),
                plan,
                c"openings",
                plan.field(c"openings").at(index),
            ) {
                return None;
            }
            index
        } else {
            plan.field(c"openings").count()
        };
        let draft = self.draft?;
        if draft.view().kind() != OBJECT
            || !draft.view().is(c"wallId", wall.id())
            || group_locked(PlanRef::empty(), plan, c"walls", wall)
        {
            return None;
        }
        let mut row = if self.existing.is_some() {
            drawing.into_field(c"openings").into_at(index)
        } else {
            drawing.into_new_entity(c"openings", None)
        };
        if row.view().kind() != OBJECT {
            return None;
        }
        row.merge(draft);
        Some((index, true))
    }

    /// # Safety
    /// Called on the editor thread with exclusive access to the live plan
    /// before dispatch. Nothing borrowed from it survives selection.
    pub(crate) unsafe fn place(pending: Option<Self>) -> bool {
        let Some(pending) = pending else { return false };
        let Some((index, edited)) = pending.apply(unsafe { PlanEdit::from_raw(plan()) }) else {
            return false;
        };
        let item = unsafe { PlanRef::from_raw(plan()) }
            .field(c"openings")
            .at(index)
            .as_ptr()
            .cast_mut();
        unsafe {
            select_one(item);
            if edited {
                changed(true);
            } else {
                update_ui();
                redraw();
            }
        }
        true
    }
}

/// # Safety
/// The editor drawing and tool must be readable. A non-null direction
/// points to one initialized coordinate. The caller must either release
/// the returned draft or transfer the whole proposal once to place_candidate.
#[no_mangle]
pub unsafe extern "C" fn opening_candidate(
    host0: *mut Json,
    pos: V,
    toward: *mut V,
) -> OpeningPlacement {
    if !on_editor_thread() {
        return OpeningPlacement::default();
    }
    let tool = unsafe { OpeningTool::active() };
    let host = if host0.is_null() {
        None
    } else if let Some(index) = tool.drawing.field(c"walls").child_index(host0) {
        Some(index)
    } else {
        return OpeningPlacement::default();
    };
    tool.candidate(
        host,
        pos,
        unsafe { toward.as_ref() }.copied(),
        app().level.get(),
        tool_zoom(),
    )
    .into_native()
}

/// # Safety
/// Consume one unmodified result of opening_candidate on the editor
/// thread before further drawing edits. The draft, if present, must still
/// be exclusively owned by the caller. It is consumed even on rejection.
#[no_mangle]
pub unsafe extern "C" fn place_candidate(c: OpeningPlacement) -> bool {
    let draft = unsafe { json::Owned::take_root(c.draft) };
    if !c.fit || !on_editor_thread() {
        return false;
    }
    let pending = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let wall = drawing.field(c"walls").resolve_child(c.wall);
        let existing = drawing.field(c"openings").resolve_child(c.existing);
        if wall.is_null() || (!c.existing.is_null() && existing.is_null()) {
            return false;
        }
        OpeningCandidate {
            drawing,
            wall,
            existing,
            draft,
            fit: c.fit,
        }
        .pending()
    };
    unsafe { PendingOpening::place(pending) }
}

#[test]
fn pending_openings_require_their_original_host_and_cut() {
    with_test_editor(|| {
        let mut plan = json::Owned::from_bytes(
            br#"{
            "walls":[{"id":"w","a":{},"b":{"x":240},"height":100,"thickness":4}],
            "openings":[{"id":"o","kind":"opening","width":42,"offset":60,"wallId":"w"}],
            "layerLocks":{}
        }"#,
        )
        .unwrap();
        let editor = app();
        let doc = Document {
            plan: plan.as_mut_ptr(),
            ..editor.doc.get()
        };
        let _restore = TemporaryCell::new(&editor.doc, doc);
        let library = json::Owned::from_bytes(
            br#"{
            "styles":[{"id":"hinged","family":"hinged","kind":"door"}]
        }"#,
        )
        .unwrap();
        let proposal = |drawing: PlanRef<'_>, x| {
            let faces = DetectedFaces::new(drawing, c"");
            let tool = OpeningTool {
                drawing,
                library: library.view(),
                faces: FaceView::detected(&faces),
                tool: DOOR,
                variant: DOOR,
                style: library.view().field(c"styles").at(0),
                options: PlanRef::empty(),
            };
            tool.candidate(Some(0), v(x, 0.), None, 0, 1.)
                .pending()
                .unwrap()
        };
        for group in [c"walls", c"openings"] {
            let placement = proposal(plan.view(), 60.);
            let before = plan.view().stamp(0);
            let same = plan.view().field(group).at(0).duplicate().unwrap();
            let _prior = plan.edit().field(group).exchange(0, same).unwrap();
            assert_eq!(placement.apply(plan.edit()), None);
            assert_eq!(before, plan.view().stamp(0));
        }
        let placement = proposal(plan.view(), 180.);
        plan.edit().field(c"layerLocks").set_flag(c"walls", true);
        assert_eq!(placement.apply(plan.edit()), None);
        plan.edit().field(c"layerLocks").unset(c"walls");
        let placement = proposal(plan.view(), 60.);
        plan.edit()
            .field(c"openings")
            .at(0)
            .set_number(c"width", 52.);
        assert_eq!(placement.apply(plan.edit()), None);
        let placement = proposal(plan.view(), 60.);
        assert_eq!(placement.apply(plan.edit()), Some((0, true)));
        let door = plan.view().field(c"openings").at(0);
        assert!(door.is(c"kind", c"door"));
        assert_eq!(door.num(c"width"), 52.);
        assert_eq!(door.id(), c"o");
        let placement = proposal(plan.view(), 180.);
        assert_eq!(placement.apply(plan.edit()), Some((1, true)));
        assert_eq!(plan.view().field(c"openings").count(), 2);
    });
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

/// An opening has at most twelve projected sections. The last station
/// closes the final section and belongs to both plan and model views.
pub(crate) struct BayProfile {
    stations: [V; 13],
    sections: usize,
}

impl BayProfile {
    pub(crate) fn read(item: PlanRef<'_>, details: PlanRef<'_>) -> Option<Self> {
        let family = details.text(c"family");
        let bow = family == c"bow";
        if !bow && !choice_listed(c"bay|box|garden", family) {
            return None;
        }
        let width = item.num(c"width");
        let mut depth = clamp(details.number(c"bayDepth", 16.), 4., 48.);
        let sections = if bow {
            clamp(round(details.number(c"bowSections", 5.)), 2., 12.) as usize
        } else {
            3
        };
        let mut stations = [V::default(); 13];
        if bow && width <= 4. {
            for (i, p) in stations[..=sections].iter_mut().enumerate() {
                *p = v(width * (i as f64 / sections as f64 - 0.5), 0.);
            }
        } else if bow {
            let rise = clamp(depth, 0.25, width * 0.5 - 1.);
            let radius = width * width / (8. * rise) + rise * 0.5;
            let start = atan2(radius - rise, -width * 0.5);
            let end = std::f64::consts::PI - start;
            for (i, p) in stations[..=sections].iter_mut().enumerate() {
                let angle = start + (end - start) * i as f64 / sections as f64;
                *p = v(radius * cos(angle), (rise - radius) + radius * sin(angle));
            }
        } else {
            let degrees = if family == c"garden" {
                90.
            } else {
                clamp(details.num(c"bayAngle"), 15., 90.)
            };
            let angle = degrees * std::f64::consts::PI / 180.;
            let mut run = if angle >= std::f64::consts::FRAC_PI_2 - 1e-6 {
                0.
            } else {
                depth / tan(angle)
            };
            let limit = fmax(0., (width - 12.) * 0.5);
            if run > limit {
                run = limit;
                depth = run * tan(angle);
            }
            stations[1] = v(run - width * 0.5, depth);
            stations[2] = v(width * 0.5 - run, depth);
        }
        stations[0] = v(-width * 0.5, 0.);
        stations[sections] = v(width * 0.5, 0.);
        Some(Self { stations, sections })
    }

    pub(crate) fn sections(&self) -> i32 {
        self.sections as i32
    }
    pub(crate) fn stations(&self) -> &[V] {
        &self.stations[..=self.sections]
    }
}

pub(crate) fn bay_section_style(details: PlanRef<'_>, i: i32, n: i32) -> &'static CStr {
    if details.is(c"family", c"garden") {
        return c"window-fixed";
    }
    let key = if n >= 3 && (i == 0 || i == n - 1) {
        c"baySides"
    } else {
        c"bayCenter"
    };
    match details.text(key).to_bytes() {
        b"casement" => c"window-casement",
        b"double-hung" => c"double-hung",
        b"single-hung" => c"window-single-hung",
        b"awning" => c"window-awning",
        _ => c"window-fixed",
    }
}

/// # Safety
/// The opening and details are readable. Supply storage for 13 points.
/// Only the section count plus one points are written on success.
#[no_mangle]
pub unsafe extern "C" fn bay_profile(o: *mut Json, r: *mut Json, points: *mut V) -> i32 {
    if points.is_null() {
        return 0;
    }
    let Some(profile) = (unsafe { BayProfile::read(PlanRef::from_raw(o), PlanRef::from_raw(r)) })
    else {
        return 0;
    };
    let source = profile.stations();
    // SAFETY: the profile contains at most 13 stations on the local stack.
    unsafe { points.copy_from_nonoverlapping(source.as_ptr(), source.len()) };
    profile.sections()
}

/// # Safety
/// The detail tree must be null or readable. Returns static text.
#[no_mangle]
pub unsafe extern "C" fn bay_style(r: *mut Json, i: i32, n: i32) -> *mut i8 {
    bay_section_style(unsafe { PlanRef::from_raw(r) }, i, n)
        .as_ptr()
        .cast_mut()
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

/// All panel distances use the same wall centerline in plan and 3D.
/// The ABI reserves eight slots. The widest supported combination has
/// three double-hung windows and produces six moving leaves.
#[derive(Default)]
pub(crate) struct OpeningPanels {
    leaves: [Leaf; 8],
    count: usize,
}

impl OpeningPanels {
    pub(crate) fn as_slice(&self) -> &[Leaf] {
        &self.leaves[..self.count]
    }

    pub(crate) fn read(
        plan: PlanRef<'_>,
        style: PlanRef<'_>,
        wall: PlanRef<'_>,
        item: PlanRef<'_>,
        r: PlanRef<'_>,
        exterior: i32,
        three: bool,
    ) -> Self {
        let mut panels = Self::default();
        let family = style.text(c"family");
        let door = item.is(c"kind", c"door");
        let casement = family == c"casement";
        let slider = family == c"sliding";
        let win_slide = family == c"win-sliding";
        let bypass = family == c"bypass";
        let barn = family == c"barn";
        let pocket = family == c"pocket";
        let fold = family == c"bifold";
        let garage = family == c"garage";
        let shower = family == c"shower";
        let entry = family == c"entry";
        let swing = choice_listed(c"hinged|double|entry|shower", family);
        let sash = choice_listed(c"single-hung|double-hung", family);
        if !(swing
            || fold
            || garage
            || pocket
            || slider
            || bypass
            || win_slide
            || sash
            || barn
            || casement
            || family == c"fixed-door"
            || choice_listed(c"awning|hopper", family))
        {
            return panels;
        }
        let open = r.flag(if three { c"showOpen3d" } else { c"showOpen2d" });
        let pair = r.flag(c"pair");
        let at_b = item.flag(c"hingeAtB");
        let width = item.num(c"width");
        let height = item.num(c"height");
        let center = item.num(c"offset");
        let half = wall.num(c"thickness") * 0.5;
        let frame = if !door {
            r.number(c"frameWidth", 1.5)
        } else if slider {
            1.5
        } else if shower {
            1.
        } else {
            0.75
        };
        let jamb = clamp(frame, 0.01, fmin(width, height) * 0.24);
        let side = if item.flag(c"swingRight") { -1. } else { 1. };
        let pct = if open {
            clamp(r.num(c"openPct") * 0.01, 0., 1.)
        } else {
            0.
        };
        let angle = if open {
            clamp(
                r.num(c"openAngle"),
                0.,
                if casement || pair { 90. } else { 180. },
            ) * std::f64::consts::PI
                / 180.
        } else {
            0.
        };
        let clear = width - 2. * jamb;
        if clear <= 0. || height <= 0. {
            return panels;
        }
        let first = center - clear * 0.5;
        let axis = unit(wall.direction());
        let normal = perp(axis);
        let cells = if sash {
            1 + usize::from(width > 54.) + usize::from(width > 96.)
        } else {
            clamp(style.number(c"panels", 1.), 1., 3.) as usize
        };
        let n = if fold {
            clamp(r.num(c"bifoldPanels"), 2., 4.) as usize
        } else if sash {
            2 * cells
        } else if pair {
            2
        } else {
            cells
        };
        if n == 0 || n > panels.leaves.len() || cells == 0 {
            return panels;
        }
        panels.count = n;
        let entry_width = if clear >= 52. {
            fmin(36., clear - 25.)
        } else {
            clear
        };
        let mut high = height - jamb;
        if entry && height >= 92. {
            high = fmin(80., high - 10.);
        }
        if (sash || casement || family == c"awning" || entry) && r.num(c"rise") > 0. {
            high = fmin(high, fmax(jamb, r.num(c"spring") - 1.));
        }
        let exterior = f64::from(exterior);
        for (i, leaf) in panels.leaves[..n].iter_mut().enumerate() {
            leaf.low = if door { r.num(c"undercut") } else { jamb };
            leaf.high = high;
            leaf.glass = !door
                || slider
                || shower
                || style.is(c"design", c"full-lite")
                || style.is(c"design", c"glass-slab");
            let mut span = clear / n as f64;
            let mut x = first + span * i as f64;
            let mut z = 0.;
            let mut right = if n == 1 { at_b } else { i * 2 >= n };
            if fold {
                right = if n == 4 { i >= 2 } else { at_b };
                let sign = if right { -1. } else { 1. };
                let seg = fmax(0.01, span - 0.1);
                let alpha = if !three && open && angle < std::f64::consts::PI / 18. {
                    std::f64::consts::PI / 6.
                } else {
                    fmin(85. * std::f64::consts::PI / 180., angle)
                };
                let forward = sign * seg * cos(alpha);
                let out = side * seg * sin(alpha);
                x = if right { first + clear } else { first } + (i % 2) as f64 * forward;
                z = side * (half - 1.25) + (i % 2) as f64 * out;
                leaf.a = add(wall.along(x), mul(normal, z));
                leaf.b = add(
                    add(leaf.a, mul(axis, forward)),
                    mul(normal, if i % 2 != 0 { -out } else { out }),
                );
                leaf.closed = leaf.b;
                leaf.high = fmax(0., high - 1.25);
                continue;
            }
            if casement || sash {
                let cell = if sash { i / 2 } else { i };
                let mull = fmin(if sash { 2. } else { 1.75 }, clear * 0.15);
                span = (clear - mull * (cells - 1) as f64) / cells as f64;
                x = first + cell as f64 * (span + mull);
                z = exterior * clamp(half - 2.5, 0., half);
            }
            if swing || casement {
                if entry {
                    span = entry_width;
                    x = center - span * 0.5;
                }
                if pair && r.flag(c"swingFromCenter") {
                    right = !right;
                }
                z = if casement {
                    z + exterior * 0.9
                } else {
                    side * if shower {
                        0.19
                    } else {
                        fmax(0., half - if entry { 0.5 } else { 0. })
                    }
                };
                let sign = if casement { exterior } else { side };
                let mut sweep = angle;
                let pair_swing = r.text(c"pairSwing");
                if pair && pair_swing != c"both" && !pair_swing.is_empty() {
                    let left = (i == 1) == (side > 0.);
                    if left != (pair_swing == c"left") {
                        sweep = 0.;
                    }
                }
                if casement && cells == 3 && i == 1 {
                    sweep = 0.;
                }
                leaf.sweep = sign * if right { -1. } else { 1. } * sweep;
                leaf.a = add(
                    wall.along(x + if right { span } else { 0. }),
                    mul(normal, z),
                );
                leaf.closed = add(
                    wall.along(x + if right { 0. } else { span }),
                    mul(normal, z),
                );
                leaf.b = add(leaf.a, rotate(sub(leaf.closed, leaf.a), leaf.sweep));
                continue;
            }

            if pocket {
                let sign = if right { 1 } else { -1 };
                x += f64::from(sign)
                    * fmin(
                        span * pct,
                        fmax(0., opening_space(plan, wall, item, sign) - 1.),
                    );
            } else if slider || win_slide || bypass {
                let overlap = fmin(if slider { 1.75 } else { 1.5 }, span * 0.45);
                span = (clear + overlap * (n - 1) as f64) / n as f64;
                x = first + i as f64 * (span - overlap);
                let active = usize::from(slider && (n == 3 || at_b));
                let moving = if win_slide { i != 1 } else { i == active };
                if win_slide && n == 3 {
                    let edge = clear * 0.25 + overlap * 0.5;
                    x = first
                        + match i {
                            0 => 0.,
                            1 => edge - overlap,
                            _ => clear - edge,
                        };
                    span = if i == 1 { clear * 0.5 + overlap } else { edge };
                }
                if moving {
                    x += if i != 0 { -1. } else { 1. } * pct * (span - overlap);
                }
                z = if moving { -exterior } else { exterior } * if slider { 1. } else { 0.85 };
            } else if barn {
                let (lo, _) = wall_stretch_at(plan, wall, center);
                span = width + 4.;
                x = center - span * 0.5 + if at_b { 1. } else { -1. } * pct * span;
                z = side * ((half + 3.6) - r.num(c"thickness") * 0.5);
                leaf.low = 0.75;
                leaf.high = fmax(
                    24.,
                    fmin(
                        height + 2.,
                        wall_height_at(wall, lo) - item.num(c"sill") - 9.,
                    ),
                );
            } else if sash {
                let mid = jamb + (high - jamb) * clamp(r.num(c"bottomSash"), 20., 80.) * 0.01;
                let lift = pct * fmax(0., fmin(high - mid, mid - jamb - 2. * r.num(c"sashWidth")));
                leaf.low = if i % 2 != 0 { mid - 0.6 } else { jamb + lift };
                leaf.high = if i % 2 != 0 {
                    high
                } else {
                    fmin(high, mid + 0.6 + lift)
                };
                z += exterior * if i % 2 != 0 { 0.85 } else { -0.85 };
            } else if garage {
                leaf.low = high * pct;
                z = -exterior * (half + 1.);
            }
            leaf.a = add(wall.along(x), mul(normal, z));
            leaf.b = add(leaf.a, mul(axis, span));
            leaf.closed = leaf.b;
        }
        panels
    }

    /// # Safety
    /// Supply null or room for eight leaves as specified by the native ABI.
    unsafe fn write(&self, out: *mut Leaf) -> i32 {
        if out.is_null() {
            return 0;
        }
        let source = self.as_slice();
        // SAFETY: only the active prefix of our fixed-size record is copied.
        unsafe { out.copy_from_nonoverlapping(source.as_ptr(), source.len()) };
        source.len() as i32
    }
}

/// # Safety
/// The input nodes must be null or readable. Supply room for eight leaves.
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
    let panels = unsafe {
        OpeningPanels::read(
            PlanRef::from_raw(p),
            PlanRef::from_raw(def),
            PlanRef::from_raw(w),
            PlanRef::from_raw(o),
            PlanRef::from_raw(r),
            exterior,
            three,
        )
    };
    unsafe { panels.write(leaves) }
}

/// # Safety
/// The supplied style, wall, opening and current editor plan and faces are
/// readable. Supply room for eight leaves.
#[no_mangle]
pub unsafe extern "C" fn opening_leaves(
    def: *mut Json,
    w: *mut Json,
    o: *mut Json,
    three: bool,
    leaves: *mut Leaf,
) -> i32 {
    if !editor_available() || leaves.is_null() {
        return 0;
    }
    let (drawing, style, wall, item) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(def),
            PlanRef::from_raw(w),
            PlanRef::from_raw(o),
        )
    };
    let details = resolved_opening(drawing.settings(), style, item);
    let side = unsafe { read_opening_sides(scene_library(), plan(), app().faces.as_ptr(), w, o) }
        .direction;
    let panels = OpeningPanels::read(drawing, style, wall, item, details.view(), side, three);
    unsafe { panels.write(leaves) }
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
        begin_variant(
            if cmd == SLIDING_DOOR || cmd == GARAGE_DOOR {
                DOOR
            } else {
                WINDOW_TOOL
            },
            cmd,
            None,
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

fn opening_styles(library: PlanRef<'_>, item: PlanRef<'_>, families: Option<&CStr>) -> json::Owned {
    let mut choices = json::Owned::empty_array();
    for style in library.field(c"styles").children() {
        if style.is(c"kind", item.text(c"kind"))
            && families.is_none_or(|allowed| choice_listed(allowed, style.text(c"family")))
        {
            let mut row = json::Owned::empty_object();
            row.edit().set_text(c"label", style.text(c"label"));
            row.edit().set_text(c"hint", c"");
            row.edit().set_text(c"id", style.id());
            choices.edit().append_owned(row);
        }
    }
    choices
}

#[derive(Clone, Copy)]
enum OpeningForm {
    Defaults(&'static OpeningType),
    Wall(f64),
    Component,
}

impl OpeningForm {
    fn families(self) -> Option<&'static CStr> {
        match self {
            Self::Defaults(ty) => Some(ty.families),
            _ => None,
        }
    }

    fn wall_length(self) -> f64 {
        if let Self::Wall(length) = self {
            length
        } else {
            0.
        }
    }

    fn title(self, item: PlanRef<'_>) -> Vec<u16> {
        if let Self::Defaults(ty) = self {
            return format!("{} Defaults", ty.label.to_string_lossy())
                .encode_utf16()
                .collect();
        }
        match item.text(c"kind").to_bytes() {
            b"door" => wide_str!("Door Specification").to_vec(),
            b"window" => wide_str!("Window Specification").to_vec(),
            _ => wide_str!("Opening Specification").to_vec(),
        }
    }
}

struct OpeningEditor {
    title: Vec<u16>,
    fields: InspectorFields,
    resolved: json::Owned,
}

impl OpeningEditor {
    fn new(rules: OpeningRules<'_>, item: PlanRef<'_>, mode: OpeningForm) -> Self {
        let def = rules.style(item);
        let door = item.is(c"kind", c"door");
        let floor_opening = door || (!item.is(c"kind", c"window") && item.num(c"sill") < 1.);
        let clearance = if floor_opening { 1. } else { 0.5 };
        let mut fields = InspectorFields::default();
        fields
            .add(wide_str!("General"), c"style", wide_str!("Style"), CHOICE)
            .items(opening_styles(rules.library, item, mode.families()));
        fields
            .add(wide_str!("General"), c"width", wide_str!("Width"), POSITIVE)
            .range(36.0, 0.1, 10000.0);
        fields
            .add(
                wide_str!("General"),
                c"height",
                wide_str!("Height"),
                POSITIVE,
            )
            .range(80.0, 0.1, 10000.0);
        fields
            .add(
                wide_str!("General"),
                c"sill",
                wide_str!("Height above floor"),
                DISTANCE,
            )
            .range(0.0, 0.0, 10000.0);
        fields.add(
            wide_str!("General"),
            c"hingeAtB",
            wide_str!("Hinge on opposite jamb"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("General"),
            c"swingRight",
            wide_str!("Reverse swing"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("General"),
            c"reverseSides",
            wide_str!("Reverse inside and outside"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("General"),
            c"labelText",
            wide_str!("Plan label"),
            LABEL,
        );
        fields
            .add(
                wide_str!("Operation"),
                c"showOpen2d",
                wide_str!("Open in plan"),
                CHECK_BOX,
            )
            .initial(f64::from(door || def.is(c"family", c"casement")));
        fields
            .add(
                wide_str!("Operation"),
                c"showOpen3d",
                wide_str!("Open in 3D"),
                CHECK_BOX,
            )
            .initial(f64::from(door));
        fields
            .add(
                wide_str!("Operation"),
                c"openAngle",
                wide_str!("Swing angle (degrees)"),
                REAL_VALUE,
            )
            .range(def.number(c"openAngle", 90.), 0., 180.);
        fields
            .add(
                wide_str!("Operation"),
                c"openPct",
                wide_str!("Slide open (%)"),
                REAL_VALUE,
            )
            .range(def.number(c"openPct", 50.), 0., 100.);
        fields
            .add(
                wide_str!("Operation"),
                c"doorPanels",
                wide_str!("Door panels"),
                CHOICE,
            )
            .options(c"auto=Automatic|single=Single|double=Double");
        fields
            .add(
                wide_str!("Operation"),
                c"pairSwing",
                wide_str!("Swing leaves"),
                CHOICE,
            )
            .options(c"both=Both|left=Left|right=Right");
        fields.add(
            wide_str!("Operation"),
            c"swingFromCenter",
            wide_str!("Hinge at center"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Operation"),
                c"thickness",
                wide_str!("Panel thickness"),
                POSITIVE,
            )
            .range(1.75, 0.25, 4.0);
        fields
            .add(
                wide_str!("Operation"),
                c"undercut",
                wide_str!("Bottom gap"),
                DISTANCE,
            )
            .range(0.5, 0.0, 12.0);
        fields.add(
            wide_str!("Operation"),
            c"swingBoth",
            wide_str!("Swing both ways"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Operation"),
                c"topEdge",
                wide_str!("Top edge in plan"),
                CHOICE,
            )
            .options(c"auto=Automatic|show=Show|hide=Hide");
        fields
            .add(
                wide_str!("Operation"),
                c"bottomSash",
                wide_str!("Bottom sash (%)"),
                REAL_VALUE,
            )
            .range(50.0, 20.0, 80.0);
        fields
            .add(
                wide_str!("Frame and trim"),
                c"frameWidth",
                wide_str!("Frame width"),
                POSITIVE,
            )
            .range(1.5, 0.5, 6.0);
        fields
            .add(
                wide_str!("Frame and trim"),
                c"sashWidth",
                wide_str!("Sash width"),
                POSITIVE,
            )
            .range(1.75, 0.5, 6.0);
        fields
            .add(
                wide_str!("Frame and trim"),
                c"casing.style",
                wide_str!("Casing"),
                CHOICE,
            )
            .options(
                c"flat=Flat|none=None|colonial=Colonial|craftsman=Craftsman|brickmould=Brickmould",
            );
        fields
            .add(
                wide_str!("Frame and trim"),
                c"casing.width",
                wide_str!("Casing width"),
                POSITIVE,
            )
            .range(3.5, 0.5, 16.0);
        fields
            .add(
                wide_str!("Frame and trim"),
                c"casing.interior",
                wide_str!("Interior casing"),
                CHECK_BOX,
            )
            .initial(1.0);
        fields
            .add(
                wide_str!("Frame and trim"),
                c"casing.exterior",
                wide_str!("Exterior casing"),
                CHECK_BOX,
            )
            .initial(1.0);
        fields
            .add(
                wide_str!("Frame and trim"),
                c"casing.extStyle",
                wide_str!("Exterior profile"),
                CHOICE,
            )
            .options(
                c"flat=Flat|none=None|colonial=Colonial|craftsman=Craftsman|brickmould=Brickmould",
            );
        fields
            .add(
                wide_str!("Frame and trim"),
                c"casing.extWidth",
                wide_str!("Exterior casing width"),
                POSITIVE,
            )
            .range(2.0, 0.5, 16.0);
        fields
            .add(
                wide_str!("Frame and trim"),
                c"sillTrim",
                wide_str!("Sill trim"),
                CHOICE,
            )
            .options(
                c"auto=Automatic|none=None|stool-apron=Stool and apron|exterior=Exterior|both=Both",
            );
        fields.add(wide_str!("Frame and trim"),c"arch.type",wide_str!("Arch"),CHOICE).options(c"none=None|round=Round|elliptical=Elliptical|gothic=Gothic|tudor=Tudor|segment=Segmental");
        fields
            .add(
                wide_str!("Frame and trim"),
                c"arch.rise",
                wide_str!("Arch rise"),
                POSITIVE,
            )
            .range(12.0, 0.1, 1000.0);
        fields
            .add(
                wide_str!("Glass and hardware"),
                c"glass",
                wide_str!("Glass"),
                CHOICE,
            )
            .options(c"clear=Clear|frosted=Frosted|tinted=Tinted");
        fields
            .add(
                wide_str!("Glass and hardware"),
                c"opaqueGlass",
                wide_str!("Opaque glass"),
                CHOICE,
            )
            .options(c"auto=Automatic|opaque=Always|transparent=Never");
        fields
            .add(
                wide_str!("Glass and hardware"),
                c"lites",
                wide_str!("Grid pattern"),
                CHOICE,
            )
            .options(
                c"none=None|colonial=Colonial|prairie=Prairie|craftsman=Craftsman|diamond=Diamond",
            );
        fields
            .add(
                wide_str!("Glass and hardware"),
                c"liteCols",
                wide_str!("Columns"),
                INTEGER,
            )
            .range(3.0, 1.0, 12.0);
        fields
            .add(
                wide_str!("Glass and hardware"),
                c"liteRows",
                wide_str!("Rows"),
                INTEGER,
            )
            .range(2.0, 1.0, 12.0);
        fields
            .add(
                wide_str!("Glass and hardware"),
                c"muntinWidth",
                wide_str!("Divider width"),
                POSITIVE,
            )
            .range(0.75, 0.25, 3.0);
        fields.add(
            wide_str!("Glass and hardware"),
            c"topSashOnly",
            wide_str!("Top sash only"),
            CHECK_BOX,
        );
        fields.add(wide_str!("Glass and hardware"),c"hardware",wide_str!("Hardware finish"),CHOICE).options(c"nickel=Nickel|chrome=Chrome|black=Black|bronze=Bronze|brass=Brass|stainless=Stainless|galvanized=Galvanized");
        fields
            .add(
                wide_str!("Treatments"),
                c"shutters.style",
                wide_str!("Shutters"),
                CHOICE,
            )
            .options(c"none=None|louvered=Louvered|panel=Panel|board=Board");
        fields
            .add(
                wide_str!("Treatments"),
                c"shutters.width",
                wide_str!("Shutter width (0 = auto)"),
                DISTANCE,
            )
            .range(0.0, 0.0, 120.0);
        fields.add(wide_str!("Treatments"),c"treatment.kind",wide_str!("Window treatment"),CHOICE).options(c"none=None|curtains=Curtains|curtains-valance=Curtains with valance|blinds=Blinds|shade=Shade|valance=Valance");
        fields
            .add(
                wide_str!("Treatments"),
                c"treatment.color",
                wide_str!("Color (#RRGGBB)"),
                HEX_COLOR,
            )
            .options(c"#DDD9CD");
        fields.add(
            wide_str!("Treatments"),
            c"lintel.interior",
            wide_str!("Interior lintel"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("Treatments"),
            c"lintel.exterior",
            wide_str!("Exterior lintel"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Treatments"),
                c"lintel.width",
                wide_str!("Lintel height"),
                POSITIVE,
            )
            .range(4.0, 0.01, 100.0);
        fields
            .add(
                wide_str!("Treatments"),
                c"lintel.extend",
                wide_str!("Lintel extension"),
                DISTANCE,
            )
            .range(0.0, 0.0, 100.0);
        fields.add(wide_str!("Curtains and blinds"),c"treatments.curtains",wide_str!("Curtains"),CHOICE).options(c"none=None|panels=Drapery panels (open)|panels-closed=Drapery panels (closed)|valance=Drapes with valance|sheers=Sheers with drapes|cafe=Cafe curtains");
        fields
            .add(
                wide_str!("Curtains and blinds"),
                c"treatments.floor",
                wide_str!("Height off floor"),
                DISTANCE,
            )
            .range(0.5, 0.0, 120.0);
        fields
            .add(
                wide_str!("Curtains and blinds"),
                c"treatments.above",
                wide_str!("Height above casing"),
                DISTANCE,
            )
            .range(4.0, 0.0, 48.0);
        fields.add(wide_str!("Curtains and blinds"),c"treatments.blinds",wide_str!("Blinds"),CHOICE).options(c"none=None|mini-blinds=Mini blinds|blinds=Faux wood blinds|vertical=Vertical blinds|roller=Roller shade|roman=Roman shade|cellular=Cellular shade");
        fields
            .add(
                wide_str!("Curtains and blinds"),
                c"treatments.lowered",
                wide_str!("Lowered or closed (%)"),
                REAL_VALUE,
            )
            .range(blind_default_for(item), 0., 100.);
        fields
            .add(
                wide_str!("Rough opening"),
                c"roSide",
                wide_str!("Clearance per jamb"),
                DISTANCE,
            )
            .range(clearance, 0., 12.);
        fields
            .add(
                wide_str!("Rough opening"),
                c"roTop",
                wide_str!("Clearance above"),
                DISTANCE,
            )
            .range(item.number(c"roSide", clearance), 0., 12.);
        fields
            .add(
                wide_str!("Rough opening"),
                c"roBottom",
                wide_str!("Clearance below"),
                DISTANCE,
            )
            .range(if floor_opening { 0. } else { 0.5 }, 0., 12.);
        fields
            .add(
                wide_str!("Rough opening"),
                c"headerSize",
                wide_str!("Header lumber"),
                CHOICE,
            )
            .options(c"=Automatic|2x4|2x6|2x8|2x10|2x12");
        fields
            .add(
                wide_str!("Rough opening"),
                c"trimmers",
                wide_str!("Trimmers per side"),
                INTEGER,
            )
            .range(if item.num(c"width") > 72. { 2. } else { 1. }, 0., 4.);
        fields
            .add(
                wide_str!("Rough opening"),
                c"kings",
                wide_str!("King studs per side"),
                INTEGER,
            )
            .range(1.0, 0.0, 4.0);
        fields.add(
            wide_str!("Schedule"),
            c"tempered",
            wide_str!("Tempered glass"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("Schedule"),
            c"fireDoor",
            wide_str!("Fire door"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("Schedule"),
            c"egress",
            wide_str!("Egress window"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Schedule"),
                c"uFactor",
                wide_str!("U-factor"),
                REAL_VALUE,
            )
            .range(0.3, 0.0, 2.0);
        fields
            .add(
                wide_str!("Schedule"),
                c"shgc",
                wide_str!("Solar heat gain coefficient"),
                REAL_VALUE,
            )
            .range(0.4, 0.0, 1.0);
        fields
            .add(
                wide_str!("Specialty"),
                c"bayDepth",
                wide_str!("Bay depth"),
                POSITIVE,
            )
            .range(18.0, 4.0, 48.0);
        fields
            .add(
                wide_str!("Specialty"),
                c"bayAngle",
                wide_str!("Bay angle (degrees)"),
                REAL_VALUE,
            )
            .range(45.0, 15.0, 90.0);
        fields
            .add(
                wide_str!("Specialty"),
                c"bowSections",
                wide_str!("Bow sections"),
                INTEGER,
            )
            .range(5.0, 2.0, 12.0);
        fields
            .add(
                wide_str!("Specialty"),
                c"bayLabel",
                wide_str!("Bay and bow labels"),
                CHOICE,
            )
            .options(c"single=Whole unit|components=Each window|none=No labels");
        fields.add(wide_str!("Specialty"),c"bayCenter",wide_str!("Center windows"),CHOICE).options(c"fixed=Fixed|double-hung=Double hung|single-hung=Single hung|casement=Casement|awning=Awning");
        fields.add(wide_str!("Specialty"),c"baySides",wide_str!("Side windows"),CHOICE).options(c"double-hung=Double hung|fixed=Fixed|single-hung=Single hung|casement=Casement|awning=Awning");
        fields
            .add(
                wide_str!("Specialty"),
                c"nicheDepth",
                wide_str!("Niche depth"),
                POSITIVE,
            )
            .range(3.0, 1.0, 24.0);
        fields.add(wide_str!("Specialty"), c"garagePanel", wide_str!("Garage panels"), CHOICE)
            .options(c"raised=Raised|long=Long raised|grooved=Grooved|shaker=Shaker|crossbuck=Carriage crossbuck|plank=Horizontal planks|flush=Flush");
        fields
            .add(
                wide_str!("Specialty"),
                c"garageLayout",
                wide_str!("Garage window position"),
                CHOICE,
            )
            .options(c"top=Top row|left=Left stack|right=Right stack|all=Full view");
        fields.add(
            wide_str!("Specialty"),
            c"garageWindows",
            wide_str!("Garage windows"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Placement"),
                c"offset",
                wide_str!("Center from wall start"),
                DISTANCE,
            )
            .range(0., 0., mode.wall_length());

        let mut resolved = rules.details(item);
        let mut arch = json::Owned::empty_object();
        arch.edit().set_text(c"type", resolved.view().text(c"arch"));
        let rise = resolved.view().num(c"rise");
        arch.edit()
            .set_number(c"rise", if rise > 0. { rise } else { 12. });
        resolved.edit().replace(c"arch", arch);
        resolved.edit().set_text(c"style", def.id());
        resolved.edit().set_text(c"topEdge", c"auto");
        for key in [c"liteRows", c"liteCols"] {
            if resolved.view().num(key) == 0. {
                resolved.edit().unset(key);
            }
        }

        let defaults = matches!(mode, OpeningForm::Defaults(_));
        let modern = treatment_supported(item, def);
        let hide_legacy = !defaults
            && modern
            && !item.has(c"treatment")
            && resolved.view().field(c"treatment").is(c"kind", c"none");
        fields.retain(|key| {
            if defaults && (!allowed_default(key) || (door && key == c"sill")) {
                return false;
            }
            match key.to_bytes() {
                b"offset" => matches!(mode, OpeningForm::Wall(_)),
                b"roBottom" => !floor_opening,
                path if path.starts_with(b"treatments.") => modern,
                path if path.starts_with(b"treatment.") => !hide_legacy,
                _ => true,
            }
        });
        Self {
            title: mode.title(item),
            fields,
            resolved,
        }
    }

    /// # Safety
    /// Use on the editor thread. No current plan or catalog borrows may
    /// cross dispatch. The inspector sees only private trees and fields.
    unsafe fn edit(mut self, draft: &mut json::Owned) -> bool {
        let options = Inspector {
            defaults: self.resolved.as_mut_ptr(),
            ..Default::default()
        };
        if !unsafe { self.fields.edit_using(&self.title, draft, options) } {
            return false;
        }
        for key in [c"casing", c"shutters", c"lintel", c"treatment", c"arch"] {
            let initial = self.resolved.view().field(key);
            let mut target = draft.edit().into_field(key);
            if initial.kind() == OBJECT && target.view().kind() == OBJECT {
                for field in initial.children() {
                    let Some(name) = field.key() else { continue };
                    if !target.view().has(name) {
                        target.copy_value(name, field);
                    }
                }
            }
        }
        true
    }
}

enum TypeChoice {
    Direct(i32),
    Choose(ChoicePrompt),
}

fn type_prompt(library: PlanRef<'_>, cmd: i32) -> TypeChoice {
    let edit = wide_str!("Edit");
    if cmd == 0 {
        let rows = OPENING_TYPES
            .iter()
            .enumerate()
            .map(|(index, ty)| {
                ListChoice::new(
                    ty.label,
                    c"Choose a style, size and shared options for this type.",
                    index as i32,
                    true,
                )
            })
            .collect();
        return TypeChoice::Choose(ChoicePrompt::new(
            wide_str!("Door and Window Defaults"),
            rows,
            0,
            edit,
        ));
    }
    let style = if (STYLES..UNITS_MENU).contains(&cmd) {
        library.field(c"styles").at(cmd - STYLES)
    } else {
        PlanRef::empty()
    };
    let interior = placement_type(cmd, cmd, style, false);
    let exterior = placement_type(cmd, cmd, style, true);
    if interior == exterior {
        return TypeChoice::Direct(interior);
    }
    let rows = [
        (interior, c"For doors in interior walls."),
        (exterior, c"For doors in exterior walls."),
    ]
    .into_iter()
    .filter_map(|(index, hint)| {
        let ty = OPENING_TYPES.get(usize::try_from(index).ok()?)?;
        Some(ListChoice::new(ty.label, hint, index, true))
    })
    .collect();
    TypeChoice::Choose(ChoicePrompt::new(wide_str!("Door Defaults"), rows, 0, edit))
}

/// # Safety
/// The editor thread has a live drawing and catalog. Message dispatch
/// may replace either one while the user chooses the type to edit.
#[no_mangle]
pub unsafe extern "C" fn opening_defaults_for(cmd: i32) {
    let Some(source) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let choice = type_prompt(unsafe { PlanRef::from_raw(scene_library().data) }, cmd);
    let index = match choice {
        TypeChoice::Direct(index) => index,
        TypeChoice::Choose(prompt) => unsafe { prompt.show(null_mut()) },
    };
    if index >= 0 && unsafe { source.current() } {
        unsafe { edit_opening_type(index, source) };
    }
}

/// # Safety
/// A non-null key is terminated and readable until lookup. The editor
/// owns the drawing, which may be replaced during the modal inspector.
#[no_mangle]
pub unsafe extern "C" fn opening_defaults_named(key: *mut i8) {
    if key.is_null() {
        return;
    }
    let name = unsafe { CStr::from_ptr(key) }.to_owned();
    unsafe { edit_named_opening(&name) };
}

/// # Safety
/// A key borrowed from the editor must stay live until this call returns.
pub(crate) unsafe fn edit_named_opening(key: &CStr) {
    let Some(index) = OPENING_TYPES.iter().position(|ty| ty.key == key) else {
        return;
    };
    if let Some(source) = unsafe { PropertyMark::capture() } {
        unsafe { edit_opening_type(index as i32, source) };
    }
}

fn default_opening(
    rules: OpeningRules<'_>,
    index: i32,
) -> Option<(json::Owned, OpeningEditor, &'static CStr)> {
    let ty = OPENING_TYPES.get(usize::try_from(index).ok()?)?;
    let def = rules.library.field(c"styles").find_id(ty.style);
    let mut draft = json::Owned::empty_object();
    {
        let mut row = draft.edit();
        row.set_number(c"width", ty.width);
        row.set_number(c"height", ty.height);
        row.set_number(c"sill", ty.sill);
        row.set_text(c"style", def.id());
        row.merge_from(rules.settings.field(c"openingDefaults").field(ty.key));
        row.set_text(c"kind", def.text(c"kind"));
        if matches!(index, EXT_DOOR | EXT_SLIDER) {
            row.set_text(c"location", c"exterior");
        }
    }
    let editor = OpeningEditor::new(rules, draft.view(), OpeningForm::Defaults(ty));
    Some((draft, editor, ty.key))
}

/// # Safety
/// Run with exclusive access to the current drawing between callbacks.
/// Source identifies the document, selection and contents at command time.
unsafe fn edit_opening_type(index: i32, source: PropertyMark) {
    let prepared = {
        let rules = unsafe {
            OpeningRules::new(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            )
        };
        default_opening(rules, index)
    };
    let Some((mut draft, dialog, key)) = prepared else {
        return;
    };
    if !unsafe { dialog.edit(&mut draft) } || !unsafe { source.current() } {
        return;
    }
    draft.edit().unset(c"kind");
    draft.edit().unset(c"location");
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    drawing
        .field(c"settings")
        .ensure_object(c"openingDefaults")
        .replace(key, draft);
    unsafe { changed(true) };
}

fn component_prompt(library: PlanRef<'_>, parts: PlanRef<'_>) -> ChoicePrompt {
    let mut rows = vec![ListChoice::new(
        c"Unit position",
        c"Move the entire unit along its wall.",
        0,
        true,
    )];
    let styles = library.field(c"styles");
    for (index, part) in parts.children().enumerate() {
        let style = styles.find_id(part.text(c"style"));
        rows.push(ListChoice::new(
            style.text(c"label"),
            c"Edit this component and refit the surrounding unit.",
            (index + 1) as i32,
            true,
        ));
    }
    ChoicePrompt::new(wide_str!("Mulled Unit"), rows, 0, wide_str!("Edit"))
}

fn prepare_opening_edit(
    drawing: PlanRef<'_>,
    index: i32,
    host: i32,
    draft: &mut json::Owned,
    exact: bool,
) -> bool {
    let wall = drawing.field(c"walls").at(host);
    let original = drawing.field(c"openings").at(index);
    let (lo, hi) = wall_stretch_at(drawing, wall, original.num(c"offset"));
    let dimensions = [c"width", c"height", c"sill"];
    let before = dimensions.map(|key| draft.view().num(key));
    if !fit_wall_opening(wall, draft.edit(), lo, hi)
        || (exact
            && dimensions
                .into_iter()
                .zip(before)
                .any(|(key, value)| (value - draft.view().num(key)).abs() > 0.001))
    {
        return false;
    }
    let center = draft.view().num(c"offset");
    if !position_opening_draft(drawing, wall, draft.edit(), center) {
        return false;
    }
    let old = original.field(c"treatments");
    let mut next = draft.edit().into_field(c"treatments");
    if !next.view().is_null() {
        if !old.is_null()
            && old.text(c"blinds") != next.view().text(c"blinds")
            && (old.number(c"lowered", -1.) - next.view().number(c"lowered", -1.)).abs() < 1e-6
        {
            next.unset(c"lowered");
        }
        if [c"blinds", c"curtains"]
            .iter()
            .all(|key| matches!(next.view().text(key).to_bytes(), b"" | b"none"))
        {
            draft.edit().unset(c"treatments");
        }
    }
    true
}

struct PlacedOpening {
    source: PropertyMark,
    cut: DrawingRow,
    wall: DrawingRow,
    length: f64,
    draft: json::Owned,
}

impl PlacedOpening {
    /// # Safety
    /// The editor roots are readable. The supplied identity is looked up
    /// by address, never used as a source pointer.
    unsafe fn capture(drawing: PlanRef<'_>, item: PlanRef<'_>) -> Option<Self> {
        let wall = drawing.field(c"walls").find_id(item.text(c"wallId"));
        Some(Self {
            source: unsafe { PropertyMark::capture() }?,
            cut: DrawingRow::capture(drawing, c"openings", item.as_ptr().cast_mut())?,
            wall: DrawingRow::capture(drawing, c"walls", wall.as_ptr().cast_mut())?,
            length: length(wall.direction()),
            draft: item.duplicate()?,
        })
    }

    /// # Safety
    /// The current editor drawing and selection stores are live.
    unsafe fn locate(&self) -> Option<(i32, i32)> {
        if !unsafe { self.source.current() } {
            return None;
        }
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        Some((self.cut.locate(drawing)?, self.wall.locate(drawing)?))
    }

    /// # Safety
    /// Run on the editor thread with no model borrows across either
    /// modal loop. Component drafts are detached from the full unit.
    unsafe fn edit(&mut self) -> bool {
        let parts = self.draft.view().property(c"mulled.components");
        let component = if parts.count() > 1 {
            let choice = if visiting_specs() {
                0
            } else {
                let prompt =
                    component_prompt(unsafe { PlanRef::from_raw(scene_library().data) }, parts);
                unsafe { prompt.show(null_mut()) }
            };
            if choice < 0 || unsafe { self.locate() }.is_none() {
                return false;
            }
            if choice == 0 {
                let mut fields = InspectorFields::default();
                fields
                    .add(
                        wide_str!("Placement"),
                        c"offset",
                        wide_str!("Center from wall start"),
                        DISTANCE,
                    )
                    .range(0., 0., self.length);
                return unsafe { fields.edit(wide_str!("Mulled Unit"), &mut self.draft) };
            }
            Some(choice - 1)
        } else {
            None
        };
        let rules = unsafe {
            OpeningRules::new(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            )
        };
        if let Some(index) = component {
            let Some(mut part) = parts.at(index).duplicate() else {
                return false;
            };
            let dialog = OpeningEditor::new(rules, part.view(), OpeningForm::Component);
            if !unsafe { dialog.edit(&mut part) } {
                return false;
            }
            if !self
                .draft
                .edit()
                .field(c"mulled")
                .field(c"components")
                .at(index)
                .replace_contents(part)
            {
                return false;
            }
            layout_unit(self.draft.edit());
            true
        } else {
            let dialog =
                OpeningEditor::new(rules, self.draft.view(), OpeningForm::Wall(self.length));
            unsafe { dialog.edit(&mut self.draft) }
        }
    }

    /// # Safety
    /// Require exclusive access to the active drawing until the final
    /// notification. A stale edit must not notify the replacement document.
    unsafe fn publish(mut self) {
        let Some((index, host)) = (unsafe { self.locate() }) else {
            return;
        };
        let fit = prepare_opening_edit(
            unsafe { PlanRef::from_raw(plan()) },
            index,
            host,
            &mut self.draft,
            visiting_specs(),
        );
        if fit {
            let mut row = unsafe { PlanEdit::from_raw(plan()) }
                .into_field(c"openings")
                .into_at(index);
            row.unset(c"treatments");
            row.merge(self.draft);
        }
        unsafe { changed(fit) };
    }
}

/// # Safety
/// Run on the editor thread with live document roots between callbacks.
/// The optional address selects a current opening. Null opens defaults.
#[no_mangle]
pub unsafe extern "C" fn opening_specification(o: *mut Json) -> bool {
    if o.is_null() {
        unsafe { opening_defaults_for(0) };
        return true;
    }
    if !on_editor_thread() {
        return false;
    }
    let edit = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let cuts = drawing.field(c"openings");
        let item = cuts.resolve_child(o);
        if item.is_null() || !cuts.find_id(item.id()).same_node(item) {
            return false;
        }
        unsafe { PlacedOpening::capture(drawing, item) }
    };
    if let Some(mut edit) = edit {
        if unsafe { edit.edit() } {
            unsafe { edit.publish() };
        }
    }
    true
}

/// A new door or window with the drawing's defaults, not yet placed.
pub(crate) fn opening_defaults(
    drawing: PlanRef,
    library: PlanRef,
    faces: &DetectedFaces,
    index: i32,
    offset: f64,
    window: bool,
) -> Option<json::Owned> {
    OpeningTool {
        drawing,
        library,
        faces: FaceView::detected(faces),
        tool: if window { WINDOW_TOOL } else { DOOR },
        variant: 0,
        style: PlanRef::empty(),
        options: PlanRef::empty(),
    }
    .draft(drawing.field(c"walls").at(index), offset)
}

pub(crate) fn import_opening(
    result: &mut json::Owned,
    library: PlanRef,
    faces: &DetectedFaces,
    index: i32,
    offset: f64,
    width: f64,
    window: bool,
) -> bool {
    let drawing = result.view();
    let wall = drawing.field(c"walls").at(index);
    let Some(mut draft) = opening_defaults(drawing, library, faces, index, offset, window) else {
        return false;
    };
    draft.edit().set_number(c"width", width);
    if !position_opening_draft(drawing, wall, draft.edit(), offset)
        || (draft.view().num(c"offset") - offset).abs() > 0.01
    {
        return false;
    }
    result.edit().append_entity(c"openings", None).merge(draft);
    true
}
