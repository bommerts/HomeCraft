use crate::*;
use std::ffi::CString;
use std::rc::Rc;

fn detach_auto(mut dim: PlanEdit<'_>) {
    for key in [c"auto", c"autoRoom", c"autoAt", c"autoKind"] {
        dim.unset(key);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_detach_auto(d: *mut Json) {
    detach_auto(unsafe { PlanEdit::from_raw(d) });
}

const appearance: &[Setting; 22] = &[
    Setting {
        page: wide_ptr!("Line and text"),
        path: c"textSize".as_ptr().cast_mut(),
        label: wide_ptr!("Text height"),
        type_: POSITIVE,
        initial: 6.0f64,
        min: 0.1f64,
        max: 120.0f64,
        ..Setting::EMPTY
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
        ..Setting::EMPTY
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
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Line and text"),
        path: c"arrowSize".as_ptr().cast_mut(),
        label: wide_ptr!("Mark size (0 for auto)"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 120.0f64,
        ..Setting::EMPTY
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
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Line and text"),
        path: c"weight".as_ptr().cast_mut(),
        label: wide_ptr!("Line weight"),
        type_: REAL_VALUE,
        initial: 0.75f64,
        min: 0.01f64,
        max: 24.0f64,
        ..Setting::EMPTY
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
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Line and text"),
        path: c"textColor".as_ptr().cast_mut(),
        label: wide_ptr!("Text color (#RRGGBB)"),
        type_: HEX_COLOR,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Text"),
        path: c"textBold".as_ptr().cast_mut(),
        label: wide_ptr!("Bold text"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Text"),
        path: c"textItalic".as_ptr().cast_mut(),
        label: wide_ptr!("Italic text"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Text"),
        path: c"textFill".as_ptr().cast_mut(),
        label: wide_ptr!("White background"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Setting::EMPTY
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
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Text"),
        path: c"leaderArrow".as_ptr().cast_mut(),
        label: wide_ptr!("Arrow on leaders"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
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
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Text"),
        path: c"roundPlus".as_ptr().cast_mut(),
        label: wide_ptr!("Show rounding sign"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Text"),
        path: c"roundTilde".as_ptr().cast_mut(),
        label: wide_ptr!("Show ~ when rounded"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Extensions"),
        path: c"extGap".as_ptr().cast_mut(),
        label: wide_ptr!("Gap at object"),
        type_: DISTANCE,
        initial: 3.0f64,
        min: 0.0f64,
        max: 1200.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Extensions"),
        path: c"extOver".as_ptr().cast_mut(),
        label: wide_ptr!("Beyond line"),
        type_: DISTANCE,
        initial: 3.0f64,
        min: 0.0f64,
        max: 1200.0f64,
        ..Setting::EMPTY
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
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Extensions"),
        path: c"extToward".as_ptr().cast_mut(),
        label: wide_ptr!("Toward object"),
        type_: DISTANCE,
        initial: 12.0f64,
        min: 0.0f64,
        max: 1200.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Extensions"),
        path: c"centerSameAngle".as_ptr().cast_mut(),
        label: wide_ptr!("Rotate center marks"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Extensions"),
        path: c"centerOffset".as_ptr().cast_mut(),
        label: wide_ptr!("Center mark offset"),
        type_: DISTANCE,
        initial: 2.0f64,
        min: -120i32 as f64,
        max: 120.0f64,
        ..Setting::EMPTY
    },
];
const defaults_only: &[Setting; 19] = &[
    Setting {
        page: wide_ptr!("Placement"),
        path: c"reach".as_ptr().cast_mut(),
        label: wide_ptr!("Find objects within"),
        type_: DISTANCE,
        initial: 24.0f64,
        min: 0.0f64,
        max: 1000000.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Placement"),
        path: c"baselineSep".as_ptr().cast_mut(),
        label: wide_ptr!("Baseline separation"),
        type_: POSITIVE,
        initial: 16.0f64,
        min: 0.1f64,
        max: 1200.0f64,
        ..Setting::EMPTY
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
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Placement"),
        path: c"autoCenter".as_ptr().cast_mut(),
        label: wide_ptr!("Mark centerlines"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Setting::EMPTY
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
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Temporary"),
        path: c"tempReach".as_ptr().cast_mut(),
        label: wide_ptr!("Maximum distance"),
        type_: DISTANCE,
        initial: 600.0f64,
        min: 0.0f64,
        max: 1000000.0f64,
        ..Setting::EMPTY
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
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Temporary"),
        path: c"tempRowLimit".as_ptr().cast_mut(),
        label: wide_ptr!("Rows per wall side"),
        type_: INTEGER,
        initial: 1.0f64,
        min: 1.0f64,
        max: 4.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Auto exterior"),
        path: c"firstOffset".as_ptr().cast_mut(),
        label: wide_ptr!("First line offset"),
        type_: DISTANCE,
        initial: 40.0f64,
        min: 0.0f64,
        max: 1200.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Auto exterior"),
        path: c"separation".as_ptr().cast_mut(),
        label: wide_ptr!("Line separation"),
        type_: POSITIVE,
        initial: 20.0f64,
        min: 0.1f64,
        max: 1200.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Auto exterior"),
        path: c"extReach".as_ptr().cast_mut(),
        label: wide_ptr!("Group setbacks within"),
        type_: DISTANCE,
        initial: 120.0f64,
        min: 0.0f64,
        max: 1000000.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Auto exterior"),
        path: c"minArea".as_ptr().cast_mut(),
        label: wide_ptr!("Min. area (sq in)"),
        type_: REAL_VALUE,
        initial: 144.0f64,
        min: 0.0f64,
        max: 10000000.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Auto exterior"),
        path: c"overall".as_ptr().cast_mut(),
        label: wide_ptr!("Overall size"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Auto exterior"),
        path: c"inner".as_ptr().cast_mut(),
        label: wide_ptr!("Detail lines"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Auto exterior"),
        path: c"autoRefresh".as_ptr().cast_mut(),
        label: wide_ptr!("Update after edits"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Auto room"),
        path: c"roomMinArea".as_ptr().cast_mut(),
        label: wide_ptr!("Min. area (sq in)"),
        type_: REAL_VALUE,
        initial: 2880.0f64,
        min: 0.0f64,
        max: 10000000.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Auto room"),
        path: c"roomOffset".as_ptr().cast_mut(),
        label: wide_ptr!("Offset from wall"),
        type_: POSITIVE,
        initial: 18.0f64,
        min: 0.1f64,
        max: 1200.0f64,
        ..Setting::EMPTY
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
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Auto room"),
        path: c"roomAutoRefresh".as_ptr().cast_mut(),
        label: wide_ptr!("Update after edits"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Setting::EMPTY
    },
];
const formats: &[Setting; 9] = &[Setting { page: null_mut::<u16>(), path: c"units".as_ptr().cast_mut(), label: wide_ptr!("Units"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"default=Use plan units|ft-in=Feet and inches|in=Inches|ft=Decimal feet|mm=Millimeters|cm=Centimeters|m=Meters".as_ptr().cast_mut(), ..Setting::EMPTY }, Setting { page: null_mut::<u16>(), path: c"fraction".as_ptr().cast_mut(), label: wide_ptr!("Fraction divisor (0 auto)"), type_: INTEGER, initial: 0.0f64, min: 0.0f64, max: 256.0f64, ..Setting::EMPTY }, Setting { page: null_mut::<u16>(), path: c"decimals".as_ptr().cast_mut(), label: wide_ptr!("Decimal places"), type_: INTEGER, initial: 0.0f64, min: 0.0f64, max: 8.0f64, ..Setting::EMPTY }, Setting { page: null_mut::<u16>(), path: c"indicators".as_ptr().cast_mut(), label: wide_ptr!("Include unit symbols"), type_: CHECK_BOX, initial: 1.0f64, ..Setting::EMPTY }, Setting { page: null_mut::<u16>(), path: c"leadingZeros".as_ptr().cast_mut(), label: wide_ptr!("Show zero feet"), type_: CHECK_BOX, ..Setting::EMPTY }, Setting { page: null_mut::<u16>(), path: c"trailingZeros".as_ptr().cast_mut(), label: wide_ptr!("Keep trailing zeros"), type_: CHECK_BOX, initial: 1.0f64, ..Setting::EMPTY }, Setting { page: null_mut::<u16>(), path: c"asInches".as_ptr().cast_mut(), label: wide_ptr!("Inches for short distances"), type_: CHECK_BOX, ..Setting::EMPTY }, Setting { page: null_mut::<u16>(), path: c"asInchesBelow".as_ptr().cast_mut(), label: wide_ptr!("Up to"), type_: DISTANCE, initial: 12.0f64, min: 0.0f64, max: 12000.0f64, ..Setting::EMPTY }, Setting { page: null_mut::<u16>(), path: c"angleDecimals".as_ptr().cast_mut(), label: wide_ptr!("Angle decimal places"), type_: INTEGER, initial: 1.0f64, min: 0.0f64, max: 8.0f64, ..Setting::EMPTY }];
const locations: &[Setting; 17] = &[
    Setting {
        page: null_mut::<u16>(),
        path: c"walls".as_ptr().cast_mut(),
        label: wide_ptr!("Walls"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"surfaces=Surfaces|none=None".as_ptr().cast_mut(),
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"extPrimary".as_ptr().cast_mut(),
        label: wide_ptr!("Exterior outside"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"extSecondary".as_ptr().cast_mut(),
        label: wide_ptr!("Exterior inside"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"intPrimary".as_ptr().cast_mut(),
        label: wide_ptr!("Interior primary face"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"intSecondary".as_ptr().cast_mut(),
        label: wide_ptr!("Interior other face"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"intCenters".as_ptr().cast_mut(),
        label: wide_ptr!("Interior centers"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"wallWidths".as_ptr().cast_mut(),
        label: wide_ptr!("Show wall widths"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"openings".as_ptr().cast_mut(),
        label: wide_ptr!("Doors and windows"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"openSides".as_ptr().cast_mut(),
        label: wide_ptr!("Opening sides"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"openCenters".as_ptr().cast_mut(),
        label: wide_ptr!("Opening centers"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"openRough".as_ptr().cast_mut(),
        label: wide_ptr!("Rough openings"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"objects".as_ptr().cast_mut(),
        label: wide_ptr!("Objects"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"objSides".as_ptr().cast_mut(),
        label: wide_ptr!("Object sides"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"objCenters".as_ptr().cast_mut(),
        label: wide_ptr!("Object centers"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"cad".as_ptr().cast_mut(),
        label: wide_ptr!("CAD shapes"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"cadLines".as_ptr().cast_mut(),
        label: wide_ptr!("Straight CAD edges"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: null_mut::<u16>(),
        path: c"cadEnds".as_ptr().cast_mut(),
        label: wide_ptr!("CAD endpoints"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
];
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
    let mut fields: [Setting; 192] = [Setting::default(); 192];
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
        let measurement = if l.angular {
            std::ffi::CString::new(format!("{:.3}°", l.total)).unwrap_or_default()
        } else {
            dimension_value(
                PlanRef::from_raw(p),
                PlanRef::from_raw(l.style).field(c"fmt"),
                l.total,
            )
        };
        free_dim_layout(&mut l);
        PlanEdit::from_raw(draft).set_text(c"_measure", &measurement);
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"_measure".as_ptr().cast_mut(),
            label: wide_ptr!("Measured total"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: text(draft, c"_measure".as_ptr().cast_mut()),
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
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
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"textOverride".as_ptr().cast_mut(),
            label: wide_ptr!("Label (<> for value)"),
            type_: LABEL,
            ..Default::default()
        };
        if !is(
            d,
            c"kind".as_ptr().cast_mut(),
            c"angular".as_ptr().cast_mut(),
        ) {
            (*(( &raw mut fields  as *mut Setting)).offset({ let place =  &raw mut n ; let old = *place; *place += 1; old } as isize)) = Setting { page: wide_ptr!("General"), path: c"kind".as_ptr().cast_mut(), label: wide_ptr!("Orientation"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"aligned=Aligned|horizontal=Horizontal|vertical=Vertical|linear=Specified angle".as_ptr().cast_mut(), ..Default::default() };
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("General"),
                path: c"dir".as_ptr().cast_mut(),
                label: wide_ptr!("Angle in degrees"),
                type_: DEGREES,
                initial: atan2(vec(d).y, vec(d).x),
                ..Default::default()
            };
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("General"),
                path: c"wallWidths".as_ptr().cast_mut(),
                label: wide_ptr!("Show wall widths"),
                type_: CHECK_BOX,
                initial: 1.0f64,
                ..Default::default()
            };
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("General"),
                path: c"running".as_ptr().cast_mut(),
                label: wide_ptr!("Running dimensions"),
                type_: CHECK_BOX,
                ..Default::default()
            };
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("General"),
                path: c"_reset".as_ptr().cast_mut(),
                label: wide_ptr!("Reset label positions"),
                type_: CHECK_BOX,
                ..Default::default()
            };
        }
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"_unlink".as_ptr().cast_mut(),
            label: wide_ptr!("Detach from objects"),
            type_: CHECK_BOX,
            ..Default::default()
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
                fields[{
                    let old = n;
                    n += 1;
                    old
                } as usize] = defaults_only[j as usize];
                j += 1;
            }
        }
    }
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[Setting; 22]>() / size_of::<Setting>()) as i32)) {
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = appearance[j as usize];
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
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Extensions"),
            path: c"_defaultLengths".as_ptr().cast_mut(),
            label: wide_ptr!("Reset all extension lengths"),
            type_: CHECK_BOX,
            ..Default::default()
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
                    fields[{
                        let old = n;
                        n += 1;
                        old
                    } as usize] = Setting {
                        page: titles[k as usize],
                        path: c"fmt2.on".as_ptr().cast_mut(),
                        label: wide_ptr!("Show secondary units"),
                        type_: CHECK_BOX,
                        ..Default::default()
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
                                formats[i as usize]
                            } else {
                                locations[i as usize]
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
                                prefix[k as usize],
                                f.path,
                            );
                            f.page = titles[k as usize];
                            f.path = (&raw mut keys as *mut [i8; 64]).offset(n as isize) as *mut i8;
                            fields[{
                                let old = n;
                                n += 1;
                                old
                            } as usize] = f;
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
        on_edit: Some(dimension_changed),
        ..Default::default()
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Detail {
    Extension,
    Centerline,
    Text,
}

enum DimensionChoice {
    Direct(i32),
    List(ChoicePrompt),
}

fn dimension_choice(
    layout: &DimensionLayout,
    drawing: PlanRef<'_>,
    segment: bool,
    mouse: V,
) -> Option<DimensionChoice> {
    let count = layout.feet.len().checked_sub(usize::from(segment))?;
    if count == 0 {
        return None;
    }
    let shift = usize::from(segment && layout.running);
    if count == 1 {
        return Some(DimensionChoice::Direct(layout.feet.get(shift)?.index));
    }
    let fmt = layout.style().field(c"fmt");
    let mut rows = Vec::with_capacity(count);
    let mut best = 0;
    let mut nearest = 1e20;
    for (k, f) in layout.feet.iter().take(count).enumerate() {
        let (pos, label) = if segment {
            let next = layout.feet.get(k + 1)?.foot;
            let from = if layout.running {
                layout.feet[0].foot
            } else {
                f.foot
            };
            let length = dimension_text(drawing, fmt, dist(from, next));
            (
                mul(add(f.foot, next), 0.5),
                format!("Segment {}   {length}", k + 1),
            )
        } else {
            let center = if f.center { "   Centerline" } else { "" };
            (f.foot, format!("Extension {}{center}", k + 1))
        };
        let distance = dist(mouse, pos);
        if distance < nearest {
            best = k as i32;
            nearest = distance;
        }
        let x = dimension_text(drawing, fmt, f.p.x);
        let y = dimension_text(drawing, fmt, f.p.y);
        let hint = CString::new(format!("X {x}   Y {y}")).ok()?;
        rows.push(ListChoice::new(
            &CString::new(label).ok()?,
            &hint,
            layout.feet.get(k + shift)?.index,
            true,
        ));
    }
    let title: &[u16] = if segment {
        wide_str!("Select Segment")
    } else {
        wide_str!("Select Extension")
    };
    Some(DimensionChoice::List(ChoicePrompt::new(
        title,
        rows,
        best,
        wide_str!("Edit"),
    )))
}

const TOO_FEW: &[u16] = wide_str!("A dimension needs at least two extensions.");
const TOO_MANY: &[u16] = wide_str!("The dimension has reached its extension limit.");
const DUPLICATE_POSITION: &[u16] =
    wide_str!("An extension already measures that position. Choose another point.");

struct ExtensionEdit {
    points: Vec<V>,
    axis: V,
    index: usize,
}

impl ExtensionEdit {
    fn new(d: PlanRef<'_>, index: i32) -> Option<Self> {
        let count = dimension_count(d);
        if !(2..=DIM_MAX_POINTS).contains(&count) || !(0..count).contains(&index) {
            return None;
        }
        Some(Self {
            points: (0..count).map(|i| dimension_point(d, i)).collect(),
            axis: dimension_axis(d),
            index: index as usize,
        })
    }
    fn validate(&self, edits: PlanRef<'_>) -> Option<&'static [u16]> {
        if edits.is(c"action", c"remove") {
            return (self.points.len() <= 2).then_some(TOO_FEW);
        }
        let add = edits.is(c"action", c"add");
        if add && self.points.len() >= DIM_MAX_POINTS as usize {
            return Some(TOO_MANY);
        }
        let p = self.points[self.index];
        let q = v(edits.number(c"x", p.x), edits.number(c"y", p.y));
        if add || dot(sub(p, q), self.axis).abs() >= 0.001 {
            for (k, &point) in self.points.iter().enumerate() {
                if (add || k != self.index) && dot(sub(q, point), self.axis).abs() < 0.001 {
                    return Some(DUPLICATE_POSITION);
                }
            }
        }
        None
    }
}

extern "C" fn extension_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(state) = InspectorContext::<ExtensionEdit>::lookup(context) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let Some((remove, lengths, error)) = ui.edit(|changes| {
        let input = changes.view();
        let remove = input.is(c"action", c"remove");
        (
            remove,
            !remove && !input.flag(c"defaults"),
            state.validate(input),
        )
    }) else {
        return;
    };
    ui.validation(error);
    for field in [c"x", c"y", c"center", c"defaults"] {
        ui.enable(field, !remove);
    }
    for field in [c"gap", c"over"] {
        ui.enable(field, lengths);
    }
}

fn option_draft(current: PlanRef<'_>) -> json::Owned {
    if current.kind() == OBJECT {
        if let Some(copy) = current.duplicate() {
            return copy;
        }
    }
    json::Owned::empty_object()
}

fn apply_extension(
    mut dim: PlanEdit<'_>,
    i: i32,
    mut params: json::Owned,
) -> Result<(), &'static [u16]> {
    let input = params.view();
    if input.is(c"action", c"remove") {
        return remove_dimension_position(&mut dim, i)
            .then_some(())
            .ok_or(TOO_FEW);
    }
    let q = input.xy();
    let add = input.is(c"action", c"add");
    let detach = input.is(c"action", c"detach");
    if input.flag(c"defaults") {
        params.edit().unset(c"gap");
        params.edit().unset(c"over");
    }
    if !params.view().flag(c"center") {
        params.edit().unset(c"center");
    }
    for key in [c"defaults", c"action", c"x", c"y"] {
        params.edit().unset(key);
    }
    let index = if add {
        params.edit().unset(c"seg");
        insert_dimension_point(&mut dim, q, None).ok_or(TOO_MANY)?
    } else {
        if detach || dist(q, dimension_point(dim.view(), i)) > 0.001 {
            fix_dimension_axis(&mut dim);
            if i == 0 {
                let offset = dot(
                    sub(dim.view().point(c"a"), q),
                    perp(dimension_axis(dim.view())),
                );
                dim.set_number(c"offset", dim.view().num(c"offset") + offset);
            }
            set_dimension_position(&mut dim, i, q);
            set_dimension_option(&mut dim, c"anchors", i, None);
        }
        i
    };
    let value = (params.view().count() != 0).then_some(params);
    set_dimension_option(&mut dim, c"exts", index, value);
    Ok(())
}

unsafe fn extension_dialog(dim: &mut json::Owned, i: i32, s: PlanRef<'_>) -> bool {
    let d = dim.view();
    let Some(state) = ExtensionEdit::new(d, i) else {
        return false;
    };
    let mut params = option_draft(d.field(c"exts").at(i));
    params.edit().set_xy(dimension_point(d, i));
    params.edit().set_text(c"action", c"edit");
    let anchor = d.field(c"anchors").at(i);
    let description = if anchor.is_null() || anchor.kind() == NIL {
        c"Free point"
    } else {
        match anchor.text(c"k").to_bytes() {
            b"wend" => c"Wall end",
            b"wpt" => c"Wall surface",
            b"open" => c"Door or window",
            b"obj" => c"Object",
            _ => c"CAD",
        }
    };
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("Extension"),
            c"info",
            wide_str!("Attached to"),
            READ_FIELD,
        )
        .options(description);
    fields.add(wide_str!("Extension"),c"action",wide_str!("Action"),CHOICE).options(c"edit=Change this extension|add=Add at coordinates|remove=Remove this extension|detach=Detach from object");
    fields.add(
        wide_str!("Extension"),
        c"x",
        wide_str!("X position"),
        DISTANCE,
    );
    fields.add(
        wide_str!("Extension"),
        c"y",
        wide_str!("Y position"),
        DISTANCE,
    );
    fields.add(
        wide_str!("Extension"),
        c"center",
        wide_str!("Centerline"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Extension"),
            c"gap",
            wide_str!("Gap at object"),
            DISTANCE,
        )
        .range(s.number(c"extGap", 3.), 0., 1200.);
    fields
        .add(
            wide_str!("Extension"),
            c"over",
            wide_str!("Beyond line"),
            DISTANCE,
        )
        .range(s.number(c"extOver", 3.), 0., 1200.);
    fields.add(
        wide_str!("Extension"),
        c"defaults",
        wide_str!("Use default lengths"),
        CHECK_BOX,
    );
    let Some(ticket) = InspectorContext::register(Rc::new(state)) else {
        return false;
    };
    let options = Inspector {
        context: ticket.token(),
        on_edit: Some(extension_changed),
        ..Default::default()
    };
    // SAFETY: both drafts are private. Only copied positions are available
    // through the ticket, which expires when the modal editor returns.
    let accepted =
        unsafe { fields.edit_using(wide_str!("Edit Extension Lines"), &mut params, options) };
    std::mem::drop(ticket);
    if !accepted {
        return false;
    }
    match apply_extension(dim.edit(), i, params) {
        Ok(()) => true,
        Err(message) => {
            unsafe { notice(message.as_ptr().cast_mut()) };
            false
        }
    }
}

extern "C" fn segment_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let Some(enabled) = ui.edit(|changes| !changes.view().flag(c"reset")) else {
        return;
    };
    for key in [c"dx", c"dy", c"angle"] {
        ui.enable(key, enabled);
    }
}

fn apply_segment(mut dim: PlanEdit<'_>, i: i32, mut params: json::Owned) {
    if params.view().flag(c"reset") {
        for key in [c"dx", c"dy", c"angle"] {
            params.edit().unset(key);
        }
    }
    params.edit().unset(c"reset");
    for key in [c"lead", c"trail"] {
        let text = trimmed_name(params.view().text(key));
        if text.is_empty() {
            params.edit().unset(key);
        } else {
            params.edit().set_text(key, &text);
        }
    }
    for key in [c"suppress", c"blank"] {
        if !params.view().flag(key) {
            params.edit().unset(key);
        }
    }
    if params.view().count() != 0 {
        dimension_extension(&mut dim, i).replace(c"seg", params);
    } else {
        dim.field(c"exts").at(i).unset(c"seg");
    }
}

unsafe fn segment_dialog(dim: &mut json::Owned, i: i32, angle: f64) -> bool {
    let mut params = option_draft(dim.view().field(c"exts").at(i).field(c"seg"));
    let mut fields = InspectorFields::default();
    fields.add(
        wide_str!("Text"),
        c"lead",
        wide_str!("Before measurement"),
        LABEL,
    );
    fields.add(
        wide_str!("Text"),
        c"trail",
        wide_str!("After measurement"),
        LABEL,
    );
    fields.add(
        wide_str!("Text"),
        c"suppress",
        wide_str!("Hide measured number"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Text"),
        c"blank",
        wide_str!("Hide entire label"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Text"),
        c"dx",
        wide_str!("Horizontal offset"),
        DISTANCE,
    );
    fields.add(
        wide_str!("Text"),
        c"dy",
        wide_str!("Vertical offset"),
        DISTANCE,
    );
    fields
        .add(
            wide_str!("Text"),
            c"angle",
            wide_str!("Angle in degrees"),
            DEGREES,
        )
        .initial(angle);
    fields.add(
        wide_str!("Text"),
        c"reset",
        wide_str!("Reset label position"),
        CHECK_BOX,
    );
    let options = Inspector {
        on_edit: Some(segment_changed),
        ..Default::default()
    };
    // SAFETY: the editor owns the only mutable borrow of this detached label.
    if !unsafe { fields.edit_using(wide_str!("Additional Dimension Text"), &mut params, options) } {
        return false;
    }
    apply_segment(dim.edit(), i, params);
    true
}

fn detail_index(
    row: DrawingRow,
    drawing: PlanRef<'_>,
    style: u64,
    selection: *mut Json,
) -> Option<i32> {
    let i = row.locate(drawing)?;
    (drawing.field(c"dimensions").at(i).as_ptr().cast_mut() == selection
        && drawing.settings().field(c"dimStyle").stamp(0) == style)
        .then_some(i)
}

/// Neither a chooser nor a property editor may keep a live drawing borrow.
/// Each one can dispatch nested commands that move, delete or replace the row.
unsafe fn dimension_detail(row: DrawingRow, mode: Detail) -> Option<()> {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let original = drawing.field(c"dimensions").at(row.locate(drawing)?);
    let mut draft = original.duplicate()?;
    let style = drawing.settings().field(c"dimStyle").stamp(0);
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let layout = DimensionLayout::new(lib, drawing, draft.view());
    let choice = dimension_choice(&layout, drawing, mode == Detail::Text, app().mouse.get())?;
    let index = match choice {
        DimensionChoice::Direct(i) => i,
        DimensionChoice::List(prompt) => unsafe { prompt.show(null_mut()) },
    };
    if !(0..dimension_count(draft.view())).contains(&index) {
        return None;
    }
    detail_index(
        row,
        unsafe { PlanRef::from_raw(plan()) },
        style,
        app().sel.get(),
    )?;
    let accepted = match mode {
        Detail::Extension => unsafe { extension_dialog(&mut draft, index, layout.style()) },
        Detail::Text => unsafe { segment_dialog(&mut draft, index, layout.angle) },
        Detail::Centerline => {
            let mut edit = draft.edit();
            let mut entry = dimension_extension(&mut edit, index);
            if entry.view().flag(c"center") {
                entry.unset(c"center");
            } else {
                entry.set_flag(c"center", true);
            }
            true
        }
    };
    if !accepted {
        return None;
    }
    detach_auto(draft.edit());
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let current = detail_index(row, drawing.view(), style, app().sel.get())?;
    if drawing
        .field(c"dimensions")
        .at(current)
        .replace_contents(draft)
    {
        unsafe { changed(true) };
    }
    Some(())
}

#[no_mangle]
pub unsafe extern "C" fn dim_specification(d: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(row) = DrawingRow::capture(drawing, c"dimensions", d) else {
        return false;
    };
    let dim = drawing.field(c"dimensions").resolve_child(d);
    if app().dim_extensions.get() && app().sel.get() == d && !dim.is(c"kind", c"angular") {
        unsafe { dimension_detail(row, Detail::Extension) };
        return true;
    }
    unsafe { dim_inspect(d) }
}

#[no_mangle]
pub unsafe extern "C" fn dim_edit_command(cmd: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    if cmd == DIM_DEFAULTS {
        return unsafe { dim_inspect(null_mut()) };
    }
    if !matches!(cmd, DIM_EXTENSIONS | DIM_MARK | DIM_TEXT) {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let d = app().sel.get();
    let row = DrawingRow::capture(drawing, c"dimensions", d).filter(|_| {
        !drawing
            .field(c"dimensions")
            .resolve_child(d)
            .is(c"kind", c"angular")
    });
    let Some(row) = row else {
        unsafe { notice(wide_ptr!("Select a linear dimension first.")) };
        return true;
    };
    if cmd == DIM_EXTENSIONS {
        app().dim_extensions.set(!app().dim_extensions.get());
        unsafe {
            update_ui();
            redraw();
        }
    } else {
        unsafe {
            dimension_detail(
                row,
                if cmd == DIM_TEXT {
                    Detail::Text
                } else {
                    Detail::Centerline
                },
            )
        };
    }
    true
}

/// The native visitor may edit the plan or release the original
/// dimension on its very first call. Finish all reads before dispatch.
pub(crate) fn dimension_handles(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    dim: PlanRef<'_>,
    extensions: bool,
) -> Vec<(i32, V)> {
    let n = dimension_count(dim);
    if dim.field(c"a").is_null() || !(2..=DIM_MAX_POINTS).contains(&n) {
        return Vec::new();
    }
    let layout = DimensionLayout::new(lib, drawing, dim);
    let mut handles = Vec::with_capacity(n as usize);
    if extensions && !layout.angular {
        for foot in layout.feet.iter().filter(|f| f.extension) {
            handles.push((DIM_GAP_GRIP + foot.index, foot.start));
            handles.push((DIM_OVER_GRIP + foot.index, foot.end));
        }
        return handles;
    }
    for j in 0..n {
        handles.push((DIM_GRIP + j, dimension_point(dim, j)));
    }
    if layout.angular {
        return handles;
    }
    let [first, .., last] = layout.feet.as_slice() else {
        return handles;
    };
    for t in layout.texts.iter().filter(|t| !t.secondary) {
        handles.push((DIM_LABEL_GRIP + t.seg, t.center));
        handles.push((
            DIM_ROTATE_GRIP + t.seg,
            add(
                t.center,
                mul(v(sin(t.angle), -cos(t.angle)), 1.1 * layout.size),
            ),
        ));
    }
    let lo = first.foot;
    let hi = last.foot;
    let up = v(sin(layout.angle), -cos(layout.angle));
    handles.push((DIM_EXTEND_LOW, sub(lo, mul(layout.u, layout.size * 1.6))));
    handles.push((DIM_EXTEND_HIGH, add(hi, mul(layout.u, layout.size * 1.6))));
    handles.push((
        DIM_ADD_GRIP,
        sub(
            add(mul(add(lo, hi), 0.5), mul(layout.u, 2.2 * layout.size)),
            mul(up, 0.2 * layout.size),
        ),
    ));
    handles
}

/// # Safety
/// The editor must own the active drawing and catalog. The dimension must
/// be readable through snapshot creation. The visitor and its context stay
/// valid until the final handle is delivered, even during nested calls.
#[no_mangle]
pub unsafe extern "C" fn dim_handles(
    d: *mut Json,
    visit: Option<unsafe extern "C" fn(*mut c_void, i32, V)>,
    data: *mut c_void,
) {
    let Some(visit) = visit else {
        return;
    };
    if !on_editor_thread() || d.is_null() {
        return;
    }
    let handles = unsafe {
        dimension_handles(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(d),
            app().dim_extensions.get() && app().sel.get() == d,
        )
    };
    for (code, pos) in handles {
        // SAFETY: dispatch only copied coordinates and the caller's context.
        unsafe {
            visit(data, code, pos);
        }
    }
}

fn closest_dimension_handle(handles: &[(i32, V)], q: V, tolerance: f64) -> i32 {
    let mut best = tolerance;
    let mut hit = 0;
    for &(code, p) in handles {
        let delta = dist(q, p);
        if delta < best {
            best = delta;
            hit = code;
        }
    }
    hit
}

pub(crate) fn dimension_hit(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    prefs: PlanRef<'_>,
    identity: *mut Json,
    q: V,
    zoom: f64,
    extensions: bool,
) -> i32 {
    let dim = drawing.field(c"dimensions").resolve_child(identity);
    if dim.is_null() {
        return 0;
    }
    let tolerance = f64::from(grip_radius(prefs) + 4) / fmax(0.02, zoom);
    closest_dimension_handle(
        &dimension_handles(lib, drawing, dim, extensions),
        q,
        tolerance,
    )
}

/// # Safety
/// Requires a readable editor drawing, preferences and catalog. Look up
/// the candidate by identity only before using its geometry.
#[no_mangle]
pub unsafe extern "C" fn dim_grip(d: *mut Json, q: V) -> i32 {
    if !on_editor_thread() {
        return 0;
    }
    unsafe {
        dimension_hit(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().prefs.get()),
            d,
            q,
            tool_zoom(),
            app().dim_extensions.get() && app().sel.get() == d,
        )
    }
}

/// # Safety
/// Call during mouse processing with the editor drawing, preferences
/// and catalog live on their owning thread.
pub unsafe fn selected_dimension_handle(q: V) -> i32 {
    if !on_editor_thread() {
        return 0;
    }
    unsafe {
        dimension_hit(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().prefs.get()),
            app().sel.get(),
            q,
            tool_zoom(),
            app().dim_extensions.get(),
        )
    }
}

unsafe fn snapped_offset(d: *mut Json, delta: V) -> f64 {
    let normal: V = perp(dim_axis(d));
    let mut offset: f64 = round(num(d, c"offset".as_ptr().cast_mut()) + dot(delta, normal));
    if !option(
        app().prefs.get(),
        c"dimSeparationSnaps".as_ptr().cast_mut(),
        true,
    ) {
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
    let layout = DimensionLayout::new(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(plan()),
        PlanRef::from_raw(d),
    );
    let [first, .., last] = layout.feet.as_slice() else {
        return false;
    };
    if layout.angular {
        return false;
    }
    let from = if low { first.foot } else { last.foot };
    let u = layout.u;
    let along = dot(sub(dest, from), u);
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
        app().faces.as_ptr(),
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
                let anchor = PlanRef::from_raw(h.anchor).duplicate();
                let index =
                    insert_dimension_point(&mut PlanEdit::from_raw(d), h.p, anchor).unwrap_or(-1);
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
                    dimension_extension(&mut PlanEdit::from_raw(d), index)
                        .set_flag(c"center", true);
                }
            }
            i += 1;
        }
    }
    free_dim_hits(&raw mut hits);
    return dim_count(d) > count0;
}

fn adjust_extension(mut dim: PlanEdit<'_>, handle: i32, dest: V) -> bool {
    let over = handle >= DIM_OVER_GRIP;
    let Some(i) = handle.checked_sub(if over { DIM_OVER_GRIP } else { DIM_GAP_GRIP }) else {
        return false;
    };
    let original = dim.view();
    if !(0..dimension_count(original)).contains(&i) || original.is(c"kind", c"angular") {
        return false;
    }
    let p = dimension_point(original, i);
    let normal = perp(dimension_axis(original));
    let offset = dot(sub(original.point(c"a"), p), normal) + original.num(c"offset");
    let direction = mul(normal, if offset < 0. { -1. } else { 1. });
    let distance = dot(sub(dest, p), direction) - if over { fabs(offset) } else { 0. };
    dimension_extension(&mut dim, i).set_number(
        if over { c"over" } else { c"gap" },
        fmax(0., round(distance * 100.) / 100.),
    );
    true
}

fn adjust_label(
    mut dim: PlanEdit<'_>,
    layout: &DimensionLayout,
    handle: i32,
    delta: V,
    dest: V,
    fine: bool,
    zoom: f64,
) -> bool {
    use std::f64::consts::PI;
    let turn = handle >= DIM_ROTATE_GRIP;
    let Some(i) = handle.checked_sub(if turn {
        DIM_ROTATE_GRIP
    } else {
        DIM_LABEL_GRIP
    }) else {
        return false;
    };
    if !(0..dimension_count(dim.view())).contains(&i) || layout.angular {
        return false;
    }
    let Some(text) = layout.texts.iter().find(|t| !t.secondary && t.seg == i) else {
        return false;
    };
    let mut ext = dimension_extension(&mut dim, i);
    if !matches!(ext.view().field(c"seg").kind(), NIL | OBJECT) {
        return false;
    }
    let mut seg = ext.ensure_object(c"seg");
    if seg.view().is_null() {
        return false;
    }
    if turn {
        let to = sub(dest, text.center);
        let step = if fine { PI / 180. } else { PI / 12. };
        let a = floor((atan2(to.y, to.x) + PI / 2.) / step + 0.5) * step;
        let angle = atan2(sin(a), cos(a));
        if fabs(atan2(sin(angle - layout.angle), cos(angle - layout.angle))) < 1e-6 {
            seg.unset(c"angle");
        } else {
            seg.set_number(c"angle", round(angle * 1e6) / 1e6);
        }
    } else {
        let shift = sub(add(text.center, delta), text.home);
        if length(shift) * fmax(0.05, zoom) < 8. {
            seg.unset(c"dx");
            seg.unset(c"dy");
        } else {
            seg.set_number(c"dx", round(shift.x * 100.) / 100.);
            seg.set_number(c"dy", round(shift.y * 100.) / 100.);
        }
    }
    if seg.view().count() == 0 {
        ext.unset(c"seg");
    }
    if ext.view().count() == 0 {
        set_dimension_option(&mut dim, c"exts", i, None);
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn dim_drag(
    d: *mut Json,
    handle: i32,
    delta: V,
    dest: V,
    preview: bool,
) -> bool {
    let ctrl: bool = (app().drag_ctrl.get() as i32) != 0 || (keydown(17) as i32) != 0;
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
        if !adjust_extension(PlanEdit::from_raw(d), handle, dest) {
            return false;
        }
    } else if handle >= DIM_LABEL_GRIP && handle < DIM_GAP_GRIP {
        let layout = DimensionLayout::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(d),
        );
        let fine = app().drag_shift.get() || keydown(16);
        if !adjust_label(
            PlanEdit::from_raw(d),
            &layout,
            handle,
            delta,
            dest,
            fine,
            tool_zoom(),
        ) {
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
            && (option(app().prefs.get(), c"objectSnaps".as_ptr().cast_mut(), true) as i32) != 0
        {
            a = dim_snap(
                plan(),
                text(d, c"levelId".as_ptr().cast_mut()),
                dest,
                clamp(
                    number(
                        app().prefs.get(),
                        c"snapRadius".as_ptr().cast_mut(),
                        12.0f64,
                    ),
                    1.0f64,
                    80.0f64,
                ) / fmax(tool_zoom(), 0.02f64),
                &raw mut q,
            );
        }
        if insert {
            // SAFETY: the snap query returned this detached optional anchor.
            let anchor = json::Owned::take_root(a);
            if insert_dimension_point(&mut PlanEdit::from_raw(d), q, anchor).is_none() {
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
                set_dimension_option(
                    &mut PlanEdit::from_raw(d),
                    c"anchors",
                    i,
                    json::Owned::take_root(a),
                );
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

#[cfg(test)]
mod detail_tests {
    use super::*;

    fn linear() -> json::Owned {
        json::Owned::from_bytes(br#"{"a":{"x":0,"y":4},"b":{"x":10,"y":4},"kind":"horizontal"}"#)
            .unwrap()
    }

    #[test]
    fn extension_validation_uses_copied_points_after_removal() {
        let dim = linear();
        assert!(ExtensionEdit::new(dim.view(), -1).is_none());
        assert!(ExtensionEdit::new(dim.view(), 2).is_none());
        let state = ExtensionEdit::new(dim.view(), 0).unwrap();
        std::mem::drop(dim);
        let mut edits = json::Owned::empty_object();
        edits.edit().set_text(c"action", c"remove");
        assert_eq!(state.validate(edits.view()), Some(TOO_FEW));
        edits.edit().set_text(c"action", c"add");
        assert_eq!(state.validate(edits.view()), Some(DUPLICATE_POSITION));
        edits.edit().set_number(c"x", 10.);
        edits.edit().set_number(c"y", 90.);
        assert_eq!(state.validate(edits.view()), Some(DUPLICATE_POSITION));
        edits.edit().set_number(c"x", 5.);
        assert_eq!(state.validate(edits.view()), None);
    }

    #[test]
    fn inserted_extension_keeps_the_original_label_on_its_segment() {
        let mut dim = linear();
        let params = json::Owned::from_bytes(
            br#"{"lead":"  width  ","blank":false,"dx":5,"angle":1,"reset":true}"#,
        )
        .unwrap();
        apply_segment(dim.edit(), 0, params);
        let mut addition = dim.view().field(c"exts").at(0).duplicate().unwrap();
        addition.edit().set_text(c"action", c"add");
        addition.edit().set_xy(v(5., 3.));
        addition.edit().set_flag(c"center", true);
        apply_extension(dim.edit(), 0, addition).unwrap();
        let entries = dim.view().field(c"exts");
        assert_eq!(entries.count(), 3);
        let original = entries.at(0).field(c"seg");
        assert_eq!(original.count(), 1);
        assert!(original.is(c"lead", c"width"));
        assert_eq!(entries.at(1).count(), 1);
        assert!(entries.at(1).flag(c"center"));
        assert_eq!(dimension_point(dim.view(), 1).x, 5.);
    }

    #[test]
    fn running_text_belongs_to_the_far_endpoint() {
        let mut dim = linear();
        dim.edit().set_flag(c"running", true);
        let drawing = PlanRef::empty();
        let layout = DimensionLayout::new(PlanRef::empty(), drawing, dim.view());
        assert!(matches!(
            dimension_choice(&layout, drawing, true, V::default()),
            Some(DimensionChoice::Direct(1))
        ));
        assert!(
            dimension_choice(&DimensionLayout::default(), drawing, true, V::default()).is_none()
        );
    }
}
