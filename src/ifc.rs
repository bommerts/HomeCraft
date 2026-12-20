use crate::*;
use std::collections::HashSet;
use std::ffi::{CStr, CString};
const MAX_ENTITIES: i32 = 500000;
const MAX_PRODUCTS: i32 = 16384;
const MAX_POINTS: i32 = 4096;
/// Entity numbers, in the order they were written.
type Refs = Vec<i32>;
/// The GlobalIds already used in a file, each with its trailing NUL.
type GuidSet = HashSet<[i8; 23]>;
#[derive(Default)]
struct Assembly {
    pub type_: *mut Json,
    pub set: i32,
    pub thickness: f64,
    pub walls: [Refs; 2],
}
#[derive(Default)]
struct Writer {
    pub file: *mut c_void,
    pub options: *mut Json,
    pub materials: *mut Json,
    pub sets: Vec<Assembly>,
    pub history: i32,
    pub site: i32,
    pub site_pl: i32,
    pub level_index: i32,
    pub wall_count: i32,
    pub doors: i32,
    pub windows: i32,
    pub objects: i32,
    pub plants: i32,
    pub spaces: i32,
    pub roofs: i32,
    pub stairs: i32,
    pub decks: i32,
    pub railings: i32,
    pub paving: i32,
    pub fences: i32,
    pub slabs: i32,
    pub piers: i32,
    pub style: [i32; 18],
    pub body_ctx: i32,
    pub axis_ctx: i32,
    pub footprint_ctx: i32,
    pub last: i32,
    pub model: i32,
    pub vertical: i32,
    pub origin: i32,
    pub floor: i32,
    pub storey: i32,
    pub seed: *mut i8,
    pub ids: GuidSet,
    pub failed: bool,
}
unsafe fn write_refs(f: *mut c_void, list: &[i32]) {
    fputc(40, f);
    for (i, &item) in list.iter().enumerate() {
        let comma = if i != 0 { c"," } else { c"" };
        fprintf(
            f,
            c"%s#%d".as_ptr().cast_mut(),
            comma.as_ptr().cast_mut(),
            item,
        );
    }
    fputc(41, f);
}

/// The corners of a saved outline.
unsafe fn ring_points(ring: *mut Json) -> Vec<V> {
    (0..count(ring)).map(|i| xy(at(ring, i))).collect()
}

unsafe fn begin_entity(w: *mut Writer, name: *mut i8) -> i32 {
    if {
        (*w).last += 1;
        (*w).last
    } > MAX_ENTITIES
        || (((*w).last % 64) == 0 && _ftelli64((*w).file) > ((32u32 * 1024u32 * 1024u32) as i64))
        || ferror((*w).file) != 0
    {
        (*w).failed = true;
    }
    fprintf((*w).file, c"#%d=%s(".as_ptr().cast_mut(), (*w).last, name);
    return (*w).last;
}

macro_rules! entity {
    ($writer:expr,$name:expr,$fmt:expr $(,$arg:expr)*) => {{
        let writer = $writer;
        let num = begin_entity(writer, $name);
        fprintf((*writer).file, $fmt $(,$arg)*);
        fputs(c");\n".as_ptr().cast_mut(), (*writer).file);
        num
    }}
}
unsafe fn quoted(f: *mut c_void, s: *mut i8) {
    if s.is_null() || (*s) == 0 {
        fputc(36, f);
        return;
    }
    let mut buf: [u16; 256] = [0; 256];
    let n: i32 = MultiByteToWideChar(65001u32, 0u32, s, -1i32, null_mut::<u16>(), 0);
    let p: *mut u16 = ((if (n > ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32)) {
        resize(null_mut::<c_void>(), ((n as usize) * size_of::<u16>()))
    } else {
        ((&raw mut buf as *mut u16) as *mut c_void)
    }) as *mut u16);
    wide(p, n, s);
    let mut encoded: bool = false;
    fputc(39, f);
    {
        let mut i: i32 = 0;
        'cycle1: while (i < 255 && (*p.offset(i as isize) as i32) != 0) {
            {
                let c: u32 = *p.offset(i as isize) as u32;
                if i == 254 && c >= 55296u32 && c <= 56319u32 {
                    break 'cycle1;
                }
                if (c >= 55296u32
                    && c <= 56319u32
                    && (*p.offset((i + 1) as isize) as i32) >= 56320
                    && (*p.offset((i + 1) as isize) as i32) <= 57343)
                {
                    if encoded {
                        fputs(c"\\X0\\".as_ptr().cast_mut(), f);
                    }
                    encoded = false;
                    let scalar: u32 = ((65536u32
                        + ((c - 55296u32) << 10)
                        + (*p.offset({
                            i += 1;
                            i
                        } as isize) as u32))
                        - 56320u32);
                    fprintf(f, c"\\X4\\%08X\\X0\\".as_ptr().cast_mut(), scalar);
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let escape: bool = c < 32u32 || c > 126u32;
                if (escape as i32) != (encoded as i32) {
                    fputs(
                        if (escape as i32) != 0 {
                            c"\\X2\\".as_ptr().cast_mut()
                        } else {
                            c"\\X0\\".as_ptr().cast_mut()
                        },
                        f,
                    );
                }
                encoded = escape;
                if escape {
                    fprintf(f, c"%04X".as_ptr().cast_mut(), c);
                } else {
                    if c == 39u32 || c == 92u32 {
                        fputc(c as i32, f);
                    }
                    fputc(c as i32, f);
                }
            }
            i += 1;
        }
    }
    if encoded {
        fputs(c"\\X0\\".as_ptr().cast_mut(), f);
    }
    fputc(39, f);
    if p != (&raw mut buf as *mut u16) {
        free(p as *mut c_void);
    }
}

struct ObjectClass {
    category: &'static CStr,
    terms: &'static CStr,
    entity: &'static CStr,
    kind: Option<&'static CStr>,
}
const CLASSES: &[ObjectClass] = &[
    ObjectClass {
        category: c"Plants",
        terms: c"",
        entity: c"IFCGEOGRAPHICELEMENT",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Electrical/Outlets",
        terms: c"data|cat 5|cat 6|cat5|cat6|ethernet|network",
        entity: c"IFCOUTLET",
        kind: Some(c"DATAOUTLET"),
    },
    ObjectClass {
        category: c"Electrical/Outlets",
        terms: c"phone",
        entity: c"IFCOUTLET",
        kind: Some(c"TELEPHONEOUTLET"),
    },
    ObjectClass {
        category: c"Electrical/Outlets",
        terms: c"tv|coax|cable|audio|video",
        entity: c"IFCOUTLET",
        kind: Some(c"AUDIOVISUALOUTLET"),
    },
    ObjectClass {
        category: c"Electrical/Outlets",
        terms: c"",
        entity: c"IFCOUTLET",
        kind: Some(c"POWEROUTLET"),
    },
    ObjectClass {
        category: c"Electrical/Switches",
        terms: c"dimmer",
        entity: c"IFCSWITCHINGDEVICE",
        kind: Some(c"DIMMERSWITCH"),
    },
    ObjectClass {
        category: c"Electrical/Switches",
        terms: c"",
        entity: c"IFCSWITCHINGDEVICE",
        kind: Some(c"TOGGLESWITCH"),
    },
    ObjectClass {
        category: c"Electrical/Devices",
        terms: c"smoke",
        entity: c"IFCSENSOR",
        kind: Some(c"SMOKESENSOR"),
    },
    ObjectClass {
        category: c"Electrical/Devices",
        terms: c"co |carbon monoxide",
        entity: c"IFCSENSOR",
        kind: Some(c"COSENSOR"),
    },
    ObjectClass {
        category: c"Electrical/Devices",
        terms: c"bell|chime",
        entity: c"IFCALARM",
        kind: Some(c"BELL"),
    },
    ObjectClass {
        category: c"Electrical/Devices",
        terms: c"thermostat",
        entity: c"IFCUNITARYCONTROLELEMENT",
        kind: Some(c"THERMOSTAT"),
    },
    ObjectClass {
        category: c"Electrical/Devices",
        terms: c"panel|breaker|load center",
        entity: c"IFCELECTRICDISTRIBUTIONBOARD",
        kind: Some(c"DISTRIBUTIONBOARD"),
    },
    ObjectClass {
        category: c"Electrical/Devices",
        terms: c"meter",
        entity: c"IFCFLOWMETER",
        kind: Some(c"ENERGYMETER"),
    },
    ObjectClass {
        category: c"Electrical/Devices",
        terms: c"speaker",
        entity: c"IFCAUDIOVISUALAPPLIANCE",
        kind: Some(c"SPEAKER"),
    },
    ObjectClass {
        category: c"Electrical/Devices",
        terms: c"fan",
        entity: c"IFCFAN",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Electrical/Devices",
        terms: c"",
        entity: c"IFCELECTRICAPPLIANCE",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Lighting",
        terms: c"ceiling fan|fan with light",
        entity: c"IFCFAN",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Lighting",
        terms: c"flood|track|spot",
        entity: c"IFCLIGHTFIXTURE",
        kind: Some(c"DIRECTIONSOURCE"),
    },
    ObjectClass {
        category: c"Lighting",
        terms: c"",
        entity: c"IFCLIGHTFIXTURE",
        kind: Some(c"POINTSOURCE"),
    },
    ObjectClass {
        category: c"Appliances",
        terms: c"dishwasher",
        entity: c"IFCELECTRICAPPLIANCE",
        kind: Some(c"DISHWASHER"),
    },
    ObjectClass {
        category: c"Appliances",
        terms: c"refrigerator|fridge|wine|beverage",
        entity: c"IFCELECTRICAPPLIANCE",
        kind: Some(c"REFRIGERATOR"),
    },
    ObjectClass {
        category: c"Appliances",
        terms: c"freezer",
        entity: c"IFCELECTRICAPPLIANCE",
        kind: Some(c"FREEZER"),
    },
    ObjectClass {
        category: c"Appliances",
        terms: c"microwave",
        entity: c"IFCELECTRICAPPLIANCE",
        kind: Some(c"MICROWAVE"),
    },
    ObjectClass {
        category: c"Appliances",
        terms: c"range hood|stove hood",
        entity: c"IFCELECTRICAPPLIANCE",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Appliances",
        terms: c"range|cooktop|oven|stove",
        entity: c"IFCELECTRICAPPLIANCE",
        kind: Some(c"ELECTRICCOOKER"),
    },
    ObjectClass {
        category: c"Appliances",
        terms: c"washer",
        entity: c"IFCELECTRICAPPLIANCE",
        kind: Some(c"WASHINGMACHINE"),
    },
    ObjectClass {
        category: c"Appliances",
        terms: c"dryer",
        entity: c"IFCELECTRICAPPLIANCE",
        kind: Some(c"TUMBLEDRYER"),
    },
    ObjectClass {
        category: c"Appliances",
        terms: c"",
        entity: c"IFCELECTRICAPPLIANCE",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Plumbing",
        terms: c"toilet|water closet|wc ",
        entity: c"IFCSANITARYTERMINAL",
        kind: Some(c"TOILETPAN"),
    },
    ObjectClass {
        category: c"Plumbing",
        terms: c"bidet",
        entity: c"IFCSANITARYTERMINAL",
        kind: Some(c"BIDET"),
    },
    ObjectClass {
        category: c"Plumbing",
        terms: c"urinal",
        entity: c"IFCSANITARYTERMINAL",
        kind: Some(c"URINAL"),
    },
    ObjectClass {
        category: c"Plumbing",
        terms: c"shower",
        entity: c"IFCSANITARYTERMINAL",
        kind: Some(c"SHOWER"),
    },
    ObjectClass {
        category: c"Plumbing",
        terms: c"tub|bath",
        entity: c"IFCSANITARYTERMINAL",
        kind: Some(c"BATH"),
    },
    ObjectClass {
        category: c"Plumbing",
        terms: c"kitchen|bar sink|utility|farmhouse|laundry",
        entity: c"IFCSANITARYTERMINAL",
        kind: Some(c"SINK"),
    },
    ObjectClass {
        category: c"Plumbing",
        terms: c"sink|basin|lavatory",
        entity: c"IFCSANITARYTERMINAL",
        kind: Some(c"WASHHANDBASIN"),
    },
    ObjectClass {
        category: c"Plumbing",
        terms: c"",
        entity: c"IFCSANITARYTERMINAL",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Mechanical/Plumbing",
        terms: c"water heater",
        entity: c"IFCELECTRICAPPLIANCE",
        kind: Some(c"FREESTANDINGWATERHEATER"),
    },
    ObjectClass {
        category: c"Mechanical/Plumbing",
        terms: c"pressure tank",
        entity: c"IFCTANK",
        kind: Some(c"PRESSUREVESSEL"),
    },
    ObjectClass {
        category: c"Mechanical/Plumbing",
        terms: c"softener",
        entity: c"IFCTANK",
        kind: Some(c"VESSEL"),
    },
    ObjectClass {
        category: c"Mechanical/Plumbing",
        terms: c"sump|pump",
        entity: c"IFCPUMP",
        kind: Some(c"SUMPPUMP"),
    },
    ObjectClass {
        category: c"Mechanical/Plumbing",
        terms: c"floor drain",
        entity: c"IFCWASTETERMINAL",
        kind: Some(c"FLOORWASTE"),
    },
    ObjectClass {
        category: c"Mechanical/Plumbing",
        terms: c"hose bib|spigot",
        entity: c"IFCVALVE",
        kind: Some(c"DRAWOFFCOCK"),
    },
    ObjectClass {
        category: c"Mechanical/Plumbing",
        terms: c"shut-off|shutoff|valve",
        entity: c"IFCVALVE",
        kind: Some(c"ISOLATING"),
    },
    ObjectClass {
        category: c"Mechanical/Plumbing",
        terms: c"",
        entity: c"IFCBUILDINGELEMENTPROXY",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Mechanical/HVAC",
        terms: c"air handler",
        entity: c"IFCUNITARYEQUIPMENT",
        kind: Some(c"AIRHANDLER"),
    },
    ObjectClass {
        category: c"Mechanical/HVAC",
        terms: c"condenser|heat pump|mini-split|minisplit",
        entity: c"IFCUNITARYEQUIPMENT",
        kind: Some(c"SPLITSYSTEM"),
    },
    ObjectClass {
        category: c"Mechanical/HVAC",
        terms: c"dehumidifier",
        entity: c"IFCUNITARYEQUIPMENT",
        kind: Some(c"DEHUMIDIFIER"),
    },
    ObjectClass {
        category: c"Mechanical/HVAC",
        terms: c"boiler",
        entity: c"IFCBOILER",
        kind: Some(c"WATER"),
    },
    ObjectClass {
        category: c"Mechanical/HVAC",
        terms: c"baseboard",
        entity: c"IFCSPACEHEATER",
        kind: Some(c"CONVECTOR"),
    },
    ObjectClass {
        category: c"Mechanical/HVAC",
        terms: c"radiator",
        entity: c"IFCSPACEHEATER",
        kind: Some(c"RADIATOR"),
    },
    ObjectClass {
        category: c"Mechanical/HVAC",
        terms: c"diffuser",
        entity: c"IFCAIRTERMINAL",
        kind: Some(c"DIFFUSER"),
    },
    ObjectClass {
        category: c"Mechanical/HVAC",
        terms: c"grille|return",
        entity: c"IFCAIRTERMINAL",
        kind: Some(c"GRILLE"),
    },
    ObjectClass {
        category: c"Mechanical/HVAC",
        terms: c"register|supply",
        entity: c"IFCAIRTERMINAL",
        kind: Some(c"REGISTER"),
    },
    ObjectClass {
        category: c"Mechanical/HVAC",
        terms: c"erv|hrv|heat recovery",
        entity: c"IFCAIRTOAIRHEATRECOVERY",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Mechanical/HVAC",
        terms: c"",
        entity: c"IFCUNITARYEQUIPMENT",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Cabinets",
        terms: c"",
        entity: c"IFCFURNITURE",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Furniture",
        terms: c"hot tub|spa",
        entity: c"IFCSANITARYTERMINAL",
        kind: Some(c"BATH"),
    },
    ObjectClass {
        category: c"Furniture",
        terms: c"bed | bed|crib|bunk",
        entity: c"IFCFURNITURE",
        kind: Some(c"BED"),
    },
    ObjectClass {
        category: c"Furniture",
        terms: c"sofa|loveseat|sectional|couch|futon",
        entity: c"IFCFURNITURE",
        kind: Some(c"SOFA"),
    },
    ObjectClass {
        category: c"Furniture",
        terms: c"desk",
        entity: c"IFCFURNITURE",
        kind: Some(c"DESK"),
    },
    ObjectClass {
        category: c"Furniture",
        terms: c"chair|stool|bench|recliner|ottoman",
        entity: c"IFCFURNITURE",
        kind: Some(c"CHAIR"),
    },
    ObjectClass {
        category: c"Furniture",
        terms: c"table|dining set|bistro",
        entity: c"IFCFURNITURE",
        kind: Some(c"TABLE"),
    },
    ObjectClass {
        category: c"Furniture",
        terms: c"shel|bookcase|rod",
        entity: c"IFCFURNITURE",
        kind: Some(c"SHELF"),
    },
    ObjectClass {
        category: c"Furniture",
        terms: c"file cabinet|filing",
        entity: c"IFCFURNITURE",
        kind: Some(c"FILECABINET"),
    },
    ObjectClass {
        category: c"Furniture",
        terms: c"",
        entity: c"IFCFURNITURE",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Structure/Columns",
        terms: c"",
        entity: c"IFCCOLUMN",
        kind: Some(c"COLUMN"),
    },
    ObjectClass {
        category: c"Structure",
        terms: c"",
        entity: c"IFCBUILDINGELEMENTPROXY",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Fireplaces",
        terms: c"",
        entity: c"IFCBUILDINGELEMENTPROXY",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"Shapes",
        terms: c"",
        entity: c"IFCBUILDINGELEMENTPROXY",
        kind: Some(c"NOTDEFINED"),
    },
    ObjectClass {
        category: c"",
        terms: c"",
        entity: c"IFCFURNISHINGELEMENT",
        kind: None,
    },
];
/// Whether `name` contains any of the terms separated by `|`, in any case. No
/// terms match every name, and a bathroom is not a bath.
fn contains_term(name: &[u8], terms: &[u8]) -> bool {
    let found = |term: &[u8]| {
        let bath = term.eq_ignore_ascii_case(b"bath");
        name.windows(term.len()).enumerate().any(|(i, part)| {
            let room = || {
                let rest = name[i + 4..].get(..4);
                rest.is_some_and(|rest| rest.eq_ignore_ascii_case(b"room"))
            };
            part.eq_ignore_ascii_case(term) && !(bath && room())
        })
    };
    terms.is_empty()
        || terms
            .split(|&b| b == b'|')
            .any(|term| !term.is_empty() && found(term))
}

/// # Safety
/// `s` must be NUL-terminated text that outlives the result.
unsafe fn c_bytes<'a>(s: *const i8) -> &'a [u8] {
    CStr::from_ptr(s).to_bytes()
}

unsafe fn has_term(name: *mut i8, terms: *mut i8) -> bool {
    let terms = c_bytes(terms);
    terms.is_empty() || contains_term(c_bytes(name), terms)
}

fn object_class(category: &[u8], name: &[u8]) -> &'static ObjectClass {
    let starts = |s: &[u8], p: &[u8]| s.get(..p.len()).is_some_and(|x| x.eq_ignore_ascii_case(p));
    let category = if starts(category, b"Outdoor") {
        b"Furniture"
    } else {
        category
    };
    CLASSES
        .iter()
        .find(|rule| {
            starts(category, rule.category.to_bytes()) && contains_term(name, rule.terms.to_bytes())
        })
        .expect("last class matches every object")
}

unsafe fn object_entity(cls: *mut i8) -> bool {
    let entity = CStr::from_ptr(cls);
    CLASSES.iter().any(|rule| rule.entity == entity)
}

const GUID_DIGITS: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

/// Read the 22 digits of a compressed IFC GUID. They could hold 132 bits, so the
/// first digit is at most 3.
fn parse_guid(text: &[u8]) -> Option<u128> {
    if text.len() != 22 || !matches!(text[0], b'0'..=b'3') {
        return None;
    }
    text.iter().try_fold(0, |value, b| {
        let digit = GUID_DIGITS.iter().position(|digit| digit == b)?;
        Some((value << 6) | digit as u128)
    })
}

/// Read a GUID of 32 hexadecimal digits, with or without dashes and braces.
fn parse_uuid(text: &[u8]) -> Option<u128> {
    let mut value = 0;
    let mut n = 0;
    for &b in text.iter().filter(|b| !b"-{}".contains(b)) {
        let digit = char::from(b).to_digit(16)?;
        n += 1;
        if n > 32 {
            return None;
        }
        value = (value << 4) | u128::from(digit);
    }
    (n == 32).then_some(value)
}

fn uuid_text(value: u128) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        value >> 96,
        (value >> 80) & 0xffff,
        (value >> 64) & 0xffff,
        (value >> 48) & 0xffff,
        value & 0xffff_ffff_ffff
    )
}

unsafe fn guid_valid(s: *mut i8) -> bool {
    parse_guid(c_bytes(s)).is_some()
}

#[no_mangle]
pub unsafe extern "C" fn assign_project_id(p: *mut Json) {
    let mut uuid: _GUID = _GUID::default();
    let mut value: [u16; 40] = [0; 40];
    let mut code: [i8; 40] = [0; 40];
    if (CoCreateGuid(&raw mut uuid) >= 0
        && StringFromGUID2(
            &raw mut uuid,
            &raw mut value as *mut u16,
            ((size_of::<[u16; 40]>() / size_of::<u16>()) as i32),
        ) == 39)
    {
        {
            let mut i: i32 = 0;
            while i < 36 {
                code[i as usize] = tolower((value[(i + 1) as usize] as u8) as i32) as i8;
                i += 1;
            }
        }
        code[36] = 0 as i8;
        setstr(
            p,
            c"ifcProjectId".as_ptr().cast_mut(),
            &raw mut code as *mut i8,
        );
    }
}

/// Write a GUID as 22 compressed digits and a NUL.
fn compress(mut value: u128) -> [i8; 23] {
    let mut code = [0; 23];
    for digit in code[..22].iter_mut().rev() {
        *digit = GUID_DIGITS[(value & 63) as usize] as i8;
        value >>= 6;
    }
    code
}

unsafe fn compress_project(uuid: *mut i8, code: *mut i8) -> bool {
    let Some(value) = parse_uuid(c_bytes(uuid)) else {
        return false;
    };
    code.cast::<[i8; 23]>().write(compress(value));
    true
}

fn expand_project(plan: &mut PlanEdit<'_>, guid: &CStr) {
    if let Some(value) = parse_guid(guid.to_bytes()) {
        let uuid = std::ffi::CString::new(uuid_text(value)).unwrap_or_default();
        plan.set_text(c"ifcProjectId", &uuid);
    }
}

/* Match the cyrb128 name hash and UTF-16 code units of the original IFC exporter. */

unsafe fn derive(seed: *mut i8, cls: *mut i8, key: *mut i8, suffix: i32, code: *mut i8) {
    let mut a: u32 = 1779033703u32;
    let mut b: u32 = 3144134277u32;
    let mut c: u32 = 1013904242u32;
    let mut d: u32 = 2773480762u32;
    let prefix: *mut i8 = if strcmp(cls, c"IFCWALL".as_ptr().cast_mut()) == 0
        || strcmp(cls, c"IFCRAILING".as_ptr().cast_mut()) == 0
    {
        c"wall".as_ptr().cast_mut()
    } else {
        (if strcmp(cls, c"IFCWINDOW".as_ptr().cast_mut()) == 0
            || strcmp(cls, c"IFCDOOR".as_ptr().cast_mut()) == 0
        {
            c"fill".as_ptr().cast_mut()
        } else {
            (if strcmp(cls, c"IFCOPENINGELEMENT".as_ptr().cast_mut()) == 0 {
                c"opening".as_ptr().cast_mut()
            } else {
                (if strcmp(cls, c"IFCSTAIR".as_ptr().cast_mut()) == 0 {
                    c"stair".as_ptr().cast_mut()
                } else {
                    (if (object_entity(cls) as i32) != 0 {
                        c"object".as_ptr().cast_mut()
                    } else {
                        (if strcmp(cls, c"IFCROOF".as_ptr().cast_mut()) == 0 {
                            c"roof".as_ptr().cast_mut()
                        } else {
                            (if strcmp(cls, c"IFCBUILDINGSTOREY".as_ptr().cast_mut()) == 0 {
                                c"storey".as_ptr().cast_mut()
                            } else {
                                (if strcmp(cls, c"IFCSPACE".as_ptr().cast_mut()) == 0 {
                                    c"space".as_ptr().cast_mut()
                                } else {
                                    (if strcmp(cls, c"IFCRELVOIDSELEMENT".as_ptr().cast_mut()) == 0
                                    {
                                        c"void".as_ptr().cast_mut()
                                    } else {
                                        (if strcmp(cls, c"IFCRELFILLSELEMENT".as_ptr().cast_mut())
                                            == 0
                                        {
                                            c"fills".as_ptr().cast_mut()
                                        } else {
                                            cls
                                        })
                                    })
                                })
                            })
                        })
                    })
                })
            })
        })
    };
    let single: bool = strcmp(cls, c"IFCSITE".as_ptr().cast_mut()) == 0
        || strcmp(cls, c"IFCBUILDING".as_ptr().cast_mut()) == 0
        || strcmp(cls, c"IFCPROJECT".as_ptr().cast_mut()) == 0;
    let mut extra: [i8; 24] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if suffix != 0 {
        snprintf(
            &raw mut extra as *mut i8,
            size_of::<[i8; 24]>(),
            c"#%d".as_ptr().cast_mut(),
            suffix,
        );
    }
    let mut fields: [*mut i8; 5] = [
        seed,
        if (single as i32) != 0 {
            c"".as_ptr().cast_mut()
        } else {
            prefix
        },
        if (single as i32) != 0 {
            c"".as_ptr().cast_mut()
        } else {
            c":".as_ptr().cast_mut()
        },
        key,
        &raw mut extra as *mut i8,
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            {
                let len: i32 = MultiByteToWideChar(
                    65001u32,
                    0u32,
                    fields[i as usize],
                    -1i32,
                    null_mut::<u16>(),
                    0,
                );
                let mut tmp: [u16; 256] = [0; 256];
                let value: *mut u16 =
                    ((if (len > ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32)) {
                        resize(null_mut::<c_void>(), ((len as usize) * size_of::<u16>()))
                    } else {
                        ((&raw mut tmp as *mut u16) as *mut c_void)
                    }) as *mut u16);
                wide(value, len, fields[i as usize]);
                {
                    let mut j: i32 = 0;
                    while (j < len - ((i != 0) as i32)) {
                        {
                            let k: u32 = *value.offset(j as isize) as u32;
                            a = b ^ ((a ^ k) * 597399067u32);
                            b = c ^ ((b ^ k) * 2869860233u32);
                            c = d ^ ((c ^ k) * 951274213u32);
                            d = a ^ ((d ^ k) * 2716044179u32);
                        }
                        j += 1;
                    }
                }
                if value != (&raw mut tmp as *mut u16) {
                    free(value as *mut c_void);
                }
            }
            i += 1;
        }
    }
    a = (c ^ (a >> 18)) * 597399067u32;
    b = (d ^ (b >> 22)) * 2869860233u32;
    c = (a ^ (c >> 17)) * 951274213u32;
    d = (b ^ (d >> 19)) * 2716044179u32;
    a ^= (b ^ c) ^ d;
    b ^= a;
    c ^= a;
    d ^= a;
    b = (b & 4294905855u32) | 20480u32;
    c = (c & 1073741823u32) | 2147483648u32;
    let value = [a, b, c, d]
        .iter()
        .fold(0u128, |value, &word| (value << 32) | u128::from(word));
    code.cast::<[i8; 23]>().write(compress(value));
}

/// Record a GlobalId. Returns false if the file already uses it.
///
/// # Safety
/// `guid` must point to 22 characters and a NUL.
unsafe fn remember_guid(used: &mut GuidSet, guid: *const i8) -> bool {
    used.insert(guid.cast::<[i8; 23]>().read())
}

// A copied object gets a new identity on export. A move within a plan
// keeps a valid imported GlobalId once, including the IDs of mulled parts.
const IFC_KEYS: [&CStr; 2] = [c"ifcGuid", c"ifcPlatformGuid"];

fn retain_moved_ids(mut row: PlanEdit<'_>, used: &mut Option<HashSet<u128>>) {
    for key in IFC_KEYS {
        let text = row.view().text(key);
        if text.is_empty() {
            continue;
        }
        let keep = used
            .as_mut()
            .is_some_and(|ids| parse_guid(text.to_bytes()).is_some_and(|id| ids.insert(id)));
        if !keep {
            row.unset(key);
        }
    }
}

pub(crate) fn prepare_copied_ids(mut copies: PlanEdit<'_>, destination: PlanRef<'_>) {
    let mut ids = (!destination.is_null()).then(|| {
        let mut ids = HashSet::new();
        for group in destination.children().filter(|group| group.kind() == ARRAY) {
            for row in group.children() {
                let parts = row.field(c"mulled").field(c"components");
                for item in std::iter::once(row).chain(parts.children()) {
                    for key in IFC_KEYS {
                        if let Some(id) = parse_guid(item.text(key).to_bytes()) {
                            ids.insert(id);
                        }
                    }
                }
            }
        }
        ids
    });
    for i in 0..copies.view().count() {
        let mut group = copies.at(i);
        if group.view().kind() != ARRAY {
            continue;
        }
        for j in 0..group.view().count() {
            let mut row = group.at(j);
            retain_moved_ids(row.reborrow(), &mut ids);
            let mut parts = row.into_field(c"mulled").into_field(c"components");
            for k in 0..parts.view().count() {
                retain_moved_ids(parts.at(k), &mut ids);
            }
        }
    }
}

/// # Safety
/// The copied tree must be editable exclusively. The destination may be
/// null, the same root (all IDs conflict), or a separate live plan.
#[no_mangle]
pub unsafe extern "C" fn prepare_ifc_copies(copies: *mut Json, move_into: *mut Json) {
    let destination = if copies == move_into {
        PlanRef::empty()
    } else {
        unsafe { PlanRef::from_raw(move_into) }
    };
    prepare_copied_ids(unsafe { PlanEdit::from_raw(copies) }, destination);
}

/* Preserve imported GlobalIds. Derive stable IDs for generated parts from their owner and role. */

unsafe fn root(
    w: *mut Writer,
    cls: *mut i8,
    key: *mut i8,
    mut guid: *mut i8,
    name: *mut i8,
) -> i32 {
    let ref_: i32 = begin_entity(w, cls);
    let mut code: [i8; 23] = [0; 23];
    if guid.is_null() || !guid_valid(guid) || !remember_guid(&mut (*w).ids, guid) {
        let mut suffix: i32 = 0;
        loop {
            {
                derive((*w).seed, cls, key, suffix, &raw mut code as *mut i8);
                suffix = ref_ + suffix;
            }
            if remember_guid(&mut (*w).ids, &raw mut code as *mut i8) {
                break;
            }
        }
        guid = &raw mut code as *mut i8;
    }
    fprintf(
        (*w).file,
        c"'%s',#%d,".as_ptr().cast_mut(),
        guid,
        (*w).history,
    );
    quoted((*w).file, name);
    fputs(c",$,".as_ptr().cast_mut(), (*w).file);
    return ref_;
}

unsafe fn relate(w: *mut Writer, cls: *mut i8, key: *mut i8, a: i32, b: i32) {
    root(w, cls, key, null_mut::<i8>(), null_mut::<i8>());
    fprintf((*w).file, c"#%d,#%d);\n".as_ptr().cast_mut(), a, b);
}

unsafe fn group(w: *mut Writer, parent: i32, refs: &mut Refs, contained: bool) {
    if refs.is_empty() {
        return;
    }
    let mut key: [i8; 40] = [0; 40];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 40]>(),
        c"%d".as_ptr().cast_mut(),
        parent,
    );
    root(
        w,
        if (contained as i32) != 0 {
            c"IFCRELCONTAINEDINSPATIALSTRUCTURE".as_ptr().cast_mut()
        } else {
            c"IFCRELAGGREGATES".as_ptr().cast_mut()
        },
        &raw mut key as *mut i8,
        null_mut::<i8>(),
        null_mut::<i8>(),
    );
    if !contained {
        fprintf((*w).file, c"#%d,".as_ptr().cast_mut(), parent);
    }
    write_refs((*w).file, refs);
    if contained {
        fprintf((*w).file, c",#%d".as_ptr().cast_mut(), parent);
    }
    fputs(c");\n".as_ptr().cast_mut(), (*w).file);
    refs.clear();
}

unsafe fn position(w: *mut Writer, p: V, z: f64, dir: V) -> i32 {
    let loc: i32 = entity!(
        w,
        c"IFCCARTESIANPOINT".as_ptr().cast_mut(),
        c"(%.10f,%.10f,%.10f)".as_ptr().cast_mut(),
        ((p).x * 0.0254f64),
        ((-(p).y) * 0.0254f64),
        (z * 0.0254f64)
    );
    let axis: i32 = entity!(
        w,
        c"IFCDIRECTION".as_ptr().cast_mut(),
        c"(%.12f,%.12f,0.)".as_ptr().cast_mut(),
        (dir).x,
        (-(dir).y)
    );
    return entity!(
        w,
        c"IFCAXIS2PLACEMENT3D".as_ptr().cast_mut(),
        c"#%d,#%d,#%d".as_ptr().cast_mut(),
        loc,
        (*w).vertical,
        axis
    );
}

unsafe fn local(w: *mut Writer, parent: i32, p: V, z: f64, dir: V) -> i32 {
    let pos: i32 = position(w, p, z, dir);
    return if parent != 0 {
        entity!(
            w,
            c"IFCLOCALPLACEMENT".as_ptr().cast_mut(),
            c"#%d,#%d".as_ptr().cast_mut(),
            parent,
            pos
        )
    } else {
        entity!(
            w,
            c"IFCLOCALPLACEMENT".as_ptr().cast_mut(),
            c"$,#%d".as_ptr().cast_mut(),
            pos
        )
    };
}

unsafe fn line(w: *mut Writer, q: &[V], closed: bool) -> i32 {
    let mut list = Refs::with_capacity(q.len() + 1);
    for (i, &p) in q.iter().enumerate() {
        if i != 0 && dist(q[i - 1], p) < 1e-05f64 {
            continue;
        }
        if closed && i + 1 == q.len() && dist(p, q[0]) < 1e-05f64 {
            break;
        }
        list.push(entity!(
            w,
            c"IFCCARTESIANPOINT".as_ptr().cast_mut(),
            c"(%.10f,%.10f)".as_ptr().cast_mut(),
            (p.x * 0.0254f64),
            ((-p.y) * 0.0254f64)
        ));
    }
    if closed {
        list.extend(list.first().copied());
    }
    reference_list(w, c"IFCPOLYLINE".as_ptr().cast_mut(), &list)
}

unsafe fn solid(w: *mut Writer, q: &[V], h: f64, pos: i32, direction: i32) -> i32 {
    let polygon: i32 = line(w, q, true);
    let profile: i32 = entity!(
        w,
        c"IFCARBITRARYCLOSEDPROFILEDEF".as_ptr().cast_mut(),
        c".AREA.,$,#%d".as_ptr().cast_mut(),
        polygon
    );
    return entity!(
        w,
        c"IFCEXTRUDEDAREASOLID".as_ptr().cast_mut(),
        c"#%d,#%d,#%d,%.10f".as_ptr().cast_mut(),
        profile,
        pos,
        direction,
        (h * 0.0254f64)
    );
}

unsafe fn shape(w: *mut Writer, list: &[i32], len: f64) -> i32 {
    let body: i32 = begin_entity(w, c"IFCSHAPEREPRESENTATION".as_ptr().cast_mut());
    fprintf(
        (*w).file,
        c"#%d,'Body','SweptSolid',".as_ptr().cast_mut(),
        (*w).body_ctx,
    );
    write_refs((*w).file, list);
    fputs(c");\n".as_ptr().cast_mut(), (*w).file);
    if len > 0.0f64 {
        let mut ends: [V; 2] = [V::default(), V { x: len, y: 0.0f64 }];
        let curve: i32 = line(w, &ends, false);
        let axis: i32 = entity!(
            w,
            c"IFCSHAPEREPRESENTATION".as_ptr().cast_mut(),
            c"#%d,'Axis','Curve2D',(#%d)".as_ptr().cast_mut(),
            (*w).axis_ctx,
            curve
        );
        return entity!(
            w,
            c"IFCPRODUCTDEFINITIONSHAPE".as_ptr().cast_mut(),
            c"$,$,(#%d,#%d)".as_ptr().cast_mut(),
            axis,
            body
        );
    }
    return entity!(
        w,
        c"IFCPRODUCTDEFINITIONSHAPE".as_ptr().cast_mut(),
        c"$,$,(#%d)".as_ptr().cast_mut(),
        body
    );
}

const IS_NONE: i32 = 0;
const IS_WALL: i32 = 1;
const IS_RAIL: i32 = 2;
const IS_DOOR: i32 = 3;
const IS_WINDOW: i32 = 4;
const IS_FLOOR: i32 = 5;
const IS_ROOF: i32 = 6;
const IS_ROOM: i32 = 7;
const IS_OBJECT: i32 = 8;
const IS_FIXTURE: i32 = 9;
const IS_EQUIPMENT: i32 = 10;
const IS_STAIR: i32 = 11;
const IS_DECK: i32 = 12;
const IS_GROUND: i32 = 13;
const IS_PAVING: i32 = 14;
const IS_FENCE: i32 = 15;
const IS_LEAVES: i32 = 16;
const IS_TRUNK: i32 = 17;
unsafe fn style_item(w: *mut Writer, item: i32, kind: i32) {
    if kind == IS_NONE || item == 0 {
        return;
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct IfcRecord473 {
        pub label: *mut i8,
        pub r: f64,
        pub g: f64,
        pub b: f64,
        pub transparency: f64,
    }
    const FINISHES: &[IfcRecord473] = &[
        IfcRecord473 {
            label: c"".as_ptr().cast_mut(),
            r: 0.0f64,
            g: 0.0f64,
            b: 0.0f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Wall".as_ptr().cast_mut(),
            r: 0.93f64,
            g: 0.92f64,
            b: 0.89f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Railing".as_ptr().cast_mut(),
            r: 0.42f64,
            g: 0.4f64,
            b: 0.37f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Door".as_ptr().cast_mut(),
            r: 0.58f64,
            g: 0.43f64,
            b: 0.29f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Window".as_ptr().cast_mut(),
            r: 0.62f64,
            g: 0.8f64,
            b: 0.92f64,
            transparency: 0.55f64,
        },
        IfcRecord473 {
            label: c"Floor".as_ptr().cast_mut(),
            r: 0.74f64,
            g: 0.73f64,
            b: 0.7f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Roof".as_ptr().cast_mut(),
            r: 0.33f64,
            g: 0.32f64,
            b: 0.31f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Space".as_ptr().cast_mut(),
            r: 0.55f64,
            g: 0.75f64,
            b: 0.95f64,
            transparency: 0.85f64,
        },
        IfcRecord473 {
            label: c"Furnishing".as_ptr().cast_mut(),
            r: 0.8f64,
            g: 0.74f64,
            b: 0.64f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Fixture".as_ptr().cast_mut(),
            r: 0.95f64,
            g: 0.95f64,
            b: 0.93f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Equipment".as_ptr().cast_mut(),
            r: 0.72f64,
            g: 0.74f64,
            b: 0.76f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Stair".as_ptr().cast_mut(),
            r: 0.66f64,
            g: 0.5f64,
            b: 0.34f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Decking".as_ptr().cast_mut(),
            r: 0.55f64,
            g: 0.42f64,
            b: 0.3f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Terrain".as_ptr().cast_mut(),
            r: 0.45f64,
            g: 0.6f64,
            b: 0.32f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Paving".as_ptr().cast_mut(),
            r: 0.7f64,
            g: 0.69f64,
            b: 0.66f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Fence".as_ptr().cast_mut(),
            r: 0.6f64,
            g: 0.47f64,
            b: 0.32f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Foliage".as_ptr().cast_mut(),
            r: 0.3f64,
            g: 0.52f64,
            b: 0.24f64,
            transparency: 0.0,
        },
        IfcRecord473 {
            label: c"Trunk".as_ptr().cast_mut(),
            r: 0.42f64,
            g: 0.3f64,
            b: 0.2f64,
            transparency: 0.0,
        },
    ];
    let Some(finish) = FINISHES.get(kind as usize) else {
        return;
    };
    if (*w).style[kind as usize] == 0 {
        let c: i32 = entity!(
            w,
            c"IFCCOLOURRGB".as_ptr().cast_mut(),
            c"$,%.3f,%.3f,%.3f".as_ptr().cast_mut(),
            finish.r,
            finish.g,
            finish.b
        );
        let sh: i32 = entity!(
            w,
            c"IFCSURFACESTYLESHADING".as_ptr().cast_mut(),
            c"#%d,%.3f".as_ptr().cast_mut(),
            c,
            finish.transparency
        );
        (*w).style[kind as usize] = entity!(
            w,
            c"IFCSURFACESTYLE".as_ptr().cast_mut(),
            c"'%s',.BOTH.,(#%d)".as_ptr().cast_mut(),
            finish.label,
            sh
        );
    }
    entity!(
        w,
        c"IFCSTYLEDITEM".as_ptr().cast_mut(),
        c"#%d,(#%d),$".as_ptr().cast_mut(),
        item,
        (*((&raw mut (*w).style) as *mut i32).offset(kind as isize))
    );
}

unsafe fn prism(w: *mut Writer, q: &[V], h: f64, len: f64, kind: i32) -> i32 {
    let item: i32 = solid(w, q, h, (*w).origin, (*w).vertical);
    style_item(w, item, kind);
    return shape(w, &[item], len);
}

unsafe fn box_(w: *mut Writer, start: f64, width: f64, depth: f64, height: f64, kind: i32) -> i32 {
    let r: f64 = depth / 2.0f64;
    let mut q: [V; 4] = [
        V { x: start, y: -r },
        V {
            x: start + width,
            y: -r,
        },
        V {
            x: start + width,
            y: r,
        },
        V { x: start, y: r },
    ];
    return prism(w, &q, height, 0.0f64, kind);
}

unsafe fn product(
    w: *mut Writer,
    cls: *mut i8,
    key: *mut i8,
    guid: *mut i8,
    name: *mut i8,
    type_: *mut i8,
    pl: i32,
    rep: i32,
    tag: *mut i8,
) -> i32 {
    let ref_: i32 = root(w, cls, key, guid, name);
    quoted((*w).file, type_);
    fprintf((*w).file, c",#%d,".as_ptr().cast_mut(), pl);
    if rep != 0 {
        fprintf((*w).file, c"#%d,".as_ptr().cast_mut(), rep);
    } else {
        fputs(c"$,".as_ptr().cast_mut(), (*w).file);
    }
    quoted((*w).file, tag);
    return ref_;
}

unsafe fn reference_list(w: *mut Writer, name: *mut i8, list: &[i32]) -> i32 {
    let ref_: i32 = begin_entity(w, name);
    write_refs((*w).file, list);
    fputs(c");\n".as_ptr().cast_mut(), (*w).file);
    return ref_;
}

unsafe fn representation(
    w: *mut Writer,
    context: i32,
    name: *mut i8,
    kind: *mut i8,
    items: &[i32],
) -> i32 {
    let ref_: i32 = begin_entity(w, c"IFCSHAPEREPRESENTATION".as_ptr().cast_mut());
    fprintf(
        (*w).file,
        c"#%d,'%s','%s',".as_ptr().cast_mut(),
        context,
        name,
        kind,
    );
    write_refs((*w).file, items);
    fputs(c");\n".as_ptr().cast_mut(), (*w).file);
    return ref_;
}

unsafe fn body_items(w: *mut Writer, items: &[i32], kind: *mut i8) -> i32 {
    let body: i32 = representation(w, (*w).body_ctx, c"Body".as_ptr().cast_mut(), kind, items);
    return entity!(
        w,
        c"IFCPRODUCTDEFINITIONSHAPE".as_ptr().cast_mut(),
        c"$,$,(#%d)".as_ptr().cast_mut(),
        body
    );
}

unsafe fn properties(w: *mut Writer, object: i32, name: *mut i8, list: &[i32]) {
    let mut key: [i8; 96] = [0; 96];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 96]>(),
        c"%d/%s".as_ptr().cast_mut(),
        object,
        name,
    );
    let ps: i32 = root(
        w,
        c"IFCPROPERTYSET".as_ptr().cast_mut(),
        &raw mut key as *mut i8,
        null_mut::<i8>(),
        name,
    );
    write_refs((*w).file, list);
    fputs(c");\n".as_ptr().cast_mut(), (*w).file);
    root(
        w,
        c"IFCRELDEFINESBYPROPERTIES".as_ptr().cast_mut(),
        &raw mut key as *mut i8,
        null_mut::<i8>(),
        null_mut::<i8>(),
    );
    fprintf((*w).file, c"(#%d),#%d);\n".as_ptr().cast_mut(), object, ps);
}

unsafe fn value_property(w: *mut Writer, name: *mut i8, kind: *mut i8, value: *mut i8) -> i32 {
    let n: i32 = begin_entity(w, c"IFCPROPERTYSINGLEVALUE".as_ptr().cast_mut());
    fprintf((*w).file, c"'%s',$,%s(".as_ptr().cast_mut(), name, kind);
    quoted((*w).file, value);
    fputs(c"),$);\n".as_ptr().cast_mut(), (*w).file);
    return n;
}

/// These property sets are shared by IFC input and output. Their field
/// names, units and ordering are part of the saved design.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DesignKind {
    Length,
    Real,
    Label,
    Flag,
}

#[derive(Clone, Copy)]
struct Design {
    name: &'static CStr,
    fields: &'static [(&'static CStr, DesignKind)],
}

const STAIR_DESIGN: Design = Design {
    name: c"O3HD_Stair",
    fields: &[
        (c"type", DesignKind::Label),
        (c"x", DesignKind::Length),
        (c"y", DesignKind::Length),
        (c"rotation", DesignKind::Real),
        (c"width", DesignKind::Length),
        (c"tread", DesignKind::Length),
        (c"nosing", DesignKind::Length),
        (c"rise", DesignKind::Length),
        (c"risers", DesignKind::Real),
        (c"length", DesignKind::Length),
        (c"bottom", DesignKind::Length),
        (c"gap", DesignKind::Length),
        (c"outerRadius", DesignKind::Length),
        (c"innerRadius", DesignKind::Length),
        (c"treadAngle", DesignKind::Real),
        (c"split", DesignKind::Real),
        (c"turn", DesignKind::Label),
        (c"down", DesignKind::Flag),
        (c"railLeft", DesignKind::Flag),
        (c"railRight", DesignKind::Flag),
        (c"skirtInset", DesignKind::Length),
        (c"railingHeight", DesignKind::Length),
        (c"railHeight", DesignKind::Length),
        (c"treadThickness", DesignKind::Length),
        (c"openRisers", DesignKind::Flag),
        (c"closedBottom", DesignKind::Flag),
        (c"fullHeight", DesignKind::Flag),
        (c"showArrow", DesignKind::Flag),
        (c"support", DesignKind::Label),
    ],
};
const DECK_DESIGN: Design = Design {
    name: c"O3HD_Deck",
    fields: &[
        (c"kind", DesignKind::Label),
        (c"slab", DesignKind::Flag),
        (c"thickness", DesignKind::Length),
        (c"height", DesignKind::Length),
        (c"railing", DesignKind::Flag),
        (c"railingHeight", DesignKind::Length),
        (c"railOffset", DesignKind::Length),
        (c"steps.edge", DesignKind::Real),
        (c"steps.at", DesignKind::Real),
        (c"steps.width", DesignKind::Length),
        (c"steps.tread", DesignKind::Length),
        (c"steps.rise", DesignKind::Length),
        (c"steps.count", DesignKind::Real),
        (c"steps.railLeft", DesignKind::Flag),
        (c"steps.railRight", DesignKind::Flag),
        (c"deckMaterial", DesignKind::Label),
        (c"railingMaterial", DesignKind::Label),
        (c"railingStyle", DesignKind::Label),
        (c"boardWidth", DesignKind::Length),
        (c"boardGap", DesignKind::Length),
        (c"boardAngle", DesignKind::Real),
        (c"borderPlanks", DesignKind::Real),
        (c"noBorderAgainstWalls", DesignKind::Flag),
        (c"maxPlankLength", DesignKind::Length),
        (c"overhang", DesignKind::Length),
        (c"joistSize", DesignKind::Label),
        (c"joistSpacing", DesignKind::Length),
        (c"beams", DesignKind::Flag),
        (c"beamSize", DesignKind::Label),
        (c"beamPlies", DesignKind::Real),
        (c"beamPosition", DesignKind::Label),
        (c"beamSpacing", DesignKind::Length),
        (c"beamEdgeOffset", DesignKind::Length),
        (c"posts", DesignKind::Flag),
        (c"postSize", DesignKind::Label),
        (c"postSpacing", DesignKind::Length),
        (c"footings", DesignKind::Flag),
        (c"skirt", DesignKind::Flag),
        (c"material", DesignKind::Label),
    ],
};
const DECK_EDGE_DESIGN: Design = Design {
    name: c"O3HD_DeckEdge",
    fields: &[
        (c"height", DesignKind::Length),
        (c"thickness", DesignKind::Length),
        (c"deckRail.edge", DesignKind::Label),
        (c"deckRail.style", DesignKind::Label),
        (c"deckRail.postSpacing", DesignKind::Length),
        (c"deckRail.postToBeam", DesignKind::Flag),
        (c"label", DesignKind::Label),
    ],
};
const SLAB_DESIGN: Design = Design {
    name: c"O3HD_Slab",
    fields: &[
        (c"footing.depth", DesignKind::Length),
        (c"footing.width", DesignKind::Length),
        (c"footing.offset", DesignKind::Length),
        (c"footing.chamferWidth", DesignKind::Length),
        (c"footing.chamferHeight", DesignKind::Length),
    ],
};
const PAVING_DESIGN: Design = Design {
    name: c"O3HD_Paving",
    fields: &[
        (c"kind", DesignKind::Label),
        (c"shape", DesignKind::Label),
        (c"width", DesignKind::Length),
        (c"raise", DesignKind::Length),
        (c"thickness", DesignKind::Length),
        (c"material", DesignKind::Label),
        (c"label", DesignKind::Label),
        (c"curb", DesignKind::Flag),
        (c"curbHeight", DesignKind::Length),
        (c"curbWidth", DesignKind::Length),
        (c"spline", DesignKind::Flag),
    ],
};
const FENCE_DESIGN: Design = Design {
    name: c"O3HD_Fence",
    fields: &[
        (c"style", DesignKind::Label),
        (c"height", DesignKind::Length),
        (c"postSpacing", DesignKind::Length),
        (c"closed", DesignKind::Flag),
        (c"material", DesignKind::Label),
        (c"smooth", DesignKind::Flag),
    ],
};
const TERRAIN_DESIGN: Design = Design {
    name: c"O3HD_Terrain",
    fields: &[
        (c"datum", DesignKind::Length),
        (c"pad", DesignKind::Flag),
        (c"padMargin", DesignKind::Length),
        (c"contourInterval", DesignKind::Length),
        (c"primaryEvery", DesignKind::Real),
        (c"showContours", DesignKind::Flag),
        (c"labelContours", DesignKind::Flag),
        (c"material", DesignKind::Label),
        (c"skirtMaterial", DesignKind::Label),
        (c"skirt", DesignKind::Length),
        (c"quality", DesignKind::Label),
    ],
};
const OPENING_DESIGN: Design = Design {
    name: c"O3HD_Opening",
    fields: &[
        (c"style", DesignKind::Label),
        (c"hingeAtB", DesignKind::Flag),
        (c"swingRight", DesignKind::Flag),
        (c"leftHand", DesignKind::Flag),
        (c"reversed", DesignKind::Flag),
        (c"operation", DesignKind::Label),
    ],
};
const WALL_DESIGN: Design = Design {
    name: c"O3HD_Wall",
    fields: &[
        (c"kind", DesignKind::Label),
        (c"heightB", DesignKind::Length),
        (c"noRoomDef", DesignKind::Flag),
        (c"noLocate", DesignKind::Flag),
    ],
};
const PLANE_DESIGN: Design = Design {
    name: c"O3HD_RoofPlane",
    fields: &[
        (c"material", DesignKind::Label),
        (c"rafterDepth", DesignKind::Length),
        (c"rafterSpacing", DesignKind::Length),
        (c"thickness", DesignKind::Length),
        (c"pitch", DesignKind::Real),
        (c"baseHeight", DesignKind::Length),
        (c"baseA.x", DesignKind::Length),
        (c"baseA.y", DesignKind::Length),
        (c"baseB.x", DesignKind::Length),
        (c"baseB.y", DesignKind::Length),
        (c"up.x", DesignKind::Real),
        (c"up.y", DesignKind::Real),
    ],
};

/// # Safety
/// The writer owns an open CRT stream for the duration of this call.
unsafe fn control_points(
    w: *mut Writer,
    key: &CStr,
    points: PlanRef<'_>,
    elevations: bool,
) -> Option<i32> {
    if !(1..=MAX_POINTS).contains(&points.count()) || unsafe { (*w).failed } {
        return None;
    }
    // SAFETY: the file is live. The fixed print formats take a terminated
    // key followed by one pair or triple of double coordinates per sample.
    let (file, index) = unsafe {
        let index = begin_entity(w, c"IFCPROPERTYLISTVALUE".as_ptr().cast_mut());
        let file = (*w).file;
        fprintf(
            file,
            c"'%s','Plan coordinates in project length units',("
                .as_ptr()
                .cast_mut(),
            key.as_ptr(),
        );
        (file, index)
    };
    for (i, row) in points.children().enumerate() {
        let q = if elevations {
            row.point(c"p")
        } else {
            row.xy()
        };
        unsafe {
            if i != 0 {
                fputc(44, file);
            }
            fprintf(
                file,
                c"IFCLENGTHMEASURE(%.10f),IFCLENGTHMEASURE(%.10f)"
                    .as_ptr()
                    .cast_mut(),
                q.x * 0.0254,
                q.y * 0.0254,
            );
            if elevations {
                fprintf(
                    file,
                    c",IFCLENGTHMEASURE(%.10f)".as_ptr().cast_mut(),
                    row.num(c"z") * 0.0254,
                );
            }
        }
    }
    unsafe { fputs(c"),$);\n".as_ptr().cast_mut(), file) };
    Some(index)
}

enum DesignValue<'a> {
    Label(&'a CStr),
    Flag(bool),
    Number(&'static CStr, f64),
}

fn design_value<'a>(row: PlanRef<'a>, key: &CStr, kind: DesignKind) -> Option<DesignValue<'a>> {
    let field = row.property(key);
    match kind {
        DesignKind::Label if !field.as_text().is_empty() => {
            Some(DesignValue::Label(field.as_text()))
        }
        DesignKind::Flag if field.kind() == J_BOOL => {
            Some(DesignValue::Flag(field.scalar_number() != 0.))
        }
        DesignKind::Length | DesignKind::Real
            if field.kind() == NUMBER && field.scalar_number().is_finite() =>
        {
            let x = field.scalar_number();
            Some(if kind == DesignKind::Length {
                DesignValue::Number(c"IFCLENGTHMEASURE", x * 0.0254)
            } else {
                DesignValue::Number(c"IFCREAL", x)
            })
        }
        _ => None,
    }
}

/// # Safety
/// The writer exclusively owns the stream. Keys come from the static
/// design specifications. User text is quoted by value_property.
unsafe fn write_design_value(w: *mut Writer, key: &CStr, value: DesignValue<'_>) -> i32 {
    match value {
        DesignValue::Label(name) => unsafe {
            value_property(
                w,
                key.as_ptr().cast_mut(),
                c"IFCLABEL".as_ptr().cast_mut(),
                name.as_ptr().cast_mut(),
            )
        },
        DesignValue::Flag(on) => unsafe {
            let id = begin_entity(w, c"IFCPROPERTYSINGLEVALUE".as_ptr().cast_mut());
            fprintf(
                (*w).file,
                c"'%s',$,IFCBOOLEAN(.%c.),$);\n".as_ptr().cast_mut(),
                key.as_ptr(),
                if on { 84i32 } else { 70i32 },
            );
            id
        },
        DesignValue::Number(kind, x) => unsafe {
            let id = begin_entity(w, c"IFCPROPERTYSINGLEVALUE".as_ptr().cast_mut());
            fprintf(
                (*w).file,
                c"'%s',$,%s(%.12f),$);\n".as_ptr().cast_mut(),
                key.as_ptr(),
                kind.as_ptr(),
                x,
            );
            id
        },
    }
}

/// # Safety
/// The drawing and catalog remain readable during this synchronous export.
/// The writer is live and has exclusive access to its stream.
unsafe fn write_design(w: *mut Writer, target: i32, row: PlanRef<'_>, spec: Design) {
    if row.is_null() || target == 0 || unsafe { (*w).failed } {
        return;
    }
    let mut items = Vec::with_capacity(spec.fields.len() + 2);
    for &(key, kind) in spec.fields {
        if items.len() == 62 {
            break;
        }
        let value = if spec.name == PAVING_DESIGN.name && key == c"material" {
            // SAFETY: the active drawing and its catalog cannot change here.
            let lookup = unsafe { SurfaceLookup::active(plan()) };
            Some(DesignValue::Label(site_material(lookup, row)))
        } else {
            design_value(row, key, kind)
        };
        if let Some(value) = value {
            items.push(unsafe { write_design_value(w, key, value) });
        }
    }
    if spec.name == TERRAIN_DESIGN.name {
        items.extend(unsafe { control_points(w, c"Perimeter", row.field(c"perimeter"), false) });
        items.extend(unsafe { control_points(w, c"Survey", row.field(c"points"), true) });
    } else if spec.name == FENCE_DESIGN.name || spec.name == PAVING_DESIGN.name {
        items.extend(unsafe { control_points(w, c"Path", row.field(c"pts"), false) });
    }
    if !items.is_empty() {
        unsafe { properties(w, target, spec.name.as_ptr().cast_mut(), &items) }
    }
}

unsafe fn external_property(w: *mut Writer, object: i32, name: *mut i8, type_: *mut i8, ext: bool) {
    let mut props: [i32; 2] = [0; 2];
    let mut n: i32 = 0;
    if !type_.is_null() && (*type_ as i32) != 0 {
        props[{
            let old = n;
            n += 1;
            old
        } as usize] = value_property(
            w,
            c"Reference".as_ptr().cast_mut(),
            c"IFCIDENTIFIER".as_ptr().cast_mut(),
            type_,
        );
    }
    props[{
        let old = n;
        n += 1;
        old
    } as usize] = entity!(
        w,
        c"IFCPROPERTYSINGLEVALUE".as_ptr().cast_mut(),
        c"'IsExternal',$,IFCBOOLEAN(.%c.),$".as_ptr().cast_mut(),
        (if ((ext as i32) != 0) { 84 } else { 70 })
    );
    properties(w, object, name, &props[..n as usize]);
}

unsafe fn include_part(w: *mut Writer, key: *mut i8) -> bool {
    return option((*w).options, key, true);
}

unsafe fn compound_angle(f: *mut c_void, settings0: *mut Json, key: *mut i8, max_angle: f64) {
    if get(settings0, key).is_null() || (*get(settings0, key)).kind != NUMBER {
        fputc(36, f);
        return;
    }
    let d: f64 = clamp(num(settings0, key), -max_angle, max_angle);
    let i: i64 = round(d * 3600000000.0f64) as i64;
    fprintf(
        f,
        c"(%d,%d,%d,%d)".as_ptr().cast_mut(),
        (i / 3600000000i64) as i32,
        ((i / 60000000i64) % 60i64) as i32,
        ((i / 1000000i64) % 60i64) as i32,
        (i % 1000000i64) as i32,
    );
}

unsafe fn material_ref(w: *mut Writer, key: *mut i8, fallback: *mut i8) -> i32 {
    let mut name: *mut i8 = text(
        material_def(scene_library(), plan(), key),
        c"name".as_ptr().cast_mut(),
    );
    if (*name) == 0 {
        name = if (*fallback as i32) != 0 {
            fallback
        } else {
            c"Generic Wall".as_ptr().cast_mut()
        };
    }
    let mut ref_: i32 = num((*w).materials, name) as i32;
    if ref_ != 0 {
        return ref_;
    }
    ref_ = begin_entity(w, c"IFCMATERIAL".as_ptr().cast_mut());
    quoted((*w).file, name);
    fputs(c",$,$);\n".as_ptr().cast_mut(), (*w).file);
    setnum((*w).materials, name, ref_ as f64);
    return ref_;
}

unsafe fn layer_set(w: *mut Writer, type_: *mut Json, width: f64) -> i32 {
    let mut layers: Refs = Refs::new();
    let source: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
    let n: i32 = count(source);
    {
        let mut i: i32 = 0;
        'cycle1: while i < (if n != 0 { n } else { 1 }) {
            {
                let l: *mut Json = at(source, i);
                let name: *mut i8 = if (*text(l, c"name".as_ptr().cast_mut()) as i32) != 0 {
                    text(l, c"name".as_ptr().cast_mut())
                } else {
                    c"Core".as_ptr().cast_mut()
                };
                let th: f64 = number(l, c"thickness".as_ptr().cast_mut(), width);
                if th <= 0.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mat: i32 = material_ref(
                    w,
                    text(l, c"material".as_ptr().cast_mut()),
                    if n != 0 {
                        name
                    } else {
                        c"Generic Wall".as_ptr().cast_mut()
                    },
                );
                let ref_: i32 = begin_entity(w, c"IFCMATERIALLAYER".as_ptr().cast_mut());
                fprintf(
                    (*w).file,
                    c"#%d,%.10f,%s,".as_ptr().cast_mut(),
                    mat,
                    th * 0.0254f64,
                    if (is(l, c"role".as_ptr().cast_mut(), c"air".as_ptr().cast_mut()) as i32) != 0
                    {
                        c".T.".as_ptr().cast_mut()
                    } else {
                        c"$".as_ptr().cast_mut()
                    },
                );
                quoted((*w).file, name);
                fputs(c",$,".as_ptr().cast_mut(), (*w).file);
                quoted((*w).file, text(l, c"role".as_ptr().cast_mut()));
                fputs(c",$);\n".as_ptr().cast_mut(), (*w).file);
                layers.push(ref_);
            }
            i += 1;
        }
    }
    let set: i32 = begin_entity(w, c"IFCMATERIALLAYERSET".as_ptr().cast_mut());
    write_refs((*w).file, &layers);
    fputc(44, (*w).file);
    quoted(
        (*w).file,
        if (*text(type_, c"name".as_ptr().cast_mut()) as i32) != 0 {
            text(type_, c"name".as_ptr().cast_mut())
        } else {
            c"Generic Wall".as_ptr().cast_mut()
        },
    );
    fputs(c",$);\n".as_ptr().cast_mut(), (*w).file);
    return set;
}

unsafe fn wall_assembly(w: *mut Writer, ref_: i32, wall: *mut Json, mut type_: *mut Json) {
    let mut width: f64 = type_width(type_);
    if width <= 0.0f64 {
        width = num(wall, c"thickness".as_ptr().cast_mut());
        type_ = null_mut::<Json>();
    }
    let reversed = !type_.is_null() && flag(wall, c"reverseLayers".as_ptr().cast_mut());
    let sets = &(*w).sets;
    let known = sets
        .iter()
        .position(|set| set.type_ == type_ && fabs(set.thickness - width) < 1e-07f64);
    let index = match known {
        Some(index) => index,
        None => {
            let index = sets.len();
            if index >= MAX_PRODUCTS as usize {
                (*w).failed = true;
                return;
            }
            let set = layer_set(w, type_, width);
            let sets = &mut (*w).sets;
            sets.push(Assembly {
                type_,
                set,
                thickness: width,
                ..Default::default()
            });
            index
        }
    };
    let sets = &mut (*w).sets;
    sets[index].walls[usize::from(reversed)].push(ref_);
}

unsafe fn export_assemblies(w: *mut Writer) {
    for a in std::mem::take(&mut (*w).sets) {
        for (side, walls) in a.walls.iter().enumerate() {
            if walls.is_empty() || (*w).failed {
                continue;
            }
            let (sense, offset) = if side != 0 {
                (c"NEGATIVE", 0.5f64)
            } else {
                (c"POSITIVE", -0.5f64)
            };
            let usage: i32 = entity!(
                w,
                c"IFCMATERIALLAYERSETUSAGE".as_ptr().cast_mut(),
                c"#%d,.AXIS2.,.%s.,%.10f,$".as_ptr().cast_mut(),
                a.set,
                sense.as_ptr().cast_mut(),
                ((offset * 0.0254f64) * a.thickness)
            );
            let mut key: [i8; 256] = [0; 256];
            snprintf(
                &raw mut key as *mut i8,
                size_of::<[i8; 256]>(),
                c"%s/%d/%.6f".as_ptr().cast_mut(),
                id(a.type_),
                side as i32,
                a.thickness,
            );
            root(
                w,
                c"IFCRELASSOCIATESMATERIAL".as_ptr().cast_mut(),
                &raw mut key as *mut i8,
                null_mut::<i8>(),
                null_mut::<i8>(),
            );
            write_refs((*w).file, walls);
            fprintf((*w).file, c",#%d);\n".as_ptr().cast_mut(), usage);
        }
    }
    drop((*w).materials);
}

unsafe fn operation(o: *mut Json) -> *mut i8 {
    let style: *mut i8 = text(o, c"style".as_ptr().cast_mut());
    let mut label0: [i8; 512] = [0; 512];
    format_utf8!(
        ((&raw mut label0) as *mut i8),
        size_of::<[i8; 512]>(),
        c"%.240s %.240s".as_ptr().cast_mut(),
        style,
        text(
            find_id(
                get((scene_library()).data, c"styles".as_ptr().cast_mut()),
                style
            ),
            c"label".as_ptr().cast_mut()
        )
    );
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"window".as_ptr().cast_mut(),
    ) {
        if (*style) == 0
            || (has_term(
                &raw mut label0 as *mut i8,
                c"double-hung|double hung|single-hung|single hung|awning|hopper"
                    .as_ptr()
                    .cast_mut(),
            ) as i32)
                != 0
        {
            return c"DOUBLE_PANEL_HORIZONTAL".as_ptr().cast_mut();
        }
        if has_term(
            &raw mut label0 as *mut i8,
            c"slider|sliding|double casement".as_ptr().cast_mut(),
        ) {
            return c"DOUBLE_PANEL_VERTICAL".as_ptr().cast_mut();
        }
        if has_term(
            &raw mut label0 as *mut i8,
            c"casement|picture|fixed".as_ptr().cast_mut(),
        ) {
            return c"SINGLE_PANEL".as_ptr().cast_mut();
        }
        return c"NOTDEFINED".as_ptr().cast_mut();
    }
    if has_term(
        &raw mut label0 as *mut i8,
        c"garage|overhead|roll".as_ptr().cast_mut(),
    ) {
        return c"ROLLINGUP".as_ptr().cast_mut();
    }
    if has_term(
        &raw mut label0 as *mut i8,
        c"bifold|folding".as_ptr().cast_mut(),
    ) {
        return c"FOLDING_TO_LEFT".as_ptr().cast_mut();
    }
    if has_term(
        &raw mut label0 as *mut i8,
        c"pocket|slid|barn|patio".as_ptr().cast_mut(),
    ) {
        return c"SLIDING_TO_LEFT".as_ptr().cast_mut();
    }
    if has_term(
        &raw mut label0 as *mut i8,
        c"double|french".as_ptr().cast_mut(),
    ) {
        return c"DOUBLE_DOOR_SINGLE_SWING".as_ptr().cast_mut();
    }
    return if (flag(o, c"hingeAtB".as_ptr().cast_mut()) as i32)
        != (flag(o, c"swingRight".as_ptr().cast_mut()) as i32)
    {
        c"SINGLE_SWING_LEFT".as_ptr().cast_mut()
    } else {
        c"SINGLE_SWING_RIGHT".as_ptr().cast_mut()
    };
}

unsafe fn outer_stretch(f: *mut Faces, w: *mut Json, opening: *mut Json) -> bool {
    let start: V = pt(w, c"a".as_ptr().cast_mut());
    let u: V = unit(vec(w));
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*f).edges {
            {
                let e: Stretch = *(*f).edge.offset(i as isize);
                if (e.wall != w || ((e.left < 0) as i32) == ((e.right < 0) as i32)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if opening.is_null() {
                    return true;
                }
                let a: f64 = dot(sub(e.a, start), u);
                let b: f64 = dot(sub(e.b, start), u);
                let s: f64 = num(opening, c"offset".as_ptr().cast_mut());
                if s >= fmin(a, b) - 0.5f64 && s <= fmax(a, b) + 0.5f64 {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn export_opening(
    w: *mut Writer,
    parts: &mut Refs,
    o: *mut Json,
    wall: *mut Json,
    wallref: i32,
    parent: i32,
    ext: bool,
) {
    let width: f64 = num(o, c"width".as_ptr().cast_mut());
    let height: f64 = num(o, c"height".as_ptr().cast_mut());
    if width <= 0.0f64 || height <= 0.0f64 {
        return;
    }
    let east: V = v(1.0f64, 0.0f64);
    let door: bool = is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut());
    let empty: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"opening".as_ptr().cast_mut(),
    );
    let mut pl: i32 = local(
        w,
        parent,
        v(
            num(o, c"offset".as_ptr().cast_mut()) - width * 0.5f64,
            0.0f64,
        ),
        num(o, c"sill".as_ptr().cast_mut()),
        east,
    );
    let mut body: i32 = box_(
        w,
        0.0f64,
        width,
        num(wall, c"thickness".as_ptr().cast_mut()) + 2.0f64,
        height,
        IS_NONE,
    );
    let opening: i32 = product(
        w,
        c"IFCOPENINGELEMENT".as_ptr().cast_mut(),
        id(o),
        (if (empty as i32) != 0 {
            text(o, c"ifcGuid".as_ptr().cast_mut())
        } else {
            null_mut::<i8>()
        }),
        c"Opening".as_ptr().cast_mut(),
        null_mut::<i8>(),
        pl,
        body,
        null_mut::<i8>(),
    );
    fputs(c",.OPENING.);\n".as_ptr().cast_mut(), (*w).file);
    relate(
        w,
        c"IFCRELVOIDSELEMENT".as_ptr().cast_mut(),
        id(o),
        wallref,
        opening,
    );
    if empty {
        write_design(w, opening, PlanRef::from_raw(o), OPENING_DESIGN);
        return;
    }
    let reverse: bool = (door as i32) != 0 && !flag(o, c"swingRight".as_ptr().cast_mut());
    pl = local(
        w,
        pl,
        v(if (reverse as i32) != 0 { width } else { 0.0f64 }, 0.0f64),
        0.0f64,
        if (reverse as i32) != 0 {
            v(-1i32 as f64, 0.0f64)
        } else {
            east
        },
    );
    body = box_(
        w,
        0.0f64,
        width,
        if (door as i32) != 0 { 1.75f64 } else { 3.0f64 },
        height,
        if (door as i32) != 0 {
            IS_DOOR
        } else {
            IS_WINDOW
        },
    );
    let style: *mut i8 = text(o, c"style".as_ptr().cast_mut());
    let mut label0: *mut i8 = text(
        find_id(
            get(scene_library().data, c"styles".as_ptr().cast_mut()),
            style,
        ),
        c"label".as_ptr().cast_mut(),
    );
    if (*label0) == 0 {
        label0 = if (door as i32) != 0 {
            c"Door".as_ptr().cast_mut()
        } else {
            c"Window".as_ptr().cast_mut()
        };
    }
    let mut name: [i8; 384] = [0; 384];
    format_utf8!(
        ((&raw mut name) as *mut i8),
        size_of::<[i8; 384]>(),
        c"%.255s %.0fx%.0f".as_ptr().cast_mut(),
        label0,
        width,
        height
    );
    let fill: i32 = product(
        w,
        if (door as i32) != 0 {
            c"IFCDOOR".as_ptr().cast_mut()
        } else {
            c"IFCWINDOW".as_ptr().cast_mut()
        },
        id(o),
        text(o, c"ifcGuid".as_ptr().cast_mut()),
        &raw mut name as *mut i8,
        label0,
        pl,
        body,
        style,
    );
    fprintf(
        (*w).file,
        c",%.10f,%.10f,.%s.,.%s.,$);\n".as_ptr().cast_mut(),
        height * 0.0254f64,
        width * 0.0254f64,
        if (door as i32) != 0 {
            c"DOOR".as_ptr().cast_mut()
        } else {
            c"WINDOW".as_ptr().cast_mut()
        },
        operation(o),
    );
    external_property(
        w,
        fill,
        if (door as i32) != 0 {
            c"Pset_DoorCommon".as_ptr().cast_mut()
        } else {
            c"Pset_WindowCommon".as_ptr().cast_mut()
        },
        null_mut::<i8>(),
        ext,
    );
    if door {
        (*w).doors += 1;
    } else {
        (*w).windows += 1;
    }
    write_design(w, fill, PlanRef::from_raw(o), OPENING_DESIGN);
    relate(
        w,
        c"IFCRELFILLSELEMENT".as_ptr().cast_mut(),
        id(o),
        opening,
        fill,
    );
    parts.push(fill);
}

unsafe fn export_walls(w: *mut Writer, parts: &mut Refs, level: *mut Json, rooms: *mut Faces) {
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let ops: *mut Json = get(plan(), c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let obj: *mut Json = at(walls, i);
                if (*w).failed {
                    return;
                }
                if (!is(obj, c"levelId".as_ptr().cast_mut(), id(level))
                    || (is(
                        obj,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || num(obj, c"height".as_ptr().cast_mut()) <= 0.0f64
                    || num(obj, c"thickness".as_ptr().cast_mut()) <= 0.0f64
                    || length(vec(obj)) < 0.01f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = pt(obj, c"a".as_ptr().cast_mut());
                let u: V = unit(vec(obj));
                let mut q: [V; 4] = [V::default(); 4];
                outline(walls, obj, &raw mut q as *mut V);
                {
                    let mut j: i32 = 0;
                    while j < 4 {
                        {
                            let d: V = sub(q[j as usize], a);
                            q[j as usize] = v(dot(d, u), cross(u, d));
                        }
                        j += 1;
                    }
                }
                let deck: bool = is(
                    obj,
                    c"kind".as_ptr().cast_mut(),
                    c"deck-railing".as_ptr().cast_mut(),
                );
                if (deck as i32) != 0 && !include_part(w, c"decks".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut base: f64 = -(1e+300f64 as f32) as f64;
                if deck {
                    {
                        let mut j: i32 = 0;
                        'cycle3: while j < (*rooms).edges {
                            {
                                let edge: Stretch = *(*rooms).edge.offset(j as isize);
                                if edge.wall != obj {
                                    {
                                        j += 1;
                                        continue 'cycle3;
                                    }
                                }
                                let mut adjacent: [i32; 2] = [edge.left, edge.right];
                                {
                                    let mut k: i32 = 0;
                                    while k < 2 {
                                        {
                                            let at0: i32 = adjacent[k as usize];
                                            let tag: *mut Json = (if at0 >= 0 && at0 < (*rooms).n {
                                                (*(*rooms).room.offset(at0 as isize)).tag
                                            } else {
                                                null_mut::<Json>()
                                            });
                                            if is_platform(plan(), tag) {
                                                base = fmax(base, platform_height(plan(), tag));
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
                let pl: i32 = local(
                    w,
                    (*w).floor,
                    a,
                    (if (fpclassify(2, 1, -1i32, -2i32, 0, base as f64) <= 0) {
                        base
                    } else {
                        0.0f64
                    }),
                    u,
                );
                let rail: bool = (is(
                    obj,
                    c"kind".as_ptr().cast_mut(),
                    c"railing".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || (deck as i32) != 0;
                let ext: bool = outer_stretch(rooms, obj, null_mut::<Json>());
                let kind: *mut i8 = str(get(
                    get(scene_library().data, c"wallKinds".as_ptr().cast_mut()),
                    text(obj, c"kind".as_ptr().cast_mut()),
                ));
                let type_: *mut Json = find_id(
                    get(plan(), c"wallTypes".as_ptr().cast_mut()),
                    text(obj, c"typeId".as_ptr().cast_mut()),
                );
                let mut name: *mut i8 = text(type_, c"name".as_ptr().cast_mut());
                if (*name) == 0 {
                    name = if (*kind as i32) != 0 {
                        kind
                    } else {
                        (if (ext as i32) != 0 {
                            c"Exterior Wall".as_ptr().cast_mut()
                        } else {
                            c"Interior Wall".as_ptr().cast_mut()
                        })
                    };
                }
                let mut body: i32 = 0;
                let cfg: *mut Json = get(obj, c"deckRail".as_ptr().cast_mut());
                if (deck as i32) != 0
                    && ((is(
                        cfg,
                        c"edge".as_ptr().cast_mut(),
                        c"open".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        || (is(
                            cfg,
                            c"edge".as_ptr().cast_mut(),
                            c"steps".as_ptr().cast_mut(),
                        ) as i32)
                            != 0)
                {
                    let mut ends: [V; 2] = [v(0.0f64, 0.0f64), v(length(vec(obj)), 0.0f64)];
                    let curve: i32 = line(w, &ends, false);
                    let axis: i32 = representation(
                        w,
                        (*w).axis_ctx,
                        c"Axis".as_ptr().cast_mut(),
                        c"Curve2D".as_ptr().cast_mut(),
                        &[curve],
                    );
                    body = entity!(
                        w,
                        c"IFCPRODUCTDEFINITIONSHAPE".as_ptr().cast_mut(),
                        c"$,$,(#%d)".as_ptr().cast_mut(),
                        axis
                    );
                } else {
                    body = prism(
                        w,
                        &q,
                        num(obj, c"height".as_ptr().cast_mut()),
                        length(vec(obj)),
                        if (rail as i32) != 0 { IS_RAIL } else { IS_WALL },
                    );
                }
                let ref_: i32 = product(
                    w,
                    if (rail as i32) != 0 {
                        c"IFCRAILING".as_ptr().cast_mut()
                    } else {
                        c"IFCWALL".as_ptr().cast_mut()
                    },
                    id(obj),
                    text(obj, c"ifcGuid".as_ptr().cast_mut()),
                    name,
                    if (*kind as i32) != 0 {
                        kind
                    } else {
                        text(type_, c"name".as_ptr().cast_mut())
                    },
                    pl,
                    body,
                    id(obj),
                );
                fputs(
                    if (rail as i32) != 0 {
                        c",.GUARDRAIL.);\n".as_ptr().cast_mut()
                    } else {
                        c",.STANDARD.);\n".as_ptr().cast_mut()
                    },
                    (*w).file,
                );
                parts.push(ref_);
                write_design(w, ref_, PlanRef::from_raw(obj), WALL_DESIGN);
                if deck {
                    write_design(w, ref_, PlanRef::from_raw(obj), DECK_EDGE_DESIGN);
                }
                if rail {
                    (*w).railings += 1;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*w).wall_count += 1;
                wall_assembly(w, ref_, obj, type_);
                external_property(
                    w,
                    ref_,
                    c"Pset_WallCommon".as_ptr().cast_mut(),
                    text(type_, c"name".as_ptr().cast_mut()),
                    ext,
                );
                {
                    let mut j: i32 = 0;
                    while j < count(ops) {
                        {
                            let op: *mut Json = at(ops, j);
                            if (*w).failed {
                                return;
                            }
                            if is(op, c"wallId".as_ptr().cast_mut(), id(obj)) {
                                export_opening(
                                    w,
                                    parts,
                                    op,
                                    obj,
                                    ref_,
                                    pl,
                                    outer_stretch(rooms, obj, op),
                                );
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

unsafe fn space_quantities(
    w: *mut Writer,
    space: i32,
    key: *mut i8,
    height: f64,
    perimeter: f64,
    gross: f64,
    net: f64,
) {
    let mut list: [i32; 6] = [
        entity!(
            w,
            c"IFCQUANTITYLENGTH".as_ptr().cast_mut(),
            c"'Height',$,$,%.10f,$".as_ptr().cast_mut(),
            (height * 0.0254f64)
        ),
        entity!(
            w,
            c"IFCQUANTITYLENGTH".as_ptr().cast_mut(),
            c"'FinishCeilingHeight',$,$,%.10f,$".as_ptr().cast_mut(),
            (height * 0.0254f64)
        ),
        entity!(
            w,
            c"IFCQUANTITYLENGTH".as_ptr().cast_mut(),
            c"'GrossPerimeter',$,$,%.10f,$".as_ptr().cast_mut(),
            (perimeter * 0.0254f64)
        ),
        entity!(
            w,
            c"IFCQUANTITYAREA".as_ptr().cast_mut(),
            c"'GrossFloorArea',$,$,%.10f,$".as_ptr().cast_mut(),
            ((gross * 0.0254f64) * 0.0254f64)
        ),
        entity!(
            w,
            c"IFCQUANTITYAREA".as_ptr().cast_mut(),
            c"'NetFloorArea',$,$,%.10f,$".as_ptr().cast_mut(),
            ((net * 0.0254f64) * 0.0254f64)
        ),
        entity!(
            w,
            c"IFCQUANTITYVOLUME".as_ptr().cast_mut(),
            c"'NetVolume',$,$,%.10f,$".as_ptr().cast_mut(),
            ((((net * height) * 0.0254f64) * 0.0254f64) * 0.0254f64)
        ),
    ];
    let qty: i32 = root(
        w,
        c"IFCELEMENTQUANTITY".as_ptr().cast_mut(),
        key,
        null_mut::<i8>(),
        c"Qto_SpaceBaseQuantities".as_ptr().cast_mut(),
    );
    fputs(c"$,".as_ptr().cast_mut(), (*w).file);
    write_refs((*w).file, &list);
    fputs(c");\n".as_ptr().cast_mut(), (*w).file);
    root(
        w,
        c"IFCRELDEFINESBYPROPERTIES".as_ptr().cast_mut(),
        key,
        null_mut::<i8>(),
        null_mut::<i8>(),
    );
    fprintf((*w).file, c"(#%d),#%d);\n".as_ptr().cast_mut(), space, qty);
}

unsafe fn export_rooms(w: *mut Writer, parts: &mut Refs, l: *mut Json, rooms: *mut Faces) {
    let mut spaces: Refs = Refs::new();
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*rooms).n && !(*w).failed {
            {
                let r: *mut Room = (*rooms).room.offset(i as isize);
                if (*r).n < 3 || (*r).n > MAX_POINTS {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut key: [i8; 512] = [0; 512];
                let mut label0: [i8; 40] = [0; 40];
                format_utf8!(
                    ((&raw mut key) as *mut i8),
                    size_of::<[i8; 512]>(),
                    c"%.210s/%d/%.210s".as_ptr().cast_mut(),
                    id(l),
                    i,
                    id((*r).tag)
                );
                snprintf(
                    &raw mut label0 as *mut i8,
                    size_of::<[i8; 40]>(),
                    c"%d".as_ptr().cast_mut(),
                    ((*w).level_index + 1) * 100 + i + 1,
                );
                let name: *mut i8 = room_name(scene_library(), plan(), (*r).tag);
                let kind: *mut i8 = room_kind(scene_library(), plan(), (*r).tag);
                let floor_outline = std::slice::from_raw_parts((*r).p, (*r).n as usize);
                let mut ring: Vec<V> = Vec::with_capacity(floor_outline.len());
                let mut height: f64 = 10000000000.0f64;
                let mut perimeter: f64 = 0.0f64;
                {
                    let mut j: i32 = 0;
                    while j < (*r).n {
                        {
                            let edge: i32 = *(*r).edges.offset(j as isize);
                            let e: Stretch = *(*rooms).edge.offset((edge / 2) as isize);
                            ring.push(if (edge & 1) != 0 { e.b } else { e.a });
                            let wall: *mut Json = e.wall;
                            let start: V = pt(wall, c"a".as_ptr().cast_mut());
                            let a: f64 = wall_top(wall, dist(e.a, start));
                            let b: f64 = wall_top(wall, dist(e.b, start));
                            if a > 0.0f64 && b > 0.0f64 {
                                height = fmin(height, fmin(a, b));
                            }
                            perimeter += dist(
                                floor_outline[j as usize],
                                floor_outline[((j + 1) % (*r).n) as usize],
                            );
                        }
                        j += 1;
                    }
                }
                let platform: bool = is_platform(plan(), (*r).tag);
                let gross: f64 = fabs(outline_area(&ring));
                let depth: f64 = num(l, c"floorThickness".as_ptr().cast_mut());
                if height >= 10000000000.0f64 {
                    height = number(l, c"height".as_ptr().cast_mut(), 96.0f64);
                }
                if !platform
                    && (include_part(w, c"slabs".as_ptr().cast_mut()) as i32) != 0
                    && depth > 0.0f64
                    && !(strcmp(kind, c"open-below".as_ptr().cast_mut()) == 0)
                {
                    let pl: i32 =
                        local(w, (*w).floor, v(0.0f64, 0.0f64), -depth, v(1.0f64, 0.0f64));
                    let mut floor0: [i8; 512] = [0; 512];
                    format_utf8!(
                        ((&raw mut floor0) as *mut i8),
                        size_of::<[i8; 512]>(),
                        c"Floor: %.480s".as_ptr().cast_mut(),
                        name
                    );
                    let ref_: i32 = product(
                        w,
                        c"IFCSLAB".as_ptr().cast_mut(),
                        &raw mut key as *mut i8,
                        null_mut::<i8>(),
                        &raw mut floor0 as *mut i8,
                        null_mut::<i8>(),
                        pl,
                        prism(w, &ring, depth, 0.0f64, IS_FLOOR),
                        null_mut::<i8>(),
                    );
                    fputs(c",.FLOOR.);\n".as_ptr().cast_mut(), (*w).file);
                    parts.push(ref_);
                }
                if !include_part(w, c"spaces".as_ptr().cast_mut())
                    || ((platform as i32) != 0 && !include_part(w, c"decks".as_ptr().cast_mut()))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let pl: i32 = local(
                    w,
                    (*w).floor,
                    v(0.0f64, 0.0f64),
                    if (platform as i32) != 0 {
                        platform_height(plan(), (*r).tag)
                    } else {
                        0.0f64
                    },
                    v(1.0f64, 0.0f64),
                );
                let type_: *mut i8 = text((*r).tag, c"type".as_ptr().cast_mut());
                let ext: bool = (platform as i32) != 0
                    || strcmp(kind, c"porch".as_ptr().cast_mut()) == 0
                    || strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0;
                let space0: i32 = product(
                    w,
                    c"IFCSPACE".as_ptr().cast_mut(),
                    &raw mut key as *mut i8,
                    text((*r).tag, c"ifcGuid".as_ptr().cast_mut()),
                    &raw mut label0 as *mut i8,
                    type_,
                    pl,
                    prism(w, floor_outline, height, 0.0f64, IS_ROOM),
                    name,
                );
                fprintf(
                    (*w).file,
                    c",.ELEMENT.,.%s.,$);\n".as_ptr().cast_mut(),
                    if (ext as i32) != 0 {
                        c"EXTERNAL".as_ptr().cast_mut()
                    } else {
                        c"INTERNAL".as_ptr().cast_mut()
                    },
                );
                spaces.push(space0);
                (*w).spaces += 1;
                space_quantities(
                    w,
                    space0,
                    &raw mut key as *mut i8,
                    height,
                    perimeter,
                    gross,
                    fabs((*r).area),
                );
                external_property(
                    w,
                    space0,
                    c"Pset_SpaceCommon".as_ptr().cast_mut(),
                    type_,
                    ext,
                );
            }
            i += 1;
        }
    }
    group(w, (*w).storey, &mut spaces, false);
}

/// The matching edges of a solid, above and below.
#[derive(Default)]
struct Rim {
    top: Refs,
    bottom: Refs,
}
unsafe fn boundary(w: *mut Writer, pts: &[i32], inner: bool) -> i32 {
    let loop_: i32 = reference_list(w, c"IFCPOLYLOOP".as_ptr().cast_mut(), pts);
    return entity!(
        w,
        (if ((inner as i32) != 0) {
            c"IFCFACEBOUND".as_ptr().cast_mut()
        } else {
            c"IFCFACEOUTERBOUND".as_ptr().cast_mut()
        }),
        c"#%d,.T.".as_ptr().cast_mut(),
        loop_
    );
}

unsafe fn shell_point(w: *mut Writer, p: V, z: f64) -> i32 {
    return entity!(
        w,
        c"IFCCARTESIANPOINT".as_ptr().cast_mut(),
        c"(%.10f,%.10f,%.10f)".as_ptr().cast_mut(),
        ((p).x * 0.0254f64),
        ((-(p).y) * 0.0254f64),
        (z * 0.0254f64)
    );
}

/// Turn a ring around while keeping its first point in place.
fn reverse_ring<T>(ring: &mut [T]) {
    if let [_, rest @ ..] = ring {
        rest.reverse();
    }
}

/// Where the top of a solid lies over each corner of its outline.
#[derive(Copy, Clone)]
enum Top<'a> {
    /// One height per corner.
    Heights(&'a [f64]),
    /// The surface of a roof plane, measured from `base`.
    Roof { plane: *mut Json, base: f64 },
}

/// The corners of a ring in writing order, without repeated points. Outlines
/// and holes run in opposite directions.
fn rim_order(q: &[V], area: f64, hole: bool) -> Vec<usize> {
    let mut order: Vec<usize> = Vec::with_capacity(q.len());
    for k in 0..q.len() {
        let i = if (area > 0.0) != hole && k != 0 {
            q.len() - k
        } else {
            k
        };
        let repeated = order
            .last()
            .is_some_and(|&last| dist(q[i], q[last]) < 1e-05 || dist(q[0], q[i]) < 1e-05);
        if !repeated {
            order.push(i);
        }
    }
    order
}

unsafe fn prism_brep(w: *mut Writer, q: &[V], top: Top, depth: f64, kind: i32) -> i32 {
    let holes: *mut Json = match top {
        Top::Roof { plane, .. } => roof_openings(plane),
        Top::Heights(_) => null_mut(),
    };
    let limit = MAX_POINTS as usize;
    if !(3..=limit).contains(&q.len())
        || depth <= 0.0f64
        || fabs(outline_area(q)) < 1e-08f64
        || (*w).failed
    {
        return 0;
    }
    if count(holes) > 256 {
        (*w).failed = true;
        return 0;
    }
    let mut rims: Vec<Rim> = Vec::with_capacity(count(holes) as usize + 1);
    let mut upper = Refs::new();
    let mut lower = Refs::new();
    for h in -1..count(holes) {
        if (*w).failed {
            break;
        }
        let inner = h >= 0;
        let cut = if inner {
            ring_points(at(holes, h))
        } else {
            Vec::new()
        };
        let ring: &[V] = if inner { &cut } else { q };
        if !(3..=limit).contains(&ring.len()) {
            continue;
        }
        let area: f64 = outline_area(ring);
        let mut r = Rim::default();
        for i in rim_order(ring, area, inner) {
            let p: V = ring[i];
            let z: f64 = match top {
                Top::Roof { plane, base } => roof_z(plane, p) - base,
                Top::Heights(heights) => heights[i],
            };
            r.top.push(shell_point(w, p, z));
            r.bottom.push(shell_point(w, p, z - depth));
        }
        if r.top.len() < 3 || fabs(area) < 1e-08f64 {
            if !inner {
                break;
            }
            continue;
        }
        upper.push(boundary(w, &r.top, inner));
        reverse_ring(&mut r.bottom);
        lower.push(boundary(w, &r.bottom, inner));
        reverse_ring(&mut r.bottom);
        rims.push(r);
    }
    let face = c"IFCFACE".as_ptr().cast_mut();
    let mut faces = Refs::new();
    if !rims.is_empty() {
        faces.push(reference_list(w, face, &upper));
        faces.push(reference_list(w, face, &lower));
    }
    for r in &rims {
        for i in 0..r.top.len() {
            if (*w).failed {
                break;
            }
            let k = (i + 1) % r.top.len();
            let side = [r.bottom[i], r.bottom[k], r.top[k], r.top[i]];
            let border: i32 = boundary(w, &side, false);
            faces.push(reference_list(w, face, &[border]));
        }
    }
    if rims.is_empty() || (*w).failed {
        return 0;
    }
    let shell: i32 = reference_list(w, c"IFCCLOSEDSHELL".as_ptr().cast_mut(), &faces);
    let item: i32 = entity!(
        w,
        c"IFCFACETEDBREP".as_ptr().cast_mut(),
        c"#%d".as_ptr().cast_mut(),
        shell
    );
    style_item(w, item, kind);
    return item;
}

unsafe fn export_roofs(w: *mut Writer, parts: &mut Refs, l: *mut Json) {
    if !include_part(w, c"roofs".as_ptr().cast_mut()) {
        return;
    }
    let roofs: *mut Json = get(plan(), c"roofPlanes".as_ptr().cast_mut());
    let mut slabs: Refs = Refs::new();
    let mut flat0: bool = true;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(roofs) {
            {
                let o: *mut Json = at(roofs, i);
                let ring: *mut Json = get(o, c"outline".as_ptr().cast_mut());
                if (*w).failed {
                    break 'cycle1;
                }
                if !is(o, c"levelId".as_ptr().cast_mut(), id(l))
                    || count(ring) < 3
                    || count(ring) > MAX_POINTS
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let brep: i32 = prism_brep(
                    w,
                    &ring_points(ring),
                    Top::Roof {
                        plane: o,
                        base: num(l, c"elevation".as_ptr().cast_mut()),
                    },
                    fmax(0.1f64, number(o, c"thickness".as_ptr().cast_mut(), 8.0f64)),
                    IS_ROOF,
                );
                if brep == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if fabs(num(o, c"pitch".as_ptr().cast_mut())) > 1e-06f64 {
                    flat0 = false;
                }
                let pl: i32 = local(w, (*w).floor, v(0.0f64, 0.0f64), 0.0f64, v(1.0f64, 0.0f64));
                let mut label0: [i8; 48] = [0; 48];
                snprintf(
                    &raw mut label0 as *mut i8,
                    size_of::<[i8; 48]>(),
                    c"Roof Plane %d".as_ptr().cast_mut(),
                    slabs.len() as i32 + 1,
                );
                let slab: i32 = product(
                    w,
                    c"IFCSLAB".as_ptr().cast_mut(),
                    id(o),
                    text(o, c"ifcGuid".as_ptr().cast_mut()),
                    &raw mut label0 as *mut i8,
                    null_mut::<i8>(),
                    pl,
                    body_items(w, &[brep], c"Brep".as_ptr().cast_mut()),
                    id(o),
                );
                fputs(c",.ROOF.);\n".as_ptr().cast_mut(), (*w).file);
                write_design(w, slab, PlanRef::from_raw(o), PLANE_DESIGN);
                slabs.push(slab);
                (*w).roofs += 1;
            }
            i += 1;
        }
    }
    if !slabs.is_empty() {
        let pl: i32 = local(w, (*w).floor, v(0.0f64, 0.0f64), 0.0f64, v(1.0f64, 0.0f64));
        let ref_: i32 = product(
            w,
            c"IFCROOF".as_ptr().cast_mut(),
            id(l),
            null_mut::<i8>(),
            c"Roof".as_ptr().cast_mut(),
            null_mut::<i8>(),
            pl,
            0,
            null_mut::<i8>(),
        );
        fprintf(
            (*w).file,
            c",.%s.);\n".as_ptr().cast_mut(),
            if (flat0 as i32) != 0 {
                c"FLAT_ROOF".as_ptr().cast_mut()
            } else {
                c"NOTDEFINED".as_ptr().cast_mut()
            },
        );
        group(w, ref_, &mut slabs, false);
        parts.push(ref_);
    }
}

unsafe fn rail_solid(
    w: *mut Writer,
    a: V,
    b: V,
    za: f64,
    zb: f64,
    height: f64,
    thick: f64,
    style0: i32,
) -> i32 {
    let offset: V = mul(perp(unit(sub(b, a))), thick * 0.5f64);
    let q: [V; 4] = [
        add(a, offset),
        add(b, offset),
        sub(b, offset),
        sub(a, offset),
    ];
    let z: [f64; 4] = [za + height, zb + height, zb + height, za + height];
    return prism_brep(w, &q, Top::Heights(&z), height, style0);
}

unsafe fn export_rail(
    w: *mut Writer,
    parts: &mut Refs,
    owner: *mut Json,
    rails: RailList,
    base: f64,
    deck: bool,
) {
    let mut items: Refs = Refs::new();
    let mut run: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < rails.n && !(*w).failed {
            {
                let r: RailRun = *rails.runs.offset(i as isize);
                let solid0: i32 = rail_solid(
                    w,
                    r.a,
                    r.b,
                    r.za - base,
                    r.zb - base,
                    r.height,
                    if (deck as i32) != 0 { 2.0f64 } else { 1.5f64 },
                    IS_RAIL,
                );
                if solid0 != 0 {
                    items.push(solid0);
                }
                if items.is_empty() || (!deck && !r.end && i + 1 < rails.n) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let pl: i32 = local(w, (*w).floor, v(0.0f64, 0.0f64), 0.0f64, v(1.0f64, 0.0f64));
                let mut key: [i8; 384] = [0; 384];
                let mut label0: [i8; 64] = [0; 64];
                format_utf8!(
                    ((&raw mut key) as *mut i8),
                    size_of::<[i8; 384]>(),
                    c"%.325s/rail/%d".as_ptr().cast_mut(),
                    id(owner),
                    {
                        let place = (&raw mut run);
                        *place += 1;
                        *place
                    }
                );
                snprintf(
                    &raw mut label0 as *mut i8,
                    size_of::<[i8; 64]>(),
                    c"%s %d".as_ptr().cast_mut(),
                    if (deck as i32) != 0 {
                        c"Deck Railing".as_ptr().cast_mut()
                    } else {
                        c"Handrail".as_ptr().cast_mut()
                    },
                    run,
                );
                let ref_: i32 = product(
                    w,
                    c"IFCRAILING".as_ptr().cast_mut(),
                    &raw mut key as *mut i8,
                    null_mut::<i8>(),
                    &raw mut label0 as *mut i8,
                    if (deck as i32) != 0 {
                        c"Deck Rail".as_ptr().cast_mut()
                    } else {
                        c"Handrail".as_ptr().cast_mut()
                    },
                    pl,
                    body_items(w, &items, c"Brep".as_ptr().cast_mut()),
                    null_mut::<i8>(),
                );
                fprintf(
                    (*w).file,
                    c",.%s.);\n".as_ptr().cast_mut(),
                    if (deck as i32) != 0 {
                        c"GUARDRAIL".as_ptr().cast_mut()
                    } else {
                        c"HANDRAIL".as_ptr().cast_mut()
                    },
                );
                parts.push(ref_);
                items.clear();
                (*w).railings += 1;
            }
            i += 1;
        }
    }
}

#[derive(Default)]
struct StairParts {
    pub w: *mut Writer,
    pub o: *mut Json,
    pub flight: Refs,
    pub parts: Refs,
    pub base: f64,
    pub step: f64,
    pub length: f64,
    pub flights: i32,
    pub landings: i32,
    pub deck: bool,
}
unsafe fn close_flight(s: &mut StairParts) {
    if s.flight.is_empty() {
        return;
    }
    let w: *mut Writer = s.w;
    let ramp: bool = is(
        s.o,
        c"type".as_ptr().cast_mut(),
        c"ramp".as_ptr().cast_mut(),
    );
    let mut key: [i8; 384] = [0; 384];
    let mut name: [i8; 64] = [0; 64];
    format_utf8!(
        ((&raw mut key) as *mut i8),
        size_of::<[i8; 384]>(),
        c"%.320s/flight/%d".as_ptr().cast_mut(),
        id(s.o),
        {
            let place = (&raw mut s.flights);
            *place += 1;
            *place
        }
    );
    snprintf(
        &raw mut name as *mut i8,
        size_of::<[i8; 64]>(),
        c"Flight %d".as_ptr().cast_mut(),
        s.flights,
    );
    let pl: i32 = local(w, (*w).floor, v(0.0f64, 0.0f64), 0.0f64, v(1.0f64, 0.0f64));
    let shape0: i32 = body_items(w, &s.flight, c"Brep".as_ptr().cast_mut());
    let ref_: i32 = product(
        w,
        if (ramp as i32) != 0 {
            c"IFCRAMPFLIGHT".as_ptr().cast_mut()
        } else {
            c"IFCSTAIRFLIGHT".as_ptr().cast_mut()
        },
        &raw mut key as *mut i8,
        null_mut::<i8>(),
        &raw mut name as *mut i8,
        null_mut::<i8>(),
        pl,
        shape0,
        null_mut::<i8>(),
    );
    if ramp {
        fputs(c",.STRAIGHT.);\n".as_ptr().cast_mut(), (*w).file);
    } else {
        let type_: *mut i8 = if (is(
            s.o,
            c"type".as_ptr().cast_mut(),
            c"spiral".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"SPIRAL".as_ptr().cast_mut()
        } else {
            (if (is(
                s.o,
                c"type".as_ptr().cast_mut(),
                c"curved".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"CURVED".as_ptr().cast_mut()
            } else {
                (if (is(
                    s.o,
                    c"type".as_ptr().cast_mut(),
                    c"winder".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    c"WINDER".as_ptr().cast_mut()
                } else {
                    c"STRAIGHT".as_ptr().cast_mut()
                })
            })
        };
        fprintf(
            (*w).file,
            c",%d,%d,%.10f,%.10f,.%s.);\n".as_ptr().cast_mut(),
            s.flight.len() as i32 + 1,
            s.flight.len() as i32,
            fmax(0.01f64, s.step) * 0.0254f64,
            fmax(0.01f64, s.length) * 0.0254f64,
            type_,
        );
    }
    s.parts.push(ref_);
    s.flight.clear();
}

unsafe extern "C" fn stair_part(ctx: *mut c_void, t: *mut Tread) {
    let s: &mut StairParts = &mut *ctx.cast::<StairParts>();
    let w: *mut Writer = s.w;
    if ((*t).count < 3 || (*t).count > MAX_POINTS || ((*w).failed as i32) != 0) {
        return;
    }
    let thick: f64 = number(s.o, c"treadThickness".as_ptr().cast_mut(), 1.0f64);
    let depth: f64 = if ((*t).ramp as i32) != 0 {
        6.0f64
    } else {
        (if ((*t).landing as i32) != 0 {
            fmax(6.75f64, thick)
        } else {
            (if (flag(s.o, c"openRisers".as_ptr().cast_mut()) as i32) != 0 {
                thick
            } else {
                fmax((*t).step, thick)
            })
        })
    };
    let points = std::slice::from_raw_parts((*t).points, (*t).count as usize);
    let top: Vec<f64> = (0..points.len())
        .map(|i| {
            (*t).top
                - s.base
                - if (*t).ramp && i < 2 {
                    (*t).step
                } else {
                    0.0f64
                }
        })
        .collect();
    let item: i32 = prism_brep(w, points, Top::Heights(&top), depth, IS_STAIR);
    if item == 0 {
        return;
    }
    if (*t).landing {
        close_flight(s);
        let pl: i32 = local(w, (*w).floor, v(0.0f64, 0.0f64), 0.0f64, v(1.0f64, 0.0f64));
        let mut key: [i8; 384] = [0; 384];
        let mut name: [i8; 64] = [0; 64];
        format_utf8!(
            ((&raw mut key) as *mut i8),
            size_of::<[i8; 384]>(),
            c"%.320s/landing/%d".as_ptr().cast_mut(),
            id(s.o),
            {
                let place = (&raw mut s.landings);
                *place += 1;
                *place
            }
        );
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 64]>(),
            c"Landing %d".as_ptr().cast_mut(),
            s.landings,
        );
        let slab: i32 = product(
            w,
            c"IFCSLAB".as_ptr().cast_mut(),
            &raw mut key as *mut i8,
            null_mut::<i8>(),
            &raw mut name as *mut i8,
            null_mut::<i8>(),
            pl,
            body_items(w, &[item], c"Brep".as_ptr().cast_mut()),
            null_mut::<i8>(),
        );
        fputs(c",.LANDING.);\n".as_ptr().cast_mut(), (*w).file);
        s.parts.push(slab);
    } else {
        s.step = (*t).step;
        s.length = (*t).end - (*t).start;
        s.flight.push(item);
    }
}

unsafe fn finish_stair(w: *mut Writer, parts: &mut Refs, s: &mut StairParts) {
    close_flight(s);
    if s.parts.is_empty() {
        return;
    }
    if (is(
        s.o,
        c"type".as_ptr().cast_mut(),
        c"landing".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && s.parts.len() == 1
    {
        write_design(w, s.parts[0], PlanRef::from_raw(s.o), STAIR_DESIGN);
        parts.push(s.parts[0]);
    } else {
        #[repr(C)]
        #[derive(Copy, Clone)]
        struct IfcRecord1221 {
            pub type_: *mut i8,
            pub label: *mut i8,
            pub kind: *mut i8,
        }
        const STAIRS: [IfcRecord1221; 8] = [
            IfcRecord1221 {
                type_: c"straight".as_ptr().cast_mut(),
                label: c"Straight Stair".as_ptr().cast_mut(),
                kind: c"STRAIGHT_RUN_STAIR".as_ptr().cast_mut(),
            },
            IfcRecord1221 {
                type_: c"l".as_ptr().cast_mut(),
                label: c"L-Shaped Stair".as_ptr().cast_mut(),
                kind: c"QUARTER_TURN_STAIR".as_ptr().cast_mut(),
            },
            IfcRecord1221 {
                type_: c"u".as_ptr().cast_mut(),
                label: c"U-Shaped Stair".as_ptr().cast_mut(),
                kind: c"HALF_TURN_STAIR".as_ptr().cast_mut(),
            },
            IfcRecord1221 {
                type_: c"winder".as_ptr().cast_mut(),
                label: c"Winder Stair".as_ptr().cast_mut(),
                kind: c"QUARTER_WINDING_STAIR".as_ptr().cast_mut(),
            },
            IfcRecord1221 {
                type_: c"spiral".as_ptr().cast_mut(),
                label: c"Spiral Stair".as_ptr().cast_mut(),
                kind: c"SPIRAL_STAIR".as_ptr().cast_mut(),
            },
            IfcRecord1221 {
                type_: c"curved".as_ptr().cast_mut(),
                label: c"Curved Stair".as_ptr().cast_mut(),
                kind: c"CURVED_RUN_STAIR".as_ptr().cast_mut(),
            },
            IfcRecord1221 {
                type_: c"ramp".as_ptr().cast_mut(),
                label: c"Ramp".as_ptr().cast_mut(),
                kind: c"STRAIGHT_RUN_RAMP".as_ptr().cast_mut(),
            },
            IfcRecord1221 {
                type_: c"landing".as_ptr().cast_mut(),
                label: c"Landing".as_ptr().cast_mut(),
                kind: c"NOTDEFINED".as_ptr().cast_mut(),
            },
        ];
        let ramp: bool = is(
            s.o,
            c"type".as_ptr().cast_mut(),
            c"ramp".as_ptr().cast_mut(),
        );
        let mut k: i32 = 0;
        {
            let mut i: i32 = 1;
            while (i < ((size_of::<[IfcRecord1221; 8]>() / size_of::<IfcRecord1221>()) as i32)) {
                if is(s.o, c"type".as_ptr().cast_mut(), STAIRS[i as usize].type_) {
                    k = i;
                }
                i += 1;
            }
        }
        let label0: *mut i8 = if (s.deck as i32) != 0 {
            c"Deck Steps".as_ptr().cast_mut()
        } else {
            STAIRS[k as usize].label
        };
        let pl: i32 = local(w, (*w).floor, v(0.0f64, 0.0f64), 0.0f64, v(1.0f64, 0.0f64));
        let whole: i32 = product(
            w,
            if (ramp as i32) != 0 {
                c"IFCRAMP".as_ptr().cast_mut()
            } else {
                c"IFCSTAIR".as_ptr().cast_mut()
            },
            id(s.o),
            (if (s.deck as i32) != 0 {
                null_mut::<i8>()
            } else {
                text(s.o, c"ifcGuid".as_ptr().cast_mut())
            }),
            label0,
            text(s.o, c"type".as_ptr().cast_mut()),
            pl,
            0,
            id(s.o),
        );
        fprintf(
            (*w).file,
            c",.%s.);\n".as_ptr().cast_mut(),
            STAIRS[k as usize].kind,
        );
        if !s.deck {
            write_design(w, whole, PlanRef::from_raw(s.o), STAIR_DESIGN);
        }
        group(w, whole, &mut s.parts, false);
        parts.push(whole);
    }
    (*w).stairs += 1;
}

unsafe fn export_stairs(w: *mut Writer, parts: &mut Refs, l: *mut Json) {
    if !include_part(w, c"stairs".as_ptr().cast_mut()) {
        return;
    }
    let a: *mut Json = get(plan(), c"stairs".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(a) {
            {
                let o: *mut Json = at(a, i);
                if (*w).failed {
                    break 'cycle1;
                }
                if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut s: StairParts = StairParts {
                    w: w,
                    o: o,
                    base: num(l, c"elevation".as_ptr().cast_mut()),
                    ..Default::default()
                };
                stair_layout(plan(), o, Some(stair_part), &raw mut s as *mut c_void);
                close_flight(&mut s);
                if !(*w).failed {
                    let mut rails: RailList = RailList::default();
                    stair_rails(plan(), o, &raw mut rails);
                    export_rail(w, &mut s.parts, o, rails, s.base, false);
                    free(rails.runs as *mut c_void);
                }
                finish_stair(w, parts, &mut s);
            }
            i += 1;
        }
    }
}

unsafe fn export_decks(w: *mut Writer, parts: &mut Refs, l: *mut Json, rooms: *mut Faces) {
    if !include_part(w, c"decks".as_ptr().cast_mut()) {
        return;
    }
    let a: *mut Json = get(plan(), c"decks".as_ptr().cast_mut());
    let base: f64 = num(l, c"elevation".as_ptr().cast_mut());
    {
        let mut i: i32 = -(*rooms).n;
        'cycle1: while i < count(a) && !(*w).failed {
            {
                let platform: bool = i < 0;
                let room: i32 = if (platform as i32) != 0 {
                    ((*rooms).n + i)
                } else {
                    (-1i32)
                };
                let o: *mut Json = if (platform as i32) != 0 {
                    (*(*rooms).room.offset(room as isize)).tag
                } else {
                    at(a, i)
                };
                if ((if (platform as i32) != 0 {
                    (!is_platform(plan(), o) as i32)
                } else {
                    ((!is(o, c"levelId".as_ptr().cast_mut(), id(l))
                        || count(get(o, c"pts".as_ptr().cast_mut())) < 3)
                        as i32)
                }) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut d: Deck = walking_deck(plan(), o, rooms, room);
                if (d.n < 3 || (d.limited as i32) != 0) {
                    if d.limited {
                        (*w).failed = true;
                    }
                    free_deck(&raw mut d);
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let name: *mut i8 = if (d.patio as i32) != 0 {
                    c"Patio".as_ptr().cast_mut()
                } else {
                    (if (d.porch as i32) != 0 {
                        c"Porch".as_ptr().cast_mut()
                    } else {
                        c"Deck".as_ptr().cast_mut()
                    })
                };
                let depth: f64 = if (d.slab as i32) != 0 {
                    d.thickness
                } else {
                    (1.0f64 + d.joist_depth)
                };
                let pl: i32 = local(
                    w,
                    (*w).floor,
                    v(0.0f64, 0.0f64),
                    d.top - base - depth,
                    v(1.0f64, 0.0f64),
                );
                let type_: *mut i8 = if (platform as i32) != 0 {
                    (if (d.porch as i32) != 0 {
                        c"Porch Room".as_ptr().cast_mut()
                    } else {
                        c"Deck Room".as_ptr().cast_mut()
                    })
                } else {
                    name
                };
                let ref_: i32 = product(
                    w,
                    c"IFCSLAB".as_ptr().cast_mut(),
                    id(o),
                    text(
                        o,
                        if (platform as i32) != 0 {
                            c"ifcPlatformGuid".as_ptr().cast_mut()
                        } else {
                            c"ifcGuid".as_ptr().cast_mut()
                        },
                    ),
                    name,
                    type_,
                    pl,
                    prism(
                        w,
                        std::slice::from_raw_parts(d.outline, d.n as usize),
                        depth,
                        0.0f64,
                        if (d.slab as i32) != 0 {
                            IS_FLOOR
                        } else {
                            IS_DECK
                        },
                    ),
                    id(o),
                );
                fputs(c",.FLOOR.);\n".as_ptr().cast_mut(), (*w).file);
                parts.push(ref_);
                write_design(w, ref_, PlanRef::from_raw(d.cfg), DECK_DESIGN);
                export_finish(w, ref_, o, d.surface_slot);
                (*w).decks += 1;
                export_rail(w, parts, o, d.rails, base, true);
                let mut s: StairParts = StairParts {
                    w: w,
                    o: o,
                    base: base,
                    length: 11.0f64,
                    deck: true,
                    ..Default::default()
                };
                let mut previous: f64 = d.top;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < d.used && !(*w).failed {
                        {
                            let t: *mut DeckPart = d.parts.offset(j as isize);
                            if (*t).type_ != DK_STEP && (*t).type_ != DK_STEP_BLOCK {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !s.flight.is_empty() && fabs((*t).z - previous) < 0.01f64 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let z: f64 = (*t).z - base;
                            let heights: [f64; 4] = [z, z, z, z];
                            let q: [V; 4] = (*t).q;
                            let mut ring: [V; 4] = q;
                            let next: *mut DeckPart = d.parts.wrapping_offset((j + 1) as isize);
                            if (*t).type_ == DK_STEP
                                && j + 1 < d.used
                                && (*next).type_ == DK_STEP
                                && fabs((*next).z - (*t).z) < 0.01f64
                            {
                                let other: [V; 4] = (*next).q;
                                let shift: V = sub(other[0], q[0]);
                                let middle: V = mul(add(q[0], q[2]), 0.5f64);
                                for k in 0..4 {
                                    if dot(sub(q[k], middle), shift) > 0.0f64 {
                                        ring[k] = other[k];
                                    }
                                }
                            }
                            let item: i32 =
                                prism_brep(w, &ring, Top::Heights(&heights), 1.0f64, IS_DECK);
                            if item != 0 {
                                s.step = fabs((*t).z - previous);
                                previous = (*t).z;
                                s.flight.push(item);
                            }
                        }
                        j += 1;
                    }
                }
                finish_stair(w, parts, &mut s);
                free_deck(&raw mut d);
            }
            i += 1;
        }
    }
}

unsafe fn concrete_prism(w: *mut Writer, profile: i32, height: f64) -> i32 {
    let mut item: i32 = entity!(
        w,
        c"IFCEXTRUDEDAREASOLID".as_ptr().cast_mut(),
        c"#%d,#%d,#%d,%.10f".as_ptr().cast_mut(),
        profile,
        (*w).origin,
        (*w).vertical,
        (height * 0.0254f64)
    );
    style_item(w, item, IS_FLOOR);
    return shape(w, &[item], 0.0f64);
}

unsafe fn concrete_body(w: *mut Writer, outer: &[V], holes: &[i32], height: f64) -> i32 {
    let ring: i32 = line(w, outer, true);
    let mut profile: i32 = 0;
    if !holes.is_empty() {
        profile = begin_entity(w, c"IFCARBITRARYPROFILEDEFWITHVOIDS".as_ptr().cast_mut());
        fprintf((*w).file, c".AREA.,$,#%d,".as_ptr().cast_mut(), ring);
        write_refs((*w).file, holes);
        fputs(c");\n".as_ptr().cast_mut(), (*w).file);
    } else {
        profile = entity!(
            w,
            c"IFCARBITRARYCLOSEDPROFILEDEF".as_ptr().cast_mut(),
            c".AREA.,$,#%d".as_ptr().cast_mut(),
            ring
        );
    }
    return concrete_prism(w, profile, height);
}

unsafe fn export_finish(w: *mut Writer, ref_: i32, o: *mut Json, slot: *mut i8) {
    let mat: *mut i8 = surface_override(plan(), o, slot);
    if (*mat) != 0 {
        let field: i32 = value_property(
            w,
            c"Finish".as_ptr().cast_mut(),
            c"IFCLABEL".as_ptr().cast_mut(),
            mat,
        );
        properties(w, ref_, c"O3HD_Surface".as_ptr().cast_mut(), &[field]);
    }
}

/// Move every edge of a ring inward, or None if the ring would collapse.
fn inset_ring(q: &[V], inset: f64) -> Option<Vec<V>> {
    let mut out = vec![V::default(); q.len()];
    offset_outline(q, inset, &mut out).then_some(out)
}

unsafe fn export_slab(w: *mut Writer, parts: &mut Refs, slab: *mut Json) {
    let outline0: *mut Json = get(slab, c"pts".as_ptr().cast_mut());
    let edge: *mut Json = get(slab, c"footing".as_ptr().cast_mut());
    let n: i32 = count(outline0);
    if ((flag(slab, c"hole".as_ptr().cast_mut()) as i32) != 0 || n < 3) {
        return;
    }
    if n > 2048 {
        (*w).failed = true;
        return;
    }
    let depth: f64 = clamp(
        number(slab, c"thickness".as_ptr().cast_mut(), 4.0f64),
        0.01f64,
        12000.0f64,
    );
    let z: f64 = num(slab, c"top".as_ptr().cast_mut()) - depth;
    let q: Vec<V> = ring_points(outline0);
    let mut holes: Refs = Refs::new();
    let (drawing, piece) = unsafe { (PlanRef::from_raw(plan()), PlanRef::from_raw(slab)) };
    for cut in slab_openings(drawing, piece) {
        let points: Vec<_> = cut.children().map(PlanRef::xy).collect();
        holes.push(line(w, &points, true));
    }
    let body: i32 = concrete_body(w, &q, &holes, depth);
    let pl: i32 = local(w, (*w).floor, v(0.0f64, 0.0f64), z, v(1.0f64, 0.0f64));
    let ref_: i32 = product(
        w,
        c"IFCSLAB".as_ptr().cast_mut(),
        id(slab),
        text(slab, c"ifcGuid".as_ptr().cast_mut()),
        c"Concrete slab".as_ptr().cast_mut(),
        c"Slab".as_ptr().cast_mut(),
        pl,
        body,
        id(slab),
    );
    fputs(c",.BASESLAB.);\n".as_ptr().cast_mut(), (*w).file);
    parts.push(ref_);
    (*w).slabs += 1;
    export_finish(w, ref_, slab, c"surface".as_ptr().cast_mut());
    write_design(w, ref_, PlanRef::from_raw(slab), SLAB_DESIGN);
    let width: f64 = num(edge, c"width".as_ptr().cast_mut());
    let extra: f64 = num(edge, c"depth".as_ptr().cast_mut()) - depth;
    let offset: f64 = num(edge, c"offset".as_ptr().cast_mut());
    if width > 0.0f64 && extra > 0.001f64 {
        let outer = inset_ring(&q, -offset);
        let cut: Option<i32> = match inset_ring(&q, width - offset) {
            Some(inner) => Some(line(w, &inner, true)),
            None => None,
        };
        let footing: i32 = concrete_body(w, outer.as_deref().unwrap_or(&q), cut.as_slice(), extra);
        let base: i32 = local(w, pl, v(0.0f64, 0.0f64), -extra, v(1.0f64, 0.0f64));
        let item: i32 = product(
            w,
            c"IFCFOOTING".as_ptr().cast_mut(),
            id(slab),
            null_mut::<i8>(),
            c"Thickened edge".as_ptr().cast_mut(),
            c"Slab edge".as_ptr().cast_mut(),
            base,
            footing,
            null_mut::<i8>(),
        );
        fputs(c",.STRIP_FOOTING.);\n".as_ptr().cast_mut(), (*w).file);
        let mut elements: Refs = Refs::new();
        elements.push(item);
        group(w, ref_, &mut elements, false);
    }
}

unsafe fn export_foundations(w: *mut Writer, parts: &mut Refs, l: *mut Json) {
    if !include_part(w, c"foundations".as_ptr().cast_mut()) {
        return;
    }
    let slabs: *mut Json = get(plan(), c"slabs".as_ptr().cast_mut());
    let piers: *mut Json = get(plan(), c"piers".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(slabs) {
            {
                let o: *mut Json = at(slabs, i);
                if (*w).failed {
                    return;
                }
                if is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                    export_slab(w, parts, o);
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
                if (*w).failed {
                    return;
                }
                if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let square: bool = is(
                    o,
                    c"shape".as_ptr().cast_mut(),
                    c"square".as_ptr().cast_mut(),
                );
                let height: f64 = clamp(
                    number(
                        o,
                        c"height".as_ptr().cast_mut(),
                        (if (square as i32) != 0 { 8 } else { 24 }) as f64,
                    ),
                    0.01f64,
                    12000.0f64,
                );
                let width: f64 = clamp(
                    number(
                        o,
                        c"width".as_ptr().cast_mut(),
                        (if (square as i32) != 0 { 24 } else { 12 }) as f64,
                    ),
                    0.1f64,
                    12000.0f64,
                );
                let pl: i32 = local(
                    w,
                    (*w).floor,
                    xy(o),
                    num(o, c"top".as_ptr().cast_mut()) - height,
                    rotate(v(1.0f64, 0.0f64), num(o, c"rotation".as_ptr().cast_mut())),
                );
                let profile: i32 = if (square as i32) != 0 {
                    entity!(
                        w,
                        c"IFCRECTANGLEPROFILEDEF".as_ptr().cast_mut(),
                        c".AREA.,$,$,%.10f,%.10f".as_ptr().cast_mut(),
                        (width * 0.0254f64),
                        (width * 0.0254f64)
                    )
                } else {
                    entity!(
                        w,
                        c"IFCCIRCLEPROFILEDEF".as_ptr().cast_mut(),
                        c".AREA.,$,$,%.10f".as_ptr().cast_mut(),
                        ((width * 0.0254f64) * 0.5f64)
                    )
                };
                let ref_: i32 = product(
                    w,
                    c"IFCFOOTING".as_ptr().cast_mut(),
                    id(o),
                    text(o, c"ifcGuid".as_ptr().cast_mut()),
                    if (square as i32) != 0 {
                        c"Square pad".as_ptr().cast_mut()
                    } else {
                        c"Round pier".as_ptr().cast_mut()
                    },
                    null_mut::<i8>(),
                    pl,
                    concrete_prism(w, profile, height),
                    id(o),
                );
                fputs(c",.PAD_FOOTING.);\n".as_ptr().cast_mut(), (*w).file);
                parts.push(ref_);
                (*w).piers += 1;
                export_finish(w, ref_, o, c"body".as_ptr().cast_mut());
            }
            i += 1;
        }
    }
}

unsafe fn export_parts(w: *mut Writer, parts: &mut Refs, l: *mut Json) {
    let beams: *mut Json = get(plan(), c"beams".as_ptr().cast_mut());
    let items: *mut Json = get(plan(), c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(beams) {
            {
                let o: *mut Json = at(beams, i);
                if (*w).failed {
                    return;
                }
                if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let width: f64 = num(o, c"width".as_ptr().cast_mut());
                let h: f64 = num(o, c"depth".as_ptr().cast_mut());
                let len: f64 = length(vec(o));
                if width <= 0.0f64 || h <= 0.0f64 || len <= 0.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let pl: i32 = local(
                    w,
                    (*w).floor,
                    pt(o, c"a".as_ptr().cast_mut()),
                    number(
                        o,
                        c"top".as_ptr().cast_mut(),
                        num(l, c"height".as_ptr().cast_mut()),
                    ) - h,
                    unit(vec(o)),
                );
                let ref_: i32 = product(
                    w,
                    c"IFCBEAM".as_ptr().cast_mut(),
                    id(o),
                    text(o, c"ifcGuid".as_ptr().cast_mut()),
                    c"Beam".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                    pl,
                    box_(w, 0.0f64, len, width, h, IS_EQUIPMENT),
                    id(o),
                );
                fputs(c",.BEAM.);\n".as_ptr().cast_mut(), (*w).file);
                parts.push(ref_);
            }
            i += 1;
        }
    }
    if !include_part(w, c"objects".as_ptr().cast_mut()) {
        return;
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                if (*w).failed {
                    return;
                }
                if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let width: f64 = num(o, c"width".as_ptr().cast_mut());
                let d: f64 = num(o, c"depth".as_ptr().cast_mut());
                let h: f64 = num(o, c"height".as_ptr().cast_mut());
                if width <= 0.0f64 || d <= 0.0f64 || h <= 0.0f64 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let def: *mut Json = definition(scene_library(), o);
                let category: *mut i8 = text(def, c"category".as_ptr().cast_mut());
                let name: *mut i8 = if (*text(o, c"label".as_ptr().cast_mut()) as i32) != 0 {
                    text(o, c"label".as_ptr().cast_mut())
                } else {
                    text(def, c"name".as_ptr().cast_mut())
                };
                let catalog_name = c_bytes(text(def, c"name".as_ptr().cast_mut()));
                let cls = object_class(
                    c_bytes(category),
                    if catalog_name.is_empty() {
                        c_bytes(name)
                    } else {
                        catalog_name
                    },
                );
                if cls.entity == c"IFCGEOGRAPHICELEMENT" {
                    i += 1;
                    continue 'cycle2;
                }
                let kind = if cls.entity.to_bytes().starts_with(b"IFCFURN") {
                    IS_OBJECT
                } else if cls.entity == c"IFCSANITARYTERMINAL" || cls.entity == c"IFCLIGHTFIXTURE" {
                    IS_FIXTURE
                } else {
                    IS_EQUIPMENT
                };
                let pl: i32 = local(
                    w,
                    (*w).floor,
                    xy(o),
                    num(o, c"elevation".as_ptr().cast_mut()),
                    rotate(v(1.0f64, 0.0f64), num(o, c"rotation".as_ptr().cast_mut())),
                );
                let ref_: i32 = product(
                    w,
                    cls.entity.as_ptr().cast_mut(),
                    id(o),
                    text(o, c"ifcGuid".as_ptr().cast_mut()),
                    if (*name as i32) != 0 {
                        name
                    } else {
                        c"Object".as_ptr().cast_mut()
                    },
                    category,
                    pl,
                    box_(w, (-width) / 2.0f64, width, d, h, kind),
                    text(o, c"catalogId".as_ptr().cast_mut()),
                );
                if let Some(kind) = cls.kind {
                    fprintf((*w).file, c",.%s.".as_ptr().cast_mut(), kind.as_ptr());
                }
                fputs(c");\n".as_ptr().cast_mut(), (*w).file);
                parts.push(ref_);
                (*w).objects += 1;
            }
            i += 1;
        }
    }
}

/// A triangle mesh. Faces hold point numbers that start at 1, as in the file.
#[derive(Default)]
struct Tessellation {
    points: Vec<V3>,
    faces: Vec<[i32; 3]>,
    limit: usize,
}
impl Tessellation {
    fn new(points: usize, faces: usize) -> Self {
        Self {
            points: Vec::with_capacity(points),
            faces: Vec::with_capacity(faces),
            limit: faces,
        }
    }

    /// Add a face from point numbers that start at 0.
    fn face(&mut self, a: usize, b: usize, c: usize) {
        if self.faces.len() < self.limit {
            self.faces.push([a, b, c].map(|i| i as i32 + 1));
        }
    }
}

unsafe fn faceset(w: *mut Writer, t: &Tessellation, closed: bool, kind: i32) -> i32 {
    if _ftelli64((*w).file) > ((32u32 * 1024u32 * 1024u32) as i64) {
        (*w).failed = true;
    }
    if t.faces.is_empty() || (*w).failed {
        return 0;
    }
    let f: *mut c_void = (*w).file;
    let comma = |i: usize| if i != 0 { c"," } else { c"" }.as_ptr().cast_mut();
    let vertex: i32 = begin_entity(w, c"IFCCARTESIANPOINTLIST3D".as_ptr().cast_mut());
    fputc(40, f);
    for (i, p) in t.points.iter().enumerate() {
        fprintf(
            f,
            c"%s(%.10f,%.10f,%.10f)".as_ptr().cast_mut(),
            comma(i),
            p.x * 0.0254f64,
            p.y * 0.0254f64,
            p.z * 0.0254f64,
        );
    }
    fputs(c"));\n".as_ptr().cast_mut(), f);
    let item: i32 = begin_entity(w, c"IFCTRIANGULATEDFACESET".as_ptr().cast_mut());
    fprintf(
        f,
        c"#%d,$,.%c.,(".as_ptr().cast_mut(),
        vertex,
        if closed { 84 } else { 70 },
    );
    for (i, &[a, b, c]) in t.faces.iter().enumerate() {
        fprintf(f, c"%s(%d,%d,%d)".as_ptr().cast_mut(), comma(i), a, b, c);
    }
    fputs(c"),$);\n".as_ptr().cast_mut(), f);
    style_item(w, item, kind);
    return item;
}

unsafe fn ground_mesh(w: *mut Writer, field: Option<TerrainView<'_>>) -> i32 {
    let Some(field) = field else {
        return 0;
    };
    if field.perimeter.count() < 3 || !field.bounds.valid {
        return 0;
    }
    let t = grid_mesh(field.bounds, |p| field.inside(p), |p| field.site_height(p));
    unsafe { faceset(w, &t, false, IS_GROUND) }
}

/// Cover a box with triangles, keeping those whose middle is `inside`. Points
/// are numbered as they are first used.
fn grid_mesh(area: Bounds, inside: impl Fn(V) -> bool, height: impl Fn(V) -> f64) -> Tessellation {
    let size: V = sub(area.hi, area.lo);
    let cell: f64 = fmax(24.0f64, fmax(size.x, size.y) / 72.0f64);
    let nx = clamp(ceil(size.x / cell), 1.0f64, 72.0f64) as usize;
    let ny = clamp(ceil(size.y / cell), 1.0f64, 72.0f64) as usize;
    let row = nx + 1;
    let mut t = Tessellation::new(row * (ny + 1), nx * ny * 2);
    let mut vertex: Vec<Option<usize>> = vec![None; row * (ny + 1)];
    let spot = |index: usize| {
        let offset = v(
            fmin(size.x, cell * ((index % row) as f64)),
            fmin(size.y, cell * ((index / row) as f64)),
        );
        add(area.lo, offset)
    };
    for j in 0..ny {
        for i in 0..nx {
            let a = j * row + i;
            for corners in [[a, a + row + 1, a + 1], [a, a + row, a + row + 1]] {
                let mid = corners
                    .iter()
                    .fold(V::default(), |mid, &corner| add(mid, spot(corner)));
                if !inside(mul(mid, 1.0f64 / 3.0f64)) {
                    continue;
                }
                let [a, b, c] = corners.map(|index| {
                    *vertex[index].get_or_insert_with(|| {
                        let q = spot(index);
                        t.points.push(V3 {
                            x: q.x,
                            y: -q.y,
                            z: height(q),
                        });
                        t.points.len() - 1
                    })
                });
                t.face(a, b, c);
            }
        }
    }
    t
}

unsafe fn site_shape_ifc(w: *mut Writer, field: Option<TerrainView<'_>>) -> i32 {
    let mut reps: [i32; 2] = [0; 2];
    let mut n: i32 = 0;
    let terrain: i32 = ground_mesh(w, field);
    if terrain != 0 {
        reps[{
            let old = n;
            n += 1;
            old
        } as usize] = representation(
            w,
            (*w).body_ctx,
            c"Body".as_ptr().cast_mut(),
            c"Tessellation".as_ptr().cast_mut(),
            &[terrain],
        );
    }
    let lines: *mut Json = get(plan(), c"propertyLines".as_ptr().cast_mut());
    let mut curves: Refs = Refs::new();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(lines) {
            {
                let o: *mut Json = at(lines, i);
                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                if (*w).failed {
                    break 'cycle1;
                }
                if count(pts) < 2 || count(pts) > MAX_POINTS {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let closed = flag(o, c"closed".as_ptr().cast_mut()) && count(pts) >= 3;
                curves.push(line(w, &ring_points(pts), closed));
            }
            i += 1;
        }
    }
    if !curves.is_empty() {
        reps[{
            let old = n;
            n += 1;
            old
        } as usize] = representation(
            w,
            (*w).footprint_ctx,
            c"FootPrint".as_ptr().cast_mut(),
            c"Curve2D".as_ptr().cast_mut(),
            &curves,
        );
    }
    if n == 0 {
        return 0;
    }
    let shape0: i32 = begin_entity(w, c"IFCPRODUCTDEFINITIONSHAPE".as_ptr().cast_mut());
    fputs(c"'Site',$,".as_ptr().cast_mut(), (*w).file);
    write_refs((*w).file, &reps[..n as usize]);
    fputs(c");\n".as_ptr().cast_mut(), (*w).file);
    return shape0;
}

unsafe fn plant_crown(
    w: *mut Writer,
    rx: f64,
    ry: f64,
    height: f64,
    tree: bool,
    palm: bool,
) -> i32 {
    let z: f64 = if palm {
        0.86f64
    } else if tree {
        0.625f64
    } else {
        0.5f64
    };
    return faceset(w, &crown_mesh(rx, ry, height, z), true, IS_LEAVES);
}

/// An ellipsoid that reaches up to `height`, with its middle at `z` of it.
fn crown_mesh(rx: f64, ry: f64, height: f64, z: f64) -> Tessellation {
    const SEG: usize = 12;
    const RINGS: usize = 8;
    let rz: f64 = 1.0f64 - z;
    let bottom = 1 + (RINGS - 1) * SEG;
    let mut t = Tessellation::new(bottom + 1, (RINGS - 1) * SEG * 2);
    t.points.push(V3 {
        x: 0.0f64,
        y: 0.0f64,
        z: height,
    });
    for k in 1..RINGS {
        let angle: f64 = ((k as f64) * 3.141592653589793f64) / (RINGS as f64);
        for j in 0..SEG {
            let a: f64 = (((j * 2) as f64) * 3.141592653589793f64) / (SEG as f64);
            let i = t.points.len();
            let next = 1 + (k - 1) * SEG + ((j + 1) % SEG);
            t.points.push(V3 {
                x: rx * sin(angle) * cos(a),
                y: ry * sin(angle) * sin(a),
                z: height * (z + rz * cos(angle)),
            });
            if k == 1 {
                t.face(0, i, next);
            }
            if k < RINGS - 1 {
                t.face(i, i + SEG, next + SEG);
                t.face(i, next + SEG, next);
            } else {
                t.face(next, i, bottom);
            }
        }
    }
    t.points.push(V3 {
        x: 0.0f64,
        y: 0.0f64,
        z: height * (z - rz),
    });
    t
}

unsafe fn plant_trunk(w: *mut Writer, radius: f64, height: f64) -> i32 {
    return faceset(w, &trunk_mesh(radius, height), true, IS_TRUNK);
}

fn trunk_mesh(radius: f64, height: f64) -> Tessellation {
    const SEG: usize = 8;
    let mut t = Tessellation::new(SEG * 2, 4 * SEG - 4);
    for k in 0..2 {
        for i in 0..SEG {
            let a: f64 = (((i * 2) as f64) * 3.141592653589793f64) / (SEG as f64);
            t.points.push(V3 {
                x: radius * cos(a),
                y: radius * sin(a),
                z: (k as f64) * height,
            });
        }
    }
    for i in 0..SEG {
        let next = (i + 1) % SEG;
        t.face(i, next, next + SEG);
        t.face(i, next + SEG, i + SEG);
        if i != 0 && i < SEG - 1 {
            t.face(0, next, i);
            t.face(SEG, i + SEG, next + SEG);
        }
    }
    t
}

unsafe fn paving_solid(
    w: *mut Writer,
    o: *mut Json,
    field: Option<TerrainView<'_>>,
    grade: f64,
) -> i32 {
    let mut q = paving_points(PlanRef::from_raw(o));
    if !(3..=MAX_POINTS as usize).contains(&q.len()) {
        return 0;
    }
    q.dedup_by(|p, last| dist(*last, *p) <= 0.0001f64);
    if q.len() > 2 && dist(q[0], q[q.len() - 1]) < 0.0001f64 {
        q.pop();
    }
    if q.len() < 3 {
        return 0;
    }
    let depth: f64 = fmax(1.0f64, number(o, c"thickness".as_ptr().cast_mut(), 4.0f64));
    let item = PlanRef::from_raw(o);
    let t = paving_mesh(&q, depth, |p| paved_surface(field, item, p, grade));
    return faceset(w, &t, true, IS_PAVING);
}

/// Clip convex ears in plan space, then drape both sides over the grade.
/// Matching indices keep the perimeter closed on sloping driveways. The mesh
/// has no faces if the outline cannot be cut into triangles.
fn paving_mesh(q: &[V], depth: f64, height: impl Fn(V) -> f64) -> Tessellation {
    let n = q.len();
    let mut t = Tessellation::new(2 * n, (4 * n).saturating_sub(4));
    if n < 3 {
        return t;
    }
    t.points.extend(q.iter().map(|&p| V3 {
        x: p.x,
        y: -p.y,
        z: height(p),
    }));
    for i in 0..n {
        let top = t.points[i];
        t.points.push(V3 {
            z: top.z - depth,
            ..top
        });
    }
    let mut ix: Vec<usize> = (0..n).collect();
    if outline_area(q) > 0.0f64 {
        ix.reverse();
    }
    for i in 0..n {
        let a = ix[i];
        let b = ix[(i + 1) % n];
        t.face(a + n, b + n, b);
        t.face(a + n, b, a);
    }
    let mut i = 0;
    let mut missed = 0;
    let mut work = 0;
    while ix.len() > 2 && missed < ix.len() && work < 24000000 {
        let left = ix.len();
        let a = ix[(i + left - 1) % left];
        let b = ix[i];
        let c = ix[(i + 1) % left];
        let (x, y, z) = (q[a], q[b], q[c]);
        let ab: V = sub(y, x);
        let bc: V = sub(z, y);
        let ca: V = sub(x, z);
        let ear = cross(ab, bc) < -1e-10f64
            && ix.iter().all(|&k| {
                work += 1;
                let p: V = q[k];
                k == a
                    || k == b
                    || k == c
                    || cross(ab, sub(p, x)) > 1e-10f64
                    || cross(bc, sub(p, y)) > 1e-10f64
                    || cross(ca, sub(p, z)) > 1e-10f64
            });
        if ear {
            t.face(a, b, c);
            t.face(c + n, b + n, a + n);
            ix.remove(i);
            missed = 0;
            i = (i + ix.len() - 1) % ix.len();
        } else {
            missed += 1;
            i = (i + 1) % left;
        }
    }
    if ix.len() > 2 {
        t.faces.clear();
    }
    t
}

unsafe fn export_site(w: *mut Writer, field: Option<TerrainView<'_>>) {
    let p: *mut Json = plan();
    let site: *mut Json = get(scene_library().data, c"site".as_ptr().cast_mut());
    let paved: *mut Json = get(p, c"paved".as_ptr().cast_mut());
    let fences: *mut Json = get(p, c"fences".as_ptr().cast_mut());
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let grade: f64 = grade_height(p);
    let mut parts: Refs = Refs::new();
    let zero: V = V::default();
    let east: V = v(1.0f64, 0.0f64);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(paved) {
            {
                if (*w).failed {
                    break 'cycle1;
                }
                let o: *mut Json = at(paved, i);
                let item: i32 = paving_solid(w, o, field, grade);
                if item == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut name: *mut i8 = text(o, c"label".as_ptr().cast_mut());
                if (*name) == 0 {
                    name = text(
                        get(
                            get(site, c"paved".as_ptr().cast_mut()),
                            text(o, c"kind".as_ptr().cast_mut()),
                        ),
                        c"label".as_ptr().cast_mut(),
                    );
                }
                let pl: i32 = local(w, (*w).site_pl, zero, 0.0f64, east);
                let slab: i32 = product(
                    w,
                    c"IFCSLAB".as_ptr().cast_mut(),
                    id(o),
                    text(o, c"ifcGuid".as_ptr().cast_mut()),
                    if (*name as i32) != 0 {
                        name
                    } else {
                        c"Paving".as_ptr().cast_mut()
                    },
                    c"PAVING".as_ptr().cast_mut(),
                    pl,
                    body_items(w, &[item], c"Tessellation".as_ptr().cast_mut()),
                    id(o),
                );
                fputs(c",.USERDEFINED.);\n".as_ptr().cast_mut(), (*w).file);
                parts.push(slab);
                write_design(w, slab, PlanRef::from_raw(o), PAVING_DESIGN);
                (*w).paving += 1;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(fences) {
            {
                if (*w).failed {
                    break 'cycle2;
                }
                let o: *mut Json = at(fences, i);
                let fence = PlanRef::from_raw(o);
                let closed = fence.flag(c"closed");
                let path = path_points(fence, closed);
                let mut solids = Refs::new();
                let h = fence.number(c"height", 72.);
                let thick = if matches!(
                    fence.text(c"style").to_bytes(),
                    b"chain-link" | b"wrought-iron"
                ) {
                    1.
                } else {
                    1.5
                };
                let edges = if closed {
                    path.len()
                } else {
                    path.len().saturating_sub(1)
                };
                for (&a, &b) in path.iter().zip(path.iter().cycle().skip(1)).take(edges) {
                    if (*w).failed {
                        break;
                    }
                    let panel = rail_solid(
                        w,
                        a,
                        b,
                        field.map_or(grade, |g| g.site_height(a)),
                        field.map_or(grade, |g| g.site_height(b)),
                        h,
                        thick,
                        IS_FENCE,
                    );
                    if panel != 0 {
                        solids.push(panel);
                    }
                }
                if solids.is_empty() {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let label0: *mut i8 = text(
                    get(
                        get(site, c"styles".as_ptr().cast_mut()),
                        text(o, c"style".as_ptr().cast_mut()),
                    ),
                    c"label".as_ptr().cast_mut(),
                );
                let mut name: [i8; 256] = [0; 256];
                format_utf8!(
                    ((&raw mut name) as *mut i8),
                    size_of::<[i8; 256]>(),
                    c"%.220s Fence".as_ptr().cast_mut(),
                    (if (((*label0) as i32) != 0) {
                        label0
                    } else {
                        c"Site".as_ptr().cast_mut()
                    })
                );
                let pl: i32 = local(w, (*w).site_pl, zero, 0.0f64, east);
                let ref_: i32 = product(
                    w,
                    c"IFCRAILING".as_ptr().cast_mut(),
                    id(o),
                    text(o, c"ifcGuid".as_ptr().cast_mut()),
                    &raw mut name as *mut i8,
                    c"FENCE".as_ptr().cast_mut(),
                    pl,
                    body_items(w, &solids, c"Brep".as_ptr().cast_mut()),
                    id(o),
                );
                fputs(c",.USERDEFINED.);\n".as_ptr().cast_mut(), (*w).file);
                parts.push(ref_);
                write_design(w, ref_, PlanRef::from_raw(o), FENCE_DESIGN);
                (*w).fences += 1;
            }
            i += 1;
        }
    }
    let site0: *mut Json = site_floor(p);
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(items) {
            {
                if (*w).failed {
                    break 'cycle4;
                }
                let o: *mut Json = at(items, i);
                let def: *mut Json = definition(scene_library(), o);
                let category: *mut i8 = text(def, c"category".as_ptr().cast_mut());
                if _strnicmp(category, c"Plants".as_ptr().cast_mut(), 6usize) != 0 {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let width: f64 = num(o, c"width".as_ptr().cast_mut());
                let d: f64 = num(o, c"depth".as_ptr().cast_mut());
                let h: f64 = num(o, c"height".as_ptr().cast_mut());
                if width <= 0.0f64 || d <= 0.0f64 || h <= 0.0f64 {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let tree: bool = has_term(category, c"trees".as_ptr().cast_mut());
                let palm: bool = has_term(category, c"palm".as_ptr().cast_mut());
                let l: *mut Json = find_id(
                    get(p, c"levels".as_ptr().cast_mut()),
                    text(o, c"levelId".as_ptr().cast_mut()),
                );
                let ground: bool = l == site0
                    && (option(
                        get(o, c"props".as_ptr().cast_mut()),
                        c"followTerrain".as_ptr().cast_mut(),
                        true,
                    ) as i32)
                        != 0;
                let z: f64 = if (ground as i32) != 0 {
                    field.map_or(grade, |g| g.site_height(xy(o)))
                } else {
                    (num(l, c"elevation".as_ptr().cast_mut())
                        + num(o, c"elevation".as_ptr().cast_mut()))
                };
                let mut list: [i32; 2] = [0; 2];
                let mut n: i32 = 0;
                if (tree as i32) != 0 || (palm as i32) != 0 {
                    list[{
                        let old = n;
                        n += 1;
                        old
                    } as usize] = plant_trunk(
                        w,
                        fmax(
                            1.5f64,
                            fmin(width, d)
                                * (if (palm as i32) != 0 {
                                    0.025f64
                                } else {
                                    0.035f64
                                }),
                        ),
                        h * (if (palm as i32) != 0 { 0.8f64 } else { 0.45f64 }),
                    );
                }
                list[{
                    let old = n;
                    n += 1;
                    old
                } as usize] = plant_crown(w, width * 0.5f64, d * 0.5f64, h, tree, palm);
                let pl: i32 = local(
                    w,
                    (*w).site_pl,
                    xy(o),
                    z,
                    rotate(east, num(o, c"rotation".as_ptr().cast_mut())),
                );
                let name: *mut i8 = if (*text(o, c"label".as_ptr().cast_mut()) as i32) != 0 {
                    text(o, c"label".as_ptr().cast_mut())
                } else {
                    text(def, c"name".as_ptr().cast_mut())
                };
                let ref_: i32 = product(
                    w,
                    c"IFCGEOGRAPHICELEMENT".as_ptr().cast_mut(),
                    id(o),
                    text(o, c"ifcGuid".as_ptr().cast_mut()),
                    name,
                    category,
                    pl,
                    body_items(w, &list[..n as usize], c"Tessellation".as_ptr().cast_mut()),
                    text(o, c"catalogId".as_ptr().cast_mut()),
                );
                fputs(c",.NOTDEFINED.);\n".as_ptr().cast_mut(), (*w).file);
                parts.push(ref_);
                (*w).plants += 1;
            }
            i += 1;
        }
    }
    group(w, (*w).site, &mut parts, true);
}

unsafe fn ifc_header(w: *mut Writer, filename: *mut i8) {
    let f: *mut c_void = (*w).file;
    let o: *mut Json = (*w).options;
    let mut t: _SYSTEMTIME = _SYSTEMTIME::default();
    GetSystemTime(&raw mut t);
    let author: *mut i8 = text(o, c"author".as_ptr().cast_mut());
    let org: *mut i8 = text(o, c"organization".as_ptr().cast_mut());
    fputs(c"ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [ReferenceView_V1.2]'),'2;1');\nFILE_NAME(".as_ptr().cast_mut(), f);
    quoted(
        f,
        if (*filename as i32) != 0 {
            filename
        } else {
            c"House.ifc".as_ptr().cast_mut()
        },
    );
    fprintf(
        f,
        c",'%04u-%02u-%02uT%02u:%02u:%02u',(".as_ptr().cast_mut(),
        t.wYear as i32,
        t.wMonth as i32,
        t.wDay as i32,
        t.wHour as i32,
        t.wMinute as i32,
        t.wSecond as i32,
    );
    if (*author) != 0 {
        quoted(f, author);
    } else {
        fputs(c"''".as_ptr().cast_mut(), f);
    }
    fputs(c"),(".as_ptr().cast_mut(), f);
    if (*org) != 0 {
        quoted(f, org);
    } else {
        fputs(c"''".as_ptr().cast_mut(), f);
    }
    fputs(
        c"),'Open Architect 0.1.0','Open Architect','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n"
            .as_ptr()
            .cast_mut(),
        f,
    );
    let person: i32 = begin_entity(w, c"IFCPERSON".as_ptr().cast_mut());
    fputs(c"$,$,".as_ptr().cast_mut(), f);
    quoted(
        f,
        if (*author as i32) != 0 {
            author
        } else {
            c"Designer".as_ptr().cast_mut()
        },
    );
    fputs(c",$,$,$,$,$);\n".as_ptr().cast_mut(), f);
    let company: i32 = begin_entity(w, c"IFCORGANIZATION".as_ptr().cast_mut());
    fputs(c"$,".as_ptr().cast_mut(), f);
    quoted(
        f,
        if (*org as i32) != 0 {
            org
        } else {
            c"Unknown".as_ptr().cast_mut()
        },
    );
    fputs(c",$,$,$);\n".as_ptr().cast_mut(), f);
    let publisher: i32 = entity!(
        w,
        c"IFCORGANIZATION".as_ptr().cast_mut(),
        c"$,'Open Architect',$,$,$".as_ptr().cast_mut()
    );
    let user: i32 = entity!(
        w,
        c"IFCPERSONANDORGANIZATION".as_ptr().cast_mut(),
        c"#%d,#%d,$".as_ptr().cast_mut(),
        person,
        company
    );
    let tool: i32 = entity!(
        w,
        c"IFCAPPLICATION".as_ptr().cast_mut(),
        c"#%d,'0.1.0','Open Architect','OpenArchitect'"
            .as_ptr()
            .cast_mut(),
        publisher
    );
    let timestamp: i64 = time(null_mut::<i64>());
    (*w).history = entity!(
        w,
        c"IFCOWNERHISTORY".as_ptr().cast_mut(),
        c"#%d,#%d,$,.ADDED.,%lld,#%d,#%d,%lld".as_ptr().cast_mut(),
        user,
        tool,
        timestamp,
        user,
        tool,
        timestamp
    );
}

unsafe fn subcontext(w: *mut Writer, name: *mut i8, view: *mut i8) -> i32 {
    return entity!(
        w,
        c"IFCGEOMETRICREPRESENTATIONSUBCONTEXT".as_ptr().cast_mut(),
        c"'%s','Model',*,*,*,*,#%d,$,.%s.,$".as_ptr().cast_mut(),
        name,
        (*w).model,
        view
    );
}

unsafe fn building_model(
    f: *mut c_void,
    o: *mut Json,
    filename: *mut i8,
    summary: *mut u16,
) -> bool {
    let mut w: Writer = Writer {
        file: f,
        options: o,
        materials: node(OBJECT),
        seed: text(plan(), c"ifcProjectId".as_ptr().cast_mut()),
        ..Default::default()
    };
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let cfg: *mut Json = settings(plan());
    if (*w.seed) == 0 || strlen(w.seed) > 128usize {
        w.seed = c"open-3d-house-designer".as_ptr().cast_mut();
    }
    ifc_header(&raw mut w, filename);
    w.vertical = entity!(
        (&raw mut w),
        c"IFCDIRECTION".as_ptr().cast_mut(),
        c"(0.,0.,1.)".as_ptr().cast_mut()
    );
    let zero: V = v(0.0f64, 0.0f64);
    let east: V = v(1.0f64, 0.0f64);
    w.origin = position(&raw mut w, zero, 0.0f64, east);
    let a: f64 = (num(cfg, c"northAngle".as_ptr().cast_mut()) * 3.141592653589793f64) / 180.0f64;
    let north: i32 = entity!(
        (&raw mut w),
        c"IFCDIRECTION".as_ptr().cast_mut(),
        c"(%.12f,%.12f)".as_ptr().cast_mut(),
        sin(a),
        cos(a)
    );
    w.model = entity!(
        (&raw mut w),
        c"IFCGEOMETRICREPRESENTATIONCONTEXT".as_ptr().cast_mut(),
        c"$,'Model',3,0.00001,#%d,#%d".as_ptr().cast_mut(),
        (w).origin,
        north
    );
    w.body_ctx = subcontext(
        &raw mut w,
        c"Body".as_ptr().cast_mut(),
        c"MODEL_VIEW".as_ptr().cast_mut(),
    );
    w.axis_ctx = subcontext(
        &raw mut w,
        c"Axis".as_ptr().cast_mut(),
        c"GRAPH_VIEW".as_ptr().cast_mut(),
    );
    w.footprint_ctx = subcontext(
        &raw mut w,
        c"FootPrint".as_ptr().cast_mut(),
        c"PLAN_VIEW".as_ptr().cast_mut(),
    );
    let len: i32 = entity!(
        (&raw mut w),
        c"IFCSIUNIT".as_ptr().cast_mut(),
        c"*,.LENGTHUNIT.,$,.METRE.".as_ptr().cast_mut()
    );
    let area: i32 = entity!(
        (&raw mut w),
        c"IFCSIUNIT".as_ptr().cast_mut(),
        c"*,.AREAUNIT.,$,.SQUARE_METRE.".as_ptr().cast_mut()
    );
    let vol: i32 = entity!(
        (&raw mut w),
        c"IFCSIUNIT".as_ptr().cast_mut(),
        c"*,.VOLUMEUNIT.,$,.CUBIC_METRE.".as_ptr().cast_mut()
    );
    let rad: i32 = entity!(
        (&raw mut w),
        c"IFCSIUNIT".as_ptr().cast_mut(),
        c"*,.PLANEANGLEUNIT.,$,.RADIAN.".as_ptr().cast_mut()
    );
    let units0: i32 = entity!(
        (&raw mut w),
        c"IFCUNITASSIGNMENT".as_ptr().cast_mut(),
        c"(#%d,#%d,#%d,#%d)".as_ptr().cast_mut(),
        len,
        area,
        vol,
        rad
    );
    let mut guid: [i8; 23] = [0; 23];
    let title: *mut i8 = if (*text(o, c"project".as_ptr().cast_mut()) as i32) != 0 {
        text(o, c"project".as_ptr().cast_mut())
    } else {
        c"House".as_ptr().cast_mut()
    };
    let project: i32 = root(
        &raw mut w,
        c"IFCPROJECT".as_ptr().cast_mut(),
        c"project".as_ptr().cast_mut(),
        if (compress_project(w.seed, &raw mut guid as *mut i8) as i32) != 0 {
            (&raw mut guid as *mut i8)
        } else {
            w.seed
        },
        title,
    );
    fprintf(
        f,
        c"$,$,$,(#%d),#%d);\n".as_ptr().cast_mut(),
        w.model,
        units0,
    );
    let system: i32 = value_property(
        &raw mut w,
        c"PlanUnits".as_ptr().cast_mut(),
        c"IFCLABEL".as_ptr().cast_mut(),
        if (is(
            plan(),
            c"units".as_ptr().cast_mut(),
            c"metric".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"metric".as_ptr().cast_mut()
        } else {
            c"imperial".as_ptr().cast_mut()
        },
    );
    let mut data: [i32; 2] = [
        system,
        entity!(
            (&raw mut w),
            c"IFCPROPERTYSINGLEVALUE".as_ptr().cast_mut(),
            c"'Grade',$,IFCLENGTHMEASURE(%.12f),$".as_ptr().cast_mut(),
            (number(cfg, c"grade".as_ptr().cast_mut(), grade_height(plan())) * 0.0254f64)
        ),
    ];
    properties(&raw mut w, project, c"O3HD_Plan".as_ptr().cast_mut(), &data);
    w.site_pl = local(&raw mut w, 0, zero, 0.0f64, east);
    let site: bool = include_part(&raw mut w, c"site".as_ptr().cast_mut());
    let held = if site {
        acquire_terrain(PlanRef::from_raw(plan()))
    } else {
        None
    };
    let field = held.as_ref().map(TerrainOwner::view);
    let shape0: i32 = if (site as i32) != 0 {
        site_shape_ifc(&raw mut w, field)
    } else {
        0
    };
    w.site = root(
        &raw mut w,
        c"IFCSITE".as_ptr().cast_mut(),
        c"site".as_ptr().cast_mut(),
        null_mut::<i8>(),
        if (*text(o, c"siteName".as_ptr().cast_mut()) as i32) != 0 {
            text(o, c"siteName".as_ptr().cast_mut())
        } else {
            c"Site".as_ptr().cast_mut()
        },
    );
    fprintf(f, c"$,#%d,".as_ptr().cast_mut(), w.site_pl);
    if shape0 != 0 {
        fprintf(f, c"#%d".as_ptr().cast_mut(), shape0);
    } else {
        fputc(36, f);
    }
    fputs(c",$,.ELEMENT.,".as_ptr().cast_mut(), f);
    compound_angle(f, cfg, c"latitude".as_ptr().cast_mut(), 90.0f64);
    fputc(44, f);
    compound_angle(f, cfg, c"longitude".as_ptr().cast_mut(), 180.0f64);
    fputs(c",0.,$,$);\n".as_ptr().cast_mut(), f);
    if field.is_some() {
        write_design(
            &raw mut w,
            w.site,
            PlanRef::from_raw(plan()).field(c"terrain"),
            TERRAIN_DESIGN,
        );
    }
    let buildingpl: i32 = local(&raw mut w, w.site_pl, zero, 0.0f64, east);
    let building: i32 = root(
        &raw mut w,
        c"IFCBUILDING".as_ptr().cast_mut(),
        c"building".as_ptr().cast_mut(),
        null_mut::<i8>(),
        if (*text(o, c"buildingName".as_ptr().cast_mut()) as i32) != 0 {
            text(o, c"buildingName".as_ptr().cast_mut())
        } else {
            title
        },
    );
    fprintf(
        f,
        c"$,#%d,$,$,.ELEMENT.,$,$,$);\n".as_ptr().cast_mut(),
        buildingpl,
    );
    let mut list: Refs = Refs::new();
    list.push(w.site);
    group(&raw mut w, project, &mut list, false);
    list.push(building);
    group(&raw mut w, w.site, &mut list, false);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                w.level_index = i;
                let z: f64 = num(l, c"elevation".as_ptr().cast_mut());
                w.floor = local(&raw mut w, buildingpl, zero, z, east);
                w.storey = root(
                    &raw mut w,
                    c"IFCBUILDINGSTOREY".as_ptr().cast_mut(),
                    id(l),
                    text(l, c"ifcGuid".as_ptr().cast_mut()),
                    text(l, c"name".as_ptr().cast_mut()),
                );
                fprintf(
                    f,
                    c"$,#%d,$,$,.ELEMENT.,%.10f);\n".as_ptr().cast_mut(),
                    w.floor,
                    z * 0.0254f64,
                );
                let above: *mut Json = at(levels, i + 1);
                let gross: f64 = if !above.is_null() {
                    (num(above, c"elevation".as_ptr().cast_mut()) - z)
                } else {
                    (num(l, c"height".as_ptr().cast_mut())
                        + num(l, c"floorThickness".as_ptr().cast_mut()))
                };
                let mut quantities: [i32; 2] = [
                    entity!(
                        (&raw mut w),
                        c"IFCQUANTITYLENGTH".as_ptr().cast_mut(),
                        c"'GrossHeight',$,$,%.10f,$".as_ptr().cast_mut(),
                        (gross * 0.0254f64)
                    ),
                    entity!(
                        (&raw mut w),
                        c"IFCQUANTITYLENGTH".as_ptr().cast_mut(),
                        c"'NetHeight',$,$,%.10f,$".as_ptr().cast_mut(),
                        (num(l, c"height".as_ptr().cast_mut()) * 0.0254f64)
                    ),
                ];
                let qty: i32 = root(
                    &raw mut w,
                    c"IFCELEMENTQUANTITY".as_ptr().cast_mut(),
                    id(l),
                    null_mut::<i8>(),
                    c"Qto_BuildingStoreyBaseQuantities".as_ptr().cast_mut(),
                );
                fputs(c"$,".as_ptr().cast_mut(), f);
                write_refs(f, &quantities);
                fputs(c");\n".as_ptr().cast_mut(), f);
                root(
                    &raw mut w,
                    c"IFCRELDEFINESBYPROPERTIES".as_ptr().cast_mut(),
                    id(l),
                    null_mut::<i8>(),
                    null_mut::<i8>(),
                );
                fprintf(f, c"(#%d),#%d);\n".as_ptr().cast_mut(), w.storey, qty);
                list.push(w.storey);
                let mut parts: Refs = Refs::new();
                let mut rooms: Faces = detect(plan(), id(l));
                export_walls(&raw mut w, &mut parts, l, &raw mut rooms);
                export_rooms(&raw mut w, &mut parts, l, &raw mut rooms);
                export_decks(&raw mut w, &mut parts, l, &raw mut rooms);
                free_faces(&raw mut rooms);
                export_foundations(&raw mut w, &mut parts, l);
                export_parts(&raw mut w, &mut parts, l);
                export_roofs(&raw mut w, &mut parts, l);
                export_stairs(&raw mut w, &mut parts, l);
                group(&raw mut w, w.storey, &mut parts, true);
                if w.failed {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    group(&raw mut w, building, &mut list, false);
    if (site as i32) != 0 && !w.failed {
        export_site(&raw mut w, field);
    }
    export_assemblies(&raw mut w);
    fputs(c"ENDSEC;\nEND-ISO-10303-21;\n".as_ptr().cast_mut(), f);
    if !summary.is_null() {
        swprintf(summary,  512usize , wide_ptr!("IFC model saved.\n\nFloors %d    Walls %d    Doors %d    Windows %d    Rooms %d\nRoof planes %d    Stairs %d    Railings %d    Decks %d    Objects %d\nPaved areas %d    Fences %d    Plants %d\nConcrete slabs %d    Piers and pads %d"), count(levels),  w .wall_count,  w .doors,  w .windows,  w .spaces,  w .roofs,  w .stairs,  w .railings,  w .decks,  w .objects,  w .paving,  w .fences,  w .plants,  w .slabs,  w .piers);
    }
    return (!w.failed
        && ferror(f) == 0
        && _ftelli64(f) >= 0i64
        && _ftelli64(f) <= ((32u32 * 1024u32 * 1024u32) as i64));
}

#[no_mangle]
pub unsafe extern "C" fn write_ifc(f: *mut c_void) -> bool {
    return building_model(
        f,
        null_mut::<Json>(),
        c"House.ifc".as_ptr().cast_mut(),
        null_mut::<u16>(),
    );
}

#[no_mangle]
pub unsafe extern "C" fn save_ifc(path: *mut u16, options: *mut Json, summary: *mut u16) -> bool {
    let mut out: FileOutput = FileOutput::default();
    let f: *mut c_void = begin_output(&raw mut out, path);
    if f.is_null() {
        return false;
    }
    let mut filename: [i8; 1024] = [0; 1024];
    let mut base: *mut u16 = path;
    {
        let mut c: *mut u16 = path;
        while (*c) != 0 {
            if (*c as i32) == (92u16 as i32) || (*c as i32) == (47u16 as i32) {
                base = c.offset(1isize);
            }
            c = c.add(1);
        }
    }
    if (WideCharToMultiByte(
        65001u32,
        0u32,
        base,
        -1i32,
        &raw mut filename as *mut i8,
        ((size_of::<[i8; 1024]>() / size_of::<i8>()) as i32),
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) == 0)
    {
        filename[0] = 0 as i8;
    }
    return end_output(
        &raw mut out,
        building_model(f, options, &raw mut filename as *mut i8, summary),
    );
}

#[no_mangle]
pub unsafe extern "C" fn export_ifc() -> bool {
    let o: *mut Json = node(OBJECT);
    let path: *mut u16 = file_buffer();
    let mut summary: [u16; 512] = [0; 512];
    export_filename(path, null_mut::<i8>(), null_mut::<i8>(), wide_ptr!(""));
    let mut title: [i8; 1024] = [0; 1024];
    if (WideCharToMultiByte(
        65001u32,
        0u32,
        path,
        -1i32,
        &raw mut title as *mut i8,
        ((size_of::<[i8; 1024]>() / size_of::<i8>()) as i32),
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) == 0)
    {
        strcpy(&raw mut title as *mut i8, c"House".as_ptr().cast_mut());
    }
    merge_fields(o, get(app().prefs.get(), c"ifc".as_ptr().cast_mut()));
    setstr(o, c"project".as_ptr().cast_mut(), &raw mut title as *mut i8);
    let mut fields: [Setting; 12] = [
        Setting {
            page: wide_ptr!("Project"),
            path: c"project".as_ptr().cast_mut(),
            label: wide_ptr!("Project name"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Project"),
            path: c"author".as_ptr().cast_mut(),
            label: wide_ptr!("Author"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Project"),
            path: c"organization".as_ptr().cast_mut(),
            label: wide_ptr!("Organization"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Project"),
            path: c"_info".as_ptr().cast_mut(),
            label: wide_ptr!("File format"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"IFC4 in meters".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"spaces".as_ptr().cast_mut(),
            label: wide_ptr!("Rooms, names and areas"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"slabs".as_ptr().cast_mut(),
            label: wide_ptr!("Floor slabs under rooms"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"roofs".as_ptr().cast_mut(),
            label: wide_ptr!("Roofs"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"stairs".as_ptr().cast_mut(),
            label: wide_ptr!("Stairs, ramps and landings"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"decks".as_ptr().cast_mut(),
            label: wide_ptr!("Decks, porches and patios"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"objects".as_ptr().cast_mut(),
            label: wide_ptr!("Fixtures, cabinets, furniture"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"site".as_ptr().cast_mut(),
            label: wide_ptr!("Terrain and site objects"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"foundations".as_ptr().cast_mut(),
            label: wide_ptr!("Drawn slabs, piers and pads"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Export IFC"),
        target: o,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32),
        owner: app().main.get(),
        ..Default::default()
    };
    let mut ok: bool = true;
    if inspect_settings(&raw mut ui) {
        let prefs: *mut Json = copy(o);
        unset(prefs, c"project".as_ptr().cast_mut());
        put(app().prefs.get(), c"ifc".as_ptr().cast_mut(), prefs);
        preferences_save();
        export_filename(
            path,
            text(o, c"project".as_ptr().cast_mut()),
            null_mut::<i8>(),
            wide_ptr!(".ifc"),
        );
        if select_file(
            path,
            true,
            wide_ptr!("ifc"),
            wide_ptr!("IFC4 building (*.ifc)\0*.ifc\0"),
        ) {
            let cursor_guard = WaitCursor::enter();
            ok = save_ifc(path, o, &raw mut summary as *mut u16);
            std::mem::drop(cursor_guard);
            if ok {
                notice(&raw mut summary as *mut u16);
            }
        }
    }
    free(path as *mut c_void);
    drop(o);
    return ok;
}

#[path = "ifc_reader.rs"]
mod reader;
pub(crate) use reader::import_ifc;

/// # Safety
/// Supply a terminated path and a writable count. A non-null summary must
/// have space for 2048 UTF-16 units. The caller owns the returned root.
#[no_mangle]
pub unsafe extern "C" fn read_ifc_details(
    path: *mut u16,
    skipped: *mut i32,
    summary: *mut u16,
) -> *mut Json {
    if skipped.is_null() {
        return null_mut();
    }
    let mut omitted = 0;
    let mut text = [0; 2048];
    // SAFETY: borrow the path and editor catalog only during the read. Outputs remain
    // local until then, independent of any caller-supplied buffers.
    let plan = unsafe {
        import_ifc(
            PlanRef::from_raw(scene_library().data),
            wide_units(path),
            &mut omitted,
            (!summary.is_null()).then_some(&mut text),
        )
    };
    unsafe { skipped.write(omitted) };
    if plan.is_some() && !summary.is_null() {
        unsafe { put_wide(summary, text.len(), wide_content(&text)) };
    }
    plan.map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// The caller supplies the same path, count and editor thread as read_ifc_details.
#[no_mangle]
pub unsafe extern "C" fn read_ifc(path: *mut u16, skipped: *mut i32) -> *mut Json {
    unsafe { read_ifc_details(path, skipped, null_mut()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_rules_keep_prefix_order_and_fallback() {
        assert_eq!(
            object_class(b"PLANTS/Trees", b"oak").entity,
            c"IFCGEOGRAPHICELEMENT"
        );
        assert_eq!(
            object_class(b"Outdoor", b"chair").entity,
            object_class(b"Furniture", b"chair").entity
        );
        let fallback = object_class(b"Unknown", b"");
        assert_eq!(fallback.entity, c"IFCFURNISHINGELEMENT");
        assert!(fallback.kind.is_none());
    }

    #[test]
    fn match_terms() {
        assert!(contains_term(b"anything", b""));
        assert!(contains_term(b"Wall OVEN", b"range|oven"));
        assert!(contains_term(b"Corner Bath", b"tub|bath"));
        assert!(!contains_term(b"Bathroom rug", b"tub|bath"));
        assert!(contains_term(b"Bathroom bath", b"bath"));
        assert!(!contains_term(b"tu", b"tub"));
    }

    #[test]
    fn moved_ids_respect_existing_components_and_do_not_reuse_a_platform_id() {
        let dest = json::Owned::from_bytes(
            br#"{"walls":[{"mulled":{"components":[{"ifcGuid":"0123456789012345678901"}]}}]}"#,
        )
        .unwrap();
        let source=json::Owned::from_bytes(br#"{"openings":[{"ifcGuid":"0123456789012345678901","ifcPlatformGuid":"1123456789012345678901",
            "mulled":{"components":[{"ifcGuid":"1123456789012345678901"},{"ifcGuid":"2123456789012345678901"},{"ifcGuid":"invalid"}]}}]}"#).unwrap();
        let mut moved = source.view().duplicate().unwrap();
        prepare_copied_ids(moved.edit(), dest.view());
        let opening = moved.view().field(c"openings").at(0);
        assert!(!opening.has(c"ifcGuid"));
        assert!(opening.has(c"ifcPlatformGuid"));
        let parts = opening.field(c"mulled").field(c"components");
        assert!(!parts.at(0).has(c"ifcGuid"));
        assert!(parts.at(1).has(c"ifcGuid"));
        assert!(!parts.at(2).has(c"ifcGuid"));
        prepare_copied_ids(moved.edit(), PlanRef::empty());
        let copy = moved.view().field(c"openings").at(0);
        assert!(!copy.has(c"ifcPlatformGuid"));
        assert!(!copy
            .field(c"mulled")
            .field(c"components")
            .at(1)
            .has(c"ifcGuid"));
        assert!(source.view().field(c"openings").at(0).has(c"ifcGuid"));
    }

    #[test]
    fn convert_guids() {
        let uuid = "01234567-89ab-cdef-fedc-ba9876543210";
        let value = 0x0123456789abcdeffedcba9876543210;
        assert_eq!(parse_uuid(uuid.as_bytes()), Some(value));
        let braced = format!("{{{uuid}}}").to_uppercase();
        assert_eq!(parse_uuid(braced.as_bytes()), Some(value));
        assert_eq!(uuid_text(value), uuid);
        assert_eq!(parse_uuid(&uuid.as_bytes()[1..]), None);
        assert_eq!(parse_uuid(format!("{uuid}0").as_bytes()), None);
        for value in [0, 1, value, u128::MAX] {
            let code = compress(value).map(|b| b as u8);
            assert_eq!(code[22], 0);
            assert_eq!(parse_guid(&code[..22]), Some(value));
        }
        assert_eq!(parse_guid(&[b'0'; 21]), None);
        assert_eq!(parse_guid(b"4000000000000000000000"), None);
        assert_eq!(parse_guid(b"0-00000000000000000000"), None);
    }
}
