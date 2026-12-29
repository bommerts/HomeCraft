//! What assemblies produce: text fields, schedule rows and quantities.
use super::model::*;
use crate::*;
use std::ffi::{CStr, CString};

// Values

/// Total nominal R of the layers with a known value, and how many have none.
pub(crate) fn nominal_total(layers: PlanRef<'_>) -> (f64, usize) {
    layers.children().fold((0., 0), |(sum, missing), layer| {
        match insulation::nominal_r(layer) {
            Some(r) => (sum + r, missing),
            None => (sum, missing + 1),
        }
    })
}

/// R for imperial plans and RSI for metric ones, always with its unit.
pub(super) fn r_text(plan: PlanRef<'_>, r: f64) -> String {
    let (label, value, places) = if plan_units(plan) >= MM {
        ("RSI ", r / insulation::R_PER_RSI, 2)
    } else {
        ("R-", r, 1)
    };
    let text = format!("{value:.places$}");
    format!("{label}{}", text.trim_end_matches('0').trim_end_matches('.'))
}

pub(super) fn total_text(plan: PlanRef<'_>, layers: PlanRef<'_>) -> String {
    let (r, missing) = nominal_total(layers);
    if missing as i32 == layers.count() {
        String::new()
    } else {
        r_text(plan, r)
    }
}

/// Says when the total R leaves something out.
pub(super) fn missing_note(layers: PlanRef<'_>) -> String {
    match nominal_total(layers).1 {
        0 => String::new(),
        n if n as i32 == layers.count() => "No layer has an R-value".into(),
        n => format!("R total leaves out {} without an R-value", plural(n, "layer")),
    }
}

pub(super) fn framing_text(plan: PlanRef<'_>, layer: PlanRef<'_>) -> String {
    if !layer.is(c"role", c"framing") {
        return String::new();
    }
    let size = match layer.text(c"stud").to_bytes() {
        b"truss" => "Truss".into(),
        _ => string(layer.text(c"stud")),
    };
    format!("{size} @ {}", plan_length_text(plan, layer.number(c"spacing", 16.)))
}

pub(super) const FIELDS: [(&str, &str); 7] = [
    ("mark", "Mark"),
    ("name", "Name"),
    ("description", "Description"),
    ("thickness", "Thickness"),
    ("r", "Nominal R"),
    ("layers", "All layers"),
    ("type", "Type"),
];
pub(super) const LAYER_FIELDS: [(&str, &str); 5] = [
    ("name", "Name"),
    ("thickness", "Thickness"),
    ("spacing", "Spacing"),
    ("r", "Nominal R"),
    ("note", "Note"),
];

/// Layer names, one to a line and numbered from the outside or top.
fn layer_lines(layers: PlanRef<'_>) -> String {
    let lines: Vec<_> = layers
        .children()
        .enumerate()
        .map(|(i, l)| format!("{}. {}", i + 1, string(l.text(c"name"))))
        .collect();
    lines.join("\n")
}

pub(super) fn assembly_field(
    plan: PlanRef<'_>,
    types: PlanRef<'_>,
    row: PlanRef<'_>,
    field: &str,
) -> Option<String> {
    let layers = assembly_layers(types, row);
    Some(match field {
        "mark" | "description" => string(row.text(&c_text(field))),
        "name" => string(assembly_name(types, row)),
        "type" => AssemblyKind::of(row)?.label().into(),
        "thickness" => plan_length_text(plan, thickness(layers)).into_owned(),
        "r" => total_text(plan, layers),
        "layers" => layer_lines(layers),
        _ => return None,
    })
}

pub(super) fn layer_field(plan: PlanRef<'_>, layer: PlanRef<'_>, field: &str) -> Option<String> {
    Some(match field {
        "name" | "note" => string(layer.text(&c_text(field))),
        "thickness" => plan_length_text(plan, layer.num(c"thickness")).into_owned(),
        "spacing" => framing_text(plan, layer),
        "r" => insulation::nominal_r(layer).map_or_else(String::new, |r| r_text(plan, r)),
        _ => return None,
    })
}

/// Text for `%assembly.ID.field%`, `%assembly.ID.LAYER.field%` and
/// `%schedule.CODE%`. IDs and codes do not change when marks do. None leaves
/// the macro as it was typed.
pub(crate) fn token_text(plan: PlanRef<'_>, name: &[u8]) -> Option<String> {
    let name = std::str::from_utf8(name).ok()?;
    let rows = plan.field(STORE);
    let types = plan.field(c"wallTypes");
    if let Some(code) = name.strip_prefix("schedule.") {
        return coded_text(rows, types, code);
    }
    let mut parts = name.strip_prefix("assembly.")?.split('.');
    let id = parts.next()?;
    let row = rows.find_id(&c_text(id));
    if row.is_null() {
        // Only an ID this app made can mean a deleted assembly.
        return (id.starts_with('a') && id.matches('_').count() == 2)
            .then(|| "[missing assembly]".into());
    }
    match (parts.next(), parts.next(), parts.next()) {
        (None, ..) => assembly_field(plan, types, row, "mark"),
        (Some(field), None, _) if FIELDS.iter().any(|(key, _)| *key == field) => {
            assembly_field(plan, types, row, field)
        }
        (Some(layer), field, None) => {
            let layer = assembly_layers(types, row).find_id(&c_text(layer));
            if layer.is_null() {
                return Some("[missing layer]".into());
            }
            layer_field(plan, layer, field.unwrap_or("name"))
        }
        _ => None,
    }
}

/// The note, or else the name, of the item with this reference code.
fn coded_text(rows: PlanRef<'_>, types: PlanRef<'_>, code: &str) -> Option<String> {
    let first = |a: &CStr, b: &CStr| string(if a.is_empty() { b } else { a });
    let same = |row: PlanRef<'_>| {
        let own = row.text(c"code").to_bytes();
        !own.is_empty() && own.eq_ignore_ascii_case(code.as_bytes())
    };
    for row in rows.children() {
        if same(row) {
            return Some(first(row.text(c"description"), assembly_name(types, row)));
        }
        if let Some(layer) = assembly_layers(types, row).children().find(|l| same(*l)) {
            return Some(first(layer.text(c"note"), layer.text(c"name")));
        }
    }
    None
}

// Schedules

pub(super) const SCHEDULE: &CStr = c"assembly-schedule";

/// The schedule of all assemblies, and one for each kind.
fn schedules() -> [(&'static CStr, &'static CStr, Option<AssemblyKind>); 4] {
    [
        (SCHEDULE, c"Assembly Schedule", None),
        (c"wall-assembly-schedule", c"Wall Assembly Schedule", Some(AssemblyKind::Wall)),
        (c"floor-assembly-schedule", c"Floor Assembly Schedule", Some(AssemblyKind::Floor)),
        (c"roof-assembly-schedule", c"Roof Assembly Schedule", Some(AssemblyKind::Roof)),
    ]
}

/// Whether a schedule lists assemblies, whose layers follow their heading.
pub(crate) fn is_schedule(id: &CStr) -> bool {
    schedules().iter().any(|(key, ..)| *key == id)
}

/// A schedule of one kind. The schedule of all assemblies has the same rows.
pub(crate) fn part_schedule(id: &CStr) -> bool {
    id != SCHEDULE && is_schedule(id)
}

/// Add the assembly schedules to the end of a list of schedule definitions.
pub(crate) fn add_definitions(mut list: PlanEdit<'_>) {
    for (id, title, _) in schedules() {
        if !list.view().find_id(id).is_null() {
            continue;
        }
        let mut row = list.append_object();
        row.set_text(c"id", id);
        row.set_text(c"title", title);
        for (group, columns) in [
            (
                c"columns",
                &[
                    (c"mark", c"Mark", c"center"),
                    (c"type", c"Type", c"left"),
                    (c"name", c"Assembly / Layers", c"left"),
                    (c"thickness", c"Thickness", c"right"),
                    (c"spacing", c"Framing", c"center"),
                    (c"r", c"Nominal R", c"right"),
                    (c"notes", c"Notes", c"left"),
                ][..],
            ),
            (
                c"extraColumns",
                &[
                    (c"material", c"Material", c"left"),
                    (c"code", c"Reference", c"center"),
                ][..],
            ),
        ] {
            let mut target = row.ensure_array(group);
            for (key, label, align) in columns {
                let mut column = target.append_object();
                column.set_text(c"key", key);
                column.set_text(c"label", label);
                column.set_text(c"align", align);
            }
        }
    }
}

/// Rows for one assembly schedule, or None for any other schedule. Each
/// assembly has a heading row, then one row for each layer. Only the heading
/// has a mark.
pub(crate) fn schedule_rows(
    library: PlanRef<'_>,
    plan: PlanRef<'_>,
    key: &CStr,
) -> Option<json::Owned> {
    let (_, _, only) = schedules().into_iter().find(|(id, ..)| *id == key)?;
    let types = plan.field(c"wallTypes");
    let mut out = json::Owned::empty_array();
    let mut list = out.edit();
    for assembly in plan.field(STORE).children() {
        let kind = AssemblyKind::of(assembly);
        if only.is_some() && kind != only {
            continue;
        }
        let layers = assembly_layers(types, assembly);
        let mut put = |cells: &[(&CStr, String)]| {
            let mut row = list.append_object();
            for (key, value) in cells {
                row.set_text(key, &c_text(value));
            }
            row.set_text(c"_id", assembly.id());
        };
        let own = |field| assembly_field(plan, types, assembly, field).unwrap_or_default();
        let mut notes = own("description");
        let missing = missing_note(layers);
        if !missing.is_empty() {
            notes += if notes.is_empty() { "" } else { ". " };
            notes += &missing;
        }
        put(&[
            (c"mark", own("mark")),
            (c"type", own("type")),
            (c"name", own("name")),
            (c"thickness", own("thickness")),
            (c"spacing", String::new()),
            (c"r", own("r")),
            (c"notes", notes),
            (c"code", string(assembly.text(c"code"))),
            (c"material", String::new()),
        ]);
        for (i, layer) in layers.children().enumerate() {
            let own = |field| layer_field(plan, layer, field).unwrap_or_default();
            let id = layer.text(c"material");
            let material = material_named(library, plan, id).text(c"name");
            put(&[
                (c"type", String::new()),
                (c"name", format!("{}. {}", i + 1, own("name"))),
                (c"thickness", own("thickness")),
                (c"spacing", own("spacing")),
                (c"r", own("r")),
                (c"notes", own("note")),
                (c"code", string(layer.text(c"code"))),
                (c"material", string(if material.is_empty() { id } else { material })),
            ]);
        }
    }
    Some(out)
}

// Quantities

/// Why the takeoff already has this layer, so it is never counted twice.
pub(super) fn counted_by(kind: AssemblyKind, layer: PlanRef<'_>) -> Option<&'static str> {
    let material = layer.text(c"material").to_bytes();
    let name = string(layer.text(c"name")).to_lowercase();
    match layer.text(c"role").to_bytes() {
        b"air" => return Some("An air gap has no material to count."),
        b"framing" if !layer.flag(c"insulation") => {
            return Some("The framing takeoff already counts this framing.")
        }
        b"framing" => return None,
        _ => {}
    }
    match kind {
        AssemblyKind::Wall => None,
        AssemblyKind::Floor if layer.is(c"role", c"cladding") => {
            Some("The room takeoff already counts floor finishes.")
        }
        AssemblyKind::Roof if layer.is(c"role", c"cladding") => {
            Some("The roof takeoff already counts the roofing.")
        }
        _ if material == b"drywall" => Some("The room takeoff already counts ceiling drywall."),
        AssemblyKind::Roof if ["underlayment", "felt"].iter().any(|w| name.contains(w)) => {
            Some("The roof takeoff already counts the underlayment.")
        }
        _ => None,
    }
}

fn has_price(layer: PlanRef<'_>) -> bool {
    !layer.text(c"costCode").is_empty() || layer.num(c"unitCost") > 0.
}

/// Measured on a flat ceiling instead of up the roof slope.
fn flat(layer: PlanRef<'_>) -> bool {
    layer.is(ROOF_AREA, c"flat")
}

/// Flat area under the roof planes of a level, for each unit up the slope.
fn flat_share(plan: PlanRef<'_>, level: &CStr) -> f64 {
    let planes = plan.field(c"roofPlanes").children();
    let (level_area, sloped) = planes
        .filter(|p| p.is(c"levelId", level))
        .fold((0., 0.), |(level_area, sloped), p| {
            let area = plane_footprint_area(p);
            (level_area + area, sloped + area * hypot(1., p.num(c"pitch") / 12.))
        });
    if sloped > 0. { level_area / sloped } else { 1. }
}

/// Sheets of wood. An I-joist with an OSB web is still framing.
fn deck(layer: PlanRef<'_>) -> bool {
    !layer.is(c"role", c"framing") && matches!(layer.text(c"material").to_bytes(), b"osb" | b"plywood")
}

/// One layer as a takeoff row of its own.
pub(crate) struct Part {
    code: CString,
    description: CString,
    category: &'static CStr,
    price: f64,
    link: CString,
    pub(crate) sheets: bool,
    /// The layer has its own price, so it replaces the usual wall row.
    pub(crate) priced: bool,
}

impl Part {
    fn new(kind: AssemblyKind, assembly: PlanRef<'_>, layer: PlanRef<'_>) -> Option<Self> {
        if counted_by(kind, layer).is_some() {
            return None;
        }
        let framed = layer.is(c"role", c"framing");
        let insulation = layer.flag(c"insulation")
            || layer.is(c"material", c"insulation")
            || layer.is(c"material", c"rigid-foam");
        let category = if insulation {
            c"Insulation"
        } else if deck(layer) {
            [c"Siding", c"Subfloor", c"Roofing"][kind as usize]
        } else if layer.is(c"material", c"drywall") {
            c"Wallboard"
        } else if layer.is(c"role", c"cladding") {
            c"Siding"
        } else {
            c"General"
        };
        let unit = layer.text(c"costUnit");
        Some(Self {
            code: bounded_label(&[c"assembly-", assembly.id(), c"-", layer.id()], 255),
            description: bounded_label(
                &[
                    layer.text(c"name"),
                    if framed { c", cavity insulation" } else { c"" },
                    c", ",
                    assembly.text(c"mark"),
                ],
                700,
            ),
            category,
            price: layer.num(c"unitCost"),
            link: layer.text(c"costCode").to_owned(),
            sheets: unit == c"ea" || (unit.is_empty() && deck(layer) && !insulation),
            priced: has_price(layer),
        })
    }

    pub(crate) fn unit(&self) -> &'static CStr {
        if self.sheets { c"ea" } else { c"sf" }
    }

    pub(crate) fn add<'a>(&self, rows: &'a mut PlanEdit<'_>, q: f64) -> Option<PlanEdit<'a>> {
        let mut row = add_quantity(rows, self.category, &self.code, &self.description, self.unit(), q)?;
        if self.price > 0. {
            row.set_number(c"unitCost", self.price);
        }
        if !self.link.is_empty() {
            row.set_text(c"priceCode", &self.link);
        }
        Some(row)
    }
}

/// The takeoff row for one layer of a wall type that an assembly describes.
pub(crate) fn wall_part(plan: PlanRef<'_>, kind: PlanRef<'_>, layer: PlanRef<'_>) -> Option<Part> {
    let assembly = type_assembly(plan, kind.id());
    if assembly.is_null() {
        return None;
    }
    Part::new(AssemblyKind::Wall, assembly, layer)
}

/// The price book entry a takeoff row names, if its unit is the same.
pub(crate) fn price_link<'a>(book: PlanRef<'a>, row: PlanRef<'_>) -> PlanRef<'a> {
    let code = row.text(c"priceCode");
    if code.is_empty() {
        return PlanRef::empty();
    }
    let entry = if book.kind() == ARRAY {
        book.children()
            .find(|e| e.is(c"code", code) && e.is(c"unit", row.text(c"unit")))
            .unwrap_or_else(PlanRef::empty)
    } else {
        book.field(code)
    };
    let unit = entry.text(c"unit");
    let usable = entry.has(c"unitCost") && (unit.is_empty() || unit == row.text(c"unit"));
    if usable { entry } else { PlanRef::empty() }
}

/// Count the layers of linked floors and roofs over the areas the framing
/// takeoff measured. Each result says whether a level's usual subfloor and
/// roof sheathing were replaced by a layer.
pub(crate) fn add_structure(
    rows: &mut PlanEdit<'_>,
    plan: PlanRef<'_>,
    only: Option<&CStr>,
    areas: &[HouseFramePart0],
) -> Vec<[bool; 2]> {
    let mut out = vec![[false; 2]; areas.len()];
    let list = plan.field(STORE);
    if list.count() == 0 {
        return out;
    }
    for ((level, area), replaced) in plan.field(c"levels").children().zip(areas).zip(&mut out) {
        if only.is_some_and(|id| id != level.id()) {
            continue;
        }
        for (roof, area) in [(false, area.subfloor / 144.), (true, area.sheathing / 144.)] {
            let assembly = linked(list, level, roof);
            if area <= 1. || assembly.is_null() {
                continue;
            }
            let kind = if roof { AssemblyKind::Roof } else { AssemblyKind::Floor };
            for layer in assembly.field(c"layers").children() {
                let Some(part) = Part::new(kind, assembly, layer) else {
                    continue;
                };
                let level_flat = roof && flat(layer);
                let area = if level_flat { area * flat_share(plan, level.id()) } else { area };
                replaced[usize::from(roof)] |= deck(layer) && !level_flat;
                let waste = if roof { 1.1 } else { 1.08 };
                let qty = if part.sheets {
                    (area * waste / 32. - 1e-8).ceil()
                } else {
                    area.round()
                };
                if let Some(mut row) = part.add(rows, qty) {
                    let total = row.view().num(c"_area") + area;
                    row.set_number(c"_area", total);
                    let basis = match (roof, level_flat) {
                        (true, true) => "sf measured flat, with overhangs",
                        (true, false) => "sf of roof surface",
                        _ => "sf of floor",
                    };
                    let extra = if !part.sheets {
                        ""
                    } else if roof {
                        ", +10% waste"
                    } else {
                        ", +8% waste"
                    };
                    row.set_text(c"notes", &c_text(&format!("{total:.0} {basis}{extra}")));
                }
            }
        }
    }
    let rows = rows;
    for i in 0..rows.view().count() {
        rows.at(i).unset(c"_area");
    }
    out
}
