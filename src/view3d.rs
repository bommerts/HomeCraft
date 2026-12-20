use crate::gl::{self, fixed::*};
use crate::*;
use std::ffi::CStr;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Look {
    #[default]
    Solid,
    Ghost,
    Fixture,
    Ground,
    Pipe,
    Border,
}

struct Pane {
    a: V3,
    b: V3,
    c: V3,
    rgba: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct EdgeSource {
    owner: *mut Json,
    level: *mut Json,
    special: Option<&'static CStr>,
}

#[derive(Default)]
struct Outline {
    bounds: Bounds,
    low: f64,
    high: f64,
    edges: DrawingMesh,
}

const OUTLINE_LIMIT: usize = 43690;

impl Outline {
    fn add(&mut self, points: [V3; 3]) {
        for p in points {
            if !self.bounds.valid {
                self.low = p.y;
                self.high = p.y;
            }
            geometry::grow(&mut self.bounds, v(p.x, p.z));
            self.low = fmin(self.low, p.y);
            self.high = fmax(self.high, p.y);
        }
        if self.edges.len() < OUTLINE_LIMIT {
            self.edges.add(points, 0);
        }
    }

    fn corners(&self) -> [V3; 8] {
        std::array::from_fn(|i| V3 {
            x: if i & 1 != 0 {
                self.bounds.hi.x + 0.5
            } else {
                self.bounds.lo.x - 0.5
            },
            y: if i & 2 != 0 {
                self.high + 0.5
            } else {
                self.low - 0.5
            },
            z: if i & 4 != 0 {
                self.bounds.hi.y + 0.5
            } else {
                self.bounds.lo.y - 0.5
            },
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Batch {
    look: Look,
    index: i32,
    transparent: bool,
}

#[derive(Default)]
struct Display {
    ghost: Option<DrawingMesh>,
    last_owner: *mut Json,
    last_look: Look,
    batch: Option<Batch>,
    opaque: bool,
    tinted: bool,
    clay: u32,
    glass: u32,
    glass_opacity: f64,
    outline: bool,
    proxy: Option<Timber>,
    selection: Outline,
    features: DrawingMesh,
    panes: Vec<Pane>,
    lines: bool,
    shell: bool,
    skip: bool,
    edge_source: Option<EdgeSource>,
    group: u32,
}

/// The scene builder writes the current member and material arrays directly.
/// Keep their slots separate from the state borrowed by a triangle callback.
struct TriangleSink<'a> {
    recording: gl::Recording<'a>,
    book: *mut MaterialBook,
    member: *const *mut Timber,
    display: Display,
}

pub(crate) fn swap_red_blue(c: u32) -> u32 {
    (c & 0xff00ff00) | ((c >> 16) & 0xff) | ((c & 0xff) << 16)
}

fn bind_surface(map: Option<&MaterialMap>, opaque: bool, transparent: bool) {
    if let Some(map) = map.filter(|m| m.texture != 0) {
        glEnable(3553);
        glBindTexture(3553, map.texture);
    } else {
        glDisable(3553);
    }
    let gloss = map.map_or(0., |m| (1. - m.rough) * (0.18 + 0.82 * m.metal)) as f32;
    let spec = [gloss, gloss, gloss, 1.];
    let mut emission = [0., 0., 0., 1.];
    if let Some(m) = map {
        for (channel, shift) in emission.iter_mut().zip([16, 8, 0]) {
            *channel = (m.glow * f64::from((m.light >> shift) & 255) / 255.) as f32;
        }
    }
    gl::material(&emission, &spec);
    glMaterialf(
        1032,
        5633,
        map.map_or(0., |m| (1. + 120. * (1. - m.rough)) as f32),
    );
    glDepthMask(u8::from(!transparent));
    if transparent
        || (!opaque && map.is_some_and(|m| m.opacity < 1. || m.transmission > 0. || m.texture != 0))
    {
        glEnable(3042);
        glBlendFunc(770, 771);
        glEnable(3008);
        glAlphaFunc(516, 0.01);
    } else {
        glDisable(3042);
        glDisable(3008);
    }
}

fn bind_xray(look: Look) {
    glDisable(2896);
    glDisable(3553);
    glDisable(3008);
    if look == Look::Border {
        glEnable(2884);
        glCullFace(1028);
    } else {
        glDisable(2884);
    }
    if matches!(look, Look::Ghost | Look::Fixture) {
        glDepthMask(0);
        glEnable(3042);
        glBlendFunc(770, 771);
    } else {
        glDepthMask(1);
        glDisable(3042);
    }
}

fn draw_vertex(
    vertices: &gl::Vertices<'_>,
    map: Option<&MaterialMap>,
    pos: V3,
    normal: V3,
    triangle: &[V3; 3],
) {
    if let Some(map) = map.filter(|map| map.texture != 0) {
        let uv = if map.flame {
            let [a, b, c] = *triangle;
            card_uv(pos, normal, a, b, c)
        } else {
            textures::map_uv(map, pos, normal)
        };
        vertices.tex_coord(uv);
    }
    vertices.point(pos);
}

fn selected_key() -> u64 {
    let mut key: u64 = 0u64;
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            key = (key ^ selected_at(i) as u64).wrapping_mul(1099511628211);
            i += 1;
        }
    }
    return key;
}

/// # Safety
/// The scene supplies a live member and terminated role names. The proxy
/// belongs to the editor and remains valid until scene traversal finishes.
unsafe fn member_selected(member: Option<&Timber>, proxy: Option<&Timber>) -> bool {
    let Some(m) = member else {
        return false;
    };
    if !m.source.is_null() {
        return selected(m.source);
    }
    let Some(proxy) = proxy else {
        return false;
    };
    if proxy.parent != m.parent || proxy.role.is_null() || m.role.is_null() {
        return false;
    }
    if unsafe { CStr::from_ptr(proxy.role) != CStr::from_ptr(m.role) } {
        return false;
    }
    let a = plus(m.a, times(proxy.a, -1.));
    let b = plus(m.b, times(proxy.b, -1.));
    dot3(a, a) + dot3(b, b) < 1e-5
}

fn edge_style(mode: i32, options: PlanRef<'_>) -> DrawingEdges {
    let overlay = matches!(mode, SHADED | CLAY | R_DUO | R_WATER);
    let hand = mode == R_HAND || (overlay && options.flag(c"handDrawnOnTop"));
    let color = |key: &CStr, fallback: u32| {
        parse_color(options.text(key).to_bytes(), true).unwrap_or(fallback)
    };
    let ink = match mode {
        _ if hand => color(c"hdColor", 2829099),
        R_GLASS => (color(c"glassColor", 8365775) & 16711422) >> 1,
        R_WATER => 4866873,
        CLAY => 10722706,
        LINE_MODE => 1710618,
        _ => 2105376,
    };
    let alpha = match mode {
        R_HAND => 0.92,
        _ if hand => 0.8,
        R_WATER => 0.72 * clamp(options.num(c"watercolorEdges"), 0., 1.),
        R_TECH | CLAY | R_GLASS | LINE_MODE => 1.,
        _ => 0.,
    };
    let key = if hand { c"hdThickness" } else { c"lineWidth" };
    DrawingEdges {
        hand,
        ink,
        alpha,
        width: clamp(options.num(key), 0.5, 8.),
    }
}

/// # Safety
/// Options must be null or a readable tree for this call.
#[no_mangle]
pub unsafe extern "C" fn drawing_edges(mode: i32, o: *mut Json) -> DrawingEdges {
    edge_style(mode, unsafe { PlanRef::from_raw(o) })
}

fn shell_layer(layer: &CStr) -> bool {
    matches!(
        layer.to_bytes(),
        b"walls"
            | b"floors"
            | b"ceilings"
            | b"roof"
            | b"roofs"
            | b"foundation"
            | b"foundations"
            | b"framing"
            | b"doors"
            | b"windows"
            | b"stairs"
            | b"railings"
            | b"decks"
            | b"porches"
            | b"columns"
            | b"beams"
            | b"structure"
            | b"soffits"
            | b"moldings"
            | b"trim"
            | b"gutters"
            | b"fascia"
            | b"skylights"
            | b"dormers"
            | b"chimneys"
            | b"ceiling-framing"
            | b"roof-framing"
            | b"wall-framing"
            | b"floor-framing"
            | b"corner-trim"
            | b"ceiling-planes"
            | b"slabs"
            | b"wall-regions"
    )
}

fn edge_group(layer: &CStr, level: &CStr) -> u32 {
    layer
        .to_bytes_with_nul()
        .iter()
        .chain(level.to_bytes())
        .fold(2166136261, |hash, &b| {
            (hash ^ u32::from(b)).wrapping_mul(16777619)
        })
}

fn special_layer(slot: &CStr) -> Option<&'static CStr> {
    match slot.to_bytes() {
        b"ceiling" => Some(c"ceilings"),
        b"floor" | b"structure" => Some(c"floors"),
        b"ground" => Some(c"ground"),
        _ => None,
    }
}

/// # Safety
/// The current scene keeps the finish's owner, level and layer alive.
unsafe fn edge_layer(d: &mut Display, finish: Option<&FinishRef>) {
    let key = EdgeSource {
        owner: finish.map_or(null_mut(), |r| r.owner),
        level: finish.map_or(null_mut(), |r| r.level),
        special: finish.and_then(|r| special_layer(fixed_cstr(&r.slot))),
    };
    if d.edge_source == Some(key) {
        return;
    }
    d.edge_source = Some(key);
    let layer = if let Some(layer) = key.special {
        layer
    } else if key.owner.is_null() {
        c""
    } else {
        // SAFETY: object_layer returns a terminated name borrowed from
        // the current plan, owner, or the static fallback table.
        unsafe { CStr::from_ptr(object_layer(plan(), key.owner, default_layer(key.owner))) }
    };
    let level = if key.level.is_null() {
        unsafe { PlanRef::from_raw(key.owner) }.text(c"levelId")
    } else {
        unsafe { PlanRef::from_raw(key.level) }.id()
    };
    d.shell = shell_layer(layer);
    d.skip = matches!(
        layer.to_bytes(),
        b"terrain" | b"ground" | b"site-ground" | b"water"
    );
    d.group = edge_group(layer, level);
}

fn record_features(frame: &gl::Frame, mesh: DrawingMesh, options: PlanRef<'_>) {
    if mesh.len() == 0 {
        return;
    }
    let style = edge_style(app().mode.get(), options);
    let pen = style.hand.then(|| SketchStyle {
        extend: options.num(c"hdExtend"),
        amplitude: options.num(c"hdAmplitude"),
        frequency: options.num(c"hdFrequency"),
    });
    let Some(recording) = frame.record(gl::DisplayList::Features) else {
        return;
    };
    glDisable(2896);
    glDisable(3553);
    glDisable(3008);
    glEnable(3042);
    glBlendFunc(770, 771);
    glDepthFunc(515);
    glDepthMask(0);
    glDepthRange(0., 1. - if style.hand { 8e-5 } else { 2.5e-5 });
    let [b, g, r, _] = style.ink.to_le_bytes();
    glColor4ub(r, g, b, (255. * style.alpha) as u8);
    glLineWidth(style.width as f32);
    let mut emitted = 0;
    let limited = recording
        .vertices(gl::Primitive::Lines, |vertices| {
            mesh.draw(pen, |a, b| {
                if emitted >= 1_000_000 {
                    app().feature_limited.set(true);
                    return;
                }
                emitted += 1;
                vertices.line(a, b);
            })
        })
        .unwrap_or(true);
    if limited {
        app().feature_limited.set(true);
    }
}

fn ghost_edges(recording: &gl::Recording<'_>, mesh: DrawingMesh) {
    if mesh.len() == 0 {
        return;
    }
    glDisable(2896);
    glDisable(3553);
    glDisable(3008);
    glDepthMask(0);
    glEnable(3042);
    glBlendFunc(770, 771);
    glLineWidth(1.);
    glColor4ub(111, 122, 135, 102);
    recording.vertices(gl::Primitive::Lines, |vertices| {
        mesh.draw(None, |a, b| vertices.line(a, b))
    });
}

fn record_outline(frame: &gl::Frame, selection: Outline, ink: u32) {
    if selection.edges.len() == 0 {
        return;
    }
    let Some(recording) = frame.record(gl::DisplayList::Outline) else {
        return;
    };
    glDisable(2896);
    glDisable(2929);
    glDisable(3553);
    glEnable(3042);
    glBlendFunc(770, 771);
    glLineWidth(1.5);
    let [r, g, b, _] = ink.to_le_bytes();
    let corners = selection.corners();
    glColor4ub(r, g, b, 235);
    recording.vertices(gl::Primitive::Lines, |vertices| {
        selection.edges.draw(None, |a, b| vertices.line(a, b));
        glColor4ub(r, g, b, 140);
        for (i, &corner) in corners.iter().enumerate() {
            for bit in [1, 2, 4] {
                if i & bit != 0 {
                    vertices.line(corner, corners[i ^ bit]);
                }
            }
        }
    });
}

fn special_look(code: u32, slot: &CStr) -> Option<Look> {
    if code & 0x0800_0000 != 0 {
        Some(Look::Border)
    } else if code & 0x1000_0000 != 0 {
        Some(Look::Pipe)
    } else if slot == c"ground" {
        Some(Look::Ground)
    } else {
        None
    }
}

/// # Safety
/// Finish records reference the current plan and frozen library. The
/// traversal keeps them valid until the callback returns.
unsafe fn xray_look(d: &mut Display, finish: Option<&FinishRef>, code: u32) -> Look {
    let slot = finish.map_or(c"", |r| fixed_cstr(&r.slot));
    if let Some(look) = special_look(code, slot) {
        return look;
    }
    let Some(owner) = finish.map(|r| r.owner).filter(|p| !p.is_null()) else {
        return Look::Ghost;
    };
    if owner == d.last_owner {
        return d.last_look;
    }
    d.last_owner = owner;
    d.last_look = Look::Ghost;
    let object = unsafe { PlanRef::from_raw(owner) };
    if !object.field(c"catalogId").is_null() {
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let item = catalog_definition(library, object);
        if !item.field(c"mep").is_null() {
            d.last_look = Look::Solid;
        } else if !item.field(c"fixtureProfile").is_null()
            || !item.field(c"gasProfile").is_null()
            || !cabinet_spec(library, object).is_null()
        {
            // SAFETY: the plan belongs to the same scene traversal.
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            if !fixture_ports(library, drawing, object).is_empty() {
                d.last_look = Look::Fixture;
            }
        }
    }
    d.last_look
}

fn is_glass(slot: &CStr, material: Option<&MaterialMap>) -> bool {
    slot == c"glass" || material.is_some_and(|m| m.transmission > 0.3 || m.opacity < 0.65)
}

fn maps_visible(mode: i32) -> bool {
    !matches!(mode, CLAY | LINE_MODE | R_GLASS | R_TECH | R_HAND)
}

impl Display {
    fn surface_color(
        &self,
        mode: i32,
        batch: Batch,
        rgb: u32,
        map: Option<&MaterialMap>,
        glass: bool,
        ground: bool,
        glowing: bool,
    ) -> u32 {
        match batch.look {
            Look::Ghost => 12896978,
            Look::Fixture => 16053751,
            Look::Ground => 14935777,
            Look::Border => (rgb & 16711422) >> 1,
            Look::Pipe => rgb,
            Look::Solid => match mode {
                CLAY if batch.transparent => 15134451,
                R_TECH if batch.transparent => 14543090,
                CLAY if !self.tinted => self.clay,
                R_HAND => 16645110,
                LINE_MODE | R_TECH if glass => 10467017,
                LINE_MODE | R_TECH if glowing => 16774876,
                LINE_MODE | R_TECH if ground => 15987437,
                R_GLASS if batch.transparent => self.glass,
                R_GLASS => ((self.glass & 16579836) >> 2) + 12566463,
                _ if map.is_some_and(|m| m.texture != 0) => 16777215,
                _ => rgb,
            },
        }
    }

    fn opacity(&self, mode: i32, batch: Batch, map: Option<&MaterialMap>) -> f64 {
        match batch.look {
            Look::Ghost => 0.13,
            Look::Fixture => 0.42,
            Look::Solid if mode == R_GLASS => {
                if batch.transparent {
                    self.glass_opacity
                } else {
                    1.
                }
            }
            Look::Solid if batch.transparent && map.is_none() => 0.3,
            Look::Solid if !self.opaque => {
                map.map_or(1., |m| m.opacity * (1. - m.transmission * 0.7))
            }
            _ => 1.,
        }
    }

    /// # Safety
    /// The book belongs to the active scene. Its definitions and their
    /// source plan are live for the duration of texture preparation.
    unsafe fn begin_batch<'a>(
        &mut self,
        recording: &'a mut gl::Recording<'_>,
        book: &mut SceneBook,
        batch: Batch,
    ) -> Option<&'a gl::Vertices<'a>> {
        if self.batch == Some(batch) {
            return recording.triangles();
        }
        recording.end_batch();
        if batch.look == Look::Solid {
            if self.ghost.is_some() {
                glEnable(2896);
                glDisable(2884);
                glDepthMask(1);
            }
            let i = batch.index;
            if book.table().map(i).is_some_and(|m| !m.prepared)
                && unsafe { book.prepare(i, plan(), 256, false) }
            {
                book.set_texture(i, recording.reserve_texture());
            }
            bind_surface(book.table().map(i), self.opaque, batch.transparent);
        } else {
            bind_xray(batch.look);
        }
        self.batch = Some(batch);
        recording.triangles()
    }
}

/* Translucent panes must be composited after the opaque surfaces and sky.
Keeping them separate also lets hidden-line depth tests see through them. */

fn save_pane(
    panes: &mut Vec<Pane>,
    [a, b, c]: [V3; 3],
    rgb: u32,
    map: Option<&MaterialMap>,
    glass: u32,
    glass_opacity: f64,
) -> bool {
    if panes.len() >= 262_144 || panes.try_reserve(1).is_err() {
        return false;
    }
    let (color, alpha) = match app().mode.get() {
        R_GLASS => (glass, glass_opacity),
        R_HAND => (15660024, 0.25),
        LINE_MODE | R_TECH => (14543090, 0.3),
        CLAY => (15134451, 0.3),
        _ => (
            rgb,
            map.map_or(0.3, |m| m.opacity * (1.0 - m.transmission * 0.7)),
        ),
    };
    panes.push(Pane {
        a,
        b,
        c,
        rgba: (color & 0xffffff) | ((clamp(round(alpha * 255.0), 0.0, 255.0) as u32) << 24),
    });
    true
}

fn record_panes(frame: &gl::Frame, panes: &[Pane]) {
    if panes.is_empty() {
        return;
    }
    let Some(recording) = frame.record(gl::DisplayList::Panes) else {
        return;
    };
    glDisable(2896);
    glDisable(3553);
    glDisable(3008);
    glEnable(3042);
    glBlendFunc(770, 771);
    glDepthMask(0);
    recording.vertices(gl::Primitive::Triangles, |vertices| {
        for pane in panes {
            let [b, g, r, alpha] = pane.rgba.to_le_bytes();
            glColor4ub(r, g, b, alpha);
            for vertex in [pane.a, pane.b, pane.c] {
                vertices.point(vertex);
            }
        }
    });
}

/// # Safety
/// build_view calls this synchronously, between edits to the scene book.
/// The drawing member, if present, is borrowed for this triangle only.
unsafe extern "C" fn triangle(arg: *mut c_void, a: V3, b: V3, c: V3, code: u32) {
    // SAFETY: TriangleSink and the book are separate locals kept alive by
    // the caller. Neither is borrowed elsewhere during this invocation.
    let sink = unsafe { &mut *arg.cast::<TriangleSink<'_>>() };
    let Some(book) = (unsafe { SceneBook::borrow(sink.book) }) else {
        return;
    };
    let d = &mut sink.display;
    let points = [a, b, c];
    let mode = app().mode.get();
    let mut rgb = code;
    if code & 0x2000_0000 != 0 {
        // SAFETY: the active frame pins the section camera and its lens.
        if !app().printing.get() {
            mark_section_vertices(
                unsafe { PlanRef::from_raw(app().lens.get()) },
                app().yaw.get(),
                &points,
            );
        }
        rgb = 3749427;
    }
    let table = book.table();
    let finish = table.finish(rgb);
    let active = d.outline
        && (finish.is_some_and(|r| selected(r.owner))
            || unsafe { member_selected((*sink.member).as_ref(), d.proxy.as_ref()) });
    if let Some(r) = finish {
        rgb = r.rgb;
    }
    let look = if d.ghost.is_some() {
        unsafe { xray_look(d, finish, code) }
    } else {
        Look::Solid
    };
    let original = finish.and_then(|r| table.map(r.map));
    let index = if look == Look::Solid && maps_visible(mode) && original.is_some() {
        finish.map_or(-1, |r| r.map)
    } else {
        -1
    };
    if let Some(map) = table.map(index) {
        // SAFETY: the scene holds the material definition through this draw.
        if reflective(map, unsafe { PlanRef::from_raw(map.def) }) {
            mirror_face(a, b, c);
        }
    }
    let slot = finish.map_or(c"", |r| fixed_cstr(&r.slot));
    let glass = is_glass(slot, original);
    if d.lines {
        unsafe {
            edge_layer(d, finish);
        }
        if !d.skip && !glass {
            d.features.add(points, d.group);
        }
    }
    let transparent = if mode == R_GLASS {
        d.shell || glass
    } else {
        look == Look::Solid && !d.opaque && glass
    };
    if active && look != Look::Border {
        d.selection.add(points);
    }
    if transparent
        && d.ghost.is_none()
        && save_pane(
            &mut d.panes,
            points,
            rgb,
            original,
            d.glass,
            d.glass_opacity,
        )
    {
        return;
    }
    let ground = slot == c"ground";
    let glowing = original.is_some_and(|m| m.glow > 0.);
    if look == Look::Ghost {
        if let Some(ghost) = d.ghost.as_mut().filter(|g| g.len() < OUTLINE_LIMIT) {
            if finish.is_none_or(|r| {
                unsafe { PlanRef::from_raw(r.owner) }
                    .field(c"catalogId")
                    .is_null()
            }) {
                ghost.add(points, 0);
            }
        }
    }
    if matches!(look, Look::Pipe | Look::Border) {
        if let Some(finish) = finish {
            let info = unsafe { PlanRef::from_raw(run_info(finish.owner)) };
            rgb = parse_color(info.text(c"color").to_bytes(), true).unwrap_or(rgb);
        }
    }
    // Finish the read phase before preparing the map. Reacquire the
    // material afterwards so no borrow spans a possible allocation.
    let batch = Batch {
        look,
        index,
        transparent,
    };
    let Some(vertices) = (unsafe { d.begin_batch(&mut sink.recording, book, batch) }) else {
        return;
    };
    let map = book.table().map(index);
    let normal = normalized(normal3(plus(b, times(a, -1.)), plus(c, times(a, -1.))));
    vertices.normal(normal);
    let rgb = d.surface_color(mode, batch, rgb, map, glass, ground, glowing);
    let alpha = d.opacity(mode, batch, map);
    glColor4ub(
        (rgb >> 16) as u8,
        (rgb >> 8) as u8,
        rgb as u8,
        clamp(round(255. * alpha), 0., 255.) as u8,
    );
    for vertex in points {
        draw_vertex(vertices, map, vertex, normal, &points);
    }
}

/// # Safety
/// The attached editor exclusively owns its current detached JSON lens.
/// The new owner transfers its root into the native editor's lens field.
unsafe fn replace_lens(next: Option<json::Owned>) {
    let old = app()
        .lens
        .replace(next.map_or(null_mut(), json::Owned::into_raw));
    let _previous = unsafe { json::Owned::take_root(old) };
    app().camera_moved.set(false);
    app().focus_length.set(0.);
    app().fit_aspect.set(0.);
    app().fit_box.set(ViewBox::default());
}

/// # Safety
/// The active lens belongs to the editor and has no remaining readers.
#[no_mangle]
pub unsafe extern "C" fn clear_camera() {
    if editor_available() {
        unsafe { replace_lens(None) };
    }
}

/// # Safety
/// The editor thread supplies a readable active lens, or none.
#[no_mangle]
pub unsafe extern "C" fn orthographic_view() -> bool {
    editor_available()
        && orthographic(app().view.get(), unsafe {
            PlanRef::from_raw(app().lens.get())
        })
}

pub(crate) fn saved_lens<'a>(drawing: PlanRef<'a>, lens: PlanRef<'_>) -> PlanRef<'a> {
    if lens.id().is_empty() {
        PlanRef::empty()
    } else {
        drawing.field(c"cameras").find_id(lens.id())
    }
}

/// # Safety
/// The editor must have a readable lens and drawing. The returned camera
/// is borrowed only until the drawing is edited or a callback is entered.
#[no_mangle]
pub unsafe extern "C" fn current_camera() -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    saved_lens(unsafe { PlanRef::from_raw(plan()) }, unsafe {
        PlanRef::from_raw(app().lens.get())
    })
    .as_ptr()
    .cast_mut()
}

#[derive(Default, Clone, Copy)]
enum ViewPart {
    #[default]
    House,
    Contents,
    Ignore,
}

#[derive(Default)]
struct MeasureView {
    house: ViewBox,
    contents: ViewBox,
    current: ViewPart,
}

impl MeasureView {
    fn part(&mut self, owner: PlanRef<'_>, layer: &CStr) {
        let layer = layer.to_bytes();
        self.house.has_frame |= matches!(layer, b"framing" | b"roof-framing");
        self.current = match layer {
            b"site" | b"terrain" | b"ground" => ViewPart::Ignore,
            b"windows" | b"doors" => ViewPart::Contents,
            _ if !owner.field(c"catalogId").is_null() => ViewPart::Contents,
            _ => ViewPart::House,
        };
    }

    fn triangle(&mut self, vertices: [V3; 3]) {
        let bounds = match self.current {
            ViewPart::House => &mut self.house,
            ViewPart::Contents if !self.house.valid => &mut self.contents,
            _ => return,
        };
        for p in vertices {
            view_vertex(bounds, p);
        }
    }

    fn finish(mut self, plan: PlanRef<'_>) -> ViewBox {
        if self.house.valid {
            return self.house;
        }
        if self.contents.valid {
            return self.contents;
        }
        let levels = plan.field(c"levels");
        for wall in plan.field(c"walls").children() {
            let level = levels.find_id(wall.text(c"levelId"));
            let y = level.num(c"elevation");
            let a = wall.point(c"a");
            let b = wall.point(c"b");
            view_vertex(&mut self.house, V3 { x: a.x, y, z: a.y });
            view_vertex(
                &mut self.house,
                V3 {
                    x: b.x,
                    y: y + wall.number(c"height", level.number(c"height", 96.)),
                    z: b.y,
                },
            );
        }
        self.house
    }
}

#[derive(Copy, Clone)]
struct Overview {
    target: V3,
    distance: f64,
    yaw: f64,
    pitch: f64,
}

fn view_vertex(bounds: &mut ViewBox, p: V3) {
    if !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
        return;
    }
    if !bounds.valid {
        bounds.lo = p;
        bounds.hi = p;
        bounds.valid = true;
    } else {
        bounds.lo = V3 {
            x: fmin(bounds.lo.x, p.x),
            y: fmin(bounds.lo.y, p.y),
            z: fmin(bounds.lo.z, p.z),
        };
        bounds.hi = V3 {
            x: fmax(bounds.hi.x, p.x),
            y: fmax(bounds.hi.y, p.y),
            z: fmax(bounds.hi.z, p.z),
        };
    }
}

unsafe extern "C" fn measure_part(
    ctx: *mut c_void,
    _level: *mut Json,
    owner: *mut Json,
    layer: *mut i8,
) {
    // SAFETY: scene_build supplies a live accumulator, an optional owner,
    // and a terminated layer name for the duration of this callback.
    if layer.is_null() {
        return;
    }
    unsafe {
        (*ctx.cast::<MeasureView>()).part(PlanRef::from_raw(owner), CStr::from_ptr(layer));
    }
}

unsafe extern "C" fn measure_vertex_range(ctx: *mut c_void, a: V3, b: V3, c: V3, _rgb: u32) {
    // SAFETY: the scene visits one triangle at a time on the calling thread.
    unsafe {
        (*ctx.cast::<MeasureView>()).triangle([a, b, c]);
    }
}

unsafe fn overview_box(view: i32) -> ViewBox {
    let mut m = MeasureView::default();
    let floor = view == FLOOR_VIEW;
    // SAFETY: the active editor supplies a live plan, library and optional
    // level. The scene callbacks borrow only m and cannot outlive this call.
    unsafe {
        let mut s = Scene {
            lib: scene_library(),
            plan: plan(),
            triangle: Triangle::new(measure_vertex_range),
            user: (&raw mut m).cast(),
            framing: view == FRAME_VIEW,
            only_level: if floor { level_id() } else { null_mut() },
            omit_roofs: floor,
            glass: Triangle::new(measure_vertex_range),
            skip_terrain: true,
            part: Some(measure_part),
            ..Default::default()
        };
        scene_build(&mut s);
        m.finish(PlanRef::from_raw(s.plan))
    }
}

fn frame_box_view(
    mut box_: ViewBox,
    direction: V3,
    fov: f64,
    mut aspect: f64,
    ortho: bool,
    floor0: bool,
) -> Overview {
    if !box_.valid {
        if !ortho && !floor0 {
            let home: V3 = V3 {
                x: -300i32 as f64,
                y: 700.0f64,
                z: 1100.0f64,
            };
            return Overview {
                target: V3::default(),
                distance: sqrt(dot3(home, home)),
                yaw: atan2(home.x, home.z),
                pitch: atan2(home.y, hypot(home.x, home.z)),
            };
        }
        box_ = ViewBox {
            lo: V3 {
                x: -120i32 as f64,
                y: 0.0f64,
                z: -120i32 as f64,
            },
            hi: V3 {
                x: 120.0f64,
                y: 96.0f64,
                z: 120.0f64,
            },
            valid: true,
            ..Default::default()
        };
    }
    let back: V3 = normalized(direction);
    let right: V3 = normalized(V3 {
        x: back.z,
        y: 0.0f64,
        z: -back.x,
    });
    let up: V3 = normal3(back, right);
    let mut pose: Overview = Overview {
        target: times(plus(box_.lo, box_.hi), 0.5f64),
        distance: 1.0f64,
        yaw: atan2(back.x, back.z),
        pitch: atan2(back.y, hypot(back.x, back.z)),
    };
    aspect = fmax(0.001f64, aspect);
    let half: f64 = (clamp(fov, 5.0f64, 150.0f64) * 3.141592653589793f64) / 360.0f64;
    if (floor0 as i32) != 0 && !ortho {
        let diff: V3 = plus(box_.hi, times(box_.lo, -1i32 as f64));
        let r: f64 = fmax(120.0f64, sqrt(dot3(diff, diff)) * 0.5f64);
        pose.distance = (0.98f64 * r) / sin(fmin(half, atan(tan(half) * aspect)));
        return pose;
    }
    let points: [V3; 8] = std::array::from_fn(|i| V3 {
        x: if i & 1 != 0 { box_.hi.x } else { box_.lo.x },
        y: if i & 2 != 0 { box_.hi.y } else { box_.lo.y },
        z: if i & 4 != 0 { box_.hi.z } else { box_.lo.z },
    });
    let span = tan(half) * 0.92;
    for pass in 0..4 {
        let points = points.map(|point| {
            let d = plus(point, times(pose.target, -1.));
            V3 {
                x: dot3(d, right),
                y: dot3(d, up),
                z: dot3(d, back),
            }
        });
        pose.distance = 1.;
        for p in points {
            let extent = fmax(fabs(p.x) / aspect, fabs(p.y));
            let range = if ortho {
                (extent * 1.08) / 0.52
            } else {
                fmax(extent / span + p.z, fmax(1. + p.z, p.z / 0.92))
            };
            pose.distance = fmax(pose.distance, range);
        }
        if ortho || pass == 3 {
            break;
        }
        let mut projected = Bounds::default();
        for p in points {
            let depth = pose.distance - p.z;
            if depth > 1e-6 {
                geometry::grow(&mut projected, v(p.x / depth, p.y / depth));
            }
        }
        if !projected.valid {
            break;
        }
        let shift = mul(add(projected.lo, projected.hi), 0.5 * pose.distance);
        if fabs(shift.x) + fabs(shift.y) < 0.5 {
            break;
        }
        pose.target = plus(pose.target, plus(times(right, shift.x), times(up, shift.y)));
    }
    pose
}

fn canvas_aspect() -> f64 {
    return if app().width.get() > 0 && app().height.get() > 0 {
        ((app().width.get() as f64) / (app().height.get() as f64))
    } else {
        1.6f64
    };
}

pub(crate) fn orthographic(view: i32, lens: PlanRef<'_>) -> bool {
    matches!(view, FRONT_VIEW | SIDE_VIEW | ISO_VIEW)
        || (matches!(view, FLOOR_VIEW | FRAME_VIEW) && lens.is(c"kind", c"orthographic"))
}

fn overview_pose(view: i32, lens: PlanRef<'_>, fov: f64, bounds: ViewBox) -> Overview {
    let ortho = orthographic(view, lens);
    const CORNERS: [V3; 4] = [
        V3 {
            x: -1.,
            y: 1.,
            z: 1.,
        },
        V3 {
            x: 1.,
            y: 1.,
            z: 1.,
        },
        V3 {
            x: 1.,
            y: 1.,
            z: -1.,
        },
        V3 {
            x: -1.,
            y: 1.,
            z: -1.,
        },
    ];
    let direction = match view {
        FLOOR_VIEW => V3 {
            x: -0.45,
            y: 1.15,
            z: 0.85,
        },
        FRONT_VIEW => V3 {
            x: 0.,
            y: 0.,
            z: 1.,
        },
        SIDE_VIEW => V3 {
            x: 1.,
            y: 0.,
            z: 0.,
        },
        ISO_VIEW if !lens.is(c"view", c"ortho-overview") => CORNERS[cameras::corner_index(lens)],
        _ if ortho => V3 {
            x: -0.55,
            y: 0.75,
            z: 1.05,
        },
        _ => V3 {
            x: -0.62,
            y: 0.43,
            z: 1.,
        },
    };
    frame_box_view(
        bounds,
        direction,
        fov,
        canvas_aspect(),
        ortho,
        view == FLOOR_VIEW,
    )
}

unsafe fn set_overview() {
    app().fit_aspect.set(canvas_aspect());
    let pose: Overview = overview_pose(
        app().view.get(),
        PlanRef::from_raw(app().lens.get()),
        app().fov.get(),
        app().fit_box.get(),
    );
    app().target.set(v(pose.target.x, pose.target.z));
    app().eye.set(pose.target.y);
    app().distance.set(pose.distance);
    app().yaw.set(pose.yaw);
    app().pitch.set(pose.pitch);
    app().camera_moved.set(false);
}

#[no_mangle]
pub unsafe extern "C" fn fit_overview() {
    app().fit_box.set(overview_box(app().view.get()));
    app().fit_revision.set(app().doc.get().revision);
    set_overview();
}

unsafe fn refit_overview() {
    if !app().fit_box.get().valid
        || app().fit_aspect.get() <= 0.0f64
        || app().doc.get().revision != app().fit_revision.get()
    {
        fit_overview();
    } else {
        set_overview();
    }
}

/// An unattached camera with its projection and motion defaults.
/// Its values remain usable if the original drawing is closed.
struct FreshCamera {
    lens: json::Owned,
    fov: f64,
    eye_height: f64,
    pitch: f64,
}

impl FreshCamera {
    fn new(view: i32, defaults: PlanRef<'_>, level: &std::ffi::CStr) -> Self {
        let ortho = orthographic(view, PlanRef::empty());
        let mut lens = json::Owned::empty_object();
        let mut camera = lens.edit();
        camera.set_text(
            c"kind",
            if ortho {
                c"orthographic"
            } else {
                c"perspective"
            },
        );
        camera.set_text(
            c"view",
            match view {
                WALK_VIEW => c"camera",
                FLOOR_VIEW => c"floor-overview",
                ISO_VIEW => c"isometric",
                _ if ortho => c"ortho-overview",
                FRAME_VIEW => c"framing",
                _ => c"overview",
            },
        );
        if view == ISO_VIEW {
            camera.set_number(c"iso", 0.);
        }
        if matches!(view, FLOOR_VIEW | WALK_VIEW) {
            camera.set_text(c"levelId", level);
        }
        let style = camera_style(defaults, camera.view());
        camera.merge(style);
        let fov = match view {
            WALK_VIEW => defaults.number(c"fov", 55.),
            FLOOR_VIEW => defaults.number(c"floorFov", 50.),
            _ => 49.,
        };
        Self {
            lens,
            fov: clamp(fov, 5., 150.),
            pitch: clamp(
                -defaults.num(c"pitch") * std::f64::consts::PI / 180.,
                -1.5,
                1.5,
            ),
            eye_height: defaults.number(c"eyeHeight", 60.),
        }
    }
}

fn set_orthographic(mut camera: PlanEdit<'_>, kind: i32, defaults: PlanRef<'_>) {
    let extension = match kind {
        FRAME_VIEW => c"framing",
        ISO_VIEW => c"ortho-overview",
        _ => c"floor-overview",
    };
    camera.set_text(c"view", extension);
    camera.set_text(c"kind", c"orthographic");
    camera.unset(c"iso");
    let style = camera_style(defaults, camera.view());
    camera.merge(style);
}

/// # Safety
/// The editor owns the active drawing and an independent, editable lens.
/// Do not retain a drawing or camera reference across a host callback.
#[no_mangle]
pub unsafe extern "C" fn open_overview(kind: i32, ortho: bool) -> bool {
    if !editor_available() {
        return false;
    }
    if view_count() != 0 {
        if !unsafe { open_view(kind, None, true) } {
            return false;
        }
    } else {
        // Headless hosts select the requested projection directly.
        unsafe { show_view(kind) };
        if app().view.get() != kind {
            return false;
        }
        unsafe { frame_view() };
    }
    if !ortho {
        return true;
    }
    let mark = ViewMark::capture();
    let defaults = unsafe { PlanRef::from_raw(plan()) }
        .settings()
        .field(c"cameraDefaults");
    if app().lens.get().is_null() {
        return false;
    }
    set_orthographic(
        unsafe { PlanEdit::from_raw(app().lens.get()) },
        kind,
        defaults,
    );
    unsafe {
        refit_overview();
        nav_reset();
    }
    if !mark.current() {
        return false;
    }
    app().rebuild.set(true);
    unsafe { arrange_windows() };
    if !mark.current() {
        return false;
    }
    unsafe { update_ui() };
    if !mark.current() {
        return false;
    }
    unsafe { redraw() };
    mark.current()
}

/// # Safety
/// The editor owns a readable camera, scene and active floor. Resizing
/// may replace the current camera, including the source of a section.
#[no_mangle]
pub unsafe extern "C" fn resize_overview() {
    if !editor_available()
        || app().camera_moved.get()
        || app().printing.get()
        || matches!(app().view.get(), PLAN_VIEW | WALK_VIEW)
        || (canvas_aspect() - app().fit_aspect.get()).abs() < 0.01
    {
        return;
    }
    let camera = unsafe { PlanRef::from_raw(app().lens.get()) };
    if camera.is_null() {
        return;
    }
    if camera.has(c"section") {
        if camera.option(c"fit", true) {
            if let Some(copy) = camera.duplicate() {
                unsafe { use_lens(copy) };
            }
        }
    } else if camera.id().is_empty() {
        unsafe { refit_overview() };
    }
}

/// # Safety
/// The owner thread supplies a stable drawing, active floor, room graph
/// and scene library. The old lens is detached before it is released.
#[no_mangle]
pub unsafe extern "C" fn frame_view() {
    if !editor_available() {
        return;
    }
    let view = app().view.get();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let floor = drawing.field(c"levels").at(app().level.get());
    let fresh = FreshCamera::new(
        view,
        drawing.settings().field(c"cameraDefaults"),
        floor.id(),
    );
    unsafe { replace_lens(Some(fresh.lens)) };
    app().fov.set(fresh.fov);
    if view != WALK_VIEW {
        unsafe { fit_overview() };
    } else {
        let lib = unsafe { PlanRef::from_raw(scene_library().data) };
        let bounds = model_extent(lib, drawing).bounds;
        let rooms = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
        let target = rooms
            .rooms()
            .first()
            .map_or_else(|| mul(add(bounds.lo, bounds.hi), 0.5), |room| room.label);
        let base = unsafe { walking_height(drawing, floor, target) };
        app().target.set(target);
        app()
            .distance
            .set(fmax(200., dist(bounds.lo, bounds.hi) * 1.22));
        app().pitch.set(fresh.pitch);
        app().focus_length.set(100.);
        app().yaw.set(0.);
        app().walk_base.set(base);
        app().eye.set(base + fresh.eye_height);
    }
    if !app().printing.get() {
        unsafe { nav_reset() };
    }
}

const MAP_WIDTH: i32 = 300;
const MAP_HEIGHT: i32 = 220;
const MAP_INSET: i32 = 14;

#[derive(Clone, Copy, PartialEq, Eq)]
struct MapRequest {
    drawing: DrawingMark,
    generation: u64,
    width: i32,
    height: i32,
    dpi: i32,
}

impl MapRequest {
    fn capture(width: i32, height: i32) -> Option<Self> {
        Some(Self {
            drawing: DrawingMark::capture()?,
            generation: MAP_GENERATION.get(),
            width,
            height,
            dpi: ui_dpi(),
        })
    }
    fn current(self) -> bool {
        Self::capture(self.width, self.height) == Some(self)
    }
}

struct WalkMap {
    request: MapRequest,
    center: V,
    pixels: Vec<u32>,
}

thread_local! {
    // A draw keeps its snapshot across invalidation, never a borrowed TLS slot.
    static FLOOR_MAP: std::cell::RefCell<Option<std::rc::Rc<WalkMap>>> = const { std::cell::RefCell::new(None) };
    static MAP_GENERATION:std::cell::Cell<u64>=const{std::cell::Cell::new(0)};
}

#[no_mangle]
pub extern "C" fn invalidate_walk_map() {
    MAP_GENERATION.set(MAP_GENERATION.get().wrapping_add(1));
    FLOOR_MAP.set(None);
}

fn overlay_rect(left: i32, top: i32, right: i32, bottom: i32) -> tagRECT {
    tagRECT {
        left,
        top,
        right,
        bottom,
    }
}

/// # Safety
/// Run on the editor thread with a live drawing, font and plan renderer.
/// No native operation may retain the private surface or its DC.
unsafe fn map_image(request: MapRequest) -> Option<WalkMap> {
    let (w, h) = (request.width, request.height);
    let center = app().target.get();
    let mut surface = MemorySurface::dib(w, h)?;
    // SAFETY: PlanOutput pins editor dispatch and restores the original
    // plan state before the label is drawn or any pixels are read.
    unsafe {
        let _state = PlanOutput::begin(
            app().level.get(),
            PlanOutputOptions::default(),
            center,
            request.dpi as f64 / 192.,
            w,
            h,
        );
        render_plan(surface.dc());
    }
    if !request.current() {
        return None;
    }
    {
        let mut canvas = surface.drawing()?;
        let colors = ui_colors();
        canvas.frame(overlay_rect(0, 0, w, h), colors.border);
        let label = overlay_rect(1, 1, ui_px(74), ui_px(19));
        canvas.fill(label, colors.chrome);
        // SAFETY: the editor owns the font through this synchronous draw.
        unsafe {
            canvas.use_font(app().font.get());
        }
        let name: Vec<_> = "Floor Plan".encode_utf16().collect();
        canvas.centered(label, colors.muted, &name);
    }
    let mut bitmap = surface.finish();
    // SAFETY: the drawing DC has been released, and GDI has no other user.
    let pixels = unsafe { bitmap.pixels_mut()? }
        .iter()
        .map(|&c| swap_red_blue(c) | 0xff000000)
        .collect();
    request.current().then_some(WalkMap {
        request,
        center,
        pixels,
    })
}

#[test]
fn walk_map_rejects_an_invalidated_frame_or_a_different_drawing_on_the_same_floor() {
    with_test_editor(|| {
        let mut drawing = json::Owned::empty_object();
        let editor = app();
        let doc = Document {
            plan: drawing.as_mut_ptr(),
            ..editor.doc.get()
        };
        let _restore = TemporaryCell::new(&editor.doc, doc);
        let request = MapRequest::capture(300, 220).unwrap();
        assert!(request.current());
        invalidate_walk_map();
        assert!(!request.current());
        let next = MapRequest::capture(300, 220).unwrap();
        editor.doc.set(Document {
            instance: doc.instance.wrapping_add(1),
            ..doc
        });
        assert!(!next.current());
        editor.doc.set(Document {
            revision: doc.revision.wrapping_add(1),
            ..doc
        });
        assert!(!next.current());
        editor.doc.set(doc);
        assert!(next.current());
    });
}

/// # Safety
/// The editor drawing must stay live while creating the plan image.
unsafe fn minimap() {
    let inset = ui_px(MAP_INSET);
    let factor = ui_dpi() as f64 / 96.;
    let w = ui_px(MAP_WIDTH).min(app().width.get() / 2 - inset - ui_px(6));
    let h = ui_px(MAP_HEIGHT).min(app().height.get() / 2 - inset - ui_px(6));
    let mut map = None;
    let mut delta = V::default();
    if !app().tiled.get() && w >= ui_px(110) && h >= ui_px(80) {
        if let Some(request) = MapRequest::capture(w, h) {
            map = FLOOR_MAP.with_borrow(Clone::clone);
            if let Some(old) = &map {
                delta = mul(sub(app().target.get(), old.center), 0.5 * factor);
            }
            if map.as_ref().is_none_or(|old| {
                old.request != request
                    || delta.x.abs() > w as f64 * 0.3
                    || delta.y.abs() > h as f64 * 0.3
            }) {
                // SAFETY: the site remains stable through this plan render.
                map = unsafe { map_image(request) }.map(std::rc::Rc::new);
                if request.current() {
                    FLOOR_MAP.set(map.clone());
                }
                delta = V::default();
            }
        }
    }
    draw_minimap(map.as_deref(), delta, inset, factor);
}

fn draw_minimap(map: Option<&WalkMap>, delta: V, inset: i32, factor: f64) {
    if map.is_none() && !walker_locked() {
        return;
    }
    let (width, height) = (app().width.get(), app().height.get());
    let locked = walker_locked();
    let yaw = app().yaw.get();
    gl::draw_layer(gl::Layer::Map { width, height }, |pass| {
        glDisable(2896);
        glDisable(2929);
        glDisable(2884);
        glDisable(3553);
        glDisable(3042);
        glDisable(2912);
        glPolygonMode(1032, 6914);
        if let Some(map) = map {
            let (w, h) = (map.request.width, map.request.height);
            glEnable(3089u32);
            glScissor(inset, inset, w, h);
            glRasterPos2i(inset, height - inset);
            gl::draw_pixels(w, h, &map.pixels);
            glTranslated(
                (inset as f64) + (w as f64) * 0.5f64 + delta.x,
                (((height - inset) as f64) - (h as f64) * 0.5f64) + delta.y,
                0.0f64,
            );
            glScaled(factor, factor, 1.0f64);
            glRotated(
                ((-yaw) * 180.0f64) / 3.141592653589793f64,
                0.0f64,
                0.0f64,
                1.0f64,
            );
            glEnable(3042u32);
            glBlendFunc(770u32, 771u32);
            glColor4ub(224u8, 85u8, 47u8, 46u8);
            pass.vertices(gl::Primitive::TriangleFan, |vertices| {
                vertices.pixel(0, 0);
                for i in -12..=12 {
                    vertices.screen(60. * sin(i as f64 / 24.), -60. * cos(i as f64 / 24.));
                }
            });
            glDisable(3042);
            glColor3ub(224, 85, 47);
            pass.vertices(gl::Primitive::Triangles, |vertices| {
                vertices.pixel(0, -10);
                vertices.pixel(-6, 6);
                vertices.pixel(6, 6);
            });
            glDisable(3089u32);
        }
        if locked {
            glLoadIdentity();
            glTranslated((width as f64) * 0.5f64, (height as f64) * 0.5f64, 0.0f64);
            glScaled(factor, factor, 1.0f64);
            glColor3ub(35u8, 35u8, 35u8);
            glRecti(-6i32, -2i32, 6, 2);
            glRecti(-2i32, -6i32, 2, 6);
            glColor3ub(255u8, 255u8, 255u8);
            glRecti(-5i32, -1i32, 5, 1);
            glRecti(-1i32, -5i32, 1, 5);
        }
    });
}

#[no_mangle]
pub unsafe extern "C" fn paint_gl() {
    if !on_editor_thread()
        || app().width.get() < 1
        || app().height.get() < 1
        || !gl::can_paint_window()
    {
        return;
    }
    if !gl::bind_window() {
        release_gl();
        let window = app().gl.get();
        // SAFETY: no message loop runs while displaying this failure on the
        // editor thread. Release the DC to this exact window on every exit.
        let Some(dc) = ClientDc::acquire(window) else {
            return;
        };
        let mut r = tagRECT::default();
        GetClientRect(window, &mut r);
        DrawTextW(
            dc.raw(),
            wide_ptr!("OpenGL could not initialize."),
            -1i32,
            &raw mut r,
            ((1 | 4) | 32) as u32,
        );
        return;
    }
    if let Some(frame) = gl::Frame::begin() {
        draw_view(&frame, None);
        frame.present();
    }
}

#[no_mangle]
pub unsafe extern "C" fn render_gl() {
    if let Some(frame) = gl::Frame::begin() {
        draw_view(&frame, None);
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct RoomCard {
    pub center: V3,
    pub half: V,
    pub texture: u32,
    pub tag: *mut Json,
    pub floor: i32,
    pub screen: Bounds,
    pub depth: f64,
    pub through: bool,
}
// Rasterize at the original fixed resolution in plan units. The private
// measuring DC is destroyed before the font owners even on an early exit.
struct CardPainter {
    measure: MemoryDc,
    title: UiFont,
    detail: UiFont,
    pen: Pen,
}

impl CardPainter {
    fn new() -> Option<Self> {
        Some(Self {
            measure: MemoryDc::screen()?,
            title: UiFont::new(-60, 0, 600, false, false, 4)?,
            detail: UiFont::new(-38, 0, 400, false, false, 4)?,
            pen: Pen::solid(2, 0xafb4b7)?,
        })
    }

    fn dimensions(&mut self, text: &[Vec<u16>]) -> Option<(i32, i32, usize)> {
        if !(1..=12).contains(&text.len()) {
            return None;
        }
        let mut width = 0;
        for (i, line) in text.iter().enumerate() {
            let font = if i == 0 { &self.title } else { &self.detail };
            width = width.max(self.measure.measure(font, line)?.cx);
        }
        let w = width.saturating_add(44).clamp(64, 1024);
        let h = 101 + (text.len() as i32 - 1) * 48;
        let cost = (w as usize).next_power_of_two() * (h as usize).next_power_of_two() * 4;
        Some((w, h, cost))
    }

    fn paint(&self, text: &[Vec<u16>], w: i32, h: i32) -> Option<OwnedBitmap> {
        let mut surface = MemorySurface::dib(w, -h)?;
        {
            let mut canvas = surface.drawing()?;
            if !canvas
                .pen(&self.pen)?
                .rounded(overlay_rect(1, 1, w - 1, h - 1), 28, 0xffffff)
            {
                return None;
            }
            canvas.transparent();
            for (i, line) in text.iter().enumerate() {
                let (top, height, ink, font) = if i == 0 {
                    (17, 66, 0x24292b, &self.title)
                } else {
                    (83 + (i as i32 - 1) * 48, 48, 0x46545b, &self.detail)
                };
                let bounds = overlay_rect(17, top, w - 17, top + height);
                canvas.text(font)?.centered_label(bounds, ink, line);
            }
        }
        Some(surface.finish())
    }

    fn texture(&mut self, lines: &CaptionText, budget: &mut usize) -> Option<(u32, V)> {
        let text: Vec<Vec<u16>> = lines
            .lines()
            .map(|line| windows_units(line.text).collect())
            .collect();
        let (w, h, cost) = self.dimensions(&text)?;
        let remaining = budget.checked_sub(cost)?;
        let mut bitmap = self.paint(&text, w, h)?;
        // SAFETY: the private DC has been dropped. Only this bitmap owns
        // the mapping, and OpenGL copies the slice before returning.
        let pixels = unsafe { bitmap.pixels_mut() }?;
        for pixel in pixels.iter_mut() {
            let color = *pixel & 0xffffff;
            *pixel = match color {
                0 => 0x00ffffff,
                0xffffff => 0xdbffffff,
                _ => color | 0xff000000,
            };
        }
        let texture = gl::upload_bgra(gl::TextureUpload::New, w, h, pixels)?;
        *budget = remaining;
        Some((texture, v(f64::from(w) / 11., f64::from(h) / 11.)))
    }
}

fn card_levels(
    count: i32,
    current: i32,
    top: bool,
    floor_view: bool,
    lower: bool,
) -> impl Iterator<Item = i32> {
    (0..count)
        .map(move |offset| {
            (i64::from(current) + i64::from(offset)).rem_euclid(i64::from(count)) as i32
        })
        .filter(move |&index| {
            (!top || index <= current)
                && (!floor_view || index == current || (index < current && lower))
        })
}

fn build_room_cards(
    lib: PlanRef<'_>,
    source: PlanRef<'_>,
    camera: PlanRef<'_>,
    cuts: Cuts,
    headset: bool,
) {
    if !app().preview_hosts.get().is_null()
        || (!headset && app().view.get() == FRAME_VIEW)
        || !layer_visible(source, c"room-labels-3d", true)
    {
        return;
    }
    let Some(mut painter) = CardPainter::new() else {
        return;
    };
    let tags = source.field(c"roomTags");
    let levels = source.field(c"levels");
    let order = card_levels(
        levels.count(),
        app().level.get(),
        !camera.field(c"_topLevel").is_null(),
        !headset && app().view.get() == FLOOR_VIEW,
        camera.option(c"showLowerFloors", true),
    );
    let mut budget = 24 * 1024 * 1024;
    let mut cards = Vec::new();
    'levels: for floor in order {
        let level = levels.at(floor);
        let elevation = level.num(c"elevation");
        let faces = DetectedFaces::new(source, level.id());
        for (index, room) in faces.rooms().iter().enumerate() {
            let tag = tags.resolve_child(room.tag);
            let lines = room_caption_text(lib, source, tag, room, faces.corners(index), true);
            if !lines.has_name() {
                continue;
            }
            let center = V3 {
                x: lines.anchor.x,
                z: lines.anchor.y,
                y: elevation + floor_adjustment(tag) + 60.,
            };
            if cuts
                .as_slice()
                .iter()
                .any(|plane| dot3(plane.n, center) + plane.k < 0.)
            {
                continue;
            }
            let Some((texture, half)) = painter.texture(&lines, &mut budget) else {
                continue;
            };
            cards.push(RoomCard {
                center,
                half,
                texture,
                tag: tag.as_ptr().cast_mut(),
                floor,
                ..Default::default()
            });
            if budget == 0 || cards.len() >= 512 {
                break 'levels;
            }
        }
    }
    gl::set_cards(source, cards);
}

#[test]
fn room_cards_visit_active_floor_first_and_obey_camera_limits() {
    let order = |count, current, top, view, lower| {
        card_levels(count, current, top, view, lower).collect::<Vec<_>>()
    };
    assert!(order(0, 0, false, false, true).is_empty());
    assert_eq!(order(4, 2, false, false, true), [2, 3, 0, 1]);
    assert_eq!(order(4, 2, true, false, true), [2, 0, 1]);
    assert_eq!(order(4, 2, false, true, false), [2]);
    assert_eq!(order(4, 2, false, true, true), [2, 0, 1]);
    assert_eq!(order(2, i32::MAX, false, false, true), [1, 0]);
}

#[test]
fn room_card_painter_keeps_a_private_surface_and_bounded_texture_size() {
    let mut painter = CardPainter::new().unwrap();
    let mut text = vec![vec![b'W' as u16]; 13];
    assert!(painter.dimensions(&text).is_none());
    assert!(painter.dimensions(&[]).is_none());
    text.pop();
    text[0] = vec![b'W' as u16; 1023];
    let (w, h, cost) = painter.dimensions(&text).unwrap();
    assert_eq!((w, h, cost), (1024, 629, 4194304));
    let mut bitmap = painter.paint(&text, w, h).unwrap();
    std::mem::drop(painter);
    // SAFETY: paint returned an owned, deselected bitmap.
    let pixels = unsafe { bitmap.pixels_mut() }.unwrap();
    assert_eq!(pixels.len(), (w * h) as usize);
    assert!(pixels.contains(&0xffffff));
    assert_eq!(pixels[0], 0);
}

fn draw_room_cards(walk: bool) {
    let count = gl::card_count();
    if count == 0 {
        return;
    }
    let m = gl::modelview();
    let p = gl::projection();
    let viewport = gl::viewport();
    let u: V3 = V3 {
        x: m[0],
        y: m[4],
        z: m[8],
    };
    let v0: V3 = V3 {
        x: m[1],
        y: m[5],
        z: m[9],
    };
    gl::draw_layer(gl::Layer::Scene, |pass| {
        glDisable(2896u32);
        glDisable(2884u32);
        glDepthMask(0u8);
        glEnable(3553u32);
        glEnable(3042u32);
        glBlendFunc(770u32, 771u32);
        glColor4ub(255u8, 255u8, 255u8, 255u8);
        for index in (0..count).rev() {
            let Some(mut card) = gl::card(index) else {
                continue;
            };
            card.screen = Bounds::default();
            card.through = !walk && app().level.get() == card.floor;
            if card.through {
                glDisable(2929);
            } else {
                glEnable(2929);
            }
            glBindTexture(3553, card.texture);
            let a = times(u, card.half.x);
            let b = times(v0, card.half.y);
            let left = plus(card.center, times(a, -1.0));
            let right = plus(card.center, a);
            let q = [
                plus(left, b),
                plus(right, b),
                plus(right, times(b, -1.0)),
                plus(left, times(b, -1.0)),
            ];
            pass.vertices(gl::Primitive::Quads, |vertices| {
                for (i, &point) in q.iter().enumerate() {
                    vertices.mapped(point, i32::from(i == 1 || i == 2), i32::from(i >= 2));
                }
            });
            for point in [q[0], q[2]] {
                if let Some(screen) = gl::project(point, &m, &p, &viewport) {
                    if (0.0..=1.0).contains(&screen.z) {
                        card.depth = screen.z;
                        geometry::grow(
                            &mut card.screen,
                            v(screen.x, f64::from(viewport[3]) - screen.y),
                        );
                    }
                }
            }
            gl::update_card(index, card);
        }
    });
}

/// # Safety
/// The active drawing and library must remain readable on the editor thread.
/// A successful hit borrows a room tag from the current drawing.
#[no_mangle]
pub unsafe extern "C" fn room_card_hit(x: i32, y: i32) -> *mut Json {
    if !on_editor_thread() || app().rebuild.get() {
        return null_mut();
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if !layer_visible(drawing, c"room-labels-3d", true) {
        return null_mut();
    }
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    for index in 0..gl::card_count() {
        let Some((card, owner)) = gl::card_target(index) else {
            continue;
        };
        let b = card.screen;
        if !b.valid
            || !(b.lo.x..=b.hi.x).contains(&f64::from(x))
            || !(b.lo.y..=b.hi.y).contains(&f64::from(y))
        {
            continue;
        }
        if !card.through && gl::is_current() {
            let mut depth = [1.0f32];
            let row = app().height.get().saturating_sub(1).saturating_sub(y);
            if !gl::read_depth(x, row, 1, 1, &mut depth)
                || f64::from(depth[0]) + 0.0001 < card.depth
            {
                continue;
            }
        }
        // The address in the ABI record can be reused after an undo or
        // document change. Resolve the original row in the live drawing.
        let Some(i) = owner.locate(drawing) else {
            continue;
        };
        let live = drawing.field(c"roomTags").at(i);
        if live.as_ptr().cast_mut() == card.tag && !group_locked(lib, drawing, c"roomTags", live) {
            return live.as_ptr().cast_mut();
        }
    }
    null_mut()
}

/// # Safety
/// Provide a writable bottom-up GDI image containing w * h pixels. The
/// pointer must be unique and no GDI operation may write during the upload.
#[no_mangle]
pub unsafe extern "C" fn overlay_pixels(pixels: *mut u32, w: i32, h: i32, left: i32, bottom: i32) {
    let Some(n) = gl::pixel_count(w, h) else {
        return;
    };
    if pixels.is_null() || !pixels.is_aligned() || GdiFlush() == 0 {
        return;
    }
    // SAFETY: the host owns the image and guarantees the checked dimensions.
    overlay_image(
        unsafe { std::slice::from_raw_parts_mut(pixels, n) },
        w,
        h,
        left,
        bottom,
    );
}

pub(crate) fn overlay_image(pixels: &mut [u32], w: i32, h: i32, left: i32, bottom: i32) {
    if gl::pixel_count(w, h) != Some(pixels.len()) || !gl::is_current() {
        return;
    }
    let (width, height) = (app().width.get(), app().height.get());
    if width <= 0 || height <= 0 {
        return;
    }
    gl::draw_layer(gl::Layer::Label, |_| {
        for pixel in pixels.iter_mut().filter(|c| **c != 0) {
            *pixel = swap_red_blue(*pixel) | 0xff000000;
        }
        glDisable(2929);
        glDisable(2896);
        glDisable(3553);
        glEnable(3008);
        glAlphaFunc(516, 0.5);
        glRasterPos2d(
            2. * left as f64 / width as f64 - 1.,
            2. * bottom as f64 / height as f64 - 1.,
        );
        gl::draw_pixels(w, h, pixels);
    });
}

fn compass_heading(degrees: f64) -> &'static str {
    const NAMES: [&str; 16] = [
        "N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW",
        "NW", "NNW",
    ];
    NAMES[round(degrees360(degrees) / 22.5) as usize % NAMES.len()]
}

fn sky_title(moon: bool, angle: V, north: f64) -> String {
    let body = if moon { "Moon" } else { "Sun" };
    format!(
        "{} {:.0}° {}",
        body,
        angle.y,
        compass_heading(angle.x - north)
    )
}

fn paint_sky_indicator(
    canvas: &mut SurfaceDrawing<'_>,
    angle: V,
    north: f64,
    moon: bool,
    w: i32,
    h: i32,
) {
    let az = angle.x * std::f64::consts::PI / 180.;
    let radius = ui_px(4) as f64 + ui_px(34) as f64 * (1. - clamp(angle.y, 0., 90.) / 90.);
    let x = w / 2 + round(sin(az) * radius) as i32;
    let y = ui_px(44) - round(cos(az) * radius) as i32;
    let colors = ui_colors();
    let ring = |left, top, right, bottom| {
        overlay_rect(
            w / 2 - ui_px(left),
            ui_px(top),
            w / 2 + ui_px(right),
            ui_px(bottom),
        )
    };
    canvas.ellipse(ring(39, 5, 40, 84), colors.border, colors.raised);
    canvas.ellipse(ring(19, 25, 20, 64), colors.muted, colors.field);
    canvas.rectangle(ring(8, 38, 9, 51), colors.text, colors.field);
    canvas.line(
        tagPOINT {
            x: w / 2 - ui_px(5),
            y: ui_px(49),
        },
        tagPOINT {
            x: w / 2 + ui_px(6),
            y: ui_px(49),
        },
        colors.accent,
    );
    canvas.transparent();
    let heading: Vec<_> = compass_heading(-north).encode_utf16().collect();
    canvas.centered(
        overlay_rect(0, ui_px(7), w, ui_px(25)),
        colors.text,
        &heading,
    );
    let (outline, fill) = if moon {
        (0x9c5838, 0xfad3bd)
    } else {
        (0x0f5bb4, 0x39c2fa)
    };
    canvas.ellipse(
        overlay_rect(x - ui_px(6), y - ui_px(6), x + ui_px(7), y + ui_px(7)),
        outline,
        fill,
    );
    if moon {
        canvas.ellipse(
            overlay_rect(x - ui_px(1), y - ui_px(7), x + ui_px(9), y + ui_px(3)),
            colors.raised,
            colors.raised,
        );
    }
    let label = overlay_rect(0, h - ui_px(24), w, h);
    let title: Vec<_> = sky_title(moon, angle, north).encode_utf16().collect();
    canvas.fill(label, colors.raised);
    canvas.frame(label, colors.border);
    canvas.centered(label, colors.text, &title);
}

/// # Safety
/// Keep the editor font live until this synchronous overlay is drawn.
unsafe fn sky_indicator(drawing: PlanRef<'_>, options: PlanEdit<'_>) {
    let command = app().mouse_nav.get();
    if !matches!(command, SUN_MOVE | MOON_MOVE)
        || app().printing.get()
        || recording_active()
        || app().width.get() < ui_px(160)
        || app().height.get() < ui_px(156)
    {
        return;
    }
    let (w, h) = (ui_px(124), ui_px(116));
    let Some(mut surface) = MemorySurface::dib(w, h) else {
        return;
    };
    let angle = sky_control(drawing, options, command, app().yaw.get());
    let north = drawing.settings().num(c"northAngle");
    {
        let Some(mut canvas) = surface.drawing() else {
            return;
        };
        // SAFETY: the editor lends its font only until the drawing ends.
        unsafe {
            canvas.use_font(app().font.get());
        }
        paint_sky_indicator(&mut canvas, angle, north, command == MOON_MOVE, w, h);
    }
    let mut bitmap = surface.finish();
    // SAFETY: all drawing is complete. Only this owner can access the DIB.
    if let Some(pixels) = unsafe { bitmap.pixels_mut() } {
        overlay_image(
            pixels,
            w,
            h,
            app().width.get() - w - ui_px(12),
            app().height.get() - h - ui_px(12),
        );
    }
}

#[test]
fn overlay_bearings_wrap_at_north_and_track_the_plan_angle() {
    for (degrees, expected) in [
        (0., "N"),
        (-90., "W"),
        (11.25, "NNE"),
        (348.75, "N"),
        (720., "N"),
        (-225., "SE"),
    ] {
        assert_eq!(compass_heading(degrees), expected);
    }
    assert_eq!(sky_title(true, v(180., 47.2), 90.), "Moon 47° E");
    assert_eq!(sky_title(false, v(180., 15.9), 0.), "Sun 16° S");
}

fn coordinate_axes(preferences: PlanRef<'_>) {
    let (width, height) = (app().width.get(), app().height.get());
    if app().printing.get()
        || width < ui_px(152)
        || height < ui_px(152)
        || !preferences.option(c"axesFloating", true)
    {
        return;
    }
    let m = gl::modelview();
    let axes = [v(m[0], m[1]), v(-m[8], -m[9]), v(m[4], m[5])];
    let factor = ui_dpi() as f32 / 96.;
    const GLYPHS: [&[(f64, f64)]; 3] = [
        &[(-3., 4.), (3., -4.), (3., 4.), (-3., -4.)],
        &[(-3., 4.), (0., 0.), (3., 4.), (0., 0.), (0., 0.), (0., -4.)],
        &[
            (-3., 4.),
            (3., 4.),
            (3., 4.),
            (-3., -4.),
            (-3., -4.),
            (3., -4.),
        ],
    ];
    const COLORS: [[u8; 3]; 3] = [[224, 60, 49], [46, 157, 58], [47, 111, 224]];
    gl::draw_layer(gl::Layer::Axes { width, height }, |pass| {
        glDisable(2896);
        glDisable(3553);
        glDisable(2929);
        for ((u, glyph), color) in axes.into_iter().zip(GLYPHS).zip(COLORS) {
            let wing = mul(perp(unit(u)), 2.5);
            let base = mul(u, 21.);
            glLoadIdentity();
            glScalef(factor, factor, 1.);
            glTranslated(44., 44., 0.);
            let [r, g, b] = color;
            glColor3ub(r, g, b);
            glLineWidth(2. * factor);
            pass.vertices(gl::Primitive::Lines, |vertices| {
                vertices.pixel(0, 0);
                vertices.screen(base.x, base.y);
            });
            pass.vertices(gl::Primitive::Triangles, |vertices| {
                for point in [mul(u, 27.), add(base, wing), sub(base, wing)] {
                    vertices.screen(point.x, point.y);
                }
            });
            glTranslated(round(33. * u.x), round(33. * u.y), 0.);
            for (weight, [r, g, b]) in [(3.5, [255; 3]), (1.5, color)] {
                glLineWidth(factor * weight);
                glColor3ub(r, g, b);
                pass.vertices(gl::Primitive::Lines, |vertices| {
                    for &(x, y) in glyph {
                        vertices.screen(x, y)
                    }
                });
            }
        }
    });
}

#[no_mangle]
pub unsafe extern "C" fn render_head(head: *mut HeadView) {
    if let Some(frame) = gl::Frame::begin() {
        // SAFETY: a non-null input points to one initialized pose. Copy
        // before drawing can pump messages or call back into the host.
        draw_view(&frame, head.as_ref().copied());
    }
}

// A built sky owns a reference to its backdrop even when later render
// passes fail. No shallow copy of the native Sky owns that reference.
struct FrameSky(Sky);
impl Drop for FrameSky {
    fn drop(&mut self) {
        // SAFETY: this owner is initialized once by sky_build on a fresh Sky.
        unsafe {
            sky_free(&mut self.0);
        }
    }
}

#[derive(Clone, Copy)]
struct ViewPose {
    target: V3,
    distance: f64,
    yaw: f64,
    pitch: f64,
    fov: f64,
    walk: bool,
    ortho: bool,
}
impl ViewPose {
    fn camera(self, head: Option<HeadView>, lens: PlanRef<'_>) -> (gl::Camera, V3) {
        let far = fmax(1600., self.distance * 4.);
        if let Some(head) = head {
            let projection = gl::Projection::Headset {
                left: head.left,
                right: head.right,
                down: head.down,
                top: head.top,
            };
            return (
                gl::Camera {
                    projection,
                    eye: head.eye,
                    look: plus(head.eye, head.forward),
                    up: head.up,
                    far: fmax(12000., far),
                },
                head.forward,
            );
        }
        let forward = V3 {
            x: -sin(self.yaw) * cos(self.pitch),
            y: -sin(self.pitch),
            z: -cos(self.yaw) * cos(self.pitch),
        };
        let (eye, look) = if self.walk {
            (self.target, plus(self.target, forward))
        } else {
            (
                plus(self.target, times(forward, -self.distance)),
                self.target,
            )
        };
        let projection = if self.ortho {
            gl::Projection::Orthographic {
                half_height: self.distance * 0.52,
            }
        } else {
            gl::Projection::Perspective {
                degrees: if self.fov > 0. {
                    self.fov
                } else if self.walk {
                    67.
                } else {
                    49.
                },
                near: near_clip(self.walk, self.distance, lens),
            }
        };
        let up = V3 {
            x: 0.,
            y: 1.,
            z: 0.,
        };
        (
            gl::Camera {
                projection,
                eye,
                look,
                up,
                far,
            },
            forward,
        )
    }
}

fn daylight(frame: &gl::Frame, sky: &Sky, options: PlanRef<'_>, walk: bool, mode: i32) {
    let light = [sky.key.x as f32, sky.key.y as f32, sky.key.z as f32, 0.];
    let contrast = options.flag(c"shadingContrast");
    let gain = (if contrast { 0.72 } else { 0.46 }) * (sky.intensity / 2.6);
    let power = [
        (gain * sky.tint.x) as f32,
        (gain * sky.tint.y * 0.97) as f32,
        (gain * sky.tint.z * 0.95) as f32,
        1.,
    ];
    let mut ambient = if walk {
        options.num(c"interiorAmbient") * (0.2 + 0.31 * sky.day)
    } else {
        0.18 * (1. - sky.day) * options.num(c"nighttimeAmbient")
            + 0.52 * sky.day * options.num(c"daytimeAmbient")
    };
    if !contrast {
        ambient += 0.15;
    }
    if matches!(mode, LINE_MODE | R_HAND) {
        ambient = 0.77;
    }
    let fill = [ambient as f32, ambient as f32, (ambient + 0.015) as f32, 1.];
    frame.sunlight(fill, power, light);
}

/// # Safety
/// The frame pins the editor, its active drawing, scene sources and
/// callbacks. The input headset pose is copied before any driver call.
pub(crate) unsafe fn draw_view(frame: &gl::Frame, head: Option<HeadView>) {
    let walk = head.is_some() || app().view.get() == WALK_VIEW;
    let ortho = head.is_none() && orthographic_view();
    let (width, height) = head.map_or_else(
        || (app().width.get(), app().height.get()),
        |pose| (pose.width, pose.height),
    );
    if width < 1 || height < 1 {
        return;
    }
    if gl::headset_changed(head.is_some()) {
        app().rebuild.set(true);
    }
    let mut camera = if head.is_none() {
        unsafe { captured_camera() }
    } else {
        json::Owned::empty_object()
    };
    let mut settings = if head.is_some() {
        unsafe { render_settings_for(PlanRef::from_raw(plan()), PlanRef::empty()) }
    } else {
        unsafe { active_render_settings() }
    };
    if head.is_none() {
        unsafe { apply_display_slices(settings.view(), camera.edit()) };
    }
    let lens = camera.as_mut_ptr();
    let options = settings.as_mut_ptr();
    let xray: bool = (app().mep_xray.get() as i32) != 0
        && (head.is_some() || app().view.get() != FRAME_VIEW)
        && app().preview_hosts.get().is_null();
    let mode: i32 = if head.is_some() || (xray as i32) != 0 {
        SHADED
    } else {
        mode_command(settings.view())
    };
    if mode != app().mode.get() {
        app().rebuild.set(true);
        app().mode.set(mode);
    }
    let pose = ViewPose {
        target: V3 {
            x: app().target.get().x,
            y: app().eye.get(),
            z: app().target.get().y,
        },
        distance: app().distance.get(),
        yaw: app().yaw.get(),
        pitch: app().pitch.get(),
        fov: app().fov.get(),
        walk,
        ortho,
    };
    let (view, forward) = pose.camera(head, camera.view());
    let mut backdrop = FrameSky(Sky::default());
    let sky = &mut backdrop.0;
    // SAFETY: these owned inputs and the frame's drawing remain live
    // until the backdrop is released at the end of this view.
    unsafe { sky_build(sky, plan(), options, lens, forward, head.is_none()) };
    if !frame.camera(width, height, sky.background, view) {
        return;
    }
    daylight(frame, sky, settings.view(), walk, mode);
    let eye = view.eye;
    unsafe { illuminate_view(frame, eye) };
    frame.solid_polygons();
    let mut rebuilt = false;
    let camera_xz = v(eye.x, eye.z);
    let selection: u64 = if head.is_none() && !app().printing.get() && !walker_view() {
        selected_key()
    } else {
        0u64
    };
    if (app().rebuild.get() as i32) != 0
        || !gl::DisplayList::Model.available()
        || selection != app().outline_selection.get()
        || (((app().turning_plants.get() as i32) != 0
            || (flag(lens, c"hideFacing".as_ptr().cast_mut()) as i32) != 0)
            && dist(camera_xz, app().image_eye.get())
                > (if head.is_some() { 18.0f64 } else { 0.01f64 }))
    {
        frame.reset_scene();
        mirrors_reset();
        rebuilt = true;
        let mut book = SceneBook::default();
        let raw = book.as_mut_ptr();
        let mut member: *mut Timber = null_mut();
        let member_slot = &raw mut member;
        let Some(recording) = frame.record(gl::DisplayList::Model) else {
            app().rebuild.set(true);
            return;
        };
        let mut sink = TriangleSink {
            recording,
            book: raw,
            member: member_slot,
            display: Display {
                ghost: xray.then(DrawingMesh::default),
                opaque: flag(options, c"opaqueGlass".as_ptr().cast_mut()),
                tinted: flag(options, c"clayUseMaterial".as_ptr().cast_mut()),
                clay: color(text(options, c"clayColor".as_ptr().cast_mut()), 15460578),
                glass: color(text(options, c"glassColor".as_ptr().cast_mut()), 8365775),
                glass_opacity: num(options, c"glassOpacity".as_ptr().cast_mut()),
                outline: selection != 0,
                lines: head.is_none()
                    && !xray
                    && edge_style(mode, PlanRef::from_raw(options)).alpha > 0.,
                ..Default::default()
            },
        };
        if head.is_none() && !app().printing.get() {
            section_mark_reset();
        }
        if matches!(mode, R_GLASS | LINE_MODE | R_TECH | R_HAND) {
            glDisable(2896);
        }
        let floor = head.is_none() && app().view.get() == FLOOR_VIEW;
        if sink.display.outline && selected(app().preview_member.get()) {
            let mut proxy = Timber::default();
            if read_timber(plan(), app().preview_member.get(), &mut proxy) {
                sink.display.proxy = Some(proxy);
            }
        }
        let mut s = Scene {
            lib: scene_library(),
            plan: plan(),
            triangle: Triangle::new(triangle),
            framing: head.is_none() && app().view.get() == FRAME_VIEW,
            ceilings: walk,
            only_level: if floor { level_id() } else { null_mut() },
            omit_roofs: floor,
            glass: Triangle::new(triangle),
            book: raw,
            xray,
            camera: camera_xz,
            drawing_member: if sink.display.outline {
                member_slot
            } else {
                null_mut()
            },
            user: (&raw mut sink).cast(),
            opening_hosts: app().preview_hosts.get(),
            camera_known: true,
            ..Default::default()
        };
        // These calls visit synchronously. No references to the sink,
        // member slot, or book remain live across entry into the builder.
        if (!app().printing.get() || app().image_output.get()) && s.opening_hosts.is_null() {
            draw_ground(&raw mut s, lens, app().level.get(), walk);
        }
        build_view(&raw mut s, lens);
        app().image_eye.set(camera_xz);
        app().turning_plants.set(s.turning_plants);
        let display = sink.display;
        sink.recording.end_batch();
        if let Some(ghost) = display.ghost {
            ghost_edges(&sink.recording, ghost);
        }
        std::mem::drop(sink.recording);
        record_panes(frame, &display.panes);
        if display.selection.edges.len() > 0 {
            record_outline(
                frame,
                display.selection,
                drawing_colors(app().prefs.get()).line,
            );
        }
        record_features(frame, display.features, PlanRef::from_raw(options));
        app().outline_selection.set(selection);
        // Upload once after the list closes so Windows GL does not replay
        // image conversion and mipmap generation for every orbit.
        book.upload_images(|name, w, h, pixels| {
            gl::upload_bgra(gl::TextureUpload::Reserved(name), w, h, pixels);
        });
        let source = PlanRef::from_raw(plan());
        if layer_visible(source, c"room-labels-3d", true) {
            let cuts = read_camera_cuts(
                PlanRef::from_raw(scene_library().data),
                source,
                camera.view(),
            );
            build_room_cards(
                PlanRef::from_raw(scene_library().data),
                source,
                camera.view(),
                cuts,
                head.is_some(),
            );
        }
        glBindTexture(3553, 0);

        app().rebuild.set(false);
    }
    if head.is_none()
        && !ortho
        && (flag(options, c"reflections".as_ptr().cast_mut()) as i32) != 0
        && !app().mirrors.get().is_null()
    {
        reflect_scene(frame, eye);
    } else {
        frame.play(gl::DisplayList::Model);
    }
    let trace: bool = head.is_none()
        && app().mode.get() == R_PBR
        && !ortho
        && !study_running()
        && !walk_playing()
        && !recording_active();
    if head.is_none() && !trace && !app().printing.get() {
        preview_stop();
    }
    let traced: bool =
        (trace as i32) != 0 && (preview_trace(options, lens, GetTickCount64()) as i32) != 0;
    if head.is_none() && !xray && !traced {
        render_effects(options, lens, sky, rebuilt);
    }
    if !traced {
        frame.play(gl::DisplayList::Panes);
    }
    if head.is_none() && !xray {
        frame.play(gl::DisplayList::Features);
    }
    draw_room_cards(walk);
    if head.is_none()
        && !app().printing.get()
        && !recording_active()
        && app().view.get() != FRAME_VIEW
    {
        draw_light_positions();
    }
    if selection != 0 {
        frame.play(gl::DisplayList::Outline);
    }
    if head.is_none() {
        sky_indicator(PlanRef::from_raw(plan()), settings.edit());
    }
    std::mem::drop(backdrop);
    std::mem::drop(camera);
    std::mem::drop(settings);
    if head.is_some() {
        return;
    }
    coordinate_axes(unsafe { PlanRef::from_raw(app().prefs.get()) });
    if !app().printing.get()
        && (app().model_hover.get() as i32) != 0
        && app().drag.get() == 0
        && (camera_placement(app().tool.get()) as i32) != 0
    {
        model_place(app().model_pixel.get(), true);
    }
    if !app().printing.get() && app().drag.get() == 5 {
        region_preview();
    }
    section_overlay();
    if !app().printing.get() && (recording_active() as i32) != 0 {
        recording_draw();
    }
    if (walker_view() as i32) != 0 && !app().printing.get() {
        minimap();
    }
}

struct CameraPlacement {
    view: i32,
    ortho: bool,
    level: std::ffi::CString,
    elevation: f64,
    moved: bool,
    fov: f64,
    position: V3,
    target: V3,
}

impl CameraPlacement {
    fn write(self, mut draft: PlanEdit<'_>) {
        if !draft.view().has(c"view") {
            draft.set_text(
                c"view",
                if self.view == WALK_VIEW {
                    c"camera"
                } else if self.ortho {
                    c"ortho-overview"
                } else {
                    c"overview"
                },
            );
        }
        if matches!(self.view, WALK_VIEW | FLOOR_VIEW) {
            draft.set_text(c"levelId", &self.level);
        }
        if self.view == WALK_VIEW {
            draft.set_number(c"eyeHeight", self.position.y - self.elevation);
        }
        if draft.view().has(c"section") && self.moved {
            draft.set_flag(c"fit", false);
        }
        draft.set_text(
            c"kind",
            if self.ortho {
                c"orthographic"
            } else {
                c"perspective"
            },
        );
        draft.set_number(c"fov", self.fov);
        for (key, point) in [(c"position", self.position), (c"target", self.target)] {
            set_camera_point(&mut draft, key, v(point.x, point.z), point.y);
        }
    }
}

fn inherited_camera_fields(
    lens: PlanRef<'_>,
    stored: PlanRef<'_>,
    copy_notes: bool,
) -> json::Owned {
    let mut inherited = json::Owned::empty_object();
    for field in lens.children() {
        let Some(key) = field.key() else {
            continue;
        };
        if !key.to_bytes().starts_with(b"_")
            && !matches!(key.to_bytes(), b"notes" | b"id" | b"name" | b"auto")
        {
            inherited.edit().copy_value(key, field);
        }
    }
    if copy_notes {
        let source = if stored.is_null() { lens } else { stored };
        inherited
            .edit()
            .copy_value(c"notes", source.field(c"notes"));
    }
    inherited
}

/// A complete snapshot of the placement and inherited fields. Taking
/// the snapshot first allows the native result to be the live lens or
/// the saved camera itself without invalidating a borrowed field.
pub(crate) struct CapturedView {
    inherited: json::Owned,
    placement: CameraPlacement,
}

impl CapturedView {
    /// # Safety
    /// Run on the editor thread with a live scene, drawing and camera.
    /// The destination is used only to determine field inheritance.
    pub(crate) unsafe fn for_target(destination: *const Json) -> Self {
        let editor = app();
        let view = editor.view.get();
        let (target, eye, yaw, pitch, distance) = if view <= PLAN_VIEW {
            let pose = overview_pose(ORBIT_VIEW, PlanRef::empty(), 49., unsafe {
                overview_box(ORBIT_VIEW)
            });
            (
                v(pose.target.x, pose.target.z),
                pose.target.y,
                pose.yaw,
                pose.pitch,
                pose.distance,
            )
        } else {
            (
                editor.target.get(),
                editor.eye.get(),
                editor.yaw.get(),
                editor.pitch.get(),
                editor.distance.get(),
            )
        };
        // SAFETY: all source data is copied before returning the snapshot.
        // No calls to the window system occur while reading these roots.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let floor = drawing.field(c"levels").at(editor.level.get());
        let lens = unsafe { PlanRef::from_raw(editor.lens.get()) };
        let ortho = orthographic(view, lens);
        let inherited = if view > PLAN_VIEW && !lens.is_null() && lens.as_ptr() != destination {
            let stored = saved_lens(drawing, lens);
            inherited_camera_fields(
                lens,
                stored,
                stored.is_null() || destination != stored.as_ptr(),
            )
        } else {
            json::Owned::empty_object()
        };
        let walk = view == WALK_VIEW;
        let fov = if ortho {
            distance * 1.04
        } else if view <= PLAN_VIEW {
            49.
        } else if editor.fov.get() > 0. {
            editor.fov.get()
        } else if walk {
            67.
        } else {
            49.
        };
        let point = |k: f64| V3 {
            x: target.x + k * sin(yaw) * cos(pitch),
            y: eye + k * sin(pitch),
            z: target.y + k * cos(yaw) * cos(pitch),
        };
        let position = point(if walk { 0. } else { distance });
        let target = point(if walk {
            -editor.focus_length.get().max(1.)
        } else {
            0.
        });
        let placement = CameraPlacement {
            view,
            ortho,
            level: floor.id().to_owned(),
            elevation: floor.num(c"elevation"),
            moved: editor.camera_moved.get(),
            fov,
            position,
            target,
        };
        Self {
            inherited,
            placement,
        }
    }

    /// # Safety
    /// Called on the editor thread with a live scene, drawing and camera.
    /// The result will be used as an independent view.
    pub(crate) unsafe fn capture() -> Self {
        unsafe { Self::for_target(std::ptr::null()) }
    }

    pub(crate) fn write_to(self, mut target: PlanEdit<'_>) {
        // A captured section replaces the old section as a whole.
        // Merging nested fields would retain settings from a prior lens.
        for value in self.inherited.view().children() {
            if let Some(key) = value.key() {
                target.copy_value(key, value);
            }
        }
        self.placement.write(target);
    }

    pub(crate) fn into_camera(mut self) -> json::Owned {
        self.placement.write(self.inherited.edit());
        self.inherited
    }
}

/// # Safety
/// The editor thread owns the drawing and all its scene resources.
pub(crate) unsafe fn captured_camera() -> json::Owned {
    unsafe { CapturedView::capture() }.into_camera()
}

/// # Safety
/// Called on the editor thread with a live scene. The destination is
/// writable after the initial snapshot, even when it is the active lens.
#[no_mangle]
pub unsafe extern "C" fn capture_camera(camera: *mut Json) {
    if camera.is_null() || !editor_available() {
        return;
    }
    let snapshot = unsafe { CapturedView::for_target(camera) };
    snapshot.write_to(unsafe { PlanEdit::from_raw(camera) });
}

#[test]
fn a_camera_keeps_its_own_identity_and_inherits_only_the_saved_notes() {
    let mut lens=json::Owned::from_bytes(br#"{"id":"saved","name":"View","notes":"scratch","_scale":2,"auto":"left","section":{"sides":true},"view":"elevation"}"#).unwrap();
    let saved = json::Owned::from_bytes(br#"{"id":"saved","notes":"published"}"#).unwrap();
    let inherited = inherited_camera_fields(lens.view(), saved.view(), true);
    lens.edit().unset(c"section");
    assert!(inherited.view().field(c"section").flag(c"sides"));
    assert!(inherited.view().is(c"notes", c"published"));
    for key in [c"name", c"id", c"_scale", c"auto"] {
        assert!(!inherited.view().has(key));
    }
    assert!(!inherited_camera_fields(lens.view(), saved.view(), false)
        .view()
        .has(c"notes"));
    assert!(inherited_camera_fields(lens.view(), PlanRef::empty(), true)
        .view()
        .is(c"notes", c"scratch"));
}

pub(crate) fn view_for_camera(cam: PlanRef<'_>) -> i32 {
    let name = cam.text(c"view");
    match name.to_bytes() {
        b"floor-overview" => FLOOR_VIEW,
        b"framing" => FRAME_VIEW,
        _ if cam.is(c"kind", c"orthographic") => match cam.text(c"auto").to_bytes() {
            b"front" | b"back" => FRONT_VIEW,
            b"left" | b"right" => SIDE_VIEW,
            _ => ISO_VIEW,
        },
        b"camera" => WALK_VIEW,
        b"" if camera_range(cam) <= 1.01 => WALK_VIEW,
        _ => ORBIT_VIEW,
    }
}

pub(crate) fn camera_range(cam: PlanRef<'_>) -> f64 {
    let height = cam.field(c"position").num(c"y") - cam.field(c"target").num(c"y");
    hypot(
        dist(
            camera_plan_point(cam, c"position"),
            camera_plan_point(cam, c"target"),
        ),
        height,
    )
}

pub(crate) fn usable_camera(cam: PlanRef<'_>) -> bool {
    cam.field(c"position").kind() == OBJECT
        && cam.field(c"target").kind() == OBJECT
        && (1e-5..=100_000_000.).contains(&camera_range(cam))
}

/// # Safety
/// The camera is readable or null for this call.
#[no_mangle]
pub unsafe extern "C" fn camera_view_kind(cam: *mut Json) -> i32 {
    view_for_camera(unsafe { PlanRef::from_raw(cam) })
}

/// # Safety
/// The camera is readable or null for this call.
#[no_mangle]
pub unsafe extern "C" fn camera_usable(cam: *mut Json) -> bool {
    usable_camera(unsafe { PlanRef::from_raw(cam) })
}

/// Keep all model reads and lens fitting independent of the editor.
/// A rejected pose never replaces the previous lens.
struct LensPose {
    lens: json::Owned,
    kind: i32,
    level: Option<i32>,
    section: bool,
    eye: f64,
    center: V,
    yaw: f64,
    pitch: f64,
    fov: f64,
    distance: f64,
    range: f64,
}

impl LensPose {
    fn from_snapshot(
        mut lens: json::Owned,
        lib: PlanRef<'_>,
        drawing: PlanRef<'_>,
        aspect: f64,
    ) -> Option<Self> {
        let cam = lens.view();
        if !cam.has(c"position") || !cam.has(c"target") {
            return None;
        }
        let section = cam.has(c"section");
        if section && cam.option(c"fit", true) {
            fit_section_view(lens.edit(), model_extent(lib, drawing), aspect);
        }
        let cam = lens.view();
        let position = camera_plan_point(cam, c"position");
        let target = camera_plan_point(cam, c"target");
        let d = sub(position, target);
        let y = cam.field(c"position").num(c"y");
        let target_y = cam.field(c"target").num(c"y");
        let h = y - target_y;
        let range = hypot(length(d), h);
        if !(1e-5..=100_000_000.).contains(&range) {
            return None;
        }
        let kind = view_for_camera(cam);
        let walk = kind == WALK_VIEW;
        let levels = drawing.field(c"levels");
        let level = (0..levels.count()).find(|&i| cam.is(c"levelId", levels.at(i).id()));
        let fov = clamp(cam.number(c"fov", if walk { 55. } else { 49. }), 5., 150.);
        let distance = if cam.is(c"kind", c"orthographic") {
            clamp(cam.number(c"fov", range * 1.04) / 1.04, 1., 100_000_000.)
        } else {
            fmax(1., range)
        };
        let vertical = std::f64::consts::FRAC_PI_2 - 1e-5;
        Some(Self {
            lens,
            kind,
            level,
            section,
            eye: if walk { y } else { target_y },
            center: if walk { position } else { target },
            yaw: atan2(d.x, d.y),
            pitch: clamp(atan2(h, length(d)), -vertical, vertical),
            fov,
            distance,
            range,
        })
    }
}

/// # Safety
/// Run on the current editor thread with exclusive access to its active
/// lens. The drawing, walking surfaces and scene library must be live.
pub(crate) unsafe fn use_lens(lens: json::Owned) -> bool {
    let aspect = if app().height.get() > 0 {
        f64::from(app().width.get()) / f64::from(app().height.get())
    } else {
        1.5
    };
    let Some(pose) = (unsafe {
        LensPose::from_snapshot(
            lens,
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            aspect,
        )
    }) else {
        return false;
    };
    app().view.set(pose.kind);
    unsafe { replace_lens(Some(pose.lens)) };
    if pose.section {
        app().fit_aspect.set(canvas_aspect());
    }
    if let Some(level) = pose.level {
        app().level.set(level);
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let floor = drawing.field(c"levels").at(app().level.get());
    let base = if pose.kind == WALK_VIEW {
        unsafe { walking_height(drawing, floor, pose.center) }
    } else {
        floor.num(c"elevation")
    };
    app().walk_base.set(base);
    app().eye.set(pose.eye);
    app().target.set(pose.center);
    app().yaw.set(pose.yaw);
    app().pitch.set(pose.pitch);
    app().fov.set(pose.fov);
    app().distance.set(pose.distance);
    app().focus_length.set(pose.range);
    if !app().printing.get() {
        unsafe { nav_reset() };
    }
    app().rebuild.set(true);
    true
}

/// # Safety
/// On the editor thread, lend a readable camera until copied. It can
/// be the old lens itself. The current drawing and scene must be live.
#[no_mangle]
pub unsafe extern "C" fn apply_camera(camera: *mut Json) -> bool {
    if !editor_available() {
        return false;
    }
    let Some(lens) = unsafe { PlanRef::from_raw(camera) }.duplicate() else {
        return false;
    };
    unsafe { use_lens(lens) }
}

/// # Safety
/// Called on the editor thread with a live drawing. The camera is
/// readable through the initial copy. Tool and view changes may reenter.
#[no_mangle]
pub unsafe extern "C" fn open_camera(cam: *mut Json) -> bool {
    if !editor_available() {
        return false;
    }
    let Some(camera) = unsafe { PlanRef::from_raw(cam) }.duplicate() else {
        return false;
    };
    unsafe { open_lens(camera) }
}

/// # Safety
/// The editor owns the destination view, drawing and GL resources.
/// The lens belongs to this call even when a nested window closes a tab.
pub(crate) unsafe fn open_lens(snapshot: json::Owned) -> bool {
    if !editor_available() {
        return false;
    }
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    if !usable_camera(snapshot.view()) {
        return false;
    }
    let kind = view_for_camera(snapshot.view());
    let old_level = app().level.get();
    if !unsafe { switch_tool(SELECT_TOOL) } || !mark.same_drawing() {
        return false;
    }
    if view_count() != 0 {
        return unsafe { open_view(kind, Some(snapshot), true) };
    }
    unsafe { show_view(kind) };
    if !mark.same_drawing() {
        return false;
    }
    let ok = unsafe { use_lens(snapshot) };
    if old_level != app().level.get() {
        unsafe {
            select_one(null_mut());
            refresh();
        }
    }
    unsafe {
        update_ui();
        redraw();
    }
    ok
}

// OpenGL returns RGBA bytes. GDI uses BGRA. The original monochrome
// conversion weights blue, green and red by 11, 59 and 30 respectively.
pub(crate) fn camera_color(color: u32, monochrome: bool) -> u32 {
    if !monochrome {
        return swap_red_blue(color);
    }
    let [red, green, blue, alpha] = color.to_le_bytes();
    let level = ((u32::from(red) * 30 + u32::from(green) * 59 + u32::from(blue) * 11) / 100) as u8;
    u32::from_le_bytes([level, level, level, alpha])
}

#[test]
fn each_view_uses_its_own_clip_distances_and_camera_basis() {
    let orbit = ViewPose {
        target: V3 {
            x: 5.,
            y: 10.,
            z: 7.,
        },
        distance: 100.,
        yaw: 0.,
        pitch: 0.,
        fov: 0.,
        walk: false,
        ortho: false,
    };
    let (view, direction) = orbit.camera(None, PlanRef::empty());
    assert_eq!((view.eye.x, view.eye.y, view.eye.z), (5., 10., 107.));
    assert_eq!((view.look.z, direction.z, view.far), (7., -1., 1600.));
    assert!(matches!(
        view.projection,
        gl::Projection::Perspective {
            degrees: 49.,
            near: 8.
        }
    ));
    let settings = json::Owned::from_bytes(br#"{"clipWithin":3.5}"#).unwrap();
    let walk = ViewPose {
        walk: true,
        ..orbit
    };
    let (view, _) = walk.camera(None, settings.view());
    assert_eq!((view.eye.z, view.look.z), (7., 6.));
    assert!(matches!(
        view.projection,
        gl::Projection::Perspective {
            degrees: 67.,
            near: 3.5
        }
    ));
    let (view, _) = ViewPose {
        ortho: true,
        ..orbit
    }
    .camera(None, settings.view());
    assert!(matches!(
        view.projection,
        gl::Projection::Orthographic { half_height: 52. }
    ));
    let (view, _) = ViewPose {
        fov: 75.,
        distance: 5000.,
        ..orbit
    }
    .camera(None, PlanRef::empty());
    assert_eq!(view.far, 20000.);
    assert!(matches!(
        view.projection,
        gl::Projection::Perspective {
            degrees: 75.,
            near: 400.
        }
    ));
    let head = HeadView {
        eye: V3 {
            x: 100.,
            y: 20.,
            z: 30.,
        },
        forward: V3 {
            x: -1.,
            y: 0.,
            z: 0.,
        },
        up: V3 {
            x: 0.,
            y: 0.,
            z: 1.,
        },
        left: -0.8,
        right: 1.,
        down: -1.,
        top: 0.9,
        width: 320,
        height: 240,
    };
    let (view, direction) = walk.camera(Some(head), settings.view());
    assert_eq!(
        (view.eye.x, view.look.x, view.up.z, direction.x, view.far),
        (100., 99., 1., -1., 12000.)
    );
    assert!(matches!(
        view.projection,
        gl::Projection::Headset {
            left: -0.8,
            right: 1.,
            down: -1.,
            top: 0.9
        }
    ));
}

#[test]
fn camera_channels_and_gray_values_match_windows_bitmaps() {
    assert_eq!(camera_color(0xab123456, false), 0xab563412);
    assert_eq!(camera_color(0x7f0000ff, true), 0x7f4c4c4c);
    assert_eq!(camera_color(0x80ff0000, true), 0x801c1c1c);
    assert_eq!(camera_color(0xff00ff00, true), 0xff969696);
    assert_eq!(camera_color(0xffffffff, true), 0xffffffff);
}

/// # Safety
/// The editor thread owns the current scene. The optional camera is
/// readable until copied. The caller supplies a writable pointer slot
/// and owns the returned HBITMAP and its borrowed pixels until deletion.
#[no_mangle]
pub unsafe extern "C" fn camera_bitmap(
    w: i32,
    h: i32,
    camera: *mut Json,
    bits: *mut *mut u8,
    output: bool,
) -> *mut c_void {
    if bits.is_null() {
        return null_mut();
    }
    // SAFETY: clear the result for every failure, including a wrong thread.
    unsafe { bits.write(null_mut()) };
    if !on_editor_thread() {
        return null_mut();
    }
    let Some(request) = CameraRequest::capture(unsafe { PlanRef::from_raw(camera) }) else {
        return null_mut();
    };
    let Some(image) = (unsafe { request.render(w, h, output) }) else {
        return null_mut();
    };
    let (handle, pixels) = image.bitmap.into_raw();
    unsafe { bits.write(pixels) };
    handle
}

struct CameraLens;
impl Drop for CameraLens {
    fn drop(&mut self) {
        // SAFETY: only the temporary, independently owned lens is installed.
        // The outer editor snapshot restores the original after this drop.
        unsafe { clear_camera() };
    }
}

/// Only created after the render context and drawing surface have been
/// detached. No other method exposes a selectable bitmap or its handle.
pub(crate) struct CameraImage {
    bitmap: OwnedBitmap,
}

impl CameraImage {
    pub(crate) fn pixels(&mut self) -> Option<&mut [u32]> {
        // SAFETY: the private handle has no rendering or GDI users, and
        // the exclusive borrow keeps its owner alive through the last read.
        unsafe { self.bitmap.pixels_mut() }
    }
}

/// Resolve the tab and copy the pose before any native drawing call.
/// None means the current editor view with its active render settings.
#[derive(Default)]
pub(crate) struct CameraRequest {
    lens: Option<json::Owned>,
    tab: Option<i32>,
}

impl CameraRequest {
    pub(crate) fn capture(camera: PlanRef<'_>) -> Option<Self> {
        if camera.is_null() {
            return Some(Self::default());
        }
        let slot = view_slot(camera.as_ptr().cast_mut());
        Some(Self {
            tab: (slot > 0 && camera.id().is_empty()).then_some(slot),
            lens: Some(camera.duplicate()?),
        })
    }

    pub(crate) fn detached(lens: json::Owned) -> Self {
        Self {
            lens: Some(lens),
            tab: None,
        }
    }

    fn dimensions(width: i32, height: i32, reduce: bool) -> Option<(i32, i32)> {
        if width <= 0 || height <= 0 {
            return None;
        }
        if !reduce {
            return (width <= 8192
                && height <= 8192
                && i64::from(width) * i64::from(height) <= 16_777_216)
                .then_some((width, height));
        }
        let ratio = (2048. / f64::from(width.max(height))).min(1.);
        let scale = |v| (f64::from(v) * ratio).round().max(1.) as i32;
        Some((scale(width), scale(height)))
    }

    /// # Safety
    /// Render on the editor thread with the document and its scene
    /// resources live. The temporary state is exclusive until restoration.
    pub(crate) unsafe fn render(self, w: i32, h: i32, output: bool) -> Option<CameraImage> {
        if !on_editor_thread() || !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
            return None;
        }
        let saved = unsafe { EditorSnapshot::save() };
        let target = gl::CameraTarget::new(&saved, w, h)?;
        let editor = app();
        // SAFETY: save guards the active editor and holds the original
        // pose until after the private camera and GL target are gone.
        let active = unsafe { PlanRef::from_raw(saved.original().lens.get()) };
        let original = if active.is_null() {
            None
        } else {
            Some(active.duplicate()?)
        };
        editor.gl.set(null_mut());
        editor
            .lens
            .set(original.map_or(null_mut(), json::Owned::into_raw));
        let _lens = CameraLens;
        editor.width.set(w);
        editor.height.set(h);
        editor.printing.set(true);
        editor.image_output.set(output);
        editor.image_failed.set(false);
        editor.rebuild.set(true);
        if let Some(lens) = self.lens {
            if !unsafe { use_lens(lens) } {
                return None;
            }
            editor.mode.set(SHADED);
            // SAFETY: the snapshot suspended both real settings roots.
            unsafe { use_camera_tab(self.tab) };
        }
        // SAFETY: the target binds its own context and the editor is
        // guarded for the entire frame, including the readback.
        let bitmap = target.render(|frame| unsafe { draw_view(frame, None) })?;
        Some(CameraImage { bitmap })
    }

    /// # Safety
    /// The current editor owns the scene and the destination is a live
    /// drawing DC on this thread, independent of the offscreen bitmap.
    pub(crate) unsafe fn paint(self, dc: *mut c_void, r: tagRECT) -> bool {
        if !on_editor_thread() {
            return false;
        }
        let _busy = EditorGuard::enter();
        let Some(mut target) = (unsafe { SavedDc::save(dc) }) else {
            return false;
        };
        let Some((width, height)) = target.device_extent(r) else {
            return false;
        };
        let reduce = self.lens.is_some() || app().printing.get();
        let Some((w, h)) = Self::dimensions(width, height, reduce) else {
            return false;
        };
        let Some(mut image) = (unsafe { self.render(w, h, false) }) else {
            return false;
        };
        let Some(pixels) = image
            .pixels()
            .and_then(|pixels| Dib32::bottom_up(w, h, pixels))
        else {
            return false;
        };
        target.stretch(r, pixels) && target.restore()
    }
}

/// # Safety
/// The editor owns the active scene, the optional camera is readable
/// until copied, and the destination DC stays live until return.
pub(crate) unsafe fn paint_camera(dest: *mut c_void, r: tagRECT, camera: PlanRef<'_>) -> bool {
    let Some(request) = CameraRequest::capture(camera) else {
        return false;
    };
    unsafe { request.paint(dest, r) }
}

/// # Safety
/// Run on the editor thread with a live destination DC and an optional
/// readable camera. The drawing and its resources remain live throughout.
#[no_mangle]
pub unsafe extern "C" fn draw_camera(dest: *mut c_void, r: tagRECT, camera: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    unsafe { paint_camera(dest, r, PlanRef::from_raw(camera)) }
}

#[test]
fn camera_output_checks_both_axes_and_reduces_prints_proportionally() {
    let size = CameraRequest::dimensions;
    assert_eq!(size(8192, 2048, false), Some((8192, 2048)));
    assert_eq!(size(8192, 2049, false), None);
    assert_eq!(size(8193, 1, false), None);
    assert_eq!(size(i32::MAX, i32::MAX, false), None);
    assert_eq!(size(i32::MAX, 1, true), Some((2048, 1)));
    assert_eq!(size(3, 4096, true), Some((2, 2048)));
    assert_eq!(size(3000, 1500, true), Some((2048, 1024)));
    assert_eq!(size(10, -1, true), None);
    assert_eq!(size(0, 1, false), None);
}

#[test]
fn camera_requests_copy_the_pose_and_reject_off_thread_rendering() {
    let source = json::Owned::from_bytes(br#"{"id":"original","target":{"x":94}}"#).unwrap();
    let request = CameraRequest::capture(source.view()).unwrap();
    std::mem::drop(source);
    assert_eq!(
        request
            .lens
            .as_ref()
            .unwrap()
            .view()
            .field(c"target")
            .num(c"x"),
        94.
    );
    std::thread::spawn(|| {
        let mut bits = std::ptr::dangling_mut::<u8>();
        // SAFETY: this thread supplies valid output storage and no camera.
        assert!(unsafe { camera_bitmap(1, 1, null_mut(), &mut bits, false) }.is_null());
        assert!(bits.is_null());
        assert!(!unsafe { draw_camera(null_mut(), tagRECT::default(), null_mut()) });
    })
    .join()
    .unwrap();
}

#[cfg(test)]
mod display_tests {
    use super::*;

    #[test]
    fn a_lens_does_not_borrow_the_saved_camera_or_an_unusable_focus() {
        let drawing =
            json::Owned::from_bytes(br#"{"levels":[{"id":"first"},{"id":"top"}]}"#).unwrap();
        let cam=json::Owned::from_bytes(br#"{"levelId":"top","view":"camera","position":{"x":15,"y":8,"z":4},"target":{"x":15,"y":8,"z":4}}"#).unwrap();
        assert!(!usable_camera(cam.view()));
        assert!(LensPose::from_snapshot(
            cam.view().duplicate().unwrap(),
            PlanRef::empty(),
            drawing.view(),
            1.5
        )
        .is_none());
        let mut copy = cam.view().duplicate().unwrap();
        copy.edit().field(c"target").set_number(c"x", 51.);
        assert!(usable_camera(copy.view()));
        let pose = LensPose::from_snapshot(copy, PlanRef::empty(), drawing.view(), 1.5).unwrap();
        assert_eq!(pose.kind, WALK_VIEW);
        assert_eq!(pose.level, Some(1));
        assert_eq!(pose.range, 36.);
        assert_eq!(pose.lens.view().field(c"target").num(c"x"), 51.);
        assert_eq!(cam.view().field(c"target").num(c"x"), 15.);
    }

    #[test]
    fn section_ink_and_xray_priorities_are_unchanged() {
        assert_eq!(special_look(0x1800_0000, c"ground"), Some(Look::Border));
        assert_eq!(special_look(0x1000_0000, c"ground"), Some(Look::Pipe));
        assert_eq!(special_look(0, c"ground"), Some(Look::Ground));
        assert_eq!(special_look(0, c"floor"), None);
        let mut map = MaterialMap {
            opacity: 0.65,
            transmission: 0.3,
            ..Default::default()
        };
        assert!(!is_glass(c"finish", Some(&map)));
        assert!(is_glass(c"glass", None));
        map.transmission = 0.31;
        assert!(is_glass(c"finish", Some(&map)));
        let view = Display::default();
        let batch = Batch {
            look: Look::Ghost,
            index: -1,
            transparent: false,
        };
        assert_eq!(view.opacity(CLAY, batch, None), 0.13);
        assert_eq!(
            view.surface_color(CLAY, batch, 1, None, false, false, false),
            12896978
        );
    }

    #[test]
    fn edge_groups_include_the_layer_terminator_and_the_level() {
        assert_ne!(edge_group(c"ab", c"c"), edge_group(c"a", c"bc"));
        assert_eq!(special_layer(c"structure"), Some(c"floors"));
        assert!(shell_layer(c"wall-framing"));
        assert!(!shell_layer(c"terrain"));
        let style = edge_style(LINE_MODE, PlanRef::empty());
        assert_eq!((style.ink, style.alpha, style.width), (1710618, 1., 0.5));
    }

    #[test]
    fn overview_measurement_survives_moves_and_ignores_terrain_and_invalid_points() {
        let mut measurement = MeasureView::default();
        measurement.part(PlanRef::empty(), c"terrain");
        measurement.triangle(
            [V3 {
                x: 100.,
                y: 100.,
                z: 100.,
            }; 3],
        );
        measurement.part(PlanRef::empty(), c"doors");
        measurement.triangle(
            [V3 {
                x: 50.,
                y: 50.,
                z: 50.,
            }; 3],
        );
        measurement.part(PlanRef::empty(), c"framing");
        let mut moved = Box::new(measurement);
        moved.triangle([
            V3 {
                x: 1.,
                y: 3.,
                z: 2.,
            },
            V3 {
                x: 6.,
                y: 2.,
                z: 4.,
            },
            V3 {
                x: f64::NAN,
                y: 1.,
                z: 5.,
            },
        ]);
        let bounds = moved.finish(PlanRef::empty());
        assert!(bounds.valid && bounds.has_frame);
        assert_eq!((bounds.lo.x, bounds.lo.y, bounds.lo.z), (1., 2., 2.));
        assert_eq!((bounds.hi.x, bounds.hi.y, bounds.hi.z), (6., 3., 4.));
    }

    #[test]
    fn empty_view_and_wall_fallback_keep_the_home_camera_bounds() {
        let empty = MeasureView::default().finish(PlanRef::empty());
        let pose = frame_box_view(empty, V3::default(), 49., 1., false, false);
        assert_eq!(pose.distance, sqrt(1790000.));
        let plan = json::Owned::from_bytes(br#"{"levels":[{"id":"f","elevation":18,"height":112}],"walls":[{"levelId":"f","a":{"x":1,"y":9},"b":{"x":4,"y":3}}]}"#).unwrap();
        let bounds = MeasureView::default().finish(plan.view());
        assert_eq!((bounds.lo.y, bounds.hi.y), (18., 130.));
        assert_eq!((bounds.lo.z, bounds.hi.z), (3., 9.));
    }
}

#[test]
fn detached_view_defaults_survive_the_source_and_clamp_projection_limits() {
    let (mut iso, walk, floor) = {
        let defaults = json::Owned::from_bytes(
            br#"{"pitch":155,"eyeHeight":48.25,"cameraShadows":false,"floorFov":189,"fov":1}"#,
        )
        .unwrap();
        let camera = |kind| FreshCamera::new(kind, defaults.view(), c"Loft");
        (camera(ISO_VIEW), camera(WALK_VIEW), camera(FLOOR_VIEW))
    };
    assert_eq!(walk.fov, 5.);
    assert_eq!(walk.pitch, -1.5);
    assert_eq!(walk.eye_height, 48.25);
    assert!(!walk.lens.view().option(c"shadows", true));
    assert!(walk.lens.view().is(c"levelId", c"Loft"));
    assert!(floor.lens.view().is(c"levelId", c"Loft"));
    assert_eq!(floor.fov, 150.);
    assert!(!iso.lens.view().has(c"levelId"));
    assert!(iso.lens.view().has(c"iso"));
    set_orthographic(iso.lens.edit(), ISO_VIEW, PlanRef::empty());
    assert!(!iso.lens.view().has(c"iso"));
    assert!(iso.lens.view().is(c"kind", c"orthographic"));
    assert!(iso.lens.view().is(c"view", c"ortho-overview"));
}
