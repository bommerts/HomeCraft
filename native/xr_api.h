/* Windows OpenXR 1.0 declarations used by the native viewer.
 * Adapted from Khronos OpenXR SDK (openxr.h, openxr_platform.h and
 * openxr_loader_negotiation.h), https://github.com/KhronosGroup/OpenXR-SDK
 * Copyright 2017-2026 The Khronos Group Inc.
 * SPDX-License-Identifier: MIT
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in
 * all copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
 * THE SOFTWARE.
 */
#pragma once
#include <stdint.h>
#include <windows.h>

typedef uint64_t XrVersion;
typedef int32_t XrStructureType;
typedef uint64_t XrInstanceCreateFlags;
typedef int32_t XrFormFactor;
typedef uint64_t XrSessionCreateFlags;
typedef uint64_t XrSystemId;
typedef int32_t XrReferenceSpaceType;
#if defined(_WIN64)
typedef struct XrAction_T *XrAction;
#else
typedef uint64_t XrAction;
#endif
typedef uint64_t XrPath;
typedef uint64_t XrSpaceLocationFlags;
typedef uint64_t XrSwapchainCreateFlags;
typedef uint64_t XrSwapchainUsageFlags;
typedef int64_t XrDuration;
typedef int32_t XrViewConfigurationType;
typedef int64_t XrTime;
typedef uint32_t XrBool32;
typedef uint64_t XrCompositionLayerFlags;
#if defined(_WIN64)
typedef struct XrSpace_T *XrSpace;
#else
typedef uint64_t XrSpace;
#endif
typedef int32_t XrEnvironmentBlendMode;
typedef uint64_t XrViewStateFlags;
typedef int32_t XrActionType;
#if defined(_WIN64)
typedef struct XrActionSet_T *XrActionSet;
#else
typedef uint64_t XrActionSet;
#endif
#if defined(_WIN64)
typedef struct XrSwapchain_T *XrSwapchain;
#else
typedef uint64_t XrSwapchain;
#endif
#if defined(_WIN64)
typedef struct XrSession_T *XrSession;
#else
typedef uint64_t XrSession;
#endif
typedef int32_t XrSessionState;
typedef int32_t XrLoaderInterfaceStructs;
typedef int32_t XrResult;
#if defined(_WIN64)
typedef struct XrInstance_T *XrInstance;
#else
typedef uint64_t XrInstance;
#endif
typedef void(WINAPI *PFN_xrVoidFunction)(void);
typedef XrResult(WINAPI *PFN_xrGetInstanceProcAddr)(XrInstance instance, const char *name,
                                                    PFN_xrVoidFunction *function);

enum {
    XR_TYPE_INSTANCE_CREATE_INFO = 3,
    XR_TYPE_SYSTEM_GET_INFO = 4,
    XR_TYPE_VIEW_LOCATE_INFO = 6,
    XR_TYPE_VIEW = 7,
    XR_TYPE_SESSION_CREATE_INFO = 8,
    XR_TYPE_SWAPCHAIN_CREATE_INFO = 9,
    XR_TYPE_SESSION_BEGIN_INFO = 10,
    XR_TYPE_VIEW_STATE = 11,
    XR_TYPE_FRAME_END_INFO = 12,
    XR_TYPE_EVENT_DATA_BUFFER = 16,
    XR_TYPE_EVENT_DATA_INSTANCE_LOSS_PENDING = 17,
    XR_TYPE_EVENT_DATA_SESSION_STATE_CHANGED = 18,
    XR_TYPE_ACTION_STATE_BOOLEAN = 23,
    XR_TYPE_ACTION_STATE_POSE = 27,
    XR_TYPE_ACTION_SET_CREATE_INFO = 28,
    XR_TYPE_ACTION_CREATE_INFO = 29,
    XR_TYPE_FRAME_WAIT_INFO = 33,
    XR_TYPE_COMPOSITION_LAYER_PROJECTION = 35,
    XR_TYPE_REFERENCE_SPACE_CREATE_INFO = 37,
    XR_TYPE_ACTION_SPACE_CREATE_INFO = 38,
    XR_TYPE_VIEW_CONFIGURATION_VIEW = 41,
    XR_TYPE_SPACE_LOCATION = 42,
    XR_TYPE_FRAME_STATE = 44,
    XR_TYPE_FRAME_BEGIN_INFO = 46,
    XR_TYPE_COMPOSITION_LAYER_PROJECTION_VIEW = 48,
    XR_TYPE_INTERACTION_PROFILE_SUGGESTED_BINDING = 51,
    XR_TYPE_SWAPCHAIN_IMAGE_ACQUIRE_INFO = 55,
    XR_TYPE_SWAPCHAIN_IMAGE_WAIT_INFO = 56,
    XR_TYPE_SWAPCHAIN_IMAGE_RELEASE_INFO = 57,
    XR_TYPE_ACTION_STATE_GET_INFO = 58,
    XR_TYPE_SESSION_ACTION_SETS_ATTACH_INFO = 60,
    XR_TYPE_ACTIONS_SYNC_INFO = 61,
    XR_TYPE_GRAPHICS_BINDING_OPENGL_WIN32_KHR = 1000023000,
    XR_TYPE_SWAPCHAIN_IMAGE_OPENGL_KHR = 1000023004,
    XR_TYPE_GRAPHICS_REQUIREMENTS_OPENGL_KHR = 1000023005,
    XR_EVENT_UNAVAILABLE = 4,
    XR_SESSION_NOT_FOCUSED = 8,
    XR_FORM_FACTOR_HEAD_MOUNTED_DISPLAY = 1,
    XR_ENVIRONMENT_BLEND_MODE_OPAQUE = 1,
    XR_VIEW_CONFIGURATION_TYPE_PRIMARY_STEREO = 2,
    XR_REFERENCE_SPACE_TYPE_LOCAL = 2,
    XR_REFERENCE_SPACE_TYPE_STAGE = 3,
    XR_ACTION_TYPE_BOOLEAN_INPUT = 1,
    XR_ACTION_TYPE_POSE_INPUT = 4,
    XR_SESSION_STATE_UNKNOWN = 0,
    XR_SESSION_STATE_IDLE = 1,
    XR_SESSION_STATE_READY = 2,
    XR_SESSION_STATE_SYNCHRONIZED = 3,
    XR_SESSION_STATE_VISIBLE = 4,
    XR_SESSION_STATE_FOCUSED = 5,
    XR_SESSION_STATE_STOPPING = 6,
    XR_SESSION_STATE_LOSS_PENDING = 7,
    XR_SESSION_STATE_EXITING = 8,
    XR_LOADER_INTERFACE_STRUCT_LOADER_INFO = 1,
    XR_LOADER_INTERFACE_STRUCT_RUNTIME_REQUEST = 3,
};

typedef struct XrApplicationInfo {
    char applicationName[128];
    uint32_t applicationVersion;
    char engineName[128];
    uint32_t engineVersion;
    XrVersion apiVersion;
} XrApplicationInfo;
typedef struct XrInstanceCreateInfo {
    XrStructureType type;
    const void *next;
    XrInstanceCreateFlags createFlags;
    XrApplicationInfo applicationInfo;
    uint32_t enabledApiLayerCount;
    const char *const *enabledApiLayerNames;
    uint32_t enabledExtensionCount;
    const char *const *enabledExtensionNames;
} XrInstanceCreateInfo;
typedef struct XrEventDataBuffer {
    XrStructureType type;
    const void *next;
    uint8_t varying[4000];
} XrEventDataBuffer;
typedef struct XrSystemGetInfo {
    XrStructureType type;
    const void *next;
    XrFormFactor formFactor;
} XrSystemGetInfo;
typedef struct XrSessionCreateInfo {
    XrStructureType type;
    const void *next;
    XrSessionCreateFlags createFlags;
    XrSystemId systemId;
} XrSessionCreateInfo;
typedef struct XrQuaternionf {
    float x;
    float y;
    float z;
    float w;
} XrQuaternionf;
typedef struct XrVector3f {
    float x;
    float y;
    float z;
} XrVector3f;
typedef struct XrPosef {
    XrQuaternionf orientation;
    XrVector3f position;
} XrPosef;
typedef struct XrReferenceSpaceCreateInfo {
    XrStructureType type;
    const void *next;
    XrReferenceSpaceType referenceSpaceType;
    XrPosef poseInReferenceSpace;
} XrReferenceSpaceCreateInfo;
typedef struct XrActionSpaceCreateInfo {
    XrStructureType type;
    const void *next;
    XrAction action;
    XrPath subactionPath;
    XrPosef poseInActionSpace;
} XrActionSpaceCreateInfo;
typedef struct XrSpaceLocation {
    XrStructureType type;
    void *next;
    XrSpaceLocationFlags locationFlags;
    XrPosef pose;
} XrSpaceLocation;
typedef struct XrViewConfigurationView {
    XrStructureType type;
    void *next;
    uint32_t recommendedImageRectWidth;
    uint32_t maxImageRectWidth;
    uint32_t recommendedImageRectHeight;
    uint32_t maxImageRectHeight;
    uint32_t recommendedSwapchainSampleCount;
    uint32_t maxSwapchainSampleCount;
} XrViewConfigurationView;
typedef struct XrSwapchainCreateInfo {
    XrStructureType type;
    const void *next;
    XrSwapchainCreateFlags createFlags;
    XrSwapchainUsageFlags usageFlags;
    int64_t format;
    uint32_t sampleCount;
    uint32_t width;
    uint32_t height;
    uint32_t faceCount;
    uint32_t arraySize;
    uint32_t mipCount;
} XrSwapchainCreateInfo;
typedef struct XrSwapchainImageBaseHeader {
    XrStructureType type;
    void *next;
} XrSwapchainImageBaseHeader;
typedef struct XrSwapchainImageAcquireInfo {
    XrStructureType type;
    const void *next;
} XrSwapchainImageAcquireInfo;
typedef struct XrSwapchainImageWaitInfo {
    XrStructureType type;
    const void *next;
    XrDuration timeout;
} XrSwapchainImageWaitInfo;
typedef struct XrSwapchainImageReleaseInfo {
    XrStructureType type;
    const void *next;
} XrSwapchainImageReleaseInfo;
typedef struct XrSessionBeginInfo {
    XrStructureType type;
    const void *next;
    XrViewConfigurationType primaryViewConfigurationType;
} XrSessionBeginInfo;
typedef struct XrFrameState {
    XrStructureType type;
    void *next;
    XrTime predictedDisplayTime;
    XrDuration predictedDisplayPeriod;
    XrBool32 shouldRender;
} XrFrameState;
typedef struct XrFrameWaitInfo {
    XrStructureType type;
    const void *next;
} XrFrameWaitInfo;
typedef struct XrFrameBeginInfo {
    XrStructureType type;
    const void *next;
} XrFrameBeginInfo;
typedef struct XrCompositionLayerBaseHeader {
    XrStructureType type;
    const void *next;
    XrCompositionLayerFlags layerFlags;
    XrSpace space;
} XrCompositionLayerBaseHeader;
typedef struct XrFrameEndInfo {
    XrStructureType type;
    const void *next;
    XrTime displayTime;
    XrEnvironmentBlendMode environmentBlendMode;
    uint32_t layerCount;
    const XrCompositionLayerBaseHeader *const *layers;
} XrFrameEndInfo;
typedef struct XrViewState {
    XrStructureType type;
    void *next;
    XrViewStateFlags viewStateFlags;
} XrViewState;
typedef struct XrViewLocateInfo {
    XrStructureType type;
    const void *next;
    XrViewConfigurationType viewConfigurationType;
    XrTime displayTime;
    XrSpace space;
} XrViewLocateInfo;
typedef struct XrFovf {
    float angleLeft;
    float angleRight;
    float angleUp;
    float angleDown;
} XrFovf;
typedef struct XrView {
    XrStructureType type;
    void *next;
    XrPosef pose;
    XrFovf fov;
} XrView;
typedef struct XrActionSetCreateInfo {
    XrStructureType type;
    const void *next;
    char actionSetName[64];
    char localizedActionSetName[128];
    uint32_t priority;
} XrActionSetCreateInfo;
typedef struct XrActionCreateInfo {
    XrStructureType type;
    const void *next;
    char actionName[64];
    XrActionType actionType;
    uint32_t countSubactionPaths;
    const XrPath *subactionPaths;
    char localizedActionName[128];
} XrActionCreateInfo;
typedef struct XrActionSuggestedBinding {
    XrAction action;
    XrPath binding;
} XrActionSuggestedBinding;
typedef struct XrInteractionProfileSuggestedBinding {
    XrStructureType type;
    const void *next;
    XrPath interactionProfile;
    uint32_t countSuggestedBindings;
    const XrActionSuggestedBinding *suggestedBindings;
} XrInteractionProfileSuggestedBinding;
typedef struct XrSessionActionSetsAttachInfo {
    XrStructureType type;
    const void *next;
    uint32_t countActionSets;
    const XrActionSet *actionSets;
} XrSessionActionSetsAttachInfo;
typedef struct XrActionStateGetInfo {
    XrStructureType type;
    const void *next;
    XrAction action;
    XrPath subactionPath;
} XrActionStateGetInfo;
typedef struct XrActionStateBoolean {
    XrStructureType type;
    void *next;
    XrBool32 currentState;
    XrBool32 changedSinceLastSync;
    XrTime lastChangeTime;
    XrBool32 isActive;
} XrActionStateBoolean;
typedef struct XrActionStatePose {
    XrStructureType type;
    void *next;
    XrBool32 isActive;
} XrActionStatePose;
typedef struct XrActiveActionSet {
    XrActionSet actionSet;
    XrPath subactionPath;
} XrActiveActionSet;
typedef struct XrActionsSyncInfo {
    XrStructureType type;
    const void *next;
    uint32_t countActiveActionSets;
    const XrActiveActionSet *activeActionSets;
} XrActionsSyncInfo;
typedef struct XrOffset2Di {
    int32_t x;
    int32_t y;
} XrOffset2Di;
typedef struct XrExtent2Di {
    int32_t width;
    int32_t height;
} XrExtent2Di;
typedef struct XrRect2Di {
    XrOffset2Di offset;
    XrExtent2Di extent;
} XrRect2Di;
typedef struct XrSwapchainSubImage {
    XrSwapchain swapchain;
    XrRect2Di imageRect;
    uint32_t imageArrayIndex;
} XrSwapchainSubImage;
typedef struct XrCompositionLayerProjectionView {
    XrStructureType type;
    const void *next;
    XrPosef pose;
    XrFovf fov;
    XrSwapchainSubImage subImage;
} XrCompositionLayerProjectionView;
typedef struct XrCompositionLayerProjection {
    XrStructureType type;
    const void *next;
    XrCompositionLayerFlags layerFlags;
    XrSpace space;
    uint32_t viewCount;
    const XrCompositionLayerProjectionView *views;
} XrCompositionLayerProjection;
typedef struct XrEventDataSessionStateChanged {
    XrStructureType type;
    const void *next;
    XrSession session;
    XrSessionState state;
    XrTime time;
} XrEventDataSessionStateChanged;
typedef struct XrGraphicsBindingOpenGLWin32KHR {
    XrStructureType type;
    const void *next;
    HDC hDC;
    HGLRC hGLRC;
} XrGraphicsBindingOpenGLWin32KHR;
typedef struct XrSwapchainImageOpenGLKHR {
    XrStructureType type;
    void *next;
    uint32_t image;
} XrSwapchainImageOpenGLKHR;
typedef struct XrGraphicsRequirementsOpenGLKHR {
    XrStructureType type;
    void *next;
    XrVersion minApiVersionSupported;
    XrVersion maxApiVersionSupported;
} XrGraphicsRequirementsOpenGLKHR;
typedef struct XrNegotiateLoaderInfo {
    XrLoaderInterfaceStructs structType;
    uint32_t structVersion;
    size_t structSize;
    uint32_t minInterfaceVersion;
    uint32_t maxInterfaceVersion;
    XrVersion minApiVersion;
    XrVersion maxApiVersion;
} XrNegotiateLoaderInfo;
typedef struct XrNegotiateRuntimeRequest {
    XrLoaderInterfaceStructs structType;
    uint32_t structVersion;
    size_t structSize;
    uint32_t runtimeInterfaceVersion;
    XrVersion runtimeApiVersion;
    PFN_xrGetInstanceProcAddr getInstanceProcAddr;
} XrNegotiateRuntimeRequest;
typedef XrResult(WINAPI *PFN_xrCreateInstance)(const XrInstanceCreateInfo *createInfo, XrInstance *instance);
typedef XrResult(WINAPI *PFN_xrDestroyInstance)(XrInstance instance);
typedef XrResult(WINAPI *PFN_xrGetSystem)(XrInstance instance, const XrSystemGetInfo *getInfo,
                                          XrSystemId *systemId);
typedef XrResult(WINAPI *PFN_xrGetOpenGLGraphicsRequirementsKHR)(
    XrInstance instance, XrSystemId systemId, XrGraphicsRequirementsOpenGLKHR *graphicsRequirements);
typedef XrResult(WINAPI *PFN_xrCreateSession)(XrInstance instance, const XrSessionCreateInfo *createInfo,
                                              XrSession *session);
typedef XrResult(WINAPI *PFN_xrDestroySession)(XrSession session);
typedef XrResult(WINAPI *PFN_xrCreateReferenceSpace)(XrSession session,
                                                     const XrReferenceSpaceCreateInfo *createInfo,
                                                     XrSpace *space);
typedef XrResult(WINAPI *PFN_xrEnumerateViewConfigurationViews)(XrInstance instance, XrSystemId systemId,
                                                                XrViewConfigurationType viewConfigurationType,
                                                                uint32_t viewCapacityInput,
                                                                uint32_t *viewCountOutput,
                                                                XrViewConfigurationView *views);
typedef XrResult(WINAPI *PFN_xrEnumerateSwapchainFormats)(XrSession session, uint32_t formatCapacityInput,
                                                          uint32_t *formatCountOutput, int64_t *formats);
typedef XrResult(WINAPI *PFN_xrCreateSwapchain)(XrSession session, const XrSwapchainCreateInfo *createInfo,
                                                XrSwapchain *swapchain);
typedef XrResult(WINAPI *PFN_xrEnumerateSwapchainImages)(XrSwapchain swapchain, uint32_t imageCapacityInput,
                                                         uint32_t *imageCountOutput,
                                                         XrSwapchainImageBaseHeader *images);
typedef XrResult(WINAPI *PFN_xrAcquireSwapchainImage)(XrSwapchain swapchain,
                                                      const XrSwapchainImageAcquireInfo *acquireInfo,
                                                      uint32_t *index);
typedef XrResult(WINAPI *PFN_xrWaitSwapchainImage)(XrSwapchain swapchain,
                                                   const XrSwapchainImageWaitInfo *waitInfo);
typedef XrResult(WINAPI *PFN_xrReleaseSwapchainImage)(XrSwapchain swapchain,
                                                      const XrSwapchainImageReleaseInfo *releaseInfo);
typedef XrResult(WINAPI *PFN_xrBeginSession)(XrSession session, const XrSessionBeginInfo *beginInfo);
typedef XrResult(WINAPI *PFN_xrEndSession)(XrSession session);
typedef XrResult(WINAPI *PFN_xrRequestExitSession)(XrSession session);
typedef XrResult(WINAPI *PFN_xrWaitFrame)(XrSession session, const XrFrameWaitInfo *frameWaitInfo,
                                          XrFrameState *frameState);
typedef XrResult(WINAPI *PFN_xrBeginFrame)(XrSession session, const XrFrameBeginInfo *frameBeginInfo);
typedef XrResult(WINAPI *PFN_xrEndFrame)(XrSession session, const XrFrameEndInfo *frameEndInfo);
typedef XrResult(WINAPI *PFN_xrLocateViews)(XrSession session, const XrViewLocateInfo *viewLocateInfo,
                                            XrViewState *viewState, uint32_t viewCapacityInput,
                                            uint32_t *viewCountOutput, XrView *views);
typedef XrResult(WINAPI *PFN_xrPollEvent)(XrInstance instance, XrEventDataBuffer *eventData);
typedef XrResult(WINAPI *PFN_xrStringToPath)(XrInstance instance, const char *pathString, XrPath *path);
typedef XrResult(WINAPI *PFN_xrCreateActionSet)(XrInstance instance, const XrActionSetCreateInfo *createInfo,
                                                XrActionSet *actionSet);
typedef XrResult(WINAPI *PFN_xrCreateAction)(XrActionSet actionSet, const XrActionCreateInfo *createInfo,
                                             XrAction *action);
typedef XrResult(WINAPI *PFN_xrSuggestInteractionProfileBindings)(
    XrInstance instance, const XrInteractionProfileSuggestedBinding *suggestedBindings);
typedef XrResult(WINAPI *PFN_xrCreateActionSpace)(XrSession session, const XrActionSpaceCreateInfo *createInfo,
                                                  XrSpace *space);
typedef XrResult(WINAPI *PFN_xrAttachSessionActionSets)(XrSession session,
                                                        const XrSessionActionSetsAttachInfo *attachInfo);
typedef XrResult(WINAPI *PFN_xrSyncActions)(XrSession session, const XrActionsSyncInfo *syncInfo);
typedef XrResult(WINAPI *PFN_xrGetActionStateBoolean)(XrSession session, const XrActionStateGetInfo *getInfo,
                                                      XrActionStateBoolean *state);
typedef XrResult(WINAPI *PFN_xrGetActionStatePose)(XrSession session, const XrActionStateGetInfo *getInfo,
                                                   XrActionStatePose *state);
typedef XrResult(WINAPI *PFN_xrLocateSpace)(XrSpace space, XrSpace baseSpace, XrTime time,
                                            XrSpaceLocation *location);
typedef XrResult(WINAPI *PFN_xrNegotiateLoaderRuntimeInterface)(const XrNegotiateLoaderInfo *loaderInfo,
                                                                XrNegotiateRuntimeRequest *runtimeRequest);
#define XR_FUNCTIONS(X)                                                                                        \
    X(DestroyInstance)                                                                                         \
    X(GetSystem)                                                                                               \
    X(GetOpenGLGraphicsRequirementsKHR)                                                                        \
    X(CreateSession)                                                                                           \
    X(DestroySession)                                                                                          \
    X(CreateReferenceSpace)                                                                                    \
    X(EnumerateViewConfigurationViews)                                                                         \
    X(EnumerateSwapchainFormats)                                                                               \
    X(CreateSwapchain)                                                                                         \
    X(EnumerateSwapchainImages)                                                                                \
    X(AcquireSwapchainImage)                                                                                   \
    X(WaitSwapchainImage)                                                                                      \
    X(ReleaseSwapchainImage)                                                                                   \
    X(BeginSession)                                                                                            \
    X(EndSession)                                                                                              \
    X(RequestExitSession)                                                                                      \
    X(WaitFrame)                                                                                               \
    X(BeginFrame)                                                                                              \
    X(EndFrame)                                                                                                \
    X(LocateViews)                                                                                             \
    X(PollEvent)                                                                                               \
    X(StringToPath)                                                                                            \
    X(CreateActionSet)                                                                                         \
    X(CreateAction)                                                                                            \
    X(SuggestInteractionProfileBindings)                                                                       \
    X(CreateActionSpace)                                                                                       \
    X(AttachSessionActionSets)                                                                                 \
    X(SyncActions)                                                                                             \
    X(GetActionStateBoolean)                                                                                   \
    X(GetActionStatePose)                                                                                      \
    X(LocateSpace)

// Pass both entry points explicitly so the renderer can run with any compatible runtime.
typedef PROC(WINAPI *XrGraphicsProc)(LPCSTR name);
const wchar_t *vr_connect(PFN_xrGetInstanceProcAddr runtime, XrGraphicsProc resolve);

// Process state changes on the same thread as the graphics context.
typedef enum { XR_KEEP, XR_CLOSE, XR_FAILURE } XrTransition;
XrTransition session_event(XrSession session, XrSessionState state, int *running, PFN_xrBeginSession begin,
                           PFN_xrEndSession end);
