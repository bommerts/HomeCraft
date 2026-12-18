use crate::*;
const MAX_ENTITIES: i32 = 500000;
const MAX_PRODUCTS: i32 = 16384;
const MAX_POINTS: i32 = 4096;
#[repr(C)]
#[derive(Copy, Clone)]
struct Refs {
    pub items: *mut i32,
    pub n: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Assembly {
    pub type_: *mut Json,
    pub set: i32,
    pub thickness: f64,
    pub walls: [Refs; 2],
}
#[repr(C)]
#[derive(Copy, Clone)]
struct GuidSet {
    pub used: *mut [i8; 23],
    pub capacity: i32,
    pub unique: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Writer {
    pub file: *mut c_void,
    pub options: *mut Json,
    pub materials: *mut Json,
    pub sets: *mut Assembly,
    pub nsets: i32,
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
unsafe fn append_ref(list: *mut Refs, item: i32) {
    if ((*list).n % 64) == 0 {
        (*list).items = (resize(
            (*list).items as *mut c_void,
            ((((*list).n as usize) + 64usize) * size_of::<i32>()),
        ) as *mut i32);
    }
    (*(*list).items.offset({
        let place = &raw mut (*list).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = item;
}

unsafe fn write_refs(f: *mut c_void, list: Refs) {
    fputc(40, f);
    {
        let mut i: i32 = 0;
        while i < list.n {
            fprintf(
                f,
                c"%s#%d".as_ptr().cast_mut(),
                if i != 0 {
                    c",".as_ptr().cast_mut()
                } else {
                    c"".as_ptr().cast_mut()
                },
                *list.items.offset(i as isize),
            );
            i += 1;
        }
    }
    fputc(41, f);
}

unsafe fn begin_entity(w: *mut Writer, name: *mut i8) -> i32 {
    if {
        let place = &raw mut (*w).last;
        *place += 1;
        *place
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
                            let place = &raw mut i;
                            *place += 1;
                            *place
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

#[repr(C)]
#[derive(Copy, Clone)]
struct ObjectClass {
    pub category: *mut i8,
    pub terms: *mut i8,
    pub entity: *mut i8,
    pub kind: *mut i8,
}
static mut classes: [ObjectClass; 70] = unsafe {
    [
        ObjectClass {
            category: c"Plants".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCGEOGRAPHICELEMENT".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Outlets".as_ptr().cast_mut(),
            terms: c"data|cat 5|cat 6|cat5|cat6|ethernet|network"
                .as_ptr()
                .cast_mut(),
            entity: c"IFCOUTLET".as_ptr().cast_mut(),
            kind: c"DATAOUTLET".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Outlets".as_ptr().cast_mut(),
            terms: c"phone".as_ptr().cast_mut(),
            entity: c"IFCOUTLET".as_ptr().cast_mut(),
            kind: c"TELEPHONEOUTLET".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Outlets".as_ptr().cast_mut(),
            terms: c"tv|coax|cable|audio|video".as_ptr().cast_mut(),
            entity: c"IFCOUTLET".as_ptr().cast_mut(),
            kind: c"AUDIOVISUALOUTLET".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Outlets".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCOUTLET".as_ptr().cast_mut(),
            kind: c"POWEROUTLET".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Switches".as_ptr().cast_mut(),
            terms: c"dimmer".as_ptr().cast_mut(),
            entity: c"IFCSWITCHINGDEVICE".as_ptr().cast_mut(),
            kind: c"DIMMERSWITCH".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Switches".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCSWITCHINGDEVICE".as_ptr().cast_mut(),
            kind: c"TOGGLESWITCH".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Devices".as_ptr().cast_mut(),
            terms: c"smoke".as_ptr().cast_mut(),
            entity: c"IFCSENSOR".as_ptr().cast_mut(),
            kind: c"SMOKESENSOR".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Devices".as_ptr().cast_mut(),
            terms: c"co |carbon monoxide".as_ptr().cast_mut(),
            entity: c"IFCSENSOR".as_ptr().cast_mut(),
            kind: c"COSENSOR".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Devices".as_ptr().cast_mut(),
            terms: c"bell|chime".as_ptr().cast_mut(),
            entity: c"IFCALARM".as_ptr().cast_mut(),
            kind: c"BELL".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Devices".as_ptr().cast_mut(),
            terms: c"thermostat".as_ptr().cast_mut(),
            entity: c"IFCUNITARYCONTROLELEMENT".as_ptr().cast_mut(),
            kind: c"THERMOSTAT".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Devices".as_ptr().cast_mut(),
            terms: c"panel|breaker|load center".as_ptr().cast_mut(),
            entity: c"IFCELECTRICDISTRIBUTIONBOARD".as_ptr().cast_mut(),
            kind: c"DISTRIBUTIONBOARD".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Devices".as_ptr().cast_mut(),
            terms: c"meter".as_ptr().cast_mut(),
            entity: c"IFCFLOWMETER".as_ptr().cast_mut(),
            kind: c"ENERGYMETER".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Devices".as_ptr().cast_mut(),
            terms: c"speaker".as_ptr().cast_mut(),
            entity: c"IFCAUDIOVISUALAPPLIANCE".as_ptr().cast_mut(),
            kind: c"SPEAKER".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Devices".as_ptr().cast_mut(),
            terms: c"fan".as_ptr().cast_mut(),
            entity: c"IFCFAN".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Electrical/Devices".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCELECTRICAPPLIANCE".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Lighting".as_ptr().cast_mut(),
            terms: c"ceiling fan|fan with light".as_ptr().cast_mut(),
            entity: c"IFCFAN".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Lighting".as_ptr().cast_mut(),
            terms: c"flood|track|spot".as_ptr().cast_mut(),
            entity: c"IFCLIGHTFIXTURE".as_ptr().cast_mut(),
            kind: c"DIRECTIONSOURCE".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Lighting".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCLIGHTFIXTURE".as_ptr().cast_mut(),
            kind: c"POINTSOURCE".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Appliances".as_ptr().cast_mut(),
            terms: c"dishwasher".as_ptr().cast_mut(),
            entity: c"IFCELECTRICAPPLIANCE".as_ptr().cast_mut(),
            kind: c"DISHWASHER".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Appliances".as_ptr().cast_mut(),
            terms: c"refrigerator|fridge|wine|beverage".as_ptr().cast_mut(),
            entity: c"IFCELECTRICAPPLIANCE".as_ptr().cast_mut(),
            kind: c"REFRIGERATOR".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Appliances".as_ptr().cast_mut(),
            terms: c"freezer".as_ptr().cast_mut(),
            entity: c"IFCELECTRICAPPLIANCE".as_ptr().cast_mut(),
            kind: c"FREEZER".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Appliances".as_ptr().cast_mut(),
            terms: c"microwave".as_ptr().cast_mut(),
            entity: c"IFCELECTRICAPPLIANCE".as_ptr().cast_mut(),
            kind: c"MICROWAVE".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Appliances".as_ptr().cast_mut(),
            terms: c"range hood|stove hood".as_ptr().cast_mut(),
            entity: c"IFCELECTRICAPPLIANCE".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Appliances".as_ptr().cast_mut(),
            terms: c"range|cooktop|oven|stove".as_ptr().cast_mut(),
            entity: c"IFCELECTRICAPPLIANCE".as_ptr().cast_mut(),
            kind: c"ELECTRICCOOKER".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Appliances".as_ptr().cast_mut(),
            terms: c"washer".as_ptr().cast_mut(),
            entity: c"IFCELECTRICAPPLIANCE".as_ptr().cast_mut(),
            kind: c"WASHINGMACHINE".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Appliances".as_ptr().cast_mut(),
            terms: c"dryer".as_ptr().cast_mut(),
            entity: c"IFCELECTRICAPPLIANCE".as_ptr().cast_mut(),
            kind: c"TUMBLEDRYER".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Appliances".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCELECTRICAPPLIANCE".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Plumbing".as_ptr().cast_mut(),
            terms: c"toilet|water closet|wc ".as_ptr().cast_mut(),
            entity: c"IFCSANITARYTERMINAL".as_ptr().cast_mut(),
            kind: c"TOILETPAN".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Plumbing".as_ptr().cast_mut(),
            terms: c"bidet".as_ptr().cast_mut(),
            entity: c"IFCSANITARYTERMINAL".as_ptr().cast_mut(),
            kind: c"BIDET".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Plumbing".as_ptr().cast_mut(),
            terms: c"urinal".as_ptr().cast_mut(),
            entity: c"IFCSANITARYTERMINAL".as_ptr().cast_mut(),
            kind: c"URINAL".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Plumbing".as_ptr().cast_mut(),
            terms: c"shower".as_ptr().cast_mut(),
            entity: c"IFCSANITARYTERMINAL".as_ptr().cast_mut(),
            kind: c"SHOWER".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Plumbing".as_ptr().cast_mut(),
            terms: c"tub|bath".as_ptr().cast_mut(),
            entity: c"IFCSANITARYTERMINAL".as_ptr().cast_mut(),
            kind: c"BATH".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Plumbing".as_ptr().cast_mut(),
            terms: c"kitchen|bar sink|utility|farmhouse|laundry"
                .as_ptr()
                .cast_mut(),
            entity: c"IFCSANITARYTERMINAL".as_ptr().cast_mut(),
            kind: c"SINK".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Plumbing".as_ptr().cast_mut(),
            terms: c"sink|basin|lavatory".as_ptr().cast_mut(),
            entity: c"IFCSANITARYTERMINAL".as_ptr().cast_mut(),
            kind: c"WASHHANDBASIN".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Plumbing".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCSANITARYTERMINAL".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/Plumbing".as_ptr().cast_mut(),
            terms: c"water heater".as_ptr().cast_mut(),
            entity: c"IFCELECTRICAPPLIANCE".as_ptr().cast_mut(),
            kind: c"FREESTANDINGWATERHEATER".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/Plumbing".as_ptr().cast_mut(),
            terms: c"pressure tank".as_ptr().cast_mut(),
            entity: c"IFCTANK".as_ptr().cast_mut(),
            kind: c"PRESSUREVESSEL".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/Plumbing".as_ptr().cast_mut(),
            terms: c"softener".as_ptr().cast_mut(),
            entity: c"IFCTANK".as_ptr().cast_mut(),
            kind: c"VESSEL".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/Plumbing".as_ptr().cast_mut(),
            terms: c"sump|pump".as_ptr().cast_mut(),
            entity: c"IFCPUMP".as_ptr().cast_mut(),
            kind: c"SUMPPUMP".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/Plumbing".as_ptr().cast_mut(),
            terms: c"floor drain".as_ptr().cast_mut(),
            entity: c"IFCWASTETERMINAL".as_ptr().cast_mut(),
            kind: c"FLOORWASTE".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/Plumbing".as_ptr().cast_mut(),
            terms: c"hose bib|spigot".as_ptr().cast_mut(),
            entity: c"IFCVALVE".as_ptr().cast_mut(),
            kind: c"DRAWOFFCOCK".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/Plumbing".as_ptr().cast_mut(),
            terms: c"shut-off|shutoff|valve".as_ptr().cast_mut(),
            entity: c"IFCVALVE".as_ptr().cast_mut(),
            kind: c"ISOLATING".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/Plumbing".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCBUILDINGELEMENTPROXY".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/HVAC".as_ptr().cast_mut(),
            terms: c"air handler".as_ptr().cast_mut(),
            entity: c"IFCUNITARYEQUIPMENT".as_ptr().cast_mut(),
            kind: c"AIRHANDLER".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/HVAC".as_ptr().cast_mut(),
            terms: c"condenser|heat pump|mini-split|minisplit"
                .as_ptr()
                .cast_mut(),
            entity: c"IFCUNITARYEQUIPMENT".as_ptr().cast_mut(),
            kind: c"SPLITSYSTEM".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/HVAC".as_ptr().cast_mut(),
            terms: c"dehumidifier".as_ptr().cast_mut(),
            entity: c"IFCUNITARYEQUIPMENT".as_ptr().cast_mut(),
            kind: c"DEHUMIDIFIER".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/HVAC".as_ptr().cast_mut(),
            terms: c"boiler".as_ptr().cast_mut(),
            entity: c"IFCBOILER".as_ptr().cast_mut(),
            kind: c"WATER".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/HVAC".as_ptr().cast_mut(),
            terms: c"baseboard".as_ptr().cast_mut(),
            entity: c"IFCSPACEHEATER".as_ptr().cast_mut(),
            kind: c"CONVECTOR".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/HVAC".as_ptr().cast_mut(),
            terms: c"radiator".as_ptr().cast_mut(),
            entity: c"IFCSPACEHEATER".as_ptr().cast_mut(),
            kind: c"RADIATOR".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/HVAC".as_ptr().cast_mut(),
            terms: c"diffuser".as_ptr().cast_mut(),
            entity: c"IFCAIRTERMINAL".as_ptr().cast_mut(),
            kind: c"DIFFUSER".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/HVAC".as_ptr().cast_mut(),
            terms: c"grille|return".as_ptr().cast_mut(),
            entity: c"IFCAIRTERMINAL".as_ptr().cast_mut(),
            kind: c"GRILLE".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/HVAC".as_ptr().cast_mut(),
            terms: c"register|supply".as_ptr().cast_mut(),
            entity: c"IFCAIRTERMINAL".as_ptr().cast_mut(),
            kind: c"REGISTER".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/HVAC".as_ptr().cast_mut(),
            terms: c"erv|hrv|heat recovery".as_ptr().cast_mut(),
            entity: c"IFCAIRTOAIRHEATRECOVERY".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Mechanical/HVAC".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCUNITARYEQUIPMENT".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Cabinets".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCFURNITURE".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Furniture".as_ptr().cast_mut(),
            terms: c"hot tub|spa".as_ptr().cast_mut(),
            entity: c"IFCSANITARYTERMINAL".as_ptr().cast_mut(),
            kind: c"BATH".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Furniture".as_ptr().cast_mut(),
            terms: c"bed | bed|crib|bunk".as_ptr().cast_mut(),
            entity: c"IFCFURNITURE".as_ptr().cast_mut(),
            kind: c"BED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Furniture".as_ptr().cast_mut(),
            terms: c"sofa|loveseat|sectional|couch|futon".as_ptr().cast_mut(),
            entity: c"IFCFURNITURE".as_ptr().cast_mut(),
            kind: c"SOFA".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Furniture".as_ptr().cast_mut(),
            terms: c"desk".as_ptr().cast_mut(),
            entity: c"IFCFURNITURE".as_ptr().cast_mut(),
            kind: c"DESK".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Furniture".as_ptr().cast_mut(),
            terms: c"chair|stool|bench|recliner|ottoman".as_ptr().cast_mut(),
            entity: c"IFCFURNITURE".as_ptr().cast_mut(),
            kind: c"CHAIR".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Furniture".as_ptr().cast_mut(),
            terms: c"table|dining set|bistro".as_ptr().cast_mut(),
            entity: c"IFCFURNITURE".as_ptr().cast_mut(),
            kind: c"TABLE".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Furniture".as_ptr().cast_mut(),
            terms: c"shel|bookcase|rod".as_ptr().cast_mut(),
            entity: c"IFCFURNITURE".as_ptr().cast_mut(),
            kind: c"SHELF".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Furniture".as_ptr().cast_mut(),
            terms: c"file cabinet|filing".as_ptr().cast_mut(),
            entity: c"IFCFURNITURE".as_ptr().cast_mut(),
            kind: c"FILECABINET".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Furniture".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCFURNITURE".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Structure/Columns".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCCOLUMN".as_ptr().cast_mut(),
            kind: c"COLUMN".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Structure".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCBUILDINGELEMENTPROXY".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Fireplaces".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCBUILDINGELEMENTPROXY".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"Shapes".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCBUILDINGELEMENTPROXY".as_ptr().cast_mut(),
            kind: c"NOTDEFINED".as_ptr().cast_mut(),
        },
        ObjectClass {
            category: c"".as_ptr().cast_mut(),
            terms: c"".as_ptr().cast_mut(),
            entity: c"IFCFURNISHINGELEMENT".as_ptr().cast_mut(),
            kind: null_mut::<i8>(),
        },
    ]
};
unsafe fn has_term(name: *mut i8, mut terms: *mut i8) -> bool {
    if (*terms) == 0 {
        return true;
    }
    while (*terms) != 0 {
        let len: usize = strcspn(terms, c"|".as_ptr().cast_mut());
        {
            let mut p: *mut i8 = name;
            while (*p) != 0 {
                if _strnicmp(p, terms, len) == 0
                    && !(len == 4usize
                        && _strnicmp(terms, c"bath".as_ptr().cast_mut(), 4usize) == 0
                        && _strnicmp(p, c"bathroom".as_ptr().cast_mut(), 8usize) == 0)
                {
                    return true;
                }
                p = p.add(1);
            }
        }
        {
            let place = &raw mut terms;
            *place = (*place).offset(len as isize);
            *place
        };
        if (*terms) != 0 {
            terms = terms.add(1);
        }
    }
    return false;
}

unsafe fn object_class(mut category: *mut i8, name: *mut i8) -> *mut ObjectClass {
    if _strnicmp(category, c"Outdoor".as_ptr().cast_mut(), 7usize) == 0 {
        category = c"Furniture".as_ptr().cast_mut();
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[ObjectClass; 70]>() / size_of::<ObjectClass>()) as i32)) {
            {
                let rule: *mut ObjectClass =
                    (&raw mut classes as *mut ObjectClass).offset(i as isize);
                if _strnicmp(category, (*rule).category, strlen((*rule).category)) == 0
                    && (has_term(name, (*rule).terms) as i32) != 0
                {
                    return rule;
                }
            }
            i += 1;
        }
    }
    return (&raw mut classes as *mut ObjectClass).offset(
        (((size_of::<[ObjectClass; 70]>() / size_of::<ObjectClass>()) as i32) - 1) as isize,
    );
}

unsafe fn object_entity(cls: *mut i8) -> bool {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[ObjectClass; 70]>() / size_of::<ObjectClass>()) as i32)) {
            if strcmp(
                (*(&raw mut classes as *mut ObjectClass).offset(i as isize)).entity,
                cls,
            ) == 0
            {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

static mut alphabet: [i8; 65] = unsafe {
    [
        48i8, 49, 50, 51, 52, 53, 54, 55, 56, 57, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76,
        77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 97, 98, 99, 100, 101, 102, 103,
        104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121,
        122, 95, 36, 0,
    ]
};
unsafe fn guid_valid(s: *mut i8) -> bool {
    return (strlen(s) == 22usize
        && (*s.offset(0isize) as i32) >= 48
        && (*s.offset(0isize) as i32) <= 51
        && strspn(s, &raw mut alphabet as *mut i8) == 22usize);
}

#[no_mangle]
pub unsafe extern "C" fn assign_project_id(p: *mut Json) {
    let mut uuid: _GUID = zeroed::<_GUID>();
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
                (*(&raw mut code as *mut i8).offset(i as isize)) =
                    tolower((*(&raw mut value as *mut u16).offset((i + 1) as isize) as u8) as i32)
                        as i8;
                i += 1;
            }
        }
        (*(&raw mut code as *mut i8).offset(36isize)) = 0 as i8;
        setstr(
            p,
            c"ifcProjectId".as_ptr().cast_mut(),
            &raw mut code as *mut i8,
        );
    }
}

unsafe fn compress(code: *mut i8, mut hi: u64, mut lo: u64) {
    {
        let mut i: i32 = 21;
        while i >= 0 {
            {
                (*code.offset(i as isize)) =
                    *(&raw mut alphabet as *mut i8).offset((lo & 63u64) as isize);
                lo = (lo >> 6) | (hi << 58);
                hi >>= 6;
            }
            i -= 1;
        }
    }
    (*code.offset(22isize)) = 0 as i8;
}

unsafe fn compress_project(uuid: *mut i8, code: *mut i8) -> bool {
    let mut hi: u64 = 0u64;
    let mut lo: u64 = 0u64;
    let mut n: i32 = 0;
    {
        let mut p: *mut i8 = uuid;
        'cycle1: while (*p) != 0 {
            {
                if !strchr(c"-{}".as_ptr().cast_mut(), *p as i32).is_null() {
                    {
                        p = p.add(1);
                        continue 'cycle1;
                    }
                }
                if isxdigit((*p as u8) as i32) == 0 || {
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } >= 32
                {
                    return false;
                }
                let c: i32 = tolower((*p as u8) as i32);
                hi = (hi << 4) | (lo >> 60);
                lo = ((lo << 4)
                    | (((if c <= 57 { (c - 48) } else { ((c - 97) + 10) }) as u32) as u64));
            }
            p = p.add(1);
        }
    }
    if n != 32 {
        return false;
    }
    compress(code, hi, lo);
    return true;
}

unsafe fn expand_project(p: *mut Json, guid: *mut i8) {
    if !guid_valid(guid) {
        return;
    }
    let mut hi: u64 = 0u64;
    let mut lo: u64 = 0u64;
    {
        let mut i: i32 = 0;
        while i < 22 {
            {
                hi = (hi << 6) | (lo >> 58);
                lo = ((lo << 6)
                    | ((strchr(
                        &raw mut alphabet as *mut i8,
                        *guid.offset(i as isize) as i32,
                    )
                    .offset_from(&raw mut alphabet as *mut i8) as u32)
                        as u64));
            }
            i += 1;
        }
    }
    let mut uuid: [i8; 40] = [0; 40];
    snprintf(
        &raw mut uuid as *mut i8,
        size_of::<[i8; 40]>(),
        c"%08x-%04x-%04x-%04x-%012llx".as_ptr().cast_mut(),
        (hi >> 32) as u32,
        ((hi >> 16) as u32) & 65535u32,
        (hi as u32) & 65535u32,
        (lo >> 48) as u32,
        lo & 281474976710655u64,
    );
    setstr(
        p,
        c"ifcProjectId".as_ptr().cast_mut(),
        &raw mut uuid as *mut i8,
    );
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
                    *(&raw mut fields as *mut *mut i8).offset(i as isize),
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
                wide(
                    value,
                    len,
                    *(&raw mut fields as *mut *mut i8).offset(i as isize),
                );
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
    compress(
        code,
        (((a as u64) << 32) | (b as u64)),
        (((c as u64) << 32) | (d as u64)),
    );
}

unsafe fn remember_guid(w: *mut GuidSet, guid: *mut i8) -> bool {
    if 2 * (*w).unique >= (*w).capacity {
        let old: i32 = (*w).capacity;
        let before: *mut [i8; 23] = (*w).used;
        (*w).capacity = if old != 0 { (2 * old) } else { 256 };
        (*w).unique = 0;
        (*w).used = (resize(
            null_mut::<c_void>(),
            (((*w).capacity as usize) * size_of::<[i8; 23]>()),
        ) as *mut [i8; 23]);
        memset(
            (*w).used as *mut c_void,
            0,
            (((*w).capacity as usize) * size_of::<[i8; 23]>()),
        );
        {
            let mut i: i32 = 0;
            while i < old {
                if (*(before.offset(i as isize) as *mut i8)) != 0 {
                    remember_guid(w, before.offset(i as isize) as *mut i8);
                }
                i += 1;
            }
        }
        free(before as *mut c_void);
    }
    let mut hash: u32 = 0u32;
    {
        let mut i: i32 = 0;
        while i < 22 {
            hash = hash * 31u32 + ((*guid.offset(i as isize) as u8) as u32);
            i += 1;
        }
    }
    let mask: u32 = ((*w).capacity as u32) - 1u32;
    let mut k: u32 = hash & mask;
    while (*((*w).used.offset(k as isize) as *mut i8)) != 0 {
        if strcmp(guid, (*w).used.offset(k as isize) as *mut i8) == 0 {
            return false;
        }
        k = (k + 1u32) & mask;
    }
    memcpy(
        ((*w).used.offset(k as isize) as *mut i8) as *mut c_void,
        guid as *mut c_void,
        23usize,
    );
    (*w).unique += 1;
    return true;
}

// An imported element keeps its GlobalId when moved. A new copy uses its own
// plan ID on export, even after the source is removed or reordered.

#[no_mangle]
pub unsafe extern "C" fn prepare_ifc_copies(copies: *mut Json, move_into: *mut Json) {
    let mut fields: [*mut i8; 2] = [
        c"ifcGuid".as_ptr().cast_mut(),
        c"ifcPlatformGuid".as_ptr().cast_mut(),
    ];
    let mut ids: GuidSet = zeroed::<GuidSet>();
    let mut plans: [*mut Json; 2] = [move_into, copies];
    {
        let mut pass: i32 = if !move_into.is_null() { 0 } else { 1 };
        while pass < 2 {
            {
                let p: *mut Json = *(&raw mut plans as *mut *mut Json).offset(pass as isize);
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(p) {
                        {
                            let group: *mut Json = at(p, i);
                            if (*group).kind != ARRAY {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            {
                                let mut j: i32 = 0;
                                while j < count(group) {
                                    {
                                        let o: *mut Json = at(group, j);
                                        let parts: *mut Json = get(
                                            get(o, c"mulled".as_ptr().cast_mut()),
                                            c"components".as_ptr().cast_mut(),
                                        );
                                        {
                                            let mut n: i32 = -1i32;
                                            while n < count(parts) {
                                                {
                                                    let item: *mut Json =
                                                        if n < 0 { o } else { at(parts, n) };
                                                    {
                                                        let mut k: i32 = 0;
                                                        'cycle5: while (k
                                                            < ((size_of::<[*mut i8; 2]>()
                                                                / size_of::<*mut i8>())
                                                                as i32))
                                                        {
                                                            {
                                                                let key: *mut i8 =
                                                                    *(&raw mut fields
                                                                        as *mut *mut i8)
                                                                        .offset(k as isize);
                                                                let guid: *mut i8 = text(item, key);
                                                                if (*guid) == 0 {
                                                                    {
                                                                        k += 1;
                                                                        continue 'cycle5;
                                                                    }
                                                                }
                                                                let keep: bool = !move_into
                                                                    .is_null()
                                                                    && (guid_valid(guid) as i32)
                                                                        != 0
                                                                    && (remember_guid(
                                                                        &raw mut ids,
                                                                        guid,
                                                                    )
                                                                        as i32)
                                                                        != 0;
                                                                if pass != 0 && !keep {
                                                                    unset(item, key);
                                                                }
                                                            }
                                                            k += 1;
                                                        }
                                                    }
                                                }
                                                n += 1;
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
            }
            pass += 1;
        }
    }
    free(ids.used as *mut c_void);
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
    if guid.is_null() || !guid_valid(guid) || !remember_guid(&raw mut (*w).ids, guid) {
        let mut suffix: i32 = 0;
        loop {
            {
                derive((*w).seed, cls, key, suffix, &raw mut code as *mut i8);
                suffix = ref_ + suffix;
            }
            if remember_guid(&raw mut (*w).ids, &raw mut code as *mut i8) {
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

unsafe fn group(w: *mut Writer, parent: i32, refs: *mut Refs, contained: bool) {
    if (*refs).n == 0 {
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
    write_refs((*w).file, *refs);
    if contained {
        fprintf((*w).file, c",#%d".as_ptr().cast_mut(), parent);
    }
    fputs(c");\n".as_ptr().cast_mut(), (*w).file);
    free((*refs).items as *mut c_void);
    (*refs) = zeroed::<Refs>();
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

unsafe fn line(w: *mut Writer, q: *mut V, n: i32, closed: bool) -> i32 {
    let mut list: Refs = zeroed::<Refs>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                if (i != 0 && dist(*q.offset((i - 1) as isize), *q.offset(i as isize)) < 1e-05f64) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ((closed as i32) != 0
                    && i == n - 1
                    && dist(*q.offset(i as isize), *q.offset(0isize)) < 1e-05f64)
                {
                    break 'cycle1;
                }
                append_ref(
                    &raw mut list,
                    entity!(
                        w,
                        c"IFCCARTESIANPOINT".as_ptr().cast_mut(),
                        c"(%.10f,%.10f)".as_ptr().cast_mut(),
                        ((*(q).offset(i as isize)).x * 0.0254f64),
                        ((-(*(q).offset(i as isize)).y) * 0.0254f64)
                    ),
                );
            }
            i += 1;
        }
    }
    if (closed as i32) != 0 && list.n != 0 {
        append_ref(&raw mut list, *list.items.offset(0isize));
    }
    let ref_: i32 = begin_entity(w, c"IFCPOLYLINE".as_ptr().cast_mut());
    write_refs((*w).file, list);
    fputs(c");\n".as_ptr().cast_mut(), (*w).file);
    free(list.items as *mut c_void);
    return ref_;
}

unsafe fn solid(w: *mut Writer, q: *mut V, n: i32, h: f64, pos: i32, direction: i32) -> i32 {
    let polygon: i32 = line(w, q, n, true);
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

unsafe fn shape(w: *mut Writer, list: Refs, len: f64) -> i32 {
    let body: i32 = begin_entity(w, c"IFCSHAPEREPRESENTATION".as_ptr().cast_mut());
    fprintf(
        (*w).file,
        c"#%d,'Body','SweptSolid',".as_ptr().cast_mut(),
        (*w).body_ctx,
    );
    write_refs((*w).file, list);
    fputs(c");\n".as_ptr().cast_mut(), (*w).file);
    if len > 0.0f64 {
        let mut ends: [V; 2] = [zeroed::<V>(), V { x: len, y: 0.0f64 }];
        let curve: i32 = line(w, &raw mut ends as *mut V, 2, false);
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
    static mut finishes: [IfcRecord473; 18] = unsafe {
        [
            IfcRecord473 {
                label: c"".as_ptr().cast_mut(),
                r: 0.0f64,
                g: 0.0f64,
                b: 0.0f64,
                ..zeroed()
            },
            IfcRecord473 {
                label: c"Wall".as_ptr().cast_mut(),
                r: 0.93f64,
                g: 0.92f64,
                b: 0.89f64,
                ..zeroed()
            },
            IfcRecord473 {
                label: c"Railing".as_ptr().cast_mut(),
                r: 0.42f64,
                g: 0.4f64,
                b: 0.37f64,
                ..zeroed()
            },
            IfcRecord473 {
                label: c"Door".as_ptr().cast_mut(),
                r: 0.58f64,
                g: 0.43f64,
                b: 0.29f64,
                ..zeroed()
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
                ..zeroed()
            },
            IfcRecord473 {
                label: c"Roof".as_ptr().cast_mut(),
                r: 0.33f64,
                g: 0.32f64,
                b: 0.31f64,
                ..zeroed()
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
                ..zeroed()
            },
            IfcRecord473 {
                label: c"Fixture".as_ptr().cast_mut(),
                r: 0.95f64,
                g: 0.95f64,
                b: 0.93f64,
                ..zeroed()
            },
            IfcRecord473 {
                label: c"Equipment".as_ptr().cast_mut(),
                r: 0.72f64,
                g: 0.74f64,
                b: 0.76f64,
                ..zeroed()
            },
            IfcRecord473 {
                label: c"Stair".as_ptr().cast_mut(),
                r: 0.66f64,
                g: 0.5f64,
                b: 0.34f64,
                ..zeroed()
            },
            IfcRecord473 {
                label: c"Decking".as_ptr().cast_mut(),
                r: 0.55f64,
                g: 0.42f64,
                b: 0.3f64,
                ..zeroed()
            },
            IfcRecord473 {
                label: c"Terrain".as_ptr().cast_mut(),
                r: 0.45f64,
                g: 0.6f64,
                b: 0.32f64,
                ..zeroed()
            },
            IfcRecord473 {
                label: c"Paving".as_ptr().cast_mut(),
                r: 0.7f64,
                g: 0.69f64,
                b: 0.66f64,
                ..zeroed()
            },
            IfcRecord473 {
                label: c"Fence".as_ptr().cast_mut(),
                r: 0.6f64,
                g: 0.47f64,
                b: 0.32f64,
                ..zeroed()
            },
            IfcRecord473 {
                label: c"Foliage".as_ptr().cast_mut(),
                r: 0.3f64,
                g: 0.52f64,
                b: 0.24f64,
                ..zeroed()
            },
            IfcRecord473 {
                label: c"Trunk".as_ptr().cast_mut(),
                r: 0.42f64,
                g: 0.3f64,
                b: 0.2f64,
                ..zeroed()
            },
        ]
    };
    if (*(&raw mut (*w).style as *mut i32).offset(kind as isize)) == 0 {
        let c: i32 = entity!(
            w,
            c"IFCCOLOURRGB".as_ptr().cast_mut(),
            c"$,%.3f,%.3f,%.3f".as_ptr().cast_mut(),
            (*((&raw mut finishes) as *mut IfcRecord473).offset(kind as isize)).r,
            (*((&raw mut finishes) as *mut IfcRecord473).offset(kind as isize)).g,
            (*((&raw mut finishes) as *mut IfcRecord473).offset(kind as isize)).b
        );
        let sh: i32 = entity!(
            w,
            c"IFCSURFACESTYLESHADING".as_ptr().cast_mut(),
            c"#%d,%.3f".as_ptr().cast_mut(),
            c,
            (*((&raw mut finishes) as *mut IfcRecord473).offset(kind as isize)).transparency
        );
        (*(&raw mut (*w).style as *mut i32).offset(kind as isize)) = entity!(
            w,
            c"IFCSURFACESTYLE".as_ptr().cast_mut(),
            c"'%s',.BOTH.,(#%d)".as_ptr().cast_mut(),
            (*((&raw mut finishes) as *mut IfcRecord473).offset(kind as isize)).label,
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

unsafe fn prism(w: *mut Writer, q: *mut V, n: i32, h: f64, len: f64, kind: i32) -> i32 {
    let mut item: i32 = solid(w, q, n, h, (*w).origin, (*w).vertical);
    style_item(w, item, kind);
    return shape(
        w,
        Refs {
            items: &raw mut item,
            n: 1,
        },
        len,
    );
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
    return prism(w, &raw mut q as *mut V, 4, height, 0.0f64, kind);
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

unsafe fn reference_list(w: *mut Writer, name: *mut i8, list: Refs) -> i32 {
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
    items: Refs,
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

unsafe fn body_items(w: *mut Writer, items: Refs, kind: *mut i8) -> i32 {
    let body: i32 = representation(w, (*w).body_ctx, c"Body".as_ptr().cast_mut(), kind, items);
    return entity!(
        w,
        c"IFCPRODUCTDEFINITIONSHAPE".as_ptr().cast_mut(),
        c"$,$,(#%d)".as_ptr().cast_mut(),
        body
    );
}

unsafe fn properties(w: *mut Writer, object: i32, name: *mut i8, list: Refs) {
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

#[repr(C)]
#[derive(Copy, Clone)]
struct Design {
    pub name: *mut i8,
    pub fields: *mut i8,
}
static mut stair_design: Design = unsafe {
    Design { name: c"O3HD_Stair".as_ptr().cast_mut(), fields: c"stype dx dy rrotation dwidth dtread dnosing drise rrisers dlength dbottom dgap douterRadius dinnerRadius rtreadAngle rsplit sturn bdown brailLeft brailRight dskirtInset drailingHeight drailHeight dtreadThickness bopenRisers bclosedBottom bfullHeight bshowArrow ssupport".as_ptr().cast_mut() }
};
static mut deck_design: Design = unsafe {
    Design { name: c"O3HD_Deck".as_ptr().cast_mut(), fields: c"skind bslab dthickness dheight brailing drailingHeight drailOffset rsteps.edge rsteps.at dsteps.width dsteps.tread dsteps.rise rsteps.count bsteps.railLeft bsteps.railRight sdeckMaterial srailingMaterial srailingStyle dboardWidth dboardGap rboardAngle rborderPlanks bnoBorderAgainstWalls dmaxPlankLength doverhang sjoistSize djoistSpacing bbeams sbeamSize rbeamPlies sbeamPosition dbeamSpacing dbeamEdgeOffset bposts spostSize dpostSpacing bfootings bskirt smaterial".as_ptr().cast_mut() }
};
static mut deck_edge_design: Design = unsafe {
    Design { name: c"O3HD_DeckEdge".as_ptr().cast_mut(), fields: c"dheight dthickness sdeckRail.edge sdeckRail.style ddeckRail.postSpacing bdeckRail.postToBeam slabel".as_ptr().cast_mut() }
};
static mut slab_design: Design = unsafe {
    Design { name: c"O3HD_Slab".as_ptr().cast_mut(), fields: c"dfooting.depth dfooting.width dfooting.offset dfooting.chamferWidth dfooting.chamferHeight".as_ptr().cast_mut() }
};
static mut paving_design: Design = unsafe {
    Design { name: c"O3HD_Paving".as_ptr().cast_mut(), fields: c"skind sshape dwidth draise dthickness smaterial slabel bcurb dcurbHeight dcurbWidth bspline".as_ptr().cast_mut() }
};
static mut fence_design: Design = unsafe {
    Design {
        name: c"O3HD_Fence".as_ptr().cast_mut(),
        fields: c"sstyle dheight dpostSpacing bclosed smaterial bsmooth"
            .as_ptr()
            .cast_mut(),
    }
};
static mut terrain_design: Design = unsafe {
    Design { name: c"O3HD_Terrain".as_ptr().cast_mut(), fields: c"ddatum bpad dpadMargin dcontourInterval rprimaryEvery bshowContours blabelContours smaterial sskirtMaterial dskirt squality".as_ptr().cast_mut() }
};
static mut opening_design: Design = unsafe {
    Design {
        name: c"O3HD_Opening".as_ptr().cast_mut(),
        fields: c"sstyle bhingeAtB bswingRight bleftHand breversed soperation"
            .as_ptr()
            .cast_mut(),
    }
};
static mut wall_design: Design = unsafe {
    Design {
        name: c"O3HD_Wall".as_ptr().cast_mut(),
        fields: c"skind dheightB bnoRoomDef bnoLocate".as_ptr().cast_mut(),
    }
};
static mut plane_design: Design = unsafe {
    Design { name: c"O3HD_RoofPlane".as_ptr().cast_mut(), fields: c"smaterial drafterDepth drafterSpacing dthickness rpitch dbaseHeight dbaseA.x dbaseA.y dbaseB.x dbaseB.y rup.x rup.y".as_ptr().cast_mut() }
};
unsafe fn design_field(fields: *mut *mut i8, key: *mut i8) -> i8 {
    let start: *mut i8 = *fields;
    if (*start) == 0 {
        return 0 as i8;
    }
    let end: *mut i8 = start.offset(strcspn(start, c" ".as_ptr().cast_mut()) as isize);
    if end.offset_from(start) <= 1isize || end.offset_from(start) > 64isize {
        return 0 as i8;
    }
    memcpy(
        key as *mut c_void,
        start.offset(1isize) as *mut c_void,
        (end.offset_from(start) - 1isize) as usize,
    );
    (*key.offset((end.offset_from(start) - 1isize) as isize)) = 0 as i8;
    (*fields) = end.offset((((*end as i32) == 32) as i32) as isize);
    return *start;
}

unsafe fn control_points(w: *mut Writer, key: *mut i8, points: *mut Json, elevations: bool) -> i32 {
    if count(points) == 0 || count(points) > MAX_POINTS || ((*w).failed as i32) != 0 {
        return 0;
    }
    let ref_: i32 = begin_entity(w, c"IFCPROPERTYLISTVALUE".as_ptr().cast_mut());
    fprintf(
        (*w).file,
        c"'%s','Plan coordinates in project length units',("
            .as_ptr()
            .cast_mut(),
        key,
    );
    {
        let mut i: i32 = 0;
        while i < count(points) {
            {
                let item: *mut Json = at(points, i);
                let q: V = if (elevations as i32) != 0 {
                    pt(item, c"p".as_ptr().cast_mut())
                } else {
                    xy(item)
                };
                fprintf(
                    (*w).file,
                    c"%sIFCLENGTHMEASURE(%.10f),IFCLENGTHMEASURE(%.10f)"
                        .as_ptr()
                        .cast_mut(),
                    if i != 0 {
                        c",".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    q.x * 0.0254f64,
                    q.y * 0.0254f64,
                );
                if elevations {
                    fprintf(
                        (*w).file,
                        c",IFCLENGTHMEASURE(%.10f)".as_ptr().cast_mut(),
                        num(item, c"z".as_ptr().cast_mut()) * 0.0254f64,
                    );
                }
            }
            i += 1;
        }
    }
    fputs(c"),$);\n".as_ptr().cast_mut(), (*w).file);
    return ref_;
}

unsafe fn write_design(w: *mut Writer, target: i32, o: *mut Json, mut spec: Design) {
    if o.is_null() || target == 0 || ((*w).failed as i32) != 0 {
        return;
    }
    let mut items: [i32; 64] = [0; 64];
    let mut n: i32 = 0;
    let mut key: [i8; 64] = [0; 64];
    let mut kind: i8 = 0;
    'cycle1: while (n < ((size_of::<[i32; 64]>() / size_of::<i32>()) as i32) - 2
        && ({
            let value = design_field(&raw mut spec.fields, &raw mut key as *mut i8);
            kind = value;
            value
        } as i32)
            != 0)
    {
        if strcmp(spec.name, paving_design.name) == 0
            && strcmp(&raw mut key as *mut i8, c"material".as_ptr().cast_mut()) == 0
        {
            (*(&raw mut items as *mut i32).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = value_property(
                w,
                &raw mut key as *mut i8,
                c"IFCLABEL".as_ptr().cast_mut(),
                site_surface(plan(), o),
            );
            {
                continue 'cycle1;
            }
        }
        let x: *mut Json = property(o, &raw mut key as *mut i8);
        if x.is_null() {
            {
                continue 'cycle1;
            }
        }
        if (kind as i32) == 115 && (*str(x) as i32) != 0 {
            (*(&raw mut items as *mut i32).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = value_property(
                w,
                &raw mut key as *mut i8,
                c"IFCLABEL".as_ptr().cast_mut(),
                str(x),
            );
        } else if (kind as i32) == 98 && (*x).kind == J_BOOL {
            (*(&raw mut items as *mut i32).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = entity!(
                w,
                c"IFCPROPERTYSINGLEVALUE".as_ptr().cast_mut(),
                c"'%s',$,IFCBOOLEAN(.%c.),$".as_ptr().cast_mut(),
                ((&raw mut key) as *mut i8),
                (if ((*x).number != 0.0) { 84 } else { 70 })
            );
        } else if (((kind as i32) == 100 || (kind as i32) == 114)
            && (*x).kind == NUMBER
            && fpclassify(2, 1, -1i32, -2i32, 0, (*x).number as f64) <= 0)
        {
            (*(&raw mut items as *mut i32).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = entity!(
                w,
                c"IFCPROPERTYSINGLEVALUE".as_ptr().cast_mut(),
                c"'%s',$,%s(%.12f),$".as_ptr().cast_mut(),
                ((&raw mut key) as *mut i8),
                (if ((kind as i32) == 100) {
                    c"IFCLENGTHMEASURE".as_ptr().cast_mut()
                } else {
                    c"IFCREAL".as_ptr().cast_mut()
                }),
                ((*x).number
                    * (if ((kind as i32) == 100) {
                        0.0254f64
                    } else {
                        1.0f64
                    }))
            );
        }
    }
    if strcmp(spec.name, terrain_design.name) == 0 {
        let border: i32 = control_points(
            w,
            c"Perimeter".as_ptr().cast_mut(),
            get(o, c"perimeter".as_ptr().cast_mut()),
            false,
        );
        let samples: i32 = control_points(
            w,
            c"Survey".as_ptr().cast_mut(),
            get(o, c"points".as_ptr().cast_mut()),
            true,
        );
        if border != 0 {
            (*(&raw mut items as *mut i32).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = border;
        }
        if samples != 0 {
            (*(&raw mut items as *mut i32).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = samples;
        }
    } else if strcmp(spec.name, fence_design.name) == 0
        || strcmp(spec.name, paving_design.name) == 0
    {
        let path: i32 = control_points(
            w,
            c"Path".as_ptr().cast_mut(),
            get(o, c"pts".as_ptr().cast_mut()),
            false,
        );
        if path != 0 {
            (*(&raw mut items as *mut i32).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = path;
        }
    }
    if n != 0 {
        properties(
            w,
            target,
            spec.name,
            Refs {
                items: &raw mut items as *mut i32,
                n: n,
            },
        );
    }
}

unsafe fn external_property(w: *mut Writer, object: i32, name: *mut i8, type_: *mut i8, ext: bool) {
    let mut props: [i32; 2] = [0; 2];
    let mut n: i32 = 0;
    if !type_.is_null() && (*type_ as i32) != 0 {
        (*(&raw mut props as *mut i32).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = value_property(
            w,
            c"Reference".as_ptr().cast_mut(),
            c"IFCIDENTIFIER".as_ptr().cast_mut(),
            type_,
        );
    }
    (*(&raw mut props as *mut i32).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = entity!(
        w,
        c"IFCPROPERTYSINGLEVALUE".as_ptr().cast_mut(),
        c"'IsExternal',$,IFCBOOLEAN(.%c.),$".as_ptr().cast_mut(),
        (if ((ext as i32) != 0) { 84 } else { 70 })
    );
    properties(
        w,
        object,
        name,
        Refs {
            items: &raw mut props as *mut i32,
            n: n,
        },
    );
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
        material_def(app.lib, plan(), key),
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
    let mut layers: Refs = zeroed::<Refs>();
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
                append_ref(&raw mut layers, ref_);
            }
            i += 1;
        }
    }
    let set: i32 = begin_entity(w, c"IFCMATERIALLAYERSET".as_ptr().cast_mut());
    write_refs((*w).file, layers);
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
    free(layers.items as *mut c_void);
    return set;
}

unsafe fn wall_assembly(w: *mut Writer, ref_: i32, wall: *mut Json, mut type_: *mut Json) {
    let mut width: f64 = type_width(type_);
    if width <= 0.0f64 {
        width = num(wall, c"thickness".as_ptr().cast_mut());
        type_ = null_mut::<Json>();
    }
    let mut i: i32 = 0;
    'cycle1: while i < (*w).nsets {
        if ((*(*w).sets.offset(i as isize)).type_ == type_
            && fabs((*(*w).sets.offset(i as isize)).thickness - width) < 1e-07f64)
        {
            break 'cycle1;
        }
        i += 1;
    }
    if i == (*w).nsets {
        if i >= MAX_PRODUCTS {
            (*w).failed = true;
            return;
        }
        if (i % 32) == 0 {
            (*w).sets = (resize(
                (*w).sets as *mut c_void,
                (((i as usize) + 32usize) * size_of::<Assembly>()),
            ) as *mut Assembly);
        }
        (*(*w).sets.offset(i as isize)) = Assembly {
            type_: type_,
            set: layer_set(w, type_, width),
            thickness: width,
            ..zeroed()
        };
        (*w).nsets += 1;
    }
    append_ref(
        (&raw mut (*(*w).sets.offset(i as isize)).walls as *mut Refs).offset(
            ((!type_.is_null() && (flag(wall, c"reverseLayers".as_ptr().cast_mut()) as i32) != 0)
                as i32) as isize,
        ),
        ref_,
    );
}

unsafe fn export_assemblies(w: *mut Writer) {
    {
        let mut i: i32 = 0;
        while i < (*w).nsets {
            {
                let a: *mut Assembly = (*w).sets.offset(i as isize);
                {
                    let mut side: i32 = 0;
                    'cycle2: while side < 2 {
                        {
                            let walls: Refs =
                                *(&raw mut (*a).walls as *mut Refs).offset(side as isize);
                            if walls.n == 0 {
                                {
                                    side += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !(*w).failed {
                                let usage: i32 = entity!(
                                    w,
                                    c"IFCMATERIALLAYERSETUSAGE".as_ptr().cast_mut(),
                                    c"#%d,.AXIS2.,.%s.,%.10f,$".as_ptr().cast_mut(),
                                    (*a).set,
                                    (if (side != 0) {
                                        c"NEGATIVE".as_ptr().cast_mut()
                                    } else {
                                        c"POSITIVE".as_ptr().cast_mut()
                                    }),
                                    (((if (side != 0) { 0.5f64 } else { (-0.5f64) }) * 0.0254f64)
                                        * (*a).thickness)
                                );
                                let mut key: [i8; 256] = [0; 256];
                                snprintf(
                                    &raw mut key as *mut i8,
                                    size_of::<[i8; 256]>(),
                                    c"%s/%d/%.6f".as_ptr().cast_mut(),
                                    id((*a).type_),
                                    side,
                                    (*a).thickness,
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
                            free(walls.items as *mut c_void);
                        }
                        side += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free((*w).sets as *mut c_void);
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
            find_id(get(((app).lib).data, c"styles".as_ptr().cast_mut()), style),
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
    parts: *mut Refs,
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
        write_design(w, opening, o, opening_design);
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
        find_id(get(app.lib.data, c"styles".as_ptr().cast_mut()), style),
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
    write_design(w, fill, o, opening_design);
    relate(
        w,
        c"IFCRELFILLSELEMENT".as_ptr().cast_mut(),
        id(o),
        opening,
        fill,
    );
    append_ref(parts, fill);
}

unsafe fn export_walls(w: *mut Writer, parts: *mut Refs, level: *mut Json, rooms: *mut Faces) {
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
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                outline(walls, obj, &raw mut q as *mut V);
                {
                    let mut j: i32 = 0;
                    while j < 4 {
                        {
                            let d: V = sub(*(&raw mut q as *mut V).offset(j as isize), a);
                            (*(&raw mut q as *mut V).offset(j as isize)) =
                                v(dot(d, u), cross(u, d));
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
                                            let at0: i32 =
                                                *(&raw mut adjacent as *mut i32).offset(k as isize);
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
                    get(app.lib.data, c"wallKinds".as_ptr().cast_mut()),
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
                    let mut curve: i32 = line(w, &raw mut ends as *mut V, 2, false);
                    let axis: i32 = representation(
                        w,
                        (*w).axis_ctx,
                        c"Axis".as_ptr().cast_mut(),
                        c"Curve2D".as_ptr().cast_mut(),
                        Refs {
                            items: &raw mut curve,
                            n: 1,
                        },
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
                        &raw mut q as *mut V,
                        4,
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
                append_ref(parts, ref_);
                write_design(w, ref_, obj, wall_design);
                if deck {
                    write_design(w, ref_, obj, deck_edge_design);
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
    write_refs(
        (*w).file,
        Refs {
            items: &raw mut list as *mut i32,
            n: ((size_of::<[i32; 6]>() / size_of::<i32>()) as i32),
        },
    );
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

unsafe fn export_rooms(w: *mut Writer, parts: *mut Refs, l: *mut Json, rooms: *mut Faces) {
    let mut spaces: Refs = zeroed::<Refs>();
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
                let name: *mut i8 = room_name(app.lib, plan(), (*r).tag);
                let kind: *mut i8 = room_kind(app.lib, plan(), (*r).tag);
                let ring: *mut V =
                    (resize(null_mut::<c_void>(), (size_of::<V>() * ((*r).n as usize))) as *mut V);
                let mut height: f64 = 10000000000.0f64;
                let mut perimeter: f64 = 0.0f64;
                {
                    let mut j: i32 = 0;
                    while j < (*r).n {
                        {
                            let edge: i32 = *(*r).edges.offset(j as isize);
                            let e: Stretch = *(*rooms).edge.offset((edge / 2) as isize);
                            (*ring.offset(j as isize)) = if (edge & 1) != 0 { e.b } else { e.a };
                            let wall: *mut Json = e.wall;
                            let start: V = pt(wall, c"a".as_ptr().cast_mut());
                            let a: f64 = wall_top(wall, dist(e.a, start));
                            let b: f64 = wall_top(wall, dist(e.b, start));
                            if a > 0.0f64 && b > 0.0f64 {
                                height = fmin(height, fmin(a, b));
                            }
                            perimeter += dist(
                                *(*r).p.offset(j as isize),
                                *(*r).p.offset(((j + 1) % (*r).n) as isize),
                            );
                        }
                        j += 1;
                    }
                }
                let platform: bool = is_platform(plan(), (*r).tag);
                let gross: f64 = fabs(ring_area(ring, (*r).n));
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
                        prism(w, ring, (*r).n, depth, 0.0f64, IS_FLOOR),
                        null_mut::<i8>(),
                    );
                    fputs(c",.FLOOR.);\n".as_ptr().cast_mut(), (*w).file);
                    append_ref(parts, ref_);
                }
                free(ring as *mut c_void);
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
                    prism(w, (*r).p, (*r).n, height, 0.0f64, IS_ROOM),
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
                append_ref(&raw mut spaces, space0);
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
    group(w, (*w).storey, &raw mut spaces, false);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Rim {
    pub top: *mut i32,
    pub bottom: *mut i32,
    pub n: i32,
}
unsafe fn boundary(w: *mut Writer, pts: *mut i32, n: i32, inner: bool) -> i32 {
    let loop_: i32 = reference_list(
        w,
        c"IFCPOLYLOOP".as_ptr().cast_mut(),
        Refs { items: pts, n: n },
    );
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

unsafe fn reverse_ids(list: *mut i32, n: i32) {
    {
        let mut i: i32 = 1;
        while i < (n + 1) / 2 {
            {
                let tmp: i32 = *list.offset(i as isize);
                (*list.offset(i as isize)) = *list.offset((n - i) as isize);
                (*list.offset((n - i) as isize)) = tmp;
            }
            i += 1;
        }
    }
}

unsafe fn prism_brep(
    w: *mut Writer,
    q: *mut V,
    n: i32,
    top: *mut f64,
    depth: f64,
    roof: *mut Json,
    base: f64,
    kind: i32,
) -> i32 {
    let holes: *mut Json = if !roof.is_null() {
        roof_openings(roof)
    } else {
        null_mut::<Json>()
    };
    if (q.is_null()
        || (roof.is_null() && top.is_null())
        || n < 3
        || n > MAX_POINTS
        || depth <= 0.0f64
        || fabs(ring_area(q, n)) < 1e-08f64
        || ((*w).failed as i32) != 0)
    {
        return 0;
    }
    if count(holes) > 256 {
        (*w).failed = true;
        return 0;
    }
    let rims: *mut Rim = (resize(
        null_mut::<c_void>(),
        (((count(holes) as usize) + 1usize) * size_of::<Rim>()),
    ) as *mut Rim);
    let mut upper: Refs = zeroed::<Refs>();
    let mut lower: Refs = zeroed::<Refs>();
    let mut faces: Refs = zeroed::<Refs>();
    let mut nr: i32 = 0;
    {
        let mut h: i32 = -1i32;
        'cycle1: while h < count(holes) && !(*w).failed {
            {
                let pts: *mut Json = at(holes, h);
                let size: i32 = if h < 0 { n } else { count(pts) };
                if size < 3 || size > MAX_POINTS {
                    {
                        h += 1;
                        continue 'cycle1;
                    }
                }
                let poly: *mut V = ((if h < 0 {
                    (q as *mut c_void)
                } else {
                    resize(null_mut::<c_void>(), ((size as usize) * size_of::<V>()))
                }) as *mut V);
                if h >= 0 {
                    {
                        let mut i: i32 = 0;
                        while i < count(pts) {
                            (*poly.offset(i as isize)) = xy(at(pts, i));
                            i += 1;
                        }
                    }
                }
                let area: f64 = ring_area(poly, size);
                let ids: *mut i32 = (resize(
                    null_mut::<c_void>(),
                    ((size as usize) * 2usize * size_of::<i32>()),
                ) as *mut i32);
                let mut r: Rim = Rim {
                    top: ids,
                    bottom: ids.offset(size as isize),
                    n: 0,
                };
                let mut last: V = zeroed::<V>();
                {
                    let mut k: i32 = 0;
                    'cycle3: while k < size {
                        {
                            let i: i32 =
                                (if (((area > 0.0f64) as i32) == ((h < 0) as i32) && k != 0) {
                                    (size - k)
                                } else {
                                    k
                                });
                            let p: V = *poly.offset(i as isize);
                            if k != 0
                                && (dist(p, last) < 1e-05f64
                                    || dist(*poly.offset(0isize), p) < 1e-05f64)
                            {
                                {
                                    k += 1;
                                    continue 'cycle3;
                                }
                            }
                            last = p;
                            let z: f64 = if !roof.is_null() {
                                (roof_z(roof, p) - base)
                            } else {
                                (*top.offset(i as isize))
                            };
                            (*r.top.offset(r.n as isize)) = shell_point(w, p, z);
                            (*r.bottom.offset({
                                let place = &raw mut r.n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = shell_point(w, p, z - depth);
                        }
                        k += 1;
                    }
                }
                if h >= 0 {
                    free(poly as *mut c_void);
                }
                if r.n < 3 || fabs(area) < 1e-08f64 {
                    free(ids as *mut c_void);
                    if h < 0 {
                        break 'cycle1;
                    }
                    {
                        h += 1;
                        continue 'cycle1;
                    }
                }
                (*rims.offset({
                    let place = &raw mut nr;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = r;
                append_ref(&raw mut upper, boundary(w, r.top, r.n, h >= 0));
                reverse_ids(r.bottom, r.n);
                append_ref(&raw mut lower, boundary(w, r.bottom, r.n, h >= 0));
                reverse_ids(r.bottom, r.n);
            }
            h += 1;
        }
    }
    if nr != 0 {
        append_ref(
            &raw mut faces,
            reference_list(w, c"IFCFACE".as_ptr().cast_mut(), upper),
        );
        append_ref(
            &raw mut faces,
            reference_list(w, c"IFCFACE".as_ptr().cast_mut(), lower),
        );
    }
    free(upper.items as *mut c_void);
    free(lower.items as *mut c_void);
    {
        let mut j: i32 = 0;
        while j < nr {
            {
                let r: Rim = *rims.offset(j as isize);
                {
                    let mut i: i32 = 0;
                    while i < r.n && !(*w).failed {
                        {
                            let k: i32 = (i + 1) % r.n;
                            let mut side: [i32; 4] = [
                                *r.bottom.offset(i as isize),
                                *r.bottom.offset(k as isize),
                                *r.top.offset(k as isize),
                                *r.top.offset(i as isize),
                            ];
                            let mut border: i32 = boundary(w, &raw mut side as *mut i32, 4, false);
                            append_ref(
                                &raw mut faces,
                                reference_list(
                                    w,
                                    c"IFCFACE".as_ptr().cast_mut(),
                                    Refs {
                                        items: &raw mut border,
                                        n: 1,
                                    },
                                ),
                            );
                        }
                        i += 1;
                    }
                }
                free(r.top as *mut c_void);
            }
            j += 1;
        }
    }
    free(rims as *mut c_void);
    if nr == 0 || ((*w).failed as i32) != 0 {
        free(faces.items as *mut c_void);
        return 0;
    }
    let shell: i32 = reference_list(w, c"IFCCLOSEDSHELL".as_ptr().cast_mut(), faces);
    free(faces.items as *mut c_void);
    let item: i32 = entity!(
        w,
        c"IFCFACETEDBREP".as_ptr().cast_mut(),
        c"#%d".as_ptr().cast_mut(),
        shell
    );
    style_item(w, item, kind);
    return item;
}

unsafe fn export_roofs(w: *mut Writer, parts: *mut Refs, l: *mut Json) {
    if !include_part(w, c"roofs".as_ptr().cast_mut()) {
        return;
    }
    let roofs: *mut Json = get(plan(), c"roofPlanes".as_ptr().cast_mut());
    let mut slabs: Refs = zeroed::<Refs>();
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
                let q: *mut V = (resize(
                    null_mut::<c_void>(),
                    ((count(ring) as usize) * size_of::<V>()),
                ) as *mut V);
                {
                    let mut j: i32 = 0;
                    while j < count(ring) {
                        (*q.offset(j as isize)) = xy(at(ring, j));
                        j += 1;
                    }
                }
                let mut brep: i32 = prism_brep(
                    w,
                    q,
                    count(ring),
                    null_mut::<f64>(),
                    fmax(0.1f64, number(o, c"thickness".as_ptr().cast_mut(), 8.0f64)),
                    o,
                    num(l, c"elevation".as_ptr().cast_mut()),
                    IS_ROOF,
                );
                free(q as *mut c_void);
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
                    slabs.n + 1,
                );
                let slab: i32 = product(
                    w,
                    c"IFCSLAB".as_ptr().cast_mut(),
                    id(o),
                    text(o, c"ifcGuid".as_ptr().cast_mut()),
                    &raw mut label0 as *mut i8,
                    null_mut::<i8>(),
                    pl,
                    body_items(
                        w,
                        Refs {
                            items: &raw mut brep,
                            n: 1,
                        },
                        c"Brep".as_ptr().cast_mut(),
                    ),
                    id(o),
                );
                fputs(c",.ROOF.);\n".as_ptr().cast_mut(), (*w).file);
                write_design(w, slab, o, plane_design);
                append_ref(&raw mut slabs, slab);
                (*w).roofs += 1;
            }
            i += 1;
        }
    }
    if slabs.n != 0 {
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
        group(w, ref_, &raw mut slabs, false);
        append_ref(parts, ref_);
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
    let mut q: [V; 4] = [
        add(a, offset),
        add(b, offset),
        sub(b, offset),
        sub(a, offset),
    ];
    let mut z: [f64; 4] = [za + height, zb + height, zb + height, za + height];
    return prism_brep(
        w,
        &raw mut q as *mut V,
        4,
        &raw mut z as *mut f64,
        height,
        null_mut::<Json>(),
        0.0f64,
        style0,
    );
}

unsafe fn export_rail(
    w: *mut Writer,
    parts: *mut Refs,
    owner: *mut Json,
    rails: RailList,
    base: f64,
    deck: bool,
) {
    let mut items: Refs = zeroed::<Refs>();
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
                    append_ref(&raw mut items, solid0);
                }
                if items.n == 0 || (!deck && !r.end && i + 1 < rails.n) {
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
                    body_items(w, items, c"Brep".as_ptr().cast_mut()),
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
                append_ref(parts, ref_);
                items.n = 0;
                (*w).railings += 1;
            }
            i += 1;
        }
    }
    free(items.items as *mut c_void);
}

#[repr(C)]
#[derive(Copy, Clone)]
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
unsafe fn close_flight(s: *mut StairParts) {
    if (*s).flight.n == 0 {
        return;
    }
    let w: *mut Writer = (*s).w;
    let ramp: bool = is(
        (*s).o,
        c"type".as_ptr().cast_mut(),
        c"ramp".as_ptr().cast_mut(),
    );
    let mut key: [i8; 384] = [0; 384];
    let mut name: [i8; 64] = [0; 64];
    format_utf8!(
        ((&raw mut key) as *mut i8),
        size_of::<[i8; 384]>(),
        c"%.320s/flight/%d".as_ptr().cast_mut(),
        id((*s).o),
        {
            let place = (&raw mut (*s).flights);
            *place += 1;
            *place
        }
    );
    snprintf(
        &raw mut name as *mut i8,
        size_of::<[i8; 64]>(),
        c"Flight %d".as_ptr().cast_mut(),
        (*s).flights,
    );
    let pl: i32 = local(w, (*w).floor, v(0.0f64, 0.0f64), 0.0f64, v(1.0f64, 0.0f64));
    let shape0: i32 = body_items(w, (*s).flight, c"Brep".as_ptr().cast_mut());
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
            (*s).o,
            c"type".as_ptr().cast_mut(),
            c"spiral".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"SPIRAL".as_ptr().cast_mut()
        } else {
            (if (is(
                (*s).o,
                c"type".as_ptr().cast_mut(),
                c"curved".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"CURVED".as_ptr().cast_mut()
            } else {
                (if (is(
                    (*s).o,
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
            (*s).flight.n + 1,
            (*s).flight.n,
            fmax(0.01f64, (*s).step) * 0.0254f64,
            fmax(0.01f64, (*s).length) * 0.0254f64,
            type_,
        );
    }
    append_ref(&raw mut (*s).parts, ref_);
    (*s).flight.n = 0;
}

unsafe extern "C" fn stair_part(ctx: *mut c_void, t: *mut Tread) {
    let s: *mut StairParts = ctx as *mut StairParts;
    let w: *mut Writer = (*s).w;
    if ((*t).count < 3 || (*t).count > MAX_POINTS || ((*w).failed as i32) != 0) {
        return;
    }
    let top: *mut f64 = (resize(
        null_mut::<c_void>(),
        (((*t).count as usize) * size_of::<f64>()),
    ) as *mut f64);
    let thick: f64 = number((*s).o, c"treadThickness".as_ptr().cast_mut(), 1.0f64);
    let depth: f64 = if ((*t).ramp as i32) != 0 {
        6.0f64
    } else {
        (if ((*t).landing as i32) != 0 {
            fmax(6.75f64, thick)
        } else {
            (if (flag((*s).o, c"openRisers".as_ptr().cast_mut()) as i32) != 0 {
                thick
            } else {
                fmax((*t).step, thick)
            })
        })
    };
    {
        let mut i: i32 = 0;
        while i < (*t).count {
            (*top.offset(i as isize)) = ((*t).top
                - (*s).base
                - (if (((*t).ramp as i32) != 0 && i < 2) {
                    (*t).step
                } else {
                    0.0f64
                }));
            i += 1;
        }
    }
    let mut item: i32 = prism_brep(
        w,
        (*t).points,
        (*t).count,
        top,
        depth,
        null_mut::<Json>(),
        0.0f64,
        IS_STAIR,
    );
    free(top as *mut c_void);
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
            id((*s).o),
            {
                let place = (&raw mut (*s).landings);
                *place += 1;
                *place
            }
        );
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 64]>(),
            c"Landing %d".as_ptr().cast_mut(),
            (*s).landings,
        );
        let slab: i32 = product(
            w,
            c"IFCSLAB".as_ptr().cast_mut(),
            &raw mut key as *mut i8,
            null_mut::<i8>(),
            &raw mut name as *mut i8,
            null_mut::<i8>(),
            pl,
            body_items(
                w,
                Refs {
                    items: &raw mut item,
                    n: 1,
                },
                c"Brep".as_ptr().cast_mut(),
            ),
            null_mut::<i8>(),
        );
        fputs(c",.LANDING.);\n".as_ptr().cast_mut(), (*w).file);
        append_ref(&raw mut (*s).parts, slab);
    } else {
        (*s).step = (*t).step;
        (*s).length = (*t).end - (*t).start;
        append_ref(&raw mut (*s).flight, item);
    }
}

unsafe fn finish_stair(w: *mut Writer, parts: *mut Refs, s: *mut StairParts) {
    close_flight(s);
    free((*s).flight.items as *mut c_void);
    if (*s).parts.n == 0 {
        return;
    }
    if (is(
        (*s).o,
        c"type".as_ptr().cast_mut(),
        c"landing".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && (*s).parts.n == 1
    {
        write_design(w, *(*s).parts.items.offset(0isize), (*s).o, stair_design);
        append_ref(parts, *(*s).parts.items.offset(0isize));
        free((*s).parts.items as *mut c_void);
    } else {
        #[repr(C)]
        #[derive(Copy, Clone)]
        struct IfcRecord1221 {
            pub type_: *mut i8,
            pub label: *mut i8,
            pub kind: *mut i8,
        }
        static mut stairs: [IfcRecord1221; 8] = unsafe {
            [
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
            ]
        };
        let ramp: bool = is(
            (*s).o,
            c"type".as_ptr().cast_mut(),
            c"ramp".as_ptr().cast_mut(),
        );
        let mut k: i32 = 0;
        {
            let mut i: i32 = 1;
            while (i < ((size_of::<[IfcRecord1221; 8]>() / size_of::<IfcRecord1221>()) as i32)) {
                if is(
                    (*s).o,
                    c"type".as_ptr().cast_mut(),
                    (*(&raw mut stairs as *mut IfcRecord1221).offset(i as isize)).type_,
                ) {
                    k = i;
                }
                i += 1;
            }
        }
        let label0: *mut i8 = if ((*s).deck as i32) != 0 {
            c"Deck Steps".as_ptr().cast_mut()
        } else {
            (*(&raw mut stairs as *mut IfcRecord1221).offset(k as isize)).label
        };
        let pl: i32 = local(w, (*w).floor, v(0.0f64, 0.0f64), 0.0f64, v(1.0f64, 0.0f64));
        let whole: i32 = product(
            w,
            if (ramp as i32) != 0 {
                c"IFCRAMP".as_ptr().cast_mut()
            } else {
                c"IFCSTAIR".as_ptr().cast_mut()
            },
            id((*s).o),
            (if ((*s).deck as i32) != 0 {
                null_mut::<i8>()
            } else {
                text((*s).o, c"ifcGuid".as_ptr().cast_mut())
            }),
            label0,
            text((*s).o, c"type".as_ptr().cast_mut()),
            pl,
            0,
            id((*s).o),
        );
        fprintf(
            (*w).file,
            c",.%s.);\n".as_ptr().cast_mut(),
            (*(&raw mut stairs as *mut IfcRecord1221).offset(k as isize)).kind,
        );
        if !(*s).deck {
            write_design(w, whole, (*s).o, stair_design);
        }
        group(w, whole, &raw mut (*s).parts, false);
        append_ref(parts, whole);
    }
    (*w).stairs += 1;
}

unsafe fn export_stairs(w: *mut Writer, parts: *mut Refs, l: *mut Json) {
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
                    ..zeroed()
                };
                stair_layout(
                    plan(),
                    o,
                    stair_part as *mut c_void,
                    &raw mut s as *mut c_void,
                );
                close_flight(&raw mut s);
                if !(*w).failed {
                    let mut rails: RailList = zeroed::<RailList>();
                    stair_rails(plan(), o, &raw mut rails);
                    export_rail(w, &raw mut s.parts, o, rails, s.base, false);
                    free(rails.runs as *mut c_void);
                }
                finish_stair(w, parts, &raw mut s);
            }
            i += 1;
        }
    }
}

unsafe fn export_decks(w: *mut Writer, parts: *mut Refs, l: *mut Json, rooms: *mut Faces) {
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
                        d.outline,
                        d.n,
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
                append_ref(parts, ref_);
                write_design(w, ref_, d.cfg, deck_design);
                export_finish(w, ref_, o, d.surface_slot);
                (*w).decks += 1;
                export_rail(w, parts, o, d.rails, base, true);
                let mut s: StairParts = StairParts {
                    w: w,
                    o: o,
                    base: base,
                    length: 11.0f64,
                    deck: true,
                    ..zeroed()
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
                            if s.flight.n != 0 && fabs((*t).z - previous) < 0.01f64 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let z: f64 = (*t).z - base;
                            let mut heights: [f64; 4] = [z, z, z, z];
                            let q: *mut V = &raw mut (*t).q as *mut V;
                            let mut ring: [V; 4] = [zeroed::<V>(); 4];
                            memcpy(
                                (&raw mut ring as *mut V) as *mut c_void,
                                q as *mut c_void,
                                size_of::<[V; 4]>(),
                            );
                            if ((*t).type_ == DK_STEP
                                && j + 1 < d.used
                                && (*d.parts.offset((j + 1) as isize)).type_ == DK_STEP
                                && fabs((*d.parts.offset((j + 1) as isize)).z - (*t).z) < 0.01f64)
                            {
                                let other: *mut V =
                                    &raw mut (*d.parts.offset((j + 1) as isize)).q as *mut V;
                                let shift: V = sub(*other.offset(0isize), *q.offset(0isize));
                                {
                                    let mut k: i32 = 0;
                                    while k < 4 {
                                        if dot(
                                            sub(
                                                *q.offset(k as isize),
                                                mul(
                                                    add(*q.offset(0isize), *q.offset(2isize)),
                                                    0.5f64,
                                                ),
                                            ),
                                            shift,
                                        ) > 0.0f64
                                        {
                                            (*(&raw mut ring as *mut V).offset(k as isize)) =
                                                *other.offset(k as isize);
                                        }
                                        k += 1;
                                    }
                                }
                            }
                            let item: i32 = prism_brep(
                                w,
                                &raw mut ring as *mut V,
                                4,
                                &raw mut heights as *mut f64,
                                1.0f64,
                                null_mut::<Json>(),
                                0.0f64,
                                IS_DECK,
                            );
                            if item != 0 {
                                s.step = fabs((*t).z - previous);
                                previous = (*t).z;
                                append_ref(&raw mut s.flight, item);
                            }
                        }
                        j += 1;
                    }
                }
                finish_stair(w, parts, &raw mut s);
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
    return shape(
        w,
        Refs {
            items: &raw mut item,
            n: 1,
        },
        0.0f64,
    );
}

unsafe fn concrete_body(w: *mut Writer, outer: *mut V, n: i32, holes: Refs, height: f64) -> i32 {
    let ring: i32 = line(w, outer, n, true);
    let mut profile: i32 = 0;
    if holes.n != 0 {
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
        let mut field: i32 = value_property(
            w,
            c"Finish".as_ptr().cast_mut(),
            c"IFCLABEL".as_ptr().cast_mut(),
            mat,
        );
        properties(
            w,
            ref_,
            c"O3HD_Surface".as_ptr().cast_mut(),
            Refs {
                items: &raw mut field,
                n: 1,
            },
        );
    }
}

unsafe fn export_slab(w: *mut Writer, parts: *mut Refs, slab: *mut Json) {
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
    let q: *mut V = (resize(
        null_mut::<c_void>(),
        (((n * 2 + 2048) as usize) * size_of::<V>()),
    ) as *mut V);
    let outer: *mut V = q.offset(n as isize);
    let inner: *mut V = outer.offset(n as isize);
    {
        let mut i: i32 = 0;
        while i < count(outline0) {
            (*q.offset(i as isize)) = xy(at(outline0, i));
            i += 1;
        }
    }
    let mut holes: Refs = zeroed::<Refs>();
    let cuts: *mut Json = slab_cuts(plan(), slab);
    {
        let mut i: i32 = 0;
        while i < count(cuts) {
            {
                let ring: *mut Json = at(cuts, i);
                {
                    let mut j: i32 = 0;
                    while j < count(ring) {
                        (*inner.offset(j as isize)) = xy(at(ring, j));
                        j += 1;
                    }
                }
                append_ref(&raw mut holes, line(w, inner, count(ring), true));
            }
            i += 1;
        }
    }
    drop(cuts);
    let body: i32 = concrete_body(w, q, n, holes, depth);
    free(holes.items as *mut c_void);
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
    append_ref(parts, ref_);
    (*w).slabs += 1;
    export_finish(w, ref_, slab, c"surface".as_ptr().cast_mut());
    write_design(w, ref_, slab, slab_design);
    let width: f64 = num(edge, c"width".as_ptr().cast_mut());
    let extra: f64 = num(edge, c"depth".as_ptr().cast_mut()) - depth;
    let offset: f64 = num(edge, c"offset".as_ptr().cast_mut());
    if width > 0.0f64 && extra > 0.001f64 {
        if !offset_ring(q, n, -offset, outer) {
            memcpy(
                outer as *mut c_void,
                q as *mut c_void,
                ((n as usize) * size_of::<V>()),
            );
        }
        let mut cut: i32 = if (offset_ring(q, n, width - offset, inner) as i32) != 0 {
            line(w, inner, n, true)
        } else {
            0
        };
        let footing: i32 = concrete_body(
            w,
            outer,
            n,
            Refs {
                items: &raw mut cut,
                n: if cut != 0 { 1 } else { 0 },
            },
            extra,
        );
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
        let mut elements: Refs = zeroed::<Refs>();
        append_ref(&raw mut elements, item);
        group(w, ref_, &raw mut elements, false);
    }
    free(q as *mut c_void);
}

unsafe fn export_foundations(w: *mut Writer, parts: *mut Refs, l: *mut Json) {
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
                append_ref(parts, ref_);
                (*w).piers += 1;
                export_finish(w, ref_, o, c"body".as_ptr().cast_mut());
            }
            i += 1;
        }
    }
}

unsafe fn export_parts(w: *mut Writer, parts: *mut Refs, l: *mut Json) {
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
                append_ref(parts, ref_);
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
                let def: *mut Json = definition(app.lib, o);
                let category: *mut i8 = text(def, c"category".as_ptr().cast_mut());
                let name: *mut i8 = if (*text(o, c"label".as_ptr().cast_mut()) as i32) != 0 {
                    text(o, c"label".as_ptr().cast_mut())
                } else {
                    text(def, c"name".as_ptr().cast_mut())
                };
                let cls: *mut ObjectClass = object_class(
                    category,
                    if (*text(def, c"name".as_ptr().cast_mut()) as i32) != 0 {
                        text(def, c"name".as_ptr().cast_mut())
                    } else {
                        name
                    },
                );
                if strcmp((*cls).entity, c"IFCGEOGRAPHICELEMENT".as_ptr().cast_mut()) == 0 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let kind: i32 =
                    if strncmp((*cls).entity, c"IFCFURN".as_ptr().cast_mut(), 7usize) == 0 {
                        IS_OBJECT
                    } else {
                        (if strcmp((*cls).entity, c"IFCSANITARYTERMINAL".as_ptr().cast_mut()) == 0
                            || strcmp((*cls).entity, c"IFCLIGHTFIXTURE".as_ptr().cast_mut()) == 0
                        {
                            IS_FIXTURE
                        } else {
                            IS_EQUIPMENT
                        })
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
                    (*cls).entity,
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
                if !(*cls).kind.is_null() {
                    fprintf((*w).file, c",.%s.".as_ptr().cast_mut(), (*cls).kind);
                }
                fputs(c");\n".as_ptr().cast_mut(), (*w).file);
                append_ref(parts, ref_);
                (*w).objects += 1;
            }
            i += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Tessellation {
    pub points: *mut V3,
    pub indices: *mut i32,
    pub n: i32,
    pub faces: i32,
    pub limit: i32,
}
unsafe fn tessellation(n: i32, faces: i32) -> Tessellation {
    return Tessellation {
        points: (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V3>())) as *mut V3),
        indices: (resize(
            null_mut::<c_void>(),
            ((faces as usize) * 3usize * size_of::<i32>()),
        ) as *mut i32),
        limit: faces,
        ..zeroed()
    };
}

unsafe fn tess_face(t: *mut Tessellation, a: i32, b: i32, c: i32) {
    if (*t).faces >= (*t).limit {
        return;
    }
    let tri: *mut i32 = (*t).indices.offset(
        (3 * {
            let place = &raw mut (*t).faces;
            let old = *place;
            *place += 1;
            old
        }) as isize,
    );
    (*tri.offset(0isize)) = a + 1;
    (*tri.offset(1isize)) = b + 1;
    (*tri.offset(2isize)) = c + 1;
}

unsafe fn faceset(w: *mut Writer, t: Tessellation, closed: bool, kind: i32) -> i32 {
    let mut item: i32 = 0;
    if _ftelli64((*w).file) > ((32u32 * 1024u32 * 1024u32) as i64) {
        (*w).failed = true;
    }
    if t.faces != 0 && !(*w).failed {
        let f: *mut c_void = (*w).file;
        let vertex: i32 = begin_entity(w, c"IFCCARTESIANPOINTLIST3D".as_ptr().cast_mut());
        fputc(40, f);
        {
            let mut i: i32 = 0;
            while i < t.n {
                {
                    let p: V3 = *t.points.offset(i as isize);
                    fprintf(
                        f,
                        c"%s(%.10f,%.10f,%.10f)".as_ptr().cast_mut(),
                        if i != 0 {
                            c",".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        p.x * 0.0254f64,
                        p.y * 0.0254f64,
                        p.z * 0.0254f64,
                    );
                }
                i += 1;
            }
        }
        fputs(c"));\n".as_ptr().cast_mut(), f);
        item = begin_entity(w, c"IFCTRIANGULATEDFACESET".as_ptr().cast_mut());
        fprintf(
            f,
            c"#%d,$,.%c.,(".as_ptr().cast_mut(),
            vertex,
            if (closed as i32) != 0 { 84 } else { 70 },
        );
        {
            let mut i: i32 = 0;
            while i < t.faces {
                {
                    let tri: *mut i32 = t.indices.offset((3 * i) as isize);
                    fprintf(
                        f,
                        c"%s(%d,%d,%d)".as_ptr().cast_mut(),
                        if i != 0 {
                            c",".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        *tri.offset(0isize),
                        *tri.offset(1isize),
                        *tri.offset(2isize),
                    );
                }
                i += 1;
            }
        }
        fputs(c"),$);\n".as_ptr().cast_mut(), f);
        style_item(w, item, kind);
    }
    free(t.points as *mut c_void);
    free(t.indices as *mut c_void);
    return item;
}

unsafe fn ground_mesh(w: *mut Writer, field: *mut TerrainField) -> i32 {
    if field.is_null() || count((*field).perimeter) < 3 || !(*field).box_.valid {
        return 0;
    }
    let size: V = sub((*field).box_.hi, (*field).box_.lo);
    let cell: f64 = fmax(24.0f64, fmax(size.x, size.y) / 72.0f64);
    let nx: i32 = clamp(ceil(size.x / cell), 1.0f64, 72.0f64) as i32;
    let ny: i32 = clamp(ceil(size.y / cell), 1.0f64, 72.0f64) as i32;
    let n: i32 = (nx + 1) * (ny + 1);
    let mut t: Tessellation = tessellation(n, nx * ny * 2);
    let vertex: *mut i32 =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<i32>())) as *mut i32);
    {
        let mut i: i32 = 0;
        while i < n {
            (*vertex.offset(i as isize)) = -1i32;
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while j < ny {
            {
                let mut i: i32 = 0;
                while i < nx {
                    {
                        let a: i32 = j * (nx + 1) + i;
                        let mut grid: [[i32; 3]; 2] =
                            [[a, a + nx + 2, a + 1], [a, a + nx + 1, a + nx + 2]];
                        {
                            let mut k: i32 = 0;
                            'cycle4: while k < 2 {
                                {
                                    let mut q: [V; 3] = [zeroed::<V>(); 3];
                                    let mut mid: V = zeroed::<V>();
                                    {
                                        let mut b: i32 = 0;
                                        while b < 3 {
                                            {
                                                let index: i32 = *((&raw mut grid as *mut [i32; 3])
                                                    .offset(k as isize)
                                                    as *mut i32)
                                                    .offset(b as isize);
                                                (*(&raw mut q as *mut V).offset(b as isize)) = add(
                                                    (*field).box_.lo,
                                                    v(
                                                        fmin(
                                                            size.x,
                                                            cell * ((index % (nx + 1)) as f64),
                                                        ),
                                                        fmin(
                                                            size.y,
                                                            cell * ((index / (nx + 1)) as f64),
                                                        ),
                                                    ),
                                                );
                                                mid = add(
                                                    mid,
                                                    *(&raw mut q as *mut V).offset(b as isize),
                                                );
                                            }
                                            b += 1;
                                        }
                                    }
                                    if !terrain_inside(field, mul(mid, 1.0f64 / 3.0f64)) {
                                        {
                                            k += 1;
                                            continue 'cycle4;
                                        }
                                    }
                                    {
                                        let mut b: i32 = 0;
                                        while b < 3 {
                                            {
                                                let index: i32 = *((&raw mut grid as *mut [i32; 3])
                                                    .offset(k as isize)
                                                    as *mut i32)
                                                    .offset(b as isize);
                                                if ((*vertex.offset(index as isize)) < 0) {
                                                    (*vertex.offset(index as isize)) = t.n;
                                                    (*t.points.offset({
                                                        let place = &raw mut t.n;
                                                        let old = *place;
                                                        *place += 1;
                                                        old
                                                    }
                                                        as isize)) = V3 {
                                                        x: (*(&raw mut q as *mut V)
                                                            .offset(b as isize))
                                                        .x,
                                                        y: -(*(&raw mut q as *mut V)
                                                            .offset(b as isize))
                                                        .y,
                                                        z: site_height(
                                                            field,
                                                            *(&raw mut q as *mut V)
                                                                .offset(b as isize),
                                                            0.0f64,
                                                        ),
                                                    };
                                                }
                                            }
                                            b += 1;
                                        }
                                    }
                                    tess_face(
                                        &raw mut t,
                                        *vertex.offset(
                                            *((&raw mut grid as *mut [i32; 3]).offset(k as isize)
                                                as *mut i32)
                                                .offset(0isize)
                                                as isize,
                                        ),
                                        *vertex.offset(
                                            *((&raw mut grid as *mut [i32; 3]).offset(k as isize)
                                                as *mut i32)
                                                .offset(1isize)
                                                as isize,
                                        ),
                                        *vertex.offset(
                                            *((&raw mut grid as *mut [i32; 3]).offset(k as isize)
                                                as *mut i32)
                                                .offset(2isize)
                                                as isize,
                                        ),
                                    );
                                }
                                k += 1;
                            }
                        }
                    }
                    i += 1;
                }
            }
            j += 1;
        }
    }
    free(vertex as *mut c_void);
    return faceset(w, t, false, IS_GROUND);
}

unsafe fn site_shape_ifc(w: *mut Writer, field: *mut TerrainField) -> i32 {
    let mut reps: [i32; 2] = [0; 2];
    let mut n: i32 = 0;
    let mut terrain: i32 = ground_mesh(w, field);
    if terrain != 0 {
        (*(&raw mut reps as *mut i32).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = representation(
            w,
            (*w).body_ctx,
            c"Body".as_ptr().cast_mut(),
            c"Tessellation".as_ptr().cast_mut(),
            Refs {
                items: &raw mut terrain,
                n: 1,
            },
        );
    }
    let lines: *mut Json = get(plan(), c"propertyLines".as_ptr().cast_mut());
    let mut curves: Refs = zeroed::<Refs>();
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
                let q: *mut V = (resize(
                    null_mut::<c_void>(),
                    ((count(pts) as usize) * size_of::<V>()),
                ) as *mut V);
                {
                    let mut j: i32 = 0;
                    while j < count(pts) {
                        (*q.offset(j as isize)) = xy(at(pts, j));
                        j += 1;
                    }
                }
                append_ref(
                    &raw mut curves,
                    line(
                        w,
                        q,
                        count(pts),
                        (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0 && count(pts) >= 3,
                    ),
                );
                free(q as *mut c_void);
            }
            i += 1;
        }
    }
    if curves.n != 0 {
        (*(&raw mut reps as *mut i32).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = representation(
            w,
            (*w).footprint_ctx,
            c"FootPrint".as_ptr().cast_mut(),
            c"Curve2D".as_ptr().cast_mut(),
            curves,
        );
        free(curves.items as *mut c_void);
    }
    if n == 0 {
        return 0;
    }
    let shape0: i32 = begin_entity(w, c"IFCPRODUCTDEFINITIONSHAPE".as_ptr().cast_mut());
    fputs(c"'Site',$,".as_ptr().cast_mut(), (*w).file);
    write_refs(
        (*w).file,
        Refs {
            items: &raw mut reps as *mut i32,
            n: n,
        },
    );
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
    const SEG: i32 = 12;
    const RINGS: i32 = 8;
    let z: f64 = if (palm as i32) != 0 {
        0.86f64
    } else {
        (if (tree as i32) != 0 { 0.625f64 } else { 0.5f64 })
    };
    let rz: f64 = 1.0f64 - z;
    let bottom: i32 = 1 + (RINGS - 1) * SEG;
    let mut t: Tessellation = tessellation(bottom + 1, (RINGS - 1) * SEG * 2);
    (*t.points.offset({
        let place = &raw mut t.n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = V3 {
        x: 0.0f64,
        y: 0.0f64,
        z: height,
    };
    {
        let mut k: i32 = 1;
        while k < RINGS {
            {
                let angle: f64 = ((k as f64) * 3.141592653589793f64) / (RINGS as f64);
                {
                    let mut j: i32 = 0;
                    while j < SEG {
                        {
                            let a: f64 = (((j * 2) as f64) * 3.141592653589793f64) / (SEG as f64);
                            let i: i32 = t.n;
                            let next: i32 = 1 + (k - 1) * SEG + ((j + 1) % SEG);
                            (*t.points.offset({
                                let place = &raw mut t.n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = V3 {
                                x: rx * sin(angle) * cos(a),
                                y: ry * sin(angle) * sin(a),
                                z: height * (z + rz * cos(angle)),
                            };
                            if k == 1 {
                                tess_face(&raw mut t, 0, i, next);
                            }
                            if k < RINGS - 1 {
                                tess_face(&raw mut t, i, i + SEG, next + SEG);
                                tess_face(&raw mut t, i, next + SEG, next);
                            } else {
                                tess_face(&raw mut t, next, i, bottom);
                            }
                        }
                        j += 1;
                    }
                }
            }
            k += 1;
        }
    }
    (*t.points.offset({
        let place = &raw mut t.n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = V3 {
        x: 0.0f64,
        y: 0.0f64,
        z: height * (z - rz),
    };
    return faceset(w, t, true, IS_LEAVES);
}

unsafe fn plant_trunk(w: *mut Writer, radius: f64, height: f64) -> i32 {
    const SEG: i32 = 8;
    let mut t: Tessellation = tessellation(SEG * 2, 4 * SEG - 4);
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let mut i: i32 = 0;
                while i < SEG {
                    {
                        let a: f64 = (((i * 2) as f64) * 3.141592653589793f64) / (SEG as f64);
                        (*t.points.offset({
                            let place = &raw mut t.n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = V3 {
                            x: radius * cos(a),
                            y: radius * sin(a),
                            z: (k as f64) * height,
                        };
                    }
                    i += 1;
                }
            }
            k += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < SEG {
            {
                let next: i32 = (i + 1) % SEG;
                tess_face(&raw mut t, i, next, next + SEG);
                tess_face(&raw mut t, i, next + SEG, i + SEG);
                if i != 0 && i < SEG - 1 {
                    tess_face(&raw mut t, 0, next, i);
                    tess_face(&raw mut t, SEG, i + SEG, next + SEG);
                }
            }
            i += 1;
        }
    }
    return faceset(w, t, true, IS_TRUNK);
}

/* Clip convex ears in plan space, then drape both sides over the grade.
Matching indices keep the perimeter closed on sloping driveways. */

unsafe fn paving_solid(w: *mut Writer, o: *mut Json, field: *mut TerrainField, grade: f64) -> i32 {
    let ring: *mut Json = site_polygon(o);
    let mut n: i32 = count(ring);
    if n < 3 || n > MAX_POINTS {
        drop(ring);
        return 0;
    }
    let q: *mut V = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V>())) as *mut V);
    n = 0;
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            {
                let p: V = xy(at(ring, i));
                if n == 0 || dist(*q.offset((n - 1) as isize), p) > 0.0001f64 {
                    (*q.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = p;
                }
            }
            i += 1;
        }
    }
    drop(ring);
    if (n > 2 && dist(*q.offset(0isize), *q.offset((n - 1) as isize)) < 0.0001f64) {
        n -= 1;
    }
    if n < 3 {
        free(q as *mut c_void);
        return 0;
    }
    let ix: *mut i32 =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<i32>())) as *mut i32);
    let depth: f64 = fmax(1.0f64, number(o, c"thickness".as_ptr().cast_mut(), 4.0f64));
    let mut t: Tessellation = tessellation(2 * n, 4 * n - 4);
    let reverse: bool = ring_area(q, n) > 0.0f64;
    t.n = 2 * n;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let pos: i32 = if (reverse as i32) != 0 {
                    (n - 1 - i)
                } else {
                    i
                };
                (*ix.offset(i as isize)) = pos;
                let p: V = *q.offset(i as isize);
                let z: f64 = paving_height(field, o, p, grade);
                (*t.points.offset(i as isize)) = V3 {
                    x: p.x,
                    y: -p.y,
                    z: z,
                };
                (*t.points.offset((i + n) as isize)) = V3 {
                    x: p.x,
                    y: -p.y,
                    z: z - depth,
                };
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: i32 = *ix.offset(i as isize);
                let b: i32 = *ix.offset(((i + 1) % n) as isize);
                tess_face(&raw mut t, a + n, b + n, b);
                tess_face(&raw mut t, a + n, b, a);
            }
            i += 1;
        }
    }
    let mut left: i32 = n;
    let mut i: i32 = 0;
    let mut missed: i32 = 0;
    let mut work: i32 = 0;
    while left > 2 && missed < left && work < 24000000 {
        let a: i32 = *ix.offset((((i + left) - 1) % left) as isize);
        let b: i32 = *ix.offset(i as isize);
        let c: i32 = *ix.offset(((i + 1) % left) as isize);
        let x: V = *q.offset(a as isize);
        let y: V = *q.offset(b as isize);
        let z: V = *q.offset(c as isize);
        let ab: V = sub(y, x);
        let bc: V = sub(z, y);
        let ca: V = sub(x, z);
        let mut valid: bool = cross(ab, bc) < (-1e-10f64);
        {
            let mut j: i32 = 0;
            'cycle5: while (j < left && (valid as i32) != 0) {
                {
                    let k: i32 = *ix.offset(j as isize);
                    work += 1;
                    if k == a || k == b || k == c {
                        {
                            j += 1;
                            continue 'cycle5;
                        }
                    }
                    let p: V = *q.offset(k as isize);
                    if cross(ab, sub(p, x)) <= 1e-10f64
                        && cross(bc, sub(p, y)) <= 1e-10f64
                        && cross(ca, sub(p, z)) <= 1e-10f64
                    {
                        valid = false;
                    }
                }
                j += 1;
            }
        }
        if valid {
            tess_face(&raw mut t, a, b, c);
            tess_face(&raw mut t, c + n, b + n, a + n);
            memmove(
                ix.offset(i as isize) as *mut c_void,
                ix.offset(i as isize).offset(1isize) as *mut c_void,
                (((left - i - 1) as usize) * size_of::<i32>()),
            );
            left -= 1;
            missed = 0;
            i = ((i + left) - 1) % left;
        } else {
            missed += 1;
            i = (i + 1) % left;
        }
    }
    free(q as *mut c_void);
    free(ix as *mut c_void);
    if left > 2 {
        t.faces = 0;
    }
    return faceset(w, t, true, IS_PAVING);
}

unsafe fn export_site(w: *mut Writer, field: *mut TerrainField) {
    let p: *mut Json = plan();
    let site: *mut Json = get(app.lib.data, c"site".as_ptr().cast_mut());
    let paved: *mut Json = get(p, c"paved".as_ptr().cast_mut());
    let fences: *mut Json = get(p, c"fences".as_ptr().cast_mut());
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let grade: f64 = grade_height(p);
    let mut parts: Refs = zeroed::<Refs>();
    let zero: V = zeroed::<V>();
    let east: V = v(1.0f64, 0.0f64);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(paved) {
            {
                if (*w).failed {
                    break 'cycle1;
                }
                let o: *mut Json = at(paved, i);
                let mut item: i32 = paving_solid(w, o, field, grade);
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
                    body_items(
                        w,
                        Refs {
                            items: &raw mut item,
                            n: 1,
                        },
                        c"Tessellation".as_ptr().cast_mut(),
                    ),
                    id(o),
                );
                fputs(c",.USERDEFINED.);\n".as_ptr().cast_mut(), (*w).file);
                append_ref(&raw mut parts, slab);
                write_design(w, slab, o, paving_design);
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
                let closed: bool = flag(o, c"closed".as_ptr().cast_mut());
                let path: *mut Json = site_path(o, closed);
                let n: i32 = count(path);
                let mut solids: Refs = zeroed::<Refs>();
                let h: f64 = number(o, c"height".as_ptr().cast_mut(), 72.0f64);
                let thick: f64 = if (is(
                    o,
                    c"style".as_ptr().cast_mut(),
                    c"chain-link".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || (is(
                        o,
                        c"style".as_ptr().cast_mut(),
                        c"wrought-iron".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    1.0f64
                } else {
                    1.5f64
                };
                {
                    let mut k: i32 = 0;
                    while (k < (if (closed as i32) != 0 { n } else { (n - 1) }) && !(*w).failed) {
                        {
                            let a: V = xy(at(path, k));
                            let b: V = xy(at(path, (k + 1) % n));
                            let panel: i32 = rail_solid(
                                w,
                                a,
                                b,
                                site_height(field, a, grade),
                                site_height(field, b, grade),
                                h,
                                thick,
                                IS_FENCE,
                            );
                            if panel != 0 {
                                append_ref(&raw mut solids, panel);
                            }
                        }
                        k += 1;
                    }
                }
                drop(path);
                if solids.n == 0 {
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
                    body_items(w, solids, c"Brep".as_ptr().cast_mut()),
                    id(o),
                );
                fputs(c",.USERDEFINED.);\n".as_ptr().cast_mut(), (*w).file);
                free(solids.items as *mut c_void);
                append_ref(&raw mut parts, ref_);
                write_design(w, ref_, o, fence_design);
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
                let def: *mut Json = definition(app.lib, o);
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
                    site_height(field, xy(o), grade)
                } else {
                    (num(l, c"elevation".as_ptr().cast_mut())
                        + num(o, c"elevation".as_ptr().cast_mut()))
                };
                let mut list: [i32; 2] = [0; 2];
                let mut n: i32 = 0;
                if (tree as i32) != 0 || (palm as i32) != 0 {
                    (*(&raw mut list as *mut i32).offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = plant_trunk(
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
                (*(&raw mut list as *mut i32).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = plant_crown(w, width * 0.5f64, d * 0.5f64, h, tree, palm);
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
                    body_items(
                        w,
                        Refs {
                            items: &raw mut list as *mut i32,
                            n: n,
                        },
                        c"Tessellation".as_ptr().cast_mut(),
                    ),
                    text(o, c"catalogId".as_ptr().cast_mut()),
                );
                fputs(c",.NOTDEFINED.);\n".as_ptr().cast_mut(), (*w).file);
                append_ref(&raw mut parts, ref_);
                (*w).plants += 1;
            }
            i += 1;
        }
    }
    group(w, (*w).site, &raw mut parts, true);
}

unsafe fn ifc_header(w: *mut Writer, filename: *mut i8) {
    let f: *mut c_void = (*w).file;
    let o: *mut Json = (*w).options;
    let mut t: _SYSTEMTIME = zeroed::<_SYSTEMTIME>();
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
        ..zeroed()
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
    properties(
        &raw mut w,
        project,
        c"O3HD_Plan".as_ptr().cast_mut(),
        Refs {
            items: &raw mut data as *mut i32,
            n: ((size_of::<[i32; 2]>() / size_of::<i32>()) as i32),
        },
    );
    w.site_pl = local(&raw mut w, 0, zero, 0.0f64, east);
    let site: bool = include_part(&raw mut w, c"site".as_ptr().cast_mut());
    let field: *mut TerrainField = (if (site as i32) != 0 {
        terrain_field(plan())
    } else {
        null_mut::<TerrainField>()
    });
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
    if (site as i32) != 0 && !field.is_null() {
        write_design(
            &raw mut w,
            w.site,
            get(plan(), c"terrain".as_ptr().cast_mut()),
            terrain_design,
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
    let mut list: Refs = zeroed::<Refs>();
    append_ref(&raw mut list, w.site);
    group(&raw mut w, project, &raw mut list, false);
    append_ref(&raw mut list, building);
    group(&raw mut w, w.site, &raw mut list, false);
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
                write_refs(
                    f,
                    Refs {
                        items: &raw mut quantities as *mut i32,
                        n: ((size_of::<[i32; 2]>() / size_of::<i32>()) as i32),
                    },
                );
                fputs(c");\n".as_ptr().cast_mut(), f);
                root(
                    &raw mut w,
                    c"IFCRELDEFINESBYPROPERTIES".as_ptr().cast_mut(),
                    id(l),
                    null_mut::<i8>(),
                    null_mut::<i8>(),
                );
                fprintf(f, c"(#%d),#%d);\n".as_ptr().cast_mut(), w.storey, qty);
                append_ref(&raw mut list, w.storey);
                let mut parts: Refs = zeroed::<Refs>();
                let mut rooms: Faces = detect(plan(), id(l));
                export_walls(&raw mut w, &raw mut parts, l, &raw mut rooms);
                export_rooms(&raw mut w, &raw mut parts, l, &raw mut rooms);
                export_decks(&raw mut w, &raw mut parts, l, &raw mut rooms);
                free_faces(&raw mut rooms);
                export_foundations(&raw mut w, &raw mut parts, l);
                export_parts(&raw mut w, &raw mut parts, l);
                export_roofs(&raw mut w, &raw mut parts, l);
                export_stairs(&raw mut w, &raw mut parts, l);
                group(&raw mut w, w.storey, &raw mut parts, true);
                if w.failed {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    group(&raw mut w, building, &raw mut list, false);
    if (site as i32) != 0 && !w.failed {
        export_site(&raw mut w, field);
    }
    terrain_free(field);
    export_assemblies(&raw mut w);
    free(w.ids.used as *mut c_void);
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
    let mut out: FileOutput = zeroed::<FileOutput>();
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
        (*(&raw mut filename as *mut i8).offset(0isize)) = 0 as i8;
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
    merge_fields(o, get(app.prefs, c"ifc".as_ptr().cast_mut()));
    setstr(o, c"project".as_ptr().cast_mut(), &raw mut title as *mut i8);
    let mut fields: [Setting; 12] = [
        Setting {
            page: wide_ptr!("Project"),
            path: c"project".as_ptr().cast_mut(),
            label: wide_ptr!("Project name"),
            type_: LABEL,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Project"),
            path: c"author".as_ptr().cast_mut(),
            label: wide_ptr!("Author"),
            type_: LABEL,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Project"),
            path: c"organization".as_ptr().cast_mut(),
            label: wide_ptr!("Organization"),
            type_: LABEL,
            ..zeroed()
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
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"spaces".as_ptr().cast_mut(),
            label: wide_ptr!("Rooms, names and areas"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"slabs".as_ptr().cast_mut(),
            label: wide_ptr!("Floor slabs under rooms"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"roofs".as_ptr().cast_mut(),
            label: wide_ptr!("Roofs"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"stairs".as_ptr().cast_mut(),
            label: wide_ptr!("Stairs, ramps and landings"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"decks".as_ptr().cast_mut(),
            label: wide_ptr!("Decks, porches and patios"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"objects".as_ptr().cast_mut(),
            label: wide_ptr!("Fixtures, cabinets, furniture"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"site".as_ptr().cast_mut(),
            label: wide_ptr!("Terrain and site objects"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Include"),
            path: c"foundations".as_ptr().cast_mut(),
            label: wide_ptr!("Drawn slabs, piers and pads"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Export IFC"),
        target: o,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32),
        owner: app.main,
        ..zeroed()
    };
    let mut ok: bool = true;
    if inspect_settings(&raw mut ui) {
        let prefs: *mut Json = copy(o);
        unset(prefs, c"project".as_ptr().cast_mut());
        put(app.prefs, c"ifc".as_ptr().cast_mut(), prefs);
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
            let previous: *mut c_void = SetCursor(LoadCursorW(
                null_mut::<c_void>(),
                (32514u16 as u64) as *mut u16,
            ));
            ok = save_ifc(path, o, &raw mut summary as *mut u16);
            SetCursor(previous);
            if ok {
                notice(&raw mut summary as *mut u16);
            }
        }
    }
    free(path as *mut c_void);
    drop(o);
    return ok;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Token {
    pub raw: *mut i8,
    pub len: i32,
    pub span: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Item {
    pub ref_: i32,
    pub index: i32,
    pub type_: Token,
    pub args: *mut Token,
    pub level: *mut Item,
    pub parent: *mut Item,
    pub wall: *mut Item,
    pub fill: *mut Item,
    pub opening: *mut Item,
    pub material: *mut Item,
    pub instance_type: *mut Item,
    pub associations: i32,
    pub contained: bool,
    pub consumed: bool,
    pub obj: *mut Json,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Association {
    pub set: *mut Item,
    pub next: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Step {
    pub items: *mut Item,
    pub values: *mut Token,
    pub n: i32,
    pub used: i32,
    pub budget: i32,
    pub links: *mut Association,
    pub nlinks: i32,
    pub header: i32,
    pub schema: i32,
    pub rejected: i32,
    pub vertices: i32,
    pub project: *mut Item,
    pub site: *mut Item,
    pub application: *mut Item,
    pub omissions: *mut Json,
    pub scale: f64,
    pub angle_scale: f64,
    pub next: *mut i8,
    pub units: *mut i8,
    pub shift: V,
    pub assumed: bool,
}
unsafe fn eq(t: *mut Token, s: *mut i8) -> bool {
    return !t.is_null()
        && ((*t).len as usize) == strlen(s)
        && _strnicmp((*t).raw, s, (*t).len as usize) == 0;
}

unsafe fn isa(e: *mut Item, s: *mut i8) -> bool {
    return !e.is_null() && (eq(&raw mut (*e).type_, s) as i32) != 0;
}

unsafe fn space(mut p: *mut i8) -> *mut i8 {
    loop {
        while isspace((*p as u8) as i32) != 0 {
            p = p.add(1);
        }
        if (*p.offset(0isize) as i32) != 47 || (*p.offset(1isize) as i32) != 42 {
            return p;
        }
        p = strstr(p.offset(2isize), c"*/".as_ptr().cast_mut());
        if p.is_null() {
            return c"".as_ptr().cast_mut();
        }
        {
            let place = &raw mut p;
            *place = (*place).offset(2isize);
            *place
        };
    }
}

unsafe fn end_quote(mut p: *mut i8) -> *mut i8 {
    while (*p) != 0 {
        if (*{
            let place = &raw mut p;
            let old = *place;
            *place = (*place).add(1);
            old
        } as i32)
            == 39
        {
            if (*p as i32) != 39 {
                return p;
            }
            p = p.add(1);
        }
    }
    return null_mut::<i8>();
}

unsafe fn scan_value(s: *mut Step, depth: i32) -> bool {
    if depth > 48 || (*s).used >= 3000000 {
        return false;
    }
    if ((*s).used % 8192) == 0 {
        (*s).values = (resize(
            (*s).values as *mut c_void,
            ((((*s).used as usize) + 8192usize) * size_of::<Token>()),
        ) as *mut Token);
    }
    let start: i32 = {
        let place = &raw mut (*s).used;
        let old = *place;
        *place += 1;
        old
    };
    let mut p: *mut i8 = space((*s).next);
    let a: *mut i8 = p;
    if (*p as i32) == 39 {
        p = end_quote(p.offset(1isize));
        if p.is_null() {
            return false;
        }
    } else {
        while (*p as i32) != 0
            && isspace((*p as u8) as i32) == 0
            && strchr(c"(),/;".as_ptr().cast_mut(), *p as i32).is_null()
        {
            p = p.add(1);
        }
    }
    let len: i32 = p.offset_from(a) as i32;
    p = space(p);
    if (*p as i32) == 40 {
        p = space(p.offset(1isize));
        if (*p as i32) != 41 {
            'cycle2: loop {
                (*s).next = p;
                if !scan_value(s, depth + 1) {
                    return false;
                }
                p = (*s).next;
                if (*p as i32) != 44 {
                    break 'cycle2;
                }
                p = p.add(1);
            }
        }
        if (*p as i32) != 41 {
            return false;
        }
        p = space(p.offset(1isize));
    } else if len == 0 {
        return false;
    }
    (*(*s).values.offset(start as isize)) = Token {
        raw: a,
        len: len,
        span: (*s).used - start,
    };
    (*s).next = p;
    return true;
}

unsafe extern "C" fn by_ref(a: *mut c_void, b: *mut c_void) -> i32 {
    return (*(a as *mut Item)).ref_ - (*(b as *mut Item)).ref_;
}

unsafe fn index_file(s: *mut Step, raw: *mut i8) -> bool {
    let mut p: *mut i8 = space(raw);
    if _strnicmp(p, c"\xef\xbb\xbf".as_ptr().cast_mut(), 3usize) == 0 {
        p = space(p.offset(3isize));
    }
    if _strnicmp(p, c"ISO-10303-21;".as_ptr().cast_mut(), 13usize) != 0 {
        return false;
    }
    {
        let place = &raw mut p;
        *place = (*place).offset(13isize);
        *place
    };
    (*s).header = {
        let value = -1i32;
        (*s).schema = value;
        value
    };
    'cycle1: loop {
        p = space(p);
        if _strnicmp(p, c"DATA;".as_ptr().cast_mut(), 5usize) == 0 {
            {
                let place = &raw mut p;
                *place = (*place).offset(5isize);
                *place
            };
            break 'cycle1;
        }
        let file: bool = _strnicmp(p, c"FILE_NAME".as_ptr().cast_mut(), 9usize) == 0;
        if (file as i32) != 0 || _strnicmp(p, c"FILE_SCHEMA".as_ptr().cast_mut(), 11usize) == 0 {
            (*s).next = space(p.offset((if (file as i32) != 0 { 9 } else { 11 }) as isize));
            if file {
                (*s).header = (*s).used;
            } else {
                (*s).schema = (*s).used;
            }
            if (*(*s).next as i32) != 40 || !scan_value(s, 0) || (*(*s).next as i32) != 59 {
                return false;
            }
            p = (*s).next.offset(1isize);
            {
                continue 'cycle1;
            }
        }
        while (*p as i32) != 0 && (*p as i32) != 59 {
            if (*p as i32) == 39 {
                p = end_quote(p.offset(1isize));
                if p.is_null() {
                    return false;
                }
            } else {
                p = space(p.offset(1isize));
            }
        }
        if (*p) == 0 {
            return false;
        }
        p = p.add(1);
    }
    'cycle3: loop {
        p = space(p);
        if _strnicmp(p, c"ENDSEC;".as_ptr().cast_mut(), 7usize) == 0 {
            break 'cycle3;
        }
        if (*p as i32) != 35 || (*s).n >= MAX_ENTITIES {
            return false;
        }
        let mut end: *mut i8 = null_mut::<i8>();
        let ref_: i32 = strtol(p.offset(1isize), &raw mut end, 10);
        if ref_ < 1 || ref_ >= 2147483647 {
            return false;
        }
        p = space(end);
        if (*p as i32) != 61 {
            return false;
        }
        let a: *mut i8 = space(p.offset(1isize));
        p = a;
        while isalnum((*p as u8) as i32) != 0 || (*p as i32) == 95 {
            p = p.add(1);
        }
        if a == p {
            if (*p as i32) != 40 {
                return false;
            }
            let mut depth: i32 = 1;
            {
                p = p.add(1);
                while depth != 0 && (*p as i32) != 0 {
                    if (*p as i32) == 39 {
                        p = end_quote(p.offset(1isize));
                        if p.is_null() {
                            return false;
                        }
                    } else {
                        if (*p as i32) == 40 {
                            depth += 1;
                        }
                        if (*p as i32) == 41 {
                            depth -= 1;
                        }
                        if depth > 48 || (*p as i32) == 59 {
                            return false;
                        }
                        p = space(p.offset(1isize));
                    }
                }
            }
            p = space(p);
            if depth != 0 || (*p as i32) != 59 {
                return false;
            }
            p = p.add(1);
            {
                continue 'cycle3;
            }
        }
        let type_: Token = Token {
            raw: a,
            len: p.offset_from(a) as i32,
            span: 1,
        };
        (*s).next = space(p);
        let index: i32 = (*s).used;
        if (*(*s).next as i32) != 40 || !scan_value(s, 0) || (*(*s).next as i32) != 59 {
            return false;
        }
        p = (*s).next.offset(1isize);
        if ((*s).n % 4096) == 0 {
            (*s).items = (resize(
                (*s).items as *mut c_void,
                ((((*s).n as usize) + 4096usize) * size_of::<Item>()),
            ) as *mut Item);
        }
        (*(*s).items.offset({
            let place = &raw mut (*s).n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Item {
            ref_: ref_,
            index: index,
            type_: type_,
            ..zeroed()
        };
    }
    if (*s).n == 0 {
        return false;
    }
    qsort(
        (*s).items as *mut c_void,
        (*s).n as usize,
        size_of::<Item>(),
        by_ref as *mut c_void,
    );
    {
        let mut i: i32 = 0;
        while i < (*s).n {
            {
                if i != 0
                    && (*(*s).items.offset(i as isize)).ref_
                        == (*(*s).items.offset((i - 1) as isize)).ref_
                {
                    return false;
                }
                (*(*s).items.offset(i as isize)).args = (*s)
                    .values
                    .offset((*(*s).items.offset(i as isize)).index as isize);
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn nth(list: *mut Token, mut index: i32) -> *mut Token {
    {
        let mut it: *mut Token = if !list.is_null() {
            list.offset(1isize)
        } else {
            null_mut::<Token>()
        };
        while (!it.is_null() && it < list.offset((*list).span as isize)) {
            if {
                let place = &raw mut index;
                let old = *place;
                *place -= 1;
                old
            } == 0
            {
                return it;
            }
            {
                let place = &raw mut it;
                *place = (*place).offset((*it).span as isize);
                *place
            };
        }
    }
    return null_mut::<Token>();
}

unsafe fn arg(e: *mut Item, index: i32) -> *mut Token {
    return if !e.is_null() {
        nth((*e).args, index)
    } else {
        null_mut::<Token>()
    };
}

unsafe fn real(t: *mut Token) -> f64 {
    if t.is_null() || (*t).len > 64 {
        return 0.0f64;
    }
    if (*t).span > 1 {
        return real(nth(t, 0));
    }
    let mut buf: [i8; 65] = [0; 65];
    memcpy(
        (&raw mut buf as *mut i8) as *mut c_void,
        (*t).raw as *mut c_void,
        (*t).len as usize,
    );
    (*(&raw mut buf as *mut i8).offset((*t).len as isize)) = 0 as i8;
    let mut end: *mut i8 = null_mut::<i8>();
    let x: f64 = strtod(&raw mut buf as *mut i8, &raw mut end);
    return (if ((*end as i32) != 0
        || !(fpclassify(2, 1, -1i32, -2i32, 0, x as f64) <= 0)
        || fabs(x) > 1000000000000.0f64)
    {
        0.0f64
    } else {
        x
    });
}

unsafe fn lookup(s: *mut Step, t: *mut Token) -> *mut Item {
    if (t.is_null()
        || (*t).len < 2
        || (*t).len > 11
        || (*(*t).raw as i32) != 35
        || (*s).budget <= 0)
    {
        return null_mut::<Item>();
    }
    (*s).budget -= 1;
    let mut id0: i64 = 0i64;
    {
        let mut i: i32 = 1;
        while i < (*t).len {
            {
                if isdigit((*(*t).raw.offset(i as isize) as u8) as i32) == 0 {
                    return null_mut::<Item>();
                }
                id0 = (10i64 * id0 + (*(*t).raw.offset(i as isize) as i64)) - 48i64;
            }
            i += 1;
        }
    }
    if id0 <= 0i64 || id0 >= 2147483647i64 {
        return null_mut::<Item>();
    }
    let mut key: Item = Item {
        ref_: id0 as i32,
        ..zeroed()
    };
    return (bsearch(
        &raw mut key as *mut c_void,
        (*s).items as *mut c_void,
        (*s).n as usize,
        size_of::<Item>(),
        by_ref as *mut c_void,
    ) as *mut Item);
}

unsafe fn link_to(s: *mut Step, e: *mut Item, index: i32) -> *mut Item {
    return lookup(s, arg(e, index));
}

unsafe fn hex_value(p: *mut i8, n: i32) -> i32 {
    let mut value: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let c: i32 = toupper((*p.offset(i as isize) as u8) as i32);
                if isxdigit(c) == 0 {
                    return -1i32;
                }
                value = value * 16 + (if c <= 57 { (c - 48) } else { ((c - 65) + 10) });
            }
            i += 1;
        }
    }
    return value;
}

unsafe fn label(t: *mut Token, out: *mut i8) {
    memset(out as *mut c_void, 0, 1024usize);
    if (t.is_null() || (*t).len < 2 || (*(*t).raw as i32) != 39) {
        return;
    }
    let mut p: *mut i8 = (*t).raw.offset(1isize);
    let end: *mut i8 = (*t).raw.offset((*t).len as isize).offset(-1isize);
    let mut n: i32 = 0;
    while p < end && n < 1018 {
        if (*p as i32) == 92
            && end.offset_from(p) >= 4isize
            && (*p.offset(1isize) as i32) == 80
            && (*p.offset(3isize) as i32) == 92
        {
            {
                let place = &raw mut p;
                *place = (*place).offset(4isize);
                *place
            };
        } else if (*p as i32) == 92
            && ((end.offset_from(p) >= 5isize
                && (*p.offset(1isize) as i32) == 88
                && (*p.offset(2isize) as i32) == 92)
                || (end.offset_from(p) >= 4isize
                    && (*p.offset(1isize) as i32) == 83
                    && (*p.offset(2isize) as i32) == 92))
        {
            let c: i32 = if (*p.offset(1isize) as i32) == 88 {
                hex_value(p.offset(3isize), 2)
            } else {
                (128 + ((*p.offset(3isize) as u8) as i32))
            };
            {
                let place = &raw mut p;
                *place = (*place).offset(
                    (if (*p.offset(1isize) as i32) == 88 {
                        5
                    } else {
                        4
                    }) as isize,
                );
                *place
            };
            if c <= 0 || c > 255 {
                return;
            }
            let mut ch: u16 = c as u16;
            n += WideCharToMultiByte(
                65001u32,
                0u32,
                &raw mut ch,
                1,
                out.offset(n as isize),
                1023 - n,
                null_mut::<i8>(),
                null_mut::<i32>(),
            );
        } else if (*p as i32) == 92
            && end.offset_from(p) >= 4isize
            && (*p.offset(1isize) as i32) == 88
            && ((*p.offset(2isize) as i32) == 50 || (*p.offset(2isize) as i32) == 52)
            && (*p.offset(3isize) as i32) == 92
        {
            let digits: i32 = ((*p.offset(2isize) as i32) - 48) * 2;
            {
                let place = &raw mut p;
                *place = (*place).offset(4isize);
                *place
            };
            while end.offset_from(p) >= (digits as isize)
                && strncmp(p, c"\\X0\\".as_ptr().cast_mut(), 4usize) != 0
            {
                if digits == 8
                    && ((*p.offset(0isize) as i32) != 48 || (*p.offset(1isize) as i32) != 48)
                {
                    return;
                }
                let u: i32 = hex_value(p, digits);
                if u <= 0 || u > 1114111 || n >= 1018 {
                    return;
                }
                {
                    let place = &raw mut p;
                    *place = (*place).offset(digits as isize);
                    *place
                };
                let mut pair: [u16; 2] = [u as u16, 0u16];
                let mut size: i32 = 1;
                if u > 65535 {
                    (*(&raw mut pair as *mut u16).offset(0isize)) =
                        (55296 + ((u - 65536) >> 10)) as u16;
                    (*(&raw mut pair as *mut u16).offset(1isize)) = (56320 + (u & 1023)) as u16;
                    size = 2;
                } else if u >= 55296 && u <= 56319 && digits == 4 && end.offset_from(p) >= 4isize {
                    (*(&raw mut pair as *mut u16).offset(1isize)) = hex_value(p, 4) as u16;
                    size = 2;
                    {
                        let place = &raw mut p;
                        *place = (*place).offset(4isize);
                        *place
                    };
                }
                n += WideCharToMultiByte(
                    65001u32,
                    128u32,
                    &raw mut pair as *mut u16,
                    size,
                    out.offset(n as isize),
                    1023 - n,
                    null_mut::<i8>(),
                    null_mut::<i32>(),
                );
            }
            if end.offset_from(p) < 4isize || strncmp(p, c"\\X0\\".as_ptr().cast_mut(), 4usize) != 0
            {
                return;
            }
            {
                let place = &raw mut p;
                *place = (*place).offset(4isize);
                *place
            };
        } else {
            if (((*p as i32) == 39 || (*p as i32) == 92)
                && p.offset(1isize) < end
                && (*p.offset(1isize) as i32) == (*p as i32))
            {
                p = p.add(1);
            }
            (*out.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = *{
                let place = &raw mut p;
                let old = *place;
                *place = (*place).add(1);
                old
            };
        }
    }
    (*out.offset(n as isize)) = 0 as i8;
    if MultiByteToWideChar(65001u32, 8u32, out, -1i32, null_mut::<u16>(), 0) == 0 {
        (*out.offset(0isize)) = 0 as i8;
    }
}

unsafe fn read_id(obj: *mut Json, e: *mut Item, key: *mut i8) {
    let mut guid: [i8; 1024] = [0; 1024];
    label(arg(e, 0), &raw mut guid as *mut i8);
    if guid_valid(&raw mut guid as *mut i8) {
        setstr(obj, key, &raw mut guid as *mut i8);
    }
}

unsafe fn unpack(t: *mut Token) -> *mut Token {
    return if !t.is_null() && (*t).span > 1 {
        nth(t, 0)
    } else {
        t
    };
}

unsafe fn specification(s: *mut Step, mut e: *mut Item, set: *mut i8, key: *mut i8) -> *mut Token {
    {
        let mut pass: i32 = 0;
        while !e.is_null() && pass < 2 {
            {
                {
                    let mut i: i32 = (*e).associations;
                    'cycle2: while i != 0 && (*s).budget > 0 {
                        {
                            (*s).budget -= 1;
                            let properties0: *mut Item = (*(*s).links.offset((i - 1) as isize)).set;
                            let quantity: bool =
                                isa(properties0, c"IFCELEMENTQUANTITY".as_ptr().cast_mut());
                            if !set.is_null() && !eq(arg(properties0, 2), set) {
                                {
                                    i = (*(*s).links.offset((i - 1) as isize)).next;
                                    continue 'cycle2;
                                }
                            }
                            let items: *mut Token =
                                arg(properties0, if (quantity as i32) != 0 { 5 } else { 4 });
                            {
                                let mut t: *mut Token = if !items.is_null() {
                                    items.offset(1isize)
                                } else {
                                    null_mut::<Token>()
                                };
                                while (!t.is_null() && t < items.offset((*items).span as isize)) {
                                    {
                                        if (*s).budget == 0 {
                                            return null_mut::<Token>();
                                        }
                                        let property0: *mut Item = lookup(s, t);
                                        if (eq(arg(property0, 0), key) as i32) != 0
                                            && ((quantity as i32) != 0
                                                || (isa(
                                                    property0,
                                                    c"IFCPROPERTYSINGLEVALUE".as_ptr().cast_mut(),
                                                )
                                                    as i32)
                                                    != 0)
                                        {
                                            return arg(
                                                property0,
                                                if (quantity as i32) != 0 { 3 } else { 2 },
                                            );
                                        }
                                    }
                                    {
                                        let place = &raw mut t;
                                        *place = (*place).offset((*t).span as isize);
                                        *place
                                    };
                                }
                            }
                        }
                        i = (*(*s).links.offset((i - 1) as isize)).next;
                    }
                }
            }
            {
                pass += 1;
                e = (*e).instance_type
            };
        }
    }
    return null_mut::<Token>();
}

unsafe fn unit_factor(s: *mut Step, e: *mut Item, angle: bool, depth: i32) -> f64 {
    if depth > 4
        || !eq(
            arg(e, 1),
            if (angle as i32) != 0 {
                c".PLANEANGLEUNIT.".as_ptr().cast_mut()
            } else {
                c".LENGTHUNIT.".as_ptr().cast_mut()
            },
        )
    {
        return 0.0f64;
    }
    if (isa(e, c"IFCSIUNIT".as_ptr().cast_mut()) as i32) != 0
        && (eq(
            arg(e, 3),
            if (angle as i32) != 0 {
                c".RADIAN.".as_ptr().cast_mut()
            } else {
                c".METRE.".as_ptr().cast_mut()
            },
        ) as i32)
            != 0
    {
        #[repr(C)]
        #[derive(Copy, Clone)]
        struct IfcRecord2349 {
            pub prefix: *mut i8,
            pub factor: f64,
        }
        static mut prefixes: [IfcRecord2349; 9] = unsafe {
            [
                IfcRecord2349 {
                    prefix: c"$".as_ptr().cast_mut(),
                    factor: 1.0f64,
                },
                IfcRecord2349 {
                    prefix: c".MILLI.".as_ptr().cast_mut(),
                    factor: 0.001f64,
                },
                IfcRecord2349 {
                    prefix: c".CENTI.".as_ptr().cast_mut(),
                    factor: 0.01f64,
                },
                IfcRecord2349 {
                    prefix: c".DECI.".as_ptr().cast_mut(),
                    factor: 0.1f64,
                },
                IfcRecord2349 {
                    prefix: c".KILO.".as_ptr().cast_mut(),
                    factor: 1000.0f64,
                },
                IfcRecord2349 {
                    prefix: c".MICRO.".as_ptr().cast_mut(),
                    factor: 1e-06f64,
                },
                IfcRecord2349 {
                    prefix: c".DECA.".as_ptr().cast_mut(),
                    factor: 10.0f64,
                },
                IfcRecord2349 {
                    prefix: c".HECTO.".as_ptr().cast_mut(),
                    factor: 100.0f64,
                },
                IfcRecord2349 {
                    prefix: c".NANO.".as_ptr().cast_mut(),
                    factor: 1e-09f64,
                },
            ]
        };
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[IfcRecord2349; 9]>() / size_of::<IfcRecord2349>()) as i32)) {
                if eq(
                    arg(e, 2),
                    (*(&raw mut prefixes as *mut IfcRecord2349).offset(i as isize)).prefix,
                ) {
                    return (*(&raw mut prefixes as *mut IfcRecord2349).offset(i as isize)).factor;
                }
                i += 1;
            }
        }
    }
    if (isa(e, c"IFCCONVERSIONBASEDUNIT".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCCONVERSIONBASEDUNITWITHOFFSET".as_ptr().cast_mut()) as i32) != 0
    {
        let factor: *mut Item = link_to(s, e, 3);
        let x: f64 = real(arg(factor, 0)) * unit_factor(s, link_to(s, factor, 1), angle, depth + 1);
        if x > 0.0f64 {
            return x;
        }
        let mut name: [i8; 1024] = [0; 1024];
        label(arg(e, 2), &raw mut name as *mut i8);
        if angle {
            if (has_term(&raw mut name as *mut i8, c"degree".as_ptr().cast_mut()) as i32) != 0
                || _stricmp(&raw mut name as *mut i8, c"deg".as_ptr().cast_mut()) == 0
            {
                return 3.141592653589793f64 / 180.0f64;
            }
            if (has_term(&raw mut name as *mut i8, c"gradian".as_ptr().cast_mut()) as i32) != 0
                || _stricmp(&raw mut name as *mut i8, c"gon".as_ptr().cast_mut()) == 0
            {
                return 3.141592653589793f64 / 200.0f64;
            }
            return 0.0f64;
        }
        if (has_term(&raw mut name as *mut i8, c"feet|foot".as_ptr().cast_mut()) as i32) != 0
            || _stricmp(&raw mut name as *mut i8, c"ft".as_ptr().cast_mut()) == 0
        {
            return 12.0f64 * 0.0254f64;
        }
        if has_term(&raw mut name as *mut i8, c"inch".as_ptr().cast_mut()) {
            return 0.0254f64;
        }
    }
    return 0.0f64;
}

unsafe fn read_angle(cfg: *mut Json, key: *mut i8, angles: *mut Token, limit: f64) {
    if nth(angles, 2).is_null() {
        return;
    }
    let d: f64 = real(nth(angles, 0));
    let m: f64 = real(nth(angles, 1));
    let sec: f64 = real(nth(angles, 2));
    let fraction: f64 = real(nth(angles, 3));
    let x: f64 = fabs(d) + (fabs(m) + (fabs(sec) + fabs(fraction) * 1e-06f64) / 60.0f64) / 60.0f64;
    if x <= limit && fabs(m) < 60.0f64 && fabs(sec) < 60.0f64 && fabs(fraction) < 1000000.0f64 {
        setnum(
            cfg,
            key,
            if d < 0.0f64 || m < 0.0f64 || sec < 0.0f64 || fraction < 0.0f64 {
                (-x)
            } else {
                x
            },
        );
    }
}

unsafe fn container_of(mut e: *mut Item) -> *mut Item {
    {
        let mut i: i32 = 0;
        while !e.is_null() && i < 32 {
            {
                if !(*e).level.is_null() {
                    return (*e).level;
                }
                if isa(e, c"IFCBUILDINGSTOREY".as_ptr().cast_mut()) {
                    return e;
                }
            }
            {
                i += 1;
                e = (*e).parent
            };
        }
    }
    return null_mut::<Item>();
}

unsafe fn relationships(s: *mut Step, p: *mut Json) -> bool {
    let mut units0: *mut Item = null_mut::<Item>();
    let mut context: *mut Item = null_mut::<Item>();
    let mut u: *mut Item = null_mut::<Item>();
    let mut angle: *mut Item = null_mut::<Item>();
    let cfg: *mut Json = ensure(p, c"settings".as_ptr().cast_mut(), OBJECT);
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*s).n {
            {
                let e: *mut Item = (*s).items.offset(i as isize);
                if (isa(e, c"IFCPROJECT".as_ptr().cast_mut()) as i32) != 0 && (*s).project.is_null()
                {
                    (*s).project = e;
                    let mut guid: [i8; 1024] = [0; 1024];
                    label(arg(e, 0), &raw mut guid as *mut i8);
                    expand_project(p, &raw mut guid as *mut i8);
                    let a: *mut Item = link_to(s, e, 8);
                    if !a.is_null() {
                        units0 = a;
                    }
                } else if (isa(e, c"IFCUNITASSIGNMENT".as_ptr().cast_mut()) as i32) != 0
                    && units0.is_null()
                {
                    units0 = e;
                } else if (isa(e, c"IFCAPPLICATION".as_ptr().cast_mut()) as i32) != 0
                    && (*s).application.is_null()
                {
                    (*s).application = e;
                } else if (isa(e, c"IFCSITE".as_ptr().cast_mut()) as i32) != 0
                    && (*s).site.is_null()
                {
                    (*s).site = e;
                } else if (isa(e, c"IFCGEOMETRICREPRESENTATIONCONTEXT".as_ptr().cast_mut()) as i32)
                    != 0
                    && (context.is_null()
                        || (eq(arg(e, 1), c"'Model'".as_ptr().cast_mut()) as i32) != 0)
                {
                    context = e;
                } else if isa(e, c"IFCRELVOIDSELEMENT".as_ptr().cast_mut()) {
                    let opening: *mut Item = link_to(s, e, 5);
                    if !opening.is_null() {
                        (*opening).wall = link_to(s, e, 4);
                    }
                } else if isa(e, c"IFCRELFILLSELEMENT".as_ptr().cast_mut()) {
                    let opening: *mut Item = link_to(s, e, 4);
                    let fill: *mut Item = link_to(s, e, 5);
                    if !opening.is_null() {
                        (*opening).fill = fill;
                    }
                    if !fill.is_null() {
                        (*fill).opening = opening;
                    }
                } else {
                    let contained: bool =
                        isa(e, c"IFCRELCONTAINEDINSPATIALSTRUCTURE".as_ptr().cast_mut());
                    let aggregate: bool = (isa(e, c"IFCRELAGGREGATES".as_ptr().cast_mut()) as i32)
                        != 0
                        || (isa(e, c"IFCRELNESTS".as_ptr().cast_mut()) as i32) != 0;
                    let bytype: bool = isa(e, c"IFCRELDEFINESBYTYPE".as_ptr().cast_mut());
                    let mat: bool = isa(e, c"IFCRELASSOCIATESMATERIAL".as_ptr().cast_mut());
                    let props: bool = isa(e, c"IFCRELDEFINESBYPROPERTIES".as_ptr().cast_mut());
                    if !contained && !aggregate && !bytype && !mat && !props {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let parent: *mut Item =
                        link_to(s, e, if (aggregate as i32) != 0 { 4 } else { 5 });
                    if parent.is_null() {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let list: *mut Token = arg(e, if (aggregate as i32) != 0 { 5 } else { 4 });
                    {
                        let mut t: *mut Token = if !list.is_null() {
                            list.offset(1isize)
                        } else {
                            null_mut::<Token>()
                        };
                        'cycle2: while (!t.is_null() && t < list.offset((*list).span as isize)) {
                            {
                                let obj: *mut Item = lookup(s, t);
                                if (*s).budget == 0 {
                                    return false;
                                }
                                if obj.is_null() || obj == parent {
                                    {
                                        {
                                            let place = &raw mut t;
                                            *place = (*place).offset((*t).span as isize);
                                            *place
                                        };
                                        continue 'cycle2;
                                    }
                                }
                                if mat {
                                    (*obj).material = parent;
                                } else if bytype {
                                    (*obj).instance_type = parent;
                                } else if props {
                                    if (*s).nlinks >= MAX_ENTITIES {
                                        return false;
                                    }
                                    if ((*s).nlinks % 1024) == 0 {
                                        (*s).links = (resize(
                                            (*s).links as *mut c_void,
                                            ((((*s).nlinks as usize) + 1024usize)
                                                * size_of::<Association>()),
                                        )
                                            as *mut Association);
                                    }
                                    (*(*s).links.offset((*s).nlinks as isize)) = Association {
                                        set: parent,
                                        next: (*obj).associations,
                                    };
                                    (*obj).associations = {
                                        let place = &raw mut (*s).nlinks;
                                        *place += 1;
                                        *place
                                    };
                                } else {
                                    if (aggregate as i32) != 0 || (*obj).parent.is_null() {
                                        (*obj).parent = parent;
                                    }
                                    if isa(parent, c"IFCBUILDINGSTOREY".as_ptr().cast_mut()) {
                                        (*obj).level = parent;
                                    }
                                    {
                                        let place = &raw mut (*obj).contained;
                                        *place = ((*place as i32) | (contained as i32)) != 0;
                                        *place
                                    };
                                }
                            }
                            {
                                let place = &raw mut t;
                                *place = (*place).offset((*t).span as isize);
                                *place
                            };
                        }
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*s).n {
            {
                let e: *mut Item = (*s).items.offset(i as isize);
                if !(*e).parent.is_null() && (*e).level.is_null() {
                    (*e).level = container_of(e);
                }
            }
            i += 1;
        }
    }
    let units: *mut Token = arg(units0, 0);
    {
        let mut t: *mut Token = if !units.is_null() {
            units.offset(1isize)
        } else {
            null_mut::<Token>()
        };
        while (!t.is_null() && t < units.offset((*units).span as isize)) {
            {
                let entry: *mut Item = lookup(s, t);
                if u.is_null()
                    && (eq(arg(entry, 1), c".LENGTHUNIT.".as_ptr().cast_mut()) as i32) != 0
                {
                    u = entry;
                }
                if angle.is_null()
                    && (eq(arg(entry, 1), c".PLANEANGLEUNIT.".as_ptr().cast_mut()) as i32) != 0
                {
                    angle = entry;
                }
            }
            {
                let place = &raw mut t;
                *place = (*place).offset((*t).span as isize);
                *place
            };
        }
    }
    if u.is_null() || units0.is_null() {
        {
            let mut i: i32 = 0;
            while i < (*s).n {
                {
                    let entry: *mut Item = (*s).items.offset(i as isize);
                    if (eq(arg(entry, 1), c".LENGTHUNIT.".as_ptr().cast_mut()) as i32) != 0
                        && (u.is_null() || !isa(entry, c"IFCSIUNIT".as_ptr().cast_mut()))
                    {
                        u = entry;
                    }
                    if units0.is_null()
                        && (eq(arg(entry, 1), c".PLANEANGLEUNIT.".as_ptr().cast_mut()) as i32) != 0
                        && (angle.is_null() || !isa(entry, c"IFCSIUNIT".as_ptr().cast_mut()))
                    {
                        angle = entry;
                    }
                }
                i += 1;
            }
        }
    }
    (*s).angle_scale = unit_factor(s, angle, true, 0);
    if ((*s).angle_scale > 1000.0f64
        || !(fpclassify(2, 1, -1i32, -2i32, 0, (*s).angle_scale as f64) <= 0))
    {
        (*s).angle_scale = 0.0f64;
    }
    (*s).assumed = u.is_null();
    let m: f64 = if !u.is_null() {
        unit_factor(s, u, false, 0)
    } else {
        1.0f64
    };
    (*s).scale = m / 0.0254f64;
    if (*s).scale <= 0.0f64 || (*s).scale >= 1000000.0f64 {
        return false;
    }
    (*s).units = if fabs(m - 1.0f64) < 1e-09f64 {
        c"metres".as_ptr().cast_mut()
    } else {
        (if fabs(m - 0.001f64) < 1e-09f64 {
            c"millimetres".as_ptr().cast_mut()
        } else {
            (if fabs(m - 0.01f64) < 1e-09f64 {
                c"centimetres".as_ptr().cast_mut()
            } else {
                (if fabs(m - 0.0254f64) < 1e-09f64 {
                    c"inches".as_ptr().cast_mut()
                } else {
                    (if fabs(m - 12.0f64 * 0.0254f64) < 1e-09f64 {
                        c"feet".as_ptr().cast_mut()
                    } else {
                        c"custom length units".as_ptr().cast_mut()
                    })
                })
            })
        })
    };
    let marked: *mut Token = unpack(specification(
        s,
        (*s).project,
        null_mut::<i8>(),
        c"'PlanUnits'".as_ptr().cast_mut(),
    ));
    setstr(
        p,
        c"units".as_ptr().cast_mut(),
        if (eq(marked, c"'imperial'".as_ptr().cast_mut()) as i32) != 0
            || (!eq(marked, c"'metric'".as_ptr().cast_mut())
                && (strcmp((*s).units, c"feet".as_ptr().cast_mut()) == 0
                    || strcmp((*s).units, c"inches".as_ptr().cast_mut()) == 0))
        {
            c"imperial".as_ptr().cast_mut()
        } else {
            c"metric".as_ptr().cast_mut()
        },
    );
    let grade: *mut Token = specification(
        s,
        (*s).project,
        c"'O3HD_Plan'".as_ptr().cast_mut(),
        c"'Grade'".as_ptr().cast_mut(),
    );
    if ((eq(grade, c"IFCLENGTHMEASURE".as_ptr().cast_mut()) as i32) != 0
        && fabs(real(grade) * (*s).scale) < 1000000.0f64)
    {
        setnum(cfg, c"grade".as_ptr().cast_mut(), real(grade) * (*s).scale);
    }
    read_angle(
        cfg,
        c"latitude".as_ptr().cast_mut(),
        arg((*s).site, 9),
        90.0f64,
    );
    read_angle(
        cfg,
        c"longitude".as_ptr().cast_mut(),
        arg((*s).site, 10),
        180.0f64,
    );
    let north: *mut Token = arg(link_to(s, context, 5), 0);
    let x: f64 = real(nth(north, 0));
    let y: f64 = real(nth(north, 1));
    if hypot(x, y) > 0.0001f64 {
        setnum(
            cfg,
            c"northAngle".as_ptr().cast_mut(),
            (atan2(x, y) * 180.0f64) / 3.141592653589793f64,
        );
    }
    return (*s).budget > 0;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Frame {
    pub start: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
}
static mut identity: Frame = unsafe {
    Frame {
        start: zeroed::<V3>(),
        x: V3 {
            x: 1.0f64,
            y: 0.0f64,
            z: 0.0f64,
        },
        y: V3 {
            x: 0.0f64,
            y: 1.0f64,
            z: 0.0f64,
        },
        z: V3 {
            x: 0.0f64,
            y: 0.0f64,
            z: 1.0f64,
        },
    }
};
unsafe fn flat(q: V3) -> V {
    return v(q.x, -q.y);
}

unsafe fn vector_at(f: Frame, q: V3) -> V3 {
    return plus(plus(times(f.x, q.x), times(f.y, q.y)), times(f.z, q.z));
}

unsafe fn transform(f: Frame, q: V3) -> V3 {
    return plus(f.start, vector_at(f, q));
}

unsafe fn coords(list: *mut Token, scale: f64) -> V3 {
    return V3 {
        x: real(nth(list, 0)) * scale,
        y: real(nth(list, 1)) * scale,
        z: real(nth(list, 2)) * scale,
    };
}

unsafe fn direction(e: *mut Item, fallback: V3) -> V3 {
    return if (isa(e, c"IFCDIRECTION".as_ptr().cast_mut()) as i32) != 0 {
        normalized(coords(arg(e, 0), 1.0f64))
    } else {
        fallback
    };
}

unsafe fn axes(s: *mut Step, parent: *mut Frame, e: *mut Item) -> bool {
    let two: bool = isa(e, c"IFCAXIS2PLACEMENT2D".as_ptr().cast_mut());
    if !two && !isa(e, c"IFCAXIS2PLACEMENT3D".as_ptr().cast_mut()) {
        return false;
    }
    let loc: *mut Item = link_to(s, e, 0);
    if !isa(loc, c"IFCCARTESIANPOINT".as_ptr().cast_mut()) {
        return false;
    }
    let start: V3 = coords(arg(loc, 0), (*s).scale);
    let z: V3 = if (two as i32) != 0 {
        identity.z
    } else {
        direction(link_to(s, e, 1), identity.z)
    };
    let mut x: V3 = direction(
        link_to(s, e, if (two as i32) != 0 { 1 } else { 2 }),
        identity.x,
    );
    let y: V3 = normalized(normal3(z, x));
    if hypot(y.x, y.y) + fabs(y.z) < 0.1f64 {
        return false;
    }
    x = normal3(y, z);
    (*parent) = Frame {
        start: transform(*parent, start),
        x: vector_at(*parent, x),
        y: vector_at(*parent, y),
        z: vector_at(*parent, z),
    };
    return true;
}

unsafe fn placement(s: *mut Step, parent: *mut Frame, e: *mut Item, depth: i32) -> bool {
    if e.is_null() || !isa(e, c"IFCLOCALPLACEMENT".as_ptr().cast_mut()) || depth > 48 {
        return false;
    }
    if !eq(arg(e, 0), c"$".as_ptr().cast_mut())
        && !placement(s, parent, link_to(s, e, 0), depth + 1)
    {
        return false;
    }
    return axes(s, parent, link_to(s, e, 1));
}

unsafe fn compose_frame(f: Frame, d: Frame) -> Frame {
    return Frame {
        start: transform(f, d.start),
        x: vector_at(f, d.x),
        y: vector_at(f, d.y),
        z: vector_at(f, d.z),
    };
}

unsafe fn mapping(s: *mut Step, f: *mut Frame, op: *mut Item) -> bool {
    let two: bool = (isa(
        op,
        c"IFCCARTESIANTRANSFORMATIONOPERATOR2D".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (isa(
            op,
            c"IFCCARTESIANTRANSFORMATIONOPERATOR2DNONUNIFORM"
                .as_ptr()
                .cast_mut(),
        ) as i32)
            != 0;
    if !two
        && !isa(
            op,
            c"IFCCARTESIANTRANSFORMATIONOPERATOR3D".as_ptr().cast_mut(),
        )
        && !isa(
            op,
            c"IFCCARTESIANTRANSFORMATIONOPERATOR3DNONUNIFORM"
                .as_ptr()
                .cast_mut(),
        )
    {
        return false;
    }
    let x: V3 = direction(link_to(s, op, 0), identity.x);
    let z: V3 = if (two as i32) != 0 {
        identity.z
    } else {
        direction(link_to(s, op, 4), identity.z)
    };
    let y: V3 = direction(link_to(s, op, 1), normalized(normal3(z, x)));
    let a: f64 = if (eq(arg(op, 3), c"$".as_ptr().cast_mut()) as i32) != 0 {
        1.0f64
    } else {
        real(arg(op, 3))
    };
    let mut b: f64 = real(arg(op, if (two as i32) != 0 { 4 } else { 5 }));
    let mut c: f64 = if (two as i32) != 0 {
        1.0f64
    } else {
        real(arg(op, 6))
    };
    if b == 0.0 {
        b = a;
    }
    if c == 0.0 {
        c = a;
    }
    if a <= 0.0f64 || b <= 0.0f64 || c <= 0.0f64 || fmax(a, fmax(b, c)) > 1000000.0f64 {
        return false;
    }
    let origin: V3 = coords(arg(link_to(s, op, 2), 0), (*s).scale);
    (*f) = compose_frame(
        *f,
        Frame {
            start: origin,
            x: times(x, a),
            y: times(y, b),
            z: times(z, c),
        },
    );
    return true;
}

unsafe fn valid_coord(p: V3) -> bool {
    return (fpclassify(2, 1, -1i32, -2i32, 0, (p.x + p.y + p.z) as f64) <= 0
        && fabs(p.x) < 1000000000.0f64
        && fabs(p.y) < 1000000000.0f64
        && fabs(p.z) < 100000000.0f64);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Curve {
    pub points: *mut V3,
    pub n: i32,
    pub failed: bool,
}
unsafe fn curve_point(s: *mut Step, out: *mut Curve, q: V3) {
    if (*out).failed {
        return;
    }
    if (*s).budget == 0 || !valid_coord(q) {
        (*out).failed = true;
        return;
    }
    (*s).budget -= 1;
    if (*out).n != 0 {
        let d: V3 = plus(
            q,
            times(*(*out).points.offset(((*out).n - 1) as isize), -1i32 as f64),
        );
        if dot3(d, d) < 1e-12f64 {
            return;
        }
    }
    if (*out).n >= MAX_POINTS {
        (*out).failed = true;
        return;
    }
    if ((*out).n % 128) == 0 {
        (*out).points = (resize(
            (*out).points as *mut c_void,
            ((((*out).n as usize) + 128usize) * size_of::<V3>()),
        ) as *mut V3);
    }
    (*(*out).points.offset({
        let place = &raw mut (*out).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = q;
}

unsafe fn reverse_curve(out: *mut Curve, mut start: i32) {
    {
        let mut j: i32 = (*out).n - 1;
        while j > start {
            {
                let p: V3 = *(*out).points.offset(j as isize);
                (*(*out).points.offset(j as isize)) = *(*out).points.offset(start as isize);
                (*(*out).points.offset(start as isize)) = p;
            }
            {
                start += 1;
                j -= 1
            };
        }
    }
}

unsafe fn index_curve(s: *mut Step, e: *mut Item, f: Frame, out: *mut Curve) {
    let list: *mut Token = arg(link_to(s, e, 0), 0);
    let mut points: *mut V3 = null_mut::<V3>();
    let mut n: i32 = 0;
    {
        let mut t: *mut Token = if !list.is_null() {
            list.offset(1isize)
        } else {
            null_mut::<Token>()
        };
        'cycle1: while (!t.is_null() && t < list.offset((*list).span as isize)) {
            {
                if (*s).budget == 0 || n >= MAX_POINTS || nth(t, 1).is_null() {
                    (*out).failed = true;
                    break 'cycle1;
                }
                (*s).budget -= 1;
                if (n % 128) == 0 {
                    points = (resize(
                        points as *mut c_void,
                        (((n as usize) + 128usize) * size_of::<V3>()),
                    ) as *mut V3);
                }
                (*points.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = coords(t, (*s).scale);
            }
            {
                let place = &raw mut t;
                *place = (*place).offset((*t).span as isize);
                *place
            };
        }
    }
    let segments: *mut Token = arg(e, 1);
    if nth(segments, 0).is_null() {
        {
            let mut i: i32 = 0;
            while i < n {
                curve_point(s, out, transform(f, *points.offset(i as isize)));
                i += 1;
            }
        }
    } else {
        {
            let mut t: *mut Token = if !segments.is_null() {
                segments.offset(1isize)
            } else {
                null_mut::<Token>()
            };
            'cycle3: while (!t.is_null() && t < segments.offset((*segments).span as isize)) {
                {
                    if (*s).budget == 0 || ((*out).failed as i32) != 0 {
                        break 'cycle3;
                    }
                    (*s).budget -= 1;
                    let seq: *mut Token = nth(t, 0);
                    let arc: bool = eq(t, c"IFCARCINDEX".as_ptr().cast_mut());
                    let mut a: [V3; 3] = [zeroed::<V3>(); 3];
                    let mut k: i32 = 0;
                    {
                        let mut j: *mut Token = if !seq.is_null() {
                            seq.offset(1isize)
                        } else {
                            null_mut::<Token>()
                        };
                        'cycle4: while (!j.is_null() && j < seq.offset((*seq).span as isize)) {
                            {
                                let pos: f64 = real(j);
                                if (pos < 1.0f64 || pos > (n as f64) || floor(pos) != pos) {
                                    (*out).failed = true;
                                    break 'cycle4;
                                }
                                if ((arc as i32) != 0 && k < 3) {
                                    (*(&raw mut a as *mut V3).offset({
                                        let place = &raw mut k;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    }
                                        as isize)) = *points.offset(((pos as i32) - 1) as isize);
                                } else if !arc {
                                    curve_point(
                                        s,
                                        out,
                                        transform(f, *points.offset(((pos as i32) - 1) as isize)),
                                    );
                                }
                                if (*out).failed {
                                    break 'cycle4;
                                }
                            }
                            {
                                let place = &raw mut j;
                                *place = (*place).offset((*j).span as isize);
                                *place
                            };
                        }
                    }
                    if (arc as i32) != 0 && k == 3 {
                        let mut center: V = zeroed::<V>();
                        let mut sweep: f64 = 0.0;
                        if !arc_geometry(
                            flat(*(&raw mut a as *mut V3).offset(0isize)),
                            flat(*(&raw mut a as *mut V3).offset(1isize)),
                            flat(*(&raw mut a as *mut V3).offset(2isize)),
                            &raw mut center,
                            &raw mut sweep,
                        ) {
                            {
                                let mut i: i32 = 0;
                                while i < 3 {
                                    curve_point(
                                        s,
                                        out,
                                        transform(f, *(&raw mut a as *mut V3).offset(i as isize)),
                                    );
                                    i += 1;
                                }
                            }
                        } else {
                            let radial: V =
                                sub(flat(*(&raw mut a as *mut V3).offset(0isize)), center);
                            let steps: i32 = clamp(
                                ceil((fabs(sweep) * 12.0f64) / 3.141592653589793f64),
                                2.0f64,
                                48.0f64,
                            ) as i32;
                            {
                                let mut i: i32 = 0;
                                while i <= steps {
                                    {
                                        let fraction: f64 = (i as f64) / (steps as f64);
                                        let q: V = add(center, rotate(radial, sweep * fraction));
                                        curve_point(
                                            s,
                                            out,
                                            transform(
                                                f,
                                                V3 {
                                                    x: q.x,
                                                    y: -q.y,
                                                    z: (*(&raw mut a as *mut V3).offset(0isize)).z
                                                        + ((*(&raw mut a as *mut V3)
                                                            .offset(2isize))
                                                        .z - (*(&raw mut a as *mut V3)
                                                            .offset(0isize))
                                                        .z) * fraction,
                                                },
                                            ),
                                        );
                                    }
                                    i += 1;
                                }
                            }
                        }
                    } else if arc {
                        (*out).failed = true;
                    }
                }
                {
                    let place = &raw mut t;
                    *place = (*place).offset((*t).span as isize);
                    *place
                };
            }
        }
    }
    free(points as *mut c_void);
}

unsafe fn ellipse_points(
    s: *mut Step,
    out: *mut Curve,
    f: Frame,
    x: f64,
    y: f64,
    a: f64,
    sweep: f64,
) {
    if x <= 0.0f64 || y <= 0.0f64 {
        return;
    }
    let steps: i32 = clamp(
        ceil((fabs(sweep) * 12.0f64) / 3.141592653589793f64),
        2.0f64,
        96.0f64,
    ) as i32;
    {
        let mut i: i32 = 0;
        while i <= steps && !(*out).failed {
            {
                let angle: f64 = a + (sweep * (i as f64)) / (steps as f64);
                curve_point(
                    s,
                    out,
                    transform(
                        f,
                        V3 {
                            x: cos(angle) * x,
                            y: sin(angle) * y,
                            z: 0.0f64,
                        },
                    ),
                );
            }
            i += 1;
        }
    }
}

unsafe fn curve_items(s: *mut Step, e: *mut Item, f: Frame, out: *mut Curve, depth: i32) {
    if e.is_null() || ((*out).failed as i32) != 0 {
        return;
    }
    if depth > 10 || (*s).budget == 0 {
        (*out).failed = true;
        return;
    }
    (*s).budget -= 1;
    if (isa(e, c"IFCPOLYLINE".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCPOLYLOOP".as_ptr().cast_mut()) as i32) != 0
    {
        let list: *mut Token = arg(e, 0);
        {
            let mut t: *mut Token = if !list.is_null() {
                list.offset(1isize)
            } else {
                null_mut::<Token>()
            };
            'cycle1: while (!t.is_null() && t < list.offset((*list).span as isize)) {
                {
                    if (*s).budget == 0 || ((*out).failed as i32) != 0 {
                        break 'cycle1;
                    }
                    let point0: *mut Item = lookup(s, t);
                    if !isa(point0, c"IFCCARTESIANPOINT".as_ptr().cast_mut())
                        || nth(arg(point0, 0), 1).is_null()
                    {
                        (*out).failed = true;
                        break 'cycle1;
                    }
                    curve_point(s, out, transform(f, coords(arg(point0, 0), (*s).scale)));
                }
                {
                    let place = &raw mut t;
                    *place = (*place).offset((*t).span as isize);
                    *place
                };
            }
        }
    } else if isa(e, c"IFCINDEXEDPOLYCURVE".as_ptr().cast_mut()) {
        index_curve(s, e, f, out);
    } else if (isa(e, c"IFCCOMPOSITECURVE".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCCOMPOSITECURVEONSURFACE".as_ptr().cast_mut()) as i32) != 0
    {
        let list: *mut Token = arg(e, 0);
        {
            let mut t: *mut Token = if !list.is_null() {
                list.offset(1isize)
            } else {
                null_mut::<Token>()
            };
            'cycle2: while (!t.is_null() && t < list.offset((*list).span as isize)) {
                {
                    if (*s).budget == 0 || ((*out).failed as i32) != 0 {
                        break 'cycle2;
                    }
                    let part: *mut Item = lookup(s, t);
                    let mut segment: Curve = zeroed::<Curve>();
                    curve_items(s, link_to(s, part, 2), f, &raw mut segment, depth + 1);
                    if eq(arg(part, 1), c".F.".as_ptr().cast_mut()) {
                        reverse_curve(&raw mut segment, 0);
                    }
                    if ((segment.failed as i32) != 0 || segment.n < 2) {
                        (*out).failed = true;
                    }
                    {
                        let mut i: i32 = 0;
                        while i < segment.n && !(*out).failed {
                            curve_point(s, out, *segment.points.offset(i as isize));
                            i += 1;
                        }
                    }
                    free(segment.points as *mut c_void);
                }
                {
                    let place = &raw mut t;
                    *place = (*place).offset((*t).span as isize);
                    *place
                };
            }
        }
    } else {
        let trimmed: bool = isa(e, c"IFCTRIMMEDCURVE".as_ptr().cast_mut());
        let basis: *mut Item = if (trimmed as i32) != 0 {
            link_to(s, e, 0)
        } else {
            e
        };
        let mut param: [f64; 2] = [0.0f64, 2.0f64 * 3.141592653589793f64];
        let mut has: [bool; 2] = [false; 2];
        let mut numbered: [bool; 2] = [false; 2];
        let mut p: [V3; 2] = [zeroed::<V3>(); 2];
        if trimmed {
            {
                let mut i: i32 = 0;
                while i < 2 {
                    {
                        let trim: *mut Token = arg(e, 1 + i);
                        {
                            let mut t: *mut Token = if !trim.is_null() {
                                trim.offset(1isize)
                            } else {
                                null_mut::<Token>()
                            };
                            while (!t.is_null() && t < trim.offset((*trim).span as isize)) {
                                {
                                    if (*s).budget == 0 {
                                        return;
                                    }
                                    (*s).budget -= 1;
                                    let pt0: *mut Item = lookup(s, t);
                                    if isa(pt0, c"IFCCARTESIANPOINT".as_ptr().cast_mut()) {
                                        (*(&raw mut p as *mut V3).offset(i as isize)) =
                                            coords(arg(pt0, 0), (*s).scale);
                                        (*(&raw mut has as *mut bool).offset(i as isize)) = true;
                                    } else if !unpack(t).is_null()
                                        && (*unpack(t)).len != 0
                                        && !strchr(
                                            c"+-0123456789.".as_ptr().cast_mut(),
                                            *(*unpack(t)).raw as i32,
                                        )
                                        .is_null()
                                    {
                                        (*(&raw mut param as *mut f64).offset(i as isize)) =
                                            real(t);
                                        (*(&raw mut numbered as *mut bool).offset(i as isize)) =
                                            true;
                                    }
                                }
                                {
                                    let place = &raw mut t;
                                    *place = (*place).offset((*t).span as isize);
                                    *place
                                };
                            }
                        }
                    }
                    i += 1;
                }
            }
        }
        if (isa(basis, c"IFCCIRCLE".as_ptr().cast_mut()) as i32) != 0
            || (isa(basis, c"IFCELLIPSE".as_ptr().cast_mut()) as i32) != 0
        {
            let mut pos: Frame = identity;
            if !axes(s, &raw mut pos, link_to(s, basis, 0)) {
                return;
            }
            let rx: f64 = real(arg(basis, 1)) * (*s).scale;
            let ry: f64 = if (isa(basis, c"IFCELLIPSE".as_ptr().cast_mut()) as i32) != 0 {
                (real(arg(basis, 2)) * (*s).scale)
            } else {
                rx
            };
            if rx <= 0.0f64 || ry <= 0.0f64 {
                return;
            }
            let mut factor: f64 = (*s).angle_scale;
            if factor == 0.0 {
                factor = if fabs(
                    (*(&raw mut param as *mut f64).offset(1isize))
                        - (*(&raw mut param as *mut f64).offset(0isize)),
                ) > 2.0f64 * 3.141592653589793f64 + 1e-06f64
                {
                    (3.141592653589793f64 / 180.0f64)
                } else {
                    1.0f64
                };
            }
            {
                let mut i: i32 = 0;
                while ((trimmed as i32) != 0 && i < 2) {
                    {
                        if (*(&raw mut has as *mut bool).offset(i as isize) as i32) != 0
                            && (!(*(&raw mut numbered as *mut bool).offset(i as isize))
                                || (eq(arg(e, 4), c".CARTESIAN.".as_ptr().cast_mut()) as i32) != 0)
                        {
                            let d: V3 = plus(
                                *(&raw mut p as *mut V3).offset(i as isize),
                                times(pos.start, -1i32 as f64),
                            );
                            (*(&raw mut param as *mut f64).offset(i as isize)) =
                                atan2(dot3(d, pos.y) / ry, dot3(d, pos.x) / rx);
                        } else if *(&raw mut numbered as *mut bool).offset(i as isize) {
                            *(&raw mut param as *mut f64).offset(i as isize) *= factor;
                        } else {
                            (*out).failed = true;
                            return;
                        }
                    }
                    i += 1;
                }
            }
            let sign: f64 = (if (trimmed as i32) != 0
                && (eq(arg(e, 3), c".F.".as_ptr().cast_mut()) as i32) != 0
            {
                (-1i32)
            } else {
                1
            }) as f64;
            let mut sweep: f64 = fmod(
                ((*(&raw mut param as *mut f64).offset(1isize))
                    - (*(&raw mut param as *mut f64).offset(0isize)))
                    * sign,
                2.0f64 * 3.141592653589793f64,
            );
            if sweep < 1e-09f64 {
                sweep += 2.0f64 * 3.141592653589793f64;
            }
            ellipse_points(
                s,
                out,
                compose_frame(f, pos),
                rx,
                ry,
                *(&raw mut param as *mut f64).offset(0isize),
                sweep * sign,
            );
        } else if trimmed {
            if isa(basis, c"IFCLINE".as_ptr().cast_mut()) {
                let origin: V3 = coords(arg(link_to(s, basis, 0), 0), (*s).scale);
                let b: *mut Item = link_to(s, basis, 1);
                let vector: V3 = times(
                    direction(link_to(s, b, 0), identity.x),
                    real(arg(b, 1)) * (*s).scale,
                );
                {
                    let mut i: i32 = 0;
                    while i < 2 {
                        {
                            if !(*(&raw mut has as *mut bool).offset(i as isize))
                                && (*(&raw mut numbered as *mut bool).offset(i as isize) as i32)
                                    != 0
                            {
                                (*(&raw mut p as *mut V3).offset(i as isize)) = plus(
                                    origin,
                                    times(vector, *(&raw mut param as *mut f64).offset(i as isize)),
                                );
                                (*(&raw mut has as *mut bool).offset(i as isize)) = true;
                            }
                        }
                        i += 1;
                    }
                }
            }
            if (*(&raw mut has as *mut bool).offset(0isize) as i32) != 0
                && (*(&raw mut has as *mut bool).offset(1isize) as i32) != 0
            {
                curve_point(
                    s,
                    out,
                    transform(f, *(&raw mut p as *mut V3).offset(0isize)),
                );
                curve_point(
                    s,
                    out,
                    transform(f, *(&raw mut p as *mut V3).offset(1isize)),
                );
            } else {
                curve_items(s, basis, f, out, depth + 1);
            }
        }
    }
}

unsafe fn curve(s: *mut Step, e: *mut Item, f: Frame, points: *mut V) -> i32 {
    let mut out: Curve = zeroed::<Curve>();
    curve_items(s, e, f, &raw mut out, 0);
    let mut n: i32 = 0;
    if !out.failed {
        {
            let mut i: i32 = 0;
            while i < out.n {
                {
                    let q: V = flat(*out.points.offset(i as isize));
                    if n == 0 || dist(q, *points.offset((n - 1) as isize)) > 1e-06f64 {
                        (*points.offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = q;
                    }
                }
                i += 1;
            }
        }
    }
    free(out.points as *mut c_void);
    if (n > 2 && dist(*points.offset(0isize), *points.offset((n - 1) as isize)) < 1e-05f64) {
        n -= 1;
    }
    return n;
}

unsafe fn profile_points(
    s: *mut Step,
    profile: *mut Item,
    mut f: Frame,
    out: *mut Curve,
    depth: i32,
) {
    if profile.is_null() || depth > 8 || ((*out).failed as i32) != 0 || (*s).budget == 0 {
        return;
    }
    (*s).budget -= 1;
    if (isa(profile, c"IFCDERIVEDPROFILEDEF".as_ptr().cast_mut()) as i32) != 0
        || (isa(profile, c"IFCMIRROREDPROFILEDEF".as_ptr().cast_mut()) as i32) != 0
    {
        if mapping(s, &raw mut f, link_to(s, profile, 3)) {
            profile_points(s, link_to(s, profile, 2), f, out, depth + 1);
        }
    } else if isa(profile, c"IFCCOMPOSITEPROFILEDEF".as_ptr().cast_mut()) {
        let list: *mut Token = arg(profile, 2);
        {
            let mut t: *mut Token = if !list.is_null() {
                list.offset(1isize)
            } else {
                null_mut::<Token>()
            };
            'cycle1: while (!t.is_null() && t < list.offset((*list).span as isize)) {
                {
                    if (*s).budget == 0 || ((*out).failed as i32) != 0 {
                        break 'cycle1;
                    }
                    profile_points(s, lookup(s, t), f, out, depth + 1);
                }
                {
                    let place = &raw mut t;
                    *place = (*place).offset((*t).span as isize);
                    *place
                };
            }
        }
    } else if (isa(profile, c"IFCARBITRARYCLOSEDPROFILEDEF".as_ptr().cast_mut()) as i32) != 0
        || (isa(
            profile,
            c"IFCARBITRARYPROFILEDEFWITHVOIDS".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        curve_items(s, link_to(s, profile, 2), f, out, 0);
    } else {
        if !eq(arg(profile, 2), c"$".as_ptr().cast_mut())
            && !axes(s, &raw mut f, link_to(s, profile, 2))
        {
            return;
        }
        let mut x: f64 = real(arg(profile, 3)) * (*s).scale;
        let mut y: f64 = real(arg(profile, 4)) * (*s).scale;
        if (isa(profile, c"IFCCIRCLEPROFILEDEF".as_ptr().cast_mut()) as i32) != 0
            || (isa(profile, c"IFCCIRCLEHOLLOWPROFILEDEF".as_ptr().cast_mut()) as i32) != 0
            || (isa(profile, c"IFCELLIPSEPROFILEDEF".as_ptr().cast_mut()) as i32) != 0
        {
            ellipse_points(
                s,
                out,
                f,
                x,
                if (isa(profile, c"IFCELLIPSEPROFILEDEF".as_ptr().cast_mut()) as i32) != 0 {
                    y
                } else {
                    x
                },
                0.0f64,
                2.0f64 * 3.141592653589793f64,
            );
            return;
        }
        if (isa(profile, c"IFCLSHAPEPROFILEDEF".as_ptr().cast_mut()) as i32) != 0
            || (isa(profile, c"IFCUSHAPEPROFILEDEF".as_ptr().cast_mut()) as i32) != 0
            || (isa(profile, c"IFCCSHAPEPROFILEDEF".as_ptr().cast_mut()) as i32) != 0
            || (isa(profile, c"IFCZSHAPEPROFILEDEF".as_ptr().cast_mut()) as i32) != 0
            || (isa(profile, c"IFCTSHAPEPROFILEDEF".as_ptr().cast_mut()) as i32) != 0
        {
            let w: f64 = y;
            y = x;
            if w > 0.0f64 {
                x = w;
            }
        } else if !isa(profile, c"IFCRECTANGLEPROFILEDEF".as_ptr().cast_mut())
            && !isa(
                profile,
                c"IFCROUNDEDRECTANGLEPROFILEDEF".as_ptr().cast_mut(),
            )
            && !isa(profile, c"IFCRECTANGLEHOLLOWPROFILEDEF".as_ptr().cast_mut())
            && !isa(profile, c"IFCISHAPEPROFILEDEF".as_ptr().cast_mut())
            && !isa(
                profile,
                c"IFCASYMMETRICISHAPEPROFILEDEF".as_ptr().cast_mut(),
            )
        {
            return;
        }
        if x <= 0.0f64 || y <= 0.0f64 || x > 10000000.0f64 || y > 10000000.0f64 {
            return;
        }
        {
            let mut i: i32 = 0;
            while i < 4 {
                curve_point(
                    s,
                    out,
                    transform(
                        f,
                        V3 {
                            x: (if i == 1 || i == 2 { 0.5f64 } else { (-0.5f64) }) * x,
                            y: (if i >= 2 { 0.5f64 } else { (-0.5f64) }) * y,
                            z: 0.0f64,
                        },
                    ),
                );
                i += 1;
            }
        }
    }
}

unsafe extern "C" fn by_point(a: *mut c_void, b: *mut c_void) -> i32 {
    let u: V = *(a as *mut V);
    let w: V = *(b as *mut V);
    return (if u.x < w.x {
        (-1i32)
    } else {
        (if u.x > w.x {
            1
        } else {
            (((u.y > w.y) as i32) - ((u.y < w.y) as i32))
        })
    });
}

unsafe fn convex_outline(points: *mut V, n: i32) -> i32 {
    if n < 3 {
        return n;
    }
    qsort(
        points as *mut c_void,
        n as usize,
        size_of::<V>(),
        by_point as *mut c_void,
    );
    let h: *mut V = (resize(
        null_mut::<c_void>(),
        (((n as usize) * 2usize + 2usize) * size_of::<V>()),
    ) as *mut V);
    let mut size: i32 = 0;
    {
        let mut side: i32 = 0;
        while side < 2 {
            {
                let start: i32 = size;
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < n {
                        {
                            let p: V =
                                *points.offset((if side != 0 { (n - 1 - i) } else { i }) as isize);
                            if (size > start && dist(*h.offset((size - 1) as isize), p) < 1e-06f64)
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            while (size >= start + 2
                                && cross(
                                    sub(
                                        *h.offset((size - 1) as isize),
                                        *h.offset((size - 2) as isize),
                                    ),
                                    sub(p, *h.offset((size - 1) as isize)),
                                ) <= 1e-09f64)
                            {
                                size -= 1;
                            }
                            (*h.offset({
                                let place = &raw mut size;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = p;
                        }
                        i += 1;
                    }
                }
                if size > start {
                    size -= 1;
                }
            }
            side += 1;
        }
    }
    if size < 1 {
        size = 1;
    }
    if size > n {
        size = n;
    }
    memcpy(
        points as *mut c_void,
        h as *mut c_void,
        ((size as usize) * size_of::<V>()),
    );
    free(h as *mut c_void);
    return size;
}

unsafe fn shape_reps(s: *mut Step, e: *mut Item) -> *mut Token {
    let q: *mut Item = link_to(s, e, 6);
    return arg(q, 2);
}

unsafe fn geometry(s: *mut Step, e: *mut Item, name: *mut i8) -> *mut Item {
    let list: *mut Token = shape_reps(s, e);
    {
        let mut t: *mut Token = if !list.is_null() {
            list.offset(1isize)
        } else {
            null_mut::<Token>()
        };
        'cycle1: while (!t.is_null() && t < list.offset((*list).span as isize)) {
            {
                if (*s).budget == 0 {
                    break 'cycle1;
                }
                let rep: *mut Item = lookup(s, t);
                if eq(arg(rep, 1), name) {
                    return lookup(s, nth(arg(rep, 3), 0));
                }
            }
            {
                let place = &raw mut t;
                *place = (*place).offset((*t).span as isize);
                *place
            };
        }
    }
    return null_mut::<Item>();
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Geometry {
    pub f: Frame,
    pub body: Frame,
    pub points: *mut V,
    pub n: i32,
    pub height: f64,
    pub holes: *mut Token,
    pub profile: bool,
    pub curved: bool,
}
/* The original exporter also writes sloped slabs as a faceted solid with
vertical edges. Only accept a pair of parallel, matching plan outlines. */

unsafe fn faceted_slab(s: *mut Step, solid0: *mut Item, g: *mut Geometry) -> bool {
    let faces: *mut Token = arg(link_to(s, solid0, 0), 0);
    let points: *mut V3 = (resize(
        null_mut::<c_void>(),
        (((2 * MAX_POINTS) as usize) * size_of::<V3>()),
    ) as *mut V3);
    let mut normals: [V3; 2] = [zeroed::<V3>(); 2];
    let mut rings: [*mut Token; 2] = [null_mut::<Token>(); 2];
    let mut found: i32 = 0;
    let mut counts: [i32; 2] = [0; 2];
    let mut valid: bool = false;
    'to_done: {
        {
            let mut t: *mut Token = if !faces.is_null() {
                faces.offset(1isize)
            } else {
                null_mut::<Token>()
            };
            'cycle1: while (!t.is_null() && t < faces.offset((*faces).span as isize)) {
                {
                    if (*s).budget == 0 {
                        break 'to_done;
                    }
                    let face: *mut Item = lookup(s, t);
                    let bounds0: *mut Token = arg(face, 0);
                    let mut border: *mut Item = null_mut::<Item>();
                    {
                        let mut bound: *mut Token = if !bounds0.is_null() {
                            bounds0.offset(1isize)
                        } else {
                            null_mut::<Token>()
                        };
                        'cycle2: while (!bound.is_null()
                            && bound < bounds0.offset((*bounds0).span as isize))
                        {
                            {
                                let b0: *mut Item = lookup(s, bound);
                                if (*s).budget == 0 {
                                    break 'to_done;
                                }
                                if border.is_null()
                                    || (isa(b0, c"IFCFACEOUTERBOUND".as_ptr().cast_mut()) as i32)
                                        != 0
                                {
                                    border = b0;
                                }
                                if isa(border, c"IFCFACEOUTERBOUND".as_ptr().cast_mut()) {
                                    break 'cycle2;
                                }
                            }
                            {
                                let place = &raw mut bound;
                                *place = (*place).offset((*bound).span as isize);
                                *place
                            };
                        }
                    }
                    let loop_: *mut Item = link_to(s, border, 0);
                    if !isa(loop_, c"IFCPOLYLOOP".as_ptr().cast_mut()) {
                        break 'to_done;
                    }
                    let list: *mut Token = arg(loop_, 0);
                    let mut n: i32 = 0;
                    let ring: *mut V3 = points.offset((found * MAX_POINTS) as isize);
                    {
                        let mut p: *mut Token = if !list.is_null() {
                            list.offset(1isize)
                        } else {
                            null_mut::<Token>()
                        };
                        while (!p.is_null() && p < list.offset((*list).span as isize)) {
                            {
                                let point0: *mut Item = lookup(s, p);
                                if n >= MAX_POINTS
                                    || !isa(point0, c"IFCCARTESIANPOINT".as_ptr().cast_mut())
                                {
                                    break 'to_done;
                                }
                                let a: V3 = transform((*g).f, coords(arg(point0, 0), (*s).scale));
                                if fabs(a.x) > 10000000.0f64
                                    || fabs(a.y) > 10000000.0f64
                                    || fabs(a.z) > 10000000.0f64
                                {
                                    break 'to_done;
                                }
                                (*ring.offset({
                                    let place = &raw mut n;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = a;
                            }
                            {
                                let place = &raw mut p;
                                *place = (*place).offset((*p).span as isize);
                                *place
                            };
                        }
                    }
                    if n < 3 {
                        break 'to_done;
                    }
                    let mut normal: V3 = zeroed::<V3>();
                    {
                        let mut k: i32 = 0;
                        while k < n {
                            normal = plus(
                                normal,
                                normal3(
                                    *ring.offset(k as isize),
                                    *ring.offset(((k + 1) % n) as isize),
                                ),
                            );
                            k += 1;
                        }
                    }
                    normal = normalized(normal);
                    if fabs(normal.z) < 1e-06f64 {
                        {
                            {
                                let place = &raw mut t;
                                *place = (*place).offset((*t).span as isize);
                                *place
                            };
                            continue 'cycle1;
                        }
                    }
                    if found == 2 {
                        break 'to_done;
                    }
                    (*(&raw mut normals as *mut V3).offset(found as isize)) = if normal.z > 0.0f64 {
                        normal
                    } else {
                        times(normal, -1i32 as f64)
                    };
                    (*(&raw mut rings as *mut *mut Token).offset(found as isize)) = bounds0;
                    (*(&raw mut counts as *mut i32).offset({
                        let place = &raw mut found;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = n;
                    if found == 2 {
                        break 'cycle1;
                    }
                }
                {
                    let place = &raw mut t;
                    *place = (*place).offset((*t).span as isize);
                    *place
                };
            }
        }
        if (found != 2
            || (*(&raw mut counts as *mut i32).offset(0isize))
                != (*(&raw mut counts as *mut i32).offset(1isize))
            || dot3(
                *(&raw mut normals as *mut V3).offset(0isize),
                *(&raw mut normals as *mut V3).offset(1isize),
            ) < 0.99999f64)
        {
            break 'to_done;
        }
        let a: *mut V3 = points;
        let b: *mut V3 = points.offset(MAX_POINTS as isize);
        let mut offset: i32 = -1i32;
        let n: i32 = *(&raw mut counts as *mut i32).offset(0isize);
        {
            let mut i: i32 = 0;
            'cycle5: while i < n {
                if (dist(flat(*a.offset(0isize)), flat(*b.offset(i as isize))) < 0.001f64) {
                    offset = i;
                    break 'cycle5;
                }
                i += 1;
            }
        }
        if offset < 0 {
            break 'to_done;
        }
        let step: i32 = (if (dist(
            flat(*a.offset(1isize)),
            flat(*b.offset(((offset + 1) % n) as isize)),
        ) < 0.001f64)
        {
            1
        } else {
            (-1i32)
        });
        let height: f64 = (*a.offset(0isize)).z - (*b.offset(offset as isize)).z;
        if fabs(height) < 0.01f64 || fabs(height) > 100000.0f64 {
            break 'to_done;
        }
        {
            let mut k: i32 = 0;
            while k < n {
                {
                    let other: V3 = *b.offset(((offset + n + k * step) % n) as isize);
                    if dist(flat(*a.offset(k as isize)), flat(other)) > 0.001f64
                        || fabs((*a.offset(k as isize)).z - other.z - height) > 0.001f64
                    {
                        break 'to_done;
                    }
                    (*(*g).points.offset(k as isize)) = flat(*a.offset(k as isize));
                }
                k += 1;
            }
        }
        if ring_area((*g).points, n) < 0.0f64 {
            {
                let mut i: i32 = 1;
                while i < (n + 1) / 2 {
                    {
                        let q: V = *(*g).points.offset(i as isize);
                        (*(*g).points.offset(i as isize)) = *(*g).points.offset((n - i) as isize);
                        (*(*g).points.offset((n - i) as isize)) = q;
                    }
                    i += 1;
                }
            }
        }
        (*g).body.start = if height > 0.0f64 {
            (*b.offset(offset as isize))
        } else {
            (*a.offset(0isize))
        };
        (*g).body.z = *(&raw mut normals as *mut V3).offset(0isize);
        (*g).holes = *(&raw mut rings as *mut *mut Token)
            .offset((if height > 0.0f64 { 0 } else { 1 }) as isize);
        (*g).profile = true;
        (*g).n = n;
        (*g).height = fabs(height);
        valid = true;
    }
    free(points as *mut c_void);
    return valid;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Body {
    pub g: *mut Geometry,
    pub u: V,
    pub box_: Bounds,
    pub bottom: f64,
    pub top: f64,
    pub total: i32,
    pub failed: bool,
}
unsafe fn body_point(s: *mut Step, b: *mut Body, a: V3) {
    if (*b).failed {
        return;
    }
    if (*s).budget == 0 || !valid_coord(a) {
        (*b).failed = true;
        return;
    }
    (*s).budget -= 1;
    if (*b).total == 0 {
        (*b).top = {
            let value = a.z;
            (*b).bottom = value;
            value
        };
    } else {
        (*b).bottom = fmin(a.z, (*b).bottom);
        (*b).top = fmax(a.z, (*b).top);
    }
    let q: V = flat(a);
    include(&raw mut (*b).box_, v(dot(q, (*b).u), cross((*b).u, q)));
    if (*b).total < MAX_POINTS {
        (*(*(*b).g).points.offset((*b).total as isize)) = q;
    }
    (*b).total += 1;
}

unsafe fn sweep_shape(s: *mut Step, e: *mut Item, mut f: Frame, b: *mut Body) {
    if !eq(arg(e, 1), c"$".as_ptr().cast_mut()) && !axes(s, &raw mut f, link_to(s, e, 1)) {
        return;
    }
    let profile: *mut Item = link_to(s, e, 0);
    let mut ring: Curve = zeroed::<Curve>();
    profile_points(s, profile, identity, &raw mut ring, 0);
    if ((ring.failed as i32) != 0 || ring.n < 3) {
        free(ring.points as *mut c_void);
        return;
    }
    if (ring.n > 3
        && dist(
            flat(*ring.points.offset(0isize)),
            flat(*ring.points.offset((ring.n - 1) as isize)),
        ) < 1e-06f64)
    {
        ring.n -= 1;
    }
    if isa(e, c"IFCREVOLVEDAREASOLID".as_ptr().cast_mut()) {
        let op: *mut Item = link_to(s, e, 2);
        let pivot: V3 = coords(arg(link_to(s, op, 0), 0), (*s).scale);
        let axis: V3 = direction(link_to(s, op, 1), identity.z);
        let mut angle: f64 = real(arg(e, 3));
        if (*s).angle_scale != 0.0 {
            angle *= (*s).angle_scale;
        } else if fabs(angle) > 2.0f64 * 3.141592653589793f64 + 1e-06f64 {
            angle *= 3.141592653589793f64 / 180.0f64;
        }
        {
            let mut i: i32 = 0;
            while i < ring.n && !(*b).failed {
                {
                    let p: V3 = plus(*ring.points.offset(i as isize), times(pivot, -1i32 as f64));
                    let h: V3 = times(axis, dot3(p, axis));
                    let d: V3 = plus(p, times(h, -1i32 as f64));
                    let y: V3 = normal3(axis, d);
                    {
                        let mut j: i32 = 0;
                        while j <= 24 {
                            {
                                let a: f64 = (angle * (j as f64)) / 24.0f64;
                                body_point(
                                    s,
                                    b,
                                    transform(
                                        f,
                                        plus(
                                            plus(pivot, h),
                                            plus(times(d, cos(a)), times(y, sin(a))),
                                        ),
                                    ),
                                );
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        free(ring.points as *mut c_void);
        return;
    }
    let len: f64 = real(arg(e, 3)) * (*s).scale;
    if len <= 0.0f64 || len > 10000000.0f64 {
        free(ring.points as *mut c_void);
        return;
    }
    let dir: V3 = times(vector_at(f, direction(link_to(s, e, 2), identity.z)), len);
    let tapered: bool = isa(e, c"IFCEXTRUDEDAREASOLIDTAPERED".as_ptr().cast_mut());
    let flatbase: bool = (*b).total == 0
        && !tapered
        && fabs(f.x.z) < 1e-07f64
        && fabs(f.y.z) < 1e-07f64
        && hypot(dir.x, dir.y) < 1e-06f64
        && fabs(dir.z) > 0.001f64
        && !isa(profile, c"IFCCOMPOSITEPROFILEDEF".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < ring.n && !(*b).failed {
            body_point(s, b, transform(f, *ring.points.offset(i as isize)));
            i += 1;
        }
    }
    if flatbase {
        let g: *mut Geometry = (*b).g;
        (*g).profile = true;
        (*g).body = f;
        if isa(
            profile,
            c"IFCARBITRARYPROFILEDEFWITHVOIDS".as_ptr().cast_mut(),
        ) {
            (*g).holes = arg(profile, 3);
        }
        (*g).n = ring.n;
        (*b).top = fmax((*b).top, (*b).top + dir.z);
        (*b).bottom = fmin((*b).bottom, (*b).bottom + dir.z);
    } else {
        if tapered {
            free(ring.points as *mut c_void);
            ring = zeroed::<Curve>();
            profile_points(s, link_to(s, e, 4), identity, &raw mut ring, 0);
        }
        {
            let mut i: i32 = 0;
            while i < ring.n && !(*b).failed {
                body_point(
                    s,
                    b,
                    plus(transform(f, *ring.points.offset(i as isize)), dir),
                );
                i += 1;
            }
        }
    }
    free(ring.points as *mut c_void);
}

unsafe fn body_item(s: *mut Step, e: *mut Item, mut f: Frame, b: *mut Body, depth: i32) {
    if e.is_null() || ((*b).failed as i32) != 0 || (*s).budget == 0 || depth > 14 {
        return;
    }
    (*s).budget -= 1;
    let mut parts: *mut Token = null_mut::<Token>();
    if (isa(e, c"IFCEXTRUDEDAREASOLID".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCEXTRUDEDAREASOLIDTAPERED".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCREVOLVEDAREASOLID".as_ptr().cast_mut()) as i32) != 0
    {
        sweep_shape(s, e, f, b);
    } else if (isa(e, c"IFCBOOLEANCLIPPINGRESULT".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCBOOLEANRESULT".as_ptr().cast_mut()) as i32) != 0
    {
        body_item(s, link_to(s, e, 1), f, b, depth + 1);
        if eq(arg(e, 0), c".UNION.".as_ptr().cast_mut()) {
            body_item(s, link_to(s, e, 2), f, b, depth + 1);
        }
    } else if isa(e, c"IFCMAPPEDITEM".as_ptr().cast_mut()) {
        let src: *mut Item = link_to(s, e, 0);
        if !isa(src, c"IFCREPRESENTATIONMAP".as_ptr().cast_mut())
            || !mapping(s, &raw mut f, link_to(s, e, 1))
        {
            return;
        }
        if !eq(arg(src, 0), c"$".as_ptr().cast_mut()) && !axes(s, &raw mut f, link_to(s, src, 0)) {
            return;
        }
        parts = arg(link_to(s, src, 1), 3);
    } else if (isa(e, c"IFCFACETEDBREP".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCFACETEDBREPWITHVOIDS".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCADVANCEDBREP".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCADVANCEDBREPWITHVOIDS".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCCSGSOLID".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCFACEOUTERBOUND".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCFACEBOUND".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCVERTEXPOINT".as_ptr().cast_mut()) as i32) != 0
    {
        body_item(s, link_to(s, e, 0), f, b, depth + 1);
    } else if (isa(e, c"IFCCLOSEDSHELL".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCOPENSHELL".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCCONNECTEDFACESET".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCFACE".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCFACESURFACE".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCADVANCEDFACE".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCEDGELOOP".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCPOLYLOOP".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCSHELLBASEDSURFACEMODEL".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCFACEBASEDSURFACEMODEL".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCGEOMETRICSET".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCGEOMETRICCURVESET".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCPOLYLINE".as_ptr().cast_mut()) as i32) != 0
    {
        parts = arg(e, 0);
    } else if isa(e, c"IFCORIENTEDEDGE".as_ptr().cast_mut()) {
        body_item(s, link_to(s, e, 2), f, b, depth + 1);
    } else if (isa(e, c"IFCEDGE".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCEDGECURVE".as_ptr().cast_mut()) as i32) != 0
    {
        body_item(s, link_to(s, e, 0), f, b, depth + 1);
        body_item(s, link_to(s, e, 1), f, b, depth + 1);
    } else if isa(e, c"IFCCARTESIANPOINT".as_ptr().cast_mut()) {
        body_point(s, b, transform(f, coords(arg(e, 0), (*s).scale)));
    } else if (isa(e, c"IFCTRIANGULATEDFACESET".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCPOLYGONALFACESET".as_ptr().cast_mut()) as i32) != 0
    {
        let list: *mut Token = arg(link_to(s, e, 0), 0);
        {
            let mut t: *mut Token = if !list.is_null() {
                list.offset(1isize)
            } else {
                null_mut::<Token>()
            };
            'cycle1: while (!t.is_null() && t < list.offset((*list).span as isize)) {
                {
                    if ((*b).failed as i32) != 0 || (*s).budget == 0 {
                        break 'cycle1;
                    }
                    body_point(s, b, transform(f, coords(t, (*s).scale)));
                }
                {
                    let place = &raw mut t;
                    *place = (*place).offset((*t).span as isize);
                    *place
                };
            }
        }
    } else if (isa(e, c"IFCBOUNDINGBOX".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCBLOCK".as_ptr().cast_mut()) as i32) != 0
    {
        if isa(e, c"IFCBLOCK".as_ptr().cast_mut()) {
            if !axes(s, &raw mut f, link_to(s, e, 0)) {
                return;
            }
        } else {
            f.start = transform(f, coords(arg(link_to(s, e, 0), 0), (*s).scale));
        }
        let x: f64 = real(arg(e, 1)) * (*s).scale;
        let y: f64 = real(arg(e, 2)) * (*s).scale;
        let z: f64 = real(arg(e, 3)) * (*s).scale;
        {
            let mut i: i32 = 0;
            while i < 8 {
                body_point(
                    s,
                    b,
                    transform(
                        f,
                        V3 {
                            x: if (i & 1) != 0 { x } else { 0.0f64 },
                            y: if (i & 2) != 0 { y } else { 0.0f64 },
                            z: if (i & 4) != 0 { z } else { 0.0f64 },
                        },
                    ),
                );
                i += 1;
            }
        }
    }
    {
        let mut t: *mut Token = if !parts.is_null() {
            parts.offset(1isize)
        } else {
            null_mut::<Token>()
        };
        'cycle3: while (!t.is_null() && t < parts.offset((*parts).span as isize)) {
            {
                if (*s).budget == 0 || ((*b).failed as i32) != 0 {
                    break 'cycle3;
                }
                body_item(s, lookup(s, t), f, b, depth + 1);
            }
            {
                let place = &raw mut t;
                *place = (*place).offset((*t).span as isize);
                *place
            };
        }
    }
}

unsafe fn rep_priority(rep: *mut Item) -> i32 {
    let name: *mut Token = arg(rep, 1);
    if (eq(name, c"'Body'".as_ptr().cast_mut()) as i32) != 0
        || (eq(name, c"'Facetation'".as_ptr().cast_mut()) as i32) != 0
        || (eq(name, c"'Brep'".as_ptr().cast_mut()) as i32) != 0
        || (eq(name, c"'Mesh'".as_ptr().cast_mut()) as i32) != 0
        || (eq(name, c"'Surface'".as_ptr().cast_mut()) as i32) != 0
    {
        return 0;
    }
    if eq(name, c"'Box'".as_ptr().cast_mut()) {
        return 1;
    }
    if (eq(name, c"'Axis'".as_ptr().cast_mut()) as i32) != 0
        || (eq(name, c"'FootPrint'".as_ptr().cast_mut()) as i32) != 0
        || (eq(name, c"'Plan'".as_ptr().cast_mut()) as i32) != 0
        || (eq(name, c"'Annotation'".as_ptr().cast_mut()) as i32) != 0
        || (eq(name, c"'Profile'".as_ptr().cast_mut()) as i32) != 0
    {
        return -1i32;
    }
    return 2;
}

unsafe fn slab_type(e: *mut Item) -> bool {
    return (isa(e, c"IFCSLAB".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCSLABSTANDARDCASE".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCSLABELEMENTEDCASE".as_ptr().cast_mut()) as i32) != 0;
}

unsafe fn pad_type(e: *mut Item) -> bool {
    return ((isa(e, c"IFCFOOTING".as_ptr().cast_mut()) as i32) != 0
        && (eq(arg(e, 8), c".PAD_FOOTING.".as_ptr().cast_mut()) as i32) != 0)
        || (isa(e, c"IFCPILE".as_ptr().cast_mut()) as i32) != 0;
}

unsafe fn read_geometry(s: *mut Step, e: *mut Item, g: *mut Geometry, points: *mut V) -> bool {
    (*g) = Geometry {
        f: identity,
        points: points,
        ..zeroed()
    };
    if !eq(arg(e, 5), c"$".as_ptr().cast_mut())
        && !placement(s, &raw mut (*g).f, link_to(s, e, 5), 0)
    {
        return false;
    }
    if !valid_coord((*g).f.start) {
        return false;
    }
    (*g).f.start.x -= (*s).shift.x;
    (*g).f.start.y += (*s).shift.y;
    (*g).body = (*g).f;
    if slab_type(e) {
        let solid0: *mut Item = geometry(s, e, c"'Body'".as_ptr().cast_mut());
        if (isa(solid0, c"IFCFACETEDBREP".as_ptr().cast_mut()) as i32) != 0
            && (faceted_slab(s, solid0, g) as i32) != 0
        {
            return true;
        }
    }
    let mut b: Body = Body {
        g: g,
        u: unit(flat((*g).f.x)),
        ..zeroed()
    };
    if length(b.u) < 0.5f64 {
        b.u = v(1.0f64, 0.0f64);
    }
    let reps: *mut Token = shape_reps(s, e);
    {
        let mut pass: i32 = 0;
        while pass < 3 && b.total == 0 {
            {
                {
                    let mut t: *mut Token = if !reps.is_null() {
                        reps.offset(1isize)
                    } else {
                        null_mut::<Token>()
                    };
                    'cycle2: while (!t.is_null() && t < reps.offset((*reps).span as isize)) {
                        {
                            if (*s).budget == 0 || (b.failed as i32) != 0 {
                                return false;
                            }
                            let rep: *mut Item = lookup(s, t);
                            if rep_priority(rep) != pass {
                                {
                                    {
                                        let place = &raw mut t;
                                        *place = (*place).offset((*t).span as isize);
                                        *place
                                    };
                                    continue 'cycle2;
                                }
                            }
                            let parts: *mut Token = arg(rep, 3);
                            {
                                let mut item: *mut Token = if !parts.is_null() {
                                    parts.offset(1isize)
                                } else {
                                    null_mut::<Token>()
                                };
                                while (!item.is_null()
                                    && item < parts.offset((*parts).span as isize))
                                {
                                    {
                                        if (*s).budget == 0 || (b.failed as i32) != 0 {
                                            return false;
                                        }
                                        body_item(s, lookup(s, item), (*g).f, &raw mut b, 0);
                                    }
                                    {
                                        let place = &raw mut item;
                                        *place = (*place).offset((*item).span as isize);
                                        *place
                                    };
                                }
                            }
                        }
                        {
                            let place = &raw mut t;
                            *place = (*place).offset((*t).span as isize);
                            *place
                        };
                    }
                }
            }
            pass += 1;
        }
    }
    if (b.failed as i32) != 0 || (*s).budget == 0 {
        return false;
    }
    if b.total == 0 {
        return true;
    }
    if !(*g).profile || (*g).n != b.total {
        (*g).profile = false;
        (*g).holes = null_mut::<Token>();
        (*g).body = (*g).f;
        if b.total > MAX_POINTS {
            (*g).n = 4;
            {
                let mut i: i32 = 0;
                while i < 4 {
                    {
                        let x: f64 = if i == 1 || i == 2 {
                            b.box_.hi.x
                        } else {
                            b.box_.lo.x
                        };
                        let y: f64 = if i >= 2 { b.box_.hi.y } else { b.box_.lo.y };
                        (*points.offset(i as isize)) = add(mul(b.u, x), mul(perp(b.u), y));
                    }
                    i += 1;
                }
            }
        } else {
            (*g).n = convex_outline(points, b.total);
        }
    }
    (*g).height = b.top - b.bottom;
    (*g).body.start.z = b.bottom;
    return (*g).height <= 100000.0f64;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Floor {
    pub source: *mut Item,
    pub data: *mut Json,
    pub elevation: f64,
    pub attribute: f64,
    pub height: f64,
    pub slab: f64,
    pub has_placement: bool,
}
unsafe extern "C" fn by_height(a: *mut c_void, b: *mut c_void) -> i32 {
    let d: f64 = (*(a as *mut Floor)).elevation - (*(b as *mut Floor)).elevation;
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

unsafe fn door_item(e: *mut Item) -> bool {
    return (isa(e, c"IFCDOOR".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCDOORSTANDARDCASE".as_ptr().cast_mut()) as i32) != 0;
}

unsafe fn window_item(e: *mut Item) -> bool {
    return (isa(e, c"IFCWINDOW".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCWINDOWSTANDARDCASE".as_ptr().cast_mut()) as i32) != 0;
}

unsafe fn storeys(s: *mut Step, p: *mut Json, floors: *mut Floor) -> i32 {
    let mut n: i32 = 0;
    let mut used: i32 = 0;
    let mut distinct: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*s).n {
            {
                let e: *mut Item = (*s).items.offset(i as isize);
                if !(*e).level.is_null()
                    && !(*(*e).level).consumed
                    && ((wall_entity(e) as i32) != 0
                        || (isa(e, c"IFCSPACE".as_ptr().cast_mut()) as i32) != 0
                        || (door_item(e) as i32) != 0
                        || (window_item(e) as i32) != 0
                        || ((furnishing(e) as i32) != 0
                            && !eq(arg(e, 6), c"$".as_ptr().cast_mut()))
                        || (isa(e, c"IFCSTAIR".as_ptr().cast_mut()) as i32) != 0
                        || (isa(e, c"IFCRAMP".as_ptr().cast_mut()) as i32) != 0
                        || (isa(e, c"IFCROOF".as_ptr().cast_mut()) as i32) != 0
                        || (pad_type(e) as i32) != 0
                        || ((slab_type(e) as i32) != 0
                            && (!eq(arg(e, 4), c"$".as_ptr().cast_mut())
                                || (eq(arg(e, 8), c".BASESLAB.".as_ptr().cast_mut()) as i32) != 0)))
                {
                    (*(*e).level).consumed = true;
                    used += 1;
                }
                if !isa(e, c"IFCBUILDINGSTOREY".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if n == 256 {
                    return 0;
                }
                let z: f64 = real(arg(e, 9)) * (*s).scale;
                let mut f: Frame = identity;
                let placed: bool = placement(s, &raw mut f, link_to(s, e, 5), 0);
                if !valid_coord(f.start) || fabs(z) > 100000000.0f64 {
                    return 0;
                }
                if n != 0 && fabs(f.start.z - (*floors.offset(0isize)).elevation) > 0.5f64 {
                    distinct = true;
                }
                let h: f64 = real(specification(
                    s,
                    e,
                    null_mut::<i8>(),
                    c"'NetHeight'".as_ptr().cast_mut(),
                )) * (*s).scale;
                (*floors.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Floor {
                    source: e,
                    elevation: f.start.z,
                    attribute: z,
                    height: if h > 0.0f64 && h <= 100000.0f64 {
                        h
                    } else {
                        0.0f64
                    },
                    has_placement: placed,
                    ..zeroed()
                };
            }
            i += 1;
        }
    }
    if n == 0 {
        n += 1;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let l: *mut Floor = floors.offset(i as isize);
                if !(*l).has_placement
                    || (!distinct && !eq(arg((*l).source, 9), c"$".as_ptr().cast_mut()))
                {
                    (*l).elevation = (*l).attribute;
                }
            }
            i += 1;
        }
    }
    qsort(
        floors as *mut c_void,
        n as usize,
        size_of::<Floor>(),
        by_height as *mut c_void,
    );
    let mut kept: i32 = 0;
    let mut base: i32 = 0;
    let own: bool = (eq(
        arg((*s).application, 2),
        c"'Open Architect'".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || !specification(
            s,
            (*s).project,
            c"'O3HD_Plan'".as_ptr().cast_mut(),
            c"'PlanUnits'".as_ptr().cast_mut(),
        )
        .is_null();
    {
        let mut i: i32 = 0;
        'cycle3: while i < n {
            {
                let mut l: Floor = *floors.offset(i as isize);
                if !own && used != 0 && !l.source.is_null() && !(*l.source).consumed {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if (kept != 0
                    && l.elevation - (*floors.offset((kept - 1) as isize)).elevation
                        < (if (own as i32) != 0 { 0.01f64 } else { 12.0f64 }))
                {
                    if !l.source.is_null() {
                        (*l.source).obj = (*floors.offset((kept - 1) as isize)).data;
                    }
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                l.data = create(p, c"levels".as_ptr().cast_mut(), null_mut::<i8>());
                let mut name: [i8; 1024] = [0; 1024];
                label(arg(l.source, 2), &raw mut name as *mut i8);
                if (*(&raw mut name as *mut i8)) == 0 {
                    label(arg(l.source, 7), &raw mut name as *mut i8);
                }
                if (*(&raw mut name as *mut i8)) == 0 {
                    snprintf(
                        &raw mut name as *mut i8,
                        size_of::<[i8; 1024]>(),
                        c"Floor %d".as_ptr().cast_mut(),
                        kept + 1,
                    );
                }
                setstr(
                    l.data,
                    c"name".as_ptr().cast_mut(),
                    &raw mut name as *mut i8,
                );
                read_id(l.data, l.source, c"ifcGuid".as_ptr().cast_mut());
                if !l.source.is_null() {
                    (*l.source).obj = l.data;
                }
                if (kept != 0
                    && fabs(l.elevation)
                        < fabs((*floors.offset(base as isize)).elevation) - 1e-06f64)
                {
                    base = kept;
                }
                (*floors.offset({
                    let place = &raw mut kept;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = l;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < kept {
            {
                setstr(
                    (*floors.offset(i as isize)).data,
                    c"kind".as_ptr().cast_mut(),
                    if i < base {
                        c"basement".as_ptr().cast_mut()
                    } else {
                        c"floor".as_ptr().cast_mut()
                    },
                );
                setnum(
                    (*floors.offset(i as isize)).data,
                    c"elevation".as_ptr().cast_mut(),
                    (*floors.offset(i as isize)).elevation
                        - (*floors.offset(base as isize)).elevation,
                );
            }
            i += 1;
        }
    }
    return kept;
}

unsafe fn floor_of(e: *mut Item, floors: *mut Floor, n: i32, z: f64) -> *mut Floor {
    let mut best: *mut Floor = floors;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                if !(*e).level.is_null()
                    && ((*floors.offset(i as isize)).source == (*e).level
                        || (*floors.offset(i as isize)).data == (*(*e).level).obj)
                {
                    return floors.offset(i as isize);
                }
                if ((*floors.offset(i as isize)).elevation <= z + 6.0f64) {
                    best = floors.offset(i as isize);
                }
            }
            i += 1;
        }
    }
    return best;
}

unsafe extern "C" fn by_measure(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = *(a as *mut f64);
    let y: f64 = *(b as *mut f64);
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn common_measure(values: *mut f64, n: i32) -> f64 {
    if n == 0 {
        return 0.0f64;
    }
    qsort(
        values as *mut c_void,
        n as usize,
        size_of::<f64>(),
        by_measure as *mut c_void,
    );
    let mut value: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        let mut best: i32 = 0;
        while i < n {
            let mut j: i32 = i + 1;
            while (j < n
                && fabs((*values.offset(j as isize)) - (*values.offset(i as isize))) < 0.001f64)
            {
                j += 1;
            }
            if j - i > best {
                best = j - i;
                value = *values.offset(i as isize);
            }
            i = j;
        }
    }
    return value;
}

unsafe fn heights(p: *mut Json, floors: *mut Floor, n: i32) {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let cfg: *mut Json = settings(p);
    let values: *mut f64 = (resize(
        null_mut::<c_void>(),
        (((count(walls) as usize) + 1usize) * size_of::<f64>()),
    ) as *mut f64);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let l: *mut Floor = floors.offset(i as isize);
                let mut k: i32 = 0;
                {
                    let mut j: i32 = 0;
                    while j < count(walls) {
                        {
                            let w: *mut Json = at(walls, j);
                            if (is(w, c"levelId".as_ptr().cast_mut(), id((*l).data)) as i32) != 0
                                && !is(
                                    w,
                                    c"kind".as_ptr().cast_mut(),
                                    c"railing".as_ptr().cast_mut(),
                                )
                                && num(w, c"height".as_ptr().cast_mut()) > 6.0f64
                            {
                                (*values.offset({
                                    let place = &raw mut k;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = num(w, c"height".as_ptr().cast_mut());
                            }
                        }
                        j += 1;
                    }
                }
                let mut h: f64 = if (*l).height > 0.0f64 {
                    (*l).height
                } else {
                    common_measure(values, k)
                };
                if h < 1.0f64 {
                    h = 96.0f64;
                }
                if i + 1 < n {
                    let delta: f64 = (*l.offset(1isize)).elevation - (*l).elevation;
                    if delta > 1.0f64 && delta <= 100000.0f64 {
                        if (*l).height > 0.0f64 && h <= delta {
                            (*l.offset(1isize)).slab = delta - h;
                        } else if (*l.offset(1isize)).slab <= 0.0f64
                            || (*l.offset(1isize)).slab >= delta
                        {
                            (*l.offset(1isize)).slab = if h <= delta && delta - h <= 36.0f64 {
                                (delta - h)
                            } else {
                                fmin(12.0f64, delta * 0.12f64)
                            };
                        }
                        h = delta - (*l.offset(1isize)).slab;
                    }
                }
                setnum((*l).data, c"height".as_ptr().cast_mut(), h);
                setnum(
                    (*l).data,
                    c"floorThickness".as_ptr().cast_mut(),
                    if (*l).slab > 0.0f64 || i != 0 {
                        (*l).slab
                    } else {
                        12.0f64
                    },
                );
                if (is(
                    (*l).data,
                    c"kind".as_ptr().cast_mut(),
                    c"floor".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && get(cfg, c"ceilingHeight".as_ptr().cast_mut()).is_null()
                {
                    setnum(cfg, c"ceilingHeight".as_ptr().cast_mut(), h);
                }
            }
            i += 1;
        }
    }
    restack(p);
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let mut k: i32 = 0;
                {
                    let mut j: i32 = 0;
                    while j < count(walls) {
                        {
                            let w: *mut Json = at(walls, j);
                            if !get(w, c"_external".as_ptr().cast_mut()).is_null()
                                && (flag(w, c"_external".as_ptr().cast_mut()) as i32)
                                    == ((i != 0) as i32)
                            {
                                (*values.offset({
                                    let place = &raw mut k;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = num(w, c"thickness".as_ptr().cast_mut());
                            }
                        }
                        j += 1;
                    }
                }
                let width: f64 = common_measure(values, k);
                if width > 0.0f64 {
                    setnum(
                        cfg,
                        if i != 0 {
                            c"exteriorWallThickness".as_ptr().cast_mut()
                        } else {
                            c"interiorWallThickness".as_ptr().cast_mut()
                        },
                        width,
                    );
                }
                {
                    let mut j: i32 = 0;
                    'cycle5: while j < count(walls) {
                        {
                            let w: *mut Json = at(walls, j);
                            if get(w, c"_external".as_ptr().cast_mut()).is_null()
                                || (flag(w, c"_external".as_ptr().cast_mut()) as i32)
                                    != ((i != 0) as i32)
                            {
                                {
                                    j += 1;
                                    continue 'cycle5;
                                }
                            }
                            if ((*text(w, c"typeId".as_ptr().cast_mut()) as i32) != 0
                                && fabs(width - num(w, c"thickness".as_ptr().cast_mut()))
                                    < 0.001f64)
                            {
                                setstr(
                                    cfg,
                                    if i != 0 {
                                        c"exteriorWallType".as_ptr().cast_mut()
                                    } else {
                                        c"interiorWallType".as_ptr().cast_mut()
                                    },
                                    text(w, c"typeId".as_ptr().cast_mut()),
                                );
                            }
                            unset(w, c"_external".as_ptr().cast_mut());
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(values as *mut c_void);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Extents {
    pub center: V,
    pub u: V,
    pub width: f64,
    pub depth: f64,
}
unsafe fn extents(g: Geometry, u: V) -> Extents {
    let side: V = perp(u);
    let mut b: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < g.n {
            include(
                &raw mut b,
                v(
                    dot(*g.points.offset(i as isize), u),
                    dot(*g.points.offset(i as isize), side),
                ),
            );
            i += 1;
        }
    }
    let c: V = mul(add(b.lo, b.hi), 0.5f64);
    return Extents {
        center: add(mul(u, c.x), mul(side, c.y)),
        u: u,
        width: b.hi.x - b.lo.x,
        depth: b.hi.y - b.lo.y,
    };
}

unsafe fn wall_entity(e: *mut Item) -> bool {
    return (isa(e, c"IFCWALL".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCWALLSTANDARDCASE".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCWALLELEMENTEDCASE".as_ptr().cast_mut()) as i32) != 0
        || ((isa(e, c"IFCRAILING".as_ptr().cast_mut()) as i32) != 0
            && !eq(arg(e, 8), c".HANDRAIL.".as_ptr().cast_mut())
            && !eq(arg(e, 4), c"'Deck Rail'".as_ptr().cast_mut())
            && !eq(arg(e, 4), c"'FENCE'".as_ptr().cast_mut()));
}

unsafe fn read_control_points(s: *mut Step, list: *mut Token, survey: bool) -> *mut Json {
    let a: *mut Json = node(ARRAY);
    let size: i32 = if (survey as i32) != 0 { 3 } else { 2 };
    let mut k: i32 = 0;
    let mut x: [f64; 3] = [0.0; 3];
    {
        let mut t: *mut Token = if !list.is_null() {
            list.offset(1isize)
        } else {
            null_mut::<Token>()
        };
        while (!t.is_null() && t < list.offset((*list).span as isize)) {
            {
                if (*s).budget == 0
                    || (*s).vertices > 100000
                    || !eq(t, c"IFCLENGTHMEASURE".as_ptr().cast_mut())
                {
                    drop(a);
                    return null_mut::<Json>();
                }
                (*s).budget -= 1;
                (*(&raw mut x as *mut f64).offset({
                    let place = &raw mut k;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = real(t) * (*s).scale;
                if k == size {
                    if count(a) >= MAX_POINTS {
                        drop(a);
                        return null_mut::<Json>();
                    }
                    let q: V = sub(
                        v(
                            *(&raw mut x as *mut f64).offset(0isize),
                            *(&raw mut x as *mut f64).offset(1isize),
                        ),
                        (*s).shift,
                    );
                    if fabs(q.x) > 10000000.0f64
                        || fabs(q.y) > 10000000.0f64
                        || fabs(*(&raw mut x as *mut f64).offset(2isize)) > 10000000.0f64
                    {
                        drop(a);
                        return null_mut::<Json>();
                    }
                    if survey {
                        let sample: *mut Json = push(a, node(OBJECT));
                        assign_entity_id(sample, c"points".as_ptr().cast_mut());
                        setpt(sample, c"p".as_ptr().cast_mut(), q);
                        setnum(
                            sample,
                            c"z".as_ptr().cast_mut(),
                            *(&raw mut x as *mut f64).offset(2isize),
                        );
                    } else {
                        push(a, point(q));
                    }
                    k = 0;
                    (*s).vertices += 1;
                }
            }
            {
                let place = &raw mut t;
                *place = (*place).offset((*t).span as isize);
                *place
            };
        }
    }
    if k != 0 || count(a) == 0 {
        drop(a);
        return null_mut::<Json>();
    }
    return a;
}

unsafe fn read_design(s: *mut Step, e: *mut Item, o: *mut Json, spec: Design) -> bool {
    let mut name: [i8; 1024] = [0; 1024];
    {
        let mut i: i32 = (*e).associations;
        'cycle1: while i != 0 && (*s).budget > 0 {
            {
                (*s).budget -= 1;
                let ps: *mut Item = (*(*s).links.offset((i - 1) as isize)).set;
                if !isa(ps, c"IFCPROPERTYSET".as_ptr().cast_mut()) {
                    {
                        i = (*(*s).links.offset((i - 1) as isize)).next;
                        continue 'cycle1;
                    }
                }
                label(arg(ps, 2), &raw mut name as *mut i8);
                if !(strcmp(&raw mut name as *mut i8, spec.name) == 0) {
                    {
                        i = (*(*s).links.offset((i - 1) as isize)).next;
                        continue 'cycle1;
                    }
                }
                let values: *mut Token = arg(ps, 4);
                let mut n: i32 = 0;
                {
                    let mut t: *mut Token = if !values.is_null() {
                        values.offset(1isize)
                    } else {
                        null_mut::<Token>()
                    };
                    'cycle2: while (!t.is_null() && t < values.offset((*values).span as isize)) {
                        {
                            if {
                                let place = &raw mut n;
                                *place += 1;
                                *place
                            } > 64
                                || (*s).budget == 0
                            {
                                break 'cycle2;
                            }
                            let prop: *mut Item = lookup(s, t);
                            label(arg(prop, 0), &raw mut name as *mut i8);
                            let data: *mut Token = arg(prop, 2);
                            if isa(prop, c"IFCPROPERTYLISTVALUE".as_ptr().cast_mut()) {
                                let terrain: bool = strcmp(spec.name, terrain_design.name) == 0;
                                let survey: bool = (terrain as i32) != 0
                                    && strcmp(
                                        &raw mut name as *mut i8,
                                        c"Survey".as_ptr().cast_mut(),
                                    ) == 0;
                                let path: bool =
                                    strcmp(&raw mut name as *mut i8, c"Path".as_ptr().cast_mut())
                                        == 0
                                        && (strcmp(spec.name, paving_design.name) == 0
                                            || strcmp(spec.name, fence_design.name) == 0);
                                if ((terrain as i32) != 0
                                    && strcmp(
                                        &raw mut name as *mut i8,
                                        c"Perimeter".as_ptr().cast_mut(),
                                    ) == 0)
                                    || (survey as i32) != 0
                                    || (path as i32) != 0
                                {
                                    let q: *mut Json = read_control_points(s, data, survey);
                                    if count(q)
                                        >= (if (survey as i32) != 0 {
                                            1
                                        } else {
                                            (if (path as i32) != 0 { 2 } else { 3 })
                                        })
                                    {
                                        put(
                                            o,
                                            if (survey as i32) != 0 {
                                                c"points".as_ptr().cast_mut()
                                            } else {
                                                (if (path as i32) != 0 {
                                                    c"pts".as_ptr().cast_mut()
                                                } else {
                                                    c"perimeter".as_ptr().cast_mut()
                                                })
                                            },
                                            q,
                                        );
                                    } else {
                                        drop(q);
                                    }
                                }
                                {
                                    {
                                        let place = &raw mut t;
                                        *place = (*place).offset((*t).span as isize);
                                        *place
                                    };
                                    continue 'cycle2;
                                }
                            }
                            if !isa(prop, c"IFCPROPERTYSINGLEVALUE".as_ptr().cast_mut()) {
                                {
                                    {
                                        let place = &raw mut t;
                                        *place = (*place).offset((*t).span as isize);
                                        *place
                                    };
                                    continue 'cycle2;
                                }
                            }
                            let mut fields: *mut i8 = spec.fields;
                            if strcmp(spec.name, paving_design.name) == 0
                                && strcmp(&raw mut name as *mut i8, c"smooth".as_ptr().cast_mut())
                                    == 0
                            {
                                strcpy(&raw mut name as *mut i8, c"spline".as_ptr().cast_mut());
                            }
                            let mut key: [i8; 64] = [0; 64];
                            let mut kind: i8 = 0;
                            'cycle3: while ({
                                let value = design_field(&raw mut fields, &raw mut key as *mut i8);
                                kind = value;
                                value
                            } as i32)
                                != 0
                            {
                                if !(strcmp(&raw mut name as *mut i8, &raw mut key as *mut i8) == 0)
                                {
                                    {
                                        continue 'cycle3;
                                    }
                                }
                                let mut v0: *mut Json = null_mut::<Json>();
                                if ((kind as i32) == 100
                                    && (eq(data, c"IFCLENGTHMEASURE".as_ptr().cast_mut()) as i32)
                                        != 0)
                                    || ((kind as i32) == 114
                                        && (eq(data, c"IFCREAL".as_ptr().cast_mut()) as i32) != 0)
                                {
                                    let mut x: f64 = real(data)
                                        * (if (kind as i32) == 100 {
                                            (*s).scale
                                        } else {
                                            1.0f64
                                        });
                                    if strcmp(&raw mut key as *mut i8, c"x".as_ptr().cast_mut())
                                        == 0
                                        || strcmp(
                                            &raw mut key as *mut i8,
                                            c"baseA.x".as_ptr().cast_mut(),
                                        ) == 0
                                        || strcmp(
                                            &raw mut key as *mut i8,
                                            c"baseB.x".as_ptr().cast_mut(),
                                        ) == 0
                                    {
                                        x -= (*s).shift.x;
                                    }
                                    if strcmp(&raw mut key as *mut i8, c"y".as_ptr().cast_mut())
                                        == 0
                                        || strcmp(
                                            &raw mut key as *mut i8,
                                            c"baseA.y".as_ptr().cast_mut(),
                                        ) == 0
                                        || strcmp(
                                            &raw mut key as *mut i8,
                                            c"baseB.y".as_ptr().cast_mut(),
                                        ) == 0
                                    {
                                        x -= (*s).shift.y;
                                    }
                                    if fabs(x) > 10000000.0f64 {
                                        break 'cycle3;
                                    }
                                    v0 = node(NUMBER);
                                    (*v0).number = x;
                                } else if (kind as i32) == 98
                                    && (eq(data, c"IFCBOOLEAN".as_ptr().cast_mut()) as i32) != 0
                                {
                                    v0 = node(J_BOOL);
                                    (*v0).number =
                                        eq(unpack(data), c".T.".as_ptr().cast_mut()) as i32 as f64;
                                } else if (kind as i32) == 115
                                    && (eq(data, c"IFCLABEL".as_ptr().cast_mut()) as i32) != 0
                                {
                                    let mut caption: [i8; 1024] = [0; 1024];
                                    label(unpack(data), &raw mut caption as *mut i8);
                                    v0 = string_value(&raw mut caption as *mut i8);
                                }
                                if !v0.is_null() {
                                    assign_property(o, &raw mut key as *mut i8, v0);
                                }
                                break 'cycle3;
                            }
                        }
                        {
                            let place = &raw mut t;
                            *place = (*place).offset((*t).span as isize);
                            *place
                        };
                    }
                }
                return true;
            }
            i = (*(*s).links.offset((i - 1) as isize)).next;
        }
    }
    return false;
}

unsafe fn read_layer(s: *mut Step, layer: *mut Item, i: i32, width: f64) -> *mut Json {
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct IfcRecord3541 {
        pub match_: *mut i8,
        pub id: *mut i8,
        pub role: *mut i8,
    }
    static mut rules: [IfcRecord3541; 13] = unsafe {
        [IfcRecord3541 { match_: c" air |cavity|air gap|airspace".as_ptr().cast_mut(), id: c"default".as_ptr().cast_mut(), role: c"air".as_ptr().cast_mut() }, IfcRecord3541 { match_: c"brick".as_ptr().cast_mut(), id: c"brick-red".as_ptr().cast_mut(), role: c"cladding".as_ptr().cast_mut() }, IfcRecord3541 { match_: c"stone|veneer".as_ptr().cast_mut(), id: c"stone-ledgestone".as_ptr().cast_mut(), role: c"cladding".as_ptr().cast_mut() }, IfcRecord3541 { match_: c"stucco|render".as_ptr().cast_mut(), id: c"stucco-white".as_ptr().cast_mut(), role: c"cladding".as_ptr().cast_mut() }, IfcRecord3541 { match_: c"siding|cladding|clapboard|weatherboard|shingle".as_ptr().cast_mut(), id: c"siding-lap-white".as_ptr().cast_mut(), role: c"cladding".as_ptr().cast_mut() }, IfcRecord3541 { match_: c"gypsum|drywall|plasterboard|gyp|sheetrock|plaster".as_ptr().cast_mut(), id: c"drywall".as_ptr().cast_mut(), role: c"standard".as_ptr().cast_mut() }, IfcRecord3541 { match_: c"insul|mineral wool|rockwool|rock wool|glass wool|glasswool|batt|eps|xps|polystyrene|foam".as_ptr().cast_mut(), id: c"insulation".as_ptr().cast_mut(), role: c"standard".as_ptr().cast_mut() }, IfcRecord3541 { match_: c"osb|oriented strand".as_ptr().cast_mut(), id: c"osb".as_ptr().cast_mut(), role: c"standard".as_ptr().cast_mut() }, IfcRecord3541 { match_: c"plywood|sheathing".as_ptr().cast_mut(), id: c"plywood".as_ptr().cast_mut(), role: c"standard".as_ptr().cast_mut() }, IfcRecord3541 { match_: c"membrane|wrap|vapor|vapour|barrier|tyvek".as_ptr().cast_mut(), id: c"house-wrap".as_ptr().cast_mut(), role: c"standard".as_ptr().cast_mut() }, IfcRecord3541 { match_: c"stud|timber|wood|lumber|framing|softwood".as_ptr().cast_mut(), id: c"lumber-spf".as_ptr().cast_mut(), role: c"framing".as_ptr().cast_mut() }, IfcRecord3541 { match_: c"cmu|concrete block|masonry|block".as_ptr().cast_mut(), id: c"block-concrete".as_ptr().cast_mut(), role: c"framing".as_ptr().cast_mut() }, IfcRecord3541 { match_: c"concrete|cement".as_ptr().cast_mut(), id: c"concrete".as_ptr().cast_mut(), role: c"framing".as_ptr().cast_mut() }]
    };
    let mut name: [i8; 1024] = [0; 1024];
    let mut material: [i8; 1024] = [0; 1024];
    let mut role: [i8; 1024] = [0; 1024];
    let mut key: [i8; 2056] = [0; 2056];
    label(arg(link_to(s, layer, 0), 0), &raw mut material as *mut i8);
    label(arg(layer, 3), &raw mut name as *mut i8);
    label(arg(layer, 5), &raw mut role as *mut i8);
    if (*(&raw mut name as *mut i8)) == 0 {
        if (*(&raw mut material as *mut i8)) != 0 {
            strcpy(&raw mut name as *mut i8, &raw mut material as *mut i8);
        } else {
            snprintf(
                &raw mut name as *mut i8,
                size_of::<[i8; 1024]>(),
                c"Layer %d".as_ptr().cast_mut(),
                i + 1,
            );
        }
    }
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 2056]>(),
        c" %s %s ".as_ptr().cast_mut(),
        &raw mut name as *mut i8,
        &raw mut material as *mut i8,
    );
    let mut mat: *mut i8 = c"default".as_ptr().cast_mut();
    let mut use_: *mut i8 = c"standard".as_ptr().cast_mut();
    {
        let mut j: i32 = 0;
        'cycle1: while (j
            < ((size_of::<[IfcRecord3541; 13]>() / size_of::<IfcRecord3541>()) as i32))
        {
            if has_term(
                &raw mut key as *mut i8,
                (*(&raw mut rules as *mut IfcRecord3541).offset(j as isize)).match_,
            ) {
                mat = (*(&raw mut rules as *mut IfcRecord3541).offset(j as isize)).id;
                use_ = (*(&raw mut rules as *mut IfcRecord3541).offset(j as isize)).role;
                break 'cycle1;
            }
            j += 1;
        }
    }
    let lib: *mut Json = get(app.lib.data, c"materials".as_ptr().cast_mut());
    if (*(&raw mut material as *mut i8)) != 0 {
        {
            let mut j: i32 = 0;
            'cycle2: while j < count(lib) {
                {
                    let m: *mut Json = at(lib, j);
                    if _stricmp(
                        text(m, c"name".as_ptr().cast_mut()),
                        &raw mut material as *mut i8,
                    ) == 0
                        && (*id(m) as i32) != 0
                    {
                        mat = id(m);
                        break 'cycle2;
                    }
                }
                j += 1;
            }
        }
    }
    if strcmp(&raw mut role as *mut i8, c"framing".as_ptr().cast_mut()) == 0
        || strcmp(&raw mut role as *mut i8, c"cladding".as_ptr().cast_mut()) == 0
        || strcmp(&raw mut role as *mut i8, c"air".as_ptr().cast_mut()) == 0
        || strcmp(&raw mut role as *mut i8, c"standard".as_ptr().cast_mut()) == 0
    {
        use_ = &raw mut role as *mut i8;
    }
    if eq(arg(layer, 2), c".T.".as_ptr().cast_mut()) {
        use_ = c"air".as_ptr().cast_mut();
    }
    if i != 0 && strcmp(use_, c"cladding".as_ptr().cast_mut()) == 0 {
        use_ = c"standard".as_ptr().cast_mut();
    }
    let l: *mut Json = node(OBJECT);
    setstr(l, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
    setstr(l, c"material".as_ptr().cast_mut(), mat);
    setstr(l, c"role".as_ptr().cast_mut(), use_);
    setnum(l, c"thickness".as_ptr().cast_mut(), width);
    if strcmp(mat, c"insulation".as_ptr().cast_mut()) == 0 {
        setbool(l, c"insulation".as_ptr().cast_mut(), true);
    }
    if strcmp(use_, c"framing".as_ptr().cast_mut()) == 0
        && strcmp(mat, c"lumber-spf".as_ptr().cast_mut()) == 0
    {
        setstr(
            l,
            c"stud".as_ptr().cast_mut(),
            if width > 4.5f64 {
                c"2x6".as_ptr().cast_mut()
            } else {
                c"2x4".as_ptr().cast_mut()
            },
        );
        setnum(l, c"spacing".as_ptr().cast_mut(), 16.0f64);
    }
    return l;
}

unsafe fn read_assembly(
    s: *mut Step,
    p: *mut Json,
    e: *mut Item,
    usage: *mut *mut Item,
    thickness: *mut f64,
) -> *mut Json {
    let mut set: *mut Item = (*e).material;
    if set.is_null() && !(*e).instance_type.is_null() {
        set = (*(*e).instance_type).material;
    }
    if (isa(set, c"IFCMATERIALLAYERSETUSAGE".as_ptr().cast_mut()) as i32) != 0
        || (isa(set, c"IFCMATERIALLAYERSETUSAGETAPERING".as_ptr().cast_mut()) as i32) != 0
    {
        (*usage) = set;
        set = link_to(s, set, 0);
    }
    if set.is_null() || !isa(set, c"IFCMATERIALLAYERSET".as_ptr().cast_mut()) {
        return null_mut::<Json>();
    }
    if !(*set).obj.is_null() {
        (*thickness) = type_width((*set).obj);
        return (*set).obj;
    }
    let list: *mut Token = arg(set, 0);
    let mut total: f64 = 0.0f64;
    let mut layers: [*mut Item; 128] = [null_mut::<Item>(); 128];
    let mut n: i32 = 0;
    {
        let mut t: *mut Token = if !list.is_null() {
            list.offset(1isize)
        } else {
            null_mut::<Token>()
        };
        'cycle1: while (!t.is_null() && t < list.offset((*list).span as isize)) {
            {
                if ((*s).budget == 0
                    || n >= ((size_of::<[*mut Item; 128]>() / size_of::<*mut Item>()) as i32))
                {
                    return null_mut::<Json>();
                }
                let layer: *mut Item = lookup(s, t);
                if !isa(layer, c"IFCMATERIALLAYER".as_ptr().cast_mut())
                    && !isa(layer, c"IFCMATERIALLAYERWITHOFFSETS".as_ptr().cast_mut())
                {
                    {
                        {
                            let place = &raw mut t;
                            *place = (*place).offset((*t).span as isize);
                            *place
                        };
                        continue 'cycle1;
                    }
                }
                let x: f64 = real(arg(layer, 1)) * (*s).scale;
                if x < 0.0f64 || x > 2000.0f64 {
                    return null_mut::<Json>();
                }
                (*(&raw mut layers as *mut *mut Item).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = layer;
                total += x;
            }
            {
                let place = &raw mut t;
                *place = (*place).offset((*t).span as isize);
                *place
            };
        }
    }
    if total < 0.01f64 || total > 2000.0f64 {
        return null_mut::<Json>();
    }
    (*thickness) = total;
    if n < 2
        || count(get(p, c"wallTypes".as_ptr().cast_mut())) >= 1024
        || (*s).vertices > 100000 - n
    {
        return null_mut::<Json>();
    }
    (*s).vertices += n;
    let mut name: [i8; 1024] = [0; 1024];
    let mut key: [i8; 64] = [0; 64];
    label(arg(set, 1), &raw mut name as *mut i8);
    if (*(&raw mut name as *mut i8)) == 0 {
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 1024]>(),
            c"Imported Wall %.0f mm".as_ptr().cast_mut(),
            total * 25.4f64,
        );
    }
    let type_: *mut Json = node(OBJECT);
    let stack: *mut Json = put(type_, c"layers".as_ptr().cast_mut(), node(ARRAY));
    let mut main: i32 = -1i32;
    let mut widest: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let layer: *mut Item = *(&raw mut layers as *mut *mut Item).offset(i as isize);
                let l: *mut Json = push(
                    stack,
                    read_layer(s, layer, i, real(arg(layer, 1)) * (*s).scale),
                );
                if (main < 0
                    && (is(
                        l,
                        c"role".as_ptr().cast_mut(),
                        c"framing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0)
                {
                    main = i;
                }
                if num(l, c"thickness".as_ptr().cast_mut())
                    > num(at(stack, widest), c"thickness".as_ptr().cast_mut())
                {
                    widest = i;
                }
            }
            i += 1;
        }
    }
    if main < 0 {
        main = widest;
        if is(
            at(stack, main),
            c"role".as_ptr().cast_mut(),
            c"standard".as_ptr().cast_mut(),
        ) {
            setstr(
                at(stack, main),
                c"role".as_ptr().cast_mut(),
                c"framing".as_ptr().cast_mut(),
            );
        }
    }
    setnum(type_, c"main".as_ptr().cast_mut(), main as f64);
    setstr(type_, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
    let stamp: u64 = json_stamp(0u64, type_);
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 64]>(),
        c"ifc-%016llx".as_ptr().cast_mut(),
        stamp,
    );
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let old: *mut Json = find_id(types, &raw mut key as *mut i8);
    if !old.is_null() {
        drop(type_);
        (*set).obj = old;
        return old;
    }
    setstr(type_, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
    (*set).obj = push(types, type_);
    return type_;
}

unsafe fn long_direction(g: Geometry) -> V {
    if g.n < 2 {
        return v(1.0f64, 0.0f64);
    }
    let h: *mut V = (resize(null_mut::<c_void>(), ((g.n as usize) * size_of::<V>())) as *mut V);
    memcpy(
        h as *mut c_void,
        g.points as *mut c_void,
        ((g.n as usize) * size_of::<V>()),
    );
    let n: i32 = convex_outline(h, g.n);
    let mut best: f64 = f64::INFINITY;
    let mut d: V = unit(sub(*g.points.offset(1isize), *g.points.offset(0isize)));
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let u: V = unit(sub(
                    *h.offset(((i + 1) % n) as isize),
                    *h.offset(i as isize),
                ));
                let b: Extents = extents(g, u);
                if b.width * b.depth >= best - 1e-07f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                best = b.width * b.depth;
                d = if b.depth > b.width { perp(u) } else { u };
            }
            i += 1;
        }
    }
    free(h as *mut c_void);
    if dot(d, flat(g.f.x)) < (-1e-06f64)
        || (fabs(dot(d, flat(g.f.x))) < 1e-06f64 && dot(d, flat(g.f.y)) < 0.0f64)
    {
        d = mul(d, -1i32 as f64);
    }
    return d;
}

unsafe fn mid_span(g: Geometry, u: V, a: *mut V, b: *mut V) {
    let box0: Extents = extents(g, u);
    let mut lo: f64 = f64::INFINITY;
    let mut hi: f64 = -f64::INFINITY;
    if g.profile {
        {
            let mut i: i32 = 0;
            'cycle1: while i < g.n {
                {
                    let first: V = sub(*g.points.offset(i as isize), box0.center);
                    let last: V = sub(*g.points.offset(((i + 1) % g.n) as isize), box0.center);
                    let x: f64 = cross(u, first);
                    let y: f64 = cross(u, last);
                    if (x > 1e-07f64 && y > 1e-07f64)
                        || (x < (-1e-07f64) && y < (-1e-07f64))
                        || fabs(x - y) < 1e-09f64
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let s0: f64 = dot(add(first, mul(sub(last, first), x / (x - y))), u);
                    lo = fmin(lo, s0);
                    hi = fmax(hi, s0);
                }
                i += 1;
            }
        }
    }
    if hi <= lo {
        lo = (-box0.width) * 0.5f64;
        hi = box0.width * 0.5f64;
    }
    (*a) = add(box0.center, mul(u, lo));
    (*b) = add(box0.center, mul(u, hi));
}

unsafe fn wall_path(s: *mut Step, e: *mut Item, g: Geometry, q: *mut V) -> i32 {
    let list: *mut Token = shape_reps(s, e);
    let mut path: Curve = zeroed::<Curve>();
    {
        let mut t: *mut Token = if !list.is_null() {
            list.offset(1isize)
        } else {
            null_mut::<Token>()
        };
        'cycle1: while (!t.is_null() && t < list.offset((*list).span as isize)) {
            {
                if (*s).budget == 0 {
                    break 'cycle1;
                }
                let rep: *mut Item = lookup(s, t);
                if !eq(arg(rep, 1), c"'Axis'".as_ptr().cast_mut()) {
                    {
                        {
                            let place = &raw mut t;
                            *place = (*place).offset((*t).span as isize);
                            *place
                        };
                        continue 'cycle1;
                    }
                }
                let parts: *mut Token = arg(rep, 3);
                {
                    let mut part: *mut Token = if !parts.is_null() {
                        parts.offset(1isize)
                    } else {
                        null_mut::<Token>()
                    };
                    'cycle2: while (!part.is_null() && part < parts.offset((*parts).span as isize))
                    {
                        {
                            if (*s).budget == 0 || (path.failed as i32) != 0 {
                                break 'cycle2;
                            }
                            curve_items(s, lookup(s, part), g.f, &raw mut path, 0);
                        }
                        {
                            let place = &raw mut part;
                            *place = (*place).offset((*part).span as isize);
                            *place
                        };
                    }
                }
                break 'cycle1;
            }
            {
                let place = &raw mut t;
                *place = (*place).offset((*t).span as isize);
                *place
            };
        }
    }
    let mut n: i32 = 0;
    if !path.failed {
        {
            let mut i: i32 = 0;
            while i < path.n {
                {
                    let a: V = flat(*path.points.offset(i as isize));
                    if n == 0 || dist(*q.offset((n - 1) as isize), a) > 1e-05f64 {
                        (*q.offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = a;
                    }
                }
                i += 1;
            }
        }
    }
    free(path.points as *mut c_void);
    return n;
}

unsafe fn import_wall(
    s: *mut Step,
    p: *mut Json,
    e: *mut Item,
    g: Geometry,
    floor0: *mut Floor,
    axis: *mut V,
) -> bool {
    let mut n: i32 = wall_path(s, e, g, axis);
    if n < 2 && g.n < 2 {
        return false;
    }
    let mut usage: *mut Item = null_mut::<Item>();
    let mut total: f64 = 0.0f64;
    let mut type_: *mut Json = read_assembly(s, p, e, &raw mut usage, &raw mut total);
    let sign: f64 = (if (eq(arg(usage, 2), c".NEGATIVE.".as_ptr().cast_mut()) as i32) != 0 {
        (-1i32)
    } else {
        1
    }) as f64;
    let mut a: V = if n >= 2 {
        (*axis.offset(0isize))
    } else {
        (*g.points.offset(0isize))
    };
    let mut b: V = if n >= 2 {
        (*axis.offset((n - 1) as isize))
    } else {
        (*g.points.offset((g.n - 1) as isize))
    };
    let mut u: V = if n >= 2 {
        unit(sub(b, a))
    } else {
        long_direction(g)
    };
    let mut bend: bool = false;
    {
        let mut i: i32 = 1;
        'cycle1: while i < n - 1 {
            if fabs(cross(u, sub(*axis.offset(i as isize), a))) > 0.05f64 {
                bend = true;
                break 'cycle1;
            }
            i += 1;
        }
    }
    let mut measured: f64 = 0.0f64;
    let mut move_: f64 = 0.0f64;
    let mut center: V = zeroed::<V>();
    let mut sweep: f64 = 0.0f64;
    let mut arc: bool = (bend as i32) != 0
        && (arc_geometry(
            a,
            *axis.offset((n / 2) as isize),
            b,
            &raw mut center,
            &raw mut sweep,
        ) as i32)
            != 0;
    if arc {
        let radius: f64 = dist(center, a);
        {
            let mut i: i32 = 1;
            'cycle2: while i < n {
                if fabs(dist(center, *axis.offset(i as isize)) - radius) > 0.05f64 {
                    arc = false;
                    break 'cycle2;
                }
                i += 1;
            }
        }
        if (arc as i32) != 0 && g.n >= 3 {
            let mut min: f64 = f64::INFINITY;
            let mut max: f64 = 0.0f64;
            {
                let mut i: i32 = 0;
                while i < g.n {
                    {
                        let r: f64 = dist(center, *g.points.offset(i as isize));
                        min = fmin(min, r);
                        max = fmax(max, r);
                    }
                    i += 1;
                }
            }
            if max - min < radius {
                measured = max - min;
            }
        }
    }
    if !bend {
        let box0: Extents = extents(g, u);
        if g.n >= 3 && box0.depth > 0.001f64 {
            measured = box0.depth;
            move_ = cross(u, sub(box0.center, a));
        } else if !usage.is_null() && total > 0.0f64 {
            move_ = (real(arg(usage, 3)) * (*s).scale + sign * total * 0.5f64)
                * dot(flat(g.f.y), perp(u));
        }
        if n >= 2 && (fabs(move_) < 0.75f64 || g.n < 3) {
            a = add(a, mul(perp(u), move_));
            b = add(b, mul(perp(u), move_));
        } else {
            mid_span(g, u, &raw mut a, &raw mut b);
        }
        if dist(a, b) < 1.0f64 {
            return false;
        }
        n = 2;
        (*axis.offset(0isize)) = a;
        (*axis.offset(1isize)) = b;
    } else {
        u = unit(sub(*axis.offset(1isize), *axis.offset(0isize)));
    }
    let use_: bool = total > 0.0f64
        && (measured == 0.0 || (total > measured * 0.5f64 && total < measured * 2.0f64));
    if !use_ {
        type_ = null_mut::<Json>();
    }
    let thickness: f64 = if (use_ as i32) != 0 {
        total
    } else {
        (if measured > 0.0f64 { measured } else { 6.0f64 })
    };
    if thickness < 0.01f64
        || thickness > 2000.0f64
        || n > (MAX_PRODUCTS - count(get(p, c"walls".as_ptr().cast_mut()))) + 1
    {
        return false;
    }
    let ext: *mut Token = unpack(specification(
        s,
        e,
        c"'Pset_WallCommon'".as_ptr().cast_mut(),
        c"'IsExternal'".as_ptr().cast_mut(),
    ));
    if !type_.is_null()
        && get(type_, c"use".as_ptr().cast_mut()).is_null()
        && ((eq(ext, c".T.".as_ptr().cast_mut()) as i32) != 0
            || (eq(ext, c".F.".as_ptr().cast_mut()) as i32) != 0)
    {
        setstr(
            type_,
            c"use".as_ptr().cast_mut(),
            if (eq(ext, c".T.".as_ptr().cast_mut()) as i32) != 0 {
                c"exterior".as_ptr().cast_mut()
            } else {
                c"interior".as_ptr().cast_mut()
            },
        );
    }
    let reverse: bool = !usage.is_null() && dot(flat(g.f.y), perp(u)) * sign > 0.0f64;
    {
        let mut i: i32 = 1;
        'cycle4: while i < n {
            {
                if (dist(*axis.offset((i - 1) as isize), *axis.offset(i as isize)) < 1.0f64) {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let obj: *mut Json = create(p, c"walls".as_ptr().cast_mut(), id((*floor0).data));
                if (*e).obj.is_null() {
                    (*e).obj = obj;
                    read_id(obj, e, c"ifcGuid".as_ptr().cast_mut());
                }
                setpt(
                    obj,
                    c"a".as_ptr().cast_mut(),
                    *axis.offset((i - 1) as isize),
                );
                setpt(obj, c"b".as_ptr().cast_mut(), *axis.offset(i as isize));
                setnum(obj, c"thickness".as_ptr().cast_mut(), thickness);
                setnum(
                    obj,
                    c"height".as_ptr().cast_mut(),
                    if g.height > 0.0f64 {
                        g.height
                    } else {
                        (if (*floor0).height > 0.0f64 {
                            (*floor0).height
                        } else {
                            96.0f64
                        })
                    },
                );
                if !type_.is_null() {
                    setstr(obj, c"typeId".as_ptr().cast_mut(), id(type_));
                }
                if (reverse as i32) != 0 && !type_.is_null() {
                    setbool(obj, c"reverseLayers".as_ptr().cast_mut(), true);
                }
                if (eq(ext, c".T.".as_ptr().cast_mut()) as i32) != 0
                    || (eq(ext, c".F.".as_ptr().cast_mut()) as i32) != 0
                {
                    setbool(
                        obj,
                        c"_external".as_ptr().cast_mut(),
                        eq(ext, c".T.".as_ptr().cast_mut()),
                    );
                }
                if isa(e, c"IFCRAILING".as_ptr().cast_mut()) {
                    setstr(
                        obj,
                        c"kind".as_ptr().cast_mut(),
                        c"railing".as_ptr().cast_mut(),
                    );
                }
                read_design(s, e, obj, wall_design);
                if is(
                    obj,
                    c"kind".as_ptr().cast_mut(),
                    c"deck-railing".as_ptr().cast_mut(),
                ) {
                    read_design(s, e, obj, deck_edge_design);
                }
                if arc {
                    let c: *mut Json = put(obj, c"curve".as_ptr().cast_mut(), node(OBJECT));
                    let mut key: [i8; 64] = [0; 64];
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 64]>(),
                        c"ifc-curve-%d".as_ptr().cast_mut(),
                        (*e).ref_,
                    );
                    setstr(c, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
                    setnum(c, c"cx".as_ptr().cast_mut(), center.x);
                    setnum(c, c"cy".as_ptr().cast_mut(), center.y);
                    setnum(c, c"r".as_ptr().cast_mut(), dist(a, center));
                    setnum(
                        c,
                        c"facet".as_ptr().cast_mut(),
                        dist(*axis.offset((i - 1) as isize), *axis.offset(i as isize)),
                    );
                }
            }
            i += 1;
        }
    }
    return ((*e).obj != (null_mut::<c_void>() as *mut Json));
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Joint {
    pub wall: *mut Json,
    pub a: V,
    pub b: V,
    pub u: V,
    pub length: f64,
    pub width: f64,
}
unsafe fn heal_end(all: *mut Joint, n: i32, j: *mut Joint, end: *mut V, other: V) {
    let mut q: V = *end;
    let mut nearest: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let k: *mut Joint = all.offset(i as isize);
                if k == j {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let d: V = sub(*end, (*k).a);
                let dx: f64 = dot(d, (*k).u);
                let dy: f64 = cross((*k).u, d);
                let reach: f64 = 0.75f64 * fmax((*j).width, (*k).width) + 1.0f64;
                if (fabs(dy) > reach
                    || dx < (-2i32 as f64) * reach
                    || dx > (*k).length + 2.0f64 * reach)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if fabs(dy) < 0.5f64 && dist(*end, closest(*end, (*k).a, (*k).b)) < 0.5f64 {
                    return;
                }
                let det: f64 = cross((*j).u, (*k).u);
                if fabs(det) < 0.15f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: f64 = dy / det;
                if fabs(t) > reach || fabs(t) >= nearest || fabs(t) < 1e-06f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let spot: V = add(*end, mul((*j).u, t));
                let pos: f64 = dot(sub(spot, (*k).a), (*k).u);
                let over: f64 = 0.75f64 * (*j).width + 1.0f64;
                if pos < (-over) || pos > (*k).length + over || dist(spot, other) < 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                q = spot;
                nearest = fabs(t);
            }
            i += 1;
        }
    }
    (*end) = q;
    (*j).length = dist((*j).a, (*j).b);
    (*j).u = unit(sub((*j).b, (*j).a));
}

unsafe fn heal_walls(s: *mut Step, p: *mut Json) -> bool {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if count(walls) == 0 {
        return true;
    }
    let mut box0: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                include(&raw mut box0, pt(at(walls, i), c"a".as_ptr().cast_mut()));
                include(&raw mut box0, pt(at(walls, i), c"b".as_ptr().cast_mut()));
            }
            i += 1;
        }
    }
    let c: V = mul(add(box0.lo, box0.hi), 0.5f64);
    if fabs(c.x) > 12000.0f64 || fabs(c.y) > 12000.0f64 {
        (*s).shift = v(
            round(box0.lo.x / 12.0f64) * 12.0f64,
            round(box0.lo.y / 12.0f64) * 12.0f64,
        );
    }
    let joints: *mut Joint = (resize(
        null_mut::<c_void>(),
        ((count(walls) as usize) * size_of::<Joint>()),
    ) as *mut Joint);
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let mut n: i32 = 0;
                {
                    let mut k: i32 = 0;
                    'cycle3: while k < count(walls) {
                        {
                            let w: *mut Json = at(walls, k);
                            if !is(w, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) {
                                {
                                    k += 1;
                                    continue 'cycle3;
                                }
                            }
                            if n >= 8192 {
                                free(joints as *mut c_void);
                                return false;
                            }
                            let a: V = sub(pt(w, c"a".as_ptr().cast_mut()), (*s).shift);
                            let b: V = sub(pt(w, c"b".as_ptr().cast_mut()), (*s).shift);
                            if fabs(a.x) >= 10000000.0f64
                                || fabs(a.y) >= 10000000.0f64
                                || fabs(b.x) >= 10000000.0f64
                                || fabs(b.y) >= 10000000.0f64
                            {
                                free(joints as *mut c_void);
                                return false;
                            }
                            let curve0: *mut Json = get(w, c"curve".as_ptr().cast_mut());
                            if !curve0.is_null() {
                                setnum(
                                    curve0,
                                    c"cx".as_ptr().cast_mut(),
                                    num(curve0, c"cx".as_ptr().cast_mut()) - (*s).shift.x,
                                );
                                setnum(
                                    curve0,
                                    c"cy".as_ptr().cast_mut(),
                                    num(curve0, c"cy".as_ptr().cast_mut()) - (*s).shift.y,
                                );
                            }
                            (*joints.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = Joint {
                                wall: w,
                                a: a,
                                b: b,
                                u: unit(sub(b, a)),
                                length: dist(a, b),
                                width: num(w, c"thickness".as_ptr().cast_mut()),
                            };
                        }
                        k += 1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    while k < n {
                        {
                            let j: *mut Joint = joints.offset(k as isize);
                            if get((*j).wall, c"curve".as_ptr().cast_mut()).is_null() {
                                heal_end(joints, n, j, &raw mut (*j).a, (*j).b);
                                heal_end(joints, n, j, &raw mut (*j).b, (*j).a);
                            }
                            setpt((*j).wall, c"a".as_ptr().cast_mut(), (*j).a);
                            setpt((*j).wall, c"b".as_ptr().cast_mut(), (*j).b);
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(joints as *mut c_void);
    return true;
}

unsafe fn room_style(name: *mut i8) -> *mut i8 {
    let types: *mut Json = get(app.lib.data, c"rooms".as_ptr().cast_mut());
    if (*name) == 0 {
        return c"".as_ptr().cast_mut();
    }
    {
        let mut i: i32 = 0;
        while i < count(types) {
            {
                let t: *mut Json = at(types, i);
                if _stricmp(name, id(t)) == 0
                    || _stricmp(name, text(t, c"label".as_ptr().cast_mut())) == 0
                {
                    return id(t);
                }
            }
            i += 1;
        }
    }
    return c"".as_ptr().cast_mut();
}

unsafe fn guess_room(name: *mut i8) -> *mut i8 {
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct IfcRecord3941 {
        pub terms: *mut i8,
        pub id: *mut i8,
    }
    static mut rooms: [IfcRecord3941; 13] = unsafe {
        [
            IfcRecord3941 {
                terms: c"bed|bdrm| br |sleep|nursery".as_ptr().cast_mut(),
                id: c"bedroom".as_ptr().cast_mut(),
            },
            IfcRecord3941 {
                terms: c"bathroom|bath| wc |toilet|lav|powder|ensuite|shower"
                    .as_ptr()
                    .cast_mut(),
                id: c"bath".as_ptr().cast_mut(),
            },
            IfcRecord3941 {
                terms: c"kitchen| kit ".as_ptr().cast_mut(),
                id: c"kitchen".as_ptr().cast_mut(),
            },
            IfcRecord3941 {
                terms: c"dining".as_ptr().cast_mut(),
                id: c"dining".as_ptr().cast_mut(),
            },
            IfcRecord3941 {
                terms: c"living|lounge|great room|sitting".as_ptr().cast_mut(),
                id: c"living".as_ptr().cast_mut(),
            },
            IfcRecord3941 {
                terms: c"family| den |recreation| rec |media".as_ptr().cast_mut(),
                id: c"family".as_ptr().cast_mut(),
            },
            IfcRecord3941 {
                terms: c"hall|corridor|entry|foyer|vestibule|lobby|landing|stair"
                    .as_ptr()
                    .cast_mut(),
                id: c"hall".as_ptr().cast_mut(),
            },
            IfcRecord3941 {
                terms: c"closet|wardrobe|storage|pantry| wic ".as_ptr().cast_mut(),
                id: c"closet".as_ptr().cast_mut(),
            },
            IfcRecord3941 {
                terms: c"laundry|mudroom|mud room".as_ptr().cast_mut(),
                id: c"laundry".as_ptr().cast_mut(),
            },
            IfcRecord3941 {
                terms: c"office|study|library".as_ptr().cast_mut(),
                id: c"office".as_ptr().cast_mut(),
            },
            IfcRecord3941 {
                terms: c"garage|carport".as_ptr().cast_mut(),
                id: c"garage".as_ptr().cast_mut(),
            },
            IfcRecord3941 {
                terms: c"porch|deck|patio|terrace|balcony|veranda"
                    .as_ptr()
                    .cast_mut(),
                id: c"porch".as_ptr().cast_mut(),
            },
            IfcRecord3941 {
                terms: c"utility|mech|plant room|boiler|furnace"
                    .as_ptr()
                    .cast_mut(),
                id: c"utility".as_ptr().cast_mut(),
            },
        ]
    };
    let mut key: [i8; 1030] = [0; 1030];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 1030]>(),
        c" %s ".as_ptr().cast_mut(),
        name,
    );
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[IfcRecord3941; 13]>() / size_of::<IfcRecord3941>()) as i32)) {
            if (has_term(
                &raw mut key as *mut i8,
                (*(&raw mut rooms as *mut IfcRecord3941).offset(i as isize)).terms,
            ) as i32)
                != 0
                && !find_id(
                    get(app.lib.data, c"rooms".as_ptr().cast_mut()),
                    (*(&raw mut rooms as *mut IfcRecord3941).offset(i as isize)).id,
                )
                .is_null()
            {
                return (*(&raw mut rooms as *mut IfcRecord3941).offset(i as isize)).id;
            }
            i += 1;
        }
    }
    return c"".as_ptr().cast_mut();
}

unsafe fn import_space(
    s: *mut Step,
    p: *mut Json,
    e: *mut Item,
    g: Geometry,
    l: *mut Floor,
    rooms: *mut Faces,
) -> bool {
    if (*rooms).n == 0 {
        return false;
    }
    let mut pos: V = if g.n >= 3 {
        polygon_label(g.points, g.n, ring_area(g.points, g.n))
    } else {
        flat(g.f.start)
    };
    let mut i: i32 = room_at(rooms, pos);
    let mut platform: *mut Json = (if i < 0 {
        null_mut::<Json>()
    } else {
        (*(*rooms).room.offset(i as isize)).tag
    });
    if !platform.is_null()
        && (get(platform, c"ifcPlatformGuid".as_ptr().cast_mut()).is_null()
            || !get(platform, c"ifcGuid".as_ptr().cast_mut()).is_null())
    {
        platform = null_mut::<Json>();
    }
    if (i < 0 || (!(*(*rooms).room.offset(i as isize)).tag.is_null() && platform.is_null())) {
        {
            i = 0;
            'cycle1: while i < (*rooms).n {
                {
                    let r: *mut Room = (*rooms).room.offset(i as isize);
                    if (*r).tag.is_null()
                        && g.n >= 3
                        && (inside((*r).label, g.points, g.n) as i32) != 0
                    {
                        pos = (*r).label;
                        break 'cycle1;
                    }
                }
                i += 1;
            }
        }
        if i == (*rooms).n {
            return false;
        }
    }
    let mut name: [i8; 1024] = [0; 1024];
    let mut type_: [i8; 1024] = [0; 1024];
    let mut ref_: [i8; 1024] = [0; 1024];
    label(arg(e, 7), &raw mut name as *mut i8);
    if (*(&raw mut name as *mut i8)) == 0 {
        label(arg(e, 2), &raw mut name as *mut i8);
    }
    label(arg(e, 4), &raw mut type_ as *mut i8);
    label(
        unpack(specification(
            s,
            e,
            c"'Pset_SpaceCommon'".as_ptr().cast_mut(),
            c"'Reference'".as_ptr().cast_mut(),
        )),
        &raw mut ref_ as *mut i8,
    );
    let mut candidates: [*mut i8; 3] = [
        &raw mut type_ as *mut i8,
        &raw mut ref_ as *mut i8,
        &raw mut name as *mut i8,
    ];
    let mut kind: *mut i8 = c"".as_ptr().cast_mut();
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32) && (*kind) == 0) {
            kind = room_style(*(&raw mut candidates as *mut *mut i8).offset(k as isize));
            k += 1;
        }
    }
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32) && (*kind) == 0) {
            kind = guess_room(*(&raw mut candidates as *mut *mut i8).offset(k as isize));
            k += 1;
        }
    }
    let tag: *mut Json = if !platform.is_null() {
        platform
    } else {
        create(p, c"roomTags".as_ptr().cast_mut(), id((*l).data))
    };
    (*(*rooms).room.offset(i as isize)).tag = tag;
    setpt(tag, c"at".as_ptr().cast_mut(), pos);
    if (*(&raw mut name as *mut i8)) != 0 {
        setstr(tag, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
    }
    if (*kind as i32) != 0 && platform.is_null() {
        setstr(tag, c"type".as_ptr().cast_mut(), kind);
    }
    read_id(tag, e, c"ifcGuid".as_ptr().cast_mut());
    return true;
}

unsafe fn import_stair(s: *mut Step, p: *mut Json, e: *mut Item, l: *mut Floor) -> bool {
    let stair: *mut Json = node(OBJECT);
    let known: bool = read_design(s, e, stair, stair_design);
    let mut valid: bool = false;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            if is(
                stair,
                c"type".as_ptr().cast_mut(),
                *(&raw mut stair_types as *mut *mut i8).offset(i as isize),
            ) {
                valid = true;
            }
            i += 1;
        }
    }
    if !known
        || !valid
        || get(stair, c"x".as_ptr().cast_mut()).is_null()
        || get(stair, c"y".as_ptr().cast_mut()).is_null()
    {
        drop(stair);
        return false;
    }
    setstr(stair, c"levelId".as_ptr().cast_mut(), id((*l).data));
    assign_entity_id(stair, c"stairs".as_ptr().cast_mut());
    read_id(stair, e, c"ifcGuid".as_ptr().cast_mut());
    push(ensure(p, c"stairs".as_ptr().cast_mut(), ARRAY), stair);
    return true;
}

unsafe fn import_finish(s: *mut Step, p: *mut Json, e: *mut Item, o: *mut Json, slot: *mut i8) {
    let mut finish: [i8; 1024] = [0; 1024];
    label(
        unpack(specification(
            s,
            e,
            c"'O3HD_Surface'".as_ptr().cast_mut(),
            c"'Finish'".as_ptr().cast_mut(),
        )),
        &raw mut finish as *mut i8,
    );
    if (*(&raw mut finish as *mut i8)) != 0 {
        assign_surface(p, o, slot, &raw mut finish as *mut i8);
    }
}

unsafe fn import_pier(
    s: *mut Step,
    p: *mut Json,
    e: *mut Item,
    g: Geometry,
    l: *mut Floor,
) -> bool {
    if !g.profile
        || !g.holes.is_null()
        || g.height < 0.01f64
        || g.height > 12000.0f64
        || (g.n != 4 && g.n < 8)
    {
        return false;
    }
    let square: bool = g.n == 4;
    let mut axis: V = unit(flat(g.f.x));
    if (square as i32) != 0
        && length(sub(*g.points.offset(1isize), *g.points.offset(0isize))) > 0.01f64
    {
        let first: V = unit(sub(*g.points.offset(1isize), *g.points.offset(0isize)));
        if fabs(dot(first, axis)) < 0.999999f64 {
            axis = first;
        }
    }
    let size: Extents = extents(g, axis);
    if size.width < 0.1f64 || size.width > 12000.0f64 || fabs(size.width - size.depth) > 0.001f64 {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < g.n {
            {
                let delta: V = sub(*g.points.offset(i as isize), size.center);
                if square {
                    if fabs(fabs(dot(delta, axis)) - size.width / 2.0f64) > 0.001f64
                        || fabs(fabs(cross(delta, axis)) - size.depth / 2.0f64) > 0.001f64
                    {
                        return false;
                    }
                } else if fabs(length(delta) - size.width / 2.0f64) > 0.001f64 {
                    return false;
                }
            }
            i += 1;
        }
    }
    let o: *mut Json = create(p, c"piers".as_ptr().cast_mut(), id((*l).data));
    setxy(o, size.center);
    setstr(
        o,
        c"shape".as_ptr().cast_mut(),
        if (square as i32) != 0 {
            c"square".as_ptr().cast_mut()
        } else {
            c"round".as_ptr().cast_mut()
        },
    );
    setnum(o, c"width".as_ptr().cast_mut(), size.width);
    setnum(o, c"height".as_ptr().cast_mut(), g.height);
    setnum(
        o,
        c"top".as_ptr().cast_mut(),
        (g.body.start.z + g.height) - (*l).elevation,
    );
    setnum(
        o,
        c"rotation".as_ptr().cast_mut(),
        atan2(size.u.y, size.u.x),
    );
    read_id(o, e, c"ifcGuid".as_ptr().cast_mut());
    import_finish(s, p, e, o, c"body".as_ptr().cast_mut());
    return true;
}

/* A cutting polygon belongs to the floor, so the same hole in two
overlapping slabs must become a single editable drawing object. */

unsafe fn duplicate_slab_cut(
    s: *mut Step,
    p: *mut Json,
    level: *mut i8,
    q: *mut V,
    n: i32,
) -> bool {
    let slabs: *mut Json = get(p, c"slabs".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(slabs) {
            {
                if (*s).budget == 0 {
                    return true;
                }
                (*s).budget -= 1;
                let o: *mut Json = at(slabs, i);
                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                if !flag(o, c"hole".as_ptr().cast_mut())
                    || !is(o, c"levelId".as_ptr().cast_mut(), level)
                    || count(pts) != n
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut k: i32 = 0;
                while (k < n
                    && (*s).budget != 0
                    && dist(xy(at(pts, k)), *q.offset(k as isize)) < 1e-05f64)
                {
                    k += 1;
                    (*s).budget -= 1;
                }
                if k == n {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn profile_cuts(s: *mut Step, g: Geometry, obj: *mut Json, p: *mut Json) {
    if g.holes.is_null() || nth(g.holes, 0).is_null() {
        return;
    }
    let points: *mut V = (resize(
        null_mut::<c_void>(),
        ((MAX_POINTS as usize) * size_of::<V>()),
    ) as *mut V);
    let mut found: i32 = 0;
    let mut vertices: i32 = g.n;
    let holes: *mut Token = g.holes;
    {
        let mut t: *mut Token = if !holes.is_null() {
            holes.offset(1isize)
        } else {
            null_mut::<Token>()
        };
        'cycle1: while (!t.is_null() && t < holes.offset((*holes).span as isize)) {
            {
                if (*s).budget == 0 || found >= 256 {
                    break 'cycle1;
                }
                let bound: *mut Item = lookup(s, t);
                if isa(bound, c"IFCFACEOUTERBOUND".as_ptr().cast_mut()) {
                    {
                        {
                            let place = &raw mut t;
                            *place = (*place).offset((*t).span as isize);
                            *place
                        };
                        continue 'cycle1;
                    }
                }
                let brep: bool = isa(bound, c"IFCFACEBOUND".as_ptr().cast_mut());
                let n: i32 = curve(
                    s,
                    if (brep as i32) != 0 {
                        link_to(s, bound, 0)
                    } else {
                        bound
                    },
                    if (brep as i32) != 0 { g.f } else { g.body },
                    points,
                );
                if n < 3 || fabs(ring_area(points, n)) < 0.01f64 {
                    {
                        {
                            let place = &raw mut t;
                            *place = (*place).offset((*t).span as isize);
                            *place
                        };
                        continue 'cycle1;
                    }
                }
                if {
                    let place = &raw mut (*s).vertices;
                    *place = (*place) + n;
                    *place
                } > 100000
                {
                    break 'cycle1;
                }
                let mut ring: *mut Json = null_mut::<Json>();
                if !p.is_null() {
                    let level: *mut i8 = text(obj, c"levelId".as_ptr().cast_mut());
                    if n + vertices > 2048
                        || (duplicate_slab_cut(s, p, level, points, n) as i32) != 0
                    {
                        {
                            {
                                let place = &raw mut t;
                                *place = (*place).offset((*t).span as isize);
                                *place
                            };
                            continue 'cycle1;
                        }
                    }
                    vertices += n;
                    let hole: *mut Json = create(p, c"slabs".as_ptr().cast_mut(), level);
                    setbool(hole, c"hole".as_ptr().cast_mut(), true);
                    ring = put(hole, c"pts".as_ptr().cast_mut(), node(ARRAY));
                } else {
                    ring = push(
                        ensure(obj, c"cutouts".as_ptr().cast_mut(), ARRAY),
                        node(ARRAY),
                    );
                }
                {
                    let mut i: i32 = 0;
                    while i < n {
                        push(ring, point(*points.offset(i as isize)));
                        i += 1;
                    }
                }
                found += 1;
            }
            {
                let place = &raw mut t;
                *place = (*place).offset((*t).span as isize);
                *place
            };
        }
    }
    free(points as *mut c_void);
}

unsafe fn import_slab(
    s: *mut Step,
    p: *mut Json,
    e: *mut Item,
    g: Geometry,
    l: *mut Floor,
) -> bool {
    let roof: bool = (eq(arg(e, 8), c".ROOF.".as_ptr().cast_mut()) as i32) != 0
        || (isa((*e).parent, c"IFCROOF".as_ptr().cast_mut()) as i32) != 0;
    let deck: bool = (eq(arg(e, 4), c"'Deck'".as_ptr().cast_mut()) as i32) != 0
        || (eq(arg(e, 4), c"'Porch'".as_ptr().cast_mut()) as i32) != 0
        || (eq(arg(e, 4), c"'Patio'".as_ptr().cast_mut()) as i32) != 0;
    if !roof
        && ((eq(arg(e, 4), c"'Deck Room'".as_ptr().cast_mut()) as i32) != 0
            || (eq(arg(e, 4), c"'Porch Room'".as_ptr().cast_mut()) as i32) != 0)
    {
        let tag: *mut Json = create(p, c"roomTags".as_ptr().cast_mut(), id((*l).data));
        let cfg: *mut Json = ensure(tag, c"deck".as_ptr().cast_mut(), OBJECT);
        setpt(
            tag,
            c"at".as_ptr().cast_mut(),
            polygon_label(g.points, g.n, ring_area(g.points, g.n)),
        );
        setstr(
            tag,
            c"type".as_ptr().cast_mut(),
            if (eq(arg(e, 4), c"'Porch Room'".as_ptr().cast_mut()) as i32) != 0 {
                c"porch".as_ptr().cast_mut()
            } else {
                c"deck".as_ptr().cast_mut()
            },
        );
        read_id(tag, e, c"ifcPlatformGuid".as_ptr().cast_mut());
        read_design(s, e, cfg, deck_design);
        setnum(
            cfg,
            c"height".as_ptr().cast_mut(),
            (g.body.start.z + g.height) - (*l).elevation,
        );
        import_finish(s, p, e, tag, c"floor".as_ptr().cast_mut());
        return true;
    }
    let paved: bool = eq(arg(e, 4), c"'PAVING'".as_ptr().cast_mut());
    let foundation: bool =
        (eq(arg(e, 8), c".BASESLAB.".as_ptr().cast_mut()) as i32) != 0 && !roof && !deck && !paved;
    if ((foundation as i32) != 0
        && (!g.profile || g.n > 2048 || g.height < 0.01f64 || g.height > 12000.0f64))
    {
        return false;
    }
    if !roof && !deck && !paved && !foundation {
        if eq(arg(e, 8), c".FLOOR.".as_ptr().cast_mut()) {
            if (*l).slab == 0.0 {
                (*l).slab = g.height;
            }
            return true;
        }
        return false;
    }
    if !g.profile
        && (roof as i32) != 0
        && (isa(
            geometry(s, e, c"'Body'".as_ptr().cast_mut()),
            c"IFCFACETEDBREP".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return false;
    }
    if (roof as i32) != 0 && (isa((*e).parent, c"IFCROOF".as_ptr().cast_mut()) as i32) != 0 {
        (*(*e).parent).consumed = true;
    }
    let obj: *mut Json = create(
        p,
        if (roof as i32) != 0 {
            c"roofPlanes".as_ptr().cast_mut()
        } else {
            (if (deck as i32) != 0 {
                c"decks".as_ptr().cast_mut()
            } else {
                (if (foundation as i32) != 0 {
                    c"slabs".as_ptr().cast_mut()
                } else {
                    c"paved".as_ptr().cast_mut()
                })
            })
        },
        (if (paved as i32) != 0 {
            null_mut::<i8>()
        } else {
            id((*l).data)
        }),
    );
    read_id(obj, e, c"ifcGuid".as_ptr().cast_mut());
    let list: *mut Json = put(
        obj,
        if (roof as i32) != 0 {
            c"outline".as_ptr().cast_mut()
        } else {
            c"pts".as_ptr().cast_mut()
        },
        node(ARRAY),
    );
    {
        let mut i: i32 = 0;
        while i < g.n {
            push(list, point(*g.points.offset(i as isize)));
            i += 1;
        }
    }
    setnum(obj, c"thickness".as_ptr().cast_mut(), g.height);
    let top: f64 = g.body.start.z + g.height;
    if roof {
        let mut up: V = mul(flat(g.body.z), -1i32 as f64);
        let pitch: f64 = (12.0f64 * length(up)) / fmax(0.001f64, fabs(g.body.z.z));
        up = unit(up);
        let size: Extents = extents(g, perp(up));
        let base: V = sub(size.center, mul(up, size.depth / 2.0f64));
        setpt(obj, c"up".as_ptr().cast_mut(), up);
        setpt(
            obj,
            c"baseA".as_ptr().cast_mut(),
            add(base, mul(size.u, size.width / 2.0f64)),
        );
        setpt(
            obj,
            c"baseB".as_ptr().cast_mut(),
            sub(base, mul(size.u, size.width / 2.0f64)),
        );
        setnum(
            obj,
            c"baseHeight".as_ptr().cast_mut(),
            (top + (dot(sub(base, flat(g.body.start)), up) * pitch) / 12.0f64
                + num((*l).data, c"elevation".as_ptr().cast_mut()))
                - (*l).elevation,
        );
        setnum(obj, c"pitch".as_ptr().cast_mut(), pitch);
        setstr(
            obj,
            c"material".as_ptr().cast_mut(),
            c"roof-shingle-charcoal".as_ptr().cast_mut(),
        );
        read_design(s, e, obj, plane_design);
        profile_cuts(s, g, obj, null_mut::<Json>());
    } else if foundation {
        setnum(obj, c"top".as_ptr().cast_mut(), top - (*l).elevation);
        read_design(s, e, obj, slab_design);
        import_finish(s, p, e, obj, c"surface".as_ptr().cast_mut());
        profile_cuts(s, g, obj, p);
    } else if deck {
        setnum(obj, c"height".as_ptr().cast_mut(), top - (*l).elevation);
        setstr(
            obj,
            c"kind".as_ptr().cast_mut(),
            if (eq(arg(e, 4), c"'Patio'".as_ptr().cast_mut()) as i32) != 0 {
                c"patio".as_ptr().cast_mut()
            } else {
                (if (eq(arg(e, 4), c"'Porch'".as_ptr().cast_mut()) as i32) != 0 {
                    c"porch".as_ptr().cast_mut()
                } else {
                    c"deck".as_ptr().cast_mut()
                })
            },
        );
        read_design(s, e, obj, deck_design);
        import_finish(
            s,
            p,
            e,
            obj,
            if (is(
                obj,
                c"kind".as_ptr().cast_mut(),
                c"patio".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"surface".as_ptr().cast_mut()
            } else {
                c"decking".as_ptr().cast_mut()
            },
        );
    } else {
        setstr(
            obj,
            c"shape".as_ptr().cast_mut(),
            c"polygon".as_ptr().cast_mut(),
        );
        setstr(
            obj,
            c"kind".as_ptr().cast_mut(),
            c"patio".as_ptr().cast_mut(),
        );
        if !read_design(s, e, obj, paving_design) {
            setnum(obj, c"raise".as_ptr().cast_mut(), top - grade_height(p));
        }
    }
    return true;
}

unsafe fn import_object(p: *mut Json, e: *mut Item, g: Geometry, mut l: *mut Floor) -> bool {
    let mut size: Extents = extents(g, unit(flat(g.f.x)));
    if size.width <= 0.0f64
        || size.depth <= 0.0f64
        || g.height <= 0.0f64
        || size.width > 1000000.0f64
        || size.depth > 1000000.0f64
    {
        return false;
    }
    if (isa(e, c"IFCBEAM".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCBEAMSTANDARDCASE".as_ptr().cast_mut()) as i32) != 0
    {
        let beam: *mut Json = create(p, c"beams".as_ptr().cast_mut(), id((*l).data));
        if size.depth > size.width {
            size = extents(g, perp(size.u));
        }
        setpt(
            beam,
            c"a".as_ptr().cast_mut(),
            sub(size.center, mul(size.u, size.width / 2.0f64)),
        );
        setpt(
            beam,
            c"b".as_ptr().cast_mut(),
            add(size.center, mul(size.u, size.width / 2.0f64)),
        );
        setnum(beam, c"depth".as_ptr().cast_mut(), g.height);
        setnum(
            beam,
            c"top".as_ptr().cast_mut(),
            (g.body.start.z + g.height) - (*l).elevation,
        );
        setnum(beam, c"width".as_ptr().cast_mut(), size.depth);
        read_id(beam, e, c"ifcGuid".as_ptr().cast_mut());
        return true;
    }
    let mut tag: [i8; 1024] = [0; 1024];
    let mut name: [i8; 1024] = [0; 1024];
    label(arg(e, 7), &raw mut tag as *mut i8);
    label(arg(e, 2), &raw mut name as *mut i8);
    let def: *mut Json = get(
        get(app.lib.data, c"items".as_ptr().cast_mut()),
        &raw mut tag as *mut i8,
    );
    let plant: bool = (isa(e, c"IFCGEOGRAPHICELEMENT".as_ptr().cast_mut()) as i32) != 0
        && _strnicmp(
            text(def, c"category".as_ptr().cast_mut()),
            c"Plants".as_ptr().cast_mut(),
            6usize,
        ) == 0;
    if plant {
        l = null_mut::<Floor>();
    }
    let obj: *mut Json = create(
        p,
        c"objects".as_ptr().cast_mut(),
        id(if !l.is_null() {
            (*l).data
        } else {
            site_floor(p)
        }),
    );
    setstr(
        obj,
        c"catalogId".as_ptr().cast_mut(),
        if !def.is_null() {
            (&raw mut tag as *mut i8)
        } else {
            c"shape-box".as_ptr().cast_mut()
        },
    );
    if (*(&raw mut name as *mut i8) as i32) != 0
        && !is(def, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8)
    {
        setstr(obj, c"label".as_ptr().cast_mut(), &raw mut name as *mut i8);
    }
    setxy(obj, size.center);
    setnum(obj, c"width".as_ptr().cast_mut(), size.width);
    setnum(obj, c"depth".as_ptr().cast_mut(), size.depth);
    setnum(obj, c"height".as_ptr().cast_mut(), g.height);
    setnum(
        obj,
        c"rotation".as_ptr().cast_mut(),
        atan2(size.u.y, size.u.x),
    );
    setnum(
        obj,
        c"elevation".as_ptr().cast_mut(),
        if !l.is_null() {
            (g.body.start.z - (*l).elevation)
        } else {
            0.0f64
        },
    );
    read_id(obj, e, c"ifcGuid".as_ptr().cast_mut());
    return true;
}

unsafe fn import_fence(s: *mut Step, p: *mut Json, e: *mut Item) -> bool {
    let obj: *mut Json = node(OBJECT);
    setstr(
        obj,
        c"style".as_ptr().cast_mut(),
        c"privacy".as_ptr().cast_mut(),
    );
    setnum(obj, c"height".as_ptr().cast_mut(), 72.0f64);
    setnum(obj, c"postSpacing".as_ptr().cast_mut(), 96.0f64);
    if !read_design(s, e, obj, fence_design) || count(get(obj, c"pts".as_ptr().cast_mut())) < 2 {
        drop(obj);
        return false;
    }
    assign_entity_id(obj, c"fences".as_ptr().cast_mut());
    read_id(obj, e, c"ifcGuid".as_ptr().cast_mut());
    push(ensure(p, c"fences".as_ptr().cast_mut(), ARRAY), obj);
    return true;
}

unsafe fn import_site(s: *mut Step, p: *mut Json) {
    let e: *mut Item = (*s).site;
    if e.is_null() {
        return;
    }
    let mut f: Frame = identity;
    if !eq(arg(e, 5), c"$".as_ptr().cast_mut()) && !placement(s, &raw mut f, link_to(s, e, 5), 0) {
        return;
    }
    f.start.x -= (*s).shift.x;
    f.start.y += (*s).shift.y;
    let terrain: *mut Json = node(OBJECT);
    if (read_design(s, e, terrain, terrain_design) as i32) != 0
        && count(get(terrain, c"perimeter".as_ptr().cast_mut())) >= 3
    {
        put(p, c"terrain".as_ptr().cast_mut(), terrain);
    } else {
        drop(terrain);
    }
    let reps: *mut Token = shape_reps(s, e);
    {
        let mut t: *mut Token = if !reps.is_null() {
            reps.offset(1isize)
        } else {
            null_mut::<Token>()
        };
        'cycle1: while (!t.is_null() && t < reps.offset((*reps).span as isize)) {
            {
                if (*s).budget == 0 {
                    break 'cycle1;
                }
                let rep: *mut Item = lookup(s, t);
                if !eq(arg(rep, 1), c"'FootPrint'".as_ptr().cast_mut()) {
                    {
                        {
                            let place = &raw mut t;
                            *place = (*place).offset((*t).span as isize);
                            *place
                        };
                        continue 'cycle1;
                    }
                }
                let list: *mut Token = arg(rep, 3);
                {
                    let mut pt0: *mut Token = if !list.is_null() {
                        list.offset(1isize)
                    } else {
                        null_mut::<Token>()
                    };
                    'cycle2: while (!pt0.is_null() && pt0 < list.offset((*list).span as isize)) {
                        {
                            if (*s).budget == 0
                                || (*s).vertices > 100000
                                || count(get(p, c"propertyLines".as_ptr().cast_mut()))
                                    >= MAX_PRODUCTS
                            {
                                break 'cycle2;
                            }
                            let mut path: Curve = zeroed::<Curve>();
                            curve_items(s, lookup(s, pt0), f, &raw mut path, 0);
                            if !path.failed && path.n >= 2 {
                                let closed: bool = (path.n >= 4
                                    && dist(
                                        flat(*path.points.offset(0isize)),
                                        flat(*path.points.offset((path.n - 1) as isize)),
                                    ) < 0.001f64);
                                let line0: *mut Json = create(
                                    p,
                                    c"propertyLines".as_ptr().cast_mut(),
                                    null_mut::<i8>(),
                                );
                                let pts: *mut Json =
                                    put(line0, c"pts".as_ptr().cast_mut(), node(ARRAY));
                                {
                                    let mut k: i32 = 0;
                                    while (k < path.n - (closed as i32)) {
                                        push(pts, point(flat(*path.points.offset(k as isize))));
                                        k += 1;
                                    }
                                }
                                setbool(line0, c"closed".as_ptr().cast_mut(), closed);
                                (*s).vertices += path.n;
                            }
                            free(path.points as *mut c_void);
                        }
                        {
                            let place = &raw mut pt0;
                            *place = (*place).offset((*pt0).span as isize);
                            *place
                        };
                    }
                }
            }
            {
                let place = &raw mut t;
                *place = (*place).offset((*t).span as isize);
                *place
            };
        }
    }
}

unsafe fn import_opening(
    s: *mut Step,
    p: *mut Json,
    e: *mut Item,
    floors: *mut Floor,
    n: i32,
    points: *mut V,
) -> bool {
    let door: bool = door_item(e);
    let window: bool = window_item(e);
    let fill: *mut Item = (if (door as i32) != 0 || (window as i32) != 0 {
        e
    } else {
        null_mut::<Item>()
    });
    let opening: *mut Item = if !fill.is_null() { (*fill).opening } else { e };
    let anchor: *mut Item = (if !opening.is_null() && (wall_entity((*opening).wall) as i32) != 0 {
        (*opening).wall
    } else {
        null_mut::<Item>()
    });
    let mut wall: *mut Json = if !anchor.is_null() {
        (*anchor).obj
    } else {
        null_mut::<Json>()
    };
    if fill.is_null() && wall.is_null() {
        return false;
    }
    let mut g: Geometry = zeroed::<Geometry>();
    let mut ok: bool =
        !opening.is_null() && (read_geometry(s, opening, &raw mut g, points) as i32) != 0;
    if !fill.is_null() && (!ok || g.n == 0) {
        let old: Frame = if (ok as i32) != 0 { g.f } else { identity };
        if read_geometry(s, fill, &raw mut g, points) {
            if (ok as i32) != 0
                && g.n == 0
                && (eq(arg(fill, 5), c"$".as_ptr().cast_mut()) as i32) != 0
            {
                g.f = {
                    let value = old;
                    g.body = value;
                    value
                };
            }
            ok = true;
        } else if ok {
            g = Geometry {
                f: old,
                body: old,
                points: points,
                ..zeroed()
            };
        }
    }
    if !ok || {
        let place = &raw mut (*s).vertices;
        *place = (*place) + g.n;
        *place
    } > 100000
    {
        return false;
    }
    let l: *mut Floor = floor_of(
        if !wall.is_null() { anchor } else { e },
        floors,
        n,
        g.body.start.z,
    );
    let seek_dir: bool = g.n >= 2 && wall.is_null();
    let mut u: V = if !wall.is_null() {
        unit(vec(wall))
    } else {
        (if (seek_dir as i32) != 0 {
            long_direction(g)
        } else {
            unit(flat(g.f.x))
        })
    };
    let size: Extents = extents(g, u);
    let mut width: f64 = real(arg(fill, 9)) * (*s).scale;
    let mut height: f64 = real(arg(fill, 8)) * (*s).scale;
    if width <= 0.0f64 {
        width = size.width;
    }
    if height <= 0.0f64 {
        height = g.height;
    }
    if width < 0.1f64 || width > 100000.0f64 || height < 0.1f64 || height > 100000.0f64 {
        return false;
    }
    let mut sill: f64 = g.body.start.z - (*l).elevation;
    if fill.is_null()
        && (height < 60.0f64 || sill >= 6.0f64)
        && !eq(
            arg((*s).application, 2),
            c"'Open Architect'".as_ptr().cast_mut(),
        )
    {
        return false;
    }
    let center: V = if g.n >= 2 {
        size.center
    } else {
        flat(g.f.start)
    };
    if wall.is_null() || !get(wall, c"curve".as_ptr().cast_mut()).is_null() {
        let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
        let mut best: *mut Json = null_mut::<Json>();
        let mut nearest: f64 = f64::INFINITY;
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(walls) {
                {
                    let w: *mut Json = at(walls, i);
                    if (!is(w, c"levelId".as_ptr().cast_mut(), id((*l).data))
                        || ((seek_dir as i32) != 0 && fabs(dot(u, unit(vec(w)))) < 0.9f64))
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let d: f64 = dist(
                        center,
                        closest(
                            center,
                            pt(w, c"a".as_ptr().cast_mut()),
                            pt(w, c"b".as_ptr().cast_mut()),
                        ),
                    );
                    if d > num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 4.0f64
                        || d >= nearest
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    nearest = d;
                    best = w;
                }
                i += 1;
            }
        }
        if best.is_null() {
            return false;
        }
        wall = best;
        u = unit(vec(wall));
    }
    let offset: f64 = dot(sub(center, pt(wall, c"a".as_ptr().cast_mut())), u);
    let span: f64 = length(vec(wall));
    if offset < (-0.1f64) || offset > span + 0.1f64 || width > span + 1.0f64 {
        return false;
    }
    let o: *mut Json = create(p, c"openings".as_ptr().cast_mut(), null_mut::<i8>());
    let kind: *mut i8 = if (door as i32) != 0 {
        c"door".as_ptr().cast_mut()
    } else {
        (if (window as i32) != 0 {
            c"window".as_ptr().cast_mut()
        } else {
            c"opening".as_ptr().cast_mut()
        })
    };
    setstr(o, c"kind".as_ptr().cast_mut(), kind);
    setstr(o, c"wallId".as_ptr().cast_mut(), id(wall));
    setnum(o, c"width".as_ptr().cast_mut(), width);
    setnum(o, c"height".as_ptr().cast_mut(), height);
    setnum(
        o,
        c"offset".as_ptr().cast_mut(),
        clamp(offset, 0.0f64, span),
    );
    if !window
        && fabs(sill) < 3.0f64
        && !eq(
            arg((*s).application, 2),
            c"'Open Architect'".as_ptr().cast_mut(),
        )
    {
        sill = 0.0f64;
    }
    setnum(o, c"sill".as_ptr().cast_mut(), fmax(0.0f64, sill));
    let mut style: [i8; 1024] = [0; 1024];
    label(arg(fill, 7), &raw mut style as *mut i8);
    if (*(&raw mut style as *mut i8) as i32) != 0
        && (is(
            find_id(
                get(app.lib.data, c"styles".as_ptr().cast_mut()),
                &raw mut style as *mut i8,
            ),
            c"kind".as_ptr().cast_mut(),
            kind,
        ) as i32)
            != 0
    {
        setstr(o, c"style".as_ptr().cast_mut(), &raw mut style as *mut i8);
    }
    read_id(o, e, c"ifcGuid".as_ptr().cast_mut());
    if door {
        let mut f: Frame = identity;
        placement(s, &raw mut f, link_to(s, fill, 5), 0);
        let swing: bool = dot(flat(f.y), perp(u)) < 0.0f64;
        setbool(o, c"swingRight".as_ptr().cast_mut(), swing);
        let mut op: *mut Token = arg(fill, 11);
        if op.is_null()
            || (eq(op, c"$".as_ptr().cast_mut()) as i32) != 0
            || (eq(op, c".NOTDEFINED.".as_ptr().cast_mut()) as i32) != 0
        {
            op = arg(fill, 10);
        }
        if (op.is_null()
            || (eq(op, c"$".as_ptr().cast_mut()) as i32) != 0
            || (eq(op, c".NOTDEFINED.".as_ptr().cast_mut()) as i32) != 0)
            && !(*fill).instance_type.is_null()
        {
            op = arg(
                (*fill).instance_type,
                if (isa((*fill).instance_type, c"IFCDOORSTYLE".as_ptr().cast_mut()) as i32) != 0 {
                    8
                } else {
                    10
                },
            );
        }
        if !op.is_null() && (*op).len < 128 {
            let mut operation0: [i8; 128] = [0; 128];
            memcpy(
                (&raw mut operation0 as *mut i8) as *mut c_void,
                (*op).raw as *mut c_void,
                (*op).len as usize,
            );
            (*(&raw mut operation0 as *mut i8).offset((*op).len as isize)) = 0 as i8;
            if has_term(
                &raw mut operation0 as *mut i8,
                c"LEFT|RIGHT".as_ptr().cast_mut(),
            ) {
                setbool(
                    o,
                    c"hingeAtB".as_ptr().cast_mut(),
                    dot(flat(f.x), u)
                        * ((if (has_term(
                            &raw mut operation0 as *mut i8,
                            c"LEFT".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            (-1i32)
                        } else {
                            1
                        }) as f64)
                        > 0.0f64,
                );
            }
        }
    }
    read_design(s, e, o, opening_design);
    if !opening.is_null() {
        (*opening).consumed = true;
    }
    return true;
}

unsafe fn furnishing(e: *mut Item) -> bool {
    if (isa(e, c"IFCFLOWTERMINAL".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCBEAM".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCBEAMSTANDARDCASE".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCSYSTEMFURNITUREELEMENT".as_ptr().cast_mut()) as i32) != 0
    {
        return true;
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[ObjectClass; 70]>() / size_of::<ObjectClass>()) as i32)) {
            if isa(
                e,
                (*(&raw mut classes as *mut ObjectClass).offset(i as isize)).entity,
            ) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn omit_item(s: *mut Step, e: *mut Item) {
    if (*e).consumed {
        return;
    }
    (*e).consumed = true;
    let mut key: [i8; 72] = [0; 72];
    if ((*e).type_.len < 3
        || (*e).type_.len >= ((size_of::<[i8; 72]>() / size_of::<i8>()) as i32)
        || count((*s).omissions) >= 24)
    {
        strcpy(&raw mut key as *mut i8, c"Other".as_ptr().cast_mut());
    } else {
        memcpy(
            (&raw mut key as *mut i8) as *mut c_void,
            (*e).type_.raw as *mut c_void,
            (*e).type_.len as usize,
        );
        _strupr(&raw mut key as *mut i8);
    }
    setnum(
        (*s).omissions,
        &raw mut key as *mut i8,
        num((*s).omissions, &raw mut key as *mut i8) + 1.0f64,
    );
    (*s).rejected += 1;
}

unsafe fn is_opening(e: *mut Item) -> bool {
    return (isa(e, c"IFCOPENINGELEMENT".as_ptr().cast_mut()) as i32) != 0
        || (isa(e, c"IFCOPENINGSTANDARDCASE".as_ptr().cast_mut()) as i32) != 0;
}

unsafe fn convert(s: *mut Step, p: *mut Json, skipped: *mut i32, points: *mut V) -> bool {
    let mut floors: [Floor; 256] = [zeroed::<Floor>(); 256];
    setnum(p, c"version".as_ptr().cast_mut(), 2.0f64);
    put(p, c"walls".as_ptr().cast_mut(), node(ARRAY));
    put(p, c"wallTypes".as_ptr().cast_mut(), node(ARRAY));
    if !relationships(s, p) {
        return false;
    }
    let n: i32 = storeys(s, p, &raw mut floors as *mut Floor);
    let mut products: i32 = 0;
    if n == 0 {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*s).n {
            {
                let e: *mut Item = (*s).items.offset(i as isize);
                if !wall_entity(e) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if {
                    let place = &raw mut products;
                    *place += 1;
                    *place
                } > MAX_PRODUCTS
                    || (*s).budget == 0
                {
                    return false;
                }
                let mut g: Geometry = zeroed::<Geometry>();
                let ok: bool = read_geometry(s, e, &raw mut g, points);
                if !ok
                    || !import_wall(
                        s,
                        p,
                        e,
                        g,
                        floor_of(e, &raw mut floors as *mut Floor, n, g.f.start.z),
                        points.offset(MAX_POINTS as isize),
                    )
                {
                    omit_item(s, e);
                    *skipped += 1;
                } else {
                    (*e).consumed = true;
                }
                if {
                    let place = &raw mut (*s).vertices;
                    *place = (*place) + g.n;
                    *place
                } > 100000
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    if !heal_walls(s, p) {
        return false;
    }
    import_site(s, p);
    {
        let mut i: i32 = 0;
        'cycle2: while i < (*s).n {
            {
                let e: *mut Item = (*s).items.offset(i as isize);
                let slab: bool = slab_type(e);
                let stair: bool = (isa(e, c"IFCSTAIR".as_ptr().cast_mut()) as i32) != 0
                    || (isa(e, c"IFCRAMP".as_ptr().cast_mut()) as i32) != 0
                    || ((slab as i32) != 0
                        && (eq(arg(e, 8), c".LANDING.".as_ptr().cast_mut()) as i32) != 0
                        && !isa((*e).parent, c"IFCSTAIR".as_ptr().cast_mut()));
                let fence: bool = (isa(e, c"IFCRAILING".as_ptr().cast_mut()) as i32) != 0
                    && (eq(arg(e, 4), c"'FENCE'".as_ptr().cast_mut()) as i32) != 0;
                if ((*e).consumed as i32) != 0
                    || (!slab && !stair && !fence && !pad_type(e) && !furnishing(e))
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if {
                    let place = &raw mut products;
                    *place += 1;
                    *place
                } > MAX_PRODUCTS
                    || (*s).budget == 0
                    || (*s).vertices > 100000
                {
                    return false;
                }
                if (isa((*e).parent, c"IFCSTAIR".as_ptr().cast_mut()) as i32) != 0
                    || (isa((*e).parent, c"IFCRAMP".as_ptr().cast_mut()) as i32) != 0
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if fence {
                    (*e).consumed = import_fence(s, p, e);
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut g: Geometry = zeroed::<Geometry>();
                if !read_geometry(s, e, &raw mut g, points) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if {
                    let place = &raw mut (*s).vertices;
                    *place = (*place) + g.n;
                    *place
                } > 100000
                {
                    return false;
                }
                let l: *mut Floor = floor_of(e, &raw mut floors as *mut Floor, n, g.body.start.z);
                if stair {
                    (*e).consumed = import_stair(s, p, e, l);
                } else if g.n >= 3 {
                    (*e).consumed = (if (slab as i32) != 0 {
                        (import_slab(s, p, e, g, l) as i32)
                    } else {
                        (if (pad_type(e) as i32) != 0 {
                            (import_pier(s, p, e, g, l) as i32)
                        } else {
                            (import_object(p, e, g, l) as i32)
                        })
                    }) != 0;
                }
                if !(*e).consumed
                    && !(*e).contained
                    && !isa((*e).parent, c"IFCROOF".as_ptr().cast_mut())
                {
                    omit_item(s, e);
                }
            }
            i += 1;
        }
    }
    heights(p, &raw mut floors as *mut Floor, n);
    let rooms: *mut Faces = (calloc(n as usize, size_of::<Faces>()) as *mut Faces);
    if rooms.is_null() {
        return false;
    }
    let mut ready: [bool; 256] = [false; 256];
    let mut ok: bool = true;
    {
        let mut i: i32 = 0;
        'cycle3: while i < (*s).n {
            {
                let e: *mut Item = (*s).items.offset(i as isize);
                if !isa(e, c"IFCSPACE".as_ptr().cast_mut())
                    && !door_item(e)
                    && !window_item(e)
                    && !((is_opening(e) as i32) != 0 && (*e).fill.is_null())
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if {
                    let place = &raw mut products;
                    *place += 1;
                    *place
                } > MAX_PRODUCTS
                    || (*s).budget == 0
                    || (*s).vertices > 100000
                {
                    ok = false;
                    break 'cycle3;
                }
                if !isa(e, c"IFCSPACE".as_ptr().cast_mut()) {
                    (*e).consumed =
                        import_opening(s, p, e, &raw mut floors as *mut Floor, n, points);
                    if !(*e).consumed {
                        *skipped += 1;
                    }
                } else {
                    let mut g: Geometry = zeroed::<Geometry>();
                    if read_geometry(s, e, &raw mut g, points) {
                        let l: *mut Floor =
                            floor_of(e, &raw mut floors as *mut Floor, n, g.f.start.z);
                        let j: i32 = l.offset_from(&raw mut floors as *mut Floor) as i32;
                        if !(*(&raw mut ready as *mut bool).offset(j as isize)) {
                            (*rooms.offset(j as isize)) = detect(p, id((*l).data));
                            (*(&raw mut ready as *mut bool).offset(j as isize)) = true;
                        }
                        (*s).vertices += g.n;
                        (*e).consumed = import_space(s, p, e, g, l, rooms.offset(j as isize));
                    }
                }
                if !(*e).consumed {
                    omit_item(s, e);
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            free_faces(rooms.offset(i as isize));
            i += 1;
        }
    }
    free(rooms as *mut c_void);
    if !ok || (*s).budget == 0 || (*s).vertices > 100000 {
        return false;
    }
    let mut decks: i32 = count(get(p, c"decks".as_ptr().cast_mut()));
    {
        let mut j: i32 = 0;
        while j < count(get(p, c"roomTags".as_ptr().cast_mut())) {
            decks += ((get(
                at(get(p, c"roomTags".as_ptr().cast_mut()), j),
                c"ifcPlatformGuid".as_ptr().cast_mut(),
            ) != (null_mut::<c_void>() as *mut Json)) as i32);
            j += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle6: while i < (*s).n {
            {
                let e: *mut Item = (*s).items.offset(i as isize);
                if ((*e).consumed as i32) != 0
                    || !(*e).contained
                    || (isa(e, c"IFCBUILDINGSTOREY".as_ptr().cast_mut()) as i32) != 0
                    || (isa(e, c"IFCSITE".as_ptr().cast_mut()) as i32) != 0
                    || (isa(e, c"IFCBUILDING".as_ptr().cast_mut()) as i32) != 0
                    || (is_opening(e) as i32) != 0
                {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                if (isa(e, c"IFCRAILING".as_ptr().cast_mut()) as i32) != 0
                    && (eq(arg(e, 4), c"'Deck Rail'".as_ptr().cast_mut()) as i32) != 0
                    && decks != 0
                {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                if (isa(e, c"IFCSTAIR".as_ptr().cast_mut()) as i32) != 0
                    && (eq(arg(e, 2), c"'Deck Steps'".as_ptr().cast_mut()) as i32) != 0
                    && decks != 0
                {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                omit_item(s, e);
            }
            i += 1;
        }
    }
    if count(get(p, c"roomTags".as_ptr().cast_mut())) != 0 {
        normalize_room_tags(p);
    }
    return count(get(p, c"slabs".as_ptr().cast_mut())) != 0
        || count(get(p, c"piers".as_ptr().cast_mut())) != 0
        || count(get(p, c"walls".as_ptr().cast_mut())) != 0
        || count(get(p, c"objects".as_ptr().cast_mut())) != 0
        || count(get(p, c"beams".as_ptr().cast_mut())) != 0
        || count(get(p, c"roofPlanes".as_ptr().cast_mut())) != 0
        || count(get(p, c"decks".as_ptr().cast_mut())) != 0
        || count(get(p, c"paved".as_ptr().cast_mut())) != 0
        || count(get(p, c"propertyLines".as_ptr().cast_mut())) != 0
        || count(get(p, c"fences".as_ptr().cast_mut())) != 0
        || count(get(p, c"stairs".as_ptr().cast_mut())) != 0
        || !get(p, c"terrain".as_ptr().cast_mut()).is_null();
}

unsafe fn omit_reason(name: *mut i8) -> *mut u16 {
    if strcmp(name, c"IFCSPACE".as_ptr().cast_mut()) == 0 {
        return wide_ptr!("no enclosing room");
    }
    if strcmp(name, c"IFCDOOR".as_ptr().cast_mut()) == 0
        || strcmp(name, c"IFCWINDOW".as_ptr().cast_mut()) == 0
    {
        return wide_ptr!("missing size or matching wall");
    }
    if strcmp(name, c"IFCOPENINGELEMENT".as_ptr().cast_mut()) == 0 {
        return wide_ptr!("unmatched void or recess");
    }
    if strcmp(name, c"IFCSTAIR".as_ptr().cast_mut()) == 0
        || strcmp(name, c"IFCRAMP".as_ptr().cast_mut()) == 0
    {
        return wide_ptr!("no editable run dimensions");
    }
    if strcmp(name, c"IFCROOF".as_ptr().cast_mut()) == 0 {
        return wide_ptr!("no usable roof planes");
    }
    if strcmp(name, c"IFCSLAB".as_ptr().cast_mut()) == 0 {
        return wide_ptr!("unrecognised slab");
    }
    return wide_ptr!("unsupported shape or missing geometry");
}

unsafe fn import_report(s: *mut Step, p: *mut Json, msg: *mut u16) {
    let mut schema: [i8; 1024] = [0; 1024];
    let mut name: [i8; 1024] = [0; 1024];
    let mut program: [i8; 1024] = [0; 1024];
    let mut version: [i8; 1024] = [0; 1024];
    label(
        (if (*s).schema >= 0 {
            nth(nth((*s).values.offset((*s).schema as isize), 0), 0)
        } else {
            null_mut::<Token>()
        }),
        &raw mut schema as *mut i8,
    );
    label(arg((*s).project, 5), &raw mut name as *mut i8);
    if (*(&raw mut name as *mut i8)) == 0 {
        label(arg((*s).project, 2), &raw mut name as *mut i8);
    }
    label(arg((*s).application, 2), &raw mut program as *mut i8);
    label(arg((*s).application, 1), &raw mut version as *mut i8);
    if (*(&raw mut program as *mut i8)) == 0 && (*s).header >= 0 {
        label(
            nth((*s).values.offset((*s).header as isize), 5),
            &raw mut program as *mut i8,
        );
        if (*(&raw mut program as *mut i8)) == 0 {
            label(
                nth((*s).values.offset((*s).header as isize), 4),
                &raw mut program as *mut i8,
            );
        }
    }
    let mut title: [u16; 192] = [0; 192];
    let mut source: [u16; 192] = [0; 192];
    let mut schema0: [u16; 64] = [0; 64];
    let mut rev: [u16; 96] = [0; 96];
    wide(
        &raw mut title as *mut u16,
        ((size_of::<[u16; 192]>() / size_of::<u16>()) as i32),
        if (*(&raw mut name as *mut i8) as i32) != 0 {
            (&raw mut name as *mut i8)
        } else {
            c"Untitled project".as_ptr().cast_mut()
        },
    );
    wide(
        &raw mut source as *mut u16,
        ((size_of::<[u16; 192]>() / size_of::<u16>()) as i32),
        if (*(&raw mut program as *mut i8) as i32) != 0 {
            (&raw mut program as *mut i8)
        } else {
            c"Unknown application".as_ptr().cast_mut()
        },
    );
    wide(
        &raw mut schema0 as *mut u16,
        ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
        if (*(&raw mut schema as *mut i8) as i32) != 0 {
            (&raw mut schema as *mut i8)
        } else {
            c"IFC".as_ptr().cast_mut()
        },
    );
    wide(
        &raw mut rev as *mut u16,
        ((size_of::<[u16; 96]>() / size_of::<u16>()) as i32),
        if (*(&raw mut version as *mut i8) as i32) != 0
            && strstr(&raw mut program as *mut i8, &raw mut version as *mut i8).is_null()
        {
            (&raw mut version as *mut i8)
        } else {
            c"".as_ptr().cast_mut()
        },
    );
    let mut doors: i32 = 0;
    let mut windows: i32 = 0;
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(ops) {
            {
                doors += is(
                    at(ops, i),
                    c"kind".as_ptr().cast_mut(),
                    c"door".as_ptr().cast_mut(),
                ) as i32;
                windows += is(
                    at(ops, i),
                    c"kind".as_ptr().cast_mut(),
                    c"window".as_ptr().cast_mut(),
                ) as i32;
            }
            i += 1;
        }
    }
    let mut decks: i32 = count(get(p, c"decks".as_ptr().cast_mut()));
    {
        let mut j: i32 = 0;
        while j < count(get(p, c"roomTags".as_ptr().cast_mut())) {
            decks += ((get(
                at(get(p, c"roomTags".as_ptr().cast_mut()), j),
                c"ifcPlatformGuid".as_ptr().cast_mut(),
            ) != (null_mut::<c_void>() as *mut Json)) as i32);
            j += 1;
        }
    }
    swprintf(msg,  2048usize , wide_ptr!("Import %s as a new plan?\n%s, %hs, %s %s\n\nFloors %d    Walls %d    Wall types %d    Rooms %d\nDoors %d    Windows %d    Cased openings %d\nRoof planes %d    Beams %d    Stairs %d    Decks %d\nObjects and plants %d    Property lines %d    Fences %d    Paved areas %d"),   &raw mut title  as *mut u16 ,   &raw mut schema0  as *mut u16 , (*s).units,   &raw mut source  as *mut u16 ,   &raw mut rev  as *mut u16 , count(get(p, c"levels".as_ptr().cast_mut())), count(get(p, c"walls".as_ptr().cast_mut())), count(get(p, c"wallTypes".as_ptr().cast_mut())), count(get(p, c"roomTags".as_ptr().cast_mut())), doors, windows,   count(ops) - doors  - windows , count(get(p, c"roofPlanes".as_ptr().cast_mut())), count(get(p, c"beams".as_ptr().cast_mut())), count(get(p, c"stairs".as_ptr().cast_mut())), decks, count(get(p, c"objects".as_ptr().cast_mut())), count(get(p, c"propertyLines".as_ptr().cast_mut())), count(get(p, c"fences".as_ptr().cast_mut())), count(get(p, c"paved".as_ptr().cast_mut())));
    if count(get(p, c"slabs".as_ptr().cast_mut())) != 0
        || count(get(p, c"piers".as_ptr().cast_mut())) != 0
    {
        let mut foundation: [u16; 120] = [0; 120];
        let mut holes: i32 = 0;
        {
            let mut j: i32 = 0;
            while j < count(get(p, c"slabs".as_ptr().cast_mut())) {
                holes += flag(
                    at(get(p, c"slabs".as_ptr().cast_mut()), j),
                    c"hole".as_ptr().cast_mut(),
                ) as i32;
                j += 1;
            }
        }
        swprintf(
            &raw mut foundation as *mut u16,
            (((size_of::<[u16; 120]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("\nConcrete slabs %d    Holes %d    Piers and pads %d"),
            count(get(p, c"slabs".as_ptr().cast_mut())) - holes,
            holes,
            count(get(p, c"piers".as_ptr().cast_mut())),
        );
        wcscat(msg, &raw mut foundation as *mut u16);
    }
    if count(get(p, c"walls".as_ptr().cast_mut())) == 0 {
        wcscat(msg, wide_ptr!("\nNo walls were found."));
    }
    if (*s).assumed {
        wcscat(
            msg,
            wide_ptr!("\nThe file has no length unit. Metres were assumed."),
        );
    }
    if length((*s).shift) > 0.0f64 {
        wcscat(
            msg,
            wide_ptr!("\nThe building was moved near the plan origin."),
        );
    }
    if (*s).rejected != 0 {
        let mut n: usize = wcslen(msg);
        swprintf(
            msg.offset(n as isize),
            2048usize - n,
            wide_ptr!("\n\nItems omitted %d"),
            (*s).rejected,
        );
        {
            let mut i: i32 = 0;
            'cycle4: while i < count((*s).omissions) {
                {
                    if i >= 6 {
                        wcscat(msg, wide_ptr!("\nOther types omitted."));
                        break 'cycle4;
                    }
                    let q: *mut Json = at((*s).omissions, i);
                    n = wcslen(msg);
                    if n > 1760usize {
                        break 'cycle4;
                    }
                    swprintf(
                        msg.offset(n as isize),
                        2048usize - n,
                        wide_ptr!("\n%d %hs (%s)"),
                        (*q).number as i32,
                        (*q).key,
                        omit_reason((*q).key),
                    );
                }
                i += 1;
            }
        }
    }
    wcscat(
        msg,
        wide_ptr!("\n\nPlease check the imported plan before using it."),
    );
}

#[no_mangle]
pub unsafe extern "C" fn read_ifc_details(
    path: *mut u16,
    skipped: *mut i32,
    summary: *mut u16,
) -> *mut Json {
    (*skipped) = 0;
    let f: *mut c_void = _wfopen(path, wide_ptr!("rb"));
    if f.is_null() {
        return null_mut::<Json>();
    }
    let size: i64 = _filelengthi64(_fileno(f));
    let mut p: *mut Json = null_mut::<Json>();
    if (size > 0i64 && size <= ((32u32 * 1024u32 * 1024u32) as i64)) {
        let raw: *mut i8 = (resize(null_mut::<c_void>(), (size as usize) + 1usize) as *mut i8);
        (*raw.offset(size as isize)) = 0 as i8;
        let mut s: Step = Step {
            budget: 6000000,
            omissions: node(OBJECT),
            ..zeroed()
        };
        if fread(raw as *mut c_void, 1usize, size as usize, f) == (size as usize)
            && memchr(raw as *mut c_void, 0, size as usize).is_null()
            && (index_file(&raw mut s, raw) as i32) != 0
        {
            let points: *mut V = (resize(
                null_mut::<c_void>(),
                (((2 * MAX_POINTS) as usize) * size_of::<V>()),
            ) as *mut V);
            p = node(OBJECT);
            if !convert(&raw mut s, p, skipped, points) {
                drop(p);
                p = null_mut::<Json>();
            }
            if !p.is_null() && !summary.is_null() {
                import_report(&raw mut s, p, summary);
            }
            free(points as *mut c_void);
        }
        drop(s.omissions);
        free(s.links as *mut c_void);
        free(s.values as *mut c_void);
        free(s.items as *mut c_void);
        free(raw as *mut c_void);
    }
    fclose(f);
    return p;
}

#[no_mangle]
pub unsafe extern "C" fn read_ifc(path: *mut u16, skipped: *mut i32) -> *mut Json {
    return read_ifc_details(path, skipped, null_mut::<u16>());
}
