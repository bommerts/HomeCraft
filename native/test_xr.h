/* Exercise OpenXR with a scripted runtime and the actual offscreen OpenGL
   renderer. Only the driver-owned framebuffer objects are simulated. */
enum { XR_W = 160, XR_H = 112 };
enum {
    XR_BAD_FORMAT_COUNT = 9, XR_EMPTY_IMAGES, XR_LONG_LIST, XR_NO_DEPTH, XR_EMPTY_CHAIN,
    XR_SHORT_VIEWS, XR_NO_ACQUIRE, XR_NO_WAIT, XR_WAIT_TIMEOUT, XR_LOSS_ON_WAIT,
    XR_BAD_INDEX, XR_NO_TEXTURE, XR_INCOMPLETE, XR_RIGHT_EYE_FAIL, XR_RELEASE_FAIL,
    XR_STOP_IN_DRAW, XR_STOP_IN_END, XR_END_FAIL,
    XR_STALE_INSTANCE, XR_STALE_SESSION, XR_UNAVAILABLE_PROC, XR_STOP_IN_POLL, XR_BAD_ACTION,
    XR_BAD_HAND, XR_BAD_SPACE
};
#define XR_HANDLE(type, value) ((type)(uintptr_t)(value))
#define XR_DISPLAY XR_HANDLE(XrInstance, 10)
#define XR_VIEWER XR_HANDLE(XrSession, 11)
#define XR_STAGE XR_HANDLE(XrSpace, 12)
#define XR_MOVEMENT XR_HANDLE(XrActionSet, 13)
typedef struct {
    int fail, live, session, chain_count, profile_count, actions, requested_exit;
    int stage, next_state, frame, phase, completed, acquired, released, omitted;
    bool trigger, squeeze, lost, paused, no_pose;
    unsigned allocated, deleted, framebuffer, texture, removed;
    int waited, attached, detached, nested;
    V3 centers[2], right;
    uint64_t image[2];
} XrScript;
static XrScript xr;
static XrResult WINAPI mock_CreateInstance(const XrInstanceCreateInfo *info, XrInstance *out) {
    CHECK(info->type == XR_TYPE_INSTANCE_CREATE_INFO && info->enabledExtensionCount == 1);
    CHECK(SAME(info->enabledExtensionNames[0], "XR_KHR_opengl_enable"));
    CHECK(info->applicationInfo.apiVersion == (UINT64_C(1) << 48));
    *out = XR_DISPLAY;
    if (xr.fail == XR_STALE_INSTANCE)
        return -1;
    xr.live++;
    return 0;
}
static XrResult WINAPI mock_DestroyInstance(XrInstance instance) {
    CHECK(instance == XR_DISPLAY && !xr.session && xr.live == 1);
    xr.live--;
    return 0;
}
static XrResult WINAPI mock_GetSystem(XrInstance instance, const XrSystemGetInfo *info, XrSystemId *out) {
    CHECK(instance == XR_DISPLAY && info->formFactor == XR_FORM_FACTOR_HEAD_MOUNTED_DISPLAY);
    *out = 20;
    return xr.fail == 2 ? -1 : 0;
}
static XrResult WINAPI mock_GetOpenGLGraphicsRequirementsKHR(XrInstance instance, XrSystemId id0,
                                                             XrGraphicsRequirementsOpenGLKHR *req) {
    CHECK(instance == XR_DISPLAY && id0 == 20 && req->type == XR_TYPE_GRAPHICS_REQUIREMENTS_OPENGL_KHR);
    req->minApiVersionSupported = xr.fail == 3 ? UINT64_MAX : UINT64_C(1) << 48;
    req->maxApiVersionSupported = UINT64_MAX;
    return 0;
}
static XrResult WINAPI mock_CreateSession(XrInstance instance, const XrSessionCreateInfo *info,
                                          XrSession *out) {
    const XrGraphicsBindingOpenGLWin32KHR *g = info->next;
    CHECK(instance == XR_DISPLAY && info->systemId == 20 && g &&
          g->type == XR_TYPE_GRAPHICS_BINDING_OPENGL_WIN32_KHR);
    CHECK(g->hDC == wglGetCurrentDC() && g->hGLRC == wglGetCurrentContext() && g->hDC && g->hGLRC);
    *out = XR_VIEWER;
    if (xr.fail == XR_STALE_SESSION)
        return -1;
    xr.session++;
    return 0;
}
static XrResult WINAPI mock_DestroySession(XrSession session) {
    CHECK(session == XR_VIEWER && xr.session == 1 && xr.allocated == xr.deleted && !xr.framebuffer);
    CHECK(!xr.phase && !xr.texture && xr.attached == xr.detached);
    CHECK(xr.waited == xr.released);
    xr.session--;
    return 0;
}
static XrResult WINAPI mock_CreateReferenceSpace(XrSession session, const XrReferenceSpaceCreateInfo *info,
                                                 XrSpace *out) {
    CHECK(session == XR_VIEWER && info->type == XR_TYPE_REFERENCE_SPACE_CREATE_INFO &&
          info->poseInReferenceSpace.orientation.w == 1);
    if (info->referenceSpaceType == XR_REFERENCE_SPACE_TYPE_STAGE) {
        xr.stage++;
        if (xr.fail == 4 || xr.fail == 8)
            return -1;
    } else
        CHECK(info->referenceSpaceType == XR_REFERENCE_SPACE_TYPE_LOCAL && xr.stage == 1);
    if (xr.fail == 4)
        return -1;
    *out = XR_STAGE;
    return 0;
}
static XrResult WINAPI mock_EnumerateViewConfigurationViews(XrInstance instance, XrSystemId system,
                                                            XrViewConfigurationType type, uint32_t cap,
                                                            uint32_t *n, XrViewConfigurationView *views) {
    CHECK(instance == XR_DISPLAY && system == 20 && type == XR_VIEW_CONFIGURATION_TYPE_PRIMARY_STEREO &&
          cap == 2);
    *n = 2;
    for (int i = 0; i < 2; i++) {
        CHECK(views[i].type == XR_TYPE_VIEW_CONFIGURATION_VIEW);
        views[i].recommendedImageRectWidth = XR_W;
        views[i].recommendedImageRectHeight = XR_H;
    }
    return 0;
}
static XrResult WINAPI mock_EnumerateSwapchainFormats(XrSession session, uint32_t cap, uint32_t *n,
                                                      int64_t *formats) {
    CHECK(session == XR_VIEWER && cap >= 2);
    formats[0] = GL_RGBA8;
    formats[1] = 0x8c43;
    *n = xr.fail == 5 ? 0 : xr.fail == 8 ? 1 : xr.fail == XR_BAD_FORMAT_COUNT ? cap + 1 : 2;
    return 0;
}
static XrResult WINAPI mock_CreateSwapchain(XrSession session, const XrSwapchainCreateInfo *info,
                                            XrSwapchain *out) {
    CHECK(session == XR_VIEWER && info->type == XR_TYPE_SWAPCHAIN_CREATE_INFO && info->width == XR_W &&
          info->height == XR_H);
    CHECK(info->format == (xr.fail == 8 ? GL_RGBA8 : 0x8c43) && info->usageFlags == 1 &&
          info->sampleCount == 1);
    CHECK(info->arraySize == 1 && info->faceCount == 1 && info->mipCount == 1);
    if (xr.fail == 6 && xr.chain_count == 1)
        return -1;
    if (xr.fail == XR_EMPTY_CHAIN && xr.chain_count == 1) {
        *out = NULL;
        return 0;
    }
    *out = XR_HANDLE(XrSwapchain, 30 + xr.chain_count++);
    return 0;
}
static XrResult WINAPI mock_EnumerateSwapchainImages(XrSwapchain chain, uint32_t cap, uint32_t *n,
                                                     XrSwapchainImageBaseHeader *images) {
    int eye = (int)(uintptr_t)chain - 30;
    CHECK(eye >= 0 && eye < 2 && cap >= 3);
    XrSwapchainImageOpenGLKHR *list = (XrSwapchainImageOpenGLKHR *)images;
    *n = eye && xr.fail == XR_LONG_LIST ? cap + 1 : eye && xr.fail == XR_EMPTY_IMAGES ? 0 : 3;
    for (int i = 0; i < 3; i++) {
        CHECK(list[i].type == XR_TYPE_SWAPCHAIN_IMAGE_OPENGL_KHR);
        list[i].image = xr.fail == XR_NO_TEXTURE ? 0 : (uint32_t)(100 + eye * 10 + i);
    }
    return 0;
}
static XrResult WINAPI mock_AcquireSwapchainImage(XrSwapchain chain, const XrSwapchainImageAcquireInfo *info,
                                                  uint32_t *index) {
    CHECK(xr.phase == 2 && chain == XR_HANDLE(XrSwapchain, 30 + xr.acquired % 2));
    CHECK(info->type == XR_TYPE_SWAPCHAIN_IMAGE_ACQUIRE_INFO && xr.acquired == xr.released);
    if (xr.fail == XR_NO_ACQUIRE)
        return -1;
    *index = xr.fail == XR_BAD_INDEX ? UINT32_MAX : (uint32_t)xr.frame % 3;
    xr.acquired++;
    return 0;
}
static XrResult WINAPI mock_WaitSwapchainImage(XrSwapchain chain, const XrSwapchainImageWaitInfo *info) {
    CHECK(chain && info->timeout == INT64_MAX && xr.acquired == xr.released + 1);
    if (xr.fail == XR_NO_WAIT || xr.fail == XR_WAIT_TIMEOUT)
        return xr.fail == XR_NO_WAIT ? -1 : 1;
    xr.waited++;
    return xr.fail == XR_LOSS_ON_WAIT ? 3 : 0;
}
static XrResult WINAPI mock_ReleaseSwapchainImage(XrSwapchain chain, const XrSwapchainImageReleaseInfo *info) {
    int i = xr.released % 2;
    CHECK(chain == XR_HANDLE(XrSwapchain, 30 + i) && xr.acquired == xr.released + 1 && !xr.framebuffer);
    CHECK(info->type == XR_TYPE_SWAPCHAIN_IMAGE_RELEASE_INFO && !xr.texture);
    CHECK(xr.released + 1 == xr.waited);
    if (xr.fail >= XR_LOSS_ON_WAIT && xr.fail <= XR_RELEASE_FAIL) {
        xr.released++;
        return xr.fail == XR_RELEASE_FAIL ? -1 : 0;
    }
    GLdouble m[16];
    glGetDoublev(GL_MODELVIEW_MATRIX, m);
    xr.centers[i] =
        (V3){-(m[0] * m[12] + m[1] * m[13] + m[2] * m[14]), -(m[4] * m[12] + m[5] * m[13] + m[6] * m[14]),
             -(m[8] * m[12] + m[9] * m[13] + m[10] * m[14])};
    xr.right = (V3){m[0], m[4], m[8]};
    uint32_t pixels[XR_W * XR_H];
    glReadPixels(0, 0, XR_W, XR_H, GL_RGBA, GL_UNSIGNED_BYTE, pixels);
    CHECK(glGetError() == GL_NO_ERROR);
    uint64_t stamp = 0;
    int painted = 0;
    for (int j = 0; j < COUNT(pixels); j++) {
        stamp = 31 * stamp + pixels[j];
        if (pixels[j] != pixels[0])
            painted++;
    }
    CHECK(painted > 100);
    xr.image[i] = stamp;
    xr.released++;
    return 0;
}
#define mock_BeginSession simulate_begin
#define mock_EndSession simulate_end
static XrResult WINAPI mock_RequestExitSession(XrSession session) {
    CHECK(session == XR_VIEWER);
    xr.requested_exit++;
    return 0;
}
static XrResult WINAPI mock_WaitFrame(XrSession session, const XrFrameWaitInfo *info, XrFrameState *state) {
    CHECK(session == XR_VIEWER && info->type == XR_TYPE_FRAME_WAIT_INFO && state->type == XR_TYPE_FRAME_STATE &&
          xr.phase == 0);
    state->shouldRender = !xr.paused;
    state->predictedDisplayTime = ++xr.frame;
    xr.phase = 1;
    return 0;
}
static XrResult WINAPI mock_BeginFrame(XrSession session, const XrFrameBeginInfo *info) {
    CHECK(session == XR_VIEWER && xr.phase == 1 && info->type == XR_TYPE_FRAME_BEGIN_INFO);
    xr.phase = 2;
    return 0;
}
static XrResult WINAPI mock_EndFrame(XrSession session, const XrFrameEndInfo *info) {
    CHECK(session == XR_VIEWER && xr.phase == 2 && info->displayTime == xr.frame);
    CHECK(info->environmentBlendMode == XR_ENVIRONMENT_BLEND_MODE_OPAQUE);
    if (xr.paused || xr.lost || (xr.fail >= XR_SHORT_VIEWS && xr.fail <= XR_STOP_IN_DRAW)) {
        CHECK(!info->layerCount);
        xr.omitted++;
    } else {
        CHECK(info->layerCount == 1 && info->layers[0]->type == XR_TYPE_COMPOSITION_LAYER_PROJECTION);
        const XrCompositionLayerProjection *layer = (const XrCompositionLayerProjection *)info->layers[0];
        CHECK(layer->space == XR_STAGE && layer->viewCount == 2);
        for (int i = 0; i < 2; i++) {
            const XrCompositionLayerProjectionView *view = layer->views + i;
            CHECK(view->subImage.swapchain == XR_HANDLE(XrSwapchain, 30 + i));
            CHECK(view->subImage.imageRect.extent.width == XR_W &&
                  view->subImage.imageRect.extent.height == XR_H);
            CHECK(view->pose.position.x == (i ? .032f : -.032f) && view->fov.angleUp == .65f);
        }
        xr.completed++;
        CHECK(xr.released == xr.completed * 2);
    }
    if (xr.fail == XR_STOP_IN_END) {
        CHECK(vr_stop() && vr_active() && xr.live && xr.session);
        vr_tick();
        CHECK(xr.phase == 2 && xr.frame == 1);
        xr.nested++;
    }
    xr.phase = 0;
    return xr.fail == XR_END_FAIL ? -1 : 0;
}
static XrResult WINAPI mock_LocateViews(XrSession session, const XrViewLocateInfo *info, XrViewState *state,
                                        uint32_t cap, uint32_t *n, XrView *views) {
    CHECK(session == XR_VIEWER && info->space == XR_STAGE && info->displayTime == xr.frame && cap >= 2);
    *n = xr.fail == XR_SHORT_VIEWS ? 1 : 2;
    state->viewStateFlags = xr.lost ? 1 : 3;
    for (int i = 0; i < 2; i++) {
        CHECK(views[i].type == XR_TYPE_VIEW);
        views[i].pose.orientation.w = 1;
        views[i].pose.position = (XrVector3f){i ? .032f : -.032f, xr.fail == 8 ? 0 : 1.524f, 0};
        views[i].fov = (XrFovf){-.8f, .8f, .65f, -.65f};
    }
    return 0;
}
static XrResult WINAPI mock_PollEvent(XrInstance instance, XrEventDataBuffer *event) {
    CHECK(instance == XR_DISPLAY && event->type == XR_TYPE_EVENT_DATA_BUFFER);
    if (xr.fail == XR_STOP_IN_POLL) {
        CHECK(vr_stop() && vr_active() && xr.live && xr.session && !xr.nested);
        vr_tick();
        CHECK(!xr.phase && !xr.frame);
        xr.nested++;
    }
    if (!xr.next_state)
        return XR_EVENT_UNAVAILABLE;
    XrEventDataSessionStateChanged e = {XR_TYPE_EVENT_DATA_SESSION_STATE_CHANGED, NULL, XR_VIEWER,
                                        xr.next_state};
    xr.next_state = xr.next_state == XR_SESSION_STATE_READY ? XR_SESSION_STATE_FOCUSED : 0;
    memcpy(event, &e, sizeof e);
    return 0;
}
static XrResult WINAPI mock_StringToPath(XrInstance instance, const char *label, XrPath *out) {
    CHECK(instance == XR_DISPLAY && *label == '/');
    *out = SAME(label, "/user/hand/left") ? 1 : SAME(label, "/user/hand/right") ? 2 : 3;
    if (xr.fail == XR_BAD_HAND && *out == 2)
        *out = 0;
    return 0;
}
static XrResult WINAPI mock_CreateActionSet(XrInstance instance, const XrActionSetCreateInfo *info,
                                            XrActionSet *out) {
    CHECK(instance == XR_DISPLAY && SAME(info->actionSetName, "movement"));
    *out = XR_MOVEMENT;
    return 0;
}
static XrResult WINAPI mock_CreateAction(XrActionSet set, const XrActionCreateInfo *info, XrAction *out) {
    CHECK(set == XR_MOVEMENT && info->countSubactionPaths == 2 && info->subactionPaths[0] == 1 &&
          info->subactionPaths[1] == 2);
    CHECK(info->actionType == (xr.actions ? XR_ACTION_TYPE_BOOLEAN_INPUT : XR_ACTION_TYPE_POSE_INPUT));
    *out = XR_HANDLE(XrAction, 40 + xr.actions++);
    if (xr.fail == XR_BAD_ACTION && xr.actions == 2)
        *out = NULL;
    return 0;
}
static XrResult WINAPI
mock_SuggestInteractionProfileBindings(XrInstance instance, const XrInteractionProfileSuggestedBinding *info) {
    CHECK(instance == XR_DISPLAY && info->countSuggestedBindings == (xr.profile_count ? 6u : 4u));
    xr.profile_count++;
    return xr.fail == 7 ? -1 : 0;
}
static XrResult WINAPI mock_CreateActionSpace(XrSession session, const XrActionSpaceCreateInfo *info,
                                              XrSpace *out) {
    CHECK(session == XR_VIEWER && info->action == XR_HANDLE(XrAction, 40));
    *out = XR_HANDLE(XrSpace, 50 + info->subactionPath);
    if (xr.fail == XR_BAD_SPACE && info->subactionPath == 2)
        *out = NULL;
    return 0;
}
static XrResult WINAPI mock_AttachSessionActionSets(XrSession session,
                                                    const XrSessionActionSetsAttachInfo *info) {
    CHECK(session == XR_VIEWER && info->countActionSets == 1 && info->actionSets[0] == XR_MOVEMENT);
    return 0;
}
static XrResult WINAPI mock_SyncActions(XrSession session, const XrActionsSyncInfo *info) {
    CHECK(session == XR_VIEWER && xr.fail != 7 && xr.fail < XR_BAD_ACTION && info->countActiveActionSets == 1);
    CHECK(info->activeActionSets[0].actionSet == XR_MOVEMENT);
    return 0;
}
static XrResult WINAPI mock_GetActionStateBoolean(XrSession session, const XrActionStateGetInfo *info,
                                                  XrActionStateBoolean *out) {
    CHECK(session == XR_VIEWER && out->type == XR_TYPE_ACTION_STATE_BOOLEAN);
    CHECK(info->action == XR_HANDLE(XrAction, 41) || info->action == XR_HANDLE(XrAction, 42));
    out->isActive = info->subactionPath == 1;
    out->currentState = info->action == XR_HANDLE(XrAction, 41) ? xr.trigger : xr.squeeze;
    return 0;
}
static XrResult WINAPI mock_GetActionStatePose(XrSession session, const XrActionStateGetInfo *info,
                                               XrActionStatePose *out) {
    CHECK(session == XR_VIEWER && info->action == XR_HANDLE(XrAction, 40) && info->subactionPath == 1);
    out->isActive = 1;
    return 0;
}
static XrResult WINAPI mock_LocateSpace(XrSpace space, XrSpace base, XrTime time, XrSpaceLocation *loc) {
    CHECK(space == XR_HANDLE(XrSpace, 51) && base == XR_STAGE && time == xr.frame);
    loc->locationFlags = xr.no_pose ? 0 : 3;
    loc->pose.position = (XrVector3f){.25f, 1, 0};
    loc->pose.orientation = (XrQuaternionf){-.70710678f, 0, 0, .70710678f};
    return 0;
}
static XrResult WINAPI mock_runtime(XrInstance instance, const char *name, PFN_xrVoidFunction *out) {
    CHECK(instance == (SAME(name, "xrCreateInstance") ? 0 : XR_DISPLAY));
    if (xr.fail == 1 && SAME(name, "xrCreateSession"))
        return -1;
#define XR_ENTRY(n)                                                                                            \
    if (SAME(name, "xr" #n)) {                                                                                 \
        PFN_xr##n ptr = mock_##n;                                                                              \
        memcpy(out, &ptr, sizeof ptr);                                                                         \
        return 0;                                                                                              \
    }
    XR_ENTRY(CreateInstance)
    XR_FUNCTIONS(XR_ENTRY)
#undef XR_ENTRY
    CHECK(false);
    return -1;
}
static void APIENTRY mock_Generate(GLsizei n, GLuint *out) {
    CHECK(n == 1);
    if (xr.fail == XR_NO_DEPTH && xr.allocated == 3) {
        *out = 0;
        return;
    }
    *out = ++xr.allocated;
}
static void APIENTRY mock_Delete(GLsizei n, const GLuint *names) {
    CHECK(n == 1 && names[0] && names[0] <= xr.allocated);
    CHECK(xr.session && !xr.framebuffer && !xr.texture && !(xr.removed & (1u << names[0])));
    xr.removed |= 1u << names[0];
    xr.deleted++;
}
static void APIENTRY mock_BindFramebuffer(GLenum target, GLuint name) {
    CHECK(target == 0x8d40 && name <= xr.allocated);
    xr.framebuffer = name;
}
static void APIENTRY mock_BindRenderbuffer(GLenum target, GLuint name) {
    CHECK(target == 0x8d41 && name <= xr.allocated);
}
static void APIENTRY mock_FramebufferTexture2D(GLenum target, GLenum color, GLenum texture, GLuint name,
                                               GLint level) {
    CHECK(target == 0x8d40 && color == 0x8ce0 && texture == GL_TEXTURE_2D && level == 0);
    CHECK(xr.framebuffer == 1 || xr.framebuffer == 3);
    CHECK(!name || name == (GLuint)(100 + 10 * (xr.released % 2) + xr.frame % 3));
    CHECK(!!name != !!xr.texture);
    xr.texture = name;
    if (name)
        xr.attached++;
    else
        xr.detached++;
}
static void APIENTRY mock_RenderbufferStorage(GLenum target, GLenum format, GLsizei w, GLsizei h) {
    CHECK(target == 0x8d41 && format == 0x81a6 && w == XR_W && h == XR_H);
}
static void APIENTRY mock_FramebufferRenderbuffer(GLenum target, GLenum depth, GLenum rb, GLuint name) {
    CHECK(target == 0x8d40 && depth == 0x8d00 && rb == 0x8d41 && name == xr.framebuffer + 1);
}
static GLenum APIENTRY mock_CheckFramebufferStatus(GLenum target) {
    CHECK(target == 0x8d40 && xr.framebuffer && xr.texture);
    if (xr.fail == XR_STOP_IN_DRAW) {
        CHECK(vr_stop() && vr_active() && xr.phase == 2);
        vr_tick();
        release_gl();
        CHECK(xr.session && xr.texture && !xr.deleted && wglGetCurrentContext());
        xr.nested++;
    }
    if (xr.fail == XR_INCOMPLETE || (xr.fail == XR_RIGHT_EYE_FAIL && xr.framebuffer == 3))
        return 0;
    return 0x8cd5;
}
static PROC WINAPI mock_gl(LPCSTR name) {
    if (xr.fail == XR_UNAVAILABLE_PROC && SAME(name, "glCheckFramebufferStatus"))
        return (PROC)(intptr_t)-1;
#define GL_ENTRY(label, fn)                                                                                    \
    if (SAME(name, "gl" #label))                                                                               \
        return (PROC)mock_##fn;
    GL_ENTRY(GenFramebuffers, Generate)
    GL_ENTRY(GenRenderbuffers, Generate)
    GL_ENTRY(DeleteFramebuffers, Delete)
    GL_ENTRY(DeleteRenderbuffers, Delete)
    GL_ENTRY(BindFramebuffer, BindFramebuffer)
    GL_ENTRY(BindRenderbuffer, BindRenderbuffer)
    GL_ENTRY(FramebufferTexture2D, FramebufferTexture2D)
    GL_ENTRY(FramebufferRenderbuffer, FramebufferRenderbuffer)
    GL_ENTRY(RenderbufferStorage, RenderbufferStorage)
    GL_ENTRY(CheckFramebufferStatus, CheckFramebufferStatus)
#undef GL_ENTRY
    CHECK(false);
    return NULL;
}
static V3 mock_eye(void) {
    return times(plus(xr.centers[0], xr.centers[1]), .5);
}
static void test_stereo(void) {
    CHECK(load_doc(&app.doc, empty_plan()));
    app.level = 0;
    app.width = XR_W;
    app.height = XR_H;
    app.view = WALK_VIEW;
    app.target = v(75, 90);
    app.eye = 60;
    app.walk_base = 120;
    app.yaw = 0;
    app.pitch = 0;
    app.distance = 300;
    setnum(ensure(settings(plan()), "cameraDefaults", OBJECT), "eyeHeight", 60);
    frame_box(plan(), floor_data(), 228, 144);
    app.faces = detect(plan(), level_id());
    select_one(NULL);
    HDC dc = CreateCompatibleDC(NULL);
    BITMAPINFO bi = {.bmiHeader = {.biSize = sizeof(BITMAPINFOHEADER),
                                   .biWidth = XR_W,
                                   .biHeight = XR_H,
                                   .biPlanes = 1,
                                   .biBitCount = 32}};
    void *pixels = NULL;
    HBITMAP bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &pixels, NULL, 0);
    CHECK(dc && bmp && pixels);
    HGDIOBJ old = SelectObject(dc, bmp);
    CHECK(init_gl(dc, true));
    for (int i = 1; i <= 6; i++) {
        xr = (XrScript){.fail = i};
        CHECK(vr_connect(mock_runtime, mock_gl) != NULL);
        CHECK(!vr_active() && !xr.live && !xr.session && xr.allocated == xr.deleted);
        if (i == 6)
            CHECK(xr.deleted == 2);
    }
    for (int fail = XR_BAD_FORMAT_COUNT; fail <= XR_EMPTY_CHAIN; ++fail) {
        xr = (XrScript){.fail = fail};
        CHECK(vr_connect(mock_runtime, mock_gl) != NULL);
        CHECK(!vr_active() && !xr.live && !xr.session && xr.allocated == xr.deleted);
        CHECK(xr.deleted == (fail == XR_BAD_FORMAT_COUNT ? 0u : fail == XR_NO_DEPTH ? 3u : 2u));
    }
    for (int fail = XR_STALE_INSTANCE; fail <= XR_UNAVAILABLE_PROC; ++fail) {
        xr = (XrScript){.fail = fail};
        CHECK(vr_connect(mock_runtime, mock_gl) != NULL);
        CHECK(!vr_active() && !xr.live && !xr.session && !xr.allocated);
    }
    xr = (XrScript){.fail = XR_STOP_IN_POLL, .next_state = XR_SESSION_STATE_READY};
    CHECK(!vr_connect(mock_runtime, mock_gl) && vr_active());
    vr_tick();
    CHECK(!vr_active() && !xr.live && !xr.session && !xr.frame && !xr.requested_exit);
    CHECK(xr.nested == 1 && xr.allocated == 4 && xr.deleted == 4);
    for (int fail = XR_BAD_ACTION; fail <= XR_BAD_SPACE; ++fail) {
        xr = (XrScript){.fail = fail, .next_state = XR_SESSION_STATE_READY};
        app.rebuild = true;
        CHECK(!vr_connect(mock_runtime, mock_gl) && vr_active());
        vr_tick();
        CHECK(xr.completed == 1 && !xr.nested && xr.actions == (fail == XR_BAD_ACTION ? 2 : fail == XR_BAD_HAND ? 0 : 3));
        CHECK(vr_stop() && !vr_active() && !xr.live && !xr.session && xr.deleted == 4);
    }
    for (int fail = XR_SHORT_VIEWS; fail <= XR_END_FAIL; ++fail) {
        xr = (XrScript){.fail = fail, .next_state = XR_SESSION_STATE_READY};
        app.rebuild = true;
        CHECK(!vr_connect(mock_runtime, mock_gl) && vr_active());
        bool nested = fail == XR_STOP_IN_DRAW || fail == XR_STOP_IN_END;
        expect_headset_notice = !nested;
        vr_tick();
        CHECK(!expect_headset_notice && !vr_active() && !xr.live && !xr.session && !xr.phase);
        CHECK(xr.requested_exit == 1 && xr.deleted == 4 && xr.nested == nested);
        CHECK(xr.completed + xr.omitted == 1 && xr.completed == (fail >= XR_STOP_IN_END));
        CHECK(xr.released == xr.waited && xr.attached == xr.detached);
        bool both = fail == XR_RIGHT_EYE_FAIL || fail >= XR_STOP_IN_END;
        CHECK(xr.acquired == (fail <= XR_NO_ACQUIRE ? 0 : both ? 2 : 1));
        CHECK(xr.waited == (fail == XR_NO_WAIT || fail == XR_WAIT_TIMEOUT ? 0 : xr.acquired));
        CHECK(xr.attached == (fail <= XR_NO_TEXTURE ? 0 : xr.acquired));
    }
    for (int k = 0; k < 3; k++) {
        xr = (XrScript){.fail = k ? k + 6 : 0};
        app.rebuild = true;
        CHECK(!vr_connect(mock_runtime, mock_gl) && vr_active() && xr.session && xr.chain_count == 2);
        CHECK(xr.allocated == 4 && xr.profile_count == 5 && xr.actions == 3);
        vr_tick();
        CHECK(!xr.frame);
        xr.next_state = XR_SESSION_STATE_READY;
        vr_tick();
        CHECK(xr.completed == 1 && xr.image[0] != xr.image[1]);
        CHECK(fabs(mock_eye().y - 60) < .001 && fabs(mock_eye().x - 75) < .001 &&
              fabs(mock_eye().z - 90) < .001);
        CHECK(fabs(xr.centers[1].x - xr.centers[0].x - 64 / 25.4) < .001);
        if (k == 0) {
            xr.trigger = true;
            vr_tick();
            xr.lost = true;
            vr_tick();
            xr.lost = false;
            xr.trigger = false;
            vr_tick();
            CHECK(xr.omitted == 1 && fabs(mock_eye().x - 75) < .001);
            xr.trigger = true;
            vr_tick();
            xr.paused = true;
            vr_tick();
            xr.paused = false;
            xr.trigger = false;
            vr_tick();
            CHECK(xr.omitted == 2 && fabs(mock_eye().x - 75) < .001);
            xr.trigger = true;
            xr.no_pose = true;
            vr_tick();
            xr.trigger = false;
            xr.no_pose = false;
            vr_tick();
            CHECK(fabs(mock_eye().x - 75) < .001);
            xr.trigger = true;
            vr_tick();
            xr.trigger = false;
            vr_tick();
            CHECK(fabs(mock_eye().x - 75 - 250 / 25.4) < .01);
            xr.squeeze = true;
            vr_tick();
            CHECK(fabs(xr.right.x - sqrt(.5)) < .001);
            vr_tick();
            CHECK(fabs(xr.right.x - sqrt(.5)) < .001);
            xr.squeeze = false;
            vr_tick();
            xr.squeeze = true;
            vr_tick();
            CHECK(fabs(xr.right.x) < .001);
            int frames = xr.frame;
            xr.next_state = XR_SESSION_STATE_STOPPING;
            vr_tick();
            CHECK(xr.frame == frames && vr_active());
            xr.next_state = XR_SESSION_STATE_EXITING;
            vr_tick();
            CHECK(!xr.requested_exit);
        } else if (k == 1) {
            xr.next_state = XR_SESSION_STATE_LOSS_PENDING;
            vr_tick();
            CHECK(!xr.requested_exit);
        } else
            CHECK(vr_active() && command_id("cameras.vr") == CAM_VR && vr_command(CAM_VR) &&
                  xr.requested_exit == 1);
        CHECK(!vr_active() && !xr.live && !xr.session && xr.deleted == 4 && !xr.phase);
    }
    free_faces(&app.faces);
    release_gl();
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    app.walk_base = 0;
    app.view = PLAN_VIEW;
    release_doc(&app.doc);
}
#undef XR_STAGE
#undef XR_VIEWER
#undef XR_DISPLAY
#undef XR_MOVEMENT
#undef XR_HANDLE
#undef mock_BeginSession
#undef mock_EndSession
