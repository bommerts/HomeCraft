//! Stored assemblies, their links, and how a change reaches the plan.
use crate::*;
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};

pub(super) const STORE: &CStr = c"assemblies";
pub(super) const FLOOR_LINK: &CStr = c"assemblyId";
pub(super) const ROOF_LINK: &CStr = c"roofAssemblyId";
/// How a roof layer is measured: "flat", or up the slope when it is not set.
pub(super) const ROOF_AREA: &CStr = c"area";
pub(super) const LIMIT: i32 = 256;
pub(super) const LAYERS: i32 = 64;
pub(super) const BYTES: usize = 512 * 1024;

/// Longest stored text, in bytes, for each field.
const TEXTS: [(&CStr, usize); 5] = [
    (c"mark", 24),
    (c"name", 160),
    (c"description", 800),
    (c"code", 40),
    (c"typeId", 200),
];
const LAYER_TEXTS: [(&CStr, usize); 4] = [
    (c"name", 400),
    (c"note", 800),
    (c"code", 40),
    (c"costCode", 160),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum AssemblyKind {
    Wall,
    Floor,
    Roof,
}

impl AssemblyKind {
    pub(super) const ALL: [Self; 3] = [Self::Wall, Self::Floor, Self::Roof];

    pub(super) fn of(row: PlanRef<'_>) -> Option<Self> {
        Self::ALL.into_iter().find(|k| row.is(c"kind", k.key()))
    }
    pub(super) fn key(self) -> &'static CStr {
        [c"wall", c"floor", c"roof"][self as usize]
    }
    pub(super) fn label(self) -> &'static str {
        ["Wall", "Floor", "Roof"][self as usize]
    }
    /// The usual first letter of a mark.
    pub(super) fn letter(self) -> &'static str {
        ["W", "F", "R"][self as usize]
    }
}

pub(super) fn string(s: &CStr) -> String {
    s.to_string_lossy().into_owned()
}
pub(super) fn c_text(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

/// One line without control characters, cut at a character boundary.
pub(super) fn one_line(s: &str, limit: usize) -> String {
    let mut out = String::new();
    for c in s.trim().chars().map(|c| if c.is_control() { ' ' } else { c }) {
        if out.len() + c.len_utf8() > limit {
            break;
        }
        out.push(c);
    }
    out.trim_end().to_owned()
}

/// A permanent ID that can also be part of a text macro name.
pub(super) fn new_id(initial: u8) -> CString {
    c_text(&string(&entity_name(initial)).replace('-', "_"))
}

fn usable_id(id: &CStr) -> bool {
    let id = id.to_bytes();
    (1..=80).contains(&id.len()) && id.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

/// The layers of an assembly, wherever they are stored.
pub(crate) fn assembly_layers<'a>(types: PlanRef<'a>, assembly: PlanRef<'a>) -> PlanRef<'a> {
    if assembly.is(c"kind", c"wall") {
        types.find_id(assembly.text(c"typeId")).field(c"layers")
    } else {
        assembly.field(c"layers")
    }
}

/// What a layer is part of, for a macro that describes it.
pub(crate) fn layer_label(plan: PlanRef<'_>, layer: PlanRef<'_>) -> &'static str {
    let owner = plan.field(STORE).children().find(|a| {
        a.field(c"layers").children().any(|l| l.same_node(layer))
    });
    match owner.and_then(AssemblyKind::of) {
        Some(AssemblyKind::Floor) => "Floor layer",
        Some(AssemblyKind::Roof) => "Roof layer",
        _ => "Wall layer",
    }
}

pub(crate) fn assembly_name<'a>(types: PlanRef<'a>, assembly: PlanRef<'a>) -> &'a CStr {
    if assembly.is(c"kind", c"wall") {
        types.find_id(assembly.text(c"typeId")).text(c"name")
    } else {
        assembly.text(c"name")
    }
}

pub(super) fn thickness(layers: PlanRef<'_>) -> f64 {
    layers.children().map(|l| l.num(c"thickness")).sum()
}

/// Whether an assembly describes this wall type.
pub(crate) fn has_type(plan: PlanRef<'_>, id: &CStr) -> bool {
    !type_assembly(plan, id).is_null()
}

pub(super) fn type_assembly<'a>(plan: PlanRef<'a>, id: &CStr) -> PlanRef<'a> {
    plan.field(STORE)
        .children()
        .find(|a| !id.is_empty() && a.is(c"kind", c"wall") && a.is(c"typeId", id))
        .unwrap_or_else(PlanRef::empty)
}

/// The assembly of a wall, or of the floor or roof of a level.
pub(crate) fn assembly_of<'a>(
    plan: PlanRef<'a>,
    wall: Option<PlanRef<'_>>,
    level: PlanRef<'_>,
    roof: bool,
) -> PlanRef<'a> {
    if let Some(wall) = wall {
        return type_assembly(plan, wall.text(c"typeId"));
    }
    linked(plan.field(STORE), level, roof)
}

pub(super) fn linked<'a>(rows: PlanRef<'a>, level: PlanRef<'_>, roof: bool) -> PlanRef<'a> {
    let (key, kind) = if roof { (ROOF_LINK, c"roof") } else { (FLOOR_LINK, c"floor") };
    let id = level.text(key);
    let row = rows.find_id(id);
    if id.is_empty() || !row.is(c"kind", kind) {
        return PlanRef::empty();
    }
    row
}

// Reading files

fn clean_texts(row: &mut PlanEdit<'_>, texts: &[(&CStr, usize)]) {
    for &(key, limit) in texts {
        if !row.view().has(key) {
            continue;
        }
        let text = one_line(&string(row.view().text(key)), limit);
        if text.is_empty() {
            row.unset(key);
        } else if text.as_bytes() != row.view().text(key).to_bytes() {
            row.set_text(key, &c_text(&text));
        }
    }
}

/// Repair the fields this module adds to layers, and name every layer.
pub(super) fn clean_layers(mut layers: PlanEdit<'_>) {
    let mut seen = HashSet::new();
    for i in 0..layers.view().count() {
        let mut row = layers.at(i);
        let id = row.view().id().to_owned();
        if !usable_id(&id) || !seen.insert(id) {
            let id = new_id(b'l');
            row.set_text(c"id", &id);
            seen.insert(id);
        }
        clean_texts(&mut row, &LAYER_TEXTS);
        for (key, most) in [(c"r", 200.), (c"unitCost", 1e6)] {
            let x = row.view().number(key, 0.);
            if row.view().has(key) && !(x > 0. && x <= most) {
                row.unset(key);
            }
        }
        if row.view().has(c"costUnit") && !matches!(row.view().text(c"costUnit").to_bytes(), b"sf" | b"ea") {
            row.unset(c"costUnit");
        }
    }
}

/// Floor and roof layers get the same repairs as wall type layers.
fn clean_structure(row: &mut PlanEdit<'_>) {
    if row.view().field(c"layers").kind() != ARRAY {
        row.replace(c"layers", json::Owned::empty_array());
    }
    let roof = row.view().is(c"kind", c"roof");
    let mut layers = row.field(c"layers");
    layers.retain_rows(|l| l.kind() == OBJECT);
    while layers.view().count() > LAYERS {
        layers.remove(layers.view().count() - 1);
    }
    for i in 0..layers.view().count() {
        let mut layer = layers.at(i);
        if layer.view().has(ROOF_AREA) && !(roof && layer.view().is(ROOF_AREA, c"flat")) {
            layer.unset(ROOF_AREA);
        }
        if layer.view().text(c"name").is_empty() {
            layer.set_text(c"name", c"Layer");
        }
        if layer.view().text(c"material").is_empty() {
            layer.set_text(c"material", c"default");
        }
        if !(0. ..=1200.).contains(&layer.view().number(c"thickness", -1.)) {
            layer.set_number(c"thickness", 0.5);
        }
        let role = layer.view().text(c"role").to_bytes();
        if !matches!(role, b"cladding" | b"framing" | b"air" | b"standard") {
            layer.set_text(c"role", c"standard");
        }
        if !layer.view().is(c"role", c"framing") {
            layer.unset(c"stud");
            layer.unset(c"spacing");
        } else if !(1. ..=240.).contains(&layer.view().num(c"spacing")) {
            layer.set_number(c"spacing", 16.);
        }
    }
}

/// Keep the list valid after loading and after every change. Plans without
/// assemblies are left alone.
pub(crate) fn clean(mut plan: PlanEdit<'_>) {
    if !plan.view().has(STORE) {
        return;
    }
    if plan.view().field(STORE).kind() != ARRAY {
        plan.unset(STORE);
        return;
    }
    let mut rows = plan.field(STORE);
    let mut seen = HashSet::new();
    rows.retain_rows(|r| {
        AssemblyKind::of(r).is_some() && usable_id(r.id()) && seen.insert(r.id().to_owned()) && {
            seen.len() <= LIMIT as usize
        }
    });
    let mut types = HashSet::new();
    let mut order = Vec::new();
    for i in 0..rows.view().count() {
        let mut row = rows.at(i);
        clean_texts(&mut row, &TEXTS);
        if row.view().is(c"kind", c"wall") {
            row.unset(c"layers");
            row.unset(c"name");
            types.insert(row.view().text(c"typeId").to_owned());
        } else {
            row.unset(c"typeId");
            clean_structure(&mut row);
            clean_layers(row.field(c"layers"));
        }
        order.push(AssemblyKind::of(row.view()));
    }
    if !order.is_sorted() {
        rows.stable_order_by(|r| AssemblyKind::of(r));
    }
    if rows.view().encode_bounded(4 * BYTES).is_none() || rows.view().count() == 0 {
        plan.unset(STORE);
        return;
    }
    let mut list = plan.field(c"wallTypes");
    for i in 0..list.view().count() {
        let mut row = list.at(i);
        if types.contains(row.view().id()) {
            clean_layers(row.field(c"layers"));
        }
    }
}

// Following a definition

/// The main framing layer, and the thickness from the top through it.
fn framing<'a>(layers: PlanRef<'a>, finish: bool) -> (PlanRef<'a>, f64) {
    let mut depth = 0.;
    for layer in layers.children() {
        if finish || !layer.is(c"role", c"cladding") {
            depth += layer.num(c"thickness");
        }
        if layer.is(c"role", c"framing") {
            return (layer, depth);
        }
    }
    (PlanRef::empty(), depth)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

/// Whether the structure of a level is still what its assembly says.
pub(super) fn floor_matches(level: PlanRef<'_>, assembly: PlanRef<'_>) -> bool {
    let (layer, depth) = framing(assembly.field(c"layers"), false);
    let set = level.field(c"framing");
    near(level.num(c"floorThickness"), depth)
        && (layer.is_null()
            || (set.is(c"floorSize", layer.text(c"stud"))
                && near(set.num(c"floorSpacing"), layer.num(c"spacing"))))
}

pub(super) fn fit_floor(mut plan: PlanEdit<'_>, index: i32, assembly: PlanRef<'_>) -> bool {
    let (layer, depth) = framing(assembly.field(c"layers"), false);
    let mut options = json::Owned::empty_object();
    options.edit().set_number(c"floorThickness", depth);
    if !apply_floor_settings(plan.reborrow(), index, options.view()) {
        return false;
    }
    if !layer.is_null() {
        let mut levels = plan.field(c"levels");
        let mut level = levels.at(index);
        let mut set = level.ensure_object(c"framing");
        set.set_text(c"floorSize", layer.text(c"stud"));
        set.set_number(c"floorSpacing", layer.num(c"spacing"));
    }
    true
}

struct RoofFit<'a> {
    depth: f64,
    rafter: PlanRef<'a>,
    truss: bool,
    cover: &'a CStr,
}

impl<'a> RoofFit<'a> {
    fn read(assembly: PlanRef<'a>) -> Self {
        let layers = assembly.field(c"layers");
        let (rafter, depth) = framing(layers, true);
        let cover = layers.at(0);
        let known = cover.is(c"role", c"cladding") && !cover.is(c"material", c"default");
        Self {
            depth: clamp(depth, 0.1, 600.),
            truss: rafter.is(c"stud", c"truss"),
            rafter,
            cover: if known { cover.text(c"material") } else { c"" },
        }
    }
    /// Plane thickness is measured straight down.
    fn vertical(&self, plane: PlanRef<'_>) -> f64 {
        (self.depth * hypot(1., plane.num(c"pitch") / 12.) * 10000.).round() / 10000.
    }
    fn framing(&self) -> &'static CStr {
        if self.truss { c"trusses" } else { c"rafters" }
    }
    fn matches(&self, plane: PlanRef<'_>) -> bool {
        near(plane.num(c"thickness"), self.vertical(plane))
            && (self.cover.is_empty() || plane.is(c"material", self.cover))
            && (self.rafter.is_null()
                || (plane.is(c"framing", self.framing())
                    && near(plane.num(c"rafterDepth"), self.rafter.num(c"thickness"))))
    }
}

/// Planes an assembly controls. Dormers keep their own roofs.
pub(super) fn roof_planes<'a>(
    plan: PlanRef<'a>,
    level: &CStr,
) -> impl Iterator<Item = PlanRef<'a>> {
    let level = level.to_owned();
    plan.field(c"roofPlanes")
        .children()
        .filter(move |p| p.text(c"levelId") == level.as_c_str() && !p.has(c"dormerId"))
}

pub(super) fn roof_matches(plan: PlanRef<'_>, level: &CStr, assembly: PlanRef<'_>) -> bool {
    let fit = RoofFit::read(assembly);
    let ok = roof_planes(plan, level).all(|p| fit.matches(p));
    ok
}

/// How a level stands with the assembly it names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LevelLink {
    Fits,
    /// The assembly was deleted, or is of another kind.
    Missing,
    /// The plan was changed after the assembly was chosen.
    Changed,
}

pub(crate) fn has_level_link(level: PlanRef<'_>) -> bool {
    [FLOOR_LINK, ROOF_LINK].iter().any(|key| !level.text(key).is_empty())
}

pub(crate) fn level_link(plan: PlanRef<'_>, level: PlanRef<'_>, roof: bool) -> Option<LevelLink> {
    if level.text(if roof { ROOF_LINK } else { FLOOR_LINK }).is_empty() {
        return None;
    }
    let row = linked(plan.field(STORE), level, roof);
    let fits = !row.is_null()
        && if roof { roof_matches(plan, level.id(), row) } else { floor_matches(level, row) };
    Some(match (row.is_null(), fits) {
        (true, _) => LevelLink::Missing,
        (_, true) => LevelLink::Fits,
        _ => LevelLink::Changed,
    })
}

fn fit_roof(plan: &mut PlanEdit<'_>, level: &CStr, assembly: PlanRef<'_>) {
    let fit = RoofFit::read(assembly);
    let mut planes = plan.field(c"roofPlanes");
    for i in 0..planes.view().count() {
        let mut plane = planes.at(i);
        let old = plane.view();
        if old.text(c"levelId") != level || old.has(c"dormerId") || fit.matches(old) {
            continue;
        }
        let depth = fit.vertical(old);
        plane.set_number(c"thickness", depth);
        if !fit.cover.is_empty() {
            plane.set_text(c"material", fit.cover);
        }
        if !fit.rafter.is_null() {
            plane.set_text(c"framing", fit.framing());
            plane.set_number(c"rafterDepth", fit.rafter.num(c"thickness"));
        }
    }
}

/// Give rebuilt planes the assembly their level uses.
pub(crate) fn fit_roofs(mut plan: PlanEdit<'_>) {
    let Some(rows) = plan.view().field(STORE).duplicate().filter(|r| r.view().count() > 0) else {
        return;
    };
    let mut links = Vec::new();
    for level in plan.view().field(c"levels").children() {
        let id = linked(rows.view(), level, true).id();
        if !id.is_empty() {
            links.push((level.id().to_owned(), id.to_owned()));
        }
    }
    for (level, id) in links {
        fit_roof(&mut plan, &level, rows.view().find_id(&id));
    }
}

/// The plan-wide roof settings describe every roof only when one assembly does.
fn fit_roof_settings(plan: &mut PlanEdit<'_>, assembly: PlanRef<'_>) {
    let fit = RoofFit::read(assembly);
    let mut s = plan.ensure_object(c"settings");
    s.set_number(c"roofThickness", fit.depth);
    if !fit.cover.is_empty() {
        s.set_text(c"roofMaterial", fit.cover);
    }
    if !fit.rafter.is_null() {
        s.set_text(c"roofFraming", fit.framing());
        s.set_number(c"rafterDepth", fit.rafter.num(c"thickness"));
        s.set_number(c"rafterSpacing", clamp(fit.rafter.num(c"spacing"), 8., 48.));
    }
}

// The working copy behind the dialogs

pub(super) struct Link {
    pub(super) level: CString,
    pub(super) name: String,
    pub(super) floor: CString,
    pub(super) roof: CString,
    /// What the level can hold.
    pub(super) floors: bool,
    pub(super) roofs: bool,
}

/// Everything the dialogs can change, detached from the open plan.
pub(super) struct Draft {
    pub(super) rows: json::Owned,
    pub(super) types: json::Owned,
    pub(super) links: Vec<Link>,
    /// Bring every linked floor and roof back in line, changed or not.
    pub(super) refit: bool,
    /// A macro to add to a text, by text ID.
    pub(super) insert: Option<(CString, String)>,
}

impl Draft {
    pub(super) fn read(plan: PlanRef<'_>) -> Self {
        let list = |key| {
            plan.field(key)
                .duplicate()
                .filter(|r| r.view().kind() == ARRAY)
                .unwrap_or_else(json::Owned::empty_array)
        };
        let rows = list(STORE);
        let links = plan
            .field(c"levels")
            .children()
            .enumerate()
            .map(|(i, l)| Link {
                level: l.id().to_owned(),
                name: string(l.text(c"name")),
                floor: linked(rows.view(), l, false).id().to_owned(),
                roof: linked(rows.view(), l, true).id().to_owned(),
                floors: i > 0 && l.is(c"kind", c"floor"),
                roofs: roof_planes(plan, l.id()).next().is_some(),
            })
            .collect();
        Self {
            rows,
            types: list(c"wallTypes"),
            links,
            refit: false,
            insert: None,
        }
    }

    pub(super) fn row(&self, index: usize) -> PlanRef<'_> {
        self.rows.view().at(index as i32)
    }

    pub(super) fn mark_taken(&self, mark: &str, except: &CStr) -> bool {
        self.rows.view().children().any(|r| {
            r.id() != except && string(r.text(c"mark")).to_lowercase() == mark.to_lowercase()
        })
    }

    /// The next free mark, such as W3.
    pub(super) fn next_mark(&self, kind: AssemblyKind) -> String {
        (1..=LIMIT + 1)
            .map(|n| format!("{}{n}", kind.letter()))
            .find(|m| !self.mark_taken(m, c""))
            .unwrap_or_default()
    }

    /// Number one kind in list order. Nothing changes if a mark is taken by
    /// another kind, because marks must stay unique.
    pub(super) fn renumber(&mut self, kind: AssemblyKind, prefix: &str, start: i32) -> Result<(), String> {
        let list = self.rows.view();
        let picked: Vec<_> = (0..list.count())
            .filter(|&i| AssemblyKind::of(list.at(i)) == Some(kind))
            .collect();
        let marks: Vec<_> = (0..picked.len())
            .map(|n| one_line(&format!("{prefix}{}", start as usize + n), 24))
            .collect();
        for mark in &marks {
            let other = list.children().find(|r| {
                AssemblyKind::of(*r) != Some(kind)
                    && string(r.text(c"mark")).to_lowercase() == mark.to_lowercase()
            });
            if other.is_some() {
                return Err(format!("The mark {mark} is already used. Choose another prefix."));
            }
        }
        let mut rows = self.rows.edit();
        for (i, mark) in picked.into_iter().zip(&marks) {
            rows.at(i).set_text(c"mark", &c_text(mark));
        }
        Ok(())
    }

    /// Remove an assembly with its floor and roof links. The wall type stays.
    pub(super) fn remove(&mut self, index: usize) {
        let id = self.row(index).id().to_owned();
        self.rows.edit().remove(index as i32);
        for link in &mut self.links {
            for slot in [&mut link.floor, &mut link.roof] {
                if *slot == id {
                    *slot = CString::default();
                }
            }
        }
    }

    pub(super) fn too_large(&self) -> bool {
        self.rows.view().encode_bounded(BYTES).is_none()
    }

    /// Write the changes to a plan. Returns whether anything changed. The
    /// plan may be partly changed after an error, so try a copy first.
    pub(super) fn apply(&self, mut plan: PlanEdit<'_>) -> Result<bool, String> {
        let before = plan.view().stamp(0);
        let old = Self::read(plan.view());
        let rows = self.rows.view();
        if rows.stamp(0) != old.rows.view().stamp(0) {
            if let Some(copy) = rows.duplicate() {
                plan.replace(STORE, copy);
            }
        }
        if self.types.view().stamp(0) != old.types.view().stamp(0) {
            if let Some(copy) = self.types.view().duplicate() {
                fit_walls(plan.reborrow(), copy);
            }
        }
        clean(plan.reborrow());
        // Compare layers only. A new mark or description moves nothing.
        let layers = |list: PlanRef<'_>| -> HashMap<CString, u64> {
            list.children()
                .map(|r| (r.id().to_owned(), r.field(c"layers").stamp(0)))
                .collect()
        };
        let (new, was) = (layers(rows), layers(old.rows.view()));
        let changed = |now: &CStr, then: &CStr| {
            !now.is_empty() && (self.refit || now != then || new.get(now) != was.get(now))
        };
        let mut roofs = false;
        for link in &self.links {
            let Some(index) = plan.view().field(c"levels").id_index(&link.level) else {
                continue;
            };
            let previous = old.links.iter().find(|l| l.level == link.level);
            let (floor, roof) = previous.map_or((c"", c""), |l| (&*l.floor, &*l.roof));
            for (key, now, then) in [
                (FLOOR_LINK, &link.floor, floor),
                (ROOF_LINK, &link.roof, roof),
            ] {
                if now.as_c_str() != then {
                    let mut levels = plan.field(c"levels");
                    let mut level = levels.at(index);
                    if now.is_empty() {
                        level.unset(key);
                    } else {
                        level.set_text(key, now);
                    }
                }
            }
            if changed(&link.floor, floor)
                && !fit_floor(plan.reborrow(), index, rows.find_id(&link.floor))
            {
                return Err(format!(
                    "{} does not fit {}. Change its layers, or the floor heights first.",
                    string(rows.find_id(&link.floor).text(c"mark")),
                    link.name
                ));
            }
            if changed(&link.roof, roof) {
                fit_roof(&mut plan, &link.level, rows.find_id(&link.roof));
                roofs = true;
            }
        }
        if roofs {
            let used: HashSet<_> = self.links.iter().filter(|l| l.roofs).map(|l| &l.roof).collect();
            if let (1, Some(only)) = (used.len(), used.into_iter().next()) {
                // Roofs without an assembly keep the settings they have.
                if !only.is_empty() {
                    fit_roof_settings(&mut plan, rows.find_id(only));
                }
            }
        }
        if let Some((id, text)) = &self.insert {
            let mut notes = plan.field(c"annotations");
            let Some(index) = notes.view().id_index(id) else {
                return Err("The selected text is no longer in the plan.".into());
            };
            let mut row = notes.at(index);
            let mut full = string(row.view().text(c"text"));
            if full.ends_with(|c: char| !c.is_whitespace()) {
                full.push(' ');
            }
            full += text;
            if full.len() > NOTE_MAX_TEXT as usize {
                return Err("This text is too long to add a field.".into());
            }
            row.set_text(c"text", &c_text(&full));
        }
        Ok(plan.view().stamp(0) != before)
    }
}

// Assemblies from the office library

/// The name of an assembly with its kind, such as "Floor: Joists".
pub(crate) fn assembly_title(types: PlanRef<'_>, row: PlanRef<'_>) -> String {
    let name = string(assembly_name(types, row));
    match AssemblyKind::of(row) {
        Some(kind) if !name.is_empty() => format!("{}: {name}", kind.label()),
        _ => String::new(),
    }
}

/// Give new layers the IDs of the ones they replace, so that texts which
/// name a layer still find it. Layers are matched by name, then by place.
pub(crate) fn keep_layer_ids(mut layers: PlanEdit<'_>, old: PlanRef<'_>) {
    let mut left: Vec<_> = old.children().map(Some).collect();
    let count = layers.view().count();
    let mut found = Vec::new();
    for layer in layers.view().children() {
        let same = |old: &Option<PlanRef<'_>>| {
            old.is_some_and(|old| old.text(c"name") == layer.text(c"name"))
        };
        let at = left.iter().position(same);
        found.push(at.and_then(|at| left[at].take()));
    }
    for (i, found) in found.into_iter().enumerate() {
        let place = if old.count() == count { left[i].take() } else { None };
        let id = found.or(place).map_or(c"", |old| old.id());
        let mut layer = layers.at(i as i32);
        if id.is_empty() {
            layer.unset(c"id");
        } else {
            layer.set_text(c"id", id);
        }
    }
}

/// Add an assembly, or replace one and bring the floors and roofs that use
/// it in line. Each project keeps its own marks. On None the plan may be
/// partly changed and must be restored.
pub(crate) fn put_assembly(
    plan: PlanEdit<'_>,
    mut row: json::Owned,
    target: Option<&CStr>,
) -> Option<CString> {
    let kind = AssemblyKind::of(row.view())?;
    let mut draft = Draft::read(plan.view());
    let at = target.and_then(|id| draft.rows.view().id_index(id));
    let id = if let Some(at) = at {
        let old = draft.row(at as usize);
        if AssemblyKind::of(old) != Some(kind) {
            return None;
        }
        if kind != AssemblyKind::Wall {
            keep_layer_ids(row.edit().field(c"layers"), old.field(c"layers"));
        }
        let id = old.id().to_owned();
        row.edit().set_text(c"id", &id);
        row.edit().set_text(c"mark", old.text(c"mark"));
        draft.rows.edit().exchange(at, row)?;
        id
    } else {
        // One wall type has one assembly at most.
        let taken = kind == AssemblyKind::Wall && has_type(plan.view(), row.view().text(c"typeId"));
        if taken || draft.rows.view().count() >= LIMIT {
            return None;
        }
        let id = new_id(b'a');
        row.edit().set_text(c"id", &id);
        let mark = one_line(&string(row.view().text(c"mark")), 24);
        if mark.is_empty() || draft.mark_taken(&mark, c"") {
            row.edit().set_text(c"mark", &c_text(&draft.next_mark(kind)));
        }
        // A reference code points to one assembly.
        let code = row.view().text(c"code");
        if draft.rows.view().children().any(|other| other.is(c"code", code)) {
            row.edit().unset(c"code");
        }
        draft.rows.edit().append_owned(row);
        id
    };
    if draft.too_large() {
        return None;
    }
    draft.apply(plan).ok()?;
    Some(id)
}

// Where an assembly is used

pub(super) fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// How many texts name each assembly. Reads every text in the plan once.
pub(super) fn text_uses(plan: PlanRef<'_>) -> HashMap<CString, usize> {
    let rows = plan.field(STORE);
    let mut out = HashMap::new();
    if rows.count() == 0 {
        return out;
    }
    let mut codes = Vec::new();
    for row in rows.children() {
        let layers = assembly_layers(plan.field(c"wallTypes"), row);
        for code in std::iter::once(row).chain(layers.children()).map(|r| r.text(c"code")) {
            if !code.is_empty() {
                codes.push((format!("schedule.{}", string(code)).to_lowercase(), row.id()));
            }
        }
    }
    for text in plan.subtree().map(|n| n.as_text().to_bytes()) {
        let has = |part: &[u8]| text.windows(part.len()).any(|w| w == part);
        if !has(b"assembly.") && !has(b"schedule.") && !has(b"object(") {
            continue;
        }
        let text = String::from_utf8_lossy(text).to_lowercase();
        for id in rows.children().map(|r| r.id()) {
            let named = text.contains(&string(id).to_lowercase());
            if named || codes.iter().any(|(code, row)| *row == id && text.contains(&format!("%{code}%"))) {
                *out.entry(id.to_owned()).or_default() += 1;
            }
        }
    }
    out
}

/// One line for each kind of use, in the plan as the draft would leave it.
pub(super) fn uses(
    plan: PlanRef<'_>,
    draft: &Draft,
    texts: &HashMap<CString, usize>,
    row: PlanRef<'_>,
) -> Vec<String> {
    let mut out = Vec::new();
    match AssemblyKind::of(row) {
        Some(AssemblyKind::Wall) => {
            let id = row.text(c"typeId");
            for level in plan.field(c"levels").children() {
                let n = plan
                    .field(c"walls")
                    .children()
                    .filter(|w| {
                        w.text(c"levelId") == level.id()
                            && (w.is(c"typeId", id) || w.field(c"pony").is(c"lowerTypeId", id))
                    })
                    .count();
                if n > 0 {
                    out.push(format!("{} on {}", plural(n, "wall"), string(level.text(c"name"))));
                }
            }
            for (key, label) in [
                (c"exteriorWallType", "Exterior wall default"),
                (c"interiorWallType", "Interior wall default"),
            ] {
                if plan.settings().is(key, id) {
                    out.push(label.into());
                }
            }
        }
        Some(_) => {
            for link in &draft.links {
                let level = plan.field(c"levels").find_id(&link.level);
                for (slot, label, fits) in [
                    (&link.floor, "Floor of", floor_matches(level, row)),
                    (&link.roof, "Roof over", roof_matches(plan, &link.level, row)),
                ] {
                    if slot.as_c_str() == row.id() {
                        // The plan shows a new link only after OK.
                        let old = plan.field(STORE).find_id(row.id());
                        let settled = !draft.refit
                            && old.field(c"layers").stamp(0) == row.field(c"layers").stamp(0)
                            && [FLOOR_LINK, ROOF_LINK].iter().any(|k| level.is(k, row.id()));
                        let review = settled && !fits;
                        out.push(format!(
                            "{label} {}{}",
                            link.name,
                            if review { " (Review: changed in the plan)" } else { "" }
                        ));
                    }
                }
            }
        }
        None => {}
    }
    if let Some(&n) = texts.get(row.id()) {
        out.push(format!("{} with its fields", plural(n, "text")));
    }
    out
}
