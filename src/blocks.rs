use crate::*;
use std::ffi::{CStr, CString};
pub(crate) fn transform_block(b: PlanRef<'_>, p: V) -> V {
    let scaled = v(p.x * b.number(c"sx", 1.0), p.y * b.number(c"sy", 1.0));
    add(b.point(c"at"), rotate(scaled, b.num(c"angle")))
}

/// # Safety
/// The block must be null or a live, unmodified tree during the call.
#[no_mangle]
pub unsafe extern "C" fn block_point(b: *mut Json, p: V) -> V {
    // SAFETY: the tree is only borrowed to transform this point.
    transform_block(unsafe { PlanRef::from_raw(b) }, p)
}

fn map_path(block: PlanRef<'_>, mut points: PlanEdit<'_>) {
    for i in 0..points.view().count() {
        let mut p = points.at(i);
        let q = transform_block(block, p.view().xy());
        p.set_xy(q);
    }
}

fn scaled_ellipse(mut out: PlanEdit<'_>, source: PlanRef<'_>, x: f64, y: f64, angle: f64) {
    let rx = source.num(c"rx");
    let ry = source.num(c"ry");
    let rot = source.num(c"rot");
    if fabs(fabs(x) - fabs(y)) < 1e-9 || fabs(sin(rot)) < 1e-10 {
        out.set_number(c"rx", rx * fabs(x));
        out.set_number(c"ry", ry * fabs(y));
        out.set_number(c"rot", angle + if x * y < 0. { -rot } else { rot });
        return;
    }
    let c = cos(rot);
    let d = sin(rot);
    let (a, b) = (x * c * rx, -x * d * ry);
    let (g, h) = (y * d * rx, y * c * ry);
    let (xx, yy, xy) = (a * a + b * b, g * g + h * h, a * g + b * h);
    let large = sqrt(0.5 * (xx + yy + hypot(xx - yy, 2. * xy)));
    if !large.is_finite() || large < 1e-12 {
        return;
    }
    out.set_number(c"rx", large);
    out.set_number(c"ry", fabs(x * y * rx * ry) / large);
    out.set_number(c"rot", angle + 0.5 * atan2(2. * xy, xx - yy));
}

fn stretched(block: PlanRef<'_>) -> bool {
    fabs(fabs(block.number(c"sx", 1.)) - fabs(block.number(c"sy", 1.))) > 1e-6
}

pub(crate) fn stretched_part(block: PlanRef<'_>, source: PlanRef<'_>) -> bool {
    (source.is(c"kind", c"arc") || (source.is(c"kind", c"ellipse") && source.flag(c"oval")))
        && stretched(block)
}

/// # Safety
/// The block and source are readable or null for the query.
#[no_mangle]
pub unsafe extern "C" fn stretched_curve(b: *mut Json, s: *mut Json) -> bool {
    unsafe { stretched_part(PlanRef::from_raw(b), PlanRef::from_raw(s)) }
}

pub(crate) fn placed_shape(block: PlanRef<'_>, source: PlanRef<'_>) -> Option<json::Owned> {
    let mut placed = source.duplicate()?;
    let mut out = placed.edit();
    out.set_text(c"levelId", block.text(c"levelId"));
    let x = block.number(c"sx", 1.);
    let y = block.number(c"sy", 1.);
    let angle = block.num(c"angle");
    if stretched_part(block, source) {
        let curve = cad_polyline(source, 192);
        out.replace(
            c"pts",
            owned_ring(curve.points.into_iter().map(|p| transform_block(block, p))),
        );
        out.set_text(c"kind", c"polyline");
        if curve.closed {
            out.set_flag(c"closed", true);
        }
        for key in [c"rx", c"ry", c"rot", c"oval"] {
            out.unset(key);
        }
    } else {
        map_path(block, out.field(c"pts"));
        if source.is(c"kind", c"circle") {
            let r = source.num(c"r");
            if stretched(block) {
                out.set_text(c"kind", c"ellipse");
                out.set_number(c"rx", r * fabs(x));
                out.set_number(c"ry", r * fabs(y));
                out.set_number(c"rot", angle);
                out.unset(c"r");
            } else {
                out.set_number(c"r", r * fabs(x));
            }
        } else if source.is(c"kind", c"ellipse") {
            scaled_ellipse(out, source, x, y, angle);
        }
    }
    Some(placed)
}

fn placed_text(block: PlanRef<'_>, source: PlanRef<'_>) -> Option<json::Owned> {
    let mut placed = source.duplicate()?;
    let mut out = placed.edit();
    out.set_text(c"levelId", block.text(c"levelId"));
    out.set_point(c"at", transform_block(block, source.point(c"at")));
    let scale = sqrt(fabs(block.number(c"sx", 1.) * block.number(c"sy", 1.)));
    out.set_number(c"size", source.number(c"size", 8.) * scale);
    if source.has(c"width") {
        out.set_number(c"width", source.num(c"width") * scale);
    }
    out.set_number(c"angle", source.num(c"angle") + block.num(c"angle"));
    let mut leaders = out.field(c"leaders");
    for i in 0..leaders.view().count() {
        map_path(block, leaders.at(i).field(c"pts"));
    }
    Some(placed)
}

/// # Safety
/// Both input trees are readable or null. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn cad_place_shape(b: *mut Json, s: *mut Json) -> *mut Json {
    unsafe { placed_shape(PlanRef::from_raw(b), PlanRef::from_raw(s)) }
        .map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// Both input trees are readable or null. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn cad_place_text(b: *mut Json, s: *mut Json) -> *mut Json {
    unsafe { placed_text(PlanRef::from_raw(b), PlanRef::from_raw(s)) }
        .map_or(null_mut(), json::Owned::into_raw)
}

fn definition<'a>(drawing: PlanRef<'a>, block: PlanRef<'_>) -> PlanRef<'a> {
    drawing.field(c"cadBlockDefs").find_id(block.text(c"def"))
}

fn block_member(def: PlanRef<'_>, block: PlanRef<'_>, index: i32) -> Option<json::Owned> {
    if index < 0 {
        return None;
    }
    let shapes = def.field(c"shapes");
    if index < shapes.count() {
        placed_shape(block, shapes.at(index))
    } else {
        placed_text(block, def.field(c"texts").at(index - shapes.count()))
    }
}

/// Shapes precede text. Materialize only the current member when painting
/// or measuring a large reusable block.
pub(crate) fn block_members<'a>(
    drawing: PlanRef<'a>,
    block: PlanRef<'a>,
) -> impl Iterator<Item = json::Owned> + 'a {
    let def = definition(drawing, block);
    let shapes = def
        .field(c"shapes")
        .children()
        .filter_map(move |s| placed_shape(block, s));
    let texts = def
        .field(c"texts")
        .children()
        .filter_map(move |s| placed_text(block, s));
    shapes.chain(texts)
}

/// # Safety
/// The definition and block remain readable. The result, if present,
/// is a detached member owned by the caller.
#[no_mangle]
pub unsafe extern "C" fn placed_member(def: *mut Json, b: *mut Json, index: i32) -> *mut Json {
    unsafe { block_member(PlanRef::from_raw(def), PlanRef::from_raw(b), index) }
        .map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// The drawing and block remain readable. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn cad_block_members(p: *mut Json, b: *mut Json) -> *mut Json {
    let mut all = json::Owned::empty_array();
    let members = unsafe { block_members(PlanRef::from_raw(p), PlanRef::from_raw(b)) };
    for member in members {
        all.edit().append_owned(member);
    }
    all.into_raw()
}

fn member_bounds(bounds: &mut Bounds, lib: PlanRef<'_>, drawing: PlanRef<'_>, item: PlanRef<'_>) {
    if item.is(c"kind", c"text") {
        for corner in NoteLayout::new(lib, drawing, item).corners() {
            grow(bounds, corner);
        }
    } else {
        include_shape(bounds, item);
    }
}

pub(crate) fn block_extent(lib: PlanRef<'_>, drawing: PlanRef<'_>, block: PlanRef<'_>) -> Bounds {
    let mut bounds = Bounds::default();
    for member in block_members(drawing, block) {
        member_bounds(&mut bounds, lib, drawing, member.view());
    }
    bounds
}

/// # Safety
/// The library, drawing and block are readable for the calculation.
#[no_mangle]
pub unsafe extern "C" fn cad_block_bounds(p: *mut Json, b: *mut Json) -> Bounds {
    unsafe {
        block_extent(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(b),
        )
    }
}

fn definition_bounds(lib: PlanRef<'_>, drawing: PlanRef<'_>, def: PlanRef<'_>) -> Bounds {
    let mut bounds = Bounds::default();
    for group in [c"shapes", c"texts"] {
        for item in def.field(group).children() {
            member_bounds(&mut bounds, lib, drawing, item);
        }
    }
    bounds
}

pub(crate) fn block_outline(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    block: PlanRef<'_>,
) -> Option<[V; 4]> {
    let b = definition_bounds(lib, drawing, definition(drawing, block));
    b.valid.then(|| {
        [b.lo, v(b.hi.x, b.lo.y), b.hi, v(b.lo.x, b.hi.y)].map(|q| transform_block(block, q))
    })
}

/// # Safety
/// The active drawing, library and block are readable. A non-null output
/// must have space for exactly four V values.
#[no_mangle]
pub unsafe extern "C" fn cad_block_outline(b: *mut Json, q: *mut V) -> bool {
    if q.is_null() {
        return false;
    }
    let corners = unsafe {
        block_outline(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(b),
        )
    };
    let Some(corners) = corners else {
        return false;
    };
    // SAFETY: the four slots are initialized together after all reads.
    unsafe {
        q.cast::<[V; 4]>().write(corners);
    }
    true
}

pub(crate) fn insert_block(mut drawing: PlanEdit<'_>, key: &CStr, level: &CStr, q: V) -> Option<i32> {
    if key.is_empty() {
        return None;
    }
    let index = drawing.view().field(c"cadBlocks").count();
    let mut row = drawing.append_entity(c"cadBlocks", Some(level));
    if row.view().is_null() {
        return None;
    }
    row.set_text(c"def", key);
    row.set_point(c"at", q);
    Some(index)
}

/// # Safety
/// The definition and terminated floor name are readable before the
/// drawing is edited. They may belong to the drawing.
#[no_mangle]
pub unsafe extern "C" fn cad_insert(
    p: *mut Json,
    def: *mut Json,
    level: *mut i8,
    q: V,
) -> *mut Json {
    if level.is_null() {
        return null_mut();
    }
    let key = unsafe { PlanRef::from_raw(def) }.id().to_owned();
    let floor = unsafe { CStr::from_ptr(level) }.to_owned();
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    let Some(i) = insert_block(drawing.reborrow(), &key, &floor, q) else {
        return null_mut();
    };
    drawing.field(c"cadBlocks").at(i).as_mut_ptr()
}

fn unused_name(defs: PlanRef<'_>, name: impl Fn(usize) -> String) -> CString {
    let names: std::collections::HashSet<_> =
        defs.children().map(|row| row.text(c"name")).collect();
    for index in 1..=names.len() + 1 {
        let name = CString::new(name(index)).unwrap();
        if !names.contains(name.as_c_str()) {
            return name;
        }
    }
    unreachable!("more block names than definitions")
}

fn block_name(defs: PlanRef<'_>) -> CString {
    unused_name(defs, |index| format!("Block {index}"))
}

fn allows_rows(drawing: PlanRef<'_>, key: &CStr) -> bool {
    !drawing.has(key) || drawing.field(key).kind() == ARRAY
}

fn combine_block(
    lib: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    floor: i32,
    selection: impl Iterator<Item = *mut Json>,
) -> Option<i32> {
    let plan = drawing.view();
    let level = plan.field(c"levels").at(floor);
    if level.is_null() || !allows_rows(plan, c"cadBlocks") || !allows_rows(plan, c"cadBlockDefs") {
        return None;
    }
    let mut bounds = Bounds::default();
    let mut sources = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for identity in selection {
        let (group, index) = stored_location(plan, identity)?;
        let item = plan.field(group).at(index);
        let shape = group == c"cadShapes" && plan.field(group).find_id(item.id()).same_node(item);
        let text = group == c"annotations" && item.is(c"kind", c"text");
        if (!shape && !text) || !item.is(c"levelId", level.id()) || !seen.insert(identity) {
            return None;
        }
        member_bounds(&mut bounds, lib, plan, item);
        sources.push((group, index));
    }
    if sources.len() < 2 || !bounds.valid {
        return None;
    }
    let center = mul(add(bounds.lo, bounds.hi), 0.5);
    let mut frame = json::Owned::empty_object();
    frame.edit().set_point(c"at", mul(center, -1.));
    let mut shapes = json::Owned::empty_array();
    let mut texts = json::Owned::empty_array();
    for &(group, index) in sources.iter().rev() {
        let item = plan.field(group).at(index);
        let (mut part, out) = if item.is(c"kind", c"text") {
            (placed_text(frame.view(), item)?, &mut texts)
        } else {
            (placed_shape(frame.view(), item)?, &mut shapes)
        };
        if let Some(layer) = assigned_layer(plan, group, item, None) {
            part.edit().set_text(c"layer", layer);
        }
        out.edit().append_owned(part);
    }
    let floor = level.id().to_owned();
    let name = block_name(plan.field(c"cadBlockDefs"));
    let mut def = drawing.append_entity(c"cadBlockDefs", None);
    def.replace(c"shapes", shapes);
    def.replace(c"texts", texts);
    def.set_text(c"name", &name);
    let id = def.view().id().to_owned();
    // Erase highest slots first so a shift cannot change the next target.
    sources.sort_unstable_by(|a, b| b.1.cmp(&a.1));
    for (group, index) in sources {
        erase_row(lib, &mut drawing, group, index);
    }
    insert_block(drawing, &id, &floor, center)
}

/// # Safety
/// The active drawing is exclusively editable on this thread and the
/// catalog is readable. The returned block belongs to the drawing.
#[no_mangle]
pub unsafe extern "C" fn cad_make_block() -> *mut Json {
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let selection = (0..selection_count()).map(|i| selected_at(i));
    let Some(i) = combine_block(lib, drawing.reborrow(), app().level.get(), selection) else {
        return null_mut();
    };
    let row = drawing.field(c"cadBlocks").at(i).as_mut_ptr();
    // SAFETY: the old selection is replaced before any notifications.
    unsafe {
        select_one(row);
    }
    row
}

/// Store a placed member as an ordinary object with its own identity.
fn append_part(drawing: &mut PlanEdit<'_>, mut item: json::Owned) -> PlacedRow {
    let group = BlockExpansion::collection(item.view());
    let index = drawing.view().field(group).count();
    let mut row = drawing.append_entity(group, Some(item.view().text(c"levelId")));
    item.edit().unset(c"id");
    item.edit().unset(c"levelId");
    row.merge(item);
    PlacedRow { group, index }
}

struct BlockExpansion {
    remove: Vec<i32>,
    parts: Vec<json::Owned>,
}

enum ExpansionError {
    Invalid,
    Stretched,
}

impl BlockExpansion {
    fn prepare(
        lib: PlanRef<'_>,
        plan: PlanRef<'_>,
        selection: impl Iterator<Item = *mut Json>,
        interactive: bool,
    ) -> Result<Self, ExpansionError> {
        use ExpansionError::*;
        let rows = plan.field(c"cadBlocks");
        let mut parts = Vec::new();
        let mut remove = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for identity in selection {
            let i = rows.child_index(identity).ok_or(Invalid)?;
            let row = rows.at(i);
            if !seen.insert(i)
                || !row.has(c"def")
                || (interactive && group_locked(lib, plan, c"cadBlocks", row))
            {
                return Err(Invalid);
            }
            let def = definition(plan, row);
            let count =
                def.field(c"shapes").count() as usize + def.field(c"texts").count() as usize;
            if count == 0 || count > 4096 - parts.len() {
                return Err(Invalid);
            }
            if interactive && stretched(row) {
                return Err(Stretched);
            }
            let end = parts.len() + count;
            for part in block_members(plan, row) {
                if part.view().kind() != OBJECT || !allows_rows(plan, Self::collection(part.view()))
                {
                    return Err(Invalid);
                }
                parts.push(part);
            }
            if parts.len() != end {
                return Err(Invalid);
            }
            remove.push(i);
        }
        if remove.is_empty() {
            return Err(Invalid);
        }
        remove.sort_unstable_by(|a, b| b.cmp(a));
        Ok(Self { remove, parts })
    }

    fn collection(item: PlanRef<'_>) -> &'static CStr {
        if item.is(c"kind", c"text") {
            c"annotations"
        } else {
            c"cadShapes"
        }
    }

    fn apply(self, lib: PlanRef<'_>, mut drawing: PlanEdit<'_>) -> Vec<*mut Json> {
        let mut added = Vec::with_capacity(self.parts.len());
        for item in self.parts {
            let row = append_part(&mut drawing, item);
            added.push(row.edit(drawing.reborrow()).as_mut_ptr());
        }
        for i in self.remove {
            erase_row(lib, &mut drawing, c"cadBlocks", i);
        }
        added
    }
}

/// # Safety
/// Called on the editor thread. The current drawing is editable and the
/// library is stable until all replacements have been selected.
unsafe fn expand_blocks(
    selection: impl Iterator<Item = *mut Json>,
    interactive: bool,
) -> Result<(), ExpansionError> {
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let drawing = unsafe { PlanEdit::from_raw(plan()) };
    let changes = BlockExpansion::prepare(lib, drawing.view(), selection, interactive)?;
    let added = changes.apply(lib, drawing);
    // SAFETY: selection updates only write editor cells. All new rows are
    // live and no dispatch occurs until the entire selection is installed.
    unsafe {
        select_one(null_mut());
        for row in added {
            toggle_selection(row);
        }
    }
    Ok(())
}

/// # Safety
/// The active editor owns an editable drawing. The argument is compared
/// by identity only, so removed blocks are safe to reject.
#[no_mangle]
pub unsafe extern "C" fn cad_explode(b: *mut Json) -> bool {
    unsafe { expand_blocks(std::iter::once(b), false) }.is_ok()
}

unsafe fn explode_selection() -> bool {
    let selection = (0..selection_count()).map(|i| selected_at(i));
    match unsafe { expand_blocks(selection, true) } {
        Err(ExpansionError::Invalid) => return false,
        Err(ExpansionError::Stretched) => unsafe {
            notice(wide_ptr!(
                "Restore the original size of a stretched CAD block before exploding it."
            ));
        },
        Ok(()) => unsafe {
            changed(true);
        },
    }
    true
}

const BLOCK_AXES: [(&CStr, &CStr); 2] = [(c"sx", c"_width"), (c"sy", c"_height")];

struct BlockSize {
    span: [f64; 2],
    scale: std::cell::Cell<[f64; 2]>,
}

struct SizeFeedback {
    error: Option<&'static [u16]>,
    refresh: Vec<&'static CStr>,
}

impl BlockSize {
    fn new(lib: PlanRef<'_>, drawing: PlanRef<'_>, row: PlanRef<'_>, def: PlanRef<'_>) -> Self {
        let local = definition_bounds(lib, drawing, def);
        Self {
            span: [local.hi.x - local.lo.x, local.hi.y - local.lo.y],
            scale: std::cell::Cell::new([row.number(c"sx", 1.), row.number(c"sy", 1.)]),
        }
    }

    /// Calculate both dependent values without sending control messages.
    /// Remember the last accepted scale so editing the size can preserve
    /// the direction of a mirrored block.
    fn change(&self, mut changes: PlanEdit<'_>) -> SizeFeedback {
        let restore = changes.view().flag(c"_original");
        let mut result = SizeFeedback {
            error: None,
            refresh: Vec::new(),
        };
        if changes.view().has(c"definitionName")
            && trimmed_name(changes.view().text(c"definitionName")).is_empty()
        {
            result.error = Some(wide_str!("Enter a block name."));
        }
        let mut scale = self.scale.get();
        for (i, (key, size)) in BLOCK_AXES.into_iter().enumerate() {
            let before = scale[i];
            let span = self.span[i];
            let displayed = span * before.abs();
            let mut next = changes.view().number(key, before);
            let length = changes.view().number(size, displayed);
            let resized = span > 0.0001 && (length - displayed).abs() > 1e-7;
            if restore {
                next = 1_f64.copysign(next);
            } else if resized {
                next = (length / span).copysign(next);
            } else if (next - before).abs() < 1e-10 {
                continue;
            }
            if !(0.001..=1000.).contains(&next.abs()) {
                result.error = Some(wide_str!(
                    "Use a scale from 0.001 to 1,000. A negative scale mirrors the block."
                ));
                continue;
            }
            scale[i] = next;
            changes.set_number(key, next);
            if resized || restore {
                result.refresh.push(key);
            }
            if span > 0.0001 {
                changes.set_number(size, span * next.abs());
                if !resized || restore {
                    result.refresh.push(size);
                }
            }
        }
        self.scale.set(scale);
        result
    }

    fn final_scales(&self, draft: PlanRef<'_>) -> Option<[f64; 2]> {
        let mut scale = [1.; 2];
        for (i, (key, size)) in BLOCK_AXES.into_iter().enumerate() {
            let value = draft.number(key, 1.);
            let span = self.span[i];
            let next = if draft.flag(c"_original") {
                1_f64.copysign(value)
            } else if span > 0.0001 && draft.has(size) {
                (draft.num(size) / span).copysign(value)
            } else {
                value
            };
            if !next.is_finite() || next.abs() < 0.001 {
                return None;
            }
            scale[i] = next;
        }
        Some(scale)
    }
}

unsafe extern "C" fn resize_block(h: *mut c_void, edits: *mut Json, token: *mut c_void) {
    let Some(size) = InspectorContext::<BlockSize>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, token) else {
        return;
    };
    let Some(result) = ui.edit(|change| size.change(change)) else {
        return;
    };
    ui.validation(result.error);
    for field in result.refresh {
        ui.refresh(field);
    }
}

fn block_fields(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    block: PlanRef<'_>,
    def: PlanRef<'_>,
    size: &BlockSize,
    visiting: bool,
) -> InspectorFields {
    let info = CString::new(format!(
        "{} shapes, {} text notes",
        def.field(c"shapes").count(),
        def.field(c"texts").count()
    ))
    .expect("numeric counts");
    let mut fields = InspectorFields::default();
    let general = wide_str!("Block");
    fields.add(
        general,
        c"definitionName",
        wide_str!("Name for all instances"),
        LABEL,
    );
    fields
        .add(general, c"_parts", wide_str!("Parts"), READ_FIELD)
        .options(&info);
    fields.add(general, c"at.x", wide_str!("Insertion X"), DISTANCE);
    fields.add(general, c"at.y", wide_str!("Insertion Y"), DISTANCE);
    fields
        .add(general, c"_rotation", wide_str!("Angle (degrees)"), DEGREES)
        .initial(-block.num(c"angle"));
    if !visiting {
        let fallback = group_layer_name(lib, drawing, c"cadBlocks", block);
        let layer =
            assigned_layer(drawing, c"cadBlocks", block, Some(fallback)).unwrap_or(fallback);
        fields
            .add(general, c"_displayLayer", wide_str!("Layer"), CHOICE)
            .options(layer)
            .items(cad_layers(lib, drawing, layer));
    }
    let page = wide_str!("Size");
    for (i, (_, key)) in BLOCK_AXES.into_iter().enumerate() {
        let span = size.span[i];
        if span > 0.0001 {
            fields
                .add(
                    page,
                    key,
                    if i == 0 {
                        wide_str!("Width")
                    } else {
                        wide_str!("Height")
                    },
                    POSITIVE,
                )
                .range(span * size.scale.get()[i].abs(), 0.1, 1000. * span);
        }
    }
    fields
        .add(page, c"sx", wide_str!("X scale"), REAL_VALUE)
        .range(1., -1000., 1000.);
    fields
        .add(page, c"sy", wide_str!("Y scale"), REAL_VALUE)
        .range(1., -1000., 1000.);
    fields.add(
        page,
        c"_original",
        wide_str!("Restore original size"),
        if visiting { CHECK_BOX } else { ACTION_FIELD },
    );
    fields
}

fn apply_block_edit(
    mut drawing: PlanEdit<'_>,
    block: i32,
    def: i32,
    draft: PlanRef<'_>,
    name: &CStr,
    scale: [f64; 2],
) {
    rename_definition(drawing.reborrow(), def, name);
    if draft.has(c"_displayLayer") {
        clear_row_layer(&mut drawing, c"cadBlocks", block);
    }
    let mut row = drawing.into_field(c"cadBlocks").into_at(block);
    row.copy_field(draft, c"at");
    if draft.has(c"_displayLayer") {
        row.set_text(c"layer", draft.text(c"_displayLayer"));
    }
    if draft.has(c"_rotation") {
        row.set_number(c"angle", -draft.num(c"_rotation"));
    }
    for ((key, _), value) in BLOCK_AXES.into_iter().zip(scale) {
        if value == 1. {
            row.unset(key);
        } else {
            row.set_number(key, value);
        }
    }
}

/// # Safety
/// Use the current editor's drawing and catalog. Treat the input as an
/// identity only, including when a dialog or property visit returns.
#[no_mangle]
pub unsafe extern "C" fn cad_block_spec(o: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let block = drawing.field(c"cadBlocks").resolve_child(o);
    if !block.has(c"def") {
        return false;
    }
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return true;
    };
    let Some(target) = DrawingRow::capture(drawing, c"cadBlocks", o) else {
        return true;
    };
    let def = definition(drawing, block);
    let source = DrawingRow::capture(drawing, c"cadBlockDefs", def.as_ptr().cast_mut());
    let Some(mut draft) = block.duplicate() else {
        return true;
    };
    draft.edit().set_text(c"definitionName", def.text(c"name"));
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let size = std::rc::Rc::new(BlockSize::new(library, drawing, block, def));
    let mut fields = block_fields(library, drawing, block, def, &size, visiting_specs());
    let Some(callback) = InspectorContext::register(size.clone()) else {
        return true;
    };
    let options = Inspector {
        context: callback.token(),
        on_edit: Some(resize_block),
        ..Default::default()
    };
    if !unsafe { fields.edit_using(wide_str!("CAD Block Specification"), &mut draft, options) }
        || !unsafe { mark.current() }
    {
        return true;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(block) = target.locate(drawing) else {
        return true;
    };
    let Some(def) = source.and_then(|source| source.locate(drawing)) else {
        return true;
    };
    let name = checked_block_name(draft.view().text(c"definitionName"));
    if let (Some(name), Some(scale)) = (name, size.final_scales(draft.view())) {
        apply_block_edit(
            unsafe { PlanEdit::from_raw(plan()) },
            block,
            def,
            draft.view(),
            &name,
            scale,
        );
        unsafe { changed(true) };
    } else {
        unsafe { notice(wide_ptr!("Provide a block name and nonzero scale factors.")) };
    }
    true
}

#[test]
fn block_sizes_preserve_mirroring_and_ignore_unusable_spans() {
    let size = BlockSize {
        span: [40., 0.],
        scale: std::cell::Cell::new([-1., 1.]),
    };
    let mut changes = json::Owned::empty_object();
    changes.edit().set_number(c"_width", 60.);
    changes.edit().set_number(c"_height", 18.);
    let report = size.change(changes.edit());
    assert_eq!(report.refresh, vec![c"sx"]);
    assert_eq!(size.final_scales(changes.view()), Some([-1.5, 1.]));
    changes.edit().set_number(c"sy", 0.);
    assert!(size.change(changes.edit()).error.is_some());
    assert_eq!(size.final_scales(changes.view()), None);
    changes.edit().set_flag(c"_original", true);
    assert!(size.change(changes.edit()).error.is_none());
    assert_eq!(size.final_scales(changes.view()), Some([-1., 1.]));
    assert_eq!(changes.view().num(c"_width"), 40.);
    assert_eq!(changes.view().num(c"_height"), 18.);
    changes.edit().set_text(c"definitionName", c" \t\r\n ");
    assert!(size.change(changes.edit()).error.is_some());
}

#[test]
fn block_names_use_the_original_trim_and_byte_limit() {
    assert_eq!(
        checked_block_name(c" \tExample \r\n").as_deref(),
        Some(c"Example")
    );
    assert!(checked_block_name(c"\t\r ").is_none());
    assert!(checked_block_name(&CString::new("a".repeat(4095)).unwrap()).is_some());
    assert!(checked_block_name(&CString::new("a".repeat(4096)).unwrap()).is_none());
}

/// # Safety
/// Use the active editor on its owner thread. The target can be replaced
/// during snapping or the return to the selection tool.
#[no_mangle]
pub unsafe extern "C" fn cad_block_click(p: V) -> bool {
    if !on_editor_thread() || app().variant.get() != CAD_INSERT_BLOCK {
        return false;
    }
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return true;
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let options = unsafe { PlanRef::from_raw(app().tool_options.get()) };
    let def = drawing.field(c"cadBlockDefs").find_id(options.text(c"def"));
    let Some(target) = DrawingRow::capture(drawing, c"cadBlockDefs", def.as_ptr().cast_mut())
    else {
        unsafe { set_tool(SELECT_TOOL) };
        return true;
    };
    let key = def.id().to_owned();
    let editable = options.flag(EDITABLE_COPY);
    let floor = drawing
        .field(c"levels")
        .at(app().level.get())
        .id()
        .to_owned();
    let q = unsafe { snap_position(p, false, keydown(17), keydown(83), keydown(16)) };
    if app().variant.get() != CAD_INSERT_BLOCK
        || !unsafe { mark.current() && switch_tool(SELECT_TOOL) && mark.current() }
    {
        return true;
    }
    let Some(source) = target.locate(unsafe { PlanRef::from_raw(plan()) }) else {
        return true;
    };
    if editable {
        let placed = place_copy(unsafe { PlanEdit::from_raw(plan()) }, source, &floor, q);
        app().clear_selection();
        if let Some(rows) = &placed {
            unsafe { select_placed(rows) };
        }
        unsafe { changed(placed.is_some()) };
        if placed.is_none() {
            unsafe {
                notice(wide_ptr!(
                    "An editable copy can have up to 4,096 shapes and text notes."
                ))
            };
        }
        return true;
    }
    let index = insert_block(unsafe { PlanEdit::from_raw(plan()) }, &key, &floor, q);
    app().clear_selection();
    if let Some(index) = index {
        unsafe {
            select_placed(&[PlacedRow {
                group: c"cadBlocks",
                index,
            }])
        };
    }
    unsafe { changed(index.is_some()) };
    true
}

fn uses(drawing: PlanRef<'_>, key: &CStr) -> usize {
    drawing
        .field(c"cadBlocks")
        .children()
        .filter(|row| row.is(c"def", key))
        .count()
}

/// Views of a shared definition on layout sheets and the master sheet.
pub(crate) fn sheet_detail_ids(layout: PlanRef<'_>) -> impl Iterator<Item = &CStr> {
    std::iter::once(layout.field(c"master"))
        .chain(
            layout
                .field(c"sheets")
                .children()
                .map(|s| s.field(c"items")),
        )
        .flat_map(|items| items.children())
        .map(|item| item.text(c"detailId"))
        .filter(|key| !key.is_empty())
}

fn sheet_uses(drawing: PlanRef<'_>, key: &CStr) -> usize {
    sheet_detail_ids(drawing.field(c"layout"))
        .filter(|&id| id == key)
        .count()
}

fn unused_definition(drawing: PlanRef<'_>, key: &CStr) -> bool {
    uses(drawing, key) == 0 && sheet_uses(drawing, key) == 0
}

fn definition_choices(drawing: PlanRef<'_>, first: i32) -> Vec<ListChoice> {
    let defs = drawing.field(c"cadBlockDefs");
    let mut counts = std::collections::HashMap::<&CStr, (usize, usize)>::new();
    for row in drawing.field(c"cadBlocks").children() {
        counts.entry(row.text(c"def")).or_default().0 += 1;
    }
    for key in sheet_detail_ids(drawing.field(c"layout")) {
        counts.entry(key).or_default().1 += 1;
    }
    (0..defs.count())
        .map(|i| {
            let definition = defs.at(i);
            let (instances, sheets) = counts.get(definition.id()).copied().unwrap_or_default();
            let detail = CString::new(format!(
                "{} shapes, {} text notes, {instances} instances, {sheets} sheet views",
                definition.field(c"shapes").count(),
                definition.field(c"texts").count(),
            ))
            .expect("counts are numeric");
            ListChoice::new(definition.text(c"name"), &detail, first + i, true)
        })
        .collect()
}

fn block_actions(unused: bool) -> ChoicePrompt {
    let mut actions = vec![
        ListChoice::new(c"Insert", c"Place another instance of this block.", 0, true),
        ListChoice::new(
            c"Rename",
            c"Change the name for all instances in this plan.",
            1,
            true,
        ),
        ListChoice::new(
            c"Select all on this floor",
            c"Select all instances on the current floor.",
            2,
            true,
        ),
    ];
    if unused {
        actions.push(ListChoice::new(
            c"Delete unused definition",
            c"Remove this unused block from the plan.",
            3,
            true,
        ));
    }
    ChoicePrompt::new(
        wide_str!("Manage CAD Block"),
        actions,
        0,
        wide_str!("Apply"),
    )
}

fn block_instances(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    key: &CStr,
    level: i32,
) -> Vec<PlacedRow> {
    let floor = drawing.field(c"levels").at(level).id();
    let blocks = drawing.field(c"cadBlocks");
    (0..blocks.count())
        .filter(|&index| {
            let row = blocks.at(index);
            row.is(c"levelId", floor)
                && row.is(c"def", key)
                && !group_locked(library, drawing, c"cadBlocks", row)
        })
        .take(4096)
        .map(|index| PlacedRow {
            group: c"cadBlocks",
            index,
        })
        .collect()
}

fn checked_block_name(value: &CStr) -> Option<CString> {
    let name = trimmed_name(value);
    (!name.is_empty() && name.to_bytes().len() < 4096).then_some(name)
}

/// Rename a definition and the sheet frames that still show its old name.
/// A title that was typed for one frame stays as it is.
fn rename_definition(mut drawing: PlanEdit<'_>, index: i32, name: &CStr) {
    let def = drawing.view().field(c"cadBlockDefs").at(index);
    let key = def.id().to_owned();
    let old = detail_name(def).to_owned();
    drawing
        .field(c"cadBlockDefs")
        .at(index)
        .set_text(c"name", name);
    if key.is_empty() {
        return;
    }
    let retitle = |mut items: PlanEdit<'_>| {
        for i in 0..items.view().count() {
            let mut item = items.at(i);
            if item.view().is(c"detailId", &key)
                && item.view().is(c"title", &old)
                && !item.view().is(c"titleMode", c"manual")
            {
                item.set_text(c"title", name);
            }
        }
    };
    let mut layout = drawing.into_field(c"layout");
    retitle(layout.field(c"master"));
    let mut sheets = layout.into_field(c"sheets");
    for i in 0..sheets.view().count() {
        retitle(sheets.at(i).into_field(c"items"));
    }
}

/// Ask for a name without keeping any reference to the drawing. Reject
/// the answer if the drawing or selection changed behind the dialog.
unsafe fn ask_name(mark: &PropertyMark, title: &[u16], name: &CStr) -> Option<CString> {
    let mut draft = json::Owned::empty_object();
    draft.edit().set_text(c"name", name);
    let mut form = PropertyForm::new(title);
    form.add(
        PropertyTarget::Item,
        draft.view(),
        c"name",
        wide_str!("Name"),
        LABEL,
    );
    if !unsafe { form.edit_private(draft.edit()) } || !unsafe { mark.current() } {
        return None;
    }
    let name = checked_block_name(draft.view().text(c"name"));
    if name.is_none() {
        unsafe { notice(wide_ptr!("Enter a name.")) };
    }
    name
}

unsafe fn rename_block(mark: &PropertyMark, target: DrawingRow, title: &[u16]) {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(index) = target.locate(drawing) else {
        return;
    };
    let old = drawing
        .field(c"cadBlockDefs")
        .at(index)
        .text(c"name")
        .to_owned();
    let Some(name) = (unsafe { ask_name(mark, title, &old) }) else {
        return;
    };
    let Some(index) = target.locate(unsafe { PlanRef::from_raw(plan()) }) else {
        return;
    };
    rename_definition(unsafe { PlanEdit::from_raw(plan()) }, index, &name);
    unsafe { changed(true) };
}

pub(crate) unsafe fn begin_insert(key: &CStr, editable: bool) {
    let mut options = json::Owned::empty_object();
    options.edit().set_text(c"def", key);
    if editable {
        options.edit().set_flag(EDITABLE_COPY, true);
    }
    unsafe { begin_variant(LINE_TOOL, CAD_INSERT_BLOCK, Some(options)) };
}

unsafe fn block_manager(insert: bool) {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let entries = definition_choices(drawing, 0);
    if entries.is_empty() {
        unsafe {
            notice(wide_ptr!(
                "Select at least two CAD objects or text notes and choose Make CAD Block first."
            ))
        };
        return;
    }
    // Record addresses for equality checks only. An identical replacement
    // does not grant permission to rename, insert or delete the new row.
    let identities: Vec<_> = drawing
        .field(c"cadBlockDefs")
        .children()
        .map(|row| row.as_ptr().cast_mut())
        .collect();
    let prompt = ChoicePrompt::new(
        if insert {
            wide_str!("Insert CAD Block")
        } else {
            wide_str!("CAD Block Management")
        },
        entries,
        0,
        if insert {
            wide_str!("Insert")
        } else {
            wide_str!("Manage")
        },
    );
    let pick = unsafe { prompt.show(null_mut()) };
    let Some(&identity) = identities.get(pick as usize) else {
        return;
    };
    if !unsafe { mark.current() } {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(target) = DrawingRow::capture(drawing, c"cadBlockDefs", identity) else {
        return;
    };
    if target.locate(drawing) != Some(pick) {
        return;
    }
    let key = drawing.field(c"cadBlockDefs").at(pick).id().to_owned();
    let action = if insert {
        0
    } else {
        let prompt = block_actions(unused_definition(drawing, &key));
        unsafe { prompt.show(null_mut()) }
    };
    if action < 0 || !unsafe { mark.current() } {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(index) = target.locate(drawing) else {
        return;
    };
    match action {
        0 => unsafe { begin_insert(&key, false) },
        1 => unsafe { rename_block(&mark, target, wide_str!("Rename CAD Block")) },
        2 => {
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            let instances = block_instances(library, drawing, &key, app().level.get());
            app().clear_selection();
            unsafe {
                select_placed(&instances);
                update_ui();
                redraw();
            }
        }
        3 if unused_definition(drawing, &key) => {
            unsafe { PlanEdit::from_raw(plan()) }
                .field(c"cadBlockDefs")
                .remove(index);
            unsafe { changed(true) };
        }
        _ => {}
    }
}

/// Marks a definition saved as a detail. It can exist without instances.
const DETAIL: &CStr = c"detail";
/// Insert option: place separate objects instead of a linked instance.
const EDITABLE_COPY: &CStr = c"editable";
const DETAIL_PARTS: usize = 4096;

/// A detached copy of the selected CAD, still in plan coordinates.
struct DetailContent {
    parts: Vec<json::Owned>,
    bounds: Bounds,
}

impl DetailContent {
    /// Copy shapes, text and the members of placed blocks in drawing
    /// order. Anything else in the selection makes it unsuitable.
    fn read(
        lib: PlanRef<'_>,
        plan: PlanRef<'_>,
        floor: i32,
        selection: impl Iterator<Item = *mut Json>,
    ) -> Option<Self> {
        let level = plan.field(c"levels").at(floor);
        if level.is_null() {
            return None;
        }
        let mut sources = std::collections::BTreeSet::new();
        for identity in selection {
            let (group, index) = stored_location(plan, identity)?;
            let item = plan.field(group).at(index);
            let rank = match group.to_bytes() {
                b"cadShapes" => 0,
                b"cadBlocks" if item.has(c"def") => 1,
                b"annotations" if item.is(c"kind", c"text") => 2,
                _ => return None,
            };
            if !item.is(c"levelId", level.id()) {
                return None;
            }
            sources.insert((rank, index, group));
        }
        let mut parts = Vec::new();
        for (rank, index, group) in sources {
            let item = plan.field(group).at(index);
            if rank == 1 {
                parts.extend(block_members(plan, item).take(DETAIL_PARTS + 1 - parts.len()));
            } else {
                let mut part = item.duplicate()?;
                if let Some(layer) = assigned_layer(plan, group, item, None) {
                    part.edit().set_text(c"layer", layer);
                }
                parts.push(part);
            }
            if parts.len() > DETAIL_PARTS {
                return None;
            }
        }
        let mut bounds = Bounds::default();
        for part in &parts {
            member_bounds(&mut bounds, lib, plan, part.view());
        }
        bounds.valid.then_some(Self { parts, bounds })
    }

    fn center(&self) -> V {
        mul(add(self.bounds.lo, self.bounds.hi), 0.5)
    }

    /// Where the local origin of an existing definition lies in this copy.
    /// Unchanged parts reveal it, even if the entire copy was moved. If
    /// too few are left, line up the centers instead.
    fn origin(&self, lib: PlanRef<'_>, plan: PlanRef<'_>, def: PlanRef<'_>) -> V {
        let old = definition_bounds(lib, plan, def);
        let fallback = if old.valid {
            sub(self.center(), mul(add(old.lo, old.hi), 0.5))
        } else {
            self.center()
        };
        self.matched_origin(def, fallback).unwrap_or(fallback)
    }

    fn matched_origin(&self, def: PlanRef<'_>, near: V) -> Option<V> {
        use std::collections::HashMap;
        let mut groups: HashMap<PartOutline, [Vec<V>; 2]> = HashMap::new();
        let old = [c"shapes", c"texts"]
            .into_iter()
            .flat_map(|key| def.field(key).children());
        let mut sizes = [0; 2];
        for (side, part) in old
            .map(|part| (0, part))
            .chain(self.parts.iter().map(|part| (1, part.view())))
        {
            sizes[side] += 1;
            if let Some((outline, at)) = PartOutline::read(part) {
                groups.entry(outline).or_default()[side].push(at);
            }
        }
        // Distinctive parts come first. Repeated ones, such as hatch lines,
        // must not turn a large detail into millions of comparisons.
        let mut groups: Vec<_> = groups
            .into_values()
            .filter(|[a, b]| !a.is_empty() && !b.is_empty())
            .collect();
        groups.sort_by_key(|[a, b]| a.len() * b.len());
        let mut budget = 1_usize << 19;
        let mut votes: HashMap<[i64; 2], (usize, V)> = HashMap::new();
        for [old, new] in groups {
            let Some(rest) = budget.checked_sub(old.len() * new.len()) else {
                break;
            };
            budget = rest;
            for &a in &old {
                for &b in &new {
                    let shift = sub(b, a);
                    votes
                        .entry([part_unit(shift.x), part_unit(shift.y)])
                        .or_insert((0, shift))
                        .0 += 1;
                }
            }
        }
        let (count, shift) = votes.into_values().max_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| dist(b.1, near).total_cmp(&dist(a.1, near)))
        })?;
        // One coincidental match should not place an unrelated drawing.
        (count * 4 >= sizes[0].min(sizes[1])).then_some(shift)
    }

    /// Shapes and texts relative to the chosen origin. They are not rows
    /// of the drawing, so they must not repeat the identity of a source.
    fn local(&self, origin: V) -> Option<[json::Owned; 2]> {
        let mut frame = json::Owned::empty_object();
        frame.edit().set_point(c"at", mul(origin, -1.));
        let mut lists = [json::Owned::empty_array(), json::Owned::empty_array()];
        for part in &self.parts {
            let text = part.view().is(c"kind", c"text");
            let mut row = if text {
                placed_text(frame.view(), part.view())?
            } else {
                placed_shape(frame.view(), part.view())?
            };
            row.edit().unset(c"id");
            row.edit().unset(c"levelId");
            lists[usize::from(text)].edit().append_owned(row);
        }
        Some(lists)
    }
}

/// The offset keeps ordinary fractions away from a rounding boundary.
fn part_unit(x: f64) -> i64 {
    (x * 1000. + 0.3719).floor() as i64
}

/// The geometry of a part apart from its position.
#[derive(PartialEq, Eq, Hash)]
struct PartOutline {
    kind: CString,
    text: CString,
    sizes: Vec<i64>,
}

impl PartOutline {
    fn read(part: PlanRef<'_>) -> Option<(Self, V)> {
        let text = part.is(c"kind", c"text");
        let at = if text {
            part.point(c"at")
        } else {
            let first = part.field(c"pts").at(0);
            if first.is_null() {
                return None;
            }
            first.xy()
        };
        let mut sizes: Vec<_> = [c"r", c"rx", c"ry", c"rot"]
            .into_iter()
            .map(|key| part_unit(part.num(key)))
            .collect();
        for point in part.field(c"pts").children().skip(1) {
            let arm = sub(point.xy(), at);
            sizes.extend([part_unit(arm.x), part_unit(arm.y)]);
        }
        let outline = Self {
            kind: part.text(c"kind").to_owned(),
            text: part.text(c"text").to_owned(),
            sizes,
        };
        Some((outline, at))
    }
}

/// Build definitions in an imported, detached drawing. Walk the source
/// arrays once. Imported layers and text styles are resolved on transfer.
pub(crate) fn collect_detail(
    lib: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    floor: i32,
    name: &CStr,
    keep_origin: bool,
) -> Option<i32> {
    let plan = drawing.view();
    let level = plan.field(c"levels").at(floor).id();
    if level.is_empty() {
        return None;
    }
    let mut content = DetailContent {
        parts: Vec::new(),
        bounds: Bounds::default(),
    };
    for group in [c"cadShapes", c"annotations"] {
        for source in plan.field(group).children().filter(|row| {
            row.is(c"levelId", level) && (group != c"annotations" || row.is(c"kind", c"text"))
        }) {
            if content.parts.len() >= DETAIL_PARTS {
                return None;
            }
            member_bounds(&mut content.bounds, lib, plan, source);
            content.parts.push(source.duplicate()?);
        }
    }
    if !content.bounds.valid {
        return None;
    }
    let origin = if keep_origin {
        V::default()
    } else {
        content.center()
    };
    add_detail_at(drawing, &content, name, origin)
}

fn add_detail(drawing: PlanEdit<'_>, content: &DetailContent, name: &CStr) -> Option<i32> {
    add_detail_at(drawing, content, name, content.center())
}

fn add_detail_at(
    mut drawing: PlanEdit<'_>,
    content: &DetailContent,
    name: &CStr,
    origin: V,
) -> Option<i32> {
    if !allows_rows(drawing.view(), c"cadBlockDefs")
        || drawing.view().field(c"cadBlockDefs").count() >= 4096
    {
        return None;
    }
    let [shapes, texts] = content.local(origin)?;
    let index = drawing.view().field(c"cadBlockDefs").count();
    let mut def = drawing.append_entity(c"cadBlockDefs", None);
    def.set_text(c"name", name);
    def.set_flag(DETAIL, true);
    def.replace(c"shapes", shapes);
    def.replace(c"texts", texts);
    Some(index)
}

fn duplicate_detail(mut drawing: PlanEdit<'_>, source: i32, name: &CStr) -> Option<i32> {
    let defs = drawing.view().field(c"cadBlockDefs");
    let index = defs.count();
    if index >= 4096 {
        return None;
    }
    let mut copy = defs.at(source).duplicate()?;
    copy.edit().unset(c"id");
    copy.edit().unset(c"detailKey");
    copy.edit().set_text(c"name", name);
    copy.edit().set_flag(DETAIL, true);
    drawing.append_entity(c"cadBlockDefs", None).merge(copy);
    Some(index)
}

/// Keep the name and identity, so instances and sheet views stay linked.
fn update_detail(
    lib: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    index: i32,
    content: &DetailContent,
) -> bool {
    let plan = drawing.view();
    let def = plan.field(c"cadBlockDefs").at(index);
    if def.is_null() {
        return false;
    }
    let Some([shapes, texts]) = content.local(content.origin(lib, plan, def)) else {
        return false;
    };
    let mut def = drawing.field(c"cadBlockDefs").into_at(index);
    def.set_flag(DETAIL, true);
    def.replace(c"shapes", shapes);
    def.replace(c"texts", texts);
    true
}

fn editable_size(def: PlanRef<'_>) -> bool {
    let count = def.field(c"shapes").count() as usize + def.field(c"texts").count() as usize;
    (1..=DETAIL_PARTS).contains(&count)
}

/// Place the members of a definition as objects that are not linked to it.
fn place_copy(
    mut drawing: PlanEdit<'_>,
    source: i32,
    level: &CStr,
    at: V,
) -> Option<Vec<PlacedRow>> {
    let plan = drawing.view();
    let def = plan.field(c"cadBlockDefs").at(source);
    if !editable_size(def) || !allows_rows(plan, c"cadShapes") || !allows_rows(plan, c"annotations")
    {
        return None;
    }
    let mut frame = json::Owned::empty_object();
    frame.edit().set_text(c"levelId", level);
    frame.edit().set_point(c"at", at);
    let count = def.field(c"shapes").count() + def.field(c"texts").count();
    let parts = (0..count)
        .map(|i| block_member(def, frame.view(), i).filter(|part| part.view().kind() == OBJECT))
        .collect::<Option<Vec<_>>>()?;
    Some(
        parts
            .into_iter()
            .map(|part| append_part(&mut drawing, part))
            .collect(),
    )
}

const NEW_DETAIL: i32 = 0;
const DETAIL_EXAMPLES: i32 = 1;
/// Definitions follow the commands in the manager's list.
const FIRST_DETAIL: i32 = 2;

fn detail_choices(drawing: PlanRef<'_>, selected: bool) -> Vec<ListChoice> {
    let mut rows = vec![
        ListChoice::new(
            c"New detail from selection",
            if selected {
                c"Save a copy of the selected CAD and text. The originals stay in place."
            } else {
                c"Select CAD objects or text notes on this floor first, up to 4,096 in total."
            },
            NEW_DETAIL,
            selected,
        ),
        ListChoice::new(
            c"Load construction detail examples",
            c"Add the built-in example details to this plan.",
            DETAIL_EXAMPLES,
            true,
        ),
    ];
    rows.extend(definition_choices(drawing, FIRST_DETAIL));
    rows
}

const INSERT_DETAIL: i32 = 0;
const EDIT_DETAIL: i32 = 1;
const UPDATE_DETAIL: i32 = 2;
const RENAME_DETAIL: i32 = 3;
const DUPLICATE_DETAIL: i32 = 4;
const DELETE_DETAIL: i32 = 5;
const PERSONAL_DETAIL: i32 = 6;
const EXPORT_ONE: i32 = 7;

fn detail_actions(selected: bool, editable: bool, unused: bool) -> Vec<ListChoice> {
    let mut actions = vec![
        ListChoice::new(
            c"Insert",
            c"Place a linked instance that follows changes to this detail.",
            INSERT_DETAIL,
            true,
        ),
        ListChoice::new(
            c"Place editable copy",
            if editable {
                c"Place separate CAD objects and text. Change them, then update the detail from the selection."
            } else {
                c"An editable copy can have up to 4,096 shapes and text notes."
            },
            EDIT_DETAIL,
            editable,
        ),
        ListChoice::new(
            c"Update from selection",
            if selected {
                c"Replace this detail with the selected CAD and text."
            } else {
                c"Select CAD objects or text notes on this floor first, up to 4,096 in total."
            },
            UPDATE_DETAIL,
            selected,
        ),
        ListChoice::new(
            c"Rename",
            c"Change the name for all instances and sheet views.",
            RENAME_DETAIL,
            true,
        ),
        ListChoice::new(
            c"Duplicate",
            c"Save a separate copy of this detail under another name.",
            DUPLICATE_DETAIL,
            true,
        ),
        ListChoice::new(
            c"Save to My Details",
            c"Keep a personal copy to reuse in other plans from the Detail Browser.",
            PERSONAL_DETAIL,
            true,
        ),
        ListChoice::new(
            c"Export Detail...",
            c"Share a HomeCraft detail or a full-size DXF drawing.",
            EXPORT_ONE,
            true,
        ),
    ];
    if unused {
        actions.push(ListChoice::new(
            c"Delete unused detail",
            c"Remove this detail. No plan instance or sheet uses it.",
            DELETE_DETAIL,
            true,
        ));
    }
    actions
}

unsafe fn confirm_detail_update(mark: &PropertyMark, key: &CStr) -> bool {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let mut message: Vec<u16> = format!(
        "Replace this detail with the current selection?\n\nPlan instances that will change: {}\nSheet views that will change: {}",
        uses(drawing, key),
        sheet_uses(drawing, key)
    )
    .encode_utf16()
    .chain([0])
    .collect();
    // SAFETY: the message and title outlive the synchronous prompt.
    let answer = unsafe {
        native_prompt(
            app().main.get(),
            message.as_mut_ptr(),
            wide_ptr!("Update CAD Detail"),
            4 | 48 | 256,
        )
    };
    answer == 6 && unsafe { mark.current() }
}

/// What the manager does after a command: close, or list the details
/// again with this definition selected.
enum DetailStep {
    Close,
    List(i32),
}

unsafe fn create_detail(mark: &PropertyMark, content: &DetailContent) -> DetailStep {
    let name = unused_name(
        unsafe { PlanRef::from_raw(plan()) }.field(c"cadBlockDefs"),
        |index| format!("Detail {index}"),
    );
    let Some(name) = (unsafe { ask_name(mark, wide_str!("New CAD Detail"), &name) }) else {
        return DetailStep::Close;
    };
    let added = add_detail(unsafe { PlanEdit::from_raw(plan()) }, content, &name);
    let Some(index) = added else {
        return DetailStep::Close;
    };
    unsafe { changed(true) };
    DetailStep::List(index)
}

unsafe fn detail_action(
    mark: &PropertyMark,
    identity: *mut Json,
    pick: i32,
    content: Option<&DetailContent>,
) -> DetailStep {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(target) = DrawingRow::capture(drawing, c"cadBlockDefs", identity) else {
        return DetailStep::Close;
    };
    if target.locate(drawing) != Some(pick) {
        return DetailStep::Close;
    }
    let def = drawing.field(c"cadBlockDefs").at(pick);
    let key = def.id().to_owned();
    let prompt = ChoicePrompt::new(
        wide_str!("Manage CAD Detail"),
        detail_actions(
            content.is_some(),
            editable_size(def),
            unused_definition(drawing, &key),
        ),
        0,
        wide_str!("Apply"),
    );
    let action = unsafe { prompt.show(null_mut()) };
    if !unsafe { mark.current() } {
        return DetailStep::Close;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(index) = target.locate(drawing) else {
        return DetailStep::Close;
    };
    match action {
        PERSONAL_DETAIL | EXPORT_ONE => {
            use crate::standards::detail_library;
            let result = if action == PERSONAL_DETAIL {
                unsafe { detail_library::save_personal(index) }
            } else {
                unsafe { detail_library::export_index(index) }
            };
            if let Err(message) = result {
                let mut text: Vec<_> = message.encode_utf16().chain([0]).collect();
                unsafe { notice(text.as_mut_ptr()) };
            }
            if !unsafe { mark.current() } {
                return DetailStep::Close;
            }
        }
        INSERT_DETAIL | EDIT_DETAIL => {
            unsafe { begin_insert(&key, action == EDIT_DETAIL) };
            return DetailStep::Close;
        }
        UPDATE_DETAIL => {
            let Some(content) = content else {
                return DetailStep::Close;
            };
            if !unsafe { confirm_detail_update(mark, &key) } {
                return DetailStep::Close;
            }
            let Some(index) = target.locate(unsafe { PlanRef::from_raw(plan()) }) else {
                return DetailStep::Close;
            };
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            let drawing = unsafe { PlanEdit::from_raw(plan()) };
            if !update_detail(library, drawing, index, content) {
                return DetailStep::Close;
            }
            unsafe { changed(true) };
        }
        RENAME_DETAIL => unsafe { rename_block(mark, target, wide_str!("Rename CAD Detail")) },
        DUPLICATE_DETAIL => {
            let defs = drawing.field(c"cadBlockDefs");
            let old = defs.at(index).text(c"name").to_string_lossy();
            let name = unused_name(defs, |i| match i {
                1 => format!("{old} copy"),
                _ => format!("{old} copy {i}"),
            });
            let title = wide_str!("Duplicate CAD Detail");
            let Some(name) = (unsafe { ask_name(mark, title, &name) }) else {
                return DetailStep::Close;
            };
            let Some(index) = target.locate(unsafe { PlanRef::from_raw(plan()) }) else {
                return DetailStep::Close;
            };
            let copy = duplicate_detail(unsafe { PlanEdit::from_raw(plan()) }, index, &name);
            let Some(copy) = copy else {
                return DetailStep::Close;
            };
            unsafe { changed(true) };
            return DetailStep::List(copy);
        }
        DELETE_DETAIL if unused_definition(drawing, &key) => {
            unsafe { PlanEdit::from_raw(plan()) }
                .field(c"cadBlockDefs")
                .remove(index);
            unsafe { changed(true) };
        }
        _ => {}
    }
    DetailStep::List(index)
}

/// Manage the reusable details of the active plan. Details share their
/// definitions with CAD blocks, so instances and sheet views stay live.
///
/// # Safety
/// Run on the editor thread with a live drawing and catalog. No borrow of
/// the drawing may span this call, which opens dialogs and edits the plan.
pub(crate) unsafe fn manage_details() {
    if visiting_specs() || !on_editor_thread() {
        return;
    }
    let mut selected = None;
    loop {
        let Some(mark) = (unsafe { PropertyMark::capture() }) else {
            return;
        };
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let selection = (0..selection_count()).map(|i| selected_at(i));
        let content = DetailContent::read(library, drawing, app().level.get(), selection);
        // Addresses are only compared, as in the block manager.
        let identities: Vec<_> = drawing
            .field(c"cadBlockDefs")
            .children()
            .map(|row| row.as_ptr().cast_mut())
            .collect();
        let entries = detail_choices(drawing, content.is_some());
        let focus = selected.map_or_else(
            || match (&content, identities.is_empty()) {
                (Some(_), _) => NEW_DETAIL,
                (None, true) => DETAIL_EXAMPLES,
                (None, false) => FIRST_DETAIL,
            },
            |index: i32| (index + FIRST_DETAIL).min(entries.len() as i32 - 1),
        );
        let prompt = ChoicePrompt::new(
            wide_str!("CAD Detail Management"),
            entries,
            focus,
            wide_str!("Manage"),
        );
        let pick = unsafe { prompt.show(null_mut()) };
        if pick < 0 || !unsafe { mark.current() } {
            return;
        }
        let step = match (pick, &content) {
            (NEW_DETAIL, Some(content)) => unsafe { create_detail(&mark, content) },
            (NEW_DETAIL, None) => return,
            (DETAIL_EXAMPLES, _) => {
                let _ = unsafe { crate::details::install_examples() };
                DetailStep::List(identities.len() as i32)
            }
            _ => {
                let index = pick - FIRST_DETAIL;
                let Some(&identity) = identities.get(index as usize) else {
                    return;
                };
                unsafe { detail_action(&mark, identity, index, content.as_ref()) }
            }
        };
        match step {
            DetailStep::Close => return,
            DetailStep::List(index) => selected = Some(index),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_block_command(cmd: i32) -> bool {
    if cmd == CAD_MAKE_BLOCK {
        if !cad_make_block().is_null() {
            changed(true);
        } else {
            notice(wide_ptr!(
                "Select at least two CAD shapes or text notes on this floor."
            ));
        }
    } else if cmd == CAD_EXPLODE {
        if !explode_selection() {
            notice(wide_ptr!(
                "Select CAD blocks with up to 4,096 members in total."
            ));
        }
    } else if cmd == CAD_BLOCKS || cmd == CAD_INSERT_BLOCK {
        block_manager(cmd == CAD_INSERT_BLOCK);
    } else {
        return false;
    }
    return true;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawing() -> json::Owned {
        json::Owned::from_bytes(br#"{"levels":[{"id":"floor"}],"cadBlocks":[{"id":"a","levelId":"floor","def":"d","at":{"x":1,"y":2}},{"id":"b","levelId":"floor","def":"d","at":{"x":11,"y":12}}],"cadBlockDefs":[{"id":"d","name":"Block 1","shapes":[{"kind":"line","pts":[{"x":2,"y":1},{"x":5,"y":1}]}],"texts":[{"kind":"text","text":"Test","at":{"x":7,"y":2}}]}]}"#).unwrap()
    }

    #[test]
    fn checked_members_are_detached_and_invalid_indexes_have_no_result() {
        let mut plan = drawing();
        let block = plan.view().field(c"cadBlocks").at(0);
        let def = definition(plan.view(), block);
        for i in [i32::MIN, -1, 2, i32::MAX] {
            assert!(block_member(def, block, i).is_none());
        }
        let first = block_member(def, block, 0).unwrap();
        let second = block_member(def, block, 1).unwrap();
        plan.edit().unset(c"cadBlockDefs");
        plan.edit().unset(c"cadBlocks");
        assert_eq!(first.view().field(c"pts").at(1).num(c"x"), 6.);
        assert_eq!(second.view().point(c"at").y, 4.);
    }

    #[test]
    fn expansion_rejects_stale_duplicate_stretched_and_oversized_selections() {
        let mut drawing = drawing();
        let blocks = drawing.view().field(c"cadBlocks");
        let a = blocks.at(0).as_ptr().cast_mut();
        let b = blocks.at(1).as_ptr().cast_mut();
        let check = |p: PlanRef<'_>, ids: [*mut Json; 2]| {
            BlockExpansion::prepare(PlanRef::empty(), p, ids.into_iter(), true)
        };
        assert!(check(drawing.view(), [a, a]).is_err());
        drawing
            .edit()
            .field(c"cadBlocks")
            .at(1)
            .set_number(c"sx", 3.);
        assert!(matches!(
            check(drawing.view(), [a, b]),
            Err(ExpansionError::Stretched)
        ));
        drawing.edit().field(c"cadBlocks").at(1).unset(c"sx");
        let mut def = drawing.edit().into_field(c"cadBlockDefs").into_at(0);
        let mut shapes = def.field(c"shapes");
        for _ in 0..2047 {
            shapes.append_owned(json::Owned::empty_object());
        }
        let stamp = drawing.view().stamp(0);
        assert!(check(drawing.view(), [a, b]).is_err());
        assert_eq!(drawing.view().stamp(0), stamp);
        drawing.edit().field(c"cadBlocks").remove(1);
        assert!(check(drawing.view(), [a, b]).is_err());
    }

    #[test]
    fn selected_parts_are_replaced_in_original_order_and_keep_floor_and_layers() {
        let mut drawing = drawing();
        let rows = drawing.view().field(c"cadBlocks");
        let ids = [1, 0].map(|i| rows.at(i).as_ptr().cast_mut());
        let parts =
            BlockExpansion::prepare(PlanRef::empty(), drawing.view(), ids.into_iter(), true)
                .ok()
                .unwrap();
        let added = parts.apply(PlanRef::empty(), drawing.edit());
        assert_eq!(added.len(), 4);
        assert_eq!(drawing.view().field(c"cadBlocks").count(), 0);
        let shapes = drawing.view().field(c"cadShapes");
        assert_eq!(shapes.at(0).field(c"pts").at(0).num(c"x"), 13.);
        assert_eq!(shapes.at(1).field(c"pts").at(0).num(c"x"), 3.);
        assert_eq!(shapes.at(0).text(c"levelId"), c"floor");
        let key =
            std::ffi::CString::new(format!("cadShapes:{}", shapes.at(1).id().to_string_lossy()))
                .unwrap();
        drawing
            .edit()
            .ensure_object(c"objectLayers")
            .set_text(&key, c"user:details");
        let index = combine_block(
            PlanRef::empty(),
            drawing.edit(),
            0,
            [added[0], added[2]].into_iter(),
        )
        .unwrap();
        assert_eq!(index, 0);
        assert_eq!(drawing.view().field(c"cadShapes").count(), 0);
        let def = drawing.view().field(c"cadBlockDefs").at(1);
        assert_eq!(def.text(c"name"), c"Block 2");
        assert_eq!(def.field(c"shapes").at(0).text(c"layer"), c"user:details");
        assert_eq!(drawing.view().field(c"annotations").count(), 2);
    }

    fn select(plan: PlanRef<'_>, rows: &[(&CStr, i32)]) -> Option<DetailContent> {
        let ids: Vec<_> = rows
            .iter()
            .map(|&(group, i)| plan.field(group).at(i).as_ptr().cast_mut())
            .collect();
        DetailContent::read(PlanRef::empty(), plan, 0, ids.into_iter())
    }

    #[test]
    fn details_copy_the_selection_without_changing_it() {
        let mut plan = json::Owned::from_bytes(br#"{"levels":[{"id":"floor"},{"id":"up"}],"objectLayers":{"cadShapes:s":"user:details"},"walls":[{"id":"w","levelId":"floor"}],"cadShapes":[{"id":"s","levelId":"floor","kind":"line","pts":[{"x":10,"y":4},{"x":14,"y":4}]},{"id":"t","levelId":"up","kind":"line","pts":[{"x":0,"y":0},{"x":4,"y":0}]}]}"#).unwrap();
        assert!(select(plan.view(), &[]).is_none());
        assert!(select(plan.view(), &[(c"cadShapes", 1)]).is_none());
        assert!(select(plan.view(), &[(c"cadShapes", 0), (c"walls", 0)]).is_none());
        let content = select(plan.view(), &[(c"cadShapes", 0)]).unwrap();
        let shapes = plan.view().field(c"cadShapes").stamp(0);
        assert_eq!(add_detail(plan.edit(), &content, c"Sill"), Some(0));
        assert_eq!(plan.view().field(c"cadShapes").stamp(0), shapes);
        assert!(!plan.view().has(c"cadBlocks"));
        let def = plan.view().field(c"cadBlockDefs").at(0);
        let part = def.field(c"shapes").at(0);
        assert_eq!(def.text(c"name"), c"Sill");
        assert_eq!(part.text(c"layer"), c"user:details");
        assert_eq!(part.field(c"pts").at(0).num(c"x"), -2.);
        assert!(!part.has(c"id") && !part.has(c"levelId"));
        assert!(def.flag(c"detail"));
    }

    #[test]
    fn duplicates_are_independent_and_names_do_not_repeat() {
        let mut plan = drawing();
        plan.edit().field(c"cadBlockDefs").at(0).set_text(c"detailKey", c"example");
        assert_eq!(duplicate_detail(plan.edit(), 0, c"Other"), Some(1));
        assert_eq!(duplicate_detail(plan.edit(), 9, c"Other"), None);
        let defs = plan.view().field(c"cadBlockDefs");
        assert_eq!(defs.count(), 2);
        assert_eq!(defs.at(1).text(c"name"), c"Other");
        assert!(!defs.at(1).has(c"detailKey"));
        assert!(!defs.at(1).id().is_empty() && defs.at(1).id() != defs.at(0).id());
        assert!(defs
            .at(0)
            .field(c"shapes")
            .same_value(defs.at(1).field(c"shapes")));
        assert_eq!(uses(plan.view(), defs.at(1).id()), 0);
        assert_eq!(block_name(defs), c"Block 2");
    }

    #[test]
    fn moved_and_edited_copies_keep_the_original_origin() {
        let mut plan = json::Owned::from_bytes(br#"{"levels":[{"id":"floor"}],"cadBlockDefs":[{"id":"d","name":"D","shapes":[{"kind":"line","pts":[{"x":2,"y":1},{"x":5,"y":1}]},{"kind":"line","pts":[{"x":2,"y":3},{"x":5,"y":3}]},{"kind":"circle","r":2,"pts":[{"x":9,"y":9}]}],"texts":[]}]}"#).unwrap();
        let rows = place_copy(plan.edit(), 0, c"floor", v(100.3, 50.7)).unwrap();
        assert_eq!(rows.len(), 3);
        let id = plan.view().field(c"cadBlockDefs").at(0).id().to_owned();
        // Extend the detail far to one side, so its center moves.
        let mut added = plan.edit().into_new_entity(c"cadShapes", Some(c"floor"));
        added.set_text(c"kind", c"line");
        added.replace(c"pts", owned_ring([v(100.3, 50.7), v(400.3, 50.7)]));
        let all: Vec<_> = (0..4).map(|i| (c"cadShapes", i)).collect();
        let content = select(plan.view(), &all).unwrap();
        assert!(update_detail(PlanRef::empty(), plan.edit(), 0, &content));
        let def = plan.view().field(c"cadBlockDefs").at(0);
        assert_eq!(def.id(), id.as_c_str());
        assert_eq!(def.text(c"name"), c"D");
        let shapes = def.field(c"shapes");
        assert_eq!(shapes.count(), 4);
        for (i, want) in [v(2., 1.), v(2., 3.), v(9., 9.), v(0., 0.)]
            .into_iter()
            .enumerate()
        {
            assert!(dist(shapes.at(i as i32).field(c"pts").at(0).xy(), want) < 1e-9);
        }
        assert_eq!(plan.view().field(c"cadShapes").count(), 4);
    }

    #[test]
    fn unrelated_updates_keep_the_center_of_the_detail() {
        let mut plan = json::Owned::from_bytes(br#"{"levels":[{"id":"floor"}],"cadShapes":[{"id":"s","levelId":"floor","kind":"circle","r":3,"pts":[{"x":70,"y":80}]}],"cadBlockDefs":[{"id":"d","shapes":[{"kind":"line","pts":[{"x":2,"y":1},{"x":6,"y":1}]}]}]}"#).unwrap();
        let content = select(plan.view(), &[(c"cadShapes", 0)]).unwrap();
        assert!(update_detail(PlanRef::empty(), plan.edit(), 0, &content));
        assert!(!update_detail(PlanRef::empty(), plan.edit(), 5, &content));
        let shape = plan
            .view()
            .field(c"cadBlockDefs")
            .at(0)
            .field(c"shapes")
            .at(0);
        assert!(dist(shape.field(c"pts").at(0).xy(), v(4., 1.)) < 1e-9);
    }

    #[test]
    fn details_flatten_selected_instances() {
        let plan = drawing();
        let content = select(plan.view(), &[(c"cadBlocks", 1), (c"cadBlocks", 1)]).unwrap();
        assert_eq!(content.parts.len(), 2);
        let def = plan.view().field(c"cadBlockDefs").at(0);
        let origin = content.origin(PlanRef::empty(), plan.view(), def);
        assert!(dist(origin, v(11., 12.)) < 1e-9);
    }

    #[test]
    fn editable_copies_are_unlinked_and_bounded() {
        let mut plan = drawing();
        let rows = place_copy(plan.edit(), 0, c"floor", v(10., 20.)).unwrap();
        assert_eq!(rows.len(), 2);
        let shape = rows[0].view(plan.view());
        let text = rows[1].view(plan.view());
        assert_eq!(shape.field(c"pts").at(0).num(c"x"), 12.);
        assert_eq!(text.point(c"at").y, 22.);
        assert!(shape.is(c"levelId", c"floor") && !shape.id().is_empty());
        assert_eq!(uses(plan.view(), c"d"), 2);
        let mut def = plan.edit().into_field(c"cadBlockDefs").into_at(0);
        let mut shapes = def.field(c"shapes");
        for _ in 0..DETAIL_PARTS {
            shapes.append_owned(json::Owned::empty_object());
        }
        let before = plan.view().stamp(0);
        assert!(place_copy(plan.edit(), 0, c"floor", v(0., 0.)).is_none());
        assert!(place_copy(plan.edit(), 7, c"floor", v(0., 0.)).is_none());
        assert_eq!(plan.view().stamp(0), before);
    }

    #[test]
    fn sheet_views_protect_a_definition() {
        let mut plan = json::Owned::from_bytes(br#"{"cadBlockDefs":[{"id":"a"},{"id":"b"},{"id":"c"},{}],"layout":{"master":[{"detailId":"a"}],"sheets":[{"items":[{"detailId":"a"},{"kind":"text"}]},{"items":[{"detailId":"b"}]}]}}"#).unwrap();
        let view = plan.view();
        assert_eq!(sheet_uses(view, c"a"), 2);
        assert_eq!(sheet_uses(view, c"b"), 1);
        assert_eq!(sheet_uses(view, c""), 0);
        assert!(!unused_definition(view, c"a") && !unused_definition(view, c"b"));
        assert!(unused_definition(view, c"c"));
        plan.edit().unset(c"layout");
        assert!(unused_definition(plan.view(), c"a"));
    }

    #[test]
    fn renaming_updates_only_untouched_titles_of_its_own_views() {
        let mut plan = json::Owned::from_bytes(br#"{"cadBlockDefs":[{"id":"a","name":"Sill"},{"id":"b","name":"Sill"}],"layout":{"master":[{"detailId":"a","title":"Sill"}],"sheets":[{"items":[{"detailId":"a","title":"Sill"},{"detailId":"a","title":"Sill at porch"},{"detailId":"b","title":"Sill"},{"title":"Sill"},{"detailId":"a"}]},{"items":[{"detailId":"a","title":"Sill"}]}]}}"#).unwrap();
        rename_definition(plan.edit(), 0, c"Eave");
        let layout = plan.view().field(c"layout");
        let defs = plan.view().field(c"cadBlockDefs");
        assert_eq!(defs.at(0).text(c"name"), c"Eave");
        assert_eq!(defs.at(1).text(c"name"), c"Sill");
        assert_eq!(layout.field(c"master").at(0).text(c"title"), c"Eave");
        let sheets = layout.field(c"sheets");
        let titles: Vec<_> = sheets
            .at(0)
            .field(c"items")
            .children()
            .map(|item| item.text(c"title"))
            .collect();
        assert_eq!(titles, [c"Eave", c"Sill at porch", c"Sill", c"Sill", c""]);
        assert!(!sheets.at(0).field(c"items").at(4).has(c"title"));
        let other = sheets.at(1).field(c"items").at(0);
        assert_eq!(other.text(c"title"), c"Eave");
    }
}
