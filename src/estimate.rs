use crate::*;
use std::cmp::Ordering;
use std::ffi::{CStr, CString};

/// Read an optional native label.
///
/// # Safety
/// The pointer is null, or it names terminated text that stays readable
/// and unchanged while the result is in use.
unsafe fn native_label<'a>(s: *const i8) -> Option<&'a CStr> {
    // SAFETY: a non-null pointer is readable, terminated text.
    (!s.is_null()).then(|| unsafe { CStr::from_ptr(s) })
}

/// The catalog, open drawing and preferences that one estimate reads.
/// Holding this value is the proof that all three are live on this thread
/// and stay as they are. Its pointers keep it from moving to a worker.
#[derive(Clone, Copy)]
struct CostInputs<'a> {
    header: Library,
    library: PlanRef<'a>,
    active: PlanRef<'a>,
    prefs: PlanRef<'a>,
}

impl<'a> CostInputs<'a> {
    /// Only the thread that owns the editor can price a drawing. Any other
    /// thread gets nothing, before a single editor field is read.
    ///
    /// # Safety
    /// While the result or anything read through it is in use, nothing may
    /// edit or release the open drawing, the catalog or the preferences, or
    /// keep a borrow of the terrain cache of the open drawing.
    unsafe fn active() -> Option<Self> {
        if !editor_available() {
            return None;
        }
        let header = scene_library();
        // SAFETY: this is the editor thread, and the caller keeps all three
        // trees readable and unchanged for the lifetime of the result.
        let (library, active, prefs) = unsafe {
            (
                PlanRef::from_raw(header.data),
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(app().prefs.get()),
            )
        };
        Some(Self {
            header,
            library,
            active,
            prefs,
        })
    }

    /// Detect and measure one floor together, so that the room graph always
    /// belongs to the drawing it is measured against.
    fn floor(self, drawing: PlanRef<'_>, index: i32) -> (DetectedFaces, Vec<RoomMeasure>) {
        let level = drawing.field(c"levels").at(index);
        let mut faces = DetectedFaces::new(drawing, level.id());
        // SAFETY: the graph was just read from this borrowed drawing. These
        // inputs keep the catalog stable, and no pointer outlives the call.
        let measures =
            unsafe { room_measures(self.header, drawing, index, faces.as_ptr_for_read()) };
        (faces, measures)
    }

    /// Frame a drawing with the stock of this catalog.
    fn framing<'p>(self, drawing: PlanRef<'p>, groups: i32) -> FrameParts<'p>
    where
        'a: 'p,
    {
        // SAFETY: the drawing and the catalog of these inputs both stay
        // readable and unchanged for as long as the members borrow them.
        unsafe { FrameParts::build(drawing, groups as u32, false, None) }
    }

    fn terrain(self, drawing: PlanRef<'_>) -> Option<TerrainOwner> {
        // SAFETY: these inputs exist only on the editor thread, where the
        // trees are stable and nobody else has borrowed the terrain cache.
        unsafe { acquire_terrain(drawing) }
    }
}

fn estimate_setting(settings: PlanRef<'_>, key: &CStr, initial: f64, lo: f64, hi: f64) -> f64 {
    let d = settings.number(key, initial);
    if (lo..=hi).contains(&d) {
        d
    } else {
        initial
    }
}

fn tax_rate(plan: PlanRef<'_>) -> f64 {
    estimate_setting(plan.field(c"estimateSettings"), c"taxRate", 0., 0., 100.)
}

fn paint_quantities(settings: PlanRef<'_>, primer: bool) -> (f64, f64) {
    if primer {
        (300., 1.)
    } else {
        (
            estimate_setting(settings, c"paintCoverage", 350., 50., 2000.),
            estimate_setting(settings, c"paintCoats", 2., 1., 6.),
        )
    }
}

fn code_prefix(code: &CStr, key: &CStr) -> bool {
    let (code, key) = (code.to_bytes(), key.to_bytes());
    let Some((start, rest)) = code.split_at_checked(key.len()) else {
        return false;
    };
    let separators = b"/-_:.";
    !key.is_empty()
        && start.eq_ignore_ascii_case(key)
        && (rest.is_empty()
            || separators.contains(&rest[0])
            || separators.contains(&key[key.len() - 1]))
}

/// Match at ASCII word starts, including multi-word keywords and the
/// optional lower-case plural suffix used by the built-in price list.
fn price_word(text: &CStr, key: &CStr) -> bool {
    let mut rest = text.to_bytes();
    let key = key.to_bytes();
    while !rest.is_empty() {
        let start = rest
            .iter()
            .position(u8::is_ascii_alphanumeric)
            .unwrap_or(rest.len());
        rest = &rest[start..];
        let Some((word, end)) = rest.split_at_checked(key.len()) else {
            return false;
        };
        if word.eq_ignore_ascii_case(key) {
            let end = end.strip_prefix(b"s").unwrap_or(end);
            if !end.first().is_some_and(u8::is_ascii_alphanumeric) {
                return true;
            }
        }
        let next = rest
            .iter()
            .position(|b| !b.is_ascii_alphanumeric())
            .unwrap_or(rest.len());
        rest = &rest[next..];
    }
    false
}

/// Exact codes win immediately. Prefer a specific prefix, then all
/// matching keywords in catalog order. Local price books have no unit
/// filter or keywords and use the property name as the code.
fn lookup_price<'a>(
    list: PlanRef<'a>,
    code: &CStr,
    description: Option<(&CStr, &CStr)>,
) -> PlanRef<'a> {
    let mut best = PlanRef::empty();
    let mut score = 0usize;
    for entry in list.children() {
        let key = if let Some((unit, _)) = description {
            if !entry.is(c"unit", unit) {
                continue;
            }
            entry.text(c"code")
        } else {
            let Some(key) = entry.key() else {
                continue;
            };
            key
        };
        if key.to_bytes().eq_ignore_ascii_case(code.to_bytes()) {
            return entry;
        }
        let mut rank = 0;
        if code_prefix(code, key) {
            rank = 100_000 + key.to_bytes().len();
        } else if let Some((_, item)) = description.filter(|_| score < 100_000) {
            for word in entry.field(c"keywords").children() {
                let text = word.as_text();
                if !price_word(code, text) && !price_word(item, text) {
                    rank = 0;
                    break;
                }
                rank += 1000 + text.to_bytes().len();
            }
        }
        if rank > score {
            best = entry;
            score = rank;
        }
    }
    best
}

struct PriceMatch<'a> {
    rate: PlanRef<'a>,
    exact: PlanRef<'a>,
}

impl<'a> PriceMatch<'a> {
    fn find(book: PlanRef<'a>, row: PlanRef<'_>) -> Self {
        let code = row.text(c"code");
        let exact = book.field(code);
        if exact.is_null() && row.has(c"legacyCode") {
            let mut old = book.field(row.text(c"legacyCode"));
            if old.is_null() && row.has(c"olderCode") {
                old = book.field(row.text(c"olderCode"));
            }
            if !old.is_null() {
                return Self {
                    rate: old,
                    exact: old,
                };
            }
        }
        Self {
            rate: lookup_price(book, code, None),
            exact,
        }
    }
}

/// # Safety
/// Rows must be editable. Input labels must be null or terminated and
/// readable during the call. The returned row belongs to the table.
#[no_mangle]
pub unsafe extern "C" fn quantity(
    rows: *mut Json,
    category: *mut i8,
    code: *mut i8,
    name: *mut i8,
    unit: *mut i8,
    q: f64,
) -> *mut Json {
    // SAFETY: the caller keeps every label readable until this returns.
    let [category, code, name, unit] =
        [category, code, name, unit].map(|s| unsafe { native_label(s) });
    let Some(code) = code else {
        return null_mut();
    };
    // SAFETY: the caller lends the table, or null, to this call alone.
    let mut rows = unsafe { PlanEdit::from_raw(rows) };
    add_quantity(
        &mut rows,
        category.unwrap_or_default(),
        code,
        name.unwrap_or_default(),
        unit.unwrap_or_default(),
        q,
    )
    .map_or(null_mut(), |mut row| row.as_mut_ptr())
}

pub(crate) fn add_quantity<'a>(
    rows: &'a mut PlanEdit<'_>,
    category: &CStr,
    code: &CStr,
    name: &CStr,
    unit: &CStr,
    q: f64,
) -> Option<PlanEdit<'a>> {
    if !q.is_finite() || q <= 1e-8 || rows.view().is_null() {
        return None;
    }
    let create = rows.view().field(code).is_null();
    if create {
        if rows.view().count() >= 4096 {
            return None;
        }
        rows.replace_object(code);
    }
    let mut row = rows.field(code);
    if create {
        row.set_text(c"code", code);
        row.set_text(c"category", category);
        row.set_text(c"description", name);
        row.set_text(c"unit", unit);
    }
    row.set_number(c"qty", row.view().num(c"qty") + q);
    Some(row)
}

/// # Safety
/// A non-null line must be editable. The source object must be a separate
/// readable node, or null.
#[no_mangle]
pub unsafe extern "C" fn cost_ref(line: *mut Json, o: *mut Json) {
    if line.is_null() || line == o {
        return;
    }
    // SAFETY: the caller lends two separate nodes, and the second can be
    // null. Neither view is kept after the reference has been copied.
    let (mut line, object) = unsafe { (PlanEdit::from_raw(line), PlanRef::from_raw(o)) };
    reference_item(&mut line, object);
}

pub(crate) fn reference_item(line: &mut PlanEdit<'_>, object: PlanRef<'_>) {
    let id = object.id();
    if id.is_empty() || id.to_bytes().len() > 512 {
        return;
    }
    // Only replace a missing or null list. A wrong-typed existing field is retained.
    let kind = line.view().field(c"refs").kind();
    if matches!(kind, NIL | ARRAY) {
        let mut refs = line.require_array(c"refs");
        let n = refs.view().count();
        if n < 256 && refs.view().at(n - 1).as_text() != id {
            refs.append_owned(json::Owned::text(id));
        }
    }
    let label = object.text(c"label");
    if !label.is_empty() && line.view().text(c"label").is_empty() {
        line.set_text(c"label", label);
    }
}

fn polygon_area(pts: PlanRef<'_>) -> f64 {
    let mut a: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < pts.count() {
            a += cross(pts.at(i).xy(), pts.at((i + 1) % pts.count()).xy());
            i += 1;
        }
    }
    return fabs(a) * 0.5f64;
}

struct CostDetails {
    parts: json::Owned,
    used: i32,
    limited: bool,
}

impl CostDetails {
    fn new() -> Self {
        Self {
            parts: json::Owned::empty_object(),
            used: 0,
            limited: false,
        }
    }

    fn record(&mut self, code: &CStr, room: CostRoom<'_>, item: PlanRef<'_>, qty: f64, area: f64) {
        if !qty.is_finite() || qty <= 1e-8 {
            return;
        }
        let level = room.floor;
        let mut parts = self.parts.edit();
        let mut group = parts.ensure_array(code);
        let existing = group.view().children().position(|part| {
            part.is(c"levelId", level.id())
                && part.num(c"index") == f64::from(room.index)
                && part.is(c"label", room.label)
        });
        let mut part = match existing {
            Some(i) => group.at(i as i32),
            None => {
                if self.used >= REPORT_LIMIT {
                    self.limited = true;
                    return;
                }
                let mut part = group.append_object();
                part.set_text(c"levelId", level.id());
                part.set_text(c"floor", level.text(c"name"));
                part.set_number(c"index", f64::from(room.index));
                part.set_text(c"label", room.label);
                if !room.tag.id().is_empty() {
                    part.set_text(c"roomId", room.tag.id());
                }
                self.used += 1;
                part
            }
        };
        part.set_number(c"qty", part.view().num(c"qty") + qty);
        if area > 0. {
            part.set_number(c"area", part.view().num(c"area") + area);
        }
        reference_item(&mut part, item);
        if !code_prefix(code, c"object/") {
            reference_item(&mut part, room.tag);
        }
    }
}

#[derive(Clone, Copy)]
struct CostRoom<'a> {
    floor: PlanRef<'a>,
    index: i32,
    tag: PlanRef<'a>,
    label: &'a CStr,
}

/// Each room and object is read from the same floor snapshot. A room
/// number cannot carry over to the next object or the next floor.
#[derive(Clone, Copy)]
struct FloorTakeoff<'a> {
    drawing: PlanRef<'a>,
    library: PlanRef<'a>,
    level: PlanRef<'a>,
    profiles: RoomProfiles<'a>,
    heights: &'a [f64],
    graph: FaceView<'a>,
    scope: PlanRef<'a>,
}

fn cost_text<'a>(row: PlanRef<'a>, key: &CStr, fallback: &'a CStr) -> &'a CStr {
    match row.text(key) {
        s if s.is_empty() => fallback,
        s => s,
    }
}

impl<'a> FloorTakeoff<'a> {
    fn room(self, index: i32) -> CostRoom<'a> {
        let tag = self.graph.room(index).map_or(PlanRef::empty(), |r| {
            self.drawing.field(c"roomTags").resolve_child(r.tag)
        });
        CostRoom {
            floor: self.level,
            index,
            tag,
            label: if index < 0 {
                c"Exterior"
            } else {
                self.profiles.room_name(tag)
            },
        }
    }

    fn object_parts(self, details: &mut CostDetails) {
        for object in self.drawing.field(c"objects").children() {
            let key = object.text(c"catalogId");
            if !object.is(c"levelId", self.level.id()) || key.is_empty() {
                continue;
            }
            let item = catalog_definition(self.library, object);
            if !cabinet_spec(self.library, object).is_null()
                || [c"plant", c"fx", c"mep", c"electrical"]
                    .iter()
                    .any(|key| item.has(key))
                || structural_item(object) != 0
                || code_prefix(item.text(c"category"), c"Shapes")
            {
                continue;
            }
            let mut room = self.room(self.graph.room_at(object.xy()));
            let target = if self.scope.is(c"kind", c"room") {
                room.tag
            } else {
                object
            };
            if !self.scope.is_null() && !scope_includes(self.scope, target) {
                continue;
            }
            let code = bounded_label(&[c"object/", key], 255);
            room.label = cost_text(
                object,
                c"label",
                if room.tag.is_null() { c"" } else { room.label },
            );
            details.record(&code, room, object, 1., 0.);
        }
    }

    fn finish(self, owner: PlanRef<'_>, slot: &CStr, fallback: &'a CStr) -> &'a CStr {
        let key = bounded_label(&[owner.id(), c":", slot], 511);
        cost_text(self.drawing.field(c"materials"), &key, fallback)
    }

    fn paint_finish(self, material: &CStr) -> bool {
        let def = material_named(self.library, self.drawing, material);
        code_prefix(material, c"paint")
            || code_prefix(def.text(c"basedOn"), c"paint")
            || code_prefix(def.text(c"category"), c"Paint")
            || (!def.is_null()
                && def.text(c"texture").is_empty()
                && material.to_bytes().starts_with(b"custom:"))
    }
}

fn paint_note(plan: PlanRef<'_>, mut row: PlanEdit<'_>, total: f64) {
    let (coverage, coats) = paint_quantities(
        plan.field(c"estimateSettings"),
        row.view().is(c"code", c"primer/interior"),
    );
    let suffix = if coats > 1. { "s" } else { "" };
    let coats = significant_text(coats, 6);
    let mut note = if plan_units(plan) == MM {
        format!(
            "{:.2} m2 at {:.1} m2/L, {coats} coat{suffix}",
            total * 0.09290304,
            (coverage * 0.09290304) / 3.785411784
        )
    } else {
        format!(
            "{total:.2} sq ft at {} sq ft/gal, {coats} coat{suffix}",
            significant_text(coverage, 6)
        )
    };
    // All characters above are ASCII, so this is a character boundary.
    note.truncate(159);
    row.set_number(c"area", total);
    row.set_text(
        c"notes",
        &CString::new(note).expect("formatted paint quantities"),
    );
}

#[derive(Clone, Copy, PartialEq)]
enum PaintArea {
    Exterior,
    Interior,
    Ceiling,
}

impl PaintArea {
    fn names(self) -> (&'static CStr, &'static CStr) {
        match self {
            Self::Exterior => (c"exterior", c"exterior walls"),
            Self::Interior => (c"interior", c"interior walls"),
            Self::Ceiling => (c"ceiling", c"ceilings"),
        }
    }
}

impl<'a> FloorTakeoff<'a> {
    fn material_name(self, mat: &'a CStr) -> &'a CStr {
        cost_text(
            material_named(self.library, self.drawing, mat),
            c"name",
            mat,
        )
    }

    fn paint(
        self,
        rows: &mut PlanEdit<'_>,
        mut detail: Option<&mut CostDetails>,
        wall: PlanRef<'_>,
        room: CostRoom<'_>,
        material: &'a CStr,
        surface: PaintArea,
        area: f64,
    ) {
        if area <= 0. || !self.paint_finish(material) {
            return;
        }
        let settings = self.drawing.field(c"estimateSettings");
        let exterior = surface == PaintArea::Exterior;
        let category = if exterior {
            c"Siding"
        } else {
            c"Interior Trim"
        };
        let prime = !exterior && settings.option(c"primer", true);
        let (where_, what) = surface.names();
        let paint_code = bounded_label(&[c"paint/", where_, c"/", material], 383);
        let desc = bounded_label(&[self.material_name(material), c" - ", what], 511);
        for primer in [false, true] {
            if primer && !prime {
                break;
            }
            let (coverage, coats) = paint_quantities(settings, primer);
            let (code, name) = if primer {
                (c"primer/interior", c"Drywall primer (PVA)")
            } else {
                (paint_code.as_c_str(), desc.as_c_str())
            };
            let qty = area * coats / coverage;
            let Some(mut line) = add_quantity(rows, category, code, name, c"gal", qty) else {
                continue;
            };
            reference_item(&mut line, wall);
            reference_item(&mut line, room.tag);
            line.set_text(c"subcategory", c"Paint");
            let total = line.view().num(c"area") + area;
            paint_note(self.drawing, line, total);
            if let Some(d) = detail.as_deref_mut() {
                d.record(code, room, wall, qty, area);
            }
        }
    }

    fn room_lines(
        self,
        mut rows: PlanEdit<'_>,
        mut detail: Option<&mut CostDetails>,
        room: CostRoom<'a>,
        measured: RoomMeasure,
        construction: bool,
    ) {
        let tag = room.tag;
        let kind = self.profiles.kind(tag);
        if kind == c"exterior" || garage_slab(tag) {
            return;
        }
        let mat = self.finish(
            tag,
            c"floor",
            cost_text(tag.field(c"typeApplied"), c"floor", c"floor-oak"),
        );
        let exclude = [
            c"concrete",
            c"asphalt",
            c"gravel",
            c"mulch",
            c"dirt",
            c"sand",
            c"ground",
            c"water",
            c"pavers",
            c"flagstone",
            c"block",
        ];
        if !construction
            && kind != c"open-below"
            && !exclude.iter().any(|key| code_prefix(mat, key))
        {
            let code = bounded_label(&[c"flooring/", mat], 255);
            let area = measured.floor / 144.;
            if let Some(mut row) = add_quantity(
                &mut rows,
                c"Flooring",
                &code,
                self.material_name(mat),
                c"sf",
                area,
            ) {
                reference_item(&mut row, tag);
                if let Some(d) = detail.as_deref_mut() {
                    d.record(&code, room, PlanRef::empty(), area, 0.);
                }
                row.set_number(
                    c"waste",
                    estimate_setting(
                        self.drawing.field(c"estimateSettings"),
                        c"flooringWaste",
                        10.,
                        0.,
                        100.,
                    ),
                );
            }
        }
        if kind == c"attic" || measured.ceiling <= 0. {
            return;
        }
        let style = cost_text(tag.field(c"ceiling"), c"type", c"flat");
        let price = match style.to_bytes() {
            b"flat" => 1.9,
            b"coffered" => 3.1,
            b"tray" => 2.7,
            _ => 2.4,
        };
        let code = bounded_label(&[c"drywall-ceiling-", style], 255);
        let label = bounded_label(&[c"Ceiling drywall 1/2 in, ", style], 191);
        priced_quantity(
            &mut rows,
            c"Wallboard",
            &code,
            &label,
            c"sf",
            measured.board / 144.,
            price,
        );
        reference_item(&mut rows.field(&code), tag);
        priced_quantity(
            &mut rows,
            c"Interior Trim",
            c"crown-tray",
            c"Crown molding, tray ceilings",
            c"lf",
            measured.crown / 12.,
            4.5,
        );
        priced_quantity(
            &mut rows,
            c"Interior Trim",
            c"coffer-beam",
            c"Coffer box beams",
            c"lf",
            measured.beams / 12.,
            28.,
        );
        if construction {
            return;
        }
        let mat = self.finish(tag, c"ceiling", c"paint-ceiling");
        let area = measured.ceiling / 144.;
        if self.paint_finish(mat) {
            self.paint(
                &mut rows,
                detail,
                PlanRef::empty(),
                room,
                mat,
                PaintArea::Ceiling,
                area,
            );
        } else {
            let code = bounded_label(&[c"ceiling-finish/", mat], 255);
            if let Some(mut row) = add_quantity(
                &mut rows,
                c"Wallboard",
                &code,
                self.material_name(mat),
                c"sf",
                area,
            ) {
                reference_item(&mut row, tag);
            }
            if let Some(d) = detail {
                d.record(&code, room, PlanRef::empty(), area, 0.);
            }
        }
    }
}

fn garage_slab(tag: PlanRef<'_>) -> bool {
    tag.flag(c"foundationAuto") && tag.is(c"name", c"Garage Slab")
}

pub(crate) fn priced_quantity<'a>(
    rows: &'a mut PlanEdit<'_>,
    category: &CStr,
    code: &CStr,
    label: &CStr,
    unit: &CStr,
    qty: f64,
    price: f64,
) -> Option<PlanEdit<'a>> {
    let mut row = add_quantity(rows, category, code, label, unit, qty)?;
    row.set_number(c"unitCost", price);
    Some(row)
}

fn trim_costs(
    mut rows: PlanEdit,
    library: PlanRef,
    plan: PlanRef,
    level: Option<&CStr>,
    scope: PlanRef,
    has_rooms: bool,
) {
    let all = if has_rooms {
        trim_orders(library, plan, None, PlanRef::empty())
    } else {
        Vec::new()
    };
    for order in trim_orders(library, plan, level, scope) {
        if let Some(mut line) = priced_quantity(
            &mut rows,
            c"Interior Trim",
            &order.code,
            &order.label,
            c"lf",
            order.quantity(&all),
            order.unit_cost(),
        ) {
            line.set_text(c"notes", &order.hint());
        }
    }
}

fn plant_costs(rows: &mut PlanEdit<'_>, lib: PlanRef<'_>, plan: PlanRef<'_>, level: Option<&CStr>) {
    let plants = plant_groups(lib, plan, level, true);
    for line in plants.view().children() {
        let sp = lib.field(c"items").field(line.id()).field(c"plant");
        let label = joined_text(384, &[sp.text(c"name"), c" (", sp.text(c"botanical"), c")"]);
        if let Some(mut row) = priced_quantity(
            rows,
            c"Landscaping",
            line.key().unwrap_or_default(),
            &label,
            c"ea",
            line.num(c"qty"),
            line.num(c"price"),
        ) {
            row.set_text(c"notes", lib.field(c"plantTypes").text(sp.text(c"type")));
        }
    }
}

fn rail_cost(rows: &mut PlanEdit<'_>, rails: &Rails<'_>, level: bool) {
    let mut posts = 0i64;
    let mut pickets = 0i64;
    let mut hand = 0.;
    let trim = c"Interior Trim";
    for piece in rails.pieces() {
        let r = piece.run();
        let len = dist(r.a, r.b);
        if level {
            let (style, cost) = match piece.style.to_bytes() {
                b"open" => (c"open", 30.),
                b"middle" => (c"middle", 36.),
                b"solid" => (c"solid", 40.),
                b"glass" => (c"glass", 180.),
                b"cable" => (c"cable", 95.),
                _ => (c"balusters", 55.),
            };
            let code = bounded_label(&[c"railing-", style], 63);
            let label = bounded_label(&[c"Railing, ", style], 79);
            priced_quantity(rows, trim, &code, &label, c"lf", len / 12., cost);
        } else {
            posts += i64::from(r.start) + i64::from(r.end) + i64::from(r.posts);
            pickets += i64::from(r.pickets);
            hand += hypot(len, r.zb - r.za) / 12.;
        }
    }
    priced_quantity(
        rows,
        trim,
        c"stair-newel",
        c"Newel post",
        c"ea",
        posts as f64,
        135.,
    );
    priced_quantity(
        rows,
        trim,
        c"stair-baluster",
        c"Baluster",
        c"ea",
        pickets as f64,
        9.,
    );
    priced_quantity(rows, trim, c"stair-handrail", c"Handrail", c"lf", hand, 14.);
}

fn stair_cost(rows: &mut PlanEdit<'_>, plan: PlanRef<'_>, stair: PlanRef<'_>) {
    let (mut runs, mut length) = (0, 0.);
    let layout = visit_stair(plan, stair, |step| {
        if step.flight == 0 {
            return;
        }
        if step.first_step {
            runs += 1;
            length += 12.;
        }
        length += hypot(dist(step.front[0], step.back[0]), step.step);
    });
    let mut rails = Rails::default();
    rails.stair(plan, stair);
    rail_cost(rows, &rails, false);
    if layout.risers > 0 {
        let center = stair.is(c"stringers", c"center");
        let n = if center {
            1
        } else if stair.num(c"width") > 30. {
            3
        } else {
            2
        };
        if let Some(mut row) = priced_quantity(
            rows,
            c"Framing",
            c"stair-stringer-2x12",
            c"Stair stringer, 2x12",
            c"ea",
            f64::from(n * runs),
            38.,
        ) {
            let feet = row.view().num(c"length") + length * f64::from(n) / 12.;
            row.set_number(c"length", feet);
            let note = CString::new(format!("{feet:.1} lf total")).unwrap_or_default();
            row.set_text(c"notes", &bounded_label(&[&note], 79));
        }
        if !center && !stair.is(c"stringers", c"open") {
            priced_quantity(
                rows,
                c"Interior Trim",
                c"stair-skirt",
                c"Stair skirt board",
                c"lf",
                length / 6.,
                6.,
            );
        }
        if !stair.flag(c"openRisers") {
            priced_quantity(
                rows,
                c"Interior Trim",
                c"stair-riser",
                c"Primed stair riser",
                c"ea",
                f64::from(layout.risers),
                14.,
            );
        }
        priced_quantity(
            rows,
            c"Interior Trim",
            c"stair-tread-oak",
            c"Oak stair tread",
            c"ea",
            f64::from(layout.treads),
            48.,
        );
    }
    priced_quantity(
        rows,
        c"Framing",
        c"stair-landing-framing",
        c"Stair landing framing",
        c"sf",
        layout.landing_area / 144.,
        9.,
    );
    priced_quantity(
        rows,
        c"Framing",
        c"ramp",
        c"Ramp",
        c"sf",
        layout.ramp_area / 144.,
        16.,
    );
}

fn batt_value(stud: &CStr) -> Option<&'static CStr> {
    match stud.to_bytes() {
        b"2x3" => Some(c"R-11"),
        b"2x4" => Some(c"R-15"),
        b"2x6" => Some(c"R-21"),
        b"2x8" => Some(c"R-30"),
        b"2x10" | b"2x12" => Some(c"R-38"),
        _ => None,
    }
}

fn cladding(layer: PlanRef<'_>) -> bool {
    let m = layer.text(c"material");
    layer.is(c"role", c"cladding")
        || [c"siding", c"log", c"stucco"]
            .into_iter()
            .any(|k| code_prefix(m, k))
}

fn veneer(layer: PlanRef<'_>) -> bool {
    let m = layer.text(c"material");
    cladding(layer) || code_prefix(m, c"brick") || code_prefix(m, c"stone") || m == c"flagstone"
}

fn wall_quantities(
    rows: &mut PlanEdit<'_>,
    library: PlanRef<'_>,
    plan: PlanRef<'_>,
    geometry: PlanRef<'_>,
    neighbors: WallSet<'_>,
    wall: PlanRef<'_>,
) {
    wall_layer_areas(geometry, neighbors, wall, |ty, i, area| {
        let layers = ty.field(c"layers");
        let layer = layers.at(i);
        if layer.is(c"role", c"air") || area <= 0.0 {
            return;
        }
        let material = layer.text(c"material");
        let name = layer.text(c"name");
        let stud = layer.text(c"stud");
        let thickness = layer.num(c"thickness");
        let thick = std::ffi::CString::new(measurement_text(thickness, INCHES, 16, -1).as_bytes())
            .unwrap_or_default();
        let size = decimal_key(thickness);
        let part = construction::wall_part(plan, ty, layer);
        let own = part.as_ref().filter(|p| p.priced);
        let sheathing = matches!(material.to_bytes(), b"osb" | b"plywood");
        let mut add =
            |category: &CStr, code: &[&CStr], desc: &[&CStr], amount: f64, unit: &CStr| {
                let code = bounded_label(code, 511);
                let desc = bounded_label(desc, 799);
                if let Some(mut row) = add_quantity(rows, category, &code, &desc, unit, area) {
                    row.set_number(c"unitCost", amount);
                    reference_item(&mut row, wall);
                    row.set_flag(c"wallArea", true);
                }
            };
        if sheathing
            && !layer.is(c"role", c"framing")
            && !layer.flag(c"insulation")
            && (i as f64) < ty.num(c"main")
            && layers.children().take(i as usize).any(veneer)
            && !layers.children().any(|l| l.is(c"material", c"house-wrap"))
        {
            add(c"Siding", &[c"house-wrap"], &[c"House wrap"], 0.25, c"sf");
        }
        if let Some(part) = own {
            assembly_wall_row(rows, part, wall, area);
        } else if layer.is(c"role", c"framing") {
            if !layer.flag(c"insulation") {
                return;
            }
            let code = [
                c"wall-insulation-",
                if stud.is_empty() { &size } else { stud },
            ];
            if let Some(r) = batt_value(stud) {
                add(
                    c"Insulation",
                    &code,
                    &[r, c" batt insulation, ", stud, c" walls"],
                    1.1,
                    c"sf",
                );
            } else {
                add(
                    c"Insulation",
                    &code,
                    &[c"Batt insulation, ", &thick, c" walls"],
                    1.1,
                    c"sf",
                );
            }
        } else if layer.flag(c"insulation") || material == c"insulation" {
            add(
                c"Insulation",
                &[c"wall-insulation-rigid-", &size],
                &[&thick, c" rigid insulation (", name, c")"],
                1.6,
                c"sf",
            );
        } else if material == c"drywall" {
            add(
                c"Wallboard",
                &[c"drywall-", &size],
                &[&thick, c" drywall, 4' x 8' sheets"],
                16.0,
                c"ea",
            );
        } else if sheathing {
            let (label, cost) = if material == c"osb" {
                (c"OSB", 22.0)
            } else {
                (c"plywood", 38.0)
            };
            add(
                c"Siding",
                &[c"wall-sheathing-", material, c"-", &size],
                &[&thick, c" ", label, c" wall sheathing, 4' x 8' sheets"],
                cost,
                c"ea",
            );
        } else if material == c"house-wrap" {
            add(c"Siding", &[c"house-wrap"], &[c"House wrap"], 0.25, c"sf");
        } else if code_prefix(material, c"concrete") {
            add(
                c"Masonry",
                &[c"masonry-concrete-", &size],
                &[&thick, c" concrete wall"],
                18.0,
                c"sf",
            );
        } else {
            let label = material_named(library, plan, material).text(c"name");
            let label = if label.is_empty() { material } else { label };
            let brick = code_prefix(material, c"brick");
            let stone = code_prefix(material, c"stone") || material == c"flagstone";
            if brick || stone || code_prefix(material, c"block") {
                let cost = if brick {
                    14.0
                } else if stone {
                    22.0
                } else {
                    12.0
                };
                add(
                    c"Masonry",
                    &[c"masonry-", material],
                    &[name, c" (", label, c"), ", &thick],
                    cost,
                    c"sf",
                );
            } else if cladding(layer) {
                let cost = if code_prefix(material, c"stucco") {
                    9.0
                } else if material.to_bytes().windows(5).any(|s| s == b"shake") {
                    7.0
                } else if code_prefix(material, c"siding") || code_prefix(material, c"log") {
                    4.5
                } else {
                    5.0
                };
                add(
                    c"Siding",
                    &[c"siding-", material],
                    &[name, c" (", label, c")"],
                    cost,
                    c"sf",
                );
            } else if let Some(part) = &part {
                assembly_wall_row(rows, part, wall, area);
            }
        }
    });
}

/// A layer that only its construction assembly prices or names.
fn assembly_wall_row(
    rows: &mut PlanEdit<'_>,
    part: &construction::Part,
    wall: PlanRef<'_>,
    area: f64,
) {
    if let Some(mut row) = part.add(rows, area) {
        reference_item(&mut row, wall);
        row.set_flag(c"wallArea", true);
    }
}

fn finish_wall_counts(mut rows: PlanEdit<'_>) {
    for i in (0..rows.view().count()).rev() {
        let mut row = rows.at(i);
        if !row.view().flag(c"wallArea") {
            continue;
        }
        row.unset(c"wallArea");
        let area = row.view().num(c"qty");
        let net = round(round(area * 10.0) / 10.0);
        if row.view().is(c"unit", c"ea") {
            let note = format!("{net:.0} sq ft net of openings, +10% waste");
            let text =
                std::ffi::CString::new(&note.as_bytes()[..note.len().min(149)]).unwrap_or_default();
            row.set_text(c"notes", &text);
            row.set_number(c"qty", ceil(area * 1.1 / 32.0 - 1e-8));
        } else if net > 0.0 {
            row.set_number(c"qty", net);
            row.set_text(c"notes", c"Net of openings");
        } else {
            rows.remove(i);
        }
    }
}

fn base_cost<'a>(
    rows: &'a mut PlanEdit<'_>,
    item: PlanRef<'_>,
    code: &CStr,
    description: &CStr,
    unit: &CStr,
    qty: f64,
    price: f64,
) -> Option<PlanEdit<'a>> {
    let mut line = add_quantity(rows, c"Foundation", code, description, unit, qty)?;
    line.set_number(c"unitCost", price);
    reference_item(&mut line, item);
    Some(line)
}

fn concrete_run(
    rows: &mut PlanEdit<'_>,
    item: PlanRef<'_>,
    code: &CStr,
    description: &CStr,
    length: f64,
    volume: f64,
    price: f64,
) {
    if let Some(mut line) = base_cost(rows, item, code, description, c"cy", volume / 46656., price)
    {
        line.set_number(c"span", line.view().num(c"span") + length);
    }
}

fn reinforcement(rows: &mut PlanEdit<'_>, item: PlanRef<'_>, inches: f64) {
    base_cost(
        rows,
        item,
        c"rebar-4",
        c"Rebar #4 (1/2\")",
        c"lf",
        inches * 1.1 / 12.,
        0.85,
    );
}

fn stem_cost(plan: PlanRef<'_>, rows: &mut PlanEdit<'_>, wall: PlanRef<'_>, graph: FaceView<'_>) {
    let f = plan.field(c"foundation");
    let len = length(wall.direction());
    let sill = sill_depth_for(plan, wall);
    let h = fmax(0., wall.num(c"height") - sill);
    let mut spans = 0;
    let mut bolts = 0.;
    let anchors = |span: f64| ceil((span - 24.) / 72. - 1e-8) + 1.;
    for e in graph
        .edges()
        .iter()
        .filter(|e| e.wall == wall.as_ptr().cast_mut())
    {
        spans += 1;
        bolts += anchors(dist(e.a, e.b));
    }
    if spans == 0 {
        spans = 1;
        bolts = anchors(len);
    }
    let mut bar = fmax(1., ceil(h / 24.)) * len + (len / 48. + f64::from(spans)) * h;
    concrete_run(
        rows,
        wall,
        c"concrete-wall",
        c"Concrete, foundation walls",
        len,
        len * wall.num(c"thickness") * h,
        175.,
    );
    if has_wall_footing(plan, wall) {
        let width = wall.number(c"footingWidth", f.number(c"footingWidth", 16.));
        let depth = wall.number(c"footingDepth", f.number(c"footingDepth", 8.));
        concrete_run(
            rows,
            wall,
            c"concrete-footing",
            c"Concrete, wall footings",
            len,
            len * width * depth,
            165.,
        );
        bar += 2. * len;
    }
    reinforcement(rows, wall, bar);
    if sill > 0. {
        let width = wall.number(c"sillWidth", 5.5);
        let qty = clamp(round(wall.number(c"sillCount", 1.)), 1., 4.);
        let stock = [
            (3.5, 1.35),
            (5.5, 1.85),
            (7.25, 2.6),
            (9.25, 3.4),
            (11.25, 4.3),
        ];
        let size = stock
            .iter()
            .take(stock.len() - 1)
            .take_while(|(limit, _)| width > limit + 0.01)
            .count();
        let nominal = 4 + 2 * size;
        let name = CString::new(format!("Sill plate, treated 2x{nominal}")).unwrap();
        let code = CString::new(format!("sill-pt-2x{nominal}")).unwrap();
        base_cost(
            rows,
            wall,
            &code,
            &name,
            c"lf",
            len * qty * 1.05 / 12.,
            stock[size].1,
        );
        base_cost(
            rows,
            wall,
            c"sill-gasket",
            c"Sill seal gasket",
            c"lf",
            len / 12.,
            0.3,
        );
        base_cost(
            rows,
            wall,
            c"anchor-bolt",
            c"Anchor bolt 1/2\" x 10\" with nut and washer",
            c"ea",
            bolts,
            2.75,
        );
    }
    let vents =
        VentLayout::new(plan, wall, graph).map_or(0, |layout| layout.visit(|_, _, _, _, _| {}));
    base_cost(
        rows,
        wall,
        c"foundation-vent",
        c"Foundation vent, 8\" x 16\"",
        c"ea",
        f64::from(vents),
        18.,
    );
}

fn pier_costs(plan: PlanRef<'_>, level: Option<&CStr>, rows: &mut PlanEdit<'_>) {
    for square in [false, true] {
        let (code, name, width, height, price, area) = if square {
            (c"pier-square", c"Square pad", 24., 8., 60., 1.)
        } else {
            (
                c"pier-round",
                c"Round pier",
                12.,
                24.,
                45.,
                std::f64::consts::PI * 0.25,
            )
        };
        let mut volume = 0.;
        let mut written = false;
        for pier in plan.field(c"piers").children() {
            if level.is_some_and(|id| !pier.is(c"levelId", id))
                || pier.is(c"shape", c"square") != square
            {
                continue;
            }
            let w = pier.number(c"width", width);
            volume += area * w * w * pier.number(c"height", height);
            written = base_cost(rows, pier, code, name, c"ea", 1., price).is_some();
        }
        if written {
            let yards = ceil(volume / 4665.6 - 1e-8) / 10.;
            let note = CString::new(format!("{yards:.1} cy of concrete")).unwrap();
            rows.field(code)
                .set_text(c"notes", &bounded_label(&[&note], 95));
        }
    }
}

fn foundation_cost(
    library: PlanRef<'_>,
    plan: PlanRef<'_>,
    rows: &mut PlanEdit<'_>,
    level: Option<&CStr>,
    mut slab_area: f64,
    crawl_area: f64,
) {
    let f = plan.field(c"foundation");
    if !f.flag(c"built") {
        return;
    }
    let slab = f.is(c"type", c"slab");
    let piers = f.is(c"type", c"piers");
    let t = f.number(c"slabThickness", 4.);
    let target = if slab {
        first_site_floor(plan).id()
    } else {
        f.text(c"levelId")
    };
    if (slab || piers) && level.is_none_or(|id| id == target) {
        let layout = footing_layout(library, plan);
        let mut run = 0.;
        if slab {
            let mut volume = 0.;
            for points in layout.outlines {
                let ring = owned_ring(points.iter().copied());
                let piece = foundation_slab(plan, ring.view());
                let measures = slab_measures(plan, piece.view());
                slab_area += measures.area;
                volume += fmax(0., measures.volume - t * measures.area);
                for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
                    run += dist(a, b);
                }
            }
            let width = f.number(c"footingWidth", 16.);
            let depth = fmax(0., f.number(c"slabEdgeDepth", 20.) - t);
            for [a, b] in layout.bearing {
                let span = length(sub(b, a));
                run += span;
                volume += span * width * depth;
            }
            concrete_run(
                rows,
                f,
                c"concrete-slab-edge",
                c"Concrete, thickened slab edge",
                run,
                volume,
                165.,
            );
            reinforcement(rows, f, 2. * run);
        } else {
            let n = layout.posts.len();
            let pad = pad_width(f);
            let d = f.number(c"pierDiameter", 12.);
            let volume = n as f64
                * (pad * pad * f.number(c"footingDepth", 8.)
                    + std::f64::consts::PI * d * d * 0.25 * 20.);
            if let Some(mut line) = base_cost(
                rows,
                f,
                c"concrete-pier",
                c"Concrete, piers and pads",
                c"cy",
                volume / 46656.,
                175.,
            ) {
                let note =
                    CString::new(format!("{n} piers on {pad:.0}\" x {pad:.0}\" pads")).unwrap();
                line.set_text(c"notes", &bounded_label(&[&note], 95));
            }
            let tube = bounded_label(&[c"Pier form tube, ", &six_digits(d), c"\""], 95);
            base_cost(rows, f, c"pier-form", &tube, c"ea", n as f64, 22.);
            base_cost(
                rows,
                f,
                c"post-pt-6x6",
                c"Post, 6x6 treated",
                c"ea",
                n as f64,
                38.,
            );
            for [a, b] in layout.beams {
                run += length(sub(b, a));
            }
            base_cost(
                rows,
                f,
                c"beam-pt-3-2x10",
                c"Beam, 3-ply 2x10 treated",
                c"lf",
                ceil(run / 12. - 1e-8),
                9.5,
            );
            reinforcement(rows, f, n as f64 * 4. * pad);
        }
    }
    let label = bounded_label(&[c"Concrete, slab (", &six_digits(t), c"\")"], 95);
    if let Some(mut line) = base_cost(
        rows,
        f,
        c"concrete-slab",
        &label,
        c"cy",
        slab_area * t / 46656.,
        150.,
    ) {
        let note = CString::new(format!("{:.0} sf", ceil(slab_area / 144.))).unwrap();
        line.set_text(c"notes", &bounded_label(&[&note], 95));
    }
    base_cost(
        rows,
        f,
        c"gravel-base",
        c"Gravel base under slab (4\")",
        c"cy",
        slab_area * 4. / 46656.,
        48.,
    );
    base_cost(
        rows,
        f,
        c"wire-mesh",
        c"Welded wire mesh, 6x6 W1.4",
        c"sf",
        ceil(slab_area * 1.1 / 144. - 1e-8),
        0.32,
    );
    if let Some(mut line) = base_cost(
        rows,
        f,
        c"vapor-barrier-6mil",
        c"Vapor barrier, 6 mil poly",
        c"sf",
        ceil((slab_area + crawl_area) * 1.1 / 144. - 1e-8),
        0.18,
    ) {
        if crawl_area > 0. {
            let note = CString::new(format!(
                "{:.0} sf of crawlspace floor",
                ceil(crawl_area / 144.)
            ))
            .unwrap();
            line.set_text(c"notes", &bounded_label(&[&note], 95));
        }
    }
}

fn finish_foundation_counts(rows: &mut PlanEdit<'_>) {
    for i in 0..rows.view().count() {
        let mut line = rows.at(i);
        if !line.view().is(c"category", c"Foundation") {
            continue;
        }
        if !line.view().field(c"span").is_null() {
            let part = if line.view().is(c"code", c"concrete-wall") {
                "wall"
            } else {
                "footing"
            };
            let length = ceil(line.view().num(c"span") / 12.);
            let note = CString::new(format!("{length:.0} lf of {part}")).unwrap();
            line.unset(c"span");
            line.set_text(c"notes", &bounded_label(&[&note], 99));
        }
        if line.view().is(c"code", c"rebar-4") {
            line.set_text(c"notes", c"Includes 10% for laps");
        }
        let code = line.view().text(c"code");
        let qty = line.view().num(c"qty");
        match line.view().text(c"unit").to_bytes() {
            b"cy" if code.to_bytes().starts_with(b"concrete-") || code == c"gravel-base" => {
                line.set_number(c"qty", ceil(qty * 10. - 1e-8) / 10.)
            }
            b"lf" if code == c"rebar-4" || code.to_bytes().starts_with(b"sill-") => {
                line.set_number(c"qty", ceil(qty - 1e-8))
            }
            _ => {}
        }
    }
}

fn wall_lines(
    plan: PlanRef<'_>,
    library: PlanRef<'_>,
    rows: &mut PlanEdit<'_>,
    neighbors: WallSet<'_>,
    wall: PlanRef<'_>,
    graph: FaceView<'_>,
) {
    let len = length(wall.direction());
    match wall.text(c"kind").to_bytes() {
        b"divider" | b"deck-railing" => return,
        b"slab-footing" => {
            let volume = len * wall.num(c"thickness") * fmax(0., wall.num(c"height"));
            concrete_run(
                rows,
                wall,
                c"concrete-slab-footing",
                c"Concrete, slab footings",
                len,
                volume,
                165.,
            );
            reinforcement(rows, wall, 2. * len);
            return;
        }
        b"foundation" => return stem_cost(plan, rows, wall, graph),
        _ => {}
    }
    let layers = plan
        .field(c"wallTypes")
        .find_id(wall.text(c"typeId"))
        .field(c"layers");
    if layers.count() != 0 {
        wall_quantities(rows, library, plan, plan, neighbors, wall);
        return;
    }
    let exterior = !wall.text(c"extSide").is_empty() || wall.num(c"thickness") > 5.;
    let sf = net_wall_area(wall, plan.field(c"openings"), 0., len, 0., f64::INFINITY);
    if exterior {
        add_quantity(
            rows,
            c"Insulation",
            c"insulation",
            c"Wall insulation",
            c"sf",
            sf,
        );
    }
    if let Some(mut row) = add_quantity(
        rows,
        c"Wallboard",
        c"drywall",
        c"Wall drywall",
        c"sf",
        sf * if exterior { 1. } else { 2. },
    ) {
        reference_item(&mut row, wall);
    }
}

/// Lengths in feet, soffit in square feet, and the number of downspouts.
#[derive(Default)]
struct RoofTotals {
    edges: [f64; EDGE_KINDS as usize],
    shadow: f64,
    frieze: f64,
    gutter: f64,
    cap: f64,
    soffit: f64,
    spouts: i32,
}

impl RoofTotals {
    fn measure(library: PlanRef<'_>, drawing: PlanRef<'_>, level: Option<&CStr>) -> Self {
        let mut total = Self::default();
        for (i, floor) in drawing.field(c"levels").children().enumerate() {
            if level.is_some_and(|id| id != floor.id()) {
                continue;
            }
            for edge in roof_segments(drawing, floor) {
                total.edge(drawing, edge);
            }
            let mut area = 0.;
            for plane in drawing.field(c"roofPlanes").children() {
                if plane.is(c"levelId", floor.id()) && !plane.has(c"dormerId") {
                    area += polygon_area(plane.field(c"outline"));
                }
            }
            if area > 0. {
                let covered = roof_coverage(library, drawing, i as i32);
                total.soffit += fmax(0., area - covered) / 144.;
            }
        }
        total
    }

    fn edge(&mut self, drawing: PlanRef<'_>, edge: RoofSegment<'_>) {
        use RoofBoundary::*;
        let feet = edge.span / 12.;
        self.edges[edge.kind as usize] += feet;
        if edge.gutter {
            self.gutter += (feet - edge.run.map_or(0., |r| (r.start + r.end) / 12.)).max(0.);
            self.spouts += i32::from(edge.down_a) + i32::from(edge.down_b);
        }
        let feature = |key| roof_feature(drawing.settings(), edge.plane, key);
        if matches!(edge.kind, Hip | Ridge) && feature(c"ridgeCaps") {
            self.cap += feet;
        }
        if matches!(edge.kind, Eave | Rake) && feature(c"shadowBoards") {
            self.shadow += feet;
        }
        if edge.kind == Eave
            && feature(c"frieze")
            && !edge.plane.has(c"dormerId")
            && !edge.wall.field(c"roof").flag(c"noFrieze")
        {
            self.frieze += feet;
        }
    }

    fn run(&self, kind: RoofBoundary) -> f64 {
        self.edges[kind as usize]
    }
}

fn roof_supplies(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    rows: &mut PlanEdit<'_>,
    level: Option<&CStr>,
) {
    use RoofBoundary::*;
    let settings = drawing.settings();
    let supply = settings.field(c"roofSupply");
    let total = RoofTotals::measure(library, drawing, level);
    let (roof, trim) = (c"Roofing", c"Exterior Trim");
    let whole = |amount: f64| ceil(amount - 1e-9);
    let mut add = |category: &CStr, code: &CStr, name: &CStr, unit: &CStr, qty, price| {
        priced_quantity(rows, category, code, name, unit, qty, price);
    };
    let drip_edge = |key, kind| {
        if supply.option(key, true) {
            total.run(kind)
        } else {
            0.
        }
    };
    let drip = drip_edge(c"dripEdgeEave", Eave) + drip_edge(c"dripEdgeGable", Rake);
    add(
        roof,
        c"roof-drip-edge-lf",
        c"Metal drip edge",
        c"lf",
        whole(drip * 1.05),
        1.35,
    );
    add(
        roof,
        c"roof-ridge-cap-lf",
        c"Ridge and hip cap",
        c"lf",
        whole(total.cap),
        3.25,
    );
    if supply.flag(c"ridgeVent") {
        add(
            roof,
            c"roof-ridge-vent-lf",
            c"Ridge vent",
            c"lf",
            whole(total.run(Ridge)),
            4.75,
        );
    }
    if supply.option(c"valleyFlashing", true) {
        add(
            roof,
            c"roof-valley-lf",
            c"Valley flashing",
            c"lf",
            whole(total.run(Valley)),
            4.5,
        );
    }
    if supply.option(c"edgeFlashing", true) {
        add(
            roof,
            c"roof-wall-flashing-lf",
            c"Step and wall flashing",
            c"lf",
            whole(total.run(Wall)),
            3.,
        );
    }
    let (code, name, price) = if settings.is(c"roofGutterStyle", c"half-round") {
        (c"gutter-hr6-lf", c"Half-round gutter, 6 in", 11.)
    } else {
        (c"gutter-k5-lf", c"K-style gutter, 5 in", 7.5)
    };
    add(trim, code, name, c"lf", whole(total.gutter), price);
    add(
        trim,
        c"downspout-ea",
        c"Downspout with elbows",
        c"ea",
        f64::from(total.spouts),
        55.,
    );
    add(
        trim,
        c"fascia-lf",
        c"Fascia board",
        c"lf",
        whole((total.run(Eave) + total.run(Rake) + total.run(Top)) * 1.05),
        4.25,
    );
    add(
        trim,
        c"shadow-board-lf",
        c"Shadow board",
        c"lf",
        whole(total.shadow * 1.05),
        3.1,
    );
    add(
        trim,
        c"frieze-lf",
        c"Frieze board",
        c"lf",
        whole(total.frieze),
        3.6,
    );
    let name = if settings.is(c"soffit", c"sloped") {
        c"Sloped soffit, vented"
    } else {
        c"Boxed soffit, vented"
    };
    add(trim, c"soffit-sf", name, c"sf", whole(total.soffit), 5.5);
    roof_openings(drawing, rows, level);
}

fn roof_openings(drawing: PlanRef<'_>, rows: &mut PlanEdit<'_>, level: Option<&CStr>) {
    let elsewhere = |item: PlanRef<'_>| level.is_some_and(|id| !item.is(c"levelId", id));
    let mut add = |code: &CStr, name: &CStr, price| {
        priced_quantity(rows, c"Roofing", code, name, c"ea", 1., price);
    };
    for skylight in drawing.field(c"skylights").children() {
        if skylight.flag(c"hole") || elsewhere(skylight) {
            continue;
        }
        add(c"skylight-ea", c"Skylight with flashing kit", 680.);
        if skylight.flag(c"shaft") {
            add(
                c"skylight-shaft-ea",
                c"Light shaft framing and drywall",
                450.,
            );
        }
    }
    for dormer in drawing.field(c"dormers").children() {
        if !elsewhere(dormer) {
            add(
                c"dormer-ea",
                c"Dormer framing, sheathing and flashing",
                2400.,
            );
        }
    }
}

fn stock_feet(inches: f64) -> f64 {
    return clamp(ceil(inches / 24.0f64) * 2.0f64, 8.0f64, 20.0f64);
}

fn deck_cost(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    rows: &mut PlanEdit<'_>,
    layout: &DeckLayout<'_>,
) {
    let d = &layout.deck;
    let framing = c"Framing";
    let foundation = c"Foundation";
    let mat = layout.material;
    let name = material_named(lib, plan, mat).text(c"name");
    let name = if name.is_empty() { mat } else { name };
    let count = |kind: i32| f64::from(d.counts[kind as usize]);
    let feet = |kind: i32| ceil(d.lengths[kind as usize] / 12.);
    if d.slab {
        let area = outline_area(&layout.outline).abs();
        let yards = ceil((area * d.thickness * 10.) / 46656.) / 10.;
        if d.patio {
            if mat.to_bytes().starts_with(b"concrete") {
                priced_quantity(
                    rows,
                    foundation,
                    c"concrete-patio",
                    c"Concrete, patio slab",
                    c"cy",
                    yards,
                    150.,
                );
            } else {
                let code = bounded_label(&[c"paving-", mat], 255);
                let label = bounded_label(&[name, c" paving"], 511);
                let price = if mat.to_bytes().windows(9).any(|s| s == b"flagstone") {
                    9.5
                } else {
                    5.5
                };
                priced_quantity(
                    rows,
                    foundation,
                    &code,
                    &label,
                    c"sf",
                    ceil((area / 144.) * 1.05),
                    price,
                );
            }
            priced_quantity(
                rows,
                foundation,
                c"gravel-base",
                c"Gravel base under patio (4 in)",
                c"cy",
                ceil((area * 40.) / 46656.) / 10.,
                48.,
            );
        } else {
            priced_quantity(
                rows,
                foundation,
                c"concrete-porch",
                c"Concrete, porch slab and fill",
                c"cy",
                yards,
                150.,
            );
            priced_quantity(
                rows,
                foundation,
                c"concrete-steps",
                c"Concrete steps",
                c"ea",
                count(DK_STEP_BLOCK),
                95.,
            );
        }
    } else if layout.outline.len() >= 3 {
        let code = bounded_label(&[c"decking-", mat], 255);
        let width = floor(layout.cfg.number(c"boardWidth", 5.5) + 1.);
        let size = CString::new(format!(" 5/4 x {width:.0}")).unwrap_or_default();
        let label = bounded_label(&[c"Decking, ", name, &size], 511);
        let qty = ceil((d.plank_length * 1.1 + d.lengths[DK_STEP as usize]) / 12.);
        if let Some(mut boards) = add_quantity(rows, framing, &code, &label, c"lf", qty) {
            boards.set_text(c"notes", c"Includes 10% waste");
            boards.set_number(c"unitCost", 3.6);
        }
        let stock = if d.post_width < 4. { c"4x4" } else { c"6x6" };
        let joist = layout.joist_size;
        for part in &layout.parts {
            let (prefix, title, size, ft, price) = match part.type_ {
                DK_JOIST => {
                    let ft = stock_feet(part.length);
                    (
                        c"joist-pt-",
                        c"Joist, ",
                        joist,
                        ft,
                        (ft * d.joist_depth / 7.25) * 1.9,
                    )
                }
                DK_POST => {
                    let ft = stock_feet(part.depth + 12.);
                    (
                        c"post-pt-",
                        c"Post, ",
                        stock,
                        ft,
                        ft * if d.post_width < 4. { 2.2 } else { 4.5 },
                    )
                }
                _ => continue,
            };
            let ft = CString::new(format!("{ft:.0}")).unwrap_or_default();
            let code = bounded_label(&[prefix, size, c"-", &ft], 255);
            let label = bounded_label(&[title, size, c" treated, ", &ft, c" ft"], 511);
            priced_quantity(rows, framing, &code, &label, c"ea", 1., price);
        }
        let code = bounded_label(&[c"post-base-", stock], 255);
        let label = bounded_label(&[c"Post base, ", stock], 511);
        priced_quantity(
            rows,
            c"Hardware",
            &code,
            &label,
            c"ea",
            count(DK_POST),
            if d.post_width < 4. { 14. } else { 22. },
        );
        let code = bounded_label(&[c"joist-hanger-", joist], 255);
        let label = bounded_label(&[c"Joist hanger, ", joist], 511);
        priced_quantity(
            rows,
            c"Hardware",
            &code,
            &label,
            c"ea",
            2. * count(DK_JOIST),
            1.6,
        );
        for (kind, prefix, title) in [
            (DK_RIM, c"rim-pt-", c"Rim joist, "),
            (DK_LEDGER, c"ledger-pt-", c"Ledger, "),
        ] {
            let code = bounded_label(&[prefix, joist], 255);
            let label = bounded_label(&[title, joist, c" treated"], 511);
            priced_quantity(rows, framing, &code, &label, c"lf", feet(kind), 2.1);
        }
        priced_quantity(
            rows,
            c"Hardware",
            c"ledger-lag",
            c"Ledger lag screws 1/2 x 4 in",
            c"ea",
            2. * ceil(d.lengths[DK_LEDGER as usize] / 16.),
            1.2,
        );
        let plies = CString::new(d.plies.to_string()).unwrap_or_default();
        let code = bounded_label(&[c"beam-pt-", &plies, c"-", layout.beam_size], 255);
        let label = bounded_label(
            &[c"Beam, ", &plies, c"-ply ", layout.beam_size, c" treated"],
            511,
        );
        priced_quantity(
            rows,
            framing,
            &code,
            &label,
            c"lf",
            feet(DK_BEAM),
            3.25 * f64::from(d.plies) * d.beam_depth / 9.25,
        );
        if let Some(mut pads) = add_quantity(
            rows,
            foundation,
            c"footing-deck",
            c"Deck footing, 16 in diameter x 42 in",
            c"ea",
            count(DK_FOOT),
        ) {
            let yards =
                ceil((std::f64::consts::PI * 64. * 42. * pads.view().num(c"qty") / 46656.) * 10.)
                    / 10.;
            let note = CString::new(format!("{yards:.1} cy of concrete")).unwrap_or_default();
            pads.set_text(c"notes", &note);
            pads.set_number(c"unitCost", 12.);
        }
        priced_quantity(
            rows,
            framing,
            c"stringer-pt-2x12",
            c"Stair stringer, 2x12 treated",
            c"ea",
            count(DK_STRINGER),
            28.,
        );
        priced_quantity(
            rows,
            foundation,
            c"landing-pad",
            c"Concrete landing pad",
            c"ea",
            count(DK_PAD),
            140.,
        );
        priced_quantity(
            rows,
            framing,
            c"deck-skirt",
            c"Skirt boards",
            c"lf",
            feet(DK_SKIRT),
            6.,
        );
    }
    priced_quantity(
        rows,
        framing,
        c"deck-gate",
        c"Deck gate with hardware",
        c"ea",
        count(DK_GATE),
        180.,
    );
    priced_quantity(
        rows,
        framing,
        c"porch-beam",
        c"Porch beam, 3-ply 2x10 wrapped",
        c"lf",
        feet(DK_LINTEL),
        14.,
    );
    if d.counts[DK_LINTEL as usize] != 0 {
        priced_quantity(
            rows,
            framing,
            c"porch-post",
            c"Porch post, 6x6 wrapped",
            c"ea",
            count(DK_COLUMN),
            85.,
        );
    }
    let rails = layout.rails.pieces();
    if let Some(first) = rails.first().filter(|_| d.counts[DK_GATE as usize] == 0) {
        let length: f64 = rails
            .iter()
            .map(|r| r.run())
            .filter(|r| r.step <= 0.001)
            .map(|r| dist(r.a, r.b))
            .sum();
        let style = first.style;
        let code = bounded_label(&[c"railing-", style], 255);
        let label = bounded_label(&[c"Deck railing, ", style], 511);
        let price = match style.to_bytes() {
            b"glass" => 120.,
            b"cable" => 85.,
            b"metal" => 60.,
            _ => 42.,
        };
        priced_quantity(
            rows,
            framing,
            &code,
            &label,
            c"lf",
            ceil(length / 12.),
            price,
        );
    }
}

/// Lower the ASCII letters of a label, as the C locale does.
fn lower_label(label: CString) -> CString {
    let mut bytes = label.into_bytes();
    bytes.make_ascii_lowercase();
    CString::new(bytes).unwrap_or_default()
}

/// End formatted text where a native buffer of this capacity would.
fn formatted_label(text: String, capacity: usize) -> CString {
    let mut bytes = text.into_bytes();
    bytes.truncate(capacity - 1);
    CString::new(bytes).unwrap_or_default()
}

/// A price key of lower case letters and digits, with a single dash for
/// anything between them. The capacity includes a terminator.
fn cost_code(key: &CStr, capacity: usize) -> CString {
    let mut code = Vec::new();
    for b in key.to_bytes() {
        if code.len() + 1 >= capacity {
            break;
        }
        if b.is_ascii_alphanumeric() {
            code.push(b.to_ascii_lowercase());
        } else if code.last() != Some(&b'-') {
            code.push(b'-');
        }
    }
    CString::new(code).unwrap_or_default()
}

/// List the ratings of one piece of equipment. Empty when it has none.
fn equipment_rating(object: PlanRef<'_>, item: PlanRef<'_>) -> CString {
    let mut rating = json::Owned::empty_object();
    // SAFETY: the new row is not shared. Both sources stay borrowed for the
    // call, which only reads them and keeps none of the three pointers.
    unsafe {
        mep_capacity(
            rating.as_mut_ptr(),
            object.as_ptr().cast_mut(),
            item.as_ptr().cast_mut(),
        );
    }
    match rating.view().text(c"rating") {
        missing if missing == c"-" => CString::default(),
        known => known.to_owned(),
    }
}

/// Keep only the ratings that the catalog title does not already mention.
fn unnamed_ratings(title: &CStr, ratings: &CStr) -> CString {
    const CAPACITY: usize = 384;
    let title = title.to_bytes();
    let mut extra: Vec<u8> = Vec::new();
    let mut rest = ratings.to_bytes();
    while !rest.is_empty() {
        let end = rest.windows(2).position(|pair| pair == b", ");
        let part = &rest[..end.unwrap_or(rest.len())];
        let shown = (0..title.len()).any(|i| {
            title[i..]
                .get(..part.len())
                .is_some_and(|text| text.eq_ignore_ascii_case(part))
        });
        if !shown && extra.len() + part.len() + 3 <= CAPACITY {
            if !extra.is_empty() {
                extra.extend(b", ");
            }
            // A rating cut inside a character loses only that character.
            extra.extend(part.utf8_chunks().flat_map(|chunk| chunk.valid().bytes()));
        }
        let Some(end) = end else {
            break;
        };
        rest = &rest[end + 2..];
    }
    CString::new(extra).unwrap_or_default()
}

fn equipment_cost(rows: &mut PlanEdit<'_>, object: PlanRef<'_>, item: PlanRef<'_>) {
    let cost = item.field(c"mep").num(c"cost");
    if cost <= 0. {
        return;
    }
    let rating = equipment_rating(object, item);
    let code = cost_code(&bounded_label(&[item.id(), c"|", &rating], 639), 512);
    let title = item.text(c"name");
    let extra = unnamed_ratings(title, &rating);
    let name = if extra.is_empty() {
        bounded_label(&[title], 639)
    } else {
        bounded_label(&[title, c" (", &extra, c")"], 639)
    };
    let category = if code_prefix(item.text(c"category"), c"Mechanical/HVAC") {
        c"HVAC"
    } else {
        c"Plumbing"
    };
    if let Some(mut line) = priced_quantity(rows, category, &code, &name, c"ea", 1., cost) {
        reference_item(&mut line, object);
        alias_for(&mut line, &bounded_label(&[c"equipment-", item.id()], 255));
    }
}

fn cabinet_price(unit: CabinetUnit<'_>) -> f64 {
    let c = unit.body;
    let w = c.width;
    let tall = unit.spec.is(c"family", c"tall");
    match unit.kind.to_bytes() {
        _ if c.filler => round(25. + 4. * w + if tall { 30. } else { 0. }),
        b"shelf" => round(20. + 1.5 * w),
        b"partition" => round(40. + 2. * c.depth),
        b"corner" => 520.,
        b"oven" => 1150.,
        b"fridge" => 780.,
        _ if c.island => round(420. + 16. * w),
        b"sink" => round(140. + 11. * w),
        b"drawer" => round(160. + 15. * w),
        _ if c.wall => round(70. + 9. * w + 2.5 * fmax(0., c.height - 30.)),
        _ if tall => round(260. + 24. * w),
        _ if c.vanity => round(160. + 13. * w),
        _ => round(110. + 12. * w),
    }
}

fn alias_for(line: &mut PlanEdit<'_>, legacy: &CStr) {
    if !line.view().is(c"code", legacy) {
        line.set_text(c"legacyCode", legacy);
    }
}

fn cabinet_fixtures(rows: &mut PlanEdit<'_>, unit: CabinetUnit<'_>) {
    let layout = unit.basins();
    let bowls = layout.as_slice();
    let Some(b) = bowls.first() else {
        return;
    };
    if b.cooktop {
        priced_quantity(
            rows,
            c"Appliance",
            c"cooktop-30",
            c"Island cooktop",
            c"ea",
            1.,
            1100.,
        );
        return;
    }
    let vanity = unit.body.vanity;
    let (kind, qty, price) = if vanity {
        (c"vanity", bowls.len() as f64, 140.)
    } else {
        (c"kitchen", 1., if b.apron { 650. } else { 320. })
    };
    // Old price lists used the display type, including the historical
    // "Undermount" alias for a sink selected with the single option.
    let (old, variant, name) = if vanity {
        if b.vessel {
            (c"Vessel", c"vessel", c"Vessel lavatory sink")
        } else if b.oval {
            (c"Undermount", c"undermount", c"Undermount lavatory sink")
        } else {
            (c"Integrated", c"integrated", c"Integrated vanity top bowl")
        }
    } else if b.apron {
        (c"Farmhouse", c"farmhouse", c"Farmhouse (apron) sink")
    } else if bowls.len() == 2 {
        (c"Double bowl", c"double", c"Double bowl kitchen sink")
    } else {
        match unit.props.text(c"sink").to_bytes() {
            b"drop-in" => (c"Drop-in", c"single", c"Drop-in kitchen sink"),
            b"single" => (c"Undermount", c"single", c"Drop-in kitchen sink"),
            _ => (c"Undermount", c"undermount", c"Undermount kitchen sink"),
        }
    };
    let code = bounded_label(&[c"sink-", kind, c"-", variant], 511);
    if let Some(mut row) = priced_quantity(rows, c"Fixtures", &code, name, c"ea", qty, price) {
        alias_for(&mut row, &bounded_label(&[c"sink-", kind, c"-", old], 319));
        reference_item(&mut row, unit.item);
    }
    if b.show_faucet {
        let (key, name, price) = if vanity {
            (c"faucet-vanity", c"Lavatory faucet", 160.)
        } else {
            (c"faucet-kitchen", c"Kitchen faucet", 260.)
        };
        priced_quantity(rows, c"Fixtures", key, name, c"ea", qty, price);
    }
}

fn cabinet_costs(rows: &mut PlanEdit<'_>, lookup: SurfaceLookup<'_>, level: Option<&CStr>) {
    for item in lookup.plan.field(c"objects").children() {
        if level.is_some_and(|id| !item.is(c"levelId", id))
            || cabinet_spec(lookup.loaded, item).is_null()
        {
            continue;
        }
        let unit = CabinetUnit::read(lookup, item);
        let label = unit.label();
        let legacy = bounded_label(
            &[
                c"cabinet-",
                if label.is_empty() { unit.kind } else { &label },
                c"-",
                unit.kind,
            ],
            319,
        );
        let mut bytes = bounded_label(&[c"cabinet-", &label], 511).into_bytes();
        bytes.make_ascii_lowercase();
        let code = CString::new(bytes).unwrap_or_default();
        let style = match unit.setting(c"doorStyle").as_text().to_bytes() {
            b"raised" => c"Raised panel",
            b"slab" => c"Slab",
            b"glass" => c"Glass",
            b"open" => c"Open",
            _ => c"Shaker",
        };
        let finish = lookup.cabinet_finish(lookup.cabinet(item, c"door"));
        let sep = if label.is_empty() { c"" } else { c" - " };
        let name = bounded_label(
            &[
                &label,
                sep,
                unit.spec.text(c"typeLabel"),
                c", ",
                style,
                c", ",
                finish,
            ],
            511,
        );
        let key = if label.is_empty() { &legacy } else { &code };
        if let Some(mut row) = add_quantity(rows, c"Cabinets", key, &name, c"ea", 1.) {
            row.set_text(c"code", &code);
            alias_for(&mut row, &legacy);
            reference_item(&mut row, item);
            if !row.view().has(c"unitCost") {
                row.set_number(c"unitCost", cabinet_price(unit));
            }
        }
        let hardware = unit.setting(c"hardware").as_text();
        if hardware != c"none" {
            let n = unit.hardware_count(hardware == c"knob");
            if n != 0 {
                let material = lookup.cabinet(item, c"hardware");
                let code = bounded_label(&[c"cabinet-hw-", hardware, c"-", material], 511);
                let name = bounded_label(&[c"Cabinet ", hardware, c", ", material], 511);
                let price = match hardware.to_bytes() {
                    b"knob" => 6.,
                    b"cup" => 8.,
                    _ => 9.,
                };
                priced_quantity(rows, c"Hardware", &code, &name, c"ea", f64::from(n), price);
            }
        }
        cabinet_fixtures(rows, unit);
        if unit.kind == c"oven" {
            priced_quantity(
                rows,
                c"Appliance",
                c"wall-oven-double",
                c"Double wall oven",
                c"ea",
                1.,
                2800.,
            );
        }
        if unit.kind == c"wall-microwave" && unit.props.option(c"microwave", true) {
            priced_quantity(
                rows,
                c"Appliance",
                c"microwave-otr",
                c"Over-the-range microwave",
                c"ea",
                1.,
                420.,
            );
        }
    }
}

fn counter_price(mat: &CStr) -> f64 {
    match mat.to_bytes() {
        b"counter-quartz-white" | b"counter-quartz-gray" => 75.,
        b"counter-granite-black" => 62.,
        b"counter-granite-brown" => 58.,
        b"counter-marble" => 95.,
        b"counter-butcher-block" => 48.,
        b"counter-laminate" => 28.,
        b"counter-concrete" => 85.,
        b"counter-soapstone" => 90.,
        _ => 60.,
    }
}

enum CounterPart {
    Top,
    Splash,
}

fn counter_area_cost<'a>(
    rows: &mut PlanEdit<'_>,
    lookup: SurfaceLookup<'a>,
    owner: PlanRef<'a>,
    material: &'a CStr,
    part: CounterPart,
    area: f64,
) {
    let custom = cabinet_spec(lookup.loaded, owner).is_null();
    let (prefix, title, price) = match part {
        CounterPart::Top => (
            c"countertop-",
            if custom {
                c"Custom countertop, "
            } else {
                c"Countertop, "
            },
            if custom { 75. } else { counter_price(material) },
        ),
        CounterPart::Splash => (
            c"backsplash-",
            if custom {
                c"Custom backsplash, "
            } else {
                c"Backsplash, "
            },
            if !custom && material.to_bytes().starts_with(b"counter-") {
                counter_price(material)
            } else {
                22.
            },
        ),
    };
    let code = bounded_label(
        &[prefix, if custom { c"custom-" } else { c"" }, material],
        511,
    );
    let name = bounded_label(&[title, lookup.cabinet_finish(material)], 511);
    if let Some(mut row) = priced_quantity(
        rows,
        c"Countertops",
        &code,
        &name,
        c"sf",
        area / 144.,
        price,
    ) {
        reference_item(&mut row, owner);
        if custom {
            alias_for(&mut row, &bounded_label(&[prefix, material], 511));
        }
    }
}

fn kitchen_costs(rows: &mut PlanEdit<'_>, lookup: SurfaceLookup<'_>, level: Option<&CStr>) {
    cabinet_costs(rows, lookup, level);
    for floor in lookup.plan.field(c"levels").children() {
        if level.is_some_and(|id| floor.id() != id) {
            continue;
        }
        let kitchen = kitchen_layout(lookup, floor);
        for t in &kitchen.tops {
            let mut area = t.area;
            for (a, b) in t.drops() {
                area += dist(a, b) * t.bottom;
            }
            counter_area_cost(rows, lookup, t.owner, t.material, CounterPart::Top, area);
        }
        for sp in &kitchen.splash {
            counter_area_cost(
                rows,
                lookup,
                sp.owner,
                sp.material,
                CounterPart::Splash,
                (sp.top - sp.bottom) * dist(sp.a, sp.b),
            );
        }
        for f in &kitchen.fill {
            let family = cabinet_spec(lookup.loaded, f.owner).text(c"family");
            let (code, name) = match family.to_bytes() {
                b"wall" => (c"cabinet-filler-wall", c"Cabinet filler (wall, automatic)"),
                b"tall" => (
                    c"cabinet-filler-tall",
                    c"Cabinet filler (full height, automatic)",
                ),
                _ => (c"cabinet-filler-base", c"Cabinet filler (base, automatic)"),
            };
            if let Some(mut row) = add_quantity(rows, c"Cabinets", code, name, c"ea", 1.) {
                reference_item(&mut row, f.owner);
                row.set_number(c"unitCost", 45.);
            }
        }
    }
    // Round once per material after combining all levels and waterfall ends.
    for i in 0..rows.view().count() {
        let mut row = rows.at(i);
        if row.view().is(c"category", c"Countertops") && row.view().is(c"unit", c"sf") {
            row.set_number(c"qty", round(row.view().num(c"qty") * 10.) / 10.);
        }
    }
}

/// A render worker prices with its own frozen catalog. Any other thread
/// outside the editor has no catalog, and leaves the table as it is.
///
/// # Safety
/// The drawing and active catalog stay readable. The optional level is
/// terminated. The editable cost table must be separate from these inputs.
#[no_mangle]
pub unsafe extern "C" fn cabinet_takeoff(p: *mut Json, rows: *mut Json, level: *mut i8) {
    if !editor_available() && !rendering_copy() {
        return;
    }
    // SAFETY: the drawing, catalog and level stay readable for this call.
    // The table is separate from all three, and lent to this call alone.
    let (lookup, level, mut rows) = unsafe {
        (
            SurfaceLookup::active(p),
            native_label(level),
            PlanEdit::from_raw(rows),
        )
    };
    kitchen_costs(&mut rows, lookup, level);
}

/// Describe the paved areas that share one line.
fn paving_note(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    row: PlanRef<'_>,
    areas: i32,
) -> CString {
    let plural = if areas == 1 { "" } else { "s" };
    let count = format!("{areas} area{plural}");
    let code = row.text(c"code");
    if code == c"mulch-beds" {
        let feet = round(row.num(c"area") / 144.);
        let note = format!("{count}, {feet:.0} sf, includes 10% settlement");
        return formatted_label(note, 640);
    }
    let count = formatted_label(count, 56);
    if code == c"pond-lined" || code == c"sod-region" {
        return count;
    }
    let surface = row.text(c"surface");
    let names = library.property(c"site.paved");
    let mut kinds: Vec<u8> = Vec::new();
    for kind in row.field(c"kinds").children() {
        let key = kind.key().unwrap_or_default();
        if !kinds.is_empty() {
            kinds.extend(b", ");
        }
        kinds.extend(cost_text(names.field(key), c"label", key).to_bytes());
    }
    kinds.truncate(383);
    let kinds = lower_label(CString::new(kinds).unwrap_or_default());
    let mut volume = CString::default();
    if code_prefix(surface, c"concrete") || surface == c"gravel" || surface == c"asphalt" {
        let waste = if surface == c"gravel" { 1.1 } else { 1.05 };
        let inches = row.num(c"volume") * waste;
        let (amount, unit) = if plan_units(drawing) >= MM {
            (inches * pow(0.0254, 3.), "m\u{b3}")
        } else {
            (inches / 46656., "cu yd")
        };
        volume = formatted_label(format!(", about {amount:.2} {unit}"), 100);
    }
    bounded_label(&[&count, c", ", &kinds, &volume], 639)
}

/// Replace the totals gathered on a landscaping line with its final notes.
fn landscape_description(library: PlanRef<'_>, drawing: PlanRef<'_>, mut row: PlanEdit<'_>) {
    let line = row.view();
    let areas = line.num(c"areas") as i32;
    if areas != 0 {
        let note = paving_note(library, drawing, line, areas);
        row.set_text(c"notes", &note);
        for key in [c"areas", c"surface", c"kinds", c"area", c"volume"] {
            row.unset(key);
        }
    } else if line.has(c"posts") {
        let note = format!("{:.0} posts included", line.num(c"posts"));
        let height = format!(", {:.0}\" high (installed)", round(line.num(c"height")));
        let name = bounded_label(
            &[
                c"Fence, ",
                line.text(c"style"),
                &formatted_label(height, 384),
            ],
            383,
        );
        row.set_text(c"notes", &formatted_label(note, 640));
        row.set_text(c"description", &name);
        row.unset(c"style");
        row.unset(c"height");
    } else if line.has(c"run") {
        let feet = round((line.num(c"run") * 100.) / 12.) / 100.;
        row.set_text(c"notes", &bounded_label(&[&six_digits(feet), c" lf"], 639));
        row.unset(c"run");
    }
    if row.view().has(c"unitCost") {
        row.set_number(c"labor", 0.);
    }
    let qty = round(row.view().num(c"qty") * 100.) / 100.;
    row.set_number(c"qty", qty);
}

fn paving_price(material: &CStr) -> f64 {
    match material.to_bytes() {
        b"concrete-broom" => 8.5,
        b"concrete-stamped" => 14.,
        b"asphalt" => 5.,
        b"pavers-brick" => 20.,
        b"pavers-gray" => 17.,
        b"gravel" => 2.5,
        b"flagstone" => 24.,
        b"sand" => 2.,
        b"dirt" => 1.5,
        _ => 8.,
    }
}

/// Price the selected paving. With the terrain, return the part of the
/// site that all paving covers, selected or not.
fn paving_costs(
    rows: &mut PlanEdit<'_>,
    lookup: SurfaceLookup<'_>,
    scope: PlanRef<'_>,
    terrain: bool,
) -> f64 {
    let category = c"Landscaping";
    let perimeter = lookup.plan.field(c"terrain").field(c"perimeter");
    let mut covered = 0.;
    for object in lookup.plan.field(c"paved").children() {
        let selected = scope_includes(scope, object);
        if !selected && !terrain {
            continue;
        }
        let area = outline_area(&paving_points(object)).abs();
        let sf = area / 144.;
        if terrain
            && (perimeter.count() < 3
                || object
                    .field(c"pts")
                    .children()
                    .any(|p| inside_ring(perimeter, p.xy())))
        {
            covered += area;
        }
        if !selected {
            continue;
        }
        let volume = area * object.number(c"thickness", 3.);
        let material = site_material(lookup, object);
        let line = if object.is(c"kind", c"pond") || material == c"water" {
            priced_quantity(
                rows,
                category,
                c"pond-lined",
                c"Pond, excavated and lined",
                c"sf",
                sf,
                14.,
            )
        } else if object.is(c"kind", c"grass") || material == c"ground-grass" {
            add_quantity(
                rows,
                category,
                c"sod-region",
                c"Sod (grass regions)",
                c"sf",
                sf,
            )
        } else if material == c"mulch" {
            add_quantity(
                rows,
                category,
                c"mulch-beds",
                c"Mulch (garden beds and paths)",
                c"cy",
                (volume * 1.1) / 46656.,
            )
        } else {
            let known = lookup.library.property(c"site.materials").find_id(material);
            let label = cost_text(known, c"label", material);
            priced_quantity(
                rows,
                category,
                &bounded_label(&[c"paving-", material], 255),
                &bounded_label(&[label, c" paving (installed)"], 255),
                c"sf",
                sf,
                paving_price(material),
            )
        };
        if let Some(mut line) = line {
            reference_item(&mut line, object);
            for (key, amount) in [(c"areas", 1.), (c"area", area), (c"volume", volume)] {
                line.set_number(key, line.view().num(key) + amount);
            }
            line.set_text(c"surface", material);
            line.ensure_object(c"kinds")
                .set_flag(object.text(c"kind"), true);
        }
        if object.is(c"shape", c"line") && object.flag(c"curb") {
            if let Some(mut curb) = priced_quantity(
                rows,
                category,
                c"curb-6",
                c"Concrete curb, 6\" (installed)",
                c"lf",
                (2. * site_distance(object)) / 12.,
                22.,
            ) {
                reference_item(&mut curb, object);
            }
        }
    }
    covered
}

fn fence_costs(rows: &mut PlanEdit<'_>, lookup: SurfaceLookup<'_>, scope: PlanRef<'_>) {
    let category = c"Landscaping";
    let styles = lookup.library.property(c"site.styles");
    for fence in lookup.plan.field(c"fences").children() {
        if !scope_includes(scope, fence) {
            continue;
        }
        let style = fence.text(c"style");
        let path = FencePath::new(fence);
        let price = match style.to_bytes() {
            b"picket" => 30.,
            b"horizontal" => 55.,
            b"split-rail" => 18.,
            b"chain-link" => 20.,
            b"wrought-iron" => 60.,
            _ => 38.,
        };
        let label = cost_text(styles.field(style), c"label", style);
        let label = lower_label(bounded_label(&[label], 111));
        if let Some(mut line) = priced_quantity(
            rows,
            category,
            &bounded_label(&[c"fence-", style], 255),
            &label,
            c"lf",
            path.length / 12.,
            price,
        ) {
            let posts = line.view().num(c"posts") + path.posts.len() as f64;
            let height = fmax(line.view().num(c"height"), fence.num(c"height"));
            line.set_number(c"posts", posts);
            line.set_number(c"height", height);
            line.set_text(c"style", &label);
            reference_item(&mut line, fence);
        }
        if let Some(mut gate) = priced_quantity(
            rows,
            category,
            &bounded_label(&[c"fence-gate-", style], 255),
            &bounded_label(&[c"Gate (", &label, c", installed)"], 255),
            c"ea",
            f64::from(fence.field(c"gates").count()),
            350.,
        ) {
            reference_item(&mut gate, fence);
        }
    }
}

/// The exposed face of a terrain wall, in square feet. Without a survey
/// the ground is level.
fn wall_face(ground: Option<&TerrainOwner>, wall: PlanRef<'_>, grade: f64) -> f64 {
    let field = ground.map_or(null_mut(), TerrainOwner::as_ptr);
    // SAFETY: no scene is supplied, so this only measures. The survey and
    // wall stay borrowed for the call, which reads both and keeps neither.
    let area = unsafe { terrain_wall(null_mut(), field, wall.as_ptr().cast_mut(), grade) };
    area / 144.
}

/// An unselected retaining wall still adds what the graded site needs
/// beyond its level face. The survey is only read if there is a wall.
fn terrain_wall_costs(
    rows: &mut PlanEdit<'_>,
    drawing: PlanRef<'_>,
    scope: PlanRef<'_>,
    terrain: bool,
    survey: impl FnOnce() -> Option<TerrainOwner>,
) {
    let category = c"Landscaping";
    let walls = drawing.field(c"terrainWalls");
    let ground = if terrain && walls.count() != 0 {
        survey()
    } else {
        None
    };
    let grade = site_grade(drawing);
    for wall in walls.children() {
        let selected = scope_includes(scope, wall);
        let retaining = wall.is(c"kind", c"retaining");
        if !selected && !(terrain && retaining) {
            continue;
        }
        let run = site_distance(wall);
        let line = if wall.is(c"kind", c"curb") {
            priced_quantity(
                rows,
                category,
                c"curb-landscape",
                c"Landscape curb, concrete (installed)",
                c"lf",
                run / 12.,
                18.,
            )
        } else {
            let mut sf = wall_face(ground.as_ref(), wall, grade);
            if !selected {
                let level = wall_face(None, wall, grade);
                sf = round(sf * 100.) / 100. - round(level * 100.) / 100.;
            }
            let mut line = if retaining {
                add_quantity(
                    rows,
                    category,
                    c"retaining-wall",
                    c"Retaining wall",
                    c"sf",
                    sf,
                )
            } else {
                priced_quantity(
                    rows,
                    category,
                    c"terrain-wall",
                    c"Terrain Wall, concrete (installed)",
                    c"sf",
                    sf,
                    32.,
                )
            };
            if let Some(line) = line.as_mut() {
                line.set_number(c"run", line.view().num(c"run") + run);
            }
            line
        };
        if let Some(mut line) = line {
            reference_item(&mut line, wall);
        }
    }
}

fn grading_costs(
    rows: &mut PlanEdit<'_>,
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    covered: f64,
) {
    let category = c"Landscaping";
    let perimeter = drawing.field(c"terrain").field(c"perimeter");
    let mut area = if perimeter.count() >= 3 {
        polygon_area(perimeter)
    } else {
        let site = site_extent(library, drawing, false);
        let size = sub(site.hi, site.lo);
        size.x * size.y
    };
    for ring in building_footprints(library, drawing) {
        area -= outline_area(&ring).abs();
    }
    priced_quantity(
        rows,
        category,
        c"grading-rough",
        c"Rough grading",
        c"sf",
        area / 144.,
        0.6,
    );
    if let Some(mut soil) = add_quantity(
        rows,
        category,
        c"topsoil-4in",
        c"Topsoil, 4\"",
        c"cy",
        ((area - covered) * 4. * 1.1) / 46656.,
    ) {
        soil.set_text(c"notes", c"Includes 10% settlement");
    }
    add_quantity(
        rows,
        category,
        c"lawn-sod",
        c"Sod / seeded lawn",
        c"sf",
        (area - covered) / 144.,
    );
}

fn selected_landscape(
    inputs: CostInputs<'_>,
    drawing: PlanRef<'_>,
    rows: &mut PlanEdit<'_>,
    scope: PlanRef<'_>,
) {
    let library = inputs.library;
    let terrain = drawing.field(c"terrain").kind() == OBJECT
        && (scope.is_null()
            || scope
                .field(c"refs")
                .children()
                .any(|row| row.is(c"type", c"terrain")));
    let lookup = SurfaceLookup {
        plan: drawing,
        library,
        loaded: library,
    };
    let start = rows.view().count();
    let covered = paving_costs(rows, lookup, scope, terrain);
    fence_costs(rows, lookup, scope);
    terrain_wall_costs(rows, drawing, scope, terrain, || inputs.terrain(drawing));
    if terrain {
        grading_costs(rows, library, drawing, covered);
    }
    for i in (start..rows.view().count()).rev() {
        landscape_description(library, drawing, rows.at(i));
        if rows.view().at(i).num(c"qty") <= 0. {
            rows.remove(i);
        }
    }
}

fn run_cost(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    rows: &mut PlanEdit<'_>,
    run: PlanRef<'_>,
    tees: i32,
) {
    let info = run_definition(library, run);
    let stock = pipe_material_spec(library, run);
    let size = run.num(c"size");
    if info.is_null() || stock.is_null() || size <= 0. {
        return;
    }
    let duct = info.is(c"family", c"duct");
    let rect = duct && run.is(c"shape", c"rect") && !run.is(c"kind", c"flex-duct");
    let category = if duct { c"HVAC" } else { c"Plumbing" };
    let material = stock.text(c"label");
    let system = info.text(c"label");
    let display = bounded_label(&[&run_size_text(library, run, false)], 79);
    let (scale, nominal) = if rect {
        let width = outside_width(library, run);
        let height = run.number(c"ductHeight", 8.);
        let nominal = bounded_label(&[&six_digits(width), c"x", &six_digits(height)], 63);
        ((width + height) / 14., nominal)
    } else if duct {
        (size / 6., six_digits(size))
    } else {
        (pow(size / 0.5, 0.85), six_digits(size))
    };
    let cents = |price: f64| round(price * 100.) / 100.;

    let (code, name, legacy) = if duct {
        let key = bounded_label(&[c"duct|", info.id(), c"|", &display], 319);
        let title = lower_label(bounded_label(&[info.text(c"title")], 127));
        (
            cost_code(&key, 320),
            bounded_label(&[&display, c" ", &title, c" (", material, c")"], 511),
            bounded_label(
                &[c"duct-", info.id(), c"-", stock.id(), c"-", &nominal],
                319,
            ),
        )
    } else {
        (
            bounded_label(
                &[c"pipe-", info.id(), c"-", stock.id(), c"-", &nominal],
                319,
            ),
            bounded_label(&[&display, c" ", material, c" pipe - ", system], 511),
            bounded_label(&[c"pipe-", info.id(), c"-", &four_digits(size)], 319),
        )
    };
    let feet = run_distance(drawing, run) / 12.;
    if let Some(mut line) = add_quantity(rows, category, &code, &name, c"lf", feet) {
        line.set_flag(c"roundRun", true);
        alias_for(&mut line, &legacy);
        if duct {
            let older = bounded_label(&[c"duct-", info.id(), c"-", &four_digits(size)], 319);
            line.set_text(c"olderCode", &older);
        }
        reference_item(&mut line, run);
        line.set_number(c"unitCost", cents(stock.num(c"costPerFt") * scale));
    }

    let mut fitting = |code: &CStr, name: &CStr, legacy: &CStr, count: i32, price: f64| {
        if let Some(mut line) = add_quantity(rows, category, code, name, c"ea", f64::from(count)) {
            alias_for(&mut line, legacy);
            reference_item(&mut line, run);
            line.set_number(c"unitCost", price);
        }
    };
    // SAFETY: the run stays borrowed for the call, which only reads it.
    let elbows = unsafe { run_elbows(run.as_ptr().cast_mut()) };
    let legacy = bounded_label(&[c"elbow-", stock.id(), c"-", &nominal], 319);
    if duct {
        fitting(
            &bounded_label(&[&code, c"-elbow"], 383),
            &bounded_label(&[&display, c" duct elbow"], 511),
            &legacy,
            elbows,
            cents(if rect { 22. } else { 9. } * scale),
        );
    } else {
        fitting(
            &legacy,
            &bounded_label(
                &[&display, c" ", material, c" 90\u{b0} elbow - ", system],
                511,
            ),
            &legacy,
            elbows,
            cents(1.6 * pow(size / 0.5, 1.1)),
        );
    }
    let legacy = bounded_label(&[c"tee-", stock.id(), c"-", &nominal], 319);
    if duct {
        fitting(
            &cost_code(&bounded_label(&[c"duct-tee-", &display], 319), 384),
            &bounded_label(&[&display, c" duct takeoff / tee"], 511),
            &legacy,
            tees,
            14.,
        );
    } else {
        fitting(
            &legacy,
            &bounded_label(&[&display, c" ", material, c" tee"], 511),
            &legacy,
            tees,
            round(240. * pow(size / 0.5, 1.1)) / 100.,
        );
    }
}

/// Amounts that span several objects and are rounded once at the end.
/// Roofing is in squares, beam wrap in square feet and soffit in inches.
#[derive(Default)]
struct SharedTotals {
    steep: f64,
    low: f64,
    gravel: bool,
    wrap: f64,
    soffit: f64,
}

impl SharedTotals {
    fn roof(&mut self, plane: PlanRef<'_>) {
        let pitch = plane.num(c"pitch");
        let squares = ((plane_footprint_area(plane) * hypot(1., pitch / 12.)) / 14400.) * 1.1;
        if pitch < 2. {
            self.low += squares;
            self.gravel |= plane.is(c"material", c"roof-gravel");
        } else {
            self.steep += squares;
        }
    }

    fn finish(self, rows: &mut PlanEdit<'_>) {
        // Shingles are sold in thirds of a square.
        let bundles = |squares: f64| round((ceil(squares * 3. - 1e-7) * 100.) / 3.) / 100.;
        let (low, price) = if self.gravel {
            (c"Built-up gravel roofing incl. 10% waste", 260.)
        } else {
            (c"Low slope roofing incl. 10% waste", 190.)
        };
        let mut add = |category: &CStr, code: &CStr, name: &CStr, unit: &CStr, qty, price| {
            priced_quantity(rows, category, code, name, unit, qty, price);
        };
        add(
            c"Drywall",
            c"drywall-beam-wrap",
            c"Drywall wrap on beams",
            c"sf",
            ceil(self.wrap),
            2.6,
        );
        add(
            c"Drywall",
            c"soffit-drywall",
            c"Framed drywall soffit",
            c"lf",
            ceil(self.soffit / 12.),
            24.,
        );
        add(
            c"Roofing",
            c"roofing-sq",
            c"Roofing incl. 10% waste",
            c"sq",
            bundles(self.steep),
            135.,
        );
        add(
            c"Roofing",
            c"roof-underlayment-sq",
            c"Synthetic underlayment incl. 10% waste",
            c"sq",
            bundles(self.steep),
            28.,
        );
        add(
            c"Roofing",
            c"roofing-low-slope-sq",
            low,
            c"sq",
            bundles(self.low),
            price,
        );
    }
}

fn column_cost(
    rows: &mut PlanEdit<'_>,
    drawing: PlanRef<'_>,
    object: PlanRef<'_>,
    item: PlanRef<'_>,
) {
    let key = object.text(c"catalogId");
    let price = match key.to_bytes() {
        b"col-square-post" => 48.,
        b"col-round" => 185.,
        b"col-craftsman" => 340.,
        b"col-tuscan" => 420.,
        _ => 150.,
    };
    let height = plan_length_text(drawing, object.num(c"height"));
    let title = utf8_prefix(cost_text(item, c"name", c"Column"), 164);
    let name = formatted_label(format!("{title}, {height} tall"), 256);
    let code = formatted_label(format!("column-{}", utf8_prefix(key, 204)), 256);
    priced_quantity(rows, c"Structure", &code, &name, c"ea", 1., price);
}

fn fixture_cost(rows: &mut PlanEdit<'_>, object: PlanRef<'_>, item: PlanRef<'_>) {
    let fixture = item.field(c"fx");
    let category = match fixture.text(c"kind").to_bytes() {
        b"Appliance" => c"Appliance",
        b"Lighting" => c"Electrical",
        _ => c"Fixtures",
    };
    if let Some(mut line) = add_quantity(rows, category, item.id(), item.text(c"name"), c"ea", 1.) {
        reference_item(&mut line, object);
        line.set_number(c"unitCost", fixture.num(c"cost"));
        line.set_text(c"notes", fixture.text(c"spec"));
    }
}

/// Cabinets, plants and electrical devices have takeoffs of their own.
fn object_cost(
    rows: &mut PlanEdit<'_>,
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    object: PlanRef<'_>,
    totals: &mut SharedTotals,
) {
    if !cabinet_spec(library, object).is_null() {
        return;
    }
    let item = catalog_definition(library, object);
    if item.has(c"plant") || item.has(c"electrical") {
        return;
    }
    if item.has(c"fx") {
        return fixture_cost(rows, object, item);
    }
    if item.has(c"mep") {
        return equipment_cost(rows, object, item);
    }
    match structural_item(object) {
        1 => return column_cost(rows, drawing, object, item),
        2 => {
            totals.soffit += fmax(object.num(c"width"), object.num(c"depth"));
            return;
        }
        _ => {}
    }
    let path = item.text(c"category");
    let end = path.to_bytes().iter().position(|&b| b == b'/');
    let category = utf8_prefix(path, end.unwrap_or(usize::MAX).min(240));
    if category == "Shapes" {
        return;
    }
    let category = if category.is_empty() {
        c"Objects".to_owned()
    } else {
        CString::new(category).unwrap_or_default()
    };
    let key = object.text(c"catalogId");
    let code = bounded_label(&[c"object/", key], 255);
    let name = cost_text(item, c"name", key);
    if let Some(mut line) = add_quantity(rows, &category, &code, name, c"ea", 1.) {
        reference_item(&mut line, object);
        let price = item.field(c"price");
        if !price.is_null() {
            line.set_number(c"unitCost", price.num(c"unitCost"));
            line.set_number(c"labor", price.num(c"labor"));
        }
    }
}

fn beam_cost(rows: &mut PlanEdit<'_>, beam: PlanRef<'_>, totals: &mut SharedTotals) {
    const PLY_PRICES: [f64; 5] = [0.7, 1.05, 1.35, 1.75, 2.4];
    let (width, depth) = (beam.num(c"width"), beam.num(c"depth"));
    let length = length(beam.direction());
    let nominal = nominal_beam_size(beam);
    let (code, price) = if nominal != 0 {
        let plies = beam.num(c"plies");
        (
            formatted_label(format!("beam-{plies:.0}-2x{nominal}"), 256),
            plies * PLY_PRICES[(nominal / 2 - 2) as usize],
        )
    } else {
        (
            bounded_label(
                &[c"beam-", &six_digits(width), c"x", &six_digits(depth)],
                255,
            ),
            round(width * depth * 7.5) / 100.,
        )
    };
    priced_quantity(
        rows,
        c"Framing",
        &code,
        &bounded_label(&[&beam_description(beam, false)], 255),
        c"lf",
        ceil(length / 12. - 1e-6),
        price,
    );
    if beam.is(c"material", c"drywall") {
        totals.wrap += (length * (width + 2. * depth)) / 144.;
    }
}

fn other_lines(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    rows: &mut PlanEdit<'_>,
    level: Option<&CStr>,
) {
    // The table order breaks ties when it is sorted, so keep these groups
    // and the rows within them in drawing order.
    let here = |group: &CStr| {
        drawing
            .field(group)
            .children()
            .enumerate()
            .filter(move |(_, item)| level.is_none_or(|id| item.is(c"levelId", id)))
    };
    let lookup = SurfaceLookup {
        plan: drawing,
        library,
        loaded: library,
    };
    let mut totals = SharedTotals::default();
    roof_supplies(library, drawing, rows, level);
    kitchen_costs(rows, lookup, level);
    plant_costs(rows, library, drawing, level);
    let (junctions, _) = run_connections(library, drawing, level, PlanRef::empty());
    for (_, object) in here(c"objects") {
        object_cost(rows, library, drawing, object, &mut totals);
    }
    for (_, plane) in here(c"roofPlanes") {
        totals.roof(plane);
    }
    for (_, stair) in here(c"stairs") {
        stair_cost(rows, drawing, stair);
    }
    for (_, beam) in here(c"beams") {
        beam_cost(rows, beam, &mut totals);
    }
    for (i, run) in here(c"mepRuns") {
        let tees = tee_count(junctions.get(i).copied().unwrap_or_default());
        run_cost(library, drawing, rows, run, tees);
    }
    for (_, object) in here(c"decks") {
        let deck = deck_shape(library, drawing, object, None, -1, false);
        deck_cost(library, drawing, rows, &deck);
    }
    for (_, slab) in here(c"slabs") {
        base_cost(
            rows,
            slab,
            c"concrete-slab-custom",
            c"Concrete, slabs and slab footings",
            c"cy",
            slab_measures(drawing, slab).volume / 46656.,
            150.,
        );
    }
    for i in 0..rows.view().count() {
        let mut row = rows.at(i);
        if row.view().flag(c"roundRun") {
            let qty = ceil(row.view().num(c"qty") * 10. - 1e-9) / 10.;
            row.set_number(c"qty", qty);
            row.unset(c"roundRun");
        }
    }
    totals.finish(rows);
}

const AMOUNT_KEYS: [&std::ffi::CStr; 5] = [
    c"material",
    c"markupAmount",
    c"laborAmount",
    c"equipmentAmount",
    c"subtotal",
];

/// Round an amount to whole cents, halves away from zero. The small
/// allowance keeps 1.005 from landing on the wrong side in binary.
pub(crate) fn cents(amount: f64) -> f64 {
    let scaled = amount * 100.;
    if !scaled.is_finite() || scaled.abs() >= 9e15 {
        return amount;
    }
    (scaled + scaled.signum() * (scaled.abs() * 1e-12 + 1e-9)).round() / 100. + 0.
}

/// Counts in the earlier portions of a line that is split by floor or room.
const BEFORE_QTY: &CStr = c"beforeQty";
pub(crate) const BEFORE_EXTRA: &CStr = c"beforeExtra";

/// The one cost rule: (count + extra) x (price x (1 + markup) + labor +
/// equipment). Each part is rounded to cents, so every way of grouping the
/// lines adds up to the same total.
pub(crate) fn cost_amounts(qty: f64, price: f64, markup: f64, labor: f64, equipment: f64) -> [f64; 5] {
    let material = cents(qty * price);
    let markup = cents(qty * price * markup / 100.);
    let labor = cents(qty * labor);
    let equipment = cents(qty * equipment);
    let subtotal = cents(material + markup + labor + equipment);
    [material, markup, labor, equipment, subtotal]
}

/// Price one line. A line split by floor or room remembers the count that
/// came before it. It gets the difference between the two rounded running
/// amounts, so the portions add up to the unsplit line to the cent.
pub(crate) fn price_row(row: &mut PlanEdit<'_>) {
    let r = row.view();
    let rates = [c"unitCost", c"markup", c"labor", c"equipment"].map(|key| r.num(key));
    let [price, markup, labor, equipment] = rates;
    let count = r.num(c"qty") + r.num(c"extra");
    let before = r.num(BEFORE_QTY) + r.num(BEFORE_EXTRA);
    let mut amounts = cost_amounts(before + count, price, markup, labor, equipment);
    if before != 0. {
        let earlier = cost_amounts(before, price, markup, labor, equipment);
        for (amount, earlier) in amounts.iter_mut().zip(earlier) {
            *amount = cents(*amount - earlier)
        }
    }
    for (key, amount) in AMOUNT_KEYS.into_iter().zip(amounts) {
        row.set_number(key, amount);
    }
}

/// # Safety
/// The line is null, or editable and not borrowed elsewhere.
#[no_mangle]
pub unsafe extern "C" fn line_amounts(r: *mut Json) {
    // SAFETY: the caller lends this one line for the call.
    price_row(&mut unsafe { PlanEdit::from_raw(r) });
}

const CATEGORIES: [&CStr; 22] = [
    c"Subfloor",
    c"Framing",
    c"Roofing",
    c"Siding",
    c"Insulation",
    c"Wallboard",
    c"Flooring",
    c"Foundation",
    c"Doors",
    c"Windows",
    c"Cabinets",
    c"Appliance",
    c"Fixtures",
    c"Furniture",
    c"Electrical",
    c"Hardware",
    c"Interior Trim",
    c"Exterior Trim",
    c"Decks-Walks",
    c"Landscaping",
    c"Masonry",
    c"General",
];

/// The built-in categories in report order. The last one takes unknown names.
pub(crate) fn cost_categories() -> &'static [&'static CStr] {
    &CATEGORIES
}

/// Order text as `_stricmp` does in the C locale: ASCII letters fold to lower
/// case and all other bytes compare unsigned, with a prefix first.
pub(crate) fn caseless_order(a: &CStr, b: &CStr) -> Ordering {
    let left = a.to_bytes().iter().map(u8::to_ascii_lowercase);
    let right = b.to_bytes().iter().map(u8::to_ascii_lowercase);
    left.cmp(right)
}

#[no_mangle]
pub extern "C" fn cost_category(index: i32) -> *mut i8 {
    usize::try_from(index)
        .ok()
        .and_then(|i| CATEGORIES.get(i))
        .map_or(null_mut(), |name| name.as_ptr().cast_mut())
}

fn category_index(name: &CStr) -> usize {
    CATEGORIES
        .iter()
        .position(|known| caseless_order(name, known).is_eq())
        .unwrap_or(CATEGORIES.len() - 1)
}

fn mapped_category(category: &CStr, code: &CStr) -> &'static CStr {
    const ALIASES: [(&CStr, &CStr); 20] = [
        (c"Appliances", c"Appliance"),
        (c"Lighting", c"Electrical"),
        (c"Plumbing", c"Fixtures"),
        (c"HVAC", c"Fixtures"),
        (c"Mechanical", c"Fixtures"),
        (c"Fireplaces", c"Fixtures"),
        (c"Drywall", c"Wallboard"),
        (c"Structure", c"Framing"),
        (c"Stairs", c"Framing"),
        (c"Railings", c"Framing"),
        (c"Sheathing", c"Siding"),
        (c"Countertops", c"Cabinets"),
        (c"Decor", c"Furniture"),
        (c"Outdoor", c"Furniture"),
        (c"Decks", c"Decks-Walks"),
        (c"Decking", c"Decks-Walks"),
        (c"Site", c"Landscaping"),
        (c"Plants", c"Landscaping"),
        (c"Moldings", c"Interior Trim"),
        (c"Trim", c"Interior Trim"),
    ];
    if category == c"Framing" && !code_prefix(code, c"joist-pt") {
        if [c"joist", c"cj", c"fhdr", c"rim", c"block"]
            .iter()
            .any(|key| code_prefix(code, key))
        {
            return c"Subfloor";
        }
        if [
            c"truss",
            c"rafter",
            c"ridge",
            c"hip",
            c"valley",
            c"ctie",
            c"subfascia",
        ]
        .iter()
        .any(|key| code_prefix(code, key))
        {
            return c"Roofing";
        }
    }
    for (name, mapped) in ALIASES {
        if name.to_bytes().eq_ignore_ascii_case(category.to_bytes()) {
            return mapped;
        }
    }
    CATEGORIES[category_index(category)]
}

/// The price source of a line that someone else supplies.
pub(crate) const BY_OTHERS: &CStr = c"By others";
pub(crate) const NOT_PRICED: &CStr = c"notPriced";

/// Someone marked this line as not priced here. A price of its own wins.
pub(crate) fn by_others(entry: PlanRef<'_>) -> bool {
    entry.flag(NOT_PRICED) && !entry.has(c"unitCost")
}

/// Repeats a unit price that came from the built-in list, which is a
/// planning allowance and not a quote. It lapses when the price changes.
pub(crate) const ALLOWANCE: &CStr = c"allowance";

/// A price that repeats a built-in planning number.
pub(crate) fn is_allowance(entry: PlanRef<'_>) -> bool {
    entry.has(ALLOWANCE) && entry.num(ALLOWANCE) == entry.num(c"unitCost")
}

/// Whether the price of a calculated line is a built-in planning number. An
/// assembly layer has a price only if the user typed one.
pub(crate) fn planning_price(row: PlanRef<'_>) -> bool {
    row.is(c"source", c"Built-in")
        || (row.is(c"source", c"Item") && !code_prefix(row.text(c"code"), c"assembly-"))
        || is_allowance(row)
}

struct PriceBooks<'a> {
    settings: PlanRef<'a>,
    local: PlanRef<'a>,
    master: PlanRef<'a>,
    built_in: PlanRef<'a>,
    manual: PlanRef<'a>,
}

impl<'a> PriceBooks<'a> {
    fn new(
        drawing: PlanRef<'a>,
        library: PlanRef<'a>,
        preferences: PlanRef<'a>,
        catalog: bool,
    ) -> Self {
        let drawing = if catalog { PlanRef::empty() } else { drawing };
        Self {
            settings: drawing.field(c"estimateSettings"),
            local: drawing.field(c"costs"),
            master: if catalog {
                PlanRef::empty()
            } else {
                preferences.field(c"estimatingMasterList")
            },
            built_in: library.field(c"prices"),
            manual: drawing.field(c"materialsListRows"),
        }
    }

    fn price(&self, mut row: PlanEdit<'_>) {
        let item = row.view();
        let manual = item.has(c"manualIndex");
        let code = item.text(c"code");
        let unit = item.text(c"unit");
        let pieces = unit == c"ea";
        let local = PriceMatch::find(if manual { PlanRef::empty() } else { self.local }, item);
        let shared = PriceMatch::find(
            if manual {
                PlanRef::empty()
            } else {
                self.master
            },
            item,
        );
        let base = if manual {
            PlanRef::empty()
        } else {
            lookup_price(self.built_in, code, Some((unit, item.text(c"description"))))
        };
        let priced = |entry: PlanRef<'_>| entry.number(c"unitCost", f64::NAN).is_finite();
        let own = if manual {
            self.manual.at(item.num(c"manualIndex") as i32)
        } else {
            local.exact
        };
        let others = by_others(own);
        // An assembly layer can name a price kept under another code.
        let links = [
            (self.local, c"Plan"),
            (self.master, c"Master"),
            (self.built_in, c"Built-in"),
        ];
        let named = links
            .into_iter()
            .map(|(book, source)| (construction::price_link(book, item), source))
            .find(|(entry, _)| !manual && !priced(item) && !entry.is_null());
        let base = named.map_or(base, |(entry, _)| entry);
        let source = if others {
            BY_OTHERS
        } else if manual && item.has(c"importFile") {
            c"Imported"
        } else if manual {
            c"Manual"
        } else if priced(local.rate) {
            c"Plan"
        } else if priced(shared.rate) {
            c"Master"
        } else if priced(item) {
            c"Item"
        } else if let Some((_, source)) = named {
            source
        } else if !base.is_null() {
            c"Built-in"
        } else {
            c"Missing"
        };
        row.set_text(c"source", source);
        if let Some(key) = local.rate.key() {
            row.set_text(c"overrideKey", key);
        }
        if let Some(key) = shared.rate.key() {
            row.set_text(c"masterKey", key);
        }
        if !manual {
            let category = row.view().text(c"category");
            let mapped = mapped_category(category, row.view().text(c"code"));
            if category != mapped {
                let original = category.to_owned();
                row.set_text(c"subcategory", &original);
                row.set_text(c"category", mapped);
            }
        }
        for key in [c"unitCost", c"labor", c"equipment", c"markup", c"waste"] {
            let initial = if key == c"markup" {
                estimate_setting(self.settings, key, 0., -100., 1000.)
            } else {
                base.num(key)
            };
            let fallback = row.view().number(key, initial);
            let value = if others && !manual && key != c"waste" {
                local.exact.num(key)
            } else {
                local.rate.number(key, shared.rate.number(key, fallback))
            };
            row.set_number(key, value);
        }
        if is_allowance(own) {
            row.set_number(ALLOWANCE, own.num(ALLOWANCE));
        }
        if source == c"Missing"
            || (manual
                && !others
                && !self
                    .manual
                    .at(row.view().num(c"manualIndex") as i32)
                    .has(c"unitCost"))
        {
            row.set_flag(c"missing", true);
        }
        let mut qty = row.view().num(c"qty");
        let mut extra = if manual {
            row.view().num(c"extra")
        } else {
            qty * row.view().num(c"waste") / 100.
        };
        if !manual && pieces {
            qty = (qty - 1e-6).ceil();
            extra = (extra - 1e-6).ceil();
        }
        if local.exact.has(c"extra") {
            extra = local.exact.number(c"extra", extra).max(0.);
            if pieces {
                extra = extra.round();
            }
        }
        row.set_number(c"qty", qty);
        row.set_number(c"extra", extra);
        for (i, key) in [
            c"descriptionEdit",
            c"category",
            c"subcategory",
            c"label",
            c"supplier",
            c"manufacturer",
            c"sku",
            c"size",
            c"notes",
            c"accounting",
        ]
        .into_iter()
        .enumerate()
        {
            let fallback = if i >= 4 { shared.exact.text(key) } else { c"" };
            let value = cost_text(local.exact, key, fallback);
            if !value.is_empty() {
                row.set_text(if i == 0 { c"description" } else { key }, value);
            }
        }
        price_row(&mut row);
    }
}

pub(crate) fn summarize(report: &mut PlanEdit<'_>, tax: f64) {
    let mut totals = [0.0; AMOUNT_KEYS.len()];
    let mut missing = 0;
    for row in report.view().field(c"rows").children() {
        missing += i32::from(row.flag(c"missing"));
        for (sum, key) in totals.iter_mut().zip(AMOUNT_KEYS) {
            *sum += row.num(key);
        }
    }
    let totals = totals.map(cents);
    for (key, amount) in AMOUNT_KEYS.into_iter().zip(totals) {
        if !amount.is_finite() {
            report.set_flag(c"limited", true);
        }
        report.set_number(key, amount);
    }
    report.set_number(c"missing", missing as f64);
    report.set_number(c"taxRate", tax);
    report.set_number(c"tax", cents(totals[0] * tax / 100.));
    let total = cents(report.view().num(c"subtotal") + report.view().num(c"tax"));
    report.set_number(c"total", total);
    if !report.view().num(c"total").is_finite() {
        report.set_flag(c"limited", true);
    }
}

/// # Safety
/// The report is null, or editable and not borrowed elsewhere.
#[no_mangle]
pub unsafe extern "C" fn list_summary(report: *mut Json, tax: f64) {
    // SAFETY: the caller lends the whole report for the call.
    summarize(&mut unsafe { PlanEdit::from_raw(report) }, tax);
}

/// Report order: built-in categories first in their fixed order, then by
/// category name and description.
fn category_order(a: PlanRef<'_>, b: PlanRef<'_>) -> Ordering {
    let (left, right) = (a.text(c"category"), b.text(c"category"));
    category_index(left)
        .cmp(&category_index(right))
        .then_with(|| caseless_order(left, right))
        .then_with(|| caseless_order(a.text(c"description"), b.text(c"description")))
}

fn board_rate(nominal: i32, inches: f64) -> f64 {
    let rate = if nominal != 0 {
        f64::from(nominal * 2) * inches * 1.15 / 144.
    } else {
        inches * 3.4 / 12.
    };
    round(100. * rate) / 100.
}

fn stock_length(length: f64, min: i32, max: i32) -> (i32, f64) {
    let pieces = fmax(1., ceil((length - 0.01) / (f64::from(max) * 12.)));
    let feet = clamp(
        ceil((length / pieces - 0.01) / 24.) * 2.,
        f64::from(min),
        f64::from(max),
    );
    (feet as i32, pieces)
}

/// The last entry gives a fixed stock length in feet. Studs first try
/// precut lengths. A zero requests the shortest available stock.
fn timber_order(role: &CStr) -> Option<(&'static str, &'static str, i32)> {
    Some(match role.to_bytes() {
        b"stud" | b"end-stud" | b"corner-stud" | b"king" | b"jack" => ("stud", "stud", -1),
        b"cripple" => ("cripple", "stud", 1),
        b"bottom-plate" | b"top-plate" | b"rough-sill" => ("plate", "plate", 16),
        b"floor-joist" | b"trimmer-joist" => ("joist", "floor joist", 0),
        b"hole-header" => ("fhdr", "floor header", 0),
        b"rim-joist" => ("rim", "rim board", 16),
        b"blocking" => ("block", "blocking", 8),
        b"ceiling-joist" => ("cj", "ceiling joist", 0),
        b"rafter" => ("rafter", "rafter", 0),
        b"roof-beam" => ("rbeam", "roof beam ply", 0),
        b"lookout" => ("lookout", "lookout", 8),
        b"general-framing" => ("gen", "framing", 0),
        b"ridge" => ("ridge", "ridge board", 0),
        b"hip" => ("hip", "hip rafter", 0),
        b"valley" => ("valley", "valley rafter", 0),
        b"collar-tie" => ("ctie", "collar tie", 0),
        b"subfascia" => ("subfascia", "subfascia", 16),
        _ => return None,
    })
}

fn truss_code(label: &CStr) -> CString {
    let mut code = Vec::from(b"truss-");
    for &byte in label.to_bytes() {
        if code.len() >= 127 {
            break;
        }
        if byte.is_ascii_alphanumeric() {
            code.push(byte.to_ascii_lowercase())
        } else if code.last() != Some(&b'-') {
            code.push(b'-')
        }
    }
    CString::new(code).unwrap()
}

fn takeoff_member(rows: &mut PlanEdit<'_>, member: BuiltMember<'_>) {
    let m = member.timber;
    let label = fixed_cstr(&m.label);
    if m.span > 0. && !label.is_empty() {
        if let Some(mut row) = add_quantity(rows, c"Framing", &truss_code(label), label, c"ea", 1.)
        {
            row.set_number(c"unitCost", round(m.span * 50.) / 100.);
        }
        return;
    }
    let length = member_length(m);
    let (size, stock, nominal) = member.order_stock();
    let mut add =
        |code: String, name: String, qty: f64, price: f64, linear: Option<(f64, &str)>| {
            let code = CString::new(code).unwrap();
            let name = CString::new(name).unwrap();
            if let Some(mut row) = add_quantity(rows, c"Framing", &code, &name, c"ea", qty) {
                if let Some((inches, suffix)) = linear {
                    let feet = row.view().num(c"qty") * inches / 12.;
                    let note = CString::new(format!("{feet:.0} lf{suffix}")).unwrap();
                    row.set_text(c"notes", &note);
                }
                row.set_number(c"unitCost", price);
            }
        };
    if member.role == c"header" {
        let n = m.plies.max(1);
        let (ft, pieces) = stock_length(length, 4, 20);
        add(
            format!("hdr-{n}-{size}-{ft}"),
            format!("{n}-{size} header, {ft}'"),
            pieces / f64::from(n),
            board_rate(nominal, f64::from(ft) * 12.) * f64::from(n),
            None,
        );
        return;
    }
    let Some((prefix, description, board)) = timber_order(member.role) else {
        return;
    };
    if board < 0 {
        for k in 0..3 {
            let inches = 92.625 + f64::from(12 * k);
            if length <= inches + 0.01 {
                add(
                    format!("stud-{size}-pc{}", k + 8),
                    format!("{size} stud, {} 5/8\" precut", 92 + 12 * k),
                    1.,
                    board_rate(nominal, inches),
                    None,
                );
                return;
            }
        }
    }
    if board == 1 {
        let inches = 92.625;
        add(
            format!("cripple-{size}"),
            format!("{size} stud, 92 5/8\" precut (cripples)"),
            length / inches,
            board_rate(nominal, inches),
            Some((inches, " of cripples")),
        );
        return;
    }
    let (ft, mut pieces) = if board > 0 {
        (board, length / (f64::from(board) * 12.))
    } else {
        stock_length(length, 8, if nominal != 0 { 20 } else { 48 })
    };
    if member.role == c"roof-beam" {
        pieces *= f64::from(m.plies.max(1))
    }
    let inches = f64::from(ft) * 12.;
    add(
        format!("{prefix}-{size}-{ft}"),
        format!("{stock} {description}, {ft}'"),
        pieces,
        board_rate(nominal, inches),
        (board > 0).then_some((inches, "")),
    );
}

fn floor_totals(rows: &mut PlanEdit<'_>, orders: PlanRef<'_>) -> bool {
    let mut limited = false;
    for floor in orders.children() {
        limited |= floor.count() >= 4096;
        for entry in floor.children() {
            let Some(key) = entry.key() else { continue };
            let qty = ceil(entry.num(c"qty") - 1e-6);
            let current = rows.view().field(key);
            if !current.is_null() {
                let sum = current.num(c"qty") + qty;
                rows.field(key).set_number(c"qty", sum);
            } else if rows.view().count() < 4096 {
                if let Some(mut added) = entry.duplicate() {
                    added.edit().set_number(c"qty", qty);
                    rows.replace(key, added);
                }
            }
        }
    }
    limited
}

fn frame_costs(
    mut report: PlanEdit<'_>,
    plan: PlanRef<'_>,
    level: Option<&CStr>,
    by_floor: bool,
    f: &FrameParts<'_>,
) {
    let split = by_floor && level.is_none();
    let mut limited = f.limited();
    let mut rows = report.field(c"rows");
    let mut orders = split.then(json::Owned::empty_object);
    for member in f.members() {
        let floor = if !member.parent.is_null()
            && matches!(member.timber.group, FRAME_FLOOR | FRAME_CEILING)
        {
            member.parent
        } else {
            member.level
        };
        if level.is_some_and(|id| id != floor.id()) {
            continue;
        }
        if let Some(order) = orders.as_mut() {
            takeoff_member(&mut order.edit().ensure_object(floor.id()), member);
        } else {
            takeoff_member(&mut rows, member)
        }
    }
    if let Some(orders) = orders {
        limited |= floor_totals(&mut rows, orders.view())
    }
    let levels = plan.field(c"levels");
    let replaced = construction::add_structure(&mut rows, plan, level, f.areas());
    let mut areas = if let Some(id) = level {
        levels
            .children()
            .zip(f.areas())
            .find_map(|(l, &area)| l.is(c"id", id).then_some(area))
            .unwrap_or_default()
    } else {
        f.total()
    };
    for (i, (floor, done)) in f.areas().iter().zip(&replaced).enumerate() {
        if level.is_none_or(|id| levels.at(i as i32).id() == id) {
            areas.subfloor -= if done[0] { floor.subfloor } else { 0. };
            areas.sheathing -= if done[1] { floor.sheathing } else { 0. };
        }
    }
    for (roof, area) in [
        (false, areas.subfloor / 144.),
        (true, areas.sheathing / 144.),
    ] {
        if area <= 1. {
            continue;
        }
        let qty = if !roof && split && levels.count() <= f.areas().len() as i32 {
            f.areas()
                .iter()
                .zip(&replaced)
                .filter(|(floor, done)| floor.subfloor > 144. && !done[0])
                .map(|(floor, _)| ceil((floor.subfloor / 144.) * 1.08 / 32.))
                .sum()
        } else {
            ceil((area * if roof { 1.1 } else { 1.08 }) / 32.)
        };
        let (category, code, name, price) = if roof {
            (
                c"Roofing",
                c"roof-sheathing-osb-7-16",
                c"7/16\" OSB roof sheathing, 4x8 sheet",
                16.,
            )
        } else {
            (
                c"Subfloor",
                c"subfloor-osb-3-4",
                c"3/4\" T&G OSB subfloor, 4x8 sheet",
                38.,
            )
        };
        if let Some(mut row) = add_quantity(&mut rows, category, code, name, c"ea", qty) {
            row.set_text(c"notes", &CString::new(format!("{area:.0} sf")).unwrap());
            row.set_number(c"unitCost", price);
        }
    }
    if limited {
        report.set_flag(c"limited", true)
    }
}

/* Use the real floor topology for finishes, even when only one face is
selected. A shared wall can border several rooms on the same side. */

fn scope_includes(scope: PlanRef<'_>, item: PlanRef<'_>) -> bool {
    if scope.is_null() {
        return true;
    }
    let key = item.id();
    if key.is_empty() {
        return false;
    }
    if scope.is(c"kind", c"room") {
        scope.is(c"roomId", key)
    } else {
        !scope.field(c"refs").find_id(key).is_null()
    }
}

fn all_walls_selected(
    scope: PlanRef<'_>,
    graph: FaceView<'_>,
    room: i32,
    mut selected: impl FnMut(*mut Json) -> bool,
) -> bool {
    if !scope.is(c"kind", c"selection") || scope.field(c"refs").count() < 3 {
        return false;
    }
    let keys = graph.boundary_edges(room);
    keys.len() >= 3
        && keys.iter().all(|&key| {
            graph
                .directed(key)
                .is_some_and(|(edge, _, _)| selected(edge.wall))
        })
}

pub(crate) fn selected_perimeter(
    plan: PlanRef<'_>,
    scope: PlanRef<'_>,
    graph: FaceView<'_>,
    room: i32,
) -> bool {
    let walls = plan.field(c"walls");
    all_walls_selected(scope, graph, room, |wall| {
        scope_includes(scope, walls.resolve_child(wall))
    })
}

/// # Safety
/// The scope and detection graph, including the walls it references, are
/// null or live for this call. Native callers do not supply the plan.
#[no_mangle]
pub unsafe extern "C" fn selected_room_walls(
    scope: *mut Json,
    faces: *mut Faces,
    room: i32,
) -> bool {
    // SAFETY: the scope, graph and wall links are borrowed together.
    let (scope, graph) = unsafe { (PlanRef::from_raw(scope), FaceView::from_raw(faces)) };
    all_walls_selected(scope, graph, room, |wall| {
        // SAFETY: the edges of a live graph name null or live walls.
        scope_includes(scope, unsafe { PlanRef::from_raw(wall) })
    })
}

fn paint_span_area(
    wall: PlanRef<'_>,
    openings: PlanRef<'_>,
    parts: &[WallFinishSpan],
    index: usize,
    bottom: f64,
    top: f64,
) -> f64 {
    let Some(face) = parts.get(index) else {
        return 0.0;
    };
    let width = face.to - face.from;
    let mut area = width * (top - bottom);
    if width <= 0.0 || area <= 0.0 {
        return 0.0;
    }
    for o in openings.children().filter(|o| o.is(c"wallId", wall.id())) {
        let x = o.num(c"offset");
        if x > face.stop + 1e-6 || (face.start > 1e-6 && x <= face.start + 1e-6) {
            continue;
        }
        // A hosted opening is deducted once per side and stretch. If no
        // remaining finish covers its centre, charge the first span.
        let mut chosen = None;
        for (i, part) in parts.iter().enumerate() {
            if part.edge != face.edge || part.left != face.left {
                continue;
            }
            chosen.get_or_insert(i);
            if x >= part.from && x <= part.to {
                chosen = Some(i);
                break;
            }
        }
        if chosen == Some(index) {
            let sill = o.num(c"sill");
            area -= fmin(width, o.num(c"width"))
                * fmax(0.0, fmin(sill + o.num(c"height"), top) - fmax(bottom, sill));
        }
    }
    fmax(0.0, area) / 144.0
}

/// A selected room may cover only part of a wall. Keep the selected
/// stretches and their openings together so layer joins stay local.
struct FinishRooms {
    plan: json::Owned,
    ceilings: json::Owned,
    facing: f64,
    interior: f64,
    floor_area: f64,
    other_floor_area: f64,
}

impl FinishRooms {
    fn new() -> Self {
        Self {
            plan: json::Owned::empty_object(),
            ceilings: json::Owned::empty_object(),
            facing: 0.,
            interior: 0.,
            floor_area: 0.,
            other_floor_area: 0.,
        }
    }

    fn piece(&mut self, openings: PlanRef<'_>, wall: PlanRef<'_>, a: f64, b: f64, first: bool) {
        if b <= a + 0.001 {
            return;
        }
        let mut plan = self.plan.edit();
        let mut walls = plan.ensure_array(c"walls");
        let key =
            CString::new(format!("face-{}", walls.view().count() + 1)).expect("numeric wall index");
        let mut piece = walls.append_object();
        for name in [
            c"levelId",
            c"thickness",
            c"kind",
            c"typeId",
            c"extSide",
            c"reverseLayers",
            c"pony",
            c"mainLayer",
        ] {
            piece.copy_field(wall, name);
        }
        piece.set_text(c"id", &key);
        piece.set_point(c"a", wall.along(a));
        piece.set_point(c"b", wall.along(b));
        let h = wall_height_at(wall, a);
        let end = wall_height_at(wall, b);
        piece.set_number(c"height", h);
        if (end - h).abs() > 0.01 {
            piece.set_number(c"heightB", end);
        }
        let mut cuts = plan.ensure_array(c"openings");
        for o in openings.children() {
            let x = o.num(c"offset");
            if !o.is(c"wallId", wall.id())
                || x < a - 1e-6
                || x > b + 1e-6
                || (!first && x <= a + 1e-6)
            {
                continue;
            }
            let mut cut = cuts.append_object();
            cut.set_text(c"wallId", &key);
            cut.set_number(c"offset", x - a);
            for field in [c"sill", c"height", c"width"] {
                cut.set_number(field, o.num(field));
            }
        }
    }

    fn wall_sheets(
        &mut self,
        library: PlanRef<'_>,
        drawing: PlanRef<'_>,
        rows: &mut PlanEdit<'_>,
        scope: PlanRef<'_>,
    ) {
        if self.facing <= 0. || self.interior <= 0. {
            return;
        }
        self.plan.edit().copy_field(drawing, c"wallTypes");
        let geometry = self.plan.view();
        let mut index = WallSearch::new(geometry.field(c"walls"));
        let mut parts = json::Owned::empty_object();
        for wall in index.walls().children() {
            wall_quantities(
                &mut parts.edit(),
                library,
                drawing,
                geometry,
                index.nearby(wall),
                wall,
            );
        }
        finish_wall_counts(parts.edit());
        for line in parts
            .view()
            .children()
            .filter(|row| row.is(c"category", c"Wallboard"))
        {
            let Some(mut row) = priced_quantity(
                rows,
                c"Wallboard",
                line.text(c"code"),
                line.text(c"description"),
                line.text(c"unit"),
                line.num(c"qty") * self.facing / self.interior,
                line.num(c"unitCost"),
            ) else {
                continue;
            };
            row.set_text(c"notes", line.text(c"notes"));
            if line.has(c"priceCode") {
                row.copy_field(line, c"priceCode");
            }
            if !line.has(c"unitCost") {
                row.unset(c"unitCost");
            }
            for tag in drawing
                .field(c"roomTags")
                .children()
                .filter(|&tag| scope_includes(scope, tag))
            {
                reference_item(&mut row, tag);
            }
        }
    }

    fn ceiling_share(&mut self, tag: PlanRef<'_>, m: RoomMeasure) {
        if m.ceiling <= 0. || garage_slab(tag) {
            return;
        }
        let style = cost_text(tag.field(c"ceiling"), c"type", c"flat");
        let code = bounded_label(&[c"drywall-ceiling-", style], 255);
        let mut ceilings = self.ceilings.edit();
        for (key, qty) in [
            (code.as_c_str(), m.board / 144.),
            (c"crown-tray", m.crown / 12.),
            (c"coffer-beam", m.beams / 12.),
        ] {
            ceilings.set_number(key, ceilings.view().num(key) + qty);
        }
    }

    /// A room contributes the reduction in the combined order. Fractional
    /// leftovers should not charge every room for a whole sheet.
    fn finish(
        mut self,
        library: PlanRef<'_>,
        drawing: PlanRef<'_>,
        mut rows: PlanEdit<'_>,
        scope: PlanRef<'_>,
    ) {
        priced_quantity(
            &mut rows,
            c"Subfloor",
            c"subfloor-osb-3-4",
            c"3/4\" T&G OSB subfloor, 4x8 sheet",
            c"ea",
            sheets(self.floor_area) - sheets(self.other_floor_area),
            38.,
        );
        self.wall_sheets(library, drawing, &mut rows, scope);
        for item in self.ceilings.view().children() {
            let Some(key) = item.key() else {
                continue;
            };
            let mut row = rows.field(key);
            if row.view().is_null() {
                continue;
            }
            let full = item.as_number(0.);
            let qty =
                (full - 1e-7).ceil() - ((full - row.view().num(c"qty")).max(0.) - 1e-7).ceil();
            if qty > 0. {
                row.set_number(c"qty", qty);
            } else {
                rows.unset(key);
            }
        }
    }
}

impl<'a> FloorTakeoff<'a> {
    fn room_height(self, index: i32) -> f64 {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.heights.get(i))
            .copied()
            .unwrap_or_else(|| self.level.num(c"height"))
    }

    fn room_share(
        self,
        room: &mut FinishRooms,
        rows: &mut PlanEdit<'_>,
        wall: PlanRef<'_>,
        spans: &[WallFinishSpan],
    ) {
        let Some(first) = spans.iter().map(|s| s.edge).min() else {
            return;
        };
        let Some(last) = spans.iter().map(|s| s.edge).max() else {
            return;
        };
        if first < 0 || last as usize >= self.graph.edges().len() {
            return;
        }
        #[derive(Clone, Copy, Default)]
        struct Share {
            a: f64,
            b: f64,
            selected: f64,
            area: f64,
        }
        let mut shares = vec![Share::default(); (last - first) as usize + 1];
        let openings = self.drawing.field(c"openings");
        for (i, span) in spans.iter().enumerate() {
            if self.graph.room(span.room).is_none() {
                continue;
            }
            let tag = self.room(span.room).tag;
            if matches!(self.profiles.kind(tag).to_bytes(), b"attic" | b"exterior") {
                continue;
            }
            let height = wall_height_at(wall, span.start).min(self.room_height(span.room));
            let area = paint_span_area(wall, openings, spans, i, 0., height);
            if area < 1. / 144. {
                continue;
            }
            let part = &mut shares[(span.edge - first) as usize];
            part.a = span.start;
            part.b = span.stop;
            part.area += area;
            if scope_includes(self.scope, tag) {
                part.selected += area;
            }
        }
        let typed = self
            .drawing
            .field(c"wallTypes")
            .find_id(wall.text(c"typeId"))
            .field(c"layers")
            .count()
            > 0;
        let mut previous = -1.;
        for part in shares {
            if part.selected <= 0. {
                continue;
            }
            if typed {
                room.facing += part.selected;
                room.interior += part.area;
                room.piece(openings, wall, part.a, part.b, previous < part.a - 1e-6);
                previous = part.b;
            } else if let Some(mut row) = add_quantity(
                rows,
                c"Wallboard",
                c"drywall",
                c"Wall drywall",
                c"sf",
                part.selected,
            ) {
                reference_item(&mut row, wall);
            }
        }
    }

    fn wall_paint(
        self,
        mut rows: PlanEdit<'_>,
        mut detail: Option<&mut CostDetails>,
        selected: Option<&mut FinishRooms>,
        neighbors: WallSet<'_>,
        wall: PlanRef<'a>,
        below: bool,
        include: bool,
    ) {
        if !is_region_wall(wall)
            || matches!(
                wall.text(c"kind").to_bytes(),
                b"foundation" | b"slab-footing"
            )
        {
            return;
        }
        let spans = wall_finishes(neighbors, wall, self.graph.edges());
        if !include {
            if let Some(selection) = selected {
                self.room_share(selection, &mut rows, wall, &spans);
            }
        }
        let openings = self.drawing.field(c"openings");
        let split = wall.field(c"pony").num(c"height");
        let lookup = SurfaceLookup {
            plan: self.drawing,
            library: self.library,
            loaded: self.library,
        };
        for (i, span) in spans.iter().enumerate() {
            let room = self.room(span.room);
            let kind = self.profiles.kind(room.tag);
            let exterior = span.room < 0 || kind == c"exterior";
            if kind == c"attic" || (!include && (exterior || !scope_includes(self.scope, room.tag)))
            {
                continue;
            }
            let mut top = wall_height_at(wall, span.start);
            let (paint_room, surface) = if exterior {
                if below {
                    top += self.level.num(c"floorThickness");
                }
                (self.room(-1), PaintArea::Exterior)
            } else {
                top = top.min(self.room_height(span.room));
                (room, PaintArea::Interior)
            };
            for lower in [false, true] {
                if lower && split <= 0. {
                    break;
                }
                let slot = match (lower, span.left) {
                    (false, true) => c"left",
                    (false, false) => c"right",
                    (true, true) => c"lower-left",
                    (true, false) => c"lower-right",
                };
                let initial = self.finish(wall, slot, lookup.default_for(wall, slot));
                let side = if span.room < 0 {
                    c"outside"
                } else {
                    room.tag.id()
                };
                let key = bounded_label(&[slot, c"@", side], 299);
                let mat = self.finish(wall, &key, initial);
                let (bottom, upper) = if lower {
                    (0., split.min(top))
                } else {
                    (split, top)
                };
                let area = paint_span_area(wall, openings, &spans, i, bottom, upper);
                if area >= 1. / 144. {
                    self.paint(
                        &mut rows,
                        detail.as_deref_mut(),
                        wall,
                        paint_room,
                        mat,
                        surface,
                        area,
                    );
                }
            }
        }
    }
}

fn sheets(area: f64) -> f64 {
    return if area > 144.0f64 {
        ceil((area * 1.08f64) / ((144 * 32) as f64))
    } else {
        0.0f64
    };
}

fn subfloor_share(
    room: &mut FinishRooms,
    library: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: i32,
    graph: FaceView<'_>,
    scope: PlanRef<'_>,
) {
    let tags = plan.field(c"roomTags");
    for (i, source) in graph.rooms().iter().enumerate() {
        let area = subfloor_area(library, plan, level, graph, i as i32);
        room.floor_area += area;
        if !scope_includes(scope, tags.resolve_child(source.tag))
            || selected_perimeter(plan, scope, graph, i as i32)
        {
            room.other_floor_area += area;
        }
    }
}

fn cost_position(object: PlanRef<'_>) -> Option<V> {
    let point = |item: PlanRef<'_>| item.has(c"x") && item.has(c"y");
    if point(object) {
        return Some(object.xy());
    }
    for name in [c"at", c"p", c"position", c"center", c"centre"] {
        let item = object.field(name);
        if point(item) {
            return Some(item.xy());
        }
    }
    if object.has(c"a") && object.has(c"b") {
        return Some(mul(add(object.point(c"a"), object.point(c"b")), 0.5));
    }
    for key in [c"points", c"outline", c"pts", c"polygon", c"poly", c"path"] {
        let mut sum = V::default();
        let mut n = 0;
        for item in object.field(key).children().filter(|&item| point(item)) {
            sum = add(sum, item.xy());
            n += 1;
        }
        if n > 0 {
            return Some(mul(sum, 1. / f64::from(n)));
        }
    }
    None
}

/// A working drawing owns only selected entities, their hosted children,
/// and the settings needed for quantities. No saved lists or image data.
fn takeoff_subset(drawing: PlanRef<'_>, scope: PlanRef<'_>) -> json::Owned {
    const GROUPS: [&CStr; 24] = [
        c"walls",
        c"openings",
        c"objects",
        c"roofPlanes",
        c"stairs",
        c"beams",
        c"mepRuns",
        c"decks",
        c"slabs",
        c"piers",
        c"paved",
        c"fences",
        c"terrainWalls",
        c"skylights",
        c"dormers",
        c"countertops",
        c"backsplashes",
        c"framingLines",
        c"framingMembers",
        c"wires",
        c"ceilingPlanes",
        c"cornerTrims",
        c"moldingPolylines",
        c"roomTags",
    ];
    let by_room = scope.is(c"kind", c"room");
    let tag = if by_room {
        drawing.field(c"roomTags").find_id(scope.text(c"roomId"))
    } else {
        PlanRef::empty()
    };
    let level = tag.text(c"levelId");
    let graph = (!tag.is_null()).then(|| DetectedFaces::new(drawing, level));
    let ring = graph
        .as_ref()
        .and_then(|graph| graph.room_at(tag.point(c"at")).map(|i| graph.corners(i)));
    let refs = scope.field(c"refs");
    let terrain = refs.children().any(|row| row.is(c"type", c"terrain"));
    let mut work = json::Owned::empty_object();
    for item in drawing.children() {
        let Some(key) = item.key() else {
            continue;
        };
        match key.to_bytes() {
            b"materialsLists" | b"materialsListRows" | b"textures" | b"layout" | b"framing"
            | b"cameras" | b"walkPaths" | b"cadBlocks" | b"cadBlockDefs" | b"annotations"
            | b"cadShapes" | b"dimensions" | b"cadImports" | b"cadData" => continue,
            b"terrain" if !terrain => continue,
            _ => {}
        }
        if !GROUPS.contains(&key) {
            work.edit().copy_value(key, item);
            continue;
        }
        let mut selected = json::Owned::empty_array();
        for object in item.children() {
            let include = if by_room {
                key != c"walls"
                    && key != c"roomTags"
                    && object.is(c"levelId", level)
                    && object.text(c"wallId").is_empty()
                    && ring.is_some_and(|ring| {
                        cost_position(object).is_some_and(|p| contains(ring, p))
                    })
            } else {
                scope_includes(scope, object)
                    || [c"wallId", c"dormerId"].iter().any(|key| {
                        let id = object.text(key);
                        !id.is_empty() && !refs.find_id(id).is_null()
                    })
            };
            if include {
                if let Some(row) = object.duplicate() {
                    selected.edit().append_owned(row);
                }
            }
        }
        work.edit().replace(key, selected);
    }
    work
}

/// An opening selected without its host contributes only the additional
/// stock needed for the header, jacks and short studs.
fn opening_frame_costs(
    inputs: CostInputs<'_>,
    mut report: PlanEdit<'_>,
    drawing: PlanRef<'_>,
    work: PlanRef<'_>,
) {
    let walls = work.field(c"walls");
    let openings: Vec<_> = work
        .field(c"openings")
        .children()
        .filter(|o| walls.find_id(o.text(c"wallId")).is_null())
        .collect();
    let mut local = None;
    for opening in openings.iter().copied() {
        let wall = drawing.field(c"walls").find_id(opening.text(c"wallId"));
        if !has_wall_frame(drawing, wall) {
            continue;
        }
        let plan = local.get_or_insert_with(|| {
            let mut plan = json::Owned::empty_object();
            for key in [c"levels", c"settings", c"wallTypes"] {
                plan.edit().copy_field(drawing, key);
            }
            plan
        });
        let mut edit = plan.edit();
        let mut hosts = edit.ensure_array(c"walls");
        if hosts.view().find_id(wall.id()).is_null() {
            if let Some(row) = wall.duplicate() {
                hosts.append_owned(row);
            }
        }
        if let Some(row) = opening.duplicate() {
            edit.ensure_array(c"openings").append_owned(row);
        }
    }
    let Some(mut local) = local else {
        return;
    };
    let mut stock = |plan: PlanRef<'_>| {
        let frame = inputs.framing(plan, FRAME_WALL);
        if frame.limited() {
            report.set_flag(c"limited", true);
        }
        let mut bill = json::Owned::empty_object();
        for member in frame.members() {
            takeoff_member(&mut bill.edit(), member);
        }
        bill
    };
    let with = stock(local.view());
    local.edit().unset(c"openings");
    let before = stock(local.view());
    let mut rows = report.field(c"rows");
    for part in with.view().children() {
        let Some(key) = part.key() else {
            continue;
        };
        let diff =
            (part.num(c"qty") - 1e-6).ceil() - (before.view().field(key).num(c"qty") - 1e-6).ceil();
        let Some(mut row) = priced_quantity(
            &mut rows,
            part.text(c"category"),
            key,
            part.text(c"description"),
            part.text(c"unit"),
            diff,
            part.num(c"unitCost"),
        ) else {
            continue;
        };
        for &opening in &openings {
            reference_item(&mut row, opening);
        }
    }
}

struct BuildingCosts {
    enclosed: json::Owned,
    perimeter: bool,
    foundation: bool,
    slab: f64,
    crawl: f64,
}

impl BuildingCosts {
    fn new(drawing: PlanRef<'_>, scope: PlanRef<'_>) -> Self {
        let foundation = drawing.field(c"foundation");
        Self {
            enclosed: json::Owned::empty_array(),
            perimeter: false,
            foundation: !scope.is_null()
                && foundation.flag(c"built")
                && scope_includes(scope, foundation),
            slab: 0.,
            crawl: 0.,
        }
    }

    fn room(
        &mut self,
        floor: FloorTakeoff<'_>,
        tag: PlanRef<'_>,
        area: f64,
        first: bool,
        included: bool,
        perimeter: bool,
    ) {
        if perimeter {
            self.perimeter = true;
            if !included {
                if let Some(copy) = tag.duplicate() {
                    self.enclosed.edit().append_owned(copy);
                }
            }
        }
        let base = floor.drawing.field(c"foundation");
        if (!floor.scope.is_null() && !perimeter && !self.foundation)
            || !base.flag(c"built")
            || base.is(c"type", c"slab")
        {
            return;
        }
        if first && floor.profiles.kind(tag) == c"garage" {
            self.slab += area.abs();
        }
        if base.is(c"levelId", floor.level.id()) && !tag.is(c"name", c"Garage Slab") {
            if base.is(c"type", c"basement") {
                self.slab += area.abs();
            } else {
                self.crawl += area.abs();
            }
        }
    }
}

impl<'a> FloorTakeoff<'a> {
    fn rooms(
        self,
        mut rows: PlanEdit<'_>,
        mut detail: Option<&mut CostDetails>,
        building: &mut BuildingCosts,
        mut selected: Option<&mut FinishRooms>,
        measures: &[RoomMeasure],
        first: bool,
    ) {
        if let Some(details) = detail.as_deref_mut() {
            self.object_parts(details);
        }
        for (i, (room, &measure)) in self.graph.rooms().iter().zip(measures).enumerate() {
            let index = i as i32;
            let source = self.room(index);
            let platform = room_platform_kind(self.library, self.drawing, source.tag).is_some();
            if let Some(selected) = selected.as_deref_mut().filter(|_| !platform) {
                selected.ceiling_share(source.tag, measure);
            }
            let included = scope_includes(self.scope, source.tag);
            let perimeter = selected_perimeter(self.drawing, self.scope, self.graph, index);
            building.room(self, source.tag, room.area, first, included, perimeter);
            if !included && !perimeter {
                continue;
            }
            if platform {
                if self.scope.is_null() || perimeter {
                    let deck = deck_shape(
                        self.library,
                        self.drawing,
                        PlanRef::empty(),
                        Some(self.graph),
                        index,
                        false,
                    );
                    deck_cost(self.library, self.drawing, &mut rows, &deck);
                }
            } else {
                self.room_lines(
                    rows.reborrow(),
                    detail.as_deref_mut(),
                    source,
                    measure,
                    !included,
                );
            }
        }
    }

    fn walls(
        self,
        mut rows: PlanEdit<'_>,
        mut detail: Option<&mut CostDetails>,
        mut selected: Option<&mut FinishRooms>,
        foundation: bool,
        search: &mut WallSearch<'_>,
        index: i32,
        active: PlanRef<'_>,
    ) {
        let walls = self.drawing.field(c"walls");
        for wall in walls
            .children()
            .filter(|wall| wall.is(c"levelId", self.level.id()))
        {
            let include = scope_includes(self.scope, wall)
                || (foundation
                    && wall.flag(c"foundationAuto")
                    && self
                        .drawing
                        .field(c"foundation")
                        .is(c"levelId", self.level.id()));
            let neighbors = search.nearby(wall);
            self.wall_paint(
                rows.reborrow(),
                detail.as_deref_mut(),
                selected.as_deref_mut(),
                neighbors,
                wall,
                index > 0,
                include,
            );
            if !include {
                continue;
            }
            match wall.text(c"kind").to_bytes() {
                b"deck-railing" => {
                    let deck = deck_rails(self.library, self.drawing, wall, Some(self.graph));
                    deck_cost(self.library, self.drawing, &mut rows, &deck);
                }
                b"railing" => {
                    let mut rails = Rails::default();
                    rails.wall(self.drawing, wall);
                    rail_cost(&mut rows, &rails, true);
                }
                _ => wall_lines(
                    self.drawing,
                    self.library,
                    &mut rows,
                    neighbors,
                    wall,
                    self.graph,
                ),
            }
        }
        for opening in self.drawing.field(c"openings").children() {
            let wall = walls.find_id(opening.text(c"wallId"));
            if wall.is(c"levelId", self.level.id())
                && (scope_includes(self.scope, wall) || scope_includes(self.scope, opening))
            {
                opening_bill(
                    rows.reborrow(),
                    self.library,
                    active,
                    self.graph,
                    wall,
                    opening,
                    |i| self.room(i).tag,
                );
            }
        }
        if self.scope.is_null() {
            let mut rails = Rails::default();
            rails.guards(self.library, self.drawing, index, Some(self.graph));
            rail_cost(&mut rows, &rails, true);
        }
        corner_quantities(self.drawing, self.level, self.graph, rows, self.scope);
    }
}

fn add_manual_rows(mut rows: PlanEdit<'_>, drawing: PlanRef<'_>, floor: Option<&CStr>) {
    for (i, item) in drawing.field(c"materialsListRows").children().enumerate() {
        if item.kind() != OBJECT || floor.is_some_and(|id| !item.is(c"levelId", id)) {
            continue;
        }
        if rows.view().count() >= REPORT_LIMIT {
            break;
        }
        if let Some(mut copy) = item.duplicate() {
            copy.edit().set_number(c"manualIndex", i as f64);
            let key = CString::new(format!("#manual{i}")).expect("manual cost index");
            rows.replace(&key, copy);
        }
    }
}

/// Leave out the calculated lines that an imported line stands in for. An
/// import names one cost code, or takes over its whole category. A code
/// that only took its price from the file always keeps its quantity.
fn drop_replaced(rows: &mut PlanEdit<'_>, drawing: PlanRef<'_>) -> i32 {
    let mut codes = std::collections::HashSet::new();
    let mut categories = std::collections::HashSet::new();
    for line in drawing.field(c"materialsListRows").children() {
        let code = line.text(c"replacesCode");
        if !code.is_empty() {
            codes.insert(code);
        }
        if line.flag(c"replacesCategory") {
            categories.insert(line.text(c"category").to_bytes().to_ascii_lowercase());
        }
    }
    if codes.is_empty() && categories.is_empty() {
        return 0;
    }
    let costs = drawing.field(c"costs");
    let mut dropped = 0;
    for index in (0..rows.view().count()).rev() {
        let row = rows.view().at(index);
        let code = row.text(c"code");
        if row.has(c"manualIndex") {
            continue;
        }
        let whole = categories.contains(&row.text(c"category").to_bytes().to_ascii_lowercase())
            && !costs.field(code).flag(c"priceMatch");
        if whole || codes.contains(code) {
            rows.remove(index);
            dropped += 1;
        }
    }
    dropped
}

fn label_floor(mut row: PlanEdit<'_>, levels: PlanRef<'_>, floor: Option<&CStr>) {
    let line = row.view();
    let manual = line.has(c"manualIndex");
    let default = if levels.count() == 1 {
        levels.at(0).id()
    } else {
        c""
    };
    let id = if manual {
        line.text(c"levelId")
    } else {
        floor.unwrap_or(default)
    };
    let level = levels.find_id(id);
    if !level.is_null() && !manual {
        row.set_text(c"levelId", level.id());
    }
    let imported_floor = row.view().text(c"floorText").to_owned();
    let name = if !level.is_null() {
        level.text(c"name")
    } else if manual {
        &imported_floor
    } else {
        c"All floors"
    };
    row.set_text(c"floor", name);
    let code = row.view().text(c"code");
    if !manual
        && (code_prefix(code, c"drywall-ceiling")
            || matches!(
                code.to_bytes(),
                b"crown-tray" | b"coffer-beam" | b"trim-corner-board"
            ))
    {
        row.set_number(c"qty", (row.view().num(c"qty") - 1e-7).ceil());
    }
}

/// The drawing can be a temporary copy. Opening defaults still come from
/// the open drawing, and stock and prices from the shared catalog.
fn calculate(
    inputs: CostInputs<'_>,
    drawing: PlanRef<'_>,
    floor: Option<&CStr>,
    selection: PlanRef<'_>,
    mut detail: Option<&mut CostDetails>,
    frame: Option<&FrameParts<'_>>,
    catalog: bool,
) -> json::Owned {
    let (library, active) = (inputs.library, inputs.active);
    let levels = drawing.field(c"levels");
    let first = first_site_floor(drawing);
    let single = selection.is(c"kind", c"room");
    let has_rooms = single
        || selection
            .field(c"refs")
            .children()
            .any(|row| row.is(c"type", c"room"));
    let mut selected = has_rooms.then(FinishRooms::new);
    let mut building = BuildingCosts::new(drawing, selection);
    let mut search = WallSearch::new(drawing.field(c"walls"));
    let wall_nodes: std::collections::HashMap<_, _> = search
        .walls()
        .children()
        .map(|wall| (wall.as_ptr(), wall))
        .collect();

    let mut result = json::Owned::empty_object();
    let mut report = result.edit();
    report.ensure_object(c"rows");
    for (i, level) in levels.children().enumerate() {
        let i = i as i32;
        let requested = floor.is_none_or(|id| id == level.id());
        if !has_rooms && !requested {
            continue;
        }
        let (faces, measures) = inputs.floor(drawing, i);
        if faces.limited() {
            report.set_flag(c"limited", true);
        }
        let graph = FaceView::detected(&faces);
        let heights: Vec<_> = (0..graph.rooms().len())
            .map(|j| {
                height_along_boundary(graph, j as i32, level.num(c"height"), |wall| {
                    wall_nodes
                        .get(&wall.cast_const())
                        .copied()
                        .unwrap_or_else(PlanRef::empty)
                })
            })
            .collect();
        let costs = FloorTakeoff {
            drawing,
            library,
            level,
            profiles: RoomProfiles::new(library, library, drawing),
            graph,
            scope: selection,
            heights: &heights,
        };
        costs.rooms(
            report.field(c"rows"),
            detail.as_deref_mut(),
            &mut building,
            selected.as_mut(),
            &measures,
            level.same_node(first),
        );
        if let Some(room) = selected.as_mut() {
            subfloor_share(room, library, drawing, i, graph, selection);
        }
        if requested {
            costs.walls(
                report.field(c"rows"),
                detail.as_deref_mut(),
                selected.as_mut(),
                building.foundation,
                &mut search,
                i,
                active,
            );
        }
    }
    finish_wall_counts(report.field(c"rows"));
    if let Some(room) = selected {
        room.finish(library, drawing, report.field(c"rows"), selection);
    }
    trim_costs(
        report.field(c"rows"),
        library,
        drawing,
        floor,
        selection,
        has_rooms,
    );
    let subset = (!selection.is_null()).then(|| {
        let mut subset = takeoff_subset(drawing, selection);
        if building.enclosed.view().count() > 0 {
            subset
                .edit()
                .ensure_array(c"roomTags")
                .append_rows(building.enclosed);
        }
        subset
    });
    let work = subset.as_ref().map_or(drawing, json::Owned::view);
    if !single && floor.is_none_or(|id| id == first.id()) {
        selected_landscape(inputs, drawing, &mut report.field(c"rows"), selection);
    }
    other_lines(library, work, &mut report.field(c"rows"), floor);
    electrical_bill(library, work, floor, report.reborrow());
    let generated;
    let frame = match frame {
        Some(frame) => frame,
        None => {
            generated = inputs.framing(work, FRAME_EVERY);
            &generated
        }
    };
    frame_costs(report.reborrow(), work, floor, selection.is_null(), frame);
    if selection.is(c"kind", c"selection") {
        opening_frame_costs(inputs, report.reborrow(), drawing, work);
    }
    let mut rows = report.field(c"rows");
    pier_costs(work, floor, &mut rows);
    if selection.is_null() || building.perimeter || building.foundation {
        foundation_cost(
            library,
            if building.foundation { drawing } else { work },
            &mut rows,
            floor,
            building.slab,
            building.crawl,
        );
    }
    finish_foundation_counts(&mut rows);
    if selection.is_null() && !catalog {
        add_manual_rows(rows.reborrow(), drawing, floor);
    }
    if rows.view().count() >= REPORT_LIMIT {
        report.set_flag(c"limited", true);
    }
    let prices = PriceBooks::new(drawing, library, inputs.prefs, catalog);
    let mut rows = report.field(c"rows");
    for index in 0..rows.view().count() {
        let mut row = rows.at(index);
        label_floor(row.reborrow(), levels, floor);
        prices.price(row);
    }
    if selection.is_null() && !catalog {
        let replaced = drop_replaced(&mut rows, drawing);
        report.set_number(c"replaced", f64::from(replaced));
    }
    report.field(c"rows").sort_rows(category_order);
    summarize(&mut report, tax_rate(drawing));
    result
}

/// Price every row of one floor, or of the whole drawing.
fn drawing_estimate(
    inputs: CostInputs<'_>,
    drawing: PlanRef<'_>,
    floor: Option<&CStr>,
) -> json::Owned {
    calculate(inputs, drawing, floor, PlanRef::empty(), None, None, false)
}

/// Returns null when called from any thread but the editor's.
///
/// # Safety
/// Keep the drawing, the optional terminated level ID and the active
/// catalog readable for this call. The caller owns the returned report.
#[no_mangle]
pub unsafe extern "C" fn estimate(p: *mut Json, level: *mut i8) -> *mut Json {
    // SAFETY: the calculation edits none of the trees the caller keeps
    // stable, and the editor has no other borrow of its terrain cache.
    let Some(inputs) = (unsafe { CostInputs::active() }) else {
        return null_mut();
    };
    // SAFETY: the caller keeps the drawing and level readable.
    let (drawing, floor) = unsafe { (PlanRef::from_raw(p), native_label(level)) };
    drawing_estimate(inputs, drawing, floor).into_raw()
}

/// Price the drawing from the built-in list alone.
fn catalog_costs(inputs: CostInputs<'_>, drawing: PlanRef<'_>) -> json::Owned {
    calculate(inputs, drawing, None, PlanRef::empty(), None, None, true)
}

/// The report is an empty object on any thread but the editor's.
///
/// # Safety
/// Keep the scene catalog and preferences live and unchanged for this call.
pub(crate) unsafe fn catalog_report(drawing: PlanRef<'_>) -> json::Owned {
    // SAFETY: the caller keeps the editor stable, and the calculation reads
    // it without dispatching messages or borrowing its terrain cache twice.
    unsafe { CostInputs::active() }.map_or_else(json::Owned::empty_object, |inputs| {
        catalog_costs(inputs, drawing)
    })
}

/// Returns null when called from any thread but the editor's.
///
/// # Safety
/// The plan and catalog must stay readable for this call. The caller owns
/// the returned report.
#[no_mangle]
pub unsafe extern "C" fn catalog_estimate(p: *mut Json) -> *mut Json {
    // SAFETY: as for estimate. Nothing read here outlives the call.
    let Some(inputs) = (unsafe { CostInputs::active() }) else {
        return null_mut();
    };
    // SAFETY: the caller keeps the plan readable.
    catalog_costs(inputs, unsafe { PlanRef::from_raw(p) }).into_raw()
}

const REPORT_LIMIT: i32 = 4096;

fn report_copy(plan: PlanRef<'_>, source: PlanRef<'_>) -> Option<json::Owned> {
    let mut report = json::Owned::empty_object();
    let mut rows = json::Owned::empty_array();
    let mut limited = false;
    for (i, saved) in source.field(c"rows").children().enumerate() {
        if saved.kind() != OBJECT {
            continue;
        }
        if rows.view().count() >= REPORT_LIMIT {
            limited = true;
            break;
        }
        let mut row = saved.duplicate()?;
        row.edit().set_text(c"description", saved.text(c"item"));
        let source = if by_others(saved) { BY_OTHERS } else { c"Report" };
        row.edit().set_text(c"source", source);
        row.edit().set_number(c"reportIndex", i as f64);
        price_row(&mut row.edit());
        if !rows.edit().append_owned(row) {
            return None;
        }
    }
    report.edit().replace(c"rows", rows);
    if limited {
        report.edit().set_flag(c"limited", true);
    }
    summarize(&mut report.edit(), tax_rate(plan));
    Some(report)
}

#[derive(Copy, Clone)]
struct OrderFraction {
    fraction: f64,
    order: i32,
}

/// Largest remainder first. Matching remainders keep level order.
fn order_fraction(a: &OrderFraction, b: &OrderFraction) -> Ordering {
    let delta = a.fraction - b.fraction;
    if delta.abs() < 1e-12 {
        a.order.cmp(&b.order)
    } else if delta > 0.0 {
        Ordering::Less
    } else {
        Ordering::Greater
    }
}

/// Keep the plan order authoritative. Round whole pieces only after the
/// shares are known, with matching fractions awarded in level order.
fn share_order(parts: &mut PlanEdit<'_>, line: PlanRef<'_>) {
    let n = parts.view().count();
    if n == 0 {
        return;
    }
    let total = line.num(c"qty");
    let mut raw = 0.0;
    let mut largest = 0;
    for (i, part) in (0..n).zip(parts.view().children()) {
        raw += part.num(c"qty");
        if part.num(c"qty") > parts.view().at(largest).num(c"qty") {
            largest = i;
        }
    }
    if total > raw {
        let grown = (parts.view().at(largest).num(c"qty") + total) - raw;
        parts.at(largest).set_number(c"qty", grown);
        raw = total;
    }
    let pieces = line.is(c"unit", c"ea");
    let mut order: Vec<OrderFraction> = Vec::new();
    for (key, den) in [(c"qty", raw), (c"extra", total)] {
        let budget = line.num(key);
        let mut left = budget;
        order.clear();
        for k in 0..n {
            let q = if den > 0.0 {
                (budget * parts.view().at(k).num(c"qty")) / den
            } else if k == 0 {
                budget
            } else {
                0.0
            };
            let given = if pieces {
                (q + 1e-06).floor()
            } else if k == n - 1 {
                left
            } else {
                q
            };
            parts.at(k).set_number(key, given);
            left -= given;
            if pieces {
                order.push(OrderFraction {
                    fraction: q - given,
                    order: k,
                });
            }
        }
        if pieces && left > 0.5 {
            crt_sort(&mut order, order_fraction);
            for item in &order {
                if left <= 0.5 || left.is_nan() {
                    break;
                }
                let more = parts.view().at(item.order).num(key) + 1.0;
                parts.at(item.order).set_number(key, more);
                left -= 1.0;
            }
        }
    }
    for (key, before) in [(c"qty", BEFORE_QTY), (c"extra", BEFORE_EXTRA)] {
        let mut sum = 0.;
        for k in 0..n {
            let count = parts.view().at(k).num(key);
            if sum > 0. {
                parts.at(k).set_number(before, sum)
            }
            sum += count;
        }
    }
}

fn apply_order(plan: PlanRef<'_>, mut row: PlanEdit<'_>, part: PlanRef<'_>) {
    for key in [c"qty", c"extra"] {
        row.set_number(key, part.num(key));
    }
    for key in [BEFORE_QTY, BEFORE_EXTRA] {
        if part.has(key) {
            row.set_number(key, part.num(key))
        }
    }
    row.set_text(c"floor", part.text(c"floor"));
    for key in [c"levelId", c"roomId"] {
        if !part.text(key).is_empty() {
            row.set_text(key, part.text(key));
        }
    }
    let edit = plan.field(c"costs").field(row.view().text(c"code"));
    if !part.text(c"label").is_empty() && !edit.has(c"label") {
        row.set_text(c"label", part.text(c"label"));
    }
    if !edit.has(c"notes") {
        let area = part.num(c"area");
        if area > 0. {
            paint_note(plan, row.reborrow(), area);
        } else if !part.text(c"notes").is_empty() {
            row.set_text(c"notes", part.text(c"notes"));
        }
    }
    row.copy_field(part, c"refs");
    price_row(&mut row);
}

fn has_order(part: PlanRef<'_>) -> bool {
    !(part.num(c"qty") <= 1e-8 && part.num(c"extra") <= 1e-8)
}

fn describe_floors(mut line: PlanEdit<'_>, shares: PlanRef<'_>) {
    let mut ordered = shares.children().filter(|part| has_order(*part));
    let Some(first) = ordered.next() else {
        return;
    };
    let Some(second) = ordered.next() else {
        line.set_text(c"floor", first.text(c"floor"));
        line.set_text(c"levelId", first.text(c"levelId"));
        return;
    };
    let count = 2 + ordered.count();
    let label = if count == 2 {
        bounded_label(&[first.text(c"floor"), c", ", second.text(c"floor")], 383)
    } else {
        CString::new(format!("{count} floors")).expect("number of floors")
    };
    line.set_text(c"_firstLevel", first.text(c"levelId"));
    line.set_text(c"floor", &label);
}

fn floor_share(mut shares: PlanEdit<'_>, level: PlanRef<'_>, line: PlanRef<'_>) {
    let mut part = shares.append_object();
    part.set_text(c"levelId", level.id());
    part.set_text(c"floor", level.text(c"name"));
    part.set_number(c"qty", line.num(c"qty"));
    if line.has(c"notes") {
        part.set_text(c"notes", line.text(c"notes"));
    }
    if line.has(c"area") {
        part.set_number(c"area", line.num(c"area"));
    }
    part.copy_field(line, c"refs");
}

/// Measure each floor on its own, to share out the whole-plan order.
fn floor_orders(
    inputs: CostInputs<'_>,
    drawing: PlanRef<'_>,
    report: &mut PlanEdit<'_>,
    frame: &FrameParts<'_>,
) -> json::Owned {
    let mut orders = json::Owned::empty_object();
    let mut allocated = 0;
    for level in drawing.field(c"levels").children() {
        let part = calculate(
            inputs,
            drawing,
            Some(level.id()),
            PlanRef::empty(),
            None,
            Some(frame),
            false,
        );
        if part.view().flag(c"limited") {
            report.set_flag(c"limited", true);
        }
        for line in part.view().field(c"rows").children() {
            let Some(key) = line.key() else {
                continue;
            };
            if line.has(c"manualIndex") || !report.view().field(c"rows").has(key) {
                continue;
            }
            if allocated >= REPORT_LIMIT * 4 {
                report.set_flag(c"limited", true);
                return orders;
            }
            floor_share(orders.edit().ensure_array(key), level, line);
            allocated += 1;
        }
    }
    orders
}

fn split_line(
    drawing: PlanRef<'_>,
    line: PlanRef<'_>,
    shares: PlanRef<'_>,
    rows: &mut PlanEdit<'_>,
) -> Option<bool> {
    // An unsplit manual or site line still appears once in the list.
    for i in 0..shares.count().max(1) {
        let part = shares.at(i);
        if !part.is_null() && !has_order(part) {
            continue;
        }
        if rows.view().count() >= REPORT_LIMIT {
            return Some(false);
        }
        let mut copy = line.duplicate()?;
        if !part.is_null() {
            apply_order(drawing, copy.edit(), part);
        }
        if !rows.append_owned(copy) {
            return None;
        }
    }
    Some(true)
}

struct ListOrders {
    floors: Option<json::Owned>,
    detail: Option<json::Owned>,
    split: Option<json::Owned>,
    limited: bool,
}

impl ListOrders {
    /// The report, floor allocations, optional room details and output
    /// are disjoint trees. No child view survives removal of its row.
    fn distribute(
        &mut self,
        drawing: PlanRef<'_>,
        mut rows: PlanEdit<'_>,
        wanted: Option<&CStr>,
    ) -> Option<()> {
        let base = first_site_floor(drawing);
        let mut index = 0;
        while index < rows.view().count() {
            let mut row = rows.at(index);
            let line = row.view();
            let key = line.key()?;
            let manual = line.has(c"manualIndex");
            let mut floors = self.floors.as_mut().map(|tree| tree.edit());
            let mut shares = match floors.as_mut() {
                Some(all) if !manual && !all.view().has(key) => {
                    let mut group = all.ensure_array(key);
                    let mut fallback = group.append_object();
                    fallback.set_text(c"levelId", base.id());
                    fallback.set_text(c"floor", base.text(c"name"));
                    fallback.set_number(c"qty", line.num(c"qty"));
                    group
                }
                Some(all) => all.field(key),
                None => PlanEdit::missing(),
            };
            let mut parts = match self.detail.as_mut() {
                Some(detail) => detail.edit().into_field(key),
                None => PlanEdit::missing(),
            };
            if !shares.view().is_null() {
                share_order(&mut shares, line);
            }
            let mut group = shares.view();
            if let Some(id) = wanted {
                let part = group.children().find(|part| part.is(c"levelId", id));
                if (manual && !line.is(c"levelId", id))
                    || (!group.is_null() && !part.is_some_and(has_order))
                {
                    rows.remove(index);
                    continue;
                }
                if let Some(part) = part {
                    apply_order(drawing, row.reborrow(), part);
                }
                group = PlanRef::empty();
                parts.retain_rows(|part| part.is(c"levelId", id));
            } else if !group.is_null() {
                describe_floors(row.reborrow(), group);
            }
            if let Some(split) = self.split.as_mut() {
                if parts.view().count() > 0 {
                    share_order(&mut parts, row.view());
                    group = parts.view();
                }
                if !split_line(drawing, row.view(), group, &mut split.edit())? {
                    self.limited = true;
                }
            }
            index += 1;
        }
        Some(())
    }
}

fn build_list(
    inputs: CostInputs<'_>,
    drawing: PlanRef<'_>,
    source: PlanRef<'_>,
    sum: bool,
) -> Option<json::Owned> {
    if source.is(c"kind", c"report") {
        return report_copy(drawing, source);
    }
    let scope = source.field(c"scope");
    let levels = drawing.field(c"levels");
    let wanted = scope.is(c"kind", c"level").then(|| scope.text(c"levelId"));
    let room = scope.is(c"kind", c"room");
    let selected = room || scope.is(c"kind", c"selection");
    let level = if room {
        let tag = drawing.field(c"roomTags").find_id(scope.text(c"roomId"));
        if tag.is_null() {
            return report_copy(drawing, PlanRef::empty());
        }
        Some(tag.text(c"levelId"))
    } else {
        None
    };
    if wanted.is_some_and(|id| levels.find_id(id).is_null()) {
        return report_copy(drawing, PlanRef::empty());
    }

    let frame = (!selected && levels.count() > 1).then(|| inputs.framing(drawing, FRAME_EVERY));
    let mut detail = (!sum).then(CostDetails::new);
    let scope = if selected { scope } else { PlanRef::empty() };
    let mut report = calculate(
        inputs,
        drawing,
        level,
        scope,
        detail.as_mut(),
        frame.as_ref(),
        false,
    );
    let floors = frame
        .as_ref()
        .map(|frame| floor_orders(inputs, drawing, &mut report.edit(), frame));
    let limited = detail.as_ref().is_some_and(|d| d.limited);
    let mut orders = ListOrders {
        floors,
        detail: detail.filter(|d| !d.limited).map(|d| d.parts),
        split: (!sum).then(json::Owned::empty_array),
        limited,
    };
    orders.distribute(drawing, report.edit().field(c"rows"), wanted)?;
    if orders.limited {
        report.edit().set_flag(c"limited", true);
    }
    if let Some(split) = orders.split {
        report.edit().replace(c"rows", split);
    }
    if wanted.is_some() || !sum {
        let tax = report.view().num(c"taxRate");
        summarize(&mut report.edit(), tax);
    }
    Some(report)
}

/// Resolve room references for just this one list. Detection is lazy
/// and runs at most once per floor. A second point in the same room
/// reuses the first tag, including one created during this calculation.
struct ListRooms {
    tags: json::Owned,
    scope: json::Owned,
}

impl ListRooms {
    fn resolve(drawing: PlanRef<'_>, source: PlanRef<'_>) -> Option<Self> {
        if source.is(c"kind", c"report") {
            return None;
        }
        let scope = source.field(c"scope");
        let refs = scope.field(c"refs");
        let single = scope.is(c"kind", c"room");
        if !(single && scope.has(c"at"))
            && !refs
                .children()
                .any(|r| r.is(c"type", c"room") && r.has(c"at"))
        {
            return None;
        }
        let mut result = Self {
            tags: drawing.field(c"roomTags").duplicate()?,
            scope: scope.duplicate()?,
        };
        let count = if single { 1 } else { refs.count() };
        let key = if single { c"roomId" } else { c"id" };
        for level in drawing.field(c"levels").children() {
            let mut graph = None;
            for i in 0..count {
                let mut item = if single {
                    result.scope.edit()
                } else {
                    result.scope.edit().into_field(c"refs").into_at(i)
                };
                let r = item.view();
                let id = r.text(key);
                if (!single && !r.is(c"type", c"room"))
                    || !r.is(c"levelId", level.id())
                    || !r.has(c"at")
                    || id.is_empty()
                    || !result.tags.view().find_id(id).is_null()
                {
                    continue;
                }
                if graph.is_none() {
                    graph = drawing
                        .with_field(&result.tags, |view| DetectedFaces::new(view, level.id()));
                }
                let Some(faces) = graph.as_mut() else {
                    continue;
                };
                let Some(index) = faces.room_at(r.point(c"at")) else {
                    continue;
                };
                let Some(room) = faces.rooms().get(index) else {
                    continue;
                };
                let existing = result.tags.view().resolve_child(room.tag);
                if !existing.is_null() {
                    item.set_text(key, existing.id());
                } else {
                    let label = room.label;
                    let mut tags = result.tags.edit();
                    let mut tag = tags.append_object();
                    tag.set_text(c"id", id);
                    tag.set_text(c"levelId", level.id());
                    tag.set_point(c"at", label);
                    faces.set_tag(index, &mut tag);
                }
            }
        }
        Some(result)
    }
}

/// Rooms picked by a point are tagged in a short-lived view of the drawing.
/// The report never borrows from that view, the drawing or the source.
fn list_report(
    inputs: CostInputs<'_>,
    drawing: PlanRef<'_>,
    source: PlanRef<'_>,
    sum: bool,
) -> Option<json::Owned> {
    let Some(rooms) = ListRooms::resolve(drawing, source) else {
        return build_list(inputs, drawing, source, sum);
    };
    let mut local = json::Owned::empty_object();
    local.edit().replace(c"scope", rooms.scope);
    drawing
        .with_field(&rooms.tags, |view| {
            build_list(inputs, view, local.view(), sum)
        })
        .flatten()
}

/// There is no report on any thread but the editor's.
///
/// # Safety
/// Keep the active estimate settings and catalog live and unchanged for
/// this synchronous call. The report is an independent allocation.
pub(crate) unsafe fn estimate_list(
    drawing: PlanRef<'_>,
    source: PlanRef<'_>,
    sum: bool,
) -> Option<json::Owned> {
    // SAFETY: the caller keeps the editor stable, and the calculation reads
    // it without dispatching messages or borrowing its terrain cache twice.
    let inputs = unsafe { CostInputs::active() }?;
    list_report(inputs, drawing, source, sum)
}

/// Returns null when called from any thread but the editor's.
///
/// # Safety
/// Both optional input trees and the active catalog must stay readable for
/// this call. The caller takes ownership of the resulting report and must
/// release it once.
#[no_mangle]
pub unsafe extern "C" fn materials_list(p: *mut Json, source: *mut Json, sum: bool) -> *mut Json {
    // SAFETY: as for estimate. Nothing read here outlives the call.
    let Some(inputs) = (unsafe { CostInputs::active() }) else {
        return null_mut();
    };
    // SAFETY: the caller keeps both trees readable.
    let (drawing, source) = unsafe { (PlanRef::from_raw(p), PlanRef::from_raw(source)) };
    list_report(inputs, drawing, source, sum).map_or(null_mut(), json::Owned::into_raw)
}

#[test]
fn automatic_room_list_merges_points_and_keeps_the_live_drawing_untouched() {
    let mut plan =
        json::Owned::from_bytes(br#"{"levels":[{"id":"L"}],"walls":[],"roomTags":[]}"#).unwrap();
    for (id, a, b) in [
        (c"s", v(0., 0.), v(200., 0.)),
        (c"e", v(200., 0.), v(200., 100.)),
        (c"n", v(200., 100.), v(0., 100.)),
        (c"w", v(0., 100.), v(0., 0.)),
    ] {
        let mut root = plan.edit();
        let mut walls = root.field(c"walls");
        let mut wall = walls.append_object();
        wall.set_text(c"id", id);
        wall.set_text(c"levelId", c"L");
        wall.set_number(c"thickness", 6.);
        wall.set_point(c"a", a);
        wall.set_point(c"b", b);
    }
    let mut source = json::Owned::from_bytes(
        br#"{"scope":{"kind":"selection","refs":[
        {"type":"room","levelId":"L","id":"one","at":{"x":50,"y":40}},
        {"type":"room","levelId":"L","id":"two","at":{"x":80,"y":40}},
        {"type":"room","levelId":"L","id":"outside","at":{"x":400,"y":40}},
        {"type":"room","levelId":"G","id":"other","at":{"x":50,"y":40}},
        {"type":"wall","levelId":"L","id":"w","at":{"x":50,"y":40}}]}}"#,
    )
    .unwrap();
    let old = plan.view().stamp(0);
    let before = source.view().stamp(0);
    let result = ListRooms::resolve(plan.view(), source.view()).unwrap();
    assert_eq!(result.tags.view().count(), 1);
    let ids: Vec<_> = result
        .scope
        .view()
        .field(c"refs")
        .children()
        .map(PlanRef::id)
        .collect();
    assert_eq!(ids, [c"one", c"one", c"outside", c"other", c"w"]);
    assert_eq!(
        (plan.view().stamp(0), source.view().stamp(0)),
        (old, before)
    );
    plan.edit().replace(c"roomTags", result.tags);
    let room = json::Owned::from_bytes(
        br#"{"scope":{"kind":"room","roomId":"old","levelId":"L","at":{"x":30,"y":50}}}"#,
    )
    .unwrap();
    let result = ListRooms::resolve(plan.view(), room.view()).unwrap();
    assert!(result.scope.view().is(c"roomId", c"one"));
    assert_eq!(result.tags.view().count(), 1);
    source.edit().set_text(c"kind", c"report");
    assert!(ListRooms::resolve(plan.view(), source.view()).is_none());
}

fn estimate_rows(out: &mut impl std::io::Write, report: PlanRef<'_>) -> std::io::Result<()> {
    let columns = [
        c"category",
        c"code",
        c"description",
        c"supplier",
        c"unit",
        c"qty",
        c"extra",
        c"unitCost",
        c"markup",
        c"labor",
        c"equipment",
        c"material",
        c"markupAmount",
        c"laborAmount",
        c"equipmentAmount",
        c"subtotal",
    ];
    out.write_all(b"\xef\xbb\xbfCategory,Code,Item,Supplier,Unit,Count,Extra,Price,Markup %,Labor,Equipment,Material total,Markup total,Labor total,Equipment total,Line total,Status\r\n")?;
    for row in report.field(c"rows").children() {
        for (index, column) in columns.iter().enumerate() {
            if index != 0 {
                out.write_all(b",")?;
            }
            match index {
                0..=4 => csv_text(out, row.text(column))?,
                5..=6 => write!(out, "{:.6}", row.num(column))?,
                _ => write!(out, "{:.2}", row.num(column))?,
            }
        }
        out.write_all(if row.flag(c"missing") {
            b",Missing price\r\n"
        } else {
            b",\r\n"
        })?;
    }
    for (caption, key) in [
        ("Subtotal", c"subtotal"),
        ("Tax on materials", c"tax"),
        ("Total (USD)", c"total"),
    ] {
        write!(out, "{caption},,,,,,,,,,,,,,,{:.2}\r\n", report.num(key))?;
    }
    Ok(())
}

/// Write the whole drawing as a spreadsheet. A report that reached a size
/// limit is incomplete, so nothing is written for it.
fn write_estimate(inputs: CostInputs<'_>, mut out: &NativeOutput) -> bool {
    let report = drawing_estimate(inputs, inputs.active, None);
    !report.view().flag(c"limited") && estimate_rows(&mut out, report.view()).is_ok() && out.ok()
}

/// Fails before writing on any thread but the editor's.
///
/// # Safety
/// Keep the open drawing and the estimate database live and unchanged.
pub(crate) unsafe fn export_estimate(out: &NativeOutput) -> bool {
    // SAFETY: the export reads the editor without dispatching messages.
    unsafe { CostInputs::active() }.is_some_and(|inputs| write_estimate(inputs, out))
}

/// Leaves the stream alone on any thread but the editor's.
///
/// # Safety
/// The caller supplies null, or an exclusively writable stream that stays
/// open for this call, and keeps the open drawing unchanged.
#[no_mangle]
pub unsafe extern "C" fn estimate_csv(f: *mut c_void) -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: the caller lends the stream and keeps the editor stable.
    unsafe { NativeOutput::with(f, |out| export_estimate(out)) }.unwrap_or(false)
}

#[cfg(test)]
mod amount_tests {
    use super::*;

    #[test]
    fn estimate_exports_exact_columns_and_reports_the_last_failed_byte() {
        let data = json::Owned::from_bytes(br#"{"rows":[{"category":"@x","code":"q","qty":1.125,"extra":2,"missing":true,"unitCost":1.5}],"subtotal":3.5,"tax":0.5,"total":4}"#).unwrap();
        let mut output = Vec::new();
        estimate_rows(&mut output, data.view()).unwrap();
        let s = std::str::from_utf8(&output).unwrap();
        assert!(s.contains("\"'@x\",\"q\",\"\",\"\",\"\",1.125000,2.000000,1.50,"));
        assert!(s.contains(",Missing price\r\nSubtotal,"));
        assert!(s.ends_with("Total (USD),,,,,,,,,,,,,,,4.00\r\n"));
        let mut partial = vec![0; output.len() - 1];
        assert!(estimate_rows(&mut partial.as_mut_slice(), data.view()).is_err());
    }

    #[test]
    fn each_opening_reduces_one_finish_per_side_including_a_hidden_center() {
        let wall = json::Owned::from_bytes(br#"{"id":"w"}"#).unwrap();
        let openings = json::Owned::from_bytes(
            br#"[{"wallId":"w","offset":36,"width":12,"height":12},
                {"wallId":"w","offset":54,"width":6,"height":12,"sill":6},
                {"wallId":"w","offset":72,"width":18,"height":12},
                {"wallId":"other","offset":12,"width":18,"height":12}]"#,
        )
        .unwrap();
        let first = WallFinishSpan {
            from: 0.,
            to: 24.,
            start: 0.,
            stop: 72.,
            edge: 3,
            room: 0,
            left: true,
        };
        let spans = [
            first,
            WallFinishSpan {
                from: 48.,
                to: 72.,
                ..first
            },
            WallFinishSpan {
                from: 0.,
                to: 72.,
                left: false,
                ..first
            },
            WallFinishSpan {
                from: 72.,
                to: 96.,
                edge: 4,
                start: 72.,
                stop: 96.,
                ..first
            },
        ];
        let area = |index| paint_span_area(wall.view(), openings.view(), &spans, index, 0., 12.);
        assert_eq!(area(0), 1.0); // Hidden center at 36 uses the first span.
        assert_eq!(area(1), 0.25); // One half-height deduction and the opening at the join.
        assert_eq!(area(2), 3.25);
        assert_eq!(area(3), 2.0);
        assert_eq!(area(4), 0.0);
    }

    #[test]
    fn wall_bill_preserves_price_keys_and_implicit_wrap() {
        let plan = json::Owned::from_bytes(
            br#"{"wallTypes":[{"id":"type","main":2,"layers":[
            {"material":"SIDING-shake","thickness":1,"name":"Clad"},
            {"material":"osb","thickness":0.4375},
            {"role":"framing","stud":"2x6","thickness":5.5,"insulation":true},
            {"material":"drywall","thickness":0.5}]}],
            "walls":[{"id":"w","typeId":"type","thickness":7.4375,"height":96,
              "a":{"x":0,"y":0},"b":{"x":120,"y":0},"label":"North"}]}"#,
        )
        .unwrap();
        let p = plan.view();
        let walls = p.field(c"walls");
        let mut table = json::Owned::empty_object();
        wall_quantities(
            &mut table.edit(),
            PlanRef::empty(),
            p,
            p,
            WallSet::all(walls),
            walls.at(0),
        );
        finish_wall_counts(table.edit());
        assert_eq!(table.view().count(), 5);
        for (code, qty, rate) in [
            (c"siding-SIDING-shake", 80., 7.0),
            (c"wall-sheathing-osb-0.4375", 3., 22.),
            (c"house-wrap", 80., 0.25),
            (c"wall-insulation-2x6", 80., 1.1),
            (c"drywall-0.5", 3., 16.),
        ] {
            let row = table.view().field(code);
            assert_eq!(row.num(c"unitCost"), rate, "{code:?}");
            assert_eq!(row.num(c"qty"), qty, "{code:?}");
            assert_eq!(row.text(c"label"), c"North");
            assert_eq!(row.field(c"refs").at(0).as_text(), c"w");
        }
        // An assembly adds only what nothing counted, and a layer with its own
        // price takes the place of the usual row.
        let mut linked = plan;
        let mut edit = linked.edit();
        let mut list = edit.ensure_array(c"assemblies");
        let mut row = list.append_object();
        for (key, value) in [(c"id", c"a"), (c"kind", c"wall"), (c"mark", c"W1"), (c"typeId", c"type")] {
            row.set_text(key, value);
        }
        let mut types = edit.field(c"wallTypes");
        let mut kind = types.at(0);
        let mut layers = kind.field(c"layers");
        layers.at(3).set_text(c"id", c"board");
        layers.at(3).set_number(c"unitCost", 0.9);
        let mut film = layers.append_object();
        film.set_text(c"id", c"film");
        film.set_text(c"name", c"Vapor barrier");
        film.set_text(c"material", c"plastic");
        film.set_number(c"thickness", 0.);
        let p = linked.view();
        let walls = p.field(c"walls");
        let mut table = json::Owned::empty_object();
        wall_quantities(
            &mut table.edit(),
            PlanRef::empty(),
            p,
            p,
            WallSet::all(walls),
            walls.at(0),
        );
        finish_wall_counts(table.edit());
        let rows = table.view();
        assert_eq!(rows.count(), 6);
        assert!(rows.field(c"drywall-0.5").is_null());
        let board = rows.field(c"assembly-a-board");
        assert_eq!((board.num(c"qty"), board.num(c"unitCost")), (80., 0.9));
        assert_eq!(rows.field(c"assembly-a-film").num(c"qty"), 80.);
        assert_eq!(rows.field(c"wall-insulation-2x6").num(c"qty"), 80.);
        assert!(!code_prefix(c"brickwork", c"brick"));
        assert!(code_prefix(c"Brick:finish", c"brick"));
        assert!(code_prefix(c"Brick:finish", c"brick:"));
    }

    #[test]
    fn patio_uses_the_same_gravel_base_under_concrete_and_paving() {
        let mut owner=json::Owned::from_bytes(br#"{"levelId":"f","kind":"patio","pts":[{"x":0,"y":0},{"x":120,"y":0},{"x":120,"y":120},{"x":0,"y":120}]}"#).unwrap();
        let plan = json::Owned::from_bytes(br#"{"levels":[{"id":"f"}]}"#).unwrap();
        for (material, code, rate) in [
            (c"concrete-broom", c"concrete-patio", 150.),
            (c"flat-flagstone", c"paving-flat-flagstone", 9.5),
        ] {
            owner.edit().set_text(c"material", material);
            let layout = deck_shape(PlanRef::empty(), plan.view(), owner.view(), None, -1, false);
            let mut rows = json::Owned::empty_object();
            deck_cost(PlanRef::empty(), plan.view(), &mut rows.edit(), &layout);
            assert_eq!(rows.view().field(code).num(c"unitCost"), rate);
            assert_eq!(rows.view().field(c"gravel-base").num(c"qty"), 1.3);
            assert_eq!(rows.view().count(), 2);
        }
    }

    #[test]
    fn pier_costs_group_by_shape_and_filter_before_adding_refs() {
        let input = json::Owned::from_bytes(
            br#"{"piers":[
            {"levelId":"a","id":"first"},
            {"levelId":"b","id":"other","shape":"square"},
            {"levelId":"a","id":"pad","shape":"square"},
            {"levelId":"a","id":"last"}
        ]}"#,
        )
        .unwrap();
        let mut table = json::Owned::empty_object();
        pier_costs(input.view(), Some(c"a"), &mut table.edit());
        std::mem::drop(input);
        let round = table.view().at(0);
        assert_eq!(round.text(c"code"), c"pier-round");
        assert_eq!(round.num(c"qty"), 2.);
        assert_eq!(round.field(c"refs").at(1).as_text(), c"last");
        assert_eq!(round.text(c"notes"), c"0.2 cy of concrete");
        let pad = table.view().at(1);
        assert_eq!(pad.text(c"code"), c"pier-square");
        assert_eq!(pad.num(c"qty"), 1.);
        assert_eq!(pad.field(c"refs").at(0).as_text(), c"pad");
        assert_eq!(pad.text(c"notes"), c"0.1 cy of concrete");
    }

    #[test]
    fn foundation_counts_round_only_after_combining_runs() {
        let mut table = json::Owned::empty_object();
        let mut rows = table.edit();
        for _ in 0..2 {
            concrete_run(
                &mut rows,
                PlanRef::empty(),
                c"concrete-wall",
                c"wall",
                25.,
                2000.,
                175.,
            );
            reinforcement(&mut rows, PlanRef::empty(), 25.);
        }
        finish_foundation_counts(&mut rows);
        let wall = rows.view().field(c"concrete-wall");
        assert_eq!(wall.num(c"qty"), 0.1);
        assert_eq!(wall.text(c"notes"), c"5 lf of wall");
        assert!(wall.field(c"span").is_null());
        assert_eq!(rows.view().field(c"rebar-4").num(c"qty"), 5.);
    }

    #[test]
    fn estimate_rows_ignore_invalid_quantities_and_limit_references() {
        let mut table = json::Owned::empty_object();
        let mut rows = table.edit();
        for q in [f64::NAN, f64::INFINITY, -1., 0., 1e-9] {
            assert!(add_quantity(&mut rows, c"c", c"k", c"n", c"sf", q).is_none());
        }
        let mut line = add_quantity(&mut rows, c"c", c"k", c"n", c"sf", 1.).unwrap();
        let mut w = json::Owned::empty_object();
        for i in 0..300 {
            w.edit()
                .set_text(c"id", &std::ffi::CString::new(format!("w{i}")).unwrap());
            reference_item(&mut line, w.view());
            reference_item(&mut line, w.view());
        }
        assert_eq!(line.view().field(c"refs").count(), 256);
        assert_eq!(line.view().field(c"refs").at(255).as_text(), c"w255");
        let updated = add_quantity(&mut rows, c"c", c"k", c"n2", c"sf", 2.).unwrap();
        assert_eq!(updated.view().num(c"qty"), 3.);
        assert_eq!(updated.view().text(c"description"), c"n");
    }

    #[test]
    fn tax_applies_only_to_material_including_extra_quantity() {
        let input = br#"{"rows":[{"qty":4,"extra":1,"unitCost":10,"markup":10,"labor":6,"equipment":2},{"missing":true}]}"#;
        // SAFETY: the test owns the tree and releases it after the last view.
        unsafe {
            let p = parse(input.as_ptr().cast_mut().cast(), input.len());
            assert!(!p.is_null());
            let mut report = PlanEdit::from_raw(p);
            price_row(&mut report.field(c"rows").at(0));
            summarize(&mut report, 6.);
            let r = report.view();
            assert_eq!(r.num(c"subtotal"), 95.);
            assert_eq!(r.num(c"tax"), 3.);
            assert_eq!(r.num(c"total"), 98.);
            assert_eq!(r.num(c"missing"), 1.);
            drop(p);
        }
    }
}

#[cfg(test)]
mod order_tests {
    use super::*;

    #[test]
    fn framing_prices_preserve_stock_boundaries_and_truss_codes() {
        assert_eq!(stock_length(192.01, 8, 20), (16, 1.));
        assert_eq!(stock_length(192.02, 8, 20), (18, 1.));
        assert_eq!(stock_length(240.02, 8, 20), (10, 2.));
        assert_eq!(stock_length(240.04, 8, 20), (12, 2.));
        assert_eq!(board_rate(4, 144.), 9.2);
        assert_eq!(board_rate(0, 120.), 34.);
        assert_eq!(truss_code(c"TR  # 1-2").as_c_str(), c"truss-tr-1-2");
        assert_eq!(truss_code(c"-??").as_c_str(), c"truss-");
        assert_eq!(
            truss_code(&CString::new("X".repeat(400)).unwrap())
                .to_bytes()
                .len(),
            127
        );
    }

    fn tree(input: &str) -> json::Owned {
        json::Owned::from_bytes(input.as_bytes()).unwrap()
    }

    #[test]
    fn price_words_observe_boundaries_plural_suffixes_and_unit_filters() {
        assert!(price_word(c"2x4 stud nails", c"Stud nail"));
        assert!(!price_word(c"nailS", c"nail"));
        assert!(!price_word(c"handrail", c"rail"));
        assert!(!price_word(c"railings", c"rail"));
        assert!(!price_word(c"123...", c"12"));
        assert!(!price_word(c"r", c"rail"));
        let book = tree(
            r#"[{"code":"roof","unit":"ea"},{"code":"other","unit":"lf","keywords":["metal"]},
            {"code":"best","unit":"lf","keywords":["metal","nail"]},{"code":"roof","unit":"lf"}]"#,
        );
        let lookup =
            |key| lookup_price(book.view(), key, Some((c"lf", c"Metal nails"))).text(c"code");
        assert_eq!(lookup(c"roof-1"), c"roof");
        assert_eq!(lookup(c"roofing"), c"best");
    }

    #[test]
    fn older_price_keys_override_prefix_rates_and_keep_exact_extra() {
        let drawing = tree(
            r#"{"costs":{"joist":{"unitCost":2},"old":{"unitCost":4,"extra":2.5,"descriptionEdit":"Beam"}}}"#,
        );
        let prefs =
            tree(r#"{"estimatingMasterList":{"old":{"unitCost":12,"supplier":"Mill","labor":1}}}"#);
        let mut row = tree(
            r#"{"category":"Framing","code":"joist/24","legacyCode":"missing","olderCode":"old","unit":"ea","qty":3.7}"#,
        );
        PriceBooks::new(drawing.view(), PlanRef::empty(), prefs.view(), false).price(row.edit());
        let price = row.view();
        assert!(price.is(c"source", c"Plan") && price.is(c"category", c"Subfloor"));
        assert!(price.is(c"description", c"Beam") && price.is(c"supplier", c"Mill"));
        assert_eq!(price.num(c"qty"), 4.);
        assert_eq!(price.num(c"extra"), 3.);
        assert_eq!(price.num(c"subtotal"), 35.);
        assert_eq!(mapped_category(c"Framing", c"joist-pt/24"), c"Framing");
    }

    #[test]
    fn lines_by_others_have_no_item_price_until_they_get_their_own() {
        let price = |plan: &str, row: &str| {
            let (plan, mut row) = (tree(plan), tree(row));
            let library = tree(r#"{"prices":[{"code":"lamp","unit":"ea","unitCost":50,"labor":20}]}"#);
            let prefs = tree(r#"{"estimatingMasterList":{"lamp":{"unitCost":60,"labor":9}}}"#);
            PriceBooks::new(plan.view(), library.view(), prefs.view(), false).price(row.edit());
            row
        };
        const LAMP: &str = r#"{"code":"lamp","unit":"ea","qty":2}"#;
        let row = price(r#"{"costs":{"lamp":{"notPriced":true,"labor":5}}}"#, LAMP);
        assert!(row.view().is(c"source", BY_OTHERS) && !row.view().has(c"missing"));
        // Work entered for this plan still counts.
        assert_eq!(row.view().num(c"subtotal"), 10.);
        let row = price(r#"{"costs":{"lamp":{"notPriced":true,"unitCost":7}}}"#, LAMP);
        assert!(row.view().is(c"source", c"Plan"));
        assert_eq!(row.view().num(c"unitCost"), 7.);
        let rows = r#"{"materialsListRows":[{"qty":2,"notPriced":true},{"qty":2}]}"#;
        let row = price(rows, r#"{"manualIndex":0,"qty":2,"notPriced":true}"#);
        assert!(row.view().is(c"source", BY_OTHERS) && !row.view().has(c"missing"));
        assert!(price(rows, r#"{"manualIndex":1,"qty":2}"#).view().flag(c"missing"));
    }

    #[test]
    fn cost_subset_keeps_hosted_openings_without_borrowing_source_rows() {
        let source = tree(
            r#"{"walls":[{"id":"a"},{"id":"b"}],"openings":[{"id":"win","wallId":"a"},{"id":"door","wallId":"b"}],
            "roomTags":[{"id":"other"}],"textures":[{"id":"large"}],"materialsLists":[{}],"layout":{},
            "terrain":{"elevation":8},"settings":{"scale":2}}"#,
        );
        let scope = tree(r#"{"kind":"selection","refs":[{"id":"a","type":"wall"}]}"#);
        let mut work = takeoff_subset(source.view(), scope.view());
        assert_eq!(work.view().field(c"walls").count(), 1);
        assert_eq!(work.view().field(c"openings").count(), 1);
        assert_eq!(work.view().field(c"openings").at(0).id(), c"win");
        assert_eq!(work.view().field(c"roomTags").count(), 0);
        for key in [c"textures", c"layout", c"terrain", c"materialsLists"] {
            assert!(!work.view().has(key));
        }
        work.edit().field(c"settings").set_number(c"scale", 5.);
        work.edit().field(c"walls").remove(0);
        assert_eq!(source.view().field(c"walls").count(), 2);
        assert_eq!(source.view().field(c"settings").num(c"scale"), 2.);
    }

    #[test]
    fn cost_positions_check_both_coordinates_and_skip_empty_outlines() {
        let object =
            tree(r#"{"at":{"x":1},"points":[{"x":7}],"poly":[{"x":1,"y":2},null,{"x":3,"y":6}]}"#);
        let center = cost_position(object.view()).unwrap();
        assert_eq!((center.x, center.y), (2., 4.));
        assert!(cost_position(PlanRef::empty()).is_none());
        let line = tree(r#"{"a":{"x":2,"y":6},"b":{"x":4,"y":4}}"#);
        let center = cost_position(line.view()).unwrap();
        assert_eq!((center.x, center.y), (3., 5.));
    }

    #[test]
    fn report_copy_preserves_the_saved_index_and_caps_valid_rows() {
        let plan = tree(r#"{"estimateSettings":{"taxRate":5}}"#);
        let mut source = tree(r#"{"rows":[false,{"item":"Saved","qty":2,"unitCost":10},null]}"#);
        for _ in 0..REPORT_LIMIT {
            source.edit().field(c"rows").append_object();
        }
        let report = report_copy(plan.view(), source.view()).unwrap();
        let rows = report.view().field(c"rows");
        assert!(report.view().flag(c"limited"));
        assert_eq!(rows.count(), REPORT_LIMIT);
        assert_eq!(rows.at(0).num(c"reportIndex"), 1.);
        assert_eq!(
            rows.at(REPORT_LIMIT - 1).num(c"reportIndex"),
            f64::from(REPORT_LIMIT + 1)
        );
        assert!(rows.at(0).is(c"description", c"Saved"));
        assert!(!source.view().field(c"rows").at(1).has(c"description"));
        assert_eq!(report.view().num(c"total"), 21.);
    }

    #[test]
    fn floor_orders_skip_adjacent_deletions_and_split_only_the_requested_rooms() {
        let plan = tree(r#"{"levels":[{"id":"A"},{"id":"B"}],"costs":{"wood":{"label":"fixed"}}}"#);
        let mut rows = tree(
            r#"{"a":{"levelId":"A","manualIndex":0},"b":{"levelId":"A","manualIndex":1},
        "wood":{"code":"wood","qty":10,"extra":5,"unitCost":2,"label":"fixed"},"z":{"levelId":"B","manualIndex":2}}"#,
        );
        let mut orders = ListOrders {
            floors: Some(tree(
                r#"{"wood":[{"levelId":"A","qty":4},{"levelId":"B","qty":6}]}"#,
            )),
            detail: Some(tree(
                r#"{"wood":[{"levelId":"B","roomId":"west","label":"one","qty":4},
            {"levelId":"A","roomId":"east","qty":4},{"levelId":"B","roomId":"loft","label":"two","qty":2}]}"#,
            )),
            split: Some(json::Owned::empty_array()),
            limited: false,
        };
        orders
            .distribute(plan.view(), rows.edit(), Some(c"B"))
            .unwrap();
        assert_eq!(rows.view().count(), 2);
        assert!(!orders.limited);
        let result = orders.split.unwrap();
        let split = result.view();
        assert_eq!(split.count(), 3);
        assert_eq!(numbers(split, c"qty"), [4., 2., 0.]);
        assert_eq!(numbers(split, c"extra"), [2., 1., 0.]);
        assert!(split.at(0).is(c"label", c"fixed"));
        assert!(split.at(1).is(c"roomId", c"loft"));
        assert_eq!(split.at(1).num(c"subtotal"), 6.);
        assert_eq!(split.at(2).num(c"manualIndex"), 2.);
    }

    fn numbers(list: PlanRef<'_>, key: &CStr) -> Vec<f64> {
        list.children().map(|part| part.num(key)).collect()
    }

    #[test]
    fn text_orders_like_the_c_locale() {
        assert_eq!(caseless_order(c"Framing", c"FRAMING"), Ordering::Equal);
        assert_eq!(caseless_order(c"Deck", c"Decks"), Ordering::Less);
        assert_eq!(caseless_order(c"b", c"A"), Ordering::Greater);
        // Letters fold down, so they follow an underscore whatever their case.
        assert_eq!(caseless_order(c"Z", c"_"), Ordering::Greater);
        assert_eq!(caseless_order(c"\xe9", c"z"), Ordering::Greater);
        assert_eq!(caseless_order(c"", c""), Ordering::Equal);
    }

    #[test]
    fn categories_fall_back_to_the_last_entry() {
        assert_eq!(category_index(c"subfloor"), 0);
        assert_eq!(category_index(c"GENERAL"), CATEGORIES.len() - 1);
        assert_eq!(category_index(c"Pool"), CATEGORIES.len() - 1);
        // SAFETY: the lookup only reads the constant table.
        unsafe {
            assert_eq!(CStr::from_ptr(cost_category(1)), c"Framing");
            assert!(cost_category(-1).is_null());
            assert!(cost_category(CATEGORIES.len() as i32).is_null());
        }
    }

    #[test]
    fn keyed_rows_sort_by_category_then_description() {
        let mut rows = tree(
            r#"{"d":{"category":"Pool","description":"Pump"},
                "c":{"category":"general","description":"Zinc"},
                "b":{"category":"Roofing","description":"shingle"},
                "a":{"category":"Roofing","description":"Felt"},
                "e":{"category":"Framing","description":"Stud"}}"#,
        );
        rows.edit().sort_rows(category_order);
        let order: Vec<&CStr> = rows.view().children().filter_map(PlanRef::key).collect();
        assert_eq!(order, [c"e", c"a", c"b", c"c", c"d"]);
        // Fields are still found by name after the lines move.
        assert_eq!(rows.view().field(c"d").text(c"description"), c"Pump");
        PlanEdit::missing().sort_rows(category_order);
    }

    #[test]
    fn equal_remainders_keep_level_order() {
        let fraction = |fraction, order| OrderFraction { fraction, order };
        assert_eq!(
            order_fraction(&fraction(0.5, 0), &fraction(0.25, 1)),
            Ordering::Less
        );
        assert_eq!(
            order_fraction(&fraction(0.5, 2), &fraction(0.5, 1)),
            Ordering::Greater
        );
        assert_eq!(
            order_fraction(&fraction(f64::NAN, 0), &fraction(0.5, 1)),
            Ordering::Greater
        );
    }

    #[test]
    fn whole_pieces_go_to_the_largest_remainders() {
        let line = tree(r#"{"qty":10,"extra":1,"unit":"ea"}"#);
        let mut parts = tree(r#"[{"qty":2.5},{"qty":2.5},{"qty":5}]"#);
        share_order(&mut parts.edit(), line.view());
        assert_eq!(numbers(parts.view(), c"qty"), [3., 2., 5.]);
        assert_eq!(numbers(parts.view(), c"extra"), [0., 0., 1.]);
    }

    #[test]
    fn measured_shares_give_the_remainder_to_the_last_level() {
        let line = tree(r#"{"qty":8,"extra":2,"unit":"sf"}"#);
        let mut parts = tree(r#"[{"qty":1},{"qty":3}]"#);
        share_order(&mut parts.edit(), line.view());
        assert_eq!(numbers(parts.view(), c"qty"), [1., 7.]);
        assert_eq!(numbers(parts.view(), c"extra"), [0.25, 1.75]);
        let mut none = tree("[]");
        share_order(&mut none.edit(), line.view());
        assert_eq!(none.view().count(), 0);
    }
}

#[cfg(test)]
mod takeoff_tests {
    use super::*;

    extern "C" {
        fn tmpfile() -> *mut c_void;
        fn fread(p: *mut c_void, size: usize, count: usize, file: *mut c_void) -> usize;
        fn fclose(file: *mut c_void) -> i32;
    }

    fn tree(input: &str) -> json::Owned {
        json::Owned::from_bytes(input.as_bytes()).unwrap()
    }

    fn lookup<'a>(plan: PlanRef<'a>, library: PlanRef<'a>) -> SurfaceLookup<'a> {
        SurfaceLookup {
            plan,
            library,
            loaded: library,
        }
    }

    fn codes(rows: PlanRef<'_>) -> Vec<&CStr> {
        rows.children().filter_map(PlanRef::key).collect()
    }

    #[test]
    fn null_labels_and_tables_leave_native_callers_unharmed() {
        let mut table = json::Owned::empty_object();
        let code = c"nail".as_ptr().cast_mut();
        let none = null_mut();
        // SAFETY: each label is null or static text. The test owns both trees
        // and takes no other borrow of them during a call.
        unsafe {
            let rows = table.as_mut_ptr();
            assert!(quantity(null_mut(), none, code, none, none, 1.).is_null());
            assert!(quantity(rows, none, none, none, none, 1.).is_null());
            assert!(quantity(rows, none, code, none, none, f64::NAN).is_null());
            let line = quantity(rows, none, code, none, none, 1.5);
            assert_eq!(quantity(rows, none, code, none, none, 2.), line);

            cost_ref(null_mut(), null_mut());
            cost_ref(line, null_mut());
            cost_ref(line, line);
            line_amounts(null_mut());
            line_amounts(line);
            list_summary(null_mut(), 5.);
            cabinet_takeoff(null_mut(), null_mut(), none);
            cabinet_takeoff(null_mut(), rows, none);
            assert!(!selected_room_walls(null_mut(), null_mut(), 0));
            assert!(!selected_room_walls(null_mut(), null_mut(), -1));
            assert!(!estimate_csv(null_mut()));
        }
        let line = table.view().field(c"nail");
        assert_eq!(table.view().count(), 1);
        assert_eq!(line.num(c"qty"), 3.5);
        assert_eq!(line.text(c"category"), c"");
        assert!(!line.has(c"refs"));
        assert!(line.has(c"subtotal"));
    }

    #[test]
    fn empty_drawings_give_owned_empty_reports() {
        // SAFETY: this test thread owns a separate editor. Every report comes
        // from a native allocation that is taken back exactly once.
        let reports = unsafe {
            [
                estimate(null_mut(), null_mut()),
                estimate(null_mut(), c"missing".as_ptr().cast_mut()),
                catalog_estimate(null_mut()),
                materials_list(null_mut(), null_mut(), false),
                materials_list(null_mut(), null_mut(), true),
            ]
            .map(|report| json::Owned::take_root(report).expect("a report"))
        };
        for report in &reports {
            assert!(!report.view().field(c"rows").is_null());
            assert_eq!(report.view().num(c"missing"), 0.);
            assert_eq!(report.view().num(c"total"), 0.);
            assert!(!report.view().flag(c"limited"));
        }
        let list = tree(r#"{"kind":"report","rows":[{"item":"Saved","qty":2,"unitCost":3}]}"#);
        // SAFETY: as above, and the saved list outlives the call.
        let copy = unsafe { estimate_list(PlanRef::empty(), list.view(), true) }.unwrap();
        assert_eq!(copy.view().num(c"total"), 6.);
    }

    #[test]
    fn the_spreadsheet_export_ends_with_a_total_for_an_empty_drawing() {
        // SAFETY: the stream is open and used by this test alone until it is
        // closed. This thread owns a separate, empty editor.
        let text = unsafe {
            let file = tmpfile();
            assert!(!file.is_null());
            assert!(estimate_csv(file));
            let mut bytes = vec![0; ftell(file) as usize];
            assert_eq!(fseek(file, 0, 0), 0);
            let n = fread(bytes.as_mut_ptr().cast(), 1, bytes.len(), file);
            assert_eq!(n, bytes.len());
            fclose(file);
            String::from_utf8(bytes).unwrap()
        };
        assert!(text.starts_with("\u{feff}Category,Code,Item,"));
        assert!(text.ends_with("\r\nTotal (USD),,,,,,,,,,,,,,,0.00\r\n"));
    }

    #[test]
    fn spreadsheet_cells_escape_quotes_and_keep_every_status_column() {
        let report = tree(
            r#"{"rows":[{"category":"=1+1","code":"a\"b","description":"2x4, 8'","qty":-0.5},
            {"category":"Trim","missing":true}],"subtotal":1234567.891}"#,
        );
        let mut out = Vec::new();
        estimate_rows(&mut out, report.view()).unwrap();
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<_> = text.split("\r\n").collect();
        assert_eq!(lines.len(), 7);
        assert!(lines[1].starts_with(r#""'=1+1","a""b","2x4, 8'","","",-0.500000,0.000000,"#));
        assert!(lines[1].ends_with(",0.00,"));
        assert!(lines[2].ends_with(",0.00,Missing price"));
        assert_eq!(lines[3], "Subtotal,,,,,,,,,,,,,,,1234567.89");
        // Only the two quoted commas add to the sixteen separators.
        assert_eq!(lines[1].matches(',').count(), 17);
        assert_eq!(lines[2].matches(',').count(), 16);
    }

    #[test]
    fn price_keys_fold_punctuation_and_stop_at_their_capacity() {
        assert_eq!(
            cost_code(c"Duct|Supply|12x8", 320).as_c_str(),
            c"duct-supply-12x8"
        );
        assert_eq!(cost_code(c"--A  b--", 64).as_c_str(), c"-a-b-");
        assert_eq!(cost_code(c"", 64).as_c_str(), c"");
        // Each byte of a longer character is punctuation, so one dash remains.
        assert_eq!(cost_code(c"90\u{b0} Elbow", 64).as_c_str(), c"90-elbow");
        assert_eq!(cost_code(c"abcdef", 4).as_c_str(), c"abc");
        assert_eq!(cost_code(c"abcdef", 1).as_c_str(), c"");
        assert_eq!(formatted_label("abcdef".to_owned(), 4).as_c_str(), c"abc");
        assert_eq!(formatted_label("abc".to_owned(), 4).as_c_str(), c"abc");
        let label = lower_label(c"Wrought \u{c9} IRON".to_owned());
        assert_eq!(label.as_c_str(), c"wrought \u{c9} iron");
    }

    #[test]
    fn equipment_names_list_only_the_ratings_missing_from_the_title() {
        let extra = |title, ratings| unnamed_ratings(title, ratings);
        assert_eq!(extra(c"Heater, 50 GAL", c"50 gal, Gas").as_c_str(), c"Gas");
        assert_eq!(extra(c"Heater", c"50 gal, Gas").as_c_str(), c"50 gal, Gas");
        assert_eq!(extra(c"Heater", c"").as_c_str(), c"");
        assert_eq!(extra(c"", c"Gas").as_c_str(), c"Gas");
        // A rating that does not fit is skipped, and a shorter one can follow.
        let long = CString::new(format!("{}, Gas", "9".repeat(382))).unwrap();
        assert_eq!(extra(c"Heater", &long).as_c_str(), c"Gas");

        let item = tree(
            r#"{"id":"wh-50","name":"Water heater, 50 gal","category":"Mechanical/Plumbing",
            "mep":{"cost":900},"defaultProps":{"gallons":50,"fuel":"gas","btu":40000}}"#,
        );
        let object = tree(r#"{"id":"o1","props":{"btu":36000}}"#);
        let mut table = json::Owned::empty_object();
        let mut rows = table.edit();
        equipment_cost(&mut rows, object.view(), item.view());
        equipment_cost(&mut rows, PlanRef::empty(), PlanRef::empty());
        assert_eq!(table.view().count(), 1);
        let line = table.view().at(0);
        assert_eq!(line.text(c"code"), c"wh-50-50-gal-gas-36-000-btu-h");
        assert_eq!(
            line.text(c"description"),
            c"Water heater, 50 gal (Gas, 36,000 BTU/h)"
        );
        assert_eq!(line.text(c"category"), c"Plumbing");
        assert_eq!(line.text(c"legacyCode"), c"equipment-wh-50");
        assert_eq!(line.num(c"unitCost"), 900.);
    }

    #[test]
    fn landscape_notes_replace_the_gathered_totals() {
        let library = tree(r#"{"site":{"paved":{"patio":{"label":"Patio"}}}}"#);
        let plan = tree(r#"{"settings":{"units":"in"}}"#);
        let describe = |input: &str| {
            let mut row = tree(input);
            landscape_description(library.view(), plan.view(), row.edit());
            row
        };
        let mulch = describe(r#"{"code":"mulch-beds","areas":1,"area":28800,"qty":2.344}"#);
        assert_eq!(
            mulch.view().text(c"notes"),
            c"1 area, 200 sf, includes 10% settlement"
        );
        assert_eq!(mulch.view().num(c"qty"), 2.34);
        assert!(!mulch.view().has(c"areas") && !mulch.view().has(c"area"));
        let sod = describe(r#"{"code":"sod-region","areas":2}"#);
        assert_eq!(sod.view().text(c"notes"), c"2 areas");
        let gravel = describe(
            r#"{"code":"paving-gravel","areas":2,"surface":"gravel","volume":46656,
            "kinds":{"patio":true,"Path":true},"unitCost":2.5}"#,
        );
        assert_eq!(
            gravel.view().text(c"notes"),
            c"2 areas, patio, path, about 1.10 cu yd"
        );
        assert_eq!(gravel.view().num(c"labor"), 0.);
        assert!(!gravel.view().has(c"kinds") && !gravel.view().has(c"surface"));
        let wall = describe(r#"{"code":"retaining-wall","run":125}"#);
        assert_eq!(wall.view().text(c"notes"), c"10.42 lf");
        assert!(!wall.view().has(c"run") && !wall.view().has(c"labor"));
        let fence = describe(r#"{"style":"cedar","posts":5,"height":71.6,"qty":32}"#);
        assert_eq!(fence.view().text(c"notes"), c"5 posts included");
        assert_eq!(
            fence.view().text(c"description"),
            c"Fence, cedar, 72\" high (installed)"
        );
        assert!(!fence.view().has(c"style") && !fence.view().has(c"height"));
    }

    const YARD: &str = r#"{"levels":[{"id":"L"}],
        "paved":[
        {"id":"walk","kind":"walk","material":"flagstone","pts":[{"x":0,"y":0},{"x":120,"y":0},{"x":120,"y":120},{"x":0,"y":120}]},
        {"id":"pond","kind":"pond","material":"water","pts":[{"x":0,"y":0},{"x":24,"y":0},{"x":24,"y":24},{"x":0,"y":24}]},
        {"id":"drive","kind":"drive","shape":"line","width":120,"curb":true,"material":"asphalt","pts":[{"x":0,"y":0},{"x":240,"y":0}]}],
        "fences":[{"id":"f","style":"picket","height":48,"pts":[{"x":0,"y":0},{"x":192,"y":0}],
        "gates":[{"id":"g","offset":96,"width":36}]}]}"#;

    #[test]
    fn paving_is_priced_by_surface_and_only_for_the_selected_areas() {
        let plan = tree(YARD);
        let library = tree(
            r#"{"site":{"materials":[{"id":"flagstone","label":"Flagstone"}],"styles":{"picket":{"label":"Picket WOOD"}}}}"#,
        );
        let find = lookup(plan.view(), library.view());
        let mut table = json::Owned::empty_object();
        let covered = paving_costs(&mut table.edit(), find, PlanRef::empty(), true);
        assert_eq!(covered, 14400. + 576. + 28800.);
        let rows = table.view();
        assert_eq!(
            codes(rows),
            [
                c"paving-flagstone",
                c"pond-lined",
                c"paving-asphalt",
                c"curb-6"
            ]
        );
        let walk = rows.at(0);
        assert_eq!(walk.text(c"description"), c"Flagstone paving (installed)");
        assert_eq!((walk.num(c"qty"), walk.num(c"unitCost")), (100., 24.));
        assert_eq!(rows.at(1).num(c"qty"), 4.);
        // A material without a catalog entry keeps its own name.
        assert_eq!(
            rows.at(2).text(c"description"),
            c"asphalt paving (installed)"
        );
        assert_eq!(rows.at(3).num(c"qty"), 40.);

        let scope = tree(r#"{"kind":"selection","refs":[{"id":"pond","type":"paved"}]}"#);
        let mut some = json::Owned::empty_object();
        let covered = paving_costs(&mut some.edit(), find, scope.view(), false);
        assert_eq!(covered, 0.);
        assert_eq!(codes(some.view()), [c"pond-lined"]);
    }

    #[test]
    fn fences_count_posts_and_gates_under_a_lower_case_style() {
        let plan = tree(YARD);
        let library = tree(r#"{"site":{"styles":{"picket":{"label":"Picket WOOD"}}}}"#);
        let find = lookup(plan.view(), library.view());
        let mut table = json::Owned::empty_object();
        fence_costs(&mut table.edit(), find, PlanRef::empty());
        assert_eq!(codes(table.view()), [c"fence-picket", c"fence-gate-picket"]);
        let fence = table.view().at(0);
        assert_eq!((fence.num(c"qty"), fence.num(c"unitCost")), (16., 30.));
        assert_eq!(fence.num(c"height"), 48.);
        assert!(fence.num(c"posts") >= 3.);
        assert_eq!(fence.text(c"style"), c"picket wood");
        let gate = table.view().at(1);
        assert_eq!(gate.text(c"description"), c"Gate (picket wood, installed)");
        assert_eq!((gate.num(c"qty"), gate.num(c"unitCost")), (1., 350.));
        let scope = tree(r#"{"kind":"selection","refs":[{"id":"walk"}]}"#);
        let mut none = json::Owned::empty_object();
        fence_costs(&mut none.edit(), find, scope.view());
        assert_eq!(none.view().count(), 0);
    }

    #[test]
    fn unselected_retaining_walls_add_nothing_without_the_terrain() {
        let plan = tree(
            r#"{"levels":[{"id":"L"}],"terrainWalls":[
            {"id":"c","kind":"curb","pts":[{"x":0,"y":0},{"x":60,"y":0}]},
            {"id":"r","kind":"retaining","height":24,"pts":[{"x":0,"y":0},{"x":60,"y":0}]}]}"#,
        );
        let scope = tree(r#"{"kind":"selection","refs":[{"id":"c"}]}"#);
        let mut table = json::Owned::empty_object();
        let survey = || panic!("the survey is only for a graded site");
        terrain_wall_costs(&mut table.edit(), plan.view(), scope.view(), false, survey);
        assert_eq!(codes(table.view()), [c"curb-landscape"]);
        assert_eq!(table.view().at(0).num(c"qty"), 5.);

        // On a level site the graded face equals the level face.
        let mut level = json::Owned::empty_object();
        terrain_wall_costs(&mut level.edit(), plan.view(), scope.view(), true, || None);
        assert_eq!(codes(level.view()), [c"curb-landscape"]);
        let wall = plan.view().field(c"terrainWalls").at(1);
        assert!(wall_face(None, wall, 0.) > 0.);
    }

    #[test]
    fn roof_openings_skip_holes_and_other_floors() {
        let plan = tree(
            r#"{"skylights":[{"levelId":"a"},{"levelId":"a","hole":true},{"levelId":"b","shaft":true}],
            "dormers":[{"levelId":"a"},{"levelId":"a"}]}"#,
        );
        let count = |level, code: &CStr| {
            let mut table = json::Owned::empty_object();
            roof_openings(plan.view(), &mut table.edit(), level);
            table.view().field(code).num(c"qty")
        };
        assert_eq!(count(None, c"skylight-ea"), 2.);
        assert_eq!(count(Some(c"a"), c"skylight-ea"), 1.);
        assert_eq!(count(Some(c"a"), c"skylight-shaft-ea"), 0.);
        assert_eq!(count(Some(c"b"), c"skylight-shaft-ea"), 1.);
        assert_eq!(count(Some(c"b"), c"dormer-ea"), 0.);
        assert_eq!(count(None, c"dormer-ea"), 2.);
    }

    #[test]
    fn roofs_without_planes_order_no_supplies() {
        let plan = tree(r#"{"levels":[{"id":"L"}]}"#);
        let mut table = json::Owned::empty_object();
        roof_supplies(PlanRef::empty(), plan.view(), &mut table.edit(), None);
        assert_eq!(table.view().count(), 0);
    }

    #[test]
    fn pipes_and_ducts_keep_their_older_price_keys() {
        let library = tree(
            r#"{"mep":{"kinds":{
            "supply":{"id":"supply","family":"duct","label":"Supply","title":"Supply AIR","defaultMaterial":"steel"},
            "cold":{"id":"cold","family":"pipe","label":"Cold water","defaultMaterial":"pex"}},
            "materials":[{"id":"steel","label":"Steel","kinds":["supply"],"costPerFt":7},
            {"id":"pex","label":"PEX","kinds":["cold"],"costPerFt":0.6}]}}"#,
        );
        let plan = tree(
            r#"{"levels":[{"id":"L","height":96}],"mepRuns":[
            {"id":"d","kind":"supply","levelId":"L","shape":"rect","size":6,"ductWidth":12,"ductHeight":9,
              "pts":[{"x":0,"y":0},{"x":120,"y":0},{"x":120,"y":60}]},
            {"id":"p","kind":"cold","levelId":"L","size":0.5,"pts":[{"x":0,"y":0},{"x":90,"y":0}]},
            {"id":"zero","kind":"cold","levelId":"L","size":0,"pts":[{"x":0,"y":0},{"x":90,"y":0}]},
            {"id":"odd","kind":"steam","levelId":"L","size":1,"pts":[{"x":0,"y":0},{"x":90,"y":0}]}]}"#,
        );
        let runs = plan.view().field(c"mepRuns");
        let mut table = json::Owned::empty_object();
        for (i, tees) in [(0, 2), (1, 1), (2, 5), (3, 5)] {
            run_cost(
                library.view(),
                plan.view(),
                &mut table.edit(),
                runs.at(i),
                tees,
            );
        }
        let rows = table.view();
        assert_eq!(
            codes(rows),
            [
                c"duct-supply-12x9",
                c"duct-supply-12x9-elbow",
                c"duct-tee-12x9",
                c"pipe-cold-pex-0.5",
                c"tee-pex-0.5"
            ]
        );
        let duct = rows.at(0);
        assert_eq!(duct.text(c"category"), c"HVAC");
        assert_eq!(duct.text(c"description"), c"12x9 supply air (Steel)");
        assert_eq!(duct.text(c"legacyCode"), c"duct-supply-steel-12x9");
        assert_eq!(duct.text(c"olderCode"), c"duct-supply-6");
        assert_eq!((duct.num(c"qty"), duct.num(c"unitCost")), (15., 10.5));
        let elbow = rows.at(1);
        assert_eq!(elbow.text(c"legacyCode"), c"elbow-steel-12x9");
        assert_eq!((elbow.num(c"qty"), elbow.num(c"unitCost")), (1., 33.));
        assert_eq!(
            (rows.at(2).num(c"qty"), rows.at(2).num(c"unitCost")),
            (2., 14.)
        );
        let pipe = rows.at(3);
        assert_eq!(pipe.text(c"category"), c"Plumbing");
        assert_eq!(pipe.text(c"description"), c"1/2\" PEX pipe - Cold water");
        assert_eq!(pipe.text(c"legacyCode"), c"pipe-cold-0.5");
        assert_eq!((pipe.num(c"qty"), pipe.num(c"unitCost")), (7.5, 0.6));
        // A tee is keyed the same way in old drawings, so it has no alias.
        assert!(!rows.at(4).has(c"legacyCode"));
        assert_eq!(rows.at(4).num(c"unitCost"), 2.4);
    }

    #[test]
    fn beams_use_lumber_sizes_where_they_match() {
        let beam = |input: &str| {
            let mut table = json::Owned::empty_object();
            let mut totals = SharedTotals::default();
            let owner = tree(input);
            beam_cost(&mut table.edit(), owner.view(), &mut totals);
            let row = table.view().at(0);
            let code = row.text(c"code").to_owned();
            (code, row.num(c"qty"), row.num(c"unitCost"), totals.wrap)
        };
        assert_eq!(
            beam(r#"{"a":{"x":0,"y":0},"b":{"x":120,"y":0},"plies":2,"width":3,"depth":9.25}"#),
            (c"beam-2-2x10".to_owned(), 10., 3.5, 0.)
        );
        assert_eq!(
            beam(
                r#"{"a":{"x":0,"y":0},"b":{"x":121,"y":0},"width":5.25,"depth":14,"material":"drywall"}"#
            ),
            (
                c"beam-5.25x14".to_owned(),
                11.,
                5.51,
                121. * (5.25 + 28.) / 144.
            )
        );
    }

    #[test]
    fn objects_are_sorted_into_lines_by_their_catalog_entry() {
        let library = tree(
            r#"{"items":{
            "col-round":{"name":"Round column"},
            "soffit-a":{"name":"Soffit"},
            "cube":{"name":"Cube","category":"Shapes/Solid"},
            "bush":{"name":"Bush","plant":{}},
            "lamp":{"id":"lamp","name":"Lamp","fx":{"kind":"Lighting","cost":85,"spec":"LED"}},
            "sofa":{"name":"Sofa","category":"Furniture/Seating","price":{"unitCost":700,"labor":20}}}}"#,
        );
        let plan = tree(r#"{"settings":{"units":"in"}}"#);
        let mut table = json::Owned::empty_object();
        let mut totals = SharedTotals::default();
        for input in [
            r#"{"id":"1","catalogId":"col-round","height":96}"#,
            r#"{"id":"2","catalogId":"soffit-a","width":40,"depth":100}"#,
            r#"{"id":"3","catalogId":"cube"}"#,
            r#"{"id":"4","catalogId":"bush"}"#,
            r#"{"id":"5","catalogId":"lamp"}"#,
            r#"{"id":"6","catalogId":"sofa"}"#,
            r#"{"id":"7","catalogId":"sofa"}"#,
            r#"{"id":"8","catalogId":"gone"}"#,
        ] {
            let object = tree(input);
            object_cost(
                &mut table.edit(),
                library.view(),
                plan.view(),
                object.view(),
                &mut totals,
            );
        }
        let rows = table.view();
        assert_eq!(
            codes(rows),
            [c"column-col-round", c"lamp", c"object/sofa", c"object/gone"]
        );
        let column = rows.at(0);
        assert_eq!(column.num(c"unitCost"), 185.);
        assert!(column
            .text(c"description")
            .to_bytes()
            .starts_with(b"Round column, "));
        assert!(column.text(c"description").to_bytes().ends_with(b" tall"));
        let lamp = rows.at(1);
        assert_eq!(lamp.text(c"category"), c"Electrical");
        assert_eq!((lamp.text(c"notes"), lamp.num(c"unitCost")), (c"LED", 85.));
        let sofa = rows.at(2);
        assert_eq!(sofa.text(c"category"), c"Furniture");
        assert_eq!((sofa.num(c"qty"), sofa.num(c"labor")), (2., 20.));
        assert_eq!(sofa.field(c"refs").count(), 2);
        let gone = rows.at(3);
        assert_eq!(gone.text(c"category"), c"Objects");
        assert_eq!(gone.text(c"description"), c"gone");
        assert!(!gone.has(c"unitCost"));
        assert_eq!(totals.soffit, 100.);
    }

    #[test]
    fn shared_totals_round_once_after_every_object() {
        let mut table = json::Owned::empty_object();
        let totals = SharedTotals {
            steep: 1.1,
            low: 2.,
            gravel: true,
            wrap: 10.2,
            soffit: 121.,
        };
        totals.finish(&mut table.edit());
        let rows = table.view();
        // Four bundles, at three to the square.
        assert_eq!(rows.field(c"roofing-sq").num(c"qty"), 1.33);
        assert_eq!(rows.field(c"roof-underlayment-sq").num(c"qty"), 1.33);
        let low = rows.field(c"roofing-low-slope-sq");
        assert_eq!((low.num(c"qty"), low.num(c"unitCost")), (2., 260.));
        assert_eq!(rows.field(c"drywall-beam-wrap").num(c"qty"), 11.);
        assert_eq!(rows.field(c"soffit-drywall").num(c"qty"), 11.);

        let mut none = json::Owned::empty_object();
        SharedTotals::default().finish(&mut none.edit());
        assert_eq!(none.view().count(), 0);
    }

    #[test]
    fn scopes_match_rooms_by_id_and_selections_by_reference() {
        let item = tree(r#"{"id":"den"}"#);
        let room = tree(r#"{"kind":"room","roomId":"den"}"#);
        let other = tree(r#"{"kind":"room","roomId":"hall","refs":[{"id":"den"}]}"#);
        let picked = tree(r#"{"kind":"selection","refs":[{"id":"hall"},{"id":"den"}]}"#);
        assert!(scope_includes(PlanRef::empty(), PlanRef::empty()));
        assert!(!scope_includes(room.view(), PlanRef::empty()));
        assert!(scope_includes(room.view(), item.view()));
        assert!(!scope_includes(other.view(), item.view()));
        assert!(scope_includes(picked.view(), item.view()));
    }

    #[test]
    fn totals_that_overflow_mark_the_report_as_limited() {
        let mut report = tree(r#"{"rows":[{"qty":1e200,"unitCost":1e200}]}"#);
        price_row(&mut report.edit().field(c"rows").at(0));
        summarize(&mut report.edit(), 0.);
        assert!(report.view().flag(c"limited"));
        let mut missing = PlanEdit::missing();
        price_row(&mut missing);
        summarize(&mut missing, 5.);
        assert!(missing.view().is_null());
    }
}
