use crate::*;
const PLAN_DEFAULTS: i32 = 0;
const CAMERA_PAGE: i32 = 1;
const TRIM_PAGE: i32 = 2;
const NOTE_PAGE: i32 = 3;
const CABINET_PAGE: i32 = 4;
const OPENING_PAGE: i32 = 5;
const MEP_PAGE: i32 = 6;
const OTHER_PAGE: i32 = 7;
const MANAGER: i32 = 8;
#[repr(C)]
#[derive(Copy, Clone)]
struct Section {
    pub id: *mut i8,
    pub page: *mut u16,
    pub provider: i32,
}
static mut sections: [Section; 41] = unsafe {
    [
        Section {
            id: c"walls".as_ptr().cast_mut(),
            page: wide_ptr!("Walls"),
            ..zeroed()
        },
        Section {
            id: c"pony-walls".as_ptr().cast_mut(),
            page: wide_ptr!("Pony walls"),
            ..zeroed()
        },
        Section {
            id: c"floors".as_ptr().cast_mut(),
            page: wide_ptr!("Plan"),
            ..zeroed()
        },
        Section {
            id: c"room-labels".as_ptr().cast_mut(),
            page: wide_ptr!("Room labels"),
            ..zeroed()
        },
        Section {
            id: c"electrical".as_ptr().cast_mut(),
            page: wide_ptr!("Electrical"),
            ..zeroed()
        },
        Section {
            id: c"electrical-connection".as_ptr().cast_mut(),
            page: wide_ptr!("Wiring"),
            ..zeroed()
        },
        Section {
            id: c"site".as_ptr().cast_mut(),
            page: wide_ptr!("Terrain"),
            ..zeroed()
        },
        Section {
            id: c"site-driveways".as_ptr().cast_mut(),
            page: wide_ptr!("Driveways"),
            ..zeroed()
        },
        Section {
            id: c"site-sidewalks".as_ptr().cast_mut(),
            page: wide_ptr!("Sidewalks"),
            ..zeroed()
        },
        Section {
            id: c"site-fencing".as_ptr().cast_mut(),
            page: wide_ptr!("Fencing"),
            ..zeroed()
        },
        Section {
            id: c"site-plants".as_ptr().cast_mut(),
            page: wide_ptr!("Plants"),
            ..zeroed()
        },
        Section {
            id: c"location".as_ptr().cast_mut(),
            page: wide_ptr!("Site"),
            ..zeroed()
        },
        Section {
            id: c"cad-general".as_ptr().cast_mut(),
            page: wide_ptr!("CAD"),
            ..zeroed()
        },
        Section {
            id: c"cad-line-styles".as_ptr().cast_mut(),
            page: wide_ptr!("CAD"),
            ..zeroed()
        },
        Section {
            id: c"cad-arrows".as_ptr().cast_mut(),
            page: wide_ptr!("CAD arrows"),
            ..zeroed()
        },
        Section {
            id: c"schedules.door".as_ptr().cast_mut(),
            page: wide_ptr!("Schedule labels"),
            ..zeroed()
        },
        Section {
            id: c"schedules.window".as_ptr().cast_mut(),
            page: wide_ptr!("Schedule labels"),
            ..zeroed()
        },
        Section {
            id: c"templates.primaryFormat".as_ptr().cast_mut(),
            page: wide_ptr!("Plan"),
            ..zeroed()
        },
        Section {
            id: c"templates.resetSettings".as_ptr().cast_mut(),
            page: wide_ptr!("Reset Settings"),
            ..zeroed()
        },
        Section {
            id: c"roofs".as_ptr().cast_mut(),
            page: wide_ptr!("Roof"),
            ..zeroed()
        },
        Section {
            id: c"dormers".as_ptr().cast_mut(),
            page: wide_ptr!("Dormer"),
            ..zeroed()
        },
        Section {
            id: c"cameras".as_ptr().cast_mut(),
            page: wide_ptr!("Camera"),
            provider: CAMERA_PAGE,
        },
        Section {
            id: c"cameras.fullCamera".as_ptr().cast_mut(),
            page: wide_ptr!("Camera"),
            provider: CAMERA_PAGE,
        },
        Section {
            id: c"cameras.perspectiveFloorOverview".as_ptr().cast_mut(),
            page: wide_ptr!("Overviews"),
            provider: CAMERA_PAGE,
        },
        Section {
            id: c"cameras.orthoFullOverview".as_ptr().cast_mut(),
            page: wide_ptr!("Overviews"),
            provider: CAMERA_PAGE,
        },
        Section {
            id: c"cameras.orthoFloorOverview".as_ptr().cast_mut(),
            page: wide_ptr!("Overviews"),
            provider: CAMERA_PAGE,
        },
        Section {
            id: c"cameras.section".as_ptr().cast_mut(),
            page: wide_ptr!("Sections"),
            provider: CAMERA_PAGE,
        },
        Section {
            id: c"cameras.backClipped".as_ptr().cast_mut(),
            page: wide_ptr!("Sections"),
            provider: CAMERA_PAGE,
        },
        Section {
            id: c"cameras.wallElevation".as_ptr().cast_mut(),
            page: wide_ptr!("Wall elevations"),
            provider: CAMERA_PAGE,
        },
        Section {
            id: c"cameras.walkPath".as_ptr().cast_mut(),
            page: wide_ptr!("Walkthrough"),
            provider: CAMERA_PAGE,
        },
        Section {
            id: c"corner-boards".as_ptr().cast_mut(),
            page: wide_ptr!("Corner boards"),
            provider: TRIM_PAGE,
        },
        Section {
            id: c"quoins".as_ptr().cast_mut(),
            page: wide_ptr!("Quoins"),
            provider: TRIM_PAGE,
        },
        Section {
            id: c"moldings".as_ptr().cast_mut(),
            page: wide_ptr!("Moldings"),
            provider: TRIM_PAGE,
        },
        Section {
            id: c"text".as_ptr().cast_mut(),
            page: wide_ptr!("Text"),
            provider: NOTE_PAGE,
        },
        Section {
            id: c"rich-text".as_ptr().cast_mut(),
            page: wide_ptr!("Text"),
            provider: NOTE_PAGE,
        },
        Section {
            id: c"callouts".as_ptr().cast_mut(),
            page: wide_ptr!("Symbols"),
            provider: NOTE_PAGE,
        },
        Section {
            id: c"markers".as_ptr().cast_mut(),
            page: wide_ptr!("Symbols"),
            provider: NOTE_PAGE,
        },
        Section {
            id: c"layers".as_ptr().cast_mut(),
            page: null_mut::<u16>(),
            provider: MANAGER,
        },
        Section {
            id: c"room-types".as_ptr().cast_mut(),
            page: null_mut::<u16>(),
            provider: MANAGER,
        },
        Section {
            id: c"text-styles".as_ptr().cast_mut(),
            page: null_mut::<u16>(),
            provider: MANAGER,
        },
        Section {
            id: c"notes".as_ptr().cast_mut(),
            page: null_mut::<u16>(),
            provider: MANAGER,
        },
    ]
};
unsafe fn section_for(key: *mut i8) -> Section {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Section; 41]>() / size_of::<Section>()) as i32)) {
            if strcmp(
                (*(&raw mut sections as *mut Section).offset(i as isize)).id,
                key,
            ) == 0
            {
                return *(&raw mut sections as *mut Section).offset(i as isize);
            }
            i += 1;
        }
    }
    let provider: i32 = if strncmp(key, c"cabinets-".as_ptr().cast_mut(), 9usize) == 0 {
        CABINET_PAGE
    } else {
        (if strncmp(key, c"doors".as_ptr().cast_mut(), 5usize) == 0
            || strncmp(key, c"windows".as_ptr().cast_mut(), 7usize) == 0
        {
            OPENING_PAGE
        } else {
            (if strncmp(key, c"mep-defaults-".as_ptr().cast_mut(), 13usize) == 0 {
                MEP_PAGE
            } else {
                OTHER_PAGE
            })
        })
    };
    return Section {
        id: key,
        page: null_mut::<u16>(),
        provider: provider,
    };
}

unsafe fn technique_defaults() {
    let choices: *mut Json = property(app.lib.data, c"render.modes".as_ptr().cast_mut());
    let values: *mut Json = copy(property(
        app.lib.data,
        c"render.techniques".as_ptr().cast_mut(),
    ));
    merge_fields(
        values,
        property(plan(), c"rendering.techniques".as_ptr().cast_mut()),
    );
    let mut f: [Setting; 7] = [
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"camera".as_ptr().cast_mut(),
            label: wide_ptr!("Full cameras"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"cameraAlt".as_ptr().cast_mut(),
            label: wide_ptr!("Alternate camera"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"overview".as_ptr().cast_mut(),
            label: wide_ptr!("Overviews"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"overviewAlt".as_ptr().cast_mut(),
            label: wide_ptr!("Alternate overview"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"elevation".as_ptr().cast_mut(),
            label: wide_ptr!("Cross sections and elevations"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"elevationAlt".as_ptr().cast_mut(),
            label: wide_ptr!("Alternate elevation"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"_alternate".as_ptr().cast_mut(),
            label: wide_ptr!("Alternate"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Right-drag with a camera tool to use the alternate technique."
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Rendering Techniques"),
        target: values,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 7]>() / size_of::<Setting>()) as i32),
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        put(
            ensure(plan(), c"rendering".as_ptr().cast_mut(), OBJECT),
            c"techniques".as_ptr().cast_mut(),
            values,
        );
        changed(true);
    } else {
        drop(values);
    }
}

#[no_mangle]
pub unsafe extern "C" fn default_editor(key: *mut i8) {
    let s: Section = section_for(key);
    'cases1: {
        match s.provider {
            PLAN_DEFAULTS => {
                plan_defaults(s.page);
            }
            CAMERA_PAGE => {
                camera_default_page(s.page);
            }
            TRIM_PAGE => {
                molding_default_page(s.page);
            }
            NOTE_PAGE => {
                annotation_default_page(s.page);
            }
            CABINET_PAGE => {
                cabinet_defaults_for(
                    if strcmp(key, c"cabinets-general".as_ptr().cast_mut()) == 0 {
                        0
                    } else {
                        (if strcmp(key, c"cabinets-base".as_ptr().cast_mut()) == 0 {
                            1
                        } else {
                            (if strcmp(key, c"cabinets-wall".as_ptr().cast_mut()) == 0 {
                                2
                            } else {
                                3
                            })
                        })
                    },
                );
            }
            OPENING_PAGE => {
                let part: *mut i8 = strchr(key, 46);
                opening_defaults_named(if !part.is_null() {
                    part.offset(1isize)
                } else {
                    (if strcmp(key, c"doors".as_ptr().cast_mut()) == 0 {
                        c"door-interior".as_ptr().cast_mut()
                    } else {
                        c"window".as_ptr().cast_mut()
                    })
                });
            }
            MEP_PAGE => {
                mep_defaults_for(key.offset(13isize));
            }
            MANAGER => {
                if visiting_specs() {
                    return;
                }
                if strcmp(key, c"layers".as_ptr().cast_mut()) == 0 {
                    panel(P_LAYERS);
                } else if strcmp(key, c"room-types".as_ptr().cast_mut()) == 0 {
                    room_command(ROOM_DEFINITIONS);
                } else {
                    note_command(if strcmp(key, c"notes".as_ptr().cast_mut()) == 0 {
                        NOTE_TYPES
                    } else {
                        NOTE_STYLES
                    });
                }
            }
            OTHER_PAGE => {
                if strcmp(key, c"dimensions".as_ptr().cast_mut()) == 0 {
                    dim_edit_command(DIM_DEFAULTS);
                } else if strcmp(key, c"foundation".as_ptr().cast_mut()) == 0 {
                    foundation_command(FOUNDATION_DEFAULTS);
                } else if strcmp(key, c"framing".as_ptr().cast_mut()) == 0 {
                    frame_command(FRAMING_DEFAULTS);
                } else if strcmp(key, c"stairs".as_ptr().cast_mut()) == 0 {
                    stair_command(STAIR_DEFAULTS);
                } else if strcmp(key, c"estimating".as_ptr().cast_mut()) == 0 {
                    estimate_defaults();
                } else if strcmp(key, c"rendering-techniques".as_ptr().cast_mut()) == 0 {
                    technique_defaults();
                } else if strcmp(key, c"sun".as_ptr().cast_mut()) == 0 {
                    solar_command(SUN_DATE);
                }
            }
            _ => {}
        }
    }
}

unsafe fn page_member(s: Section, field0: *mut Json) -> bool {
    let page: *mut i8 = text(field0, c"page".as_ptr().cast_mut());
    let path: *mut i8 = (*field0).key;
    if (num(field0, c"type".as_ptr().cast_mut()) as i32) == ACTION_FIELD {
        return false;
    }
    if s.page.is_null() {
        return true;
    }
    if strcmp(s.id, c"electrical".as_ptr().cast_mut()) == 0
        && (strcmp(page, c"Outlets and switches".as_ptr().cast_mut()) == 0
            || strcmp(page, c"Light fixtures".as_ptr().cast_mut()) == 0)
    {
        return true;
    }
    if strcmp(s.id, c"site".as_ptr().cast_mut()) == 0
        && strcmp(page, c"Terrain modifiers".as_ptr().cast_mut()) == 0
    {
        return true;
    }
    if strcmp(s.id, c"cad-general".as_ptr().cast_mut()) == 0
        && strcmp(page, c"CAD editing".as_ptr().cast_mut()) == 0
    {
        return true;
    }
    if strcmp(s.id, c"moldings".as_ptr().cast_mut()) == 0
        && strcmp(page, c"Finish".as_ptr().cast_mut()) == 0
    {
        return true;
    }
    let mut wide_page: [u16; 160] = [0; 160];
    wide(
        &raw mut wide_page as *mut u16,
        ((size_of::<[u16; 160]>() / size_of::<u16>()) as i32),
        page,
    );
    if wcscmp(&raw mut wide_page as *mut u16, s.page) != 0 {
        return false;
    }
    if strcmp(s.id, c"schedules.door".as_ptr().cast_mut()) == 0 {
        return strncmp(path, c"scheduleLabels.door.".as_ptr().cast_mut(), 20usize) == 0;
    }
    if strcmp(s.id, c"schedules.window".as_ptr().cast_mut()) == 0 {
        return strncmp(path, c"scheduleLabels.window.".as_ptr().cast_mut(), 22usize) == 0;
    }
    if strcmp(s.id, c"floors".as_ptr().cast_mut()) == 0
        || strcmp(s.id, c"templates.primaryFormat".as_ptr().cast_mut()) == 0
    {
        let floor0: bool = strcmp(path, c"ceilingHeight".as_ptr().cast_mut()) == 0
            || strcmp(path, c"floorThickness".as_ptr().cast_mut()) == 0;
        return (floor0 as i32) == ((strcmp(s.id, c"floors".as_ptr().cast_mut()) == 0) as i32);
    }
    if strcmp(s.id, c"cameras".as_ptr().cast_mut()) == 0
        || strcmp(s.id, c"cameras.fullCamera".as_ptr().cast_mut()) == 0
    {
        let general: bool = strcmp(path, c"bumpWalls".as_ptr().cast_mut()) == 0
            || strcmp(path, c"alwaysShowActive".as_ptr().cast_mut()) == 0;
        return (general as i32) == ((strcmp(s.id, c"cameras".as_ptr().cast_mut()) == 0) as i32);
    }
    if strcmp(s.id, c"cameras.section".as_ptr().cast_mut()) == 0
        || strcmp(s.id, c"cameras.backClipped".as_ptr().cast_mut()) == 0
    {
        return ((strcmp(path, c"backClippedPoche".as_ptr().cast_mut()) == 0) as i32)
            == ((strcmp(s.id, c"cameras.backClipped".as_ptr().cast_mut()) == 0) as i32);
    }
    if strcmp(
        s.id,
        c"cameras.perspectiveFloorOverview".as_ptr().cast_mut(),
    ) == 0
    {
        return strncmp(path, c"floor".as_ptr().cast_mut(), 5usize) == 0;
    }
    if strcmp(s.id, c"cameras.orthoFullOverview".as_ptr().cast_mut()) == 0 {
        return strcmp(path, c"orthoShadows".as_ptr().cast_mut()) == 0;
    }
    if strcmp(s.id, c"cameras.orthoFloorOverview".as_ptr().cast_mut()) == 0 {
        return strncmp(path, c"orthoFloor".as_ptr().cast_mut(), 10usize) == 0;
    }
    if strcmp(s.id, c"cad-line-styles".as_ptr().cast_mut()) == 0 {
        return strcmp(path, c"cadDefaults.dash".as_ptr().cast_mut()) == 0;
    }
    if strcmp(s.id, c"rich-text".as_ptr().cast_mut()) == 0 {
        return strcmp(path, c"richWidth".as_ptr().cast_mut()) == 0;
    }
    if strcmp(s.id, c"text".as_ptr().cast_mut()) == 0 {
        return !(strcmp(path, c"richWidth".as_ptr().cast_mut()) == 0);
    }
    if strcmp(s.id, c"callouts".as_ptr().cast_mut()) == 0 {
        return strcmp(path, c"calloutShape".as_ptr().cast_mut()) == 0;
    }
    if strcmp(s.id, c"markers".as_ptr().cast_mut()) == 0 {
        return !(strcmp(path, c"calloutShape".as_ptr().cast_mut()) == 0);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn default_fields_for(key: *mut i8) -> *mut Json {
    let s: Section = section_for(key);
    let fields: *mut Json = node(OBJECT);
    if !visit_defaults(key, fields, null_mut::<Json>()) {
        drop(fields);
        return null_mut::<Json>();
    }
    {
        let mut i: i32 = count(fields) - 1;
        while i >= 0 {
            if !page_member(s, at(fields, i)) {
                remove_at(fields, i);
            }
            i -= 1;
        }
    }
    return fields;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Batch {
    pub entry: *mut Json,
    pub section: Section,
    pub fields: *mut Json,
    pub changes: *mut Json,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Entry {
    pub page: [u16; 256],
    pub label: [u16; 256],
    pub name: [i8; 32],
    pub original: *mut Json,
    pub provider: *mut Batch,
}
unsafe fn batch_defaults(h: *mut c_void, wanted: *mut *mut Json, count0: i32) {
    let mut groups: [Batch; 128] = [zeroed::<Batch>(); 128];
    let mut n: i32 = 0;
    let mut total: i32 = 0;
    'to_done: {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count0 {
                {
                    let s: Section = section_for(id(*wanted.offset(i as isize)));
                    if s.provider == MANAGER {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let mut k: i32 = 0;
                    while (k < n
                        && (s.provider >= CABINET_PAGE
                            || (*(&raw mut groups as *mut Batch).offset(k as isize))
                                .section
                                .provider
                                != s.provider))
                    {
                        k += 1;
                    }
                    if k == n {
                        let g: *mut Batch = (&raw mut groups as *mut Batch).offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        }
                            as isize);
                        (*g) = Batch {
                            entry: *wanted.offset(i as isize),
                            section: s,
                            fields: node(OBJECT),
                            changes: node(OBJECT),
                        };
                        if !visit_defaults(s.id, (*g).fields, null_mut::<Json>()) {
                            native_prompt(
                                h,
                                wide_ptr!("Open this section by itself to edit its defaults."),
                                wide_ptr!("Default Settings"),
                                (0 | 64) as u32,
                            );
                            break 'to_done;
                        }
                    }
                    let fields: *mut Json =
                        (*(&raw mut groups as *mut Batch).offset(k as isize)).fields;
                    {
                        let mut j: i32 = 0;
                        while j < count(fields) {
                            {
                                let m: *mut Json = at(fields, j);
                                if !flag(m, c"include".as_ptr().cast_mut())
                                    && (page_member(s, m) as i32) != 0
                                {
                                    setbool(m, c"include".as_ptr().cast_mut(), true);
                                    total += 1;
                                }
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        if total > 0 {
            let info: *mut Entry = (resize(
                null_mut::<c_void>(),
                (size_of::<Entry>() * (total as usize)),
            ) as *mut Entry);
            let fields: *mut Setting = (resize(
                null_mut::<c_void>(),
                (size_of::<Setting>() * (total as usize)),
            ) as *mut Setting);
            let defaults: *mut Json = node(OBJECT);
            let changes: *mut Json = node(OBJECT);
            let mut used: i32 = 0;
            {
                let mut i: i32 = 0;
                while i < n {
                    {
                        let g: *mut Batch = (&raw mut groups as *mut Batch).offset(i as isize);
                        {
                            let mut j: i32 = 0;
                            'cycle5: while j < count((*g).fields) {
                                {
                                    let m: *mut Json = at((*g).fields, j);
                                    if !flag(m, c"include".as_ptr().cast_mut()) {
                                        {
                                            j += 1;
                                            continue 'cycle5;
                                        }
                                    }
                                    let e: *mut Entry = info.offset(used as isize);
                                    (*e).provider = g;
                                    (*e).original = m;
                                    let mut page: [u16; 160] = [0; 160];
                                    let mut name: [u16; 80] = [0; 80];
                                    wide(
                                        &raw mut name as *mut u16,
                                        ((size_of::<[u16; 80]>() / size_of::<u16>()) as i32),
                                        text((*g).entry, c"label".as_ptr().cast_mut()),
                                    );
                                    wide(
                                        &raw mut page as *mut u16,
                                        ((size_of::<[u16; 160]>() / size_of::<u16>()) as i32),
                                        text(m, c"page".as_ptr().cast_mut()),
                                    );
                                    if (*g).section.provider >= CABINET_PAGE
                                        && (*g).section.provider <= MEP_PAGE
                                    {
                                        swprintf(
                                            &raw mut (*e).page as *mut u16,
                                            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32)
                                                as usize),
                                            wide_ptr!("%ls - %ls"),
                                            &raw mut name as *mut u16,
                                            &raw mut page as *mut u16,
                                        );
                                    } else {
                                        wcscpy(
                                            &raw mut (*e).page as *mut u16,
                                            &raw mut page as *mut u16,
                                        );
                                    }
                                    wide(
                                        &raw mut (*e).label as *mut u16,
                                        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                                        text(m, c"label".as_ptr().cast_mut()),
                                    );
                                    snprintf(
                                        &raw mut (*e).name as *mut i8,
                                        size_of::<[i8; 32]>(),
                                        c"setting%d".as_ptr().cast_mut(),
                                        used,
                                    );
                                    (*fields.offset({
                                        let place = &raw mut used;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    }
                                        as isize)) = Setting {
                                        page: &raw mut (*e).page as *mut u16,
                                        path: &raw mut (*e).name as *mut i8,
                                        label: &raw mut (*e).label as *mut u16,
                                        type_: num(m, c"type".as_ptr().cast_mut()) as i32,
                                        initial: num(m, c"initial".as_ptr().cast_mut()),
                                        min: num(m, c"min".as_ptr().cast_mut()),
                                        max: num(m, c"max".as_ptr().cast_mut()),
                                        options: null_mut::<i8>(),
                                        items: get(m, c"items".as_ptr().cast_mut()),
                                    };
                                    put(
                                        defaults,
                                        &raw mut (*e).name as *mut i8,
                                        copy(get(m, c"value".as_ptr().cast_mut())),
                                    );
                                }
                                j += 1;
                            }
                        }
                    }
                    i += 1;
                }
            }
            let mut ui: Inspector = Inspector {
                title: wide_ptr!("Edit Default Settings"),
                target: changes,
                fields: fields,
                count: used,
                owner: h,
                initial_page: null_mut::<u16>(),
                defaults: defaults,
                ..zeroed()
            };
            if (inspect_settings(&raw mut ui) as i32) != 0 && count(changes) != 0 {
                let mut ok: bool = true;
                {
                    let mut i: i32 = 0;
                    while i < used {
                        {
                            let e: *mut Entry = info.offset(i as isize);
                            let value: *mut Json = get(changes, &raw mut (*e).name as *mut i8);
                            if !value.is_null() {
                                put((*(*e).provider).changes, (*(*e).original).key, copy(value));
                            }
                        }
                        i += 1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    while (i < n && (ok as i32) != 0) {
                        {
                            let g: *mut Batch = (&raw mut groups as *mut Batch).offset(i as isize);
                            if count((*g).changes) != 0 {
                                ok = visit_defaults((*g).section.id, (*g).fields, (*g).changes);
                            }
                        }
                        i += 1;
                    }
                }
                changed(ok);
            }
            drop(defaults);
            drop(changes);
            free(info as *mut c_void);
            free(fields as *mut c_void);
        } else {
            {
                let mut i: i32 = 0;
                while i < count0 {
                    default_editor(id(*wanted.offset(i as isize)));
                    i += 1;
                }
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                drop((*(&raw mut groups as *mut Batch).offset(i as isize)).fields);
                drop((*(&raw mut groups as *mut Batch).offset(i as isize)).changes);
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn category_defaults(first: *mut i8) {
    let list: *mut Json = get(app.lib.data, c"defaultSections".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            {
                let children: *mut Json = get(at(list, i), c"children".as_ptr().cast_mut());
                let initial: *mut Json = find_id(children, first);
                if initial.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut wanted: [*mut Json; 128] = {
                    let mut values = [null_mut::<Json>(); 128];
                    values[0] = initial;
                    values
                };
                let mut n: i32 = 1;
                {
                    let mut k: i32 = 0;
                    while k < count(children) {
                        {
                            let entry: *mut Json = at(children, k);
                            if (entry != initial
                                && (*id(entry) as i32) != 0
                                && n < ((size_of::<[*mut Json; 128]>() / size_of::<*mut Json>())
                                    as i32))
                            {
                                (*(&raw mut wanted as *mut *mut Json).offset({
                                    let place = &raw mut n;
                                    let old = *place;
                                    *place += 1;
                                    old
                                }
                                    as isize)) = entry;
                            }
                        }
                        k += 1;
                    }
                }
                batch_defaults(app.main, &raw mut wanted as *mut *mut Json, n);
                return;
            }
            i += 1;
        }
    }
    default_editor(first);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct TreeRow {
    pub item: *mut Json,
    pub node: *mut c_void,
    pub parent: i32,
    pub visible: bool,
    pub chosen: bool,
    pub expanded: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct DefaultTree {
    pub layout: DialogLayout,
    pub tree: *mut c_void,
    pub rows: [TreeRow; 128],
    pub n: i32,
    pub anchor: i32,
    pub updating: bool,
    pub search: bool,
    pub first: *mut i8,
}
unsafe fn row_index(d: *mut DefaultTree, node0: *mut c_void) -> i32 {
    if node0.is_null() {
        return -1i32;
    }
    {
        let mut i: i32 = 0;
        while i < (*d).n {
            if (*(&raw mut (*d).rows as *mut TreeRow).offset(i as isize)).node == node0 {
                return i;
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn tree_cursor(d: *mut DefaultTree) -> i32 {
    return row_index(
        d,
        (SendMessageW(
            (*d).tree,
            (4352 + 10) as u32,
            9u64,
            (null_mut::<c_void>() as i64),
        ) as *mut c_void),
    );
}

unsafe fn unfolded(d: *mut DefaultTree, i: i32) -> bool {
    let parent: i32 = (*(&raw mut (*d).rows as *mut TreeRow).offset(i as isize)).parent;
    return (((*(&raw mut (*d).rows as *mut TreeRow).offset(i as isize)).visible as i32) != 0
        && (parent < 0
            || ((SendMessageW(
                (*d).tree,
                (4352 + 39) as u32,
                (*(&raw mut (*d).rows as *mut TreeRow).offset(parent as isize)).node as u64,
                32i64,
            ) as u32)
                & 32u32)
                != 0));
}

unsafe fn selected_entries(d: *mut DefaultTree, entries: *mut *mut Json) -> i32 {
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*d).n {
            {
                let r: *mut TreeRow = (&raw mut (*d).rows as *mut TreeRow).offset(i as isize);
                if ((*r).visible as i32) != 0
                    && (*id((*r).item) as i32) != 0
                    && ((((*r).chosen as i32) != 0 && (unfolded(d, i) as i32) != 0)
                        || ((*r).parent >= 0
                            && ((*(&raw mut (*d).rows as *mut TreeRow).offset((*r).parent as isize))
                                .chosen as i32)
                                != 0))
                {
                    if !entries.is_null() {
                        (*entries.offset(n as isize)) = (*r).item;
                    }
                    n += 1;
                }
            }
            i += 1;
        }
    }
    return n;
}

unsafe fn tree_detail(h: *mut c_void, d: *mut DefaultTree) {
    let n: i32 = selected_entries(d, null_mut::<*mut Json>());
    EnableWindow(GetDlgItem(h, 1), (n > 0) as i32);
    let mut label: [u16; 256] = [0; 256];
    if (SendMessageW((*d).tree, (4352 + 5) as u32, 0u64, 0i64) as u32) == 0 {
        wcscpy(
            &raw mut label as *mut u16,
            wide_ptr!("No default settings match your search."),
        );
    } else if n > 1 {
        swprintf(
            &raw mut label as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d sections selected"),
            n,
        );
    } else {
        wcscpy(
            &raw mut label as *mut u16,
            wide_ptr!("Use Ctrl or Shift to select multiple sections."),
        );
    }
    SetDlgItemTextW(h, 12, &raw mut label as *mut u16);
    InvalidateRect((*d).tree, null_mut::<tagRECT>(), 0);
}

unsafe fn tree_select(h: *mut c_void, d: *mut DefaultTree, i: i32, ctrl: bool, shift: bool) {
    if i < 0 || i >= (*d).n {
        return;
    }
    if !ctrl {
        {
            let mut k: i32 = 0;
            while k < (*d).n {
                (*(&raw mut (*d).rows as *mut TreeRow).offset(k as isize)).chosen = false;
                k += 1;
            }
        }
    }
    if (shift as i32) != 0 && (*d).anchor >= 0 && (unfolded(d, (*d).anchor) as i32) != 0 {
        {
            let mut k: i32 = if (*d).anchor < i { (*d).anchor } else { i };
            while k <= (if (*d).anchor > i { (*d).anchor } else { i }) {
                if unfolded(d, k) {
                    (*(&raw mut (*d).rows as *mut TreeRow).offset(k as isize)).chosen = true;
                }
                k += 1;
            }
        }
    } else {
        (*(&raw mut (*d).rows as *mut TreeRow).offset(i as isize)).chosen =
            !ctrl || !(*(&raw mut (*d).rows as *mut TreeRow).offset(i as isize)).chosen;
        (*d).anchor = i;
    }
    (*d).updating = true;
    (SendMessageW(
        (*d).tree,
        (4352 + 11) as u32,
        9u64,
        (*(&raw mut (*d).rows as *mut TreeRow).offset(i as isize)).node as i64,
    ) as i32);
    (SendMessageW(
        (*d).tree,
        (4352 + 20) as u32,
        0u64,
        (*(&raw mut (*d).rows as *mut TreeRow).offset(i as isize)).node as i64,
    ) as i32);
    (*d).updating = false;
    tree_detail(h, d);
}

unsafe fn contains_words(item: *mut Json, words: *mut *mut u16, n: i32) -> bool {
    if n == 0 {
        return true;
    }
    let mut name: [u16; 256] = [0; 256];
    let mut terms: [u16; 4096] = [0; 4096];
    wide(
        &raw mut name as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        text(item, c"label".as_ptr().cast_mut()),
    );
    wide(
        &raw mut terms as *mut u16,
        ((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32),
        text(item, c"keywords".as_ptr().cast_mut()),
    );
    {
        let mut i: i32 = 0;
        while i < n {
            if StrStrIW(&raw mut name as *mut u16, *words.offset(i as isize)).is_null()
                && StrStrIW(&raw mut terms as *mut u16, *words.offset(i as isize)).is_null()
            {
                return false;
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn tree_filter(h: *mut c_void, d: *mut DefaultTree) {
    let mut query: [u16; 256] = [0; 256];
    let mut words: [*mut u16; 128] = [null_mut::<u16>(); 128];
    let mut ctx: *mut u16 = null_mut::<u16>();
    GetDlgItemTextW(
        h,
        11,
        &raw mut query as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
    );
    let mut n: i32 = 0;
    {
        let mut word: *mut u16 = wcstok_s(
            &raw mut query as *mut u16,
            wide_ptr!(" \t\r\n"),
            &raw mut ctx,
        );
        while (!word.is_null()
            && n < ((size_of::<[*mut u16; 128]>() / size_of::<*mut u16>()) as i32))
        {
            (*(&raw mut words as *mut *mut u16).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = word;
            word = wcstok_s(null_mut::<u16>(), wide_ptr!(" \t\r\n"), &raw mut ctx);
        }
    }
    (*d).search = n > 0;
    (*d).updating = true;
    SendMessageW((*d).tree, 11u32, 0u64, 0i64);
    (SendMessageW(
        (*d).tree,
        (4352 + 1) as u32,
        0u64,
        ((-65536i32 as u64) as *mut c_void) as i64,
    ) as i32);
    let mut show_group: bool = false;
    {
        let mut i: i32 = 0;
        while i < (*d).n {
            {
                let r: *mut TreeRow = (&raw mut (*d).rows as *mut TreeRow).offset(i as isize);
                (*r).node = null_mut::<c_void>();
                (*r).chosen = false;
                if (*r).parent < 0 {
                    show_group = contains_words((*r).item, &raw mut words as *mut *mut u16, n);
                }
                (*r).visible = (show_group as i32) != 0
                    || (contains_words((*r).item, &raw mut words as *mut *mut u16, n) as i32) != 0;
                if (*r).parent >= 0 && ((*r).visible as i32) != 0 {
                    (*(&raw mut (*d).rows as *mut TreeRow).offset((*r).parent as isize)).visible =
                        true;
                }
            }
            i += 1;
        }
    }
    let mut first: i32 = -1i32;
    let mut best: i32 = -1i32;
    {
        let mut i: i32 = 0;
        'cycle3: while i < (*d).n {
            {
                let r: *mut TreeRow = (&raw mut (*d).rows as *mut TreeRow).offset(i as isize);
                if !(*r).visible {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut text0: [u16; 256] = [0; 256];
                wide(
                    &raw mut text0 as *mut u16,
                    ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                    text((*r).item, c"label".as_ptr().cast_mut()),
                );
                let parent: *mut c_void = if (*r).parent >= 0 {
                    (*(&raw mut (*d).rows as *mut TreeRow).offset((*r).parent as isize)).node
                } else {
                    ((-65536i32 as u64) as *mut c_void)
                };
                let mut insert: tagTVINSERTSTRUCTW = tagTVINSERTSTRUCTW {
                    hParent: parent,
                    hInsertAfter: (-65534i32 as u64) as *mut c_void,
                    ..zeroed()
                };
                insert.anon.item = tagTVITEMW {
                    mask: (1 | 4) as u32,
                    pszText: &raw mut text0 as *mut u16,
                    lParam: i as i64,
                    ..zeroed()
                };
                (*r).node =
                    SendMessageW((*d).tree, (4352 + 50) as u32, 0u64, &raw mut insert as i64)
                        as *mut c_void;
                if (((*r).parent < 0 || ((*d).search as i32) != 0)
                    && (!(*d).search || (*id((*r).item) as i32) != 0))
                {
                    let mut score: i32 = 0;
                    if ((*d).search as i32) != 0
                        && (*r).parent >= 0
                        && (contains_words(
                            (*(&raw mut (*d).rows as *mut TreeRow).offset((*r).parent as isize))
                                .item,
                            &raw mut words as *mut *mut u16,
                            n,
                        ) as i32)
                            != 0
                    {
                        score = 1;
                    }
                    if ((*d).search as i32) != 0
                        && n == 1
                        && _wcsicmp(
                            *(&raw mut words as *mut *mut u16).offset(0isize),
                            &raw mut text0 as *mut u16,
                        ) == 0
                    {
                        score = 2;
                    }
                    if score > best {
                        first = i;
                        best = score;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*d).n {
            {
                let r: *mut TreeRow = (&raw mut (*d).rows as *mut TreeRow).offset(i as isize);
                if (!(*r).node.is_null()
                    && (*r).parent < 0
                    && (((*r).expanded as i32) != 0 || ((*d).search as i32) != 0))
                {
                    (SendMessageW((*d).tree, (4352 + 2) as u32, 2u64, (*r).node as i64) as i32);
                }
            }
            i += 1;
        }
    }
    (*d).anchor = -1i32;
    (*d).updating = false;
    tree_select(h, d, first, false, false);
    SendMessageW((*d).tree, 11u32, 1u64, 0i64);
    tree_detail(h, d);
}

unsafe fn edit_selected(h: *mut c_void, d: *mut DefaultTree) {
    let mut wanted: [*mut Json; 128] = [null_mut::<Json>(); 128];
    let n: i32 = selected_entries(d, &raw mut wanted as *mut *mut Json);
    if n == 0 {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            if strcmp(
                id(*(&raw mut wanted as *mut *mut Json).offset(i as isize)),
                c"layers".as_ptr().cast_mut(),
            ) == 0
            {
                EndDialog(h, 1i64);
                panel(P_LAYERS);
                return;
            }
            i += 1;
        }
    }
    if n == 1 {
        default_editor(id(*(&raw mut wanted as *mut *mut Json).offset(0isize)));
    } else {
        batch_defaults(h, &raw mut wanted as *mut *mut Json, n);
    }
    SetFocus((*d).tree);
}

unsafe extern "C" fn defaults_tree_input(
    tree: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    let d: *mut DefaultTree = data as *mut DefaultTree;
    if msg == 130u32 {
        RemoveWindowSubclass(tree, defaults_tree_input as *mut c_void, sid);
    }
    if msg == 513u32 {
        let mut ht: tagTVHITTESTINFO = tagTVHITTESTINFO {
            pt: tagPOINT {
                x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
            },
            ..zeroed()
        };
        (SendMessageW(tree, (4352 + 17) as u32, 0u64, &raw mut ht as i64) as *mut c_void);
        if !ht.hItem.is_null() && (ht.flags & (((4 | 2) | 32) as u32)) != 0 {
            SetFocus(tree);
            tree_select(
                GetParent(tree),
                d,
                row_index(d, ht.hItem),
                (wp & 8u64) != 0u64,
                (wp & 4u64) != 0u64,
            );
            return 0i64;
        }
    }
    if msg == 256u32 {
        if (wp == 70u64 && (GetKeyState(17) as i32) < 0) {
            SetFocus(GetDlgItem(GetParent(tree), 11));
            SendDlgItemMessageW(GetParent(tree), 11, 177u32, 0u64, -1i32 as i64);
            return 0i64;
        }
        if wp == 32u64 {
            tree_select(GetParent(tree), d, tree_cursor(d), true, false);
            return 0i64;
        }
    }
    return DefSubclassProc(tree, msg, wp, lp);
}

unsafe extern "C" fn defaults_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut DefaultTree = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut DefaultTree);
    if msg == 272u32 {
        static mut anchors: [DialogAnchor; 6] = unsafe {
            [
                DialogAnchor {
                    id: 10,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 11,
                    flags: GROW_X,
                },
                DialogAnchor {
                    id: 12,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 13,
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
        d = lp as *mut DefaultTree;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        init_dialog_layout(
            h,
            &raw mut (*d).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 6]>() / size_of::<DialogAnchor>()) as i32),
        );
        SendDlgItemMessageW(h, 11, 197u32, 255u64, 0i64);
        SendDlgItemMessageW(
            h,
            11,
            (5376 + 1) as u32,
            1u64,
            wide_ptr!("Search default settings") as i64,
        );
        (*d).tree = GetDlgItem(h, 10);
        (SendMessageW((*d).tree, (4352 + 44) as u32, 4u64, 4i64) as u32);
        SetWindowSubclass(
            (*d).tree,
            defaults_tree_input as *mut c_void,
            1u64,
            d as u64,
        );
        let items: *mut Json = get(app.lib.data, c"defaultSections".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(items) {
                {
                    let parent: i32 = (*d).n;
                    if parent == 128 {
                        break 'cycle1;
                    }
                    let entry: *mut Json = at(items, i);
                    let children: *mut Json = get(entry, c"children".as_ptr().cast_mut());
                    (*(&raw mut (*d).rows as *mut TreeRow).offset({
                        let place = &raw mut (*d).n;
                        let old = *place;
                        *place += 1;
                        old
                    }
                        as isize)) = TreeRow {
                        item: entry,
                        parent: -1i32,
                        ..zeroed()
                    };
                    {
                        let mut j: i32 = 0;
                        'cycle2: while j < count(children) {
                            {
                                if (*d).n == 128 {
                                    break 'cycle2;
                                }
                                (*(&raw mut (*d).rows as *mut TreeRow).offset({
                                    let place = &raw mut (*d).n;
                                    let old = *place;
                                    *place += 1;
                                    old
                                }
                                    as isize)) = TreeRow {
                                    item: at(children, j),
                                    parent: parent,
                                    ..zeroed()
                                };
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        tree_filter(h, d);
        if !(*d).first.is_null() {
            {
                let mut i: i32 = 0;
                'cycle3: while i < (*d).n {
                    {
                        let row: *mut TreeRow =
                            (&raw mut (*d).rows as *mut TreeRow).offset(i as isize);
                        if !is((*row).item, c"id".as_ptr().cast_mut(), (*d).first) {
                            {
                                i += 1;
                                continue 'cycle3;
                            }
                        }
                        if (*row).parent >= 0 {
                            (SendMessageW(
                                (*d).tree,
                                (4352 + 2) as u32,
                                2u64,
                                (*(&raw mut (*d).rows as *mut TreeRow)
                                    .offset((*row).parent as isize))
                                .node as i64,
                            ) as i32);
                        }
                        tree_select(h, d, i, false, false);
                        (SendMessageW((*d).tree, (4352 + 20) as u32, 0u64, (*row).node as i64)
                            as i32);
                        break 'cycle3;
                    }
                    i += 1;
                }
            }
        }
        SetFocus(GetDlgItem(h, 11));
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*d).layout, msg, wp, lp) {
        return 1i64;
    }
    if msg == 78u32 && wp == 10u64 && !(*d).updating {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).code == (-451i32 as u32) {
            tree_select(
                h,
                d,
                tree_cursor(d),
                ((GetKeyState(17) as i32) < 0),
                ((GetKeyState(16) as i32) < 0),
            );
        } else if (*n).code == (-455i32 as u32) {
            let ev: *mut tagNMTREEVIEWW = n as *mut tagNMTREEVIEWW;
            let i: i32 = row_index(d, (*ev).itemNew.hItem);
            if i >= 0 && !(*d).search {
                (*(&raw mut (*d).rows as *mut TreeRow).offset(i as isize)).expanded =
                    (*ev).action == 2u32;
            }
            tree_detail(h, d);
        } else if (*n).code == (-12i32 as u32) {
            let ev: *mut tagNMTVCUSTOMDRAW = n as *mut tagNMTVCUSTOMDRAW;
            let mut result: i64 = 0i64;
            if (*ev).nmcd.dwDrawStage == 1u32 {
                result = 32i64;
            } else if (*ev).nmcd.dwDrawStage == ((65536 | 1) as u32) {
                let i: i32 = (*ev).nmcd.lItemlParam as i32;
                if i >= 0 && i < (*d).n {
                    (*ev).nmcd.uItemState &= !1 as u32;
                    (*ev).clrText = ui_palette.text;
                    (*ev).clrTextBk = if ((*(&raw mut (*d).rows as *mut TreeRow).offset(i as isize))
                        .chosen as i32)
                        != 0
                    {
                        ui_palette.pressed
                    } else {
                        ui_palette.field
                    };
                    result = 2i64;
                }
            }
            SetWindowLongPtrW(h, 0, result);
            return 1i64;
        } else if (*n).code == (-3i32 as u32) || (*n).code == (-4i32 as u32) {
            let i: i32 = tree_cursor(d);
            if (i < 0
                || ((*n).code == (-3i32 as u32)
                    && (*id((*(&raw mut (*d).rows as *mut TreeRow).offset(i as isize)).item)) == 0))
            {
                return 0i64;
            }
            if (*n).code == (-3i32 as u32) {
                tree_select(h, d, i, false, false);
            }
            edit_selected(h, d);
            SetWindowLongPtrW(h, 0, 1i64);
        } else {
            return 0i64;
        }
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 11 && ((((wp >> 16) & 65535u64) as u16) as i32) == 768 {
        tree_filter(h, d);
    } else if cmd == 1 {
        edit_selected(h, d);
    } else if cmd == 2 {
        EndDialog(h, 2i64);
    } else if cmd == 13 {
        native_prompt(h, wide_ptr!("Search by category, setting or field name. Select a category to edit its sections together, or hold Ctrl or Shift to select several sections. Use OK in the editor to save changes in the plan. Manage room types, text styles and note types individually."), wide_ptr!("Default Settings"),  (0 | 64) as u32 );
    } else {
        return 0i64;
    }
    return 1i64;
}

#[no_mangle]
pub unsafe extern "C" fn default_settings(first: *mut i8) {
    let mut d: DefaultTree = DefaultTree {
        first: first,
        ..zeroed()
    };
    native_dialog(
        app.instance,
        (222u16 as u64) as *mut u16,
        app.main,
        defaults_proc as *mut c_void,
        &raw mut d as i64,
    );
}
