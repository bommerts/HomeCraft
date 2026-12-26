//! New layout sheets of CAD details, made from one of two templates.
//!
//! * A numbered 4 by 4 grid. Each cell can hold any detail at its own scale.
//! * A stacked section, from the foundation up to the roof edge. The pieces
//!   share one scale and meet at their anchors.
//!
//! Every frame is an ordinary live detail view, so it follows edits to the
//! shared definition. All positions are worked out before a page is added,
//! and an existing page is never changed.
//!
//! A stackable detail has a construction point at its local origin. A point
//! above that one is the anchor of the next piece. The examples in
//! `details.rs` follow this rule, and so can any other detail.
use crate::*;
use std::ffi::{CStr, CString};

const CELLS: usize = 4;
/// Space between cells, and for the caption below a frame.
const GUTTER: f64 = 0.2;
const CAPTION: f64 = 0.45;
/// Paper kept clear on each side of a drawing inside its frame.
const GRID_PAD: f64 = 0.12;
const STACK_PAD: f64 = 0.1;
/// Number bubbles stand in a column at the left of a stack.
const BUBBLE: f64 = 0.45;
const BUBBLE_COLUMN: f64 = 0.6;
/// Notes are too small to read below these scales. The imperial limits are
/// 1/8 and 1/4 inch per foot.
const GRID_LIMIT: [f64; 2] = [96., 100.];
const STACK_LIMIT: [f64; 2] = [48., 50.];
const LAST_NUMBER: f64 = 99_999.;
const ANCHOR_TOLERANCE: f64 = 0.01;
/// Alternatives measured for one piece of a stack.
const MAX_ALTERNATIVES: usize = 32;

const PAPERS: &CStr = c"letter=Letter|legal=Legal|tabloid=Tabloid|arch-c=ARCH C|arch-d=ARCH D|arch-e=ARCH E|a4=A4|a3=A3|a2=A2|a1=A1";
const ORIENTATIONS: &CStr = c"landscape=Landscape|portrait=Portrait";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Template {
    Grid,
    Stack,
}

/// One position in a stack, listed from the bottom to the top.
struct Slot {
    key: &'static CStr,
    label: &'static str,
    /// Family in the key of an installed example.
    family: &'static str,
    role: Role,
    /// Chosen when the dialog opens, if the plan has the example.
    preset: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    Bottom,
    Middle,
    Top,
}

const SLOTS: [Slot; 6] = [
    Slot {
        key: c"foundation",
        label: "Foundation",
        family: "foundation",
        role: Role::Bottom,
        preset: true,
    },
    Slot {
        key: c"floor",
        label: "First floor framing",
        family: "floor",
        role: Role::Middle,
        preset: true,
    },
    Slot {
        key: c"wall",
        label: "Main wall",
        family: "wall",
        role: Role::Middle,
        preset: true,
    },
    Slot {
        key: c"upper",
        label: "Upper floor framing",
        family: "upper",
        role: Role::Middle,
        preset: false,
    },
    Slot {
        key: c"upperWall",
        label: "Upper wall",
        family: "wall",
        role: Role::Middle,
        preset: false,
    },
    Slot {
        key: c"roof",
        label: "Roof edge",
        family: "roof",
        role: Role::Top,
        preset: true,
    },
];

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn c_text(text: &str) -> CString {
    CString::new(text).unwrap_or_default()
}

fn size_of_bounds(b: Bounds) -> V {
    sub(b.hi, b.lo)
}

fn center_of(b: Bounds) -> V {
    mul(add(b.lo, b.hi), 0.5)
}

fn shifted(b: Bounds, by: V) -> Bounds {
    Bounds {
        lo: add(b.lo, by),
        hi: add(b.hi, by),
        ..b
    }
}

fn joined(mut a: Bounds, b: Bounds) -> Bounds {
    if b.valid {
        grow(&mut a, b.lo);
        grow(&mut a, b.hi);
    }
    a
}

// Scales

/// The scales offered for a frame. The table in `layout.rs` can grow.
fn scale_options() -> CString {
    let mut out = String::from("auto=Largest that fits");
    for (i, scale) in scales.iter().enumerate() {
        let name = scale.name.text().to_string_lossy();
        out += &if imperial_scale(i) {
            format!("|{name}={name} in per foot")
        } else {
            format!("|{name}={name}")
        };
    }
    c_text(&out)
}

/// The scale with this saved name, or none for "auto".
fn named_scale(name: &CStr) -> Option<usize> {
    scales.iter().position(|scale| scale.name.text() == name)
}

/// The largest practical scale that fits. Full size is left for the user.
fn best_scale(metric: bool, limit: [f64; 2], fits: impl Fn(f64) -> bool) -> Option<usize> {
    let limit = limit[usize::from(metric)];
    (0..scales.len())
        .filter(|&i| imperial_scale(i) != metric)
        .filter(|&i| {
            let divisor = scales[i].divisor;
            divisor > 1. && divisor <= limit && fits(divisor)
        })
        .min_by(|&a, &b| scales[a].divisor.total_cmp(&scales[b].divisor))
}

fn choose_scale(
    fixed: Option<usize>,
    metric: bool,
    limit: [f64; 2],
    fits: impl Fn(f64) -> bool,
) -> Option<usize> {
    match fixed {
        Some(i) => fits(scales[i].divisor).then_some(i),
        None => best_scale(metric, limit, fits),
    }
}

// Pages

/// Everything placed on the page, worked out before the page exists.
struct Frame {
    detail: CString,
    number: u32,
    title: CString,
    scale: usize,
    /// Plan point at the middle of the frame, local to the definition.
    center: V,
    at: V,
    size: V,
    caption: bool,
    border: bool,
    /// Leave out the background, since neighbors in a stack overlap.
    overlay: bool,
    /// Top left corner of a number bubble.
    bubble: Option<V>,
}

struct Destination {
    paper: CString,
    orientation: CString,
    name: CString,
    level: CString,
    layers: CString,
}

impl Destination {
    fn read(draft: PlanRef<'_>, drawing: PlanRef<'_>, name: &CStr) -> Result<Self, String> {
        let level = draft.text(c"levelId");
        if level.is_empty() || drawing.field(c"levels").find_id(level).is_null() {
            return Err("Choose a floor for this sheet.".into());
        }
        let sets = drawing.field(c"layerSets");
        let mut layers = draft.text(c"layerSetId");
        if sets.find_id(layers).is_null() {
            layers = drawing.text(c"activeLayerSet");
        }
        let title = draft.text(c"name");
        let blank = title.to_bytes().iter().all(u8::is_ascii_whitespace);
        Ok(Self {
            paper: draft.text(c"paper").to_owned(),
            orientation: draft.text(c"orientation").to_owned(),
            name: if blank { name } else { title }.to_owned(),
            level: level.to_owned(),
            layers: layers.to_owned(),
        })
    }

    fn page(&self) -> json::Owned {
        let mut page = json::Owned::empty_object();
        page.edit().set_text(c"paper", &self.paper);
        page.edit().set_text(c"orientation", &self.orientation);
        page
    }

    /// The part of the new page inside its margins and title strip.
    fn area(&self, layout: PlanRef<'_>) -> Bounds {
        area_of(layout, self.page().view())
    }

    /// Add the page after the others. The draft is unchanged on failure.
    fn insert(&self, mut layout: PlanEdit<'_>, frames: &[Frame]) -> Result<CString, String> {
        let sheets = layout.view().field(c"sheets");
        let index = sheets.count();
        let mut source = self.page();
        source
            .edit()
            .set_text(c"number", sheets.at(index - 1).text(c"number"));
        let added = PageSeed::capture(layout.view(), source.view(), false)
            .is_some_and(|seed| seed.insert(&mut layout, index));
        if !added {
            return Err("This layout already has 128 pages.".into());
        }
        let mut sheet = layout.field(c"sheets").into_at(index);
        sheet.set_text(c"name", &self.name);
        for frame in frames {
            let number = c_text(&frame.number.to_string());
            let mut item = sheet.append_entity(c"items", Some(&self.level));
            item.set_text(c"kind", c"plan");
            item.set_text(c"detailId", &frame.detail);
            item.set_text(c"detailNumber", &number);
            item.set_text(c"layerSetId", &self.layers);
            item.set_text(c"title", &frame.title);
            item.set_flag(c"showTitle", frame.caption);
            item.set_text(c"scale", scales[frame.scale].name.text());
            item.set_number(c"cx", frame.center.x);
            item.set_number(c"cy", frame.center.y);
            item.set_xy(frame.at);
            set_span(&mut item, frame.size);
            if frame.border {
                item.set_flag(c"border", true);
            }
            if frame.overlay {
                item.set_flag(c"overlay", true);
            }
        }
        for (index, frame) in frames.iter().enumerate() {
            let Some(at) = frame.bubble else { continue };
            let source = sheet.view().field(c"items").at(index as i32).id().to_owned();
            let mut item = sheet.append_entity(c"items", None);
            item.set_text(c"kind", c"callout");
            item.set_text(c"linkFrame", &source);
            item.set_text(c"shape", c"circle");
            item.set_text(c"text", &c_text(&frame.number.to_string()));
            item.set_number(c"fontSize", 12.);
            item.set_number(c"weight", 0.35);
            item.set_text(c"color", c"#000000");
            item.set_xy(at);
            set_span(&mut item, v(BUBBLE, BUBBLE));
        }
        Ok(sheet.view().id().to_owned())
    }
}

/// The first number, leaving room for the rest of the sheet.
fn first_number(draft: PlanRef<'_>, count: usize) -> Result<u32, String> {
    let n = draft.number(c"first", 1.);
    if n >= 1. && n.fract() == 0. && n + count as f64 - 1. <= LAST_NUMBER {
        Ok(n as u32)
    } else {
        Err("Use a whole number from 1 to 99,984 for the first detail.".into())
    }
}

fn chosen_definition<'a>(drawing: PlanRef<'a>, id: &CStr) -> Result<PlanRef<'a>, String> {
    let def = drawing.field(c"cadBlockDefs").find_id(id);
    if def.is_null() {
        Err("A chosen detail is no longer in this plan.".into())
    } else {
        Ok(def)
    }
}

fn shown_name(def: PlanRef<'_>) -> String {
    detail_name(def)
        .to_string_lossy()
        .chars()
        .take(120)
        .collect()
}

fn empty_detail(def: PlanRef<'_>) -> String {
    format!("\"{}\" has nothing to show.", shown_name(def))
}

// Numbered grid

fn cell_key(cell: usize) -> CString {
    c_text(&format!("detail{cell}"))
}

fn cell_scale_key(cell: usize) -> CString {
    c_text(&format!("scale{cell}"))
}

/// Frame of a cell in reading order. The caption goes below the frame.
fn cell_box(area: Bounds, cell: usize) -> (V, V) {
    let gaps = GUTTER * (CELLS - 1) as f64;
    let room = size_of_bounds(area);
    let step = v(
        (room.x - gaps) / CELLS as f64 + GUTTER,
        (room.y - gaps) / CELLS as f64 + GUTTER,
    );
    let (column, row) = ((cell % CELLS) as f64, (cell / CELLS) as f64);
    (
        add(area.lo, v(step.x * column, step.y * row)),
        v(step.x - GUTTER, step.y - GUTTER - CAPTION),
    )
}

/// A cell keeps its number while it is empty. A drawing added there later
/// does not change the numbers that callouts already show.
fn grid_frames(
    draft: PlanRef<'_>,
    drawing: PlanRef<'_>,
    area: Bounds,
    metric: bool,
    measure: impl Fn(&CStr) -> Bounds,
) -> Result<Vec<Frame>, String> {
    let first = first_number(draft, CELLS * CELLS)?;
    let mut frames = Vec::new();
    for cell in 0..CELLS * CELLS {
        let key = cell_key(cell);
        let id = draft.text(&key);
        if id.is_empty() {
            continue;
        }
        let def = chosen_definition(drawing, id)?;
        let drawn = measure(id);
        if !drawn.valid {
            return Err(empty_detail(def));
        }
        let (at, size) = cell_box(area, cell);
        let ext = size_of_bounds(drawn);
        let fits = |divisor: f64| {
            ext.x / divisor + 2. * GRID_PAD <= size.x + 1e-9
                && ext.y / divisor + 2. * GRID_PAD <= size.y + 1e-9
        };
        let fixed = named_scale(draft.text(&cell_scale_key(cell)));
        let Some(scale) = choose_scale(fixed, metric, GRID_LIMIT, fits) else {
            let advice = if fixed.is_some() {
                "Choose a smaller scale or larger paper."
            } else {
                "Choose larger paper, or set its scale."
            };
            return Err(format!(
                "\"{}\" does not fit in cell {}. {advice}",
                shown_name(def),
                cell + 1
            ));
        };
        frames.push(Frame {
            detail: id.to_owned(),
            number: first + cell as u32,
            title: detail_name(def).to_owned(),
            scale,
            center: center_of(drawn),
            at,
            size,
            caption: true,
            border: draft.flag(c"border"),
            overlay: false,
            bubble: None,
        });
    }
    if frames.is_empty() {
        return Err("Choose at least one detail for the grid.".into());
    }
    Ok(frames)
}

// Stacked section

/// The step to the next anchor. None if the origin is not an anchor, and
/// zero if the drawing has no anchor above it.
fn anchor_rise(def: PlanRef<'_>) -> Option<V> {
    let mut origin = false;
    let mut top = v(0., 0.);
    for shape in def.field(c"shapes").children() {
        if !shape.is(c"kind", c"point") || !shape.flag(c"construction") {
            continue;
        }
        let row = shape.field(c"pts").at(0);
        let p = v(row.number(c"x", f64::NAN), row.number(c"y", f64::NAN));
        if !p.x.is_finite() || !p.y.is_finite() {
            continue;
        }
        if length(p) <= ANCHOR_TOLERANCE {
            origin = true;
        } else if p.y < top.y - ANCHOR_TOLERANCE {
            top = p;
        }
    }
    origin.then_some(top)
}

/// Installed examples go only where their family belongs. Other details
/// are judged by their anchors.
fn suits(slot: &Slot, def: PlanRef<'_>) -> bool {
    if def.id().is_empty() {
        return false;
    }
    let Some(rise) = anchor_rise(def) else {
        return false;
    };
    if slot.role == Role::Middle && rise.y == 0. {
        return false;
    }
    let key = def.text(c"detailKey").to_string_lossy();
    match key.strip_prefix("hc.") {
        Some(rest) => rest.split('.').next() == Some(slot.family),
        None => true,
    }
}

fn is_example(slot: &Slot, def: PlanRef<'_>) -> bool {
    suits(slot, def) && !def.text(c"detailKey").is_empty()
}

struct Piece {
    detail: CString,
    title: CString,
    /// Position of this piece's anchor from the bottom anchor of the stack.
    offset: V,
    rise: V,
    drawn: Bounds,
    /// Also covers the drawings which can replace this one.
    reserve: Bounds,
}

/// The chosen pieces from the bottom up. An empty position is skipped, and
/// the next piece meets the last anchor.
fn stack_pieces(
    draft: PlanRef<'_>,
    drawing: PlanRef<'_>,
    measure: impl Fn(&CStr) -> Bounds,
) -> Result<Vec<Piece>, String> {
    let defs = drawing.field(c"cadBlockDefs");
    let mut pieces = Vec::new();
    let mut offset = v(0., 0.);
    for slot in &SLOTS {
        let id = draft.text(slot.key);
        if id.is_empty() {
            continue;
        }
        let def = chosen_definition(drawing, id)?;
        let Some(rise) = anchor_rise(def).filter(|_| suits(slot, def)) else {
            return Err(format!(
                "\"{}\" does not have the anchors for \"{}\".",
                shown_name(def),
                slot.label
            ));
        };
        let drawn = measure(id);
        if !drawn.valid {
            return Err(empty_detail(def));
        }
        // The frame always contains both anchors.
        let mut drawn = drawn;
        grow(&mut drawn, v(0., 0.));
        grow(&mut drawn, rise);
        let reserve = defs
            .children()
            .filter(|&other| !other.same_node(def) && suits(slot, other))
            .filter(|&other| {
                slot.role == Role::Top
                    || anchor_rise(other).is_some_and(|r| dist(r, rise) <= ANCHOR_TOLERANCE)
            })
            .take(MAX_ALTERNATIVES)
            .fold(drawn, |all, other| joined(all, measure(other.id())));
        pieces.push(Piece {
            detail: id.to_owned(),
            title: detail_name(def).to_owned(),
            offset,
            rise,
            drawn,
            reserve,
        });
        offset = add(offset, rise);
    }
    if pieces.len() < 2 {
        return Err("Choose at least two sections to stack.".into());
    }
    Ok(pieces)
}

fn stack_bounds(pieces: &[Piece], window: impl Fn(&Piece) -> Bounds) -> Bounds {
    pieces.iter().fold(Bounds::default(), |all, piece| {
        joined(all, shifted(window(piece), piece.offset))
    })
}

fn stack_frames(
    draft: PlanRef<'_>,
    pieces: &[Piece],
    area: Bounds,
    metric: bool,
) -> Result<Vec<Frame>, String> {
    let first = first_number(draft, SLOTS.len())?;
    let edges = v(BUBBLE_COLUMN + 2. * STACK_PAD, CAPTION + 2. * STACK_PAD);
    let room = sub(size_of_bounds(area), edges);
    let pick = |all: Bounds| {
        let ext = size_of_bounds(all);
        choose_scale(
            named_scale(draft.text(c"scale")),
            metric,
            STACK_LIMIT,
            |divisor| ext.x / divisor <= room.x + 1e-9 && ext.y / divisor <= room.y + 1e-9,
        )
    };
    let tight = stack_bounds(pieces, |piece| piece.drawn);
    let Some(scale) = pick(tight) else {
        return Err(
            "The stack does not fit on this page. Choose larger paper, another scale or fewer sections."
                .into(),
        );
    };
    // Make room for the alternatives unless that needs a smaller scale.
    let roomy = stack_bounds(pieces, |piece| piece.reserve);
    let spare = pick(roomy) == Some(scale);
    let all = if spare { roomy } else { tight };
    let divisor = scales[scale].divisor;
    let drawn = mul(size_of_bounds(all), 1. / divisor);
    let corner = add(
        area.lo,
        mul(sub(sub(size_of_bounds(area), edges), drawn), 0.5),
    );
    // Paper position of the stack's upper left drawing corner.
    let start = add(corner, v(BUBBLE_COLUMN + STACK_PAD, STACK_PAD));
    let paper_y = |y: f64| start.y + (y - all.lo.y) / divisor;

    let mut frames: Vec<Frame> = Vec::with_capacity(pieces.len());
    let mut lowest = f64::NEG_INFINITY;
    // From the top down, which is the order of the numbers and bubbles.
    for (i, piece) in pieces.iter().enumerate().rev() {
        let window = if spare { piece.reserve } else { piece.drawn };
        let middle = if piece.rise.y < 0. {
            piece.rise.y * 0.5
        } else {
            center_of(window).y
        };
        let bubble = (paper_y(middle + piece.offset.y) - BUBBLE * 0.5).max(lowest);
        lowest = bubble + BUBBLE + 0.05;
        frames.push(Frame {
            detail: piece.detail.clone(),
            number: first + frames.len() as u32,
            title: piece.title.clone(),
            scale,
            center: v(center_of(all).x - piece.offset.x, center_of(window).y),
            at: v(
                start.x - STACK_PAD,
                paper_y(window.lo.y + piece.offset.y) - STACK_PAD,
            ),
            size: v(
                drawn.x + 2. * STACK_PAD,
                size_of_bounds(window).y / divisor + 2. * STACK_PAD,
            ),
            // The lowest caption gives the scale. The others would cover
            // the drawing below them.
            caption: i == 0,
            border: false,
            overlay: true,
            bubble: Some(v(corner.x, bubble)),
        });
    }
    Ok(frames)
}

// Dialog

fn detail_rows(drawing: PlanRef<'_>, keep: impl Fn(PlanRef<'_>) -> bool) -> json::Owned {
    let mut rows = json::Owned::empty_array();
    rows.edit().append_owned(named_choice(c"", c"(Empty)"));
    for def in drawing.field(c"cadBlockDefs").children() {
        if !def.id().is_empty() && keep(def) {
            rows.edit()
                .append_owned(named_choice(def.id(), detail_name(def)));
        }
    }
    rows
}

fn sheet_fields(
    template: Template,
    drawing: PlanRef<'_>,
    layout: PlanRef<'_>,
    floor: i32,
) -> (InspectorFields, json::Owned) {
    let mut fields = InspectorFields::default();
    let mut owned = json::Owned::empty_object();
    let mut draft = owned.edit();
    let page = wide_str!("Sheet");

    let sheets = layout.field(c"sheets");
    let last = sheets.at(sheets.count() - 1);
    let source = if last.is_null() {
        layout.field(c"defaults")
    } else {
        last
    };
    let paper_id = source.text(c"paper");
    draft.set_text(
        c"paper",
        if paper_id.is_empty() {
            c"arch-d"
        } else {
            paper_id
        },
    );
    draft.set_text(
        c"orientation",
        if source.is(c"orientation", c"portrait") {
            c"portrait"
        } else {
            c"landscape"
        },
    );
    draft.set_text(c"name", default_name(template));
    let next = next_detail_number(layout);
    let next = next
        .to_str()
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(1.);
    let most = LAST_NUMBER - (CELLS * CELLS - 1) as f64;
    draft.set_number(c"first", f64::min(next, most));
    let levels = drawing.field(c"levels");
    let level = levels.at(floor);
    draft.set_text(
        c"levelId",
        if level.is_null() { levels.at(0) } else { level }.id(),
    );
    draft.set_text(c"layerSetId", drawing.text(c"activeLayerSet"));

    fields.add(page, c"name", wide_str!("Page title"), LABEL);
    fields
        .add(page, c"paper", wide_str!("Paper"), CHOICE)
        .options(PAPERS);
    fields
        .add(page, c"orientation", wide_str!("Orientation"), CHOICE)
        .options(ORIENTATIONS);
    fields
        .add(page, c"first", wide_str!("First detail number"), INTEGER)
        .range(1., 1., most);
    if let Some(rows) = levels.duplicate() {
        fields
            .add(
                page,
                c"levelId",
                wide_str!("Floor for designations"),
                CHOICE,
            )
            .items(rows);
    }
    if let Some(rows) = drawing.field(c"layerSets").duplicate() {
        fields
            .add(page, c"layerSetId", wide_str!("Layer set"), CHOICE)
            .items(rows);
    }
    let options = scale_options();
    match template {
        Template::Grid => {
            draft.set_flag(c"border", true);
            fields.add(page, c"border", wide_str!("Draw cell borders"), CHECK_BOX);
            // One list for all cells, since a plan can have many details.
            let rows = InspectorChoices::new(detail_rows(drawing, |_| true));
            for cell in 0..CELLS * CELLS {
                let row = wide(&format!("Row {}", cell / CELLS + 1));
                let (detail, scale) = (cell_key(cell), cell_scale_key(cell));
                draft.set_text(&detail, c"");
                draft.set_text(&scale, c"auto");
                let label = |what: &str| wide(&format!("Cell {} {what}", cell + 1));
                fields
                    .add(&row, &detail, &label("detail"), CHOICE)
                    .shared_items(&rows);
                fields
                    .add(&row, &scale, &label("scale"), CHOICE)
                    .options(&options);
            }
        }
        Template::Stack => {
            draft.set_text(c"scale", c"auto");
            fields
                .add(page, c"scale", wide_str!("Scale for all sections"), CHOICE)
                .options(&options);
            let group = wide_str!("Sections, top to bottom");
            for slot in SLOTS.iter().rev() {
                let preset = drawing
                    .field(c"cadBlockDefs")
                    .children()
                    .find(|&def| slot.preset && is_example(slot, def))
                    .map_or(c"", |def| def.id());
                draft.set_text(slot.key, preset);
                fields
                    .add(group, slot.key, &wide(slot.label), CHOICE)
                    .items(detail_rows(drawing, |def| suits(slot, def)));
            }
        }
    }
    (fields, owned)
}

fn default_name(template: Template) -> &'static CStr {
    match template {
        Template::Grid => c"Details",
        Template::Stack => c"Wall Section",
    }
}

/// A stack needs drawings for two different positions.
fn can_stack(drawing: PlanRef<'_>) -> bool {
    let defs = drawing.field(c"cadBlockDefs");
    SLOTS
        .iter()
        .filter(|slot| defs.children().any(|def| suits(slot, def)))
        .count()
        > 1
}

fn template_choices(drawing: PlanRef<'_>) -> Vec<ListChoice> {
    let stack = can_stack(drawing);
    vec![
        ListChoice::new(
            c"Numbered detail grid, 4 by 4",
            c"Up to 16 live details on a new sheet. Each cell has its own number and scale.",
            0,
            true,
        ),
        ListChoice::new(
            c"Stacked wall section",
            if stack {
                c"Line up foundation, floor, wall and roof sections at one scale on a new sheet."
            } else {
                c"Needs sections with matching anchors. Add the example foundation, floor, wall and roof sections in CAD Detail Management."
            },
            1,
            stack,
        ),
    ]
}

/// Add the page to a layout draft and return its ID.
fn build(
    template: Template,
    draft: PlanRef<'_>,
    drawing: PlanRef<'_>,
    layout: PlanEdit<'_>,
    metric: bool,
    measure: impl Fn(&CStr, &CStr) -> Bounds,
) -> Result<CString, String> {
    let page = Destination::read(draft, drawing, default_name(template))?;
    let area = page.area(layout.view());
    let measure = |id: &CStr| measure(id, &page.level);
    let frames = match template {
        Template::Grid => grid_frames(draft, drawing, area, metric, measure)?,
        Template::Stack => {
            let pieces = stack_pieces(draft, drawing, measure)?;
            stack_frames(draft, &pieces, area, metric)?
        }
    };
    page.insert(layout, &frames)
}

/// # Safety
/// The active drawing and catalog must be live on the editor thread.
unsafe fn measured(id: &CStr, level: &CStr) -> Bounds {
    let mut probe = json::Owned::empty_object();
    let mut item = probe.edit();
    item.set_text(c"kind", c"plan");
    item.set_text(c"detailId", id);
    item.set_text(c"levelId", level);
    // SAFETY: the probe is separate from the drawing that is measured.
    unsafe { measured_sheet_extent(probe.view()) }
}

/// # Safety
/// Run on the editor thread with no borrow of the drawing.
unsafe fn tell(text: &str) {
    let mut text = wide(text);
    // SAFETY: the text is terminated and outlives the message.
    unsafe { notice(text.as_mut_ptr()) };
}

/// Ask for a template and its details, then add one new layout sheet as a
/// step that can be undone. The new sheet is opened.
///
/// # Safety
/// Run on the editor thread with a live drawing. No borrow of the drawing
/// may span this call, which opens dialogs and edits the plan.
pub(crate) unsafe fn create_detail_sheet() {
    if visiting_specs() || !on_editor_thread() {
        return;
    }
    // SAFETY: the editor thread owns the live document and its history.
    let Some(mark) = (unsafe { DocumentMark::capture() }) else {
        return;
    };
    let view = ViewMark::capture();
    // SAFETY: only the document that is open now is read.
    let current = || view.current() && unsafe { mark.current() };

    // SAFETY: each view of the drawing below ends before the next dialog.
    if unsafe { PlanRef::from_raw(plan()) }
        .field(c"cadBlockDefs")
        .count()
        == 0
    {
        unsafe {
            tell("This plan has no CAD details yet. Create one or add the examples in CAD Detail Management first.")
        };
        return;
    }
    let prompt = ChoicePrompt::new(
        wide_str!("Create Detail Sheet"),
        // SAFETY: the rows are copied before the dialog dispatches messages.
        template_choices(unsafe { PlanRef::from_raw(plan()) }),
        0,
        wide_str!("Continue"),
    );
    // SAFETY: a null owner selects the main window.
    let template = match unsafe { prompt.show(null_mut()) } {
        0 => Template::Grid,
        1 => Template::Stack,
        _ => return,
    };
    if !current() {
        return;
    }
    // SAFETY: the document was just checked. The drafts own their contents.
    let layout = unsafe {
        draft_layout(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    let Some(layout) = layout else {
        unsafe { tell("This project's layout data is incomplete.") };
        return;
    };
    let (mut fields, mut draft) = sheet_fields(
        template,
        // SAFETY: as above.
        unsafe { PlanRef::from_raw(plan()) },
        layout.view(),
        app().level.get(),
    );
    let title: &[u16] = match template {
        Template::Grid => wide_str!("Numbered Detail Grid"),
        Template::Stack => wide_str!("Stacked Wall Section"),
    };
    // A problem returns to the form with the choices that were made.
    let (layout, key) = loop {
        // SAFETY: the inspector is lent only this private draft.
        if !unsafe { fields.edit(title, &mut draft) } || !current() {
            return;
        }
        let Some(mut page) = layout.view().duplicate() else {
            return;
        };
        let result = {
            let _busy = EditorGuard::enter();
            let _cursor = WaitCursor::enter();
            // SAFETY: the drawing is unchanged and only read here. The
            // layout being filled is a separate copy.
            unsafe {
                build(
                    template,
                    draft.view(),
                    PlanRef::from_raw(plan()),
                    page.edit(),
                    units(plan()) >= MM,
                    |id, level| measured(id, level),
                )
            }
        };
        if !current() {
            return;
        }
        match result {
            Ok(key) => break (page, key),
            Err(message) => unsafe { tell(&message) },
        }
        if !current() {
            return;
        }
    };
    // SAFETY: the document was checked after the last dialog. No view of it
    // remains, and the edit ends before the commit refreshes the editor.
    let committed = unsafe {
        install_layout(
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
            layout,
        ) && commit_labeled(app().doc.as_ptr(), c"Create Detail Sheet")
    };
    if !committed {
        app().clear_selection();
        unsafe {
            refresh();
            tell("The detail sheet could not be added to this layout.");
        }
        return;
    }
    let saved = DrawingMark::capture();
    // SAFETY: only the owned page ID is used after the refresh.
    unsafe { refresh() };
    if saved.is_some_and(DrawingMark::current)
        && !unsafe { open_sheet_key(&key) }
        && saved.is_some_and(DrawingMark::current)
    {
        unsafe { tell("The detail sheet was saved. Close an unused tab to open the layout.") };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(source: &str) -> json::Owned {
        json::Owned::from_bytes(source.as_bytes()).unwrap()
    }

    fn near(a: V, b: V) {
        assert!(dist(a, b) < 1e-9, "({}, {}) ({}, {})", a.x, a.y, b.x, b.y);
    }

    fn section(id: &str, key: &str, anchors: &[(f64, f64)]) -> String {
        let points: Vec<_> = anchors
            .iter()
            .map(|(x, y)| {
                format!(r#"{{"kind":"point","construction":true,"pts":[{{"x":{x},"y":{y}}}]}}"#)
            })
            .collect();
        format!(
            r#"{{"id":"{id}","name":"{id} name","detailKey":"{key}","shapes":[{}]}}"#,
            points.join(",")
        )
    }

    fn drawing() -> json::Owned {
        let defs = [
            section("base", "hc.foundation.crawl", &[(0., 0.)]),
            section("base2", "hc.foundation.slab", &[(0., 0.)]),
            section("rim", "hc.floor.rim", &[(0., 0.), (0., -11.5)]),
            section("lap", "hc.wall.lap", &[(0., 0.), (0., -97.125)]),
            section("bay", "hc.upper.cantilever", &[(0., 0.), (-16., -10.)]),
            section("eave", "hc.roof.eave", &[(0., 0.)]),
            section(
                "partition",
                "hc.interior.partition",
                &[(0., 0.), (0., -97.125)],
            ),
            section("mine", "", &[(0., -20.), (0., 0.)]),
            section("loose", "", &[(3., 4.)]),
        ];
        tree(&format!(
            r#"{{"levels":[{{"id":"a"}},{{"id":"b"}}],"layerSets":[{{"id":"all"}},{{"id":"cad"}}],
            "activeLayerSet":"all","cadBlockDefs":[{}]}}"#,
            defs.join(",")
        ))
    }

    fn extent(id: &CStr) -> Bounds {
        let (lo, hi) = match id.to_bytes() {
            b"base" => (v(-70., -3.), v(70., 50.)),
            b"base2" => (v(-72., -3.), v(70., 55.)),
            b"rim" => (v(-70., -11.5), v(70., 1.)),
            b"lap" => (v(-70., -97.125), v(70., 0.)),
            b"bay" => (v(-75., -10.), v(70., 0.75)),
            b"eave" => (v(-70., -40.), v(70., 9.75)),
            b"mine" => (v(100., 200.), v(104., 203.)),
            _ => return Bounds::default(),
        };
        Bounds {
            lo,
            hi,
            valid: true,
        }
    }

    fn form(template: Template, drawing: PlanRef<'_>, layout: PlanRef<'_>) -> json::Owned {
        sheet_fields(template, drawing, layout, 1).1
    }

    fn run(
        template: Template,
        form: &json::Owned,
        drawing: &json::Owned,
        layout: &mut json::Owned,
    ) -> Result<CString, String> {
        build(
            template,
            form.view(),
            drawing.view(),
            layout.edit(),
            false,
            |id, _| extent(id),
        )
    }

    fn views(sheet: PlanRef<'_>) -> Vec<PlanRef<'_>> {
        sheet
            .field(c"items")
            .children()
            .filter(|o| is_detail(*o))
            .collect()
    }

    /// Where a point of the definition appears on the paper.
    fn on_paper(o: PlanRef<'_>, p: V) -> V {
        let middle = add(o.xy(), mul(v(o.num(c"w"), o.num(c"h")), 0.5));
        let center = v(o.num(c"cx"), o.num(c"cy"));
        add(middle, mul(sub(p, center), 1. / divisor_of(o)))
    }

    #[test]
    fn grid_cells_stay_inside_every_page_and_apart() {
        for paper_size in &paper {
            for way in [c"landscape", c"portrait"] {
                let mut sheet = json::Owned::empty_object();
                sheet.edit().set_text(c"paper", paper_size.id.text());
                sheet.edit().set_text(c"orientation", way);
                let area = area_of(PlanRef::empty(), sheet.view());
                let boxes: Vec<_> = (0..16).map(|i| cell_box(area, i)).collect();
                for (i, (at, size)) in boxes.iter().enumerate() {
                    assert!(size.x > 1. && size.y > 0.7, "{} {}", size.x, size.y);
                    assert!(at.x >= area.lo.x - 1e-9 && at.y >= area.lo.y - 1e-9);
                    assert!(at.x + size.x <= area.hi.x + 1e-9);
                    assert!(at.y + size.y + CAPTION <= area.hi.y + 1e-9);
                    for (b, _) in &boxes[..i] {
                        assert!(
                            b.x + size.x < at.x
                                || at.x + size.x < b.x
                                || b.y + size.y + CAPTION < at.y
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn grid_keeps_cell_numbers_scales_and_other_pages() {
        let drawing = drawing();
        let mut layout = tree(
            r#"{"master":[],"sheets":[{"id":"old","number":"D-1","name":"Old","paper":"arch-d","orientation":"landscape",
            "items":[{"id":"x","kind":"plan","detailId":"lap","detailNumber":"7"}]}]}"#,
        );
        let before = layout.view().field(c"sheets").at(0).stamp(0);
        let mut form = form(Template::Grid, drawing.view(), layout.view());
        assert_eq!(form.view().num(c"first"), 8.);
        assert!(form.view().is(c"levelId", c"b"));
        let mut edit = form.edit();
        edit.set_text(c"detail0", c"mine");
        edit.set_text(c"detail5", c"lap");
        edit.set_text(c"scale5", c"1/4");
        edit.set_text(c"detail15", c"lap");
        edit.set_text(c"name", c"  ");
        edit.set_text(c"layerSetId", c"cad");
        let key = run(Template::Grid, &form, &drawing, &mut layout).unwrap();

        let sheets = layout.view().field(c"sheets");
        assert_eq!(sheets.count(), 2);
        assert_eq!(sheets.at(0).stamp(0), before);
        let sheet = sheets.at(1);
        assert_eq!(sheet.id(), key.as_c_str());
        assert!(sheet.is(c"number", c"D-2") && sheet.is(c"name", c"Details"));
        assert!(sheet.is(c"paper", c"arch-d"));
        let items = views(sheet);
        assert_eq!(items.len(), 3);
        for (o, (number, scale)) in
            items
                .iter()
                .zip([(c"8", c"6"), (c"13", c"1/4"), (c"23", c"1/2")])
        {
            assert!(o.is(c"detailNumber", number), "{number:?}");
            assert!(o.is(c"scale", scale), "{:?}", o.text(c"scale"));
            assert!(o.is(c"levelId", c"b") && o.is(c"layerSetId", c"cad"));
            assert!(o.flag(c"showTitle") && o.flag(c"border") && !o.flag(c"overlay"));
            assert!(!o.id().is_empty());
            let drawn = extent(o.text(c"detailId"));
            near(v(o.num(c"cx"), o.num(c"cy")), center_of(drawn));
            let (lo, hi) = (on_paper(*o, drawn.lo), on_paper(*o, drawn.hi));
            assert!(lo.x >= o.xy().x && lo.y >= o.xy().y);
            assert!(hi.x <= o.xy().x + o.num(c"w") && hi.y <= o.xy().y + o.num(c"h"));
        }
    }

    #[test]
    fn stacked_sections_meet_at_their_anchors() {
        let drawing = drawing();
        let mut layout = tree(r#"{"sheets":[]}"#);
        let mut form = form(Template::Stack, drawing.view(), layout.view());
        assert!(form.view().is(c"foundation", c"base") && form.view().is(c"roof", c"eave"));
        assert!(form.view().is(c"upper", c"") && form.view().is(c"upperWall", c""));
        form.edit().set_text(c"upper", c"bay");
        form.edit().set_text(c"upperWall", c"lap");
        form.edit().set_text(c"paper", c"arch-e");
        form.edit().set_text(c"orientation", c"portrait");
        run(Template::Stack, &form, &drawing, &mut layout).unwrap();
        let sheet = layout.view().field(c"sheets").at(0);
        let items = views(sheet);
        let ids: Vec<_> = items.iter().map(|o| o.text(c"detailId")).collect();
        assert_eq!(ids, [c"eave", c"lap", c"bay", c"lap", c"rim", c"base"]);
        let defs = drawing.view().field(c"cadBlockDefs");
        let area = area_of(layout.view(), sheet);
        for (i, o) in items.iter().enumerate() {
            assert!(o.is(c"detailNumber", &c_text(&(i + 1).to_string())));
            assert!(o.is(c"scale", items[0].text(c"scale")) && o.flag(c"overlay"));
            assert_eq!(o.flag(c"showTitle"), i == 5);
            near(
                v(o.xy().x, o.num(c"w")),
                v(items[0].xy().x, items[0].num(c"w")),
            );
            if i > 0 {
                let rise = anchor_rise(defs.find_id(ids[i])).unwrap();
                near(on_paper(*o, rise), on_paper(items[i - 1], v(0., 0.)));
            }
            let drawn = extent(ids[i]);
            for p in [drawn.lo, drawn.hi] {
                let p = on_paper(*o, p);
                assert!(p.x >= area.lo.x && p.x <= area.hi.x);
                assert!(p.y >= area.lo.y && p.y <= area.hi.y - CAPTION + 1e-9);
                assert!(p.y >= o.xy().y && p.y <= o.xy().y + o.num(c"h"));
            }
        }
        let bubbles: Vec<_> = sheet
            .field(c"items")
            .children()
            .filter(|o| o.is(c"kind", c"callout"))
            .collect();
        assert_eq!(bubbles.len(), 6);
        for (bubble, frame) in bubbles.iter().zip(&items) {
            assert!(bubble.is(c"linkFrame", frame.id()));
            assert_eq!(section_label(sheet.field(c"items"), *bubble), frame.text(c"detailNumber"));
        }
        for pair in bubbles.windows(2) {
            assert!(pair[1].xy().y >= pair[0].xy().y + BUBBLE);
        }
        assert!(bubbles.iter().all(|o| o.xy().x + BUBBLE <= items[0].xy().x));
    }

    #[test]
    fn an_empty_position_is_skipped_and_alternatives_have_room() {
        let drawing = drawing();
        let layout = tree("{}");
        let mut form = form(Template::Stack, drawing.view(), layout.view());
        form.edit().set_text(c"floor", c"");
        let pieces = stack_pieces(form.view(), drawing.view(), extent).unwrap();
        assert_eq!(pieces.len(), 3);
        near(pieces[1].offset, v(0., 0.));
        near(pieces[2].offset, v(0., -97.125));
        // The other foundation is deeper and can replace this one.
        assert_eq!(pieces[0].drawn.hi.y, 50.);
        assert_eq!(pieces[0].reserve.hi.y, 55.);
        let area = Bounds {
            lo: v(0., 0.),
            hi: v(30., 22.),
            valid: true,
        };
        let frames = stack_frames(form.view(), &pieces, area, false).unwrap();
        let bottom = frames.last().unwrap();
        let divisor = scales[bottom.scale].divisor;
        assert!(bottom.size.y * divisor >= 58.);
    }

    #[test]
    fn only_compatible_anchors_are_offered() {
        let drawing = drawing();
        let defs = drawing.view().field(c"cadBlockDefs");
        let offered = |slot: usize| -> Vec<&CStr> {
            defs.children()
                .filter(|&def| suits(&SLOTS[slot], def))
                .map(|def| def.id())
                .collect()
        };
        assert_eq!(offered(0), [c"base", c"base2", c"mine"]);
        assert_eq!(offered(1), [c"rim", c"mine"]);
        assert_eq!(offered(2), [c"lap", c"mine"]);
        assert_eq!(offered(4), [c"lap", c"mine"]);
        assert_eq!(offered(5), [c"eave", c"mine"]);
        assert!(can_stack(drawing.view()));
        assert!(!can_stack(tree(r#"{"cadBlockDefs":[{"id":"q"}]}"#).view()));
    }

    #[test]
    fn problems_leave_the_layout_alone() {
        let drawing = drawing();
        let mut layout = tree(r#"{"sheets":[]}"#);
        let blank = form(Template::Grid, drawing.view(), layout.view());
        let stamp = layout.view().stamp(0);
        let grid = [
            vec![],
            vec![(c"detail0", c"gone")],
            vec![(c"detail0", c"loose")],
            vec![(c"detail0", c"lap"), (c"scale0", c"12")],
            vec![(c"detail0", c"lap"), (c"levelId", c"gone")],
        ];
        for changes in grid {
            let mut form = blank.view().duplicate().unwrap();
            for (key, value) in changes {
                form.edit().set_text(key, value);
            }
            assert!(run(Template::Grid, &form, &drawing, &mut layout).is_err());
        }
        let mut form2 = blank.view().duplicate().unwrap();
        form2.edit().set_text(c"detail0", c"lap");
        for first in [0., 1.5, 99_985., f64::NAN] {
            form2.edit().set_number(c"first", first);
            assert!(run(Template::Grid, &form2, &drawing, &mut layout).is_err());
        }
        let full = form(Template::Stack, drawing.view(), layout.view());
        for (key, value) in [
            (c"wall", c"partition"),
            (c"wall", c"eave"),
            (c"scale", c"3"),
        ] {
            let mut form = full.view().duplicate().unwrap();
            form.edit().set_text(key, value);
            assert!(run(Template::Stack, &form, &drawing, &mut layout).is_err());
        }
        let mut single = full.view().duplicate().unwrap();
        for key in [c"foundation", c"floor", c"roof"] {
            single.edit().set_text(key, c"");
        }
        assert!(run(Template::Stack, &single, &drawing, &mut layout).is_err());
        assert_eq!(layout.view().stamp(0), stamp);
    }

    #[test]
    fn a_full_layout_is_refused_without_changes() {
        let drawing = drawing();
        let pages: Vec<_> = (0..128)
            .map(|i| format!(r#"{{"id":"s{i}","number":"A-{}","items":[]}}"#, i + 1))
            .collect();
        let mut layout = tree(&format!(r#"{{"sheets":[{}]}}"#, pages.join(",")));
        let mut form = form(Template::Grid, drawing.view(), layout.view());
        form.edit().set_text(c"detail0", c"lap");
        form.edit().set_text(c"paper", c"arch-d");
        let stamp = layout.view().stamp(0);
        let error = run(Template::Grid, &form, &drawing, &mut layout).unwrap_err();
        assert!(error.contains("128"), "{error}");
        assert_eq!(layout.view().stamp(0), stamp);
    }

    #[test]
    fn automatic_scales_are_practical_and_follow_the_units() {
        let divisor = |i: Option<usize>| i.map(|i| scales[i].divisor);
        assert_eq!(divisor(best_scale(false, GRID_LIMIT, |_| true)), Some(2.));
        assert_eq!(divisor(best_scale(true, GRID_LIMIT, |_| true)), Some(2.));
        assert_eq!(
            divisor(best_scale(false, STACK_LIMIT, |d| d >= 40.)),
            Some(48.)
        );
        assert_eq!(
            divisor(best_scale(true, STACK_LIMIT, |d| d >= 40.)),
            Some(50.)
        );
        assert_eq!(best_scale(false, STACK_LIMIT, |d| d > 48.), None);
        assert_eq!(named_scale(c"auto"), None);
        let options = scale_options();
        let options = options.to_str().unwrap();
        assert_eq!(options.split('|').count(), scales.len() + 1);
        for (row, scale) in options.split('|').skip(1).zip(&scales) {
            assert_eq!(row.split('=').next(), scale.name.text().to_str().ok());
        }
    }
}
