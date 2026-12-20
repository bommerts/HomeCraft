use crate::*;
use std::ffi::{CStr, CString};
use std::{cell::RefCell, rc::Rc};

/// The triangle sink is independent of any visible preview. No view or
/// drawing pointer is required to extend the measured bounds.
#[derive(Default)]
struct PreviewExtent {
    ground: Bounds,
    low: f64,
    high: f64,
}

impl PreviewExtent {
    fn triangle(&mut self, vertices: [V3; 3]) {
        for q in vertices {
            if !(q.x + q.y + q.z).is_finite() {
                continue;
            }
            if !self.ground.valid {
                self.low = q.y;
                self.high = q.y;
            }
            self.low = fmin(self.low, q.y);
            self.high = fmax(self.high, q.y);
            grow(&mut self.ground, v(q.x, q.z));
        }
    }
}

/// # Safety
/// The synchronous scene builder supplies the private measurement record
/// for one triangle at a time. This callback never dispatches more work.
unsafe extern "C" fn measure_preview(ctx: *mut c_void, a: V3, b: V3, c: V3, _rgb: u32) {
    if let Some(extent) = unsafe { ctx.cast::<PreviewExtent>().as_mut() } {
        extent.triangle([a, b, c]);
    }
}

/// # Safety
/// A non-null preview is initialized, writable and owns both roots. There
/// are no outstanding readers. Null the fields before releasing storage.
#[no_mangle]
pub unsafe extern "C" fn preview_dispose(p: *mut SpecPreview) {
    let Some(preview) = (unsafe { p.as_mut() }) else {
        return;
    };
    let plan = std::mem::take(&mut preview.plan);
    let hosts = std::mem::take(&mut preview.hosts);
    unsafe {
        drop(plan);
        if hosts != plan {
            drop(hosts);
        }
    }
}

fn initial_rotation(plan: PlanRef) -> f64 {
    let item = plan.field(c"objects").at(0);
    let wall = plan.field(c"walls").at(0);
    if !item.is_null() {
        item.num(c"rotation")
    } else if !wall.is_null() {
        let direction = wall.direction();
        atan2(direction.y, direction.x)
    } else {
        0.
    }
}

fn reset_view(view: &mut SpecPreview, rotation: f64) {
    view.pan = v(0., 0.);
    view.scale = 1.;
    view.yaw = atan(0.8) - rotation;
    view.pitch = atan2(0.55, hypot(1., 0.8));
}

/// # Safety
/// A non-null preview must be writable and its optional plan readable.
#[no_mangle]
pub unsafe extern "C" fn preview_reset(p: *mut SpecPreview) {
    if let Some(preview) = unsafe { p.as_mut() } {
        let rotation = initial_rotation(unsafe { PlanRef::from_raw(preview.plan) });
        reset_view(preview, rotation);
    }
}

fn room_section(
    library: PlanRef,
    model: PlanRef,
    faces: FaceView,
    index: i32,
    level: i32,
    peak: f64,
) -> RoomSection {
    let Some(room) = faces.room(index) else {
        return RoomSection::default();
    };
    let levels = model.field(c"levels");
    let floor = levels.at(level);
    let above = levels.at(level.saturating_add(1));
    let tag = model.field(c"roomTags").resolve_child(room.tag);
    let ceiling = tag.field(c"ceiling");
    let kind = RoomProfiles::new(library, library, model).kind(tag);
    let shape = if matches!(kind.to_bytes(), b"exterior" | b"attic") {
        c"none"
    } else {
        ceiling.text(c"type")
    };
    let base = floor.num(c"elevation");
    let finish = tag.field(c"structure").number(c"floorFinish", 0.75);
    let height = ceiling_for_room(model, faces, index, floor.num(c"height"));
    RoomSection {
        valid: true,
        below: level > 0,
        above: !above.is_null(),
        type_: fixed_text(if shape.is_empty() { c"flat" } else { shape }),
        base,
        floor: floor_adjustment(tag),
        floor_finish: finish,
        slab: if level > 0 {
            fmax(0., floor.num(c"floorThickness") - finish)
        } else {
            4.
        },
        ceiling: if peak > 0. {
            fmin(peak, height)
        } else {
            height
        },
        finish: ceiling.number(c"finish", 0.5),
        depth: FramingStock::joist(model, floor, true).depth(),
        peak: if peak > 0. { peak } else { height },
        upper: above.num(c"elevation") - base,
        platform: fmax(1., above.num(c"floorThickness")),
        drop: if shape == c"tray" {
            ceiling.number(c"trayRise", 12.)
        } else {
            ceiling.number(c"beamDepth", 6.)
        },
    }
}

/// Identity lookups always start at a current owner. The trial model has
/// its own tags and walls, so it is matched by ID or room position.
struct PreviewSelection<'a> {
    plan: PlanRef<'a>,
    temporary: PlanRef<'a>,
    member: PlanRef<'a>,
    faces: FaceView<'a>,
    level: &'a CStr,
    keys: &'a [*mut Json],
}

impl<'a> PreviewSelection<'a> {
    fn resolve(&self, key: *mut Json) -> Option<(&'static CStr, PlanRef<'a>)> {
        if key.is_null() {
            return None;
        }
        if let Some((group, _, row)) = stored_entity(self.plan, key) {
            return Some((group, row));
        }
        let room = self.temporary.field(c"roomTags").resolve_child(key);
        if !room.is_null() {
            return Some((c"roomTags", room));
        }
        (key == self.member.as_ptr().cast_mut()).then_some((c"", self.member))
    }

    fn selected_room(&self, point: V) -> bool {
        let Some(room) = self.faces.room(self.faces.room_at(point)) else {
            return false;
        };
        let tag = if room.tag.is_null() {
            temporary_at(self.temporary, self.level, room.label)
        } else {
            self.plan.field(c"roomTags").resolve_child(room.tag)
        };
        !tag.is_null() && self.keys.contains(&tag.as_ptr().cast_mut())
    }
}

/// A true ID includes the row and its children. A false one keeps a host
/// required by another row without bringing along every opening.
struct PreviewParts {
    ids: json::Owned,
    hosts: json::Owned,
    rooms: bool,
    terrain: bool,
    foundation: bool,
    generated: bool,
    framing: bool,
    roof: bool,
    unpainted: Vec<CString>,
}

impl PreviewParts {
    fn keep(&mut self, id: &CStr) {
        if !id.is_empty() && !self.ids.view().has(id) {
            self.ids.edit().set_flag(id, false);
        }
    }

    fn include_foundation(&mut self, model: PlanRef) {
        self.foundation = true;
        self.generated = matches!(
            model.field(c"foundation").text(c"type").to_bytes(),
            b"piers" | b"slab"
        );
        let level = if self.generated {
            first_site_floor(model)
        } else {
            support_level(model)
        };
        for group in [c"walls", c"roomTags", c"slabs"] {
            for row in model.field(group).children() {
                if row.is(c"levelId", level.id()) && (group != c"slabs" || row.flag(c"hole")) {
                    self.ids.edit().set_flag(row.id(), !self.generated);
                }
            }
        }
    }

    fn collect(selection: &PreviewSelection, model: PlanRef, library: PlanRef) -> Self {
        let mut parts = Self {
            ids: json::Owned::empty_object(),
            hosts: json::Owned::empty_object(),
            rooms: false,
            terrain: false,
            foundation: false,
            generated: false,
            framing: false,
            roof: false,
            unpainted: Vec::new(),
        };
        for &key in selection.keys {
            let Some((group, row)) = selection.resolve(key) else {
                continue;
            };
            match group.to_bytes() {
                b"roomTags" => parts.rooms = true,
                b"foundation" => parts.include_foundation(model),
                b"terrain" | b"points" | b"lines" | b"breaks" | b"modifiers" => {
                    parts.terrain = true
                }
                b"framingMembers" => parts.framing = true,
                _ => {}
            }
            if !row.id().is_empty() {
                parts.ids.edit().set_flag(row.id(), true);
            }
            if row.has(c"curve") {
                let curve = row.field(c"curve").id();
                for wall in model.field(c"walls").children() {
                    if wall.field(c"curve").is(c"id", curve) {
                        parts.ids.edit().set_flag(wall.id(), true);
                    }
                }
            }
            if row.has(c"wallId") {
                let wall = row.text(c"wallId");
                parts.keep(wall);
                if group == c"openings" {
                    parts.hosts.edit().set_flag(wall, true);
                }
            }
            for field in [c"from", c"to", c"planeId", c"dormerId"] {
                parts.keep(row.text(field));
            }
        }
        let finishes = SurfaceLookup {
            plan: model,
            library,
            loaded: library,
        };
        for group in [c"dormers", c"skylights"] {
            for child in model.field(group).children() {
                let parent = child.text(c"planeId");
                if !parts.ids.view().has(child.id()) && !parts.ids.view().flag(parent) {
                    continue;
                }
                parts.keep(child.id());
                parts.keep(parent);
                parts.roof = true;
                if group == c"dormers"
                    && finishes.override_for(child, c"walls").is_empty()
                    && child.is(c"levelId", selection.level)
                {
                    if let Some(slot) = paint_key(child.id(), c"walls") {
                        parts.unpainted.push(slot);
                    }
                }
            }
        }
        parts
    }

    fn include_rooms(
        &mut self,
        model: PlanRef,
        selection: &PreviewSelection,
        faces: FaceView,
        flat: &mut Bounds,
    ) -> Option<i32> {
        let walls = model.field(c"walls");
        let tags = model.field(c"roomTags");
        let mut section = None;
        for (i, room) in faces.rooms().iter().enumerate() {
            let tag = tags.resolve_child(room.tag);
            if (tag.is_null() || !self.ids.view().has(tag.id()))
                && !selection.selected_room(room.label)
            {
                continue;
            }
            let Ok(index) = i32::try_from(i) else {
                break;
            };
            if selection.keys.len() == 1 {
                section = Some(index);
            }
            for edge in faces.boundary(index) {
                let wall = walls.resolve_child(edge.wall);
                if !wall.is_null() {
                    self.ids.edit().set_flag(wall.id(), true);
                }
            }
            for &corner in faces.corners(index) {
                grow(flat, corner);
            }
        }
        section
    }

    fn display(&self, mut model: PlanEdit) {
        if !self.terrain {
            model.unset(c"terrain");
        }
        let mut foundation = model.field(c"foundation");
        if !self.foundation
            && matches!(
                foundation.view().text(c"type").to_bytes(),
                b"slab" | b"piers"
            )
        {
            foundation.set_flag(c"built", false);
        }
        for field in [
            c"objectLayers",
            c"activeLayerSet",
            c"renderViews",
            c"rendering",
        ] {
            model.unset(field);
        }
        model.replace(c"layers3d", json::Owned::empty_object());
        let mut show = model.field(c"layers3d");
        if self.generated {
            for layer in [c"walls", c"floors", c"ceilings"] {
                show.set_flag(layer, false);
            }
        }
        show.set_flag(c"plumbing", true);
        show.set_flag(c"hvac", true);
        show.set_flag(c"framing", self.framing);
    }
}

/// A preview owns a detached model, including its list of opening hosts.
/// Ownership reaches the C representation only at an exported boundary.
pub(crate) struct PreviewDrawing {
    pub(crate) model: json::Owned,
    pub(crate) hosts: Option<json::Owned>,
}

impl PreviewDrawing {
    pub(crate) fn new(model: json::Owned, hosts: json::Owned) -> Self {
        Self {
            model,
            hosts: Some(hosts),
        }
    }

    fn native_view(&mut self, view: SpecPreview) -> SpecPreview {
        SpecPreview {
            plan: self.model.as_mut_ptr(),
            hosts: self
                .hosts
                .as_mut()
                .map_or(null_mut(), json::Owned::as_mut_ptr),
            ..view
        }
    }

    /// # Safety
    /// The library and active selection stay readable on the editor thread.
    pub(crate) unsafe fn measure(&mut self, view: &mut SpecPreview) -> bool {
        let mut record = self.native_view(*view);
        let ready = unsafe { measure_model(&mut record) };
        *view = SpecPreview {
            plan: null_mut(),
            hosts: null_mut(),
            ..record
        };
        ready
    }

    /// # Safety
    /// The destination is an exclusive initialized native preview. Its old
    /// roots are detached from these new, independently owned roots.
    pub(crate) unsafe fn publish(self, preview: *mut SpecPreview, view: SpecPreview) {
        if preview.is_null() {
            return;
        }
        unsafe {
            preview_dispose(preview);
            preview.write(SpecPreview {
                plan: self.model.into_raw(),
                hosts: self.hosts.map_or(null_mut(), json::Owned::into_raw),
                ..view
            });
        }
    }
}

/// A UI frame copies its view settings and holds a share of the scene.
/// Replacing the visible selection can retire a scene during a paint, but
/// cannot release its drawing until the last frame has returned.
#[derive(Clone, Default)]
pub(crate) struct ModelPreview {
    pub(crate) view: SpecPreview,
    drawing: Option<Rc<RefCell<PreviewDrawing>>>,
    rotation: f64,
    ready: bool,
}

impl ModelPreview {
    pub(crate) fn new(drawing: PreviewDrawing, view: SpecPreview, ready: bool) -> Self {
        let rotation = initial_rotation(drawing.model.view());
        // Raw addresses are only furnished to synchronous native calls.
        let view = SpecPreview {
            plan: null_mut(),
            hosts: null_mut(),
            ..view
        };
        Self {
            view,
            drawing: Some(Rc::new(RefCell::new(drawing))),
            rotation,
            ready,
        }
    }

    /// # Safety
    /// The selection and editor resources remain live during preparation.
    pub(crate) unsafe fn selected(model: json::Owned, mut view: SpecPreview) -> Self {
        let (scene, ready) = unsafe { PreviewDrawing::selected(model, &mut view) };
        Self::new(scene, view, ready)
    }

    pub(crate) fn ready(&self) -> bool {
        self.ready
    }

    pub(crate) fn reset(&mut self) {
        reset_view(&mut self.view, self.rotation);
    }

    pub(crate) fn room(&self, id: &CStr) -> Option<json::Owned> {
        let scene = self.drawing.as_ref()?.try_borrow().ok()?;
        scene
            .model
            .view()
            .field(c"roomTags")
            .find_id(id)
            .duplicate()
    }

    /// # Safety
    /// The editor thread and DC belong to this paint. Use a local frame
    /// when the window can release or replace its preview during drawing.
    pub(crate) unsafe fn paint(&self, dc: *mut c_void, rect: tagRECT) -> bool {
        let Some(drawing) = &self.drawing else {
            return false;
        };
        let Ok(mut scene) = drawing.try_borrow_mut() else {
            return false;
        };
        // SAFETY: this frame owns both roots. Recursive paints of this
        // model cannot bind it again until its editor has been restored.
        unsafe { paint_spec_preview(scene.native_view(self.view), dc, rect) }
    }
}

/// # Safety
/// On the editor thread the caller transfers detached model and host
/// roots to an exclusive initialized preview, even if measurement fails.
/// Invalid or already-owned inputs are rejected without a transfer.
#[no_mangle]
pub unsafe extern "C" fn preview_scene(
    p: *mut SpecPreview,
    model: *mut Json,
    hosts: *mut Json,
) -> bool {
    if !editor_available() || p.is_null() || model.is_null() || model == hosts {
        return false;
    }
    let prior = unsafe { *p };
    let owned = [plan(), prior.plan, prior.hosts];
    if owned.contains(&model) || (!hosts.is_null() && owned.contains(&hosts)) {
        return false;
    }
    let Some(model) = (unsafe { json::Owned::take_root(model) }) else {
        return false;
    };
    let mut drawing = PreviewDrawing {
        model,
        hosts: unsafe { json::Owned::take_root(hosts) },
    };
    let mut view = SpecPreview::default();
    let ready = unsafe { drawing.measure(&mut view) };
    unsafe { drawing.publish(p, view) };
    ready
}

impl PreviewDrawing {
    /// # Safety
    /// The editor owns the current drawing and its room graph and catalog
    /// for this synchronous read. Only the detached trial model is edited.
    pub(crate) unsafe fn selected(mut model: json::Owned, view: &mut SpecPreview) -> (Self, bool) {
        let library = scene_library();
        let level = app().level.get();
        let keys: Vec<_> = (0..selection_count()).map(|i| selected_at(i)).collect();
        // SAFETY: temporary references and the current graph stay with
        // the editor. No messages are sent while collecting the rows.
        let (drawing, catalog, temporary, member, faces) = unsafe {
            (
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(library.data),
                PlanRef::from_raw(app().room_refs.get()),
                PlanRef::from_raw(app().preview_member.get()),
                FaceView::from_raw(app().faces.as_ptr()),
            )
        };
        let selection = PreviewSelection {
            plan: drawing,
            temporary,
            member,
            faces,
            level: drawing.field(c"levels").at(level).id(),
            keys: &keys,
        };
        let mut parts = PreviewParts::collect(&selection, model.view(), catalog);
        *view = SpecPreview {
            yaw: view.yaw,
            pitch: view.pitch,
            scale: view.scale,
            pan: view.pan,
            technique: view.technique,
            monochrome: view.monochrome,
            weights: view.weights,
            frame: parts.framing,
            ..SpecPreview::default()
        };
        if !parts.unpainted.is_empty() {
            // SAFETY: this finish belongs to the live editor, separate
            // from the isolated model that receives the override.
            let finish =
                unsafe { CStr::from_ptr(exterior_finish(library, plan(), app().faces.as_ptr())) };
            for key in &parts.unpainted {
                set_surface(model.edit(), key, Some(finish));
            }
        }
        if parts.rooms {
            let mut graph = DetectedFaces::new(model.view(), selection.level);
            let room = parts.include_rooms(
                model.view(),
                &selection,
                FaceView::detected(&graph),
                &mut view.flat,
            );
            if let Some(index) = room {
                // SAFETY: the private graph belongs to this exact model
                // and remains fixed for the read-only ceiling traversal.
                let peak = if level >= 0 && level < model.view().field(c"levels").count() {
                    unsafe {
                        ceiling_peak(
                            library,
                            model.as_mut_ptr(),
                            level,
                            graph.as_ptr_for_read(),
                            index,
                        )
                    }
                } else {
                    0.
                };
                view.room = room_section(
                    catalog,
                    model.view(),
                    FaceView::detected(&graph),
                    index,
                    level,
                    peak,
                );
            }
        }
        parts
            .hosts
            .edit()
            .retain_fields(|id| !parts.ids.view().flag(id));
        keep_entities(model.edit(), parts.ids.view());
        // SAFETY: roof rebuilding is exclusive to this detached drawing.
        let ready = !parts.roof || unsafe { refresh_children(model.as_mut_ptr()) };
        if ready {
            parts.display(model.edit());
        }
        let mut scene = Self::new(model, parts.hosts);
        let ready = ready && unsafe { scene.measure(view) };
        (scene, ready)
    }
}

/// # Safety
/// Transfer a detached, editable drawing to an initialized preview on the
/// editor thread. The preview owns valid inputs even if preparation fails.
#[no_mangle]
pub unsafe extern "C" fn preview_model(p: *mut SpecPreview, model: *mut Json) -> bool {
    if !editor_available() || p.is_null() || model.is_null() || model == plan() {
        return false;
    }
    let mut view = unsafe { *p };
    if model == view.plan || model == view.hosts {
        return false;
    }
    let Some(model) = (unsafe { json::Owned::take_root(model) }) else {
        return false;
    };
    let (drawing, ready) = unsafe { PreviewDrawing::selected(model, &mut view) };
    unsafe { drawing.publish(p, view) };
    ready
}

/// # Safety
/// The record refers to a private live model and optional host map. The
/// editor's catalog, graph and selection are available for fallback bounds.
unsafe fn measure_model(view: &mut SpecPreview) -> bool {
    let mut extent = PreviewExtent::default();
    let library = scene_library();
    let mut scene = Scene {
        lib: library,
        plan: view.plan,
        triangle: Triangle::new(measure_preview),
        glass: Triangle::new(measure_preview),
        user: (&raw mut extent).cast(),
        framing: view.frame,
        opening_hosts: view.hosts,
        ..Scene::default()
    };
    // SAFETY: scene_build runs both sinks synchronously and the record
    // and its target stay at fixed addresses for the whole call.
    unsafe { scene_build(&mut scene) };
    view.ground = extent.ground;
    view.low = extent.low;
    view.high = extent.high;
    if view.ground.valid {
        grow(&mut view.flat, view.ground.lo);
        grow(&mut view.flat, view.ground.hi);
    }
    let drawing = unsafe { PlanRef::from_raw(view.plan) };
    if !view.flat.valid {
        let floor = unsafe { PlanRef::from_raw(plan()) }
            .field(c"levels")
            .at(app().level.get());
        view.flat = drawing_extent(
            unsafe { PlanRef::from_raw(library.data) },
            drawing,
            Some(floor.id()),
        );
    }
    if !view.flat.valid {
        view.flat = unsafe { selection_bounds() };
    }
    if view.scale <= 0. {
        reset_view(view, initial_rotation(drawing));
    }
    view.flat.valid
}

/// # Safety
/// A trial drawing is installed, rendering on its owning thread. The
/// drawing must outlive the call, and the DC is lent for this paint only.
unsafe fn paint_plan(view: &SpecPreview, dc: *mut c_void, r: tagRECT) -> bool {
    let Some(mut saved) = (unsafe { SavedDc::save(dc) }) else {
        return false;
    };
    if !saved.clip(r) || !saved.offset_viewport(r.left, r.top) {
        return false;
    }
    let editor = app();
    editor.view.set(PLAN_VIEW);
    editor.ghost.set(false);
    editor.tiled.set(false);
    editor.above.set(false);
    editor.tool.set(SELECT_TOOL);
    editor.thin_lines.set(!view.weights);
    let extent = sub(view.flat.hi, view.flat.lo);
    editor.zoom.set(clamp(
        fmin(
            f64::from(editor.width.get()) / fmax(4., extent.x),
            f64::from(editor.height.get()) / fmax(4., extent.y),
        ) * 0.75
            * view.scale,
        0.001,
        2000.,
    ));
    editor.center.set(sub(
        mul(add(view.flat.hi, view.flat.lo), 0.5),
        mul(view.pan, 1. / editor.zoom.get()),
    ));
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let level = drawing.field(c"levels").at(editor.level.get());
    let mut graph = DetectedFaces::new(drawing, level.id());
    // SAFETY: only the native header is copied. The arrays are borrowed
    // by the renderer and unbound before the graph can be released.
    let _faces = TemporaryCell::new(&editor.faces, unsafe { *graph.as_ptr_for_read() });
    unsafe { render_plan(dc) };
    saved.restore()
}

struct RoomDiagram<'a> {
    dc: &'a mut SavedDc,
    ink: u32,
    mark: u32,
    background: u32,
    lengths: LengthFormat,
}

fn section_point(x: i32, y: i32) -> tagPOINT {
    tagPOINT { x, y }
}
fn section_rect(left: i32, top: i32, right: i32, bottom: i32) -> tagRECT {
    tagRECT {
        left,
        top,
        right,
        bottom,
    }
}

/// Leave room for thickness, offsets and arrowheads even for a malformed
/// section supplied by a native caller. The diagram is 356 by 248 units.
fn section_coordinate(n: f64) -> i32 {
    (round(n) as i32).clamp(-1_000_000, 1_000_000)
}

impl RoomDiagram<'_> {
    fn band(&mut self, left: i32, top: i32, right: i32, bottom: i32, color: u32) {
        if bottom > top {
            self.dc
                .rectangle(section_rect(left, top, right, bottom), self.ink, color);
        }
    }

    fn dimension(&mut self, top: i32, bottom: i32, rough: bool, value: f64) {
        if bottom - top < 12 {
            return;
        }
        let (x, left, right, label, align) = if rough {
            (
                247,
                254,
                352,
                wide_str!("R").as_slice(),
                LabelAlignment::Left,
            )
        } else {
            (
                198,
                68,
                191,
                wide_str!("F").as_slice(),
                LabelAlignment::Right,
            )
        };
        let pt = section_point;
        self.dc.line(pt(x, top), pt(x, bottom), self.mark);
        for (y, dy) in [(top, 6), (bottom, -6)] {
            self.dc
                .polyline(&[pt(x - 3, y + dy), pt(x, y), pt(x + 3, y + dy)], self.mark);
        }
        let mid = (top + bottom) / 2;
        self.dc.label(
            section_rect(left, mid - 18, right, mid),
            self.ink,
            label,
            align,
            false,
        );
        let caption: Vec<_> = self.lengths.text(value).encode_utf16().collect();
        self.dc.label(
            section_rect(left, mid, right, mid + 18),
            self.ink,
            &caption,
            align,
            true,
        );
    }

    fn draw(&mut self, d: RoomSection) {
        let structure = blend_color(self.background, self.ink, 0.14);
        let finish = blend_color(self.background, self.mark, 0.64);
        let shape = fixed_cstr(&d.type_);
        let vault = shape == c"vaulted";
        let top = fmax(
            d.peak + d.depth + 4.,
            if d.above { d.upper + 12. } else { d.ceiling },
        );
        let bottom = d.floor - d.floor_finish - d.slab - if d.below { 12. } else { 5. };
        let factor = 214. / fmax(1., top - bottom);
        let y = |height| section_coordinate(231. - (height - bottom) * factor);
        let thickness = |depth| section_coordinate(depth * factor).max(3);
        let floor = y(d.floor);
        let subfloor = floor + thickness(d.floor_finish);
        let plate = y(d.ceiling);
        let peak = y(d.peak);
        let ceiling = plate + thickness(d.finish);
        let under = subfloor + thickness(d.slab);
        let pt = section_point;
        self.band(
            22,
            subfloor,
            234,
            under,
            if d.below {
                structure
            } else {
                blend_color(self.background, self.ink, 0.34)
            },
        );
        self.band(34, floor, 222, subfloor + 1, finish);
        if d.below {
            self.dc
                .line(pt(22, under + 6), pt(234, under + 6), self.ink);
        }
        self.band(
            22,
            if vault { peak } else { plate },
            34,
            subfloor + 1,
            structure,
        );
        self.band(222, plate, 234, subfloor + 1, structure);
        if shape == c"none" {
            self.dc.label(
                section_rect(34, plate, 222, floor),
                self.ink,
                wide_str!("No ceiling"),
                LabelAlignment::Center,
                false,
            );
        } else if vault || shape == c"cathedral" {
            let left = if vault { peak } else { plate };
            let mid = if vault { (peak + plate) / 2 } else { peak };
            let offset = ceiling - plate;
            self.dc.polygon(
                &[
                    pt(34, left),
                    pt(128, mid),
                    pt(222, plate),
                    pt(222, ceiling),
                    pt(128, mid + offset),
                    pt(34, left + offset),
                ],
                self.ink,
                finish,
            );
        } else {
            if !d.above {
                self.band(22, peak - thickness(d.depth), 234, peak, structure);
            }
            let drop = section_coordinate(d.drop * factor).clamp(4, (floor - ceiling - 6).max(4));
            if shape == c"tray" {
                let mid = peak + ceiling - plate;
                self.band(75, peak, 182, mid + 1, finish);
                self.dc.polyline(
                    &[
                        pt(34, mid + drop),
                        pt(75, mid + drop),
                        pt(75, mid),
                        pt(181, mid),
                        pt(181, mid + drop),
                        pt(222, mid + drop),
                    ],
                    self.ink,
                );
            } else {
                self.band(34, plate, 222, ceiling + 1, finish);
                if shape == c"coffered" {
                    for x in (81..222).step_by(47) {
                        self.band(x - 4, ceiling, x + 4, ceiling + drop, finish);
                    }
                }
            }
        }
        if d.above {
            let upper = y(d.upper);
            self.band(
                38,
                upper,
                234,
                upper + thickness(d.platform).max(4),
                structure,
            );
            self.dc.label(
                section_rect(38, upper - 20, 234, upper),
                self.ink,
                wide_str!("Floor above"),
                LabelAlignment::Center,
                false,
            );
        }
        if shape != c"none" {
            self.dimension(plate, subfloor, true, d.ceiling - d.floor + d.floor_finish);
            self.dimension(ceiling, floor, false, d.ceiling - d.floor - d.finish);
        }
    }
}

/// # Safety
/// The editor font, drawing and DC are readable on this UI thread.
/// The DC is borrowed through restoration of its complete drawing state.
unsafe fn paint_room_section(view: &SpecPreview, dc: *mut c_void, r: tagRECT) -> bool {
    if !view.room.valid {
        return false;
    }
    let lengths = LengthFormat::of(unsafe { PlanRef::from_raw(view.plan) });
    let colors = ui_colors();
    let (mut background, mut ink, mut mark) = (colors.field, colors.text, colors.accent);
    if background == ink {
        // SAFETY: these are process-owned system colors.
        (background, ink, mark) = unsafe { (GetSysColor(5), GetSysColor(8), GetSysColor(13)) };
    }
    if view.monochrome {
        background = grayscale(background);
        ink = grayscale(ink);
        mark = ink;
    }
    let mut style = tagLOGFONTW::default();
    let base = app().font.get();
    // SAFETY: the editor or Windows owns the font. GDI copies only the
    // fields that fit in this local LOGFONT.
    unsafe {
        GetObjectW(
            if base.is_null() {
                GetStockObject(17)
            } else {
                base
            },
            size_of::<tagLOGFONTW>() as i32,
            (&raw mut style).cast(),
        );
    }
    style.lfHeight = -15;
    style.lfWidth = 0;
    let font = DrawingObject::from_logfont(style);
    let Some(mut saved) = (unsafe { SavedDc::save(dc) }) else {
        return false;
    };
    if !saved.clip(r) {
        return false;
    }
    saved.fill(r, background);
    let k = fmin(
        (f64::from(r.right) - f64::from(r.left)) / 356.,
        (f64::from(r.bottom) - f64::from(r.top)) / 248.,
    ) * view.scale;
    let size = [
        (round(356. * k) as i32).max(1),
        (round(248. * k) as i32).max(1),
    ];
    let origin = section_point(
        round((f64::from(r.left) + f64::from(r.right)) * 0.5 - 178. * k + view.pan.x) as i32,
        round((f64::from(r.top) + f64::from(r.bottom)) * 0.5 - 124. * k + view.pan.y) as i32,
    );
    if !saved.map_viewport([356, 248], size, origin) {
        return false;
    }
    saved.transparent();
    if let Some(font) = &font {
        // SAFETY: the saved level is restored before the font is dropped.
        unsafe {
            SelectObject(dc, font.raw());
        }
    }
    RoomDiagram {
        dc: &mut saved,
        ink,
        mark,
        background,
        lengths,
    }
    .draw(view.room);
    saved.restore()
}

fn configure_camera(view: &SpecPreview, width: i32, height: i32) -> json::Owned {
    let editor = app();
    editor
        .view
        .set(if view.frame { FRAME_VIEW } else { ORBIT_VIEW });
    editor.yaw.set(view.yaw);
    editor.pitch.set(view.pitch);
    editor.fov.set(35.);
    editor
        .target
        .set(mul(add(view.ground.lo, view.ground.hi), 0.5));
    editor.eye.set((view.low + view.high) * 0.5);
    let radius = 0.5 * hypot(dist(view.ground.hi, view.ground.lo), view.high - view.low);
    editor.distance.set(fmax(
        2.5,
        radius * 3.55 * fmax(1., f64::from(height) / f64::from(width)) / view.scale,
    ));
    let mut options = json::Owned::empty_object();
    let mut patch = options.edit();
    patch.set_text(
        c"technique",
        match view.technique {
            1 => c"lines",
            2 => c"glass",
            _ => c"standard",
        },
    );
    patch.set_text(c"backgroundColor", c"#ffffff");
    patch.set_flag(c"shadows", false);
    patch.set_flag(c"reflections", false);
    options
}

/// # Safety
/// The DC and model are lent for the entire paint. The detached model is
/// exclusive to this invocation. A room diagram only reads its plan.
pub(super) unsafe fn paint_spec_preview(view: SpecPreview, dc: *mut c_void, r: tagRECT) -> bool {
    let (Some(w), Some(h)) = (r.right.checked_sub(r.left), r.bottom.checked_sub(r.top)) else {
        return false;
    };
    if !editor_available() || view.plan.is_null() || dc.is_null() || w < 2 || h < 2 {
        return false;
    }
    if view.technique == 4 {
        return unsafe { paint_room_section(&view, dc, r) };
    }
    if !view.flat.valid || view.plan == plan() {
        return false;
    }
    // SAFETY: the trial guard suspends the live editor and releases any
    // caches allocated by a camera or plan fallback before restoring it.
    let _trial = unsafe { TrialDrawing::install(PlanEdit::from_raw(view.plan)) };
    let editor = app();
    editor.printing.set(true);
    editor.width.set(w);
    editor.height.set(h);
    editor.monochrome.set(view.monochrome);
    editor.lens.set(null_mut());
    unsafe {
        exchange_render_preview(None);
    }
    editor.preview_hosts.set(view.hosts);
    editor.mep_xray.set(false);
    if view.ground.valid && view.technique != 3 {
        let options = configure_camera(&view, w, h);
        // SAFETY: only temporary settings are exchanged. The camera uses
        // the installed model synchronously on this thread.
        let rendered = unsafe {
            exchange_render_preview(Some(options));
            let drawn = CameraRequest::default().paint(dc, r);
            exchange_render_preview(None);
            drawn
        };
        if rendered {
            return true;
        }
    }
    unsafe { paint_plan(&view, dc, r) }
}

/// # Safety
/// Lend a readable preview, its drawing and hosts, and a valid DC on the
/// editor thread until painting finishes. The model must not be replaced
/// during a native call. Copy the view settings before calling Windows.
#[no_mangle]
pub unsafe extern "C" fn preview_paint(p: *mut SpecPreview, dc: *mut c_void, r: tagRECT) -> bool {
    let Some(view) = (unsafe { p.as_ref() }).copied() else {
        return false;
    };
    unsafe { paint_spec_preview(view, dc, r) }
}

#[test]
fn replacing_a_preview_keeps_only_the_in_progress_frame_alive() {
    let model = json::Owned::from_bytes(
        br#"{"objects":[{"rotation":0.2}],"roomTags":[{"id":"room","name":"Original"}]}"#,
    )
    .unwrap();
    let mut slot = ModelPreview::new(
        PreviewDrawing::new(model, json::Owned::empty_object()),
        SpecPreview::default(),
        true,
    );
    let frame = slot.clone();
    let scene = frame.drawing.as_ref().unwrap();
    let old = Rc::downgrade(scene);
    {
        let _painting = scene.borrow_mut();
        slot.reset();
        assert_eq!(slot.view.yaw, atan(0.8) - 0.2);
        assert!(slot.room(c"room").is_none());
        slot = ModelPreview::default();
        assert!(!slot.ready());
        assert!(old.upgrade().is_some());
    }
    let room = frame.room(c"room").unwrap();
    std::mem::drop(frame);
    assert!(old.upgrade().is_none());
    assert!(room.view().is(c"name", c"Original"));
}
