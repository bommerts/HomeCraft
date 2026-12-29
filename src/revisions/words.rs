//! Says what differs between two versions of one item, in plain words, and
//! leaves out values that do not change the drawing.
use crate::compare::{Outline, Outlines};
use crate::*;
use std::{
    collections::HashMap,
    ffi::{CStr, CString},
};

/// Plan lengths closer than this are the same drawing, saved by another
/// version or rounded by an import.
pub(super) const NEAR: f64 = 1. / 32.;
/// The same limit for sheets, whose items are placed in paper inches.
pub(super) const PAPER_NEAR: f64 = 0.005;
/// Details listed for one item. More are only counted.
const DETAILS: usize = 12;
const CLIP: usize = 60;
const DEPTH: usize = 4;

pub(super) fn string(text: &CStr) -> String {
    text.to_string_lossy().into_owned()
}

/// One line of limited length. Longer text ends in three dots.
pub(super) fn clip(text: &str, limit: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= limit {
        return line;
    }
    let mut short: String = line.chars().take(limit.saturating_sub(3)).collect();
    short.push_str("...");
    short
}

fn quoted(text: &CStr) -> String {
    format!("\"{}\"", clip(&string(text), CLIP))
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// `sillHeight` and `sill-height` both become `sill height`.
pub(super) fn plain(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 8);
    let mut last = ' ';
    for c in key.chars().take(CLIP) {
        if c == '-' || c == '_' {
            out.push(' ');
        } else if c.is_ascii_uppercase() && (last.is_ascii_lowercase() || last.is_ascii_digit()) {
            out.push(' ');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
        last = c;
    }
    out
}

/// Names that read better than their stored keys.
const LABELS: [(&str, &str); 45] = [
    ("sill", "sill height"),
    ("typeId", "type"),
    ("catalogId", "product"),
    ("z", "height above floor"),
    ("h", "height"),
    ("w", "width"),
    ("heightB", "height at the other end"),
    ("hingeAtB", "hinge on the other side"),
    ("swingRight", "opens to the right"),
    ("swingBoth", "swings both ways"),
    ("qty", "quantity"),
    ("text", "text"),
    ("pitch", "pitch"),
    ("northAngle", "north angle"),
    ("planeId", "roof plane"),
    ("wallId", "wall"),
    ("levelId", "floor"),
    ("sheetId", "page"),
    ("cameraId", "camera"),
    ("layerSetId", "layer set"),
    ("imageId", "picture"),
    ("def", "block"),
    ("fov", "field of view"),
    ("dst", "daylight saving time"),
    ("cx", "view position across"),
    ("cy", "view position down"),
    ("side", "side"),
    ("autoTitles", "automatic view titles"),
    ("textMacros", "text macros"),
    ("unitDisplay", "units and rounding"),
    ("roofPitchDegrees", "roof pitch in degrees"),
    ("ceilingHeight", "ceiling height"),
    ("fill", "fill"),
    ("lw", "line weight"),
    ("from", "first device"),
    ("to", "second device"),
    ("assemblyId", "floor assembly"),
    ("roofAssemblyId", "roof assembly"),
    ("viewLabels", "object labels by view"),
    ("strip", "title strip"),
    ("inTable", "include in page table"),
    ("noMaster", "hide page template"),
    ("detailId", "detail"),
    ("backClip", "view depth"),
    ("clipY", "height limits"),
];

pub(super) fn label(key: &str) -> String {
    LABELS
        .iter()
        .find(|(name, _)| *name == key)
        .map_or_else(|| plain(key), |(_, label)| (*label).to_owned())
}

/// Stored for the program's own use, or worked out from other values.
const IGNORED: [&CStr; 24] = [
    c"id",
    c"typeApplied",
    c"typeAuto",
    c"fitted",
    c"anchors",
    c"auto",
    c"rev",
    c"stamp",
    c"hash",
    c"version",
    c"created",
    c"modified",
    c"selected",
    c"collapsed",
    c"expanded",
    c"importId",
    c"ifcId",
    c"ifcGuid",
    c"globalId",
    c"guid",
    c"source",
    c"generated",
    c"locked",
    c"rowIndex",
];

/// Where an item is. These are compared as lines, not one by one.
const PLACES: [&CStr; 34] = [
    c"a",
    c"b",
    c"at",
    c"tip",
    c"baseA",
    c"baseB",
    c"start",
    c"end",
    c"center",
    c"origin",
    c"c",
    c"p",
    c"r",
    c"x",
    c"y",
    c"rotation",
    c"pts",
    c"mid",
    c"points",
    c"outline",
    c"polygon",
    c"vertices",
    c"path",
    c"breaks",
    c"perimeter",
    c"position",
    c"target",
    c"section",
    c"up",
    c"g",
    c"s0",
    c"s1",
    c"labelAt",
    c"refPoint",
];

/// Flags that count as on when a drawing does not store them.
const DEFAULT_ON: [&CStr; 36] = [
    c"autoTitles",
    c"beams",
    c"blocking",
    c"border",
    c"breakline",
    c"cap",
    c"castsShadows",
    c"collarTies",
    c"countertop",
    c"edgeFlashing",
    c"facesCamera",
    c"fascia",
    c"fit",
    c"followHeight",
    c"followRoof",
    c"followTerrain",
    c"footing",
    c"footings",
    c"gutters",
    c"headings",
    c"inTable",
    c"labels",
    c"lookouts",
    c"newels",
    c"northUp",
    c"nosingAtTop",
    c"openUnderneath",
    c"railLeft",
    c"railRight",
    c"ridgeBoard",
    c"rimJoists",
    c"riserAtTop",
    c"showLabels",
    c"showTitle",
    c"sillPlate",
    c"visible",
];

/// Numbers that are lengths in inches wherever they are used.
const LENGTHS: [&str; 105] = [
    "archRise",
    "backClip",
    "balusterSpacing",
    "base",
    "baseHeight",
    "baseWidth",
    "baseboardHeight",
    "beamDepth",
    "beamSpacing",
    "beamWidth",
    "boardWidth",
    "bottom",
    "bottomSash",
    "bayDepth",
    "ceilingHeight",
    "chairRailHeight",
    "chamferHeight",
    "chamferWidth",
    "counterHeight",
    "crownHeight",
    "curb",
    "curbHeight",
    "depth",
    "ductHeight",
    "ductWidth",
    "eave",
    "eaveOverhang",
    "elevation",
    "exposure",
    "extendDown",
    "exteriorWallThickness",
    "fasciaHeight",
    "fenceHeight",
    "filletRadius",
    "floorFinish",
    "floorOffset",
    "floorThickness",
    "focusHeight",
    "footingDepth",
    "footingOffset",
    "footingWidth",
    "frameWidth",
    "gableOverhang",
    "garageDrop",
    "gap",
    "grade",
    "h",
    "handrailHeight",
    "headroom",
    "hearthDepth",
    "height",
    "heightB",
    "innerRadius",
    "interiorWallThickness",
    "joistSpacing",
    "l",
    "landingRailHeight",
    "length",
    "lookoutSpacing",
    "lowered",
    "muntinWidth",
    "newelSpacing",
    "newelWidth",
    "nosing",
    "offset",
    "overhang",
    "pierDiameter",
    "pierHeight",
    "pierSpacing",
    "postSpacing",
    "radius",
    "rafterDepth",
    "rafterSpacing",
    "railHeight",
    "railOffset",
    "railingHeight",
    "raise",
    "riseStart",
    "riseEnd",
    "roofFriezeHeight",
    "roofShadowBoardHeight",
    "roofThickness",
    "roomOffset",
    "runnerWidth",
    "sashWidth",
    "setback",
    "sill",
    "sillHeight",
    "skirt",
    "slabEdgeDepth",
    "slabThickness",
    "spacing",
    "studSpacing",
    "textSize",
    "thickness",
    "top",
    "tread",
    "treadThickness",
    "trayInset",
    "trayRise",
    "upperStart",
    "vOffset",
    "w",
    "width",
    "z",
];

/// Plain counts and ratios, safe to show as they are stored.
const COUNTS: [&str; 34] = [
    "bifoldPanels",
    "bottomPlates",
    "bowSections",
    "cloudArc",
    "decimals",
    "doors",
    "drawers",
    "fov",
    "fraction",
    "headerPlies",
    "kelvin",
    "latitude",
    "longitude",
    "lumens",
    "maxLights",
    "minutes",
    "openPct",
    "order",
    "panels",
    "planks",
    "plies",
    "posts",
    "primaryEvery",
    "qty",
    "risers",
    "roofBeamPlies",
    "scaleBarLength",
    "shelves",
    "sillCount",
    "stories",
    "topPlates",
    "treads",
    "ways",
    "walls",
];

/// Written by people, so it is shown in quotation marks.
const PROSE: [&str; 26] = [
    "accounting",
    "address",
    "by",
    "category",
    "client",
    "code",
    "comment",
    "company",
    "date",
    "description",
    "designer",
    "detailNumber",
    "drawn",
    "label",
    "manufacturer",
    "model",
    "name",
    "note",
    "notes",
    "number",
    "project",
    "revision",
    "room",
    "text",
    "title",
    "value",
];

pub(super) fn ignored(key: &CStr) -> bool {
    key.to_bytes().starts_with(b"_") || IGNORED.contains(&key)
}

fn blank(value: PlanRef<'_>) -> bool {
    match value.kind() {
        ARRAY | OBJECT => value.count() == 0,
        STRING => value.as_text().is_empty(),
        NUMBER => value.as_number(0.) == 0.,
        J_BOOL => value.scalar_number() == 0.,
        _ => true,
    }
}

/// One of the two drawings, with what is needed to name its items.
pub(super) struct Version<'a> {
    pub(super) plan: PlanRef<'a>,
    pub(super) library: PlanRef<'a>,
    pub(super) outlines: Outlines<'a>,
    /// Schedule marks of doors and windows by ID.
    pub(super) marks: HashMap<CString, String>,
    /// Floor areas in square inches by room ID.
    pub(super) areas: HashMap<CString, f64>,
}

impl<'a> Version<'a> {
    pub(super) fn new(library: PlanRef<'a>, plan: PlanRef<'a>, sum: bool) -> Self {
        let table = opening_mark_table(library, plan, sum);
        let marks = table
            .view()
            .children()
            .filter_map(|m| Some((m.key()?.to_owned(), string(m.as_text()))));
        let mut areas = HashMap::new();
        for level in plan.field(c"levels").children().take(200) {
            let faces = DetectedFaces::new(plan, level.id());
            for room in faces.rooms() {
                let tag = plan.field(c"roomTags").resolve_child(room.tag);
                if !tag.is_null() {
                    areas.insert(tag.id().to_owned(), room.area);
                }
            }
        }
        Self {
            plan,
            library,
            outlines: Outlines::new(plan),
            marks: marks.collect(),
            areas,
        }
    }

    /// The name people know a referenced row by, if it has one.
    fn reference(&self, key: &str, id: &CStr) -> Option<String> {
        let row = |group| self.plan.field(group).find_id(id);
        let name = match key {
            "levelId" => row(c"levels").text(c"name"),
            "typeId" | "lowerTypeId" | "upperTypeId" | "exteriorWallType" | "interiorWallType" => {
                row(c"wallTypes").text(c"name")
            }
            "assemblyId" | "roofAssemblyId" => row(c"assemblies").text(c"name"),
            "cameraId" => row(c"cameras").text(c"name"),
            "def" => row(c"cadBlockDefs").text(c"name"),
            "layerSetId" => row(c"layerSets").text(c"name"),
            "sheetId" => self
                .plan
                .field(c"layout")
                .field(c"sheets")
                .find_id(id)
                .text(c"name"),
            "catalogId" => {
                let item = self.library.field(c"items").field(id);
                if item.text(c"label").is_empty() {
                    item.text(c"name")
                } else {
                    item.text(c"label")
                }
            }
            _ if key.ends_with("aterial") => {
                material_named(self.library, self.plan, id).text(c"name")
            }
            _ => c"",
        };
        (!name.is_empty()).then(|| clip(&string(name), CLIP))
    }

    pub(super) fn material(&self, id: &CStr) -> String {
        self.reference("material", id)
            .unwrap_or_else(|| "another material".to_owned())
    }

    /// A short name for one item, such as `Window W3`.
    pub(super) fn name(&self, group: &CStr, row: PlanRef<'_>) -> String {
        let kind = group_name(group);
        let named = |name: &CStr| {
            if name.is_empty() {
                kind.to_owned()
            } else {
                clip(&string(name), CLIP)
            }
        };
        match group.to_bytes() {
            b"openings" => {
                let kind = capital(&plain(&string(row.text(c"kind"))));
                let kind = if kind.is_empty() {
                    "Opening".to_owned()
                } else {
                    kind
                };
                match self.marks.get(row.id()) {
                    Some(mark) if !mark.is_empty() => format!("{kind} {mark}"),
                    _ => kind,
                }
            }
            b"walls" => {
                let name = self.reference("typeId", row.text(c"typeId"));
                name.map_or_else(|| kind.to_owned(), |name| format!("{kind} ({name})"))
            }
            b"objects" => {
                let own = row.text(c"name");
                let made = catalog_definition(self.library, row);
                let label = if made.text(c"label").is_empty() {
                    made.text(c"name")
                } else {
                    made.text(c"label")
                };
                named(if own.is_empty() { label } else { own })
            }
            b"annotations" => {
                if row.is(c"kind", c"text") || row.is(c"kind", c"callout") {
                    return format!("Note {}", quoted(row.text(c"text")));
                }
                let kind = string(kind_for_object(group, row));
                if kind.is_empty() {
                    "Note".to_owned()
                } else {
                    capital(&plain(&kind))
                }
            }
            b"framingMembers" => capital(&plain(&string(row.text(c"role")))),
            b"cadShapes" => {
                let shape = string(row.text(c"kind"));
                if shape.is_empty() {
                    kind.to_owned()
                } else {
                    format!("CAD {}", plain(&shape))
                }
            }
            b"items" => {
                let title = row.text(c"title");
                let label = string(sheet_item_label(row));
                if !row.text(c"text").is_empty() {
                    format!("{label} {}", quoted(row.text(c"text")))
                } else if !title.is_empty() {
                    format!("{label} {}", quoted(title))
                } else {
                    label
                }
            }
            b"assemblies" => {
                let type_name = || self.reference("typeId", row.text(c"typeId"));
                let own = clip(&string(row.text(c"name")), CLIP);
                let name = Some(own).filter(|s| !s.is_empty()).or_else(type_name);
                let kind = capital(&plain(&string(row.text(c"kind"))));
                let name = name.unwrap_or_default();
                format!("{kind} assembly {name}").trim().to_owned()
            }
            b"sheets" => sheet_name(row),
            b"revisions" => format!("Revision {}", clip(&string(row.text(c"number")), 20)),
            b"levels" => named(row.text(c"name")),
            _ => {
                let name = clip(&string(row.text(c"name")), CLIP);
                format!("{kind} {name}").trim_end().to_owned()
            }
        }
    }
}

pub(super) fn sheet_name(sheet: PlanRef<'_>) -> String {
    let (number, name) = (string(sheet.text(c"number")), string(sheet.text(c"name")));
    let both = clip(&format!("{number} {name}"), CLIP);
    if both.is_empty() {
        "Untitled page".to_owned()
    } else {
        both
    }
}

/// What to call one item of a list without a name of its own.
pub(super) fn group_name(group: &CStr) -> &'static str {
    match group.to_bytes() {
        b"levels" => "Floor",
        b"walls" => "Wall",
        b"openings" => "Opening",
        b"roomTags" => "Room",
        b"objects" => "Object",
        b"cadShapes" => "CAD shape",
        b"cadBlocks" => "CAD block",
        b"cadBlockDefs" => "CAD block definition",
        b"cadImports" => "Imported drawing",
        b"dimensions" => "Dimension",
        b"annotations" => "Note",
        b"stairs" => "Stairs",
        b"roofPlanes" => "Roof plane",
        b"ceilingPlanes" => "Ceiling plane",
        b"gableLines" => "Gable line",
        b"dormers" => "Dormer",
        b"skylights" => "Skylight",
        b"cameras" => "Camera",
        b"walkPaths" => "Walkthrough",
        b"sunAngles" => "Sun angle",
        b"paved" => "Paving",
        b"decks" => "Deck",
        b"wires" => "Wiring",
        b"beams" => "Beam",
        b"mepRuns" => "Pipe or duct",
        b"slabs" => "Slab",
        b"piers" => "Pier",
        b"framingLines" => "Framing line",
        b"framingMembers" => "Framing",
        b"moldingPolylines" => "Molding line",
        b"cornerTrims" => "Corner trim",
        b"propertyLines" => "Property line",
        b"fences" => "Fence",
        b"terrainWalls" => "Retaining wall",
        b"wallRegions" => "Wall material region",
        b"countertops" => "Countertop",
        b"backsplashes" => "Backsplash",
        b"planSchedules" => "Schedule",
        b"scheduleSpecs" => "Schedule setup",
        b"wallTypes" => "Wall type",
        b"assemblies" => "Construction assembly",
        b"customMaterials" => "Material",
        b"textures" => "Texture",
        b"userLayers" => "Layer",
        b"livingAreaLabels" => "Living area label",
        b"terrain.points" => "Elevation point",
        b"terrain.lines" => "Elevation line",
        b"terrain.modifiers" => "Terrain feature",
        b"terrain.breaks" => "Terrain break",
        b"terrain" => "Terrain",
        b"foundation" => "Foundation",
        b"sheets" => "Page",
        b"items" => "Page item",
        b"revisions" => "Revision",
        b"titleBlock" => "Title block",
        b"defaults" => "Page defaults",
        _ => "Item",
    }
}

fn area_of(ring: &[V]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    let twice: f64 = ring
        .iter()
        .zip(next)
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    (twice / 2.).abs()
}

fn middle(points: &[V]) -> V {
    let sum = points.iter().fold(v(0., 0.), |sum, &p| add(sum, p));
    mul(sum, 1. / points.len().max(1) as f64)
}

fn near(a: V, b: V, limit: f64) -> bool {
    dist(a, b) <= limit
}

/// The same two points, the other way around.
fn reversed(old: [V; 2], new: [V; 2]) -> bool {
    !near(old[0], old[1], NEAR) && near(old[0], new[1], NEAR) && near(old[1], new[0], NEAR)
}

/// The same line, whichever end or corner it starts from.
pub(super) fn same_path(a: &Outline, b: &Outline, limit: f64) -> bool {
    let n = a.points.len();
    if n != b.points.len() || a.closed != b.closed {
        return false;
    }
    let matches = |start: usize, back: bool| {
        a.points.iter().enumerate().all(|(i, &p)| {
            let j = if back { start + n - i } else { start + i };
            near(p, b.points[j % n.max(1)], limit)
        })
    };
    if n == 0 || matches(0, false) {
        return true;
    }
    if !a.closed {
        return matches(n - 1, true);
    }
    // Long outlines keep their order in every version seen so far.
    n <= 400
        && (0..n).any(|i| {
            near(a.points[0], b.points[i], limit) && (matches(i, false) || matches(i, true))
        })
}

/// Compares two versions of the same item.
pub(super) struct Words<'c, 'a> {
    pub(super) before: &'c Version<'a>,
    pub(super) after: &'c Version<'a>,
    /// New IDs of items that were paired by shape or name.
    pub(super) ids: &'c HashMap<CString, CString>,
    pub(super) format: LengthFormat,
    pub(super) metric: bool,
    pub(super) limit: f64,
}

impl Words<'_, '_> {
    fn length(&self, x: f64) -> String {
        self.format.text(x).into_owned()
    }

    fn length_change(&self, a: f64, b: f64) -> String {
        let (old, new) = (self.length(a), self.length(b));
        if old == new {
            format!("changed by {}", self.format.difference((b - a).abs()))
        } else {
            format!("{old} to {new}")
        }
    }

    /// The ID an old reference has in the newer drawing.
    fn follow<'i>(&'i self, id: &'i CStr) -> &'i CStr {
        self.ids.get(id).map_or(id, CString::as_c_str)
    }

    /// Everything that differs, in the order people check it. No words
    /// means that nothing worth reporting changed.
    pub(super) fn item(&self, group: &CStr, a: PlanRef<'_>, b: PlanRef<'_>) -> Vec<String> {
        let mut out = vec![];
        let placed = self.place(group, a, b, &mut out);
        let skip = |key: &CStr| {
            let bytes = key.to_bytes();
            placed && PLACES.contains(&key)
                || match group.to_bytes() {
                    // Worked out from the floors below.
                    b"levels" => bytes == b"elevation",
                    b"openings" => matches!(bytes, b"offset" | b"wallId"),
                    b"roofPlanes" | b"ceilingPlanes" => bytes == b"depth",
                    // Generated pages carry marks for the Sheet Set tool.
                    b"sheets" => matches!(bytes, b"items" | b"set"),
                    b"items" => bytes == b"set",
                    // Worked out from the cut line and the house.
                    b"cameras" => {
                        b.has(c"section")
                            && (bytes == b"clip" || bytes == b"fov" && b.option(c"fit", true))
                    }
                    b"cadBlockDefs" => bytes == b"bounds",
                    _ => false,
                }
        };
        self.fields("", a, b, 0, &skip, &mut out);
        if group == c"roomTags" {
            let areas = (self.before.areas.get(a.id()), self.after.areas.get(b.id()));
            if let (Some(&old), Some(&new)) = areas {
                let texts = [old, new].map(|x| area_text(x, self.metric));
                if texts[0] != texts[1] && (old - new).abs() > 72. {
                    out.push(format!("area {} to {}", texts[0], texts[1]));
                }
            }
        }
        out
    }

    /// Compare where an item is. Returns whether it has a place at all.
    fn place(&self, group: &CStr, a: PlanRef<'_>, b: PlanRef<'_>, out: &mut Vec<String>) -> bool {
        if group == c"openings" {
            self.along_wall(a, b, out);
            return true;
        }
        // A room follows its walls. Its tag is only a point inside it.
        if group == c"roomTags" {
            return true;
        }
        let on_sheet = group == c"items";
        let limit = if on_sheet { PAPER_NEAR } else { NEAR };
        if on_sheet || group == c"objects" {
            let shift = dist(a.xy(), b.xy());
            if shift > limit {
                out.push(format!("moved {}", self.format.difference(shift)));
            }
            let turn = b.num(c"rotation") - a.num(c"rotation");
            self.turned(turn, std::f64::consts::TAU, out);
            for (key, name) in [(c"a", "start"), (c"b", "end")] {
                if a.has(key) && b.has(key) && !near(a.point(key), b.point(key), limit) {
                    out.push(format!("{name} moved"));
                }
            }
            return true;
        }
        if group == c"cameras" {
            self.camera(a, b, out);
            return true;
        }
        // A wire follows its devices, which are listed themselves.
        if group == c"wires" {
            return true;
        }
        let placed = self.outline(group, a, b, out);
        if placed {
            self.facing(group, a, b, out);
        }
        placed
    }

    /// What an outline alone does not show: the way that an item faces, and
    /// the points inside a dimension.
    fn facing(&self, group: &CStr, a: PlanRef<'_>, b: PlanRef<'_>, out: &mut Vec<String>) {
        let whole = std::f64::consts::TAU;
        if a.has(c"up") && b.has(c"up") {
            let (u, w) = (a.point(c"up"), b.point(c"up"));
            let mut words = vec![];
            self.turned(cross(u, w).atan2(dot(u, w)), whole, &mut words);
            let plane = matches!(group.to_bytes(), b"roofPlanes" | b"ceilingPlanes");
            out.extend(words.into_iter().map(|line| {
                if plane { format!("slope {line}") } else { line }
            }));
        }
        // A square pier that is turned a quarter looks the same.
        if group != c"piers" || !out.is_empty() {
            self.turned(b.num(c"rotation") - a.num(c"rotation"), whole, out);
        }
        if a.has(c"tip") && b.has(c"tip") {
            let ends = |row: PlanRef<'_>| [row.point(c"at"), row.point(c"tip")];
            if reversed(ends(a), ends(b)) {
                out.push("direction reversed".to_owned());
            }
        }
        if group == c"dimensions" {
            let [old, new] = [a, b].map(|row| row.field(c"mid"));
            if old.count() != new.count() {
                out.push(format!("middle points {} to {}", old.count(), new.count()));
            } else if out.is_empty()
                && !old.children().zip(new.children()).all(|(p, q)| near(p.xy(), q.xy(), NEAR))
            {
                out.push("middle points moved".to_owned());
            }
        }
    }

    fn camera(&self, a: PlanRef<'_>, b: PlanRef<'_>, out: &mut Vec<String>) {
        let cuts = [a, b].map(|row| row.field(c"section"));
        let [old, new] = cuts;
        if old.is_null() != new.is_null() {
            out.push("kind of view changed".to_owned());
            return;
        }
        let ends = [a, b].map(|row| [c"position", c"target"].map(|key| camera_plan_point(row, key)));
        if new.is_null() {
            let [was, now] = ends;
            let shift = [0, 1].map(|i| sub(now[i], was[i]));
            if reversed(was, now) {
                out.push("view direction reversed".to_owned());
            } else {
                if length(shift[0]) > NEAR {
                    out.push(format!("camera moved {}", self.format.difference(length(shift[0]))));
                }
                // A camera that moves as a whole takes its target along.
                if length(shift[1]) > NEAR && !near(shift[0], shift[1], NEAR) {
                    out.push(format!("target moved {}", self.format.difference(length(shift[1]))));
                }
            }
        } else {
            let line = |cut: PlanRef<'_>| Outline {
                points: vec![cut.point(c"a"), cut.point(c"b")],
                closed: false,
            };
            let (was, now) = (line(old), line(new));
            if !same_path(&was, &now, NEAR) {
                self.line([was.points[0], was.points[1]], [now.points[0], now.points[1]], out);
            }
            let look = |cut: PlanRef<'_>| {
                mul(perp(cut.direction()), if cut.num(c"look") == -1. { -1. } else { 1. })
            };
            if dot(look(old), look(new)) < 0. {
                out.push("view direction reversed".to_owned());
            }
            let skip = |key: &CStr| [c"a", c"b", c"look"].contains(&key);
            self.fields("", old, new, 1, &skip, out);
            if b.option(c"fit", true) {
                return;
            }
        }
        for (key, name) in [(c"position", "camera height"), (c"target", "target height")] {
            let (x, y) = (a.field(key).num(c"y"), b.field(key).num(c"y"));
            if (x - y).abs() > NEAR {
                out.push(format!("{name} {}", self.length_change(x, y)));
            }
        }
    }

    /// Compare outlines. Returns whether both items have one.
    fn outline(&self, group: &CStr, a: PlanRef<'_>, b: PlanRef<'_>, out: &mut Vec<String>) -> bool {
        let limit = NEAR;
        let old = self.before.outlines.of(group, a);
        let new = self.after.outlines.of(group, b);
        if same_path(&old, &new, limit) {
            if group == c"framingMembers" && !self.close(a.field(c"g"), b.field(c"g"), 0) {
                out.push("size or height changed".to_owned());
            }
            return !old.points.is_empty();
        }
        if old.points.is_empty() || new.points.is_empty() {
            return false;
        }
        let two = old.points.len() == 2 && new.points.len() == 2 && !old.closed && !new.closed;
        if two {
            self.line(
                [old.points[0], old.points[1]],
                [new.points[0], new.points[1]],
                out,
            );
            return true;
        }
        let shift = sub(middle(&new.points), middle(&old.points));
        let moved = Outline {
            points: old.points.iter().map(|&p| add(p, shift)).collect(),
            closed: old.closed,
        };
        let distance = dist(shift, v(0., 0.));
        if distance > limit {
            out.push(format!("moved {}", self.format.difference(distance)));
        }
        if !same_path(&moved, &new, limit) {
            let areas = [&old, &new].map(|o| area_text(area_of(&o.points), self.metric));
            if old.closed && new.closed && areas[0] != areas[1] {
                out.push(format!("area {} to {}", areas[0], areas[1]));
            } else {
                out.push("shape changed".to_owned());
            }
        }
        true
    }

    /// A straight line: its length, its direction, then where it is.
    fn line(&self, old: [V; 2], new: [V; 2], out: &mut Vec<String>) {
        let ends = |q: [V; 2]| dist(old[0], q[0]) + dist(old[1], q[1]);
        let flipped = [new[1], new[0]];
        let new = if ends(flipped) < ends(new) {
            flipped
        } else {
            new
        };
        let (was, now) = (dist(old[0], old[1]), dist(new[0], new[1]));
        if (was - now).abs() > NEAR {
            out.push(format!("length {}", self.length_change(was, now)));
        }
        let (u, w) = (sub(old[1], old[0]), sub(new[1], new[0]));
        let turn = (u.x * w.y - u.y * w.x).atan2(u.x * w.x + u.y * w.y);
        // Small turns of a short line are within the length limit.
        let turned = turn.abs() * was.min(now) > NEAR * 2.;
        if turned {
            self.turned(turn, std::f64::consts::TAU, out);
        }
        let stayed = (0..2).any(|i| near(old[i], new[i], NEAR));
        if !stayed {
            let shift = dist(middle(&old), middle(&new));
            if shift > NEAR {
                out.push(format!("moved {}", self.format.difference(shift)));
            }
        }
        if out.is_empty() {
            out.push("moved slightly".to_owned());
        }
    }

    fn turned(&self, turn: f64, whole: f64, out: &mut Vec<String>) {
        let turn = turn - (turn / whole).round() * whole;
        let degrees = (turn.to_degrees().abs() * 10.).round() / 10.;
        if degrees >= 0.1 {
            out.push(format!("turned {} degrees", significant_text(degrees, 4)));
        }
    }

    /// A door follows its wall. Only report that it moved within the wall.
    fn along_wall(&self, a: PlanRef<'_>, b: PlanRef<'_>, out: &mut Vec<String>) {
        if self.follow(a.text(c"wallId")) != b.text(c"wallId") {
            out.push("moved to another wall".to_owned());
            return;
        }
        let walls = (
            self.before.outlines.wall(a.text(c"wallId")),
            self.after.outlines.wall(b.text(c"wallId")),
        );
        let (Some(old), Some(new)) = walls else {
            return;
        };
        let (x, y) = (a.num(c"offset"), b.num(c"offset"));
        let shift = dist(old.along(x), new.along(y));
        if (x - y).abs() <= NEAR || shift <= NEAR {
            return;
        }
        // The same place on a wall that was drawn from its other end.
        let from_end = dist(new.point(c"a"), new.point(c"b")) - y;
        if (x - from_end).abs() <= NEAR && dot(old.direction(), new.direction()) < 0. {
            return;
        }
        let amount = if dot(old.direction(), new.direction()) < 0. {
            shift
        } else {
            (x - y).abs()
        };
        out.push(format!(
            "moved {} along the wall",
            self.format.difference(amount)
        ));
    }

    /// The same value, give or take rounding.
    fn close(&self, a: PlanRef<'_>, b: PlanRef<'_>, depth: usize) -> bool {
        if a.same_value(b) || blank(a) && blank(b) {
            return true;
        }
        if a.kind() != b.kind() || depth > 32 {
            return false;
        }
        match a.kind() {
            NUMBER => {
                let (x, y) = (a.as_number(0.), b.as_number(0.));
                (x - y).abs() <= self.limit.min(1e-3 * x.abs().max(y.abs()).max(1.))
            }
            STRING => self.follow(a.as_text()) == b.as_text(),
            ARRAY => {
                a.count() == b.count()
                    && a.children()
                        .zip(b.children())
                        .all(|(a, b)| self.close(a, b, depth + 1))
            }
            OBJECT => {
                let same = |x: PlanRef<'_>, other: PlanRef<'_>, flip: bool| {
                    x.children().all(|x| {
                        x.key().is_none_or(|k| {
                            let y = other.field(k);
                            ignored(k)
                                || if flip {
                                    !y.is_null() || blank(x)
                                } else {
                                    self.close(x, y, depth + 1)
                                }
                        })
                    })
                };
                same(a, b, false) && same(b, a, true)
            }
            _ => false,
        }
    }

    pub(super) fn fields(
        &self,
        prefix: &str,
        a: PlanRef<'_>,
        b: PlanRef<'_>,
        depth: usize,
        skip: &dyn Fn(&CStr) -> bool,
        out: &mut Vec<String>,
    ) {
        let own = a.children().filter_map(|x| Some((x.key()?, x)));
        for (key, old) in own {
            if !ignored(key) && !skip(key) {
                self.field(prefix, key, old, b.field(key), depth, out);
            }
        }
        for new in b.children() {
            let Some(key) = new.key() else { continue };
            if !a.has(key) && !ignored(key) && !skip(key) {
                self.field(prefix, key, PlanRef::empty(), new, depth, out);
            }
        }
    }

    pub(super) fn field(
        &self,
        prefix: &str,
        key: &CStr,
        a: PlanRef<'_>,
        b: PlanRef<'_>,
        depth: usize,
        out: &mut Vec<String>,
    ) {
        let on = |x: PlanRef<'_>| match x.kind() {
            J_BOOL => x.scalar_number() != 0.,
            NIL => DEFAULT_ON.contains(&key),
            _ => false,
        };
        let logical = |x: PlanRef<'_>| matches!(x.kind(), J_BOOL | NIL);
        if logical(a) && logical(b) {
            if on(a) != on(b) {
                let state = if on(b) { "turned on" } else { "turned off" };
                out.push(format!("{prefix}{} {state}", label(&string(key))));
            }
            return;
        }
        if self.close(a, b, depth) {
            return;
        }
        let key = string(key);
        let name = format!("{prefix}{}", label(&key));
        let kind = if a.is_null() { b.kind() } else { a.kind() };
        let mixed = !a.is_null() && !b.is_null() && a.kind() != b.kind();
        if mixed {
            out.push(format!("{name} changed"));
            return;
        }
        match kind {
            NUMBER => {
                let (x, y) = (a.as_number(0.), b.as_number(0.));
                let words = if LENGTHS.contains(&key.as_str()) {
                    if (x - y).abs() <= self.limit {
                        return;
                    }
                    self.length_change(x, y)
                } else if key == "pitch" || key == "upperPitch" || key == "roofPitch" {
                    format!(
                        "{} in 12 to {} in 12",
                        significant_text(x, 4),
                        significant_text(y, 4)
                    )
                } else if COUNTS.contains(&key.as_str()) {
                    format!("{} to {}", significant_text(x, 6), significant_text(y, 6))
                } else {
                    "changed".to_owned()
                };
                if a.is_null() && words != "changed" {
                    let now = words.rsplit(" to ").next().unwrap_or_default();
                    out.push(format!("{name} set to {now}"));
                } else {
                    out.push(format!("{name} {words}"));
                }
            }
            STRING => self.text(&key, &name, a.as_text(), b.as_text(), out),
            ARRAY if a.count() != b.count() => {
                out.push(format!("{name}: {} to {}", items(a.count()), b.count()));
            }
            OBJECT if depth < DEPTH && a.count().max(b.count()) <= 200 => {
                let inner = format!("{name}: ");
                self.fields(&inner, a, b, depth + 1, &|_| false, out);
            }
            _ => out.push(format!("{name} changed")),
        }
    }

    fn text(&self, key: &str, name: &str, a: &CStr, b: &CStr, out: &mut Vec<String>) {
        let reference = (self.before.reference(key, a), self.after.reference(key, b));
        let is_id = key.ends_with("Id") || key.ends_with("aterial") || matches!(key, "def" | "from" | "to");
        let change = match reference {
            (Some(old), Some(new)) if old != new => format!("{old} to {new}"),
            (None, Some(new)) => format!("set to {new}"),
            (Some(old), None) if b.is_empty() => format!("cleared, was {old}"),
            // The same name on a copied row draws the same thing.
            (Some(_), Some(_)) => return,
            _ if is_id => "changed".to_owned(),
            _ if PROSE.contains(&key) => match (a.is_empty(), b.is_empty()) {
                (true, _) => format!("set to {}", quoted(b)),
                (_, true) => format!("cleared, was {}", quoted(a)),
                _ => format!("{} to {}", quoted(a), quoted(b)),
            },
            _ => {
                // Short codes such as `casement` read well as they are.
                let word = |text: &CStr| {
                    let text = string(text);
                    let fine = text.len() <= 24
                        && text.starts_with(|c: char| c.is_ascii_alphabetic())
                        && text.chars().filter(char::is_ascii_digit).count() <= 2;
                    fine.then(|| plain(&text))
                };
                match (word(a), word(b)) {
                    (Some(old), Some(new)) => format!("{old} to {new}"),
                    (None, Some(new)) if a.is_empty() => format!("set to {new}"),
                    (Some(old), None) if b.is_empty() => format!("cleared, was {old}"),
                    _ => "changed".to_owned(),
                }
            }
        };
        out.push(format!("{name} {change}"));
    }
}

fn items(count: i32) -> String {
    format!("{count} item{}", if count == 1 { "" } else { "s" })
}

/// Join details into one sentence of limited size.
pub(super) fn sentence(words: &[String]) -> String {
    let mut out = words
        .iter()
        .take(DETAILS)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    if words.len() > DETAILS {
        out.push_str(&format!("; and {} more", words.len() - DETAILS));
    }
    out
}
