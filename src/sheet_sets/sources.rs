//! Finds everything in the plan that a drawing set can show, and measures
//! it once. The dialog then works from these facts alone.
use super::compose::*;
use super::pack::*;
use super::*;

const MAX_SECTIONS: usize = 24;
const MAX_DETAILS: usize = 400;
const MAX_VIEWS: usize = 16;
const MAX_NOTES: usize = 32;
/// The stored layer set for a site plan, which has no stock version.
pub(super) const SITE_SET: &CStr = c"site-plan";

/// Stock layer sets for the kinds of plans.
fn plan_set(kind: Kind) -> &'static CStr {
    match kind {
        Kind::Site => SITE_SET,
        Kind::Foundation => c"foundation-plan",
        Kind::Framing => c"framing-plan",
        Kind::Roof => c"roof-plan",
        Kind::Electrical => c"electrical-plan",
        Kind::Plumbing => c"plumbing-plan",
        Kind::Hvac => c"hvac-plan",
        _ => c"floor-plan",
    }
}

fn joined(a: Bounds, b: Bounds) -> Bounds {
    let mut out = a;
    if b.valid {
        grow(&mut out, b.lo);
        grow(&mut out, b.hi);
    }
    out
}

/// Numbers in a camera are rounded, so a saved page reads back the same.
fn rounded(value: &mut PlanEdit<'_>, depth: u32) {
    if depth == 0 {
        return;
    }
    for i in 0..value.view().count() {
        let mut child = value.at(i);
        match child.view().kind() {
            OBJECT | ARRAY => rounded(&mut child, depth - 1),
            STRING | NIL => {}
            _ => {
                let number = child.view().scalar_number();
                if number.fract() != 0. {
                    child.update_scalar((number * 1000.).round() / 1000.);
                }
            }
        }
    }
}

fn item(kind: &CStr, title: &CStr) -> json::Owned {
    let mut out = json::Owned::empty_object();
    let mut row = out.edit();
    row.set_text(c"kind", kind);
    row.set_text(c"title", title);
    row.set_flag(c"showTitle", true);
    out
}

fn view_item(kind: &CStr, title: &CStr) -> json::Owned {
    let mut out = item(kind, title);
    out.edit().set_flag(c"generatedTitle", true);
    out
}

/// Roles use punctuation of their own, and are limited in length. An ID
/// from another program that does not fit is replaced by a print of it.
fn stable_name(id: &CStr) -> String {
    match id.to_str() {
        Ok(text)
            if text.len() <= 80
                && text
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) =>
        {
            text.to_owned()
        }
        _ => format!("id-{:016x}", print_of(json::Owned::text(id).view())),
    }
}

struct Gather<'a> {
    drawing: PlanRef<'a>,
    library: PlanRef<'a>,
    sources: Vec<Source>,
}

impl<'a> Gather<'a> {
    fn push(&mut self, kind: Kind, id: &CStr, item: json::Owned) -> &mut Source {
        let title = item.view().text(c"title").to_owned();
        self.sources.push(Source {
            order: self.sources.len(),
            kind,
            id: stable_name(id),
            title,
            item,
            drawn: Bounds::default(),
            table: None,
            height: 0.,
            set: None,
            review: "",
        });
        let last = self.sources.len() - 1;
        &mut self.sources[last]
    }

    /// The layer set to print with, and the stock one to add if none fits.
    fn layer_set(&self, kind: Kind) -> (CString, bool) {
        let wanted = plan_set(kind);
        let sets = self.drawing.field(c"layerSets");
        if !sets.find_id(wanted).is_null() {
            return (wanted.to_owned(), false);
        }
        let title = kind.info().title;
        let same = sets.children().find(|set| {
            let name = clean_line(set.text(c"name"), 120);
            name.eq_ignore_ascii_case(title) && !set.id().is_empty()
        });
        same.map_or_else(
            || (wanted.to_owned(), true),
            |set| (set.id().to_owned(), false),
        )
    }

    /// Outline of the walls and roofs on a floor.
    fn building(&self, level: &CStr) -> Bounds {
        let mut out = Bounds::default();
        for wall in self
            .drawing
            .field(c"walls")
            .children()
            .filter(|w| w.is(c"levelId", level))
        {
            grow(&mut out, wall.point(c"a"));
            grow(&mut out, wall.point(c"b"));
        }
        for roof in self
            .drawing
            .field(c"roofPlanes")
            .children()
            .filter(|r| r.is(c"levelId", level))
        {
            for q in roof.field(c"outline").children().map(PlanRef::xy) {
                grow(&mut out, q);
            }
        }
        out
    }

    /// # Safety
    /// The drawing is the one open in the editor, on its own thread.
    unsafe fn plan(&mut self, kind: Kind, level: PlanRef<'_>, title: &CStr) {
        if level.id().is_empty() {
            return;
        }
        let (set, missing) = self.layer_set(kind);
        let mut row = view_item(c"plan", title);
        row.edit().set_text(c"levelId", level.id());
        let shown = if missing {
            self.drawing.text(c"activeLayerSet")
        } else {
            &set
        };
        row.edit().set_text(c"layerSetId", shown);
        // SAFETY: the item is separate from the drawing.
        let mut drawn = unsafe { measured_sheet_extent(row.view()) };
        if missing {
            drawn = joined(drawn, self.building(level.id()));
        }
        if !drawn.valid {
            return;
        }
        row.edit().set_text(c"layerSetId", &set);
        let source = self.push(kind, level.id(), row);
        source.drawn = drawn;
        source.set = missing.then_some(set);
    }

    /// Floors that have this kind of content. With more than one floor, the
    /// title names each.
    ///
    /// # Safety
    /// As for `plan`.
    unsafe fn plans(&mut self, kind: Kind, wanted: impl Fn(&CStr) -> bool) {
        let levels = self.drawing.field(c"levels");
        let found: Vec<PlanRef<'a>> = levels.children().filter(|l| wanted(l.id())).collect();
        for &level in &found {
            let title = if found.len() == 1 && kind != Kind::Floor {
                native(kind.info().title)
            } else {
                let floor = floor_title(level.text(c"name"))
                    .to_string_lossy()
                    .into_owned();
                let floor = floor.strip_suffix(" Plan").unwrap_or(&floor).to_owned();
                match kind {
                    Kind::Floor => native(&format!("{floor} Plan")),
                    _ => native(&format!("{floor} {}", kind.info().title)),
                }
            };
            // SAFETY: passed on from the caller.
            unsafe { self.plan(kind, level, &title) };
        }
    }

    fn on_level(&self, group: &CStr, level: &CStr) -> bool {
        self.drawing
            .field(group)
            .children()
            .any(|o| o.is(c"levelId", level))
    }

    fn runs(&self, level: &CStr, air: bool) -> bool {
        self.drawing
            .field(c"mepRuns")
            .children()
            .filter(|run| run.is(c"levelId", level))
            .any(|run| run_definition(self.library, run).is(c"system", c"air") == air)
    }

    /// # Safety
    /// As for `plan`.
    unsafe fn all_plans(&mut self) {
        let (drawing, library) = (self.drawing, self.library);
        // SAFETY: every measurement reads the open drawing on its thread.
        unsafe {
            let terrain = drawing.field(c"terrain");
            let site = [c"propertyLines", c"paved", c"fences", c"terrainWalls"]
                .iter()
                .any(|group| drawing.field(group).count() > 0)
                || (terrain.kind() == OBJECT && !terrain.flag(c"cleared"));
            if site {
                self.plan(Kind::Site, first_site_floor(drawing), c"Site Plan");
            }
            self.plans(Kind::Floor, |id| {
                level_plan(drawing, id) == LevelPlan::Floor
            });
            self.plans(Kind::Foundation, |id| {
                level_plan(drawing, id) == LevelPlan::Foundation
            });
            self.plans(Kind::Framing, |id| {
                drawing.field(c"framingMembers").children().any(|member| {
                    let shown = member.text(c"planLevelId");
                    let shown = if shown.is_empty() {
                        member.text(c"levelId")
                    } else {
                        shown
                    };
                    shown == id
                })
            });
        }
        let level_ids: Vec<&CStr> = drawing
            .field(c"levels")
            .children()
            .map(PlanRef::id)
            .collect();
        let having = |test: &dyn Fn(&CStr) -> bool| -> HashSet<&CStr> {
            level_ids.iter().copied().filter(|id| test(id)).collect()
        };
        let roofs = having(&|id| self.on_level(c"roofPlanes", id));
        let electrical = having(&|id| {
            self.on_level(c"wires", id)
                || has_category(drawing, library, id, &[b"Electrical", b"Lighting"])
        });
        let plumbing = having(&|id| {
            self.runs(id, false)
                || has_category(drawing, library, id, &[b"Plumbing", b"Mechanical/Plumbing"])
        });
        let hvac = having(&|id| {
            self.runs(id, true) || has_category(drawing, library, id, &[b"Mechanical/HVAC"])
        });
        // SAFETY: as above.
        unsafe {
            self.plans(Kind::Roof, |id| roofs.contains(id));
            self.plans(Kind::Electrical, |id| electrical.contains(id));
            self.plans(Kind::Plumbing, |id| plumbing.contains(id));
            self.plans(Kind::Hvac, |id| hvac.contains(id));
        }
    }

    /// # Safety
    /// As for `plan`.
    unsafe fn elevations(&mut self) {
        if self.drawing.field(c"walls").count() == 0 {
            return;
        }
        for side in [c"front", c"back", c"left", c"right"] {
            let mut row = view_item(c"elevation", side_title(side));
            row.edit().set_text(c"side", side);
            // SAFETY: the item is separate from the drawing.
            let drawn = unsafe { sheet_view_extent(row.view()) };
            if drawn.valid {
                self.push(Kind::Elevation, side, row).drawn = drawn;
            }
        }
    }

    /// # Safety
    /// As for `plan`.
    unsafe fn sections(&mut self) {
        let saved: Vec<PlanRef<'a>> = self
            .drawing
            .field(c"cameras")
            .children()
            .filter(|cam| {
                cam.is(c"view", c"section") && cam.has(c"section") && !cam.id().is_empty()
            })
            .take(MAX_SECTIONS)
            .collect();
        for cam in &saved {
            let name = cam.text(c"name");
            let mut row = view_item(
                c"elevation",
                if name.is_empty() {
                    c"Building Section"
                } else {
                    name
                },
            );
            link_sheet_source(row.edit(), *cam);
            if row.view().has(c"pose") {
                rounded(&mut row.edit().field(c"pose"), 8);
            }
            // SAFETY: the item is separate from the drawing.
            let drawn = unsafe { sheet_view_extent(row.view()) };
            if drawn.valid {
                self.push(Kind::Section, cam.id(), row).drawn = drawn;
            }
        }
        if !saved.is_empty() || self.drawing.field(c"walls").count() == 0 {
            return;
        }
        let extent = model_extent(self.library, self.drawing);
        for (i, [a, b]) in automatic_cuts(self.drawing, extent.bounds)
            .into_iter()
            .enumerate()
        {
            let (id, title) = if i == 0 {
                (c"auto-cross", c"Building Section A")
            } else {
                (c"auto-long", c"Building Section B")
            };
            let mut row = item(c"elevation", title);
            let mut pose = json::Owned::empty_object();
            pose.edit().set_text(c"kind", c"orthographic");
            pose.edit().set_text(c"view", c"section");
            let center = mul(add(extent.bounds.lo, extent.bounds.hi), 0.5);
            pose.edit().replace(c"section", section_data(a, b, center));
            fit_section_view(pose.edit(), extent, 1.5);
            rounded(&mut pose.edit(), 8);
            row.edit().replace(c"pose", pose);
            // SAFETY: the item is separate from the drawing.
            let drawn = unsafe { sheet_view_extent(row.view()) };
            if drawn.valid {
                let source = self.push(Kind::Section, id, row);
                source.drawn = drawn;
                source.review = "The section cuts were placed automatically. Check where they cut, or add your own section cameras.";
            }
        }
    }

    /// # Safety
    /// As for `plan`.
    unsafe fn schedules(&mut self) {
        let schedules = self.library.field(c"schedules");
        for schedule in schedules.children().take(64) {
            let key = schedule.id();
            // Framing lists belong with a material order, not on a page. One
            // schedule of all assemblies covers the separate ones.
            if key.is_empty() || key == c"framing" || construction::part_schedule(key) {
                continue;
            }
            let sum = key != c"room-finish-schedule";
            // SAFETY: the table is a new tree that is owned here.
            let table = unsafe {
                json::Owned::take_root(schedule_table(
                    self.drawing.as_ptr().cast_mut(),
                    key.as_ptr().cast_mut(),
                    null_mut(),
                    sum,
                ))
            };
            let Some(table) =
                table.filter(|t| !t.view().flag(c"limited") && t.view().field(c"rows").count() > 0)
            else {
                continue;
            };
            let name = [c"title", c"name"]
                .into_iter()
                .map(|k| schedule.text(k))
                .find(|t| !t.is_empty())
                .unwrap_or(key);
            let mut row = item(c"schedule", name);
            row.edit().set_text(c"scheduleId", key);
            row.edit().set_flag(c"sumSimilar", sum);
            if let Some(spec) = self.drawing.field(c"scheduleSpecs").field(key).duplicate() {
                if spec.view().kind() == OBJECT {
                    row.edit().replace(c"spec", spec);
                }
            }
            let notes = key == c"note-schedule";
            let kind = if notes { Kind::Notes } else { Kind::Schedule };
            self.push(kind, key, row).table = Some(table);
        }
    }

    /// Notes that the project keeps as text macros. None are made up.
    fn notes(&mut self) {
        let macros = self.drawing.settings().field(c"textMacros");
        let mut found = Vec::new();
        for row in macros.children() {
            let Ok(name) = row.text(c"name").to_str() else {
                continue;
            };
            let simple =
                name.len() <= 80 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            let note = name.to_ascii_lowercase().starts_with("note");
            if note && simple && !row.text(c"value").is_empty() {
                found.push((name, row));
            }
            if found.len() == MAX_NOTES {
                break;
            }
        }
        for (name, macro_row) in found {
            let live = smart_macros::sheet_value(self.drawing, name.as_bytes());
            // Only live macros change on the page. Others are copied there.
            let shown = live
                .clone()
                .map_or_else(|| macro_row.text(c"value").to_owned(), |t| native(&t));
            let mut row = json::Owned::empty_object();
            let mut edit = row.edit();
            edit.set_text(c"kind", c"text");
            edit.set_text(c"text", &shown);
            edit.set_number(c"fontSize", 10.);
            edit.set_number(c"w", NOTE_WIDTH);
            let height = sheet_note_height(PlanRef::empty(), PlanRef::empty(), row.view());
            if live.is_some() {
                row.edit().set_text(c"text", &native(&format!("%{name}%")));
            }
            let source = self.push(Kind::Notes, &native(&format!("note-{name}")), row);
            source.title = native(name);
            source.height = height;
            // A page shows at most 4095 bytes of one text.
            if shown.to_bytes().len() > 4095 {
                source.review = "A note is too long for one text box, so its end is cut off.";
            }
        }
    }

    /// CAD details that are not drawn in the plan or on the user's pages.
    ///
    /// # Safety
    /// As for `plan`.
    unsafe fn details(&mut self, layout: PlanRef<'_>) {
        let drawn: HashSet<&CStr> = self
            .drawing
            .field(c"cadBlocks")
            .children()
            .map(|block| block.text(c"def"))
            .collect();
        let mut used: HashSet<&CStr> = HashSet::new();
        for sheet in layout.field(c"sheets").children() {
            for item in sheet.field(c"items").children() {
                if is_detail(item) && !item.has(MARK) {
                    used.insert(item.text(c"detailId"));
                }
            }
        }
        let level = self.drawing.field(c"levels").at(0).id();
        let defs = self.drawing.field(c"cadBlockDefs");
        for def in defs
            .children()
            .filter(|def| {
                let id = def.id();
                !id.is_empty()
                    && !used.contains(id)
                    && (!def.text(c"detailKey").is_empty() || !drawn.contains(id))
            })
            .take(MAX_DETAILS)
        {
            let mut row = view_item(c"plan", detail_name(def));
            let mut edit = row.edit();
            edit.set_text(c"detailId", def.id());
            edit.set_text(c"levelId", level);
            edit.set_text(c"layerSetId", self.drawing.text(c"activeLayerSet"));
            // SAFETY: the item is separate from the drawing.
            let extent = unsafe { measured_sheet_extent(row.view()) };
            if extent.valid {
                self.push(Kind::Detail, def.id(), row).drawn = extent;
            }
        }
    }

    fn views(&mut self) {
        for cam in self
            .drawing
            .field(c"cameras")
            .children()
            .filter(|cam| cam.is(c"kind", c"perspective") && !cam.id().is_empty())
            .take(MAX_VIEWS)
        {
            let name = cam.text(c"name");
            let mut row = view_item(c"view3d", if name.is_empty() { c"3D View" } else { name });
            row.edit().set_text(c"style", c"image");
            row.edit().set_flag(c"border", true);
            link_sheet_source(row.edit(), cam);
            if row.view().has(c"pose") {
                rounded(&mut row.edit().field(c"pose"), 8);
            }
            self.push(Kind::View, cam.id(), row);
        }
    }
}

/// One cut across the building and one along it, near the middle and clear
/// of walls that run the same way.
fn automatic_cuts(drawing: PlanRef<'_>, bounds: Bounds) -> Vec<[V; 2]> {
    if !bounds.valid {
        return Vec::new();
    }
    // The direction that most of the walls follow, to the nearest degree.
    let mut by_angle = [0.0f64; 90];
    for wall in drawing.field(c"walls").children() {
        let d = wall.direction();
        let angle = d.y.atan2(d.x).to_degrees().rem_euclid(90.).round() as usize % 90;
        by_angle[angle] += length(d);
    }
    let best = (0..90).max_by(|&a, &b| by_angle[a].total_cmp(&by_angle[b]).then(b.cmp(&a)));
    let angle = (best.unwrap_or(0) as f64).to_radians();
    let u = v(angle.cos(), angle.sin());
    let w = perp(u);
    let mut span = [[f64::MAX, f64::MIN]; 2];
    for wall in drawing.field(c"walls").children() {
        for q in [wall.point(c"a"), wall.point(c"b")] {
            for (range, axis) in span.iter_mut().zip([u, w]) {
                range[0] = fmin(range[0], dot(q, axis));
                range[1] = fmax(range[1], dot(q, axis));
            }
        }
    }
    let size = span.map(|r| r[1] - r[0]);
    if size[0] < 24. || size[1] < 24. {
        return Vec::new();
    }
    let cut = |along: usize| {
        // The line runs along one axis, at a fixed distance on the other.
        let (axis, other) = if along == 0 { (u, w) } else { (w, u) };
        let across = 1 - along;
        let middle = (span[across][0] + span[across][1]) * 0.5;
        let clear = |at: f64| {
            drawing.field(c"walls").children().all(|wall| {
                let d = unit(wall.direction());
                let near = fabs(dot(mul(add(wall.point(c"a"), wall.point(c"b")), 0.5), other) - at);
                fabs(dot(d, axis)) < 0.7 || near > wall.num(c"thickness") * 0.5 + 6.
            })
        };
        let reach = (size[across] * 0.3 / 12.).min(200.) as i32;
        let at = (0..=reach)
            .flat_map(|n| [middle + 12. * f64::from(n), middle - 12. * f64::from(n)])
            .find(|&at| clear(at))
            .unwrap_or(middle);
        let end = |t: f64| {
            let q = add(mul(axis, t), mul(other, at));
            v(q.x.round(), q.y.round())
        };
        [end(span[along][0] - 24.), end(span[along][1] + 24.)]
    };
    // The cross section comes first: it cuts the shorter way.
    let short = usize::from(size[1] < size[0]);
    vec![cut(short), cut(1 - short)]
}

/// Read and measure the open plan.
///
/// # Safety
/// Run on the editor thread. The drawing stays unchanged for the call.
pub(super) unsafe fn gather() -> Option<Facts> {
    // SAFETY: the editor thread owns the drawing and its catalog.
    let (drawing, library) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let layout = draft_layout(library, drawing)?;
    let mut all = Gather {
        drawing,
        library,
        sources: Vec::new(),
    };
    all.notes();
    // SAFETY: only separate items are measured, against an unchanged plan.
    unsafe {
        all.all_plans();
        all.elevations();
        all.sections();
        all.schedules();
        all.details(layout.view());
    }
    all.views();
    let mut boxes = HashMap::new();
    for sheet in layout
        .view()
        .field(c"sheets")
        .children()
        .filter(|s| s.has(MARK))
    {
        for item in sheet.field(c"items").children() {
            // SAFETY: as above.
            let bounds = unsafe { page_item_bounds(layout.view(), sheet, item) };
            boxes.insert(item.id().to_owned(), bounds);
        }
    }
    let template = layout
        .view()
        .field(c"master")
        .children()
        .filter(|item| !item.flag(c"hidden"))
        // SAFETY: as above.
        .map(|item| unsafe { page_item_bounds(layout.view(), PlanRef::empty(), item) })
        .collect();
    let block = layout.view().field(c"titleBlock");
    let heading = (!block.text(c"project").is_empty()).then(|| c"%project%".to_owned());
    let picture = (drawing.field(c"walls").count() > 0).then(|| {
        let mut row = view_item(c"view3d", perspective_title(false));
        let mut pose = overview_pose(drawing_extent(library, drawing, None), false);
        rounded(&mut pose.edit(), 8);
        row.edit().set_text(c"style", c"image");
        row.edit().set_flag(c"border", true);
        row.edit().replace(c"pose", pose);
        row
    });
    Some(Facts {
        metric: plan_units(drawing) >= MM,
        level: drawing.field(c"levels").at(0).id().to_owned(),
        layers: drawing.text(c"activeLayerSet").to_owned(),
        sources: all.sources,
        boxes,
        template,
        heading,
        picture,
        layout,
    })
}

/// Add the layer sets that the new pages use and the plan does not have.
pub(super) fn add_layer_sets(drawing: &mut PlanEdit<'_>, library: PlanRef<'_>, ids: &[CString]) {
    let mut stock: Vec<&CStr> = ids.iter().map(CString::as_c_str).collect();
    let site = stock.contains(&SITE_SET)
        && drawing
            .view()
            .field(c"layerSets")
            .find_id(SITE_SET)
            .is_null();
    stock.retain(|id| *id != SITE_SET);
    add_stock_sets(drawing, library, &stock);
    if !site {
        return;
    }
    // A site plan shows what a roof plan does: the roof and the ground.
    let roof = library
        .field(c"templates")
        .find_id(c"blank")
        .property(c"plan.layerSets")
        .find_id(c"roof-plan");
    if let Some(mut set) = roof.duplicate() {
        set.edit().set_text(c"id", SITE_SET);
        set.edit().set_text(c"name", c"Site Plan");
        drawing.ensure_array(c"layerSets").append_owned(set);
    }
}
