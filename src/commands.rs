use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct Binding {
    pub id: *mut i8,
    pub cmd: i32,
}
static mut bindings: [Binding; 716] = unsafe {
    [
        Binding {
            id: c"@EXIT_APP".as_ptr().cast_mut(),
            cmd: EXIT_APP,
        },
        Binding {
            id: c"@RECOVER".as_ptr().cast_mut(),
            cmd: RECOVER,
        },
        Binding {
            id: c"@IMPORT_PROFILE".as_ptr().cast_mut(),
            cmd: IMPORT_PROFILE,
        },
        Binding {
            id: c"@DWG_FILE".as_ptr().cast_mut(),
            cmd: DWG_FILE,
        },
        Binding {
            id: c"@DWG_ALL_FILE".as_ptr().cast_mut(),
            cmd: DWG_ALL_FILE,
        },
        Binding {
            id: c"@OBJ_FILE".as_ptr().cast_mut(),
            cmd: OBJ_FILE,
        },
        Binding {
            id: c"@GLB_FILE".as_ptr().cast_mut(),
            cmd: GLB_FILE,
        },
        Binding {
            id: c"@GLTF_FILE".as_ptr().cast_mut(),
            cmd: GLTF_FILE,
        },
        Binding {
            id: c"@USDZ_FILE".as_ptr().cast_mut(),
            cmd: USDZ_FILE,
        },
        Binding {
            id: c"@DAE_FILE".as_ptr().cast_mut(),
            cmd: DAE_FILE,
        },
        Binding {
            id: c"@STUDIO_FILE".as_ptr().cast_mut(),
            cmd: STUDIO_FILE,
        },
        Binding {
            id: c"@STL_FILE".as_ptr().cast_mut(),
            cmd: STL_FILE,
        },
        Binding {
            id: c"@TRACE_FILE".as_ptr().cast_mut(),
            cmd: TRACE_FILE,
        },
        Binding {
            id: c"@ORBIT_FILE".as_ptr().cast_mut(),
            cmd: ORBIT_FILE,
        },
        Binding {
            id: c"@CSV_FILE".as_ptr().cast_mut(),
            cmd: CSV_FILE,
        },
        Binding {
            id: c"@EDIT_SEARCH".as_ptr().cast_mut(),
            cmd: EDIT_SEARCH,
        },
        Binding {
            id: c"@ACTION_HISTORY".as_ptr().cast_mut(),
            cmd: ACTION_HISTORY,
        },
        Binding {
            id: c"@ROTATE_ITEM".as_ptr().cast_mut(),
            cmd: ROTATE_ITEM,
        },
        Binding {
            id: c"@MIRROR".as_ptr().cast_mut(),
            cmd: MIRROR,
        },
        Binding {
            id: c"@ROOM_BOUNDARY".as_ptr().cast_mut(),
            cmd: ROOM_BOUNDARY,
        },
        Binding {
            id: c"@STAIR_DOWN".as_ptr().cast_mut(),
            cmd: STAIR_DOWN,
        },
        Binding {
            id: c"@STAIR_DEFAULTS".as_ptr().cast_mut(),
            cmd: STAIR_DEFAULTS,
        },
        Binding {
            id: c"@DECK_DETAILS".as_ptr().cast_mut(),
            cmd: DECK_DETAILS,
        },
        Binding {
            id: c"@FRAME_LEVEL".as_ptr().cast_mut(),
            cmd: FRAME_LEVEL,
        },
        Binding {
            id: c"@FRAME_HEADERS".as_ptr().cast_mut(),
            cmd: FRAME_HEADERS,
        },
        Binding {
            id: c"@FRAME_KEEP".as_ptr().cast_mut(),
            cmd: FRAME_KEEP,
        },
        Binding {
            id: c"@CAB_FRONTS".as_ptr().cast_mut(),
            cmd: CAB_FRONTS,
        },
        Binding {
            id: c"@CAB_RESET".as_ptr().cast_mut(),
            cmd: CAB_RESET,
        },
        Binding {
            id: c"@MOLD_COVERINGS".as_ptr().cast_mut(),
            cmd: MOLD_COVERINGS,
        },
        Binding {
            id: c"@OPENING_DEFAULTS".as_ptr().cast_mut(),
            cmd: OPENING_DEFAULTS,
        },
        Binding {
            id: c"@FX_LAND".as_ptr().cast_mut(),
            cmd: FX_LAND,
        },
        Binding {
            id: c"@FX_REPORT".as_ptr().cast_mut(),
            cmd: FX_REPORT,
        },
        Binding {
            id: c"@SITE_UNDO_POINT".as_ptr().cast_mut(),
            cmd: SITE_UNDO_POINT,
        },
        Binding {
            id: c"@PLANT_SCHEDULE".as_ptr().cast_mut(),
            cmd: PLANT_SCHEDULE,
        },
        Binding {
            id: c"@PLANT_DEFAULTS".as_ptr().cast_mut(),
            cmd: PLANT_DEFAULTS,
        },
        Binding {
            id: c"@NOTE_ADD_LEADER".as_ptr().cast_mut(),
            cmd: NOTE_ADD_LEADER,
        },
        Binding {
            id: c"@NOTE_CLEAR_LEADERS".as_ptr().cast_mut(),
            cmd: NOTE_CLEAR_LEADERS,
        },
        Binding {
            id: c"@NOTE_STYLES".as_ptr().cast_mut(),
            cmd: NOTE_STYLES,
        },
        Binding {
            id: c"@NOTE_DEFAULTS".as_ptr().cast_mut(),
            cmd: NOTE_DEFAULTS,
        },
        Binding {
            id: c"@CAD_SPLIT_LINES".as_ptr().cast_mut(),
            cmd: CAD_SPLIT_LINES,
        },
        Binding {
            id: c"@CAD_TERRAIN".as_ptr().cast_mut(),
            cmd: CAD_TERRAIN,
        },
        Binding {
            id: c"@CAD_DEFAULTS".as_ptr().cast_mut(),
            cmd: CAD_DEFAULTS,
        },
        Binding {
            id: c"@NEW_LAYER".as_ptr().cast_mut(),
            cmd: NEW_LAYER,
        },
        Binding {
            id: c"@MANAGE_LAYERS".as_ptr().cast_mut(),
            cmd: MANAGE_LAYERS,
        },
        Binding {
            id: c"@LAYER_PRESETS".as_ptr().cast_mut(),
            cmd: LAYER_PRESETS,
        },
        Binding {
            id: c"@MAT_CATALOG".as_ptr().cast_mut(),
            cmd: MAT_CATALOG,
        },
        Binding {
            id: c"@MAT_KEEP".as_ptr().cast_mut(),
            cmd: MAT_KEEP,
        },
        Binding {
            id: c"@MAT_OPTIONS".as_ptr().cast_mut(),
            cmd: MAT_OPTIONS,
        },
        Binding {
            id: c"@PATH_FROM_CAD".as_ptr().cast_mut(),
            cmd: PATH_FROM_CAD,
        },
        Binding {
            id: c"@LOAD_CAMERA".as_ptr().cast_mut(),
            cmd: LOAD_CAMERA,
        },
        Binding {
            id: c"@TOGGLE_SIDE".as_ptr().cast_mut(),
            cmd: TOGGLE_SIDE,
        },
        Binding {
            id: c"edit.deleteObjects".as_ptr().cast_mut(),
            cmd: DELETE_OBJECTS,
        },
        Binding {
            id: c"view.lineWeights".as_ptr().cast_mut(),
            cmd: SHOW_LINE_WEIGHTS,
        },
        Binding {
            id: c"window.showInProjectBrowser".as_ptr().cast_mut(),
            cmd: VIEW_PROJECT,
        },
        Binding {
            id: c"materials.copySelected".as_ptr().cast_mut(),
            cmd: MAT_DUPLICATE,
        },
        Binding {
            id: c"materials.useDefault".as_ptr().cast_mut(),
            cmd: MAT_RESTORE,
        },
        Binding {
            id: c"edit.replaceFromLibrary".as_ptr().cast_mut(),
            cmd: REPLACE_LIBRARY,
        },
        Binding {
            id: c"file.autoArchives".as_ptr().cast_mut(),
            cmd: AUTO_ARCHIVES,
        },
        Binding {
            id: c"window.swap".as_ptr().cast_mut(),
            cmd: VIEW_SWAP,
        },
        Binding {
            id: c"window.nextTab".as_ptr().cast_mut(),
            cmd: VIEW_NEXT,
        },
        Binding {
            id: c"window.prevTab".as_ptr().cast_mut(),
            cmd: VIEW_PREVIOUS,
        },
        Binding {
            id: c"window.tabWindows".as_ptr().cast_mut(),
            cmd: VIEW_TABS,
        },
        Binding {
            id: c"window.tileH".as_ptr().cast_mut(),
            cmd: VIEW_HORIZONTAL,
        },
        Binding {
            id: c"window.tileV".as_ptr().cast_mut(),
            cmd: VIEW_VERTICAL,
        },
        Binding {
            id: c"window.view1".as_ptr().cast_mut(),
            cmd: VIEW_FIRST + 0,
        },
        Binding {
            id: c"window.view2".as_ptr().cast_mut(),
            cmd: VIEW_FIRST + 1,
        },
        Binding {
            id: c"window.view3".as_ptr().cast_mut(),
            cmd: VIEW_FIRST + 2,
        },
        Binding {
            id: c"window.view4".as_ptr().cast_mut(),
            cmd: VIEW_FIRST + 3,
        },
        Binding {
            id: c"window.view5".as_ptr().cast_mut(),
            cmd: VIEW_FIRST + 4,
        },
        Binding {
            id: c"window.view6".as_ptr().cast_mut(),
            cmd: VIEW_FIRST + 5,
        },
        Binding {
            id: c"window.view7".as_ptr().cast_mut(),
            cmd: VIEW_FIRST + 6,
        },
        Binding {
            id: c"window.view8".as_ptr().cast_mut(),
            cmd: VIEW_FIRST + 7,
        },
        Binding {
            id: c"window.moreWindows".as_ptr().cast_mut(),
            cmd: VIEW_MORE,
        },
        Binding {
            id: c"window.closeView".as_ptr().cast_mut(),
            cmd: VIEW_CLOSE,
        },
        Binding {
            id: c"window.closeAll3d".as_ptr().cast_mut(),
            cmd: VIEW_CLOSE_3D,
        },
        Binding {
            id: c"window.closeAll".as_ptr().cast_mut(),
            cmd: VIEW_CLOSE_ALL,
        },
        Binding {
            id: c"window.side.library-browser".as_ptr().cast_mut(),
            cmd: DOCK_FIRST + 0,
        },
        Binding {
            id: c"window.side.materials".as_ptr().cast_mut(),
            cmd: DOCK_FIRST + 1,
        },
        Binding {
            id: c"window.side.layers".as_ptr().cast_mut(),
            cmd: DOCK_FIRST + 2,
        },
        Binding {
            id: c"window.side.project-browser".as_ptr().cast_mut(),
            cmd: DOCK_FIRST + 3,
        },
        Binding {
            id: c"window.side.tool-palette".as_ptr().cast_mut(),
            cmd: DOCK_FIRST + 4,
        },
        Binding {
            id: c"window.side.properties".as_ptr().cast_mut(),
            cmd: DOCK_FIRST + 5,
        },
        Binding {
            id: c"window.side.action-history".as_ptr().cast_mut(),
            cmd: DOCK_FIRST + 6,
        },
        Binding {
            id: c"window.side.walkthrough-preview".as_ptr().cast_mut(),
            cmd: DOCK_FIRST + 7,
        },
        Binding {
            id: c"window.side.cameras".as_ptr().cast_mut(),
            cmd: DOCK_FIRST + 8,
        },
        Binding {
            id: c"window.side.estimate".as_ptr().cast_mut(),
            cmd: DOCK_FIRST + 9,
        },
        Binding {
            id: c"window.side.library".as_ptr().cast_mut(),
            cmd: DOCK_FIRST + 10,
        },
        Binding {
            id: c"window.side.openings-library".as_ptr().cast_mut(),
            cmd: DOCK_FIRST + 11,
        },
        Binding {
            id: c"window.restoreSideWindows".as_ptr().cast_mut(),
            cmd: DOCK_RESTORE,
        },
        Binding {
            id: c"layout.sendToLayout".as_ptr().cast_mut(),
            cmd: LY_SEND,
        },
        Binding {
            id: c"layout.draw.text".as_ptr().cast_mut(),
            cmd: LY_TEXT,
        },
        Binding {
            id: c"layout.draw.callout".as_ptr().cast_mut(),
            cmd: LY_CALLOUT,
        },
        Binding {
            id: c"layout.draw.dim".as_ptr().cast_mut(),
            cmd: LY_DIM,
        },
        Binding {
            id: c"layout.draw.line".as_ptr().cast_mut(),
            cmd: LY_LINE,
        },
        Binding {
            id: c"layout.draw.arrow".as_ptr().cast_mut(),
            cmd: LY_ARROW,
        },
        Binding {
            id: c"layout.draw.rect".as_ptr().cast_mut(),
            cmd: LY_RECT,
        },
        Binding {
            id: c"layout.draw.circle".as_ptr().cast_mut(),
            cmd: LY_CIRCLE,
        },
        Binding {
            id: c"layout.draw.cloud".as_ptr().cast_mut(),
            cmd: LY_CLOUD,
        },
        Binding {
            id: c"layout.draw.pageTable".as_ptr().cast_mut(),
            cmd: LY_PAGES,
        },
        Binding {
            id: c"layout.draw.revisionTable".as_ptr().cast_mut(),
            cmd: LY_REVISIONS,
        },
        Binding {
            id: c"layout.zoomIn".as_ptr().cast_mut(),
            cmd: LY_ZOOM_IN,
        },
        Binding {
            id: c"layout.zoomOut".as_ptr().cast_mut(),
            cmd: LY_ZOOM_OUT,
        },
        Binding {
            id: c"layout.fitSheet".as_ptr().cast_mut(),
            cmd: LY_FIT,
        },
        Binding {
            id: c"layout.addImage".as_ptr().cast_mut(),
            cmd: LY_IMAGE,
        },
        Binding {
            id: c"view.drawingSheet".as_ptr().cast_mut(),
            cmd: LY_OUTLINE,
        },
        Binding {
            id: c"file.newLayout".as_ptr().cast_mut(),
            cmd: LY_NEW,
        },
        Binding {
            id: c"layout.exportPlanPdf".as_ptr().cast_mut(),
            cmd: LY_PLAN_PDF,
        },
        Binding {
            id: c"layout.exportSheetPdf".as_ptr().cast_mut(),
            cmd: LY_SHEET_PDF,
        },
        Binding {
            id: c"file.printPreview".as_ptr().cast_mut(),
            cmd: LY_PREVIEW,
        },
        Binding {
            id: c"file.drawingSheetSetup".as_ptr().cast_mut(),
            cmd: LY_SETUP,
        },
        Binding {
            id: c"layout.newSheet".as_ptr().cast_mut(),
            cmd: LY_AFTER,
        },
        Binding {
            id: c"layout.insertBefore".as_ptr().cast_mut(),
            cmd: LY_BEFORE,
        },
        Binding {
            id: c"layout.duplicateSheet".as_ptr().cast_mut(),
            cmd: LY_COPY,
        },
        Binding {
            id: c"layout.deleteSheet".as_ptr().cast_mut(),
            cmd: LY_DELETE,
        },
        Binding {
            id: c"layout.exchangePrev".as_ptr().cast_mut(),
            cmd: LY_UP,
        },
        Binding {
            id: c"layout.exchangeNext".as_ptr().cast_mut(),
            cmd: LY_DOWN,
        },
        Binding {
            id: c"layout.changePage".as_ptr().cast_mut(),
            cmd: LY_CHANGE,
        },
        Binding {
            id: c"layout.renumber".as_ptr().cast_mut(),
            cmd: LY_RENUMBER,
        },
        Binding {
            id: c"layout.defaultSheets".as_ptr().cast_mut(),
            cmd: LY_DEFAULTS,
        },
        Binding {
            id: c"layout.editTitleBlock".as_ptr().cast_mut(),
            cmd: LY_TITLE,
        },
        Binding {
            id: c"layout.masterPage".as_ptr().cast_mut(),
            cmd: LY_MASTER,
        },
        Binding {
            id: c"layout.displayOptions".as_ptr().cast_mut(),
            cmd: LY_DISPLAY,
        },
        Binding {
            id: c"layout.addPlan".as_ptr().cast_mut(),
            cmd: LY_PLAN,
        },
        Binding {
            id: c"layout.add3d".as_ptr().cast_mut(),
            cmd: LY_3D,
        },
        Binding {
            id: c"layout.addElevation".as_ptr().cast_mut(),
            cmd: LY_ELEVATION,
        },
        Binding {
            id: c"layout.addSchedule".as_ptr().cast_mut(),
            cmd: LY_SCHEDULE,
        },
        Binding {
            id: c"layout.refresh3d".as_ptr().cast_mut(),
            cmd: LY_UPDATE,
        },
        Binding {
            id: c"layout.updateLive".as_ptr().cast_mut(),
            cmd: LY_LIVE,
        },
        Binding {
            id: c"layout.updatePlotLines".as_ptr().cast_mut(),
            cmd: LY_PLOTS,
        },
        Binding {
            id: c"layout.addRevision".as_ptr().cast_mut(),
            cmd: LY_REVISION,
        },
        Binding {
            id: c"layout.prevSheet".as_ptr().cast_mut(),
            cmd: LY_PREV,
        },
        Binding {
            id: c"layout.nextSheet".as_ptr().cast_mut(),
            cmd: LY_NEXT,
        },
        Binding {
            id: c"file.sample".as_ptr().cast_mut(),
            cmd: SAMPLE_HOUSE,
        },
        Binding {
            id: c"schedules.open".as_ptr().cast_mut(),
            cmd: SCHEDULES,
        },
        Binding {
            id: c"schedules.door".as_ptr().cast_mut(),
            cmd: SCHED_DOOR,
        },
        Binding {
            id: c"schedules.window".as_ptr().cast_mut(),
            cmd: SCHED_WINDOW,
        },
        Binding {
            id: c"schedules.roomFinish".as_ptr().cast_mut(),
            cmd: SCHED_FINISH,
        },
        Binding {
            id: c"schedules.wall".as_ptr().cast_mut(),
            cmd: SCHED_WALL,
        },
        Binding {
            id: c"schedules.note".as_ptr().cast_mut(),
            cmd: SCHED_NOTE,
        },
        Binding {
            id: c"estimating.floor".as_ptr().cast_mut(),
            cmd: COST_FLOOR,
        },
        Binding {
            id: c"estimating.selection".as_ptr().cast_mut(),
            cmd: COST_SELECTED,
        },
        Binding {
            id: c"estimating.room".as_ptr().cast_mut(),
            cmd: COST_ROOM,
        },
        Binding {
            id: c"estimating.prices".as_ptr().cast_mut(),
            cmd: COST_MASTER,
        },
        Binding {
            id: c"estimating.settings".as_ptr().cast_mut(),
            cmd: COST_MANAGE,
        },
        Binding {
            id: c"estimating.report".as_ptr().cast_mut(),
            cmd: COST_REPORT,
        },
        Binding {
            id: c"estimating.fromMaster".as_ptr().cast_mut(),
            cmd: COST_PULL,
        },
        Binding {
            id: c"estimating.toMaster".as_ptr().cast_mut(),
            cmd: COST_PUSH,
        },
        Binding {
            id: c"rendering.technique.pbr".as_ptr().cast_mut(),
            cmd: R_PBR,
        },
        Binding {
            id: c"rendering.technique.glass".as_ptr().cast_mut(),
            cmd: R_GLASS,
        },
        Binding {
            id: c"rendering.technique.technical".as_ptr().cast_mut(),
            cmd: R_TECH,
        },
        Binding {
            id: c"rendering.technique.watercolor".as_ptr().cast_mut(),
            cmd: R_WATER,
        },
        Binding {
            id: c"rendering.technique.handdrawn".as_ptr().cast_mut(),
            cmd: R_HAND,
        },
        Binding {
            id: c"rendering.technique.duotone".as_ptr().cast_mut(),
            cmd: R_DUO,
        },
        Binding {
            id: c"rendering.technique.next".as_ptr().cast_mut(),
            cmd: R_NEXT,
        },
        Binding {
            id: c"rendering.technique.prev".as_ptr().cast_mut(),
            cmd: R_PREV,
        },
        Binding {
            id: c"rendering.options".as_ptr().cast_mut(),
            cmd: R_OPTIONS,
        },
        Binding {
            id: c"rendering.reflections".as_ptr().cast_mut(),
            cmd: R_REFLECT,
        },
        Binding {
            id: c"rendering.depthCue".as_ptr().cast_mut(),
            cmd: R_DEPTH,
        },
        Binding {
            id: c"rendering.slider".as_ptr().cast_mut(),
            cmd: R_SLICE,
        },
        Binding {
            id: c"rendering.denoise".as_ptr().cast_mut(),
            cmd: R_DENOISE,
        },
        Binding {
            id: c"rendering.backdrop.rotate".as_ptr().cast_mut(),
            cmd: R_ROTATE,
        },
        Binding {
            id: c"rendering.handDrawnOnTop".as_ptr().cast_mut(),
            cmd: R_EDGES,
        },
        Binding {
            id: c"rendering.ao".as_ptr().cast_mut(),
            cmd: R_AO,
        },
        Binding {
            id: c"rendering.bloom".as_ptr().cast_mut(),
            cmd: R_BLOOM,
        },
        Binding {
            id: c"rendering.sun.sky".as_ptr().cast_mut(),
            cmd: R_SKY,
        },
        Binding {
            id: c"rendering.backdrop".as_ptr().cast_mut(),
            cmd: R_BACKDROP,
        },
        Binding {
            id: c"rendering.importBackdrop".as_ptr().cast_mut(),
            cmd: R_IMPORT,
        },
        Binding {
            id: c"rendering.saveImage".as_ptr().cast_mut(),
            cmd: R_EXPORT,
        },
        Binding {
            id: c"rendering.showBar".as_ptr().cast_mut(),
            cmd: R_BAR,
        },
        Binding {
            id: c"rendering.sun.dateTime".as_ptr().cast_mut(),
            cmd: SUN_DATE,
        },
        Binding {
            id: c"rendering.sun.study".as_ptr().cast_mut(),
            cmd: SUN_STUDY,
        },
        Binding {
            id: c"rendering.sun.images".as_ptr().cast_mut(),
            cmd: SUN_IMAGES,
        },
        Binding {
            id: c"rendering.sun.now".as_ptr().cast_mut(),
            cmd: SUN_NOW,
        },
        Binding {
            id: c"rendering.sun.toggle".as_ptr().cast_mut(),
            cmd: SUN_ON,
        },
        Binding {
            id: c"rendering.sun.move".as_ptr().cast_mut(),
            cmd: SUN_MOVE,
        },
        Binding {
            id: c"rendering.moon.move".as_ptr().cast_mut(),
            cmd: MOON_MOVE,
        },
        Binding {
            id: c"rendering.sun.nightLights".as_ptr().cast_mut(),
            cmd: SUN_NIGHT,
        },
        Binding {
            id: c"sunangle.makeShadow".as_ptr().cast_mut(),
            cmd: SUN_SHAPE,
        },
        Binding {
            id: c"sunangle.deleteShadow".as_ptr().cast_mut(),
            cmd: SUN_CLEAR,
        },
        Binding {
            id: c"cameras.vr".as_ptr().cast_mut(),
            cmd: CAM_VR,
        },
        Binding {
            id: c"cameras.recordStart".as_ptr().cast_mut(),
            cmd: WALK_RECORD,
        },
        Binding {
            id: c"cameras.recordPause".as_ptr().cast_mut(),
            cmd: WALK_PAUSE,
        },
        Binding {
            id: c"cameras.recordStop".as_ptr().cast_mut(),
            cmd: WALK_STOP_RECORD,
        },
        Binding {
            id: c"cameras.saveFrame".as_ptr().cast_mut(),
            cmd: WALK_FRAME,
        },
        Binding {
            id: c"cameras.playPath".as_ptr().cast_mut(),
            cmd: WALK_PLAY,
        },
        Binding {
            id: c"cameras.stopPlayback".as_ptr().cast_mut(),
            cmd: WALK_STOP,
        },
        Binding {
            id: c"cameras.deleteKeyFrame".as_ptr().cast_mut(),
            cmd: WALK_KEY_DELETE,
        },
        Binding {
            id: c"cameras.walkPreview".as_ptr().cast_mut(),
            cmd: WALK_PREVIEW,
        },
        Binding {
            id: c"cameras.addKeyFrame".as_ptr().cast_mut(),
            cmd: WALK_KEY_ADD,
        },
        Binding {
            id: c"view3d.tilt".as_ptr().cast_mut(),
            cmd: NAV_TILT,
        },
        Binding {
            id: c"cad.export3dImage".as_ptr().cast_mut(),
            cmd: IMAGE_3D,
        },
        Binding {
            id: c"view3d.orbit".as_ptr().cast_mut(),
            cmd: NAV_ORBIT,
        },
        Binding {
            id: c"view3d.pan".as_ptr().cast_mut(),
            cmd: NAV_PAN,
        },
        Binding {
            id: c"view3d.dolly".as_ptr().cast_mut(),
            cmd: NAV_DOLLY,
        },
        Binding {
            id: c"view3d.mouseTilt".as_ptr().cast_mut(),
            cmd: NAV_TILT,
        },
        Binding {
            id: c"view3d.centerOnPoint".as_ptr().cast_mut(),
            cmd: NAV_CENTER,
        },
        Binding {
            id: c"view3d.focus".as_ptr().cast_mut(),
            cmd: NAV_FOCUS,
        },
        Binding {
            id: c"view3d.focusSelected".as_ptr().cast_mut(),
            cmd: NAV_SELECTION,
        },
        Binding {
            id: c"view3d.keyOrbit".as_ptr().cast_mut(),
            cmd: KEY_ORBIT,
        },
        Binding {
            id: c"view3d.keyPan".as_ptr().cast_mut(),
            cmd: KEY_PAN,
        },
        Binding {
            id: c"view3d.keyDolly".as_ptr().cast_mut(),
            cmd: KEY_DOLLY,
        },
        Binding {
            id: c"view3d.keyTilt".as_ptr().cast_mut(),
            cmd: KEY_TILT,
        },
        Binding {
            id: c"view3d.moveForward".as_ptr().cast_mut(),
            cmd: NAV_FORWARD,
        },
        Binding {
            id: c"view3d.moveBack".as_ptr().cast_mut(),
            cmd: NAV_BACK,
        },
        Binding {
            id: c"view3d.moveLeft".as_ptr().cast_mut(),
            cmd: NAV_LEFT,
        },
        Binding {
            id: c"view3d.moveRight".as_ptr().cast_mut(),
            cmd: NAV_RIGHT,
        },
        Binding {
            id: c"view3d.moveUp".as_ptr().cast_mut(),
            cmd: NAV_UP,
        },
        Binding {
            id: c"view3d.moveDown".as_ptr().cast_mut(),
            cmd: NAV_DOWN,
        },
        Binding {
            id: c"view3d.orbitIn".as_ptr().cast_mut(),
            cmd: NAV_IN,
        },
        Binding {
            id: c"view3d.orbitOut".as_ptr().cast_mut(),
            cmd: NAV_OUT,
        },
        Binding {
            id: c"view3d.orbitUp".as_ptr().cast_mut(),
            cmd: NAV_ORBIT_UP,
        },
        Binding {
            id: c"view3d.orbitDown".as_ptr().cast_mut(),
            cmd: NAV_ORBIT_DOWN,
        },
        Binding {
            id: c"view3d.orbitLeft".as_ptr().cast_mut(),
            cmd: NAV_ORBIT_LEFT,
        },
        Binding {
            id: c"view3d.orbitRight".as_ptr().cast_mut(),
            cmd: NAV_ORBIT_RIGHT,
        },
        Binding {
            id: c"view3d.tiltUp".as_ptr().cast_mut(),
            cmd: NAV_TILT_UP,
        },
        Binding {
            id: c"view3d.tiltDown".as_ptr().cast_mut(),
            cmd: NAV_TILT_DOWN,
        },
        Binding {
            id: c"view3d.turnLeft".as_ptr().cast_mut(),
            cmd: NAV_TURN_LEFT,
        },
        Binding {
            id: c"view3d.turnRight".as_ptr().cast_mut(),
            cmd: NAV_TURN_RIGHT,
        },
        Binding {
            id: c"view3d.spin".as_ptr().cast_mut(),
            cmd: NAV_SPIN,
        },
        Binding {
            id: c"view3d.shadows".as_ptr().cast_mut(),
            cmd: NAV_SHADOW,
        },
        Binding {
            id: c"view3d.hideFacingWalls".as_ptr().cast_mut(),
            cmd: NAV_HIDE,
        },
        Binding {
            id: c"tools.captureView".as_ptr().cast_mut(),
            cmd: NAV_CAPTURE,
        },
        Binding {
            id: c"view.axesFloating".as_ptr().cast_mut(),
            cmd: AXES_FLOAT,
        },
        Binding {
            id: c"view.axesFixed".as_ptr().cast_mut(),
            cmd: AXES_FIXED,
        },
        Binding {
            id: c"view.axesOrigin".as_ptr().cast_mut(),
            cmd: AXES_ORIGIN,
        },
        Binding {
            id: c"camera".as_ptr().cast_mut(),
            cmd: CAM_PLACE,
        },
        Binding {
            id: c"section".as_ptr().cast_mut(),
            cmd: CAM_SECTION,
        },
        Binding {
            id: c"section-back-clipped".as_ptr().cast_mut(),
            cmd: CAM_BACK_CLIP,
        },
        Binding {
            id: c"wall-elevation".as_ptr().cast_mut(),
            cmd: CAM_WALL,
        },
        Binding {
            id: c"camera.openView".as_ptr().cast_mut(),
            cmd: CAM_OPEN,
        },
        Binding {
            id: c"cameras.orthoOverview".as_ptr().cast_mut(),
            cmd: CAM_ORTHO,
        },
        Binding {
            id: c"cameras.orthoFloorOverview".as_ptr().cast_mut(),
            cmd: CAM_ORTHO_FLOOR,
        },
        Binding {
            id: c"cameras.elevationBack".as_ptr().cast_mut(),
            cmd: CAM_BACK,
        },
        Binding {
            id: c"cameras.elevationLeft".as_ptr().cast_mut(),
            cmd: CAM_LEFT,
        },
        Binding {
            id: c"cameras.elevationAll".as_ptr().cast_mut(),
            cmd: CAM_ALL,
        },
        Binding {
            id: c"view.editActive".as_ptr().cast_mut(),
            cmd: CAM_EDIT,
        },
        Binding {
            id: c"view.saveActive".as_ptr().cast_mut(),
            cmd: CAM_SAVE,
        },
        Binding {
            id: c"cameras.resetSavedAll".as_ptr().cast_mut(),
            cmd: CAM_RESET,
        },
        Binding {
            id: c"cameras.resetSavedPosition".as_ptr().cast_mut(),
            cmd: CAM_POSITION,
        },
        Binding {
            id: c"cameras.showBar".as_ptr().cast_mut(),
            cmd: CAM_BAR,
        },
        Binding {
            id: c"cameras.viewDefaults".as_ptr().cast_mut(),
            cmd: CAM_DEFAULTS,
        },
        Binding {
            id: c"cameras.orbitalFromCamera".as_ptr().cast_mut(),
            cmd: CAM_PATH,
        },
        Binding {
            id: c"annotate.autoInterior".as_ptr().cast_mut(),
            cmd: DIM_AUTO_INSIDE,
        },
        Binding {
            id: c"annotate.deleteAutoDims".as_ptr().cast_mut(),
            cmd: DIM_DELETE_AUTO,
        },
        Binding {
            id: c"annotate.deleteAllDims".as_ptr().cast_mut(),
            cmd: DIM_DELETE_SHOWN,
        },
        Binding {
            id: c"annotate.tempDims".as_ptr().cast_mut(),
            cmd: DIM_TEMP,
        },
        Binding {
            id: c"annotate.editExtensions".as_ptr().cast_mut(),
            cmd: DIM_EXTENSIONS,
        },
        Binding {
            id: c"annotate.addText".as_ptr().cast_mut(),
            cmd: DIM_TEXT,
        },
        Binding {
            id: c"annotate.markCenterline".as_ptr().cast_mut(),
            cmd: DIM_MARK,
        },
        Binding {
            id: c"annotate.autoRoomDims".as_ptr().cast_mut(),
            cmd: DIM_AUTO_ROOM,
        },
        Binding {
            id: c"dim-end-to-end".as_ptr().cast_mut(),
            cmd: DIM_END,
        },
        Binding {
            id: c"dim-point-to-point".as_ptr().cast_mut(),
            cmd: DIM_POINTS,
        },
        Binding {
            id: c"dim-interior".as_ptr().cast_mut(),
            cmd: DIM_INTERIOR,
        },
        Binding {
            id: c"dim-baseline".as_ptr().cast_mut(),
            cmd: DIM_BASELINE,
        },
        Binding {
            id: c"dim-running".as_ptr().cast_mut(),
            cmd: DIM_RUNNING,
        },
        Binding {
            id: c"dim-centerline".as_ptr().cast_mut(),
            cmd: DIM_CENTERLINE,
        },
        Binding {
            id: c"dim-angular".as_ptr().cast_mut(),
            cmd: DIM_ANGLE,
        },
        Binding {
            id: c"dim-tape".as_ptr().cast_mut(),
            cmd: DIM_TAPE,
        },
        Binding {
            id: c"annotate.noteTypes".as_ptr().cast_mut(),
            cmd: NOTE_TYPES,
        },
        Binding {
            id: c"edit.findReplace".as_ptr().cast_mut(),
            cmd: NOTE_FIND,
        },
        Binding {
            id: c"annotate.textMacros".as_ptr().cast_mut(),
            cmd: NOTE_MACROS,
        },
        Binding {
            id: c"rich-text".as_ptr().cast_mut(),
            cmd: NOTE_RICH,
        },
        Binding {
            id: c"leader-line".as_ptr().cast_mut(),
            cmd: NOTE_LEADER,
        },
        Binding {
            id: c"callout".as_ptr().cast_mut(),
            cmd: NOTE_CALLOUT,
        },
        Binding {
            id: c"marker".as_ptr().cast_mut(),
            cmd: NOTE_MARK,
        },
        Binding {
            id: c"cad-point-marker".as_ptr().cast_mut(),
            cmd: NOTE_POINT,
        },
        Binding {
            id: c"note".as_ptr().cast_mut(),
            cmd: NOTE_FLAG,
        },
        Binding {
            id: c"note-schedule".as_ptr().cast_mut(),
            cmd: NOTE_LIST,
        },
        Binding {
            id: c"label".as_ptr().cast_mut(),
            cmd: NOTE_LABEL,
        },
        Binding {
            id: c"north-arrow".as_ptr().cast_mut(),
            cmd: NOTE_NORTH,
        },
        Binding {
            id: c"revision-cloud".as_ptr().cast_mut(),
            cmd: NOTE_CLOUD,
        },
        Binding {
            id: c"annotate.editTextInPlace".as_ptr().cast_mut(),
            cmd: NOTE_INLINE,
        },
        Binding {
            id: c"cad.deleteTempPoints".as_ptr().cast_mut(),
            cmd: CAD_CLEAR_POINTS,
        },
        Binding {
            id: c"cad.inputPoint".as_ptr().cast_mut(),
            cmd: CAD_INPUT_POINT,
        },
        Binding {
            id: c"cad.inputLine".as_ptr().cast_mut(),
            cmd: CAD_INPUT_LINE,
        },
        Binding {
            id: c"cad.inputArc".as_ptr().cast_mut(),
            cmd: CAD_INPUT_ARC,
        },
        Binding {
            id: c"cad.arcMode.free".as_ptr().cast_mut(),
            cmd: CAD_ARC_FREE,
        },
        Binding {
            id: c"cad.arcMode.center".as_ptr().cast_mut(),
            cmd: CAD_ARC_CENTER,
        },
        Binding {
            id: c"cad.arcMode.startEndOn".as_ptr().cast_mut(),
            cmd: CAD_ARC_THIRD,
        },
        Binding {
            id: c"cad.arcMode.tangent".as_ptr().cast_mut(),
            cmd: CAD_ARC_TANGENT,
        },
        Binding {
            id: c"cad.arcMode.about".as_ptr().cast_mut(),
            cmd: CAD_ARC_ABOUT,
        },
        Binding {
            id: c"cad.blockManagement".as_ptr().cast_mut(),
            cmd: CAD_BLOCKS,
        },
        Binding {
            id: c"cad-line-arrow".as_ptr().cast_mut(),
            cmd: CAD_ARROW,
        },
        Binding {
            id: c"cad-polyline".as_ptr().cast_mut(),
            cmd: CAD_POLY,
        },
        Binding {
            id: c"cad-construction".as_ptr().cast_mut(),
            cmd: CAD_GUIDE,
        },
        Binding {
            id: c"cad-spline".as_ptr().cast_mut(),
            cmd: CAD_SPLINE,
        },
        Binding {
            id: c"cad-box".as_ptr().cast_mut(),
            cmd: CAD_BOX,
        },
        Binding {
            id: c"cad-oval".as_ptr().cast_mut(),
            cmd: CAD_OVAL,
        },
        Binding {
            id: c"cad-ellipse".as_ptr().cast_mut(),
            cmd: CAD_ELLIPSE,
        },
        Binding {
            id: c"cad-circle-center".as_ptr().cast_mut(),
            cmd: CAD_CIRCLE_RAD,
        },
        Binding {
            id: c"cad-point".as_ptr().cast_mut(),
            cmd: CAD_POINT,
        },
        Binding {
            id: c"edit-stretch-cad".as_ptr().cast_mut(),
            cmd: CAD_STRETCH,
        },
        Binding {
            id: c"edit-insert-cad-block".as_ptr().cast_mut(),
            cmd: CAD_INSERT_BLOCK,
        },
        Binding {
            id: c"edit-cad-pick".as_ptr().cast_mut(),
            cmd: CAD_PICK,
        },
        Binding {
            id: c"cad.makeBlock".as_ptr().cast_mut(),
            cmd: CAD_MAKE_BLOCK,
        },
        Binding {
            id: c"cad.explodeBlock".as_ptr().cast_mut(),
            cmd: CAD_EXPLODE,
        },
        Binding {
            id: c"cad.addBreak".as_ptr().cast_mut(),
            cmd: CAD_BREAK,
        },
        Binding {
            id: c"cad.join".as_ptr().cast_mut(),
            cmd: CAD_JOIN,
        },
        Binding {
            id: c"cad.fillet".as_ptr().cast_mut(),
            cmd: CAD_FILLET,
        },
        Binding {
            id: c"cad.chamfer".as_ptr().cast_mut(),
            cmd: CAD_CHAMFER,
        },
        Binding {
            id: c"cad.filletRadius".as_ptr().cast_mut(),
            cmd: CAD_SET_RADIUS,
        },
        Binding {
            id: c"cad.trim".as_ptr().cast_mut(),
            cmd: CAD_TRIM,
        },
        Binding {
            id: c"cad.extend".as_ptr().cast_mut(),
            cmd: CAD_EXTEND,
        },
        Binding {
            id: c"cad.changeLineArc".as_ptr().cast_mut(),
            cmd: CAD_LINE_ARC,
        },
        Binding {
            id: c"cad.closePolyline".as_ptr().cast_mut(),
            cmd: CAD_CLOSE,
        },
        Binding {
            id: c"cad.simplify".as_ptr().cast_mut(),
            cmd: CAD_SIMPLIFY,
        },
        Binding {
            id: c"cad.convertPolyline".as_ptr().cast_mut(),
            cmd: CAD_CONVERT,
        },
        Binding {
            id: c"cad.offset".as_ptr().cast_mut(),
            cmd: CAD_OFFSET,
        },
        Binding {
            id: c"cad.joinChains".as_ptr().cast_mut(),
            cmd: CAD_JOIN_CHAINS,
        },
        Binding {
            id: c"plants.chooser".as_ptr().cast_mut(),
            cmd: PLANT_CHOOSE,
        },
        Binding {
            id: c"plants.library".as_ptr().cast_mut(),
            cmd: PLANT_LIBRARY,
        },
        Binding {
            id: c"plants.createImage".as_ptr().cast_mut(),
            cmd: PLANT_IMAGE,
        },
        Binding {
            id: c"plants.growth".as_ptr().cast_mut(),
            cmd: PLANT_GROW,
        },
        Binding {
            id: c"plants.hardinessZones".as_ptr().cast_mut(),
            cmd: PLANT_ZONES,
        },
        Binding {
            id: c"site.showContours".as_ptr().cast_mut(),
            cmd: SITE_CONTOURS,
        },
        Binding {
            id: c"site.deleteTerrain".as_ptr().cast_mut(),
            cmd: SITE_DELETE,
        },
        Binding {
            id: c"site.propertyBearings".as_ptr().cast_mut(),
            cmd: SITE_BEARINGS,
        },
        Binding {
            id: c"site.importTerrainData".as_ptr().cast_mut(),
            cmd: SITE_IMPORT,
        },
        Binding {
            id: c"site-elev-spline".as_ptr().cast_mut(),
            cmd: SITE_SPLINE,
        },
        Binding {
            id: c"site-elev-region".as_ptr().cast_mut(),
            cmd: SITE_ELEVATION,
        },
        Binding {
            id: c"site-terrain-break".as_ptr().cast_mut(),
            cmd: SITE_BREAK,
        },
        Binding {
            id: c"site-flat".as_ptr().cast_mut(),
            cmd: SITE_FLAT,
        },
        Binding {
            id: c"site-raised".as_ptr().cast_mut(),
            cmd: SITE_RAISED,
        },
        Binding {
            id: c"site-lowered".as_ptr().cast_mut(),
            cmd: SITE_LOWERED,
        },
        Binding {
            id: c"site-hole".as_ptr().cast_mut(),
            cmd: SITE_HOLE,
        },
        Binding {
            id: c"site-property-line".as_ptr().cast_mut(),
            cmd: SITE_PROPERTY,
        },
        Binding {
            id: c"site-driveway-spline".as_ptr().cast_mut(),
            cmd: SITE_DRIVE_CURVE,
        },
        Binding {
            id: c"site-driveway-polyline".as_ptr().cast_mut(),
            cmd: SITE_DRIVE_LINE,
        },
        Binding {
            id: c"site-sidewalk-spline".as_ptr().cast_mut(),
            cmd: SITE_WALK_CURVE,
        },
        Binding {
            id: c"site-sidewalk-polyline".as_ptr().cast_mut(),
            cmd: SITE_WALK_LINE,
        },
        Binding {
            id: c"site-path".as_ptr().cast_mut(),
            cmd: SITE_PATH,
        },
        Binding {
            id: c"site-feature-round".as_ptr().cast_mut(),
            cmd: SITE_ROUND,
        },
        Binding {
            id: c"site-feature-kidney".as_ptr().cast_mut(),
            cmd: SITE_KIDNEY,
        },
        Binding {
            id: c"site-garden-bed".as_ptr().cast_mut(),
            cmd: SITE_BED,
        },
        Binding {
            id: c"site-garden-bed-round".as_ptr().cast_mut(),
            cmd: SITE_BED_ROUND,
        },
        Binding {
            id: c"site-garden-bed-kidney".as_ptr().cast_mut(),
            cmd: SITE_BED_KIDNEY,
        },
        Binding {
            id: c"site-grass".as_ptr().cast_mut(),
            cmd: SITE_GRASS,
        },
        Binding {
            id: c"site-grass-round".as_ptr().cast_mut(),
            cmd: SITE_GRASS_ROUND,
        },
        Binding {
            id: c"site-pond".as_ptr().cast_mut(),
            cmd: SITE_POND,
        },
        Binding {
            id: c"site-pond-round".as_ptr().cast_mut(),
            cmd: SITE_POND_ROUND,
        },
        Binding {
            id: c"site-pond-kidney".as_ptr().cast_mut(),
            cmd: SITE_POND_KIDNEY,
        },
        Binding {
            id: c"site-stepping".as_ptr().cast_mut(),
            cmd: SITE_STEP,
        },
        Binding {
            id: c"site-stepping-round".as_ptr().cast_mut(),
            cmd: SITE_STEP_ROUND,
        },
        Binding {
            id: c"site-fence".as_ptr().cast_mut(),
            cmd: SITE_FENCE,
        },
        Binding {
            id: c"site-terrain-wall".as_ptr().cast_mut(),
            cmd: SITE_WALL,
        },
        Binding {
            id: c"site-terrain-wall-spline".as_ptr().cast_mut(),
            cmd: SITE_WALL_CURVE,
        },
        Binding {
            id: c"site-retaining-wall".as_ptr().cast_mut(),
            cmd: SITE_RETAIN,
        },
        Binding {
            id: c"site-retaining-wall-curved".as_ptr().cast_mut(),
            cmd: SITE_RETAIN_CURVE,
        },
        Binding {
            id: c"site-terrain-curb".as_ptr().cast_mut(),
            cmd: SITE_CURB,
        },
        Binding {
            id: c"site-terrain-curb-spline".as_ptr().cast_mut(),
            cmd: SITE_CURB_CURVE,
        },
        Binding {
            id: c"site.placeRefPoint".as_ptr().cast_mut(),
            cmd: SITE_SET_REF,
        },
        Binding {
            id: c"site.removeRefPoint".as_ptr().cast_mut(),
            cmd: SITE_DEL_REF,
        },
        Binding {
            id: c"site.holesAroundBuildings".as_ptr().cast_mut(),
            cmd: SITE_CUT_HOUSE,
        },
        Binding {
            id: c"plumbing.draw.vent".as_ptr().cast_mut(),
            cmd: PIPE_VENT,
        },
        Binding {
            id: c"plumbing.draw.gas".as_ptr().cast_mut(),
            cmd: PIPE_GAS,
        },
        Binding {
            id: c"hvac.draw.return-duct".as_ptr().cast_mut(),
            cmd: DUCT_RETURN,
        },
        Binding {
            id: c"hvac.draw.flex-duct".as_ptr().cast_mut(),
            cmd: DUCT_FLEX,
        },
        Binding {
            id: c"plumbing.connect".as_ptr().cast_mut(),
            cmd: PIPE_CONNECT,
        },
        Binding {
            id: c"hvac.connect".as_ptr().cast_mut(),
            cmd: DUCT_CONNECT,
        },
        Binding {
            id: c"plumbing.removeAuto".as_ptr().cast_mut(),
            cmd: MEP_REMOVE,
        },
        Binding {
            id: c"plumbing.defaults".as_ptr().cast_mut(),
            cmd: MEP_DEFAULTS,
        },
        Binding {
            id: c"plumbing.schedule".as_ptr().cast_mut(),
            cmd: PIPE_SCHEDULE,
        },
        Binding {
            id: c"hvac.schedule".as_ptr().cast_mut(),
            cmd: DUCT_SCHEDULE,
        },
        Binding {
            id: c"plumbing.show3d".as_ptr().cast_mut(),
            cmd: PIPE_SHOW,
        },
        Binding {
            id: c"hvac.show3d".as_ptr().cast_mut(),
            cmd: DUCT_SHOW,
        },
        Binding {
            id: c"mep.xray".as_ptr().cast_mut(),
            cmd: MEP_XRAY,
        },
        Binding {
            id: c"electrical.interiorLights".as_ptr().cast_mut(),
            cmd: EL_MASTER,
        },
        Binding {
            id: c"electrical.autoOutlets".as_ptr().cast_mut(),
            cmd: EL_AUTO_OUTLET,
        },
        Binding {
            id: c"electrical.autoOutletsFloor".as_ptr().cast_mut(),
            cmd: EL_FLOOR_OUTLETS,
        },
        Binding {
            id: c"electrical.autoLights".as_ptr().cast_mut(),
            cmd: EL_AUTO_LIGHT,
        },
        Binding {
            id: c"electrical.lightsOn".as_ptr().cast_mut(),
            cmd: EL_ON,
        },
        Binding {
            id: c"electrical.lightsOff".as_ptr().cast_mut(),
            cmd: EL_OFF,
        },
        Binding {
            id: c"electrical.deleteWiring".as_ptr().cast_mut(),
            cmd: EL_DELETE,
        },
        Binding {
            id: c"electrical.schedule".as_ptr().cast_mut(),
            cmd: EL_SCHEDULE,
        },
        Binding {
            id: c"electrical.adjustLights".as_ptr().cast_mut(),
            cmd: EL_ADJUST,
        },
        Binding {
            id: c"outlet".as_ptr().cast_mut(),
            cmd: EL_OUTLET,
        },
        Binding {
            id: c"outlet-gfci".as_ptr().cast_mut(),
            cmd: EL_GFCI,
        },
        Binding {
            id: c"outlet-220".as_ptr().cast_mut(),
            cmd: EL_220,
        },
        Binding {
            id: c"switch".as_ptr().cast_mut(),
            cmd: EL_SWITCH,
        },
        Binding {
            id: c"light".as_ptr().cast_mut(),
            cmd: EL_LIGHT,
        },
        Binding {
            id: c"add-light".as_ptr().cast_mut(),
            cmd: EL_ADD_LIGHT,
        },
        Binding {
            id: c"electrical.toGfci".as_ptr().cast_mut(),
            cmd: EL_TO_GFCI,
        },
        Binding {
            id: c"electrical.to110".as_ptr().cast_mut(),
            cmd: EL_TO_110,
        },
        Binding {
            id: c"electrical.adjustBrightness".as_ptr().cast_mut(),
            cmd: EL_BRIGHTNESS,
        },
        Binding {
            id: c"electrical.lightSetFromSelection".as_ptr().cast_mut(),
            cmd: EL_LIGHT_SET,
        },
        Binding {
            id: c"electrical.setDefault".as_ptr().cast_mut(),
            cmd: EL_SET_DEFAULT,
        },
        Binding {
            id: c"electrical.resetCurvature".as_ptr().cast_mut(),
            cmd: EL_RESET_BOW,
        },
        Binding {
            id: c"moldings.autoCornerBoards".as_ptr().cast_mut(),
            cmd: TRIM_BOARDS,
        },
        Binding {
            id: c"moldings.autoQuoins".as_ptr().cast_mut(),
            cmd: TRIM_QUOINS,
        },
        Binding {
            id: c"moldings.defaults".as_ptr().cast_mut(),
            cmd: MOLD_DEFAULTS,
        },
        Binding {
            id: c"moldings.editSelected".as_ptr().cast_mut(),
            cmd: MOLD_ROOMS,
        },
        Binding {
            id: c"moldings.resetSelected".as_ptr().cast_mut(),
            cmd: MOLD_RESET,
        },
        Binding {
            id: c"moldings.report".as_ptr().cast_mut(),
            cmd: MOLD_REPORT,
        },
        Binding {
            id: c"moldings.line".as_ptr().cast_mut(),
            cmd: MOLD_LINE,
        },
        Binding {
            id: c"moldings.polyline".as_ptr().cast_mut(),
            cmd: MOLD_PATH,
        },
        Binding {
            id: c"moldings.cornerBoards".as_ptr().cast_mut(),
            cmd: TRIM_BOARD,
        },
        Binding {
            id: c"moldings.quoins".as_ptr().cast_mut(),
            cmd: TRIM_QUOIN,
        },
        Binding {
            id: c"moldings.replace".as_ptr().cast_mut(),
            cmd: MOLD_REPLACE,
        },
        Binding {
            id: c"moldings.makeRoomPolyline".as_ptr().cast_mut(),
            cmd: MOLD_ROOM_PATH,
        },
        Binding {
            id: c"fixtures.library.appliances".as_ptr().cast_mut(),
            cmd: FX_APPLIANCES,
        },
        Binding {
            id: c"fixtures.library.plumbing-fixtures".as_ptr().cast_mut(),
            cmd: FX_PLUMBING,
        },
        Binding {
            id: c"fixtures.library.fireplaces".as_ptr().cast_mut(),
            cmd: FX_FIREPLACES,
        },
        Binding {
            id: c"cabinets.defaults".as_ptr().cast_mut(),
            cmd: CAB_DEFAULTS,
        },
        Binding {
            id: c"cabinets.schedule".as_ptr().cast_mut(),
            cmd: CAB_SCHEDULE,
        },
        Binding {
            id: c"cabinets.library".as_ptr().cast_mut(),
            cmd: CAB_LIBRARY,
        },
        Binding {
            id: c"custom-countertop".as_ptr().cast_mut(),
            cmd: COUNTER_DRAW,
        },
        Binding {
            id: c"counter-hole".as_ptr().cast_mut(),
            cmd: COUNTER_HOLE,
        },
        Binding {
            id: c"custom-backsplash".as_ptr().cast_mut(),
            cmd: SPLASH_DRAW,
        },
        Binding {
            id: c"cabinet-base".as_ptr().cast_mut(),
            cmd: CAB_BASE,
        },
        Binding {
            id: c"cabinet-wall".as_ptr().cast_mut(),
            cmd: CAB_WALL,
        },
        Binding {
            id: c"cabinet-tall".as_ptr().cast_mut(),
            cmd: CAB_TALL,
        },
        Binding {
            id: c"cabinet-island".as_ptr().cast_mut(),
            cmd: CAB_ISLAND,
        },
        Binding {
            id: c"cabinet-vanity".as_ptr().cast_mut(),
            cmd: CAB_VANITY,
        },
        Binding {
            id: c"cabinet-filler".as_ptr().cast_mut(),
            cmd: CAB_FILLER,
        },
        Binding {
            id: c"wall-filler".as_ptr().cast_mut(),
            cmd: CAB_WALL_FILLER,
        },
        Binding {
            id: c"tall-filler".as_ptr().cast_mut(),
            cmd: CAB_TALL_FILLER,
        },
        Binding {
            id: c"shelf".as_ptr().cast_mut(),
            cmd: CAB_SHELF,
        },
        Binding {
            id: c"partition".as_ptr().cast_mut(),
            cmd: CAB_PARTITION,
        },
        Binding {
            id: c"cabinets.generateCountertop".as_ptr().cast_mut(),
            cmd: CAB_GENERATE,
        },
        Binding {
            id: c"cabinets.openDoors".as_ptr().cast_mut(),
            cmd: CAB_OPEN_DOORS,
        },
        Binding {
            id: c"cabinets.closeDoors".as_ptr().cast_mut(),
            cmd: CAB_CLOSE_DOORS,
        },
        Binding {
            id: c"cabinets.openDrawers".as_ptr().cast_mut(),
            cmd: CAB_OPEN_DRAWERS,
        },
        Binding {
            id: c"cabinets.closeDrawers".as_ptr().cast_mut(),
            cmd: CAB_CLOSE_DRAWERS,
        },
        Binding {
            id: c"cabinets.setAsDefault".as_ptr().cast_mut(),
            cmd: CAB_SET_DEFAULT,
        },
        Binding {
            id: c"materials.planMaterials".as_ptr().cast_mut(),
            cmd: MAT_PLAN,
        },
        Binding {
            id: c"materials.new".as_ptr().cast_mut(),
            cmd: MAT_NEW,
        },
        Binding {
            id: c"materials.edit".as_ptr().cast_mut(),
            cmd: MAT_EDIT,
        },
        Binding {
            id: c"materials.import".as_ptr().cast_mut(),
            cmd: MAT_IMPORT,
        },
        Binding {
            id: c"materials.scope.component".as_ptr().cast_mut(),
            cmd: MAT_COMPONENT,
        },
        Binding {
            id: c"materials.scope.object".as_ptr().cast_mut(),
            cmd: MAT_OBJECT,
        },
        Binding {
            id: c"materials.scope.room".as_ptr().cast_mut(),
            cmd: MAT_ROOM,
        },
        Binding {
            id: c"materials.scope.floor".as_ptr().cast_mut(),
            cmd: MAT_FLOOR,
        },
        Binding {
            id: c"materials.scope.plan".as_ptr().cast_mut(),
            cmd: MAT_WHOLE,
        },
        Binding {
            id: c"materials.match".as_ptr().cast_mut(),
            cmd: MAT_MATCH,
        },
        Binding {
            id: c"materials.blend".as_ptr().cast_mut(),
            cmd: MAT_BLEND,
        },
        Binding {
            id: c"materials.createPlanLibrary".as_ptr().cast_mut(),
            cmd: MAT_LIBRARY,
        },
        Binding {
            id: c"materials.replace".as_ptr().cast_mut(),
            cmd: MAT_REPLACE,
        },
        Binding {
            id: c"materials.purgeTextures".as_ptr().cast_mut(),
            cmd: MAT_PURGE,
        },
        Binding {
            id: c"paint-eyedropper".as_ptr().cast_mut(),
            cmd: PAINT_PICK,
        },
        Binding {
            id: c"paint-adjust".as_ptr().cast_mut(),
            cmd: PAINT_EDIT,
        },
        Binding {
            id: c"framing.show3d".as_ptr().cast_mut(),
            cmd: SHOW_FRAME,
        },
        Binding {
            id: c"framing.buildAll".as_ptr().cast_mut(),
            cmd: FRAME_ALL,
        },
        Binding {
            id: c"framing.plan".as_ptr().cast_mut(),
            cmd: FRAME_PLAN,
        },
        Binding {
            id: c"framing.overview2".as_ptr().cast_mut(),
            cmd: FRAME_ORTHO,
        },
        Binding {
            id: c"framing-joist".as_ptr().cast_mut(),
            cmd: FRAME_JOIST,
        },
        Binding {
            id: c"framing-rafter".as_ptr().cast_mut(),
            cmd: FRAME_RAFTER,
        },
        Binding {
            id: c"framing-roof-beam".as_ptr().cast_mut(),
            cmd: FRAME_BEAM,
        },
        Binding {
            id: c"framing-blocking".as_ptr().cast_mut(),
            cmd: FRAME_BLOCK,
        },
        Binding {
            id: c"framing-general".as_ptr().cast_mut(),
            cmd: FRAME_GENERAL,
        },
        Binding {
            id: c"framing-bearing-line".as_ptr().cast_mut(),
            cmd: FRAME_BEARING,
        },
        Binding {
            id: c"framing-joist-direction".as_ptr().cast_mut(),
            cmd: FRAME_DIRECTION,
        },
        Binding {
            id: c"framing-roof-truss".as_ptr().cast_mut(),
            cmd: FRAME_TRUSS,
        },
        Binding {
            id: c"framing-floor-truss".as_ptr().cast_mut(),
            cmd: FRAME_FLOOR_TRUSS,
        },
        Binding {
            id: c"framing-girder-truss".as_ptr().cast_mut(),
            cmd: FRAME_GIRDER,
        },
        Binding {
            id: c"framing-ref-marker".as_ptr().cast_mut(),
            cmd: FRAME_REF,
        },
        Binding {
            id: c"framing.buildSelected".as_ptr().cast_mut(),
            cmd: FRAME_SELECTED,
        },
        Binding {
            id: c"framing.buildParent".as_ptr().cast_mut(),
            cmd: FRAME_PARENT,
        },
        Binding {
            id: c"deck-railing".as_ptr().cast_mut(),
            cmd: DECK_RAIL,
        },
        Binding {
            id: c"porch".as_ptr().cast_mut(),
            cmd: DRAW_PORCH,
        },
        Binding {
            id: c"site-patio".as_ptr().cast_mut(),
            cmd: SITE_POLYGON,
        },
        Binding {
            id: c"railing".as_ptr().cast_mut(),
            cmd: DRAW_RAILING,
        },
        Binding {
            id: c"stairs.autoStairwell".as_ptr().cast_mut(),
            cmd: MAKE_WELL,
        },
        Binding {
            id: c"stairs.addBreakline".as_ptr().cast_mut(),
            cmd: ADD_STAIR_BREAK,
        },
        Binding {
            id: c"stairs.removeBreakline".as_ptr().cast_mut(),
            cmd: REMOVE_STAIR_BREAK,
        },
        Binding {
            id: c"column".as_ptr().cast_mut(),
            cmd: STRUCT_COLUMN,
        },
        Binding {
            id: c"soffit".as_ptr().cast_mut(),
            cmd: STRUCT_SOFFIT,
        },
        Binding {
            id: c"roofs.rebuild".as_ptr().cast_mut(),
            cmd: REBUILD_ROOF,
        },
        Binding {
            id: c"roofs.autoRebuild".as_ptr().cast_mut(),
            cmd: AUTO_ROOF,
        },
        Binding {
            id: c"roofs.editAll".as_ptr().cast_mut(),
            cmd: EDIT_ROOFS,
        },
        Binding {
            id: c"roofs.deleteAuto".as_ptr().cast_mut(),
            cmd: DELETE_ROOF,
        },
        Binding {
            id: c"roof-plane".as_ptr().cast_mut(),
            cmd: ROOF_PLANE,
        },
        Binding {
            id: c"roof.gableLine".as_ptr().cast_mut(),
            cmd: GABLE_LINE,
        },
        Binding {
            id: c"edit-roof-join".as_ptr().cast_mut(),
            cmd: ROOF_JOIN_TOOL,
        },
        Binding {
            id: c"skylight".as_ptr().cast_mut(),
            cmd: SKY_LIGHT,
        },
        Binding {
            id: c"roof.hole".as_ptr().cast_mut(),
            cmd: ROOF_HOLE,
        },
        Binding {
            id: c"dormer".as_ptr().cast_mut(),
            cmd: DORMER,
        },
        Binding {
            id: c"roof.floatingDormer".as_ptr().cast_mut(),
            cmd: FLOAT_DORMER,
        },
        Binding {
            id: c"roofs.gableOverOpening".as_ptr().cast_mut(),
            cmd: GABLE_WINDOW,
        },
        Binding {
            id: c"roofs.deleteGableOverOpening".as_ptr().cast_mut(),
            cmd: REMOVE_GABLE,
        },
        Binding {
            id: c"roofs.join".as_ptr().cast_mut(),
            cmd: JOIN_ROOFS,
        },
        Binding {
            id: c"roofs.gableWalls".as_ptr().cast_mut(),
            cmd: GABLE_WALLS,
        },
        Binding {
            id: c"roofs.hipWalls".as_ptr().cast_mut(),
            cmd: HIP_WALLS,
        },
        Binding {
            id: c"defaults.foundation".as_ptr().cast_mut(),
            cmd: FOUNDATION_DEFAULTS,
        },
        Binding {
            id: c"foundation.build".as_ptr().cast_mut(),
            cmd: BASEMENT,
        },
        Binding {
            id: c"foundation.auto".as_ptr().cast_mut(),
            cmd: FOUNDATION_AUTO,
        },
        Binding {
            id: c"foundation.select".as_ptr().cast_mut(),
            cmd: FOUNDATION_SELECT,
        },
        Binding {
            id: c"foundation.delete".as_ptr().cast_mut(),
            cmd: FOUNDATION_REMOVE,
        },
        Binding {
            id: c"slab".as_ptr().cast_mut(),
            cmd: SLAB_DRAW,
        },
        Binding {
            id: c"slab-with-footing".as_ptr().cast_mut(),
            cmd: SLAB_EDGE,
        },
        Binding {
            id: c"slab-hole".as_ptr().cast_mut(),
            cmd: SLAB_CUT,
        },
        Binding {
            id: c"pier-round".as_ptr().cast_mut(),
            cmd: ROUND_PIER,
        },
        Binding {
            id: c"pad-square".as_ptr().cast_mut(),
            cmd: SQUARE_PAD,
        },
        Binding {
            id: c"levels.roomTypes".as_ptr().cast_mut(),
            cmd: ROOM_DEFINITIONS,
        },
        Binding {
            id: c"rooms.autoName".as_ptr().cast_mut(),
            cmd: AUTO_ROOM_NAMES,
        },
        Binding {
            id: c"ceilings.menu".as_ptr().cast_mut(),
            cmd: CEILING_MENU,
        },
        Binding {
            id: c"ceilings.flat".as_ptr().cast_mut(),
            cmd: FLAT_CEILING,
        },
        Binding {
            id: c"ceilings.vaulted".as_ptr().cast_mut(),
            cmd: VAULT_CEILING,
        },
        Binding {
            id: c"ceilings.cathedral".as_ptr().cast_mut(),
            cmd: CATHEDRAL,
        },
        Binding {
            id: c"ceilings.tray".as_ptr().cast_mut(),
            cmd: TRAY_CEILING,
        },
        Binding {
            id: c"ceilings.coffered".as_ptr().cast_mut(),
            cmd: COFFER_CEILING,
        },
        Binding {
            id: c"ceilings.none".as_ptr().cast_mut(),
            cmd: NO_CEILING,
        },
        Binding {
            id: c"roof.ceilingPlane".as_ptr().cast_mut(),
            cmd: CEILING_PLANE,
        },
        Binding {
            id: c"roof.deleteCeilingPlanes".as_ptr().cast_mut(),
            cmd: DELETE_CEILINGS,
        },
        Binding {
            id: c"dwl.makeMulled".as_ptr().cast_mut(),
            cmd: MAKE_UNIT,
        },
        Binding {
            id: c"dwl.explodeMulled".as_ptr().cast_mut(),
            cmd: EXPLODE_UNIT,
        },
        Binding {
            id: c"dwl.showOpen2d".as_ptr().cast_mut(),
            cmd: OPEN_2D,
        },
        Binding {
            id: c"dwl.showClosed2d".as_ptr().cast_mut(),
            cmd: CLOSE_2D,
        },
        Binding {
            id: c"dwl.showOpen3d".as_ptr().cast_mut(),
            cmd: OPEN_3D,
        },
        Binding {
            id: c"dwl.showClosed3d".as_ptr().cast_mut(),
            cmd: CLOSE_3D,
        },
        Binding {
            id: c"sliding-door".as_ptr().cast_mut(),
            cmd: SLIDING_DOOR,
        },
        Binding {
            id: c"garage-door".as_ptr().cast_mut(),
            cmd: GARAGE_DOOR,
        },
        Binding {
            id: c"bay-window".as_ptr().cast_mut(),
            cmd: BAY_WINDOW,
        },
        Binding {
            id: c"bow-window".as_ptr().cast_mut(),
            cmd: BOW_WINDOW,
        },
        Binding {
            id: c"walls.polygonRoom".as_ptr().cast_mut(),
            cmd: POLYGON_ROOM,
        },
        Binding {
            id: c"walls.fixConnections".as_ptr().cast_mut(),
            cmd: FIX_WALLS,
        },
        Binding {
            id: c"wallTypes.edit".as_ptr().cast_mut(),
            cmd: WALL_TYPES_EDIT,
        },
        Binding {
            id: c"wall-hatching".as_ptr().cast_mut(),
            cmd: WALL_HATCH,
        },
        Binding {
            id: c"wall-material-region".as_ptr().cast_mut(),
            cmd: WALL_REGION,
        },
        Binding {
            id: c"slab-footing".as_ptr().cast_mut(),
            cmd: SLAB_FOOTING,
        },
        Binding {
            id: c"pony-wall".as_ptr().cast_mut(),
            cmd: PONY_WALL,
        },
        Binding {
            id: c"glass-wall".as_ptr().cast_mut(),
            cmd: GLASS_WALL,
        },
        Binding {
            id: c"glass-pony-wall".as_ptr().cast_mut(),
            cmd: GLASS_PONY,
        },
        Binding {
            id: c"curved-wall".as_ptr().cast_mut(),
            cmd: CURVE_EXT,
        },
        Binding {
            id: c"curved-interior-wall".as_ptr().cast_mut(),
            cmd: CURVE_INT,
        },
        Binding {
            id: c"curved-foundation-wall".as_ptr().cast_mut(),
            cmd: CURVE_FOUND,
        },
        Binding {
            id: c"curved-half-wall".as_ptr().cast_mut(),
            cmd: CURVE_HALF,
        },
        Binding {
            id: c"curved-pony-wall".as_ptr().cast_mut(),
            cmd: CURVE_PONY,
        },
        Binding {
            id: c"polygon-room".as_ptr().cast_mut(),
            cmd: POLYGON_ROOM,
        },
        Binding {
            id: c"edit.pasteHold".as_ptr().cast_mut(),
            cmd: PASTE_HOLD,
        },
        Binding {
            id: c"edit.copyPasteInPlace".as_ptr().cast_mut(),
            cmd: COPY_IN_PLACE,
        },
        Binding {
            id: c"edit.duplicate".as_ptr().cast_mut(),
            cmd: DUPLICATE_ITEM,
        },
        Binding {
            id: c"edit.copyPaste".as_ptr().cast_mut(),
            cmd: COPY_POSITION,
        },
        Binding {
            id: c"edit.pasteHoldPosition".as_ptr().cast_mut(),
            cmd: PASTE_HOLD,
        },
        Binding {
            id: c"edit.selectNext".as_ptr().cast_mut(),
            cmd: NEXT_HIT,
        },
        Binding {
            id: c"edit.transform".as_ptr().cast_mut(),
            cmd: TRANSFORM,
        },
        Binding {
            id: c"edit.multipleCopy".as_ptr().cast_mut(),
            cmd: MULTIPLE_COPY,
        },
        Binding {
            id: c"edit.parallel".as_ptr().cast_mut(),
            cmd: PARALLEL_ITEM,
        },
        Binding {
            id: c"edit.p2pMove".as_ptr().cast_mut(),
            cmd: POINT_MOVE,
        },
        Binding {
            id: c"edit.center".as_ptr().cast_mut(),
            cmd: CENTER_ITEM,
        },
        Binding {
            id: c"edit.reflect".as_ptr().cast_mut(),
            cmd: REFLECT_ITEM,
        },
        Binding {
            id: c"edit.addBreak".as_ptr().cast_mut(),
            cmd: ADD_BREAK,
        },
        Binding {
            id: c"edit.layerProps".as_ptr().cast_mut(),
            cmd: ENTITY_LAYER,
        },
        Binding {
            id: c"edit.align".as_ptr().cast_mut(),
            cmd: ALIGN_ITEMS,
        },
        Binding {
            id: c"layer-painter".as_ptr().cast_mut(),
            cmd: LAYER_PAINT,
        },
        Binding {
            id: c"layer-eyedropper".as_ptr().cast_mut(),
            cmd: LAYER_PICK,
        },
        Binding {
            id: c"edit-p2p-move".as_ptr().cast_mut(),
            cmd: POINT_MOVE,
        },
        Binding {
            id: c"edit-center".as_ptr().cast_mut(),
            cmd: CENTER_ITEM,
        },
        Binding {
            id: c"edit-break".as_ptr().cast_mut(),
            cmd: ADD_BREAK,
        },
        Binding {
            id: c"edit-parallel".as_ptr().cast_mut(),
            cmd: PARALLEL_ITEM,
        },
        Binding {
            id: c"edit-reflect".as_ptr().cast_mut(),
            cmd: REFLECT_ITEM,
        },
        Binding {
            id: c"paste-mode".as_ptr().cast_mut(),
            cmd: POSITION_PASTE,
        },
        Binding {
            id: c"window-zoom".as_ptr().cast_mut(),
            cmd: ZOOM_REGION,
        },
        Binding {
            id: c"window-pan".as_ptr().cast_mut(),
            cmd: PAN_TOOL,
        },
        Binding {
            id: c"window.zoomIn".as_ptr().cast_mut(),
            cmd: ZOOM_IN,
        },
        Binding {
            id: c"window.zoomOut".as_ptr().cast_mut(),
            cmd: ZOOM_OUT,
        },
        Binding {
            id: c"window.undoZoom".as_ptr().cast_mut(),
            cmd: ZOOM_BACK,
        },
        Binding {
            id: c"window.fillBuilding".as_ptr().cast_mut(),
            cmd: FIT_BUILDING,
        },
        Binding {
            id: c"window.fillWindow".as_ptr().cast_mut(),
            cmd: FIT,
        },
        Binding {
            id: c"window.fillSelected".as_ptr().cast_mut(),
            cmd: ZOOM_SELECTION,
        },
        Binding {
            id: c"tools.objectSnaps".as_ptr().cast_mut(),
            cmd: OBJECT_SNAPS,
        },
        Binding {
            id: c"tools.angleSnaps".as_ptr().cast_mut(),
            cmd: ANGLE_SNAPS,
        },
        Binding {
            id: c"tools.gridSnaps".as_ptr().cast_mut(),
            cmd: GRID_SNAPS,
        },
        Binding {
            id: c"tools.toolSearch".as_ptr().cast_mut(),
            cmd: TOOL_SEARCH,
        },
        Binding {
            id: c"help.launch".as_ptr().cast_mut(),
            cmd: HELP_KEYS,
        },
        Binding {
            id: c"view.refresh".as_ptr().cast_mut(),
            cmd: REBUILD,
        },
        Binding {
            id: c"view.rebuild3d".as_ptr().cast_mut(),
            cmd: REBUILD,
        },
        Binding {
            id: c"view.statusBar".as_ptr().cast_mut(),
            cmd: TOGGLE_STATUS,
        },
        Binding {
            id: c"view.toolbars".as_ptr().cast_mut(),
            cmd: TOGGLE_TOOLBARS,
        },
        Binding {
            id: c"file.info".as_ptr().cast_mut(),
            cmd: FILE_DETAILS,
        },
        Binding {
            id: c"@PLAN_INFO".as_ptr().cast_mut(),
            cmd: PLAN_INFO,
        },
        Binding {
            id: c"file.clearRecent".as_ptr().cast_mut(),
            cmd: CLEAR_RECENT,
        },
        Binding {
            id: c"defaults.generalWall".as_ptr().cast_mut(),
            cmd: WALL_DEFAULTS,
        },
        Binding {
            id: c"edit.openObject".as_ptr().cast_mut(),
            cmd: SPEC,
        },
        Binding {
            id: c"file.new".as_ptr().cast_mut(),
            cmd: NEW_PLAN,
        },
        Binding {
            id: c"file.open".as_ptr().cast_mut(),
            cmd: OPEN_PLAN,
        },
        Binding {
            id: c"file.save".as_ptr().cast_mut(),
            cmd: SAVE_PLAN,
        },
        Binding {
            id: c"file.saveAs".as_ptr().cast_mut(),
            cmd: SAVE_AS,
        },
        Binding {
            id: c"edit.undo".as_ptr().cast_mut(),
            cmd: UNDO,
        },
        Binding {
            id: c"edit.redo".as_ptr().cast_mut(),
            cmd: REDO,
        },
        Binding {
            id: c"edit.cut".as_ptr().cast_mut(),
            cmd: CUT,
        },
        Binding {
            id: c"edit.copy".as_ptr().cast_mut(),
            cmd: COPY_ITEM,
        },
        Binding {
            id: c"edit.paste".as_ptr().cast_mut(),
            cmd: PASTE,
        },
        Binding {
            id: c"edit.delete".as_ptr().cast_mut(),
            cmd: DELETE_ITEM,
        },
        Binding {
            id: c"edit.selectAll".as_ptr().cast_mut(),
            cmd: SELECT_ALL,
        },
        Binding {
            id: c"edit.prefs".as_ptr().cast_mut(),
            cmd: PREFERENCES,
        },
        Binding {
            id: c"edit.defaults".as_ptr().cast_mut(),
            cmd: DEFAULTS,
        },
        Binding {
            id: c"view.plan".as_ptr().cast_mut(),
            cmd: PLAN_VIEW,
        },
        Binding {
            id: c"view.split".as_ptr().cast_mut(),
            cmd: SPLIT_VIEW,
        },
        Binding {
            id: c"view.3d".as_ptr().cast_mut(),
            cmd: ORBIT_VIEW,
        },
        Binding {
            id: c"view.walk".as_ptr().cast_mut(),
            cmd: WALK_VIEW,
        },
        Binding {
            id: c"view.fit".as_ptr().cast_mut(),
            cmd: FIT,
        },
        Binding {
            id: c"view.grid".as_ptr().cast_mut(),
            cmd: GRID,
        },
        Binding {
            id: c"view.levelsAbove".as_ptr().cast_mut(),
            cmd: SHOW_ABOVE,
        },
        Binding {
            id: c"view.frame3d".as_ptr().cast_mut(),
            cmd: FIT_MODEL,
        },
        Binding {
            id: c"help.keys".as_ptr().cast_mut(),
            cmd: KEY_EDITOR,
        },
        Binding {
            id: c"help.about".as_ptr().cast_mut(),
            cmd: ABOUT,
        },
        Binding {
            id: c"openings.flipHinge".as_ptr().cast_mut(),
            cmd: HINGE,
        },
        Binding {
            id: c"openings.flipSwing".as_ptr().cast_mut(),
            cmd: SWING,
        },
        Binding {
            id: c"levels.addAbove".as_ptr().cast_mut(),
            cmd: NEW_FLOOR,
        },
        Binding {
            id: c"levels.addBelow".as_ptr().cast_mut(),
            cmd: INSERT_LEVEL,
        },
        Binding {
            id: c"levels.delete".as_ptr().cast_mut(),
            cmd: REMOVE_LEVEL,
        },
        Binding {
            id: c"levels.exchangeAbove".as_ptr().cast_mut(),
            cmd: SWAP_UP,
        },
        Binding {
            id: c"levels.exchangeBelow".as_ptr().cast_mut(),
            cmd: SWAP_DOWN,
        },
        Binding {
            id: c"levels.settings".as_ptr().cast_mut(),
            cmd: FLOOR_SPEC,
        },
        Binding {
            id: c"build.rebuild".as_ptr().cast_mut(),
            cmd: REBUILD,
        },
        Binding {
            id: c"levels.reference".as_ptr().cast_mut(),
            cmd: SHOW_GHOST,
        },
        Binding {
            id: c"levels.change".as_ptr().cast_mut(),
            cmd: GO_TO_LEVEL,
        },
        Binding {
            id: c"levels.up".as_ptr().cast_mut(),
            cmd: UP_FLOOR,
        },
        Binding {
            id: c"levels.down".as_ptr().cast_mut(),
            cmd: DOWN_FLOOR,
        },
        Binding {
            id: c"view.actionHistory".as_ptr().cast_mut(),
            cmd: DOCK_FIRST + P_HISTORY,
        },
        Binding {
            id: c"view.crosshairs".as_ptr().cast_mut(),
            cmd: CROSSHAIRS,
        },
        Binding {
            id: c"view.color".as_ptr().cast_mut(),
            cmd: COLOR_MODE,
        },
        Binding {
            id: c"annotate.autoExterior".as_ptr().cast_mut(),
            cmd: AUTO_DIM,
        },
        Binding {
            id: c"annotate.dimDefaults".as_ptr().cast_mut(),
            cmd: DIM_DEFAULTS,
        },
        Binding {
            id: c"cad.import".as_ptr().cast_mut(),
            cmd: DXF_OPEN,
        },
        Binding {
            id: c"cad.exportDxf".as_ptr().cast_mut(),
            cmd: DXF_FILE,
        },
        Binding {
            id: c"cad.exportDxfAll".as_ptr().cast_mut(),
            cmd: DXF_ALL_FILE,
        },
        Binding {
            id: c"cad.export3d".as_ptr().cast_mut(),
            cmd: MODEL_EXPORT,
        },
        Binding {
            id: c"@DXF3D_FILE".as_ptr().cast_mut(),
            cmd: DXF3D_FILE,
        },
        Binding {
            id: c"cad.exportPlanImage".as_ptr().cast_mut(),
            cmd: IMAGE_PLAN,
        },
        Binding {
            id: c"cad.toWalls".as_ptr().cast_mut(),
            cmd: CAD_WALLS,
        },
        Binding {
            id: c"view.toolPalette".as_ptr().cast_mut(),
            cmd: TOOLS_PANEL,
        },
        Binding {
            id: c"cameras.save".as_ptr().cast_mut(),
            cmd: SAVE_CAMERA,
        },
        Binding {
            id: c"cameras.perspectiveOverview".as_ptr().cast_mut(),
            cmd: ORBIT_VIEW,
        },
        Binding {
            id: c"cameras.floorOverview".as_ptr().cast_mut(),
            cmd: FLOOR_VIEW,
        },
        Binding {
            id: c"cameras.isometric".as_ptr().cast_mut(),
            cmd: ISO_VIEW,
        },
        Binding {
            id: c"cameras.panel".as_ptr().cast_mut(),
            cmd: PROJECT_PANEL,
        },
        Binding {
            id: c"cameras.elevationFront".as_ptr().cast_mut(),
            cmd: FRONT_VIEW,
        },
        Binding {
            id: c"cameras.elevationRight".as_ptr().cast_mut(),
            cmd: SIDE_VIEW,
        },
        Binding {
            id: c"cameras.exitView".as_ptr().cast_mut(),
            cmd: EXIT_CAMERA,
        },
        Binding {
            id: c"cameras.turntable".as_ptr().cast_mut(),
            cmd: CAM_PATH,
        },
        Binding {
            id: c"cameras.panorama".as_ptr().cast_mut(),
            cmd: PANORAMA_FILE,
        },
        Binding {
            id: c"cameras.recordPath".as_ptr().cast_mut(),
            cmd: WALK_FILE,
        },
        Binding {
            id: c"chiefPlan.import".as_ptr().cast_mut(),
            cmd: CHIEF_OPEN,
        },
        Binding {
            id: c"dwl.library".as_ptr().cast_mut(),
            cmd: STYLE_LIBRARY,
        },
        Binding {
            id: c"electrical.defaults".as_ptr().cast_mut(),
            cmd: ELECTRICAL_DEFAULTS,
        },
        Binding {
            id: c"estimating.all".as_ptr().cast_mut(),
            cmd: ESTIMATE,
        },
        Binding {
            id: c"estimating.export".as_ptr().cast_mut(),
            cmd: ESTIMATE_FILE,
        },
        Binding {
            id: c"framing.overview".as_ptr().cast_mut(),
            cmd: FRAME_VIEW,
        },
        Binding {
            id: c"framing.settings".as_ptr().cast_mut(),
            cmd: FRAMING_DEFAULTS,
        },
        Binding {
            id: c"interior.library".as_ptr().cast_mut(),
            cmd: LIBRARY_PANEL,
        },
        Binding {
            id: c"ifc.import".as_ptr().cast_mut(),
            cmd: IFC_OPEN,
        },
        Binding {
            id: c"ifc.export".as_ptr().cast_mut(),
            cmd: IFC_FILE,
        },
        Binding {
            id: c"view.layout".as_ptr().cast_mut(),
            cmd: SHEETS,
        },
        Binding {
            id: c"layout.open".as_ptr().cast_mut(),
            cmd: SHEETS,
        },
        Binding {
            id: c"layout.titleBlock".as_ptr().cast_mut(),
            cmd: LY_PAGE_INFO,
        },
        Binding {
            id: c"layout.exportSheetsPdf".as_ptr().cast_mut(),
            cmd: PDF_FILE,
        },
        Binding {
            id: c"layout.print".as_ptr().cast_mut(),
            cmd: PRINT_PLAN,
        },
        Binding {
            id: c"materials.library".as_ptr().cast_mut(),
            cmd: MATERIAL_PANEL,
        },
        Binding {
            id: c"plumbing.draw.cold".as_ptr().cast_mut(),
            cmd: COLD,
        },
        Binding {
            id: c"plumbing.draw.hot".as_ptr().cast_mut(),
            cmd: HOT,
        },
        Binding {
            id: c"plumbing.draw.drain".as_ptr().cast_mut(),
            cmd: DRAIN,
        },
        Binding {
            id: c"hvac.draw.supply-duct".as_ptr().cast_mut(),
            cmd: DUCT,
        },
        Binding {
            id: c"rendering.sun.settings".as_ptr().cast_mut(),
            cmd: SUN_SPEC,
        },
        Binding {
            id: c"rendering.technique.standard".as_ptr().cast_mut(),
            cmd: SHADED,
        },
        Binding {
            id: c"rendering.technique.lines".as_ptr().cast_mut(),
            cmd: LINE_MODE,
        },
        Binding {
            id: c"rendering.technique.clay".as_ptr().cast_mut(),
            cmd: CLAY,
        },
        Binding {
            id: c"rendering.raytrace".as_ptr().cast_mut(),
            cmd: R_TRACE,
        },
        Binding {
            id: c"roofs.build".as_ptr().cast_mut(),
            cmd: ROOF,
        },
        Binding {
            id: c"rooms.areaSummary".as_ptr().cast_mut(),
            cmd: AREA_LIST,
        },
        Binding {
            id: c"site.buildTerrain".as_ptr().cast_mut(),
            cmd: SITE_BUILD,
        },
        Binding {
            id: c"site.terrainSpec".as_ptr().cast_mut(),
            cmd: SITE_SETUP,
        },
        Binding {
            id: c"site.clearTerrain".as_ptr().cast_mut(),
            cmd: SITE_CLEAR,
        },
        Binding {
            id: c"templates.new".as_ptr().cast_mut(),
            cmd: USER_TEMPLATES,
        },
        Binding {
            id: c"templates.save".as_ptr().cast_mut(),
            cmd: SAVE_TEMPLATE,
        },
        Binding {
            id: c"templates.saveDefaults".as_ptr().cast_mut(),
            cmd: SAVE_DEFAULTS,
        },
        Binding {
            id: c"templates.importDefaults".as_ptr().cast_mut(),
            cmd: IMPORT_DEFAULTS,
        },
        Binding {
            id: c"templates.resetDefaults".as_ptr().cast_mut(),
            cmd: RESET_DEFAULTS,
        },
        Binding {
            id: c"wallTypes.reverseLayers".as_ptr().cast_mut(),
            cmd: REVERSE_WALL,
        },
        Binding {
            id: c"edit-break-wall".as_ptr().cast_mut(),
            cmd: BREAK_TOOL,
        },
        Binding {
            id: c"foundation-wall".as_ptr().cast_mut(),
            cmd: FOUNDATION,
        },
        Binding {
            id: c"half-wall".as_ptr().cast_mut(),
            cmd: HALF_WALL,
        },
        Binding {
            id: c"wall".as_ptr().cast_mut(),
            cmd: EXTERIOR,
        },
        Binding {
            id: c"interior-wall".as_ptr().cast_mut(),
            cmd: INTERIOR,
        },
        Binding {
            id: c"divider".as_ptr().cast_mut(),
            cmd: DIVIDER,
        },
        Binding {
            id: c"room-rect".as_ptr().cast_mut(),
            cmd: ROOM,
        },
        Binding {
            id: c"door".as_ptr().cast_mut(),
            cmd: DOOR,
        },
        Binding {
            id: c"window".as_ptr().cast_mut(),
            cmd: WINDOW_TOOL,
        },
        Binding {
            id: c"place-opening".as_ptr().cast_mut(),
            cmd: OPENING,
        },
        Binding {
            id: c"select".as_ptr().cast_mut(),
            cmd: SELECT_TOOL,
        },
        Binding {
            id: c"dim-manual".as_ptr().cast_mut(),
            cmd: DIMENSION,
        },
        Binding {
            id: c"text".as_ptr().cast_mut(),
            cmd: TEXT_TOOL,
        },
        Binding {
            id: c"arrow".as_ptr().cast_mut(),
            cmd: ARROW,
        },
        Binding {
            id: c"place-object".as_ptr().cast_mut(),
            cmd: PLACE,
        },
        Binding {
            id: c"cad-line".as_ptr().cast_mut(),
            cmd: LINE_TOOL,
        },
        Binding {
            id: c"cad-rect".as_ptr().cast_mut(),
            cmd: RECT_TOOL,
        },
        Binding {
            id: c"cad-circle".as_ptr().cast_mut(),
            cmd: CIRCLE_TOOL,
        },
        Binding {
            id: c"cad-arc".as_ptr().cast_mut(),
            cmd: ARC_TOOL,
        },
        Binding {
            id: c"walk-path".as_ptr().cast_mut(),
            cmd: WALK_PATH,
        },
        Binding {
            id: c"deck".as_ptr().cast_mut(),
            cmd: DECK,
        },
        Binding {
            id: c"patio".as_ptr().cast_mut(),
            cmd: PATIO,
        },
        Binding {
            id: c"opening".as_ptr().cast_mut(),
            cmd: OPENING,
        },
        Binding {
            id: c"wire".as_ptr().cast_mut(),
            cmd: WIRE,
        },
        Binding {
            id: c"paint".as_ptr().cast_mut(),
            cmd: PAINT_TOOL,
        },
        Binding {
            id: c"pipe".as_ptr().cast_mut(),
            cmd: COLD,
        },
        Binding {
            id: c"duct".as_ptr().cast_mut(),
            cmd: DUCT,
        },
        Binding {
            id: c"sun-angle".as_ptr().cast_mut(),
            cmd: SUN_ANGLE,
        },
        Binding {
            id: c"site-terrain-perimeter".as_ptr().cast_mut(),
            cmd: SITE_BOUNDARY,
        },
        Binding {
            id: c"site-build-terrain".as_ptr().cast_mut(),
            cmd: SITE_BUILD,
        },
        Binding {
            id: c"site-elev-point".as_ptr().cast_mut(),
            cmd: SITE_POINT,
        },
        Binding {
            id: c"site-elev-line".as_ptr().cast_mut(),
            cmd: SITE_LINE,
        },
        Binding {
            id: c"site-hill".as_ptr().cast_mut(),
            cmd: SITE_HILL,
        },
        Binding {
            id: c"site-valley".as_ptr().cast_mut(),
            cmd: SITE_VALLEY,
        },
        Binding {
            id: c"site-driveway".as_ptr().cast_mut(),
            cmd: DRIVE,
        },
        Binding {
            id: c"site-sidewalk".as_ptr().cast_mut(),
            cmd: SIDEWALK,
        },
        Binding {
            id: c"stair".as_ptr().cast_mut(),
            cmd: STAIR,
        },
        Binding {
            id: c"stair-straight".as_ptr().cast_mut(),
            cmd: STAIR_KIND,
        },
        Binding {
            id: c"stair-l".as_ptr().cast_mut(),
            cmd: STAIR_KIND + 1,
        },
        Binding {
            id: c"stair-u".as_ptr().cast_mut(),
            cmd: STAIR_KIND + 2,
        },
        Binding {
            id: c"stair-winder".as_ptr().cast_mut(),
            cmd: STAIR_KIND + 3,
        },
        Binding {
            id: c"stair-spiral".as_ptr().cast_mut(),
            cmd: STAIR_KIND + 4,
        },
        Binding {
            id: c"stair-curved".as_ptr().cast_mut(),
            cmd: STAIR_KIND + 5,
        },
        Binding {
            id: c"ramp".as_ptr().cast_mut(),
            cmd: STAIR_KIND + 6,
        },
        Binding {
            id: c"landing".as_ptr().cast_mut(),
            cmd: STAIR_KIND + 7,
        },
        Binding {
            id: c"beam".as_ptr().cast_mut(),
            cmd: BEAM,
        },
        Binding {
            id: c"cameras.recordAlongPath".as_ptr().cast_mut(),
            cmd: WALK_SELECTED_FILE,
        },
    ]
};
unsafe fn by_key(items: *mut Json, key: *mut i8, object: bool, base: i32) -> i32 {
    {
        let mut i: i32 = 0;
        while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                let item: *mut i8 = if (object as i32) != 0 {
                    (*o).key
                } else {
                    id(o)
                };
                if !item.is_null() && strcmp(item, key) == 0 {
                    return base + i;
                }
            }
            i += 1;
        }
    }
    return 0;
}

#[no_mangle]
pub unsafe extern "C" fn command_id(name: *mut i8) -> i32 {
    if name.is_null() || (*name) == 0 {
        return 0;
    }
    if strcmp(name, c"panel.layers".as_ptr().cast_mut()) == 0 {
        return DOCK_FIRST + P_LAYERS;
    }
    if strncmp(name, c"dwl.place.".as_ptr().cast_mut(), 10usize) == 0 {
        return by_key(
            get(app.lib.data, c"styles".as_ptr().cast_mut()),
            name.offset(10isize),
            false,
            STYLES,
        );
    }
    if strncmp(name, c"fixtures.place.".as_ptr().cast_mut(), 15usize) == 0 {
        return by_key(
            get(app.lib.data, c"items".as_ptr().cast_mut()),
            name.offset(15isize),
            true,
            LIBRARY_ITEM,
        );
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Binding; 716]>() / size_of::<Binding>()) as i32)) {
            if strcmp(
                name,
                (*(&raw mut bindings as *mut Binding).offset(i as isize)).id,
            ) == 0
            {
                return (*(&raw mut bindings as *mut Binding).offset(i as isize)).cmd;
            }
            i += 1;
        }
    }
    return 0;
}

#[no_mangle]
pub unsafe extern "C" fn action_name(cmd: i32) -> *mut i8 {
    if is_library_command(cmd) {
        return text(
            at(
                get(app.lib.data, c"items".as_ptr().cast_mut()),
                cmd - LIBRARY_ITEM,
            ),
            c"name".as_ptr().cast_mut(),
        );
    }
    if cmd >= STYLES && cmd < UNITS_MENU {
        return text(
            at(
                get(app.lib.data, c"styles".as_ptr().cast_mut()),
                cmd - STYLES,
            ),
            c"label".as_ptr().cast_mut(),
        );
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Binding; 716]>() / size_of::<Binding>()) as i32)) {
            if (*(&raw mut bindings as *mut Binding).offset(i as isize)).cmd == cmd {
                let a: *mut Json = find_id(
                    get(app.lib.data, c"actions".as_ptr().cast_mut()),
                    (*(&raw mut bindings as *mut Binding).offset(i as isize)).id,
                );
                if (*text(a, c"label".as_ptr().cast_mut())) != 0 {
                    return text(a, c"label".as_ptr().cast_mut());
                }
            }
            i += 1;
        }
    }
    'cases2: {
        match cmd {
            ORBIT_FILE => {
                return c"Record Orbit Video".as_ptr().cast_mut();
            }
            EL_SELECTION_ON => {
                return c"Turn selected lights on".as_ptr().cast_mut();
            }
            EL_SELECTION_OFF => {
                return c"Turn selected lights off".as_ptr().cast_mut();
            }
            ROTATE_ITEM => {
                return c"Rotate".as_ptr().cast_mut();
            }
            MIRROR => {
                return c"Reflect".as_ptr().cast_mut();
            }
            SUN_ANGLE => {
                return c"Sun angle".as_ptr().cast_mut();
            }
            BASEMENT => {
                return c"Build basement".as_ptr().cast_mut();
            }
            ROOM_BOUNDARY => {
                return c"Room definition".as_ptr().cast_mut();
            }
            DELETE_ROOF => {
                return c"Delete roofs".as_ptr().cast_mut();
            }
            SHOW_GHOST => {
                return c"Reference display".as_ptr().cast_mut();
            }
            _ => {}
        }
    }
    if cmd >= WALL_TYPES && cmd < LAYER_SETS {
        return c"Change wall type".as_ptr().cast_mut();
    }
    if cmd >= ROOM_TYPES && cmd < WALL_TYPES {
        return c"Change room type".as_ptr().cast_mut();
    }
    if cmd >= UNITS_MENU && cmd < ROOM_TYPES {
        return c"Change units".as_ptr().cast_mut();
    }
    if cmd >= LAYER_SETS && cmd < RECENT_PLAN {
        return c"Change layer set".as_ptr().cast_mut();
    }
    return c"Edit plan".as_ptr().cast_mut();
}

#[no_mangle]
pub unsafe extern "C" fn action_keys(action: *mut Json) -> *mut Json {
    let custom: *mut Json = get(get(app.prefs, c"hotkeys".as_ptr().cast_mut()), id(action));
    if !custom.is_null() && (*custom).kind == ARRAY {
        return custom;
    }
    let mut keys: *mut Json = (if (is(
        app.prefs,
        c"hotkeyPreset".as_ptr().cast_mut(),
        c"classic".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        get(action, c"classicKeys".as_ptr().cast_mut())
    } else {
        null_mut::<Json>()
    });
    if keys.is_null() {
        keys = get(action, c"keys".as_ptr().cast_mut());
    }
    return if !keys.is_null() {
        keys
    } else {
        get(
            get(app.lib.data, c"actionKeys".as_ptr().cast_mut()),
            id(action),
        )
    };
}

unsafe fn add_action_row(rows: *mut Json, a: *mut Json, label: *mut i8, cmd: i32) {
    let mut menu: *mut i8 = text(a, c"menu".as_ptr().cast_mut());
    let shortcut: *mut i8 = hotkey_text(a);
    if (*menu) == 0 {
        menu = if (is(
            a,
            c"category".as_ptr().cast_mut(),
            c"tool".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"Draw".as_ptr().cast_mut()
        } else {
            (if (is(
                a,
                c"category".as_ptr().cast_mut(),
                c"edit".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"Edit".as_ptr().cast_mut()
            } else {
                c"Tools".as_ptr().cast_mut()
            })
        };
    }
    let mut name: [i8; 1024] = [0; 1024];
    snprintf(
        &raw mut name as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s   /   %s%s%s".as_ptr().cast_mut(),
        menu,
        label,
        if (*shortcut as i32) != 0 {
            c"      ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        shortcut,
    );
    let r: *mut Json = list_row(
        rows,
        &raw mut name as *mut i8,
        if cmd != 0 {
            text(a, c"hint".as_ptr().cast_mut())
        } else {
            c"This command is not available right now."
                .as_ptr()
                .cast_mut()
        },
    );
    if cmd == 0 {
        setbool(r, c"disabled".as_ptr().cast_mut(), true);
    }
    setnum(r, c"cmd".as_ptr().cast_mut(), cmd as f64);
}

unsafe extern "C" fn tool_rows(rows: *mut Json, query: *mut u16) {
    let actions: *mut Json = get(app.lib.data, c"actions".as_ptr().cast_mut());
    let mut matches: [*mut Json; 14] = [null_mut::<Json>(); 14];
    let n: i32 = (if (*query as i32) != 0 {
        tool_matches(
            query,
            &raw mut matches as *mut *mut Json,
            ((size_of::<[*mut Json; 14]>() / size_of::<*mut Json>()) as i32),
        )
    } else {
        count(actions)
    });
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let a: *mut Json = if (*query as i32) != 0 {
                    (*(&raw mut matches as *mut *mut Json).offset(i as isize))
                } else {
                    at(actions, i)
                };
                let label: *mut i8 = text(a, c"search".as_ptr().cast_mut());
                let cmd: i32 = command_id(id(a));
                if (*label) == 0 || cmd == 0 || cmd == TOOL_SEARCH || cmd == EDIT_SEARCH {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                add_action_row(
                    rows,
                    a,
                    label,
                    toolbar_child_info(id(a), null_mut::<u16>(), false, null_mut::<bool>()),
                );
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn search_action(edit: bool) -> i32 {
    let actions: *mut Json = get(app.lib.data, c"actions".as_ptr().cast_mut());
    let rows: *mut Json = node(ARRAY);
    if edit {
        let mut list: [EditAction; 128] = [zeroed::<EditAction>(); 128];
        let n_actions: i32 = edit_actions(
            &raw mut list as *mut EditAction,
            ((size_of::<[EditAction; 128]>() / size_of::<EditAction>()) as i32),
        );
        {
            let mut i: i32 = 0;
            'cycle1: while i < n_actions {
                {
                    let item: EditAction = *(&raw mut list as *mut EditAction).offset(i as isize);
                    if item.cmd == 0
                        || !item.enabled
                        || item.cmd == EDIT_SEARCH
                        || item.cmd == TOOL_SEARCH
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let a: *mut Json = find_id(actions, id(item.definition));
                    add_action_row(
                        rows,
                        a,
                        text(item.definition, c"label".as_ptr().cast_mut()),
                        item.cmd,
                    );
                }
                i += 1;
            }
        }
    }
    let n: i32 = choose_filtered(
        null_mut::<c_void>(),
        if (edit as i32) != 0 {
            wide_ptr!("Edit Selection")
        } else {
            wide_ptr!("Tool Search")
        },
        rows,
        0,
        wide_ptr!("Run"),
        (if (edit as i32) != 0 {
            null_mut::<c_void>()
        } else {
            (tool_rows as *mut c_void)
        }),
    );
    let cmd: i32 = num(at(rows, n), c"cmd".as_ptr().cast_mut()) as i32;
    drop(rows);
    return cmd;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct CommandsRecord845 {
    pub code: i32,
    pub token: *mut i8,
}
static mut key_names: [CommandsRecord845; 27] = unsafe {
    [
        CommandsRecord845 {
            code: 107,
            token: c"NumAdd".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 109,
            token: c"NumSub".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 46,
            token: c"Delete".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 32,
            token: c"Space".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 9,
            token: c"Tab".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 192,
            token: c"`".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 186,
            token: c";".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 222,
            token: c"'".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 13,
            token: c"Enter".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 38,
            token: c"Up".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 40,
            token: c"Down".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 37,
            token: c"Left".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 39,
            token: c"Right".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 188,
            token: c",".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 190,
            token: c".".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 219,
            token: c"[".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 221,
            token: c"]".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 220,
            token: c"\\".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 189,
            token: c"-".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 187,
            token: c"=".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 191,
            token: c"/".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 36,
            token: c"Home".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 35,
            token: c"End".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 33,
            token: c"PageUp".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 34,
            token: c"PageDown".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 45,
            token: c"Insert".as_ptr().cast_mut(),
        },
        CommandsRecord845 {
            code: 8,
            token: c"Backspace".as_ptr().cast_mut(),
        },
    ]
};
unsafe fn key_token(mut key: i32, ctrl: bool, shift: bool, alt: bool, out: *mut i8) -> bool {
    let mut base: [i8; 24] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if key >= 96 && key <= 105 {
        key = (key - 96) + 48;
    }
    if key == 192 && (shift as i32) != 0 && !ctrl && !alt {
        strcpy(out, c"~".as_ptr().cast_mut());
        return true;
    }
    if (key >= 65 && key <= 90) || (key >= 48 && key <= 57) {
        (*(&raw mut base as *mut i8).offset(0isize)) = key as i8;
    } else if key >= 112 && key <= 135 {
        snprintf(
            &raw mut base as *mut i8,
            size_of::<[i8; 24]>(),
            c"F%d".as_ptr().cast_mut(),
            (key - 112) + 1,
        );
    } else {
        {
            let mut i: i32 = 0;
            while (i
                < ((size_of::<[CommandsRecord845; 27]>() / size_of::<CommandsRecord845>()) as i32))
            {
                if (*(&raw mut key_names as *mut CommandsRecord845).offset(i as isize)).code == key
                {
                    strcpy(
                        &raw mut base as *mut i8,
                        (*(&raw mut key_names as *mut CommandsRecord845).offset(i as isize)).token,
                    );
                }
                i += 1;
            }
        }
    }
    if (*(&raw mut base as *mut i8)) == 0 {
        return false;
    }
    snprintf(
        out,
        64usize,
        c"%s%s%s%s".as_ptr().cast_mut(),
        if (ctrl as i32) != 0 {
            c"Ctrl+".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        if (alt as i32) != 0 {
            c"Alt+".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        if (shift as i32) != 0 {
            c"Shift+".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        &raw mut base as *mut i8,
    );
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn normalize_key(mut input: *mut i8, out: *mut i8) -> bool {
    let mut s: [i8; 96] = [0; 96];
    let mut n: i32 = 0;
    'cycle1: while (*input) != 0 {
        {
            if isspace((*input as u8) as i32) != 0 {
                {
                    input = input.add(1);
                    continue 'cycle1;
                }
            }
            if (n >= ((size_of::<[i8; 96]>() / size_of::<i8>()) as i32) - 12) {
                return false;
            }
            (*(&raw mut s as *mut i8).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = toupper((*input as u8) as i32) as i8;
        }
        input = input.add(1);
    }
    (*(&raw mut s as *mut i8).offset(n as isize)) = 0 as i8;
    let mut flags: u32 = 0u32;
    let mut base: *mut i8 = &raw mut s as *mut i8;
    let mut delimiter: *mut i8 = null_mut::<i8>();
    'cycle2: while ({
        let value = strchr(base, 43);
        delimiter = value;
        value
    } != (null_mut::<c_void>() as *mut i8))
    {
        if strcmp(base, c"NUM+".as_ptr().cast_mut()) == 0 {
            strcpy(base, c"NumAdd".as_ptr().cast_mut());
            break 'cycle2;
        }
        (*delimiter) = 0 as i8;
        let mask: u32 = (if strcmp(base, c"CTRL".as_ptr().cast_mut()) == 0
            || strcmp(base, c"CONTROL".as_ptr().cast_mut()) == 0
            || strcmp(base, c"CMD".as_ptr().cast_mut()) == 0
            || strcmp(base, c"CMDORCTRL".as_ptr().cast_mut()) == 0
            || strcmp(base, c"META".as_ptr().cast_mut()) == 0
        {
            1
        } else {
            (if strcmp(base, c"ALT".as_ptr().cast_mut()) == 0
                || strcmp(base, c"OPTION".as_ptr().cast_mut()) == 0
            {
                2
            } else {
                (if strcmp(base, c"SHIFT".as_ptr().cast_mut()) == 0 {
                    4
                } else {
                    0
                })
            })
        }) as u32;
        if mask == 0 || (flags & mask) != 0 {
            return false;
        }
        flags |= mask;
        base = delimiter.offset(1isize);
    }
    if strcmp(base, c"~".as_ptr().cast_mut()) == 0 {
        base = c"`".as_ptr().cast_mut();
        flags |= 4u32;
    }
    let mut aliases: [[*mut i8; 2]; 12] = [
        [c"PGUP".as_ptr().cast_mut(), c"PageUp".as_ptr().cast_mut()],
        [c"PGDN".as_ptr().cast_mut(), c"PageDown".as_ptr().cast_mut()],
        [c"DEL".as_ptr().cast_mut(), c"Delete".as_ptr().cast_mut()],
        [c"RETURN".as_ptr().cast_mut(), c"Enter".as_ptr().cast_mut()],
        [c"INS".as_ptr().cast_mut(), c"Insert".as_ptr().cast_mut()],
        [
            c"NUMPADADD".as_ptr().cast_mut(),
            c"NumAdd".as_ptr().cast_mut(),
        ],
        [
            c"NUMPADSUBTRACT".as_ptr().cast_mut(),
            c"NumSub".as_ptr().cast_mut(),
        ],
        [c"NUM-".as_ptr().cast_mut(), c"NumSub".as_ptr().cast_mut()],
        [c"ARROWUP".as_ptr().cast_mut(), c"Up".as_ptr().cast_mut()],
        [
            c"ARROWDOWN".as_ptr().cast_mut(),
            c"Down".as_ptr().cast_mut(),
        ],
        [
            c"ARROWLEFT".as_ptr().cast_mut(),
            c"Left".as_ptr().cast_mut(),
        ],
        [
            c"ARROWRIGHT".as_ptr().cast_mut(),
            c"Right".as_ptr().cast_mut(),
        ],
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[[*mut i8; 2]; 12]>() / size_of::<[*mut i8; 2]>()) as i32)) {
            if strcmp(
                base,
                *((&raw mut aliases as *mut [*mut i8; 2]).offset(i as isize) as *mut *mut i8)
                    .offset(0isize),
            ) == 0
            {
                strcpy(
                    base,
                    *((&raw mut aliases as *mut [*mut i8; 2]).offset(i as isize) as *mut *mut i8)
                        .offset(1isize),
                );
            }
            i += 1;
        }
    }
    let mut code: i32 = 0;
    if (*base as i32) != 0 && (*base.offset(1isize)) == 0 && isalnum((*base as u8) as i32) != 0 {
        code = (*base as u8) as i32;
    } else if ((*base.offset(0isize) as i32) == 70
        && isdigit((*base.offset(1isize) as u8) as i32) != 0
        && strlen(base) <= 3usize
        && strspn(base.offset(1isize), c"0123456789".as_ptr().cast_mut())
            == strlen(base.offset(1isize)))
    {
        let index: i32 = atoi(base.offset(1isize));
        if index >= 1 && index <= 24 {
            code = (112 + index) - 1;
        }
    } else {
        {
            let mut i: i32 = 0;
            while (i
                < ((size_of::<[CommandsRecord845; 27]>() / size_of::<CommandsRecord845>()) as i32))
            {
                if _stricmp(
                    base,
                    (*(&raw mut key_names as *mut CommandsRecord845).offset(i as isize)).token,
                ) == 0
                {
                    code =
                        (*(&raw mut key_names as *mut CommandsRecord845).offset(i as isize)).code;
                }
                i += 1;
            }
        }
    }
    if code == 0 || (code == 115 && (flags & 2u32) != 0) || (code == 9 && (flags & 2u32) != 0) {
        return false;
    }
    return key_token(
        code,
        (flags & 1u32) != 0u32,
        (flags & 4u32) != 0u32,
        (flags & 2u32) != 0u32,
        out,
    );
}

unsafe fn matches_key(keys: *mut Json, key: *mut i8) -> bool {
    {
        let mut i: i32 = 0;
        while i < count(keys) {
            if _stricmp(str(at(keys, i)), key) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn allowed(a: *mut Json, view: i32) -> bool {
    let layout: bool = view == SHEETS;
    let plan_view: bool = view == PLAN_VIEW;
    let three: bool = view == ORBIT_VIEW;
    if is(
        a,
        c"scope".as_ptr().cast_mut(),
        c"layout".as_ptr().cast_mut(),
    ) {
        return layout;
    }
    if is(a, c"scope".as_ptr().cast_mut(), c"3d".as_ptr().cast_mut()) {
        return three;
    }
    if is(a, c"scope".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) {
        return plan_view;
    }
    if is(
        a,
        c"scope".as_ptr().cast_mut(),
        c"model".as_ptr().cast_mut(),
    ) {
        return (plan_view as i32) != 0 || (three as i32) != 0;
    }
    if is(
        a,
        c"category".as_ptr().cast_mut(),
        c"tool".as_ptr().cast_mut(),
    ) {
        return (plan_view as i32) != 0
            || (is(a, c"id".as_ptr().cast_mut(), c"select".as_ptr().cast_mut()) as i32) != 0
            || ((three as i32) != 0 && (flag(a, c"in3d".as_ptr().cast_mut()) as i32) != 0);
    }
    if is(
        a,
        c"category".as_ptr().cast_mut(),
        c"edit".as_ptr().cast_mut(),
    ) {
        return plan_view;
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn shortcut_context() -> i32 {
    let editor: *mut c_void = workspace_active();
    if !editor.is_null() {
        return if editor == workspace_find(SHEETS) {
            SHEETS
        } else {
            ESTIMATE
        };
    }
    return if app.view == PLAN_VIEW {
        PLAN_VIEW
    } else {
        ORBIT_VIEW
    };
}

#[no_mangle]
pub unsafe extern "C" fn shortcut_token(view: i32, token: *mut i8) -> i32 {
    let actions: *mut Json = get(app.lib.data, c"actions".as_ptr().cast_mut());
    let custom: *mut Json = get(app.prefs, c"hotkeys".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(custom) {
            {
                let list: *mut Json = at(custom, i);
                if (*list).key.is_null() || !matches_key(list, token) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let action: *mut Json = find_id(actions, (*list).key);
                if !action.is_null() && (allowed(action, view) as i32) != 0 {
                    return command_id(id(action));
                }
            }
            i += 1;
        }
    }
    let classic: bool = is(
        app.prefs,
        c"hotkeyPreset".as_ptr().cast_mut(),
        c"classic".as_ptr().cast_mut(),
    );
    let mut best: i32 = 0;
    let mut priority: i32 = 2147483647;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(actions) {
            {
                let a: *mut Json = at(actions, i);
                let mut rank: i32 = number(a, c"keyRank".as_ptr().cast_mut(), 1000.0f64) as i32;
                if rank >= priority {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if !matches_key(get(a, c"keys".as_ptr().cast_mut()), token)
                    && !matches_key(get(a, c"silentKeys".as_ptr().cast_mut()), token)
                {
                    if !classic
                        || (view != PLAN_VIEW
                            && (is(
                                a,
                                c"category".as_ptr().cast_mut(),
                                c"tool".as_ptr().cast_mut(),
                            ) as i32)
                                != 0)
                        || !matches_key(get(a, c"classicKeys".as_ptr().cast_mut()), token)
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    rank += 2000;
                }
                if rank >= priority || !get(custom, id(a)).is_null() || !allowed(a, view) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let cmd: i32 = command_id(id(a));
                if cmd == 0 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if cmd == ADD_BREAK && (cad_selected(app.sel) as i32) != 0 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                best = cmd;
                priority = rank;
            }
            i += 1;
        }
    }
    return best;
}

#[no_mangle]
pub unsafe extern "C" fn shortcut_for_view(
    view: i32,
    key: i32,
    ctrl: bool,
    shift: bool,
    alt: bool,
) -> i32 {
    let mut token: [i8; 64] = [0; 64];
    if !key_token(key, ctrl, shift, alt, &raw mut token as *mut i8) {
        return 0;
    }
    return shortcut_token(view, &raw mut token as *mut i8);
}

#[no_mangle]
pub unsafe extern "C" fn shortcut_command(key: i32, ctrl: bool, shift: bool, alt: bool) -> i32 {
    return shortcut_for_view(shortcut_context(), key, ctrl, shift, alt);
}

#[no_mangle]
pub unsafe extern "C" fn layout_shortcut(key: i32, ctrl: bool, shift: bool, alt: bool) -> i32 {
    let cmd: i32 = shortcut_for_view(SHEETS, key, ctrl, shift, alt);
    return if cmd >= LY_SEND && cmd <= LY_NEXT {
        cmd
    } else {
        0
    };
}

#[no_mangle]
pub unsafe extern "C" fn hotkey_repeat(cmd: i32) -> bool {
    return (cmd >= NAV_FORWARD && cmd <= NAV_OUT)
        || cmd == ZOOM_IN
        || cmd == ZOOM_OUT
        || cmd == UNDO
        || cmd == REDO
        || cmd == LY_ZOOM_IN
        || cmd == LY_ZOOM_OUT;
}

#[no_mangle]
pub unsafe extern "C" fn gesture_key(key: i32, ctrl: bool, alt: bool) -> bool {
    if key == 27 {
        return false;
    }
    if (ctrl as i32) != 0 || (alt as i32) != 0 {
        return true;
    }
    return (key >= 48 && key <= 57)
        || (key >= 65 && key <= 90)
        || (key >= 96 && key <= 111)
        || key == 46
        || key == 8
        || key == 9
        || key == 32
        || key == 13
        || (key >= 186 && key <= 192)
        || (key >= 219 && key <= 223);
}

#[no_mangle]
pub unsafe extern "C" fn alt_graph() -> bool {
    return ((GetKeyState(17) as i32) < 0 && (GetKeyState(165) as i32) < 0);
}

#[no_mangle]
pub unsafe extern "C" fn hotkey_text(a: *mut Json) -> *mut i8 {
    let bindings0: *mut Json = action_keys(a);
    let custom: *mut Json = get(app.prefs, c"hotkeys".as_ptr().cast_mut());
    let mut k: *mut i8 = c"".as_ptr().cast_mut();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(bindings0) {
            {
                let token: *mut i8 = str(at(bindings0, i));
                if (*token) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut taken: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(custom) {
                        {
                            let item: *mut Json = at(custom, j);
                            if !(*item).key.is_null()
                                && !(strcmp((*item).key, id(a)) == 0)
                                && (matches_key(item, token) as i32) != 0
                            {
                                let other: *mut Json = find_id(
                                    get(app.lib.data, c"actions".as_ptr().cast_mut()),
                                    (*item).key,
                                );
                                if !other.is_null()
                                    && (allowed(other, shortcut_context()) as i32) != 0
                                    && command_id((*item).key) != command_id(id(a))
                                {
                                    taken = true;
                                    break 'cycle2;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                if !taken {
                    k = token;
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    static mut labels: [[*mut i8; 2]; 6] = unsafe {
        [
            [c"NumAdd".as_ptr().cast_mut(), c"Num +".as_ptr().cast_mut()],
            [c"NumSub".as_ptr().cast_mut(), c"Num -".as_ptr().cast_mut()],
            [c"PageUp".as_ptr().cast_mut(), c"PgUp".as_ptr().cast_mut()],
            [c"PageDown".as_ptr().cast_mut(), c"PgDn".as_ptr().cast_mut()],
            [c"Delete".as_ptr().cast_mut(), c"Del".as_ptr().cast_mut()],
            [c"Insert".as_ptr().cast_mut(), c"Ins".as_ptr().cast_mut()],
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[[*mut i8; 2]; 6]>() / size_of::<[*mut i8; 2]>()) as i32)) {
            if strcmp(
                k,
                *((&raw mut labels as *mut [*mut i8; 2]).offset(i as isize) as *mut *mut i8)
                    .offset(0isize),
            ) == 0
            {
                return *((&raw mut labels as *mut [*mut i8; 2]).offset(i as isize)
                    as *mut *mut i8)
                    .offset(1isize);
            }
            i += 1;
        }
    }
    return k;
}

static mut key_views: [i32; 4] = unsafe { [PLAN_VIEW, ORBIT_VIEW, SHEETS, ESTIMATE] };
static mut key_view_labels: [*mut i8; 4] = unsafe {
    [
        c"Plan".as_ptr().cast_mut(),
        c"3D".as_ptr().cast_mut(),
        c"Layout".as_ptr().cast_mut(),
        c"Materials List".as_ptr().cast_mut(),
    ]
};
#[repr(C)]
#[derive(Copy, Clone)]
struct CommandsRecord1061 {
    pub keys: *mut i8,
    pub label: *mut i8,
    pub group: *mut i8,
    pub mask: u32,
}
static mut editor_keys: [CommandsRecord1061; 20] = unsafe {
    [
        CommandsRecord1061 {
            keys: c"Esc".as_ptr().cast_mut(),
            label: c"Cancel, clear the selection or return to the previous tool"
                .as_ptr()
                .cast_mut(),
            group: c"Plan editing".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Shift+Esc".as_ptr().cast_mut(),
            label: c"Go forward to the next tool".as_ptr().cast_mut(),
            group: c"Plan editing".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Backspace".as_ptr().cast_mut(),
            label: c"Delete the selection or remove the last sketch point"
                .as_ptr()
                .cast_mut(),
            group: c"Plan editing".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Enter".as_ptr().cast_mut(),
            label: c"Open the selected object".as_ptr().cast_mut(),
            group: c"Plan editing".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Arrows".as_ptr().cast_mut(),
            label: c"Nudge by one snap grid step or scroll the plan"
                .as_ptr()
                .cast_mut(),
            group: c"Plan editing".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Shift+Arrows".as_ptr().cast_mut(),
            label: c"Nudge by one drawing grid step".as_ptr().cast_mut(),
            group: c"Plan editing".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Tab / Enter".as_ptr().cast_mut(),
            label: c"Enter coordinates or draw to a typed length"
                .as_ptr()
                .cast_mut(),
            group: c"Drawing walls".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Shift+Click / Ctrl+Click".as_ptr().cast_mut(),
            label: c"Add to the selection or toggle an object"
                .as_ptr()
                .cast_mut(),
            group: c"Plan editing".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Shift+Drag / Ctrl+Drag".as_ptr().cast_mut(),
            label: c"Add or toggle objects inside the marquee"
                .as_ptr()
                .cast_mut(),
            group: c"Plan editing".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Right-click".as_ptr().cast_mut(),
            label: c"Select an object and open its context menu"
                .as_ptr()
                .cast_mut(),
            group: c"Plan editing".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Both mouse buttons".as_ptr().cast_mut(),
            label: c"Cancel the current action".as_ptr().cast_mut(),
            group: c"Plan editing".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Wheel".as_ptr().cast_mut(),
            label: c"Zoom about the pointer".as_ptr().cast_mut(),
            group: c"Navigation".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Middle drag".as_ptr().cast_mut(),
            label: c"Pan the plan".as_ptr().cast_mut(),
            group: c"Navigation".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Shift".as_ptr().cast_mut(),
            label: c"Restrict angles while drawing or dragging"
                .as_ptr()
                .cast_mut(),
            group: c"Hold keys".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Ctrl".as_ptr().cast_mut(),
            label: c"Move without angle, grid or object snaps"
                .as_ptr()
                .cast_mut(),
            group: c"Hold keys".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"S".as_ptr().cast_mut(),
            label: c"Suspend object snaps".as_ptr().cast_mut(),
            group: c"Hold keys".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"Alt / Right drag".as_ptr().cast_mut(),
            label: c"Draw walls continuously".as_ptr().cast_mut(),
            group: c"Hold keys".as_ptr().cast_mut(),
            mask: 1u32,
        },
        CommandsRecord1061 {
            keys: c"W A S D / Arrows".as_ptr().cast_mut(),
            label: c"Move, hold Shift to run".as_ptr().cast_mut(),
            group: c"Walkthrough".as_ptr().cast_mut(),
            mask: 2u32,
        },
        CommandsRecord1061 {
            keys: c"Esc".as_ptr().cast_mut(),
            label: c"Release the mouse or leave the walkthrough"
                .as_ptr()
                .cast_mut(),
            group: c"Walkthrough".as_ptr().cast_mut(),
            mask: 2u32,
        },
        CommandsRecord1061 {
            keys: c"R / Shift+R".as_ptr().cast_mut(),
            label: c"Rotate the selection by 90 degrees".as_ptr().cast_mut(),
            group: c"Classic keys".as_ptr().cast_mut(),
            mask: 1u32,
        },
    ]
};
unsafe fn key_mask(a: *mut Json) -> u32 {
    let mut mask: u32 = 0u32;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 4]>() / size_of::<i32>()) as i32)) {
            if allowed(a, *(&raw mut key_views as *mut i32).offset(i as isize)) {
                mask |= 1u32 << i;
            }
            i += 1;
        }
    }
    return mask;
}

unsafe fn key_scope(mask: u32, out: *mut i8) {
    (*out.offset(0isize)) = 0 as i8;
    if mask == 15u32 {
        strcpy(out, c"All views".as_ptr().cast_mut());
        return;
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 4]>() / size_of::<i32>()) as i32)) {
            if (mask & (1u32 << i)) != 0 {
                if (*out) != 0 {
                    strcat(out, c", ".as_ptr().cast_mut());
                }
                strcat(
                    out,
                    *(&raw mut key_view_labels as *mut *mut i8).offset(i as isize),
                );
            }
            i += 1;
        }
    }
}

unsafe fn append_token(result: *mut i8, key: *mut i8, divider: *mut i8) -> bool {
    let length0: usize = strlen(result);
    if (*key) == 0 || length0 + strlen(key) + strlen(divider) >= (256u64 as usize) {
        return false;
    }
    if length0 != 0 {
        strcat(result, divider);
    }
    strcat(result, key);
    return true;
}

unsafe fn keys_text(a: *mut Json, result: *mut i8, context: u32, display: bool) {
    let keys: *mut Json = action_keys(a);
    let silent: *mut Json = if !get(get(app.prefs, c"hotkeys".as_ptr().cast_mut()), id(a)).is_null()
    {
        null_mut::<Json>()
    } else {
        get(a, c"silentKeys".as_ptr().cast_mut())
    };
    (*result) = 0 as i8;
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let group: *mut Json = if k != 0 { silent } else { keys };
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(group) {
                        {
                            let token: *mut i8 = str(at(group, i));
                            if (*token) == 0 || (k != 0 && (matches_key(keys, token) as i32) != 0) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if display {
                                let mut used: bool = false;
                                {
                                    let mut j: i32 = 0;
                                    'cycle3: while (j
                                        < ((size_of::<[i32; 4]>() / size_of::<i32>()) as i32))
                                    {
                                        if ((context & (1u32 << j)) != 0
                                            && shortcut_token(
                                                *(&raw mut key_views as *mut i32)
                                                    .offset(j as isize),
                                                token,
                                            ) == command_id(id(a)))
                                        {
                                            used = true;
                                            break 'cycle3;
                                        }
                                        j += 1;
                                    }
                                }
                                if !used {
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                            }
                            if !append_token(
                                result,
                                token,
                                if (display as i32) != 0 {
                                    c" / ".as_ptr().cast_mut()
                                } else {
                                    c" | ".as_ptr().cast_mut()
                                },
                            ) {
                                return;
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
}

unsafe fn save_hotkeys(h: *mut c_void, map: *mut Json) -> bool {
    let old: *mut Json = copy(get(app.prefs, c"hotkeys".as_ptr().cast_mut()));
    if count(map) != 0 {
        put(app.prefs, c"hotkeys".as_ptr().cast_mut(), map);
    } else {
        drop(map);
        unset(app.prefs, c"hotkeys".as_ptr().cast_mut());
    }
    if preferences_save() {
        drop(old);
        update_ui();
        return true;
    }
    if !old.is_null() {
        put(app.prefs, c"hotkeys".as_ptr().cast_mut(), old);
    } else {
        unset(app.prefs, c"hotkeys".as_ptr().cast_mut());
    }
    native_prompt(
        h,
        wide_ptr!(
            "Windows could not save the shortcut changes. The previous shortcuts are still in use."
        ),
        wide_ptr!("Keyboard Shortcuts"),
        (0 | 48) as u32,
    );
    return false;
}

unsafe fn parse_keys(keys: *mut i8) -> *mut Json {
    let mut text0: [i8; 512] = [0; 512];
    if strlen(keys) >= size_of::<[i8; 512]>() {
        return null_mut::<Json>();
    }
    strcpy(&raw mut text0 as *mut i8, keys);
    let result: *mut Json = node(ARRAY);
    let mut part: *mut i8 = &raw mut text0 as *mut i8;
    'cycle1: while (*part) != 0 {
        let mut next: *mut i8 = strchr(part, 124);
        if !next.is_null() {
            (*{
                let place = &raw mut next;
                let old = *place;
                *place = (*place).add(1);
                old
            }) = 0 as i8;
        }
        let mut token: [i8; 64] = [0; 64];
        if !normalize_key(part, &raw mut token as *mut i8)
            || (!next.is_null() && (*next) == 0)
            || (count(result) >= 4 && !matches_key(result, &raw mut token as *mut i8))
        {
            drop(result);
            return null_mut::<Json>();
        }
        if !matches_key(result, &raw mut token as *mut i8) {
            push(result, string_value(&raw mut token as *mut i8));
        }
        if next.is_null() {
            break 'cycle1;
        }
        part = next;
    }
    return result;
}

unsafe fn confirm_keys(h: *mut c_void, a: *mut Json, assign: *mut Json) -> bool {
    let actions: *mut Json = get(app.lib.data, c"actions".as_ptr().cast_mut());
    let custom: *mut Json = get(app.prefs, c"hotkeys".as_ptr().cast_mut());
    let mask: u32 = key_mask(a);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(custom) {
            {
                let item: *mut Json = at(custom, i);
                if (*item).key.is_null() || strcmp(id(a), (*item).key) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let other: *mut Json = find_id(actions, (*item).key);
                if other.is_null() || (mask & key_mask(other)) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < count(assign) {
                        {
                            let key: *mut i8 = str(at(assign, j));
                            if matches_key(item, key) {
                                let mut name: [u16; 256] = [0; 256];
                                let mut answer: [u16; 512] = [0; 512];
                                wide(
                                    &raw mut name as *mut u16,
                                    ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                                    text(other, c"label".as_ptr().cast_mut()),
                                );
                                swprintf(  &raw mut answer  as *mut u16 , (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("%hs is assigned to %ls in the same view. Change that shortcut first or choose another key."), key,   &raw mut name  as *mut u16 );
                                native_prompt(
                                    h,
                                    &raw mut answer as *mut u16,
                                    wide_ptr!("Keyboard Shortcuts"),
                                    (0 | 48) as u32,
                                );
                                return false;
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        'cycle3: while j < count(assign) {
            {
                let key: *mut i8 = str(at(assign, j));
                let own: i32 = command_id(id(a));
                if matches_key(get(custom, id(a)), key) {
                    {
                        j += 1;
                        continue 'cycle3;
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle4: while (i < ((size_of::<[i32; 4]>() / size_of::<i32>()) as i32)) {
                        {
                            if (mask & (1u32 << i)) == 0 {
                                {
                                    i += 1;
                                    continue 'cycle4;
                                }
                            }
                            let other: i32 = shortcut_token(
                                *(&raw mut key_views as *mut i32).offset(i as isize),
                                key,
                            );
                            if other == 0 || other == own {
                                {
                                    i += 1;
                                    continue 'cycle4;
                                }
                            }
                            let mut name: [u16; 256] = [0; 256];
                            let mut title: [u16; 256] = [0; 256];
                            let mut prompt: [u16; 740] = [0; 740];
                            wide(
                                &raw mut name as *mut u16,
                                ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                                action_name(other),
                            );
                            wide(
                                &raw mut title as *mut u16,
                                ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                                text(a, c"label".as_ptr().cast_mut()),
                            );
                            swprintf(  &raw mut prompt  as *mut u16 , (((size_of::<[u16; 740]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("%hs runs %ls in %hs. Assign it to %ls instead in the views where both commands are available?"), key,   &raw mut name  as *mut u16 ,  *(( &raw mut key_view_labels  as *mut *mut i8)).offset(i as isize) ,   &raw mut title  as *mut u16 );
                            if native_prompt(
                                h,
                                &raw mut prompt as *mut u16,
                                wide_ptr!("Keyboard Shortcuts"),
                                ((4 | 32) | 256) as u32,
                            ) != 6
                            {
                                return false;
                            }
                            break 'cycle4;
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    return true;
}

unsafe fn hotkey_map() -> *mut Json {
    let existing: *mut Json = get(app.prefs, c"hotkeys".as_ptr().cast_mut());
    return if !existing.is_null() && (*existing).kind == OBJECT {
        copy(existing)
    } else {
        node(OBJECT)
    };
}

unsafe fn edit_shortcut(h: *mut c_void, a: *mut Json) -> bool {
    let mut keys: [i8; 256] = [0; 256];
    let mut scope: [i8; 96] = [0; 96];
    keys_text(a, &raw mut keys as *mut i8, 0u32, false);
    key_scope(key_mask(a), &raw mut scope as *mut i8);
    let mut f: [Setting; 3] = [
        Setting {
            page: wide_ptr!("Shortcut"),
            path: c"keys".as_ptr().cast_mut(),
            label: wide_ptr!("Keys (separate with |)"),
            type_: LABEL,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Shortcut"),
            path: c"_views".as_ptr().cast_mut(),
            label: wide_ptr!("Available in"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut scope as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Shortcut"),
            path: c"_clear".as_ptr().cast_mut(),
            label: wide_ptr!("Remove shortcut"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Clear the Keys field to unassign.".as_ptr().cast_mut(),
            ..zeroed()
        },
    ];
    let data: *mut Json = node(OBJECT);
    setstr(data, c"keys".as_ptr().cast_mut(), &raw mut keys as *mut i8);
    let mut title: [u16; 256] = [0; 256];
    wide(
        &raw mut title as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        text(a, c"label".as_ptr().cast_mut()),
    );
    let mut ui: Inspector = Inspector {
        title: &raw mut title as *mut u16,
        target: data,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 3]>() / size_of::<Setting>()) as i32),
        owner: h,
        ..zeroed()
    };
    let mut ok: bool = false;
    'cycle1: while inspect_settings(&raw mut ui) {
        let assign: *mut Json = parse_keys(text(data, c"keys".as_ptr().cast_mut()));
        if assign.is_null() {
            native_prompt(h, wide_ptr!("Enter up to four keys, such as Ctrl+Shift+M or F10. Separate choices with | or leave the field empty."), wide_ptr!("Keyboard Shortcuts"),  (0 | 48) as u32 );
            {
                continue 'cycle1;
            }
        }
        if !confirm_keys(h, a, assign) {
            drop(assign);
            {
                continue 'cycle1;
            }
        }
        let map: *mut Json = hotkey_map();
        put(map, id(a), assign);
        ok = save_hotkeys(h, map);
        break 'cycle1;
    }
    drop(data);
    return ok;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct KeyDialog {
    pub layout: DialogLayout,
    pub filling: bool,
    pub sort: i32,
    pub reverse: bool,
    pub rows: *mut Json,
}
static mut key_columns: [*mut i8; 4] = unsafe {
    [
        c"label".as_ptr().cast_mut(),
        c"keys".as_ptr().cast_mut(),
        c"scope".as_ptr().cast_mut(),
        c"path".as_ptr().cast_mut(),
    ]
};
unsafe fn key_row(h: *mut c_void, d: *mut KeyDialog) -> *mut Json {
    let list: *mut c_void = GetDlgItem(h, 10);
    let mut q: tagLVITEMW = tagLVITEMW {
        mask: 4u32,
        iItem: (SendMessageW(
            list,
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32),
        ..zeroed()
    };
    return (if q.iItem >= 0
        && (SendMessageW(list, (4096 + 75) as u32, 0u64, &raw mut q as i64) as i32) != 0
    {
        at((*d).rows, q.lParam as i32)
    } else {
        null_mut::<Json>()
    });
}

unsafe fn key_action(r: *mut Json) -> *mut Json {
    return (if !get(r, c"entry".as_ptr().cast_mut()).is_null() {
        at(
            get(app.lib.data, c"actions".as_ptr().cast_mut()),
            num(r, c"entry".as_ptr().cast_mut()) as i32,
        )
    } else {
        null_mut::<Json>()
    });
}

unsafe fn key_detail(h: *mut c_void, d: *mut KeyDialog) {
    let row: *mut Json = key_row(h, d);
    let a: *mut Json = key_action(row);
    let custom: bool =
        !a.is_null() && !get(get(app.prefs, c"hotkeys".as_ptr().cast_mut()), id(a)).is_null();
    EnableWindow(
        GetDlgItem(h, 14),
        ((a != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    EnableWindow(GetDlgItem(h, 15), custom as i32);
    EnableWindow(
        GetDlgItem(h, 16),
        (count(get(app.prefs, c"hotkeys".as_ptr().cast_mut())) > 0) as i32,
    );
    let mut description: [u16; 1536] = [0; 1536];
    let mut text0: [i8; 1536] = [0; 1536];
    let detail: *mut i8 = text(a, c"hint".as_ptr().cast_mut());
    snprintf(
        &raw mut text0 as *mut i8,
        size_of::<[i8; 1536]>(),
        c"%s%s".as_ptr().cast_mut(),
        if (custom as i32) != 0 {
            c"Custom shortcut. ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        if (*detail as i32) != 0 {
            detail
        } else {
            text(row, c"label".as_ptr().cast_mut())
        },
    );
    wide(
        &raw mut description as *mut u16,
        ((size_of::<[u16; 1536]>() / size_of::<u16>()) as i32),
        &raw mut text0 as *mut i8,
    );
    SetDlgItemTextW(h, 17, &raw mut description as *mut u16);
}

unsafe extern "C" fn compare_keys(left: i64, right: i64, data: i64) -> i32 {
    let d: *mut KeyDialog = data as *mut KeyDialog;
    let a: *mut Json = at((*d).rows, left as i32);
    let b: *mut Json = at((*d).rows, right as i32);
    let mut order: i32 = _stricmp(
        text(
            a,
            *(&raw mut key_columns as *mut *mut i8).offset((*d).sort as isize),
        ),
        text(
            b,
            *(&raw mut key_columns as *mut *mut i8).offset((*d).sort as isize),
        ),
    );
    if order == 0 {
        order = _stricmp(
            text(a, c"label".as_ptr().cast_mut()),
            text(b, c"label".as_ptr().cast_mut()),
        );
    }
    return if ((*d).reverse as i32) != 0 {
        (-order)
    } else {
        order
    };
}

unsafe fn fill_key_list(h: *mut c_void, d: *mut KeyDialog, selected0: *mut Json) {
    let list: *mut c_void = GetDlgItem(h, 10);
    let mut query: [u16; 256] = [0; 256];
    GetDlgItemTextW(
        h,
        11,
        &raw mut query as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
    );
    let all: bool = IsDlgButtonChecked(h, 13) == 1u32;
    let mut picked: i32 = -1i32;
    (*d).filling = true;
    SendMessageW(list, 11u32, 0u64, 0i64);
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count((*d).rows) {
            {
                let r: *mut Json = at((*d).rows, i);
                if !all && (*text(r, c"keys".as_ptr().cast_mut())) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut fields: [[u16; 512]; 4] = [[0; 512]; 4];
                let mut match_: bool = (*(&raw mut query as *mut u16)) == 0;
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                        {
                            wide(
                                (&raw mut fields as *mut [u16; 512]).offset(j as isize) as *mut u16,
                                ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                                text(
                                    r,
                                    *(&raw mut key_columns as *mut *mut i8).offset(j as isize),
                                ),
                            );
                            if (!match_
                                && (*((&raw mut fields as *mut [u16; 512]).offset(j as isize)
                                    as *mut u16) as i32)
                                    != 0
                                && FindNLSStringEx(
                                    wide_ptr!(""),
                                    (4194304 | 1) as u32,
                                    (&raw mut fields as *mut [u16; 512]).offset(j as isize)
                                        as *mut u16,
                                    -1i32,
                                    &raw mut query as *mut u16,
                                    -1i32,
                                    null_mut::<i32>(),
                                    null_mut::<_nlsversioninfo>(),
                                    null_mut::<c_void>(),
                                    0i64,
                                ) >= 0)
                            {
                                match_ = true;
                            }
                        }
                        j += 1;
                    }
                }
                if !match_ {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut item: tagLVITEMW = tagLVITEMW {
                    mask: (1 | 4) as u32,
                    iItem: SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32,
                    pszText: (&raw mut fields as *mut [u16; 512]).offset(0isize) as *mut u16,
                    lParam: i as i64,
                    ..zeroed()
                };
                let row: i32 =
                    SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut item as i64) as i32;
                if row < 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 1;
                    while (j < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                        {
                            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                            _macro_lvi.iSubItem = j;
                            _macro_lvi.pszText =
                                (&raw mut fields as *mut [u16; 512]).offset(j as isize) as *mut u16;
                            SendMessageW(
                                list,
                                (4096 + 116) as u32,
                                row as u64,
                                &raw mut _macro_lvi as i64,
                            );
                        }
                        j += 1;
                    }
                }
                if !selected0.is_null() && key_action(r) == selected0 {
                    picked = i;
                }
            }
            i += 1;
        }
    }
    if (*d).sort >= 0 {
        (SendMessageW(
            list,
            (4096 + 48) as u32,
            (d as i64) as u64,
            (compare_keys as *mut c_void) as i64,
        ) as i32);
    }
    let n: i32 = SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32;
    if n != 0 {
        let mut f: tagLVFINDINFOW = tagLVFINDINFOW {
            flags: 1u32,
            lParam: picked as i64,
            ..zeroed()
        };
        let mut pos: i32 = (if picked < 0 {
            0
        } else {
            (SendMessageW(list, (4096 + 83) as u32, -1i32 as u64, &raw mut f as i64) as i32)
        });
        pos = if pos < 0 { 0 } else { pos };
        {
            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                pos as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        (SendMessageW(
            list,
            (4096 + 19) as u32,
            pos as u64,
            (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    }
    let mut count0: [u16; 128] = [0; 128];
    swprintf(
        &raw mut count0 as *mut u16,
        (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d %ls    %ls"),
        n,
        if n == 1 {
            wide_ptr!("entry")
        } else {
            wide_ptr!("entries")
        },
        if (is(
            app.prefs,
            c"hotkeyPreset".as_ptr().cast_mut(),
            c"classic".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            wide_ptr!("Classic shortcuts")
        } else {
            wide_ptr!("Default shortcuts")
        },
    );
    SetDlgItemTextW(h, 18, &raw mut count0 as *mut u16);
    SendMessageW(list, 11u32, 1u64, 0i64);
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
    (*d).filling = false;
    key_detail(h, d);
}

unsafe fn key_rows(h: *mut c_void, d: *mut KeyDialog, selected0: *mut Json) {
    let actions: *mut Json = get(app.lib.data, c"actions".as_ptr().cast_mut());
    let context: i32 = (SendMessageW(GetDlgItem(h, 12), 327u32, 0u64, 0i64) as u32) as i32;
    let views: u32 =
        (if (context > 0 && context <= ((size_of::<[i32; 4]>() / size_of::<i32>()) as i32)) {
            (1u32 << (context - 1))
        } else {
            15u32
        });
    drop((*d).rows);
    (*d).rows = node(ARRAY);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(actions) {
            {
                let a: *mut Json = at(actions, i);
                let mask: u32 = key_mask(a);
                if (views & mask) == 0 || command_id(id(a)) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut scope: [i8; 96] = [0; 96];
                let mut keys: [i8; 256] = [0; 256];
                key_scope(mask, &raw mut scope as *mut i8);
                keys_text(a, &raw mut keys as *mut i8, mask & views, true);
                let row: *mut Json = list_row(
                    (*d).rows,
                    text(a, c"label".as_ptr().cast_mut()),
                    null_mut::<i8>(),
                );
                setnum(row, c"entry".as_ptr().cast_mut(), i as f64);
                setstr(row, c"keys".as_ptr().cast_mut(), &raw mut keys as *mut i8);
                setstr(row, c"scope".as_ptr().cast_mut(), &raw mut scope as *mut i8);
                setstr(
                    row,
                    c"path".as_ptr().cast_mut(),
                    if (*text(a, c"path".as_ptr().cast_mut()) as i32) != 0 {
                        text(a, c"path".as_ptr().cast_mut())
                    } else {
                        text(a, c"menu".as_ptr().cast_mut())
                    },
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while (i
            < ((size_of::<[CommandsRecord1061; 20]>() / size_of::<CommandsRecord1061>()) as i32))
        {
            {
                if (((*(&raw mut editor_keys as *mut CommandsRecord1061).offset(i as isize)).mask
                    & views)
                    == 0
                    || (i
                        == ((size_of::<[CommandsRecord1061; 20]>()
                            / size_of::<CommandsRecord1061>()) as i32)
                            - 1
                        && !is(
                            app.prefs,
                            c"hotkeyPreset".as_ptr().cast_mut(),
                            c"classic".as_ptr().cast_mut(),
                        )))
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let row: *mut Json = list_row(
                    (*d).rows,
                    (*(&raw mut editor_keys as *mut CommandsRecord1061).offset(i as isize)).label,
                    null_mut::<i8>(),
                );
                setstr(
                    row,
                    c"keys".as_ptr().cast_mut(),
                    (*(&raw mut editor_keys as *mut CommandsRecord1061).offset(i as isize)).keys,
                );
                setstr(
                    row,
                    c"scope".as_ptr().cast_mut(),
                    if (*(&raw mut editor_keys as *mut CommandsRecord1061).offset(i as isize)).mask
                        == 2u32
                    {
                        c"3D".as_ptr().cast_mut()
                    } else {
                        c"Plan".as_ptr().cast_mut()
                    },
                );
                setstr(
                    row,
                    c"path".as_ptr().cast_mut(),
                    (*(&raw mut editor_keys as *mut CommandsRecord1061).offset(i as isize)).group,
                );
            }
            i += 1;
        }
    }
    fill_key_list(h, d, selected0);
}

unsafe fn key_button(h: *mut c_void, d: *mut KeyDialog, cmd: i32) {
    let a: *mut Json = key_action(key_row(h, d));
    let mut changed0: bool = false;
    if cmd == 16 {
        if native_prompt(
            h,
            wide_ptr!("Restore all default keyboard shortcuts?"),
            wide_ptr!("Keyboard Shortcuts"),
            ((32 | 4) | 256) as u32,
        ) == 6
        {
            changed0 = save_hotkeys(h, null_mut::<Json>());
        }
    } else if !a.is_null() && cmd == 15 {
        let map: *mut Json = hotkey_map();
        unset(map, id(a));
        changed0 = save_hotkeys(h, map);
    } else if !a.is_null() && cmd == 14 {
        changed0 = edit_shortcut(h, a);
    }
    if changed0 {
        key_rows(h, d, a);
    }
}

unsafe extern "C" fn key_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut KeyDialog = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut KeyDialog);
    if msg == 272u32 {
        static mut anchors: [DialogAnchor; 10] = unsafe {
            [
                DialogAnchor {
                    id: 11,
                    flags: GROW_X,
                },
                DialogAnchor {
                    id: 12,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 13,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 10,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 14,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 15,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 16,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 17,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 18,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 1,
                    flags: MOVE_X | MOVE_Y,
                },
            ]
        };
        d = lp as *mut KeyDialog;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        init_dialog_layout(
            h,
            &raw mut (*d).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 10]>() / size_of::<DialogAnchor>()) as i32),
        );
        SendDlgItemMessageW(h, 11, 197u32, 255u64, 0i64);
        SendDlgItemMessageW(
            h,
            11,
            (5376 + 1) as u32,
            1u64,
            wide_ptr!("Find a shortcut, command or menu") as i64,
        );
        let list: *mut c_void = GetDlgItem(h, 10);
        let combo: *mut c_void = GetDlgItem(h, 12);
        ((SendMessageW(combo, 323u32, 0u64, wide_ptr!("All views") as i64) as u32) as i32);
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[i32; 4]>() / size_of::<i32>()) as i32)) {
                {
                    let mut title: [u16; 48] = [0; 48];
                    wide(
                        &raw mut title as *mut u16,
                        ((size_of::<[u16; 48]>() / size_of::<u16>()) as i32),
                        *(&raw mut key_view_labels as *mut *mut i8).offset(i as isize),
                    );
                    ((SendMessageW(combo, 323u32, 0u64, (&raw mut title as *mut u16) as i64) as u32)
                        as i32);
                }
                i += 1;
            }
        }
        ((SendMessageW(combo, 334u32, 0u64, 0i64) as u32) as i32);
        (SendMessageW(
            list,
            (4096 + 54) as u32,
            0u64,
            (((32 | 65536) | 16384) | 16) as i64,
        ) as u32);
        let mut bounds: tagRECT = zeroed::<tagRECT>();
        GetClientRect(list, &raw mut bounds);
        static mut widths: [i32; 4] = unsafe { [37, 22, 17, 24] };
        static mut headings: [*mut u16; 4] = unsafe {
            [
                wide_ptr!("Command"),
                wide_ptr!("Shortcut"),
                wide_ptr!("View"),
                wide_ptr!("Menu or group"),
            ]
        };
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut u16; 4]>() / size_of::<*mut u16>()) as i32)) {
                {
                    let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
                        mask: (4 | 2) as u32,
                        cx: ((bounds.right
                            - GetSystemMetricsForDpi(2, window_dpi(h) as u32)
                            - ui_px(4))
                            * (*(&raw mut widths as *mut i32).offset(i as isize)))
                            / 100,
                        pszText: *(&raw mut headings as *mut *mut u16).offset(i as isize),
                        ..zeroed()
                    };
                    (SendMessageW(list, (4096 + 97) as u32, i as u64, &raw mut col as i64) as i32);
                }
                i += 1;
            }
        }
        key_rows(h, d, null_mut::<Json>());
        SetFocus(GetDlgItem(h, 11));
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*d).layout, msg, wp, lp) {
        return 1i64;
    }
    if msg == 78u32 && wp == 10u64 && !(*d).filling {
        let note: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*note).code == (-101i32 as u32) {
            key_detail(h, d);
        } else if (*note).code == (-4i32 as u32)
            || ((*note).code == (-3i32 as u32) && (*(lp as *mut tagNMITEMACTIVATE)).iItem >= 0)
        {
            key_button(h, d, 14);
        } else if (*note).code == (-108i32 as u32) {
            let col: i32 = (*(lp as *mut tagNMLISTVIEW)).iSubItem;
            if (col < 0 || col >= ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                return 0i64;
            }
            (*d).reverse = (*d).sort == col && !(*d).reverse;
            (*d).sort = col;
            (SendMessageW(
                (*note).hwndFrom,
                (4096 + 48) as u32,
                (d as i64) as u64,
                (compare_keys as *mut c_void) as i64,
            ) as i32);
            let i: i32 = (SendMessageW(
                (*note).hwndFrom,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32);
            if i >= 0 {
                (SendMessageW(
                    (*note).hwndFrom,
                    (4096 + 19) as u32,
                    i as u64,
                    (((((((0u64 & 65535u64) as u16) as u32)
                        | ((((0u64 & 65535u64) as u16) as u32) << 16))
                        as i32) as u32) as i64),
                ) as i32);
            }
        } else {
            return 0i64;
        }
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let code: i32 = ((wp & 65535u64) as u16) as i32;
    let notify: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    if code == 2 || code == 1 {
        EndDialog(h, code as i64);
    } else if code == 12 && notify == 1 {
        key_rows(h, d, key_action(key_row(h, d)));
    } else if (code == 11 && notify == 768) || (code == 13 && notify == 0) {
        fill_key_list(h, d, key_action(key_row(h, d)));
    } else if code >= 14 && code <= 16 && notify == 0 {
        key_button(h, d, code);
    } else {
        return 0i64;
    }
    return 1i64;
}

#[no_mangle]
pub unsafe extern "C" fn shortcut_editor() {
    let mut d: KeyDialog = KeyDialog {
        sort: -1i32,
        ..zeroed()
    };
    native_dialog(
        app.instance,
        (221u16 as u64) as *mut u16,
        app.main,
        key_proc as *mut c_void,
        &raw mut d as i64,
    );
    drop(d.rows);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ToolChoice {
    pub tool: i32,
    pub variant: i32,
    pub item: i32,
    pub style: i32,
    pub stair: i32,
    pub closed: bool,
    pub finish: *mut c_void,
    pub defaults: *mut Json,
    pub angle: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct ToolStack {
    pub entry: [ToolChoice; 100],
    pub n: i32,
}
static mut previous_tools: ToolStack = unsafe { zeroed::<ToolStack>() };
static mut next_tools: ToolStack = unsafe { zeroed::<ToolStack>() };
static mut restoring_tool: bool = unsafe { false };
static mut activating_variant: i32 = unsafe { 0 };
static mut active_item: i32 = unsafe { (-1i32) };
unsafe fn item_index(key: *mut i8, o: *mut Json) -> i32 {
    if !o.is_null() {
        let list: *mut Json = get(app.lib.data, key);
        {
            let mut i: i32 = 0;
            while i < count(list) {
                if at(list, i) == o {
                    return i;
                }
                i += 1;
            }
        }
    }
    return -1i32;
}

unsafe fn edit_variant(cmd: i32) -> bool {
    'cases1: {
        match cmd {
            CAD_PICK | CAD_BREAK | CAD_TRIM | CAD_EXTEND | CAD_JOIN | CAD_FILLET | CAD_CHAMFER
            | CAD_STRETCH | JOIN_ROOFS | ROOF_JOIN_TOOL | NOTE_ADD_LEADER | WALK_KEY_ADD
            | WALK_KEY_DELETE => {
                return true;
            }
            _ => {}
        }
    }
    return false;
}

unsafe fn tool_choice() -> ToolChoice {
    if (edit_variant(app.variant) as i32) != 0 || app.edit_mode != 0 {
        return ToolChoice {
            tool: SELECT_TOOL,
            item: -1i32,
            style: -1i32,
            ..zeroed()
        };
    }
    let mut c: ToolChoice = ToolChoice {
        tool: app.tool,
        variant: app.variant,
        item: active_item,
        style: item_index(c"styles".as_ptr().cast_mut(), app.style),
        stair: app.stair_kind,
        closed: app.sketch_closed,
        finish: app.sketch_done,
        defaults: null_mut::<Json>(),
        angle: app.placement_angle,
    };
    if !app.tool_options.is_null() {
        let mut names: [*mut i8; 10] = [
            c"width".as_ptr().cast_mut(),
            c"by".as_ptr().cast_mut(),
            c"sides".as_ptr().cast_mut(),
            c"size".as_ptr().cast_mut(),
            c"render".as_ptr().cast_mut(),
            c"profile".as_ptr().cast_mut(),
            c"def".as_ptr().cast_mut(),
            c"height".as_ptr().cast_mut(),
            c"sill".as_ptr().cast_mut(),
            c"library".as_ptr().cast_mut(),
        ];
        c.defaults = node(OBJECT);
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 10]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let o: *mut Json = get(
                        app.tool_options,
                        *(&raw mut names as *mut *mut i8).offset(i as isize),
                    );
                    if !o.is_null() && ((*o).kind == STRING || (*o).kind == NUMBER) {
                        put(
                            c.defaults,
                            *(&raw mut names as *mut *mut i8).offset(i as isize),
                            copy(o),
                        );
                    }
                }
                i += 1;
            }
        }
    }
    return c;
}

unsafe fn clear_tools(s: *mut ToolStack) {
    while (*s).n != 0 {
        drop(
            (*(&raw mut (*s).entry as *mut ToolChoice).offset({
                let place = &raw mut (*s).n;
                *place -= 1;
                *place
            } as isize))
            .defaults,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn reset_tool_history() {
    clear_tools(&raw mut previous_tools);
    clear_tools(&raw mut next_tools);
    app.have_click = false;
}

unsafe fn push_tool(s: *mut ToolStack, c: ToolChoice) {
    if ((*s).n == ((size_of::<[ToolChoice; 100]>() / size_of::<ToolChoice>()) as i32)) {
        drop((*(&raw mut (*s).entry as *mut ToolChoice).offset(0isize)).defaults);
        memmove(
            (&raw mut (*s).entry as *mut ToolChoice) as *mut c_void,
            (&raw mut (*s).entry as *mut ToolChoice).offset(1isize) as *mut c_void,
            (({
                let place = &raw mut (*s).n;
                *place -= 1;
                *place
            } as usize)
                * size_of::<ToolChoice>()),
        );
    }
    (*(&raw mut (*s).entry as *mut ToolChoice).offset({
        let place = &raw mut (*s).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = c;
}

#[no_mangle]
pub unsafe extern "C" fn choose_placement_item(item: *mut Json) {
    let index: i32 = item_index(c"items".as_ptr().cast_mut(), item);
    if app.tool == PLACE && index >= 0 && item != app.item {
        active_item = index;
        app.item = item;
        if app.variant == STRUCT_COLUMN || app.variant == STRUCT_SOFFIT {
            (*(&raw mut app.structure_items as *mut *mut Json)
                .offset(((app.variant == STRUCT_SOFFIT) as i32) as isize)) = item;
        }
        unset(app.tool_options, c"width".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn activate_tool(base: i32) {
    if !restoring_tool
        && !app.resume_tool
        && app.tool >= SELECT_TOOL
        && app.tool < END_TOOLS
        && !edit_variant(activating_variant)
    {
        let c: ToolChoice = tool_choice();
        if c.tool != base || c.variant != activating_variant {
            push_tool(&raw mut previous_tools, c);
            clear_tools(&raw mut next_tools);
        } else {
            drop(c.defaults);
        }
    }
    active_item = if base == PLACE {
        item_index(c"items".as_ptr().cast_mut(), app.item)
    } else {
        (-1i32)
    };
    cancel_drag();
    if solar_drag(app.mouse_nav) {
        nav_reset();
    }
    reset_variant();
    app.tool = base;
    app.stair_kind = 0;
    app.style = null_mut::<Json>();
    if base != SELECT_TOOL {
        select_one(null_mut::<Json>());
    }
}

unsafe fn step_tool(forward: bool) -> bool {
    let from: *mut ToolStack = if (forward as i32) != 0 {
        (&raw mut next_tools)
    } else {
        (&raw mut previous_tools)
    };
    let to: *mut ToolStack = if (forward as i32) != 0 {
        (&raw mut previous_tools)
    } else {
        (&raw mut next_tools)
    };
    'cycle1: while (*from).n != 0 {
        let c: ToolChoice = *(&raw mut (*from).entry as *mut ToolChoice).offset({
            let place = &raw mut (*from).n;
            *place -= 1;
            *place
        } as isize);
        let item: *mut Json = at(get(app.lib.data, c"items".as_ptr().cast_mut()), c.item);
        if (c.tool == app.tool && c.variant == app.variant)
            || (c.tool == PLACE && item.is_null())
            || (c.variant == CAD_INSERT_BLOCK
                && find_id(
                    get(plan(), c"cadBlockDefs".as_ptr().cast_mut()),
                    text(c.defaults, c"def".as_ptr().cast_mut()),
                )
                .is_null())
        {
            drop(c.defaults);
            {
                continue 'cycle1;
            }
        }
        if !app.resume_tool {
            push_tool(to, tool_choice());
        }
        restoring_tool = true;
        if c.tool == PLACE {
            app.item = item;
        }
        set_tool(c.tool);
        app.stair_kind = c.stair;
        app.style = at(get(app.lib.data, c"styles".as_ptr().cast_mut()), c.style);
        app.variant = c.variant;
        app.tool_options = c.defaults;
        app.placement_angle = c.angle;
        app.sketch_closed = c.closed;
        app.sketch_done = c.finish;
        sync_device_placement();
        restoring_tool = false;
        update_ui();
        redraw();
        return true;
    }
    return false;
}

unsafe fn temporary_mode(mode: i32) -> bool {
    return mode == POSITION_PASTE || mode == ZOOM_REGION || mode == PAN_TOOL;
}

#[no_mangle]
pub unsafe extern "C" fn edit_mode(mode: i32) {
    if mode == 0 && (app.resume_tool as i32) != 0 && (step_tool(false) as i32) != 0 {
        return;
    }
    let resume: bool = (temporary_mode(mode) as i32) != 0
        && (if (temporary_mode(app.edit_mode) as i32) != 0 {
            (app.resume_tool as i32)
        } else {
            ((app.edit_mode == 0
                && !edit_variant(app.variant)
                && (app.tool != SELECT_TOOL || app.variant != 0)) as i32)
        }) != 0;
    if mode != 0 && (app.tool != SELECT_TOOL || app.variant != 0) {
        set_tool(SELECT_TOOL);
    } else {
        cancel_drag();
    }
    app.edit_mode = mode;
    app.edit_step = 0;
    app.resume_tool = resume;
    app.paste.placed = false;
    update_ui();
    redraw();
    if !app.canvas.is_null() {
        SetFocus(app.canvas);
    }
}

#[no_mangle]
pub unsafe extern "C" fn plane_pending() -> bool {
    return (app.variant == CEILING_PLANE
        || app.variant == ROOF_PLANE
        || app.variant == GABLE_LINE)
        && (!get(app.tool_options, c"a".as_ptr().cast_mut()).is_null()
            || !get(app.tool_options, c"firstPt".as_ptr().cast_mut()).is_null());
}

#[no_mangle]
pub unsafe extern "C" fn tool_escape(forward: bool) -> bool {
    if temporary_mode(app.edit_mode) {
        edit_mode(0);
        return true;
    }
    if walk_draft_key(27) {
        return true;
    }
    if app.variant == NOTE_NORTH
        && !get(app.tool_options, c"a".as_ptr().cast_mut()).is_null()
        && app.drag == 0
    {
        let at0: V = pt(app.tool_options, c"a".as_ptr().cast_mut());
        unset(app.tool_options, c"a".as_ptr().cast_mut());
        note_draw(at0, at0);
        cancel_drag();
    } else if (app.variant == NOTE_LABEL
        && !get(app.tool_options, c"a".as_ptr().cast_mut()).is_null())
        || app.copy_mode != 0
        || app.edit_mode != 0
        || app.drag != 0
        || (app.chain as i32) != 0
        || (app.bending as i32) != 0
        || !app.wire.is_null()
    {
        cancel_drag();
    } else if edit_variant(app.variant) {
        set_tool(SELECT_TOOL);
    } else if plane_pending() {
        unset(app.tool_options, c"firstPt".as_ptr().cast_mut());
        unset(app.tool_options, c"a".as_ptr().cast_mut());
        unset(app.tool_options, c"b".as_ptr().cast_mut());
    } else if !app.sel.is_null() {
        select_one(null_mut::<Json>());
    } else if app.view == PLAN_VIEW && (step_tool(forward) as i32) != 0 {
        return true;
    } else if app.tool != SELECT_TOOL || app.variant != 0 {
        set_tool(SELECT_TOOL);
    } else {
        return false;
    }
    update_ui();
    redraw();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn reset_variant() {
    drop(app.arc_track);
    app.arc_track = null_mut::<Json>();
    drop(app.sketch);
    app.sketch = null_mut::<Json>();
    app.sketch_done = null_mut::<c_void>();
    drop(app.tool_options);
    app.tool_options = null_mut::<Json>();
    app.variant = 0;
    app.corner_hover = false;
    app.placement_angle = 0.0f64;
    app.bending = false;
}

#[no_mangle]
pub unsafe extern "C" fn start_variant(base: i32, cmd: i32, options: *mut Json) {
    activating_variant = cmd;
    set_tool(base);
    activating_variant = 0;
    app.variant = cmd;
    app.tool_options = options;
    snprintf(
        &raw mut app.action as *mut i8,
        size_of::<[i8; 128]>(),
        c"%s".as_ptr().cast_mut(),
        action_name(cmd),
    );
    update_ui();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn extra_command(cmd: i32) -> bool {
    if layer_command(cmd) {
        return true;
    }
    if layout_command(cmd) {
        return true;
    }
    if schedule_command(cmd) {
        return true;
    }
    if costs_command(cmd) {
        return true;
    }
    if render_command(cmd) {
        return true;
    }
    if solar_command(cmd) {
        return true;
    }
    if vr_command(cmd) {
        return true;
    }
    if walk_command(cmd) {
        return true;
    }
    if nav_command(cmd) {
        return true;
    }
    if camera_command(cmd) {
        return true;
    }
    if dim_command(cmd) {
        return true;
    }
    if note_command(cmd) {
        return true;
    }
    if cad_command(cmd) {
        return true;
    }
    if plant_command(cmd) {
        return true;
    }
    if site_command(cmd) {
        return true;
    }
    if survey_command(cmd) {
        return true;
    }
    if mep_command(cmd) {
        return true;
    }
    if lighting_command(cmd) {
        return true;
    }
    if electrical_command(cmd) {
        return true;
    }
    if molding_command(cmd) {
        return true;
    }
    if fixture_command(cmd) {
        return true;
    }
    if cabinet_command(cmd) {
        return true;
    }
    if painter_command(cmd) {
        return true;
    }
    if material_command(cmd) {
        return true;
    }
    if frame_command(cmd) {
        return true;
    }
    if deck_command(cmd) {
        return true;
    }
    if stair_command(cmd) {
        return true;
    }
    if structure_command(cmd) {
        return true;
    }
    if roof_command(cmd) {
        return true;
    }
    if foundation_command(cmd) {
        return true;
    }
    if level_command(cmd) {
        return true;
    }
    if room_command(cmd) {
        return true;
    }
    if opening_command(cmd) {
        return true;
    }
    return wall_command(cmd);
}

#[no_mangle]
pub unsafe extern "C" fn extra_draw(a: V, b: V) -> bool {
    if camera_draw(a, b) {
        return true;
    }
    if dim_draw(a, b) {
        return true;
    }
    if note_draw(a, b) {
        return true;
    }
    if cad_draw(a, b) {
        return true;
    }
    if site_draw(a, b) {
        return true;
    }
    if molding_draw(a, b) {
        return true;
    }
    if cabinet_draw(a, b) {
        return true;
    }
    if frame_draw(a, b) {
        return true;
    }
    if deck_draw(a, b) {
        return true;
    }
    if stair_draw(a, b) {
        return true;
    }
    if roof_draw(a, b) {
        return true;
    }
    return wall_draw(a, b);
}

#[no_mangle]
pub unsafe extern "C" fn extra_click(p: V) -> bool {
    if plane_pending() {
        if !get(app.tool_options, c"firstPt".as_ptr().cast_mut()).is_null() {
            return roof_draw(pt(app.tool_options, c"firstPt".as_ptr().cast_mut()), p);
        }
        if app.variant == CEILING_PLANE {
            return place_ceiling_plane(p);
        }
    }
    if solar_click(p) {
        return true;
    }
    if walk_key_click(p) {
        return true;
    }
    if dim_click(p) {
        return true;
    }
    if note_click(p) {
        return true;
    }
    if cad_click(p) {
        return true;
    }
    if site_click(p) {
        return true;
    }
    if survey_click(p) {
        return true;
    }
    if electrical_click(p) {
        return true;
    }
    if molding_click(p) {
        return true;
    }
    if paint_click(p) {
        return true;
    }
    if frame_click(p) {
        return true;
    }
    if roof_click(p) {
        return true;
    }
    if foundation_click(p) {
        return true;
    }
    return wall_click(p);
}

/// Object commands follow the built-in commands in catalog order. Use the
/// loaded count so new collections are available to menus and shortcuts.
#[inline]
pub unsafe fn is_library_command(cmd: i32) -> bool {
    cmd >= LIBRARY_ITEM
        && cmd - LIBRARY_ITEM < count(get(app.lib.data, c"items".as_ptr().cast_mut()))
}
