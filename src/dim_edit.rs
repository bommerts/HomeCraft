use crate::*;
use std::ffi::CString;
use std::rc::Rc;

pub(crate) fn detach_automatic_dimension(mut dim: PlanEdit<'_>) {
    for key in [c"auto", c"autoRoom", c"autoAt", c"autoKind"] {
        dim.unset(key);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_detach_auto(d: *mut Json) {
    detach_automatic_dimension(unsafe { PlanEdit::from_raw(d) });
}

fn appearance(fields: &mut InspectorFields) {
    fields
        .add(
            wide_str!("Line and text"),
            c"textSize",
            wide_str!("Text height"),
            POSITIVE,
        )
        .range(6., 0.1, 120.);
    fields
        .add(
            wide_str!("Line and text"),
            c"textPos",
            wide_str!("Text position"),
            CHOICE,
        )
        .options(c"above=Above|centered=Centered|below=Below");
    fields
        .add(
            wide_str!("Line and text"),
            c"arrow",
            wide_str!("End mark"),
            CHOICE,
        )
        .options(c"tick=Tick|arrow=Filled arrow|open=Open arrow|dot=Dot|none=None");
    fields
        .add(
            wide_str!("Line and text"),
            c"arrowSize",
            wide_str!("Mark size (0 for auto)"),
            DISTANCE,
        )
        .range(0., 0., 120.);
    fields
        .add(
            wide_str!("Line and text"),
            c"color",
            wide_str!("Line color (#RRGGBB)"),
            HEX_COLOR,
        )
        .options(c"#22211e");
    fields
        .add(
            wide_str!("Line and text"),
            c"weight",
            wide_str!("Line weight"),
            REAL_VALUE,
        )
        .range(0.75, 0.01, 24.);
    fields
        .add(
            wide_str!("Line and text"),
            c"layer",
            wide_str!("Layer"),
            LABEL,
        )
        .options(c"dimensions");
    fields.add(
        wide_str!("Line and text"),
        c"textColor",
        wide_str!("Text color (#RRGGBB)"),
        HEX_COLOR,
    );
    fields.add(
        wide_str!("Text"),
        c"textBold",
        wide_str!("Bold text"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Text"),
        c"textItalic",
        wide_str!("Italic text"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Text"),
            c"textFill",
            wide_str!("White background"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(wide_str!("Text"), c"leader", wide_str!("Leaders"), CHOICE)
        .initial(1.)
        .options(c"none=None|straight=Straight|square=Square");
    fields.add(
        wide_str!("Text"),
        c"leaderArrow",
        wide_str!("Arrow on leaders"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Text"),
            c"rounding",
            wide_str!("Round by"),
            CHOICE,
        )
        .options(c"grid=Common grid|distance=Each distance");
    fields.add(
        wide_str!("Text"),
        c"roundPlus",
        wide_str!("Show rounding sign"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Text"),
        c"roundTilde",
        wide_str!("Show ~ when rounded"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Extensions"),
            c"extGap",
            wide_str!("Gap at object"),
            DISTANCE,
        )
        .range(3., 0., 1200.);
    fields
        .add(
            wide_str!("Extensions"),
            c"extOver",
            wide_str!("Beyond line"),
            DISTANCE,
        )
        .range(3., 0., 1200.);
    fields
        .add(
            wide_str!("Extensions"),
            c"extMode",
            wide_str!("Length measured from"),
            CHOICE,
        )
        .options(c"gap=Measured object|toward=Dimension line");
    fields
        .add(
            wide_str!("Extensions"),
            c"extToward",
            wide_str!("Toward object"),
            DISTANCE,
        )
        .range(12., 0., 1200.);
    fields.add(
        wide_str!("Extensions"),
        c"centerSameAngle",
        wide_str!("Rotate center marks"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Extensions"),
            c"centerOffset",
            wide_str!("Center mark offset"),
            DISTANCE,
        )
        .range(2., -120., 120.);
}

fn placement(fields: &mut InspectorFields) {
    fields
        .add(
            wide_str!("Placement"),
            c"reach",
            wide_str!("Find objects within"),
            DISTANCE,
        )
        .range(24., 0., 1000000.);
    fields
        .add(
            wide_str!("Placement"),
            c"baselineSep",
            wide_str!("Baseline separation"),
            POSITIVE,
        )
        .range(16., 0.1, 1200.);
    fields
        .add(
            wide_str!("Placement"),
            c"p2pOrientation",
            wide_str!("Point to point"),
            CHOICE,
        )
        .options(c"auto=Automatic|aligned=Aligned|horizontal=Horizontal|vertical=Vertical");
    fields
        .add(
            wide_str!("Placement"),
            c"autoCenter",
            wide_str!("Mark centerlines"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Placement"),
            c"offsetFrom",
            wide_str!("Measure offsets from"),
            CHOICE,
        )
        .options(c"surface=Surface|center=Center");
    fields
        .add(
            wide_str!("Temporary"),
            c"tempReach",
            wide_str!("Maximum distance"),
            DISTANCE,
        )
        .range(600., 0., 1000000.);
    fields
        .add(
            wide_str!("Temporary"),
            c"tempWalls",
            wide_str!("Wall measurement"),
            CHOICE,
        )
        .options(c"surfaces=Surfaces|centers=Centers");
    fields
        .add(
            wide_str!("Temporary"),
            c"tempRowLimit",
            wide_str!("Rows per wall side"),
            INTEGER,
        )
        .range(1., 1., 4.);
    fields
        .add(
            wide_str!("Auto exterior"),
            c"firstOffset",
            wide_str!("First line offset"),
            DISTANCE,
        )
        .range(40., 0., 1200.);
    fields
        .add(
            wide_str!("Auto exterior"),
            c"separation",
            wide_str!("Line separation"),
            POSITIVE,
        )
        .range(20., 0.1, 1200.);
    fields
        .add(
            wide_str!("Auto exterior"),
            c"extReach",
            wide_str!("Group setbacks within"),
            DISTANCE,
        )
        .range(120., 0., 1000000.);
    fields
        .add(
            wide_str!("Auto exterior"),
            c"minArea",
            wide_str!("Min. area (sq in)"),
            REAL_VALUE,
        )
        .range(144., 0., 10000000.);
    fields
        .add(
            wide_str!("Auto exterior"),
            c"overall",
            wide_str!("Overall size"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Auto exterior"),
            c"inner",
            wide_str!("Detail lines"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Auto exterior"),
            c"autoRefresh",
            wide_str!("Update after edits"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Auto room"),
            c"roomMinArea",
            wide_str!("Min. area (sq in)"),
            REAL_VALUE,
        )
        .range(2880., 0., 10000000.);
    fields
        .add(
            wide_str!("Auto room"),
            c"roomOffset",
            wide_str!("Offset from wall"),
            POSITIVE,
        )
        .range(18., 0.1, 1200.);
    fields
        .add(
            wide_str!("Auto room"),
            c"roomLinePos",
            wide_str!("Line placement"),
            CHOICE,
        )
        .options(c"inside=Inside|outside=Outside");
    fields
        .add(
            wide_str!("Auto room"),
            c"roomAutoRefresh",
            wide_str!("Update after edits"),
            CHECK_BOX,
        )
        .initial(1.);
}

fn measurement_format(fields: &mut InspectorFields, secondary: bool) {
    let (page, prefix): (&[u16], &std::ffi::CStr) = if secondary {
        (wide_str!("Secondary format"), c"fmt2.")
    } else {
        (wide_str!("Primary format"), c"fmt.")
    };
    let path = |key: &std::ffi::CStr| bounded_label(&[prefix, key], 63);
    if secondary {
        fields.add(
            page,
            c"fmt2.on",
            wide_str!("Show secondary units"),
            CHECK_BOX,
        );
    }
    fields.add(page,&path(c"units"),wide_str!("Units"),CHOICE).options(c"default=Use plan units|ft-in=Feet and inches|in=Inches|ft=Decimal feet|mm=Millimeters|cm=Centimeters|m=Meters");
    fields
        .add(
            page,
            &path(c"fraction"),
            wide_str!("Fraction divisor (0 auto)"),
            INTEGER,
        )
        .range(0., 0., 256.);
    fields
        .add(
            page,
            &path(c"decimals"),
            wide_str!("Decimal places"),
            INTEGER,
        )
        .range(0., 0., 8.);
    fields
        .add(
            page,
            &path(c"indicators"),
            wide_str!("Include unit symbols"),
            CHECK_BOX,
        )
        .initial(1.);
    fields.add(
        page,
        &path(c"leadingZeros"),
        wide_str!("Show zero feet"),
        CHECK_BOX,
    );
    fields
        .add(
            page,
            &path(c"trailingZeros"),
            wide_str!("Keep trailing zeros"),
            CHECK_BOX,
        )
        .initial(1.);
    fields.add(
        page,
        &path(c"asInches"),
        wide_str!("Inches for short distances"),
        CHECK_BOX,
    );
    fields
        .add(page, &path(c"asInchesBelow"), wide_str!("Up to"), DISTANCE)
        .range(12., 0., 12000.);
    if !secondary {
        fields
            .add(
                page,
                &path(c"angleDecimals"),
                wide_str!("Angle decimal places"),
                INTEGER,
            )
            .range(1., 0., 8.);
    }
}

fn locate_fields(fields: &mut InspectorFields) {
    let pages: [(&[u16], &std::ffi::CStr); 6] = [
        (wide_str!("Locate - manual"), c"locate.manual."),
        (wide_str!("Locate - ends"), c"locate.end."),
        (wide_str!("Locate - centerline"), c"locate.centerline."),
        (wide_str!("Locate - interior"), c"locate.interior."),
        (wide_str!("Locate - exterior"), c"locate.autoExterior."),
        (wide_str!("Locate - room"), c"locate.autoRoom."),
    ];
    for (page, prefix) in pages {
        let path = |key: &std::ffi::CStr| bounded_label(&[prefix, key], 63);
        fields
            .add(page, &path(c"walls"), wide_str!("Walls"), CHOICE)
            .options(c"surfaces=Surfaces|none=None");
        fields.add(
            page,
            &path(c"extPrimary"),
            wide_str!("Exterior outside"),
            CHECK_BOX,
        );
        fields.add(
            page,
            &path(c"extSecondary"),
            wide_str!("Exterior inside"),
            CHECK_BOX,
        );
        fields.add(
            page,
            &path(c"intPrimary"),
            wide_str!("Interior primary face"),
            CHECK_BOX,
        );
        fields.add(
            page,
            &path(c"intSecondary"),
            wide_str!("Interior other face"),
            CHECK_BOX,
        );
        fields.add(
            page,
            &path(c"intCenters"),
            wide_str!("Interior centers"),
            CHECK_BOX,
        );
        fields.add(
            page,
            &path(c"wallWidths"),
            wide_str!("Show wall widths"),
            CHECK_BOX,
        );
        fields.add(
            page,
            &path(c"openings"),
            wide_str!("Doors and windows"),
            CHECK_BOX,
        );
        fields.add(
            page,
            &path(c"openSides"),
            wide_str!("Opening sides"),
            CHECK_BOX,
        );
        fields.add(
            page,
            &path(c"openCenters"),
            wide_str!("Opening centers"),
            CHECK_BOX,
        );
        fields.add(
            page,
            &path(c"openRough"),
            wide_str!("Rough openings"),
            CHECK_BOX,
        );
        fields.add(page, &path(c"objects"), wide_str!("Objects"), CHECK_BOX);
        fields.add(
            page,
            &path(c"objSides"),
            wide_str!("Object sides"),
            CHECK_BOX,
        );
        fields.add(
            page,
            &path(c"objCenters"),
            wide_str!("Object centers"),
            CHECK_BOX,
        );
        fields.add(page, &path(c"cad"), wide_str!("CAD shapes"), CHECK_BOX);
        fields.add(
            page,
            &path(c"cadLines"),
            wide_str!("Straight CAD edges"),
            CHECK_BOX,
        );
        fields.add(
            page,
            &path(c"cadEnds"),
            wide_str!("CAD endpoints"),
            CHECK_BOX,
        );
    }
}

struct DimensionOptions {
    linear: bool,
    toward: bool,
}

impl DimensionOptions {
    fn new(dim: PlanRef<'_>, style: PlanRef<'_>) -> Self {
        let mode = if dim.field(c"extMode").is_null() {
            style
        } else {
            dim
        };
        Self {
            linear: dim.is(c"kind", c"linear"),
            toward: mode.is(c"extMode", c"toward"),
        }
    }

    fn enabled(&self, edits: PlanRef<'_>) -> (bool, bool) {
        let linear = if edits.field(c"kind").is_null() {
            self.linear
        } else {
            edits.is(c"kind", c"linear")
        };
        let toward = if edits.field(c"extMode").is_null() {
            self.toward
        } else {
            edits.is(c"extMode", c"toward")
        };
        (linear, toward)
    }
}

extern "C" fn dimension_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(options) = InspectorContext::<DimensionOptions>::lookup(context) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let Some((linear, toward)) = ui.edit(|changes| options.enabled(changes.view())) else {
        return;
    };
    ui.enable(c"dir", linear);
    ui.enable(c"extToward", toward);
}

struct DimensionForm {
    fields: InspectorFields,
    draft: json::Owned,
    defaults: json::Owned,
    toggles: Rc<DimensionOptions>,
    direction: f64,
}

impl DimensionForm {
    fn new(lib: PlanRef<'_>, drawing: PlanRef<'_>, dim: PlanRef<'_>) -> Self {
        let mut fields = InspectorFields::default();
        let style = drawing.settings().field(c"dimStyle");
        let mut defaults = dimension_defaults(lib, drawing);
        let mut draft = option_draft(if dim.is_null() { style } else { dim });
        let angular = dim.is(c"kind", c"angular");
        let axis = dim.direction();
        let direction = atan2(axis.y, axis.x);
        if dim.is_null() {
            placement(&mut fields);
        } else {
            let layout = DimensionLayout::new(lib, drawing, dim);
            let measurement = if layout.angular {
                CString::new(format!("{:.3}°", layout.total)).unwrap_or_default()
            } else {
                dimension_value(drawing, layout.style().field(c"fmt"), layout.total)
            };
            draft.edit().set_text(c"_measure", &measurement);
            fields
                .add(
                    wide_str!("General"),
                    c"_measure",
                    wide_str!("Measured total"),
                    READ_FIELD,
                )
                .options(&measurement);
            fields
                .add(
                    wide_str!("General"),
                    c"offset",
                    if angular {
                        wide_str!("Arc radius")
                    } else {
                        wide_str!("Line offset")
                    },
                    DISTANCE,
                )
                .range(0., -1000000., 1000000.);
            fields.add(
                wide_str!("General"),
                c"textOverride",
                wide_str!("Label (<> for value)"),
                LABEL,
            );
            if !angular {
                fields.add(wide_str!("General"),c"kind",wide_str!("Orientation"),CHOICE).options(c"aligned=Aligned|horizontal=Horizontal|vertical=Vertical|linear=Specified angle");
                fields
                    .add(
                        wide_str!("General"),
                        c"dir",
                        wide_str!("Angle in degrees"),
                        DEGREES,
                    )
                    .initial(direction);
                fields
                    .add(
                        wide_str!("General"),
                        c"wallWidths",
                        wide_str!("Show wall widths"),
                        CHECK_BOX,
                    )
                    .initial(1.);
                fields.add(
                    wide_str!("General"),
                    c"running",
                    wide_str!("Running dimensions"),
                    CHECK_BOX,
                );
                fields.add(
                    wide_str!("General"),
                    c"_reset",
                    wide_str!("Reset label positions"),
                    CHECK_BOX,
                );
            }
            fields.add(
                wide_str!("General"),
                c"_unlink",
                wide_str!("Detach from objects"),
                CHECK_BOX,
            );
            if dim.flag(c"auto") {
                defaults.edit().set_text(c"layer", c"dimensions-auto");
            }
        }
        appearance(&mut fields);
        if !dim.is_null() && !angular {
            fields.add(
                wide_str!("Extensions"),
                c"_defaultLengths",
                wide_str!("Reset all extension lengths"),
                CHECK_BOX,
            );
        }
        measurement_format(&mut fields, false);
        measurement_format(&mut fields, true);
        if dim.is_null() {
            locate_fields(&mut fields);
        }
        Self {
            fields,
            draft,
            defaults,
            toggles: Rc::new(DimensionOptions::new(dim, style)),
            direction,
        }
    }

    fn finish(mut self) -> json::Owned {
        let mut edit = self.draft.edit();
        if edit.view().is(c"kind", c"linear") {
            edit.default_number(c"dir", self.direction);
        }
        let unlink = edit.view().flag(c"_unlink");
        let reset = edit.view().flag(c"_reset");
        let lengths = edit.view().flag(c"_defaultLengths");
        for key in [c"_defaultLengths", c"_measure", c"_unlink", c"_reset"] {
            edit.unset(key);
        }
        detach_automatic_dimension(edit.reborrow());
        if unlink {
            edit.unset(c"anchors");
        }
        if lengths || reset {
            let mut exts = edit.field(c"exts");
            for i in 0..exts.view().count() {
                let mut entry = exts.at(i);
                if lengths {
                    entry.unset(c"gap");
                    entry.unset(c"over");
                }
                if reset {
                    let mut seg = entry.field(c"seg");
                    for key in [c"dx", c"dy", c"angle"] {
                        seg.unset(key);
                    }
                }
            }
        }
        self.draft
    }
}

fn style_stamp(drawing: PlanRef<'_>) -> u64 {
    let settings = drawing.settings();
    settings.field(c"dimStyle").stamp(
        settings
            .field(c"unitDisplay")
            .stamp(drawing.field(c"units").stamp(0)),
    )
}

/// An empty row selects the plan defaults. The dialog holds no pointers
/// to either the active dimension or the plan's settings.
unsafe fn dim_inspect(row: Option<DrawingRow>) -> bool {
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let dim = if let Some(row) = row {
        let Some(i) = row.locate(drawing) else {
            return false;
        };
        drawing.field(c"dimensions").at(i)
    } else {
        PlanRef::empty()
    };
    let stamp = style_stamp(drawing);
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut form = DimensionForm::new(lib, drawing, dim);
    let Some(ticket) = InspectorContext::register(form.toggles.clone()) else {
        return true;
    };
    let options = Inspector {
        defaults: form.defaults.as_mut_ptr(),
        context: ticket.token(),
        on_edit: Some(dimension_changed),
        ..Default::default()
    };
    let title: &[u16] = if row.is_some() {
        wide_str!("Dimension Specification")
    } else {
        wide_str!("Dimension Defaults")
    };
    // SAFETY: the detached target, defaults and registration live through
    // all nested inspector messages on this editor thread.
    let accepted = unsafe { form.fields.edit_using(title, &mut form.draft, options) };
    std::mem::drop(ticket);
    if !accepted || !mark.current() {
        return true;
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    if style_stamp(drawing.view()) != stamp {
        return true;
    }
    if let Some(row) = row {
        let Some(i) = row.locate(drawing.view()) else {
            return true;
        };
        if !drawing
            .field(c"dimensions")
            .at(i)
            .replace_contents(form.finish())
        {
            return true;
        }
    } else {
        drawing.field(c"settings").replace(c"dimStyle", form.draft);
    }
    unsafe { changed(true) };
    true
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
        && style_stamp(drawing) == style)
        .then_some(i)
}

/// Neither a chooser nor a property editor may keep a live drawing borrow.
/// Each one can dispatch nested commands that move, delete or replace the row.
unsafe fn dimension_detail(row: DrawingRow, mode: Detail) -> Option<()> {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let original = drawing.field(c"dimensions").at(row.locate(drawing)?);
    let mut draft = original.duplicate()?;
    let style = style_stamp(drawing);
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
    detach_automatic_dimension(draft.edit());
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
    unsafe { dim_inspect(Some(row)) }
}

#[no_mangle]
pub unsafe extern "C" fn dim_edit_command(cmd: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    if cmd == DIM_DEFAULTS {
        return unsafe { dim_inspect(None) };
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

fn snapped_offset(d: PlanRef<'_>, style: PlanRef<'_>, delta: V, enabled: bool, zoom: f64) -> f64 {
    let normal = perp(dimension_axis(d));
    let mut offset = round(d.num(c"offset") + dot(delta, normal));
    if !enabled {
        return offset;
    }
    let start = dot(dimension_point(d, 0), normal);
    let line = start + offset;
    let mut tolerance = 6. / fmax(0.05, zoom);
    let first = style.number(c"firstOffset", 40.);
    let separation = style.number(c"separation", 20.);
    for i in 0..dimension_count(d).min(DIM_MAX_POINTS) {
        let base = dot(dimension_point(d, i), normal);
        let sign = if line < base { -1. } else { 1. };
        for k in 0..4 {
            let target = base + sign * (first + f64::from(k) * separation);
            let miss = (target - line).abs();
            if miss < tolerance {
                offset = round((target - start) * 1000.) / 1000.;
                tolerance = miss;
            }
        }
    }
    offset
}

struct ExtensionPoints {
    low: bool,
    from: V,
    axis: V,
    hits: DimensionHits,
}

impl ExtensionPoints {
    fn collect(
        lib: PlanRef<'_>,
        drawing: PlanRef<'_>,
        faces: FaceView<'_>,
        d: PlanRef<'_>,
        low: bool,
        dest: V,
    ) -> Option<Self> {
        let layout = DimensionLayout::new(lib, drawing, d);
        let [first, .., last] = layout.feet.as_slice() else {
            return None;
        };
        if layout.angular {
            return None;
        }
        let from = if low { first.foot } else { last.foot };
        let axis = layout.u;
        let along = dot(sub(dest, from), axis);
        if (low && along > -1.) || (!low && along < 1.) {
            return None;
        }
        let key = match d.text(c"tool").to_bytes() {
            b"end" | b"p2p" => c"end",
            b"auto-exterior" => c"autoExterior",
            b"auto-room" => c"autoRoom",
            b"centerline" => c"centerline",
            b"interior" => c"interior",
            _ => c"manual",
        };
        let style = dimension_defaults(lib, drawing);
        let hits = locate_dimensions(
            drawing,
            d.text(c"levelId"),
            faces,
            add(from, mul(axis, if low { -0.5 } else { 0.5 })),
            add(from, mul(axis, along)),
            style.view().field(c"locate").field(key),
            style.view().number(c"reach", 24.),
        );
        (!hits.limited).then_some(Self {
            low,
            from,
            axis,
            hits,
        })
    }
    fn apply(self, mut dim: PlanEdit<'_>) -> bool {
        let n = dimension_count(dim.view());
        let mark = dim.view().is(c"tool", c"centerline");
        for hit in self.hits.items {
            let position = dot(sub(hit.p, self.from), self.axis);
            if (self.low && position > -0.001) || (!self.low && position < 0.001) {
                continue;
            }
            let current = dim.view();
            if (0..dimension_count(current))
                .any(|k| dot(sub(hit.p, dimension_point(current, k)), self.axis).abs() < 0.001)
            {
                continue;
            }
            let Some(index) = insert_dimension_point(&mut dim, hit.p, hit.anchor) else {
                break;
            };
            if hit.center && mark {
                dimension_extension(&mut dim, index).set_flag(c"center", true);
            }
        }
        dimension_count(dim.view()) > n
    }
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

/// Resolve snapping and labels while the drawing is read-only. A move
/// contains no references into the drawing, including its target dimension.
enum DimensionMove {
    Extend(ExtensionPoints),
    Length(i32, V),
    Label {
        layout: DimensionLayout,
        handle: i32,
        delta: V,
        dest: V,
        fine: bool,
        zoom: f64,
    },
    Insert(DimensionHit),
    Point {
        index: i32,
        hit: DimensionHit,
        preview: bool,
    },
    Offset(f64),
    Body(V),
}

struct DragInput<'a> {
    lib: PlanRef<'a>,
    drawing: PlanRef<'a>,
    prefs: PlanRef<'a>,
    faces: FaceView<'a>,
    ctrl: bool,
    fine: bool,
    suspend: bool,
    zoom: f64,
}

impl DragInput<'_> {
    fn prepare(
        &self,
        dim: PlanRef<'_>,
        handle: i32,
        delta: V,
        dest: V,
        preview: bool,
    ) -> Option<DimensionMove> {
        let n = dimension_count(dim);
        if dim.is_null() || n > DIM_MAX_POINTS || handle > DIM_ADD_GRIP {
            return None;
        }
        let angular = dim.is(c"kind", c"angular");
        if matches!(handle, DIM_EXTEND_LOW | DIM_EXTEND_HIGH) {
            return Some(DimensionMove::Extend(ExtensionPoints::collect(
                self.lib,
                self.drawing,
                self.faces,
                dim,
                handle == DIM_EXTEND_LOW,
                dest,
            )?));
        }
        if (DIM_GAP_GRIP..DIM_EXTEND_LOW).contains(&handle) {
            return Some(DimensionMove::Length(handle, dest));
        }
        if (DIM_LABEL_GRIP..DIM_GAP_GRIP).contains(&handle) {
            return Some(DimensionMove::Label {
                layout: DimensionLayout::new(self.lib, self.drawing, dim),
                handle,
                delta,
                dest,
                fine: self.fine,
                zoom: self.zoom,
            });
        }
        if handle >= DIM_GRIP || matches!(handle, 1 | 2) {
            let index = match handle {
                1 => 0,
                2 if angular => 1,
                2 => n - 1,
                _ => handle - DIM_GRIP,
            };
            if handle != DIM_ADD_GRIP && !(0..n).contains(&index) {
                return None;
            }
            let hit = if !self.ctrl && !self.suspend && self.prefs.option(c"objectSnaps", true) {
                let radius =
                    clamp(self.prefs.number(c"snapRadius", 12.), 1., 80.) / fmax(self.zoom, 0.02);
                dimension_snap(self.drawing, dim.text(c"levelId"), dest, radius)
            } else {
                DimensionHit::new(dest, None, false)
            };
            return Some(if handle == DIM_ADD_GRIP {
                DimensionMove::Insert(hit)
            } else {
                DimensionMove::Point {
                    index,
                    hit,
                    preview,
                }
            });
        }
        if angular {
            return Some(DimensionMove::Offset(fmax(1., dist(dest, dim.point(c"c")))));
        }
        if self.ctrl {
            return Some(DimensionMove::Body(delta));
        }
        let style = self.drawing.settings().field(c"dimStyle");
        Some(DimensionMove::Offset(snapped_offset(
            dim,
            style,
            delta,
            self.prefs.option(c"dimSeparationSnaps", true),
            self.zoom,
        )))
    }
}

fn move_point(mut dim: PlanEdit<'_>, index: i32, hit: DimensionHit, preview: bool) -> bool {
    let n = dimension_count(dim.view());
    if !(0..n).contains(&index) {
        return false;
    }
    let angular = dim.view().is(c"kind", c"angular");
    let prev = dimension_point(dim.view(), index);
    if !angular && (index == 0 || index == n - 1) {
        fix_dimension_axis(&mut dim);
    }
    let u = dimension_axis(dim.view());
    let movement = sub(hit.p, prev);
    let shift = dot(movement, perp(u));
    let away = shift.abs();
    if !preview
        && !angular
        && hit.anchor.is_none()
        && n > 2
        && away > 6.
        && dot(movement, u).abs() < away * 0.5
    {
        return remove_dimension_position(&mut dim, index);
    }
    set_dimension_position(&mut dim, index, hit.p);
    if index == 0 && !angular {
        dim.set_number(c"offset", dim.view().num(c"offset") - shift);
    }
    set_dimension_option(&mut dim, c"anchors", index, hit.anchor);
    true
}

impl DimensionMove {
    fn apply(self, mut dim: PlanEdit<'_>) -> bool {
        let ok = match self {
            Self::Extend(points) => points.apply(dim.reborrow()),
            Self::Length(handle, dest) => adjust_extension(dim.reborrow(), handle, dest),
            Self::Label {
                layout,
                handle,
                delta,
                dest,
                fine,
                zoom,
            } => adjust_label(dim.reborrow(), &layout, handle, delta, dest, fine, zoom),
            Self::Insert(hit) => insert_dimension_point(&mut dim, hit.p, hit.anchor).is_some(),
            Self::Point {
                index,
                hit,
                preview,
            } => move_point(dim.reborrow(), index, hit, preview),
            Self::Offset(offset) => {
                dim.set_number(c"offset", offset);
                true
            }
            Self::Body(delta) => {
                transform_geometry(
                    dim.reborrow(),
                    Transform {
                        delta,
                        ..Default::default()
                    },
                );
                dim.unset(c"anchors");
                true
            }
        };
        if ok {
            detach_automatic_dimension(dim);
        }
        ok
    }
}

unsafe fn drag_action(
    drawing: PlanRef<'_>,
    dim: PlanRef<'_>,
    handle: i32,
    delta: V,
    dest: V,
    preview: bool,
) -> Option<DimensionMove> {
    let editor = app();
    let input = DragInput {
        lib: unsafe { PlanRef::from_raw(scene_library().data) },
        drawing,
        prefs: unsafe { PlanRef::from_raw(editor.prefs.get()) },
        faces: unsafe { FaceView::from_raw(editor.faces.as_ptr()) },
        ctrl: editor.drag_ctrl.get() || keydown(17),
        fine: editor.drag_shift.get() || keydown(16),
        suspend: keydown(83),
        zoom: tool_zoom(),
    };
    input.prepare(dim, handle, delta, dest, preview)
}

/// # Safety
/// Use with the active editor's drawing. Resolve the candidate by
/// identity, then end the read pass before changing the located row.
pub(crate) unsafe fn move_dimension(identity: *mut Json, handle: i32, delta: V, dest: V) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let rows = drawing.field(c"dimensions");
    let Some(index) = rows.child_index(identity) else {
        return false;
    };
    let Some(action) =
        (unsafe { drag_action(drawing, rows.at(index), handle, delta, dest, false) })
    else {
        return false;
    };
    let mut plan = unsafe { PlanEdit::from_raw(plan()) };
    action.apply(plan.field(c"dimensions").at(index))
}

/// # Safety
/// Resolve the selected dimension on the current editor thread. The
/// returned geometry owns all text and style data needed for drawing.
pub(crate) unsafe fn drag_preview(handle: i32, delta: V, dest: V) -> Option<DimensionLayout> {
    if !on_editor_thread() {
        return None;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let dim = drawing.field(c"dimensions").resolve_child(app().sel.get());
    let mut draft = dim.duplicate()?;
    let action = unsafe { drag_action(drawing, dim, handle, delta, dest, true) }?;
    if !action.apply(draft.edit()) {
        return None;
    }
    Some(DimensionLayout::new(
        unsafe { PlanRef::from_raw(scene_library().data) },
        drawing,
        draft.view(),
    ))
}

/// # Safety
/// Lend an editable dimension or detached preview for this synchronous
/// operation on the editor thread. No drawing data survives the call.
#[no_mangle]
pub unsafe extern "C" fn dim_drag(
    d: *mut Json,
    handle: i32,
    delta: V,
    dest: V,
    preview: bool,
) -> bool {
    if d.is_null() || !on_editor_thread() {
        return false;
    }
    let action = unsafe {
        drag_action(
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(d),
            handle,
            delta,
            dest,
            preview,
        )
    };
    action.is_some_and(|op| op.apply(unsafe { PlanEdit::from_raw(d) }))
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
    fn a_preview_moves_an_extension_without_removing_it_from_the_drawing() {
        let mut dim = linear();
        let mid = insert_dimension_point(&mut dim.edit(), v(5., 4.), None).unwrap();
        let mut draft = dim.view().duplicate().unwrap();
        let action = |preview| DimensionMove::Point {
            index: mid,
            hit: DimensionHit::new(v(5., 14.), None, false),
            preview,
        };
        assert!(action(true).apply(draft.edit()));
        assert_eq!(dimension_count(draft.view()), 3);
        assert_eq!(dimension_point(draft.view(), mid).y, 14.);
        assert_eq!(dimension_point(dim.view(), mid).y, 4.);
        assert!(action(false).apply(dim.edit()));
        assert_eq!(dimension_count(dim.view()), 2);
    }

    #[test]
    fn dragging_a_freed_row_identity_is_ignored() {
        with_test_editor(|| {
            let mut drawing = json::Owned::from_bytes(br#"{"dimensions":[]}"#).unwrap();
            drawing.edit().field(c"dimensions").append_owned(linear());
            let old = drawing
                .view()
                .field(c"dimensions")
                .at(0)
                .as_ptr()
                .cast_mut();
            let editor = app();
            let doc = Document {
                plan: drawing.as_mut_ptr(),
                ..editor.doc.get()
            };
            let _restore = TemporaryCell::new(&editor.doc, doc);
            drawing.edit().field(c"dimensions").remove(0);
            // SAFETY: only the live plan is borrowed. The removed pointer
            // is an opaque lookup key and must not be read.
            assert!(!unsafe { move_dimension(old, DIM_GRIP, v(1., 2.), v(1., 2.)) });
        });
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
