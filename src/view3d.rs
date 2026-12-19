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
struct TriangleSink {
    book: *mut MaterialBook,
    member: *const *mut Timber,
    display: Display,
}

/// Close a list and restore attributes on the same frame that opened it.
/// A zero list selects immediate drawing, still with balanced attributes.
struct Recording<'a> {
    _frame: &'a gl::Frame,
    list: u32,
}

impl<'a> Recording<'a> {
    fn begin(frame: &'a gl::Frame, list: u32, attributes: u32) -> Self {
        if list != 0 {
            glNewList(list, 4864);
        }
        glPushAttrib(attributes);
        Self {
            _frame: frame,
            list,
        }
    }
}

impl Drop for Recording<'_> {
    fn drop(&mut self) {
        glPopAttrib();
        if self.list != 0 {
            glEndList();
        }
    }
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

fn draw_vertex(map: Option<&MaterialMap>, pos: V3, normal: V3, triangle: &[V3; 3]) {
    if let Some(map) = map.filter(|map| map.texture != 0) {
        let uv = if map.flame {
            let [a, b, c] = *triangle;
            card_uv(pos, normal, a, b, c)
        } else {
            textures::map_uv(map, pos, normal)
        };
        glTexCoord2d(uv.x, uv.y);
    }
    glVertex3d(pos.x, pos.y, pos.z);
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

fn draw_edge(a: V3, b: V3) {
    glVertex3d(a.x, a.y, a.z);
    glVertex3d(b.x, b.y, b.z);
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
    let list = glGenLists(1);
    app().feature_list.set(list);
    if list == 0 {
        return;
    }
    let _recording = Recording::begin(frame, list, 1048575);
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
    glBegin(1);
    let limited = mesh.draw(pen, |a, b| {
        if emitted >= 1_000_000 {
            app().feature_limited.set(true);
            return;
        }
        emitted += 1;
        draw_edge(a, b);
    });
    glEnd();
    if limited {
        app().feature_limited.set(true);
    }
}

fn ghost_edges(mesh: DrawingMesh) {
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
    glBegin(1);
    mesh.draw(None, draw_edge);
    glEnd();
}

fn record_outline(frame: &gl::Frame, selection: Outline, ink: u32) {
    if selection.edges.len() == 0 {
        return;
    }
    let list = glGenLists(1);
    app().outline_list.set(list);
    if list == 0 {
        return;
    }
    let _recording = Recording::begin(frame, list, 1048575);
    glDisable(2896);
    glDisable(2929);
    glDisable(3553);
    glEnable(3042);
    glBlendFunc(770, 771);
    glLineWidth(1.5);
    let [r, g, b, _] = ink.to_le_bytes();
    let corners = selection.corners();
    glColor4ub(r, g, b, 235);
    glBegin(1);
    selection.edges.draw(None, draw_edge);
    glColor4ub(r, g, b, 140);
    for (i, &corner) in corners.iter().enumerate() {
        for bit in [1, 2, 4] {
            if i & bit != 0 {
                draw_edge(corner, corners[i ^ bit]);
            }
        }
    }
    glEnd();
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
            || !unsafe { cabinet_type(owner) }.is_null()
        {
            // SAFETY: mep_ports returns a new object with unique ownership.
            let ports = unsafe { json::Owned::take_root(mep_ports(plan(), owner)) };
            if ports.is_some_and(|p| p.view().count() > 0) {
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

    fn end_batch(&mut self) {
        if self.batch.take().is_some() {
            glEnd();
        }
    }

    /// # Safety
    /// The book belongs to the active scene. Its definitions and their
    /// source plan are live for the duration of texture preparation.
    unsafe fn begin_batch(&mut self, book: &mut SceneBook, batch: Batch) {
        if self.batch == Some(batch) {
            return;
        }
        self.end_batch();
        if batch.look == Look::Solid {
            if self.ghost.is_some() {
                glEnable(2896);
                glDisable(2884);
                glDepthMask(1);
            }
            let i = batch.index;
            if book.table().map(i).is_some_and(|m| !m.prepared)
                && app().list.get() != 0
                && unsafe { book.prepare(i, plan(), 256, false) }
            {
                book.set_texture(i, gl::new_texture());
            }
            bind_surface(book.table().map(i), self.opaque, batch.transparent);
        } else {
            bind_xray(batch.look);
        }
        self.batch = Some(batch);
        glBegin(4);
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
    let list = glGenLists(1);
    app().pane_list.set(list);
    if list == 0 {
        return;
    }
    let _recording = Recording::begin(frame, list, 1048575);
    glDisable(2896);
    glDisable(3553);
    glDisable(3008);
    glEnable(3042);
    glBlendFunc(770, 771);
    glDepthMask(0);
    glBegin(4);
    for pane in panes {
        let [b, g, r, alpha] = pane.rgba.to_le_bytes();
        glColor4ub(r, g, b, alpha);
        for vertex in [pane.a, pane.b, pane.c] {
            glVertex3d(vertex.x, vertex.y, vertex.z);
        }
    }
    glEnd();
}

/// # Safety
/// build_view calls this synchronously, between edits to the scene book.
/// The drawing member, if present, is borrowed for this triangle only.
unsafe extern "C" fn triangle(arg: *mut c_void, a: V3, b: V3, c: V3, code: u32) {
    // SAFETY: TriangleSink and the book are separate locals kept alive by
    // the caller. Neither is borrowed elsewhere during this invocation.
    let sink = unsafe { &mut *arg.cast::<TriangleSink>() };
    let Some(book) = (unsafe { SceneBook::borrow(sink.book) }) else {
        return;
    };
    let d = &mut sink.display;
    let points = [a, b, c];
    let mode = app().mode.get();
    let mut rgb = code;
    if code & 0x2000_0000 != 0 {
        // SAFETY: the active frame pins the section camera and its lens.
        for p in points {
            unsafe {
                section_vertex(p);
            }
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
    unsafe {
        d.begin_batch(book, batch);
    }
    let map = book.table().map(index);
    let normal = normalized(normal3(plus(b, times(a, -1.)), plus(c, times(a, -1.))));
    glNormal3d(normal.x, normal.y, normal.z);
    let rgb = d.surface_color(mode, batch, rgb, map, glass, ground, glowing);
    let alpha = d.opacity(mode, batch, map);
    glColor4ub(
        (rgb >> 16) as u8,
        (rgb >> 8) as u8,
        rgb as u8,
        clamp(round(255. * alpha), 0., 255.) as u8,
    );
    for vertex in points {
        draw_vertex(map, vertex, normal, &points);
    }
}

#[no_mangle]
pub unsafe extern "C" fn clear_camera() {
    drop(app().lens.take());
    app().camera_moved.set(false);
    app().focus_length.set(0.0f64);
    app().fit_aspect.set(0.0f64);
    app().fit_box.set(ViewBox::default());
}

#[no_mangle]
pub unsafe extern "C" fn orthographic_view() -> bool {
    orthographic(app().view.get(), unsafe {
        PlanRef::from_raw(app().lens.get())
    })
}

#[no_mangle]
pub unsafe extern "C" fn current_camera() -> *mut Json {
    return (if (*id(app().lens.get()) as i32) != 0 {
        find_id(
            get(plan(), c"cameras".as_ptr().cast_mut()),
            id(app().lens.get()),
        )
    } else {
        null_mut::<Json>()
    });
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

fn orthographic(view: i32, lens: PlanRef<'_>) -> bool {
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

#[no_mangle]
pub unsafe extern "C" fn open_overview(kind: i32, ortho: bool) -> bool {
    if view_count() != 0 {
        if !view_open(kind, null_mut::<Json>(), true) {
            return false;
        }
    } else {
        show_view(kind);
        frame_view();
    }
    if ortho {
        setstr(
            app().lens.get(),
            c"view".as_ptr().cast_mut(),
            if kind == FRAME_VIEW {
                c"framing".as_ptr().cast_mut()
            } else {
                (if kind == ISO_VIEW {
                    c"ortho-overview".as_ptr().cast_mut()
                } else {
                    c"floor-overview".as_ptr().cast_mut()
                })
            },
        );
        setstr(
            app().lens.get(),
            c"kind".as_ptr().cast_mut(),
            c"orthographic".as_ptr().cast_mut(),
        );
        unset(app().lens.get(), c"iso".as_ptr().cast_mut());
        camera_look(plan(), app().lens.get());
        refit_overview();
        nav_reset();
        app().rebuild.set(true);
        arrange_windows();
        update_ui();
        redraw();
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn resize_overview() {
    if (app().lens.get().is_null()
        || (app().camera_moved.get() as i32) != 0
        || (app().printing.get() as i32) != 0
        || app().view.get() == PLAN_VIEW
        || app().view.get() == WALK_VIEW
        || fabs(canvas_aspect() - app().fit_aspect.get()) < 0.01f64)
    {
        return;
    }
    if !get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null() {
        if option(app().lens.get(), c"fit".as_ptr().cast_mut(), true) {
            apply_camera(app().lens.get());
        }
    } else if (*id(app().lens.get())) == 0 {
        refit_overview();
    }
}

#[no_mangle]
pub unsafe extern "C" fn frame_view() {
    clear_camera();
    let d: *mut Json = camera_defaults(plan());
    app().lens.set(node(OBJECT));
    setstr(
        app().lens.get(),
        c"kind".as_ptr().cast_mut(),
        if (orthographic_view() as i32) != 0 {
            c"orthographic".as_ptr().cast_mut()
        } else {
            c"perspective".as_ptr().cast_mut()
        },
    );
    let view: *mut i8 = if app().view.get() == WALK_VIEW {
        c"camera".as_ptr().cast_mut()
    } else {
        (if app().view.get() == FLOOR_VIEW {
            c"floor-overview".as_ptr().cast_mut()
        } else {
            (if app().view.get() == ISO_VIEW {
                c"isometric".as_ptr().cast_mut()
            } else {
                (if (orthographic_view() as i32) != 0 {
                    c"ortho-overview".as_ptr().cast_mut()
                } else {
                    (if app().view.get() == FRAME_VIEW {
                        c"framing".as_ptr().cast_mut()
                    } else {
                        c"overview".as_ptr().cast_mut()
                    })
                })
            })
        })
    };
    setstr(app().lens.get(), c"view".as_ptr().cast_mut(), view);
    if app().view.get() == ISO_VIEW {
        setnum(app().lens.get(), c"iso".as_ptr().cast_mut(), 0.0f64);
    }
    if app().view.get() == FLOOR_VIEW || app().view.get() == WALK_VIEW {
        setstr(app().lens.get(), c"levelId".as_ptr().cast_mut(), level_id());
    }
    camera_look(plan(), app().lens.get());
    app().fov.set(clamp(
        if app().view.get() == WALK_VIEW {
            number(d, c"fov".as_ptr().cast_mut(), 55.0f64)
        } else {
            (if app().view.get() == FLOOR_VIEW {
                number(d, c"floorFov".as_ptr().cast_mut(), 50.0f64)
            } else {
                49.0f64
            })
        },
        5.0f64,
        150.0f64,
    ));
    if app().view.get() != WALK_VIEW {
        fit_overview();
    } else {
        let b: Bounds = model_box(plan(), null_mut::<f64>(), null_mut::<f64>());
        app().target.set(mul(add(b.lo, b.hi), 0.5f64));
        app()
            .distance
            .set(fmax(200.0f64, dist(b.lo, b.hi) * 1.22f64));
        app().pitch.set(clamp(
            ((-num(d, c"pitch".as_ptr().cast_mut())) * 3.141592653589793f64) / 180.0f64,
            -1.5f64,
            1.5f64,
        ));
        app().focus_length.set(100.0f64);
        app().yaw.set(0.0f64);
        if app().faces.get().n != 0 {
            app()
                .target
                .set((*app().faces.get().room.offset(0isize)).label);
        }
        app()
            .walk_base
            .set(walk_base_at(plan(), floor_data(), app().target.get()));
        app()
            .eye
            .set(app().walk_base.get() + number(d, c"eyeHeight".as_ptr().cast_mut(), 60.0f64));
    }
    if !app().printing.get() {
        nav_reset();
    }
}

const MAP_WIDTH: i32 = 300;
const MAP_HEIGHT: i32 = 220;
const MAP_INSET: i32 = 14;
struct WalkMap {
    width: i32,
    height: i32,
    level: i32,
    dpi: i32,
    center: V,
    pixels: Vec<u32>,
}

thread_local! {
    // A draw keeps its snapshot across invalidation, never a borrowed TLS slot.
    static FLOOR_MAP: std::cell::RefCell<Option<std::rc::Rc<WalkMap>>> = const { std::cell::RefCell::new(None) };
}

#[no_mangle]
pub extern "C" fn invalidate_walk_map() {
    FLOOR_MAP.set(None);
}

unsafe fn map_image(w: i32, h: i32) -> Option<WalkMap> {
    let surface = MemorySurface::dib(w, h)?;
    let dc = surface.dc();
    let state = PlanOutput::begin(
        app().level.get(),
        null_mut::<Json>(),
        app().target.get(),
        (ui_dpi() as f64) / 192.0f64,
        w,
        h,
    );
    render_plan(dc);
    std::mem::drop(state);
    let mut frame: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    SetDCBrushColor(dc, ui_colors().border);
    FrameRect(dc, &raw mut frame, GetStockObject(18));
    let mut label: tagRECT = tagRECT {
        left: 1,
        top: 1,
        right: ui_px(74),
        bottom: ui_px(19),
    };
    SetDCBrushColor(dc, ui_colors().chrome);
    FillRect(dc, &raw mut label, GetStockObject(18));
    SetTextColor(dc, ui_colors().muted);
    if !app().font.get().is_null() {
        SelectObject(dc, app().font.get());
    }
    DrawTextW(
        dc,
        wide_ptr!("Floor Plan"),
        -1i32,
        &raw mut label,
        (((32 | 1) | 4) | 2048) as u32,
    );
    let mut bitmap = surface.finish();
    // SAFETY: the drawing DC has been released, and GDI has no other user.
    let image = unsafe { bitmap.pixels_mut()? };
    let pixels = image
        .iter()
        .map(|&c| swap_red_blue(c) | 0xff000000)
        .collect();
    Some(WalkMap {
        level: app().level.get(),
        dpi: ui_dpi(),
        width: w,
        height: h,
        center: app().target.get(),
        pixels,
    })
}

unsafe fn minimap() {
    let inset: i32 = ui_px(MAP_INSET);
    let factor: f64 = (ui_dpi() as f64) / 96.0f64;
    let w: i32 = fmin(
        ui_px(MAP_WIDTH) as f64,
        (app().width.get() / 2 - inset - ui_px(6)) as f64,
    ) as i32;
    let h: i32 = fmin(
        ui_px(MAP_HEIGHT) as f64,
        (app().height.get() / 2 - inset - ui_px(6)) as f64,
    ) as i32;
    let mut map = None;
    let mut delta = V::default();
    if !app().tiled.get() && w >= ui_px(110) && h >= ui_px(80) {
        map = FLOOR_MAP.with_borrow(Clone::clone);
        if let Some(old) = &map {
            delta = mul(sub(app().target.get(), old.center), 0.5 * factor);
        }
        if map.as_ref().is_none_or(|old| {
            old.dpi != ui_dpi()
                || old.level != app().level.get()
                || old.width != w
                || old.height != h
                || delta.x.abs() > f64::from(w) * 0.3
                || delta.y.abs() > f64::from(h) * 0.3
        }) {
            map = map_image(w, h).map(std::rc::Rc::new);
            FLOOR_MAP.set(map.clone());
            delta = V::default();
        }
    }
    if map.is_none() && !walker_locked() {
        return;
    }
    glPushAttrib(((((((8192 | 1) | 16384) | 8) | 4096) | 4) | 524288) as u32);
    glDisable(2896u32);
    glDisable(2929u32);
    glDisable(2884u32);
    glDisable(3553u32);
    glDisable(3042u32);
    glDisable(2912u32);
    glPolygonMode(1032u32, 6914u32);
    glMatrixMode(5889u32);
    glPushMatrix();
    glLoadIdentity();
    glOrtho(
        0.0f64,
        app().width.get() as f64,
        app().height.get() as f64,
        0.0f64,
        -1i32 as f64,
        1.0f64,
    );
    glMatrixMode(5888u32);
    glPushMatrix();
    glLoadIdentity();
    if let Some(map) = map {
        glEnable(3089u32);
        glScissor(inset, inset, w, h);
        glRasterPos2i(inset, app().height.get() - inset);
        gl::draw_pixels(w, h, &map.pixels);
        glTranslated(
            (inset as f64) + (w as f64) * 0.5f64 + delta.x,
            (((app().height.get() - inset) as f64) - (h as f64) * 0.5f64) + delta.y,
            0.0f64,
        );
        glScaled(factor, factor, 1.0f64);
        glRotated(
            ((-app().yaw.get()) * 180.0f64) / 3.141592653589793f64,
            0.0f64,
            0.0f64,
            1.0f64,
        );
        glEnable(3042u32);
        glBlendFunc(770u32, 771u32);
        glColor4ub(224u8, 85u8, 47u8, 46u8);
        glBegin(6u32);
        glVertex2i(0, 0);
        {
            let mut i: i32 = -12i32;
            while i <= 12 {
                glVertex2d(
                    60.0f64 * sin((i as f64) / 24.0f64),
                    (-60i32 as f64) * cos((i as f64) / 24.0f64),
                );
                i += 1;
            }
        }
        glEnd();
        glDisable(3042u32);
        glColor3ub(224u8, 85u8, 47u8);
        glBegin(4u32);
        glVertex2i(0, -10i32);
        glVertex2i(-6i32, 6);
        glVertex2i(6, 6);
        glEnd();
        glDisable(3089u32);
    }
    if walker_locked() {
        glLoadIdentity();
        glTranslated(
            (app().width.get() as f64) * 0.5f64,
            (app().height.get() as f64) * 0.5f64,
            0.0f64,
        );
        glScaled(factor, factor, 1.0f64);
        glColor3ub(35u8, 35u8, 35u8);
        glRecti(-6i32, -2i32, 6, 2);
        glRecti(-2i32, -6i32, 2, 6);
        glColor3ub(255u8, 255u8, 255u8);
        glRecti(-5i32, -1i32, 5, 1);
        glRecti(-1i32, -5i32, 1, 5);
    }
    glPopMatrix();
    glMatrixMode(5889u32);
    glPopMatrix();
    glPopAttrib();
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
    title: DrawingObject,
    detail: DrawingObject,
    pen: DrawingObject,
}

impl CardPainter {
    fn new() -> Option<Self> {
        Some(Self {
            measure: MemoryDc::screen()?,
            title: DrawingObject::ui_font(-60, 600, false, false, 4)?,
            detail: DrawingObject::ui_font(-38, 400, false, false, 4)?,
            pen: DrawingObject::solid_pen(2, 0xafb4b7)?,
        })
    }

    fn font(&self, index: usize) -> &DrawingObject {
        if index == 0 {
            &self.title
        } else {
            &self.detail
        }
    }

    fn dimensions(&mut self, text: &[Vec<u16>]) -> Option<(i32, i32, usize)> {
        if !(1..=12).contains(&text.len()) {
            return None;
        }
        let dc = self.measure.raw();
        let mut width = 0;
        // SAFETY: our DC and both fonts are private. Each slice includes
        // one final zero. All extents use the preceding UTF-16 units only.
        let saved = unsafe { SavedDc::save(dc) }?;
        for (i, line) in text.iter().enumerate() {
            let n = i32::try_from(line.len().checked_sub(1)?).ok()?;
            let mut size = tagSIZE::default();
            unsafe {
                if SelectObject(dc, self.font(i).raw()).is_null()
                    || GetTextExtentPoint32W(dc, line.as_ptr().cast_mut(), n, &raw mut size) == 0
                {
                    return None;
                }
            }
            width = width.max(size.cx);
        }
        if !saved.restore() {
            return None;
        }
        let w = width.saturating_add(44).clamp(64, 1024);
        let h = 101 + (text.len() as i32 - 1) * 48;
        let cost = (w as usize).next_power_of_two() * (h as usize).next_power_of_two() * 4;
        Some((w, h, cost))
    }

    fn paint(&self, text: &mut [Vec<u16>], w: i32, h: i32) -> Option<OwnedBitmap> {
        let surface = MemorySurface::dib(w, -h)?;
        let dc = surface.dc();
        // SAFETY: the surface is private and deselects all objects on
        // destruction. Each DrawText call receives the slice length and
        // the flags never request in-place modification of the text.
        unsafe {
            if SelectObject(dc, self.pen.raw()).is_null()
                || SelectObject(dc, GetStockObject(0)).is_null()
                || RoundRect(dc, 1, 1, w - 1, h - 1, 28, 28) == 0
            {
                return None;
            }
            SetBkMode(dc, 1);
            for (i, line) in text.iter_mut().enumerate() {
                let n = i32::try_from(line.len().checked_sub(1)?).ok()?;
                if SelectObject(dc, self.font(i).raw()).is_null() {
                    return None;
                }
                SetTextColor(dc, if i == 0 { 0x24292b } else { 0x46545b });
                let top = if i == 0 { 17 } else { 83 + (i as i32 - 1) * 48 };
                let mut bounds = tagRECT {
                    left: 17,
                    top,
                    right: w - 17,
                    bottom: top + if i == 0 { 66 } else { 48 },
                };
                DrawTextW(
                    dc,
                    line.as_mut_ptr(),
                    n,
                    &raw mut bounds,
                    2048 | 32768 | 1 | 32 | 4,
                );
            }
        }
        Some(surface.finish())
    }

    fn texture(&mut self, lines: &CaptionText, budget: &mut usize) -> Option<(u32, V)> {
        let mut text: Vec<Vec<u16>> = lines
            .lines()
            .map(|line| windows_units(line.text).chain([0]).collect())
            .collect();
        let (w, h, cost) = self.dimensions(&text)?;
        let remaining = budget.checked_sub(cost)?;
        let mut bitmap = self.paint(&mut text, w, h)?;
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

unsafe fn build_room_cards(lens: *mut Json, headset: bool) {
    if !app().preview_hosts.get().is_null() || (!headset && app().view.get() == FRAME_VIEW) {
        return;
    }
    // SAFETY: the active frame pins this plan and camera until it finishes
    // building the display list. Detection borrows the level ID only during
    // the call and owns the resulting rings, even on budget exhaustion.
    let p = unsafe { plan() };
    if !unsafe { visible(p, c"room-labels-3d".as_ptr().cast_mut(), true) } {
        return;
    }
    let Some(mut painter) = CardPainter::new() else {
        return;
    };
    let cuts = unsafe { read_camera_cuts(p, lens) };
    let camera = unsafe { PlanRef::from_raw(lens) };
    let levels = unsafe { PlanRef::from_raw(p) }.field(c"levels");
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
        let faces = unsafe { DetectedFaces::new(p, level.id().as_ptr().cast_mut()) };
        for (index, room) in faces.rooms().iter().enumerate() {
            let lines = unsafe { caption_text(room, faces.corners(index), true) };
            if !lines.has_name() {
                continue;
            }
            let center = V3 {
                x: lines.anchor.x,
                z: lines.anchor.y,
                y: elevation + floor_adjustment(unsafe { PlanRef::from_raw(room.tag) }) + 60.,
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
                tag: room.tag,
                floor,
                ..Default::default()
            });
            if budget == 0 || cards.len() >= 512 {
                break 'levels;
            }
        }
    }
    gl::set_cards(cards);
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
    let mut text = vec![vec![b'W' as u16, 0]; 13];
    assert!(painter.dimensions(&text).is_none());
    assert!(painter.dimensions(&[]).is_none());
    text.pop();
    text[0] = vec![b'W' as u16; 1023];
    text[0].push(0);
    let (w, h, cost) = painter.dimensions(&text).unwrap();
    assert_eq!((w, h, cost), (1024, 629, 4194304));
    let mut bitmap = painter.paint(&mut text, w, h).unwrap();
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
    glPushAttrib(1048575u32);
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
        glBegin(7);
        for (i, point) in q.iter().enumerate() {
            glTexCoord2i(i32::from(i == 1 || i == 2), i32::from(i >= 2));
            glVertex3d(point.x, point.y, point.z);
        }
        glEnd();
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
    glPopAttrib();
}

#[no_mangle]
pub unsafe extern "C" fn room_card_hit(x: i32, y: i32) -> *mut Json {
    if !on_editor_thread()
        || app().rebuild.get()
        || !visible(plan(), c"room-labels-3d".as_ptr().cast_mut(), true)
    {
        return null_mut();
    }
    for index in 0..gl::card_count() {
        let Some(card) = gl::card(index) else {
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
        // A cached card can point at a room from an earlier document.
        // Resolve its identity against the live plan before reading the tag.
        let tags = PlanRef::from_raw(plan()).field(c"roomTags");
        if let Some(i) = tags.child_index(card.tag) {
            let live = tags.at(i).as_ptr().cast_mut();
            if !item_locked(live) {
                return live;
            }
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
    for pixel in pixels.iter_mut().filter(|c| **c != 0) {
        *pixel = swap_red_blue(*pixel) | 0xff000000;
    }
    glPushAttrib((((8192 | 16384) | 1) | 4096) as u32);
    glDisable(2929u32);
    glDisable(2896u32);
    glDisable(3553u32);
    glEnable(3008u32);
    glAlphaFunc(516u32, 0.5f32);
    glMatrixMode(5889u32);
    glPushMatrix();
    glLoadIdentity();
    glMatrixMode(5888u32);
    glPushMatrix();
    glLoadIdentity();
    glRasterPos2d(
        (2.0f64 * (left as f64)) / (app().width.get() as f64) - 1.0f64,
        (2.0f64 * (bottom as f64)) / (app().height.get() as f64) - 1.0f64,
    );
    gl::draw_pixels(w, h, pixels);
    glPopMatrix();
    glMatrixMode(5889u32);
    glPopMatrix();
    glPopAttrib();
}

fn compass_heading(degrees: f64) -> *mut u16 {
    const NAMES: [*mut u16; 16] = [
        wide_ptr!("N"),
        wide_ptr!("NNE"),
        wide_ptr!("NE"),
        wide_ptr!("ENE"),
        wide_ptr!("E"),
        wide_ptr!("ESE"),
        wide_ptr!("SE"),
        wide_ptr!("SSE"),
        wide_ptr!("S"),
        wide_ptr!("SSW"),
        wide_ptr!("SW"),
        wide_ptr!("WSW"),
        wide_ptr!("W"),
        wide_ptr!("WNW"),
        wide_ptr!("NW"),
        wide_ptr!("NNW"),
    ];
    return NAMES[((round(degrees360(degrees) / 22.5f64) as i32)
        % ((size_of::<[*mut u16; 16]>() / size_of::<*mut u16>()) as i32))
        as usize];
}

unsafe fn sky_indicator(options: *mut Json) {
    let moon: bool = app().mouse_nav.get() == MOON_MOVE;
    if ((!moon && app().mouse_nav.get() != SUN_MOVE)
        || (app().printing.get() as i32) != 0
        || (recording_active() as i32) != 0
        || app().width.get() < ui_px(160)
        || app().height.get() < ui_px(156))
    {
        return;
    }
    let W: i32 = ui_px(124);
    let H: i32 = ui_px(116);
    if let Some(surface) = MemorySurface::dib(W, H) {
        let dc = surface.dc();
        let angle: V = sky_angles(options, app().mouse_nav.get());
        let north: f64 = num(settings(plan()), c"northAngle".as_ptr().cast_mut());
        let az: f64 = (angle.x * 3.141592653589793f64) / 180.0f64;
        let radius: f64 = (ui_px(4) as f64)
            + (ui_px(34) as f64) * (1.0f64 - clamp(angle.y, 0.0f64, 90.0f64) / 90.0f64);
        let x: i32 = W / 2 + (round(sin(az) * radius) as i32);
        let y: i32 = ui_px(44) - (round(cos(az) * radius) as i32);
        SelectObject(dc, GetStockObject(18));
        SelectObject(dc, GetStockObject(19));
        SetDCPenColor(dc, ui_colors().border);
        SetDCBrushColor(dc, ui_colors().raised);
        Ellipse(
            dc,
            W / 2 - ui_px(39),
            ui_px(5),
            W / 2 + ui_px(40),
            ui_px(84),
        );
        SetDCPenColor(dc, ui_colors().muted);
        SetDCBrushColor(dc, ui_colors().field);
        Ellipse(
            dc,
            W / 2 - ui_px(19),
            ui_px(25),
            W / 2 + ui_px(20),
            ui_px(64),
        );
        SetDCPenColor(dc, ui_colors().text);
        Rectangle(dc, W / 2 - ui_px(8), ui_px(38), W / 2 + ui_px(9), ui_px(51));
        SetDCPenColor(dc, ui_colors().accent);
        MoveToEx(dc, W / 2 - ui_px(5), ui_px(49), null_mut::<tagPOINT>());
        LineTo(dc, W / 2 + ui_px(6), ui_px(49));
        if !app().font.get().is_null() {
            SelectObject(dc, app().font.get());
        }
        SetTextColor(dc, ui_colors().text);
        SetBkMode(dc, 1);
        let mut top: tagRECT = tagRECT {
            left: 0,
            top: ui_px(7),
            right: W,
            bottom: ui_px(25),
        };
        let mut label: tagRECT = tagRECT {
            left: 0,
            top: H - ui_px(24),
            right: W,
            bottom: H,
        };
        DrawTextW(
            dc,
            compass_heading(-north),
            -1i32,
            &raw mut top,
            ((32 | 1) | 4) as u32,
        );
        SetDCPenColor(
            dc,
            (if (moon as i32) != 0 {
                ((((56u8 as i32) | (((88u8 as u16) as i32) << 8)) as u32) | ((156u8 as u32) << 16))
            } else {
                ((((180u8 as i32) | (((91u8 as u16) as i32) << 8)) as u32) | ((15u8 as u32) << 16))
            }),
        );
        SetDCBrushColor(
            dc,
            (if (moon as i32) != 0 {
                ((((189u8 as i32) | (((211u8 as u16) as i32) << 8)) as u32)
                    | ((250u8 as u32) << 16))
            } else {
                ((((250u8 as i32) | (((194u8 as u16) as i32) << 8)) as u32) | ((57u8 as u32) << 16))
            }),
        );
        Ellipse(dc, x - ui_px(6), y - ui_px(6), x + ui_px(7), y + ui_px(7));
        if moon {
            SetDCPenColor(dc, ui_colors().raised);
            SetDCBrushColor(dc, ui_colors().raised);
            Ellipse(dc, x - ui_px(1), y - ui_px(7), x + ui_px(9), y + ui_px(3));
        }
        let mut title: [u16; 64] = [0; 64];
        swprintf(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 64]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls %.0f° %ls"),
            if (moon as i32) != 0 {
                wide_ptr!("Moon")
            } else {
                wide_ptr!("Sun")
            },
            angle.y,
            compass_heading(angle.x - north),
        );
        theme_fill(dc, &raw mut label, ui_colors().raised);
        SetDCBrushColor(dc, ui_colors().border);
        FrameRect(dc, &raw mut label, GetStockObject(18));
        DrawTextW(
            dc,
            &raw mut title as *mut u16,
            -1i32,
            &raw mut label,
            ((32 | 1) | 4) as u32,
        );
        let mut bitmap = surface.finish();
        // SAFETY: all GDI drawing is complete and the DC has been released.
        if let Some(pixels) = unsafe { bitmap.pixels_mut() } {
            overlay_image(
                pixels,
                W,
                H,
                app().width.get() - W - ui_px(12),
                app().height.get() - H - ui_px(12),
            );
        }
    }
}

unsafe fn coordinate_axes() {
    if ((app().printing.get() as i32) != 0
        || app().width.get() < ui_px(152)
        || app().height.get() < ui_px(152)
        || !option(app().prefs.get(), c"axesFloating".as_ptr().cast_mut(), true))
    {
        return;
    }
    let m = gl::modelview();
    glPushAttrib(1048575u32);
    glDisable(2896u32);
    glDisable(3553u32);
    glDisable(2929u32);
    glMatrixMode(5889u32);
    glPushMatrix();
    glLoadIdentity();
    glOrtho(
        0.0f64,
        app().width.get() as f64,
        0.0f64,
        app().height.get() as f64,
        -1i32 as f64,
        1.0f64,
    );
    glMatrixMode(5888u32);
    glPushMatrix();
    glLoadIdentity();
    let mut axes: [V; 3] = [
        V { x: m[0], y: m[1] },
        V { x: -m[8], y: -m[9] },
        V { x: m[4], y: m[5] },
    ];
    const COLORS: [[u8; 3]; 3] = [
        [224u8, 60u8, 49u8],
        [46u8, 157u8, 58u8],
        [47u8, 111u8, 224u8],
    ];
    const glyphs: &[[V; 6]; 3] = &[
        {
            let mut values = [V { x: 0., y: 0. }; 6];
            values[0] = V {
                x: -3i32 as f64,
                y: 4.0f64,
            };
            values[1] = V {
                x: 3.0f64,
                y: -4i32 as f64,
            };
            values[2] = V {
                x: 3.0f64,
                y: 4.0f64,
            };
            values[3] = V {
                x: -3i32 as f64,
                y: -4i32 as f64,
            };
            values
        },
        [
            V {
                x: -3i32 as f64,
                y: 4.0f64,
            },
            V { x: 0., y: 0. },
            V {
                x: 3.0f64,
                y: 4.0f64,
            },
            V { x: 0., y: 0. },
            V { x: 0., y: 0. },
            V {
                x: 0.0f64,
                y: -4i32 as f64,
            },
        ],
        [
            V {
                x: -3i32 as f64,
                y: 4.0f64,
            },
            V {
                x: 3.0f64,
                y: 4.0f64,
            },
            V {
                x: 3.0f64,
                y: 4.0f64,
            },
            V {
                x: -3i32 as f64,
                y: -4i32 as f64,
            },
            V {
                x: -3i32 as f64,
                y: -4i32 as f64,
            },
            V {
                x: 3.0f64,
                y: -4i32 as f64,
            },
        ],
    ];
    {
        let mut k: i32 = 0;
        while k < 3 {
            {
                let u: V = axes[k as usize];
                let tip: V = mul(u, 27.0f64);
                let wing: V = mul(perp(unit(u)), 2.5f64);
                let a: V = add(mul(u, 21.0f64), wing);
                let b: V = sub(mul(u, 21.0f64), wing);
                glLoadIdentity();
                let factor: f32 = (ui_dpi() as f32) / 96.0f32;
                glScalef(factor, factor, 1.0f32);
                glTranslated(44.0f64, 44.0f64, 0.0f64);
                let [red, green, blue] = COLORS[k as usize];
                glColor3ub(red, green, blue);
                glLineWidth(2.0f32 * factor);
                glBegin(1u32);
                glVertex2i(0, 0);
                glVertex2d(21.0f64 * u.x, 21.0f64 * u.y);
                glEnd();
                glBegin(4u32);
                glVertex2d(tip.x, tip.y);
                glVertex2d(a.x, a.y);
                glVertex2d(b.x, b.y);
                glEnd();
                glTranslated(round(33.0f64 * u.x), round(33.0f64 * u.y), 0.0f64);
                {
                    let mut pass: i32 = 0;
                    while pass < 2 {
                        {
                            glLineWidth(factor * (if pass != 0 { 1.5f32 } else { 3.5f32 }));
                            if pass != 0 {
                                let [red, green, blue] = COLORS[k as usize];
                                glColor3ub(red, green, blue);
                            } else {
                                glColor3ub(255u8, 255u8, 255u8);
                            }
                            glBegin(1u32);
                            let end = if k == 0 { 4 } else { 6 };
                            for point in &glyphs[k as usize][..end] {
                                glVertex2d(point.x, point.y);
                            }
                            glEnd();
                        }
                        pass += 1;
                    }
                }
            }
            k += 1;
        }
    }
    glPopMatrix();
    glMatrixMode(5889u32);
    glPopMatrix();
    glMatrixMode(5888u32);
    glPopAttrib();
}

#[no_mangle]
pub unsafe extern "C" fn render_head(head: *mut HeadView) {
    if let Some(frame) = gl::Frame::begin() {
        // SAFETY: a non-null input points to one initialized pose. Copy
        // before drawing can pump messages or call back into the host.
        draw_view(&frame, head.as_ref().copied());
    }
}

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
    let lens: *mut Json = node(OBJECT);
    if head.is_none() {
        capture_camera(lens);
    }
    let options: *mut Json = render_options(
        plan(),
        if head.is_some() {
            null_mut::<Json>()
        } else {
            app().lens.get()
        },
    );
    if head.is_none() {
        display_slices(options, lens);
    }
    let xray: bool = (app().mep_xray.get() as i32) != 0
        && (head.is_some() || app().view.get() != FRAME_VIEW)
        && app().preview_hosts.get().is_null();
    let mode: i32 = if head.is_some() || (xray as i32) != 0 {
        SHADED
    } else {
        render_mode(options)
    };
    if mode != app().mode.get() {
        app().rebuild.set(true);
        app().mode.set(mode);
    }
    let mut sky: Sky = Sky::default();
    let forward: V3 = if let Some(head) = head {
        head.forward
    } else {
        V3 {
            x: (-sin(app().yaw.get())) * cos(app().pitch.get()),
            y: -sin(app().pitch.get()),
            z: (-cos(app().yaw.get())) * cos(app().pitch.get()),
        }
    };
    sky_build(&raw mut sky, plan(), options, lens, forward, head.is_none());
    let aspect: f64 = (width as f64) / (height as f64);
    let far_clip: f64 = fmax(1600.0f64, app().distance.get() * 4.0f64);
    glViewport(0, 0, width, height);
    let bg: u32 = sky.background;
    glClearColor(
        (((bg >> 16) & 255u32) as f32) / 255.0f32,
        (((bg >> 8) & 255u32) as f32) / 255.0f32,
        ((bg & 255u32) as f32) / 255.0f32,
        1.0f32,
    );
    glClear((16384 | 256) as u32);
    glMatrixMode(5889u32);
    glLoadIdentity();
    if let Some(head) = head {
        glFrustum(
            head.left,
            head.right,
            head.down,
            head.top,
            1.0f64,
            fmax(12000.0f64, far_clip),
        );
    } else if ortho {
        let half: f64 = app().distance.get() * 0.52f64;
        glOrtho(
            (-half) * aspect,
            half * aspect,
            -half,
            half,
            -far_clip,
            far_clip,
        );
    } else {
        gluPerspective(
            if app().fov.get() > 0.0f64 {
                app().fov.get()
            } else {
                ((if (walk as i32) != 0 { 67 } else { 49 }) as f64)
            },
            aspect,
            near_plane(walk, app().distance.get(), lens),
            far_clip,
        );
    }
    glMatrixMode(5888u32);
    glLoadIdentity();
    let dx: f64 = sin(app().yaw.get()) * cos(app().pitch.get());
    let dy: f64 = sin(app().pitch.get());
    let dz: f64 = cos(app().yaw.get()) * cos(app().pitch.get());
    let mut x: f64 = app().target.get().x;
    let mut y: f64 = app().eye.get();
    let mut z: f64 = app().target.get().y;
    let r: f64 = app().distance.get();
    if let Some(head) = head {
        x = head.eye.x;
        y = head.eye.y;
        z = head.eye.z;
        let look: V3 = plus(head.eye, head.forward);
        gluLookAt(
            x, y, z, look.x, look.y, look.z, head.up.x, head.up.y, head.up.z,
        );
    } else if walk {
        gluLookAt(x, y, z, x - dx, y - dy, z - dz, 0.0f64, 1.0f64, 0.0f64);
    } else {
        gluLookAt(
            x + dx * r,
            y + dy * r,
            z + dz * r,
            x,
            y,
            z,
            0.0f64,
            1.0f64,
            0.0f64,
        );
    }
    let mut light: [f32; 4] = [sky.key.x as f32, sky.key.y as f32, sky.key.z as f32, 0.0f32];
    let mut gain: f64 = if (flag(options, c"shadingContrast".as_ptr().cast_mut()) as i32) != 0 {
        0.72f64
    } else {
        0.46f64
    };
    gain *= sky.intensity / 2.6f64;
    let mut power: [f32; 4] = [
        (gain * sky.tint.x) as f32,
        (gain * sky.tint.y * 0.97f64) as f32,
        (gain * sky.tint.z * 0.95f64) as f32,
        1.0f32,
    ];
    let mut ambient: f64 = if (walk as i32) != 0 {
        (num(options, c"interiorAmbient".as_ptr().cast_mut()) * (0.2f64 + 0.31f64 * sky.day))
    } else {
        (0.18f64 * (1.0f64 - sky.day) * num(options, c"nighttimeAmbient".as_ptr().cast_mut())
            + 0.52f64 * sky.day * num(options, c"daytimeAmbient".as_ptr().cast_mut()))
    };
    if !flag(options, c"shadingContrast".as_ptr().cast_mut()) {
        ambient += 0.15f64;
    }
    if mode == LINE_MODE || mode == R_HAND {
        ambient = 0.77f64;
    }
    let mut fill: [f32; 4] = [
        ambient as f32,
        ambient as f32,
        (ambient + 0.015f64) as f32,
        1.0f32,
    ];
    gl::ambient(&fill);
    gl::light(16384u32, gl::Light::Diffuse, &power);
    gl::light(16384u32, gl::Light::Specular, &power);
    gl::light(16384u32, gl::Light::Position, &light);
    let eye: V3 = if (walk as i32) != 0 {
        V3 { x: x, y: y, z: z }
    } else {
        V3 {
            x: x + dx * r,
            y: y + dy * r,
            z: z + dz * r,
        }
    };
    light_gl(eye);
    glPolygonMode(1032u32, 6914u32);
    let mut rebuilt: bool = false;
    let camera_xz: V = v(
        x + (if (walk as i32) != 0 { 0.0f64 } else { (dx * r) }),
        z + (if (walk as i32) != 0 { 0.0f64 } else { (dz * r) }),
    );
    let selection: u64 = if head.is_none() && !app().printing.get() && !walker_view() {
        selected_key()
    } else {
        0u64
    };
    if (app().rebuild.get() as i32) != 0
        || app().list.get() == 0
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
        let mut sink = TriangleSink {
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
        let recording = Recording::begin(
            frame,
            app().list.get(),
            8192 | 64 | 262144 | 16384 | 1 | 256 | 8 | 4,
        );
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
        let mut display = sink.display;
        display.end_batch();
        if let Some(ghost) = display.ghost {
            ghost_edges(ghost);
        }
        std::mem::drop(recording);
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
        build_room_cards(lens, head.is_some());
        glBindTexture(3553, 0);

        app().rebuild.set(false);
    }
    if head.is_none()
        && !ortho
        && (flag(options, c"reflections".as_ptr().cast_mut()) as i32) != 0
        && !app().mirrors.get().is_null()
    {
        draw_reflections(eye);
    } else if app().list.get() != 0 {
        glCallList(app().list.get());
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
        render_effects(options, lens, &raw mut sky, rebuilt);
    }
    if app().pane_list.get() != 0 && !traced {
        glCallList(app().pane_list.get());
    }
    if app().feature_list.get() != 0 && head.is_none() && !xray {
        glCallList(app().feature_list.get());
    }
    draw_room_cards(walk);
    if head.is_none()
        && !app().printing.get()
        && !recording_active()
        && app().view.get() != FRAME_VIEW
    {
        draw_light_positions();
    }
    if selection != 0 && app().outline_list.get() != 0 {
        glCallList(app().outline_list.get());
    }
    if head.is_none() {
        sky_indicator(options);
    }
    sky_free(&raw mut sky);
    drop(lens);
    drop(options);
    if head.is_some() {
        return;
    }
    coordinate_axes();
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

#[no_mangle]
pub unsafe extern "C" fn capture_camera(camera: *mut Json) {
    let walk: bool = app().view.get() == WALK_VIEW;
    let orthographic: bool = orthographic_view();
    let mut target: V = app().target.get();
    let mut eye: f64 = app().eye.get();
    let mut yaw: f64 = app().yaw.get();
    let mut pitch: f64 = app().pitch.get();
    let mut distance: f64 = app().distance.get();
    if app().view.get() <= PLAN_VIEW {
        let pose: Overview = overview_pose(
            ORBIT_VIEW,
            PlanRef::empty(),
            49.0f64,
            overview_box(ORBIT_VIEW),
        );
        target = v(pose.target.x, pose.target.z);
        distance = pose.distance;
        eye = pose.target.y;
        yaw = pose.yaw;
        pitch = pose.pitch;
    }
    if app().view.get() > PLAN_VIEW && !app().lens.get().is_null() && camera != app().lens.get() {
        {
            let mut i: i32 = 0;
            while i < count(app().lens.get()) {
                {
                    let v0: *mut Json = at(app().lens.get(), i);
                    if (*(*v0).key as i32) != 95
                        && !(strcmp((*v0).key, c"notes".as_ptr().cast_mut()) == 0)
                        && !(strcmp((*v0).key, c"id".as_ptr().cast_mut()) == 0)
                        && !(strcmp((*v0).key, c"name".as_ptr().cast_mut()) == 0)
                        && !(strcmp((*v0).key, c"auto".as_ptr().cast_mut()) == 0)
                    {
                        put(camera, (*v0).key, copy(v0));
                    }
                }
                i += 1;
            }
        }
        let stored: *mut Json = current_camera();
        let notes: *mut Json = get(
            if !stored.is_null() {
                stored
            } else {
                app().lens.get()
            },
            c"notes".as_ptr().cast_mut(),
        );
        if !notes.is_null() && camera != stored {
            put(camera, c"notes".as_ptr().cast_mut(), copy(notes));
        }
    }
    if get(camera, c"view".as_ptr().cast_mut()).is_null() {
        setstr(
            camera,
            c"view".as_ptr().cast_mut(),
            if (walk as i32) != 0 {
                c"camera".as_ptr().cast_mut()
            } else {
                (if (orthographic as i32) != 0 {
                    c"ortho-overview".as_ptr().cast_mut()
                } else {
                    c"overview".as_ptr().cast_mut()
                })
            },
        );
    }
    if (walk as i32) != 0 || app().view.get() == FLOOR_VIEW {
        setstr(camera, c"levelId".as_ptr().cast_mut(), level_id());
    }
    if walk {
        setnum(
            camera,
            c"eyeHeight".as_ptr().cast_mut(),
            eye - num(floor_data(), c"elevation".as_ptr().cast_mut()),
        );
    }
    if !get(camera, c"section".as_ptr().cast_mut()).is_null()
        && (app().camera_moved.get() as i32) != 0
    {
        setbool(camera, c"fit".as_ptr().cast_mut(), false);
    }
    setstr(
        camera,
        c"kind".as_ptr().cast_mut(),
        if (orthographic as i32) != 0 {
            c"orthographic".as_ptr().cast_mut()
        } else {
            c"perspective".as_ptr().cast_mut()
        },
    );
    setnum(
        camera,
        c"fov".as_ptr().cast_mut(),
        (if (orthographic as i32) != 0 {
            (distance * 1.04f64)
        } else {
            (if app().view.get() <= PLAN_VIEW {
                49.0f64
            } else {
                (if app().fov.get() > 0.0f64 {
                    app().fov.get()
                } else {
                    ((if (walk as i32) != 0 { 67 } else { 49 }) as f64)
                })
            })
        }),
    );
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let point0: *mut Json = put(
                    camera,
                    if i != 0 {
                        c"target".as_ptr().cast_mut()
                    } else {
                        c"position".as_ptr().cast_mut()
                    },
                    node(OBJECT),
                );
                let k: f64 = if (walk as i32) != 0 {
                    ((-i as f64) * fmax(1.0f64, app().focus_length.get()))
                } else {
                    (if i != 0 { 0.0f64 } else { distance })
                };
                setnum(
                    point0,
                    c"x".as_ptr().cast_mut(),
                    target.x + k * sin(yaw) * cos(pitch),
                );
                setnum(point0, c"y".as_ptr().cast_mut(), eye + k * sin(pitch));
                setnum(
                    point0,
                    c"z".as_ptr().cast_mut(),
                    target.y + k * cos(yaw) * cos(pitch),
                );
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn camera_view_kind(cam: *mut Json) -> i32 {
    if is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"floor-overview".as_ptr().cast_mut(),
    ) {
        return FLOOR_VIEW;
    }
    if is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"framing".as_ptr().cast_mut(),
    ) {
        return FRAME_VIEW;
    }
    if is(
        cam,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    ) {
        if (is(
            cam,
            c"auto".as_ptr().cast_mut(),
            c"front".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                cam,
                c"auto".as_ptr().cast_mut(),
                c"back".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            return FRONT_VIEW;
        }
        if (is(
            cam,
            c"auto".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                cam,
                c"auto".as_ptr().cast_mut(),
                c"left".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            return SIDE_VIEW;
        }
        return ISO_VIEW;
    }
    if is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"camera".as_ptr().cast_mut(),
    ) {
        return WALK_VIEW;
    }
    if (*text(cam, c"view".as_ptr().cast_mut())) != 0 {
        return ORBIT_VIEW;
    }
    let dy: f64 = num(
        get(cam, c"position".as_ptr().cast_mut()),
        c"y".as_ptr().cast_mut(),
    ) - num(
        get(cam, c"target".as_ptr().cast_mut()),
        c"y".as_ptr().cast_mut(),
    );
    return if hypot(
        dist(
            camera_xz(cam, c"position".as_ptr().cast_mut()),
            camera_xz(cam, c"target".as_ptr().cast_mut()),
        ),
        dy,
    ) <= 1.01f64
    {
        WALK_VIEW
    } else {
        ORBIT_VIEW
    };
}

#[no_mangle]
pub unsafe extern "C" fn camera_usable(cam: *mut Json) -> bool {
    let a: *mut Json = get(cam, c"position".as_ptr().cast_mut());
    let b: *mut Json = get(cam, c"target".as_ptr().cast_mut());
    if a.is_null() || b.is_null() || (*a).kind != OBJECT || (*b).kind != OBJECT {
        return false;
    }
    let range: f64 = hypot(
        dist(
            camera_xz(cam, c"position".as_ptr().cast_mut()),
            camera_xz(cam, c"target".as_ptr().cast_mut()),
        ),
        num(a, c"y".as_ptr().cast_mut()) - num(b, c"y".as_ptr().cast_mut()),
    );
    return (fpclassify(2, 1, -1i32, -2i32, 0, range as f64) <= 0
        && range >= 1e-05f64
        && range <= 100000000.0f64);
}

#[no_mangle]
pub unsafe extern "C" fn apply_camera(camera: *mut Json) -> bool {
    if get(camera, c"position".as_ptr().cast_mut()).is_null()
        || get(camera, c"target".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    let lens: *mut Json = copy(camera);
    if !get(lens, c"section".as_ptr().cast_mut()).is_null()
        && (option(lens, c"fit".as_ptr().cast_mut(), true) as i32) != 0
    {
        fit_section(
            plan(),
            lens,
            if app().height.get() > 0 {
                ((app().width.get() as f64) / (app().height.get() as f64))
            } else {
                1.5f64
            },
        );
    }
    let a: *mut Json = get(lens, c"position".as_ptr().cast_mut());
    let b: *mut Json = get(lens, c"target".as_ptr().cast_mut());
    let q: V = camera_xz(lens, c"position".as_ptr().cast_mut());
    let target: V = camera_xz(lens, c"target".as_ptr().cast_mut());
    let d: V = sub(q, target);
    let h: f64 = num(a, c"y".as_ptr().cast_mut()) - num(b, c"y".as_ptr().cast_mut());
    let r: f64 = hypot(length(d), h);
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, r as f64) <= 0) || r < 1e-05f64 || r > 100000000.0f64) {
        drop(lens);
        return false;
    }
    let ortho: bool = is(
        lens,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    );
    app().view.set(camera_view_kind(lens));
    let walk: bool = app().view.get() == WALK_VIEW;
    clear_camera();
    app().lens.set(lens);
    if !get(lens, c"section".as_ptr().cast_mut()).is_null() {
        app().fit_aspect.set(canvas_aspect());
    }
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            if is(lens, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) {
                app().level.set(i);
                break 'cycle1;
            }
            i += 1;
        }
    }
    app().walk_base.set(if (walk as i32) != 0 {
        walk_base_at(plan(), floor_data(), q)
    } else {
        num(floor_data(), c"elevation".as_ptr().cast_mut())
    });
    app().eye.set(num(
        if (walk as i32) != 0 { a } else { b },
        c"y".as_ptr().cast_mut(),
    ));
    app()
        .target
        .set(if (walk as i32) != 0 { q } else { target });
    app().yaw.set(atan2(d.x, d.y));
    app().pitch.set(clamp(
        atan2(h, length(d)),
        (-3.141592653589793f64) / 2.0f64 + 1e-05f64,
        3.141592653589793f64 / 2.0f64 - 1e-05f64,
    ));
    app().fov.set(clamp(
        number(
            lens,
            c"fov".as_ptr().cast_mut(),
            (if (walk as i32) != 0 { 55 } else { 49 }) as f64,
        ),
        5.0f64,
        150.0f64,
    ));
    app().distance.set(if (ortho as i32) != 0 {
        clamp(
            number(lens, c"fov".as_ptr().cast_mut(), r * 1.04f64) / 1.04f64,
            1.0f64,
            100000000.0f64,
        )
    } else {
        fmax(1.0f64, r)
    });
    app().focus_length.set(r);
    if !app().printing.get() {
        nav_reset();
    }
    app().rebuild.set(true);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn open_camera(cam: *mut Json) -> bool {
    if !camera_usable(cam) {
        return false;
    }
    let snapshot: *mut Json = copy(cam);
    let old_level: i32 = app().level.get();
    set_tool(SELECT_TOOL);
    if view_count() != 0 {
        let accepted: bool = view_open(camera_view_kind(snapshot), snapshot, true);
        drop(snapshot);
        return accepted;
    }
    show_view(camera_view_kind(snapshot));
    let ok: bool = apply_camera(snapshot);
    drop(snapshot);
    if old_level != app().level.get() {
        select_one(null_mut::<Json>());
        refresh();
    }
    update_ui();
    redraw();
    return ok;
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
fn camera_channels_and_gray_values_match_windows_bitmaps() {
    assert_eq!(camera_color(0xab123456, false), 0xab563412);
    assert_eq!(camera_color(0x7f0000ff, true), 0x7f4c4c4c);
    assert_eq!(camera_color(0x80ff0000, true), 0x801c1c1c);
    assert_eq!(camera_color(0xff00ff00, true), 0xff969696);
    assert_eq!(camera_color(0xffffffff, true), 0xffffffff);
}

/// # Safety
/// The optional camera must be a live tree. The caller provides writable
/// storage for bits and takes ownership of the returned HBITMAP, if any.
/// Its pixels are borrowed until the bitmap is deleted.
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
    bits.write(null_mut());
    let Some(bitmap) = camera_image(w, h, camera, output) else {
        return null_mut();
    };
    let (handle, pixels) = bitmap.into_raw();
    bits.write(pixels);
    handle
}

struct CameraLens;

impl Drop for CameraLens {
    fn drop(&mut self) {
        // SAFETY: the preview owns a private copy of the lens. This runs
        // before the saved editor fields and original lens are restored.
        unsafe {
            clear_camera();
        }
    }
}

/// # Safety
/// camera is null or remains readable for the duration of this render.
pub(crate) unsafe fn camera_image(
    w: i32,
    h: i32,
    camera: *mut Json,
    output: bool,
) -> Option<OwnedBitmap> {
    if !on_editor_thread() || !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
        return None;
    }
    let saved = EditorSnapshot::save();
    let target = gl::CameraTarget::new(w, h)?;
    app().gl.set(null_mut());
    app().lens.set(copy(saved.original().lens.get()));
    let _lens = CameraLens;
    app().width.set(w);
    app().height.set(h);
    app().printing.set(true);
    app().image_output.set(output);
    app().image_failed.set(false);
    app().rebuild.set(true);
    if !camera.is_null() {
        if !apply_camera(camera) {
            return None;
        }
        app().mode.set(SHADED);
        app().render_preview.set(null_mut::<Json>());
        let slot: i32 = view_slot(camera);
        if slot > 0 && (*id(camera)) == 0 {
            let mut key: [i8; 20] = [0; 20];
            snprintf(
                &raw mut key as *mut i8,
                size_of::<[i8; 20]>(),
                c"tab%d".as_ptr().cast_mut(),
                slot,
            );
            app()
                .render_preview
                .set(get(app().render_tabs.get(), &raw mut key as *mut i8));
        }
        app().render_tabs.set(null_mut::<Json>());
    }
    target.render(|frame| draw_view(frame, None))
}

#[no_mangle]
pub unsafe extern "C" fn draw_camera(dest: *mut c_void, r: tagRECT, camera: *mut Json) -> bool {
    let mut corners: [tagPOINT; 2] = [
        tagPOINT {
            x: r.left,
            y: r.top,
        },
        tagPOINT {
            x: r.right,
            y: r.bottom,
        },
    ];
    if LPtoDP(dest, &raw mut corners as *mut tagPOINT, 2) == 0 {
        return false;
    }
    let width: i32 = corners[1].x - corners[0].x;
    let height: i32 = corners[1].y - corners[0].y;
    if width < 1 || height < 1 {
        return false;
    }
    let ratio: f64 = if !camera.is_null() || (app().printing.get() as i32) != 0 {
        fmin(1.0f64, 2048.0f64 / fmax(width as f64, height as f64))
    } else {
        1.0f64
    };
    if camera.is_null()
        && !app().printing.get()
        && (width > 8192 || height > 8192 || (width as usize) * (height as usize) > 16777216usize)
    {
        return false;
    }
    let w: i32 = fmax(1.0f64, round((width as f64) * ratio)) as i32;
    let h: i32 = fmax(1.0f64, round((height as f64) * ratio)) as i32;
    let Some(mut bitmap) = camera_image(w, h, camera, false) else {
        return false;
    };
    // SAFETY: the camera context and memory DC have both been released.
    let Some(pixels) = (unsafe { bitmap.pixels_mut() }) else {
        return false;
    };
    let mut bi: tagBITMAPINFO = tagBITMAPINFO {
        bmiHeader: tagBITMAPINFOHEADER {
            biSize: (size_of::<tagBITMAPINFOHEADER>() as u32),
            biWidth: w,
            biHeight: h,
            biPlanes: 1u16,
            biBitCount: 32u16,
            ..Default::default()
        },
        ..Default::default()
    };
    let mode: i32 = SetStretchBltMode(dest, 4);
    let result: i32 = StretchDIBits(
        dest,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        0,
        0,
        w,
        h,
        pixels.as_mut_ptr().cast(),
        &raw mut bi,
        0u32,
        13369376u32,
    );
    SetStretchBltMode(dest, mode);
    result > 0
}

#[cfg(test)]
mod display_tests {
    use super::*;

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
