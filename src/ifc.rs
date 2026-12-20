use crate::*;
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::fmt::{self, Display};
const MAX_ENTITIES: i32 = 500000;
const MAX_PRODUCTS: i32 = 16384;
const MAX_POINTS: i32 = 4096;
/// A model larger than this is not kept.
const MAX_MODEL_BYTES: i64 = 32 * 1024 * 1024;
const EAST: V = V { x: 1.0, y: 0.0 };

/// The number of an entity in this file, written as `#12`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Instance(i32);
impl Display for Instance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Entities in the order they were written.
type Refs = Vec<Instance>;

/// An attribute that is `$` when the entity is missing.
struct Optional(Option<Instance>);
impl Display for Optional {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(item) => item.fmt(f),
            None => f.write_str("$"),
        }
    }
}

/// Values in parentheses, with commas between them.
struct List<'a, T>(&'a [T]);
impl<T: Display> Display for List<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("(")?;
        for (i, item) in self.0.iter().enumerate() {
            if i != 0 {
                f.write_str(",")?;
            }
            item.fmt(f)?;
        }
        f.write_str(")")
    }
}

/// A decimal with a fixed number of places, spelled as printf does. That
/// includes the sign of negative zero and the names of non-finite numbers.
struct Fixed<const PLACES: usize>(f64);
impl<const PLACES: usize> Display for Fixed<PLACES> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The quiet NaN that invalid arithmetic produces has its own name.
        const INDEFINITE: u64 = 0xfff8_0000_0000_0000;
        let x = self.0;
        if x.is_finite() {
            return write!(f, "{x:.PLACES$}");
        }
        if x.is_sign_negative() {
            f.write_str("-")?;
        }
        f.write_str(match x.is_nan() {
            true if x.to_bits() == INDEFINITE => "nan(ind)",
            true => "nan",
            false => "inf",
        })
    }
}

/// Plans are in inches, and the file is in meters.
fn meters(inches: f64) -> Fixed<10> {
    Fixed(inches * 0.0254)
}

/// A point on the plan seen from above. Y runs down the page in a plan and up
/// in the file.
fn raised(p: V, z: f64) -> V3 {
    V3 { x: p.x, y: -p.y, z }
}

/// The coordinates of a point that is already turned to the axes of the file.
struct Point(V3);
impl Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let V3 { x, y, z } = self.0;
        List(&[meters(x), meters(y), meters(z)]).fmt(f)
    }
}

/// A STEP string, or `$` without any text. IFC labels hold 255 UTF-16 units.
/// Other characters than plain ASCII are written as hexadecimal runs.
struct Quoted<'a>(&'a CStr);
impl Display for Quoted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str("$");
        }
        f.write_str("'")?;
        let mut room: usize = 255;
        let mut encoded = false;
        for c in char::decode_utf16(windows_units(self.0)) {
            let c = c.unwrap_or(char::REPLACEMENT_CHARACTER);
            // A pair that does not fit in full ends the text.
            let Some(left) = room.checked_sub(c.len_utf16()) else {
                break;
            };
            room = left;
            let code = u32::from(c);
            let wide = code > 0xffff;
            let escape = !wide && !matches!(c, ' '..='~');
            if escape != encoded {
                f.write_str(if escape { r"\X2\" } else { r"\X0\" })?;
                encoded = escape;
            }
            if wide {
                write!(f, r"\X4\{code:08X}\X0\")?;
            } else if escape {
                write!(f, "{code:04X}")?;
            } else {
                if matches!(c, '\'' | '\\') {
                    write!(f, "{c}")?;
                }
                write!(f, "{c}")?;
            }
        }
        if encoded {
            f.write_str(r"\X0\")?;
        }
        f.write_str("'")
    }
}

fn text_or<'a>(text: &'a CStr, fallback: &'a CStr) -> &'a CStr {
    if text.is_empty() {
        fallback
    } else {
        text
    }
}

/// Keep at most `limit` bytes, then drop characters that were cut in half.
fn clipped(text: &[u8], limit: usize) -> CString {
    let text = &text[..limit.min(text.len())];
    let whole: String = text.utf8_chunks().map(|part| part.valid()).collect();
    CString::new(whole).unwrap_or_default()
}

/// Text built from numbers, names and C strings, none of which hold a NUL.
fn key_text(args: fmt::Arguments<'_>) -> CString {
    CString::new(args.to_string()).unwrap_or_default()
}

/// The data section of an open file. Entities are numbered from 1 in the order
/// they are written. After a limit or a write error the rest is still numbered,
/// but the file is reported as failed.
struct StepFile<'a> {
    out: &'a NativeOutput,
    last: i32,
    failed: bool,
}

#[forbid(unsafe_code)]
impl<'a> StepFile<'a> {
    fn new(out: &'a NativeOutput) -> Self {
        Self {
            out,
            last: 0,
            failed: false,
        }
    }

    fn check_size(&mut self) {
        if self.out.position().is_some_and(|n| n > MAX_MODEL_BYTES) {
            self.failed = true;
        }
    }

    /// Reserve the next number. Its record must be the next one written.
    fn begin(&mut self) -> Instance {
        self.last += 1;
        if self.last > MAX_ENTITIES || !self.out.ok() {
            self.failed = true;
        }
        if self.last % 64 == 0 {
            self.check_size();
        }
        Instance(self.last)
    }

    fn put(&self, item: Instance, class: &CStr, attributes: fmt::Arguments<'_>) {
        let class = class.to_string_lossy();
        self.out
            .print(format_args!("{item}={class}({attributes});\n"));
    }

    fn record(&mut self, class: &CStr, attributes: fmt::Arguments<'_>) -> Instance {
        let item = self.begin();
        self.put(item, class, attributes);
        item
    }

    fn point(&mut self, p: V, z: f64) -> Instance {
        let point = Point(raised(p, z));
        self.record(c"IFCCARTESIANPOINT", format_args!("{point}"))
    }

    /// An axis system at `p` whose X axis runs along `dir`.
    fn position(&mut self, vertical: Instance, p: V, z: f64, dir: V) -> Instance {
        let location = self.point(p, z);
        let (x, y) = (Fixed::<12>(dir.x), Fixed::<12>(-dir.y));
        let axis = self.record(c"IFCDIRECTION", format_args!("({x},{y},0.)"));
        self.record(
            c"IFCAXIS2PLACEMENT3D",
            format_args!("{location},{vertical},{axis}"),
        )
    }

    /// Write the file header and the author records. Returns the owner history
    /// that every product and relationship refers to.
    fn header(&mut self, options: PlanRef<'_>, filename: &CStr) -> Instance {
        let author = options.text(c"author");
        let organization = options.text(c"organization");
        let credit = |text: &CStr| match text.is_empty() {
            true => "''".to_owned(),
            false => Quoted(text).to_string(),
        };
        let stamp = crate::templates::timestamp();
        let stamp = stamp.to_string_lossy();
        // The header holds whole seconds.
        let seconds = stamp.split('.').next().unwrap_or_default();
        self.out.print(format_args!(
            "ISO-10303-21;\nHEADER;\n\
             FILE_DESCRIPTION(('ViewDefinition [ReferenceView_V1.2]'),'2;1');\n\
             FILE_NAME({},'{seconds}',({}),({}),'Open Architect 0.1.0','Open Architect','');\n\
             FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n",
            Quoted(text_or(filename, c"House.ifc")),
            credit(author),
            credit(organization),
        ));
        let person = Quoted(text_or(author, c"Designer"));
        let person = self.record(c"IFCPERSON", format_args!("$,$,{person},$,$,$,$,$"));
        let company = Quoted(text_or(organization, c"Unknown"));
        let company = self.record(c"IFCORGANIZATION", format_args!("$,{company},$,$,$"));
        let publisher = self.record(c"IFCORGANIZATION", format_args!("$,'Open Architect',$,$,$"));
        let user = self.record(
            c"IFCPERSONANDORGANIZATION",
            format_args!("{person},{company},$"),
        );
        let tool = self.record(
            c"IFCAPPLICATION",
            format_args!("{publisher},'0.1.0','Open Architect','OpenArchitect'"),
        );
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |age| age.as_secs());
        self.record(
            c"IFCOWNERHISTORY",
            format_args!("{user},{tool},$,.ADDED.,{time},{user},{tool},{time}"),
        )
    }

    fn succeeded(&self) -> bool {
        !self.failed && self.out.position().is_some_and(|n| n <= MAX_MODEL_BYTES)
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

/// The registry's lowercase form of a GUID.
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

fn new_guid() -> Option<u128> {
    let mut id = _GUID::default();
    // SAFETY: CoCreateGuid fills this one record and keeps no pointer to it.
    if unsafe { CoCreateGuid(&mut id) } < 0 {
        return None;
    }
    Some(
        (u128::from(id.Data1) << 96)
            | (u128::from(id.Data2) << 80)
            | (u128::from(id.Data3) << 64)
            | u128::from(u64::from_be_bytes(id.Data4)),
    )
}

fn set_project_id(plan: &mut PlanEdit<'_>, guid: u128) {
    plan.set_text(
        c"ifcProjectId",
        &key_text(format_args!("{}", uuid_text(guid))),
    );
}

/// # Safety
/// The plan must be null or live, with no other borrow during this call.
#[no_mangle]
pub unsafe extern "C" fn assign_project_id(p: *mut Json) {
    if let Some(guid) = new_guid() {
        // SAFETY: the caller lends the plan for this one edit.
        set_project_id(&mut unsafe { PlanEdit::from_raw(p) }, guid);
    }
}

/// Write a GUID as 22 compressed digits.
fn compress(mut value: u128) -> [u8; 22] {
    let mut code = [0; 22];
    for digit in code.iter_mut().rev() {
        *digit = GUID_DIGITS[(value & 63) as usize];
        value >>= 6;
    }
    code
}

/// A GlobalId in its compressed form.
struct Guid(u128);
impl Display for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        compress(self.0)
            .iter()
            .try_for_each(|&digit| write!(f, "{}", char::from(digit)))
    }
}

fn expand_project(plan: &mut PlanEdit<'_>, guid: &CStr) {
    if let Some(value) = parse_guid(guid.to_bytes()) {
        set_project_id(plan, value);
    }
}

/// The namespace of a derived ID. It names the role of a part, so that a wall
/// which becomes a railing keeps its ID.
fn identity_role(class: &CStr) -> &CStr {
    match class.to_bytes() {
        b"IFCWALL" | b"IFCRAILING" => c"wall",
        b"IFCWINDOW" | b"IFCDOOR" => c"fill",
        b"IFCOPENINGELEMENT" => c"opening",
        b"IFCSTAIR" => c"stair",
        _ if CLASSES.iter().any(|rule| rule.entity == class) => c"object",
        b"IFCROOF" => c"roof",
        b"IFCBUILDINGSTOREY" => c"storey",
        b"IFCSPACE" => c"space",
        b"IFCRELVOIDSELEMENT" => c"void",
        b"IFCRELFILLSELEMENT" => c"fills",
        _ => class,
    }
}

/// Derive a stable ID for a part from its project, role and key. The suffix
/// separates parts that would otherwise share one. This matches the cyrb128
/// name hash and UTF-16 code units of the original IFC exporter.
fn derive(seed: &CStr, class: &CStr, key: &CStr, suffix: i32) -> u128 {
    const FACTORS: [u32; 4] = [597399067, 2869860233, 951274213, 2716044179];
    let mut a: u32 = 1779033703;
    let mut b: u32 = 3144134277;
    let mut c: u32 = 1013904242;
    let mut d: u32 = 2773480762;
    let mut mix = |unit: u16| {
        let k = u32::from(unit);
        a = b ^ (a ^ k).wrapping_mul(FACTORS[0]);
        b = c ^ (b ^ k).wrapping_mul(FACTORS[1]);
        c = d ^ (c ^ k).wrapping_mul(FACTORS[2]);
        d = a ^ (d ^ k).wrapping_mul(FACTORS[3]);
    };
    // Only the seed is hashed with its terminator.
    windows_units(seed).chain([0]).for_each(&mut mix);
    // A file has one project, site and building, so these need no role.
    if !matches!(
        class.to_bytes(),
        b"IFCSITE" | b"IFCBUILDING" | b"IFCPROJECT"
    ) {
        windows_units(identity_role(class))
            .chain([u16::from(b':')])
            .for_each(&mut mix);
    }
    windows_units(key).for_each(&mut mix);
    if suffix != 0 {
        format!("#{suffix}").encode_utf16().for_each(&mut mix);
    }
    a = (c ^ (a >> 18)).wrapping_mul(FACTORS[0]);
    b = (d ^ (b >> 22)).wrapping_mul(FACTORS[1]);
    c = (a ^ (c >> 17)).wrapping_mul(FACTORS[2]);
    d = (b ^ (d >> 19)).wrapping_mul(FACTORS[3]);
    a ^= b ^ c ^ d;
    b ^= a;
    c ^= a;
    d ^= a;
    // Mark the value as a version 5 GUID.
    b = (b & 0xffff_0fff) | 0x5000;
    c = (c & 0x3fff_ffff) | 0x8000_0000;
    [a, b, c, d]
        .into_iter()
        .fold(0, |value, word| (value << 32) | u128::from(word))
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

/// Everything one export reads. None of it changes until the file is written,
/// so names and keys are borrowed straight from the plan.
#[derive(Clone, Copy)]
struct Source<'a> {
    drawing: PlanRef<'a>,
    library: PlanRef<'a>,
    options: PlanRef<'a>,
    /// The survey, unless the site is left out or has no terrain.
    terrain: Option<TerrainView<'a>>,
}

#[forbid(unsafe_code)]
impl<'a> Source<'a> {
    fn includes(self, part: &CStr) -> bool {
        self.options.option(part, true)
    }

    fn surfaces(self) -> SurfaceLookup<'a> {
        SurfaceLookup {
            plan: self.drawing,
            library: self.library,
            loaded: self.library,
        }
    }

    fn rooms(self) -> RoomProfiles<'a> {
        RoomProfiles::new(self.library, self.library, self.drawing)
    }

    /// The tag of a detected room, or empty for a room without one.
    fn tag(self, room: &Room) -> PlanRef<'a> {
        self.drawing.field(c"roomTags").resolve_child(room.tag)
    }

    /// The height of a deck or porch room over its floor.
    fn platform_height(self, tag: PlanRef<'a>) -> Option<f64> {
        room_platform_kind(self.library, self.drawing, tag)?;
        let kind = room_use(self.library, self.drawing, tag);
        Some(deck_elevation(tag, kind))
    }

    /// A label from one of the catalog's site tables.
    fn site_label(self, table: &CStr, kind: &CStr) -> &'a CStr {
        let site = self.library.field(c"site");
        site.field(table).field(kind).text(c"label")
    }

    fn opening_label(self, style: &CStr) -> &'a CStr {
        let styles = self.library.field(c"styles");
        styles.find_id(style).text(c"label")
    }
}

/// What the file contains, for the message after an export.
#[derive(Default)]
struct Totals {
    floors: i32,
    walls: i32,
    doors: i32,
    windows: i32,
    rooms: i32,
    roofs: i32,
    stairs: i32,
    railings: i32,
    decks: i32,
    objects: i32,
    paving: i32,
    fences: i32,
    plants: i32,
    slabs: i32,
    piers: i32,
}
impl Display for Totals {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            floors,
            walls,
            doors,
            windows,
            rooms,
            roofs,
            stairs,
            railings,
            decks,
            objects,
            paving,
            fences,
            plants,
            slabs,
            piers,
        } = self;
        write!(
            f,
            "IFC model saved.\n\n\
             Floors {floors}    Walls {walls}    Doors {doors}    Windows {windows}    Rooms {rooms}\n\
             Roof planes {roofs}    Stairs {stairs}    Railings {railings}    Decks {decks}    Objects {objects}\n\
             Paved areas {paving}    Fences {fences}    Plants {plants}\n\
             Concrete slabs {slabs}    Piers and pads {piers}"
        )
    }
}

/// Default colors, since viewers rarely load the textures of a plan.
#[derive(Clone, Copy)]
enum Finish {
    Wall,
    Railing,
    Door,
    Window,
    Floor,
    Roof,
    Space,
    Furnishing,
    Fixture,
    Equipment,
    Stair,
    Decking,
    Terrain,
    Paving,
    Fence,
    Foliage,
    Trunk,
}

impl Finish {
    const COUNT: usize = Self::Trunk as usize + 1;

    /// The name, color and transparency of a surface style.
    fn style(self) -> (&'static str, [f64; 3], f64) {
        match self {
            Self::Wall => ("Wall", [0.93, 0.92, 0.89], 0.0),
            Self::Railing => ("Railing", [0.42, 0.4, 0.37], 0.0),
            Self::Door => ("Door", [0.58, 0.43, 0.29], 0.0),
            Self::Window => ("Window", [0.62, 0.8, 0.92], 0.55),
            Self::Floor => ("Floor", [0.74, 0.73, 0.7], 0.0),
            Self::Roof => ("Roof", [0.33, 0.32, 0.31], 0.0),
            Self::Space => ("Space", [0.55, 0.75, 0.95], 0.85),
            Self::Furnishing => ("Furnishing", [0.8, 0.74, 0.64], 0.0),
            Self::Fixture => ("Fixture", [0.95, 0.95, 0.93], 0.0),
            Self::Equipment => ("Equipment", [0.72, 0.74, 0.76], 0.0),
            Self::Stair => ("Stair", [0.66, 0.5, 0.34], 0.0),
            Self::Decking => ("Decking", [0.55, 0.42, 0.3], 0.0),
            Self::Terrain => ("Terrain", [0.45, 0.6, 0.32], 0.0),
            Self::Paving => ("Paving", [0.7, 0.69, 0.66], 0.0),
            Self::Fence => ("Fence", [0.6, 0.47, 0.32], 0.0),
            Self::Foliage => ("Foliage", [0.3, 0.52, 0.24], 0.0),
            Self::Trunk => ("Trunk", [0.42, 0.3, 0.2], 0.0),
        }
    }
}

/// Walls that share a layered construction. The layers of reversed walls are
/// counted from the other face.
struct Assembly<'a> {
    kind: PlanRef<'a>,
    set: Instance,
    thickness: f64,
    walls: [Refs; 2],
}

/// The attributes every named entity starts with.
struct Identity<'k> {
    class: &'k CStr,
    /// The owner's ID within the plan, from which a GlobalId is derived.
    key: &'k CStr,
    /// An ID from an imported file, kept if nothing else uses it.
    guid: Option<u128>,
    name: &'k CStr,
}

impl<'k> Identity<'k> {
    fn new(class: &'k CStr, key: &'k CStr) -> Self {
        Self {
            class,
            key,
            guid: None,
            name: c"",
        }
    }
}

/// A building element with a place and a shape.
struct Product<'k> {
    class: &'k CStr,
    key: &'k CStr,
    guid: Option<u128>,
    name: &'k CStr,
    /// The type in the user's words.
    kind: &'k CStr,
    placement: Instance,
    shape: Option<Instance>,
    tag: &'k CStr,
}

impl<'k> Product<'k> {
    fn new(class: &'k CStr, key: &'k CStr, placement: Instance, shape: Option<Instance>) -> Self {
        Self {
            class,
            key,
            guid: None,
            name: c"",
            kind: c"",
            placement,
            shape,
            tag: c"",
        }
    }
}

fn saved_guid(row: PlanRef<'_>, key: &CStr) -> Option<u128> {
    parse_guid(row.text(key).to_bytes())
}

/// One floor of the plan and its place in the file.
struct Storey<'a> {
    level: PlanRef<'a>,
    index: i32,
    placement: Instance,
    item: Instance,
}

impl Storey<'_> {
    fn holds(&self, row: PlanRef<'_>) -> bool {
        row.is(c"levelId", self.level.id())
    }
}

/// Writes one building. Methods that add an element return its number. Parts
/// that only exist inside an element, such as its shape, come before it.
struct Writer<'a> {
    file: StepFile<'a>,
    source: Source<'a>,
    /// The project ID that all derived GlobalIds depend on.
    seed: &'a CStr,
    ids: HashSet<u128>,
    history: Instance,
    vertical: Instance,
    origin: Instance,
    model: Instance,
    body: Instance,
    axis: Instance,
    footprint: Instance,
    styles: [Option<Instance>; Finish::COUNT],
    materials: HashMap<&'a CStr, Instance>,
    assemblies: Vec<Assembly<'a>>,
    totals: Totals,
}

#[forbid(unsafe_code)]
impl<'a> Writer<'a> {
    /// Write the header and the coordinate systems that everything shares.
    fn new(out: &'a NativeOutput, source: Source<'a>, filename: &CStr) -> Self {
        let mut file = StepFile::new(out);
        let history = file.header(source.options, filename);
        let vertical = file.record(c"IFCDIRECTION", format_args!("(0.,0.,1.)"));
        let origin = file.position(vertical, v(0.0, 0.0), 0.0, EAST);
        let settings = source.drawing.settings();
        let angle = (settings.num(c"northAngle") * std::f64::consts::PI) / 180.0;
        let (x, y) = (Fixed::<12>(sin(angle)), Fixed::<12>(cos(angle)));
        let north = file.record(c"IFCDIRECTION", format_args!("({x},{y})"));
        let model = file.record(
            c"IFCGEOMETRICREPRESENTATIONCONTEXT",
            format_args!("$,'Model',3,0.00001,{origin},{north}"),
        );
        let mut context = |name: &str, view: &str| {
            file.record(
                c"IFCGEOMETRICREPRESENTATIONSUBCONTEXT",
                format_args!("'{name}','Model',*,*,*,*,{model},$,.{view}.,$"),
            )
        };
        let body = context("Body", "MODEL_VIEW");
        let axis = context("Axis", "GRAPH_VIEW");
        let footprint = context("FootPrint", "PLAN_VIEW");
        let project = source.drawing.text(c"ifcProjectId");
        let seed = match project.count_bytes() {
            1..=128 => project,
            _ => c"open-3d-house-designer",
        };
        Self {
            file,
            source,
            seed,
            ids: HashSet::new(),
            history,
            vertical,
            origin,
            model,
            body,
            axis,
            footprint,
            styles: [None; Finish::COUNT],
            materials: HashMap::new(),
            assemblies: Vec::new(),
            totals: Totals::default(),
        }
    }

    /// Preserve an imported GlobalId. Otherwise derive a stable ID from the
    /// owner and role of the part, changing the suffix until it is unused.
    fn claim_guid(&mut self, item: Instance, identity: &Identity<'_>) -> u128 {
        if let Some(guid) = identity.guid.filter(|&guid| self.ids.insert(guid)) {
            return guid;
        }
        let mut suffix: i32 = 0;
        loop {
            let guid = derive(self.seed, identity.class, identity.key, suffix);
            if self.ids.insert(guid) {
                return guid;
            }
            suffix = suffix.wrapping_add(item.0);
        }
    }

    /// Write an entity that has a GlobalId, followed by its own attributes.
    fn root(&mut self, identity: Identity<'_>, attributes: fmt::Arguments<'_>) -> Instance {
        let item = self.file.begin();
        let guid = Guid(self.claim_guid(item, &identity));
        let history = self.history;
        let name = Quoted(identity.name);
        self.file.put(
            item,
            identity.class,
            format_args!("'{guid}',{history},{name},$,{attributes}"),
        );
        item
    }

    fn relate(&mut self, class: &CStr, key: &CStr, a: Instance, b: Instance) {
        self.root(Identity::new(class, key), format_args!("{a},{b}"));
    }

    /// Make `parts` the pieces of a larger whole.
    fn aggregate(&mut self, whole: Instance, parts: &[Instance]) {
        if parts.is_empty() {
            return;
        }
        let key = key_text(format_args!("{}", whole.0));
        self.root(
            Identity::new(c"IFCRELAGGREGATES", &key),
            format_args!("{whole},{}", List(parts)),
        );
    }

    /// Place finished elements on a storey or the site.
    fn contain(&mut self, place: Instance, elements: &[Instance]) {
        if elements.is_empty() {
            return;
        }
        let key = key_text(format_args!("{}", place.0));
        self.root(
            Identity::new(c"IFCRELCONTAINEDINSPATIALSTRUCTURE", &key),
            format_args!("{},{place}", List(elements)),
        );
    }

    /// Write an element. `details` holds the attributes that only its class
    /// has, each with its leading comma.
    fn product(&mut self, product: Product<'_>, details: fmt::Arguments<'_>) -> Instance {
        let Product {
            class,
            key,
            guid,
            name,
            kind,
            placement,
            shape,
            tag,
        } = product;
        let identity = Identity {
            class,
            key,
            guid,
            name,
        };
        let (kind, shape, tag) = (Quoted(kind), Optional(shape), Quoted(tag));
        self.root(
            identity,
            format_args!("{kind},{placement},{shape},{tag}{details}"),
        )
    }

    fn local(&mut self, parent: Option<Instance>, p: V, z: f64, dir: V) -> Instance {
        let position = self.file.position(self.vertical, p, z, dir);
        let parent = Optional(parent);
        self.file
            .record(c"IFCLOCALPLACEMENT", format_args!("{parent},{position}"))
    }

    /// A placement in line with its parent, at a height of `z` over it.
    fn raise(&mut self, parent: Instance, z: f64) -> Instance {
        self.local(Some(parent), v(0.0, 0.0), z, EAST)
    }

    fn polyline(&mut self, q: &[V], closed: bool) -> Instance {
        let mut points = Refs::with_capacity(q.len() + 1);
        for (i, &p) in q.iter().enumerate() {
            if i != 0 && dist(q[i - 1], p) < 1e-05 {
                continue;
            }
            if closed && i + 1 == q.len() && dist(p, q[0]) < 1e-05 {
                break;
            }
            let point = [meters(p.x), meters(-p.y)];
            points.push(
                self.file
                    .record(c"IFCCARTESIANPOINT", format_args!("{}", List(&point))),
            );
        }
        if closed {
            points.extend(points.first().copied());
        }
        self.file
            .record(c"IFCPOLYLINE", format_args!("{}", List(&points)))
    }

    /// The area inside a closed curve, less any holes.
    fn profile(&mut self, ring: Instance, holes: &[Instance]) -> Instance {
        if holes.is_empty() {
            self.file.record(
                c"IFCARBITRARYCLOSEDPROFILEDEF",
                format_args!(".AREA.,$,{ring}"),
            )
        } else {
            self.file.record(
                c"IFCARBITRARYPROFILEDEFWITHVOIDS",
                format_args!(".AREA.,$,{ring},{}", List(holes)),
            )
        }
    }

    fn representation(
        &mut self,
        context: Instance,
        name: &str,
        kind: &str,
        items: &[Instance],
    ) -> Instance {
        self.file.record(
            c"IFCSHAPEREPRESENTATION",
            format_args!("{context},'{name}','{kind}',{}", List(items)),
        )
    }

    fn definition(&mut self, representations: &[Instance]) -> Instance {
        self.file.record(
            c"IFCPRODUCTDEFINITIONSHAPE",
            format_args!("$,$,{}", List(representations)),
        )
    }

    /// The shape of an element whose body consists of `items`.
    fn body_shape(&mut self, items: &[Instance], kind: &str) -> Instance {
        let body = self.representation(self.body, "Body", kind, items);
        self.definition(&[body])
    }

    /// The center line of a wall that starts at its origin.
    fn axis_line(&mut self, length: f64) -> Instance {
        let curve = self.polyline(&[v(0.0, 0.0), v(length, 0.0)], false);
        self.representation(self.axis, "Axis", "Curve2D", &[curve])
    }

    fn paint(&mut self, item: Instance, finish: Finish) {
        let style = match self.styles[finish as usize] {
            Some(style) => style,
            None => self.surface_style(finish),
        };
        self.file
            .record(c"IFCSTYLEDITEM", format_args!("{item},({style}),$"));
    }

    fn surface_style(&mut self, finish: Finish) -> Instance {
        let (label, [r, g, b], transparency) = finish.style();
        let [r, g, b, transparency] = [r, g, b, transparency].map(Fixed::<3>);
        let color = self
            .file
            .record(c"IFCCOLOURRGB", format_args!("$,{r},{g},{b}"));
        let shading = self.file.record(
            c"IFCSURFACESTYLESHADING",
            format_args!("{color},{transparency}"),
        );
        let style = self.file.record(
            c"IFCSURFACESTYLE",
            format_args!("'{label}',.BOTH.,({shading})"),
        );
        self.styles[finish as usize] = Some(style);
        style
    }

    /// Extrude a profile upward. A length above zero adds a center line.
    fn extrusion(
        &mut self,
        profile: Instance,
        height: f64,
        length: f64,
        finish: Option<Finish>,
    ) -> Instance {
        let (origin, vertical) = (self.origin, self.vertical);
        let item = self.file.record(
            c"IFCEXTRUDEDAREASOLID",
            format_args!("{profile},{origin},{vertical},{}", meters(height)),
        );
        if let Some(finish) = finish {
            self.paint(item, finish);
        }
        let body = self.representation(self.body, "Body", "SweptSolid", &[item]);
        if length > 0.0 {
            let axis = self.axis_line(length);
            return self.definition(&[axis, body]);
        }
        self.definition(&[body])
    }

    fn prism(&mut self, q: &[V], height: f64, length: f64, finish: Option<Finish>) -> Instance {
        let ring = self.polyline(q, true);
        let profile = self.profile(ring, &[]);
        self.extrusion(profile, height, length, finish)
    }

    /// A box from `start` along the X axis, with its depth centered on it.
    fn block(
        &mut self,
        start: f64,
        width: f64,
        depth: f64,
        height: f64,
        finish: Option<Finish>,
    ) -> Instance {
        let r = depth / 2.0;
        let end = start + width;
        let q = [v(start, -r), v(end, -r), v(end, r), v(start, r)];
        self.prism(&q, height, 0.0, finish)
    }

    /// Attach a list of properties to an object.
    fn property_set(&mut self, object: Instance, name: &CStr, list: &[Instance]) {
        let key = key_text(format_args!("{}/{}", object.0, name.to_string_lossy()));
        let set = Identity {
            name,
            ..Identity::new(c"IFCPROPERTYSET", &key)
        };
        let set = self.root(set, format_args!("{}", List(list)));
        self.define(object, set, &key);
    }

    /// Attach a list of measured quantities to an object.
    fn quantity_set(&mut self, object: Instance, name: &CStr, key: &CStr, list: &[Instance]) {
        let set = Identity {
            name,
            ..Identity::new(c"IFCELEMENTQUANTITY", key)
        };
        let set = self.root(set, format_args!("$,{}", List(list)));
        self.define(object, set, key);
    }

    fn define(&mut self, object: Instance, set: Instance, key: &CStr) {
        self.root(
            Identity::new(c"IFCRELDEFINESBYPROPERTIES", key),
            format_args!("({object}),{set}"),
        );
    }

    /// A property whose value is already in STEP form.
    fn property(&mut self, name: &CStr, value: fmt::Arguments<'_>) -> Instance {
        let name = name.to_string_lossy();
        self.file.record(
            c"IFCPROPERTYSINGLEVALUE",
            format_args!("'{name}',$,{value},$"),
        )
    }

    fn label(&mut self, name: &CStr, text: &CStr) -> Instance {
        self.property(name, format_args!("IFCLABEL({})", Quoted(text)))
    }

    fn boolean(&mut self, name: &CStr, on: bool) -> Instance {
        let letter = if on { 'T' } else { 'F' };
        self.property(name, format_args!("IFCBOOLEAN(.{letter}.)"))
    }

    fn quantity(&mut self, class: &CStr, name: &str, value: Fixed<10>) -> Instance {
        self.file
            .record(class, format_args!("'{name}',$,$,{value},$"))
    }

    /// The shared property set of a class, with whether the object is outside.
    fn common_properties(
        &mut self,
        object: Instance,
        name: &CStr,
        reference: &CStr,
        external: bool,
    ) {
        let mut list = Refs::with_capacity(2);
        if !reference.is_empty() {
            let reference = Quoted(reference);
            let reference = self.property(c"Reference", format_args!("IFCIDENTIFIER({reference})"));
            list.push(reference);
        }
        list.push(self.boolean(c"IsExternal", external));
        self.property_set(object, name, &list);
    }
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

/// A stored field that has a value to write.
#[derive(Debug, PartialEq)]
enum DesignValue<'a> {
    Label(&'a CStr),
    Flag(bool),
    Length(f64),
    Real(f64),
}

fn design_value<'a>(row: PlanRef<'a>, key: &CStr, kind: DesignKind) -> Option<DesignValue<'a>> {
    let field = row.property(key);
    let number = || {
        let x = field.scalar_number();
        (field.kind() == NUMBER && x.is_finite()).then_some(x)
    };
    match kind {
        DesignKind::Label => {
            let text = field.as_text();
            (!text.is_empty()).then_some(DesignValue::Label(text))
        }
        DesignKind::Flag => {
            (field.kind() == J_BOOL).then(|| DesignValue::Flag(field.scalar_number() != 0.))
        }
        DesignKind::Length => number().map(DesignValue::Length),
        DesignKind::Real => number().map(DesignValue::Real),
    }
}

#[forbid(unsafe_code)]
impl<'a> Writer<'a> {
    fn design_field(&mut self, key: &CStr, value: DesignValue<'_>) -> Instance {
        match value {
            DesignValue::Label(text) => self.label(key, text),
            DesignValue::Flag(on) => self.boolean(key, on),
            DesignValue::Length(x) => {
                let x = Fixed::<12>(x * 0.0254);
                self.property(key, format_args!("IFCLENGTHMEASURE({x})"))
            }
            DesignValue::Real(x) => {
                let x = Fixed::<12>(x);
                self.property(key, format_args!("IFCREAL({x})"))
            }
        }
    }

    /// The saved points of a path, or of a survey with their elevations.
    fn control_points(
        &mut self,
        key: &CStr,
        points: PlanRef<'_>,
        elevations: bool,
    ) -> Option<Instance> {
        if !(1..=MAX_POINTS).contains(&points.count()) || self.file.failed {
            return None;
        }
        let mut values = Vec::new();
        for row in points.children() {
            let q = if elevations {
                row.point(c"p")
            } else {
                row.xy()
            };
            values.extend([q.x, q.y]);
            if elevations {
                values.push(row.num(c"z"));
            }
        }
        let values: Vec<_> = values.into_iter().map(LengthMeasure).collect();
        let key = key.to_string_lossy();
        Some(self.file.record(
            c"IFCPROPERTYLISTVALUE",
            format_args!(
                "'{key}','Plan coordinates in project length units',{},$",
                List(&values)
            ),
        ))
    }

    /// Store the fields of a plan row that its shape cannot show, so that an
    /// import brings back the same design.
    fn describe(&mut self, target: Instance, row: PlanRef<'a>, spec: Design) {
        if row.is_null() || self.file.failed {
            return;
        }
        let mut list = Refs::with_capacity(spec.fields.len() + 2);
        for &(key, kind) in spec.fields {
            let value = if spec.name == PAVING_DESIGN.name && key == c"material" {
                let material = site_material(self.source.surfaces(), row);
                Some(DesignValue::Label(material))
            } else {
                design_value(row, key, kind)
            };
            if let Some(value) = value {
                list.push(self.design_field(key, value));
            }
        }
        if spec.name == TERRAIN_DESIGN.name {
            list.extend(self.control_points(c"Perimeter", row.field(c"perimeter"), false));
            list.extend(self.control_points(c"Survey", row.field(c"points"), true));
        } else if spec.name == FENCE_DESIGN.name || spec.name == PAVING_DESIGN.name {
            list.extend(self.control_points(c"Path", row.field(c"pts"), false));
        }
        if !list.is_empty() {
            self.property_set(target, spec.name, &list);
        }
    }

    /// Record the material painted on one face of an element.
    fn surface_finish(&mut self, target: Instance, owner: PlanRef<'a>, slot: &CStr) {
        let material = self.source.surfaces().override_for(owner, slot);
        if !material.is_empty() {
            let field = self.label(c"Finish", material);
            self.property_set(target, c"O3HD_Surface", &[field]);
        }
    }
}

/// A plan distance as a typed value.
struct LengthMeasure(f64);
impl Display for LengthMeasure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "IFCLENGTHMEASURE({})", meters(self.0))
    }
}

/// The panel layout of a window, or how a door moves.
fn operation(source: Source<'_>, opening: PlanRef<'_>) -> &'static str {
    let style = opening.text(c"style");
    let catalog = source.opening_label(style);
    let label = format!("{} {}", utf8_prefix(style, 240), utf8_prefix(catalog, 240));
    let found = |terms: &[u8]| contains_term(label.as_bytes(), terms);
    if opening.is(c"kind", c"window") {
        return if style.is_empty()
            || found(b"double-hung|double hung|single-hung|single hung|awning|hopper")
        {
            "DOUBLE_PANEL_HORIZONTAL"
        } else if found(b"slider|sliding|double casement") {
            "DOUBLE_PANEL_VERTICAL"
        } else if found(b"casement|picture|fixed") {
            "SINGLE_PANEL"
        } else {
            "NOTDEFINED"
        };
    }
    if found(b"garage|overhead|roll") {
        "ROLLINGUP"
    } else if found(b"bifold|folding") {
        "FOLDING_TO_LEFT"
    } else if found(b"pocket|slid|barn|patio") {
        "SLIDING_TO_LEFT"
    } else if found(b"double|french") {
        "DOUBLE_DOOR_SINGLE_SWING"
    } else if opening.flag(c"hingeAtB") != opening.flag(c"swingRight") {
        "SINGLE_SWING_LEFT"
    } else {
        "SINGLE_SWING_RIGHT"
    }
}

/// The detected edges that run along a wall.
fn wall_edges<'f>(
    rooms: &'f DetectedFaces,
    wall: PlanRef<'f>,
) -> impl Iterator<Item = &'f Stretch> {
    let wall = wall.as_ptr();
    rooms
        .edges()
        .iter()
        .filter(move |edge| edge.wall.cast_const() == wall)
}

/// Whether a wall has a room on one side only, either anywhere or at the given
/// distance from its start.
fn exterior(rooms: &DetectedFaces, wall: PlanRef<'_>, offset: Option<f64>) -> bool {
    let start = wall.point(c"a");
    let u = unit(wall.direction());
    wall_edges(rooms, wall)
        .filter(|edge| (edge.left < 0) != (edge.right < 0))
        .any(|edge| {
            offset.is_none_or(|s| {
                let a = dot(sub(edge.a, start), u);
                let b = dot(sub(edge.b, start), u);
                s >= fmin(a, b) - 0.5 && s <= fmax(a, b) + 0.5
            })
        })
}

#[forbid(unsafe_code)]
impl<'a> Writer<'a> {
    fn material(&mut self, key: &CStr, fallback: &'a CStr) -> Instance {
        let Source {
            library, drawing, ..
        } = self.source;
        let name = text_or(
            material_named(library, drawing, key).text(c"name"),
            fallback,
        );
        if let Some(&material) = self.materials.get(name) {
            return material;
        }
        let material = self
            .file
            .record(c"IFCMATERIAL", format_args!("{},$,$", Quoted(name)));
        self.materials.insert(name, material);
        material
    }

    /// The layers of a wall type. A wall without any gets one solid layer.
    fn layer_set(&mut self, kind: PlanRef<'a>, width: f64) -> Instance {
        let source = kind.field(c"layers");
        let mut layers = Refs::new();
        for i in 0..source.count().max(1) {
            let layer = source.at(i);
            let name = text_or(layer.text(c"name"), c"Core");
            let thickness = layer.number(c"thickness", width);
            if thickness <= 0.0 {
                continue;
            }
            let fallback = if source.count() == 0 {
                c"Generic Wall"
            } else {
                name
            };
            let material = self.material(layer.text(c"material"), fallback);
            let thickness = meters(thickness);
            let air = if layer.is(c"role", c"air") {
                ".T."
            } else {
                "$"
            };
            let (name, role) = (Quoted(name), Quoted(layer.text(c"role")));
            layers.push(self.file.record(
                c"IFCMATERIALLAYER",
                format_args!("{material},{thickness},{air},{name},$,{role},$"),
            ));
        }
        let name = Quoted(text_or(kind.text(c"name"), c"Generic Wall"));
        self.file.record(
            c"IFCMATERIALLAYERSET",
            format_args!("{},{name},$", List(&layers)),
        )
    }

    /// Remember the construction of a wall. All walls that share one are
    /// connected to it at the end of the file.
    fn assemble(&mut self, item: Instance, wall: PlanRef<'a>, kind: PlanRef<'a>) {
        let layered = wall_width(kind);
        let (kind, thickness) = if layered > 0.0 {
            (kind, layered)
        } else {
            (PlanRef::empty(), wall.num(c"thickness"))
        };
        let reversed = !kind.is_null() && wall.flag(c"reverseLayers");
        let known = self.assemblies.iter().position(|assembly| {
            assembly.kind.same_node(kind) && fabs(assembly.thickness - thickness) < 1e-07
        });
        let index = known.unwrap_or(self.assemblies.len());
        if known.is_none() {
            if index >= MAX_PRODUCTS as usize {
                self.file.failed = true;
                return;
            }
            let set = self.layer_set(kind, thickness);
            self.assemblies.push(Assembly {
                kind,
                set,
                thickness,
                walls: Default::default(),
            });
        }
        self.assemblies[index].walls[usize::from(reversed)].push(item);
    }

    fn assemblies(&mut self) {
        for assembly in std::mem::take(&mut self.assemblies) {
            let Assembly {
                kind,
                set,
                thickness,
                walls,
            } = assembly;
            for (side, walls) in walls.iter().enumerate() {
                if walls.is_empty() || self.file.failed {
                    continue;
                }
                let (sense, offset) = if side != 0 {
                    ("NEGATIVE", 0.5)
                } else {
                    ("POSITIVE", -0.5)
                };
                let offset = Fixed::<10>((offset * 0.0254) * thickness);
                let usage = self.file.record(
                    c"IFCMATERIALLAYERSETUSAGE",
                    format_args!("{set},.AXIS2.,.{sense}.,{offset},$"),
                );
                // Derived IDs depend on every byte of this key, including a
                // character that the limit cuts in half.
                let mut key = kind.id().to_bytes().to_vec();
                key.extend(format!("/{side}/{}", Fixed::<6>(thickness)).into_bytes());
                key.truncate(255);
                let key = CString::new(key).unwrap_or_default();
                self.root(
                    Identity::new(c"IFCRELASSOCIATESMATERIAL", &key),
                    format_args!("{},{usage}", List(walls)),
                );
            }
        }
    }

    /// Cut an opening through a wall, and fill it with a door or window.
    fn opening(
        &mut self,
        parts: &mut Refs,
        opening: PlanRef<'a>,
        wall: PlanRef<'a>,
        host: (Instance, Instance),
        external: bool,
    ) {
        let width = opening.num(c"width");
        let height = opening.num(c"height");
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let door = opening.is(c"kind", c"door");
        let empty = opening.is(c"kind", c"opening");
        let guid = saved_guid(opening, c"ifcGuid");
        let key = opening.id();
        let (wall_item, wall_placement) = host;
        let start = v(opening.num(c"offset") - width * 0.5, 0.0);
        let placement = self.local(Some(wall_placement), start, opening.num(c"sill"), EAST);
        let depth = wall.num(c"thickness") + 2.0;
        let shape = self.block(0.0, width, depth, height, None);
        let hole = self.product(
            Product {
                guid: guid.filter(|_| empty),
                name: c"Opening",
                ..Product::new(c"IFCOPENINGELEMENT", key, placement, Some(shape))
            },
            format_args!(",.OPENING."),
        );
        self.relate(c"IFCRELVOIDSELEMENT", key, wall_item, hole);
        if empty {
            self.describe(hole, opening, OPENING_DESIGN);
            return;
        }
        // A door swings away from the X axis of its placement.
        let reverse = door && !opening.flag(c"swingRight");
        let (hinge, dir) = if reverse {
            (v(width, 0.0), v(-1.0, 0.0))
        } else {
            (v(0.0, 0.0), EAST)
        };
        let placement = self.local(Some(placement), hinge, 0.0, dir);
        let (class, word, depth, finish, common) = if door {
            (c"IFCDOOR", "DOOR", 1.75, Finish::Door, c"Pset_DoorCommon")
        } else {
            (
                c"IFCWINDOW",
                "WINDOW",
                3.0,
                Finish::Window,
                c"Pset_WindowCommon",
            )
        };
        let shape = self.block(0.0, width, depth, height, Some(finish));
        let style = opening.text(c"style");
        let fallback = if door { c"Door" } else { c"Window" };
        let label = text_or(self.source.opening_label(style), fallback);
        // The label ends after 255 bytes and the whole name after 383.
        let mut name = label.to_bytes().to_vec();
        name.truncate(255);
        name.extend(format!(" {}x{}", Fixed::<0>(width), Fixed::<0>(height)).into_bytes());
        let name = clipped(&name, 383);
        let operation = operation(self.source, opening);
        let fill = self.product(
            Product {
                guid,
                name: &name,
                kind: label,
                tag: style,
                ..Product::new(class, key, placement, Some(shape))
            },
            format_args!(
                ",{},{},.{word}.,.{operation}.,$",
                meters(height),
                meters(width)
            ),
        );
        self.common_properties(fill, common, c"", external);
        if door {
            self.totals.doors += 1;
        } else {
            self.totals.windows += 1;
        }
        self.describe(fill, opening, OPENING_DESIGN);
        self.relate(c"IFCRELFILLSELEMENT", key, hole, fill);
        parts.push(fill);
    }

    fn walls(&mut self, parts: &mut Refs, storey: &Storey<'a>, rooms: &DetectedFaces) {
        for wall in self.source.drawing.field(c"walls").children() {
            if self.file.failed {
                return;
            }
            if storey.holds(wall)
                && !wall.is(c"kind", c"divider")
                && wall.num(c"height") > 0.0
                && wall.num(c"thickness") > 0.0
                && length(wall.direction()) >= 0.01
            {
                self.wall(parts, storey, rooms, wall);
            }
        }
    }

    /// The highest deck or porch next to a deck railing.
    fn railing_base(&self, rooms: &DetectedFaces, wall: PlanRef<'a>) -> f64 {
        let room = |index: i32| rooms.rooms().get(usize::try_from(index).ok()?);
        let base = wall_edges(rooms, wall)
            .flat_map(|edge| [edge.left, edge.right])
            .filter_map(|index| self.source.platform_height(self.source.tag(room(index)?)))
            .fold(f64::NEG_INFINITY, fmax);
        if base.is_finite() {
            base
        } else {
            0.0
        }
    }

    fn wall(
        &mut self,
        parts: &mut Refs,
        storey: &Storey<'a>,
        rooms: &DetectedFaces,
        wall: PlanRef<'a>,
    ) {
        let Source {
            drawing, library, ..
        } = self.source;
        let deck = wall.is(c"kind", c"deck-railing");
        if deck && !self.source.includes(c"decks") {
            return;
        }
        let rail = deck || wall.is(c"kind", c"railing");
        let a = wall.point(c"a");
        let u = unit(wall.direction());
        let long = length(wall.direction());
        // The joined outline, measured along and across the wall.
        let outline = WallSet::all(drawing.field(c"walls"))
            .outline(wall)
            .map(|p| {
                let d = sub(p, a);
                v(dot(d, u), cross(u, d))
            });
        let base = if deck {
            self.railing_base(rooms, wall)
        } else {
            0.0
        };
        let placement = self.local(Some(storey.placement), a, base, u);
        let external = exterior(rooms, wall, None);
        let kind = library
            .field(c"wallKinds")
            .field(wall.text(c"kind"))
            .as_text();
        let construction = drawing.field(c"wallTypes").find_id(wall.text(c"typeId"));
        let type_name = construction.text(c"name");
        let usual = if external {
            c"Exterior Wall"
        } else {
            c"Interior Wall"
        };
        let edge = wall.field(c"deckRail");
        let open = deck && (edge.is(c"edge", c"open") || edge.is(c"edge", c"steps"));
        let shape = if open {
            // Nothing stands on an open edge, so it is only a line.
            let axis = self.axis_line(long);
            self.definition(&[axis])
        } else {
            let finish = if rail { Finish::Railing } else { Finish::Wall };
            self.prism(&outline, wall.num(c"height"), long, Some(finish))
        };
        let (class, word) = if rail {
            (c"IFCRAILING", "GUARDRAIL")
        } else {
            (c"IFCWALL", "STANDARD")
        };
        let item = self.product(
            Product {
                guid: saved_guid(wall, c"ifcGuid"),
                name: text_or(type_name, text_or(kind, usual)),
                kind: text_or(kind, type_name),
                tag: wall.id(),
                ..Product::new(class, wall.id(), placement, Some(shape))
            },
            format_args!(",.{word}."),
        );
        parts.push(item);
        self.describe(item, wall, WALL_DESIGN);
        if deck {
            self.describe(item, wall, DECK_EDGE_DESIGN);
        }
        if rail {
            self.totals.railings += 1;
            return;
        }
        self.totals.walls += 1;
        self.assemble(item, wall, construction);
        self.common_properties(item, c"Pset_WallCommon", type_name, external);
        for opening in drawing.field(c"openings").children() {
            if self.file.failed {
                return;
            }
            if opening.is(c"wallId", wall.id()) {
                let external = exterior(rooms, wall, Some(opening.num(c"offset")));
                self.opening(parts, opening, wall, (item, placement), external);
            }
        }
    }

    fn rooms(&mut self, parts: &mut Refs, storey: &Storey<'a>, rooms: &DetectedFaces) {
        let mut spaces = Refs::new();
        for (i, room) in rooms.rooms().iter().enumerate() {
            if self.file.failed {
                break;
            }
            if (3..=MAX_POINTS as usize).contains(&rooms.corners(i).len()) {
                spaces.extend(self.room(parts, storey, rooms, (i, room)));
            }
        }
        self.aggregate(storey.item, &spaces);
    }

    /// Write the floor under a room, and the space itself if it is included.
    fn room(
        &mut self,
        parts: &mut Refs,
        storey: &Storey<'a>,
        rooms: &DetectedFaces,
        (index, room): (usize, &Room),
    ) -> Option<Instance> {
        let source = self.source;
        let level = storey.level;
        let tag = source.tag(room);
        let key = key_text(format_args!(
            "{}/{index}/{}",
            utf8_prefix(level.id(), 210),
            utf8_prefix(tag.id(), 210)
        ));
        let number = key_text(format_args!(
            "{}",
            (i64::from(storey.index) + 1) * 100 + index as i64 + 1
        ));
        let profiles = source.rooms();
        let name = profiles.room_name(tag);
        let kind = profiles.kind(tag);
        let floor = rooms.corners(index);
        // A floor reaches to the middle of the walls around it, and a room
        // is as tall as the lowest of them.
        let mut ring = Vec::with_capacity(floor.len());
        let mut height: f64 = 1e10;
        let mut perimeter = 0.0;
        let walls = source.drawing.field(c"walls");
        let faces = FaceView::detected(rooms);
        for (j, &edge) in rooms.boundary(index).iter().enumerate() {
            let Some((edge, corner, _)) = faces.directed(edge) else {
                continue;
            };
            ring.push(corner);
            let wall = walls.resolve_child(edge.wall);
            let start = wall.point(c"a");
            let a = wall_height_at(wall, dist(edge.a, start));
            let b = wall_height_at(wall, dist(edge.b, start));
            if a > 0.0 && b > 0.0 {
                height = fmin(height, fmin(a, b));
            }
            perimeter += dist(floor[j], floor[(j + 1) % floor.len()]);
        }
        if height >= 1e10 {
            height = level.number(c"height", 96.0);
        }
        let platform = source.platform_height(tag);
        let gross = fabs(outline_area(&ring));
        let depth = level.num(c"floorThickness");
        if platform.is_none() && source.includes(c"slabs") && depth > 0.0 && kind != c"open-below" {
            let placement = self.raise(storey.placement, -depth);
            let name = key_text(format_args!("Floor: {}", utf8_prefix(name, 480)));
            let shape = self.prism(&ring, depth, 0.0, Some(Finish::Floor));
            parts.push(self.product(
                Product {
                    name: &name,
                    ..Product::new(c"IFCSLAB", &key, placement, Some(shape))
                },
                format_args!(",.FLOOR."),
            ));
        }
        if !source.includes(c"spaces") || (platform.is_some() && !source.includes(c"decks")) {
            return None;
        }
        let placement = self.raise(storey.placement, platform.unwrap_or(0.0));
        let external = platform.is_some() || kind == c"porch" || kind == c"exterior";
        let shape = self.prism(floor, height, 0.0, Some(Finish::Space));
        let usage = tag.text(c"type");
        let side = if external { "EXTERNAL" } else { "INTERNAL" };
        let space = self.product(
            Product {
                guid: saved_guid(tag, c"ifcGuid"),
                name: &number,
                kind: usage,
                tag: name,
                ..Product::new(c"IFCSPACE", &key, placement, Some(shape))
            },
            format_args!(",.ELEMENT.,.{side}.,$"),
        );
        self.totals.rooms += 1;
        let net = fabs(room.area);
        let area = |x: f64| Fixed::<10>((x * 0.0254) * 0.0254);
        let volume = Fixed::<10>((((net * height) * 0.0254) * 0.0254) * 0.0254);
        let quantities = [
            (c"IFCQUANTITYLENGTH", "Height", meters(height)),
            (c"IFCQUANTITYLENGTH", "FinishCeilingHeight", meters(height)),
            (c"IFCQUANTITYLENGTH", "GrossPerimeter", meters(perimeter)),
            (c"IFCQUANTITYAREA", "GrossFloorArea", area(gross)),
            (c"IFCQUANTITYAREA", "NetFloorArea", area(net)),
            (c"IFCQUANTITYVOLUME", "NetVolume", volume),
        ]
        .map(|(class, name, value)| self.quantity(class, name, value));
        self.quantity_set(space, c"Qto_SpaceBaseQuantities", &key, &quantities);
        self.common_properties(space, c"Pset_SpaceCommon", usage, external);
        Some(space)
    }
}

/// The matching edges of a solid, above and below.
#[derive(Default)]
struct Rim {
    top: Refs,
    bottom: Refs,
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
    Roof { plane: PlanRef<'a>, base: f64 },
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

#[forbid(unsafe_code)]
impl<'a> Writer<'a> {
    fn face_bound(&mut self, points: &[Instance], inner: bool) -> Instance {
        let ring = self
            .file
            .record(c"IFCPOLYLOOP", format_args!("{}", List(points)));
        let class = if inner {
            c"IFCFACEBOUND"
        } else {
            c"IFCFACEOUTERBOUND"
        };
        self.file.record(class, format_args!("{ring},.T."))
    }

    fn face(&mut self, bounds: &[Instance]) -> Instance {
        self.file
            .record(c"IFCFACE", format_args!("{}", List(bounds)))
    }

    /// Write the corners of one ring of a solid. `None` if it has no area.
    fn rim(&mut self, ring: &[V], top: Top<'_>, depth: f64, inner: bool) -> Option<Rim> {
        let area = outline_area(ring);
        let mut rim = Rim::default();
        for i in rim_order(ring, area, inner) {
            let p = ring[i];
            let z = match top {
                Top::Roof { plane, base } => roof_elevation(plane, p) - base,
                Top::Heights(heights) => heights[i],
            };
            rim.top.push(self.file.point(p, z));
            rim.bottom.push(self.file.point(p, z - depth));
        }
        (rim.top.len() >= 3 && fabs(area) >= 1e-08).then_some(rim)
    }

    /// A solid whose top may slope, with its bottom `depth` below it. A roof
    /// plane also brings its openings.
    fn brep(&mut self, q: &[V], top: Top<'_>, depth: f64, finish: Finish) -> Option<Instance> {
        let limit = 3..=MAX_POINTS as usize;
        if !limit.contains(&q.len())
            || depth <= 0.0
            || fabs(outline_area(q)) < 1e-08
            || self.file.failed
        {
            return None;
        }
        let holes = match top {
            Top::Roof { plane, .. } => plane_openings(plane),
            Top::Heights(_) => PlanRef::empty(),
        };
        if holes.count() > 256 {
            self.file.failed = true;
            return None;
        }
        let mut upper = Refs::new();
        let mut lower = Refs::new();
        let mut rims = Vec::with_capacity(holes.count() as usize + 1);
        for hole in std::iter::once(None).chain(holes.children().map(Some)) {
            if self.file.failed {
                return None;
            }
            let inner = hole.is_some();
            let cut = hole.map(outline_points);
            let ring = cut.as_deref().unwrap_or(q);
            if !limit.contains(&ring.len()) {
                continue;
            }
            let Some(mut rim) = self.rim(ring, top, depth, inner) else {
                if inner {
                    continue;
                }
                return None;
            };
            upper.push(self.face_bound(&rim.top, inner));
            // The bottom is seen from the other side.
            reverse_ring(&mut rim.bottom);
            lower.push(self.face_bound(&rim.bottom, inner));
            reverse_ring(&mut rim.bottom);
            rims.push(rim);
        }
        let mut faces = vec![self.face(&upper), self.face(&lower)];
        for Rim { top, bottom } in &rims {
            for i in 0..top.len() {
                if self.file.failed {
                    return None;
                }
                let k = (i + 1) % top.len();
                let side = self.face_bound(&[bottom[i], bottom[k], top[k], top[i]], false);
                faces.push(self.face(&[side]));
            }
        }
        if self.file.failed {
            return None;
        }
        let shell = self
            .file
            .record(c"IFCCLOSEDSHELL", format_args!("{}", List(&faces)));
        let item = self.file.record(c"IFCFACETEDBREP", format_args!("{shell}"));
        self.paint(item, finish);
        Some(item)
    }

    fn roofs(&mut self, parts: &mut Refs, storey: &Storey<'a>) {
        if !self.source.includes(c"roofs") {
            return;
        }
        let base = storey.level.num(c"elevation");
        let mut slabs = Refs::new();
        let mut flat = true;
        for plane in self.source.drawing.field(c"roofPlanes").children() {
            if self.file.failed {
                break;
            }
            let outline = plane.field(c"outline");
            if !storey.holds(plane) || !(3..=MAX_POINTS).contains(&outline.count()) {
                continue;
            }
            let Some(solid) = self.brep(
                &outline_points(outline),
                Top::Roof { plane, base },
                fmax(0.1, plane.number(c"thickness", 8.0)),
                Finish::Roof,
            ) else {
                continue;
            };
            flat &= fabs(plane.num(c"pitch")) <= 1e-06;
            let placement = self.raise(storey.placement, 0.0);
            let name = key_text(format_args!("Roof Plane {}", slabs.len() + 1));
            let shape = self.body_shape(&[solid], "Brep");
            let slab = self.product(
                Product {
                    guid: saved_guid(plane, c"ifcGuid"),
                    name: &name,
                    tag: plane.id(),
                    ..Product::new(c"IFCSLAB", plane.id(), placement, Some(shape))
                },
                format_args!(",.ROOF."),
            );
            self.describe(slab, plane, PLANE_DESIGN);
            slabs.push(slab);
            self.totals.roofs += 1;
        }
        if slabs.is_empty() {
            return;
        }
        let placement = self.raise(storey.placement, 0.0);
        let kind = if flat { "FLAT_ROOF" } else { "NOTDEFINED" };
        let roof = self.product(
            Product {
                name: c"Roof",
                ..Product::new(c"IFCROOF", storey.level.id(), placement, None)
            },
            format_args!(",.{kind}."),
        );
        self.aggregate(roof, &slabs);
        parts.push(roof);
    }

    /// One straight piece of a rail or fence. Each end has its own height.
    fn panel(
        &mut self,
        (a, za): (V, f64),
        (b, zb): (V, f64),
        height: f64,
        thickness: f64,
        finish: Finish,
    ) -> Option<Instance> {
        let offset = mul(perp(unit(sub(b, a))), thickness * 0.5);
        let q = [
            add(a, offset),
            add(b, offset),
            sub(b, offset),
            sub(a, offset),
        ];
        let heights = [za + height, zb + height, zb + height, za + height];
        self.brep(&q, Top::Heights(&heights), height, finish)
    }

    /// Write the rails of a stair or deck. Handrail pieces that follow each
    /// other become one element, and every deck rail is its own.
    fn railings(
        &mut self,
        parts: &mut Refs,
        storey: &Storey<'a>,
        owner: PlanRef<'a>,
        rails: &Rails<'a>,
        deck: bool,
    ) {
        let base = storey.level.num(c"elevation");
        let (label, kind, word, thickness) = if deck {
            ("Deck Railing", c"Deck Rail", "GUARDRAIL", 2.0)
        } else {
            ("Handrail", c"Handrail", "HANDRAIL", 1.5)
        };
        let pieces = rails.pieces();
        let mut items = Refs::new();
        let mut run = 0;
        for (i, piece) in pieces.iter().enumerate() {
            if self.file.failed {
                break;
            }
            let r = piece.run();
            items.extend(self.panel(
                (r.a, r.za - base),
                (r.b, r.zb - base),
                r.height,
                thickness,
                Finish::Railing,
            ));
            if items.is_empty() || (!deck && !r.end && i + 1 < pieces.len()) {
                continue;
            }
            let placement = self.raise(storey.placement, 0.0);
            run += 1;
            let key = key_text(format_args!("{}/rail/{run}", utf8_prefix(owner.id(), 325)));
            let name = key_text(format_args!("{label} {run}"));
            let shape = self.body_shape(&items, "Brep");
            parts.push(self.product(
                Product {
                    name: &name,
                    kind,
                    ..Product::new(c"IFCRAILING", &key, placement, Some(shape))
                },
                format_args!(",.{word}."),
            ));
            items.clear();
            self.totals.railings += 1;
        }
    }
}

/// How each kind of stair is named in a file.
struct StairKind {
    id: &'static CStr,
    label: &'static CStr,
    word: &'static str,
}

/// Anything not listed is a straight stair.
const STAIR_KINDS: [StairKind; 8] = [
    StairKind {
        id: c"straight",
        label: c"Straight Stair",
        word: "STRAIGHT_RUN_STAIR",
    },
    StairKind {
        id: c"l",
        label: c"L-Shaped Stair",
        word: "QUARTER_TURN_STAIR",
    },
    StairKind {
        id: c"u",
        label: c"U-Shaped Stair",
        word: "HALF_TURN_STAIR",
    },
    StairKind {
        id: c"winder",
        label: c"Winder Stair",
        word: "QUARTER_WINDING_STAIR",
    },
    StairKind {
        id: c"spiral",
        label: c"Spiral Stair",
        word: "SPIRAL_STAIR",
    },
    StairKind {
        id: c"curved",
        label: c"Curved Stair",
        word: "CURVED_RUN_STAIR",
    },
    StairKind {
        id: c"ramp",
        label: c"Ramp",
        word: "STRAIGHT_RUN_RAMP",
    },
    StairKind {
        id: c"landing",
        label: c"Landing",
        word: "NOTDEFINED",
    },
];

/// A stair, or the steps of a deck, while its pieces are collected.
struct StairParts<'a> {
    owner: PlanRef<'a>,
    /// The treads of the flight that is still open.
    flight: Refs,
    parts: Refs,
    /// The rise and tread depth of the last step.
    step: f64,
    length: f64,
    flights: i32,
    landings: i32,
    deck: bool,
}

impl<'a> StairParts<'a> {
    fn new(owner: PlanRef<'a>, length: f64, deck: bool) -> Self {
        Self {
            owner,
            flight: Refs::new(),
            parts: Refs::new(),
            step: 0.0,
            length,
            flights: 0,
            landings: 0,
            deck,
        }
    }
}

#[forbid(unsafe_code)]
impl<'a> Writer<'a> {
    /// Finish the treads so far as one flight.
    fn close_flight(&mut self, storey: &Storey<'a>, stair: &mut StairParts<'a>) {
        if stair.flight.is_empty() {
            return;
        }
        let owner = stair.owner;
        let ramp = owner.is(c"type", c"ramp");
        stair.flights += 1;
        let number = stair.flights;
        let key = key_text(format_args!(
            "{}/flight/{number}",
            utf8_prefix(owner.id(), 320)
        ));
        let name = key_text(format_args!("Flight {number}"));
        let placement = self.raise(storey.placement, 0.0);
        let shape = self.body_shape(&stair.flight, "Brep");
        let (class, details) = if ramp {
            (c"IFCRAMPFLIGHT", ",.STRAIGHT.".to_owned())
        } else {
            let word = match owner.text(c"type").to_bytes() {
                b"spiral" => "SPIRAL",
                b"curved" => "CURVED",
                b"winder" => "WINDER",
                _ => "STRAIGHT",
            };
            let treads = stair.flight.len();
            let details = format!(
                ",{},{treads},{},{},.{word}.",
                treads + 1,
                meters(fmax(0.01, stair.step)),
                meters(fmax(0.01, stair.length)),
            );
            (c"IFCSTAIRFLIGHT", details)
        };
        stair.parts.push(self.product(
            Product {
                name: &name,
                ..Product::new(class, &key, placement, Some(shape))
            },
            format_args!("{details}"),
        ));
        stair.flight.clear();
    }

    /// Add a tread to the open flight. A landing ends the flight before it.
    fn stair_step(&mut self, storey: &Storey<'a>, stair: &mut StairParts<'a>, step: StairStep<'_>) {
        if !(3..=MAX_POINTS as usize).contains(&step.points.len()) || self.file.failed {
            return;
        }
        let owner = stair.owner;
        let thick = owner.number(c"treadThickness", 1.0);
        let depth = if step.ramp {
            6.0
        } else if step.landing {
            fmax(6.75, thick)
        } else if owner.flag(c"openRisers") {
            thick
        } else {
            fmax(step.step, thick)
        };
        let base = storey.level.num(c"elevation");
        // A ramp rises from its first two corners.
        let heights: Vec<f64> = (0..step.points.len())
            .map(|i| {
                let rise = if step.ramp && i < 2 { step.step } else { 0.0 };
                step.top - base - rise
            })
            .collect();
        let top = Top::Heights(&heights);
        let Some(item) = self.brep(step.points, top, depth, Finish::Stair) else {
            return;
        };
        if !step.landing {
            stair.step = step.step;
            stair.length = step.end - step.start;
            stair.flight.push(item);
            return;
        }
        self.close_flight(storey, stair);
        let placement = self.raise(storey.placement, 0.0);
        stair.landings += 1;
        let number = stair.landings;
        let key = key_text(format_args!(
            "{}/landing/{number}",
            utf8_prefix(owner.id(), 320)
        ));
        let name = key_text(format_args!("Landing {number}"));
        let shape = self.body_shape(&[item], "Brep");
        stair.parts.push(self.product(
            Product {
                name: &name,
                ..Product::new(c"IFCSLAB", &key, placement, Some(shape))
            },
            format_args!(",.LANDING."),
        ));
    }

    fn finish_stair(&mut self, parts: &mut Refs, storey: &Storey<'a>, mut stair: StairParts<'a>) {
        self.close_flight(storey, &mut stair);
        if stair.parts.is_empty() {
            return;
        }
        self.totals.stairs += 1;
        let owner = stair.owner;
        // A landing drawn on its own needs no stair around it.
        if let (true, &[only]) = (owner.is(c"type", c"landing"), stair.parts.as_slice()) {
            self.describe(only, owner, STAIR_DESIGN);
            parts.push(only);
            return;
        }
        let kind = STAIR_KINDS
            .iter()
            .find(|kind| owner.is(c"type", kind.id))
            .unwrap_or(&STAIR_KINDS[0]);
        let class = if owner.is(c"type", c"ramp") {
            c"IFCRAMP"
        } else {
            c"IFCSTAIR"
        };
        let placement = self.raise(storey.placement, 0.0);
        let whole = self.product(
            Product {
                // The saved ID of a deck belongs to its platform.
                guid: saved_guid(owner, c"ifcGuid").filter(|_| !stair.deck),
                name: if stair.deck {
                    c"Deck Steps"
                } else {
                    kind.label
                },
                kind: owner.text(c"type"),
                tag: owner.id(),
                ..Product::new(class, owner.id(), placement, None)
            },
            format_args!(",.{}.", kind.word),
        );
        if !stair.deck {
            self.describe(whole, owner, STAIR_DESIGN);
        }
        self.aggregate(whole, &stair.parts);
        parts.push(whole);
    }

    fn stairs(&mut self, parts: &mut Refs, storey: &Storey<'a>) {
        if !self.source.includes(c"stairs") {
            return;
        }
        let drawing = self.source.drawing;
        for owner in drawing.field(c"stairs").children() {
            if self.file.failed {
                break;
            }
            if !storey.holds(owner) {
                continue;
            }
            let mut stair = StairParts::new(owner, 0.0, false);
            visit_stair(drawing, owner, |step| {
                self.stair_step(storey, &mut stair, step)
            });
            self.close_flight(storey, &mut stair);
            if !self.file.failed {
                let mut rails = Rails::default();
                rails.stair(drawing, owner);
                self.railings(&mut stair.parts, storey, owner, &rails, false);
            }
            self.finish_stair(parts, storey, stair);
        }
    }

    /// Deck and porch rooms come first, then the decks drawn on their own.
    fn decks(&mut self, parts: &mut Refs, storey: &Storey<'a>, rooms: &DetectedFaces) {
        if !self.source.includes(c"decks") {
            return;
        }
        for (room, index) in rooms.rooms().iter().zip(0..) {
            if self.file.failed {
                return;
            }
            let tag = self.source.tag(room);
            if self.source.platform_height(tag).is_some() {
                self.deck(parts, storey, rooms, tag, Some(index));
            }
        }
        for deck in self.source.drawing.field(c"decks").children() {
            if self.file.failed {
                return;
            }
            if storey.holds(deck) && deck.field(c"pts").count() >= 3 {
                self.deck(parts, storey, rooms, deck, None);
            }
        }
    }

    fn deck(
        &mut self,
        parts: &mut Refs,
        storey: &Storey<'a>,
        rooms: &DetectedFaces,
        owner: PlanRef<'a>,
        room: Option<i32>,
    ) {
        let layout = deck_shape(
            self.source.library,
            self.source.drawing,
            owner,
            Some(FaceView::detected(rooms)),
            room.unwrap_or(-1),
            true,
        );
        let deck = layout.deck;
        if deck.limited {
            self.file.failed = true;
            return;
        }
        if layout.outline.len() < 3 {
            return;
        }
        let base = storey.level.num(c"elevation");
        let name = if deck.patio {
            c"Patio"
        } else if deck.porch {
            c"Porch"
        } else {
            c"Deck"
        };
        let (kind, guid) = match room {
            Some(_) if deck.porch => (c"Porch Room", c"ifcPlatformGuid"),
            Some(_) => (c"Deck Room", c"ifcPlatformGuid"),
            None => (name, c"ifcGuid"),
        };
        let (depth, finish) = if deck.slab {
            (deck.thickness, Finish::Floor)
        } else {
            (1.0 + deck.joist_depth, Finish::Decking)
        };
        let placement = self.raise(storey.placement, deck.top - base - depth);
        let shape = self.prism(&layout.outline, depth, 0.0, Some(finish));
        let item = self.product(
            Product {
                guid: saved_guid(owner, guid),
                name,
                kind,
                tag: owner.id(),
                ..Product::new(c"IFCSLAB", owner.id(), placement, Some(shape))
            },
            format_args!(",.FLOOR."),
        );
        parts.push(item);
        self.describe(item, layout.cfg, DECK_DESIGN);
        self.surface_finish(item, owner, layout.slot);
        self.totals.decks += 1;
        self.railings(parts, storey, owner, &layout.rails, true);
        let mut steps = StairParts::new(owner, 11.0, true);
        let mut previous = deck.top;
        for (i, part) in layout.parts.iter().enumerate() {
            if self.file.failed {
                break;
            }
            if part.type_ != DK_STEP && part.type_ != DK_STEP_BLOCK {
                continue;
            }
            // The boards of one tread share a height, so only the first counts.
            if !steps.flight.is_empty() && fabs(part.z - previous) < 0.01 {
                continue;
            }
            let ring = match layout.parts.get(i + 1) {
                Some(next)
                    if part.type_ == DK_STEP
                        && next.type_ == DK_STEP
                        && fabs(next.z - part.z) < 0.01 =>
                {
                    whole_tread(part.q, next.q)
                }
                _ => part.q,
            };
            let heights = [part.z - base; 4];
            if let Some(tread) = self.brep(&ring, Top::Heights(&heights), 1.0, Finish::Decking) {
                steps.step = fabs(part.z - previous);
                previous = part.z;
                steps.flight.push(tread);
            }
        }
        self.finish_stair(parts, storey, steps);
    }
}

/// Stretch the first board of a tread over the second.
fn whole_tread(q: [V; 4], other: [V; 4]) -> [V; 4] {
    let shift = sub(other[0], q[0]);
    let middle = mul(add(q[0], q[2]), 0.5);
    std::array::from_fn(|k| {
        if dot(sub(q[k], middle), shift) > 0.0 {
            other[k]
        } else {
            q[k]
        }
    })
}

/// Move every edge of a ring inward, or None if the ring would collapse.
fn inset_ring(q: &[V], inset: f64) -> Option<Vec<V>> {
    let mut out = vec![V::default(); q.len()];
    offset_outline(q, inset, &mut out).then_some(out)
}

#[forbid(unsafe_code)]
impl<'a> Writer<'a> {
    fn concrete(&mut self, outer: &[V], holes: &[Instance], height: f64) -> Instance {
        let ring = self.polyline(outer, true);
        let profile = self.profile(ring, holes);
        self.extrusion(profile, height, 0.0, Some(Finish::Floor))
    }

    fn slab(&mut self, parts: &mut Refs, storey: &Storey<'a>, slab: PlanRef<'a>) {
        let outline = slab.field(c"pts");
        if slab.flag(c"hole") || outline.count() < 3 {
            return;
        }
        if outline.count() > 2048 {
            self.file.failed = true;
            return;
        }
        let depth = clamp(slab.number(c"thickness", 4.0), 0.01, 12000.0);
        let q = outline_points(outline);
        let holes: Refs = slab_openings(self.source.drawing, slab)
            .map(|hole| self.polyline(&outline_points(hole), true))
            .collect();
        let shape = self.concrete(&q, &holes, depth);
        let placement = self.raise(storey.placement, slab.num(c"top") - depth);
        let item = self.product(
            Product {
                guid: saved_guid(slab, c"ifcGuid"),
                name: c"Concrete slab",
                kind: c"Slab",
                tag: slab.id(),
                ..Product::new(c"IFCSLAB", slab.id(), placement, Some(shape))
            },
            format_args!(",.BASESLAB."),
        );
        parts.push(item);
        self.totals.slabs += 1;
        self.surface_finish(item, slab, c"surface");
        self.describe(item, slab, SLAB_DESIGN);
        let edge = slab.field(c"footing");
        let width = edge.num(c"width");
        let extra = edge.num(c"depth") - depth;
        let offset = edge.num(c"offset");
        if width <= 0.0 || extra <= 0.001 {
            return;
        }
        // The thickened edge is a ring under the slab, or a full pad if the
        // slab is too small to leave a middle.
        let outer = inset_ring(&q, -offset);
        let cut = inset_ring(&q, width - offset).map(|inner| self.polyline(&inner, true));
        let shape = self.concrete(outer.as_deref().unwrap_or(&q), cut.as_slice(), extra);
        let placement = self.raise(placement, -extra);
        let footing = self.product(
            Product {
                name: c"Thickened edge",
                kind: c"Slab edge",
                ..Product::new(c"IFCFOOTING", slab.id(), placement, Some(shape))
            },
            format_args!(",.STRIP_FOOTING."),
        );
        self.aggregate(item, &[footing]);
    }

    fn pier(&mut self, parts: &mut Refs, storey: &Storey<'a>, pier: PlanRef<'a>) {
        let square = pier.is(c"shape", c"square");
        let (tall, wide, name) = if square {
            (8.0, 24.0, c"Square pad")
        } else {
            (24.0, 12.0, c"Round pier")
        };
        let height = clamp(pier.number(c"height", tall), 0.01, 12000.0);
        let width = clamp(pier.number(c"width", wide), 0.1, 12000.0);
        let placement = self.local(
            Some(storey.placement),
            pier.xy(),
            pier.num(c"top") - height,
            rotate(EAST, pier.num(c"rotation")),
        );
        let profile = if square {
            let side = meters(width);
            self.file.record(
                c"IFCRECTANGLEPROFILEDEF",
                format_args!(".AREA.,$,$,{side},{side}"),
            )
        } else {
            let radius = Fixed::<10>((width * 0.0254) * 0.5);
            self.file
                .record(c"IFCCIRCLEPROFILEDEF", format_args!(".AREA.,$,$,{radius}"))
        };
        let shape = self.extrusion(profile, height, 0.0, Some(Finish::Floor));
        let item = self.product(
            Product {
                guid: saved_guid(pier, c"ifcGuid"),
                name,
                tag: pier.id(),
                ..Product::new(c"IFCFOOTING", pier.id(), placement, Some(shape))
            },
            format_args!(",.PAD_FOOTING."),
        );
        parts.push(item);
        self.totals.piers += 1;
        self.surface_finish(item, pier, c"body");
    }

    fn foundations(&mut self, parts: &mut Refs, storey: &Storey<'a>) {
        if !self.source.includes(c"foundations") {
            return;
        }
        let drawing = self.source.drawing;
        for slab in drawing.field(c"slabs").children() {
            if self.file.failed {
                return;
            }
            if storey.holds(slab) {
                self.slab(parts, storey, slab);
            }
        }
        for pier in drawing.field(c"piers").children() {
            if self.file.failed {
                return;
            }
            if storey.holds(pier) {
                self.pier(parts, storey, pier);
            }
        }
    }

    fn beam(&mut self, parts: &mut Refs, storey: &Storey<'a>, beam: PlanRef<'a>) {
        let width = beam.num(c"width");
        let height = beam.num(c"depth");
        let long = length(beam.direction());
        if width <= 0.0 || height <= 0.0 || long <= 0.0 {
            return;
        }
        let top = beam.number(c"top", storey.level.num(c"height"));
        let placement = self.local(
            Some(storey.placement),
            beam.point(c"a"),
            top - height,
            unit(beam.direction()),
        );
        let shape = self.block(0.0, long, width, height, Some(Finish::Equipment));
        parts.push(self.product(
            Product {
                guid: saved_guid(beam, c"ifcGuid"),
                name: c"Beam",
                tag: beam.id(),
                ..Product::new(c"IFCBEAM", beam.id(), placement, Some(shape))
            },
            format_args!(",.BEAM."),
        ));
    }

    /// Write an object from the catalog as a box. Plants belong to the site.
    fn object(&mut self, parts: &mut Refs, storey: &Storey<'a>, object: PlanRef<'a>) {
        let width = object.num(c"width");
        let depth = object.num(c"depth");
        let height = object.num(c"height");
        if width <= 0.0 || depth <= 0.0 || height <= 0.0 {
            return;
        }
        let entry = catalog_definition(self.source.library, object);
        let category = entry.text(c"category");
        let catalog_name = entry.text(c"name");
        let name = text_or(object.text(c"label"), catalog_name);
        let class = object_class(category.to_bytes(), text_or(catalog_name, name).to_bytes());
        let finish = match class.entity.to_bytes() {
            b"IFCGEOGRAPHICELEMENT" => return,
            b"IFCSANITARYTERMINAL" | b"IFCLIGHTFIXTURE" => Finish::Fixture,
            entity if entity.starts_with(b"IFCFURN") => Finish::Furnishing,
            _ => Finish::Equipment,
        };
        let placement = self.local(
            Some(storey.placement),
            object.xy(),
            object.num(c"elevation"),
            rotate(EAST, object.num(c"rotation")),
        );
        let shape = self.block(-width / 2.0, width, depth, height, Some(finish));
        // Plain furniture has no predefined type.
        let kind = class
            .kind
            .map(|kind| format!(",.{}.", kind.to_string_lossy()))
            .unwrap_or_default();
        parts.push(self.product(
            Product {
                guid: saved_guid(object, c"ifcGuid"),
                name: text_or(name, c"Object"),
                kind: category,
                tag: object.text(c"catalogId"),
                ..Product::new(class.entity, object.id(), placement, Some(shape))
            },
            format_args!("{kind}"),
        ));
        self.totals.objects += 1;
    }

    fn contents(&mut self, parts: &mut Refs, storey: &Storey<'a>) {
        let drawing = self.source.drawing;
        for beam in drawing.field(c"beams").children() {
            if self.file.failed {
                return;
            }
            if storey.holds(beam) {
                self.beam(parts, storey, beam);
            }
        }
        if !self.source.includes(c"objects") {
            return;
        }
        for object in drawing.field(c"objects").children() {
            if self.file.failed {
                return;
            }
            if storey.holds(object) {
                self.object(parts, storey, object);
            }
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

#[forbid(unsafe_code)]
impl<'a> Writer<'a> {
    /// Write a mesh. `None` if it has no faces or the file is already full.
    fn faceset(&mut self, mesh: &Tessellation, closed: bool, finish: Finish) -> Option<Instance> {
        self.file.check_size();
        if mesh.faces.is_empty() || self.file.failed {
            return None;
        }
        let points: Vec<_> = mesh.points.iter().copied().map(Point).collect();
        let points = List(&points);
        let points = self
            .file
            .record(c"IFCCARTESIANPOINTLIST3D", format_args!("{points}"));
        let faces: Vec<_> = mesh.faces.iter().map(|face| List(face)).collect();
        let faces = List(&faces);
        let closed = if closed { 'T' } else { 'F' };
        let item = self.file.record(
            c"IFCTRIANGULATEDFACESET",
            format_args!("{points},$,.{closed}.,{faces},$"),
        );
        self.paint(item, finish);
        Some(item)
    }

    /// The ground surface and the property lines, if there are any.
    fn site_shape(&mut self) -> Option<Instance> {
        let mut views = Refs::with_capacity(2);
        let ground = self.source.terrain.and_then(|field| {
            if field.perimeter.count() < 3 || !field.bounds.valid {
                return None;
            }
            let inside = |p| field.inside(p);
            let mesh = grid_mesh(field.bounds, inside, |p| field.site_height(p));
            self.faceset(&mesh, false, Finish::Terrain)
        });
        if let Some(ground) = ground {
            views.push(self.representation(self.body, "Body", "Tessellation", &[ground]));
        }
        let mut curves = Refs::new();
        for line in self.source.drawing.field(c"propertyLines").children() {
            if self.file.failed {
                break;
            }
            let points = outline_points(line.field(c"pts"));
            if (2..=MAX_POINTS as usize).contains(&points.len()) {
                let closed = line.flag(c"closed") && points.len() >= 3;
                curves.push(self.polyline(&points, closed));
            }
        }
        if !curves.is_empty() {
            views.push(self.representation(self.footprint, "FootPrint", "Curve2D", &curves));
        }
        if views.is_empty() {
            return None;
        }
        Some(self.file.record(
            c"IFCPRODUCTDEFINITIONSHAPE",
            format_args!("'Site',$,{}", List(&views)),
        ))
    }

    fn paving(&mut self, parts: &mut Refs, site: Instance, item: PlanRef<'a>) {
        let mut q = paving_points(item);
        if !(3..=MAX_POINTS as usize).contains(&q.len()) {
            return;
        }
        q.dedup_by(|p, last| dist(*last, *p) <= 0.0001);
        if q.len() > 2 && dist(q[0], q[q.len() - 1]) < 0.0001 {
            q.pop();
        }
        if q.len() < 3 {
            return;
        }
        let field = self.source.terrain;
        let grade = site_grade(self.source.drawing);
        let depth = fmax(1.0, item.number(c"thickness", 4.0));
        let mesh = paving_mesh(&q, depth, |p| paved_surface(field, item, p, grade));
        let Some(solid) = self.faceset(&mesh, true, Finish::Paving) else {
            return;
        };
        let name = text_or(
            item.text(c"label"),
            self.source.site_label(c"paved", item.text(c"kind")),
        );
        let placement = self.raise(site, 0.0);
        let shape = self.body_shape(&[solid], "Tessellation");
        let slab = self.product(
            Product {
                guid: saved_guid(item, c"ifcGuid"),
                name: text_or(name, c"Paving"),
                kind: c"PAVING",
                tag: item.id(),
                ..Product::new(c"IFCSLAB", item.id(), placement, Some(shape))
            },
            format_args!(",.USERDEFINED."),
        );
        parts.push(slab);
        self.describe(slab, item, PAVING_DESIGN);
        self.totals.paving += 1;
    }

    fn fence(&mut self, parts: &mut Refs, site: Instance, fence: PlanRef<'a>) {
        let closed = fence.flag(c"closed");
        let path = path_points(fence, closed);
        let height = fence.number(c"height", 72.0);
        let style = fence.text(c"style");
        let thickness = match style.to_bytes() {
            b"chain-link" | b"wrought-iron" => 1.0,
            _ => 1.5,
        };
        let edges = if closed {
            path.len()
        } else {
            path.len().saturating_sub(1)
        };
        let mut panels = Refs::new();
        for (&a, &b) in path.iter().zip(path.iter().cycle().skip(1)).take(edges) {
            if self.file.failed {
                break;
            }
            let ends = [a, b].map(|p| (p, self.ground(p)));
            panels.extend(self.panel(ends[0], ends[1], height, thickness, Finish::Fence));
        }
        if panels.is_empty() {
            return;
        }
        let label = text_or(self.source.site_label(c"styles", style), c"Site");
        let name = key_text(format_args!("{} Fence", utf8_prefix(label, 220)));
        let placement = self.raise(site, 0.0);
        let shape = self.body_shape(&panels, "Brep");
        let item = self.product(
            Product {
                guid: saved_guid(fence, c"ifcGuid"),
                name: &name,
                kind: c"FENCE",
                tag: fence.id(),
                ..Product::new(c"IFCRAILING", fence.id(), placement, Some(shape))
            },
            format_args!(",.USERDEFINED."),
        );
        parts.push(item);
        self.describe(item, fence, FENCE_DESIGN);
        self.totals.fences += 1;
    }

    /// The height of the finished ground.
    fn ground(&self, p: V) -> f64 {
        self.source.terrain.map_or_else(
            || site_grade(self.source.drawing),
            |field| field.site_height(p),
        )
    }

    fn plant(&mut self, parts: &mut Refs, site: Instance, plant: PlanRef<'a>) {
        let drawing = self.source.drawing;
        let entry = catalog_definition(self.source.library, plant);
        let category = entry.text(c"category");
        let kind = category.to_bytes();
        let group = kind.get(..6);
        if !group.is_some_and(|group| group.eq_ignore_ascii_case(b"Plants")) {
            return;
        }
        let width = plant.num(c"width");
        let depth = plant.num(c"depth");
        let height = plant.num(c"height");
        if width <= 0.0 || depth <= 0.0 || height <= 0.0 {
            return;
        }
        let palm = contains_term(kind, b"palm");
        let tree = contains_term(kind, b"trees");
        let level = drawing.field(c"levels").find_id(plant.text(c"levelId"));
        let follows = plant.field(c"props").option(c"followTerrain", true);
        let z = if follows && level.same_node(first_site_floor(drawing)) {
            self.ground(plant.xy())
        } else {
            level.num(c"elevation") + plant.num(c"elevation")
        };
        let mut items = Refs::with_capacity(2);
        if tree || palm {
            let (girth, share) = if palm { (0.025, 0.8) } else { (0.035, 0.45) };
            let radius = fmax(1.5, fmin(width, depth) * girth);
            let trunk = trunk_mesh(radius, height * share);
            items.extend(self.faceset(&trunk, true, Finish::Trunk));
        }
        let middle = if palm {
            0.86
        } else if tree {
            0.625
        } else {
            0.5
        };
        let crown = crown_mesh(width * 0.5, depth * 0.5, height, middle);
        items.extend(self.faceset(&crown, true, Finish::Foliage));
        let dir = rotate(EAST, plant.num(c"rotation"));
        let placement = self.local(Some(site), plant.xy(), z, dir);
        let shape = self.body_shape(&items, "Tessellation");
        parts.push(self.product(
            Product {
                guid: saved_guid(plant, c"ifcGuid"),
                name: text_or(plant.text(c"label"), entry.text(c"name")),
                kind: category,
                tag: plant.text(c"catalogId"),
                ..Product::new(c"IFCGEOGRAPHICELEMENT", plant.id(), placement, Some(shape))
            },
            format_args!(",.NOTDEFINED."),
        ));
        self.totals.plants += 1;
    }

    /// Write what stands on the ground around the building.
    fn landscape(&mut self, site: Instance, placement: Instance) {
        let drawing = self.source.drawing;
        let mut parts = Refs::new();
        let groups = [
            (c"paved", Self::paving as fn(&mut Self, &mut Refs, _, _)),
            (c"fences", Self::fence),
            (c"objects", Self::plant),
        ];
        for (key, write) in groups {
            for row in drawing.field(key).children() {
                if self.file.failed {
                    break;
                }
                write(self, &mut parts, placement, row);
            }
        }
        self.contain(site, &parts);
    }

    /// Write one floor and everything that stands on it. Returns the storey.
    fn storey(&mut self, building: Instance, index: i32) -> Instance {
        let levels = self.source.drawing.field(c"levels");
        let level = levels.at(index);
        let z = level.num(c"elevation");
        let height = level.num(c"height");
        let placement = self.raise(building, z);
        let identity = Identity {
            guid: saved_guid(level, c"ifcGuid"),
            name: level.text(c"name"),
            ..Identity::new(c"IFCBUILDINGSTOREY", level.id())
        };
        let item = self.root(
            identity,
            format_args!("$,{placement},$,$,.ELEMENT.,{}", meters(z)),
        );
        let above = levels.at(index + 1);
        let gross = if above.is_null() {
            height + level.num(c"floorThickness")
        } else {
            above.num(c"elevation") - z
        };
        let quantities = [
            self.quantity(c"IFCQUANTITYLENGTH", "GrossHeight", meters(gross)),
            self.quantity(c"IFCQUANTITYLENGTH", "NetHeight", meters(height)),
        ];
        let name = c"Qto_BuildingStoreyBaseQuantities";
        self.quantity_set(item, name, level.id(), &quantities);
        let storey = Storey {
            level,
            index,
            placement,
            item,
        };
        let mut parts = Refs::new();
        let rooms = DetectedFaces::new(self.source.drawing, level.id());
        self.walls(&mut parts, &storey, &rooms);
        self.rooms(&mut parts, &storey, &rooms);
        self.decks(&mut parts, &storey, &rooms);
        std::mem::drop(rooms);
        self.foundations(&mut parts, &storey);
        self.contents(&mut parts, &storey);
        self.roofs(&mut parts, &storey);
        self.stairs(&mut parts, &storey);
        self.contain(item, &parts);
        item
    }

    /// Write the project, its units and the settings that only this program
    /// reads.
    fn project(&mut self, title: &CStr) -> Instance {
        let drawing = self.source.drawing;
        let units = [
            "*,.LENGTHUNIT.,$,.METRE.",
            "*,.AREAUNIT.,$,.SQUARE_METRE.",
            "*,.VOLUMEUNIT.,$,.CUBIC_METRE.",
            "*,.PLANEANGLEUNIT.,$,.RADIAN.",
        ]
        .map(|unit| self.file.record(c"IFCSIUNIT", format_args!("{unit}")));
        let units = self
            .file
            .record(c"IFCUNITASSIGNMENT", format_args!("{}", List(&units)));
        let seed = self.seed.to_bytes();
        let identity = Identity {
            guid: parse_uuid(seed).or_else(|| parse_guid(seed)),
            name: title,
            ..Identity::new(c"IFCPROJECT", c"project")
        };
        let model = self.model;
        let project = self.root(identity, format_args!("$,$,$,({model}),{units}"));
        let system = if drawing.is(c"units", c"metric") {
            c"metric"
        } else {
            c"imperial"
        };
        let system = self.label(c"PlanUnits", system);
        let grade = drawing.settings().number(c"grade", site_grade(drawing));
        let grade = self.design_field(c"Grade", DesignValue::Length(grade));
        self.property_set(project, c"O3HD_Plan", &[system, grade]);
        project
    }

    /// Write the whole building. This uses up the writer, since an IFC file
    /// holds exactly one.
    fn building(mut self) -> Exported {
        let Source {
            drawing, options, ..
        } = self.source;
        let title = text_or(options.text(c"project"), c"House");
        let project = self.project(title);
        let site_placement = self.local(None, v(0.0, 0.0), 0.0, EAST);
        let included = self.source.includes(c"site");
        let shape = if included { self.site_shape() } else { None };
        let settings = drawing.settings();
        let latitude = compound_angle(settings.field(c"latitude"), 90.0);
        let longitude = compound_angle(settings.field(c"longitude"), 180.0);
        let identity = Identity {
            name: text_or(options.text(c"siteName"), c"Site"),
            ..Identity::new(c"IFCSITE", c"site")
        };
        let shape = Optional(shape);
        let site = self.root(
            identity,
            format_args!("$,{site_placement},{shape},$,.ELEMENT.,{latitude},{longitude},0.,$,$"),
        );
        if self.source.terrain.is_some() {
            self.describe(site, drawing.field(c"terrain"), TERRAIN_DESIGN);
        }
        let placement = self.raise(site_placement, 0.0);
        let identity = Identity {
            name: text_or(options.text(c"buildingName"), title),
            ..Identity::new(c"IFCBUILDING", c"building")
        };
        let building = self.root(identity, format_args!("$,{placement},$,$,.ELEMENT.,$,$,$"));
        self.aggregate(project, &[site]);
        self.aggregate(site, &[building]);
        let levels = drawing.field(c"levels").count();
        let mut storeys = Refs::new();
        for index in 0..levels {
            storeys.push(self.storey(placement, index));
            if self.file.failed {
                break;
            }
        }
        self.aggregate(building, &storeys);
        if included && !self.file.failed {
            self.landscape(site, site_placement);
        }
        self.assemblies();
        self.file.out.bytes(b"ENDSEC;\nEND-ISO-10303-21;\n");
        self.totals.floors = levels;
        Exported {
            complete: self.file.succeeded(),
            totals: self.totals,
        }
    }
}

/// An angle as degrees, minutes, seconds and millionths, or `$` if it is not
/// set. All parts of an angle below zero are negative.
fn compound_angle(value: PlanRef<'_>, limit: f64) -> String {
    if value.kind() != NUMBER {
        return "$".to_owned();
    }
    let degrees = clamp(value.scalar_number(), -limit, limit);
    let i = round(degrees * 3600000000.0) as i64;
    List(&[
        i / 3600000000,
        (i / 60000000) % 60,
        (i / 1000000) % 60,
        i % 1000000,
    ])
    .to_string()
}

/// The result of one export. The totals are only worth showing if all of the
/// file was written.
struct Exported {
    complete: bool,
    totals: Totals,
}

/// Write the open plan to a stream.
///
/// # Safety
/// Call on the editor thread. The open plan, the scene library and the options
/// must be live, and nothing may change them before this returns. No window
/// messages are handled in between.
unsafe fn write_open_plan(out: &NativeOutput, options: PlanRef<'_>, filename: &CStr) -> Exported {
    // SAFETY: the caller keeps both trees readable and unchanged. The survey
    // is computed or retained here and outlives the view that borrows it.
    let (drawing, library, terrain) = unsafe {
        let drawing = PlanRef::from_raw(plan());
        let library = PlanRef::from_raw(scene_library().data);
        let terrain = if options.option(c"site", true) {
            acquire_terrain(drawing)
        } else {
            None
        };
        (drawing, library, terrain)
    };
    let source = Source {
        drawing,
        library,
        options,
        terrain: terrain.as_ref().map(TerrainOwner::view),
    };
    Writer::new(out, source, filename).building()
}

/// Write the open plan to a file, which replaces any older one only if the
/// export succeeds. `None` if no file could be created.
///
/// # Safety
/// As for `write_open_plan`.
unsafe fn save_open_plan(path: &DrawingPath, options: PlanRef<'_>) -> Option<Exported> {
    let stage = StagedFile::create(path)?;
    let filename = String::from_utf16_lossy(path_leaf(path.units()));
    // A name that is too long for the header is left out.
    let filename = if filename.len() < 1024 {
        filename
    } else {
        String::new()
    };
    let filename = CString::new(filename).unwrap_or_default();
    let mut totals = Totals::default();
    let complete = stage.write_with(|out| {
        // SAFETY: the caller's promise covers this synchronous write.
        let done = unsafe { write_open_plan(out, options, &filename) };
        totals = done.totals;
        done.complete
    });
    Some(Exported { complete, totals })
}

/// # Safety
/// Pass null or an open binary stream that nothing else uses during this call.
/// The editor's plan and library must stay live and unchanged until it returns.
#[no_mangle]
pub unsafe extern "C" fn write_ifc(f: *mut c_void) -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: the caller reserves the stream, and this is the editor thread.
    let done = unsafe {
        NativeOutput::with(f, |out| {
            write_open_plan(out, PlanRef::empty(), c"House.ifc")
        })
    };
    done.is_some_and(|done| done.complete)
}

/// # Safety
/// The path must be terminated, and the options null or a live tree. A
/// non-null summary needs room for 512 units. The editor's plan and library
/// must stay live and unchanged until this returns.
#[no_mangle]
pub unsafe extern "C" fn save_ifc(path: *mut u16, options: *mut Json, summary: *mut u16) -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: the caller lends the path for this copy and the options for the
    // whole export.
    let done = unsafe {
        DrawingPath::from_native(path)
            .and_then(|path| save_open_plan(&path, PlanRef::from_raw(options)))
    };
    let Some(Exported { complete, totals }) = done else {
        return false;
    };
    if !summary.is_null() {
        // SAFETY: the caller supplies this many writable units.
        unsafe { put_wide(summary, SUMMARY_UNITS, &summary_text(&totals)) };
    }
    complete
}

/// The capacity of a summary from a native caller, including its terminator.
const SUMMARY_UNITS: usize = 512;

fn summary_text(totals: &Totals) -> Vec<u16> {
    totals.to_string().encode_utf16().collect()
}

fn export_fields() -> InspectorFields {
    let mut fields = InspectorFields::default();
    let page = wide_str!("Project");
    fields.add(page, c"project", wide_str!("Project name"), LABEL);
    fields.add(page, c"author", wide_str!("Author"), LABEL);
    fields.add(page, c"organization", wide_str!("Organization"), LABEL);
    fields
        .add(page, c"_info", wide_str!("File format"), READ_FIELD)
        .options(c"IFC4 in meters");
    let parts: [(&CStr, &[u16]); 8] = [
        (c"spaces", wide_str!("Rooms, names and areas")),
        (c"slabs", wide_str!("Floor slabs under rooms")),
        (c"roofs", wide_str!("Roofs")),
        (c"stairs", wide_str!("Stairs, ramps and landings")),
        (c"decks", wide_str!("Decks, porches and patios")),
        (c"objects", wide_str!("Fixtures, cabinets, furniture")),
        (c"site", wide_str!("Terrain and site objects")),
        (c"foundations", wide_str!("Drawn slabs, piers and pads")),
    ];
    for (key, label) in parts {
        fields
            .add(wide_str!("Include"), key, label, CHECK_BOX)
            .initial(1.0);
    }
    fields
}

/// Ask for the export options and a file name, then write the file. Returns
/// true if the user cancels.
///
/// # Safety
/// Call on the editor thread without any borrow of the plan or preferences,
/// since the dialogs handle messages.
#[no_mangle]
pub unsafe extern "C" fn export_ifc() -> bool {
    if !editor_available() {
        return false;
    }
    let Some(title) = export_name(&DrawingPath::current(&app()), c"", c"", &[]) else {
        return false;
    };
    let title = key_text(format_args!("{}", String::from_utf16_lossy(title.units())));
    let mut options = json::Owned::empty_object();
    // SAFETY: the saved choices are copied before any dialog opens.
    let saved = unsafe { PlanRef::from_raw(app().prefs.get()) }.field(c"ifc");
    options.edit().merge_from(saved);
    options.edit().set_text(c"project", &title);
    let ui = Inspector {
        owner: app().main.get(),
        ..Default::default()
    };
    // SAFETY: the options are private to this export, and the main window is
    // the editor's own.
    if !unsafe { export_fields().edit_using(wide_str!("Export IFC"), &mut options, ui) } {
        return true;
    }
    let options = options.view();
    if let Some(mut choices) = options.duplicate() {
        choices.edit().unset(c"project");
        // SAFETY: no borrow of the preferences is left from before the dialog.
        unsafe {
            PlanEdit::from_raw(app().prefs.get()).replace(c"ifc", choices);
            preferences_save();
        }
    }
    let extension: Vec<u16> = ".ifc".encode_utf16().collect();
    let Some(suggested) = export_name(
        &DrawingPath::current(&app()),
        options.text(c"project"),
        c"",
        &extension,
    ) else {
        return false;
    };
    let filter = "IFC4 building (*.ifc)\0*.ifc\0";
    // SAFETY: the editor's main window is ready, and no plan is borrowed.
    let Some(path) = (unsafe { choose_file(suggested.units(), true, "ifc", filter) }) else {
        return true;
    };
    let cursor = WaitCursor::enter();
    // SAFETY: the plan is read only now, after the last dialog. Writing the
    // file does not handle messages.
    let done = unsafe { save_open_plan(&path, options) };
    std::mem::drop(cursor);
    let Some(Exported {
        complete: true,
        totals,
    }) = done
    else {
        return false;
    };
    let mut message = summary_text(&totals);
    message.push(0);
    // SAFETY: the message is terminated and stays in place until it closes.
    unsafe { notice(message.as_mut_ptr()) };
    true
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

    const PROJECT: &CStr = c"01234567-89ab-cdef-fedc-ba9876543210";

    /// Run a writer on a temporary stream. Returns its result and the text.
    fn captured<R>(write: impl FnOnce(&NativeOutput) -> R) -> (R, String) {
        let file = scratch_stream();
        assert!(!file.is_null());
        // SAFETY: this test owns the new stream, which is closed once below.
        let result = unsafe { NativeOutput::with(file, write) }.unwrap();
        let mut bytes = Vec::new();
        // SAFETY: the same open stream, read in full into initialized memory.
        unsafe {
            bytes.resize(_ftelli64(file) as usize, 0u8);
            assert_eq!(_fseeki64(file, 0, 0), 0);
            let n = fread(bytes.as_mut_ptr().cast(), 1, bytes.len(), file);
            assert_eq!(n, bytes.len());
            fclose(file);
        }
        (result, String::from_utf8(bytes).unwrap())
    }

    fn tree(text: &str) -> json::Owned {
        json::Owned::from_bytes(text.as_bytes()).unwrap()
    }

    fn catalog() -> json::Owned {
        tree(
            r#"{"wallKinds":{"railing":"Railing"},
            "styles":[{"id":"entry","label":"Entry Door"}],
            "materials":{"osb":{"name":"OSB"}},
            "rooms":[{"id":"unspecified","fn":"interior"},{"id":"living","label":"Living"}],
            "items":{"sofa":{"id":"sofa","name":"Sofa","category":"Furniture/Living Room"},
                "oak":{"id":"oak","name":"Red Oak","category":"Plants/Trees/Deciduous"}},
            "site":{"paved":{"path":{"label":"Garden Path"}},"styles":{"picket":{"label":"Picket"}}}}"#,
        )
    }

    /// One room, with at least one of everything that an export can hold.
    fn house() -> json::Owned {
        tree(
            r#"{"ifcProjectId":"01234567-89ab-cdef-fedc-ba9876543210","units":"metric",
            "settings":{"latitude":-33.8688,"longitude":151.2093},"materials":{"s:surface":"osb"},
            "levels":[{"id":"L","name":"Main","kind":"floor","elevation":0,"height":96,"floorThickness":10}],
            "wallTypes":[{"id":"t","name":"Siding","layers":[{"name":"Sheath","thickness":0.5,"material":"osb"},
                {"name":"Gap","thickness":1,"role":"air"},{"name":"Studs","thickness":3.5}]}],
            "walls":[
                {"id":"a","levelId":"L","a":{"x":0,"y":0},"b":{"x":240,"y":0},"thickness":5,"height":96,"typeId":"t"},
                {"id":"b","levelId":"L","a":{"x":240,"y":0},"b":{"x":240,"y":180},"thickness":5,"height":96,"typeId":"t","reverseLayers":true},
                {"id":"c","levelId":"L","a":{"x":240,"y":180},"b":{"x":0,"y":180},"thickness":5,"height":96,"typeId":"x"},
                {"id":"d","levelId":"L","a":{"x":0,"y":180},"b":{"x":0,"y":0},"thickness":5,"height":96,"typeId":"x","ifcGuid":"0000000000000000000001"}],
            "openings":[
                {"id":"o1","wallId":"a","kind":"door","style":"entry","offset":60,"width":30.5,"height":80,"sill":0},
                {"id":"o2","wallId":"b","kind":"window","offset":90,"width":36,"height":48,"sill":32},
                {"id":"o3","wallId":"d","kind":"opening","offset":90,"width":36,"height":80,"sill":0,"ifcGuid":"0000000000000000000001"}],
            "roomTags":[{"id":"r","levelId":"L","at":{"x":100,"y":90},"type":"living","name":"L'\u00e9t\u00e9"}],
            "objects":[
                {"id":"j","levelId":"L","catalogId":"sofa","x":100,"y":90,"width":80,"depth":36,"height":34},
                {"id":"k","levelId":"L","catalogId":"oak","x":-200,"y":0,"width":200,"depth":200,"height":300}],
            "stairs":[{"id":"s1","levelId":"L","type":"straight","x":40,"y":40,"width":36,"tread":10,"rise":7,"risers":5}],
            "decks":[{"id":"q","levelId":"L","kind":"patio","pts":[{"x":0,"y":200},{"x":100,"y":200},{"x":100,"y":300},{"x":0,"y":300}]}],
            "slabs":[{"id":"s","levelId":"L","top":-10,"thickness":4,"footing":{"width":12,"depth":12},
                "pts":[{"x":0,"y":0},{"x":240,"y":0},{"x":240,"y":180},{"x":0,"y":180}]}],
            "piers":[{"id":"p","levelId":"L","x":300,"y":40,"top":-10}],
            "beams":[{"id":"m","levelId":"L","a":{"x":0,"y":90},"b":{"x":240,"y":90},"width":3.5,"depth":9.25}],
            "roofPlanes":[{"id":"f","levelId":"L","pitch":6,"thickness":8,"baseHeight":96,"baseA":{"x":0,"y":0},
                "baseB":{"x":240,"y":0},"up":{"x":0,"y":1},
                "outline":[{"x":0,"y":0},{"x":240,"y":0},{"x":240,"y":180},{"x":0,"y":180}],
                "holes":[[{"x":20,"y":20},{"x":40,"y":20},{"x":40,"y":40},{"x":20,"y":40}]]}],
            "paved":[{"id":"v","kind":"path","pts":[{"x":0,"y":-90},{"x":90,"y":-90},{"x":90,"y":-40}]}],
            "fences":[{"id":"n","style":"picket","height":42,"pts":[{"x":-90,"y":0},{"x":-90,"y":90}]}],
            "propertyLines":[{"id":"l","closed":true,"pts":[{"x":-900,"y":-900},{"x":900,"y":-900},{"x":900,"y":900}]}]}"#,
        )
    }

    /// The house after replacing one field of the first row of a list.
    fn altered(list: &CStr, key: &CStr, value: json::Owned) -> json::Owned {
        let mut plan = house();
        plan.edit().field(list).at(0).replace(key, value);
        plan
    }

    fn source<'a>(
        drawing: &'a json::Owned,
        library: &'a json::Owned,
        options: &'a json::Owned,
    ) -> Source<'a> {
        Source {
            drawing: drawing.view(),
            library: library.view(),
            options: options.view(),
            terrain: None,
        }
    }

    fn export(drawing: &json::Owned, options: &str) -> (Exported, String) {
        let (library, options) = (catalog(), tree(options));
        with_test_editor(|| {
            captured(|out| {
                let source = source(drawing, &library, &options);
                Writer::new(out, source, c"House.ifc").building()
            })
        })
    }

    /// The numbers, classes and attributes in the data section.
    fn records(file: &str) -> Vec<(i32, &str, &str)> {
        let data = file.split_once("DATA;\n").unwrap().1;
        let data = data.split_once("ENDSEC;\n").unwrap().0;
        data.lines()
            .map(|line| {
                let (number, rest) = line.strip_prefix('#').unwrap().split_once('=').unwrap();
                let (class, attributes) = rest.split_once('(').unwrap();
                let attributes = attributes.strip_suffix(");").unwrap();
                (number.parse().unwrap(), class, attributes)
            })
            .collect()
    }

    fn of_class<'f>(records: &[(i32, &str, &'f str)], class: &str) -> Vec<&'f str> {
        let found = records.iter().filter(|record| record.1 == class);
        found.map(|record| record.2).collect()
    }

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
            let code = compress(value);
            assert_eq!(parse_guid(&code), Some(value));
            assert_eq!(Guid(value).to_string().as_bytes(), code);
        }
        assert_eq!(parse_guid(&[b'0'; 21]), None);
        assert_eq!(parse_guid(b"4000000000000000000000"), None);
        assert_eq!(parse_guid(b"0-00000000000000000000"), None);
    }

    #[test]
    fn new_project_ids_are_lowercase_and_unique() {
        let mut plan = json::Owned::empty_object();
        let mut ids = HashSet::new();
        for _ in 0..4 {
            // SAFETY: this test owns the plan, and no view of it is live.
            unsafe { assign_project_id(plan.as_mut_ptr()) };
            let id = plan.view().text(c"ifcProjectId").to_str().unwrap();
            assert_eq!(id, id.to_lowercase());
            let value = parse_uuid(id.as_bytes()).unwrap();
            assert_eq!(uuid_text(value), id);
            assert!(ids.insert(value));
        }
        // SAFETY: a missing plan is ignored.
        unsafe { assign_project_id(null_mut()) };
    }

    /// Files that were exported earlier hold these IDs. The values come from
    /// the native exporter this one replaced.
    #[test]
    fn derived_ids_match_earlier_files() {
        let house = c"open-3d-house-designer";
        for (seed, class, key, suffix, expected) in [
            (house, c"IFCWALL", c"w1", 0, "1yUiVb4ZjRwh8tK61S8lBH"),
            (house, c"IFCRAILING", c"w1", 0, "1yUiVb4ZjRwh8tK61S8lBH"),
            (house, c"IFCWALL", c"w1", 12, "1$ej7lA_vGKePiGpngsEy8"),
            (house, c"IFCSITE", c"site", 0, "1RT8qkYerRrAqQiM8jLVmJ"),
            (
                PROJECT,
                c"IFCSPACE",
                c"L1/0/\xc3\x89tage \xf0\x9f\x98\x80",
                0,
                "3voHybvxfLFxcpPv5f$xpi",
            ),
            (
                PROJECT,
                c"IFCPROPERTYSET",
                c"9/Pset_WallCommon",
                0,
                "0okbF9GhvK4fNxv7VkUERl",
            ),
            (
                PROJECT,
                c"IFCSLAB",
                c"cut \xc3",
                0,
                "2TgBgRU$1Qy8duMguJWwv1",
            ),
            (PROJECT, c"IFCFURNITURE", c"", 345, "1nNec9qCTNJhXxkFGYHENl"),
        ] {
            let guid = derive(seed, class, key, suffix);
            assert_eq!(Guid(guid).to_string(), expected, "{class:?} {key:?}");
            // Version 5, and the standard variant.
            assert_eq!((guid >> 76) & 15, 5);
            assert_eq!((guid >> 62) & 3, 2);
        }
    }

    fn printf(format: &CStr, x: f64) -> String {
        let mut out = [0i8; 400];
        // SAFETY: the format takes one double, and the buffer holds 400 bytes.
        let n = unsafe { snprintf(out.as_mut_ptr(), out.len(), format.as_ptr().cast_mut(), x) };
        let text = &out[..usize::try_from(n).unwrap()];
        text.iter().map(|&b| char::from(b as u8)).collect()
    }

    #[test]
    fn fixed_decimals_match_the_c_runtime() {
        let mut values = vec![
            0.0,
            0.1,
            0.0254,
            30.5,
            31.5,
            1e-13,
            4.9e-324,
            1e22,
            1e300,
            f64::MAX,
            f64::INFINITY,
            f64::NAN,
        ];
        // Many of these end exactly halfway between two last places.
        values.extend((1..60).map(|k| 3.0 * 0.5f64.powi(k)));
        values.extend((0..2000).map(|i| f64::from(i) * 0.125));
        values.extend((0..2000).map(|i| f64::from(i) * 0.171875 * 0.0254));
        for x in values.into_iter().flat_map(|x| [x, -x]) {
            assert_eq!(Fixed::<0>(x).to_string(), printf(c"%.0f", x));
            assert_eq!(Fixed::<3>(x).to_string(), printf(c"%.3f", x));
            assert_eq!(Fixed::<6>(x).to_string(), printf(c"%.6f", x));
            assert_eq!(Fixed::<10>(x).to_string(), printf(c"%.10f", x));
            assert_eq!(Fixed::<12>(x).to_string(), printf(c"%.12f", x));
        }
        assert_eq!(meters(-0.0).to_string(), "-0.0000000000");
        assert_eq!(meters(100.0).to_string(), "2.5400000000");
    }

    #[test]
    fn strings_escape_controls_quotes_and_unicode() {
        for (text, expected) in [
            (c"", "$"),
            (c"Plain ~", "'Plain ~'"),
            (c"It's \\ a", r"'It''s \\ a'"),
            (c"\xc3\x89t\xc3\xa9", r"'\X2\00C9\X0\t\X2\00E9\X0\'"),
            (c"\t\x7f!", r"'\X2\0009007F\X0\!'"),
            (
                c"\xc3\xa9\xf0\x9f\x98\x80\xc3\xa9",
                r"'\X2\00E9\X0\\X4\0001F600\X0\\X2\00E9\X0\'",
            ),
            // A byte that is not UTF-8 becomes the replacement character.
            (c"a\xffb", r"'a\X2\FFFD\X0\b'"),
        ] {
            assert_eq!(Quoted(text).to_string(), expected);
        }
    }

    #[test]
    fn strings_stop_at_255_units_without_splitting_a_pair() {
        let quoted = |n: usize, tail: &str| {
            let text = CString::new("x".repeat(n) + tail).unwrap();
            let text = Quoted(&text).to_string();
            let plain = text.matches('x').count();
            (plain, text.trim_matches(['x', '\'']).to_owned())
        };
        assert_eq!(quoted(300, ""), (255, String::new()));
        assert_eq!(quoted(254, "éé"), (254, r"\X2\00E9\X0\".to_owned()));
        assert_eq!(quoted(253, "😀é"), (253, r"\X4\0001F600\X0\".to_owned()));
        // This pair would take units 255 and 256.
        assert_eq!(quoted(254, "😀é"), (254, String::new()));
        // Doubled quotes and escapes do not count against the limit.
        let marks = CString::new("'".repeat(300)).unwrap();
        assert_eq!(Quoted(&marks).to_string().len(), 2 + 2 * 255);
    }

    #[test]
    fn text_is_cut_at_bytes_and_keeps_whole_characters() {
        assert_eq!(clipped("aéb".as_bytes(), 3).to_bytes(), "aé".as_bytes());
        assert_eq!(clipped("aéb".as_bytes(), 2).as_c_str(), c"a");
        assert_eq!(clipped(b"a\xc3 12", 100).as_c_str(), c"a 12");
        assert_eq!(clipped(b"", 4).as_c_str(), c"");
    }

    #[test]
    fn lists_and_missing_values() {
        let [a, b] = [Instance(3), Instance(40)];
        assert_eq!(List(&[a, b]).to_string(), "(#3,#40)");
        assert_eq!(List::<Instance>(&[]).to_string(), "()");
        let nested = [List(&[1, 2]), List(&[3])];
        assert_eq!(List(&nested).to_string(), "((1,2),(3))");
        assert_eq!(Optional(Some(b)).to_string(), "#40");
        assert_eq!(Optional(None).to_string(), "$");
        assert_eq!(
            Point(raised(v(100.0, 100.0), -100.0)).to_string(),
            "(2.5400000000,-2.5400000000,-2.5400000000)"
        );
    }

    #[test]
    fn angles_split_into_signed_parts() {
        let angle = |text: &str| {
            let settings = tree(&format!(r#"{{"latitude":{text}}}"#));
            compound_angle(settings.view().field(c"latitude"), 90.0)
        };
        assert_eq!(angle("47.6062"), "(47,36,22,320000)");
        assert_eq!(angle("-33.8688"), "(-33,-52,-7,-680000)");
        assert_eq!(angle("100"), "(90,0,0,0)");
        assert_eq!(angle("\"47\""), "$");
        assert_eq!(compound_angle(PlanRef::empty(), 90.0), "$");
    }

    #[test]
    fn entities_are_numbered_up_to_the_limit() {
        let ((), text) = captured(|out| {
            let mut file = StepFile::new(out);
            let a = file.record(c"IFCFACE", format_args!("()"));
            let b = file.record(c"IFCFACE", format_args!("({a})"));
            assert_eq!((a, b), (Instance(1), Instance(2)));
            file.last = MAX_ENTITIES - 1;
            file.record(c"IFCFACE", format_args!("()"));
            assert!(file.succeeded());
            file.record(c"IFCFACE", format_args!("()"));
            assert!(!file.succeeded());
        });
        assert!(text.starts_with("#1=IFCFACE(());\n#2=IFCFACE((#1));\n#500000="));
    }

    #[test]
    fn a_file_over_32_megabytes_fails() {
        captured(|out| {
            let mut file = StepFile::new(out);
            assert!(out.seek(MAX_MODEL_BYTES));
            file.check_size();
            assert!(file.succeeded());
            file.last = 62;
            file.record(c"IFCFACE", format_args!("()"));
            // Only every 64th record looks at the size, but the end always does.
            assert!(!file.failed && !file.succeeded());
            file.begin();
            assert!(file.failed);
            assert!(out.seek(0));
        });
    }

    #[test]
    fn a_complete_house_refers_only_to_entities_it_has() {
        let (done, file) = export(&house(), "{}");
        assert!(done.complete);
        assert!(file.starts_with("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(("));
        assert!(file.ends_with(");\nENDSEC;\nEND-ISO-10303-21;\n"));
        let records = records(&file);
        let mut guids = HashSet::new();
        for (&(number, class, attributes), expected) in records.iter().zip(1..) {
            assert_eq!(number, expected);
            for reference in attributes.split('#').skip(1) {
                let end = reference.find(|c: char| !c.is_ascii_digit());
                let reference = &reference[..end.unwrap_or(reference.len())];
                let reference: i32 = reference.parse().unwrap();
                assert!((1..number).contains(&reference), "{class} {number}");
            }
            let guid = attributes.strip_prefix('\'').and_then(|s| s.get(..22));
            if let Some(guid) = guid.and_then(|guid| parse_guid(guid.as_bytes())) {
                assert!(guids.insert(guid), "{class} {number}");
            }
        }
        let count = |class| of_class(&records, class).len();
        let Totals {
            floors,
            walls,
            doors,
            windows,
            rooms,
            roofs,
            stairs,
            railings,
            decks,
            objects,
            paving,
            fences,
            plants,
            slabs,
            piers,
        } = done.totals;
        assert_eq!([floors, walls, doors, windows], [1, 4, 1, 1]);
        // The stair has a railing on each side.
        assert_eq!([rooms, roofs, stairs, railings], [1, 1, 1, 2]);
        assert_eq!([decks, objects, paving, fences], [1, 1, 1, 1]);
        assert_eq!([plants, slabs, piers], [1, 1, 1]);
        for (class, expected) in [
            ("IFCWALL", 4),
            ("IFCDOOR", 1),
            ("IFCWINDOW", 1),
            ("IFCOPENINGELEMENT", 3),
            ("IFCSPACE", 1),
            ("IFCSTAIR", 1),
            ("IFCROOF", 1),
            ("IFCBEAM", 1),
            // The floor, concrete slab, patio, roof plane and paving.
            ("IFCSLAB", 5),
            ("IFCFOOTING", 2),
            // The hole in the roof, from above and below.
            ("IFCFACEBOUND", 2),
            // The layers of two walls face opposite ways. Two more have none.
            ("IFCMATERIALLAYERSET", 2),
            ("IFCMATERIALLAYERSETUSAGE", 3),
        ] {
            assert_eq!(count(class), expected, "{class}");
        }
    }

    #[test]
    fn names_ids_and_details_reach_the_file() {
        let (_, file) = export(&house(), r#"{"project":"My 'House'","author":"\u00e9"}"#);
        let records = records(&file);
        let one = |class: &str| {
            let found = of_class(&records, class);
            assert_eq!(found.len(), 1, "{class}");
            found[0]
        };
        let starts = |class: &str, text: &str| assert!(one(class).starts_with(text), "{text}");
        let holds = |class: &str, text: &str| assert!(one(class).contains(text), "{text}");
        let ends = |class: &str, text: &str| assert!(one(class).ends_with(text), "{text}");
        let project = Guid(parse_uuid(PROJECT.to_bytes()).unwrap());
        starts("IFCPROJECT", &format!("'{project}',#6,'My ''House''',$,"));
        starts("IFCPERSON", r"$,$,'\X2\00E9\X0\',");
        ends("IFCSITE", ",(-33,-52,-7,-680000),(151,12,33,480000),0.,$,$");
        holds("IFCSPACE", ",'101',$,'living',");
        ends(
            "IFCSPACE",
            r",'L''\X2\00E9\X0\t\X2\00E9\X0\',.ELEMENT.,.INTERNAL.,$",
        );
        // A width halfway between two inches rounds to the even one.
        holds("IFCDOOR", ",'Entry Door 30x80',$,'Entry Door',");
        ends(
            "IFCDOOR",
            ",'entry',2.0320000000,0.7747000000,.DOOR.,.SINGLE_SWING_RIGHT.,$",
        );
        holds("IFCWINDOW", ",'Window 36x48',$,'Window',");
        // The wall claims its imported ID before an opening that repeats it.
        assert_eq!(file.matches("'0000000000000000000001'").count(), 1);
        let walls = of_class(&records, "IFCWALL");
        assert!(walls[3].starts_with("'0000000000000000000001',"));
        let properties = of_class(&records, "IFCPROPERTYSINGLEVALUE");
        for expected in [
            "'PlanUnits',$,IFCLABEL('metric'),$",
            "'Finish',$,IFCLABEL('osb'),$",
            "'Reference',$,IFCIDENTIFIER('Siding'),$",
            "'material',$,IFCLABEL('concrete'),$",
            "'IsExternal',$,IFCBOOLEAN(.T.),$",
            "'pitch',$,IFCREAL(6.000000000000),$",
            "'footing.depth',$,IFCLENGTHMEASURE(0.304800000000),$",
        ] {
            assert!(properties.contains(&expected), "{expected}");
        }
        let layers = of_class(&records, "IFCMATERIALLAYER");
        assert!(layers[0].ends_with(",0.0127000000,$,'Sheath',$,$,$"));
        assert!(layers[1].ends_with(",0.0254000000,.T.,'Gap',$,'air',$"));
        assert!(layers[3].ends_with(",0.1270000000,$,'Core',$,$,$"));
        let materials = of_class(&records, "IFCMATERIAL");
        assert_eq!(
            materials,
            [
                "'OSB',$,$",
                "'Gap',$,$",
                "'Studs',$,$",
                "'Generic Wall',$,$"
            ]
        );
        assert!(of_class(&records, "IFCPROPERTYLISTVALUE").contains(
            &"'Path','Plan coordinates in project length units',\
              (IFCLENGTHMEASURE(-2.2860000000),IFCLENGTHMEASURE(0.0000000000),\
              IFCLENGTHMEASURE(-2.2860000000),IFCLENGTHMEASURE(2.2860000000)),$"
        ));
    }

    #[test]
    fn options_leave_out_whole_groups() {
        let options = r#"{"spaces":false,"slabs":false,"roofs":false,"stairs":false,"decks":false,
            "objects":false,"site":false,"foundations":false}"#;
        let (done, file) = export(&house(), options);
        assert!(done.complete);
        let records = records(&file);
        for (class, expected) in [
            ("IFCWALL", 4),
            ("IFCBEAM", 1),
            ("IFCSPACE", 0),
            ("IFCSLAB", 0),
            ("IFCROOF", 0),
            ("IFCSTAIR", 0),
            ("IFCFURNITURE", 0),
            ("IFCFOOTING", 0),
            ("IFCRAILING", 0),
            ("IFCGEOGRAPHICELEMENT", 0),
        ] {
            assert_eq!(of_class(&records, class).len(), expected, "{class}");
        }
    }

    #[test]
    fn repeated_exports_keep_every_id() {
        let ids = |file: &str| -> Vec<String> {
            records(file)
                .iter()
                .filter_map(|record| record.2.strip_prefix('\'')?.get(..22))
                .filter(|id| parse_guid(id.as_bytes()).is_some())
                .map(str::to_owned)
                .collect()
        };
        let (_, first) = export(&house(), "{}");
        let (_, second) = export(&house(), r#"{"project":"Renamed"}"#);
        let first = ids(&first);
        assert!(first.len() > 40);
        assert_eq!(first, ids(&second));
    }

    #[test]
    fn oversized_parts_fail_the_export() {
        let ring = |n: i32| {
            let corner = |i| {
                let angle = f64::from(i) * std::f64::consts::TAU / f64::from(n);
                let (x, y) = (5000.0 * cos(angle), 5000.0 * sin(angle));
                format!(r#"{{"x":{x},"y":{y}}}"#)
            };
            let corners: Vec<_> = (0..n).map(corner).collect();
            tree(&format!("[{}]", corners.join(",")))
        };
        let holes = |n: usize| tree(&format!("[{}]", vec!["[]"; n].join(",")));
        for (plan, complete) in [
            (altered(c"slabs", c"pts", ring(2048)), true),
            (altered(c"slabs", c"pts", ring(2049)), false),
            (altered(c"roofPlanes", c"holes", holes(256)), true),
            (altered(c"roofPlanes", c"holes", holes(257)), false),
        ] {
            assert_eq!(export(&plan, "{}").0.complete, complete);
        }
    }

    #[test]
    fn wall_constructions_are_limited() {
        let (plan, library, options) = (house(), catalog(), tree("{}"));
        captured(|out| {
            let mut writer = Writer::new(out, source(&plan, &library, &options), c"");
            let wall = plan.view().field(c"walls").at(0);
            let item = Instance(1);
            for i in 0..MAX_PRODUCTS {
                writer.assemblies.push(Assembly {
                    kind: PlanRef::empty(),
                    set: item,
                    thickness: 5.0 + f64::from(i),
                    walls: Default::default(),
                });
            }
            // Walls can still join a known construction, but not add one.
            let last = writer.file.last;
            writer.assemble(item, wall, PlanRef::empty());
            assert!(!writer.file.failed);
            assert_eq!(writer.assemblies[0].walls, [vec![item], vec![]]);
            writer.assemble(item, wall, plan.view().field(c"wallTypes").at(0));
            assert!(writer.file.failed);
            assert_eq!(writer.file.last, last);
        });
    }

    #[test]
    fn door_and_window_operations() {
        let library = tree(
            r#"{"styles":[{"id":"x","label":"French Doors"},{"id":"y","label":"Double Casement"}]}"#,
        );
        let options = json::Owned::empty_object();
        for (opening, expected) in [
            (r#"{"kind":"window"}"#, "DOUBLE_PANEL_HORIZONTAL"),
            (r#"{"kind":"window","style":"y"}"#, "DOUBLE_PANEL_VERTICAL"),
            (r#"{"kind":"window","style":"fixed"}"#, "SINGLE_PANEL"),
            (r#"{"kind":"window","style":"bay"}"#, "NOTDEFINED"),
            (r#"{"kind":"door","style":"x"}"#, "DOUBLE_DOOR_SINGLE_SWING"),
            (r#"{"kind":"door","style":"garage"}"#, "ROLLINGUP"),
            (r#"{"kind":"door","style":"bifold"}"#, "FOLDING_TO_LEFT"),
            (r#"{"kind":"door","style":"pocket"}"#, "SLIDING_TO_LEFT"),
            (r#"{"kind":"door","hingeAtB":true}"#, "SINGLE_SWING_LEFT"),
            (
                r#"{"kind":"door","hingeAtB":true,"swingRight":true}"#,
                "SINGLE_SWING_RIGHT",
            ),
        ] {
            let opening = tree(opening);
            let source = source(&opening, &library, &options);
            assert_eq!(operation(source, opening.view()), expected);
        }
    }

    #[test]
    fn the_longest_summary_fits_a_native_buffer() {
        let (done, _) = export(&house(), "{}");
        let text = done.totals.to_string();
        assert!(text.starts_with(
            "IFC model saved.\n\nFloors 1    Walls 4    Doors 1    Windows 1    Rooms 1\n"
        ));
        assert!(text.ends_with("\nConcrete slabs 1    Piers and pads 1"));
        // Each of the 15 counts could grow from one digit to ten.
        assert!(text.len() + 15 * 9 < SUMMARY_UNITS);
    }

    #[test]
    fn a_failed_save_keeps_the_old_file() {
        let holes = tree(&format!("[{}]", vec!["[]"; 257].join(",")));
        let (mut good, mut bad) = (house(), altered(c"roofPlanes", c"holes", holes));
        let mut library = catalog();
        let name = format!("OpenArchitect-ifc-{}.ifc", std::process::id());
        let path = std::env::temp_dir().join(name);
        let mut target: Vec<u16> = path.to_str().unwrap().encode_utf16().collect();
        target.push(0);
        let mut summary = [7u16; SUMMARY_UNITS];
        with_test_editor(|| {
            let editor = app();
            editor.lib.set(Library {
                data: library.as_mut_ptr(),
                ..Default::default()
            });
            let mut save = |plan: &mut json::Owned, target: *mut u16, summary: *mut u16| {
                let blank = editor.doc.get();
                editor.doc.set(Document {
                    plan: plan.as_mut_ptr(),
                    ..blank
                });
                // SAFETY: both trees and all buffers outlive this call.
                let saved = unsafe { save_ifc(target, null_mut(), summary) };
                editor.doc.set(blank);
                saved
            };
            assert!(save(&mut good, target.as_mut_ptr(), summary.as_mut_ptr()));
            let file = std::fs::read(&path).unwrap();
            let message = String::from_utf16_lossy(wide_content(&summary));
            assert!(message.starts_with("IFC model saved."));
            assert!(!save(&mut bad, target.as_mut_ptr(), null_mut()));
            assert_eq!(std::fs::read(&path).unwrap(), file);
            // Without a path there is no file to describe.
            summary.fill(7);
            assert!(!save(&mut good, null_mut(), summary.as_mut_ptr()));
            assert!(summary.iter().all(|&unit| unit == 7));
            // SAFETY: a missing stream is refused before the plan is read.
            assert!(!unsafe { write_ifc(null_mut()) });
            editor.lib.set(Library::default());
        });
        std::fs::remove_file(path).unwrap();
    }
}
