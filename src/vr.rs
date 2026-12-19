use crate::gl::{self, fixed::*};
use crate::*;
use std::ffi::CStr;
use std::mem::transmute;
use std::rc::Rc;
fn turn(p: V3, yaw: f64) -> V3 {
    let c: f64 = cos(yaw);
    let s: f64 = sin(yaw);
    return V3 {
        x: c * p.x + s * p.z,
        y: p.y,
        z: (-s) * p.x + c * p.z,
    };
}

fn rotated_axis(axis: V3, [x, y, z, w]: [f32; 4]) -> V3 {
    let u = V3 {
        x: x.into(),
        y: y.into(),
        z: z.into(),
    };
    let t = times(normal3(u, axis), 2.0);
    plus(axis, plus(times(t, w.into()), normal3(u, t)))
}

const INCHES_PER_METRE: f64 = 1000.0 / 25.4;

fn view_from_pose(origin: HeadOrigin, metres: V3, rotation: [f32; 4]) -> HeadView {
    let axis = |y, z| {
        normalized(turn(
            rotated_axis(V3 { x: 0.0, y, z }, rotation),
            origin.yaw,
        ))
    };
    HeadView {
        eye: plus(
            origin.base,
            turn(times(metres, INCHES_PER_METRE), origin.yaw),
        ),
        forward: axis(0.0, -1.0),
        up: axis(1.0, 0.0),
        ..HeadView::default()
    }
}

/// # Safety
/// A non-null rotation must point to four readable quaternion components.
#[no_mangle]
pub unsafe extern "C" fn head_pose(origin: HeadOrigin, metres: V3, rotation: *mut f32) -> HeadView {
    // SAFETY: the caller supplies the four OpenXR quaternion components.
    let rotation = if rotation.is_null() {
        [0., 0., 0., 1.]
    } else {
        unsafe { rotation.cast::<[f32; 4]>().read() }
    };
    view_from_pose(origin, metres, rotation)
}

fn translated_base(yaw: f64, mut metres: V3, floor: V3) -> V3 {
    metres.y = 0.0;
    plus(floor, turn(times(metres, -INCHES_PER_METRE), yaw))
}

fn turn_origin(origin: &mut HeadOrigin, mut metres: V3, angle: f64) {
    metres.y = 0.;
    let floor = plus(
        origin.base,
        turn(times(metres, INCHES_PER_METRE), origin.yaw),
    );
    origin.yaw = remainder(origin.yaw + angle, std::f64::consts::TAU);
    origin.base = translated_base(origin.yaw, metres, floor);
}

/// # Safety
/// A non-null origin must be exclusively writable for the call.
#[no_mangle]
pub unsafe extern "C" fn head_teleport(origin: *mut HeadOrigin, metres: V3, floor: V3) {
    if let Some(origin) = unsafe { origin.as_mut() } {
        origin.base = translated_base(origin.yaw, metres, floor);
    }
}

/// # Safety
/// A non-null origin must be exclusively writable for the call.
#[no_mangle]
pub unsafe extern "C" fn head_turn(origin: *mut HeadOrigin, metres: V3, angle: f64) {
    if let Some(origin) = unsafe { origin.as_mut() } {
        turn_origin(origin, metres, angle);
    }
}

fn location(p: XrVector3f) -> V3 {
    return V3 {
        x: p.x as f64,
        y: p.y as f64,
        z: p.z as f64,
    };
}

const FB: i32 = 36160;
const RB: i32 = 36161;
const COLOR0: i32 = 36064;
const DEPTH: i32 = 36096;
const COMPLETE: i32 = 36053;
const DEPTH24: i32 = 33190;
const SRGB8_ALPHA8: i32 = 35907;
type GetProc = unsafe extern "C" fn(*mut c_void, *mut i8, *mut *mut c_void) -> i32;
type Resolve = unsafe extern "C" fn(*mut i8) -> *mut c_void;
type CreateInstance = unsafe extern "C" fn(*mut XrInstanceCreateInfo, *mut *mut c_void) -> i32;
type DestroyInstance = unsafe extern "C" fn(*mut c_void) -> i32;

// All procedures in one table come from the same live runtime or GL
// context. Resolve the complete table before publishing any entries.
#[derive(Clone, Copy)]
struct Graphics {
    GenFramebuffers: unsafe extern "C" fn(i32, *mut u32),
    BindFramebuffer: unsafe extern "C" fn(u32, u32),
    DeleteFramebuffers: unsafe extern "C" fn(i32, *mut u32),
    FramebufferTexture2D: unsafe extern "C" fn(u32, u32, u32, u32, i32),
    GenRenderbuffers: unsafe extern "C" fn(i32, *mut u32),
    BindRenderbuffer: unsafe extern "C" fn(u32, u32),
    DeleteRenderbuffers: unsafe extern "C" fn(i32, *mut u32),
    RenderbufferStorage: unsafe extern "C" fn(u32, u32, i32, i32),
    FramebufferRenderbuffer: unsafe extern "C" fn(u32, u32, u32, u32),
    CheckFramebufferStatus: unsafe extern "C" fn(u32) -> u32,
}

impl Graphics {
    /// # Safety
    /// Each non-null address must implement the named procedure with the
    /// corresponding ABI above. Keep its module and context alive through
    /// the last use of this table.
    unsafe fn load(mut resolve: impl FnMut(&CStr) -> Option<*mut c_void>) -> Option<Self> {
        let mut address = |name: &CStr| resolve(name).filter(|p| !p.is_null());
        // SAFETY: fixed API symbols map directly to the typed fields.
        unsafe {
            Some(Self {
                GenFramebuffers: transmute::<*mut c_void, _>(address(c"glGenFramebuffers")?),
                BindFramebuffer: transmute::<*mut c_void, _>(address(c"glBindFramebuffer")?),
                DeleteFramebuffers: transmute::<*mut c_void, _>(address(c"glDeleteFramebuffers")?),
                FramebufferTexture2D: transmute::<*mut c_void, _>(address(
                    c"glFramebufferTexture2D",
                )?),
                GenRenderbuffers: transmute::<*mut c_void, _>(address(c"glGenRenderbuffers")?),
                BindRenderbuffer: transmute::<*mut c_void, _>(address(c"glBindRenderbuffer")?),
                DeleteRenderbuffers: transmute::<*mut c_void, _>(address(
                    c"glDeleteRenderbuffers",
                )?),
                RenderbufferStorage: transmute::<*mut c_void, _>(address(
                    c"glRenderbufferStorage",
                )?),
                FramebufferRenderbuffer: transmute::<*mut c_void, _>(address(
                    c"glFramebufferRenderbuffer",
                )?),
                CheckFramebufferStatus: transmute::<*mut c_void, _>(address(
                    c"glCheckFramebufferStatus",
                )?),
            })
        }
    }
}

#[derive(Clone, Copy)]
struct Runtime {
    GetSystem: unsafe extern "C" fn(*mut c_void, *mut XrSystemGetInfo, *mut u64) -> i32,
    GetOpenGLGraphicsRequirementsKHR:
        unsafe extern "C" fn(*mut c_void, u64, *mut XrGraphicsRequirementsOpenGLKHR) -> i32,
    CreateSession:
        unsafe extern "C" fn(*mut c_void, *mut XrSessionCreateInfo, *mut *mut c_void) -> i32,
    DestroySession: unsafe extern "C" fn(*mut c_void) -> i32,
    CreateReferenceSpace:
        unsafe extern "C" fn(*mut c_void, *mut XrReferenceSpaceCreateInfo, *mut *mut c_void) -> i32,
    EnumerateViewConfigurationViews: unsafe extern "C" fn(
        *mut c_void,
        u64,
        i32,
        u32,
        *mut u32,
        *mut XrViewConfigurationView,
    ) -> i32,
    EnumerateSwapchainFormats: unsafe extern "C" fn(*mut c_void, u32, *mut u32, *mut i64) -> i32,
    CreateSwapchain:
        unsafe extern "C" fn(*mut c_void, *mut XrSwapchainCreateInfo, *mut *mut c_void) -> i32,
    EnumerateSwapchainImages:
        unsafe extern "C" fn(*mut c_void, u32, *mut u32, *mut XrSwapchainImageBaseHeader) -> i32,
    AcquireSwapchainImage:
        unsafe extern "C" fn(*mut c_void, *mut XrSwapchainImageAcquireInfo, *mut u32) -> i32,
    WaitSwapchainImage: unsafe extern "C" fn(*mut c_void, *mut XrSwapchainImageWaitInfo) -> i32,
    ReleaseSwapchainImage:
        unsafe extern "C" fn(*mut c_void, *mut XrSwapchainImageReleaseInfo) -> i32,
    BeginSession: unsafe extern "C" fn(*mut c_void, *mut XrSessionBeginInfo) -> i32,
    EndSession: unsafe extern "C" fn(*mut c_void) -> i32,
    RequestExitSession: unsafe extern "C" fn(*mut c_void) -> i32,
    WaitFrame: unsafe extern "C" fn(*mut c_void, *mut XrFrameWaitInfo, *mut XrFrameState) -> i32,
    BeginFrame: unsafe extern "C" fn(*mut c_void, *mut XrFrameBeginInfo) -> i32,
    EndFrame: unsafe extern "C" fn(*mut c_void, *mut XrFrameEndInfo) -> i32,
    LocateViews: unsafe extern "C" fn(
        *mut c_void,
        *mut XrViewLocateInfo,
        *mut XrViewState,
        u32,
        *mut u32,
        *mut XrView,
    ) -> i32,
    PollEvent: unsafe extern "C" fn(*mut c_void, *mut XrEventDataBuffer) -> i32,
    StringToPath: unsafe extern "C" fn(*mut c_void, *mut i8, *mut u64) -> i32,
    CreateActionSet:
        unsafe extern "C" fn(*mut c_void, *mut XrActionSetCreateInfo, *mut *mut c_void) -> i32,
    CreateAction:
        unsafe extern "C" fn(*mut c_void, *mut XrActionCreateInfo, *mut *mut c_void) -> i32,
    SuggestInteractionProfileBindings:
        unsafe extern "C" fn(*mut c_void, *mut XrInteractionProfileSuggestedBinding) -> i32,
    CreateActionSpace:
        unsafe extern "C" fn(*mut c_void, *mut XrActionSpaceCreateInfo, *mut *mut c_void) -> i32,
    AttachSessionActionSets:
        unsafe extern "C" fn(*mut c_void, *mut XrSessionActionSetsAttachInfo) -> i32,
    SyncActions: unsafe extern "C" fn(*mut c_void, *mut XrActionsSyncInfo) -> i32,
    GetActionStateBoolean: unsafe extern "C" fn(
        *mut c_void,
        *mut XrActionStateGetInfo,
        *mut XrActionStateBoolean,
    ) -> i32,
    GetActionStatePose:
        unsafe extern "C" fn(*mut c_void, *mut XrActionStateGetInfo, *mut XrActionStatePose) -> i32,
    LocateSpace: unsafe extern "C" fn(*mut c_void, *mut c_void, i64, *mut XrSpaceLocation) -> i32,
}

impl Runtime {
    /// # Safety
    /// Each non-null address must implement the named procedure with the
    /// corresponding ABI above. Keep its module and context alive through
    /// the last use of this table.
    unsafe fn load(mut resolve: impl FnMut(&CStr) -> Option<*mut c_void>) -> Option<Self> {
        let mut address = |name: &CStr| resolve(name).filter(|p| !p.is_null());
        // SAFETY: fixed API symbols map directly to the typed fields.
        unsafe {
            Some(Self {
                GetSystem: transmute::<*mut c_void, _>(address(c"xrGetSystem")?),
                GetOpenGLGraphicsRequirementsKHR: transmute::<*mut c_void, _>(address(
                    c"xrGetOpenGLGraphicsRequirementsKHR",
                )?),
                CreateSession: transmute::<*mut c_void, _>(address(c"xrCreateSession")?),
                DestroySession: transmute::<*mut c_void, _>(address(c"xrDestroySession")?),
                CreateReferenceSpace: transmute::<*mut c_void, _>(address(
                    c"xrCreateReferenceSpace",
                )?),
                EnumerateViewConfigurationViews: transmute::<*mut c_void, _>(address(
                    c"xrEnumerateViewConfigurationViews",
                )?),
                EnumerateSwapchainFormats: transmute::<*mut c_void, _>(address(
                    c"xrEnumerateSwapchainFormats",
                )?),
                CreateSwapchain: transmute::<*mut c_void, _>(address(c"xrCreateSwapchain")?),
                EnumerateSwapchainImages: transmute::<*mut c_void, _>(address(
                    c"xrEnumerateSwapchainImages",
                )?),
                AcquireSwapchainImage: transmute::<*mut c_void, _>(address(
                    c"xrAcquireSwapchainImage",
                )?),
                WaitSwapchainImage: transmute::<*mut c_void, _>(address(c"xrWaitSwapchainImage")?),
                ReleaseSwapchainImage: transmute::<*mut c_void, _>(address(
                    c"xrReleaseSwapchainImage",
                )?),
                BeginSession: transmute::<*mut c_void, _>(address(c"xrBeginSession")?),
                EndSession: transmute::<*mut c_void, _>(address(c"xrEndSession")?),
                RequestExitSession: transmute::<*mut c_void, _>(address(c"xrRequestExitSession")?),
                WaitFrame: transmute::<*mut c_void, _>(address(c"xrWaitFrame")?),
                BeginFrame: transmute::<*mut c_void, _>(address(c"xrBeginFrame")?),
                EndFrame: transmute::<*mut c_void, _>(address(c"xrEndFrame")?),
                LocateViews: transmute::<*mut c_void, _>(address(c"xrLocateViews")?),
                PollEvent: transmute::<*mut c_void, _>(address(c"xrPollEvent")?),
                StringToPath: transmute::<*mut c_void, _>(address(c"xrStringToPath")?),
                CreateActionSet: transmute::<*mut c_void, _>(address(c"xrCreateActionSet")?),
                CreateAction: transmute::<*mut c_void, _>(address(c"xrCreateAction")?),
                SuggestInteractionProfileBindings: transmute::<*mut c_void, _>(address(
                    c"xrSuggestInteractionProfileBindings",
                )?),
                CreateActionSpace: transmute::<*mut c_void, _>(address(c"xrCreateActionSpace")?),
                AttachSessionActionSets: transmute::<*mut c_void, _>(address(
                    c"xrAttachSessionActionSets",
                )?),
                SyncActions: transmute::<*mut c_void, _>(address(c"xrSyncActions")?),
                GetActionStateBoolean: transmute::<*mut c_void, _>(address(
                    c"xrGetActionStateBoolean",
                )?),
                GetActionStatePose: transmute::<*mut c_void, _>(address(c"xrGetActionStatePose")?),
                LocateSpace: transmute::<*mut c_void, _>(address(c"xrLocateSpace")?),
            })
        }
    }
}

/// Swapchains are children of the OpenXR session. A pair of eyes is
/// published only after both image lists and GL targets are ready.
struct Eye {
    chain: std::ptr::NonNull<c_void>,
    images: Box<[u32]>,
    target: EyeTarget,
    width: i32,
    height: i32,
}

/// These names belong to one WGL context. The session and this owner
/// keep the same context pinned even across nested driver callbacks.
struct EyeTarget {
    context: Rc<gl::SessionContext>,
    gl: Graphics,
    buffer: u32,
    depth: u32,
}

impl EyeTarget {
    /// # Safety
    /// The entry points must belong to the given context and remain
    /// loaded until its targets are dropped. This owner is thread bound.
    unsafe fn create(
        context: Rc<gl::SessionContext>,
        gl: Graphics,
        width: i32,
        height: i32,
    ) -> Option<Self> {
        let mut target = Self {
            context,
            gl,
            buffer: 0,
            depth: 0,
        };
        // End the frame before the target on failure. Its destructor can
        // then reacquire the context to clean up even a single GL name.
        let _frame = target.context.frame()?;
        unsafe {
            (gl.GenFramebuffers)(1, &raw mut target.buffer);
            (gl.GenRenderbuffers)(1, &raw mut target.depth);
        }
        if target.buffer == 0 || target.depth == 0 {
            return None;
        }
        // SAFETY: the frame excludes other paint operations. Both names
        // came from the matching driver and dimensions are bounded.
        unsafe {
            (gl.BindRenderbuffer)(RB as u32, target.depth);
            (gl.RenderbufferStorage)(RB as u32, DEPTH24 as u32, width, height);
            (gl.BindRenderbuffer)(RB as u32, 0);
            (gl.BindFramebuffer)(FB as u32, target.buffer);
            (gl.FramebufferRenderbuffer)(FB as u32, DEPTH as u32, RB as u32, target.depth);
            (gl.BindFramebuffer)(FB as u32, 0);
        }
        Some(target)
    }
}

impl Drop for EyeTarget {
    fn drop(&mut self) {
        // If the driver no longer accepts this context, its destructor
        // will release its private GL names. Never use a different one.
        let Some(_frame) = self.context.frame() else {
            return;
        };
        // SAFETY: the target cannot be dropped while a framebuffer
        // binding borrows it. Each nonzero name is owned exactly once.
        unsafe {
            if self.buffer != 0 {
                (self.gl.DeleteFramebuffers)(1, &raw mut self.buffer);
            }
            if self.depth != 0 {
                (self.gl.DeleteRenderbuffers)(1, &raw mut self.depth);
            }
        }
    }
}

/// Only a successful, non-timeout wait permits an image release.
/// The runtime keeps an unready image until its session is destroyed.
struct WaitedImage<'a> {
    eye: &'a Eye,
    runtime: &'a Runtime,
    index: u32,
    pending: bool,
}

impl<'a> WaitedImage<'a> {
    /// # Safety
    /// The leased viewer has begun a frame. The runtime and swapchain
    /// must belong to its live session for the entire borrow.
    unsafe fn acquire(runtime: &'a Runtime, eye: &'a Eye) -> Option<Self> {
        let mut acquire = XrSwapchainImageAcquireInfo {
            type_: XR_TYPE_SWAPCHAIN_IMAGE_ACQUIRE_INFO,
            ..Default::default()
        };
        let mut index = 0;
        let acquired = unsafe {
            (runtime.AcquireSwapchainImage)(eye.chain.as_ptr(), &raw mut acquire, &raw mut index)
        };
        if acquired < 0 {
            return None;
        }
        let mut wait = XrSwapchainImageWaitInfo {
            type_: XR_TYPE_SWAPCHAIN_IMAGE_WAIT_INFO,
            timeout: i64::MAX,
            next: null_mut(),
        };
        let status = unsafe { (runtime.WaitSwapchainImage)(eye.chain.as_ptr(), &raw mut wait) };
        const XR_TIMEOUT_EXPIRED: i32 = 1;
        if status < 0 || status == XR_TIMEOUT_EXPIRED {
            return None;
        }
        let image = Self {
            eye,
            runtime,
            index,
            pending: true,
        };
        // Session loss pending also completes a wait. Return the image
        // before ending the session, even if no rendering can take place.
        if status != 0 || acquired != 0 {
            return None;
        }
        Some(image)
    }

    fn release(&mut self) -> bool {
        if !std::mem::take(&mut self.pending) {
            return false;
        }
        let mut info = XrSwapchainImageReleaseInfo {
            type_: XR_TYPE_SWAPCHAIN_IMAGE_RELEASE_INFO,
            ..Default::default()
        };
        // SAFETY: the wait succeeded, the eye still belongs to the leased
        // viewer and no attachment can coexist with this mutable borrow.
        unsafe { (self.runtime.ReleaseSwapchainImage)(self.eye.chain.as_ptr(), &raw mut info) >= 0 }
    }

    fn bind(&self) -> Option<BoundEye<'_>> {
        if !self.pending {
            return None;
        }
        let &texture = self.eye.images.get(self.index as usize)?;
        if texture == 0 {
            return None;
        }
        let target = &self.eye.target;
        let frame = target.context.frame()?;
        let gl = target.gl;
        // SAFETY: a live frame pins the owning context. The checked
        // texture belongs to the waited image until BoundEye is dropped.
        unsafe {
            (gl.BindFramebuffer)(FB as u32, target.buffer);
            (gl.FramebufferTexture2D)(FB as u32, COLOR0 as u32, 3553, texture, 0);
        }
        let binding = BoundEye { frame, image: self };
        // SAFETY: the attachment is still current and pins its context.
        if unsafe { (gl.CheckFramebufferStatus)(FB as u32) } != COMPLETE as u32 {
            return None;
        }
        Some(binding)
    }
}

impl Drop for WaitedImage<'_> {
    fn drop(&mut self) {
        if self.pending {
            self.release();
        }
    }
}

struct BoundEye<'a> {
    frame: gl::Frame,
    image: &'a WaitedImage<'a>,
}

impl Drop for BoundEye<'_> {
    fn drop(&mut self) {
        let gl = self.image.eye.target.gl;
        // SAFETY: the frame excludes a context change through the final
        // detach. The image cannot be released before these calls finish.
        unsafe {
            (gl.FramebufferTexture2D)(FB as u32, COLOR0 as u32, 3553, 0, 0);
            (gl.BindFramebuffer)(FB as u32, 0);
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Hand {
    pub path: u64,
    pub space: *mut c_void,
    pub turning: bool,
    pub selecting: bool,
    pub valid: bool,
    pub ray: V3,
    pub target: V3,
}
#[derive(Default)]
struct Viewer {
    module: Option<RuntimeLibrary>,
    get: Option<GetProc>,
    destroy: Option<DestroyInstance>,
    xr: Option<Runtime>,
    pub instance: *mut c_void,
    pub system: u64,
    pub session: *mut c_void,
    pub world: *mut c_void,
    pub actions: *mut c_void,
    pub aim: *mut c_void,
    pub select: *mut c_void,
    pub squeeze: *mut c_void,
    gl: Option<Graphics>,
    context: Option<Rc<gl::SessionContext>>,
    eyes: Option<[Eye; 2]>,
    pub hands: [Hand; 2],
    pub origin: HeadOrigin,
    pub lift: f64,
    pub running: i32,
    pub focused: bool,
    pub input: bool,
}
impl Viewer {
    fn runtime(&self) -> Runtime {
        self.xr
            .expect("OpenXR functions loaded before session setup")
    }
    fn graphics(&self) -> Graphics {
        self.gl.expect("OpenGL functions loaded before eye setup")
    }
}

// A driver or Windows can call back into the desktop while an eye is
// being submitted. Move the viewer out for the entire operation. A nested
// tick cannot submit a second frame, and a nested stop cannot unload the
// module until the outermost call has returned.
use std::cell::Cell;
thread_local! {
    static VIEWER: Cell<Option<Viewer>> = Cell::new(Some(Viewer::default()));
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static STOP_PENDING: Cell<bool> = const { Cell::new(false) };
}

struct ViewerLease(Viewer, EditorGuard);

impl ViewerLease {
    fn take() -> Option<Self> {
        VIEWER
            .take()
            .map(|viewer| Self(viewer, EditorGuard::enter()))
    }
}

impl Drop for ViewerLease {
    fn drop(&mut self) {
        if STOP_PENDING.replace(false) {
            // SAFETY: only a live lease can own a loaded table. No call
            // through it remains on the stack when the lease is returned.
            unsafe {
                stop_session(&mut self.0);
            }
        }
        STOP_PENDING.set(false);
        VIEWER.set(Some(std::mem::take(&mut self.0)));
    }
}

fn transform(origin: HeadOrigin, pose: XrPosef) -> HeadView {
    let q = pose.orientation;
    view_from_pose(origin, location(pose.position), [q.x, q.y, q.z, q.w])
}

fn initial_pose(
    drawing: PlanRef<'_>,
    level: PlanRef<'_>,
    rooms: &[Room],
    walk: Option<(V, f64, f64)>,
    lift: f64,
) -> HeadOrigin {
    let mut origin = if let Some((pos, eye, yaw)) = walk {
        let height = drawing
            .settings()
            .field(c"cameraDefaults")
            .number(c"eyeHeight", 60.);
        HeadOrigin {
            base: V3 {
                x: pos.x,
                y: eye - height,
                z: pos.y,
            },
            yaw,
        }
    } else if let Some(room) = rooms
        .iter()
        .reduce(|old, next| if next.area > old.area { next } else { old })
    {
        HeadOrigin {
            base: V3 {
                x: room.label.x,
                y: level.num(c"elevation"),
                z: room.label.y,
            },
            yaw: -std::f64::consts::FRAC_PI_2,
        }
    } else {
        HeadOrigin {
            base: V3 {
                x: 0.,
                y: site_grade(drawing),
                z: 240.,
            },
            yaw: 0.,
        }
    };
    origin.base.y += lift;
    origin
}

/// A module is retained while its function table and any child handles
/// are in use. Failed lookups and failed negotiation release it as well.
struct RuntimeLibrary(std::ptr::NonNull<c_void>);

impl RuntimeLibrary {
    /// # Safety
    /// Loading a module runs native code. Only use the trusted OpenXR
    /// loader or the machine's configured runtime on the editor thread.
    unsafe fn open(name: &[u16], flags: u32) -> Option<Self> {
        if name.last() != Some(&0) || wide_content(name).is_empty() {
            return None;
        }
        let module = unsafe { LoadLibraryExW(name.as_ptr().cast_mut(), null_mut(), flags) };
        std::ptr::NonNull::new(module).map(Self)
    }
    fn symbol(&self, name: &CStr) -> Option<*mut c_void> {
        // SAFETY: the module is owned and name is terminated. The result
        // is only an address. Calling it requires the matching signature.
        let p = unsafe { GetProcAddress(self.0.as_ptr(), name.as_ptr().cast_mut()) };
        (!p.is_null()).then_some(p)
    }
}

impl Drop for RuntimeLibrary {
    fn drop(&mut self) {
        // SAFETY: exactly one reference came from LoadLibraryExW.
        unsafe {
            FreeLibrary(self.0.as_ptr());
        }
    }
}

fn registered_manifest() -> Option<Vec<u16>> {
    let mut path = [0u16; 4096];
    let mut size = std::mem::size_of_val(&path) as u32;
    let machine = 0x8000_0002u32 as i32 as isize as *mut c_void;
    // SAFETY: RRF_RT_REG_SZ accepts a string. The byte capacity describes
    // exactly this stack buffer. No reference escapes RegGetValueW.
    let result = unsafe {
        RegGetValueW(
            machine,
            wide_ptr!("SOFTWARE\\Khronos\\OpenXR\\1"),
            wide_ptr!("ActiveRuntime"),
            2,
            null_mut(),
            path.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    if result != 0 || size % 2 != 0 {
        return None;
    }
    let path = wide_content(path.get(..size as usize / 2)?);
    (path.get(1) == Some(&58)).then(|| path.to_vec())
}

fn library_path(manifest: &[u16], name: &CStr) -> Option<Vec<u16>> {
    let name: Vec<_> = name.to_str().ok()?.encode_utf16().take(4096).collect();
    if name.is_empty() || name.len() >= 4096 {
        return None;
    }
    let prefix = if name.get(1) == Some(&58) {
        &[][..]
    } else {
        if matches!(name.first(), Some(47 | 92)) {
            return None;
        }
        let end = manifest.iter().rposition(|&c| c == 92)?;
        &manifest[..=end]
    };
    if prefix.len() + name.len() >= 8192 {
        return None;
    }
    Some(prefix.iter().copied().chain(name).chain([0]).collect())
}

/// # Safety
/// The machine runtime and its negotiation entry point implement the
/// OpenXR loader ABI. The returned library must outlive the resolver and
/// all procedures and native handles created with it.
unsafe fn load_runtime() -> Option<(RuntimeLibrary, GetProc)> {
    if let Some(module) =
        unsafe { RuntimeLibrary::open(wide_str!("openxr_loader.dll"), 2048 | 512) }
    {
        let proc = module.symbol(c"xrGetInstanceProcAddr")?;
        // SAFETY: the fixed name is the standard OpenXR API resolver.
        return Some((module, unsafe { transmute::<*mut c_void, GetProc>(proc) }));
    }
    let manifest = registered_manifest()?;
    let doc = read_json_file(&manifest)?;
    let runtime = doc.view().field(c"runtime");
    let path = library_path(&manifest, runtime.text(c"library_path"))?;
    let module = unsafe { RuntimeLibrary::open(&path, 256 | 2048) }?;
    let default = c"xrNegotiateLoaderRuntimeInterface";
    let name = runtime.field(c"functions").text(default);
    let address = module.symbol(if name.is_empty() { default } else { name })?;
    type Negotiate =
        unsafe extern "C" fn(*mut XrNegotiateLoaderInfo, *mut XrNegotiateRuntimeRequest) -> i32;
    // SAFETY: the registered runtime supplies this version negotiation
    // entry point, whose symbol the manifest can override.
    let negotiate = unsafe { transmute::<*mut c_void, Negotiate>(address) };
    let mut loader = XrNegotiateLoaderInfo {
        structType: XR_LOADER_INTERFACE_STRUCT_LOADER_INFO,
        structVersion: 1,
        structSize: size_of::<XrNegotiateLoaderInfo>(),
        minInterfaceVersion: 1,
        maxInterfaceVersion: 1,
        minApiVersion: 1u64 << 48,
        maxApiVersion: (1u64 << 48) | u64::from(u32::MAX),
    };
    let mut request = XrNegotiateRuntimeRequest {
        structType: XR_LOADER_INTERFACE_STRUCT_RUNTIME_REQUEST,
        structVersion: 1,
        structSize: size_of::<XrNegotiateRuntimeRequest>(),
        ..Default::default()
    };
    if unsafe { negotiate(&raw mut loader, &raw mut request) } < 0
        || request.runtimeInterfaceVersion != 1
        || request.getInstanceProcAddr.is_null()
    {
        return None;
    }
    // SAFETY: interface version 1 supplies the typed instance resolver.
    Some((module, unsafe {
        transmute::<*mut c_void, GetProc>(request.getInstanceProcAddr)
    }))
}

/// # Safety
/// The viewer owns its loader, whose resolver must provide the named OpenXR procedures.
unsafe fn runtime_instance(vr: &mut Viewer) -> bool {
    let mut extension: *mut i8 = c"XR_KHR_opengl_enable".as_ptr().cast_mut();
    let mut info: XrInstanceCreateInfo = XrInstanceCreateInfo {
        type_: XR_TYPE_INSTANCE_CREATE_INFO,
        enabledExtensionCount: 1u32,
        enabledExtensionNames: &raw mut extension,
        ..Default::default()
    };
    if !write_name(&mut info.applicationInfo.applicationName, c"Open Architect") {
        return false;
    }
    info.applicationInfo.apiVersion = 1u64 << 48;
    let Some(get) = vr.get else {
        return false;
    };
    let lookup = |instance, name: &CStr| {
        let mut proc = null_mut();
        (unsafe { get(instance, name.as_ptr().cast_mut(), &raw mut proc) } >= 0 && !proc.is_null())
            .then_some(proc)
    };
    let Some(proc) = lookup(null_mut(), c"xrCreateInstance") else {
        return false;
    };
    // SAFETY: these two names are fixed by the OpenXR instance API.
    let create = transmute::<*mut c_void, CreateInstance>(proc);
    let mut instance = null_mut();
    if unsafe { create(&raw mut info, &raw mut instance) } < 0 || instance.is_null() {
        return false;
    }
    vr.instance = instance;
    let Some(proc) = lookup(instance, c"xrDestroyInstance") else {
        return false;
    };
    // Keep the destructor even if a later function is unavailable.
    vr.destroy = Some(transmute::<*mut c_void, DestroyInstance>(proc));
    vr.xr = Runtime::load(|name| lookup(instance, name));
    vr.xr.is_some()
}

fn valid_gl_address(p: *mut c_void) -> bool {
    (4..usize::MAX).contains(&(p as usize))
}

/// # Safety
/// Create the stereo session on the editor thread with a live runtime and the resolver for the current WGL context.
unsafe fn graphics(vr: &mut Viewer, resolve: Resolve) -> bool {
    let mut req: XrGraphicsRequirementsOpenGLKHR = XrGraphicsRequirementsOpenGLKHR {
        type_: XR_TYPE_GRAPHICS_REQUIREMENTS_OPENGL_KHR,
        ..Default::default()
    };
    if (vr.runtime().GetOpenGLGraphicsRequirementsKHR)(vr.instance, vr.system, &raw mut req) < 0 {
        return false;
    }
    let Some(context) = gl::SessionContext::acquire() else {
        return false;
    };
    let (major, minor) = context.version();
    let (dc, rc) = context.handles();
    vr.context = Some(Rc::new(context));
    if ((u64::from(major) << 48) | (u64::from(minor) << 32)) < req.minApiVersionSupported {
        return false;
    }
    vr.gl = Graphics::load(|name| {
        let p = resolve(name.as_ptr().cast_mut());
        // WGL can report missing functions using small integers or -1.
        valid_gl_address(p).then_some(p)
    });
    if vr.gl.is_none() {
        return false;
    }
    let mut binding: XrGraphicsBindingOpenGLWin32KHR = XrGraphicsBindingOpenGLWin32KHR {
        type_: XR_TYPE_GRAPHICS_BINDING_OPENGL_WIN32_KHR,
        next: null_mut::<c_void>(),
        hDC: dc,
        hGLRC: rc,
    };
    let mut info: XrSessionCreateInfo = XrSessionCreateInfo {
        type_: XR_TYPE_SESSION_CREATE_INFO,
        next: &raw mut binding as *mut c_void,
        createFlags: 0u64,
        systemId: vr.system,
    };
    let mut session = null_mut();
    if unsafe { (vr.runtime().CreateSession)(vr.instance, &raw mut info, &raw mut session) } < 0
        || session.is_null()
    {
        return false;
    }
    vr.session = session;
    let mut ref_: XrReferenceSpaceCreateInfo = XrReferenceSpaceCreateInfo {
        type_: XR_TYPE_REFERENCE_SPACE_CREATE_INFO,
        next: null_mut::<c_void>(),
        referenceSpaceType: XR_REFERENCE_SPACE_TYPE_STAGE,
        ..Default::default()
    };
    ref_.poseInReferenceSpace.orientation.w = 1.0f32;
    if (vr.runtime().CreateReferenceSpace)(vr.session, &raw mut ref_, &raw mut vr.world) < 0 {
        ref_.referenceSpaceType = XR_REFERENCE_SPACE_TYPE_LOCAL;
        if (vr.runtime().CreateReferenceSpace)(vr.session, &raw mut ref_, &raw mut vr.world) < 0 {
            return false;
        }
        vr.lift = unsafe { PlanRef::from_raw(plan()) }
            .settings()
            .field(c"cameraDefaults")
            .number(c"eyeHeight", 60.);
    }
    if vr.world.is_null() {
        return false;
    }
    let walk = (app().view.get() == WALK_VIEW)
        .then(|| (app().target.get(), app().eye.get(), app().yaw.get()));
    vr.origin = unsafe {
        initial_pose(
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(floor_data()),
            FaceView::from_raw(app().faces.as_ptr()).rooms(),
            walk,
            vr.lift,
        )
    };
    return true;
}

/// # Safety
/// The runtime has a live session and the supplied graphics procedures
/// belong to its pinned WGL context. No other frame is active.
unsafe fn init_eyes(vr: &Viewer) -> Option<[Eye; 2]> {
    let xr = vr.runtime();
    let mut views = [XrViewConfigurationView {
        type_: XR_TYPE_VIEW_CONFIGURATION_VIEW,
        ..Default::default()
    }; 2];
    let mut count = 0;
    if unsafe {
        (xr.EnumerateViewConfigurationViews)(
            vr.instance,
            vr.system,
            XR_VIEW_CONFIGURATION_TYPE_PRIMARY_STEREO,
            views.len() as u32,
            &raw mut count,
            views.as_mut_ptr(),
        )
    } < 0
        || count as usize != views.len()
    {
        return None;
    }
    let mut formats = [0i64; 128];
    if unsafe {
        (xr.EnumerateSwapchainFormats)(
            vr.session,
            formats.len() as u32,
            &raw mut count,
            formats.as_mut_ptr(),
        )
    } < 0
    {
        return None;
    }
    let formats = formats.get(..count as usize)?;
    let format = [i64::from(SRGB8_ALPHA8), 32856]
        .into_iter()
        .find(|format| formats.contains(format))?;
    let [left, right] = views;
    // SAFETY: both eyes are set up under the same viewer lease. If the
    // second fails, the first target drops before session destruction.
    unsafe {
        Some([
            create_eye(vr, left, format)?,
            create_eye(vr, right, format)?,
        ])
    }
}

/// # Safety
/// Called only by init_eyes with the runtime's view and selected format.
unsafe fn create_eye(vr: &Viewer, view: XrViewConfigurationView, format: i64) -> Option<Eye> {
    let context = vr.context.as_ref()?.clone();
    let xr = vr.runtime();
    let width = view.recommendedImageRectWidth.clamp(1, 4096) as i32;
    let height = view.recommendedImageRectHeight.clamp(1, 4096) as i32;
    let mut info = XrSwapchainCreateInfo {
        type_: XR_TYPE_SWAPCHAIN_CREATE_INFO,
        next: null_mut(),
        createFlags: 0,
        usageFlags: 1,
        format,
        sampleCount: 1,
        width: width as u32,
        height: height as u32,
        faceCount: 1,
        arraySize: 1,
        mipCount: 1,
    };
    let mut chain = null_mut();
    if unsafe { (xr.CreateSwapchain)(vr.session, &raw mut info, &raw mut chain) } < 0 {
        return None;
    }
    let chain = std::ptr::NonNull::new(chain)?;
    let mut images = [XrSwapchainImageOpenGLKHR {
        type_: XR_TYPE_SWAPCHAIN_IMAGE_OPENGL_KHR,
        ..Default::default()
    }; 16];
    let mut count = 0;
    // SAFETY: OpenXR dispatches the base headers according to their GL
    // type tags. The writable capacity is the length of the actual array.
    if unsafe {
        (xr.EnumerateSwapchainImages)(
            chain.as_ptr(),
            images.len() as u32,
            &raw mut count,
            images.as_mut_ptr().cast(),
        )
    } < 0
    {
        return None;
    }
    let images = images.get(..count as usize)?;
    if images.is_empty() {
        return None;
    }
    let images = images.iter().map(|image| image.image).collect();
    let target = unsafe { EyeTarget::create(context, vr.graphics(), width, height) }?;
    Some(Eye {
        chain,
        images,
        target,
        width,
        height,
    })
}

const HAND_PATH: [&CStr; 2] = [c"/user/hand/left", c"/user/hand/right"];
fn write_name(dest: &mut [i8], name: &std::ffi::CStr) -> bool {
    let bytes = name.to_bytes_with_nul();
    let Some(dest) = dest.get_mut(..bytes.len()) else {
        return false;
    };
    for (unit, byte) in dest.iter_mut().zip(bytes) {
        *unit = *byte as i8;
    }
    true
}

/// # Safety
/// The leased viewer has an action set and two hand paths on this runtime.
unsafe fn action(
    vr: &Viewer,
    kind: i32,
    name: &std::ffi::CStr,
    label: &std::ffi::CStr,
) -> Option<*mut c_void> {
    let mut paths = vr.hands.map(|hand| hand.path);
    let mut info = XrActionCreateInfo {
        type_: XR_TYPE_ACTION_CREATE_INFO,
        actionType: kind,
        countSubactionPaths: paths.len() as u32,
        subactionPaths: paths.as_mut_ptr(),
        ..Default::default()
    };
    if !write_name(&mut info.actionName, name) || !write_name(&mut info.localizedActionName, label)
    {
        return None;
    }
    let mut result = null_mut();
    let status = unsafe { (vr.runtime().CreateAction)(vr.actions, &raw mut info, &raw mut result) };
    (status >= 0 && !result.is_null()).then_some(result)
}

/// # Safety
/// The active instance and action handles belong to the leased viewer.
/// The runtime borrows this profile and each binding only during dispatch.
unsafe fn suggest(vr: &Viewer, profile: &CStr, trigger: &CStr, grip: Option<&CStr>) -> bool {
    let xr = vr.runtime();
    let lookup = |name: &CStr| {
        let mut path = 0;
        let status =
            unsafe { (xr.StringToPath)(vr.instance, name.as_ptr().cast_mut(), &raw mut path) };
        (status >= 0 && path != 0).then_some(path)
    };
    let Some(interactionProfile) = lookup(profile) else {
        return false;
    };
    let mut bindings = Vec::with_capacity(6);
    for hand in HAND_PATH {
        for (action, part) in [
            (vr.aim, Some(c"aim/pose")),
            (vr.select, Some(trigger)),
            (vr.squeeze, grip),
        ] {
            let Some(part) = part else {
                continue;
            };
            let key = bounded_label(&[hand, c"/input/", part], 127);
            let Some(binding) = lookup(&key) else {
                return false;
            };
            bindings.push(XrActionSuggestedBinding { action, binding });
        }
    }
    let mut info = XrInteractionProfileSuggestedBinding {
        type_: XR_TYPE_INTERACTION_PROFILE_SUGGESTED_BINDING,
        next: null_mut(),
        interactionProfile,
        countSuggestedBindings: bindings.len() as u32,
        suggestedBindings: bindings.as_mut_ptr(),
    };
    unsafe { (xr.SuggestInteractionProfileBindings)(vr.instance, &raw mut info) >= 0 }
}

/// # Safety
/// Set up input on the session thread with a live instance. All action
/// handles are children of this instance and session.
unsafe fn controllers(vr: &mut Viewer) -> bool {
    let mut info = XrActionSetCreateInfo {
        type_: XR_TYPE_ACTION_SET_CREATE_INFO,
        ..Default::default()
    };
    if !write_name(&mut info.actionSetName, c"movement")
        || !write_name(&mut info.localizedActionSetName, c"Movement")
    {
        return false;
    }
    let xr = vr.runtime();
    if unsafe { (xr.CreateActionSet)(vr.instance, &raw mut info, &raw mut vr.actions) } < 0
        || vr.actions.is_null()
    {
        return false;
    }
    for (hand, name) in vr.hands.iter_mut().zip(HAND_PATH) {
        if unsafe { (xr.StringToPath)(vr.instance, name.as_ptr().cast_mut(), &raw mut hand.path) }
            < 0
            || hand.path == 0
        {
            return false;
        }
    }
    let Some(aim) = (unsafe { action(vr, XR_ACTION_TYPE_POSE_INPUT, c"aim", c"Point") }) else {
        return false;
    };
    let Some(select) =
        (unsafe { action(vr, XR_ACTION_TYPE_BOOLEAN_INPUT, c"teleport", c"Teleport") })
    else {
        return false;
    };
    let Some(squeeze) = (unsafe { action(vr, XR_ACTION_TYPE_BOOLEAN_INPUT, c"turn", c"Turn") })
    else {
        return false;
    };
    vr.aim = aim;
    vr.select = select;
    vr.squeeze = squeeze;
    let mut supported = false;
    for (profile, trigger, grip) in [
        (
            c"/interaction_profiles/khr/simple_controller",
            c"select/click",
            None,
        ),
        (
            c"/interaction_profiles/oculus/touch_controller",
            c"trigger/value",
            Some(c"squeeze/value"),
        ),
        (
            c"/interaction_profiles/valve/index_controller",
            c"trigger/click",
            Some(c"squeeze/value"),
        ),
        (
            c"/interaction_profiles/microsoft/motion_controller",
            c"trigger/value",
            Some(c"squeeze/click"),
        ),
        (
            c"/interaction_profiles/htc/vive_controller",
            c"trigger/click",
            Some(c"squeeze/click"),
        ),
    ] {
        // Try every profile even if the first suggestion succeeds.
        supported |= unsafe { suggest(vr, profile, trigger, grip) };
    }
    if !supported {
        return false;
    }
    for hand in &mut vr.hands {
        let mut space = XrActionSpaceCreateInfo {
            type_: XR_TYPE_ACTION_SPACE_CREATE_INFO,
            action: vr.aim,
            subactionPath: hand.path,
            ..Default::default()
        };
        space.poseInActionSpace.orientation.w = 1.;
        if unsafe { (xr.CreateActionSpace)(vr.session, &raw mut space, &raw mut hand.space) } < 0
            || hand.space.is_null()
        {
            return false;
        }
    }
    let mut set = XrSessionActionSetsAttachInfo {
        type_: XR_TYPE_SESSION_ACTION_SETS_ATTACH_INFO,
        next: null_mut(),
        countActionSets: 1,
        actionSets: &raw mut vr.actions,
    };
    unsafe { (xr.AttachSessionActionSets)(vr.session, &raw mut set) >= 0 }
}

/// # Safety
/// The supplied hand path and action belong to this runtime session.
unsafe fn pressed(
    xr: &Runtime,
    session: *mut c_void,
    path: u64,
    action: *mut c_void,
) -> Option<bool> {
    let mut info = XrActionStateGetInfo {
        type_: XR_TYPE_ACTION_STATE_GET_INFO,
        next: null_mut(),
        action,
        subactionPath: path,
    };
    let mut button = XrActionStateBoolean {
        type_: XR_TYPE_ACTION_STATE_BOOLEAN,
        ..Default::default()
    };
    let result = unsafe { (xr.GetActionStateBoolean)(session, &raw mut info, &raw mut button) };
    (result >= 0 && button.isActive != 0).then_some(button.currentState != 0)
}

impl Hand {
    /// Inactive input must cancel the gesture. Only a tracked release
    /// should teleport to the location recorded during the last frame.
    fn buttons(
        &mut self,
        origin: &mut HeadOrigin,
        head: V3,
        lift: f64,
        angle: f64,
        squeeze: Option<bool>,
        select: Option<bool>,
    ) {
        let turning = squeeze == Some(true);
        if turning && !self.turning {
            turn_origin(origin, head, angle);
        }
        self.turning = turning;
        if select == Some(false) && self.selecting && self.valid {
            let mut target = self.target;
            target.y += lift;
            origin.base = translated_base(origin.yaw, head, target);
        }
        self.selecting = select == Some(true);
        self.valid = false;
        self.ray = V3::default();
    }
}

/// # Safety
/// Poll the leased viewer on the editor thread at the predicted display
/// time. The live scene and navigation surfaces must be readable.
unsafe fn poll_hands(vr: &mut Viewer, time: i64, head: V3) {
    let mut set = XrActiveActionSet {
        actionSet: vr.actions,
        subactionPath: 0,
    };
    let mut sync = XrActionsSyncInfo {
        type_: XR_TYPE_ACTIONS_SYNC_INFO,
        next: null_mut(),
        countActiveActionSets: 1,
        activeActionSets: &raw mut set,
    };
    let xr = vr.runtime();
    if !vr.focused || !vr.input || unsafe { (xr.SyncActions)(vr.session, &raw mut sync) } != 0 {
        cancel_gestures(vr);
        return;
    }
    let quarter = std::f64::consts::FRAC_PI_4;
    for (hand, angle) in vr.hands.iter_mut().zip([quarter, -quarter]) {
        let squeeze = unsafe { pressed(&xr, vr.session, hand.path, vr.squeeze) };
        let select = unsafe { pressed(&xr, vr.session, hand.path, vr.select) };
        hand.buttons(&mut vr.origin, head, vr.lift, angle, squeeze, select);
        if !hand.selecting {
            continue;
        }
        let mut info = XrActionStateGetInfo {
            type_: XR_TYPE_ACTION_STATE_GET_INFO,
            next: null_mut(),
            action: vr.aim,
            subactionPath: hand.path,
        };
        let mut aim = XrActionStatePose {
            type_: XR_TYPE_ACTION_STATE_POSE,
            ..Default::default()
        };
        let mut pos = XrSpaceLocation {
            type_: XR_TYPE_SPACE_LOCATION,
            ..Default::default()
        };
        if unsafe { (xr.GetActionStatePose)(vr.session, &raw mut info, &raw mut aim) } < 0
            || aim.isActive == 0
            || unsafe { (xr.LocateSpace)(hand.space, vr.world, time, &raw mut pos) } < 0
            || pos.locationFlags & 3 != 3
        {
            continue;
        }
        let view = transform(vr.origin, pos.pose);
        hand.ray = view.eye;
        let target = unsafe { walk_target(view.eye, view.forward) };
        hand.valid = target.is_some();
        hand.target = target.unwrap_or_else(|| plus(view.eye, times(view.forward, 160.)));
    }
}

fn marker(vr: &Viewer) {
    gl::draw_layer(gl::Layer::Lines, || {
        glDisable(2896u32);
        glDisable(3553u32);
        glLineWidth(2.0f32);
        for hand in &vr.hands {
            if !hand.selecting || dot3(hand.ray, hand.ray) < 0.001f64 {
                {
                    continue;
                }
            }
            let p: V3 = hand.target;
            if hand.valid {
                glColor3ub(36u8, 190u8, 255u8);
            } else {
                glColor3ub(220u8, 220u8, 220u8);
            }
            glBegin(1u32);
            glVertex3d(hand.ray.x, hand.ray.y, hand.ray.z);
            glVertex3d(p.x, p.y, p.z);
            glEnd();
            if hand.valid {
                glBegin(2u32);
                {
                    let mut j: i32 = 0;
                    while j < 40 {
                        glVertex3d(
                            p.x + 9.0f64 * cos((3.141592653589793f64 * (j as f64)) / 20.0f64),
                            p.y + 0.5f64,
                            p.z + 9.0f64 * sin((3.141592653589793f64 * (j as f64)) / 20.0f64),
                        );
                        j += 1;
                    }
                }
                glEnd();
            }
        }
    });
}

fn eye_view(origin: HeadOrigin, view: &XrView, width: i32, height: i32) -> HeadView {
    let mut head = transform(origin, view.pose);
    head.left = tan(f64::from(view.fov.angleLeft));
    head.right = tan(f64::from(view.fov.angleRight));
    head.top = tan(f64::from(view.fov.angleUp));
    head.down = tan(f64::from(view.fov.angleDown));
    head.width = width;
    head.height = height;
    head
}

/// # Safety
/// The caller holds an active stereo frame, the viewer lease and the
/// drawing on the editor thread. The runtime cannot unload during a draw.
unsafe fn submit_eye(
    vr: &Viewer,
    eye: &Eye,
    view: &XrView,
) -> Option<XrCompositionLayerProjectionView> {
    let xr = vr.xr.as_ref()?;
    let mut image = unsafe { WaitedImage::acquire(xr, eye) }?;
    {
        let bound = image.bind()?;
        let head = eye_view(vr.origin, view, eye.width, eye.height);
        unsafe { draw_view(&bound.frame, Some(head)) };
        marker(vr);
        glFlush();
    }
    if !image.release() {
        return None;
    }
    let mut out = XrCompositionLayerProjectionView {
        type_: XR_TYPE_COMPOSITION_LAYER_PROJECTION_VIEW,
        pose: view.pose,
        fov: view.fov,
        ..Default::default()
    };
    out.subImage.swapchain = eye.chain.as_ptr();
    out.subImage.imageRect.extent = XrExtent2Di {
        width: eye.width,
        height: eye.height,
    };
    Some(out)
}

fn cancel_gestures(vr: &mut Viewer) {
    for hand in &mut vr.hands {
        hand.valid = false;
        hand.selecting = false;
        hand.turning = false;
        hand.ray = V3::default();
    }
}

/// A begun frame owns the viewer until the runtime has received its
/// matching end. An interrupted draw submits no partial projection.
struct StereoFrame<'a> {
    viewer: &'a mut Viewer,
    state: XrFrameState,
    open: bool,
}

type StereoPair = [XrCompositionLayerProjectionView; 2];

impl<'a> StereoFrame<'a> {
    /// # Safety
    /// The session is running under a ViewerLease. Its instance, world
    /// and runtime cannot be destroyed before the frame ends.
    unsafe fn begin(viewer: &'a mut Viewer) -> Option<Self> {
        let xr = viewer.runtime();
        let mut state = XrFrameState {
            type_: XR_TYPE_FRAME_STATE,
            ..Default::default()
        };
        let mut wait = XrFrameWaitInfo {
            type_: XR_TYPE_FRAME_WAIT_INFO,
            ..Default::default()
        };
        let mut begin = XrFrameBeginInfo {
            type_: XR_TYPE_FRAME_BEGIN_INFO,
            ..Default::default()
        };
        if unsafe { (xr.WaitFrame)(viewer.session, &raw mut wait, &raw mut state) } < 0 {
            return None;
        }
        if unsafe { (xr.BeginFrame)(viewer.session, &raw mut begin) } < 0 {
            return None;
        }
        Some(Self {
            viewer,
            state,
            open: true,
        })
    }

    fn locate(&self) -> Result<Option<[XrView; 2]>, ()> {
        if self.state.shouldRender == 0 || STOP_PENDING.get() {
            return Ok(None);
        }
        let mut views = [XrView {
            type_: XR_TYPE_VIEW,
            ..Default::default()
        }; 2];
        let mut count = 0;
        let mut tracking = XrViewState {
            type_: XR_TYPE_VIEW_STATE,
            ..Default::default()
        };
        let mut info = XrViewLocateInfo {
            type_: XR_TYPE_VIEW_LOCATE_INFO,
            next: null_mut(),
            viewConfigurationType: XR_VIEW_CONFIGURATION_TYPE_PRIMARY_STEREO,
            displayTime: self.state.predictedDisplayTime,
            space: self.viewer.world,
        };
        // SAFETY: the frame pins the session and world. View storage
        // is initialized and the supplied capacity matches the array.
        let result = unsafe {
            (self.viewer.runtime().LocateViews)(
                self.viewer.session,
                &raw mut info,
                &raw mut tracking,
                views.len() as u32,
                &raw mut count,
                views.as_mut_ptr(),
            )
        };
        if result < 0 || count as usize != views.len() {
            return Err(());
        }
        Ok((tracking.viewStateFlags & 3 == 3).then_some(views))
    }

    /// # Safety
    /// The application drawing and hand navigation are available on
    /// this thread for the duration of this frame.
    unsafe fn draw(&mut self) -> Result<Option<StereoPair>, ()> {
        let Some([left, right]) = self.locate()? else {
            return Ok(None);
        };
        let head = times(
            plus(location(left.pose.position), location(right.pose.position)),
            0.5,
        );
        unsafe { poll_hands(self.viewer, self.state.predictedDisplayTime, head) };
        let [a, b] = self.viewer.eyes.as_ref().ok_or(())?;
        if STOP_PENDING.get() {
            return Ok(None);
        }
        let first = unsafe { submit_eye(self.viewer, a, &left) }.ok_or(())?;
        if STOP_PENDING.get() {
            return Ok(None);
        }
        let second = unsafe { submit_eye(self.viewer, b, &right) }.ok_or(())?;
        Ok((!STOP_PENDING.get()).then_some([first, second]))
    }

    fn end(&mut self, mut projection: Option<StereoPair>) -> bool {
        if !std::mem::take(&mut self.open) {
            return false;
        }
        let submitted = projection.is_some();
        if !submitted {
            cancel_gestures(self.viewer);
        }
        let mut layer = XrCompositionLayerProjection {
            type_: XR_TYPE_COMPOSITION_LAYER_PROJECTION,
            next: null_mut(),
            layerFlags: 0,
            space: self.viewer.world,
            viewCount: 2,
            views: projection
                .as_mut()
                .map_or(null_mut(), |pair| pair.as_mut_ptr()),
        };
        let mut layers = [(&raw mut layer).cast::<XrCompositionLayerBaseHeader>()];
        let mut end = XrFrameEndInfo {
            type_: XR_TYPE_FRAME_END_INFO,
            next: null_mut(),
            displayTime: self.state.predictedDisplayTime,
            environmentBlendMode: XR_ENVIRONMENT_BLEND_MODE_OPAQUE,
            layerCount: u32::from(submitted),
            layers: if submitted {
                layers.as_mut_ptr()
            } else {
                null_mut()
            },
        };
        // SAFETY: a complete pair, its layer and the pointer table all
        // remain local until EndFrame returns. An omitted layer has no pointers.
        unsafe { (self.viewer.runtime().EndFrame)(self.viewer.session, &raw mut end) >= 0 }
    }
}

impl Drop for StereoFrame<'_> {
    fn drop(&mut self) {
        if self.open {
            self.end(None);
        }
    }
}

/// # Safety
/// Run synchronously under a viewer lease on the editor thread. The
/// scene, current drawing and OpenXR session are available to render.
unsafe fn stereo_frame(viewer: &mut Viewer) -> bool {
    let Some(mut frame) = (unsafe { StereoFrame::begin(viewer) }) else {
        return false;
    };
    let Ok(projection) = (unsafe { frame.draw() }) else {
        // Drop submits the empty frame before the caller closes the session.
        return false;
    };
    frame.end(projection)
}

#[no_mangle]
pub extern "C" fn vr_active() -> bool {
    ACTIVE.get()
}

/// # Safety
/// On the editor thread, the session and editor handles must remain valid through cleanup.
#[no_mangle]
pub unsafe extern "C" fn vr_stop() -> bool {
    if !on_editor_thread() {
        return false;
    }
    let Some(mut owner) = ViewerLease::take() else {
        STOP_PENDING.set(true);
        return true;
    };
    stop_session(&mut owner.0)
}

/// # Safety
/// The caller owns the exclusive lease and no driver call on the viewer is outstanding.
unsafe fn stop_session(vr: &mut Viewer) -> bool {
    ACTIVE.set(false);
    if vr.module.is_none() && vr.get.is_none() && vr.session.is_null() {
        return false;
    }
    if !app().main.get().is_null() {
        KillTimer(app().main.get(), 5u64);
    }
    if vr.running != 0 {
        (vr.runtime().RequestExitSession)(vr.session);
    }
    // Drop framebuffer owners while the driver and session are live.
    // DestroySession then releases both swapchains and their images.
    std::mem::drop(vr.eyes.take());
    if !vr.session.is_null() {
        (vr.runtime().DestroySession)(vr.session);
    }
    if let Some(destroy) = vr.destroy {
        if !vr.instance.is_null() {
            destroy(vr.instance);
        }
    }
    let module = vr.module.take();
    *vr = Viewer::default();
    std::mem::drop(module);
    app().rebuild.set(true);
    if !app().main.get().is_null() {
        redraw();
        update_ui();
    }
    return true;
}

type BeginSession = unsafe extern "C" fn(*mut c_void, *mut XrSessionBeginInfo) -> i32;
type EndSession = unsafe extern "C" fn(*mut c_void) -> i32;

/// # Safety
/// Supply callbacks for the live session. A callback may inspect the
/// caller's running flag, but must not invalidate it.
unsafe fn change_session(
    session: *mut c_void,
    state: i32,
    was_running: i32,
    begin: Option<BeginSession>,
    end: Option<EndSession>,
    stopping: impl FnOnce(),
) -> (i32, i32) {
    next_session_state(
        state,
        was_running,
        || {
            let mut info = XrSessionBeginInfo {
                type_: XR_TYPE_SESSION_BEGIN_INFO,
                next: null_mut(),
                primaryViewConfigurationType: XR_VIEW_CONFIGURATION_TYPE_PRIMARY_STEREO,
            };
            begin.is_some_and(|start| unsafe { start(session, &raw mut info) >= 0 })
        },
        || {
            stopping();
            end.is_some_and(|stop| unsafe { stop(session) >= 0 })
        },
    )
}

/// # Safety
/// The optional callbacks must accept this session and a non-null
/// running flag must remain readable and writable across both callbacks.
#[no_mangle]
pub unsafe extern "C" fn session_event(
    session: *mut c_void,
    state: i32,
    running: *mut i32,
    begin: Option<BeginSession>,
    end: Option<EndSession>,
) -> i32 {
    if running.is_null() {
        return XR_FAILURE;
    }
    // Deliberately do not borrow the flag while dispatching to native code.
    let (result, active) = unsafe {
        change_session(session, state, running.read(), begin, end, || {
            running.write(0)
        })
    };
    unsafe { running.write(active) };
    result
}

#[repr(C)]
union EventStorage {
    buffer: XrEventDataBuffer,
    session: XrEventDataSessionStateChanged,
}
enum RuntimeEvent {
    Quiet,
    Close,
    Change(i32),
    Other,
}

/// # Safety
/// Poll a live instance while holding its lease. The runtime returns
/// one event in the common OpenXR header and payload storage.
unsafe fn poll_event(vr: &Viewer) -> RuntimeEvent {
    let mut event = EventStorage {
        buffer: XrEventDataBuffer {
            type_: XR_TYPE_EVENT_DATA_BUFFER,
            ..Default::default()
        },
    };
    let status = unsafe { (vr.runtime().PollEvent)(vr.instance, &raw mut event.buffer) };
    if status == XR_EVENT_UNAVAILABLE {
        return RuntimeEvent::Quiet;
    }
    if status < 0 {
        return RuntimeEvent::Close;
    }
    // SAFETY: all event types start with the same tag. Read only the
    // initialized fields of the member selected by that tag.
    match unsafe { event.buffer.type_ } {
        XR_TYPE_EVENT_DATA_INSTANCE_LOSS_PENDING => RuntimeEvent::Close,
        XR_TYPE_EVENT_DATA_SESSION_STATE_CHANGED
            if unsafe { event.session.session } == vr.session =>
        {
            RuntimeEvent::Change(unsafe { event.session.state })
        }
        _ => RuntimeEvent::Other,
    }
}

fn next_session_state(
    state: i32,
    running: i32,
    begin: impl FnOnce() -> bool,
    end: impl FnOnce() -> bool,
) -> (i32, i32) {
    match state {
        XR_SESSION_STATE_EXITING | XR_SESSION_STATE_LOSS_PENDING => (XR_CLOSE, 0),
        XR_SESSION_STATE_READY if running == 0 => {
            if begin() {
                (XR_KEEP, 1)
            } else {
                (XR_FAILURE, 0)
            }
        }
        XR_SESSION_STATE_STOPPING if running != 0 => (if end() { XR_KEEP } else { XR_FAILURE }, 0),
        _ => (XR_KEEP, running),
    }
}

/// # Safety
/// The editor scene must remain available to the leased viewer.
#[no_mangle]
pub unsafe extern "C" fn vr_tick() {
    if !on_editor_thread() || app().printing.get() || !gl::can_paint_window() {
        return;
    }
    let Some(mut owner) = ViewerLease::take() else {
        return;
    };
    let vr = &mut owner.0;
    if vr.session.is_null() {
        return;
    }
    let mut ok = vr.context.as_deref().is_some_and(gl::SessionContext::bind);
    while ok && !STOP_PENDING.get() {
        let state = match unsafe { poll_event(vr) } {
            RuntimeEvent::Quiet => break,
            RuntimeEvent::Close => {
                unsafe { stop_session(vr) };
                return;
            }
            RuntimeEvent::Change(state) => state,
            RuntimeEvent::Other => continue,
        };
        if STOP_PENDING.get() {
            return;
        }
        let xr = vr.runtime();
        let (change, running) = unsafe {
            change_session(
                vr.session,
                state,
                vr.running,
                Some(xr.BeginSession),
                Some(xr.EndSession),
                || vr.running = 0,
            )
        };
        vr.running = running;
        if change == XR_CLOSE {
            unsafe { stop_session(vr) };
            return;
        }
        vr.focused = state == XR_SESSION_STATE_FOCUSED;
        if !vr.focused {
            cancel_gestures(vr);
        }
        ok = change != XR_FAILURE;
    }
    if ok && vr.running != 0 && !STOP_PENDING.get() {
        ok = unsafe { stereo_frame(vr) };
    }
    if !ok && !STOP_PENDING.get() {
        stop_session(vr);
        notice(wide_ptr!(
            "The headset stopped displaying the model. Check its connection and OpenXR settings."
        ));
    }
}

/// # Safety
/// Resolvers must return the requested OpenXR and OpenGL procedures.
/// Their modules must stay loaded until the viewer is stopped.
#[no_mangle]
pub unsafe extern "C" fn vr_connect(
    runtime: Option<GetProc>,
    resolve: Option<Resolve>,
) -> *mut u16 {
    if !on_editor_thread() {
        return wide_ptr!("The headset must run on the editor thread.");
    }
    let Some(mut owner) = ViewerLease::take() else {
        return wide_ptr!("A headset session is already open.");
    };
    connect_session(&mut owner.0, runtime, resolve)
}

/// # Safety
/// The viewer lease, resolver and runtime library must outlive all uses of the new session.
unsafe fn connect_session(
    vr: &mut Viewer,
    runtime: Option<GetProc>,
    resolve: Option<Resolve>,
) -> *mut u16 {
    if !vr.session.is_null() || !vr.instance.is_null() {
        return wide_ptr!("A headset session is already open.");
    }
    vr.get = runtime;
    let mut error: *mut u16 = null_mut::<u16>();
    let mut info: XrSystemGetInfo = XrSystemGetInfo {
        type_: XR_TYPE_SYSTEM_GET_INFO,
        next: null_mut::<c_void>(),
        formFactor: XR_FORM_FACTOR_HEAD_MOUNTED_DISPLAY,
    };
    if runtime.is_none() || !runtime_instance(vr) {
        error = wide_ptr!("Start an OpenXR runtime with OpenGL support to use a VR headset.");
    } else if (vr.runtime().GetSystem)(vr.instance, &raw mut info, &raw mut vr.system) < 0 {
        error = wide_ptr!("No VR headset is available. Connect and start your headset.");
    } else if let Some(eyes) = resolve
        .filter(|&proc| unsafe { graphics(vr, proc) })
        .and_then(|_| unsafe { init_eyes(vr) })
    {
        vr.eyes = Some(eyes);
    } else {
        error = wide_ptr!("The headset could not use this Windows OpenGL graphics driver.");
    }
    if !error.is_null() {
        stop_session(vr);
    } else {
        vr.input = controllers(vr);
        ACTIVE.set(true);
    }
    return error;
}

/// # Safety
/// The editor must own the current drawing and window.
/// The installed runtime must implement the OpenXR loader and graphics ABI.
#[no_mangle]
pub unsafe extern "C" fn vr_command(cmd: i32) -> bool {
    if cmd != CAM_VR || !on_editor_thread() {
        return false;
    }
    if vr_stop() {
        return true;
    }
    let Some(mut owner) = ViewerLease::take() else {
        return true;
    };
    let vr = &mut owner.0;
    let runtime = unsafe { load_runtime() }.map(|(module, get)| {
        vr.module = Some(module);
        get
    });
    let mut error = connect_session(vr, runtime, Some(wglGetProcAddress));
    if error.is_null() && SetTimer(app().main.get(), 5u64, 10u32, None) == 0 {
        error = wide_ptr!("Could not start the headset display.");
    }
    if !error.is_null() {
        stop_session(vr);
        notice(error);
        return true;
    }
    walk_stop();
    nav_reset();
    update_ui();
    SetWindowTextW(
        app().status.get(),
        if (vr.input as i32) != 0 {
            wide_ptr!("VR active. Hold the trigger to aim, release to teleport. Squeeze to turn. Esc to exit.")
        } else {
            wide_ptr!("VR active without controllers. Esc to exit.")
        },
    );
    return true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewer_is_exclusive_through_reentrant_driver_calls() {
        let owner = ViewerLease::take().unwrap();
        assert!(ViewerLease::take().is_none());
        STOP_PENDING.set(true);
        std::mem::drop(owner);
        assert!(!STOP_PENDING.get());
        assert!(ViewerLease::take().is_some());
    }

    #[test]
    fn action_names_include_the_terminator_or_do_not_change() {
        let mut name = [42; 4];
        assert!(!write_name(&mut name, c"turn"));
        assert_eq!(name, [42; 4]);
        assert!(write_name(&mut name, c"aim"));
        assert_eq!(name, [97, 105, 109, 0]);
    }

    #[test]
    fn missing_drivers_do_not_publish_partial_tables() {
        for address in [0, 1, 2, 3, usize::MAX] {
            assert!(!valid_gl_address(address as *mut c_void));
        }
        // SAFETY: resolution fails immediately without supplying any addresses.
        unsafe {
            assert!(Graphics::load(|_| None).is_none());
            assert!(Runtime::load(|_| Some(null_mut())).is_none());
        }
    }

    #[test]
    fn runtime_library_names_are_bounded_and_stay_relative_to_the_manifest() {
        let utf16 = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        let manifest = utf16(r"C:\開発\active.json");
        for (input, expected) in [
            (c"\\local.dll", None),
            (c"/local.dll", None),
            (c"", None),
            (c"driver\\main.dll", Some("C:\\開発\\driver\\main.dll\0")),
            (c"Z:\\运行时.dll", Some("Z:\\运行时.dll\0")),
            (c"\xFE", None),
        ] {
            assert_eq!(library_path(&manifest, input), expected.map(utf16));
        }
        let too_long = std::ffi::CString::new(vec![b'x'; 4096]).unwrap();
        assert!(library_path(&manifest, &too_long).is_none());
        assert!(library_path(&utf16("missing.json"), c"driver.dll").is_none());
    }

    #[test]
    fn initial_pose_keeps_the_first_largest_room_and_walking_eye_level() {
        let plan = json::Owned::from_bytes(br#"{"settings":{"cameraDefaults":{"eyeHeight":68}}}"#)
            .unwrap();
        let floor = json::Owned::from_bytes(br#"{"elevation":-22}"#).unwrap();
        let room = |x, area| Room {
            label: V { x, y: x + 1. },
            area,
            p: null_mut(),
            n: 0,
            tag: null_mut(),
            edges: null_mut(),
            standard_area: area,
            bounds: Bounds::default(),
        };
        let rooms = [room(0., 9.), room(2., 12.), room(10., 12.)];
        let room = initial_pose(plan.view(), floor.view(), &rooms, None, 60.);
        assert_eq!((room.base.x, room.base.y, room.base.z), (2., 38., 3.));
        let pos = V { x: 12., y: 17. };
        let walk = initial_pose(
            plan.view(),
            floor.view(),
            &rooms,
            Some((pos, 124., 0.5)),
            0.,
        );
        assert_eq!(
            (walk.base.x, walk.base.y, walk.base.z, walk.yaw),
            (12., 56., 17., 0.5)
        );
    }

    #[test]
    fn loss_of_tracking_cancels_teleport_without_moving_the_viewer() {
        for (held, expected) in [(None, 0.), (Some(true), 0.), (Some(false), 16.)] {
            let mut origin = HeadOrigin::default();
            let mut hand = Hand {
                selecting: true,
                valid: true,
                target: V3 {
                    x: 3.,
                    y: 10.,
                    z: 2.,
                },
                ..Default::default()
            };
            hand.buttons(&mut origin, V3::default(), 6., 0., None, held);
            assert_eq!(origin.base.y, expected);
            assert!(!hand.valid);
            assert_eq!(hand.selecting, held == Some(true));
            hand.buttons(&mut origin, V3::default(), 6., 0., None, Some(false));
            assert_eq!(origin.base.y, expected);
        }
    }

    #[test]
    fn grip_only_turns_on_a_new_press_and_keeps_the_head_in_place() {
        let mut origin = HeadOrigin::default();
        let mut hand = Hand::default();
        let head = V3 {
            x: 1.,
            y: 2.,
            z: 3.,
        };
        let q = [0., 0., 0., 1.];
        let eye = view_from_pose(origin, head, q).eye;
        for (held, yaw) in [
            (Some(true), 0.5),
            (Some(true), 0.5),
            (None, 0.5),
            (Some(true), 1.0),
        ] {
            hand.buttons(&mut origin, head, 0., 0.5, held, None);
            let result = view_from_pose(origin, head, q);
            assert_eq!(origin.yaw, yaw);
            assert!((eye.x - result.eye.x).abs() < 1e-10 && (eye.z - result.eye.z).abs() < 1e-10);
            assert_eq!(eye.y, result.eye.y);
        }
    }

    #[test]
    fn failed_session_changes_are_inactive() {
        let never = || panic!("unexpected session callback");
        assert_eq!(
            next_session_state(XR_SESSION_STATE_READY, 0, || false, never),
            (XR_FAILURE, 0)
        );
        assert_eq!(
            next_session_state(XR_SESSION_STATE_STOPPING, 1, never, || false),
            (XR_FAILURE, 0)
        );
        assert_eq!(
            next_session_state(XR_SESSION_STATE_LOSS_PENDING, 1, never, never),
            (XR_CLOSE, 0)
        );
        assert_eq!(
            next_session_state(XR_SESSION_STATE_READY, 1, never, never),
            (XR_KEEP, 1)
        );
    }
}
