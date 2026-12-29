//! The assembly list, the assembly editor and their small forms.
use super::model::*;
use super::output::*;
use crate::*;
use std::collections::HashMap;
use std::ffi::{CStr, CString};

const TITLE: &str = "Construction Assemblies";
const STALE: &str = "The plan changed while this window was open. Close it and open it again.";
/// Result of the list dialog when the schedule should open next.
const OPEN_SCHEDULE: i64 = 3;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn put(w: DialogWindow<'_>, id: i32, s: &str) {
    w.child_text(id, &wide(s));
}
fn child(w: DialogWindow<'_>, id: i32, limit: usize) -> String {
    let mut buf = [0; 1024];
    let text = w.read_child(id, &mut buf).unwrap_or_default();
    one_line(&String::from_utf16_lossy(text), limit)
}

unsafe fn ask(w: DialogWindow<'_>, text: &str, title: &str, flags: u32) -> bool {
    let answer = unsafe {
        native_prompt(w.handle, wide(text).as_mut_ptr(), wide(title).as_mut_ptr(), flags)
    };
    answer == 6 && w.is_live()
}

/// Depth of a framing size, such as 2x10 or I-11.875.
fn stock_depth(name: &CStr) -> Option<f64> {
    STUD_SIZES
        .iter()
        .find_map(|(size, depth)| (*size == name).then_some(*depth))
        .or_else(|| name.to_str().ok()?.strip_prefix("I-")?.parse().ok())
}

// One layer

struct LayerRules {
    initial: json::Owned,
    stud: CString,
}

/// # Safety
/// Only the synchronous layer inspector calls this, with its own rules.
unsafe extern "C" fn layer_rules(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    // SAFETY: the inspector was opened with these rules, which outlive it. It
    // rejects nested edits, so this is the only borrow.
    let rules = unsafe { &mut *context.cast::<LayerRules>() };
    let Some(now) = ui.draft(rules.initial.view()) else {
        return;
    };
    let now = now.view();
    let framed = now.is(c"role", c"framing");
    let air = now.is(c"role", c"air");
    let stud = now.text(c"stud").to_owned();
    let changed = framed && !stud.is_empty() && stud != rules.stud;
    if changed {
        let old = std::mem::replace(&mut rules.stud, stud.clone());
        if let Some(depth) = stock_depth(&stud) {
            ui.edit(|mut e| e.set_number(c"thickness", depth));
            let name = string(now.text(c"name"));
            let rest = name.strip_prefix(&string(&old)).filter(|_| !old.is_empty());
            if let Some(rest) = rest {
                let name = c_text(&format!("{}{rest}", string(&stud)));
                ui.edit(|mut e| e.set_text(c"name", &name));
                ui.refresh(c"name");
            }
            ui.refresh(c"thickness");
        }
    }
    ui.enable(c"material", !air);
    ui.enable(c"insulation", !air);
    ui.enable(c"stud", framed);
    ui.enable(c"spacing", framed);
}

fn layer_fields(kind: AssemblyKind, sheets: bool, materials: json::Owned) -> InspectorFields {
    let mut fields = InspectorFields::default();
    let page = wide_str!("Layer");
    fields.add(page, c"name", wide_str!("Name"), LABEL);
    fields
        .add(page, c"thickness", wide_str!("Thickness"), DISTANCE)
        .range(0.5, 0., 1200.);
    let roles = [
        c"standard=Standard|framing=Framing|cladding=Cladding|air=Air gap",
        c"standard=Standard|framing=Framing|cladding=Floor finish|air=Air gap",
        c"standard=Standard|framing=Framing|cladding=Roofing|air=Air gap",
    ];
    fields
        .add(page, c"role", wide_str!("Role"), CHOICE)
        .options(roles[kind as usize]);
    fields
        .add(page, c"material", wide_str!("Material"), CHOICE)
        .items(materials);
    let sizes = [
        c"2x3|2x4|2x6|2x8|2x10|2x12",
        c"2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16",
        c"2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16|truss=Truss",
    ];
    fields
        .add(page, c"stud", wide_str!("Framing size"), CHOICE)
        .options(sizes[kind as usize]);
    fields
        .add(page, c"spacing", wide_str!("Framing spacing"), POSITIVE)
        .range(16., 1., 240.);
    fields.add(page, c"insulation", wide_str!("Insulated"), CHECK_BOX);
    fields
        .add(page, c"r", wide_str!("Nominal R (0 = automatic)"), REAL_VALUE)
        .range(0., 0., 200.);
    let page = wide_str!("Note and price");
    fields.add(page, c"note", wide_str!("Note"), LABEL);
    fields.add(page, c"code", wide_str!("Reference code"), LABEL);
    fields
        .add(page, c"unitCost", wide_str!("Unit price (0 = price book)"), REAL_VALUE)
        .range(0., 0., 1e6);
    fields
        .add(page, c"costUnit", wide_str!("Priced by"), CHOICE)
        .initial(f64::from(sheets))
        .options(c"sf=Square foot|ea=4' x 8' sheet");
    fields.add(page, c"costCode", wide_str!("Price book code"), LABEL);
    if kind == AssemblyKind::Roof {
        fields
            .add(page, ROOF_AREA, wide_str!("Measured on"), CHOICE)
            .options(c"slope=Roof slope|flat=Flat ceiling");
    }
    fields
}

/// Edit one layer. Returns None if the form was canceled.
unsafe fn edit_layer(
    w: DialogWindow<'_>,
    kind: AssemblyKind,
    mut draft: json::Owned,
    others: f64,
) -> Option<json::Owned> {
    loop {
        // SAFETY: the list is detached and owned by the form's fields.
        let mut materials = unsafe { json::Owned::take_root(material_list()) }
            .unwrap_or_else(json::Owned::empty_array);
        if materials.view().find_id(c"default").is_null() {
            materials.edit().append_owned(named_choice(c"default", c"Default"));
        }
        let mut rules = LayerRules {
            initial: draft.view().duplicate()?,
            stud: draft.view().text(c"stud").to_owned(),
        };
        let deck = matches!(draft.view().text(c"material").to_bytes(), b"osb" | b"plywood");
        let options = Inspector {
            owner: w.handle,
            context: (&raw mut rules).cast(),
            on_edit: Some(layer_rules),
            ..Default::default()
        };
        // SAFETY: the draft and the rules outlive this synchronous form.
        let ok = unsafe {
            layer_fields(kind, deck, materials).edit_using(
                wide_str!("Assembly Layer"),
                &mut draft,
                options,
            )
        };
        if !ok || !w.is_live() {
            return None;
        }
        if draft.view().is(ROOF_AREA, c"slope") {
            draft.edit().unset(ROOF_AREA);
        }
        let problem = if !finish_layer(draft.edit(), others) {
            Some("Enter a layer name and keep the total thickness between 1/16 inch and 100 feet.")
        } else if draft.view().num(c"unitCost") > 0. || !draft.view().text(c"costCode").is_empty() {
            counted_by(kind, draft.view())
        } else {
            None
        };
        let Some(problem) = problem else {
            return Some(draft);
        };
        let text = if problem.starts_with("Enter") {
            problem.to_owned()
        } else {
            format!("{problem} Clear its price here so it is not counted twice.")
        };
        unsafe { ask(w, &text, "Assembly Layer", 48) };
        if !w.is_live() {
            return None;
        }
    }
}

// One assembly

struct Editor {
    kind: AssemblyKind,
    row: json::Owned,
    layers: json::Owned,
    /// Layer that takes up changes in the thickness of a wall type.
    main: CString,
    usage: CString,
    name: String,
    /// Marks of the other assemblies, in lower case.
    marks: Vec<String>,
    selected: i32,
}

/// Starting layers for a new floor or roof, taken from the plan's own setup.
fn starting_layers(plan: PlanRef<'_>, kind: AssemblyKind) -> json::Owned {
    let mut out = json::Owned::empty_array();
    let mut layers = out.edit();
    let mut add = |name: &str, inches: f64, role: &CStr, material: &CStr, framing: Option<(&CStr, f64)>| {
        let mut l = layers.append_object();
        l.set_text(c"id", &new_id(b'l'));
        l.set_text(c"name", &c_text(name));
        l.set_number(c"thickness", inches);
        l.set_text(c"role", role);
        l.set_text(c"material", material);
        if let Some((size, spacing)) = framing {
            l.set_text(c"stud", size);
            l.set_number(c"spacing", spacing);
        }
    };
    if kind == AssemblyKind::Floor {
        let levels = plan.field(c"levels");
        let level = levels
            .children()
            .skip(1)
            .find(|l| l.is(c"kind", c"floor"))
            .unwrap_or_else(|| levels.at(0));
        let (stock, spacing) = platform_framing(plan, level, false);
        let size = stock.name();
        let depth = stock_depth(size).unwrap_or(9.25);
        let size = if stock_depth(size).is_some() { size } else { c"2x10" };
        add("3/4\" OSB subfloor", 0.75, c"standard", c"osb", None);
        add(
            &format!("{} joists", string(size)),
            depth,
            c"framing",
            c"lumber-spf",
            Some((size, spacing)),
        );
    } else {
        let s = plan.settings();
        let depth = s.number(c"rafterDepth", 7.25);
        let spacing = clamp(s.number(c"rafterSpacing", 24.), 8., 48.);
        let truss = s.is(c"roofFraming", c"trusses");
        let size = STUD_SIZES
            .iter()
            .skip(1)
            .min_by(|a, b| (a.1 - depth).abs().total_cmp(&(b.1 - depth).abs()))
            .map_or(c"2x8", |s| s.0);
        let cover = s.text(c"roofMaterial");
        let cover = if cover.is_empty() { c"default" } else { cover };
        add("Roofing", 0.25, c"cladding", cover, None);
        add("7/16\" OSB sheathing", 0.4375, c"standard", c"osb", None);
        add(
            &if truss { "Trusses".into() } else { format!("{} rafters", string(size)) },
            depth,
            c"framing",
            c"lumber-spf",
            Some((if truss { c"truss" } else { size }, spacing)),
        );
    }
    add("1/2\" Drywall", 0.5, c"standard", c"drywall", None);
    out
}

impl Editor {
    /// Edit row `index`, or start a new one. `source` is an existing wall type
    /// for a new wall assembly.
    fn new(plan: PlanRef<'_>, draft: &Draft, kind: AssemblyKind, index: Option<usize>, source: &CStr) -> Option<Self> {
        let types = draft.types.view();
        let row = match index {
            Some(i) => draft.row(i).duplicate()?,
            None => {
                let mut row = json::Owned::empty_object();
                let mut e = row.edit();
                e.set_text(c"id", &new_id(b'a'));
                e.set_text(c"kind", kind.key());
                e.set_text(c"mark", &c_text(&draft.next_mark(kind)));
                if !source.is_empty() {
                    e.set_text(c"typeId", source);
                }
                row
            }
        };
        let id = row.view().text(c"typeId");
        let mut fresh = json::Owned::empty_object();
        let wall = if kind == AssemblyKind::Wall && id.is_empty() {
            default_layers(fresh.edit());
            fresh.view()
        } else {
            types.find_id(id)
        };
        let mut layers = if kind == AssemblyKind::Wall {
            wall.field(c"layers").duplicate().filter(|l| l.view().kind() == ARRAY)?
        } else if index.is_some() {
            row.view().field(c"layers").duplicate()?
        } else {
            starting_layers(plan, kind)
        };
        clean_layers(layers.edit());
        let main = layers.view().at(wall.num(c"main") as i32).id().to_owned();
        let marks = draft
            .rows
            .view()
            .children()
            .filter(|r| r.id() != row.view().id())
            .map(|r| string(r.text(c"mark")).to_lowercase())
            .collect();
        let name = match kind {
            _ if index.is_some() || !source.is_empty() => string(assembly_name(types, row.view())),
            AssemblyKind::Wall => "New wall".into(),
            AssemblyKind::Floor => "New floor".into(),
            AssemblyKind::Roof => "New roof".into(),
        };
        let usage = wall.text(c"use").to_owned();
        Some(Self {
            kind,
            layers,
            main,
            usage,
            name,
            marks,
            row,
            selected: 0,
        })
    }

    fn fill(&mut self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let n = self.layers.view().count();
        self.selected = self.selected.clamp(0, (n - 1).max(0));
        let (rows, total) = {
            // SAFETY: the plan and catalog are only read into owned text here.
            let (plan, library) =
                unsafe { (PlanRef::from_raw(plan()), PlanRef::from_raw(scene_library().data)) };
            let layers = self.layers.view();
            let rows: Vec<_> = layers
                .children()
                .map(|l| {
                    let own = |field| layer_field(plan, l, field).unwrap_or_default();
                    let id = l.text(c"material");
                    let named = material_named(library, plan, id).text(c"name");
                    let role = match (l.text(c"role").to_bytes(), self.kind) {
                        (b"air", _) => "Air gap",
                        (b"framing", _) => "Framing",
                        (b"cladding", AssemblyKind::Wall) => "Cladding",
                        (b"cladding", AssemblyKind::Floor) => "Finish",
                        (b"cladding", AssemblyKind::Roof) => "Roofing",
                        _ => "Standard",
                    };
                    [
                        own("name"),
                        own("thickness"),
                        role.into(),
                        string(if named.is_empty() { id } else { named }),
                        own("spacing"),
                        own("r"),
                        own("note"),
                    ]
                    .map(|s| wide(&s))
                })
                .collect();
            let r = total_text(plan, layers);
            let missing = missing_note(layers);
            let mut total = format!("Total thickness {}", plan_length_text(plan, thickness(layers)));
            if !r.is_empty() {
                total += &format!(", nominal {r}");
            }
            if !missing.is_empty() {
                total += &format!(". {missing}");
            }
            (rows, total + ".")
        };
        let Some(refresh) = list.refill() else { return };
        for (i, c) in rows.iter().enumerate() {
            list.insert([&c[0], &c[1], &c[2], &c[3], &c[4], &c[5], &c[6]], i as i64);
        }
        std::mem::drop(refresh);
        if n > 0 {
            list.select(self.selected);
        }
        put(w, 21, &total);
        self.enable(w);
    }

    fn enable(&self, w: DialogWindow<'_>) {
        let n = self.layers.view().count();
        for (id, on) in [
            (16, n < LAYERS),
            (17, n > 0),
            (18, n > 1),
            (19, self.selected > 0),
            (20, self.selected + 1 < n),
        ] {
            w.enable_child(id, on);
        }
    }

    /// Read the fields and check them. An error names the field to fix.
    fn read(&mut self, w: DialogWindow<'_>) -> Result<(), (i32, String)> {
        let mark = child(w, 10, 24);
        if mark.is_empty() {
            return Err((10, "Enter a mark, such as W1.".into()));
        }
        if self.marks.contains(&mark.to_lowercase()) {
            return Err((10, format!("The mark {mark} is already used.")));
        }
        let name = child(w, 11, 160);
        if name.is_empty() {
            return Err((11, "Enter a name.".into()));
        }
        let layers = self.layers.view();
        if !(0.0625..=1200.).contains(&thickness(layers)) {
            return Err((
                15,
                "Keep the total thickness between 1/16 inch and 100 feet.".into(),
            ));
        }
        if self.kind == AssemblyKind::Wall && self.main_layer().is_none() {
            return Err((15, "Keep one layer at least 1/16 inch thick.".into()));
        }
        self.name = name;
        let values = [
            (c"mark", mark),
            (c"description", child(w, 12, 800)),
            (c"code", child(w, 13, 40)),
        ];
        let mut row = self.row.edit();
        for (key, value) in values {
            if value.is_empty() {
                row.unset(key);
            } else {
                row.set_text(key, &c_text(&value));
            }
        }
        if let Some(usage) = w.combo_index(14).and_then(|i| TYPE_USES.get(i as usize)) {
            // An unknown use stays as it was until another one is chosen.
            if !self.usage.is_empty() || *usage != c"other" {
                self.usage = (*usage).to_owned();
            }
        }
        Ok(())
    }

    /// Keep the main layer of a wall, or pick its thickest framing.
    fn main_layer(&self) -> Option<i32> {
        let layers = self.layers.view();
        let thick = |l: PlanRef<'_>| l.num(c"thickness") >= 0.0625;
        layers
            .id_index(&self.main)
            .filter(|&i| thick(layers.at(i)))
            .or_else(|| {
                let score = |i: &i32| {
                    let l = layers.at(*i);
                    l.num(c"thickness") + if l.is(c"role", c"framing") { 1e4 } else { 0. }
                };
                (0..layers.count())
                    .filter(|&i| thick(layers.at(i)))
                    .max_by(|a, b| score(a).total_cmp(&score(b)))
            })
    }

    /// Put the finished assembly into the draft.
    fn store(mut self, draft: &mut Draft, index: Option<usize>) -> Option<usize> {
        clean_layers(self.layers.edit());
        if self.kind == AssemblyKind::Wall {
            let main = self.main_layer()?;
            let id = self.row.view().text(c"typeId").to_owned();
            let types = draft.types.view();
            let old = types.id_index(&id).filter(|_| !id.is_empty());
            let same = old.is_some_and(|i| types.at(i).text(c"name").to_bytes() == self.name.as_bytes());
            let edited = old.map_or(PlanRef::empty(), |i| types.at(i));
            let title = (!same).then(|| type_title(types, edited, &c_text(&self.name), false));
            let at = match old {
                Some(i) => i,
                None => {
                    if types.count() >= MAX_WALL_TYPES {
                        return None;
                    }
                    let id = entity_name(b'w');
                    let mut fresh = json::Owned::empty_object();
                    fresh.edit().set_text(c"id", &id);
                    self.row.edit().set_text(c"typeId", &id);
                    draft.types.edit().append_owned(fresh);
                    draft.types.view().count() - 1
                }
            };
            let mut list = draft.types.edit();
            let mut row = list.at(at);
            if let Some(title) = title {
                row.set_text(c"name", &title);
            }
            if !self.usage.is_empty() {
                row.set_text(c"use", &self.usage);
            }
            row.replace(c"layers", self.layers);
            row.set_number(c"main", f64::from(main));
        } else {
            let mut row = self.row.edit();
            row.set_text(c"name", &c_text(&self.name));
            row.replace(c"layers", self.layers);
        }
        let mut rows = draft.rows.edit();
        if let Some(i) = index {
            rows.exchange(i as i32, self.row);
            return Some(i);
        }
        // New rows follow the others of their kind.
        let at = rows
            .view()
            .children()
            .position(|r| AssemblyKind::of(r) > Some(self.kind))
            .unwrap_or(rows.view().count() as usize);
        rows.insert_owned(at as i32, self.row).then_some(at)
    }

    unsafe fn change_layer(&mut self, w: DialogWindow<'_>, list: ReportList<'_>, add: bool) {
        let layers = self.layers.view();
        let at = layers.at(self.selected);
        let (draft, others) = if add {
            if layers.count() >= LAYERS {
                return;
            }
            let mut fresh = json::Owned::empty_object();
            let mut e = fresh.edit();
            e.set_text(c"id", &new_id(b'l'));
            e.set_text(c"name", c"New Layer");
            e.set_text(c"role", c"standard");
            e.set_number(c"thickness", 0.5);
            e.set_text(c"material", c"drywall");
            (Some(fresh), thickness(layers))
        } else {
            (at.duplicate(), thickness(layers) - at.num(c"thickness"))
        };
        let Some(draft) = draft else { return };
        let Some(layer) = (unsafe { edit_layer(w, self.kind, draft, others) }) else {
            return;
        };
        let mut layers = self.layers.edit();
        if add {
            let to = (self.selected + 1).min(layers.view().count());
            if layers.insert_owned(to, layer) {
                self.selected = to;
            }
        } else {
            layers.exchange(self.selected, layer);
        }
        clean_layers(self.layers.edit());
        self.fill(w, list);
    }

    unsafe fn dispatch(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() || !matches!(msg, 272 | 273 | 78) {
            return 0;
        }
        // SAFETY: a standard list view in resource 311.
        let Some(list) = (unsafe { ReportList::attach(w, 15) }) else {
            return 0;
        };
        if msg == 272 {
            w.title(&wide(&format!("{} Assembly", self.kind.label())));
            for (id, limit) in [(10, 24), (11, 160), (12, 800), (13, 40)] {
                w.edit_limit(id, limit);
            }
            let row = self.row.view();
            put(w, 10, &string(row.text(c"mark")));
            put(w, 11, &self.name);
            put(w, 12, &string(row.text(c"description")));
            put(w, 13, &string(row.text(c"code")));
            let usage = TYPE_USES.iter().position(|u| *u == self.usage.as_c_str());
            w.combo(14, USE_LABELS, usage.unwrap_or(TYPE_USES.len() - 1) as i32);
            if self.kind != AssemblyKind::Wall {
                w.hide_child(14);
                w.hide_child(23);
            }
            list.configure();
            list.fixed_columns(
                [
                    if self.kind == AssemblyKind::Wall {
                        &wide_str!("Layer (outside to inside)")[..]
                    } else {
                        wide_str!("Layer (top to bottom)")
                    },
                    wide_str!("Thickness"),
                    wide_str!("Role"),
                    wide_str!("Material"),
                    wide_str!("Framing"),
                    wide_str!("Nominal R"),
                    wide_str!("Note"),
                ],
                [112, 46, 44, 76, 52, 42, 46],
                &[1, 5],
            );
            put(w, 22, R_NOTE);
            self.fill(w, list);
            w.focus_edit(11, true);
            return 0;
        }
        if msg == 78 {
            // SAFETY: Windows is dispatching this notification.
            match unsafe { list.event(wp, lp) } {
                Some(ReportEvent::Changed) => {
                    if let Some(i) = list.selected().filter(|&i| i != self.selected) {
                        self.selected = i;
                        self.enable(w);
                    }
                }
                Some(ReportEvent::Return | ReportEvent::Click { twice: true, .. }) => unsafe {
                    self.change_layer(w, list, false)
                },
                _ => return 0,
            }
            return 1;
        }
        match ((wp & 65535) as i32, wp >> 16) {
            (1, _) => match self.read(w) {
                Ok(()) => w.end(true),
                Err((id, text)) => {
                    put(w, 22, &text);
                    if id < 15 {
                        w.focus_edit(id, true);
                    }
                }
            },
            (2, _) => w.end(false),
            // The message about a wrong entry goes away with the next edit.
            (10..=13, 768) => put(w, 22, R_NOTE),
            (id @ (16 | 17), 0) => unsafe { self.change_layer(w, list, id == 16) },
            (18, 0) if self.layers.view().count() > 1 => {
                self.layers.edit().remove(self.selected);
                self.fill(w, list);
            }
            (id @ (19 | 20), 0) => {
                let to = self.selected + if id == 19 { -1 } else { 1 };
                if (0..self.layers.view().count()).contains(&to)
                    && self.layers.edit().swap_slots(self.selected, to)
                {
                    self.selected = to;
                    self.fill(w, list);
                }
            }
            _ => return 0,
        }
        1
    }
}

const R_NOTE: &str = "R-values are nominal and leave out framing and air films. They are a calculation aid, not a code compliance finding.";

// The list

struct Manager {
    draft: Draft,
    texts: HashMap<CString, usize>,
    /// A selected text that can take a field.
    note: Option<CString>,
    uses: Vec<Vec<String>>,
    selected: usize,
    mark: Option<PropertyMark>,
}

impl Manager {
    fn len(&self) -> usize {
        self.draft.rows.view().count() as usize
    }

    fn kind(&self) -> Option<AssemblyKind> {
        AssemblyKind::of(self.draft.row(self.selected))
    }

    fn fill(&mut self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let n = self.len();
        self.selected = self.selected.min(n.saturating_sub(1));
        let rows: Vec<_> = {
            // SAFETY: the plan is only read into owned text here.
            let plan = unsafe { PlanRef::from_raw(plan()) };
            let draft = &self.draft;
            self.uses = (0..n)
                .map(|i| uses(plan, draft, &self.texts, draft.row(i)))
                .collect();
            let types = draft.types.view();
            (0..n)
                .map(|i| {
                    let row = draft.row(i);
                    let own = |field| assembly_field(plan, types, row, field).unwrap_or_default();
                    let broken = assembly_layers(types, row).count() == 0;
                    let review = broken || self.uses[i].iter().any(|u| u.contains("(Review"));
                    let used = match self.uses[i].len() {
                        _ if review => "Review".into(),
                        0 => "Not used".into(),
                        1 => self.uses[i][0].clone(),
                        n => format!("{n} places"),
                    };
                    let name = if broken { "Wall type is missing".into() } else { own("name") };
                    [own("mark"), own("type"), name, own("thickness"), own("r"), used]
                        .map(|s| wide(&s))
                })
                .collect()
        };
        let Some(refresh) = list.refill() else { return };
        for (i, c) in rows.iter().enumerate() {
            list.insert([&c[0], &c[1], &c[2], &c[3], &c[4], &c[5]], i as i64);
        }
        std::mem::drop(refresh);
        if n > 0 {
            list.select(self.selected as i32);
        }
        self.show_uses(w);
    }

    fn show_uses(&self, w: DialogWindow<'_>) {
        let text = match self.uses.get(self.selected) {
            None => "Choose New to describe a wall, floor or roof once.".into(),
            Some(uses) if uses.is_empty() => "Not used yet.".into(),
            Some(uses) => uses.join("\r\n"),
        };
        put(w, 18, &text);
        let n = self.len();
        let same = |to: Option<usize>| {
            to.is_some_and(|i| i < n && AssemblyKind::of(self.draft.row(i)) == self.kind())
        };
        let whole = n > 0
            && assembly_layers(self.draft.types.view(), self.draft.row(self.selected)).count() > 0;
        let linkable = (0..n).any(|i| AssemblyKind::of(self.draft.row(i)) != Some(AssemblyKind::Wall));
        for (id, on) in [
            (11, n < LIMIT as usize),
            (12, whole),
            (13, whole && n < LIMIT as usize),
            (14, n > 0),
            (15, same(self.selected.checked_sub(1))),
            (16, same(Some(self.selected + 1))),
            (17, n > 0),
            (20, linkable),
            (21, whole),
            (22, n > 0),
        ] {
            w.enable_child(id, on);
        }
    }

    unsafe fn open(&mut self, w: DialogWindow<'_>, kind: AssemblyKind, index: Option<usize>, source: &CStr) {
        // SAFETY: the editor copies what it needs before its dialog opens.
        let editor = unsafe {
            Editor::new(PlanRef::from_raw(plan()), &self.draft, kind, index, source)
        };
        let Some(editor) = editor else { return };
        let (ok, editor) = unsafe { run_form(w.handle, 311, editor, Editor::dispatch) };
        if ok != 1 || !w.is_live() {
            return;
        }
        match editor.store(&mut self.draft, index) {
            Some(i) => self.selected = i,
            None => put(w, 19, "This plan cannot hold more wall types."),
        }
    }

    unsafe fn create(&mut self, w: DialogWindow<'_>) {
        let mut choices = vec![
            ListChoice::new(c"New wall", c"Also adds a wall type", 0, true),
            ListChoice::new(c"New floor", c"Subfloor, joists and ceiling", 1, true),
            ListChoice::new(c"New roof", c"Roofing, sheathing and rafters", 2, true),
        ];
        let mut ids = Vec::new();
        let rows = self.draft.rows.view();
        for kind in self.draft.types.view().children() {
            let taken = rows.children().any(|r| r.is(c"typeId", kind.id()));
            if !taken && kind.field(c"layers").count() > 0 {
                choices.push(ListChoice::new(
                    kind.text(c"name"),
                    c"Wall type in this plan",
                    3 + ids.len() as i32,
                    true,
                ));
                ids.push(kind.id().to_owned());
            }
        }
        let prompt = ChoicePrompt::new(wide_str!("New Assembly"), choices, 0, wide_str!("Next"));
        let picked = unsafe { prompt.show(w.handle) };
        if !w.is_live() || picked < 0 {
            return;
        }
        let (kind, source) = match picked {
            0..=2 => (AssemblyKind::ALL[picked as usize], c""),
            i => match ids.get(i as usize - 3) {
                Some(id) => (AssemblyKind::Wall, id.as_c_str()),
                None => return,
            },
        };
        unsafe { self.open(w, kind, None, source) };
    }

    /// Copy an assembly. A copied wall gets a wall type of its own.
    fn duplicate(&mut self) -> Option<()> {
        let source = self.draft.row(self.selected);
        let kind = AssemblyKind::of(source)?;
        let mark = self.draft.next_mark(kind);
        let mut row = source.duplicate()?;
        if kind == AssemblyKind::Wall {
            let types = self.draft.types.view();
            let old = types.find_id(source.text(c"typeId"));
            let title = type_title(types, PlanRef::empty(), old.text(c"name"), true);
            let mut copy = old.duplicate().filter(|_| types.count() < MAX_WALL_TYPES)?;
            let id = entity_name(b'w');
            copy.edit().set_text(c"id", &id);
            copy.edit().set_text(c"name", &title);
            self.draft.types.edit().append_owned(copy);
            row.edit().set_text(c"typeId", &id);
        } else {
            let name = format!("{} Copy", string(source.text(c"name")));
            row.edit().set_text(c"name", &c_text(&one_line(&name, 160)));
        }
        let mut e = row.edit();
        e.set_text(c"id", &new_id(b'a'));
        e.set_text(c"mark", &c_text(&mark));
        // A reference code points to one assembly.
        e.unset(c"code");
        self.draft.rows.edit().insert_owned(self.selected as i32 + 1, row);
        self.selected += 1;
        Some(())
    }

    unsafe fn delete(&mut self, w: DialogWindow<'_>) {
        let Some(places) = self.uses.get(self.selected) else { return };
        let row = self.draft.row(self.selected);
        let mark = string(row.text(c"mark"));
        if !places.is_empty() {
            let keeps = if self.kind() == Some(AssemblyKind::Wall) {
                "Walls keep their wall type and layers."
            } else {
                "Floors and roofs keep their present structure."
            };
            let more = if places.len() > 12 { "\n..." } else { "" };
            let shown = places.iter().take(12).cloned().collect::<Vec<_>>().join("\n");
            let text = format!(
                "{mark} is in use:\n{shown}{more}\n\nDelete it anyway? {keeps} Texts that show its fields will read [missing assembly]."
            );
            if !unsafe { ask(w, &text, TITLE, 4 | 48 | 256) } {
                return;
            }
        }
        self.draft.remove(self.selected);
    }

    unsafe fn renumber(&mut self, w: DialogWindow<'_>) {
        let Some(kind) = self.kind() else { return };
        let mut draft = json::Owned::empty_object();
        draft.edit().set_text(c"prefix", &c_text(kind.letter()));
        draft.edit().set_number(c"start", 1.);
        let mut fields = InspectorFields::default();
        let page = wide_str!("Marks");
        fields.add(page, c"prefix", wide_str!("Prefix"), LABEL);
        fields
            .add(page, c"start", wide_str!("Start at"), INTEGER)
            .range(1., 1., 9999.);
        let title = wide(&format!("Renumber {} Assemblies", kind.label()));
        let options = Inspector { owner: w.handle, ..Default::default() };
        if !unsafe { fields.edit_using(&title, &mut draft, options) } || !w.is_live() {
            return;
        }
        let prefix = one_line(&string(draft.view().text(c"prefix")), 16);
        let start = draft.view().number(c"start", 1.).clamp(1., 9999.) as i32;
        let result = self.draft.renumber(kind, &prefix, start);
        put(w, 19, &match result {
            Ok(()) => "Renumbered in list order. Every link still points to the same assembly.".into(),
            Err(text) => text,
        });
    }

    unsafe fn link(&mut self, w: DialogWindow<'_>) {
        let choices = |kind: AssemblyKind| {
            let mut items = json::Owned::empty_array();
            items.edit().append_owned(named_choice(c"none", c"None"));
            for row in self.draft.rows.view().children().filter(|r| AssemblyKind::of(*r) == Some(kind)) {
                let label = format!("{}  {}", string(row.text(c"mark")), string(row.text(c"name")));
                items.edit().append_owned(named_choice(row.id(), &c_text(&label)));
            }
            items
        };
        let mut draft = json::Owned::empty_object();
        let mut fields = InspectorFields::default();
        let mut slots = Vec::new();
        for (kind, page) in [
            (AssemblyKind::Floor, &wide_str!("Floors")[..]),
            (AssemblyKind::Roof, wide_str!("Roofs")),
        ] {
            for (i, link) in self.draft.links.iter().enumerate() {
                let (id, fits) = match kind {
                    AssemblyKind::Floor => (&link.floor, link.floors),
                    _ => (&link.roof, link.roofs),
                };
                if !fits && id.is_empty() {
                    continue;
                }
                let key = c_text(&format!("{}{i}", string(kind.key())));
                draft
                    .edit()
                    .set_text(&key, if id.is_empty() { c"none" } else { id });
                fields
                    .add(page, &key, &wide(&link.name), CHOICE)
                    .items(choices(kind));
                slots.push((kind, i, key));
            }
        }
        if slots.is_empty() {
            put(w, 19, "This plan has no framed floors or roof planes yet.");
            return;
        }
        let options = Inspector { owner: w.handle, ..Default::default() };
        if !unsafe { fields.edit_using(wide_str!("Floors and Roofs"), &mut draft, options) }
            || !w.is_live()
        {
            return;
        }
        for (kind, i, key) in slots {
            let id = draft.view().text(&key);
            let id = if id == c"none" { CString::default() } else { id.to_owned() };
            let link = &mut self.draft.links[i];
            *(if kind == AssemblyKind::Floor { &mut link.floor } else { &mut link.roof }) = id;
        }
        self.draft.refit = true;
        put(w, 19, "OK will update joists, rafters, thickness and quantities on these floors and roofs.");
    }

    unsafe fn text_field(&mut self, w: DialogWindow<'_>) {
        let (choices, names) = {
            // SAFETY: the plan is only read into owned text here.
            let plan = unsafe { PlanRef::from_raw(plan()) };
            let types = self.draft.types.view();
            let row = self.draft.row(self.selected);
            let base = format!("assembly.{}", string(row.id()));
            let mut found = Vec::new();
            for (field, label) in FIELDS {
                let value = assembly_field(plan, types, row, field).unwrap_or_default();
                found.push((label.to_owned(), value, format!("{base}.{field}")));
            }
            for (i, layer) in assembly_layers(types, row).children().enumerate() {
                for (field, label) in LAYER_FIELDS {
                    let value = layer_field(plan, layer, field).unwrap_or_default();
                    if !value.is_empty() {
                        let label = format!("Layer {}: {label}", i + 1);
                        found.push((label, value, format!("{base}.{}.{field}", string(layer.id()))));
                    }
                }
            }
            let mut choices = Vec::new();
            let mut names = Vec::new();
            for (i, (label, value, name)) in found.into_iter().enumerate() {
                let hint = if value.is_empty() { "Blank".into() } else { one_line(&value, 90) };
                choices.push(ListChoice::new(&c_text(&label), &c_text(&hint), i as i32, true));
                names.push(name);
            }
            (choices, names)
        };
        let title = wide_str!("Text Field");
        let (picked, copy) = if self.note.is_some() {
            let (i, button) = unsafe {
                ChoicePrompt::new(title, choices, 0, wide_str!("Add to Text"))
                    .show_actions(w.handle, Some([wide_str!("Copy"), wide_str!("Copy All Layers")]))
            };
            (if button == ChoiceButton::Right { 5 } else { i }, button != ChoiceButton::Primary)
        } else {
            (unsafe { ChoicePrompt::new(title, choices, 0, wide_str!("Copy")).show(w.handle) }, true)
        };
        let Some(name) = usize::try_from(picked).ok().and_then(|i| names.get(i)) else {
            return;
        };
        if !w.is_live() {
            return;
        }
        let token = format!("%{name}%");
        if copy {
            // SAFETY: the text is copied before the clipboard opens.
            let ok = unsafe { copy_text(w.handle, c_text(&token).as_ptr().cast_mut()) };
            put(w, 19, if ok {
                "Copied. Paste it into any text. It keeps showing this assembly after marks change."
            } else {
                "The clipboard is busy. Try again."
            });
        } else if let Some(id) = self.note.clone() {
            self.draft.insert = Some((id, token));
            put(w, 19, "OK will add this field to the selected text.");
        }
    }

    /// Try every change on a copy, so a problem leaves the plan as it was.
    unsafe fn check(&self) -> Result<bool, String> {
        if !self.mark.as_ref().is_some_and(|m| unsafe { m.current() }) {
            return Err(STALE.into());
        }
        if self.draft.too_large() {
            return Err("Assemblies are limited to 512 KB in one plan. Shorten some notes.".into());
        }
        // SAFETY: the plan is only read while it is copied.
        let copy = unsafe { PlanRef::from_raw(plan()) }.duplicate();
        let Some(mut copy) = copy else {
            return Err("There is not enough memory for this change.".into());
        };
        self.draft.apply(copy.edit())
    }

    unsafe fn dispatch(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() || !matches!(msg, 272 | 273 | 78) {
            return 0;
        }
        // SAFETY: a standard list view in resource 310.
        let Some(list) = (unsafe { ReportList::attach(w, 10) }) else {
            return 0;
        };
        if msg == 272 {
            list.configure();
            list.fixed_columns(
                [
                    wide_str!("Mark"),
                    wide_str!("Type"),
                    wide_str!("Name"),
                    wide_str!("Thickness"),
                    wide_str!("Nominal R"),
                    wide_str!("Used By"),
                ],
                [36, 34, 158, 54, 48, 88],
                &[3, 4],
            );
            self.fill(w, list);
            return 1;
        }
        if msg == 78 {
            // SAFETY: Windows is dispatching this notification.
            match unsafe { list.event(wp, lp) } {
                Some(ReportEvent::Changed) => {
                    if let Some(i) = list.selected().filter(|&i| i as usize != self.selected) {
                        self.selected = i as usize;
                        self.show_uses(w);
                    }
                    return 1;
                }
                Some(ReportEvent::Return | ReportEvent::Click { twice: true, .. })
                    if w.child_enabled(12) => {}
                _ => return 0,
            }
        }
        let (id, event) = if msg == 78 { (12, 0) } else { ((wp & 65535) as i32, wp >> 16) };
        match (id, event) {
            (1, _) | (22, 0) => {
                match unsafe { self.check() } {
                    Ok(_) => w.end_with(if id == 1 { 1 } else { OPEN_SCHEDULE }),
                    Err(text) => put(w, 19, &text),
                }
                return 1;
            }
            (2, _) => {
                w.end(false);
                return 1;
            }
            (11..=17 | 20 | 21, 0) => put(w, 19, ""),
            _ => return 0,
        }
        match id {
            11 => unsafe { self.create(w) },
            12 => {
                if let Some(kind) = self.kind() {
                    unsafe { self.open(w, kind, Some(self.selected), c"") }
                }
            }
            13 => {
                self.duplicate();
            }
            14 => unsafe { self.delete(w) },
            15 | 16 => {
                let to = if id == 15 { self.selected.wrapping_sub(1) } else { self.selected + 1 };
                if to < self.len() && AssemblyKind::of(self.draft.row(to)) == self.kind() {
                    self.draft.rows.edit().swap_slots(self.selected as i32, to as i32);
                    self.selected = to;
                }
            }
            17 => unsafe { self.renumber(w) },
            20 => unsafe { self.link(w) },
            _ => unsafe { self.text_field(w) },
        }
        if w.is_live() {
            self.fill(w, list);
        }
        1
    }
}

/// A selected plan text that can show a field.
unsafe fn selected_text(plan: PlanRef<'_>) -> Option<CString> {
    let row = plan.field(c"annotations").resolve_child(app().sel.get());
    let fits = matches!(
        row.text(c"kind").to_bytes(),
        b"text" | b"note" | b"callout" | b"label"
    );
    (fits && !row.id().is_empty()).then(|| row.id().to_owned())
}

pub(super) unsafe fn show() {
    if !on_editor_thread() || visiting_specs() || plan().is_null() {
        return;
    }
    let guard = EditorGuard::enter();
    let state = {
        // SAFETY: the form owns everything it shows. The mark only compares.
        let (view, mark) = unsafe { (PlanRef::from_raw(plan()), PropertyMark::capture()) };
        Manager {
            draft: Draft::read(view),
            texts: text_uses(view),
            note: unsafe { selected_text(view) },
            uses: Vec::new(),
            selected: 0,
            mark,
        }
    };
    let (result, state) = unsafe { run_form(app().main.get(), 310, state, Manager::dispatch) };
    if result != 1 && result != OPEN_SCHEDULE {
        return;
    }
    // Nothing is dispatched between this check and the one edit below.
    if unsafe { state.check() } == Ok(true) {
        // SAFETY: no view of the plan is held, and the same change worked on
        // a copy of this plan.
        if unsafe { state.draft.apply(PlanEdit::from_raw(plan())) } == Ok(true) {
            app().action.set(fixed_text(c"Construction Assemblies"));
            unsafe { changed(true) };
        }
    }
    std::mem::drop(guard);
    if result == OPEN_SCHEDULE {
        unsafe { show_catalog_schedule(SCHEDULE) };
    }
}
