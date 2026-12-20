use crate::*;
use std::ffi::CStr;
/// # Safety
/// All graph nodes and the active plan must be live and readable. A
/// non-null output buffer must have room for two room indices.
#[no_mangle]
pub unsafe extern "C" fn opening_rooms(
    f: *mut Faces,
    w: *mut Json,
    o: *mut Json,
    sides: *mut i32,
) -> bool {
    let position = read_opening_sides(scene_library(), plan(), f, w, o);
    let exterior = position.exterior_for(PlanRef::from_raw(o));
    if !sides.is_null() {
        sides.cast::<[i32; 2]>().write(position.rooms)
    }
    exterior
}

fn casing_length(o: PlanRef<'_>, r: PlanRef<'_>, trim: f64, bottom: bool) -> f64 {
    let width: f64 = o.num(c"width") + trim * 2.0f64;
    let h: f64 = o.num(c"height");
    let rise: f64 = r.num(c"rise");
    let base: f64 = if (bottom as i32) != 0 { width } else { 0.0f64 };
    if rise <= 0.0f64 || width <= 0.0f64 {
        return base + 2.0f64 * (h + trim) + width;
    }
    let half: f64 = width * 0.5f64;
    let z: f64 = rise + trim;
    let mut total: f64 = 0.0f64;
    let circular: bool =
        (r.is(c"arch", c"round") as i32) != 0 || (r.is(c"arch", c"segment") as i32) != 0;
    let gothic: bool = (r.is(c"arch", c"gothic") as i32) != 0 && z > half;
    let mut last: V = v(0.0f64, 0.0f64);
    {
        let mut i: i32 = 0;
        while i <= 16 {
            {
                let t: f64 = (i as f64) / 16.0f64;
                let mut a: V = V::default();
                if circular {
                    let radius: f64 = (half * half + z * z) / (2.0f64 * z);
                    let cy: f64 = z - radius;
                    let angle: f64 =
                        3.141592653589793f64 / 2.0f64 + (1.0f64 - t) * atan2(half, -cy);
                    a = v(radius * cos(angle), cy + radius * sin(angle));
                } else if gothic {
                    let cx: f64 = (z * z - half * half) / width;
                    let angle: f64 =
                        3.141592653589793f64 + (atan2(z, -cx) - 3.141592653589793f64) * t;
                    a = v(cx + (cx + half) * cos(angle), (cx + half) * sin(angle));
                } else if (r.is(c"arch", c"tudor") as i32) != 0
                    || (r.is(c"arch", c"gothic") as i32) != 0
                {
                    a = v((-half) * (1.0f64 - t * t), z * t);
                } else {
                    a = v(
                        (-half) * cos(3.141592653589793f64 * t * 0.5f64),
                        z * sin(3.141592653589793f64 * t * 0.5f64),
                    );
                }
                if i != 0 {
                    total += dist(a, last);
                }
                last = a;
            }
            i += 1;
        }
    }
    return base + 2.0f64 * ((h - rise) + total);
}

fn opening_hardware(rows: &mut PlanEdit<'_>, spec: PlanRef<'_>, exterior: bool, privacy: bool) {
    let pair = spec.flag(c"pair");
    let family = spec.text(c"family");
    if matches!(family.to_bytes(), b"double" | b"hinged" | b"entry") {
        let (code, label, price) = if exterior {
            (c"dwl-hw-entry", c"Entry handleset with deadbolt", 185.)
        } else if privacy {
            (c"dwl-hw-privacy", c"Privacy lever set", 38.)
        } else {
            (c"dwl-hw-passage", c"Passage lever set", 32.)
        };
        priced_quantity(rows, c"Doors", code, label, c"ea", 1., price);
        if pair {
            priced_quantity(
                rows,
                c"Doors",
                c"dwl-hw-dummy",
                c"Dummy lever and flush bolts",
                c"ea",
                1.,
                45.,
            );
        }
        priced_quantity(
            rows,
            c"Doors",
            c"dwl-hw-hinge",
            c"3-1/2 in butt hinge",
            c"ea",
            if pair { 6. } else { 3. },
            6.,
        );
        return;
    }
    let (code, label, price) = match family.to_bytes() {
        b"pocket" => (c"dwl-hw-pocket", c"Pocket door frame kit and pulls", 120.),
        b"bifold" => (c"dwl-hw-bifold", c"Bifold track and pivot hardware", 28.),
        b"barn" => (c"dwl-hw-barn", c"Barn door track kit", 165.),
        b"bypass" => (c"dwl-hw-bypass", c"Bypass track and pulls", 45.),
        b"sliding" => (c"dwl-hw-patio", c"Patio door handle set", 60.),
        b"garage" => (c"dwl-hw-opener", c"Garage door opener", 320.),
        b"shower" => (c"dwl-hw-shower", c"Shower door hinges and pull", 95.),
        _ => return,
    };
    let qty = if (family == c"pocket" && pair) || spec.num(c"bifoldPanels") == 4. {
        2.
    } else {
        1.
    };
    priced_quantity(rows, c"Doors", code, label, c"ea", qty, price);
}

fn opening_trim(
    rows: &mut PlanEdit<'_>,
    item: PlanRef<'_>,
    spec: PlanRef<'_>,
    window: bool,
    exterior: bool,
) {
    let width = item.num(c"width");
    let family = spec.text(c"family");
    let casing = spec.field(c"casing");
    let trim = spec.text(c"sillTrim").to_bytes();
    let stool = window && matches!(trim, b"auto" | b"stool-apron" | b"both");
    let outside = exterior && matches!(trim, b"auto" | b"exterior" | b"both");
    let mut inner = 0.;
    for outer in [false, true] {
        let (enabled, style, size, category, prefix, label) = if outer {
            if !exterior {
                continue;
            }
            (
                c"exterior",
                c"extStyle",
                c"extWidth",
                c"Exterior Trim",
                c"dwl-casing-ext-",
                c"Exterior casing, ",
            )
        } else {
            if family == c"shower" {
                continue;
            }
            (
                c"interior",
                c"style",
                c"width",
                c"Interior Trim",
                c"dwl-casing-int-",
                c"Interior casing, ",
            )
        };
        let style = casing.text(style);
        if !casing.option(enabled, true) || style == c"none" {
            continue;
        }
        let size = casing.number(size, if style == c"brickmould" { 2. } else { 3.5 });
        if !outer {
            inner = size;
        }
        let sides = if outer || exterior { 1. } else { 2. };
        let lf = casing_length(item, spec, size, window && !stool) * sides / 12.;
        let size = six_digits(size);
        let code = bounded_label(&[prefix, style, c"-", &size], 255);
        let name = bounded_label(&[label, style, c" ", &size, c" in"], 383);
        let price = match (outer, style.to_bytes()) {
            (true, b"brickmould") => 2.4,
            (true, _) => 3.1,
            (false, b"craftsman") => 4.2,
            (false, b"colonial") => 2.6,
            (false, _) => 2.1,
        };
        priced_quantity(
            rows,
            category,
            &code,
            &name,
            c"lf",
            (lf * 10.).round() / 10.,
            price,
        );
    }
    let feet = |length: f64| (length / 1.2).round() / 10.;
    if stool {
        priced_quantity(
            rows,
            c"Interior Trim",
            c"dwl-stool",
            c"Window stool",
            c"lf",
            feet(width + 2. * inner + 1.5),
            4.5,
        );
        priced_quantity(
            rows,
            c"Interior Trim",
            c"dwl-apron",
            c"Window apron",
            c"lf",
            feet(width + 2. * inner),
            2.2,
        );
    }
    if window && outside {
        priced_quantity(
            rows,
            c"Exterior Trim",
            c"dwl-ext-sill",
            c"Exterior window sill",
            c"lf",
            feet(width + 2. * casing.num(c"extWidth") + 2.),
            6.5,
        );
    }
    if item.is(c"kind", c"door") && outside && family != c"garage" {
        let code = bounded_label(&[c"dwl-threshold-", &rounded_inches(width)], 255);
        priced_quantity(rows, c"Exterior Trim", &code, c"Threshold", c"ea", 1., 38.);
    }
    if family == c"pass-through" {
        priced_quantity(
            rows,
            c"Interior Trim",
            c"dwl-shelf",
            c"Pass-through shelf",
            c"lf",
            feet(width + 2. * casing.num(c"width") + 3.),
            9.,
        );
    }
    if matches!(family.to_bytes(), b"bay" | b"box" | b"bow") {
        priced_quantity(
            rows,
            c"Interior Trim",
            c"dwl-seat",
            c"Window seat board",
            c"lf",
            feet(width + 3.),
            14.,
        );
    }
}

fn rounded_inches(x: f64) -> std::ffi::CString {
    std::ffi::CString::new(format!("{:.0}", x.round())).expect("decimal opening width")
}

/// Price one opening, keeping both the current lookup key and the
/// original key used by older saved cost overrides.
fn opening_part(
    rows: &mut PlanEdit<'_>,
    library: PlanRef<'_>,
    settings: PlanRef<'_>,
    item: PlanRef<'_>,
    exterior: bool,
    privacy: bool,
) {
    let style = catalog_definition(library, item);
    let details = resolved_opening(settings, style, item);
    let spec = details.view();
    let defaults = style.field(c"defaults");
    let family = spec.text(c"family");
    let arch = if spec.num(c"rise") > 0. {
        spec.text(c"arch")
    } else {
        c""
    };
    let window = item.is(c"kind", c"window") && family != c"niche";
    let jamb = matches!(family.to_bytes(), b"cased" | b"wrapped" | b"pass-through");
    let width = item.num(c"width");
    let height = item.num(c"height");
    let area = (defaults.num(c"width") * defaults.num(c"height")).max(1.);
    let factor = clamp(width * height / area, 0.6, 2.5);
    let pair = if spec.flag(c"pair") && family == c"hinged" {
        1.9
    } else {
        1.
    };
    let cost = style.num(c"cost")
        * if jamb {
            1.
        } else {
            (0.55 + 0.45 * factor) * pair
        };
    let w = rounded_inches(width);
    let h = rounded_inches(height);
    let code = if jamb {
        bounded_label(&[c"dwl-jamb-", family, c"-", &w, c"x", &h], 255)
    } else {
        let dash = if arch.is_empty() { c"" } else { c"-" };
        bounded_label(&[c"dwl-", style.id(), c"-", &w, c"x", &h, dash, arch], 255)
    };
    let (width, height) = (four_digits(width), four_digits(height));
    let label = bounded_label(
        &[
            style.text(c"label"),
            if jamb { c" jamb set " } else { c" " },
            &width,
            c" x ",
            &height,
            c" in",
        ],
        383,
    );
    let category = if window {
        c"Windows"
    } else if item.is(c"kind", c"door") {
        c"Doors"
    } else {
        c"Interior Trim"
    };
    if let Some(mut row) = priced_quantity(rows, category, &code, &label, c"ea", 1., cost.round()) {
        let kind = if window {
            c"window/"
        } else if exterior {
            c"door-exterior/"
        } else {
            c"door-interior/"
        };
        let key = match item.text(c"style") {
            s if s.is_empty() => c"standard",
            s => s,
        };
        let legacy = bounded_label(&[kind, key, c"/", &width, c"x", &height], 255);
        reference_item(&mut row, item);
        row.set_text(c"legacyCode", &legacy);
    }
    opening_hardware(rows, spec, exterior, privacy);
    opening_trim(rows, item, spec, window, exterior);
}

pub(crate) fn opening_bill<'a>(
    mut rows: PlanEdit<'_>,
    library: PlanRef<'a>,
    active: PlanRef<'a>,
    graph: FaceView<'_>,
    wall: PlanRef<'_>,
    item: PlanRef<'_>,
    tag: impl Fn(i32) -> PlanRef<'a>,
) {
    let profiles = RoomProfiles::new(library, library, active);
    let mut add_part = |opening: PlanRef<'_>| {
        let position = opening_facing(graph, wall, opening, |i| profiles.kind(tag(i as i32)));
        let privacy = position
            .rooms
            .iter()
            .any(|&i| i >= 0 && matches!(tag(i).text(c"type").to_bytes(), b"bath" | b"bedroom"));
        opening_part(
            &mut rows,
            library,
            active.settings(),
            opening,
            position.exterior_for(opening),
            privacy,
        );
    };
    if let Some(parts) = joined_openings(item) {
        for part in parts.view().children() {
            add_part(part);
        }
    } else {
        add_part(item);
    }
}

/// # Safety
/// The active catalog, plan, wall, opening and graph, including any
/// linked tags, must stay readable. The report is a separate editable
/// tree. The drawing and graph may be different for a native preview.
#[no_mangle]
pub unsafe extern "C" fn opening_costs(rows: *mut Json, w: *mut Json, o: *mut Json, f: *mut Faces) {
    // SAFETY: these views last only for this synchronous estimate.
    let (rows, library, active, graph, wall, opening) = unsafe {
        (
            PlanEdit::from_raw(rows),
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            FaceView::from_raw(f),
            PlanRef::from_raw(w),
            PlanRef::from_raw(o),
        )
    };
    opening_bill(rows, library, active, graph, wall, opening, |i| {
        graph.room(i).map_or(PlanRef::empty(), |room| {
            // SAFETY: a native room tag is borrowed with its graph.
            unsafe { PlanRef::from_raw(room.tag) }
        })
    });
}

#[derive(Clone, Copy)]
struct Outlet {
    pos: V3,
    level: Option<i32>,
    group: usize,
    placed: bool,
}

fn terminal(lib: PlanRef<'_>, level: PlanRef<'_>, item: PlanRef<'_>) -> V3 {
    let point = connection_anchor(lib, item);
    V3 {
        x: point.x,
        y: point.y,
        z: level.num(c"elevation") + item.num(c"elevation") + item.num(c"height") * 0.5,
    }
}

fn panel_point(lib: PlanRef<'_>, plan: PlanRef<'_>) -> V3 {
    for item in plan.field(c"objects").children() {
        if item.is(c"catalogId", c"el-panel") {
            let floor = plan.field(c"levels").find_id(item.text(c"levelId"));
            return terminal(lib, floor, item);
        }
    }
    let floor = first_site_floor(plan);
    let mut bounds = Bounds::default();
    for wall in plan
        .field(c"walls")
        .children()
        .filter(|w| w.is(c"levelId", floor.id()))
    {
        for key in [c"a", c"b"] {
            crate::geometry::grow(&mut bounds, wall.point(key));
        }
    }
    if bounds.valid {
        V3 {
            x: bounds.lo.x,
            y: bounds.lo.y,
            z: floor.num(c"elevation") + 48.,
        }
    } else {
        V3::default()
    }
}

fn cable_run(a: V3, b: V3) -> f64 {
    (a.x - b.x).abs() + (a.y - b.y).abs() + (a.z - b.z).abs() + 24.
}

/// Connect the nearest remaining outlets on the same floor and circuit.
/// The home run to the first outlet is counted separately.
fn cable_chain(panel: V3, points: &mut [Outlet]) -> f64 {
    let mut sum = 0.;
    for i in 0..points.len() {
        if points[i].placed {
            continue;
        }
        let reference = points[i];
        let mut last = panel;
        let mut first = true;
        loop {
            let mut best = f64::INFINITY;
            let mut next = None;
            for outlet in &mut points[i..] {
                if outlet.placed
                    || outlet.level != reference.level
                    || outlet.group != reference.group
                {
                    continue;
                }
                let distance = hypot(outlet.pos.x - last.x, outlet.pos.y - last.y);
                if distance < best {
                    best = distance;
                    next = Some(outlet);
                }
            }
            let Some(next) = next else { break };
            next.placed = true;
            if !first {
                sum += cable_run(last, next.pos);
            }
            last = next.pos;
            first = false;
        }
    }
    sum * 1.2
}

fn connection_cable(lib: PlanRef<'_>, plan: PlanRef<'_>, level: Option<&CStr>, total: &mut f64) {
    let wires = plan.field(c"wires");
    if wires.count() == 0 {
        return;
    }
    for floor in plan
        .field(c"levels")
        .children()
        .filter(|l| level.is_none_or(|id| l.id() == id))
    {
        let mut rooms = None;
        for wire in wires
            .children()
            .filter(|wire| wire.is(c"levelId", floor.id()))
        {
            let pair = wire_endpoints(plan, wire);
            let Some(shape) = WireShape::between(lib, plan, wire, pair) else {
                continue;
            };
            let faces = rooms.get_or_insert_with(|| DetectedFaces::new(plan, floor.id()));
            let mut length = shape.length();
            for item in pair {
                let height = floor.num(c"height");
                let h = faces
                    .room_at(item.xy())
                    .map_or(height, |i| detected_ceiling(plan, faces, i as i32, height));
                length += fmax(0., h - item.num(c"elevation") - item.num(c"height") * 0.5);
            }
            *total += length * 1.2;
        }
    }
}

fn electrical_cost_rows(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: Option<&CStr>,
    mut report: PlanEdit<'_>,
    brick: f64,
    pipe: f64,
) {
    let mut rows = report.field(c"rows");
    for (code, name, length, rate) in [
        (
            c"chimney-masonry",
            c"Masonry chimney with crown and flue liner",
            brick,
            260.,
        ),
        (c"chimney-pipe", c"Stovepipe / class-A chimney", pipe, 85.),
    ] {
        if let Some(mut row) = add_quantity(
            &mut rows,
            c"Fireplaces",
            code,
            name,
            c"lf",
            round(length * 10.) / 10.,
        ) {
            row.set_number(c"unitCost", rate);
        }
    }

    const LIGHT: usize = 0;
    const GENERAL: usize = 1;
    const COUNTER: usize = 2;
    const RANGE: usize = 3;
    const DRYER: usize = 4;
    let mut group = [0usize; 5];
    let mut boxes = [0usize; 4];
    let mut additional = 0usize;
    let mut center = [V3::default(); 3];
    let panel = panel_point(lib, plan);
    let mut cable = [0.; 4];
    let mut points = Vec::new();
    let mut limited = false;
    let labels = labels_for_switches(lib, plan, level);
    let levels = plan.field(c"levels");
    for item in plan.field(c"objects").children() {
        if level.is_some_and(|id| !item.is(c"levelId", id)) || !connectable(lib, item) {
            continue;
        }
        let floor = levels.find_id(item.text(c"levelId"));
        let spec = catalog_definition(lib, item);
        let meta = spec.field(c"electrical");
        if meta.is_null() {
            additional += 1;
            boxes[1] += usize::from(spec.is(c"mount", c"ceiling"));
            continue;
        }
        let pos = terminal(lib, floor, item);
        let code;
        let (key, name, cost) = if meta.is(c"kind", c"switch")
            && meta.text(c"mod").is_empty()
            && meta.id() != c"el-switch-wp"
        {
            match labels.view().text(item.id()).to_bytes() {
                b"S3" => (c"elec-switch-s3", c"3-way switch, 15 A", 6.),
                b"S4" => (c"elec-switch-s4", c"4-way switch, 15 A", 14.),
                _ => (c"elec-switch-s", c"Single-pole switch, 15 A", 3.),
            }
        } else {
            code = bounded_label(&[c"elec-", meta.id()], 191);
            (
                code.as_c_str(),
                meta.text(c"description"),
                meta.num(c"cost"),
            )
        };
        if let Some(mut row) = add_quantity(&mut rows, c"Electrical", key, name, c"ea", 1.) {
            row.set_number(c"unitCost", cost);
            reference_item(&mut row, item);
        }
        for (i, key) in [c"wall", c"ceiling", c"fan"].into_iter().enumerate() {
            boxes[i] += usize::from(meta.is(c"box", key));
        }
        boxes[3] += usize::from(meta.flag(c"plate"));
        let g = if matches!(meta.text(c"kind").to_bytes(), b"light" | b"fan") {
            LIGHT
        } else if meta.is(c"circuit", c"range") {
            RANGE
        } else if meta.is(c"circuit", c"dryer") {
            DRYER
        } else if meta.is(c"kind", c"outlet") && meta.text(c"circuit").is_empty() {
            if meta.id() == c"el-outlet-gfci" && pos.z - floor.num(c"elevation") >= 36. {
                COUNTER
            } else {
                GENERAL
            }
        } else {
            continue;
        };
        group[g] += 1;
        if g == RANGE || g == DRYER {
            cable[if g == RANGE { 2 } else { 3 }] += cable_run(panel, pos) * 1.1;
        } else {
            center[g] = plus(center[g], pos);
            if g != LIGHT {
                if points.len() < 4096 {
                    points.push(Outlet {
                        pos,
                        level: levels.child_index(floor.as_ptr().cast_mut()),
                        group: g,
                        placed: false,
                    });
                } else {
                    limited = true;
                }
            }
        }
    }
    let breakers = [
        (group[LIGHT] + additional).div_ceil(12),
        group[GENERAL].div_ceil(8),
        if group[COUNTER] != 0 {
            2.max(group[COUNTER].div_ceil(6))
        } else {
            0
        },
        group[RANGE],
        group[DRYER],
    ];
    for i in 0..3 {
        if group[i] != 0 {
            cable[usize::from(i != LIGHT)] +=
                breakers[i] as f64 * cable_run(panel, times(center[i], 1. / group[i] as f64));
        }
    }
    cable[1] += cable_chain(panel, &mut points);
    connection_cable(lib, plan, level, &mut cable[0]);
    let circuits = [
        breakers[LIGHT],
        breakers[GENERAL] + breakers[COUNTER],
        breakers[RANGE],
        breakers[DRYER],
    ];
    const STOCK: [(&CStr, &CStr, f64); 12] = [
        (c"elec-box-1g", c"Device box, 1-gang (new work)", 1.2),
        (c"elec-box-ceiling", c"Ceiling box, round", 3.0),
        (c"elec-box-fan", c"Fan-rated ceiling box", 12.0),
        (c"elec-plate-1g", c"Cover plate, 1-gang", 1.5),
        (
            c"elec-nm-14-2",
            c"NM-B cable 14/2 with ground (lighting)",
            0.65,
        ),
        (
            c"elec-nm-12-2",
            c"NM-B cable 12/2 with ground (receptacles)",
            0.95,
        ),
        (c"elec-nm-6-3", c"NM-B cable 6/3 with ground (range)", 4.6),
        (c"elec-nm-10-3", c"NM-B cable 10/3 with ground (dryer)", 1.9),
        (
            c"elec-brk-15",
            c"Breaker 15 A single-pole AFCI (lighting)",
            45.0,
        ),
        (
            c"elec-brk-20",
            c"Breaker 20 A single-pole AFCI/GFCI (receptacles)",
            48.0,
        ),
        (c"elec-brk-50-2p", c"Breaker 50 A 2-pole (range)", 22.0),
        (c"elec-brk-30-2p", c"Breaker 30 A 2-pole (dryer)", 18.0),
    ];
    for (i, (code, label, rate)) in STOCK.into_iter().enumerate() {
        let (unit, quantity) = match i {
            0..=3 => (c"ea", boxes[i] as f64),
            4..=7 => (c"lf", ceil(cable[i - 4] / 12.)),
            _ => (c"ea", circuits[i - 8] as f64),
        };
        if let Some(mut row) = add_quantity(&mut rows, c"Electrical", code, label, unit, quantity) {
            row.set_number(c"unitCost", rate);
            if unit == c"lf" {
                row.set_text(
                    c"notes",
                    c"Drawn connections x 1.2 plus home runs to the panel",
                );
            }
        }
    }
    if limited {
        report.set_flag(c"limited", true);
    }
}

/// # Safety
/// The input plan and catalog are readable. Level is null or terminated.
/// The report is an editable, independent tree.
#[no_mangle]
pub unsafe extern "C" fn electrical_costs(p: *mut Json, level: *mut i8, report: *mut Json) {
    if report.is_null() {
        return;
    }
    let (lib, plan, level) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            (!level.is_null()).then(|| CStr::from_ptr(level)),
        )
    };
    // SAFETY: only the separate report is written.
    electrical_bill(lib, plan, level, unsafe { PlanEdit::from_raw(report) });
}

pub(crate) fn electrical_bill(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: Option<&CStr>,
    report: PlanEdit<'_>,
) {
    if plan.field(c"objects").count() == 0 {
        return;
    }
    let stacks = drawing_chimneys(lib, lib, plan);
    let (mut brick, mut pipe) = (0., 0.);
    for c in stacks {
        if level.is_some_and(|name| {
            !plan
                .field(c"objects")
                .resolve_child(c.owner)
                .is(c"levelId", name)
        }) {
            continue;
        }
        let amount = (c.top - c.base) / 12.;
        if c.pipe {
            pipe += amount;
        } else {
            brick += amount;
        }
    }
    electrical_cost_rows(lib, plan, level, report, brick, pipe);
}

#[test]
fn outlet_traversal_never_connects_distinct_floors_or_circuits() {
    let outlet = |x, level, group| Outlet {
        pos: V3 { x, y: 0., z: 0. },
        level: Some(level),
        group,
        placed: false,
    };
    let mut points = [
        outlet(20., 0, 1),
        outlet(10., 0, 1),
        outlet(35., 1, 1),
        outlet(70., 0, 2),
        outlet(30., 1, 1),
    ];
    let length = cable_chain(V3::default(), &mut points);
    assert_eq!(length, 1.2 * (10. + 24. + 5. + 24.));
    assert!(points.iter().all(|outlet| outlet.placed));
    assert_eq!(cable_chain(V3::default(), &mut []), 0.);
}
