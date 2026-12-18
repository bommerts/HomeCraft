use crate::*;
use std::mem::transmute;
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

#[no_mangle]
pub unsafe extern "C" fn head_pose(origin: HeadOrigin, metres: V3, rotation: *mut f32) -> HeadView {
    // SAFETY: the caller supplies the four OpenXR quaternion components.
    view_from_pose(origin, metres, unsafe {
        rotation.cast::<[f32; 4]>().read()
    })
}

fn translated_base(yaw: f64, mut metres: V3, floor: V3) -> V3 {
    metres.y = 0.0;
    plus(floor, turn(times(metres, -INCHES_PER_METRE), yaw))
}

#[no_mangle]
pub unsafe extern "C" fn head_teleport(origin: *mut HeadOrigin, metres: V3, floor: V3) {
    (*origin).base = translated_base((*origin).yaw, metres, floor);
}

#[no_mangle]
pub unsafe extern "C" fn head_turn(origin: *mut HeadOrigin, mut metres: V3, angle: f64) {
    metres.y = 0.0;
    let floor = plus(
        (*origin).base,
        turn(times(metres, INCHES_PER_METRE), (*origin).yaw),
    );
    let yaw = remainder((*origin).yaw + angle, std::f64::consts::TAU);
    (*origin).yaw = yaw;
    (*origin).base = translated_base(yaw, metres, floor);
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

// Publish a table only after every entry has been resolved. Each field's
// name determines the symbol, so the call sites cannot mix up addresses.
macro_rules! function_table {
    ($table:ident, $prefix:literal, { $($field:ident: $ty:ty,)* }) => {
        #[derive(Clone, Copy)]
        struct $table {
            $($field: $ty,)*
        }
        impl $table {
            /// The resolver must supply the named API with the declared ABI.
            /// Its module and context must stay live while the table is used.
            unsafe fn load(mut resolve: impl FnMut(*mut i8) -> Option<*mut c_void>) -> Option<Self> {
                Some(Self {
                    $($field: {
                        let symbol = concat!($prefix, stringify!($field), "\0");
                        let address = resolve(symbol.as_ptr().cast_mut().cast())?;
                        if address.is_null() { return None; }
                        // SAFETY: the resolver contract ties this address to this signature.
                        unsafe { transmute::<*mut c_void, $ty>(address) }
                    },)*
                })
            }
        }
    };
}

function_table!(Graphics, "gl", {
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
});

function_table!(Runtime, "xr", {
    GetSystem: unsafe extern "C" fn(*mut c_void, *mut XrSystemGetInfo, *mut u64) -> i32,
    GetOpenGLGraphicsRequirementsKHR: unsafe extern "C" fn(*mut c_void, u64, *mut XrGraphicsRequirementsOpenGLKHR) -> i32,
    CreateSession: unsafe extern "C" fn(*mut c_void, *mut XrSessionCreateInfo, *mut *mut c_void) -> i32,
    DestroySession: unsafe extern "C" fn(*mut c_void) -> i32,
    CreateReferenceSpace: unsafe extern "C" fn(*mut c_void, *mut XrReferenceSpaceCreateInfo, *mut *mut c_void) -> i32,
    EnumerateViewConfigurationViews: unsafe extern "C" fn(*mut c_void, u64, i32, u32, *mut u32, *mut XrViewConfigurationView) -> i32,
    EnumerateSwapchainFormats: unsafe extern "C" fn(*mut c_void, u32, *mut u32, *mut i64) -> i32,
    CreateSwapchain: unsafe extern "C" fn(*mut c_void, *mut XrSwapchainCreateInfo, *mut *mut c_void) -> i32,
    EnumerateSwapchainImages: unsafe extern "C" fn(*mut c_void, u32, *mut u32, *mut XrSwapchainImageBaseHeader) -> i32,
    AcquireSwapchainImage: unsafe extern "C" fn(*mut c_void, *mut XrSwapchainImageAcquireInfo, *mut u32) -> i32,
    WaitSwapchainImage: unsafe extern "C" fn(*mut c_void, *mut XrSwapchainImageWaitInfo) -> i32,
    ReleaseSwapchainImage: unsafe extern "C" fn(*mut c_void, *mut XrSwapchainImageReleaseInfo) -> i32,
    BeginSession: unsafe extern "C" fn(*mut c_void, *mut XrSessionBeginInfo) -> i32,
    EndSession: unsafe extern "C" fn(*mut c_void) -> i32,
    RequestExitSession: unsafe extern "C" fn(*mut c_void) -> i32,
    WaitFrame: unsafe extern "C" fn(*mut c_void, *mut XrFrameWaitInfo, *mut XrFrameState) -> i32,
    BeginFrame: unsafe extern "C" fn(*mut c_void, *mut XrFrameBeginInfo) -> i32,
    EndFrame: unsafe extern "C" fn(*mut c_void, *mut XrFrameEndInfo) -> i32,
    LocateViews: unsafe extern "C" fn(*mut c_void, *mut XrViewLocateInfo, *mut XrViewState, u32, *mut u32, *mut XrView) -> i32,
    PollEvent: unsafe extern "C" fn(*mut c_void, *mut XrEventDataBuffer) -> i32,
    StringToPath: unsafe extern "C" fn(*mut c_void, *mut i8, *mut u64) -> i32,
    CreateActionSet: unsafe extern "C" fn(*mut c_void, *mut XrActionSetCreateInfo, *mut *mut c_void) -> i32,
    CreateAction: unsafe extern "C" fn(*mut c_void, *mut XrActionCreateInfo, *mut *mut c_void) -> i32,
    SuggestInteractionProfileBindings: unsafe extern "C" fn(*mut c_void, *mut XrInteractionProfileSuggestedBinding) -> i32,
    CreateActionSpace: unsafe extern "C" fn(*mut c_void, *mut XrActionSpaceCreateInfo, *mut *mut c_void) -> i32,
    AttachSessionActionSets: unsafe extern "C" fn(*mut c_void, *mut XrSessionActionSetsAttachInfo) -> i32,
    SyncActions: unsafe extern "C" fn(*mut c_void, *mut XrActionsSyncInfo) -> i32,
    GetActionStateBoolean: unsafe extern "C" fn(*mut c_void, *mut XrActionStateGetInfo, *mut XrActionStateBoolean) -> i32,
    GetActionStatePose: unsafe extern "C" fn(*mut c_void, *mut XrActionStateGetInfo, *mut XrActionStatePose) -> i32,
    LocateSpace: unsafe extern "C" fn(*mut c_void, *mut c_void, i64, *mut XrSpaceLocation) -> i32,
});

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Eye {
    pub chain: *mut c_void,
    pub images: [XrSwapchainImageOpenGLKHR; 16],
    pub count: u32,
    pub buffer: u32,
    pub depth: u32,
    pub width: i32,
    pub height: i32,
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
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Viewer {
    pub module: *mut c_void,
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
    pub eyes: [Eye; 2],
    pub hands: [Hand; 2],
    pub origin: HeadOrigin,
    pub lift: f64,
    pub running: i32,
    pub focused: bool,
    pub input: bool,
    pub in_frame: bool,
}
impl Viewer {
    fn runtime(&self) -> &Runtime {
        self.xr
            .as_ref()
            .expect("OpenXR functions loaded before session setup")
    }
    fn graphics(&self) -> &Graphics {
        self.gl
            .as_ref()
            .expect("OpenGL functions loaded before eye setup")
    }
}

static mut vr: Viewer = unsafe { zeroed::<Viewer>() };
unsafe fn transform(pose: XrPosef) -> HeadView {
    let q = pose.orientation;
    view_from_pose(vr.origin, location(pose.position), [q.x, q.y, q.z, q.w])
}

unsafe fn initial_pose() {
    vr.origin = HeadOrigin {
        base: V3 {
            x: 0.0f64,
            y: grade_height(plan()),
            z: 240.0f64,
        },
        yaw: 0.0f64,
    };
    if app.view == WALK_VIEW {
        let height: f64 = number(
            camera_defaults(plan()),
            c"eyeHeight".as_ptr().cast_mut(),
            60.0f64,
        );
        vr.origin = HeadOrigin {
            base: V3 {
                x: app.target.x,
                y: app.eye - height,
                z: app.target.y,
            },
            yaw: app.yaw,
        };
    } else if app.faces.n != 0 {
        let mut room: *mut Room = app.faces.room;
        {
            let mut i: i32 = 1;
            while i < app.faces.n {
                if (*app.faces.room.offset(i as isize)).area > (*room).area {
                    room = app.faces.room.offset(i as isize);
                }
                i += 1;
            }
        }
        vr.origin = HeadOrigin {
            base: V3 {
                x: (*room).label.x,
                y: num(floor_data(), c"elevation".as_ptr().cast_mut()),
                z: (*room).label.y,
            },
            yaw: (-3.141592653589793f64) / 2.0f64,
        };
    }
    vr.origin.base.y += vr.lift;
}

unsafe fn load_runtime() -> bool {
    vr.module = LoadLibraryExW(
        wide_ptr!("openxr_loader.dll"),
        null_mut::<c_void>(),
        (2048 | 512) as u32,
    );
    if !vr.module.is_null() {
        let mut proc: *mut c_void =
            GetProcAddress(vr.module, c"xrGetInstanceProcAddr".as_ptr().cast_mut());
        // SAFETY: the loader exports the OpenXR entry point under this name.
        vr.get = transmute::<*mut c_void, Option<GetProc>>(proc);
        return vr.get.is_some();
    }
    let mut manifest: [u16; 4096] = [0; 4096];
    let mut file: [u16; 4096] = [0; 4096];
    let mut absolute: [u16; 8192] = [0; 8192];
    let mut size: u32 = (size_of::<[u16; 4096]>() as u32);
    if (RegGetValueW(
        ((2147483650u32 as i32) as u64) as *mut c_void,
        wide_ptr!("SOFTWARE\\Khronos\\OpenXR\\1"),
        wide_ptr!("ActiveRuntime"),
        2u32,
        null_mut::<u32>(),
        (&raw mut manifest as *mut u16) as *mut c_void,
        &raw mut size,
    ) != 0
        || (manifest[1] as i32) != (58u16 as i32))
    {
        return false;
    }
    let doc: *mut Json = read_plan(&raw mut manifest as *mut u16);
    let runtime: *mut Json = get(doc, c"runtime".as_ptr().cast_mut());
    let name: *mut i8 = text(
        get(runtime, c"functions".as_ptr().cast_mut()),
        c"xrNegotiateLoaderRuntimeInterface".as_ptr().cast_mut(),
    );
    let valid: bool = (MultiByteToWideChar(
        65001u32,
        8u32,
        text(runtime, c"library_path".as_ptr().cast_mut()),
        -1i32,
        &raw mut file as *mut u16,
        ((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32),
    ) > 1);
    let slash: *mut u16 = wcsrchr(&raw mut manifest as *mut u16, 92u16);
    if !slash.is_null() {
        (*slash.offset(1isize)) = 0u16;
    }
    if (valid as i32) != 0 && (file[1] as i32) == (58u16 as i32) {
        wcscpy(&raw mut absolute as *mut u16, &raw mut file as *mut u16);
    } else if (valid as i32) != 0
        && !slash.is_null()
        && (*(&raw mut file as *mut u16) as i32) != (92u16 as i32)
        && (*(&raw mut file as *mut u16) as i32) != (47u16 as i32)
    {
        swprintf(
            &raw mut absolute as *mut u16,
            (((size_of::<[u16; 8192]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls%ls"),
            &raw mut manifest as *mut u16,
            &raw mut file as *mut u16,
        );
    }
    if (*(&raw mut absolute as *mut u16)) != 0 {
        vr.module = LoadLibraryExW(
            &raw mut absolute as *mut u16,
            null_mut::<c_void>(),
            (256 | 2048) as u32,
        );
    }
    let mut proc: *mut c_void = (if !vr.module.is_null() {
        GetProcAddress(
            vr.module,
            if (*name as i32) != 0 {
                name
            } else {
                c"xrNegotiateLoaderRuntimeInterface".as_ptr().cast_mut()
            },
        )
    } else {
        null_mut::<c_void>()
    });
    drop(doc);
    if proc.is_null() {
        return false;
    }
    // SAFETY: the manifest identifies the runtime negotiation entry point.
    let negotiate = transmute::<
        *mut c_void,
        unsafe extern "C" fn(*mut XrNegotiateLoaderInfo, *mut XrNegotiateRuntimeRequest) -> i32,
    >(proc);
    let mut loader: XrNegotiateLoaderInfo = XrNegotiateLoaderInfo {
        structType: XR_LOADER_INTERFACE_STRUCT_LOADER_INFO,
        structVersion: 1u32,
        structSize: size_of::<XrNegotiateLoaderInfo>(),
        minInterfaceVersion: 1u32,
        maxInterfaceVersion: 1u32,
        minApiVersion: 1u64 << 48,
        maxApiVersion: ((1u64 << 48) | (4294967295u32 as u64)),
    };
    let mut request: XrNegotiateRuntimeRequest = XrNegotiateRuntimeRequest {
        structType: XR_LOADER_INTERFACE_STRUCT_RUNTIME_REQUEST,
        structVersion: 1u32,
        structSize: size_of::<XrNegotiateRuntimeRequest>(),
        ..Default::default()
    };
    if negotiate(&raw mut loader, &raw mut request) < 0
        || request.runtimeInterfaceVersion != 1u32
        || request.getInstanceProcAddr.is_null()
    {
        return false;
    }
    // SAFETY: the negotiated interface version provides the OpenXR resolver.
    vr.get = Some(transmute::<*mut c_void, GetProc>(
        request.getInstanceProcAddr,
    ));
    return true;
}

unsafe fn runtime_instance() -> bool {
    let mut extension: *mut i8 = c"XR_KHR_opengl_enable".as_ptr().cast_mut();
    let mut info: XrInstanceCreateInfo = XrInstanceCreateInfo {
        type_: XR_TYPE_INSTANCE_CREATE_INFO,
        enabledExtensionCount: 1u32,
        enabledExtensionNames: &raw mut extension,
        ..Default::default()
    };
    strcpy(
        &raw mut info.applicationInfo.applicationName as *mut i8,
        c"Open Architect".as_ptr().cast_mut(),
    );
    info.applicationInfo.apiVersion = 1u64 << 48;
    let Some(get) = vr.get else {
        return false;
    };
    let lookup = |instance, name| {
        let mut proc = null_mut();
        (get(instance, name, &raw mut proc) >= 0 && !proc.is_null()).then_some(proc)
    };
    let Some(proc) = lookup(null_mut(), c"xrCreateInstance".as_ptr().cast_mut()) else {
        return false;
    };
    // SAFETY: these two names are fixed by the OpenXR instance API.
    let create = transmute::<*mut c_void, CreateInstance>(proc);
    if create(&raw mut info, &raw mut vr.instance) < 0 {
        return false;
    }
    let instance = vr.instance;
    let Some(proc) = lookup(instance, c"xrDestroyInstance".as_ptr().cast_mut()) else {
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

unsafe fn graphics(resolve: Resolve) -> bool {
    let mut req: XrGraphicsRequirementsOpenGLKHR = XrGraphicsRequirementsOpenGLKHR {
        type_: XR_TYPE_GRAPHICS_REQUIREMENTS_OPENGL_KHR,
        ..Default::default()
    };
    if (vr.runtime().GetOpenGLGraphicsRequirementsKHR)(vr.instance, vr.system, &raw mut req) < 0 {
        return false;
    }
    if (if !app.rc.is_null() {
        wglMakeCurrent(app.dc, app.rc)
    } else {
        (init_gl(GetDC(app.gl), false) as i32)
    }) == 0
    {
        if app.rc.is_null() {
            release_gl();
        }
        return false;
    }
    let version: *mut i8 = glGetString(7938u32) as *mut i8;
    let mut major: u32 = 0u32;
    let mut minor: u32 = 0u32;
    if (version.is_null()
        || sscanf(
            version,
            c"%u.%u".as_ptr().cast_mut(),
            &raw mut major,
            &raw mut minor,
        ) != 2
        || (((major as u64) << 48) | ((minor as u64) << 32)) < req.minApiVersionSupported)
    {
        return false;
    }
    vr.gl = Graphics::load(|name| {
        let p = resolve(name);
        // WGL can report missing functions using small integers or -1.
        valid_gl_address(p).then_some(p)
    });
    if vr.gl.is_none() {
        return false;
    }
    let mut binding: XrGraphicsBindingOpenGLWin32KHR = XrGraphicsBindingOpenGLWin32KHR {
        type_: XR_TYPE_GRAPHICS_BINDING_OPENGL_WIN32_KHR,
        next: null_mut::<c_void>(),
        hDC: app.dc,
        hGLRC: app.rc,
    };
    let mut info: XrSessionCreateInfo = XrSessionCreateInfo {
        type_: XR_TYPE_SESSION_CREATE_INFO,
        next: &raw mut binding as *mut c_void,
        createFlags: 0u64,
        systemId: vr.system,
    };
    if (vr.runtime().CreateSession)(vr.instance, &raw mut info, &raw mut vr.session) < 0 {
        return false;
    }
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
        vr.lift = number(
            camera_defaults(plan()),
            c"eyeHeight".as_ptr().cast_mut(),
            60.0f64,
        );
    }
    initial_pose();
    return true;
}

unsafe fn init_eyes() -> bool {
    let mut views: [XrViewConfigurationView; 2] = [
        XrViewConfigurationView {
            type_: XR_TYPE_VIEW_CONFIGURATION_VIEW,
            ..Default::default()
        },
        XrViewConfigurationView {
            type_: XR_TYPE_VIEW_CONFIGURATION_VIEW,
            ..Default::default()
        },
    ];
    let mut count: u32 = 0u32;
    if ((vr.runtime().EnumerateViewConfigurationViews)(
        vr.instance,
        vr.system,
        XR_VIEW_CONFIGURATION_TYPE_PRIMARY_STEREO,
        2u32,
        &raw mut count,
        &raw mut views as *mut XrViewConfigurationView,
    ) < 0
        || count != 2u32)
    {
        return false;
    }
    let mut formats: [i64; 128] = [0; 128];
    let mut format: i64 = 0i64;
    if ((vr.runtime().EnumerateSwapchainFormats)(
        vr.session,
        (((size_of::<[i64; 128]>() / size_of::<i64>()) as i32) as u32),
        &raw mut count,
        &raw mut formats as *mut i64,
    ) < 0
        || count > (((size_of::<[i64; 128]>() / size_of::<i64>()) as i32) as u32))
    {
        return false;
    }
    {
        let mut i: u32 = 0u32;
        while i < count {
            if formats[i as usize] == (SRGB8_ALPHA8 as i64)
                || (format == 0 && formats[i as usize] == 32856i64)
            {
                format = formats[i as usize];
            }
            i += 1;
        }
    }
    if format == 0 {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let eye: *mut Eye = (&raw mut vr.eyes as *mut Eye).offset(i as isize);
                (*eye).width = clamp(
                    views[i as usize].recommendedImageRectWidth as f64,
                    1.0f64,
                    4096.0f64,
                ) as i32;
                (*eye).height = clamp(
                    views[i as usize].recommendedImageRectHeight as f64,
                    1.0f64,
                    4096.0f64,
                ) as i32;
                let mut info: XrSwapchainCreateInfo = XrSwapchainCreateInfo {
                    type_: XR_TYPE_SWAPCHAIN_CREATE_INFO,
                    next: null_mut::<c_void>(),
                    createFlags: 0u64,
                    usageFlags: 1u64,
                    format: format,
                    sampleCount: 1u32,
                    width: (*eye).width as u32,
                    height: (*eye).height as u32,
                    faceCount: 1u32,
                    arraySize: 1u32,
                    mipCount: 1u32,
                };
                if (vr.runtime().CreateSwapchain)(vr.session, &raw mut info, &raw mut (*eye).chain)
                    < 0
                {
                    return false;
                }
                {
                    let mut j: i32 = 0;
                    while (j
                        < ((size_of::<[XrSwapchainImageOpenGLKHR; 16]>()
                            / size_of::<XrSwapchainImageOpenGLKHR>())
                            as i32))
                    {
                        (*eye).images[j as usize].type_ = XR_TYPE_SWAPCHAIN_IMAGE_OPENGL_KHR;
                        j += 1;
                    }
                }
                if ((vr.runtime().EnumerateSwapchainImages)(
                    (*eye).chain,
                    (((size_of::<[XrSwapchainImageOpenGLKHR; 16]>()
                        / size_of::<XrSwapchainImageOpenGLKHR>()) as i32)
                        as u32),
                    &raw mut (*eye).count,
                    (&raw mut (*eye).images as *mut XrSwapchainImageOpenGLKHR)
                        as *mut XrSwapchainImageBaseHeader,
                ) < 0
                    || (*eye).count == 0
                    || (*eye).count
                        > (((size_of::<[XrSwapchainImageOpenGLKHR; 16]>()
                            / size_of::<XrSwapchainImageOpenGLKHR>())
                            as i32) as u32))
                {
                    return false;
                }
                (vr.graphics().GenFramebuffers)(1, &raw mut (*eye).buffer);
                (vr.graphics().GenRenderbuffers)(1, &raw mut (*eye).depth);
                if (*eye).depth == 0 || (*eye).buffer == 0 {
                    return false;
                }
                (vr.graphics().BindRenderbuffer)(RB as u32, (*eye).depth);
                (vr.graphics().RenderbufferStorage)(
                    RB as u32,
                    DEPTH24 as u32,
                    (*eye).width,
                    (*eye).height,
                );
                (vr.graphics().BindRenderbuffer)(RB as u32, 0u32);
                (vr.graphics().BindFramebuffer)(FB as u32, (*eye).buffer);
                (vr.graphics().FramebufferRenderbuffer)(
                    FB as u32,
                    DEPTH as u32,
                    RB as u32,
                    (*eye).depth,
                );
                (vr.graphics().BindFramebuffer)(FB as u32, 0u32);
            }
            i += 1;
        }
    }
    return true;
}

const HAND_PATH: [*mut i8; 2] = [
    c"/user/hand/left".as_ptr().cast_mut(),
    c"/user/hand/right".as_ptr().cast_mut(),
];
unsafe fn action(dest: *mut *mut c_void, type_: i32, name: *mut i8, label: *mut i8) -> bool {
    let mut paths: [u64; 2] = [vr.hands[0].path, vr.hands[1].path];
    let mut info: XrActionCreateInfo = XrActionCreateInfo {
        type_: XR_TYPE_ACTION_CREATE_INFO,
        actionType: type_,
        countSubactionPaths: 2u32,
        subactionPaths: &raw mut paths as *mut u64,
        ..Default::default()
    };
    strcpy(&raw mut info.actionName as *mut i8, name);
    strcpy(&raw mut info.localizedActionName as *mut i8, label);
    return (vr.runtime().CreateAction)(vr.actions, &raw mut info, dest) >= 0;
}

unsafe fn suggest(profile: *mut i8, trigger: *mut i8, grip: *mut i8) -> bool {
    let mut path: u64 = 0;
    if (vr.runtime().StringToPath)(vr.instance, profile, &raw mut path) < 0 {
        return false;
    }
    let mut list: [XrActionSuggestedBinding; 6] = [XrActionSuggestedBinding::default(); 6];
    let mut n: u32 = 0u32;
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let mut parts: [*mut i8; 3] = [c"aim/pose".as_ptr().cast_mut(), trigger, grip];
                let mut actions: [*mut c_void; 3] = [vr.aim, vr.select, vr.squeeze];
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                        if !parts[j as usize].is_null() {
                            let mut name: [i8; 128] = [0; 128];
                            snprintf(
                                &raw mut name as *mut i8,
                                size_of::<[i8; 128]>(),
                                c"%s/input/%s".as_ptr().cast_mut(),
                                HAND_PATH[i as usize],
                                parts[j as usize],
                            );
                            list[n as usize].action = actions[j as usize];
                            if ((vr.runtime().StringToPath)(
                                vr.instance,
                                &raw mut name as *mut i8,
                                &raw mut list[n as usize].binding,
                            ) < 0)
                            {
                                return false;
                            }
                            n += 1;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let mut info: XrInteractionProfileSuggestedBinding = XrInteractionProfileSuggestedBinding {
        type_: XR_TYPE_INTERACTION_PROFILE_SUGGESTED_BINDING,
        next: null_mut::<c_void>(),
        interactionProfile: path,
        countSuggestedBindings: n,
        suggestedBindings: &raw mut list as *mut XrActionSuggestedBinding,
    };
    return (vr.runtime().SuggestInteractionProfileBindings)(vr.instance, &raw mut info) >= 0;
}

unsafe fn controllers() -> bool {
    let mut info: XrActionSetCreateInfo = XrActionSetCreateInfo {
        type_: XR_TYPE_ACTION_SET_CREATE_INFO,
        next: null_mut::<c_void>(),
        actionSetName: [
            109i8, 111, 118, 101, 109, 101, 110, 116, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        localizedActionSetName: [
            77i8, 111, 118, 101, 109, 101, 110, 116, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        ..Default::default()
    };
    if (vr.runtime().CreateActionSet)(vr.instance, &raw mut info, &raw mut vr.actions) < 0 {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < 2 {
            if ((vr.runtime().StringToPath)(
                vr.instance,
                HAND_PATH[i as usize],
                &raw mut vr.hands[i as usize].path,
            ) < 0)
            {
                return false;
            }
            i += 1;
        }
    }
    if !action(
        &raw mut vr.aim,
        XR_ACTION_TYPE_POSE_INPUT,
        c"aim".as_ptr().cast_mut(),
        c"Point".as_ptr().cast_mut(),
    ) || !action(
        &raw mut vr.select,
        XR_ACTION_TYPE_BOOLEAN_INPUT,
        c"teleport".as_ptr().cast_mut(),
        c"Teleport".as_ptr().cast_mut(),
    ) || !action(
        &raw mut vr.squeeze,
        XR_ACTION_TYPE_BOOLEAN_INPUT,
        c"turn".as_ptr().cast_mut(),
        c"Turn".as_ptr().cast_mut(),
    ) {
        return false;
    }
    let mut ok: bool = suggest(
        c"/interaction_profiles/khr/simple_controller"
            .as_ptr()
            .cast_mut(),
        c"select/click".as_ptr().cast_mut(),
        null_mut::<i8>(),
    );
    {
        let place = &raw mut ok;
        *place = ((*place as i32)
            | (suggest(
                c"/interaction_profiles/oculus/touch_controller"
                    .as_ptr()
                    .cast_mut(),
                c"trigger/value".as_ptr().cast_mut(),
                c"squeeze/value".as_ptr().cast_mut(),
            ) as i32))
            != 0;
        *place
    };
    {
        let place = &raw mut ok;
        *place = ((*place as i32)
            | (suggest(
                c"/interaction_profiles/valve/index_controller"
                    .as_ptr()
                    .cast_mut(),
                c"trigger/click".as_ptr().cast_mut(),
                c"squeeze/value".as_ptr().cast_mut(),
            ) as i32))
            != 0;
        *place
    };
    {
        let place = &raw mut ok;
        *place = ((*place as i32)
            | (suggest(
                c"/interaction_profiles/microsoft/motion_controller"
                    .as_ptr()
                    .cast_mut(),
                c"trigger/value".as_ptr().cast_mut(),
                c"squeeze/click".as_ptr().cast_mut(),
            ) as i32))
            != 0;
        *place
    };
    {
        let place = &raw mut ok;
        *place = ((*place as i32)
            | (suggest(
                c"/interaction_profiles/htc/vive_controller"
                    .as_ptr()
                    .cast_mut(),
                c"trigger/click".as_ptr().cast_mut(),
                c"squeeze/click".as_ptr().cast_mut(),
            ) as i32))
            != 0;
        *place
    };
    if !ok {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let mut space: XrActionSpaceCreateInfo = XrActionSpaceCreateInfo {
                    type_: XR_TYPE_ACTION_SPACE_CREATE_INFO,
                    next: null_mut::<c_void>(),
                    action: vr.aim,
                    subactionPath: vr.hands[i as usize].path,
                    ..Default::default()
                };
                space.poseInActionSpace.orientation.w = 1.0f32;
                if ((vr.runtime().CreateActionSpace)(
                    vr.session,
                    &raw mut space,
                    &raw mut vr.hands[i as usize].space,
                ) < 0)
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    let mut set: XrSessionActionSetsAttachInfo = XrSessionActionSetsAttachInfo {
        type_: XR_TYPE_SESSION_ACTION_SETS_ATTACH_INFO,
        next: null_mut::<c_void>(),
        countActionSets: 1u32,
        actionSets: &raw mut vr.actions,
    };
    return (vr.runtime().AttachSessionActionSets)(vr.session, &raw mut set) >= 0;
}

unsafe fn pressed(hand: *mut Hand, act: *mut c_void) -> i32 {
    let mut info: XrActionStateGetInfo = XrActionStateGetInfo {
        type_: XR_TYPE_ACTION_STATE_GET_INFO,
        next: null_mut::<c_void>(),
        action: act,
        subactionPath: (*hand).path,
    };
    let mut button: XrActionStateBoolean = XrActionStateBoolean {
        type_: XR_TYPE_ACTION_STATE_BOOLEAN,
        ..Default::default()
    };
    if (vr.runtime().GetActionStateBoolean)(vr.session, &raw mut info, &raw mut button) < 0
        || button.isActive == 0
    {
        return -1i32;
    }
    return (button.currentState != 0u32) as i32;
}

unsafe fn poll_hands(time: i64, head: V3) {
    let mut set: XrActiveActionSet = XrActiveActionSet {
        actionSet: vr.actions,
        subactionPath: 0u64,
    };
    let mut sync: XrActionsSyncInfo = XrActionsSyncInfo {
        type_: XR_TYPE_ACTIONS_SYNC_INFO,
        next: null_mut::<c_void>(),
        countActiveActionSets: 1u32,
        activeActionSets: &raw mut set,
    };
    let active: bool = ((vr.focused as i32) != 0
        && (vr.input as i32) != 0
        && (vr.runtime().SyncActions)(vr.session, &raw mut sync) == 0);
    {
        let mut i: i32 = 0;
        'cycle1: while i < 2 {
            {
                let hand: *mut Hand = (&raw mut vr.hands as *mut Hand).offset(i as isize);
                let squeeze: i32 = if (active as i32) != 0 {
                    pressed(hand, vr.squeeze)
                } else {
                    (-1i32)
                };
                if squeeze == 1 && !(*hand).turning {
                    head_turn(
                        &raw mut vr.origin,
                        head,
                        if i != 0 {
                            ((-3.141592653589793f64) / 4.0f64)
                        } else {
                            (3.141592653589793f64 / 4.0f64)
                        },
                    );
                }
                (*hand).turning = squeeze == 1;
                let select: i32 = if (active as i32) != 0 {
                    pressed(hand, vr.select)
                } else {
                    (-1i32)
                };
                if select == 0 && ((*hand).selecting as i32) != 0 && ((*hand).valid as i32) != 0 {
                    let mut target: V3 = (*hand).target;
                    target.y += vr.lift;
                    head_teleport(&raw mut vr.origin, head, target);
                }
                (*hand).selecting = select == 1;
                (*hand).valid = false;
                (*hand).ray = V3::default();
                if !(*hand).selecting {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut info: XrActionStateGetInfo = XrActionStateGetInfo {
                    type_: XR_TYPE_ACTION_STATE_GET_INFO,
                    next: null_mut::<c_void>(),
                    action: vr.aim,
                    subactionPath: (*hand).path,
                };
                let mut aim: XrActionStatePose = XrActionStatePose {
                    type_: XR_TYPE_ACTION_STATE_POSE,
                    ..Default::default()
                };
                let mut pos: XrSpaceLocation = XrSpaceLocation {
                    type_: XR_TYPE_SPACE_LOCATION,
                    ..Default::default()
                };
                if (vr.runtime().GetActionStatePose)(vr.session, &raw mut info, &raw mut aim) < 0
                    || aim.isActive == 0
                    || (vr.runtime().LocateSpace)((*hand).space, vr.world, time, &raw mut pos) < 0
                    || (pos.locationFlags & 3u64) != 3u64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let view: HeadView = transform(pos.pose);
                (*hand).ray = view.eye;
                (*hand).valid = walk_surface(view.eye, view.forward, &raw mut (*hand).target);
                if !(*hand).valid {
                    (*hand).target = plus(view.eye, times(view.forward, 160.0f64));
                }
            }
            i += 1;
        }
    }
}

unsafe fn marker() {
    glPushAttrib(((8192 | 4) | 1) as u32);
    glDisable(2896u32);
    glDisable(3553u32);
    glLineWidth(2.0f32);
    {
        let mut i: i32 = 0;
        'cycle1: while i < 2 {
            {
                let hand: *mut Hand = (&raw mut vr.hands as *mut Hand).offset(i as isize);
                if !(*hand).selecting || dot3((*hand).ray, (*hand).ray) < 0.001f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let p: V3 = (*hand).target;
                if (*hand).valid {
                    glColor3ub(36u8, 190u8, 255u8);
                } else {
                    glColor3ub(220u8, 220u8, 220u8);
                }
                glBegin(1u32);
                glVertex3d((*hand).ray.x, (*hand).ray.y, (*hand).ray.z);
                glVertex3d(p.x, p.y, p.z);
                glEnd();
                if (*hand).valid {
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
            i += 1;
        }
    }
    glPopAttrib();
}

unsafe fn submit_eye(
    eye: *mut Eye,
    view: *mut XrView,
    projection: *mut XrCompositionLayerProjectionView,
) -> bool {
    let mut image: u32 = 0;
    let mut acquire: XrSwapchainImageAcquireInfo = XrSwapchainImageAcquireInfo {
        type_: XR_TYPE_SWAPCHAIN_IMAGE_ACQUIRE_INFO,
        ..Default::default()
    };
    let mut wait: XrSwapchainImageWaitInfo = XrSwapchainImageWaitInfo {
        type_: XR_TYPE_SWAPCHAIN_IMAGE_WAIT_INFO,
        next: null_mut::<c_void>(),
        timeout: 9223372036854775807i64,
    };
    let mut release: XrSwapchainImageReleaseInfo = XrSwapchainImageReleaseInfo {
        type_: XR_TYPE_SWAPCHAIN_IMAGE_RELEASE_INFO,
        ..Default::default()
    };
    if (vr.runtime().AcquireSwapchainImage)((*eye).chain, &raw mut acquire, &raw mut image) < 0
        || (vr.runtime().WaitSwapchainImage)((*eye).chain, &raw mut wait) != 0
    {
        return false;
    }
    (vr.graphics().BindFramebuffer)(FB as u32, (*eye).buffer);
    if image < (*eye).count {
        (vr.graphics().FramebufferTexture2D)(
            FB as u32,
            COLOR0 as u32,
            3553u32,
            (*eye).images[image as usize].image,
            0,
        );
    }
    let ok: bool = (image < (*eye).count
        && (vr.graphics().CheckFramebufferStatus)(FB as u32) == (COMPLETE as u32));
    if ok {
        let mut head: HeadView = transform((*view).pose);
        head.left = tan((*view).fov.angleLeft as f64);
        head.right = tan((*view).fov.angleRight as f64);
        head.top = tan((*view).fov.angleUp as f64);
        head.down = tan((*view).fov.angleDown as f64);
        head.width = (*eye).width;
        head.height = (*eye).height;
        render_head(&raw mut head);
        marker();
        glFlush();
        (*projection) = XrCompositionLayerProjectionView {
            type_: XR_TYPE_COMPOSITION_LAYER_PROJECTION_VIEW,
            next: null_mut::<c_void>(),
            pose: (*view).pose,
            fov: (*view).fov,
            ..Default::default()
        };
        (*projection).subImage.swapchain = (*eye).chain;
        (*projection).subImage.imageRect.extent = XrExtent2Di {
            width: (*eye).width,
            height: (*eye).height,
        };
    }
    (vr.graphics().FramebufferTexture2D)(FB as u32, COLOR0 as u32, 3553u32, 0u32, 0);
    (vr.graphics().BindFramebuffer)(FB as u32, 0u32);
    return ((vr.runtime().ReleaseSwapchainImage)((*eye).chain, &raw mut release) >= 0
        && (ok as i32) != 0);
}

unsafe fn cancel_gestures() {
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let hand: *mut Hand = (&raw mut vr.hands as *mut Hand).offset(i as isize);
                (*hand).turning = {
                    let value = {
                        let value = false;
                        (*hand).valid = value;
                        value
                    };
                    (*hand).selecting = value;
                    value
                };
                (*hand).ray = V3::default();
            }
            i += 1;
        }
    }
}

unsafe fn stereo_frame() -> bool {
    let mut state: XrFrameState = XrFrameState {
        type_: XR_TYPE_FRAME_STATE,
        ..Default::default()
    };
    let mut wait: XrFrameWaitInfo = XrFrameWaitInfo {
        type_: XR_TYPE_FRAME_WAIT_INFO,
        ..Default::default()
    };
    let mut begin: XrFrameBeginInfo = XrFrameBeginInfo {
        type_: XR_TYPE_FRAME_BEGIN_INFO,
        ..Default::default()
    };
    if (vr.runtime().WaitFrame)(vr.session, &raw mut wait, &raw mut state) < 0
        || (vr.runtime().BeginFrame)(vr.session, &raw mut begin) < 0
    {
        return false;
    }
    let mut projection: [XrCompositionLayerProjectionView; 2] =
        [XrCompositionLayerProjectionView::default(); 2];
    let mut layer: XrCompositionLayerProjection = XrCompositionLayerProjection {
        type_: XR_TYPE_COMPOSITION_LAYER_PROJECTION,
        next: null_mut::<c_void>(),
        layerFlags: 0u64,
        space: vr.world,
        viewCount: 2u32,
        views: &raw mut projection as *mut XrCompositionLayerProjectionView,
    };
    let mut layers: [*mut XrCompositionLayerBaseHeader; 1] =
        [&raw mut layer as *mut XrCompositionLayerBaseHeader];
    let mut end: XrFrameEndInfo = XrFrameEndInfo {
        type_: XR_TYPE_FRAME_END_INFO,
        next: null_mut::<c_void>(),
        displayTime: state.predictedDisplayTime,
        environmentBlendMode: XR_ENVIRONMENT_BLEND_MODE_OPAQUE,
        layerCount: 0u32,
        layers: &raw mut layers as *mut *mut XrCompositionLayerBaseHeader,
    };
    let mut ok: bool = true;
    if state.shouldRender != 0 {
        let mut views: [XrView; 2] = [
            XrView {
                type_: XR_TYPE_VIEW,
                ..Default::default()
            },
            XrView {
                type_: XR_TYPE_VIEW,
                ..Default::default()
            },
        ];
        let mut count: u32 = 0u32;
        let mut tracking: XrViewState = XrViewState {
            type_: XR_TYPE_VIEW_STATE,
            ..Default::default()
        };
        let mut info: XrViewLocateInfo = XrViewLocateInfo {
            type_: XR_TYPE_VIEW_LOCATE_INFO,
            next: null_mut::<c_void>(),
            viewConfigurationType: XR_VIEW_CONFIGURATION_TYPE_PRIMARY_STEREO,
            displayTime: state.predictedDisplayTime,
            space: vr.world,
        };
        ok = ((vr.runtime().LocateViews)(
            vr.session,
            &raw mut info,
            &raw mut tracking,
            2u32,
            &raw mut count,
            &raw mut views as *mut XrView,
        ) >= 0
            && count == 2u32);
        if (ok as i32) != 0 && (tracking.viewStateFlags & 3u64) == 3u64 {
            let head: V3 = times(
                plus(
                    location(views[0].pose.position),
                    location(views[1].pose.position),
                ),
                0.5f64,
            );
            poll_hands(state.predictedDisplayTime, head);
            ok = (submit_eye(
                (&raw mut vr.eyes as *mut Eye).offset(0isize),
                (&raw mut views as *mut XrView).offset(0isize),
                (&raw mut projection as *mut XrCompositionLayerProjectionView).offset(0isize),
            ) as i32)
                != 0
                && (submit_eye(
                    (&raw mut vr.eyes as *mut Eye).offset(1isize),
                    (&raw mut views as *mut XrView).offset(1isize),
                    (&raw mut projection as *mut XrCompositionLayerProjectionView).offset(1isize),
                ) as i32)
                    != 0;
            if ok {
                end.layerCount = 1u32;
            }
        }
    }
    if end.layerCount == 0 {
        cancel_gestures();
    }
    return ((vr.runtime().EndFrame)(vr.session, &raw mut end) >= 0 && (ok as i32) != 0);
}

#[no_mangle]
pub unsafe extern "C" fn vr_active() -> bool {
    return !vr.session.is_null();
}

#[no_mangle]
pub unsafe extern "C" fn vr_stop() -> bool {
    if vr.module.is_null() && vr.get.is_none() && vr.session.is_null() {
        return false;
    }
    if !app.main.is_null() {
        KillTimer(app.main, 5u64);
    }
    if vr.running != 0 {
        (vr.runtime().RequestExitSession)(vr.session);
    }
    if !app.rc.is_null() && wglMakeCurrent(app.dc, app.rc) != 0 {
        {
            let mut i: i32 = 0;
            while i < 2 {
                {
                    let eye: *mut Eye = (&raw mut vr.eyes as *mut Eye).offset(i as isize);
                    if (*eye).buffer != 0 {
                        (vr.graphics().DeleteFramebuffers)(1, &raw mut (*eye).buffer);
                    }
                    if (*eye).depth != 0 {
                        (vr.graphics().DeleteRenderbuffers)(1, &raw mut (*eye).depth);
                    }
                }
                i += 1;
            }
        }
    }
    if !vr.session.is_null() {
        (vr.runtime().DestroySession)(vr.session);
    }
    if let Some(destroy) = vr.destroy {
        if !vr.instance.is_null() {
            destroy(vr.instance);
        }
    }
    if !vr.module.is_null() {
        FreeLibrary(vr.module);
    }
    vr = Viewer::default();
    app.rebuild = true;
    if !app.main.is_null() {
        redraw();
        update_ui();
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn session_event(
    session: *mut c_void,
    state: i32,
    running: *mut i32,
    begin: Option<unsafe extern "C" fn(*mut c_void, *mut XrSessionBeginInfo) -> i32>,
    end: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
) -> i32 {
    if running.is_null() {
        return XR_FAILURE;
    }
    let (result, active) = next_session_state(
        state,
        *running,
        || {
            let mut info = XrSessionBeginInfo {
                type_: XR_TYPE_SESSION_BEGIN_INFO,
                next: null_mut(),
                primaryViewConfigurationType: XR_VIEW_CONFIGURATION_TYPE_PRIMARY_STEREO,
            };
            begin.is_some_and(|start| start(session, &raw mut info) >= 0)
        },
        || {
            // Notify a reentrant stop request before calling the runtime.
            *running = 0;
            end.is_some_and(|stop| stop(session) >= 0)
        },
    );
    *running = active;
    result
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

#[no_mangle]
pub unsafe extern "C" fn vr_tick() {
    if vr.session.is_null() || (vr.in_frame as i32) != 0 || (app.printing as i32) != 0 {
        return;
    }
    vr.in_frame = true;
    let mut ok: bool = !app.rc.is_null() && wglMakeCurrent(app.dc, app.rc) != 0;
    'cycle1: while ok {
        let mut data: XrEventDataBuffer = XrEventDataBuffer {
            type_: XR_TYPE_EVENT_DATA_BUFFER,
            ..Default::default()
        };
        let r: i32 = (vr.runtime().PollEvent)(vr.instance, &raw mut data);
        if r == XR_EVENT_UNAVAILABLE {
            break 'cycle1;
        }
        if r < 0 || data.type_ == XR_TYPE_EVENT_DATA_INSTANCE_LOSS_PENDING {
            vr_stop();
            return;
        }
        if data.type_ != XR_TYPE_EVENT_DATA_SESSION_STATE_CHANGED {
            {
                continue 'cycle1;
            }
        }
        let mut event: XrEventDataSessionStateChanged = XrEventDataSessionStateChanged::default();
        memcpy(
            &raw mut event as *mut c_void,
            &raw mut data as *mut c_void,
            size_of::<XrEventDataSessionStateChanged>(),
        );
        if event.session != vr.session {
            {
                continue 'cycle1;
            }
        }
        let change: i32 = session_event(
            vr.session,
            event.state,
            &raw mut vr.running,
            Some(vr.runtime().BeginSession),
            Some(vr.runtime().EndSession),
        );
        if change == XR_CLOSE {
            vr_stop();
            return;
        }
        vr.focused = event.state == XR_SESSION_STATE_FOCUSED;
        if !vr.focused {
            cancel_gestures();
        }
        ok = change != XR_FAILURE;
    }
    if (ok as i32) != 0 && vr.running != 0 {
        ok = stereo_frame();
    }
    vr.in_frame = false;
    if !ok {
        vr_stop();
        notice(wide_ptr!(
            "The headset stopped displaying the model. Check its connection and OpenXR settings."
        ));
    }
}

#[no_mangle]
pub unsafe extern "C" fn vr_connect(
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
    if runtime.is_none() || !runtime_instance() {
        error = wide_ptr!("Start an OpenXR runtime with OpenGL support to use a VR headset.");
    } else if (vr.runtime().GetSystem)(vr.instance, &raw mut info, &raw mut vr.system) < 0 {
        error = wide_ptr!("No VR headset is available. Connect and start your headset.");
    } else if !resolve.is_some_and(|resolve| graphics(resolve)) || !init_eyes() {
        error = wide_ptr!("The headset could not use this Windows OpenGL graphics driver.");
    }
    if !error.is_null() {
        vr_stop();
    } else {
        vr.input = controllers();
    }
    return error;
}

#[no_mangle]
pub unsafe extern "C" fn vr_command(cmd: i32) -> bool {
    if cmd != CAM_VR {
        return false;
    }
    if vr_stop() {
        return true;
    }
    let loaded: bool = load_runtime();
    let mut error: *mut u16 =
        vr_connect(if loaded { vr.get } else { None }, Some(wglGetProcAddress));
    if error.is_null() && SetTimer(app.main, 5u64, 10u32, null_mut::<c_void>()) == 0 {
        error = wide_ptr!("Could not start the headset display.");
    }
    if !error.is_null() {
        vr_stop();
        notice(error);
        return true;
    }
    walk_stop();
    nav_reset();
    update_ui();
    SetWindowTextW(
        app.status,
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
