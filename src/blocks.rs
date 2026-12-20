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

fn insert_block(mut drawing: PlanEdit<'_>, key: &CStr, level: &CStr, q: V) -> Option<i32> {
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

fn block_name(defs: PlanRef<'_>) -> CString {
    let names: std::collections::HashSet<_> =
        defs.children().map(|row| row.text(c"name")).collect();
    for index in 1..=names.len() + 1 {
        let name = CString::new(format!("Block {index}")).unwrap();
        if !names.contains(name.as_c_str()) {
            return name;
        }
    }
    unreachable!("more block names than definitions")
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
        for mut item in self.parts {
            let key = Self::collection(item.view());
            let mut row = drawing.append_entity(key, Some(item.view().text(c"levelId")));
            item.edit().unset(c"id");
            item.edit().unset(c"levelId");
            row.merge(item);
            added.push(row.as_mut_ptr());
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
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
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
    drawing
        .field(c"cadBlockDefs")
        .at(def)
        .set_text(c"name", name);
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
    if target
        .locate(unsafe { PlanRef::from_raw(plan()) })
        .is_none()
    {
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

fn definition_choices(drawing: PlanRef<'_>) -> Vec<ListChoice> {
    let defs = drawing.field(c"cadBlockDefs");
    (0..defs.count())
        .map(|i| {
            let definition = defs.at(i);
            let detail = CString::new(format!(
                "{} shapes, {} text notes, {} instances",
                definition.field(c"shapes").count(),
                definition.field(c"texts").count(),
                uses(drawing, definition.id())
            ))
            .expect("counts are numeric");
            ListChoice::new(definition.text(c"name"), &detail, i, true)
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

unsafe fn rename_block(mark: &PropertyMark, target: DrawingRow) {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(index) = target.locate(drawing) else {
        return;
    };
    let Some(mut draft) = drawing.field(c"cadBlockDefs").at(index).duplicate() else {
        return;
    };
    let mut form = PropertyForm::new(wide_str!("Rename CAD Block"));
    form.add(
        PropertyTarget::Item,
        draft.view(),
        c"name",
        wide_str!("Name"),
        LABEL,
    );
    if !unsafe { form.edit_private(draft.edit()) } || !unsafe { mark.current() } {
        return;
    }
    let Some(index) = target.locate(unsafe { PlanRef::from_raw(plan()) }) else {
        return;
    };
    let Some(name) = checked_block_name(draft.view().text(c"name")) else {
        unsafe { notice(wide_ptr!("Enter a block name.")) };
        return;
    };
    unsafe { PlanEdit::from_raw(plan()) }
        .field(c"cadBlockDefs")
        .at(index)
        .set_text(c"name", &name);
    unsafe { changed(true) };
}

unsafe fn block_manager(insert: bool) {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let entries = definition_choices(drawing);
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
        let prompt = block_actions(uses(drawing, &key) == 0);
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
        0 => {
            let mut options = json::Owned::empty_object();
            options.edit().set_text(c"def", &key);
            unsafe { begin_variant(LINE_TOOL, CAD_INSERT_BLOCK, Some(options)) };
        }
        1 => unsafe { rename_block(&mark, target) },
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
        3 if uses(drawing, &key) == 0 => {
            unsafe { PlanEdit::from_raw(plan()) }
                .field(c"cadBlockDefs")
                .remove(index);
            unsafe { changed(true) };
        }
        _ => {}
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
}
