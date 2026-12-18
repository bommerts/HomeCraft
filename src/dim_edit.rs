use crate::*;
#[no_mangle]
pub unsafe extern "C" fn dim_detach_auto(d: *mut Json) {
    unset(d, c"auto".as_ptr().cast_mut());
    unset(d, c"autoRoom".as_ptr().cast_mut());
    unset(d, c"autoAt".as_ptr().cast_mut());
    unset(d, c"autoKind".as_ptr().cast_mut());
}

static mut appearance: [Setting; 22] = unsafe {
    [
        Setting {
            page: wide_ptr!("Line and text"),
            path: c"textSize".as_ptr().cast_mut(),
            label: wide_ptr!("Text height"),
            type_: POSITIVE,
            initial: 6.0f64,
            min: 0.1f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Line and text"),
            path: c"textPos".as_ptr().cast_mut(),
            label: wide_ptr!("Text position"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"above=Above|centered=Centered|below=Below"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Line and text"),
            path: c"arrow".as_ptr().cast_mut(),
            label: wide_ptr!("End mark"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"tick=Tick|arrow=Filled arrow|open=Open arrow|dot=Dot|none=None"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Line and text"),
            path: c"arrowSize".as_ptr().cast_mut(),
            label: wide_ptr!("Mark size (0 for auto)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Line and text"),
            path: c"color".as_ptr().cast_mut(),
            label: wide_ptr!("Line color (#RRGGBB)"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#22211e".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Line and text"),
            path: c"weight".as_ptr().cast_mut(),
            label: wide_ptr!("Line weight"),
            type_: REAL_VALUE,
            initial: 0.75f64,
            min: 0.01f64,
            max: 24.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Line and text"),
            path: c"layer".as_ptr().cast_mut(),
            label: wide_ptr!("Layer"),
            type_: LABEL,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"dimensions".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Line and text"),
            path: c"textColor".as_ptr().cast_mut(),
            label: wide_ptr!("Text color (#RRGGBB)"),
            type_: HEX_COLOR,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"textBold".as_ptr().cast_mut(),
            label: wide_ptr!("Bold text"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"textItalic".as_ptr().cast_mut(),
            label: wide_ptr!("Italic text"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"textFill".as_ptr().cast_mut(),
            label: wide_ptr!("White background"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"leader".as_ptr().cast_mut(),
            label: wide_ptr!("Leaders"),
            type_: CHOICE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"none=None|straight=Straight|square=Square"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"leaderArrow".as_ptr().cast_mut(),
            label: wide_ptr!("Arrow on leaders"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"rounding".as_ptr().cast_mut(),
            label: wide_ptr!("Round by"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"grid=Common grid|distance=Each distance"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"roundPlus".as_ptr().cast_mut(),
            label: wide_ptr!("Show rounding sign"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"roundTilde".as_ptr().cast_mut(),
            label: wide_ptr!("Show ~ when rounded"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Extensions"),
            path: c"extGap".as_ptr().cast_mut(),
            label: wide_ptr!("Gap at object"),
            type_: DISTANCE,
            initial: 3.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Extensions"),
            path: c"extOver".as_ptr().cast_mut(),
            label: wide_ptr!("Beyond line"),
            type_: DISTANCE,
            initial: 3.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Extensions"),
            path: c"extMode".as_ptr().cast_mut(),
            label: wide_ptr!("Length measured from"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"gap=Measured object|toward=Dimension line"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Extensions"),
            path: c"extToward".as_ptr().cast_mut(),
            label: wide_ptr!("Toward object"),
            type_: DISTANCE,
            initial: 12.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Extensions"),
            path: c"centerSameAngle".as_ptr().cast_mut(),
            label: wide_ptr!("Rotate center marks"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Extensions"),
            path: c"centerOffset".as_ptr().cast_mut(),
            label: wide_ptr!("Center mark offset"),
            type_: DISTANCE,
            initial: 2.0f64,
            min: -120i32 as f64,
            max: 120.0f64,
            ..zeroed()
        },
    ]
};
static mut defaults_only: [Setting; 19] = unsafe {
    [
        Setting {
            page: wide_ptr!("Placement"),
            path: c"reach".as_ptr().cast_mut(),
            label: wide_ptr!("Find objects within"),
            type_: DISTANCE,
            initial: 24.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"baselineSep".as_ptr().cast_mut(),
            label: wide_ptr!("Baseline separation"),
            type_: POSITIVE,
            initial: 16.0f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"p2pOrientation".as_ptr().cast_mut(),
            label: wide_ptr!("Point to point"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|aligned=Aligned|horizontal=Horizontal|vertical=Vertical"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"autoCenter".as_ptr().cast_mut(),
            label: wide_ptr!("Mark centerlines"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"offsetFrom".as_ptr().cast_mut(),
            label: wide_ptr!("Measure offsets from"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"surface=Surface|center=Center".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Temporary"),
            path: c"tempReach".as_ptr().cast_mut(),
            label: wide_ptr!("Maximum distance"),
            type_: DISTANCE,
            initial: 600.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Temporary"),
            path: c"tempWalls".as_ptr().cast_mut(),
            label: wide_ptr!("Wall measurement"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"surfaces=Surfaces|centers=Centers".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Temporary"),
            path: c"tempRowLimit".as_ptr().cast_mut(),
            label: wide_ptr!("Rows per wall side"),
            type_: INTEGER,
            initial: 1.0f64,
            min: 1.0f64,
            max: 4.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Auto exterior"),
            path: c"firstOffset".as_ptr().cast_mut(),
            label: wide_ptr!("First line offset"),
            type_: DISTANCE,
            initial: 40.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Auto exterior"),
            path: c"separation".as_ptr().cast_mut(),
            label: wide_ptr!("Line separation"),
            type_: POSITIVE,
            initial: 20.0f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Auto exterior"),
            path: c"extReach".as_ptr().cast_mut(),
            label: wide_ptr!("Group setbacks within"),
            type_: DISTANCE,
            initial: 120.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Auto exterior"),
            path: c"minArea".as_ptr().cast_mut(),
            label: wide_ptr!("Min. area (sq in)"),
            type_: REAL_VALUE,
            initial: 144.0f64,
            min: 0.0f64,
            max: 10000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Auto exterior"),
            path: c"overall".as_ptr().cast_mut(),
            label: wide_ptr!("Overall size"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Auto exterior"),
            path: c"inner".as_ptr().cast_mut(),
            label: wide_ptr!("Detail lines"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Auto exterior"),
            path: c"autoRefresh".as_ptr().cast_mut(),
            label: wide_ptr!("Update after edits"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Auto room"),
            path: c"roomMinArea".as_ptr().cast_mut(),
            label: wide_ptr!("Min. area (sq in)"),
            type_: REAL_VALUE,
            initial: 2880.0f64,
            min: 0.0f64,
            max: 10000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Auto room"),
            path: c"roomOffset".as_ptr().cast_mut(),
            label: wide_ptr!("Offset from wall"),
            type_: POSITIVE,
            initial: 18.0f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Auto room"),
            path: c"roomLinePos".as_ptr().cast_mut(),
            label: wide_ptr!("Line placement"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"inside=Inside|outside=Outside".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Auto room"),
            path: c"roomAutoRefresh".as_ptr().cast_mut(),
            label: wide_ptr!("Update after edits"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
    ]
};
static mut formats: [Setting; 9] = unsafe {
    [Setting { page: null_mut::<u16>(), path: c"units".as_ptr().cast_mut(), label: wide_ptr!("Units"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"default=Use plan units|ft-in=Feet and inches|in=Inches|ft=Decimal feet|mm=Millimeters|cm=Centimeters|m=Meters".as_ptr().cast_mut(), ..zeroed() }, Setting { page: null_mut::<u16>(), path: c"fraction".as_ptr().cast_mut(), label: wide_ptr!("Fraction divisor (0 auto)"), type_: INTEGER, initial: 0.0f64, min: 0.0f64, max: 256.0f64, ..zeroed() }, Setting { page: null_mut::<u16>(), path: c"decimals".as_ptr().cast_mut(), label: wide_ptr!("Decimal places"), type_: INTEGER, initial: 0.0f64, min: 0.0f64, max: 8.0f64, ..zeroed() }, Setting { page: null_mut::<u16>(), path: c"indicators".as_ptr().cast_mut(), label: wide_ptr!("Include unit symbols"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: null_mut::<u16>(), path: c"leadingZeros".as_ptr().cast_mut(), label: wide_ptr!("Show zero feet"), type_: CHECK_BOX, ..zeroed() }, Setting { page: null_mut::<u16>(), path: c"trailingZeros".as_ptr().cast_mut(), label: wide_ptr!("Keep trailing zeros"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: null_mut::<u16>(), path: c"asInches".as_ptr().cast_mut(), label: wide_ptr!("Inches for short distances"), type_: CHECK_BOX, ..zeroed() }, Setting { page: null_mut::<u16>(), path: c"asInchesBelow".as_ptr().cast_mut(), label: wide_ptr!("Up to"), type_: DISTANCE, initial: 12.0f64, min: 0.0f64, max: 12000.0f64, ..zeroed() }, Setting { page: null_mut::<u16>(), path: c"angleDecimals".as_ptr().cast_mut(), label: wide_ptr!("Angle decimal places"), type_: INTEGER, initial: 1.0f64, min: 0.0f64, max: 8.0f64, ..zeroed() }]
};
static mut locations: [Setting; 17] = unsafe {
    [
        Setting {
            page: null_mut::<u16>(),
            path: c"walls".as_ptr().cast_mut(),
            label: wide_ptr!("Walls"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"surfaces=Surfaces|none=None".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"extPrimary".as_ptr().cast_mut(),
            label: wide_ptr!("Exterior outside"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"extSecondary".as_ptr().cast_mut(),
            label: wide_ptr!("Exterior inside"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"intPrimary".as_ptr().cast_mut(),
            label: wide_ptr!("Interior primary face"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"intSecondary".as_ptr().cast_mut(),
            label: wide_ptr!("Interior other face"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"intCenters".as_ptr().cast_mut(),
            label: wide_ptr!("Interior centers"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"wallWidths".as_ptr().cast_mut(),
            label: wide_ptr!("Show wall widths"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"openings".as_ptr().cast_mut(),
            label: wide_ptr!("Doors and windows"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"openSides".as_ptr().cast_mut(),
            label: wide_ptr!("Opening sides"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"openCenters".as_ptr().cast_mut(),
            label: wide_ptr!("Opening centers"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"openRough".as_ptr().cast_mut(),
            label: wide_ptr!("Rough openings"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"objects".as_ptr().cast_mut(),
            label: wide_ptr!("Objects"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"objSides".as_ptr().cast_mut(),
            label: wide_ptr!("Object sides"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"objCenters".as_ptr().cast_mut(),
            label: wide_ptr!("Object centers"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"cad".as_ptr().cast_mut(),
            label: wide_ptr!("CAD shapes"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"cadLines".as_ptr().cast_mut(),
            label: wide_ptr!("Straight CAD edges"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: null_mut::<u16>(),
            path: c"cadEnds".as_ptr().cast_mut(),
            label: wide_ptr!("CAD endpoints"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ]
};
unsafe extern "C" fn dimension_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let d: *mut Json = context as *mut Json;
    enable_inspector_field(
        h,
        c"dir".as_ptr().cast_mut(),
        is(
            if !get(edits, c"kind".as_ptr().cast_mut()).is_null() {
                edits
            } else {
                d
            },
            c"kind".as_ptr().cast_mut(),
            c"linear".as_ptr().cast_mut(),
        ),
    );
    let mut toward: bool = is(
        if !get(edits, c"extMode".as_ptr().cast_mut()).is_null() {
            edits
        } else {
            get(settings(plan()), c"dimStyle".as_ptr().cast_mut())
        },
        c"extMode".as_ptr().cast_mut(),
        c"toward".as_ptr().cast_mut(),
    );
    if !d.is_null()
        && !get(d, c"extMode".as_ptr().cast_mut()).is_null()
        && get(edits, c"extMode".as_ptr().cast_mut()).is_null()
    {
        toward = is(
            d,
            c"extMode".as_ptr().cast_mut(),
            c"toward".as_ptr().cast_mut(),
        );
    }
    enable_inspector_field(h, c"extToward".as_ptr().cast_mut(), toward);
}

unsafe fn dim_inspect(d: *mut Json) -> bool {
    let mut prefix: [*mut i8; 8] = [
        c"fmt".as_ptr().cast_mut(),
        c"fmt2".as_ptr().cast_mut(),
        c"locate.manual".as_ptr().cast_mut(),
        c"locate.end".as_ptr().cast_mut(),
        c"locate.centerline".as_ptr().cast_mut(),
        c"locate.interior".as_ptr().cast_mut(),
        c"locate.autoExterior".as_ptr().cast_mut(),
        c"locate.autoRoom".as_ptr().cast_mut(),
    ];
    let mut titles: [*mut u16; 8] = [
        wide_ptr!("Primary format"),
        wide_ptr!("Secondary format"),
        wide_ptr!("Locate - manual"),
        wide_ptr!("Locate - ends"),
        wide_ptr!("Locate - centerline"),
        wide_ptr!("Locate - interior"),
        wide_ptr!("Locate - exterior"),
        wide_ptr!("Locate - room"),
    ];
    let mut fields: [Setting; 192] = [zeroed::<Setting>(); 192];
    let mut keys: [[i8; 64]; 192] = [[0; 64]; 192];
    let mut n: i32 = 0;
    let p: *mut Json = plan();
    let s: *mut Json = dim_defaults(p);
    let mut draft: *mut Json = if !d.is_null() {
        copy(d)
    } else {
        copy(get(settings(p), c"dimStyle".as_ptr().cast_mut()))
    };
    if draft.is_null() {
        draft = node(OBJECT);
    }
    if !d.is_null() {
        let mut l: DimLayout = dim_layout(p, d);
        let mut measurement: [i8; 64] = [0; 64];
        if l.angular {
            snprintf(
                &raw mut measurement as *mut i8,
                size_of::<[i8; 64]>(),
                c"%.3f\xc2\xb0".as_ptr().cast_mut(),
                l.total,
            );
        } else {
            dim_number(
                p,
                get(l.style, c"fmt".as_ptr().cast_mut()),
                l.total,
                &raw mut measurement as *mut i8,
            );
        }
        free_dim_layout(&raw mut l);
        setstr(
            draft,
            c"_measure".as_ptr().cast_mut(),
            &raw mut measurement as *mut i8,
        );
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"_measure".as_ptr().cast_mut(),
            label: wide_ptr!("Measured total"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: text(draft, c"_measure".as_ptr().cast_mut()),
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"offset".as_ptr().cast_mut(),
            label: if (is(
                d,
                c"kind".as_ptr().cast_mut(),
                c"angular".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                wide_ptr!("Arc radius")
            } else {
                wide_ptr!("Line offset")
            },
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"textOverride".as_ptr().cast_mut(),
            label: wide_ptr!("Label (<> for value)"),
            type_: LABEL,
            ..zeroed()
        };
        if !is(
            d,
            c"kind".as_ptr().cast_mut(),
            c"angular".as_ptr().cast_mut(),
        ) {
            (*(( &raw mut fields  as *mut Setting)).offset({ let place =  &raw mut n ; let old = *place; *place += 1; old } as isize)) = Setting { page: wide_ptr!("General"), path: c"kind".as_ptr().cast_mut(), label: wide_ptr!("Orientation"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"aligned=Aligned|horizontal=Horizontal|vertical=Vertical|linear=Specified angle".as_ptr().cast_mut(), ..zeroed() };
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("General"),
                path: c"dir".as_ptr().cast_mut(),
                label: wide_ptr!("Angle in degrees"),
                type_: DEGREES,
                initial: atan2(vec(d).y, vec(d).x),
                ..zeroed()
            };
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("General"),
                path: c"wallWidths".as_ptr().cast_mut(),
                label: wide_ptr!("Show wall widths"),
                type_: CHECK_BOX,
                initial: 1.0f64,
                ..zeroed()
            };
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("General"),
                path: c"running".as_ptr().cast_mut(),
                label: wide_ptr!("Running dimensions"),
                type_: CHECK_BOX,
                ..zeroed()
            };
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("General"),
                path: c"_reset".as_ptr().cast_mut(),
                label: wide_ptr!("Reset label positions"),
                type_: CHECK_BOX,
                ..zeroed()
            };
        }
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"_unlink".as_ptr().cast_mut(),
            label: wide_ptr!("Detach from objects"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        if flag(d, c"auto".as_ptr().cast_mut()) {
            setstr(
                s,
                c"layer".as_ptr().cast_mut(),
                c"dimensions-auto".as_ptr().cast_mut(),
            );
        }
    } else {
        {
            let mut j: i32 = 0;
            while (j < ((size_of::<[Setting; 19]>() / size_of::<Setting>()) as i32)) {
                (*(&raw mut fields as *mut Setting).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *(&raw mut defaults_only as *mut Setting).offset(j as isize);
                j += 1;
            }
        }
    }
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[Setting; 22]>() / size_of::<Setting>()) as i32)) {
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = *(&raw mut appearance as *mut Setting).offset(j as isize);
            j += 1;
        }
    }
    if !d.is_null()
        && !is(
            d,
            c"kind".as_ptr().cast_mut(),
            c"angular".as_ptr().cast_mut(),
        )
    {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Extensions"),
            path: c"_defaultLengths".as_ptr().cast_mut(),
            label: wide_ptr!("Reset all extension lengths"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    }
    {
        let mut k: i32 = 0;
        while (k
            < (if !d.is_null() {
                2
            } else {
                ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)
            }))
        {
            {
                if k == 1 {
                    (*(&raw mut fields as *mut Setting).offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = Setting {
                        page: *(&raw mut titles as *mut *mut u16).offset(k as isize),
                        path: c"fmt2.on".as_ptr().cast_mut(),
                        label: wide_ptr!("Show secondary units"),
                        type_: CHECK_BOX,
                        ..zeroed()
                    };
                }
                {
                    let mut i: i32 = 0;
                    'cycle4: while (i
                        < (if k < 2 {
                            ((size_of::<[Setting; 9]>() / size_of::<Setting>()) as i32)
                        } else {
                            ((size_of::<[Setting; 17]>() / size_of::<Setting>()) as i32)
                        }))
                    {
                        {
                            let mut f: Setting = (if k < 2 {
                                (*(&raw mut formats as *mut Setting).offset(i as isize))
                            } else {
                                (*(&raw mut locations as *mut Setting).offset(i as isize))
                            });
                            if k == 1 && strcmp(f.path, c"angleDecimals".as_ptr().cast_mut()) == 0 {
                                {
                                    i += 1;
                                    continue 'cycle4;
                                }
                            }
                            snprintf(
                                (&raw mut keys as *mut [i8; 64]).offset(n as isize) as *mut i8,
                                size_of::<[i8; 64]>(),
                                c"%s.%s".as_ptr().cast_mut(),
                                *(&raw mut prefix as *mut *mut i8).offset(k as isize),
                                f.path,
                            );
                            f.page = *(&raw mut titles as *mut *mut u16).offset(k as isize);
                            f.path = (&raw mut keys as *mut [i8; 64]).offset(n as isize) as *mut i8;
                            (*(&raw mut fields as *mut Setting).offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            }
                                as isize)) = f;
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    let mut ui: Inspector = Inspector {
        title: if !d.is_null() {
            wide_ptr!("Dimension Specification")
        } else {
            wide_ptr!("Dimension Defaults")
        },
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: n,
        defaults: s,
        context: d as *mut c_void,
        on_edit: dimension_changed as *mut c_void,
        ..zeroed()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if (ok as i32) != 0 && !d.is_null() {
        if (is(
            draft,
            c"kind".as_ptr().cast_mut(),
            c"linear".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && get(draft, c"dir".as_ptr().cast_mut()).is_null()
        {
            setnum(draft, c"dir".as_ptr().cast_mut(), atan2(vec(d).y, vec(d).x));
        }
        let unlink: bool = flag(draft, c"_unlink".as_ptr().cast_mut());
        let reset: bool = flag(draft, c"_reset".as_ptr().cast_mut());
        let lengths: bool = flag(draft, c"_defaultLengths".as_ptr().cast_mut());
        unset(draft, c"_defaultLengths".as_ptr().cast_mut());
        unset(draft, c"_measure".as_ptr().cast_mut());
        unset(draft, c"_unlink".as_ptr().cast_mut());
        unset(draft, c"_reset".as_ptr().cast_mut());
        merge_fields(d, draft);
        dim_detach_auto(d);
        if unlink {
            unset(d, c"anchors".as_ptr().cast_mut());
        }
        if lengths {
            let exts: *mut Json = get(d, c"exts".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                while i < count(exts) {
                    {
                        unset(at(exts, i), c"gap".as_ptr().cast_mut());
                        unset(at(exts, i), c"over".as_ptr().cast_mut());
                    }
                    i += 1;
                }
            }
        }
        if reset {
            let a: *mut Json = get(d, c"exts".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                while i < count(a) {
                    {
                        let seg: *mut Json = get(at(a, i), c"seg".as_ptr().cast_mut());
                        unset(seg, c"dx".as_ptr().cast_mut());
                        unset(seg, c"dy".as_ptr().cast_mut());
                        unset(seg, c"angle".as_ptr().cast_mut());
                    }
                    i += 1;
                }
            }
        }
    } else if ok {
        put(settings(p), c"dimStyle".as_ptr().cast_mut(), copy(draft));
    }
    drop(draft);
    drop(s);
    if ok {
        changed(true);
    }
    return true;
}

unsafe fn choose_extension(l: *mut DimLayout, segment: bool) -> i32 {
    let rows: *mut Json = node(ARRAY);
    let mut best: i32 = 0;
    let mut nearest: f64 = 1e+20f64;
    {
        let mut k: i32 = 0;
        while (k
            < (if (segment as i32) != 0 {
                ((*l).n - 1)
            } else {
                (*l).n
            }))
        {
            {
                let f: *mut DimFoot = (*l).feet.offset(k as isize);
                let pos: V = if (segment as i32) != 0 {
                    mul(add((*f).foot, (*f.offset(1isize)).foot), 0.5f64)
                } else {
                    (*f).foot
                };
                let distance: f64 = dist(app.mouse, pos);
                if distance < nearest {
                    nearest = distance;
                    best = k;
                }
                let mut x: [i8; 64] = [0; 64];
                let mut y: [i8; 64] = [0; 64];
                let mut label: [i8; 180] = [0; 180];
                let mut detail: [i8; 160] = [0; 160];
                dim_number(
                    plan(),
                    get((*l).style, c"fmt".as_ptr().cast_mut()),
                    (*f).p.x,
                    &raw mut x as *mut i8,
                );
                dim_number(
                    plan(),
                    get((*l).style, c"fmt".as_ptr().cast_mut()),
                    (*f).p.y,
                    &raw mut y as *mut i8,
                );
                if segment {
                    let mut length0: [i8; 64] = [0; 64];
                    dim_number(
                        plan(),
                        get((*l).style, c"fmt".as_ptr().cast_mut()),
                        dist(
                            if ((*l).running as i32) != 0 {
                                (*(*l).feet.offset(0isize)).foot
                            } else {
                                (*f).foot
                            },
                            (*f.offset(1isize)).foot,
                        ),
                        &raw mut length0 as *mut i8,
                    );
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 180]>(),
                        c"Segment %d   %s".as_ptr().cast_mut(),
                        k + 1,
                        &raw mut length0 as *mut i8,
                    );
                } else {
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 180]>(),
                        c"Extension %d%s".as_ptr().cast_mut(),
                        k + 1,
                        if ((*f).center as i32) != 0 {
                            c"   Centerline".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                    );
                }
                snprintf(
                    &raw mut detail as *mut i8,
                    size_of::<[i8; 160]>(),
                    c"X %s   Y %s".as_ptr().cast_mut(),
                    &raw mut x as *mut i8,
                    &raw mut y as *mut i8,
                );
                list_row(rows, &raw mut label as *mut i8, &raw mut detail as *mut i8);
            }
            k += 1;
        }
    }
    let i: i32 = (if count(rows) > 1 {
        choose_item(
            null_mut::<c_void>(),
            if (segment as i32) != 0 {
                wide_ptr!("Select Segment")
            } else {
                wide_ptr!("Select Extension")
            },
            rows,
            best,
            wide_ptr!("Edit"),
        )
    } else {
        (if count(rows) != 0 { 0 } else { (-1i32) })
    });
    drop(rows);
    return (if i < 0 {
        (-1i32)
    } else {
        (*(*l).feet.offset(
            (i + (if (segment as i32) != 0 && ((*l).running as i32) != 0 {
                1
            } else {
                0
            })) as isize,
        ))
        .index
    });
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ExtensionEdit {
    pub ui: *mut Inspector,
    pub dimension: *mut Json,
    pub index: i32,
}
unsafe extern "C" fn extension_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let state: *mut ExtensionEdit = context as *mut ExtensionEdit;
    let d: *mut Json = (*state).dimension;
    let n: i32 = dim_count(d);
    let remove: bool = is(
        edits,
        c"action".as_ptr().cast_mut(),
        c"remove".as_ptr().cast_mut(),
    );
    let add0: bool = is(
        edits,
        c"action".as_ptr().cast_mut(),
        c"add".as_ptr().cast_mut(),
    );
    let lengths: bool = !remove && !flag(edits, c"defaults".as_ptr().cast_mut());
    enable_inspector_field(h, c"x".as_ptr().cast_mut(), !remove);
    enable_inspector_field(h, c"y".as_ptr().cast_mut(), !remove);
    enable_inspector_field(h, c"center".as_ptr().cast_mut(), !remove);
    enable_inspector_field(h, c"defaults".as_ptr().cast_mut(), !remove);
    enable_inspector_field(h, c"gap".as_ptr().cast_mut(), lengths);
    enable_inspector_field(h, c"over".as_ptr().cast_mut(), lengths);
    (*(*state).ui).validation_error = null_mut::<u16>();
    if remove {
        if n <= 2 {
            (*(*state).ui).validation_error =
                wide_ptr!("A dimension needs at least two extensions.");
        }
        return;
    }
    if (add0 as i32) != 0 && n >= DIM_MAX_POINTS {
        (*(*state).ui).validation_error =
            wide_ptr!("The dimension has reached its extension limit.");
        return;
    }
    let p: V = dim_point(d, (*state).index);
    let q: V = v(
        number(edits, c"x".as_ptr().cast_mut(), p.x),
        number(edits, c"y".as_ptr().cast_mut(), p.y),
    );
    let u: V = dim_axis(d);
    if (add0 as i32) != 0 || fabs(dot(sub(p, q), u)) >= 0.001f64 {
        {
            let mut k: i32 = 0;
            'cycle1: while k < n {
                if (((add0 as i32) != 0 || k != (*state).index)
                    && fabs(dot(sub(q, dim_point(d, k)), u)) < 0.001f64)
                {
                    (*(*state).ui).validation_error = wide_ptr!(
                        "An extension already measures that position. Choose another point."
                    );
                    break 'cycle1;
                }
                k += 1;
            }
        }
    }
}

unsafe fn extension_dialog(d: *mut Json, i: i32, s: *mut Json) -> bool {
    let x: *mut Json = at(get(d, c"exts".as_ptr().cast_mut()), i);
    let anchor: *mut Json = at(get(d, c"anchors".as_ptr().cast_mut()), i);
    let params: *mut Json = if !x.is_null() && (*x).kind == OBJECT {
        copy(x)
    } else {
        node(OBJECT)
    };
    setxy(params, dim_point(d, i));
    setstr(
        params,
        c"action".as_ptr().cast_mut(),
        c"edit".as_ptr().cast_mut(),
    );
    let description: *mut i8 = if anchor.is_null() || (*anchor).kind == NIL {
        c"Free point".as_ptr().cast_mut()
    } else {
        (if (is(
            anchor,
            c"k".as_ptr().cast_mut(),
            c"wend".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"Wall end".as_ptr().cast_mut()
        } else {
            (if (is(anchor, c"k".as_ptr().cast_mut(), c"wpt".as_ptr().cast_mut()) as i32) != 0 {
                c"Wall surface".as_ptr().cast_mut()
            } else {
                (if (is(
                    anchor,
                    c"k".as_ptr().cast_mut(),
                    c"open".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    c"Door or window".as_ptr().cast_mut()
                } else {
                    (if (is(anchor, c"k".as_ptr().cast_mut(), c"obj".as_ptr().cast_mut()) as i32)
                        != 0
                    {
                        c"Object".as_ptr().cast_mut()
                    } else {
                        c"CAD".as_ptr().cast_mut()
                    })
                })
            })
        })
    };
    let mut f: [Setting; 8] = [Setting { page: wide_ptr!("Extension"), path: c"info".as_ptr().cast_mut(), label: wide_ptr!("Attached to"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: description, ..zeroed() }, Setting { page: wide_ptr!("Extension"), path: c"action".as_ptr().cast_mut(), label: wide_ptr!("Action"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"edit=Change this extension|add=Add at coordinates|remove=Remove this extension|detach=Detach from object".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Extension"), path: c"x".as_ptr().cast_mut(), label: wide_ptr!("X position"), type_: DISTANCE, ..zeroed() }, Setting { page: wide_ptr!("Extension"), path: c"y".as_ptr().cast_mut(), label: wide_ptr!("Y position"), type_: DISTANCE, ..zeroed() }, Setting { page: wide_ptr!("Extension"), path: c"center".as_ptr().cast_mut(), label: wide_ptr!("Centerline"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Extension"), path: c"gap".as_ptr().cast_mut(), label: wide_ptr!("Gap at object"), type_: DISTANCE, initial: number(s, c"extGap".as_ptr().cast_mut(), 3.0f64), min: 0.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Extension"), path: c"over".as_ptr().cast_mut(), label: wide_ptr!("Beyond line"), type_: DISTANCE, initial: number(s, c"extOver".as_ptr().cast_mut(), 3.0f64), min: 0.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Extension"), path: c"defaults".as_ptr().cast_mut(), label: wide_ptr!("Use default lengths"), type_: CHECK_BOX, ..zeroed() }];
    let mut state: ExtensionEdit = ExtensionEdit {
        ui: null_mut::<Inspector>(),
        dimension: d,
        index: i,
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Edit Extension Lines"),
        target: params,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 8]>() / size_of::<Setting>()) as i32),
        context: &raw mut state as *mut c_void,
        on_edit: extension_changed as *mut c_void,
        ..zeroed()
    };
    state.ui = &raw mut ui;
    let mut ok: bool = inspect_settings(&raw mut ui);
    if ok {
        let q: V = xy(params);
        let remove: bool = is(
            params,
            c"action".as_ptr().cast_mut(),
            c"remove".as_ptr().cast_mut(),
        );
        let add0: bool = is(
            params,
            c"action".as_ptr().cast_mut(),
            c"add".as_ptr().cast_mut(),
        );
        let detach: bool = is(
            params,
            c"action".as_ptr().cast_mut(),
            c"detach".as_ptr().cast_mut(),
        );
        if flag(params, c"defaults".as_ptr().cast_mut()) {
            unset(params, c"gap".as_ptr().cast_mut());
            unset(params, c"over".as_ptr().cast_mut());
        }
        if !flag(params, c"center".as_ptr().cast_mut()) {
            unset(params, c"center".as_ptr().cast_mut());
        }
        unset(params, c"defaults".as_ptr().cast_mut());
        unset(params, c"action".as_ptr().cast_mut());
        unset(params, c"x".as_ptr().cast_mut());
        unset(params, c"y".as_ptr().cast_mut());
        if remove {
            ok = dim_remove(d, i);
            if !ok {
                notice(wide_ptr!("A dimension needs at least two extensions."));
            }
        } else if add0 {
            unset(params, c"seg".as_ptr().cast_mut());
            let index: i32 = dim_insert(d, q, null_mut::<Json>());
            if index < 0 {
                notice(wide_ptr!("The dimension has reached its extension limit."));
                ok = false;
            } else {
                dim_set_option(
                    d,
                    c"exts".as_ptr().cast_mut(),
                    index,
                    if count(params) != 0 {
                        copy(params)
                    } else {
                        null_mut::<Json>()
                    },
                );
            }
        } else {
            if (detach as i32) != 0 || dist(q, dim_point(d, i)) > 0.001f64 {
                dim_fix_axis(d);
                let offset: f64 = dot(sub(pt(d, c"a".as_ptr().cast_mut()), q), perp(dim_axis(d)));
                if i == 0 {
                    setnum(
                        d,
                        c"offset".as_ptr().cast_mut(),
                        num(d, c"offset".as_ptr().cast_mut()) + offset,
                    );
                }
                dim_set_point(d, i, q);
                dim_set_option(d, c"anchors".as_ptr().cast_mut(), i, null_mut::<Json>());
            }
            dim_set_option(
                d,
                c"exts".as_ptr().cast_mut(),
                i,
                if count(params) != 0 {
                    copy(params)
                } else {
                    null_mut::<Json>()
                },
            );
        }
    }
    drop(params);
    return ok;
}

unsafe extern "C" fn segment_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    context;
    let reset: bool = flag(edits, c"reset".as_ptr().cast_mut());
    enable_inspector_field(h, c"dx".as_ptr().cast_mut(), !reset);
    enable_inspector_field(h, c"dy".as_ptr().cast_mut(), !reset);
    enable_inspector_field(h, c"angle".as_ptr().cast_mut(), !reset);
}

unsafe fn segment_dialog(d: *mut Json, i: i32, l: *mut DimLayout) -> bool {
    let x: *mut Json = get(
        at(get(d, c"exts".as_ptr().cast_mut()), i),
        c"seg".as_ptr().cast_mut(),
    );
    let params: *mut Json = if !x.is_null() && (*x).kind == OBJECT {
        copy(x)
    } else {
        node(OBJECT)
    };
    let mut f: [Setting; 8] = [
        Setting {
            page: wide_ptr!("Text"),
            path: c"lead".as_ptr().cast_mut(),
            label: wide_ptr!("Before measurement"),
            type_: LABEL,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"trail".as_ptr().cast_mut(),
            label: wide_ptr!("After measurement"),
            type_: LABEL,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"suppress".as_ptr().cast_mut(),
            label: wide_ptr!("Hide measured number"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"blank".as_ptr().cast_mut(),
            label: wide_ptr!("Hide entire label"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"dx".as_ptr().cast_mut(),
            label: wide_ptr!("Horizontal offset"),
            type_: DISTANCE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"dy".as_ptr().cast_mut(),
            label: wide_ptr!("Vertical offset"),
            type_: DISTANCE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"angle".as_ptr().cast_mut(),
            label: wide_ptr!("Angle in degrees"),
            type_: DEGREES,
            initial: (*l).angle,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"reset".as_ptr().cast_mut(),
            label: wide_ptr!("Reset label position"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Additional Dimension Text"),
        target: params,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 8]>() / size_of::<Setting>()) as i32),
        on_edit: segment_changed as *mut c_void,
        ..zeroed()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        if flag(params, c"reset".as_ptr().cast_mut()) {
            unset(params, c"dx".as_ptr().cast_mut());
            unset(params, c"dy".as_ptr().cast_mut());
            unset(params, c"angle".as_ptr().cast_mut());
        }
        unset(params, c"reset".as_ptr().cast_mut());
        let mut strings: [*mut i8; 2] = [c"lead".as_ptr().cast_mut(), c"trail".as_ptr().cast_mut()];
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
                if (*trim_field(
                    params,
                    *(&raw mut strings as *mut *mut i8).offset(k as isize),
                )) == 0
                {
                    unset(
                        params,
                        *(&raw mut strings as *mut *mut i8).offset(k as isize),
                    );
                }
                k += 1;
            }
        }
        if !flag(params, c"suppress".as_ptr().cast_mut()) {
            unset(params, c"suppress".as_ptr().cast_mut());
        }
        if !flag(params, c"blank".as_ptr().cast_mut()) {
            unset(params, c"blank".as_ptr().cast_mut());
        }
        if count(params) != 0 {
            put(
                dim_extension(d, i),
                c"seg".as_ptr().cast_mut(),
                copy(params),
            );
        } else {
            unset(
                at(get(d, c"exts".as_ptr().cast_mut()), i),
                c"seg".as_ptr().cast_mut(),
            );
        }
    }
    drop(params);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn dim_specification(d: *mut Json) -> bool {
    if d.is_null() || !(strcmp(entity_group(plan(), d), c"dimensions".as_ptr().cast_mut()) == 0) {
        return false;
    }
    if (app.dim_extensions as i32) != 0
        && d == app.sel
        && !is(
            d,
            c"kind".as_ptr().cast_mut(),
            c"angular".as_ptr().cast_mut(),
        )
    {
        let mut l: DimLayout = dim_layout(plan(), d);
        let index: i32 = choose_extension(&raw mut l, false);
        let ok: bool = index >= 0 && (extension_dialog(d, index, l.style) as i32) != 0;
        free_dim_layout(&raw mut l);
        if ok {
            dim_detach_auto(d);
            changed(true);
        }
        return true;
    }
    return dim_inspect(d);
}

#[no_mangle]
pub unsafe extern "C" fn dim_edit_command(cmd: i32) -> bool {
    if cmd == DIM_DEFAULTS {
        return dim_inspect(null_mut::<Json>());
    }
    if cmd != DIM_EXTENSIONS && cmd != DIM_MARK && cmd != DIM_TEXT {
        return false;
    }
    let d: *mut Json = app.sel;
    if d.is_null()
        || !(strcmp(entity_group(plan(), d), c"dimensions".as_ptr().cast_mut()) == 0)
        || (is(
            d,
            c"kind".as_ptr().cast_mut(),
            c"angular".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        notice(wide_ptr!("Select a linear dimension first."));
        return true;
    }
    if cmd == DIM_EXTENSIONS {
        app.dim_extensions = !app.dim_extensions;
        update_ui();
        redraw();
        return true;
    }
    let mut l: DimLayout = dim_layout(plan(), d);
    let i: i32 = choose_extension(&raw mut l, cmd == DIM_TEXT);
    let mut ok: bool = false;
    if i >= 0 {
        if cmd == DIM_MARK {
            let e: *mut Json = dim_extension(d, i);
            if flag(e, c"center".as_ptr().cast_mut()) {
                unset(e, c"center".as_ptr().cast_mut());
            } else {
                setbool(e, c"center".as_ptr().cast_mut(), true);
            }
            ok = true;
        } else {
            ok = segment_dialog(d, i, &raw mut l);
        }
    }
    free_dim_layout(&raw mut l);
    if ok {
        dim_detach_auto(d);
        changed(true);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn dim_handles(d: *mut Json, visit: *mut c_void, data: *mut c_void) {
    if d.is_null() || get(d, c"a".as_ptr().cast_mut()).is_null() || dim_count(d) > DIM_MAX_POINTS {
        return;
    }
    let mut l: DimLayout = dim_layout(plan(), d);
    if (app.dim_extensions as i32) != 0 && app.sel == d && !l.angular {
        {
            let mut i: i32 = 0;
            'cycle1: while i < l.n {
                {
                    let f: DimFoot = *l.feet.offset(i as isize);
                    if !f.extension {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, i32, V)>(visit)(
                        data,
                        DIM_GAP_GRIP + f.index,
                        f.start,
                    );
                    transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, i32, V)>(visit)(
                        data,
                        DIM_OVER_GRIP + f.index,
                        f.end,
                    );
                }
                i += 1;
            }
        }
    } else {
        {
            let mut j: i32 = 0;
            while j < dim_count(d) {
                transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, i32, V)>(visit)(
                    data,
                    DIM_GRIP + j,
                    dim_point(d, j),
                );
                j += 1;
            }
        }
        if !l.angular && l.n >= 2 {
            {
                let mut j: i32 = 0;
                'cycle3: while j < l.labels {
                    {
                        let t: *mut DimText = l.texts.offset(j as isize);
                        if (*t).secondary {
                            {
                                j += 1;
                                continue 'cycle3;
                            }
                        }
                        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, i32, V)>(visit)(
                            data,
                            DIM_LABEL_GRIP + (*t).seg,
                            (*t).center,
                        );
                        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, i32, V)>(visit)(
                            data,
                            DIM_ROTATE_GRIP + (*t).seg,
                            add(
                                (*t).center,
                                mul(v(sin((*t).angle), -cos((*t).angle)), 1.1f64 * l.size),
                            ),
                        );
                    }
                    j += 1;
                }
            }
            let lo: V = (*l.feet.offset(0isize)).foot;
            let hi: V = (*l.feet.offset((l.n - 1) as isize)).foot;
            let up: V = v(sin(l.angle), -cos(l.angle));
            transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, i32, V)>(visit)(
                data,
                DIM_EXTEND_LOW,
                sub(lo, mul(l.u, l.size * 1.6f64)),
            );
            transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, i32, V)>(visit)(
                data,
                DIM_EXTEND_HIGH,
                add(hi, mul(l.u, l.size * 1.6f64)),
            );
            transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, i32, V)>(visit)(
                data,
                DIM_ADD_GRIP,
                sub(
                    add(mul(add(lo, hi), 0.5f64), mul(l.u, 2.2f64 * l.size)),
                    mul(up, 0.2f64 * l.size),
                ),
            );
        }
    }
    free_dim_layout(&raw mut l);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct GripQuery {
    pub q: V,
    pub best: f64,
    pub hit: i32,
}
unsafe extern "C" fn closest_dim_grip(data: *mut c_void, code: i32, p: V) {
    let query: *mut GripQuery = data as *mut GripQuery;
    let delta: f64 = dist((*query).q, p);
    if delta < (*query).best {
        (*query).best = delta;
        (*query).hit = code;
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_grip(d: *mut Json, q: V) -> i32 {
    if get(d, c"a".as_ptr().cast_mut()).is_null()
        || !(strcmp(entity_group(plan(), d), c"dimensions".as_ptr().cast_mut()) == 0)
    {
        return 0;
    }
    let mut query: GripQuery = GripQuery {
        q: q,
        best: ((handle_radius() + 4) as f64) / fmax(0.02f64, tool_zoom()),
        hit: 0,
    };
    dim_handles(
        d,
        closest_dim_grip as *mut c_void,
        &raw mut query as *mut c_void,
    );
    return query.hit;
}

unsafe fn snapped_offset(d: *mut Json, delta: V) -> f64 {
    let normal: V = perp(dim_axis(d));
    let mut offset: f64 = round(num(d, c"offset".as_ptr().cast_mut()) + dot(delta, normal));
    if !option(app.prefs, c"dimSeparationSnaps".as_ptr().cast_mut(), true) {
        return offset;
    }
    let style: *mut Json = get(settings(plan()), c"dimStyle".as_ptr().cast_mut());
    let start: f64 = dot(dim_point(d, 0), normal);
    let line: f64 = start + offset;
    let mut tolerance: f64 = 6.0f64 / fmax(0.05f64, tool_zoom());
    let n: i32 = dim_count(d);
    {
        let mut i: i32 = 0;
        while i < n && i < DIM_MAX_POINTS {
            {
                let base: f64 = dot(dim_point(d, i), normal);
                let sign: f64 = ((if line < base { (-1i32) } else { 1 }) as f64);
                {
                    let mut k: i32 = 0;
                    while k < 4 {
                        {
                            let target: f64 = base
                                + sign
                                    * (number(style, c"firstOffset".as_ptr().cast_mut(), 40.0f64)
                                        + (k as f64)
                                            * number(
                                                style,
                                                c"separation".as_ptr().cast_mut(),
                                                20.0f64,
                                            ));
                            if fabs(target - line) < tolerance {
                                offset = round((target - start) * 1000.0f64) / 1000.0f64;
                                tolerance = fabs(target - line);
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return offset;
}

unsafe fn extend_dimension(d: *mut Json, low: bool, dest: V) -> bool {
    let mut l: DimLayout = dim_layout(plan(), d);
    if (l.n < 2 || (l.angular as i32) != 0) {
        free_dim_layout(&raw mut l);
        return false;
    }
    let from: V = (*l
        .feet
        .offset((if (low as i32) != 0 { 0 } else { (l.n - 1) }) as isize))
    .foot;
    let u: V = l.u;
    let along: f64 = dot(sub(dest, from), u);
    free_dim_layout(&raw mut l);
    if ((if (low as i32) != 0 {
        ((along > (-1i32 as f64)) as i32)
    } else {
        ((along < 1.0f64) as i32)
    }) != 0)
    {
        return false;
    }
    let key: *mut i8 = if (is(d, c"tool".as_ptr().cast_mut(), c"end".as_ptr().cast_mut()) as i32)
        != 0
        || (is(d, c"tool".as_ptr().cast_mut(), c"p2p".as_ptr().cast_mut()) as i32) != 0
    {
        c"end".as_ptr().cast_mut()
    } else {
        (if (is(
            d,
            c"tool".as_ptr().cast_mut(),
            c"auto-exterior".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"autoExterior".as_ptr().cast_mut()
        } else {
            (if (is(
                d,
                c"tool".as_ptr().cast_mut(),
                c"auto-room".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"autoRoom".as_ptr().cast_mut()
            } else {
                (if (is(
                    d,
                    c"tool".as_ptr().cast_mut(),
                    c"centerline".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    c"centerline".as_ptr().cast_mut()
                } else {
                    (if (is(
                        d,
                        c"tool".as_ptr().cast_mut(),
                        c"interior".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        c"interior".as_ptr().cast_mut()
                    } else {
                        c"manual".as_ptr().cast_mut()
                    })
                })
            })
        })
    };
    let s: *mut Json = dim_defaults(plan());
    let mut hits: DimHits = locate_dims(
        plan(),
        text(d, c"levelId".as_ptr().cast_mut()),
        &raw mut app.faces,
        add(
            from,
            mul(u, if (low as i32) != 0 { (-0.5f64) } else { 0.5f64 }),
        ),
        add(from, mul(u, along)),
        get(get(s, c"locate".as_ptr().cast_mut()), key),
        number(s, c"reach".as_ptr().cast_mut(), 24.0f64),
    );
    drop(s);
    let count0: i32 = dim_count(d);
    {
        let mut i: i32 = 0;
        'cycle1: while !hits.limited && i < hits.n {
            {
                let h: DimHit = *hits.hits.offset(i as isize);
                let position: f64 = dot(sub(h.p, from), u);
                if ((if (low as i32) != 0 {
                    ((position > (-0.001f64)) as i32)
                } else {
                    ((position < 0.001f64) as i32)
                }) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut duplicate: bool = false;
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < dim_count(d) {
                        {
                            if fabs(dot(sub(h.p, dim_point(d, k)), u)) < 0.001f64 {
                                duplicate = true;
                                break 'cycle2;
                            }
                        }
                        k += 1;
                    }
                }
                if duplicate {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let index: i32 = dim_insert(d, h.p, h.anchor);
                if index < 0 {
                    break 'cycle1;
                }
                if (h.center as i32) != 0
                    && (is(
                        d,
                        c"tool".as_ptr().cast_mut(),
                        c"centerline".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    setbool(dim_extension(d, index), c"center".as_ptr().cast_mut(), true);
                }
            }
            i += 1;
        }
    }
    free_dim_hits(&raw mut hits);
    return dim_count(d) > count0;
}

unsafe fn adjust_extension(d: *mut Json, handle: i32, dest: V) -> bool {
    let over: bool = handle >= DIM_OVER_GRIP;
    let i: i32 = handle
        - (if (over as i32) != 0 {
            DIM_OVER_GRIP
        } else {
            DIM_GAP_GRIP
        });
    if (i < 0
        || i >= dim_count(d)
        || (is(
            d,
            c"kind".as_ptr().cast_mut(),
            c"angular".as_ptr().cast_mut(),
        ) as i32)
            != 0)
    {
        return false;
    }
    let p: V = dim_point(d, i);
    let normal: V = perp(dim_axis(d));
    let offset: f64 = dot(sub(pt(d, c"a".as_ptr().cast_mut()), p), normal)
        + num(d, c"offset".as_ptr().cast_mut());
    let dir: V = mul(normal, ((if offset < 0.0f64 { (-1i32) } else { 1 }) as f64));
    let distance: f64 = dot(sub(dest, p), dir)
        - (if (over as i32) != 0 {
            fabs(offset)
        } else {
            0.0f64
        });
    setnum(
        dim_extension(d, i),
        if (over as i32) != 0 {
            c"over".as_ptr().cast_mut()
        } else {
            c"gap".as_ptr().cast_mut()
        },
        fmax(0.0f64, round(distance * 100.0f64) / 100.0f64),
    );
    return true;
}

unsafe fn adjust_label(d: *mut Json, handle: i32, delta: V, dest: V) -> bool {
    let turn: bool = handle >= DIM_ROTATE_GRIP;
    let i: i32 = handle
        - (if (turn as i32) != 0 {
            DIM_ROTATE_GRIP
        } else {
            DIM_LABEL_GRIP
        });
    if (i < 0
        || i >= dim_count(d)
        || (is(
            d,
            c"kind".as_ptr().cast_mut(),
            c"angular".as_ptr().cast_mut(),
        ) as i32)
            != 0)
    {
        return false;
    }
    let mut l: DimLayout = dim_layout(plan(), d);
    let mut ok: bool = false;
    {
        let mut j: i32 = 0;
        'cycle1: while j < l.labels {
            {
                let t: DimText = *l.texts.offset(j as isize);
                if (t.secondary as i32) != 0 || t.seg != i {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let ext: *mut Json = dim_extension(d, i);
                let seg: *mut Json = ensure(ext, c"seg".as_ptr().cast_mut(), OBJECT);
                if seg.is_null() {
                    break 'cycle1;
                }
                if turn {
                    let to: V = sub(dest, t.center);
                    let step: f64 = if (app.drag_shift as i32) != 0 || (keydown(16) as i32) != 0 {
                        (3.141592653589793f64 / 180.0f64)
                    } else {
                        (3.141592653589793f64 / 12.0f64)
                    };
                    let mut a: f64 =
                        floor((atan2(to.y, to.x) + 3.141592653589793f64 / 2.0f64) / step + 0.5f64)
                            * step;
                    a = atan2(sin(a), cos(a));
                    if fabs(atan2(sin(a - l.angle), cos(a - l.angle))) < 1e-06f64 {
                        unset(seg, c"angle".as_ptr().cast_mut());
                    } else {
                        setnum(
                            seg,
                            c"angle".as_ptr().cast_mut(),
                            round(a * 1000000.0f64) / 1000000.0f64,
                        );
                    }
                } else {
                    let shift: V = sub(add(t.center, delta), t.home);
                    if length(shift) * fmax(0.05f64, tool_zoom()) < 8.0f64 {
                        unset(seg, c"dx".as_ptr().cast_mut());
                        unset(seg, c"dy".as_ptr().cast_mut());
                    } else {
                        setnum(
                            seg,
                            c"dx".as_ptr().cast_mut(),
                            round(shift.x * 100.0f64) / 100.0f64,
                        );
                        setnum(
                            seg,
                            c"dy".as_ptr().cast_mut(),
                            round(shift.y * 100.0f64) / 100.0f64,
                        );
                    }
                }
                if count(seg) == 0 {
                    unset(ext, c"seg".as_ptr().cast_mut());
                }
                if count(ext) == 0 {
                    dim_set_option(d, c"exts".as_ptr().cast_mut(), i, null_mut::<Json>());
                }
                ok = true;
                break 'cycle1;
            }
            j += 1;
        }
    }
    free_dim_layout(&raw mut l);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn dim_drag(
    d: *mut Json,
    handle: i32,
    delta: V,
    dest: V,
    preview: bool,
) -> bool {
    let ctrl: bool = (app.drag_ctrl as i32) != 0 || (keydown(17) as i32) != 0;
    let angular: bool = is(
        d,
        c"kind".as_ptr().cast_mut(),
        c"angular".as_ptr().cast_mut(),
    );
    let n: i32 = dim_count(d);
    if n > DIM_MAX_POINTS || handle > DIM_ADD_GRIP {
        return false;
    }
    if handle == DIM_EXTEND_LOW || handle == DIM_EXTEND_HIGH {
        if !extend_dimension(d, handle == DIM_EXTEND_LOW, dest) {
            return false;
        }
    } else if handle >= DIM_GAP_GRIP && handle < DIM_EXTEND_LOW {
        if !adjust_extension(d, handle, dest) {
            return false;
        }
    } else if handle >= DIM_LABEL_GRIP && handle < DIM_GAP_GRIP {
        if !adjust_label(d, handle, delta, dest) {
            return false;
        }
    } else if handle >= DIM_GRIP || handle == 1 || handle == 2 {
        let insert: bool = handle == DIM_ADD_GRIP;
        let i: i32 = if handle >= DIM_GRIP {
            (handle - DIM_GRIP)
        } else {
            (if handle == 1 {
                0
            } else {
                (if (angular as i32) != 0 { 1 } else { (n - 1) })
            })
        };
        if !insert && i >= n {
            return false;
        }
        let mut q: V = dest;
        let mut a: *mut Json = null_mut::<Json>();
        if !ctrl
            && !keydown(83)
            && (option(app.prefs, c"objectSnaps".as_ptr().cast_mut(), true) as i32) != 0
        {
            a = dim_snap(
                plan(),
                text(d, c"levelId".as_ptr().cast_mut()),
                dest,
                clamp(
                    number(app.prefs, c"snapRadius".as_ptr().cast_mut(), 12.0f64),
                    1.0f64,
                    80.0f64,
                ) / fmax(tool_zoom(), 0.02f64),
                &raw mut q,
            );
        }
        if insert {
            let index: i32 = dim_insert(d, q, a);
            drop(a);
            if index < 0 {
                return false;
            }
        } else {
            let prev: V = dim_point(d, i);
            if !angular && (i == 0 || i == n - 1) {
                dim_fix_axis(d);
            }
            let u: V = dim_axis(d);
            let mv: V = sub(q, prev);
            let away: f64 = fabs(dot(mv, perp(u)));
            if !preview
                && !angular
                && a.is_null()
                && n > 2
                && away > 6.0f64
                && fabs(dot(mv, u)) < away * 0.5f64
            {
                if !dim_remove(d, i) {
                    return false;
                }
            } else {
                dim_set_point(d, i, q);
                if i == 0 && !angular {
                    setnum(
                        d,
                        c"offset".as_ptr().cast_mut(),
                        num(d, c"offset".as_ptr().cast_mut()) - dot(mv, perp(u)),
                    );
                }
                dim_set_option(d, c"anchors".as_ptr().cast_mut(), i, a);
            }
        }
    } else if angular {
        setnum(
            d,
            c"offset".as_ptr().cast_mut(),
            fmax(1.0f64, dist(dest, pt(d, c"c".as_ptr().cast_mut()))),
        );
    } else if ctrl {
        translate_body(d, delta);
        unset(d, c"anchors".as_ptr().cast_mut());
    } else {
        setnum(d, c"offset".as_ptr().cast_mut(), snapped_offset(d, delta));
    }
    dim_detach_auto(d);
    return true;
}
