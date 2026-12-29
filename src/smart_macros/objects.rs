//! What live macros can read: plan objects, rooms, schedules and project
//! details. Every number comes from the same calculation the plan, the
//! framing or the schedules already use.
use super::evaluate::{Fault, Value};
use crate::*;
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashMap,
    ffi::{CStr, CString},
    rc::{Rc, Weak},
};

/// Work one displayed text may cause. Each step is one small operation.
pub(super) const STEPS: usize = 20_000;
/// Results that took this many steps are kept until the plan changes.
const COSTLY: usize = 1_000;
const KEPT_RESULTS: usize = 2_048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Opening,
    Wall,
    Room,
    Object,
    Level,
    Roof,
    Slab,
    Beam,
    Stair,
    Member,
    Other,
    Layer,
    Project,
    Assembly,
}

impl Kind {
    fn of_group(group: &CStr) -> Self {
        match group.to_bytes() {
            b"openings" => Self::Opening,
            b"walls" => Self::Wall,
            b"roomTags" => Self::Room,
            b"objects" => Self::Object,
            b"roofPlanes" => Self::Roof,
            b"slabs" => Self::Slab,
            b"beams" => Self::Beam,
            b"stairs" => Self::Stair,
            b"framingMembers" => Self::Member,
            b"levels" => Self::Level,
            _ => Self::Other,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Opening => "Door or window",
            Self::Wall => "Wall",
            Self::Room => "Room",
            Self::Object => "Object",
            Self::Level => "Floor",
            Self::Roof => "Roof plane",
            Self::Slab => "Slab",
            Self::Beam => "Beam",
            Self::Stair => "Stairs",
            Self::Member => "Framing member",
            Self::Other => "Object",
            Self::Layer => "Wall layer",
            Self::Project => "Project",
            Self::Assembly => "Construction assembly",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Property {
    pub(super) name: &'static str,
    pub(super) label: &'static str,
    kinds: &'static [Kind],
    /// Names Chief uses for the same value.
    aliases: &'static [&'static str],
}

const fn property(
    name: &'static str,
    label: &'static str,
    kinds: &'static [Kind],
    aliases: &'static [&'static str],
) -> Property {
    Property {
        name,
        label,
        kinds,
        aliases,
    }
}

use self::Kind::{
    Assembly, Beam, Layer, Level, Member, Object, Opening, Other, Project, Roof, Room, Slab, Stair, Wall,
};

const ON_FLOOR: &[Kind] = &[
    Opening, Wall, Room, Object, Roof, Slab, Beam, Stair, Member, Other, Level,
];
const FRAMED_FLOOR: &[Kind] = &[Room, Slab, Wall, Object, Level];

pub(super) const PROPERTIES: [Property; 81] = [
    property("size", "Size", &[Opening, Object, Beam, Member], &["formatted_size"]),
    property(
        "name",
        "Name",
        &[Opening, Wall, Room, Object, Beam, Stair, Roof, Slab, Level, Layer, Other, Project, Assembly],
        &["object_name", "library_name", "room_name"],
    ),
    property("label", "Label", &[Opening, Object, Beam, Wall, Other], &["automatic_label", "label_text"]),
    property("type", "Type", &[Opening, Wall, Room, Object, Member, Assembly], &["type_name", "wall_type", "room_type"]),
    property("kind", "Kind", ON_FLOOR, &[]),
    property(
        "mark",
        "Schedule mark",
        &[Opening, Wall, Room, Assembly],
        &["schedule_number", "simple_schedule_number", "number", "callout_label"],
    ),
    property("width", "Width", &[Opening, Object, Beam, Stair, Member, Other], &[]),
    property("height", "Height", &[Opening, Wall, Object, Level], &[]),
    property("depth", "Depth", &[Object, Beam, Member, Other], &[]),
    property("length", "Length", &[Wall, Beam, Member, Other], &["layer_length"]),
    property("thickness", "Thickness", &[Wall, Roof, Slab, Layer, Assembly], &["wall_thickness"]),
    property("rough_opening", "Rough opening", &[Opening], &[]),
    property("rough_width", "Rough opening width", &[Opening], &["rough_opening_total_width", "rough_opening_width"]),
    property("rough_height", "Rough opening height", &[Opening], &["rough_opening_total_height", "rough_opening_height"]),
    property("rough_sill", "Rough sill height", &[Opening], &["rough_opening_bottom"]),
    property("rough_head", "Rough head height", &[Opening], &["rough_opening_top"]),
    property("sill", "Sill height", &[Opening], &["bottom_elevation", "sill_height", "elevation_bottom"]),
    property("head", "Head height", &[Opening], &["top_elevation", "head_height", "elevation_top"]),
    property("header", "Header size", &[Opening], &["header_type", "header_size"]),
    property("header_count", "Header boards", &[Opening], &["header_plies"]),
    property("header_thickness", "Header board thickness", &[Opening], &[]),
    property("header_depth", "Header depth", &[Opening], &["header_height"]),
    property("king_studs", "King studs per side", &[Opening], &["king_stud_count"]),
    property("jack_studs", "Trimmers per side", &[Opening], &["trimmer_count", "jack_stud_count"]),
    property("style", "Style", &[Opening], &[]),
    property("swing", "Swing", &[Opening], &["swing_side", "handing"]),
    property("glass", "Glass", &[Opening], &["glass_type"]),
    property("tempered", "Tempered glass", &[Opening], &["is_tempered"]),
    property("egress", "Egress", &[Opening], &["is_egress", "meets_egress"]),
    property("fire_door", "Fire door", &[Opening], &["is_fire_door"]),
    property("notes", "Schedule notes", &[Opening, Layer, Assembly], &["comment", "comments"]),
    property("u_factor", "U-factor", &[Opening], &["ufactor", "u_value"]),
    property("exterior", "Exterior", &[Opening, Wall], &["is_exterior"]),
    property("location", "Interior or exterior", &[Opening, Wall], &[]),
    property("wall", "Wall it is in", &[Opening], &["containing_wall"]),
    property("room", "Room it is in", &[Opening, Object], &["containing_room"]),
    property("layers", "Layers", &[Wall, Assembly], &["upper_layers", "wall_layers"]),
    property("framing", "Framing size and spacing", &[Wall, Roof, Layer], &[]),
    property("framing_size", "Framing size", &[Wall, Roof], &["stud_size", "rafter_size"]),
    property("framing_spacing", "Framing spacing", &[Wall, Roof], &["stud_spacing", "rafter_spacing"]),
    property("framing_depth", "Framing depth", &[Wall, Roof], &["stud_depth", "rafter_depth"]),
    property("footing_width", "Footing width", &[Wall, Slab], &[]),
    property("footing_depth", "Footing depth", &[Wall, Slab], &["footing_height"]),
    property("area", "Area", &[Wall, Room, Roof, Slab], &["internal_area", "surface_area"]),
    property("standard_area", "Standard area", &[Room], &[]),
    property("perimeter", "Perimeter", &[Room], &["internal_perimeter"]),
    property("dimensions", "Dimensions", &[Room], &["internal_dimensions", "room_dimensions"]),
    property("dimension1", "First dimension", &[Room], &["x"]),
    property("dimension2", "Second dimension", &[Room], &["y"]),
    property("ceiling_height", "Ceiling height", &[Room], &["finished_ceiling_height"]),
    property("ceiling_elevation", "Ceiling elevation", &[Room], &[]),
    property("floor_elevation", "Floor elevation", &[Room], &[]),
    property("elevation", "Elevation", &[Object, Level], &[]),
    property("volume", "Volume", &[Room, Slab], &[]),
    property("floor_finish", "Floor finish", &[Room], &[]),
    property("wall_finish", "Wall finish", &[Room], &[]),
    property("ceiling_finish", "Ceiling finish", &[Room], &[]),
    property("base_trim", "Base trim", &[Room], &[]),
    property("crown_trim", "Crown trim", &[Room], &[]),
    property("floor", "Floor", ON_FLOOR, &["floor_name"]),
    property("floor_framing", "Floor framing", FRAMED_FLOOR, &[]),
    property("floor_framing_size", "Floor joist size", FRAMED_FLOOR, &["joist_size"]),
    property("floor_framing_spacing", "Floor joist spacing", FRAMED_FLOOR, &["joist_spacing"]),
    property("ceiling_framing", "Ceiling framing", FRAMED_FLOOR, &[]),
    property("ceiling_framing_size", "Ceiling joist size", FRAMED_FLOOR, &[]),
    property("ceiling_framing_spacing", "Ceiling joist spacing", FRAMED_FLOOR, &[]),
    property("pitch", "Pitch", &[Roof], &[]),
    property("trusses", "Uses trusses", &[Roof], &[]),
    property("role", "Role", &[Member, Layer], &[]),
    property("material", "Material", &[Layer], &["material_name", "description"]),
    property("category", "Category", &[Object], &[]),
    property("assembly", "Construction assembly", &[Wall, Roof, Room, Level], &[]),
    property("r_value", "Nominal R-value", &[Layer, Assembly], &["rvalue"]),
    property("project", "Project name", &[Project], &["project_name", "job_name"]),
    property("client", "Client", &[Project], &["client_name"]),
    property("address", "Address", &[Project], &[]),
    property("designer", "Designer", &[Project], &["designer_name"]),
    property("company", "Company", &[Project], &["company_name"]),
    property("phone", "Phone", &[Project], &[]),
    property("date", "Date", &[Project], &[]),
    property("revision", "Revision", &[Project], &[]),
];

/// The app's own name for a property, whichever name was used.
pub(super) fn canonical(name: &str) -> Option<&'static str> {
    PROPERTIES
        .iter()
        .find(|p| p.name == name)
        .or_else(|| PROPERTIES.iter().find(|p| p.aliases.contains(&name)))
        .map(|p| p.name)
}

/// Kinds of object that have a property, as the `kind` property names them.
/// Chief names such as wall_type say which object they belong to.
pub(super) fn kinds_with(name: &str) -> Vec<&'static str> {
    let Some(property) = canonical(name).and_then(|n| PROPERTIES.iter().find(|p| p.name == n))
    else {
        return Vec::new();
    };
    let own = |kind: &Kind| match name.split_once('_') {
        Some(("wall", _)) => *kind == Wall,
        Some(("room", _)) => *kind == Room,
        _ => !matches!(kind, Layer | Project),
    };
    let mut names = Vec::new();
    for kind in property.kinds.iter().filter(|kind| own(kind)) {
        let labels: &[&str] = if *kind == Opening {
            &["Door", "Window", "Opening"]
        } else {
            &[kind.label()]
        };
        for label in labels {
            if !names.contains(label) {
                names.push(*label);
            }
        }
    }
    names
}

/// Properties that are lengths, areas or volumes.
pub(super) fn measured(name: &str) -> bool {
    matches!(
        name,
        "width"
            | "height"
            | "depth"
            | "length"
            | "thickness"
            | "sill"
            | "head"
            | "header_thickness"
            | "perimeter"
            | "dimension1"
            | "dimension2"
            | "ceiling_height"
            | "elevation"
            | "volume"
    ) || (name.starts_with("rough_") && name != "rough_opening")
        || ["_depth", "_width", "_spacing", "_elevation", "area"]
            .iter()
            .any(|end| name.ends_with(end))
}

/// Properties to offer for one kind of object.
pub(super) fn offered(kind: Kind) -> impl Iterator<Item = &'static Property> {
    PROPERTIES.iter().filter(move |p| p.kinds.contains(&kind))
}

/// Schedule names in expressions, and the schedules behind them.
pub(super) const SCHEDULES: [(&str, &CStr, &str); 15] = [
    ("door", c"door-schedule", "Doors"),
    ("window", c"window-schedule", "Windows"),
    ("room", c"room-schedule", "Rooms"),
    ("wall", c"wall-schedule", "Walls"),
    ("cabinet", c"cabinet-schedule", "Cabinets"),
    ("furniture", c"furniture-schedule", "Furniture"),
    ("fixture", c"fixtures", "Fixtures"),
    ("plumbing", c"plumbing-fixture-schedule", "Plumbing fixtures"),
    ("hvac", c"hvac-schedule", "HVAC"),
    ("electrical", c"electrical-schedule", "Electrical"),
    ("framing", c"framing", "Framing"),
    ("plant", c"plants", "Plants"),
    ("note", c"note-schedule", "Notes"),
    ("finish", c"room-finish-schedule", "Room finishes"),
    ("assembly", c"assembly-schedule", "Assemblies"),
];

pub(super) fn schedule_key(name: &str) -> Option<&'static CStr> {
    let name = name.trim().to_ascii_lowercase();
    SCHEDULES
        .iter()
        .find(|(short, key, _)| {
            *short == name
                || name.strip_suffix('s') == Some(short)
                || key.to_bytes() == name.as_bytes()
        })
        .map(|&(_, key, _)| key)
}

/// The kind of drawing a text is shown in, which macros read as `view`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum View {
    #[default]
    Plan,
    Elevation,
    Section,
}

thread_local! {
    static VIEW: Cell<View> = const { Cell::new(View::Plan) };
}

impl View {
    pub(crate) const ALL: [Self; 3] = [Self::Plan, Self::Elevation, Self::Section];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Elevation => "elevation",
            Self::Section => "section",
        }
    }

    /// Text shown until the guard drops belongs to this kind of drawing.
    pub(crate) fn enter(self) -> ViewScope {
        ViewScope(VIEW.replace(self))
    }
}

/// Restores the kind of drawing that was shown before.
#[must_use]
pub(crate) struct ViewScope(View);

impl Drop for ViewScope {
    fn drop(&mut self) {
        VIEW.set(self.0);
    }
}

/// One detected room. Rooms without a tag still have a size.
pub(super) struct RoomFact {
    tag: CString,
    name: CString,
    ring: Vec<V>,
    area: f64,
    standard_area: f64,
    perimeter: f64,
    ceiling: f64,
}

impl RoomFact {
    fn contains(&self, p: V) -> bool {
        // SAFETY: the pointer and length describe this live ring, which is
        // only read.
        unsafe { inside(p, self.ring.as_ptr().cast_mut(), self.ring.len() as i32) }
    }
}

#[derive(Clone)]
pub(super) struct Thing<'a> {
    pub(super) kind: Kind,
    pub(super) row: PlanRef<'a>,
    room: Option<(Rc<Vec<RoomFact>>, usize)>,
}

impl<'a> Thing<'a> {
    pub(super) fn new(kind: Kind, row: PlanRef<'a>) -> Self {
        Self {
            kind,
            row,
            room: None,
        }
    }
    fn fact(&self) -> Option<&RoomFact> {
        self.room.as_ref().map(|(rooms, i)| &rooms[*i])
    }
    /// Corners of a detected room.
    pub(super) fn ring(&self) -> &[V] {
        self.fact().map_or(&[], |fact| &fact.ring)
    }
    pub(super) fn ceiling(&self) -> f64 {
        self.fact().map_or(0., |fact| fact.ceiling)
    }
}

/// One row of a schedule, as the drawing's own schedule shows it.
#[derive(Clone)]
pub(super) struct Record {
    pub(super) key: &'static CStr,
    rows: Rc<json::Owned>,
    index: i32,
}

impl Record {
    fn view(&self) -> PlanRef<'_> {
        self.rows.view().at(self.index)
    }
    fn quantity(&self) -> f64 {
        self.view().number(c"qty", 1.)
    }
    pub(super) fn mark(&self) -> String {
        cell(self.view(), mark_field(self.key))
    }
}

fn mark_field(key: &CStr) -> &'static CStr {
    match key.to_bytes() {
        b"door-schedule" | b"window-schedule" | b"hvac-schedule" | b"plumbing-fixture-schedule"
        | b"assembly-schedule" => {
            c"mark"
        }
        b"cabinet-schedule" => c"label",
        b"electrical-schedule" => c"symbol",
        b"framing" => c"member",
        b"plants" => c"name",
        _ => c"no",
    }
}

fn cell(row: PlanRef<'_>, key: &CStr) -> String {
    if row.field(key).kind() == NUMBER {
        super::language::plain_number(row.num(key)).into_owned()
    } else {
        row.text(key).to_string_lossy().into_owned()
    }
}

/// Room and schedule facts of one plan at one moment.
pub(crate) struct Facts {
    rows: RefCell<HashMap<&'static CStr, Rc<json::Owned>>>,
    rooms: RefCell<HashMap<CString, Rc<Vec<RoomFact>>>>,
    results: RefCell<HashMap<(CString, CString, View, u64), String>>,
    /// Object labels by template, view and object.
    pub(super) labels: RefCell<HashMap<(View, u64, u64), Rc<str>>>,
    sum: bool,
    pub(super) active: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Moment {
    plan: *const Json,
    instance: u32,
    revision: u64,
    /// Undo and redo change the step without a new revision.
    step: Option<u64>,
    sum: bool,
}

/// Tells whether facts are still the ones something was made from.
#[derive(Clone)]
pub(crate) struct FactsMark(Weak<Facts>);

impl PartialEq for FactsMark {
    fn eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

/// Drop the facts of a drawing that stops being the open one. Another
/// drawing can get the same address later.
pub(crate) fn forget_facts(plan: *const Json) {
    OPEN.with_borrow_mut(|open| {
        open.take_if(|(moment, _)| moment.plan == plan);
    });
}

thread_local! {
    /// Facts of the open plan, replaced as a whole at its next change.
    static OPEN: RefCell<Option<(Moment, Rc<Facts>)>> = const { RefCell::new(None) };
    /// Schedules being built. Notes inside them share the same facts and may
    /// not ask for the same schedule again.
    static BUILDING: RefCell<Vec<(*const Json, &'static CStr, Rc<Facts>)>> =
        const { RefCell::new(Vec::new()) };
}

impl Facts {
    fn new(sum: bool, active: bool) -> Rc<Self> {
        Rc::new(Self {
            rows: RefCell::default(),
            rooms: RefCell::default(),
            results: RefCell::default(),
            labels: RefCell::default(),
            sum,
            active,
        })
    }

    pub(super) fn mark(self: &Rc<Self>) -> FactsMark {
        FactsMark(Rc::downgrade(self))
    }

    fn of(plan: PlanRef<'_>) -> Rc<Self> {
        let shared = BUILDING.with_borrow(|list| {
            list.iter()
                .find(|(root, ..)| *root == plan.as_ptr())
                .map(|(_, _, facts)| facts.clone())
        });
        if let Some(facts) = shared {
            return facts;
        }
        if !editor_available() || rendering_copy() {
            return Self::new(true, false);
        }
        let editor = app();
        // SAFETY: the editor thread owns the preferences and only reads here.
        let sum = sum_openings(unsafe { PlanRef::from_raw(editor.prefs.get()) });
        let doc = editor.doc.get();
        if plan.is_null() || doc.plan.cast_const() != plan.as_ptr() {
            return Self::new(sum, false);
        }
        let moment = Moment {
            plan: plan.as_ptr(),
            instance: doc.instance,
            revision: doc.revision,
            step: doc.current_step().map(|step| step.revision),
            sum,
        };
        OPEN.with_borrow_mut(|open| match open {
            Some((at, facts)) if *at == moment => facts.clone(),
            _ => {
                let facts = Self::new(sum, true);
                *open = Some((moment, facts.clone()));
                facts
            }
        })
    }

    fn rooms(&self, plan: PlanRef<'_>, lib: PlanRef<'_>, level: &CStr) -> Rc<Vec<RoomFact>> {
        if let Some(rooms) = self.rooms.borrow().get(level) {
            return rooms.clone();
        }
        let floor = plan.field(c"levels").find_id(level);
        let faces = DetectedFaces::new(plan, level);
        let profiles = RoomProfiles::new(lib, lib, plan);
        let rooms: Vec<_> = faces
            .rooms()
            .iter()
            .enumerate()
            .map(|(i, room)| {
                let tag = plan.field(c"roomTags").resolve_child(room.tag);
                let ring = faces.corners(i).to_vec();
                let perimeter = (0..ring.len())
                    .map(|j| dist(ring[j], ring[(j + 1) % ring.len()]))
                    .sum();
                RoomFact {
                    tag: tag.id().to_owned(),
                    name: profiles.room_name(tag).to_owned(),
                    area: room.area,
                    standard_area: room.standard_area,
                    perimeter,
                    ceiling: detected_ceiling(plan, &faces, i as i32, floor.num(c"height")),
                    ring,
                }
            })
            .collect();
        let rooms = Rc::new(rooms);
        self.rooms
            .borrow_mut()
            .insert(level.to_owned(), rooms.clone());
        rooms
    }

    fn records(
        self: &Rc<Self>,
        plan: PlanRef<'_>,
        lib: PlanRef<'_>,
        key: &'static CStr,
    ) -> Result<Rc<json::Owned>, Fault> {
        if let Some(rows) = self.rows.borrow().get(key) {
            return Ok(rows.clone());
        }
        struct Building;
        impl Drop for Building {
            fn drop(&mut self) {
                BUILDING.with_borrow_mut(|list| list.pop());
            }
        }
        BUILDING.with_borrow_mut(|list| {
            if list
                .iter()
                .any(|(root, name, _)| *root == plan.as_ptr() && *name == key)
            {
                return Err(Fault::Circular);
            }
            list.push((plan.as_ptr(), key, self.clone()));
            Ok(())
        })?;
        let _building = Building;
        // Schedules are shared by every view, so they read the same in each.
        let _view = View::Plan.enter();
        let rows = Rc::new(schedule_records(lib, plan, key, self.sum));
        self.rows.borrow_mut().insert(key, rows.clone());
        Ok(rows)
    }
}

/// Everything shared by the macros of one displayed text.
pub(crate) struct Session {
    pub(super) view: View,
    steps: Cell<usize>,
    pub(super) depth: Cell<usize>,
    /// Live macros being worked out, to stop one that leads back to itself.
    active: RefCell<Vec<CString>>,
    facts: OnceCell<Rc<Facts>>,
}

impl Session {
    pub(crate) fn new() -> Rc<Self> {
        Self::in_view(VIEW.get())
    }

    pub(super) fn in_view(view: View) -> Rc<Self> {
        Rc::new(Self {
            view,
            steps: Cell::new(STEPS),
            depth: Cell::new(0),
            active: RefCell::default(),
            facts: OnceCell::new(),
        })
    }

    /// Fresh limits for the next text of the same plan.
    pub(crate) fn renewed(&self) -> Rc<Self> {
        let next = Self::in_view(self.view);
        if let Some(facts) = self.facts.get() {
            let _ = next.facts.set(facts.clone());
        }
        next
    }

    pub(super) fn spend(&self, steps: usize) -> Result<(), Fault> {
        match self.steps.get().checked_sub(steps.max(1)) {
            Some(left) => {
                self.steps.set(left);
                Ok(())
            }
            None => {
                self.steps.set(0);
                Err(Fault::TooComplex)
            }
        }
    }

    /// Run one live macro unless it is already running.
    pub(super) fn enter<T>(
        &self,
        name: &CStr,
        run: impl FnOnce() -> Result<T, Fault>,
    ) -> Result<T, Fault> {
        if self.active.borrow().iter().any(|n| n.as_c_str() == name) {
            return Err(Fault::Circular);
        }
        self.active.borrow_mut().push(name.to_owned());
        let result = run();
        self.active.borrow_mut().pop();
        result
    }

    pub(super) fn running(&self) -> bool {
        !self.active.borrow().is_empty()
    }
}

/// The plan, note and object around one live macro.
pub(super) struct World<'a> {
    pub(super) plan: PlanRef<'a>,
    pub(super) lib: PlanRef<'a>,
    pub(super) macros: PlanRef<'a>,
    pub(super) level: &'a CStr,
    pub(super) note: PlanRef<'a>,
    /// The object chosen for the macro itself, if any.
    pub(super) bound: PlanRef<'a>,
    /// The object an automatic label describes.
    pub(super) fixed: Option<Thing<'a>>,
    pub(super) session: Rc<Session>,
}

fn text(value: &CStr) -> Value<'static> {
    Value::Text(value.to_string_lossy().into_owned())
}

fn owned<'a>(value: impl Into<String>) -> Value<'a> {
    Value::Text(value.into())
}

fn length_of<'a>(inches: f64) -> Value<'a> {
    Value::Measure(inches, 1)
}

/// Where the arrow of a callout or leader points.
fn arrow(note: PlanRef<'_>) -> Option<V> {
    if note.has(c"tip") {
        return Some(note.point(c"tip"));
    }
    let points = note.field(c"leaders").at(0).field(c"pts");
    (points.count() > 0).then(|| points.at(points.count() - 1).xy())
}

impl<'a> World<'a> {
    pub(super) fn facts(&self) -> &Rc<Facts> {
        self.session.facts.get_or_init(|| Facts::of(self.plan))
    }

    pub(super) fn lengths(&self) -> LengthFormat {
        LengthFormat::of(self.plan)
    }

    pub(super) fn metric(&self) -> bool {
        plan_units(self.plan) >= MM
    }

    /// Keep the result of an expensive macro until the next change.
    pub(super) fn remembered(&self, name: &CStr, run: impl FnOnce() -> String) -> String {
        let own = self
            .macros
            .same_node(self.plan.settings().field(c"textMacros"));
        if self.session.running() || !own || !self.facts().active {
            return run();
        }
        let stamp = self.note.stamp(self.bound.stamp(0));
        let key = (name.to_owned(), self.level.to_owned(), self.session.view, stamp);
        if let Some(text) = self.facts().results.borrow().get(&key) {
            return text.clone();
        }
        let before = self.session.steps.get();
        let result = run();
        if before - self.session.steps.get().min(before) >= COSTLY {
            let mut results = self.facts().results.borrow_mut();
            if results.len() >= KEPT_RESULTS {
                results.clear();
            }
            results.insert(key, result.clone());
        }
        result
    }

    /// The object a stored link points to.
    pub(super) fn linked(&self, target: PlanRef<'_>) -> Result<Thing<'a>, Fault> {
        let (group, row) = target_row(self.plan, target).ok_or(Fault::MissingObject)?;
        Ok(self.thing(group, row))
    }

    pub(super) fn thing(&self, group: &CStr, row: PlanRef<'a>) -> Thing<'a> {
        let mut thing = Thing::new(Kind::of_group(group), row);
        if thing.kind == Kind::Room {
            let rooms = self.rooms(row.text(c"levelId"));
            let index = rooms
                .iter()
                .position(|r| !r.tag.is_empty() && r.tag.as_c_str() == row.id());
            thing.room = index.map(|i| (rooms, i));
        }
        thing
    }

    fn rooms(&self, level: &CStr) -> Rc<Vec<RoomFact>> {
        self.facts().rooms(self.plan, self.lib, level)
    }

    /// Every detected room of one floor, with or without a tag.
    pub(super) fn all_rooms(&self, level: &CStr) -> Vec<Thing<'a>> {
        let rooms = self.rooms(level);
        (0..rooms.len()).map(|i| self.detected(&rooms, i)).collect()
    }

    fn detected(&self, rooms: &Rc<Vec<RoomFact>>, index: usize) -> Thing<'a> {
        let tag = &rooms[index].tag;
        let row = if tag.is_empty() {
            PlanRef::empty()
        } else {
            self.plan.field(c"roomTags").find_id(tag)
        };
        Thing {
            kind: Kind::Room,
            row,
            room: Some((rooms.clone(), index)),
        }
    }

    /// The object this macro describes.
    pub(super) fn subject(&self) -> Result<Thing<'a>, Fault> {
        if !self.bound.is_null() {
            return self.linked(self.bound);
        }
        if let Some(thing) = &self.fixed {
            return Ok(thing.clone());
        }
        let target = self.note.field(c"target");
        if !target.id().is_empty() {
            return self.linked(target);
        }
        arrow(self.note)
            .and_then(|tip| self.thing_at(self.note.text(c"levelId"), tip))
            .ok_or(Fault::NeedsObject)
    }

    /// The object under an arrow: openings first, then furniture and
    /// fixtures, walls, and finally the room.
    pub(super) fn thing_at(&self, level: &CStr, tip: V) -> Option<Thing<'a>> {
        let walls = self.plan.field(c"walls");
        let on_line = |wall: PlanRef<'a>, slack: f64| {
            let near = closest(tip, wall.point(c"a"), wall.point(c"b"));
            dist(tip, near) <= wall.num(c"thickness") * 0.5 + slack
        };
        for opening in self.plan.field(c"openings").children() {
            let wall = walls.find_id(opening.text(c"wallId"));
            if wall.is_null() || !wall.is(c"levelId", level) || !on_line(wall, 3.) {
                continue;
            }
            let along = dot(sub(tip, wall.point(c"a")), unit(wall.direction()));
            if fabs(along - opening.num(c"offset")) <= opening.num(c"width") * 0.5 + 1. {
                return Some(Thing::new(Kind::Opening, opening));
            }
        }
        let object = self
            .plan
            .field(c"objects")
            .children()
            .filter(|o| o.is(c"levelId", level))
            .filter(|o| {
                let away = rotate(sub(tip, o.xy()), -o.num(c"rotation"));
                fabs(away.x) <= o.num(c"width") * 0.5 + 1.
                    && fabs(away.y) <= o.num(c"depth") * 0.5 + 1.
            })
            .min_by(|a, b| {
                let area = |o: &PlanRef<'_>| o.num(c"width") * o.num(c"depth");
                area(a).total_cmp(&area(b))
            });
        if let Some(object) = object {
            return Some(Thing::new(Kind::Object, object));
        }
        let wall = walls
            .children()
            .find(|w| w.is(c"levelId", level) && on_line(*w, 1.));
        if let Some(wall) = wall {
            return Some(Thing::new(Kind::Wall, wall));
        }
        self.room_at(level, tip)
    }

    pub(super) fn room_at(&self, level: &CStr, p: V) -> Option<Thing<'a>> {
        let rooms = self.rooms(level);
        let index = rooms.iter().position(|r| r.contains(p))?;
        Some(self.detected(&rooms, index))
    }

    fn records(&self, key: &'static CStr) -> Result<Rc<json::Owned>, Fault> {
        self.facts().records(self.plan, self.lib, key)
    }

    /// The row with this mark in one schedule.
    pub(super) fn record(
        &self,
        key: &'static CStr,
        mark: &str,
    ) -> Result<Option<Record>, Fault> {
        let rows = self.records(key)?;
        self.session
            .spend(rows.view().count().max(0) as usize / 8)?;
        let field = mark_field(key);
        let wanted = mark.trim();
        let index = rows
            .view()
            .children()
            .position(|row| cell(row, field).trim().eq_ignore_ascii_case(wanted));
        Ok(index.map(|i| Record {
            key,
            rows: rows.clone(),
            index: i as i32,
        }))
    }

    /// Rows, total quantity, or the sum of one number column.
    pub(super) fn rows(&self, key: &'static CStr) -> Result<f64, Fault> {
        Ok(f64::from(self.records(key)?.view().count()))
    }
    pub(super) fn quantity(&self, key: &'static CStr) -> Result<f64, Fault> {
        let rows = self.records(key)?;
        let field = if key == c"electrical-schedule" {
            c"total"
        } else if key == c"framing" {
            c"count"
        } else {
            c"qty"
        };
        Ok(rows.view().children().map(|r| r.number(field, 1.)).sum())
    }
    pub(super) fn total(&self, key: &'static CStr, column: &str) -> Result<Value<'a>, Fault> {
        let rows = self.records(key)?;
        self.session
            .spend(rows.view().count().max(0) as usize / 8)?;
        let mut sum = 0.;
        let mut dimension = 0;
        for index in 0..rows.view().count() {
            let record = Record {
                key,
                rows: rows.clone(),
                index,
            };
            match self.record_field(&record, column)? {
                Value::Number(n) => sum += n,
                Value::Measure(n, d) => {
                    // Openings that share a row count once each.
                    let times = if matches!(key.to_bytes(), b"door-schedule" | b"window-schedule") {
                        record.quantity()
                    } else {
                        1.
                    };
                    sum += n * times;
                    dimension = d;
                }
                Value::Nothing => {}
                _ => return Err(Fault::Mistake(format!("{column} is not a number"))),
            }
        }
        Ok(if dimension == 0 {
            Value::Number(sum)
        } else {
            Value::Measure(sum, dimension)
        })
    }

    /// One value of a schedule row. Measured values come from the object the
    /// row describes, so they are exact rather than read back from text.
    pub(super) fn record_field(&self, record: &Record, name: &str) -> Result<Value<'a>, Fault> {
        let row = record.view();
        let opening = matches!(record.key.to_bytes(), b"door-schedule" | b"window-schedule");
        let unavailable = || Fault::Unavailable(name.to_owned());
        match name {
            "mark" | "number" | "schedule_number" => return Ok(owned(record.mark())),
            "quantity" | "qty" | "count" if row.has(c"qty") || opening => {
                return Ok(Value::Number(record.quantity()))
            }
            "width" if opening => return Ok(length_of(row.num(c"_width"))),
            "height" if opening => return Ok(length_of(row.num(c"_height"))),
            "type" if opening => return Ok(text(row.text(c"style"))),
            "sill" | "head" | "top" if opening && !row.has(c"sill") && name != "head" => {
                return Err(unavailable())
            }
            _ => {}
        }
        let thing = self.record_thing(record);
        let measured = matches!(
            name,
            "sill" | "top" | "head" | "thickness" | "height" | "width" | "depth"
        );
        if let Some(thing) = thing.as_ref().filter(|_| measured) {
            let name = if name == "top" { "head" } else { name };
            if let Ok(value) = self.property(thing, name) {
                return Ok(value);
            }
        }
        let key = CString::new(name).map_err(|_| unavailable())?;
        if !name.starts_with('_') && row.has(&key) {
            let field = row.field(&key);
            if field.kind() == NUMBER {
                let n = field.scalar_number();
                return Ok(match name {
                    "area" => Value::Measure(n, 2),
                    "length" | "perimeter" | "ceiling" => Value::Measure(n, 1),
                    _ => Value::Number(n),
                });
            }
            return Ok(text(row.text(&key)));
        }
        match thing {
            Some(thing) => self.property(&thing, name),
            None => Err(unavailable()),
        }
    }

    fn record_thing(&self, record: &Record) -> Option<Thing<'a>> {
        let row = record.view();
        match record.key.to_bytes() {
            b"door-schedule" | b"window-schedule" => {
                let id = row.field(c"refs").at(0).as_text();
                let item = self.plan.field(c"openings").find_id(id);
                (!item.is_null()).then(|| Thing::new(Kind::Opening, item))
            }
            b"wall-schedule" => {
                let item = self.plan.field(c"walls").at(row.num(c"_index") as i32);
                (!item.is_null()).then(|| Thing::new(Kind::Wall, item))
            }
            b"room-schedule" | b"room-finish-schedule" => {
                let item = self.plan.field(c"roomTags").find_id(row.text(c"_id"));
                (!item.is_null() && !item.id().is_empty()).then(|| self.thing(c"roomTags", item))
            }
            b"assembly-schedule" => {
                let item = self.plan.field(c"assemblies").find_id(row.text(c"_id"));
                (!item.is_null() && !row.text(c"mark").is_empty())
                    .then(|| Thing::new(Kind::Assembly, item))
            }
            _ => None,
        }
    }

    /// The schedule row that describes an opening, wall or room.
    fn own_record(&self, thing: &Thing<'a>) -> Result<Record, Fault> {
        let (key, id): (&'static CStr, &CStr) = match thing.kind {
            Kind::Opening if thing.row.is(c"kind", c"window") => {
                (c"window-schedule", thing.row.id())
            }
            Kind::Opening => (c"door-schedule", thing.row.id()),
            Kind::Wall => (c"wall-schedule", thing.row.id()),
            Kind::Room => (c"room-schedule", thing.row.id()),
            _ => return Err(Fault::Unavailable("mark".into())),
        };
        let rows = self.records(key)?;
        self.session
            .spend(rows.view().count().max(0) as usize / 8)?;
        let wall = f64::from(
            self.plan
                .field(c"walls")
                .child_index(thing.row.as_ptr().cast_mut())
                .unwrap_or(-1),
        );
        let part = |r: &CStr| {
            r.to_bytes()
                .strip_prefix(id.to_bytes())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(b"#"))
        };
        let index = rows.view().children().position(|row| match thing.kind {
            Kind::Wall => row.num(c"_index") == wall,
            Kind::Room => !id.is_empty() && row.is(c"_id", id),
            _ => row.field(c"refs").children().any(|r| part(r.as_text())),
        });
        let index = index.ok_or_else(|| Fault::Unavailable("schedule row".into()))?;
        Ok(Record {
            key,
            rows,
            index: index as i32,
        })
    }

    fn own_cell(&self, thing: &Thing<'a>, field: &CStr) -> Result<Value<'a>, Fault> {
        let record = self.own_record(thing)?;
        Ok(owned(cell(record.view(), field)))
    }

    fn level_of(&self, thing: &Thing<'a>) -> PlanRef<'a> {
        if thing.kind == Kind::Level {
            return thing.row;
        }
        let id = if thing.kind == Kind::Opening {
            let wall = self
                .plan
                .field(c"walls")
                .find_id(thing.row.text(c"wallId"));
            wall.text(c"levelId")
        } else if thing.row.is_null() {
            self.level
        } else {
            thing.row.text(c"levelId")
        };
        self.plan.field(c"levels").find_id(id)
    }

    fn framing_text(&self, size: &CStr, spacing: f64) -> Value<'a> {
        owned(format!(
            "{} @ {} O.C.",
            size.to_string_lossy(),
            self.lengths().text(spacing)
        ))
    }

    /// The text a whole object stands for.
    pub(super) fn display(&self, thing: &Thing<'a>) -> Result<String, Fault> {
        let name = match thing.kind {
            Kind::Opening | Kind::Beam | Kind::Member => "size",
            Kind::Wall => "type",
            Kind::Layer => "material",
            _ => "name",
        };
        match self.property(thing, name)? {
            Value::Text(text) => Ok(text),
            _ => Err(Fault::Unavailable(name.to_owned())),
        }
    }

    pub(super) fn property(&self, thing: &Thing<'a>, name: &str) -> Result<Value<'a>, Fault> {
        self.session.spend(4)?;
        let unavailable = || Fault::Unavailable(name.to_owned());
        let name = canonical(name).ok_or_else(unavailable)?;
        if let Some(value) = self.note_property(thing, name) {
            return value;
        }
        let row = thing.row;
        let stored = |key: &CStr| {
            if row.field(key).kind() == NUMBER {
                Ok(length_of(row.num(key)))
            } else {
                Err(unavailable())
            }
        };
        match name {
            "floor" if thing.kind != Kind::Layer && thing.kind != Kind::Project => {
                let level = self.level_of(thing);
                return if level.is_null() {
                    Err(unavailable())
                } else {
                    Ok(Value::Thing(Thing::new(Kind::Level, level)))
                };
            }
            "floor_framing" | "floor_framing_size" | "floor_framing_spacing"
            | "ceiling_framing" | "ceiling_framing_size" | "ceiling_framing_spacing" => {
                let level = self.level_of(thing);
                if level.is_null() || matches!(thing.kind, Kind::Layer | Kind::Project) {
                    return Err(unavailable());
                }
                let ceiling = name.starts_with("ceiling");
                let (stock, spacing) = platform_framing(self.plan, level, ceiling);
                return Ok(if name.ends_with("_size") {
                    text(stock.name())
                } else if name.ends_with("_spacing") {
                    length_of(spacing)
                } else {
                    self.framing_text(stock.name(), spacing)
                });
            }
            "assembly" if matches!(thing.kind, Kind::Wall | Kind::Roof | Kind::Room | Kind::Level) => {
                let wall = (thing.kind == Kind::Wall).then_some(row);
                let level = self.level_of(thing);
                let found =
                    construction::assembly_of(self.plan, wall, level, thing.kind == Kind::Roof);
                return if found.is_null() {
                    Err(unavailable())
                } else {
                    Ok(Value::Thing(Thing::new(Kind::Assembly, found)))
                };
            }
            "kind" => {
                return Ok(match thing.kind {
                    Kind::Opening if row.is(c"kind", c"window") => owned("Window"),
                    Kind::Opening if row.is(c"kind", c"door") => owned("Door"),
                    Kind::Opening => owned("Opening"),
                    Kind::Layer => owned(construction::layer_label(self.plan, row)),
                    kind => owned(kind.label()),
                })
            }
            _ => {}
        }
        match thing.kind {
            Kind::Opening => self.opening_property(thing, name).unwrap_or_else(|| Err(unavailable())),
            Kind::Wall => self.wall_property(thing, name).unwrap_or_else(|| Err(unavailable())),
            Kind::Room => self.room_property(thing, name).unwrap_or_else(|| Err(unavailable())),
            Kind::Object => {
                let definition = catalog_definition(self.lib, row);
                match name {
                    "name" | "label" | "type" => {
                        let label = row.text(c"label");
                        Ok(text(if label.is_empty() || name == "type" {
                            definition.text(c"name")
                        } else {
                            label
                        }))
                    }
                    "category" => Ok(text(definition.text(c"category"))),
                    "size" => {
                        let format = self.lengths();
                        let mut size = format!(
                            "{} \u{d7} {}",
                            format.text(row.num(c"width")),
                            format.text(row.num(c"depth"))
                        );
                        if row.num(c"height") > 0. {
                            size.push_str(&format!(" \u{d7} {}", format.text(row.num(c"height"))));
                        }
                        Ok(owned(size))
                    }
                    "room" => self
                        .room_at(row.text(c"levelId"), row.xy())
                        .map(Value::Thing)
                        .ok_or_else(unavailable),
                    "width" => stored(c"width"),
                    "depth" => stored(c"depth"),
                    "height" => stored(c"height"),
                    "elevation" => Ok(length_of(row.num(c"elevation"))),
                    _ => Err(unavailable()),
                }
            }
            Kind::Level => match name {
                "name" => Ok(text(row.text(c"name"))),
                "elevation" => Ok(length_of(row.num(c"elevation"))),
                "height" => Ok(length_of(row.num(c"height"))),
                _ => Err(unavailable()),
            },
            Kind::Roof => {
                let (stock, spacing, trusses) = roof_framing(self.plan, row);
                match name {
                    "name" => Ok(owned("Roof plane")),
                    "pitch" => Ok(Value::Number(row.num(c"pitch"))),
                    "thickness" => stored(c"thickness"),
                    "area" => Ok(Value::Measure(roof_surface_area(row), 2)),
                    "trusses" => Ok(Value::Flag(trusses)),
                    "framing" => Ok(self.framing_text(stock.name(), spacing)),
                    "framing_size" => Ok(text(stock.name())),
                    "framing_spacing" => Ok(length_of(spacing)),
                    "framing_depth" => Ok(length_of(stock.depth())),
                    _ => Err(unavailable()),
                }
            }
            Kind::Slab => {
                let footing = row.field(c"footing");
                match name {
                    "name" => Ok(owned("Slab")),
                    "thickness" => Ok(length_of(row.number(c"thickness", 4.))),
                    "area" => Ok(Value::Measure(slab_measures(self.plan, row).area, 2)),
                    "volume" => Ok(Value::Measure(slab_measures(self.plan, row).volume, 3)),
                    "footing_width" if footing.num(c"width") > 0. => {
                        Ok(length_of(footing.num(c"width")))
                    }
                    "footing_depth" if footing.num(c"depth") > 0. => {
                        Ok(length_of(footing.num(c"depth")))
                    }
                    _ => Err(unavailable()),
                }
            }
            Kind::Beam => match name {
                "size" => Ok(text(&beam_description(row, false))),
                "name" | "label" => Ok(text(&beam_description(row, true))),
                "length" => Ok(length_of(length(row.direction()))),
                "width" => stored(c"width"),
                "depth" => stored(c"depth"),
                _ => Err(unavailable()),
            },
            Kind::Stair => match name {
                "name" => Ok(owned("Stairs")),
                "width" => stored(c"width"),
                _ => Err(unavailable()),
            },
            Kind::Member => {
                let member = FrameMember::read(self.plan, row).ok_or_else(unavailable)?;
                let timber = member.native();
                match name {
                    "size" => Ok(text(member.size)),
                    "type" | "role" => Ok(text(member.role)),
                    "length" => Ok(length_of(member_length(&timber))),
                    "width" => Ok(length_of(timber.width)),
                    "depth" => Ok(length_of(timber.depth)),
                    _ => Err(unavailable()),
                }
            }
            Kind::Layer => match name {
                "name" | "material" => {
                    let material = material_named(self.lib, self.plan, row.text(c"material"));
                    let label = [row.text(c"name"), material.text(c"name"), row.text(c"material")];
                    // Loading gives a layer without a material the default one.
                    let named = name == "name" || row.is(c"material", c"default");
                    let order = if named { [0, 1, 2] } else { [1, 0, 2] };
                    let found = order.into_iter().map(|i| label[i]).find(|s| !s.is_empty());
                    Ok(text(found.unwrap_or_default()))
                }
                "thickness" => Ok(length_of(row.num(c"thickness"))),
                "role" => Ok(text(row.text(c"role"))),
                "notes" => Ok(text(row.text(c"note"))),
                "framing" if row.is(c"role", c"framing") => {
                    Ok(self.framing_text(row.text(c"stud"), row.number(c"spacing", 16.)))
                }
                "r_value" => insulation::nominal_r(row)
                    .map(|r| Value::Number((r * 100.).round() / 100.))
                    .ok_or_else(unavailable),
                _ => Err(unavailable()),
            },
            Kind::Assembly => self.assembly_property(row, name),
            Kind::Project => {
                let key = CString::new(if name == "name" { "project" } else { name })
                    .map_err(|_| unavailable())?;
                let known = PROPERTIES
                    .iter()
                    .any(|p| p.name == name && p.kinds.contains(&Kind::Project));
                if known {
                    Ok(text(row.text(&key)))
                } else {
                    Err(unavailable())
                }
            }
            Kind::Other => match name {
                "name" | "label" => {
                    let found = [row.text(c"name"), row.text(c"label"), row.text(c"kind")]
                        .into_iter()
                        .find(|s| !s.is_empty());
                    found.map(text).ok_or_else(unavailable)
                }
                "width" => stored(c"width"),
                "depth" => stored(c"depth"),
                "length" if row.has(c"a") && row.has(c"b") => {
                    Ok(length_of(length(row.direction())))
                }
                _ => Err(unavailable()),
            },
        }
    }

    fn opening_property(
        &self,
        thing: &Thing<'a>,
        name: &str,
    ) -> Option<Result<Value<'a>, Fault>> {
        let row = thing.row;
        let rough = || rough_opening(self.plan, row);
        let details = || {
            let definition = catalog_definition(self.lib, row);
            resolved_opening(self.plan.settings(), definition, row)
        };
        Some(Ok(match name {
            "width" => length_of(row.num(c"width")),
            "height" => length_of(row.num(c"height")),
            "sill" => length_of(row.num(c"sill")),
            "head" => length_of(row.num(c"sill") + row.num(c"height")),
            "size" => {
                let label = row.text(c"labelText");
                if label.is_empty() {
                    text(&opening_size_text(row, plan_units(self.plan)))
                } else {
                    text(label)
                }
            }
            "rough_opening" => {
                let (rough, format) = (rough(), self.lengths());
                owned(format!(
                    "{} x {}",
                    format.text(rough.width),
                    format.text(rough.height)
                ))
            }
            "rough_width" => length_of(rough().width),
            "rough_height" => length_of(rough().height),
            "rough_sill" => length_of(rough().sill),
            "rough_head" => length_of(rough().head),
            "header" => text(rough().header.name()),
            "header_count" => Value::Number(f64::from(rough().plies)),
            "header_thickness" => length_of(1.5),
            "header_depth" => length_of(rough().header.depth()),
            "king_studs" => Value::Number(f64::from(rough().kings)),
            "jack_studs" => Value::Number(f64::from(rough().jacks)),
            "tempered" => Value::Flag(details().view().flag(c"tempered")),
            "egress" => Value::Flag(details().view().flag(c"egress")),
            "fire_door" => {
                Value::Flag(row.is(c"kind", c"door") && details().view().flag(c"fireDoor"))
            }
            "wall" => {
                let wall = self.plan.field(c"walls").find_id(row.text(c"wallId"));
                if wall.is_null() {
                    return Some(Err(Fault::MissingObject));
                }
                Value::Thing(Thing::new(Kind::Wall, wall))
            }
            "name" | "label" | "type" | "style" => return Some(self.own_cell(thing, c"style")),
            "mark" => return Some(self.own_cell(thing, c"mark")),
            "swing" => return Some(self.own_cell(thing, c"swing")),
            "glass" => return Some(self.own_cell(thing, c"glass")),
            "notes" => return Some(self.own_cell(thing, c"notes")),
            "u_factor" if row.is(c"kind", c"window") => {
                return Some(self.own_cell(thing, c"ufactor"))
            }
            "room" => return Some(self.own_cell(thing, c"room")),
            "location" => return Some(self.own_cell(thing, c"location")),
            "exterior" => {
                return Some(
                    self.own_record(thing)
                        .map(|r| Value::Flag(r.view().is(c"location", c"Exterior"))),
                )
            }
            _ => return None,
        }))
    }

    fn assembly_property(&self, row: PlanRef<'a>, name: &str) -> Result<Value<'a>, Fault> {
        let types = self.plan.field(c"wallTypes");
        let layers = construction::assembly_layers(types, row);
        Ok(match name {
            "mark" => text(row.text(c"mark")),
            "name" if row.is(c"kind", c"wall") => {
                text(types.find_id(row.text(c"typeId")).text(c"name"))
            }
            "name" => text(row.text(c"name")),
            "type" => text(row.text(c"kind")),
            "notes" => text(row.text(c"description")),
            "thickness" => length_of(layers.children().map(|l| l.num(c"thickness")).sum()),
            // Layers without a value are left out, as in the schedule.
            "r_value" => {
                Value::Number((construction::nominal_total(layers).0 * 100.).round() / 100.)
            }
            "layers" => Value::List(
                layers
                    .children()
                    .take(64)
                    .map(|layer| Value::Thing(Thing::new(Kind::Layer, layer)))
                    .collect(),
            ),
            _ => return Err(Fault::Unavailable(name.to_owned())),
        })
    }

    fn wall_property(&self, thing: &Thing<'a>, name: &str) -> Option<Result<Value<'a>, Fault>> {
        let row = thing.row;
        let definition = self
            .plan
            .field(c"wallTypes")
            .find_id(row.text(c"typeId"));
        let span = length(row.direction());
        Some(Ok(match name {
            "name" | "label" | "type" if !definition.text(c"name").is_empty() => {
                text(definition.text(c"name"))
            }
            "name" | "label" | "type" => return Some(self.own_cell(thing, c"type")),
            "thickness" => length_of(row.num(c"thickness")),
            "height" => length_of(row.num(c"height")),
            "length" => length_of(span),
            "area" => Value::Measure(
                span * (wall_height_at(row, 0.) + wall_height_at(row, span)) * 0.5,
                2,
            ),
            "layers" => Value::List(
                definition
                    .field(c"layers")
                    .children()
                    .take(64)
                    .map(|layer| Value::Thing(Thing::new(Kind::Layer, layer)))
                    .collect(),
            ),
            "framing" | "framing_size" | "framing_spacing" | "framing_depth" => {
                let (stock, spacing) = wall_framing(self.plan, row)?;
                match name {
                    "framing" => self.framing_text(stock.name(), spacing),
                    "framing_size" => text(stock.name()),
                    "framing_spacing" => length_of(spacing),
                    _ => length_of(stock.depth()),
                }
            }
            "footing_width" | "footing_depth" if has_wall_footing(self.plan, row) => {
                let foundation = self.plan.field(c"foundation");
                let (key, usual) = if name == "footing_width" {
                    (c"footingWidth", 16.)
                } else {
                    (c"footingDepth", 8.)
                };
                length_of(row.number(key, foundation.number(key, usual)))
            }
            "mark" => return Some(self.own_cell(thing, c"no")),
            "location" => return Some(self.own_cell(thing, c"location")),
            "exterior" => {
                return Some(
                    self.own_record(thing)
                        .map(|r| Value::Flag(r.view().is(c"location", c"Exterior"))),
                )
            }
            _ => return None,
        }))
    }

    fn room_property(&self, thing: &Thing<'a>, name: &str) -> Option<Result<Value<'a>, Fault>> {
        if name == "name" {
            return Some(Ok(match thing.fact() {
                Some(fact) => text(&fact.name),
                None => text(RoomProfiles::new(self.lib, self.lib, self.plan).room_name(thing.row)),
            }));
        }
        let level = self.level_of(thing);
        let floor = level.num(c"elevation")
            + floor_adjustment(thing.row);
        let field = match name {
            "mark" => Some(c"no"),
            "type" => Some(c"type"),
            "floor_finish" => Some(c"finish"),
            "wall_finish" => Some(c"wallFinish"),
            "ceiling_finish" => Some(c"ceilingFinish"),
            "base_trim" => Some(c"base"),
            "crown_trim" => Some(c"crown"),
            "floor_elevation" => return Some(Ok(length_of(floor))),
            _ => None,
        };
        if let Some(field) = field {
            return Some(self.own_cell(thing, field));
        }
        let fact = thing.fact()?;
        let size = ring_dimensions(&fact.ring);
        Some(Ok(match name {
            "area" => Value::Measure(fact.area, 2),
            "standard_area" => Value::Measure(fact.standard_area, 2),
            "perimeter" => length_of(fact.perimeter),
            "dimensions" => text(&size_label(size, plan_units(self.plan))),
            "dimension1" => length_of(size.x),
            "dimension2" => length_of(size.y),
            "ceiling_height" => length_of(fact.ceiling),
            "ceiling_elevation" => length_of(floor + fact.ceiling),
            "volume" => Value::Measure(fact.area * fact.ceiling, 3),
            _ => return None,
        }))
    }

    pub(super) fn project(&self) -> Thing<'a> {
        Thing::new(
            Kind::Project,
            self.plan.field(c"layout").field(c"titleBlock"),
        )
    }

    /// An object by its own ID, wherever it is stored.
    pub(super) fn object(&self, id: &str) -> Result<Thing<'a>, Fault> {
        let id = CString::new(id).map_err(|_| Fault::MissingObject)?;
        let assembly = self.plan.field(c"assemblies").find_id(&id);
        if !assembly.is_null() && !id.is_empty() {
            return Ok(Thing::new(Kind::Assembly, assembly));
        }
        let mut target = json::Owned::empty_object();
        target.edit().set_text(c"id", &id);
        self.linked(target.view())
    }
}

/// Lists for the dialog.
impl World<'_> {
    /// Marks of one schedule, each with a short description of its row.
    pub(super) fn marks(&self, key: &'static CStr) -> Vec<(String, String)> {
        let Ok(rows) = self.records(key) else {
            return Vec::new();
        };
        let hints = [
            c"name", c"type", c"style", c"description", c"size", c"item", c"note",
        ];
        let field = mark_field(key);
        rows.view()
            .children()
            .take(1024)
            .map(|row| {
                let hint = hints
                    .into_iter()
                    .filter(|&k| k != field && !row.text(k).is_empty())
                    .take(2)
                    .map(|k| cell(row, k))
                    .collect::<Vec<_>>()
                    .join(", ");
                (cell(row, field), hint)
            })
            .filter(|(mark, _)| !mark.trim().is_empty())
            .collect()
    }

    /// Values one schedule row can show, by name.
    pub(super) fn columns(&self, key: &'static CStr, mark: &str) -> Vec<(String, String)> {
        let Ok(Some(record)) = self.record(key, mark) else {
            return Vec::new();
        };
        let mut names: Vec<String> = record
            .view()
            .children()
            .filter_map(|field| field.key())
            .map(|key| key.to_string_lossy().into_owned())
            .filter(|name| !name.starts_with('_') && name != "refs" && !name.contains(':'))
            .collect();
        if let Some(thing) = self.record_thing(&record) {
            for property in offered(thing.kind) {
                if !names.iter().any(|name| name == property.name) {
                    names.push(property.name.to_owned());
                }
            }
        }
        names
            .into_iter()
            .filter_map(|name| {
                let value = self.record_field(&record, &name).ok()?;
                Some((name, self.words(&value).ok()?))
            })
            .collect()
    }
}
