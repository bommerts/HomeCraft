//! Windows OpenGL 1.1 bindings and resources of the editor's current view.
//! One context owns one set of lists, texture names and projected room cards.
//! Offscreen rendering suspends that context and restores it on every exit.
#![deny(unsafe_op_in_unsafe_fn)]

use crate::*;
use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::ptr::NonNull;
use std::rc::Rc;

// These fixed-function commands accept only scalars, never Rust pointers,
// client arrays, callbacks or host memory offsets. Incorrect drawing state
// is a GL error, not a memory-safety precondition. Keep these private to
// the renderer. All client-memory operations live behind typed calls below.
mod fixed {
    unsafe extern "system" {
        pub(super) safe fn glAlphaFunc(a0: u32, a1: f32);
        pub(super) safe fn glBegin(a0: u32);
        pub(super) safe fn glBindTexture(a0: u32, a1: u32);
        pub(super) safe fn glBlendFunc(a0: u32, a1: u32);
        pub(super) safe fn glCallList(a0: u32);
        pub(super) safe fn glClear(a0: u32);
        pub(super) safe fn glClearColor(a0: f32, a1: f32, a2: f32, a3: f32);
        pub(super) safe fn glColor3ub(a0: u8, a1: u8, a2: u8);
        pub(super) safe fn glColor4ub(a0: u8, a1: u8, a2: u8, a3: u8);
        pub(super) safe fn glColorMaterial(a0: u32, a1: u32);
        pub(super) safe fn glCopyTexSubImage2D(
            a0: u32,
            a1: i32,
            a2: i32,
            a3: i32,
            a4: i32,
            a5: i32,
            a6: i32,
            a7: i32,
        );
        pub(super) safe fn glCullFace(a0: u32);
        pub(super) safe fn glDeleteLists(a0: u32, a1: i32);
        pub(super) safe fn glDepthFunc(a0: u32);
        pub(super) safe fn glDepthMask(a0: u8);
        pub(super) safe fn glDepthRange(a0: f64, a1: f64);
        pub(super) safe fn glDisable(a0: u32);
        pub(super) safe fn glEnable(a0: u32);
        pub(super) safe fn glEnd();
        pub(super) safe fn glEndList();
        pub(super) safe fn glFinish();
        pub(super) safe fn glFlush();
        pub(super) safe fn glFrustum(a0: f64, a1: f64, a2: f64, a3: f64, a4: f64, a5: f64);
        pub(super) safe fn glGenLists(a0: i32) -> u32;
        pub(super) safe fn glGetError() -> u32;
        pub(super) safe fn glLightModeli(a0: u32, a1: i32);
        pub(super) safe fn glLightf(a0: u32, a1: u32, a2: f32);
        pub(super) safe fn glLineWidth(a0: f32);
        pub(super) safe fn glLoadIdentity();
        pub(super) safe fn glMaterialf(a0: u32, a1: u32, a2: f32);
        pub(super) safe fn glMatrixMode(a0: u32);
        pub(super) safe fn glNewList(a0: u32, a1: u32);
        pub(super) safe fn glNormal3d(a0: f64, a1: f64, a2: f64);
        pub(super) safe fn glOrtho(a0: f64, a1: f64, a2: f64, a3: f64, a4: f64, a5: f64);
        pub(super) safe fn glPixelZoom(a0: f32, a1: f32);
        pub(super) safe fn glPolygonMode(a0: u32, a1: u32);
        pub(super) safe fn glPolygonOffset(a0: f32, a1: f32);
        pub(super) safe fn glPopAttrib();
        pub(super) safe fn glPopMatrix();
        pub(super) safe fn glPushAttrib(a0: u32);
        pub(super) safe fn glPushMatrix();
        pub(super) safe fn glRasterPos2d(a0: f64, a1: f64);
        pub(super) safe fn glRasterPos2i(a0: i32, a1: i32);
        pub(super) safe fn glRecti(a0: i32, a1: i32, a2: i32, a3: i32);
        pub(super) safe fn glRotated(a0: f64, a1: f64, a2: f64, a3: f64);
        pub(super) safe fn glScaled(a0: f64, a1: f64, a2: f64);
        pub(super) safe fn glScalef(a0: f32, a1: f32, a2: f32);
        pub(super) safe fn glScissor(a0: i32, a1: i32, a2: i32, a3: i32);
        pub(super) safe fn glTexCoord2d(a0: f64, a1: f64);
        pub(super) safe fn glTexCoord2i(a0: i32, a1: i32);
        pub(super) safe fn glTexCoord4d(a0: f64, a1: f64, a2: f64, a3: f64);
        pub(super) safe fn glTexParameteri(a0: u32, a1: u32, a2: i32);
        pub(super) safe fn glTranslated(a0: f64, a1: f64, a2: f64);
        pub(super) safe fn glVertex2d(a0: f64, a1: f64);
        pub(super) safe fn glVertex2i(a0: i32, a1: i32);
        pub(super) safe fn glVertex3d(a0: f64, a1: f64, a2: f64);
        pub(super) safe fn glViewport(a0: i32, a1: i32, a2: i32, a3: i32);
        pub(super) safe fn gluLookAt(
            a0: f64,
            a1: f64,
            a2: f64,
            a3: f64,
            a4: f64,
            a5: f64,
            a6: f64,
            a7: f64,
            a8: f64,
        );
        pub(super) safe fn gluPerspective(a0: f64, a1: f64, a2: f64, a3: f64);
    }
}
use fixed::*;

// These declarations cannot be called from other modules.
unsafe extern "system" {
    fn glClipPlane(a0: u32, a1: *const f64);
    fn glDeleteTextures(a0: i32, a1: *const u32);
    fn glDrawPixels(a0: i32, a1: i32, a2: u32, a3: u32, a4: *const c_void);
    fn glGenTextures(a0: i32, a1: *mut u32);
    #[cfg(test)]
    safe fn glIsTexture(name: u32) -> u8;
    #[cfg(test)]
    safe fn glIsList(name: u32) -> u8;
    fn glGetDoublev(a0: u32, a1: *mut f64);
    fn glGetIntegerv(a0: u32, a1: *mut i32);
    fn glGetString(a0: u32) -> *const u8;
    fn glLightModelfv(a0: u32, a1: *const f32);
    fn glLightfv(a0: u32, a1: u32, a2: *const f32);
    fn glMaterialfv(a0: u32, a1: u32, a2: *const f32);
    fn glMultMatrixd(a0: *const f64);
    fn glReadPixels(a0: i32, a1: i32, a2: i32, a3: i32, a4: u32, a5: u32, a6: *mut c_void);
    fn glTexImage2D(
        a0: u32,
        a1: i32,
        a2: i32,
        a3: i32,
        a4: i32,
        a5: i32,
        a6: u32,
        a7: u32,
        a8: *const c_void,
    );
    fn gluBuild2DMipmaps(
        a0: u32,
        a1: i32,
        a2: i32,
        a3: i32,
        a4: u32,
        a5: u32,
        a6: *const c_void,
    ) -> i32;
    fn gluProject(
        a0: f64,
        a1: f64,
        a2: f64,
        a3: *const f64,
        a4: *const f64,
        a5: *const i32,
        a6: *mut f64,
        a7: *mut f64,
        a8: *mut f64,
    ) -> i32;
    fn wglCreateContext(a0: *mut c_void) -> *mut c_void;
    fn wglDeleteContext(a0: *mut c_void) -> i32;
    safe fn wglGetCurrentContext() -> *mut c_void;
    safe fn wglGetCurrentDC() -> *mut c_void;
    fn wglMakeCurrent(a0: *mut c_void, a1: *mut c_void) -> i32;
    fn glPixelStorei(name: u32, value: i32);
}

struct Device {
    dc: NonNull<c_void>,
    // A window DC owns one GetDC acquisition. A camera context keeps
    // its bitmap and DC alive together, even if another owner outlives
    // the frame. Only the native init_gl ABI can supply a borrowed DC.
    window: Option<NonNull<c_void>>,
    _surface: Option<Rc<RefCell<MemorySurface>>>,
}

impl Device {
    fn bitmap(surface: Rc<RefCell<MemorySurface>>) -> Option<Self> {
        let dc = NonNull::new(surface.try_borrow().ok()?.dc())?;
        Some(Self {
            dc,
            window: None,
            _surface: Some(surface),
        })
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        if let Some(window) = self.window {
            // SAFETY: paired with GetDC on this thread, including on errors
            // before wglCreateContext succeeds.
            unsafe {
                ReleaseDC(window.as_ptr(), self.dc.as_ptr());
            }
        }
    }
}

#[derive(Default)]
struct Scene {
    textures: Vec<u32>,
    cards: Vec<RoomCard>,
    // Keep editor identity out of the C layout and local to this GL context.
    card_owners: Vec<Option<DrawingRow>>,
    headset: bool,
    mirrors: Option<Rc<crate::effects::MirrorBook>>,
}

struct Context {
    device: Device,
    rc: NonNull<c_void>,
    version: (u32, u32),
    pixel_buffers: bool,
    xr: Cell<bool>,
    lists: [Cell<u32>; 4],
    model_ready: Cell<bool>,
    scene: RefCell<Scene>,
}

impl Context {
    fn is_current(&self) -> bool {
        wglGetCurrentContext() == self.rc.as_ptr() && wglGetCurrentDC() == self.device.dc.as_ptr()
    }

    fn bind(&self) -> bool {
        // SAFETY: these live, compatible handles are owned on this thread.
        self.is_current()
            || unsafe { wglMakeCurrent(self.device.dc.as_ptr(), self.rc.as_ptr()) != 0 }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: a private, unshared WGL context owns all of its GL names.
        // Deleting it releases the server objects even after a failed bind.
        // Never issue glDelete* against an unrelated current context.
        unsafe {
            if wglGetCurrentContext() == self.rc.as_ptr() {
                wglMakeCurrent(null_mut(), null_mut());
            }
            wglDeleteContext(self.rc.as_ptr());
        }
        // Device drops after the rendering context has been detached.
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Activity {
    Idle,
    Switching,
    Drawing,
    Recording,
    Commands,
    Overlay,
    Vertices,
    Transfer,
}

thread_local! {
    static ACTIVE: RefCell<Option<Rc<Context>>> = const { RefCell::new(None) };
    static ACTIVITY: Cell<Activity> = const { Cell::new(Activity::Idle) };
    static OFFSCREEN: Cell<bool> = const { Cell::new(false) };
}

// Driver calls can dispatch messages. A frame may transfer pixels, but a
// callback must never switch contexts, change the transfer layout, destroy
// a scene, or begin another frame while either operation is in progress.
#[must_use]
struct Access {
    previous: Activity,
    _editor: EditorGuard,
}

impl Access {
    fn begin(next: Activity) -> Option<Self> {
        let previous = ACTIVITY.get();
        if !on_editor_thread()
            || !matches!(
                (previous, next),
                (
                    Activity::Idle,
                    Activity::Switching | Activity::Drawing | Activity::Transfer
                ) | (Activity::Idle | Activity::Drawing, Activity::Overlay)
                    | (Activity::Drawing | Activity::Overlay, Activity::Transfer)
                    | (Activity::Drawing, Activity::Recording | Activity::Commands)
                    | (Activity::Overlay | Activity::Recording, Activity::Vertices)
            )
        {
            return None;
        }
        ACTIVITY.set(next);
        Some(Self {
            previous,
            _editor: EditorGuard::enter(),
        })
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        ACTIVITY.set(self.previous);
    }
}

fn active() -> Option<Rc<Context>> {
    ACTIVE.with_borrow(Clone::clone)
}

fn current() -> Option<Rc<Context>> {
    active().filter(|ctx| ctx.is_current())
}

pub(crate) fn is_current() -> bool {
    current().is_some()
}

/// Each overlay owns the exact attribute groups it changes. Screen-space
/// drawings also get private projection and modelview matrices.
#[derive(Clone, Copy)]
pub(crate) enum Layer {
    Scene,
    Lines,
    Image,
    Label,
    Map { width: i32, height: i32 },
    Axes { width: i32, height: i32 },
}

impl Layer {
    fn attributes(self) -> u32 {
        match self {
            Self::Scene | Self::Axes { .. } | Self::Image => 0x000f_ffff,
            Self::Lines => 8192 | 4 | 1,
            Self::Label => 8192 | 16384 | 1 | 4096,
            Self::Map { .. } => 8192 | 1 | 16384 | 8 | 4096 | 4 | 524288,
        }
    }
    fn matrices(self) -> bool {
        !matches!(self, Self::Scene | Self::Lines)
    }
}

#[derive(Clone, Copy)]
enum Stack {
    Attributes,
    Model,
    Projection,
}

impl Stack {
    fn space(self) -> bool {
        let (depth, limit) = match self {
            Self::Attributes => (0x0bb0, 0x0d35),
            Self::Model => (0x0ba3, 0x0d36),
            Self::Projection => (0x0ba4, 0x0d38),
        };
        let mut used = -1;
        let mut maximum = 0;
        // SAFETY: every selector above writes exactly one GLint.
        unsafe {
            glGetIntegerv(depth, &mut used);
            glGetIntegerv(limit, &mut maximum);
        }
        used >= 0 && used < maximum
    }
}

pub(crate) struct LayerPass {
    context: Rc<Context>,
    layer: Layer,
    _access: Access,
}

impl LayerPass {
    fn begin(layer: Layer) -> Option<Self> {
        let access = Access::begin(Activity::Overlay)?;
        let context = current()?;
        let matrices = layer.matrices();
        if let Layer::Map { width, height } | Layer::Axes { width, height } = layer {
            if width <= 0 || height <= 0 {
                return None;
            }
        }
        // A failed push must never be followed by a pop of the caller's
        // stack. Check all capacities before changing any drawing state.
        if !Stack::Attributes.space()
            || (matrices && (!Stack::Model.space() || !Stack::Projection.space()))
        {
            return None;
        }
        glPushAttrib(layer.attributes());
        if matrices {
            glMatrixMode(5889);
            glPushMatrix();
            glLoadIdentity();
            match layer {
                Layer::Map { width, height } => {
                    glOrtho(0., width as f64, height as f64, 0., -1., 1.)
                }
                Layer::Axes { width, height } => {
                    glOrtho(0., width as f64, 0., height as f64, -1., 1.)
                }
                _ => {}
            }
            glMatrixMode(5888);
            glPushMatrix();
            glLoadIdentity();
        }
        Some(Self {
            context,
            layer,
            _access: access,
        })
    }
}

impl LayerPass {
    fn active(&self) -> bool {
        ACTIVITY.get() == Activity::Overlay && self.context.is_current()
    }

    // A lines pass saves less driver state than a scene pass. Keep the
    // two separate so blend settings, culling and depth writes cannot leak.
    fn scene(&self) -> bool {
        matches!(self.layer, Layer::Scene) && self.active()
    }

    pub(crate) fn placement(&self, ink: u32, preview: bool) {
        if !self.scene() {
            return;
        }
        glDisable(2896);
        glDisable(3553);
        glDisable(2884);
        alpha_blend();
        glDepthMask(0);
        let [r, g, b, _] = ink.to_le_bytes();
        glColor4ub(r, g, b, if preview { 96 } else { 245 });
    }

    pub(crate) fn place_marker(&self) {
        if !self.scene() {
            return;
        }
        glDisable(2929);
        glLineWidth(2.);
    }

    pub(crate) fn wall_highlight(&self, ink: u32) {
        if !self.scene() {
            return;
        }
        glDisable(2929);
        glDisable(2896);
        glDisable(3553);
        glDisable(2884);
        alpha_blend();
        let [r, g, b, _] = ink.to_le_bytes();
        glColor4ub(r, g, b, 90);
    }

    pub(crate) fn lamp_markers(&self) {
        if !matches!(self.layer, Layer::Lines) || !self.active() {
            return;
        }
        glDisable(2896);
        glDisable(2929);
        glDisable(3553);
        glColor3ub(255, 140, 0);
        glLineWidth(1.5);
    }

    pub(crate) fn controller_ray(&self, valid: bool) {
        if !matches!(self.layer, Layer::Lines) || !self.active() {
            return;
        }
        glDisable(2896);
        glDisable(3553);
        glLineWidth(2.);
        if valid {
            glColor3ub(36, 190, 255);
        } else {
            glColor3ub(220, 220, 220);
        }
    }
}

impl Drop for LayerPass {
    fn drop(&mut self) {
        if !self.context.is_current() {
            return;
        }
        if self.layer.matrices() {
            glMatrixMode(5888);
            glPopMatrix();
            glMatrixMode(5889);
            glPopMatrix();
        }
        // The transform group includes the incoming matrix mode.
        glPopAttrib();
    }
}

/// These are the only immediate-mode primitives emitted by the renderer.
#[derive(Clone, Copy)]
pub(crate) enum Primitive {
    Lines,
    LineLoop,
    Triangles,
    TriangleFan,
    Quads,
}

impl Primitive {
    fn mode(self) -> u32 {
        match self {
            Self::Lines => 1,
            Self::LineLoop => 2,
            Self::Triangles => 4,
            Self::TriangleFan => 6,
            Self::Quads => 7,
        }
    }
}

/// Borrow the bound context for exactly one primitive. The guard is
/// private to its enclosing pass and closes before attributes are popped.
pub(crate) struct Vertices<'a> {
    context: &'a Context,
    _access: Access,
}
impl<'a> Vertices<'a> {
    fn begin(context: &'a Context, kind: Primitive) -> Option<Self> {
        let access = Access::begin(Activity::Vertices)?;
        if !context.is_current() {
            return None;
        }
        glBegin(kind.mode());
        Some(Self {
            context,
            _access: access,
        })
    }

    /// The placement builder needs a C-compatible sink. It does not
    /// capture a stack address and ignores calls outside a vertex pass.
    pub(crate) fn preview_sink(&self) -> Triangle {
        extern "C" fn draw(_: *mut c_void, a: V3, b: V3, c: V3, _: u32) {
            if ACTIVITY.get() == Activity::Vertices {
                for p in [a, b, c] {
                    glVertex3d(p.x, p.y, p.z);
                }
            }
        }
        Triangle::new(draw)
    }

    pub(crate) fn rgba(&self, [r, g, b, a]: [u8; 4]) {
        glColor4ub(r, g, b, a);
    }
    pub(crate) fn normal(&self, n: V3) {
        glNormal3d(n.x, n.y, n.z);
    }
    pub(crate) fn tex_coord(&self, uv: V) {
        glTexCoord2d(uv.x, uv.y);
    }
    pub(crate) fn point(&self, p: V3) {
        glVertex3d(p.x, p.y, p.z);
    }
    pub(crate) fn position(&self, x: f64, y: f64, z: f64) {
        glVertex3d(x, y, z);
    }
    pub(crate) fn line(&self, a: V3, b: V3) {
        self.point(a);
        self.point(b);
    }
    pub(crate) fn screen(&self, x: f64, y: f64) {
        glVertex2d(x, y);
    }
    pub(crate) fn pixel(&self, x: i32, y: i32) {
        glVertex2i(x, y);
    }
    fn mapped(&self, p: V3, u: i32, v: i32) {
        glTexCoord2i(u, v);
        self.point(p);
    }
    pub(crate) fn projected(&self, p: V3, s: f64, t: f64, q: f64) {
        glTexCoord4d(s, t, 0., q);
        self.point(p);
    }
}
impl Drop for Vertices<'_> {
    fn drop(&mut self) {
        if self.context.is_current() {
            glEnd();
        }
    }
}

impl LayerPass {
    pub(crate) fn vertices(&self, kind: Primitive, draw: impl FnOnce(&Vertices<'_>)) -> bool {
        let Some(vertices) = Vertices::begin(&self.context, kind) else {
            return false;
        };
        draw(&vertices);
        true
    }
}

/// Keep the context pinned until the last pop, including an early return.
/// A driver callback cannot enter another overlay or switch the context.
pub(crate) fn draw_layer<T>(layer: Layer, draw: impl FnOnce(&LayerPass) -> T) -> Option<T> {
    let state = LayerPass::begin(layer)?;
    Some(draw(&state))
}

/// Read model, projection and viewport under one context guard. Callers
/// can project points later without relying on the current matrix mode.
#[derive(Clone, Copy)]
pub(crate) struct Transform {
    pub(crate) model: [f64; 16],
    pub(crate) projection: [f64; 16],
    viewport: [i32; 4],
}

impl Transform {
    pub(crate) fn capture() -> Option<Self> {
        let _access = Access::begin(Activity::Transfer)?;
        let _context = current()?;
        Some(Self {
            model: modelview(),
            projection: projection(),
            viewport: viewport(),
        })
    }

    pub(crate) fn on_screen(&self, point: V3) -> Option<V3> {
        let mut screen = project(point, &self.model, &self.projection, &self.viewport)?;
        screen.y = f64::from(self.viewport[3]) - screen.y;
        Some(screen)
    }
}

/// The texture is square. Only the viewport-shaped part contains a mirror.
#[derive(Clone, Copy)]
pub(crate) struct MirrorView {
    pub(crate) transform: Transform,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) size: i32,
}

impl MirrorView {
    fn new(transform: Transform, maximum: i32) -> Option<Self> {
        let [_, _, w, h] = transform.viewport;
        let size = maximum.min(1024);
        if size <= 0 || w <= 0 || h <= 0 {
            return None;
        }
        let scale = (size as f64 / w.max(h) as f64).min(1.);
        let dimension = |n: i32| ((n as f64 * scale) as i32).clamp(1, size);
        Some(Self {
            transform,
            width: dimension(w),
            height: dimension(h),
            size,
        })
    }
}

impl Frame {
    fn mirror_view(&self) -> Option<MirrorView> {
        let transform = Transform::capture()?;
        let _access = self.commands()?;
        MirrorView::new(transform, max_texture_size())
    }

    /// No handle leaves this frame. Even if the draw stops early, each
    /// temporary texture is deleted while its own context is still current.
    pub(crate) fn reflections<T>(
        &self,
        surfaces: impl IntoIterator<Item = T>,
        reflect: impl Fn(&T) -> ([f64; 4], [f64; 16]),
        paint: impl Fn(T, &MirrorView, &Vertices<'_>),
    ) {
        if !self.context.model_ready.get() {
            return;
        }
        let Some(view) = self.mirror_view() else {
            self.play(DisplayList::Model);
            return;
        };
        let Some(images) = draw_layer(Layer::Scene, |pass| {
            glViewport(0, 0, view.width, view.height);
            let mut images = Vec::with_capacity(6);
            for surface in surfaces {
                let Some(texture) = FrameTexture::create(view.size) else {
                    continue;
                };
                let (plane, matrix) = reflect(&surface);
                if !pass.reflected(&matrix, &plane) {
                    continue;
                }
                texture.bind();
                glCopyTexSubImage2D(3553, 0, 0, 0, 0, 0, view.width, view.height);
                images.push((surface, texture));
                if images.len() == 6 {
                    break;
                }
            }
            images
        }) else {
            self.play(DisplayList::Model);
            return;
        };
        {
            let Some(_access) = self.commands() else {
                return;
            };
            glClear(16384 | 256);
        }
        if !self.play(DisplayList::Model) {
            return;
        }
        draw_layer(Layer::Scene, |pass| {
            glEnable(3553);
            glDisable(2896);
            glDisable(3042);
            glColor3ub(232, 231, 228);
            glDepthFunc(515);
            glEnable(32823);
            glPolygonOffset(-1., -1.);
            for (surface, texture) in images {
                texture.bind();
                pass.vertices(Primitive::Triangles, |vertices| {
                    paint(surface, &view, vertices)
                });
            }
        });
    }
}

/// Mirror rendering needs one temporary model matrix per surface. Draw
/// only inside an active scene layer so the context cannot be replaced.
impl LayerPass {
    fn reflected(&self, matrix: &[f64; 16], plane: &[f64; 4]) -> bool {
        if !self.context.model_ready.get() {
            return false;
        }
        let list = DisplayList::Model.name(&self.context);
        if !self.scene() || !Stack::Model.space() || !Stack::Attributes.space() {
            return false;
        }
        glMatrixMode(5888);
        glPushMatrix();
        reflection(matrix, plane);
        glEnable(12288);
        glClear(16384 | 256);
        glCallList(list);
        glDisable(12288);
        glPopMatrix();
        true
    }
}

/// OpenXR function pointers and framebuffer names belong to the context
/// used at session creation. Keep it alive through xrDestroySession.
pub(crate) struct SessionContext(Rc<Context>);

impl SessionContext {
    pub(crate) fn acquire() -> Option<Self> {
        if OFFSCREEN.get() || !bind_window() {
            return None;
        }
        let context = current()?;
        if context.xr.replace(true) {
            return None;
        }
        Some(Self(context))
    }

    pub(crate) fn version(&self) -> (u32, u32) {
        self.0.version
    }

    pub(crate) fn handles(&self) -> (*mut c_void, *mut c_void) {
        (self.0.device.dc.as_ptr(), self.0.rc.as_ptr())
    }

    /// Hold exclusive drawing access while creating, binding or dropping
    /// XR framebuffer names. Never let a new or offscreen context inherit
    /// names that belonged to an old session.
    pub(crate) fn frame(&self) -> Option<Frame> {
        // The last XR owner can also drop during thread-local teardown.
        let context = ACTIVE
            .try_with(|active| active.try_borrow().ok()?.clone())
            .ok()??;
        if !Rc::ptr_eq(&context, &self.0) {
            return None;
        }
        let access = Access::begin(Activity::Drawing)?;
        if !context.bind() {
            return None;
        }
        Some(Frame {
            context,
            _access: access,
        })
    }

    pub(crate) fn bind(&self) -> bool {
        let Some(access) = Access::begin(Activity::Switching) else {
            return false;
        };
        active().is_some_and(|owner| Rc::ptr_eq(&owner, &self.0)) && self.0.bind()
    }
}

impl Drop for SessionContext {
    fn drop(&mut self) {
        self.0.xr.set(false);
    }
}

fn parse_version(version: &[u8]) -> Option<(u32, u32)> {
    let mut parts = version.split(|&b| !b.is_ascii_digit());
    let mut number = || std::str::from_utf8(parts.next()?).ok()?.parse().ok();
    Some((number()?, number()?))
}

// GL strings belong to the current context. Consume them immediately, never
// exposing a borrowed driver pointer or keeping it across another GL call.
fn capabilities() -> Option<((u32, u32), bool)> {
    // SAFETY: called just after binding a fresh OpenGL context. The two
    // standard string selectors return immutable terminated byte strings.
    unsafe {
        let version = glGetString(0x1f02);
        if version.is_null() {
            return None;
        }
        let version = parse_version(CStr::from_ptr(version.cast()).to_bytes())?;
        let buffers = if version >= (2, 1) {
            true
        } else {
            let extensions = glGetString(0x1f03);
            if extensions.is_null() {
                return None;
            }
            CStr::from_ptr(extensions.cast())
                .to_bytes()
                .split(|&b| b == b' ')
                .any(|ext| {
                    ext == b"GL_ARB_pixel_buffer_object" || ext == b"GL_EXT_pixel_buffer_object"
                })
        };
        Some((version, buffers))
    }
}

fn create(device: Device, bitmap: bool) -> Option<Rc<Context>> {
    let dc = device.dc.as_ptr();
    let mut format = tagPIXELFORMATDESCRIPTOR {
        nSize: size_of::<tagPIXELFORMATDESCRIPTOR>() as u16,
        nVersion: 1,
        dwFlags: 32 | if bitmap { 8 } else { 4 | 1 },
        cColorBits: 32,
        cDepthBits: if bitmap { 16 } else { 24 },
        ..Default::default()
    };
    // SAFETY: the DC lives until the returned context is deleted. Windows
    // permits setting the pixel format only once for a given window.
    let rc = unsafe {
        if GetPixelFormat(dc) == 0 {
            let index = ChoosePixelFormat(dc, &mut format);
            if index == 0 || SetPixelFormat(dc, index, &mut format) == 0 {
                return None;
            }
        }
        NonNull::new(wglCreateContext(dc))?
    };
    let mut context = Context {
        rc,
        device,
        version: (0, 0),
        pixel_buffers: false,
        xr: Cell::new(false),
        lists: Default::default(),
        model_ready: Cell::new(false),
        scene: RefCell::default(),
    };
    if !context.bind() {
        return None;
    }
    (context.version, context.pixel_buffers) = capabilities()?;
    Some(Rc::new(context))
}

fn clear_scene_fields(editor: &App) {
    editor.mirrors.set(null_mut());
    editor.room_cards.set(null_mut());
    editor.card_count.set(0);
    editor.texture_names.set(null_mut());
    editor.texture_count.set(0);
    editor.outline_list.set(0);
    editor.feature_list.set(0);
    editor.pane_list.set(0);
    editor.feature_limited.set(false);
    editor.outline_selection.set(0);
}

fn detach_fields() {
    let editor = app();
    clear_scene_fields(&editor);
    editor.list.set(0);
    editor.rc.set(null_mut());
    editor.dc.set(null_mut());
}

#[derive(Copy, Clone)]
struct Binding {
    dc: *mut c_void,
    rc: *mut c_void,
}

impl Binding {
    fn capture() -> Self {
        Self {
            dc: wglGetCurrentDC(),
            rc: wglGetCurrentContext(),
        }
    }

    fn restore(self) -> bool {
        if self.rc == wglGetCurrentContext() && self.dc == wglGetCurrentDC() {
            return true;
        }
        // SAFETY: the outer owner keeps this exact DC/context pair alive
        // until the nested call returns. Two null handles mean unbind.
        unsafe { wglMakeCurrent(self.dc, self.rc) != 0 }
    }
}

fn initialize(device: Device, bitmap: bool, _access: &Access) -> bool {
    if active().is_some() {
        return false;
    }
    let previous = Binding::capture();
    let Some(context) = create(device, bitmap) else {
        previous.restore();
        return false;
    };
    let list = glGenLists(1);
    if list == 0 {
        std::mem::drop(context);
        previous.restore();
        return false;
    }
    glEnable(2929);
    glEnable(2977);
    glEnable(2903);
    glColorMaterial(1032, 5634);
    glEnable(2896);
    glEnable(16384);
    glLightModeli(2898, 1);
    light(16384, Light::Diffuse, &[0.72, 0.70, 0.68, 1.0]);
    ambient(&[0.57, 0.57, 0.59, 1.0]);

    // Publish only a complete context. App contains borrowed ABI mirrors.
    let editor = app();
    clear_scene_fields(&editor);
    editor.dc.set(context.device.dc.as_ptr());
    editor.rc.set(context.rc.as_ptr());
    DisplayList::Model.publish(&context, list);
    ACTIVE.set(Some(context));
    true
}

/// # Safety
/// For bitmap rendering the host must keep dc alive until release_gl. A
/// window dc transfers one GetDC acquisition for the editor's GL child.
#[no_mangle]
pub unsafe extern "C" fn init_gl(dc: *mut c_void, bitmap: bool) -> bool {
    let Some(access) = Access::begin(Activity::Switching) else {
        return false;
    };
    let Some(dc) = NonNull::new(dc) else {
        return false;
    };
    let window = if bitmap {
        None
    } else {
        let Some(window) = NonNull::new(app().gl.get()) else {
            return false;
        };
        Some(window)
    };
    if OFFSCREEN.get() {
        return false;
    }
    initialize(
        Device {
            dc,
            window,
            _surface: None,
        },
        bitmap,
        &access,
    )
}

pub(crate) fn can_paint_window() -> bool {
    ACTIVITY.get() == Activity::Idle && !OFFSCREEN.get()
}

pub(crate) fn bind_window() -> bool {
    let Some(access) = Access::begin(Activity::Switching) else {
        return false;
    };
    if OFFSCREEN.get() {
        return false;
    }
    if let Some(owner) = active() {
        return owner.bind();
    }
    let Some(window) = NonNull::new(app().gl.get()) else {
        return false;
    };
    // SAFETY: the window belongs to the editor. Device balances this call
    // even if format selection or loading the GL driver fails.
    let Some(dc) = NonNull::new(unsafe { GetDC(window.as_ptr()) }) else {
        return false;
    };
    initialize(
        Device {
            dc,
            window: Some(window),
            _surface: None,
        },
        false,
        &access,
    )
}

/// Only the outermost renderer can own the active frame. Its context and
/// editor are pinned until presentation or bitmap readback has completed.
pub(crate) struct Frame {
    context: Rc<Context>,
    _access: Access,
}

impl Frame {
    pub(crate) fn begin() -> Option<Self> {
        let access = Access::begin(Activity::Drawing)?;
        Some(Self {
            context: current()?,
            _access: access,
        })
    }

    pub(crate) fn flush(&self) -> bool {
        let Some(_access) = self.commands() else {
            return false;
        };
        glFlush();
        true
    }
    pub(crate) fn present(&self) {
        if let Some(_access) = self.commands() {
            // SAFETY: the DC belongs to this frame and is still bound.
            unsafe {
                SwapBuffers(self.context.device.dc.as_ptr());
            }
        }
    }

    pub(crate) fn reset_scene(&self) {
        let Some(_access) = self.commands() else {
            return;
        };
        let scene = self.context.scene.take();
        self.context.scene.borrow_mut().headset = scene.headset;
        let editor = app();
        self.context.model_ready.set(false);
        clear_scene_fields(&editor);
        for slot in [
            DisplayList::Panes,
            DisplayList::Features,
            DisplayList::Outline,
        ] {
            let list = slot.name(&self.context);
            slot.publish(&self.context, 0);
            if list != 0 {
                glDeleteLists(list, 1);
            }
        }
        delete_textures(&scene.textures);
    }
}

/// Names belong to a single WGL context. The native editor fields mirror
/// these slots for callers that inspect them, never as deletion targets.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DisplayList {
    Model,
    Panes,
    Features,
    Outline,
}
impl DisplayList {
    fn name(self, context: &Context) -> u32 {
        context.lists[self as usize].get()
    }

    fn publish(self, context: &Context, name: u32) {
        context.lists[self as usize].set(name);
        let editor = app();
        match self {
            Self::Model => editor.list.set(name),
            Self::Panes => editor.pane_list.set(name),
            Self::Features => editor.feature_list.set(name),
            Self::Outline => editor.outline_list.set(name),
        }
    }

    fn attributes(self) -> u32 {
        match self {
            Self::Model => 8192 | 64 | 262144 | 16384 | 1 | 256 | 8 | 4,
            _ => 0x000f_ffff,
        }
    }

    pub(crate) fn available(self) -> bool {
        current().is_some_and(|context| self.name(&context) != 0)
    }
}

fn compiling() -> u32 {
    let mut name = 0;
    // SAFETY: GL_LIST_INDEX writes exactly one GLint.
    unsafe {
        glGetIntegerv(0x0b33, &mut name);
    }
    name as u32
}

/// A list may contain several batches of triangles. Close the active
/// primitive before restoring attributes, including on an interrupted draw.
pub(crate) struct Recording<'frame> {
    context: &'frame Context,
    target: DisplayList,
    name: u32,
    open: Option<Vertices<'frame>>,
    access: Access,
}
/// A scene book may be updated while the next part is produced. Copy
/// only the scalar material properties needed by the driver.
pub(crate) struct Surface {
    texture: u32,
    emission: [f32; 4],
    specular: [f32; 4],
    shine: f32,
    write_depth: bool,
    blend: bool,
}

impl Surface {
    pub(crate) fn new(map: Option<&MaterialMap>, opaque: bool, transparent: bool) -> Self {
        let gloss = map.map_or(0., |m| (1. - m.rough) * (0.18 + 0.82 * m.metal)) as f32;
        let mut emission = [0., 0., 0., 1.];
        if let Some(m) = map {
            for (channel, shift) in emission.iter_mut().zip([16, 8, 0]) {
                *channel = (m.glow * f64::from((m.light >> shift) & 255) / 255.) as f32;
            }
        }
        Self {
            texture: map.map_or(0, |m| m.texture),
            emission,
            specular: [gloss, gloss, gloss, 1.],
            shine: map.map_or(0., |m| (1. + 120. * (1. - m.rough)) as f32),
            write_depth: !transparent,
            blend: transparent
                || (!opaque
                    && map
                        .is_some_and(|m| m.opacity < 1. || m.transmission > 0. || m.texture != 0)),
        }
    }
}

pub(crate) enum Xray {
    Border,
    Translucent,
    Solid,
}

fn alpha_blend() {
    glEnable(3042);
    glBlendFunc(770, 771);
}

fn unlit() {
    glDisable(2896);
    glDisable(3553);
    glDisable(3008);
}

impl Recording<'_> {
    // A call from inside vertices() may still borrow the recording. Only
    // change these states between primitives, on this list's own context.
    fn between_batches(&self) -> bool {
        self.open.is_none() && ACTIVITY.get() == Activity::Recording && self.context.is_current()
    }

    pub(crate) fn unshaded(&self) {
        if self.between_batches() {
            glDisable(2896);
        }
    }

    pub(crate) fn resume_solids(&self) {
        if !self.between_batches() {
            return;
        }
        glEnable(2896);
        glDisable(2884);
        glDepthMask(1);
    }

    pub(crate) fn surface(&self, surface: Surface) {
        if !self.between_batches() {
            return;
        }
        if surface.texture != 0 {
            glEnable(3553);
            glBindTexture(3553, surface.texture);
        } else {
            glDisable(3553);
        }
        material(&surface.emission, &surface.specular);
        glMaterialf(1032, 5633, surface.shine);
        glDepthMask(u8::from(surface.write_depth));
        if surface.blend {
            alpha_blend();
            glEnable(3008);
            glAlphaFunc(516, 0.01);
        } else {
            glDisable(3042);
            glDisable(3008);
        }
    }

    pub(crate) fn xray(&self, style: Xray) {
        if !self.between_batches() {
            return;
        }
        unlit();
        if matches!(style, Xray::Border) {
            glEnable(2884);
            glCullFace(1028);
        } else {
            glDisable(2884);
        }
        if matches!(style, Xray::Translucent) {
            glDepthMask(0);
            alpha_blend();
        } else {
            glDepthMask(1);
            glDisable(3042);
        }
    }

    pub(crate) fn features(&self, style: DrawingEdges) {
        if !self.between_batches() {
            return;
        }
        unlit();
        alpha_blend();
        glDepthFunc(515);
        glDepthMask(0);
        glDepthRange(0., 1. - if style.hand { 8e-5 } else { 2.5e-5 });
        let [b, g, r, _] = style.ink.to_le_bytes();
        glColor4ub(r, g, b, (255. * style.alpha) as u8);
        glLineWidth(style.width as f32);
    }

    pub(crate) fn ghost_edges(&self) {
        if !self.between_batches() {
            return;
        }
        unlit();
        glDepthMask(0);
        alpha_blend();
        glLineWidth(1.);
        glColor4ub(111, 122, 135, 102);
    }

    pub(crate) fn outline(&self, [r, g, b]: [u8; 3]) {
        if !self.between_batches() {
            return;
        }
        glDisable(2896);
        glDisable(2929);
        glDisable(3553);
        alpha_blend();
        glLineWidth(1.5);
        glColor4ub(r, g, b, 235);
    }

    pub(crate) fn glass(&self) {
        if !self.between_batches() {
            return;
        }
        unlit();
        alpha_blend();
        glDepthMask(0);
    }
}

impl Recording<'_> {
    pub(crate) fn vertices<T>(
        &self,
        kind: Primitive,
        draw: impl FnOnce(&Vertices<'_>) -> T,
    ) -> Option<T> {
        let points = Vertices::begin(self.context, kind)?;
        Some(draw(&points))
    }

    pub(crate) fn triangles(&mut self) -> Option<&Vertices<'_>> {
        if self.open.is_none() {
            self.open = Vertices::begin(self.context, Primitive::Triangles);
        }
        self.open.as_ref()
    }

    pub(crate) fn end_batch(&mut self) {
        self.open = None;
    }

    pub(crate) fn reserve_texture(&self) -> u32 {
        if !self.between_batches() {
            return 0;
        }
        FrameTexture::allocate(&self.access)
            .and_then(FrameTexture::retain)
            .unwrap_or(0)
    }
}
impl Drop for Recording<'_> {
    fn drop(&mut self) {
        self.end_batch();
        if !self.context.is_current() {
            return;
        }
        glPopAttrib();
        glEndList();
        if std::thread::panicking() {
            // A partial list must never be replayed as a finished frame.
            app().rebuild.set(true);
            if self.target != DisplayList::Model {
                glDeleteLists(self.name, 1);
            }
            return;
        }
        if self.target == DisplayList::Model {
            self.context.model_ready.set(true);
        }
        self.target.publish(self.context, self.name);
    }
}

impl Frame {
    pub(crate) fn record(&self, target: DisplayList) -> Option<Recording<'_>> {
        let access = Access::begin(Activity::Recording)?;
        let context = &self.context;
        if !context.is_current() || !Stack::Attributes.space() || compiling() != 0 {
            return None;
        }
        let name = if target == DisplayList::Model {
            target.name(context)
        } else {
            if target.name(context) != 0 {
                return None;
            }
            glGenLists(1)
        };
        if name == 0 {
            return None;
        }
        if target == DisplayList::Model {
            context.model_ready.set(false);
        }
        glNewList(name, 0x1300);
        if compiling() != name {
            if target != DisplayList::Model {
                glDeleteLists(name, 1);
            }
            return None;
        }
        glPushAttrib(target.attributes());
        Some(Recording {
            context,
            target,
            name,
            open: None,
            access,
        })
    }

    pub(crate) fn play(&self, target: DisplayList) -> bool {
        let name = target.name(&self.context);
        if name == 0 || target == DisplayList::Model && !self.context.model_ready.get() {
            return false;
        }
        let Some(_access) = self.commands() else {
            return false;
        };
        if !Stack::Attributes.space() {
            return false;
        }
        glCallList(name);
        true
    }
}

#[no_mangle]
pub extern "C" fn release_texture_names() {
    if let Some(frame) = Frame::begin() {
        frame.reset_scene();
    }
}

fn discard_current(_access: &Access) {
    let context = ACTIVE.take();
    detach_fields();
    invalidate_walk_map();
    std::mem::drop(context);
}

#[no_mangle]
pub extern "C" fn release_gl() {
    let Some(access) = Access::begin(Activity::Switching) else {
        return;
    };
    if OFFSCREEN.get() || active().is_some_and(|context| context.xr.get()) {
        return;
    }
    discard_current(&access);
}

/// Offscreen cameras use a separate context. Preserve both the logical
/// editor owner and the actual WGL binding, which need not be the same.
pub(crate) struct CameraTarget<'a> {
    // The saved editor owns the real camera settings and GL mirrors.
    // Restore this target before those fields can be put back.
    _saved: &'a EditorSnapshot,
    context: Option<Rc<Context>>,
    previous: Option<Binding>,
    surface: Rc<RefCell<MemorySurface>>,
    width: i32,
    height: i32,
}

impl<'a> CameraTarget<'a> {
    pub(crate) fn new(saved: &'a EditorSnapshot, width: i32, height: i32) -> Option<Self> {
        if !(1..=8192).contains(&width) || !(1..=8192).contains(&height) {
            return None;
        }
        let _access = Access::begin(Activity::Switching)?;
        if OFFSCREEN.get() {
            return None;
        }
        let surface = Rc::new(RefCell::new(MemorySurface::dib(width, height)?));
        let previous = Some(Binding::capture());
        let context = ACTIVE.take();
        OFFSCREEN.set(true);
        detach_fields();
        Some(Self {
            _saved: saved,
            context,
            previous,
            surface,
            width,
            height,
        })
    }

    fn begin(&self) -> Option<Frame> {
        {
            let access = Access::begin(Activity::Switching)?;
            let device = Device::bitmap(self.surface.clone())?;
            if !initialize(device, true, &access) {
                return None;
            }
        }
        let frame = Frame::begin()?;
        let [max_width, max_height] = max_viewport();
        (self.width <= max_width && self.height <= max_height).then_some(frame)
    }

    fn restore(&mut self) -> bool {
        let Some(previous) = self.previous.take() else {
            return true;
        };
        // CameraRequest consumes the target. End its frame
        // before detaching the DIB, including on early return.
        let Some(access) = Access::begin(Activity::Switching) else {
            return false;
        };
        discard_current(&access);
        ACTIVE.set(self.context.take());
        OFFSCREEN.set(false);
        previous.restore()
    }

    pub(crate) fn render(mut self, draw: impl FnOnce(&Frame)) -> Option<OwnedBitmap> {
        let frame = self.begin()?;
        draw(&frame);
        let monochrome = app().monochrome.get();
        if !frame.context.is_current() {
            return None;
        }
        glFinish();
        if app().image_failed.get() || glGetError() != 0 {
            return None;
        }
        // A bitmap DC can be its own framebuffer. Never lend the same
        // storage to GL as source and destination. A band uses at most
        // 2 MiB even for an 8192-wide export.
        let (w, h) = (self.width, self.height);
        let band_height = h.min(64);
        let mut band = zero_buffer::<u32>(pixel_count(w, band_height)?)?;
        for y in (0..h).step_by(band_height as usize) {
            let rows = (h - y).min(band_height);
            let count = pixel_count(w, rows)?;
            if !read_output(y, w, rows, &mut band[..count]) {
                return None;
            }
            let start = y as usize * w as usize;
            let mut surface = self.surface.borrow_mut();
            // SAFETY: glFinish completed drawing, and the DIB is private.
            // This slice and the borrow both end before the next GL call.
            let dest = unsafe { surface.pixels_mut()? }.get_mut(start..start + count)?;
            for (pixel, &source) in dest.iter_mut().zip(&band) {
                *pixel = crate::view3d::camera_color(source, monochrome);
            }
        }
        std::mem::drop(frame);
        if !self.restore() {
            return None;
        }
        let surface = self.surface.clone();
        std::mem::drop(self);
        Some(Rc::try_unwrap(surface).ok()?.into_inner().finish())
    }
}

impl Drop for CameraTarget<'_> {
    fn drop(&mut self) {
        self.restore();
    }
}

pub(crate) fn headset_changed(headset: bool) -> bool {
    let Some(context) = active() else {
        return false;
    };
    let mut scene = context.scene.borrow_mut();
    std::mem::replace(&mut scene.headset, headset) != headset
}

#[cfg(test)]
fn new_texture() -> u32 {
    let Some(access) = Access::begin(Activity::Transfer) else {
        return 0;
    };
    FrameTexture::allocate(&access)
        .and_then(FrameTexture::retain)
        .unwrap_or(0)
}

pub(crate) fn set_cards(source: PlanRef<'_>, mut cards: Vec<RoomCard>) {
    if ACTIVITY.get() != Activity::Drawing {
        return;
    }
    let Some(context) = current() else { return };
    cards.truncate(512);
    app().room_cards.set(if cards.is_empty() {
        null_mut()
    } else {
        cards.as_mut_ptr()
    });
    app().card_count.set(cards.len() as i32);
    let mut scene = context.scene.borrow_mut();
    scene.card_owners = cards
        .iter()
        .map(|card| DrawingRow::capture(source, c"roomTags", card.tag))
        .collect();
    scene.cards = cards;
}

pub(crate) fn card_target(index: usize) -> Option<(RoomCard, DrawingRow)> {
    let context = active()?;
    let scene = context.scene.borrow();
    Some((
        *scene.cards.get(index)?,
        scene.card_owners.get(index).copied().flatten()?,
    ))
}

pub(crate) fn card_count() -> usize {
    active().map_or(0, |context| context.scene.borrow().cards.len())
}

impl LayerPass {
    /// Card texture names and geometry belong to this pass's scene.
    /// Take one copy at a time so driver callbacks never encounter a
    /// borrowed scene. Only hit-test fields change while drawing.
    pub(crate) fn room_cards(
        &self,
        through_floor: Option<i32>,
        place: impl Fn(V3, V) -> [V3; 4],
        project: impl Fn(V3) -> Option<V3>,
    ) {
        if !self.scene() {
            return;
        }
        glDisable(2896);
        glDisable(2884);
        glDepthMask(0);
        glEnable(3553);
        alpha_blend();
        glColor4ub(255, 255, 255, 255);
        let count = self.context.scene.borrow().cards.len();
        for index in (0..count).rev() {
            let Some(card) = self.context.scene.borrow().cards.get(index).copied() else {
                continue;
            };
            let through = through_floor == Some(card.floor);
            if through {
                glDisable(2929);
            } else {
                glEnable(2929);
            }
            glBindTexture(3553, card.texture);
            let q = place(card.center, card.half);
            self.vertices(Primitive::Quads, |vertices| {
                for (i, &point) in q.iter().enumerate() {
                    vertices.mapped(point, i32::from(i == 1 || i == 2), i32::from(i >= 2));
                }
            });
            let mut depth = card.depth;
            let mut screen = Bounds::default();
            for point in [q[0], q[2]] {
                if let Some(pos) = project(point).filter(|p| (0.0..=1.0).contains(&p.z)) {
                    depth = pos.z;
                    geometry::grow(&mut screen, v(pos.x, pos.y));
                }
            }
            if let Some(hit) = self.context.scene.borrow_mut().cards.get_mut(index) {
                hit.through = through;
                hit.screen = screen;
                hit.depth = depth;
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Projection {
    Perspective {
        degrees: f64,
        near: f64,
    },
    Orthographic {
        half_height: f64,
    },
    Headset {
        left: f64,
        right: f64,
        down: f64,
        top: f64,
    },
}

#[derive(Clone, Copy)]
pub(crate) struct Camera {
    pub(crate) projection: Projection,
    pub(crate) eye: V3,
    pub(crate) look: V3,
    pub(crate) up: V3,
    pub(crate) far: f64,
}

impl Frame {
    fn commands(&self) -> Option<Access> {
        let access = Access::begin(Activity::Commands)?;
        self.context.is_current().then_some(access)
    }

    pub(crate) fn camera(&self, width: i32, height: i32, bg: u32, camera: Camera) -> bool {
        if width < 1 || height < 1 {
            return false;
        }
        let Some(_access) = self.commands() else {
            return false;
        };
        let aspect = width as f64 / height as f64;
        let [b, g, r, _] = bg.to_le_bytes();
        glViewport(0, 0, width, height);
        glClearColor(r as f32 / 255., g as f32 / 255., b as f32 / 255., 1.);
        glClear(16384 | 256);
        glMatrixMode(5889);
        glLoadIdentity();
        let Camera {
            projection,
            eye,
            look,
            up,
            far,
        } = camera;
        match projection {
            Projection::Headset {
                left,
                right,
                down,
                top,
            } => glFrustum(left, right, down, top, 1., far),
            Projection::Orthographic { half_height: h } => {
                glOrtho(-h * aspect, h * aspect, -h, h, -far, far)
            }
            Projection::Perspective { degrees, near } => gluPerspective(degrees, aspect, near, far),
        }
        glMatrixMode(5888);
        glLoadIdentity();
        gluLookAt(
            eye.x, eye.y, eye.z, look.x, look.y, look.z, up.x, up.y, up.z,
        );
        true
    }

    pub(crate) fn sunlight(&self, fill: [f32; 4], power: [f32; 4], direction: [f32; 4]) {
        let Some(_access) = self.commands() else {
            return;
        };
        ambient(&fill);
        light(16384, Light::Diffuse, &power);
        light(16384, Light::Specular, &power);
        light(16384, Light::Position, &direction);
    }

    pub(crate) fn interior_lamps(&self, lamps: &[Lamp]) {
        let Some(_access) = self.commands() else {
            return;
        };

        for k in 0..7 {
            let id = 16385 + k as u32;
            let Some(l) = lamps.get(k) else {
                glDisable(id);
                continue;
            };
            let pos = [l.point.x as f32, l.point.y as f32, l.point.z as f32, 1.];
            let dir = [l.dir.x as f32, l.dir.y as f32, l.dir.z as f32];
            let rgb = [l.rgb.x as f32, l.rgb.y as f32, l.rgb.z as f32, 1.];
            glEnable(id);
            light(id, Light::Position, &pos);
            spot_direction(id, &dir);
            glLightf(
                id,
                4614,
                if l.spot {
                    (acos(l.cosine) * 180. / std::f64::consts::PI) as f32
                } else {
                    180.
                },
            );
            glLightf(id, 4613, (l.dropoff * 6.) as f32);
            light(id, Light::Diffuse, &rgb);
            light(id, Light::Specular, &rgb);
            glLightf(id, 4615, 1.);
            glLightf(id, 4617, (1. / fmax(l.gain, 0.01)) as f32);
        }
    }

    pub(crate) fn unbind_texture(&self) {
        let Some(_access) = self.commands() else {
            return;
        };
        glBindTexture(3553, 0);
    }
    pub(crate) fn solid_polygons(&self) {
        let Some(_access) = self.commands() else {
            return;
        };
        glPolygonMode(1032, 6914);
    }
}

// Fixed selectors make the number of elements consumed by GL part of the
// Rust type. In particular a spot direction is shorter than a position.
enum Light {
    Diffuse = 0x1201,
    Specular = 0x1202,
    Position = 0x1203,
}

fn light(id: u32, kind: Light, value: &[f32; 4]) {
    // SAFETY: the three supported selectors read four floats synchronously.
    unsafe {
        glLightfv(id, kind as u32, value.as_ptr());
    }
}

fn spot_direction(id: u32, direction: &[f32; 3]) {
    // SAFETY: GL_SPOT_DIRECTION reads exactly three floats.
    unsafe {
        glLightfv(id, 0x1204, direction.as_ptr());
    }
}

fn ambient(value: &[f32; 4]) {
    // SAFETY: GL_LIGHT_MODEL_AMBIENT reads exactly four floats.
    unsafe {
        glLightModelfv(0x0b53, value.as_ptr());
    }
}

fn material(emission: &[f32; 4], specular: &[f32; 4]) {
    // SAFETY: both parameters are four-component RGBA colors.
    unsafe {
        glMaterialfv(0x0408, 0x1600, emission.as_ptr());
        glMaterialfv(0x0408, 0x1202, specular.as_ptr());
    }
}

fn reflection(matrix: &[f64; 16], plane: &[f64; 4]) {
    // SAFETY: GL copies a 4x4 matrix and a plane equation during the calls.
    unsafe {
        glMultMatrixd(matrix.as_ptr());
        glClipPlane(0x3000, plane.as_ptr());
    }
}

fn modelview() -> [f64; 16] {
    let mut matrix = [0.0; 16];
    // SAFETY: GL_MODELVIEW_MATRIX writes exactly 16 doubles.
    unsafe {
        glGetDoublev(0x0ba6, matrix.as_mut_ptr());
    }
    matrix
}

fn projection() -> [f64; 16] {
    let mut matrix = [0.0; 16];
    // SAFETY: GL_PROJECTION_MATRIX writes exactly 16 doubles.
    unsafe {
        glGetDoublev(0x0ba7, matrix.as_mut_ptr());
    }
    matrix
}

fn viewport() -> [i32; 4] {
    let mut bounds = [0; 4];
    // SAFETY: GL_VIEWPORT writes x, y, width and height.
    unsafe {
        glGetIntegerv(0x0ba2, bounds.as_mut_ptr());
    }
    bounds
}

fn max_viewport() -> [i32; 2] {
    let mut size = [0; 2];
    // SAFETY: GL_MAX_VIEWPORT_DIMS writes width and height.
    unsafe {
        glGetIntegerv(0x0d3a, size.as_mut_ptr());
    }
    size
}

fn max_texture_size() -> i32 {
    let mut value = 0;
    // SAFETY: GL_MAX_TEXTURE_SIZE is a single integer.
    unsafe {
        glGetIntegerv(0x0d33, &mut value);
    }
    value
}

fn project(
    point: V3,
    model: &[f64; 16],
    projection: &[f64; 16],
    viewport: &[i32; 4],
) -> Option<V3> {
    let mut out = V3::default();
    // SAFETY: GLU consumes two 4x4 matrices and a 4-element viewport. Its
    // three independent outputs go into separate initialized fields.
    let ok = unsafe {
        gluProject(
            point.x,
            point.y,
            point.z,
            model.as_ptr(),
            projection.as_ptr(),
            viewport.as_ptr(),
            &mut out.x,
            &mut out.y,
            &mut out.z,
        )
    };
    (ok != 0).then_some(out)
}

fn generate_texture() -> u32 {
    let mut name = 0;
    // SAFETY: one output name, not an array with a caller-supplied count.
    unsafe {
        glGenTextures(1, &mut name);
    }
    name
}

fn delete_textures(names: &[u32]) {
    for chunk in names.chunks(i32::MAX as usize) {
        // SAFETY: GL only reads the count passed here, taken from the slice.
        unsafe {
            glDeleteTextures(chunk.len() as i32, chunk.as_ptr());
        }
    }
}

/// The context owns a name until the end of a reflection or a failed
/// upload. Only a successful scene upload or display list reserves the
/// name until the next rebuild.
struct FrameTexture {
    name: u32,
    context: Rc<Context>,
}

impl FrameTexture {
    fn allocate(_access: &Access) -> Option<Self> {
        let context = current()?;
        let name = generate_texture();
        (name != 0).then_some(Self { name, context })
    }

    fn retain(mut self) -> Option<u32> {
        if !self.context.is_current() {
            return None;
        }
        let mut scene = self.context.scene.try_borrow_mut().ok()?;
        let names = &mut scene.textures;
        if names.len() == i32::MAX as usize {
            return None;
        }
        names.try_reserve(1).ok()?;
        names.push(self.name);
        app().texture_names.set(names.as_mut_ptr());
        app().texture_count.set(names.len() as i32);
        Some(std::mem::take(&mut self.name))
    }

    fn create(size: i32) -> Option<Self> {
        if size <= 0 {
            return None;
        }
        let access = Access::begin(Activity::Transfer)?;
        let _unpack = Transfer::begin(Direction::Unpack, &access)?;
        let texture = Self::allocate(&access)?;
        texture.bind();
        glTexParameteri(3553, 10241, 9729);
        glTexParameteri(3553, 10240, 9729);
        // SAFETY: null requests storage only. The guard also verifies that
        // the driver cannot treat null as an offset into a buffer object.
        unsafe {
            glTexImage2D(3553, 0, 6407, size, size, 0, 6407, 5121, std::ptr::null());
        }
        Some(texture)
    }

    fn bind(&self) {
        glBindTexture(3553, self.name);
    }
}

impl Drop for FrameTexture {
    fn drop(&mut self) {
        if self.name != 0 && self.context.is_current() {
            delete_textures(&[self.name]);
        }
    }
}

/// All client formats below use four bytes per pixel. Limit the row stride
/// to a positive GLsizei and require the whole slice to fit in isize.
pub(crate) fn pixel_count(width: i32, height: i32) -> Option<usize> {
    if width <= 0 || height <= 0 || width > i32::MAX / 4 {
        return None;
    }
    let count = (width as usize).checked_mul(height as usize)?;
    (count <= isize::MAX as usize / size_of::<u32>()).then_some(count)
}

#[derive(Clone, Copy)]
enum Direction {
    Pack,
    Unpack,
}

impl Direction {
    // Swap bytes, row length, skipped rows, skipped pixels, alignment.
    fn selectors(self) -> [u32; 5] {
        match self {
            Self::Pack => [0x0d00, 0x0d02, 0x0d03, 0x0d04, 0x0d05],
            Self::Unpack => [0x0cf0, 0x0cf2, 0x0cf3, 0x0cf4, 0x0cf5],
        }
    }
}

// glPushAttrib does not save client pixel storage. An arbitrary row length,
// skip or alignment can make even a correctly sized slice too short.
struct Transfer {
    context: Rc<Context>,
    direction: Direction,
    saved: [i32; 5],
}

impl Transfer {
    const TIGHT: [i32; 5] = [0, 0, 0, 0, 4];

    fn begin(direction: Direction, _access: &Access) -> Option<Self> {
        let context = current()?;
        let mut saved = [-1; 5];
        let selectors = direction.selectors();
        // SAFETY: all selectors here are fixed single-integer GL state. A
        // negative sentinel also detects calls made inside a glBegin block.
        unsafe {
            if context.pixel_buffers {
                let mut bound = -1;
                let key = match direction {
                    Direction::Pack => 0x88ed,
                    Direction::Unpack => 0x88ef,
                };
                glGetIntegerv(key, &mut bound);
                if bound != 0 {
                    return None;
                }
            }
            for (key, value) in selectors.into_iter().zip(&mut saved) {
                glGetIntegerv(key, value);
                if *value < 0 {
                    return None;
                }
            }
        }
        let guard = Self {
            context,
            direction,
            saved,
        };
        for ((key, old), value) in selectors.into_iter().zip(saved).zip(Self::TIGHT) {
            if old == value {
                continue;
            }
            // SAFETY: these parameters are writable pixel-store settings.
            // Verify the layout before handing any borrowed pointer to GL.
            let mut actual = -1;
            unsafe {
                glPixelStorei(key, value);
                glGetIntegerv(key, &mut actual);
            }
            if actual != value {
                return None;
            }
        }
        Some(guard)
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        if !self.context.is_current() {
            return;
        }
        for ((key, old), tight) in self
            .direction
            .selectors()
            .into_iter()
            .zip(self.saved)
            .zip(Self::TIGHT)
        {
            if old != tight {
                // SAFETY: restore only values read from this same context.
                unsafe {
                    glPixelStorei(key, old);
                }
            }
        }
    }
}

pub(crate) fn read_color(x: i32, y: i32, width: i32, height: i32, pixels: &mut [u32]) -> bool {
    color_pixels(x, y, width, height, pixels, false)
}

/// Exported frames must include the entire row, and a driver error cannot
/// be treated as a black frame. Check while the transfer still owns GL.
pub(crate) fn read_output(y: i32, width: i32, height: i32, pixels: &mut [u32]) -> bool {
    color_pixels(0, y, width, height, pixels, true)
}

fn color_pixels(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    pixels: &mut [u32],
    check_errors: bool,
) -> bool {
    if pixel_count(width, height) != Some(pixels.len()) {
        return false;
    }
    let Some(access) = Access::begin(Activity::Transfer) else {
        return false;
    };
    let Some(_pack) = Transfer::begin(Direction::Pack, &access) else {
        return false;
    };
    // SAFETY: RGBA8 is one u32 per pixel in the verified tight layout.
    unsafe {
        glReadPixels(
            x,
            y,
            width,
            height,
            0x1908,
            0x1401,
            pixels.as_mut_ptr().cast(),
        );
    }
    std::mem::drop(_pack);
    !check_errors || glGetError() == 0
}

pub(crate) fn read_depth(x: i32, y: i32, width: i32, height: i32, depth: &mut [f32]) -> bool {
    if pixel_count(width, height) != Some(depth.len()) {
        return false;
    }
    let Some(access) = Access::begin(Activity::Transfer) else {
        return false;
    };
    let Some(_pack) = Transfer::begin(Direction::Pack, &access) else {
        return false;
    };
    // SAFETY: GL_FLOAT with GL_DEPTH_COMPONENT writes one f32 per pixel.
    unsafe {
        glReadPixels(
            x,
            y,
            width,
            height,
            0x1902,
            0x1406,
            depth.as_mut_ptr().cast(),
        );
    }
    true
}

/// A tightly packed four-channel image. Keep the slice tied to its exact
/// extent for the duration of placement and transfer.
#[derive(Clone, Copy)]
pub(crate) struct Raster<'a> {
    width: i32,
    height: i32,
    pixels: &'a [u32],
}

impl<'a> Raster<'a> {
    pub(crate) fn new(width: i32, height: i32, pixels: &'a [u32]) -> Option<Self> {
        (pixel_count(width, height)? == pixels.len()).then_some(Self {
            width,
            height,
            pixels,
        })
    }

    fn draw(self) -> bool {
        let Some(access) = Access::begin(Activity::Transfer) else {
            return false;
        };
        let Some(_unpack) = Transfer::begin(Direction::Unpack, &access) else {
            return false;
        };
        // SAFETY: construction checked the entire slice. GL reads only
        // these tightly packed RGBA8 pixels during the synchronous call.
        unsafe {
            glDrawPixels(
                self.width,
                self.height,
                0x1908,
                0x1401,
                self.pixels.as_ptr().cast(),
            );
        }
        true
    }

    pub(crate) fn show(self, sx: f64, sy: f64) -> bool {
        draw_layer(Layer::Image, |_| {
            glDisable(2929);
            glDisable(2896);
            glDisable(3042);
            glDisable(3008);
            glDisable(3553);
            glRasterPos2d(-1., if sy < 0. { 1. } else { -1. });
            glPixelZoom(sx as f32, sy as f32);
            self.draw()
        })
        .unwrap_or(false)
    }
}

impl LayerPass {
    pub(crate) fn label(&self, lower_left: V, image: Raster<'_>) -> bool {
        if !matches!(self.layer, Layer::Label) || !self.active() {
            return false;
        }
        glDisable(2929);
        glDisable(2896);
        glDisable(3553);
        glEnable(3008);
        glAlphaFunc(516, 0.5);
        glRasterPos2d(lower_left.x, lower_left.y);
        image.draw()
    }

    pub(crate) fn map_base(&self) {
        if !matches!(self.layer, Layer::Map { .. }) || !self.active() {
            return;
        }
        glDisable(2896);
        glDisable(2929);
        glDisable(2884);
        glDisable(3553);
        glDisable(3042);
        glDisable(2912);
        glPolygonMode(1032, 6914);
    }

    /// Draw the retained map image and place the heading marker at the
    /// camera offset. The layer restores the scissor and both matrices.
    pub(crate) fn map_image(
        &self,
        image: Raster<'_>,
        inset: i32,
        delta: V,
        factor: f64,
        yaw: f64,
    ) -> bool {
        let Layer::Map { height, .. } = self.layer else {
            return false;
        };
        let Some(bottom) = height.checked_sub(inset) else {
            return false;
        };
        if !self.active() {
            return false;
        }
        let (w, h) = (image.width, image.height);
        glEnable(3089);
        glScissor(inset, inset, w, h);
        glRasterPos2i(inset, bottom);
        if !image.draw() {
            glDisable(3089);
            return false;
        }
        glTranslated(
            inset as f64 + w as f64 * 0.5 + delta.x,
            bottom as f64 - h as f64 * 0.5 + delta.y,
            0.,
        );
        glScaled(factor, factor, 1.);
        glRotated(-yaw * 180. / std::f64::consts::PI, 0., 0., 1.);
        alpha_blend();
        glColor4ub(224, 85, 47, 46);
        true
    }

    pub(crate) fn map_arrow(&self) {
        if !matches!(self.layer, Layer::Map { .. }) || !self.active() {
            return;
        }
        glDisable(3042);
        glColor3ub(224, 85, 47);
        self.vertices(Primitive::Triangles, |vertices| {
            vertices.pixel(0, -10);
            vertices.pixel(-6, 6);
            vertices.pixel(6, 6);
        });
        glDisable(3089);
    }

    pub(crate) fn crosshair(&self, factor: f64) {
        let Layer::Map { width, height } = self.layer else {
            return;
        };
        if !self.active() {
            return;
        }
        glLoadIdentity();
        glTranslated(width as f64 * 0.5, height as f64 * 0.5, 0.);
        glScaled(factor, factor, 1.);
        glColor3ub(35, 35, 35);
        glRecti(-6, -2, 6, 2);
        glRecti(-2, -6, 2, 6);
        glColor3ub(255, 255, 255);
        glRecti(-5, -1, 5, 1);
        glRecti(-1, -5, 1, 5);
    }

    pub(crate) fn axis(&self, factor: f32, [r, g, b]: [u8; 3]) {
        if !matches!(self.layer, Layer::Axes { .. }) || !self.active() {
            return;
        }
        glDisable(2896);
        glDisable(3553);
        glDisable(2929);
        glLoadIdentity();
        glScalef(factor, factor, 1.);
        glTranslated(44., 44., 0.);
        glColor3ub(r, g, b);
        glLineWidth(2. * factor);
    }

    pub(crate) fn axis_label(
        &self,
        position: V,
        factor: f32,
        color: [u8; 3],
        glyph: &[(f64, f64)],
    ) {
        if !matches!(self.layer, Layer::Axes { .. }) || !self.active() {
            return;
        }
        glTranslated(position.x, position.y, 0.);
        for (weight, [r, g, b]) in [(3.5, [255; 3]), (1.5, color)] {
            glLineWidth(factor * weight);
            glColor3ub(r, g, b);
            self.vertices(Primitive::Lines, |vertices| {
                for &(x, y) in glyph {
                    vertices.screen(x, y)
                }
            });
        }
    }
}

pub(crate) enum TextureUpload {
    New,
    Reserved(u32),
}

/// The driver must see the exact pixels and the same context from the
/// first bind to the end of mipmap generation. The conversion is in-place.
pub(crate) fn upload_bgra(
    target: TextureUpload,
    width: i32,
    height: i32,
    pixels: &mut [u32],
) -> Option<u32> {
    if pixel_count(width, height) != Some(pixels.len()) {
        return None;
    }
    let access = Access::begin(Activity::Transfer)?;
    let pack = Transfer::begin(Direction::Pack, &access)?;
    let _unpack = Transfer::begin(Direction::Unpack, &access)?;
    let pending;
    let name = match target {
        TextureUpload::New => {
            let texture = FrameTexture::allocate(&access)?;
            let name = texture.name;
            pending = Some(texture);
            name
        }
        TextureUpload::Reserved(name) => {
            if name == 0
                || !pack
                    .context
                    .scene
                    .try_borrow()
                    .ok()?
                    .textures
                    .contains(&name)
            {
                return None;
            }
            pending = None;
            name
        }
    };
    for pixel in pixels.iter_mut() {
        *pixel = swap_red_blue(*pixel);
    }
    glBindTexture(3553, name);
    glTexParameteri(3553, 10241, 9987);
    glTexParameteri(3553, 10240, 9729);
    glTexParameteri(3553, 10242, 10497);
    glTexParameteri(3553, 10243, 10497);
    // SAFETY: the source is an exact, tightly packed RGBA8 image. GLU
    // generates its own intermediate images and retains no client pointer.
    let result = unsafe {
        gluBuild2DMipmaps(
            3553,
            6408,
            width,
            height,
            6408,
            5121,
            pixels.as_ptr().cast(),
        )
    };
    if result != 0 {
        return None;
    }
    match pending {
        Some(texture) => texture.retain(),
        None => Some(name),
    }
}

/// The application creates and destroys WGL contexts on one editor
/// thread. Independent test editors must not run competing bitmap
/// contexts in the process-wide Windows software driver.
#[cfg(test)]
fn with_bitmap_editor(side: i32, run: impl FnOnce()) {
    static DRIVER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _driver = DRIVER.lock().unwrap_or_else(|err| err.into_inner());
    with_test_editor(|| {
        let surface = Rc::new(RefCell::new(MemorySurface::dib(side, side).unwrap()));
        let device = Device::bitmap(surface.clone()).unwrap();
        {
            let access = Access::begin(Activity::Switching).unwrap();
            assert!(initialize(device, true, &access));
        }
        struct Release;
        impl Drop for Release {
            fn drop(&mut self) {
                release_gl();
            }
        }
        let release = Release;
        assert_eq!(Binding::capture().dc, surface.borrow().dc());
        run();
        std::mem::drop(release);
        assert!(active().is_none());
        assert!(wglGetCurrentContext().is_null());
        assert_eq!(Rc::strong_count(&surface), 1);
    });
}

#[test]
fn overlays_restore_the_incoming_view_and_reject_nested_draws() {
    with_bitmap_editor(32, || {
        let frame = Frame::begin().unwrap();
        glMatrixMode(5888);
        glTranslated(4., 9., 3.);
        glMatrixMode(5889);
        glScaled(2., 3., 4.);
        let original = (modelview(), projection());
        let result = std::panic::catch_unwind(|| {
            draw_layer(
                Layer::Axes {
                    width: 32,
                    height: 32,
                },
                |_| {
                    assert!(draw_layer(Layer::Image, |_| ()).is_none());
                    assert!(Frame::begin().is_none());
                    release_gl();
                    assert!(is_current());
                    glTranslated(5., 2., 8.);
                    glMatrixMode(5889);
                    panic!("stop while drawing the axes");
                },
            );
        });
        assert!(result.is_err());
        assert_eq!(ACTIVITY.get(), Activity::Drawing);
        assert_eq!((modelview(), projection()), original);
        // The incoming mode was projection, so only it should change here.
        glTranslated(0., 1., 1.);
        assert_eq!(modelview(), original.0);
        assert_ne!(projection(), original.1);
        let pixels = [0x11223344];
        assert_eq!(
            draw_layer(Layer::Image, |_| Raster::new(1, 1, &pixels).unwrap().draw()),
            Some(true)
        );
        assert_eq!(glGetError(), 0);
        std::mem::drop(frame);
        release_gl();
    })
}

#[test]
fn camera_and_lighting_cannot_interrupt_an_open_list() {
    with_bitmap_editor(32, || {
        let frame = Frame::begin().unwrap();
        let camera = Camera {
            projection: Projection::Perspective {
                degrees: 49.,
                near: 2.,
            },
            far: 1600.,
            eye: V3 {
                z: 100.,
                ..Default::default()
            },
            look: V3::default(),
            up: V3 {
                y: 1.,
                ..Default::default()
            },
        };
        assert!(!frame.camera(0, 32, 0, camera));
        assert!(!frame.camera(32, -1, 0, camera));
        assert!(frame.camera(32, 32, 0, camera));
        let mut recording = frame.record(DisplayList::Model).unwrap();
        let name = compiling();
        assert_ne!(name, 0);
        assert!(!frame.camera(32, 32, 0, camera));
        recording.triangles().unwrap().point(V3::default());
        frame.reset_scene();
        frame.solid_polygons();
        frame.interior_lamps(&[]);
        frame.sunlight([1.; 4], [1.; 4], [1.; 4]);
        assert!(!frame.camera(32, 32, 0, camera));
        std::mem::drop(recording);
        assert_eq!(compiling(), 0);
        assert!(frame.play(DisplayList::Model));
        assert!(frame.camera(32, 32, 0, camera));
        assert_eq!(glGetError(), 0);
    });
}

#[test]
fn interrupted_scene_closes_the_active_batch_and_cannot_be_replayed() {
    with_bitmap_editor(32, || {
        let result = std::panic::catch_unwind(|| {
            let frame = Frame::begin().unwrap();
            let mut recording = frame.record(DisplayList::Model).unwrap();
            assert_eq!(compiling(), app().list.get());
            assert!(frame.record(DisplayList::Features).is_none());
            assert!(draw_layer(Layer::Lines, |_| ()).is_none());
            assert!(!frame.play(DisplayList::Model));
            recording.triangles().unwrap().point(V3::default());
            assert_eq!(ACTIVITY.get(), Activity::Vertices);
            panic!("interrupt the model batch");
        });
        assert!(result.is_err());
        assert_eq!(compiling(), 0);
        assert_eq!(glGetError(), 0);
        assert_eq!(ACTIVITY.get(), Activity::Idle);
        let frame = Frame::begin().unwrap();
        assert!(!frame.play(DisplayList::Model));
        let mut recording = frame.record(DisplayList::Model).unwrap();
        for p in [
            V3::default(),
            V3 {
                x: 1.,
                ..Default::default()
            },
            V3 {
                y: 1.,
                ..Default::default()
            },
        ] {
            recording.triangles().unwrap().point(p);
        }
        std::mem::drop(recording);
        assert!(frame.play(DisplayList::Model));
        assert_eq!(glGetError(), 0);
    });
}

#[test]
fn scene_cleanup_uses_context_owned_names_even_when_the_editor_mirror_is_stale() {
    with_bitmap_editor(32, || {
        let frame = Frame::begin().unwrap();
        let model = app().list.get();
        std::mem::drop(frame.record(DisplayList::Model).unwrap());
        let record = frame.record(DisplayList::Features).unwrap();
        record.vertices(Primitive::Lines, |points| {
            points.line(
                V3::default(),
                V3 {
                    x: 1.,
                    ..Default::default()
                },
            )
        });
        std::mem::drop(record);
        let lines = app().feature_list.get();
        assert_ne!(model, lines);
        assert_ne!(glIsList(lines), 0);
        assert_ne!(glIsList(model), 0);
        app().feature_list.set(model);
        frame.reset_scene();
        assert_eq!(glIsList(lines), 0);
        assert_ne!(glIsList(model), 0);
        assert_eq!(app().feature_list.get(), 0);
        assert_eq!(glGetError(), 0);
    });
}

#[test]
fn interrupted_primitive_closes_before_the_layer_and_rejects_nested_access() {
    with_bitmap_editor(32, || {
        let frame = Frame::begin().unwrap();
        let outcome = std::panic::catch_unwind(|| {
            draw_layer(Layer::Scene, |pass| {
                pass.vertices(Primitive::Lines, |points| {
                    assert_eq!(ACTIVITY.get(), Activity::Vertices);
                    assert!(!pass.vertices(Primitive::Quads, |_| panic!("nested vertices")));
                    assert!(draw_layer(Layer::Lines, |_| ()).is_none());
                    let mut data = [0x12345678];
                    assert!(!read_color(0, 0, 1, 1, &mut data));
                    assert_eq!(data, [0x12345678]);
                    release_gl();
                    points.line(
                        V3::default(),
                        V3 {
                            x: 1.,
                            ..Default::default()
                        },
                    );
                    panic!("interrupt one primitive");
                });
            });
        });
        assert!(outcome.is_err());
        assert_eq!(ACTIVITY.get(), Activity::Drawing);
        assert_eq!(glGetError(), 0);
        assert_eq!(
            draw_layer(Layer::Lines, |pass| pass.vertices(Primitive::Lines, |_| {})),
            Some(true)
        );
        assert_eq!(glGetError(), 0);
        std::mem::drop(frame);
        release_gl();
    })
}

#[test]
fn a_full_projection_stack_cannot_pop_the_callers_matrix() {
    with_bitmap_editor(12, || {
        glMatrixMode(5889);
        let mut pushed = 0;
        while Stack::Projection.space() {
            glPushMatrix();
            pushed += 1;
            assert!(pushed < 65536);
        }
        glTranslated(4., 1., 7.);
        let before = projection();
        assert_eq!(draw_layer(Layer::Label, |_| true), None);
        assert_eq!(
            draw_layer(
                Layer::Map {
                    width: 0,
                    height: 10
                },
                |_| true
            ),
            None
        );
        assert_eq!(projection(), before);
        assert!(!Stack::Projection.space());
        assert_eq!(ACTIVITY.get(), Activity::Idle);
        for _ in 0..pushed {
            glPopMatrix()
        }
        assert_eq!(glGetError(), 0);
        release_gl();
    })
}

#[test]
fn only_successful_uploads_transfer_texture_ownership_to_the_scene() {
    with_bitmap_editor(32, || {
        {
            let frame = Frame::begin().unwrap();
            let mut data = [0xff123456; 4];
            {
                let access = Access::begin(Activity::Transfer).unwrap();
                let pending = FrameTexture::allocate(&access).unwrap();
                pending.bind();
                let name = pending.name;
                assert_ne!(glIsTexture(name), 0);
                assert!(upload_bgra(TextureUpload::New, 2, 2, &mut data).is_none());
                std::mem::drop(pending);
                assert_eq!(glIsTexture(name), 0);
                assert_eq!(app().texture_count.get(), 0);
            }
            assert!(upload_bgra(TextureUpload::Reserved(999), 2, 2, &mut data).is_none());
            assert_eq!(data, [0xff123456; 4]);
            let name = upload_bgra(TextureUpload::New, 2, 2, &mut data).unwrap();
            assert_eq!(data, [0xff563412; 4]);
            assert_ne!(glIsTexture(name), 0);
            assert_eq!(app().texture_count.get(), 1);
            assert_eq!(
                upload_bgra(TextureUpload::Reserved(name), 2, 2, &mut data),
                Some(name)
            );
            assert_eq!(app().texture_count.get(), 1);
            frame.reset_scene();
            assert_eq!(glIsTexture(name), 0);
            assert_eq!(app().texture_count.get(), 0);
            assert!(upload_bgra(TextureUpload::Reserved(name), 2, 2, &mut data).is_none());
        }
        release_gl();
    });
}

#[test]
fn invalid_transfers_do_not_touch_memory_or_need_a_context() {
    assert_eq!(pixel_count(11, 3), Some(33));
    for (w, h) in [(-1, 4), (0, 1), (2, -3), (i32::MAX, i32::MAX)] {
        assert_eq!(pixel_count(w, h), None);
    }
    let mut dest = [0xfeedcafe; 3];
    assert!(!read_color(0, 0, 2, 2, &mut dest));
    assert!(!read_color(0, 0, 3, 1, &mut dest));
    assert!(!read_depth(0, 0, 3, 1, &mut [0.0; 2]));
    assert!(Raster::new(2, 1, &dest).is_none());
    assert!(upload_bgra(TextureUpload::New, 2, 2, &mut dest).is_none());
    assert_eq!(dest, [0xfeedcafe; 3]);
}

#[test]
fn desktop_gl_version_parsing_keeps_the_driver_suffix_out() {
    assert_eq!(parse_version(b"1.1.0"), Some((1, 1)));
    assert_eq!(parse_version(b"4.6 Vendor"), Some((4, 6)));
    assert_eq!(parse_version(b"4"), None);
    assert_eq!(parse_version(b""), None);
}

pub(crate) fn mirrors() -> Option<Rc<crate::effects::MirrorBook>> {
    active()?.scene.borrow().mirrors.clone()
}

pub(crate) fn clear_mirrors() {
    if let Some(context) = active() {
        app().mirrors.set(null_mut());
        context.scene.borrow_mut().mirrors = None;
    }
}

pub(crate) fn add_mirror(normal: V3, k: f64, area: f64, face: [V3; 3]) {
    let Some(context) = active() else { return };
    let mut scene = context.scene.borrow_mut();
    let mirrors = scene.mirrors.get_or_insert_with(Rc::default);
    Rc::make_mut(mirrors).add(normal, k, area, face);
    // Non-owning ABI mirror. Rendering holds its own immutable snapshot.
    app().mirrors.set(Rc::as_ptr(mirrors).cast_mut().cast());
}

#[test]
fn frame_and_transfer_reentry_is_rejected_and_unwind_restores_access() {
    with_test_editor(|| {
        assert!(!editor_busy());
        let result = std::panic::catch_unwind(|| {
            let _drawing = Access::begin(Activity::Drawing).unwrap();
            assert!(editor_busy());
            assert!(Access::begin(Activity::Drawing).is_none());
            assert!(Access::begin(Activity::Switching).is_none());
            {
                let _transfer = Access::begin(Activity::Transfer).unwrap();
                assert!(Access::begin(Activity::Transfer).is_none());
                assert!(Access::begin(Activity::Drawing).is_none());
                assert!(Access::begin(Activity::Switching).is_none());
            }
            assert_eq!(ACTIVITY.get(), Activity::Drawing);
            panic!("end the frame");
        });
        assert!(result.is_err());
        assert_eq!(ACTIVITY.get(), Activity::Idle);
        assert!(!editor_busy());
        assert!(Access::begin(Activity::Switching).is_some());
    });
}

#[test]
fn bitmap_context_stays_current_through_nested_release_and_failed_camera() {
    with_bitmap_editor(32, || {
        let screen = Binding::capture();
        assert!(!screen.rc.is_null());
        let texture = new_texture();
        assert_ne!(texture, 0);
        {
            // SAFETY: this test owns the editor and its isolated context.
            let saved = unsafe { EditorSnapshot::save() };
            assert!(CameraTarget::new(&saved, i32::MAX, 1).is_none());
            assert!(CameraTarget::new(&saved, 1, -2).is_none());
            let frame = Frame::begin().unwrap();
            assert!(Frame::begin().is_none());
            assert!(CameraTarget::new(&saved, 8, 8).is_none());
            release_texture_names();
            release_gl();
            assert_eq!(app().texture_count.get(), 1);
            assert!(frame.context.is_current());
        }
        let session = SessionContext::acquire().unwrap();
        assert!(SessionContext::acquire().is_none());
        release_gl();
        assert!(session.bind());
        assert_eq!(session.handles(), (screen.dc, screen.rc));
        for fail in [true, false] {
            // SAFETY: this test replaces only the temporarily suspended
            // scene. Restore the native mirrors before reusing the screen.
            let saved = unsafe { EditorSnapshot::save() };
            let target = CameraTarget::new(&saved, 8, 8).unwrap();
            assert!(CameraTarget::new(&saved, 8, 8).is_none());
            let bitmap = target.render(|frame| {
                assert!(!session.bind());
                assert_ne!(wglGetCurrentContext(), screen.rc);
                assert!(Frame::begin().is_none());
                assert!(SessionContext::acquire().is_none());
                release_gl();
                assert!(frame.context.is_current());
                app().image_failed.set(fail);
            });
            assert_eq!(bitmap.is_none(), fail);
            std::mem::drop(saved);
            assert_eq!(wglGetCurrentContext(), screen.rc);
            assert_eq!(wglGetCurrentDC(), screen.dc);
            assert_eq!(app().texture_count.get(), 1);
            assert!(session.bind());
        }
        std::mem::drop(session);
        release_texture_names();
        assert_eq!(app().texture_count.get(), 0);
        release_gl();
        assert!(active().is_none());
        assert!(wglGetCurrentContext().is_null());
        assert!(!editor_busy());
    });
}

#[test]
fn scene_styles_do_not_change_during_a_primitive() {
    with_bitmap_editor(32, || {
        let frame = Frame::begin().unwrap();
        let recording = frame.record(DisplayList::Model).unwrap();
        assert!(recording.between_batches());
        recording.surface(Surface::new(None, false, false));
        recording
            .vertices(Primitive::Lines, |v| {
                assert!(!recording.between_batches());
                recording.ghost_edges();
                recording.resume_solids();
                recording.xray(Xray::Border);
                recording.glass();
                recording.surface(Surface::new(None, true, true));
                frame.unbind_texture();
                v.rgba([12, 34, 56, 90]);
                v.line(
                    V3::default(),
                    V3 {
                        x: 3.,
                        ..Default::default()
                    },
                );
            })
            .unwrap();
        assert!(recording.between_batches());
        std::mem::drop(recording);
        assert!(frame.play(DisplayList::Model));
        assert_eq!(glGetError(), 0);
    });
}

#[test]
fn material_state_copies_emission_and_respects_depth_and_blending() {
    let mut map = MaterialMap {
        rough: 0.5,
        metal: 1.,
        glow: 0.5,
        light: 0xff00ff,
        opacity: 0.8,
        ..Default::default()
    };
    let solid = Surface::new(Some(&map), true, false);
    assert_eq!(solid.emission, [0.5, 0., 0.5, 1.]);
    assert_eq!(solid.specular, [0.5, 0.5, 0.5, 1.]);
    assert_eq!(solid.shine, 61.);
    assert!(solid.write_depth && !solid.blend);
    let glass = Surface::new(Some(&map), true, true);
    assert!(!glass.write_depth && glass.blend);
    assert!(Surface::new(Some(&map), false, false).blend);
    map.opacity = 1.;
    assert!(!Surface::new(Some(&map), false, false).blend);
    map.texture = 9;
    let textured = Surface::new(Some(&map), false, false);
    assert!(textured.write_depth && textured.blend);
    assert_eq!(solid.texture, 0);
    assert_eq!(textured.texture, 9);
}

#[test]
fn layer_state_and_frame_output_are_only_available_between_primitives() {
    with_bitmap_editor(32, || {
        let frame = Frame::begin().unwrap();
        assert!(frame.flush());
        let mut pixels = [0x11223344; 32];
        draw_layer(Layer::Lines, |lines| {
            assert!(lines.active());
            assert!(!lines.scene());
            lines.controller_ray(true);
            lines.vertices(Primitive::Lines, |v| {
                assert!(!lines.active());
                assert!(!frame.flush());
                assert!(!read_output(0, 32, 1, &mut pixels));
                lines.lamp_markers();
                v.line(
                    V3::default(),
                    V3 {
                        y: 10.,
                        ..Default::default()
                    },
                );
            });
            assert!(lines.active());
        })
        .unwrap();
        assert_eq!(pixels, [0x11223344; 32]);
        draw_layer(Layer::Scene, |scene| {
            assert!(scene.scene());
            scene.placement(0x123456, true);
            scene.place_marker();
            scene.wall_highlight(0xabcdef);
        })
        .unwrap();
        assert!(!read_output(0, 32, 2, &mut pixels));
        assert!(read_output(0, 32, 1, &mut pixels));
    });
}

#[test]
fn overlay_images_require_exact_dimensions_and_the_right_pass() {
    let pixels = [0xff00ffff; 4];
    assert!(Raster::new(2, 1, &pixels).is_none());
    assert!(Raster::new(2, 3, &pixels).is_none());
    assert!(Raster::new(0, 1, &[]).is_none());
    let image = Raster::new(2, 2, &pixels).unwrap();
    with_bitmap_editor(32, || {
        assert!(image.show(1., -1.));
        draw_layer(Layer::Label, |pass| {
            assert!(pass.label(v(0., 0.), image));
            assert!(!image.show(1., 1.));
            assert!(!pass.map_image(image, 0, V::default(), 1., 0.));
        })
        .unwrap();
        draw_layer(
            Layer::Map {
                width: 32,
                height: 32,
            },
            |pass| {
                pass.map_base();
                assert!(!pass.label(v(0., 0.), image));
                assert!(!pass.map_image(image, i32::MIN, V::default(), 1., 0.));
                assert!(pass.map_image(image, 2, V::default(), 1., 0.));
                pass.map_arrow();
                pass.crosshair(1.);
            },
        )
        .unwrap();
        assert_eq!(glGetError(), 0);
    });
}

#[test]
fn card_projection_cannot_replace_the_scene_during_drawing() {
    with_bitmap_editor(32, || {
        let _frame = Frame::begin().unwrap();
        let card = RoomCard {
            floor: 4,
            texture: new_texture(),
            ..Default::default()
        };
        set_cards(PlanRef::empty(), vec![card]);
        draw_layer(Layer::Scene, |pass| {
            pass.room_cards(
                Some(4),
                |_, _| {
                    set_cards(PlanRef::empty(), Vec::new());
                    assert_eq!(card_count(), 1);
                    [V3 {
                        x: 10.,
                        y: 20.,
                        z: 0.4,
                    }; 4]
                },
                Some,
            );
        })
        .unwrap();
        let context = current().unwrap();
        let drawn = context.scene.borrow().cards[0];
        assert!(drawn.through);
        assert_eq!(drawn.depth, 0.4);
        assert_eq!(drawn.texture, card.texture);
        assert_eq!(glGetError(), 0);
    });
}

#[test]
fn mirror_sizes_follow_the_viewport_and_respect_the_texture_limit() {
    let mut transform = Transform {
        model: [0.; 16],
        projection: [0.; 16],
        viewport: [0, 0, 1600, 900],
    };
    let view = MirrorView::new(transform, 4096).unwrap();
    assert_eq!((view.width, view.height, view.size), (1024, 576, 1024));
    let view = MirrorView::new(transform, 256).unwrap();
    assert_eq!((view.width, view.height, view.size), (256, 144, 256));
    assert!(MirrorView::new(transform, 0).is_none());
    transform.viewport = [0, 0, 1, 65536];
    let view = MirrorView::new(transform, 1024).unwrap();
    assert_eq!((view.width, view.height), (1, 1024));
    transform.viewport[3] = 0;
    assert!(MirrorView::new(transform, 256).is_none());
}

#[test]
fn interrupted_reflections_release_the_temporary_texture_and_restore_the_view() {
    with_bitmap_editor(32, || {
        let frame = Frame::begin().unwrap();
        let before = Transform::capture().unwrap();
        let model = frame.record(DisplayList::Model).unwrap();
        std::mem::drop(model);
        let name = Cell::new(0u32);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            frame.reflections(
                0..1,
                |_| {
                    let mut bound = 0;
                    // SAFETY: GL_TEXTURE_BINDING_2D writes one GLint.
                    unsafe {
                        glGetIntegerv(0x8069, &mut bound);
                    }
                    name.set(bound as u32);
                    ([0., 1., 0., 0.], before.model)
                },
                |_, _, vertices| {
                    assert!(Transform::capture().is_none());
                    vertices.point(V3::default());
                    panic!("interrupted reflection");
                },
            );
        }));
        assert!(result.is_err());
        assert_ne!(name.get(), 0);
        assert_eq!(glIsTexture(name.get()), 0);
        assert_eq!(app().texture_count.get(), 0);
        let after = Transform::capture().unwrap();
        assert_eq!(after.viewport, before.viewport);
        assert_eq!(after.model, before.model);
        assert_eq!(after.projection, before.projection);
        assert!(frame.play(DisplayList::Model));
        assert_eq!(glGetError(), 0);
    });
}
