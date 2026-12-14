#include "desktop.h"
#include "xr_api.h"

/* Tracking is in metres in a right-handed space. Keep the plan in inches. */
#define INCHES_PER_METRE (1000.0 / 25.4)
#define API_1_0 (UINT64_C(1) << 48)

static V3 turn(V3 p, double yaw) {
    double c = cos(yaw), s = sin(yaw);
    return (V3){c * p.x + s * p.z, p.y, -s * p.x + c * p.z};
}
static V3 rotated_axis(V3 v0, const float q[4]) {
    V3 u = {q[0], q[1], q[2]}, t = times(normal3(u, v0), 2);
    return plus(v0, plus(times(t, q[3]), normal3(u, t)));
}
HeadView head_pose(HeadOrigin origin, V3 metres, const float rotation[4]) {
    V3 forward = rotated_axis((V3){0, 0, -1}, rotation), up = rotated_axis((V3){0, 1, 0}, rotation);
    return (HeadView){plus(origin.base, turn(times(metres, INCHES_PER_METRE), origin.yaw)),
                      normalized(turn(forward, origin.yaw)), normalized(turn(up, origin.yaw))};
}
void head_teleport(HeadOrigin *origin, V3 metres, V3 floor) {
    metres.y = 0;
    origin->base = plus(floor, turn(times(metres, -INCHES_PER_METRE), origin->yaw));
}
void head_turn(HeadOrigin *origin, V3 metres, double angle) {
    metres.y = 0;
    V3 floor = plus(origin->base, turn(times(metres, INCHES_PER_METRE), origin->yaw));
    origin->yaw = remainder(origin->yaw + angle, 2 * PI);
    head_teleport(origin, metres, floor);
}
static V3 location(XrVector3f p) {
    return (V3){p.x, p.y, p.z};
}

enum {
    FB = 0x8D40,
    RB = 0x8D41,
    COLOR0 = 0x8CE0,
    DEPTH = 0x8D00,
    COMPLETE = 0x8CD5,
    DEPTH24 = 0x81A6,
    SRGB8_ALPHA8 = 0x8C43
};
typedef struct {
    void(APIENTRY *GenFramebuffers)(GLsizei, GLuint *);
    void(APIENTRY *DeleteFramebuffers)(GLsizei, const GLuint *);
    void(APIENTRY *BindFramebuffer)(GLenum, GLuint);
    void(APIENTRY *FramebufferTexture2D)(GLenum, GLenum, GLenum, GLuint, GLint);
    void(APIENTRY *GenRenderbuffers)(GLsizei, GLuint *);
    void(APIENTRY *DeleteRenderbuffers)(GLsizei, const GLuint *);
    void(APIENTRY *BindRenderbuffer)(GLenum, GLuint);
    void(APIENTRY *RenderbufferStorage)(GLenum, GLenum, GLsizei, GLsizei);
    void(APIENTRY *FramebufferRenderbuffer)(GLenum, GLenum, GLenum, GLuint);
    GLenum(APIENTRY *CheckFramebufferStatus)(GLenum);
} Graphics;
typedef struct {
    XrSwapchain chain;
    XrSwapchainImageOpenGLKHR images[16];
    uint32_t count;
    GLuint buffer, depth;
    int width, height;
} Eye;
typedef struct {
    XrPath path;
    XrSpace space;
    bool turning, selecting, valid;
    V3 ray, target;
} Hand;
typedef struct {
    HMODULE module;
    PFN_xrGetInstanceProcAddr get;
#define PROC_MEMBER(n) PFN_xr##n n;
    XR_FUNCTIONS(PROC_MEMBER)
#undef PROC_MEMBER
    XrInstance instance;
    XrSystemId system;
    XrSession session;
    XrSpace world;
    XrActionSet actions;
    XrAction aim, select, squeeze;
    Graphics gl;
    Eye eyes[2];
    Hand hands[2];
    HeadOrigin origin;
    double lift;
    int running;
    bool focused, input, in_frame;
} Viewer;
static Viewer vr;

static HeadView transform(XrPosef pose) {
    XrQuaternionf q = pose.orientation;
    return head_pose(vr.origin, location(pose.position), (float[]){q.x, q.y, q.z, q.w});
}
static void initial_pose(void) {
    vr.origin = (HeadOrigin){{0, grade_height(plan()), 240}, 0};
    if (app.view == WALK_VIEW) {
        double height = number(camera_defaults(plan()), "eyeHeight", 60);
        // Playback and saved cameras can be on a different floor from the last walk.
        vr.origin = (HeadOrigin){{app.target.x, app.eye - height, app.target.y}, app.yaw};
    } else if (app.faces.n) {
        Room *room = app.faces.room;
        for (int i = 1; i < app.faces.n; i++)
            if (app.faces.room[i].area > room->area)
                room = app.faces.room + i;
        vr.origin = (HeadOrigin){{room->label.x, num(floor_data(), "elevation"), room->label.y}, -PI / 2};
    }
    vr.origin.base.y += vr.lift;
}
static bool load_runtime(void) {
    /* Prefer the system loader. With only a machine-registered runtime, use
       its manifest and negotiate the same interface, never the plan folder. */
    vr.module = LoadLibraryExW(L"openxr_loader.dll", NULL,
                               LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_APPLICATION_DIR);
    if (vr.module) {
        FARPROC proc = GetProcAddress(vr.module, "xrGetInstanceProcAddr");
        memcpy(&vr.get, &proc, sizeof proc);
        return vr.get != NULL;
    }
    wchar_t manifest[4096] = {0}, file[4096] = {0}, absolute[8192] = {0};
    DWORD size = sizeof manifest;
    if (RegGetValueW(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Khronos\\OpenXR\\1", L"ActiveRuntime", RRF_RT_REG_SZ, NULL,
                     manifest, &size) != ERROR_SUCCESS ||
        manifest[1] != L':')
        return false;
    Json *doc = read_plan(manifest), *runtime = get(doc, "runtime");
    const char *name = text(get(runtime, "functions"), "xrNegotiateLoaderRuntimeInterface");
    bool valid = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text(runtime, "library_path"), -1, file,
                                     COUNT(file)) > 1;
    wchar_t *slash = wcsrchr(manifest, L'\\');
    if (slash)
        slash[1] = 0;
    if (valid && file[1] == L':')
        wcscpy(absolute, file);
    else if (valid && slash && *file != L'\\' && *file != L'/')
        swprintf(absolute, COUNT(absolute), L"%ls%ls", manifest, file);
    if (*absolute)
        vr.module =
            LoadLibraryExW(absolute, NULL, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    FARPROC proc =
        vr.module ? GetProcAddress(vr.module, *name ? name : "xrNegotiateLoaderRuntimeInterface") : NULL;
    drop(doc);
    if (!proc)
        return false;
    PFN_xrNegotiateLoaderRuntimeInterface negotiate;
    memcpy(&negotiate, &proc, sizeof proc);
    XrNegotiateLoaderInfo loader = {
        XR_LOADER_INTERFACE_STRUCT_LOADER_INFO, 1, sizeof loader, 1, 1, API_1_0, API_1_0 | 0xffffffff};
    XrNegotiateRuntimeRequest request = {XR_LOADER_INTERFACE_STRUCT_RUNTIME_REQUEST, 1, sizeof request};
    if (negotiate(&loader, &request) < 0 || request.runtimeInterfaceVersion != 1 ||
        !request.getInstanceProcAddr)
        return false;
    vr.get = request.getInstanceProcAddr;
    return true;
}
static bool runtime_instance(void) {
    const char *extension = "XR_KHR_opengl_enable";
    XrInstanceCreateInfo info = {
        .type = XR_TYPE_INSTANCE_CREATE_INFO, .enabledExtensionCount = 1, .enabledExtensionNames = &extension};
    strcpy(info.applicationInfo.applicationName, "Open Architect");
    info.applicationInfo.apiVersion = API_1_0;
    PFN_xrVoidFunction proc = NULL;
    if (vr.get(0, "xrCreateInstance", &proc) < 0 || !proc)
        return false;
    PFN_xrCreateInstance create;
    memcpy(&create, &proc, sizeof proc);
    if (create(&info, &vr.instance) < 0)
        return false;
#define XR_LOAD(n)                                                                                             \
    if (vr.get(vr.instance, "xr" #n, &proc) < 0 || !proc)                                                      \
        return false;                                                                                          \
    memcpy(&vr.n, &proc, sizeof proc);
    XR_FUNCTIONS(XR_LOAD)
#undef XR_LOAD
    return true;
}
static bool graphics(XrGraphicsProc resolve) {
    XrGraphicsRequirementsOpenGLKHR req = {XR_TYPE_GRAPHICS_REQUIREMENTS_OPENGL_KHR};
    if (vr.GetOpenGLGraphicsRequirementsKHR(vr.instance, vr.system, &req) < 0)
        return false;
    if (!(app.rc ? wglMakeCurrent(app.dc, app.rc) : init_gl(GetDC(app.gl), false))) {
        if (!app.rc)
            release_gl();
        return false;
    }
    const char *version = (const char *)glGetString(GL_VERSION);
    unsigned major = 0, minor = 0;
    if (!version || sscanf(version, "%u.%u", &major, &minor) != 2 ||
        (((uint64_t)major << 48) | ((uint64_t)minor << 32)) < req.minApiVersionSupported)
        return false;
#define VR_GL_LOAD(n)                                                                                          \
    {                                                                                                          \
        PROC p = resolve("gl" #n);                                                                             \
        if ((uintptr_t)p < 4 || (uintptr_t)p == UINTPTR_MAX)                                                   \
            return false;                                                                                      \
        memcpy(&vr.gl.n, &p, sizeof p);                                                                        \
    }
    VR_GL_LOAD(GenFramebuffers)
    VR_GL_LOAD(BindFramebuffer)
    VR_GL_LOAD(DeleteFramebuffers)
    VR_GL_LOAD(FramebufferTexture2D)
    VR_GL_LOAD(GenRenderbuffers)
    VR_GL_LOAD(BindRenderbuffer)
    VR_GL_LOAD(DeleteRenderbuffers)
    VR_GL_LOAD(RenderbufferStorage)
    VR_GL_LOAD(FramebufferRenderbuffer)
    VR_GL_LOAD(CheckFramebufferStatus)
#undef VR_GL_LOAD
    XrGraphicsBindingOpenGLWin32KHR binding = {XR_TYPE_GRAPHICS_BINDING_OPENGL_WIN32_KHR, NULL, app.dc, app.rc};
    XrSessionCreateInfo info = {XR_TYPE_SESSION_CREATE_INFO, &binding, 0, vr.system};
    if (vr.CreateSession(vr.instance, &info, &vr.session) < 0)
        return false;
    XrReferenceSpaceCreateInfo ref = {XR_TYPE_REFERENCE_SPACE_CREATE_INFO, NULL, XR_REFERENCE_SPACE_TYPE_STAGE};
    ref.poseInReferenceSpace.orientation.w = 1;
    if (vr.CreateReferenceSpace(vr.session, &ref, &vr.world) < 0) {
        ref.referenceSpaceType = XR_REFERENCE_SPACE_TYPE_LOCAL;
        if (vr.CreateReferenceSpace(vr.session, &ref, &vr.world) < 0)
            return false;
        vr.lift = number(camera_defaults(plan()), "eyeHeight", 60);
    }
    initial_pose();
    return true;
}
static bool init_eyes(void) {
    XrViewConfigurationView views[2] = {{XR_TYPE_VIEW_CONFIGURATION_VIEW}, {XR_TYPE_VIEW_CONFIGURATION_VIEW}};
    uint32_t count = 0;
    if (vr.EnumerateViewConfigurationViews(vr.instance, vr.system, XR_VIEW_CONFIGURATION_TYPE_PRIMARY_STEREO, 2,
                                           &count, views) < 0 ||
        count != 2)
        return false;
    int64_t formats[128], format = 0;
    if (vr.EnumerateSwapchainFormats(vr.session, COUNT(formats), &count, formats) < 0 || count > COUNT(formats))
        return false;
    for (uint32_t i = 0; i < count; i++)
        if (formats[i] == SRGB8_ALPHA8 || (!format && formats[i] == GL_RGBA8))
            format = formats[i];
    if (!format)
        return false;
    for (int i = 0; i < 2; i++) {
        Eye *eye = vr.eyes + i;
        eye->width = (int)clamp(views[i].recommendedImageRectWidth, 1, 4096);
        eye->height = (int)clamp(views[i].recommendedImageRectHeight, 1, 4096);
        XrSwapchainCreateInfo info = {
            XR_TYPE_SWAPCHAIN_CREATE_INFO, NULL, 0, 1, format, 1, (uint32_t)eye->width,
            (uint32_t)eye->height,         1,    1, 1};
        if (vr.CreateSwapchain(vr.session, &info, &eye->chain) < 0)
            return false;
        for (int j = 0; j < COUNT(eye->images); j++)
            eye->images[j].type = XR_TYPE_SWAPCHAIN_IMAGE_OPENGL_KHR;
        if (vr.EnumerateSwapchainImages(eye->chain, COUNT(eye->images), &eye->count,
                                        (XrSwapchainImageBaseHeader *)eye->images) < 0 ||
            !eye->count || eye->count > COUNT(eye->images))
            return false;
        vr.gl.GenFramebuffers(1, &eye->buffer);
        vr.gl.GenRenderbuffers(1, &eye->depth);
        if (!eye->depth || !eye->buffer)
            return false;
        vr.gl.BindRenderbuffer(RB, eye->depth);
        vr.gl.RenderbufferStorage(RB, DEPTH24, eye->width, eye->height);
        vr.gl.BindRenderbuffer(RB, 0);
        vr.gl.BindFramebuffer(FB, eye->buffer);
        vr.gl.FramebufferRenderbuffer(FB, DEPTH, RB, eye->depth);
        vr.gl.BindFramebuffer(FB, 0);
    }
    return true;
}

static const char *hand_path[2] = {"/user/hand/left", "/user/hand/right"};
static bool action(XrAction *dest, XrActionType type, const char *name, const char *label) {
    XrPath paths[2] = {vr.hands[0].path, vr.hands[1].path};
    XrActionCreateInfo info = {.type = XR_TYPE_ACTION_CREATE_INFO,
                               .actionType = type,
                               .countSubactionPaths = 2,
                               .subactionPaths = paths};
    strcpy(info.actionName, name);
    strcpy(info.localizedActionName, label);
    return vr.CreateAction(vr.actions, &info, dest) >= 0;
}
static bool suggest(const char *profile, const char *trigger, const char *grip) {
    XrPath path;
    if (vr.StringToPath(vr.instance, profile, &path) < 0)
        return false;
    XrActionSuggestedBinding list[6];
    uint32_t n = 0;
    for (int i = 0; i < 2; i++) {
        const char *parts[] = {"aim/pose", trigger, grip};
        XrAction actions[] = {vr.aim, vr.select, vr.squeeze};
        for (int j = 0; j < COUNT(parts); j++)
            if (parts[j]) {
                char name[128];
                snprintf(name, sizeof name, "%s/input/%s", hand_path[i], parts[j]);
                list[n].action = actions[j];
                if (vr.StringToPath(vr.instance, name, &list[n].binding) < 0)
                    return false;
                n++;
            }
    }
    XrInteractionProfileSuggestedBinding info = {XR_TYPE_INTERACTION_PROFILE_SUGGESTED_BINDING, NULL, path, n,
                                                 list};
    return vr.SuggestInteractionProfileBindings(vr.instance, &info) >= 0;
}
static bool controllers(void) {
    XrActionSetCreateInfo info = {XR_TYPE_ACTION_SET_CREATE_INFO, NULL, "movement", "Movement"};
    if (vr.CreateActionSet(vr.instance, &info, &vr.actions) < 0)
        return false;
    for (int i = 0; i < 2; i++)
        if (vr.StringToPath(vr.instance, hand_path[i], &vr.hands[i].path) < 0)
            return false;
    if (!action(&vr.aim, XR_ACTION_TYPE_POSE_INPUT, "aim", "Point") ||
        !action(&vr.select, XR_ACTION_TYPE_BOOLEAN_INPUT, "teleport", "Teleport") ||
        !action(&vr.squeeze, XR_ACTION_TYPE_BOOLEAN_INPUT, "turn", "Turn"))
        return false;
    bool ok = suggest("/interaction_profiles/khr/simple_controller", "select/click", NULL);
    ok |= suggest("/interaction_profiles/oculus/touch_controller", "trigger/value", "squeeze/value");
    ok |= suggest("/interaction_profiles/valve/index_controller", "trigger/click", "squeeze/value");
    ok |= suggest("/interaction_profiles/microsoft/motion_controller", "trigger/value", "squeeze/click");
    ok |= suggest("/interaction_profiles/htc/vive_controller", "trigger/click", "squeeze/click");
    if (!ok)
        return false;
    for (int i = 0; i < 2; i++) {
        XrActionSpaceCreateInfo space = {XR_TYPE_ACTION_SPACE_CREATE_INFO, NULL, vr.aim, vr.hands[i].path};
        space.poseInActionSpace.orientation.w = 1;
        if (vr.CreateActionSpace(vr.session, &space, &vr.hands[i].space) < 0)
            return false;
    }
    XrSessionActionSetsAttachInfo set = {XR_TYPE_SESSION_ACTION_SETS_ATTACH_INFO, NULL, 1, &vr.actions};
    return vr.AttachSessionActionSets(vr.session, &set) >= 0;
}
static int pressed(Hand *hand, XrAction act) {
    XrActionStateGetInfo info = {XR_TYPE_ACTION_STATE_GET_INFO, NULL, act, hand->path};
    XrActionStateBoolean button = {XR_TYPE_ACTION_STATE_BOOLEAN};
    if (vr.GetActionStateBoolean(vr.session, &info, &button) < 0 || !button.isActive)
        return -1;
    return button.currentState != 0;
}
static void poll_hands(XrTime time, V3 head) {
    XrActiveActionSet set = {vr.actions, 0};
    XrActionsSyncInfo sync = {XR_TYPE_ACTIONS_SYNC_INFO, NULL, 1, &set};
    bool active = vr.focused && vr.input && vr.SyncActions(vr.session, &sync) == 0;
    for (int i = 0; i < 2; i++) {
        Hand *hand = vr.hands + i;
        int squeeze = active ? pressed(hand, vr.squeeze) : -1;
        if (squeeze == 1 && !hand->turning)
            head_turn(&vr.origin, head, i ? -PI / 4 : PI / 4);
        hand->turning = squeeze == 1;
        int select = active ? pressed(hand, vr.select) : -1;
        if (select == 0 && hand->selecting && hand->valid) {
            V3 target = hand->target;
            target.y += vr.lift;
            head_teleport(&vr.origin, head, target);
        }
        hand->selecting = select == 1;
        hand->valid = false;
        hand->ray = (V3){0};
        if (!hand->selecting)
            continue;
        XrActionStateGetInfo info = {XR_TYPE_ACTION_STATE_GET_INFO, NULL, vr.aim, hand->path};
        XrActionStatePose aim = {XR_TYPE_ACTION_STATE_POSE};
        XrSpaceLocation pos = {XR_TYPE_SPACE_LOCATION};
        if (vr.GetActionStatePose(vr.session, &info, &aim) < 0 || !aim.isActive ||
            vr.LocateSpace(hand->space, vr.world, time, &pos) < 0 || (pos.locationFlags & 3) != 3)
            continue;
        HeadView view = transform(pos.pose);
        hand->ray = view.eye;
        hand->valid = walk_surface(view.eye, view.forward, &hand->target);
        if (!hand->valid)
            hand->target = plus(view.eye, times(view.forward, 160));
    }
}
static void marker(void) {
    glPushAttrib(GL_ENABLE_BIT | GL_LINE_BIT | GL_CURRENT_BIT);
    glDisable(GL_LIGHTING);
    glDisable(GL_TEXTURE_2D);
    glLineWidth(2);
    for (int i = 0; i < 2; i++) {
        Hand *hand = vr.hands + i;
        if (!hand->selecting || dot3(hand->ray, hand->ray) < .001)
            continue;
        V3 p = hand->target;
        if (hand->valid)
            glColor3ub(36, 190, 255);
        else
            glColor3ub(220, 220, 220);
        glBegin(GL_LINES);
        glVertex3d(hand->ray.x, hand->ray.y, hand->ray.z);
        glVertex3d(p.x, p.y, p.z);
        glEnd();
        if (hand->valid) {
            glBegin(GL_LINE_LOOP);
            for (int j = 0; j < 40; j++)
                glVertex3d(p.x + 9 * cos(PI * j / 20), p.y + .5, p.z + 9 * sin(PI * j / 20));
            glEnd();
        }
    }
    glPopAttrib();
}
static bool submit_eye(Eye *eye, const XrView *view, XrCompositionLayerProjectionView *projection) {
    uint32_t image;
    XrSwapchainImageAcquireInfo acquire = {XR_TYPE_SWAPCHAIN_IMAGE_ACQUIRE_INFO};
    XrSwapchainImageWaitInfo wait = {XR_TYPE_SWAPCHAIN_IMAGE_WAIT_INFO, NULL, INT64_MAX};
    XrSwapchainImageReleaseInfo release = {XR_TYPE_SWAPCHAIN_IMAGE_RELEASE_INFO};
    if (vr.AcquireSwapchainImage(eye->chain, &acquire, &image) < 0 ||
        vr.WaitSwapchainImage(eye->chain, &wait) != 0)
        return false;
    vr.gl.BindFramebuffer(FB, eye->buffer);
    if (image < eye->count)
        vr.gl.FramebufferTexture2D(FB, COLOR0, GL_TEXTURE_2D, eye->images[image].image, 0);
    bool ok = image < eye->count && vr.gl.CheckFramebufferStatus(FB) == COMPLETE;
    if (ok) {
        HeadView head = transform(view->pose);
        head.left = tan(view->fov.angleLeft);
        head.right = tan(view->fov.angleRight);
        head.top = tan(view->fov.angleUp);
        head.down = tan(view->fov.angleDown);
        head.width = eye->width;
        head.height = eye->height;
        render_head(&head);
        marker();
        glFlush();
        *projection = (XrCompositionLayerProjectionView){XR_TYPE_COMPOSITION_LAYER_PROJECTION_VIEW, NULL,
                                                         view->pose, view->fov};
        projection->subImage.swapchain = eye->chain;
        projection->subImage.imageRect.extent = (XrExtent2Di){eye->width, eye->height};
    }
    vr.gl.FramebufferTexture2D(FB, COLOR0, GL_TEXTURE_2D, 0, 0);
    vr.gl.BindFramebuffer(FB, 0);
    return vr.ReleaseSwapchainImage(eye->chain, &release) >= 0 && ok;
}
static void cancel_gestures(void) {
    for (int i = 0; i < 2; i++) {
        Hand *hand = vr.hands + i;
        hand->turning = hand->selecting = hand->valid = false;
        hand->ray = (V3){0};
    }
}
static bool stereo_frame(void) {
    XrFrameState state = {XR_TYPE_FRAME_STATE};
    XrFrameWaitInfo wait = {XR_TYPE_FRAME_WAIT_INFO};
    XrFrameBeginInfo begin = {XR_TYPE_FRAME_BEGIN_INFO};
    if (vr.WaitFrame(vr.session, &wait, &state) < 0 || vr.BeginFrame(vr.session, &begin) < 0)
        return false;
    XrCompositionLayerProjectionView projection[2];
    XrCompositionLayerProjection layer = {
        XR_TYPE_COMPOSITION_LAYER_PROJECTION, NULL, 0, vr.world, 2, projection};
    const XrCompositionLayerBaseHeader *layers[] = {(const XrCompositionLayerBaseHeader *)&layer};
    XrFrameEndInfo end = {XR_TYPE_FRAME_END_INFO,           NULL, state.predictedDisplayTime,
                          XR_ENVIRONMENT_BLEND_MODE_OPAQUE, 0,    layers};
    bool ok = true;
    if (state.shouldRender) {
        XrView views[2] = {{XR_TYPE_VIEW}, {XR_TYPE_VIEW}};
        uint32_t count = 0;
        XrViewState tracking = {XR_TYPE_VIEW_STATE};
        XrViewLocateInfo info = {XR_TYPE_VIEW_LOCATE_INFO, NULL, XR_VIEW_CONFIGURATION_TYPE_PRIMARY_STEREO,
                                 state.predictedDisplayTime, vr.world};
        ok = vr.LocateViews(vr.session, &info, &tracking, 2, &count, views) >= 0 && count == 2;
        if (ok && (tracking.viewStateFlags & 3) == 3) {
            V3 head = times(plus(location(views[0].pose.position), location(views[1].pose.position)), .5);
            poll_hands(state.predictedDisplayTime, head);
            ok = submit_eye(&vr.eyes[0], &views[0], &projection[0]) &&
                 submit_eye(&vr.eyes[1], &views[1], &projection[1]);
            if (ok)
                end.layerCount = 1;
        }
    }
    // A trigger release after tracking resumes must not use a previous floor target.
    if (!end.layerCount)
        cancel_gestures();
    return vr.EndFrame(vr.session, &end) >= 0 && ok;
}

bool vr_active(void) {
    return vr.session != 0;
}
bool vr_stop(void) {
    if (!vr.module && !vr.get && !vr.session)
        return false;
    if (app.main)
        KillTimer(app.main, 5);
    if (vr.running)
        vr.RequestExitSession(vr.session);
    if (app.rc && wglMakeCurrent(app.dc, app.rc)) {
        for (int i = 0; i < 2; i++) {
            Eye *eye = vr.eyes + i;
            if (eye->buffer)
                vr.gl.DeleteFramebuffers(1, &eye->buffer);
            if (eye->depth)
                vr.gl.DeleteRenderbuffers(1, &eye->depth);
        }
    }
    /* Destroying a session releases its swapchains and child spaces. */
    if (vr.session)
        vr.DestroySession(vr.session);
    if (vr.instance && vr.DestroyInstance)
        vr.DestroyInstance(vr.instance);
    if (vr.module)
        FreeLibrary(vr.module);
    vr = (Viewer){0};
    app.rebuild = true;
    if (app.main) {
        redraw();
        update_ui();
    }
    return true;
}
XrTransition session_event(XrSession session, XrSessionState state, int *running, PFN_xrBeginSession begin,
                           PFN_xrEndSession end) {
    if (state == XR_SESSION_STATE_EXITING || state == XR_SESSION_STATE_LOSS_PENDING) {
        *running = 0;
        return XR_CLOSE;
    }
    if (state == XR_SESSION_STATE_READY && !*running) {
        XrSessionBeginInfo info = {XR_TYPE_SESSION_BEGIN_INFO, NULL, XR_VIEW_CONFIGURATION_TYPE_PRIMARY_STEREO};
        if (begin(session, &info) < 0)
            return XR_FAILURE;
        *running = 1;
    } else if (state == XR_SESSION_STATE_STOPPING && *running) {
        *running = 0;
        if (end(session) < 0)
            return XR_FAILURE;
    }
    return XR_KEEP;
}
void vr_tick(void) {
    if (!vr.session || vr.in_frame || app.printing)
        return;
    vr.in_frame = true;
    bool ok = app.rc && wglMakeCurrent(app.dc, app.rc);
    while (ok) {
        XrEventDataBuffer data = {XR_TYPE_EVENT_DATA_BUFFER};
        XrResult r = vr.PollEvent(vr.instance, &data);
        if (r == XR_EVENT_UNAVAILABLE)
            break;
        if (r < 0 || data.type == XR_TYPE_EVENT_DATA_INSTANCE_LOSS_PENDING) {
            vr_stop();
            return;
        }
        if (data.type != XR_TYPE_EVENT_DATA_SESSION_STATE_CHANGED)
            continue;
        XrEventDataSessionStateChanged event;
        memcpy(&event, &data, sizeof event);
        if (event.session != vr.session)
            continue;
        XrTransition change =
            session_event(vr.session, event.state, &vr.running, vr.BeginSession, vr.EndSession);
        if (change == XR_CLOSE) {
            vr_stop();
            return;
        }
        vr.focused = event.state == XR_SESSION_STATE_FOCUSED;
        if (!vr.focused)
            cancel_gestures();
        ok = change != XR_FAILURE;
    }
    if (ok && vr.running)
        ok = stereo_frame();
    vr.in_frame = false;
    if (!ok) {
        vr_stop();
        notice(L"The headset stopped displaying the model. Check its connection and OpenXR settings.");
    }
}
const wchar_t *vr_connect(PFN_xrGetInstanceProcAddr runtime, XrGraphicsProc resolve) {
    if (vr.session || vr.instance)
        return L"A headset session is already open.";
    vr.get = runtime;
    const wchar_t *error = NULL;
    XrSystemGetInfo info = {XR_TYPE_SYSTEM_GET_INFO, NULL, XR_FORM_FACTOR_HEAD_MOUNTED_DISPLAY};
    if (!runtime || !runtime_instance())
        error = L"Start an OpenXR runtime with OpenGL support to use a VR headset.";
    else if (vr.GetSystem(vr.instance, &info, &vr.system) < 0)
        error = L"No VR headset is available. Connect and start your headset.";
    else if (!resolve || !graphics(resolve) || !init_eyes())
        error = L"The headset could not use this Windows OpenGL graphics driver.";
    if (error)
        vr_stop();
    else
        vr.input = controllers();
    return error;
}
bool vr_command(int cmd) {
    if (cmd != CAM_VR)
        return false;
    if (vr_stop())
        return true;
    bool loaded = load_runtime();
    const wchar_t *error = vr_connect(loaded ? vr.get : NULL, wglGetProcAddress);
    if (!error && !SetTimer(app.main, 5, 10, NULL))
        error = L"Could not start the headset display.";
    if (error) {
        vr_stop();
        notice(error);
        return true;
    }
    walk_stop();
    nav_reset();
    update_ui();
    SetWindowTextW(
        app.status,
        vr.input ? L"VR active. Hold the trigger to aim, release to teleport. Squeeze to turn. Esc to exit."
                 : L"VR active without controllers. Esc to exit.");
    return true;
}
