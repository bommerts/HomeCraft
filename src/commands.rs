use crate::*;
use std::ffi::CStr;

// Some commands have several names. Keep the original order for lookup in both directions.
static BINDINGS: &[(&CStr, i32)] = &[
    (c"@EXIT_APP", EXIT_APP),
    (c"@RECOVER", RECOVER),
    (c"@IMPORT_PROFILE", IMPORT_PROFILE),
    (c"@DWG_FILE", DWG_FILE),
    (c"@DWG_ALL_FILE", DWG_ALL_FILE),
    (c"@OBJ_FILE", OBJ_FILE),
    (c"@GLB_FILE", GLB_FILE),
    (c"@GLTF_FILE", GLTF_FILE),
    (c"@USDZ_FILE", USDZ_FILE),
    (c"@DAE_FILE", DAE_FILE),
    (c"@STUDIO_FILE", STUDIO_FILE),
    (c"@STL_FILE", STL_FILE),
    (c"@TRACE_FILE", TRACE_FILE),
    (c"@ORBIT_FILE", ORBIT_FILE),
    (c"@CSV_FILE", CSV_FILE),
    (c"@EDIT_SEARCH", EDIT_SEARCH),
    (c"@ACTION_HISTORY", ACTION_HISTORY),
    (c"@ROTATE_ITEM", ROTATE_ITEM),
    (c"@MIRROR", MIRROR),
    (c"@ROOM_BOUNDARY", ROOM_BOUNDARY),
    (c"@STAIR_DOWN", STAIR_DOWN),
    (c"@STAIR_DEFAULTS", STAIR_DEFAULTS),
    (c"@DECK_DETAILS", DECK_DETAILS),
    (c"@FRAME_LEVEL", FRAME_LEVEL),
    (c"@FRAME_HEADERS", FRAME_HEADERS),
    (c"@FRAME_KEEP", FRAME_KEEP),
    (c"@CAB_FRONTS", CAB_FRONTS),
    (c"@CAB_RESET", CAB_RESET),
    (c"@MOLD_COVERINGS", MOLD_COVERINGS),
    (c"@OPENING_DEFAULTS", OPENING_DEFAULTS),
    (c"@FX_LAND", FX_LAND),
    (c"@FX_REPORT", FX_REPORT),
    (c"@SITE_UNDO_POINT", SITE_UNDO_POINT),
    (c"@PLANT_SCHEDULE", PLANT_SCHEDULE),
    (c"@PLANT_DEFAULTS", PLANT_DEFAULTS),
    (c"@NOTE_ADD_LEADER", NOTE_ADD_LEADER),
    (c"@NOTE_CLEAR_LEADERS", NOTE_CLEAR_LEADERS),
    (c"@NOTE_STYLES", NOTE_STYLES),
    (c"@NOTE_DEFAULTS", NOTE_DEFAULTS),
    (c"@CAD_SPLIT_LINES", CAD_SPLIT_LINES),
    (c"@CAD_TERRAIN", CAD_TERRAIN),
    (c"@CAD_DEFAULTS", CAD_DEFAULTS),
    (c"@NEW_LAYER", NEW_LAYER),
    (c"@MANAGE_LAYERS", MANAGE_LAYERS),
    (c"@LAYER_PRESETS", LAYER_PRESETS),
    (c"@MAT_CATALOG", MAT_CATALOG),
    (c"@MAT_KEEP", MAT_KEEP),
    (c"@MAT_OPTIONS", MAT_OPTIONS),
    (c"@PATH_FROM_CAD", PATH_FROM_CAD),
    (c"@LOAD_CAMERA", LOAD_CAMERA),
    (c"@TOGGLE_SIDE", TOGGLE_SIDE),
    (c"edit.deleteObjects", DELETE_OBJECTS),
    (c"view.lineWeights", SHOW_LINE_WEIGHTS),
    (c"window.showInProjectBrowser", VIEW_PROJECT),
    (c"materials.copySelected", MAT_DUPLICATE),
    (c"materials.useDefault", MAT_RESTORE),
    (c"edit.replaceFromLibrary", REPLACE_LIBRARY),
    (c"file.autoArchives", AUTO_ARCHIVES),
    (c"window.swap", VIEW_SWAP),
    (c"window.nextTab", VIEW_NEXT),
    (c"window.prevTab", VIEW_PREVIOUS),
    (c"window.tabWindows", VIEW_TABS),
    (c"window.tileH", VIEW_HORIZONTAL),
    (c"window.tileV", VIEW_VERTICAL),
    (c"window.view1", VIEW_FIRST + 0),
    (c"window.view2", VIEW_FIRST + 1),
    (c"window.view3", VIEW_FIRST + 2),
    (c"window.view4", VIEW_FIRST + 3),
    (c"window.view5", VIEW_FIRST + 4),
    (c"window.view6", VIEW_FIRST + 5),
    (c"window.view7", VIEW_FIRST + 6),
    (c"window.view8", VIEW_FIRST + 7),
    (c"window.moreWindows", VIEW_MORE),
    (c"window.closeView", VIEW_CLOSE),
    (c"window.closeAll3d", VIEW_CLOSE_3D),
    (c"window.closeAll", VIEW_CLOSE_ALL),
    (c"window.side.library-browser", DOCK_FIRST + 0),
    (c"window.side.materials", DOCK_FIRST + 1),
    (c"window.side.layers", DOCK_FIRST + 2),
    (c"window.side.project-browser", DOCK_FIRST + 3),
    (c"window.side.tool-palette", DOCK_FIRST + 4),
    (c"window.side.properties", DOCK_FIRST + 5),
    (c"window.side.action-history", DOCK_FIRST + 6),
    (c"window.side.walkthrough-preview", DOCK_FIRST + 7),
    (c"window.side.cameras", DOCK_FIRST + 8),
    (c"window.side.estimate", DOCK_FIRST + 9),
    (c"window.side.library", DOCK_FIRST + 10),
    (c"window.side.openings-library", DOCK_FIRST + 11),
    (c"window.restoreSideWindows", DOCK_RESTORE),
    (c"layout.sendToLayout", LY_SEND),
    (c"layout.draw.text", LY_TEXT),
    (c"layout.draw.callout", LY_CALLOUT),
    (c"layout.draw.dim", LY_DIM),
    (c"layout.draw.line", LY_LINE),
    (c"layout.draw.arrow", LY_ARROW),
    (c"layout.draw.rect", LY_RECT),
    (c"layout.draw.circle", LY_CIRCLE),
    (c"layout.draw.cloud", LY_CLOUD),
    (c"layout.draw.pageTable", LY_PAGES),
    (c"layout.draw.revisionTable", LY_REVISIONS),
    (c"layout.zoomIn", LY_ZOOM_IN),
    (c"layout.zoomOut", LY_ZOOM_OUT),
    (c"layout.fitSheet", LY_FIT),
    (c"layout.addImage", LY_IMAGE),
    (c"view.drawingSheet", LY_OUTLINE),
    (c"file.newLayout", LY_NEW),
    (c"layout.exportPlanPdf", LY_PLAN_PDF),
    (c"layout.exportSheetPdf", LY_SHEET_PDF),
    (c"file.printPreview", LY_PREVIEW),
    (c"file.drawingSheetSetup", LY_SETUP),
    (c"layout.newSheet", LY_AFTER),
    (c"layout.insertBefore", LY_BEFORE),
    (c"layout.duplicateSheet", LY_COPY),
    (c"layout.deleteSheet", LY_DELETE),
    (c"layout.exchangePrev", LY_UP),
    (c"layout.exchangeNext", LY_DOWN),
    (c"layout.changePage", LY_CHANGE),
    (c"layout.renumber", LY_RENUMBER),
    (c"layout.defaultSheets", LY_DEFAULTS),
    (c"layout.editTitleBlock", LY_TITLE),
    (c"layout.masterPage", LY_MASTER),
    (c"layout.displayOptions", LY_DISPLAY),
    (c"layout.addPlan", LY_PLAN),
    (c"layout.add3d", LY_3D),
    (c"layout.addElevation", LY_ELEVATION),
    (c"layout.addSchedule", LY_SCHEDULE),
    (c"layout.refresh3d", LY_UPDATE),
    (c"layout.updateLive", LY_LIVE),
    (c"layout.updatePlotLines", LY_PLOTS),
    (c"layout.addRevision", LY_REVISION),
    (c"layout.prevSheet", LY_PREV),
    (c"layout.nextSheet", LY_NEXT),
    (c"file.sample", SAMPLE_HOUSE),
    (c"schedules.open", SCHEDULES),
    (c"schedules.door", SCHED_DOOR),
    (c"schedules.window", SCHED_WINDOW),
    (c"schedules.roomFinish", SCHED_FINISH),
    (c"schedules.wall", SCHED_WALL),
    (c"schedules.note", SCHED_NOTE),
    (c"estimating.floor", COST_FLOOR),
    (c"estimating.selection", COST_SELECTED),
    (c"estimating.room", COST_ROOM),
    (c"estimating.prices", COST_MASTER),
    (c"estimating.settings", COST_MANAGE),
    (c"estimating.report", COST_REPORT),
    (c"estimating.fromMaster", COST_PULL),
    (c"estimating.toMaster", COST_PUSH),
    (c"rendering.technique.pbr", R_PBR),
    (c"rendering.technique.glass", R_GLASS),
    (c"rendering.technique.technical", R_TECH),
    (c"rendering.technique.watercolor", R_WATER),
    (c"rendering.technique.handdrawn", R_HAND),
    (c"rendering.technique.duotone", R_DUO),
    (c"rendering.technique.next", R_NEXT),
    (c"rendering.technique.prev", R_PREV),
    (c"rendering.options", R_OPTIONS),
    (c"rendering.reflections", R_REFLECT),
    (c"rendering.depthCue", R_DEPTH),
    (c"rendering.slider", R_SLICE),
    (c"rendering.denoise", R_DENOISE),
    (c"rendering.backdrop.rotate", R_ROTATE),
    (c"rendering.handDrawnOnTop", R_EDGES),
    (c"rendering.ao", R_AO),
    (c"rendering.bloom", R_BLOOM),
    (c"rendering.sun.sky", R_SKY),
    (c"rendering.backdrop", R_BACKDROP),
    (c"rendering.importBackdrop", R_IMPORT),
    (c"rendering.saveImage", R_EXPORT),
    (c"rendering.showBar", R_BAR),
    (c"rendering.sun.dateTime", SUN_DATE),
    (c"rendering.sun.study", SUN_STUDY),
    (c"rendering.sun.images", SUN_IMAGES),
    (c"rendering.sun.now", SUN_NOW),
    (c"rendering.sun.toggle", SUN_ON),
    (c"rendering.sun.move", SUN_MOVE),
    (c"rendering.moon.move", MOON_MOVE),
    (c"rendering.sun.nightLights", SUN_NIGHT),
    (c"sunangle.makeShadow", SUN_SHAPE),
    (c"sunangle.deleteShadow", SUN_CLEAR),
    (c"cameras.vr", CAM_VR),
    (c"cameras.recordStart", WALK_RECORD),
    (c"cameras.recordPause", WALK_PAUSE),
    (c"cameras.recordStop", WALK_STOP_RECORD),
    (c"cameras.saveFrame", WALK_FRAME),
    (c"cameras.playPath", WALK_PLAY),
    (c"cameras.stopPlayback", WALK_STOP),
    (c"cameras.deleteKeyFrame", WALK_KEY_DELETE),
    (c"cameras.walkPreview", WALK_PREVIEW),
    (c"cameras.addKeyFrame", WALK_KEY_ADD),
    (c"view3d.tilt", NAV_TILT),
    (c"cad.export3dImage", IMAGE_3D),
    (c"view3d.orbit", NAV_ORBIT),
    (c"view3d.pan", NAV_PAN),
    (c"view3d.dolly", NAV_DOLLY),
    (c"view3d.mouseTilt", NAV_TILT),
    (c"view3d.centerOnPoint", NAV_CENTER),
    (c"view3d.focus", NAV_FOCUS),
    (c"view3d.focusSelected", NAV_SELECTION),
    (c"view3d.keyOrbit", KEY_ORBIT),
    (c"view3d.keyPan", KEY_PAN),
    (c"view3d.keyDolly", KEY_DOLLY),
    (c"view3d.keyTilt", KEY_TILT),
    (c"view3d.moveForward", NAV_FORWARD),
    (c"view3d.moveBack", NAV_BACK),
    (c"view3d.moveLeft", NAV_LEFT),
    (c"view3d.moveRight", NAV_RIGHT),
    (c"view3d.moveUp", NAV_UP),
    (c"view3d.moveDown", NAV_DOWN),
    (c"view3d.orbitIn", NAV_IN),
    (c"view3d.orbitOut", NAV_OUT),
    (c"view3d.orbitUp", NAV_ORBIT_UP),
    (c"view3d.orbitDown", NAV_ORBIT_DOWN),
    (c"view3d.orbitLeft", NAV_ORBIT_LEFT),
    (c"view3d.orbitRight", NAV_ORBIT_RIGHT),
    (c"view3d.tiltUp", NAV_TILT_UP),
    (c"view3d.tiltDown", NAV_TILT_DOWN),
    (c"view3d.turnLeft", NAV_TURN_LEFT),
    (c"view3d.turnRight", NAV_TURN_RIGHT),
    (c"view3d.spin", NAV_SPIN),
    (c"view3d.shadows", NAV_SHADOW),
    (c"view3d.hideFacingWalls", NAV_HIDE),
    (c"tools.captureView", NAV_CAPTURE),
    (c"view.axesFloating", AXES_FLOAT),
    (c"view.axesFixed", AXES_FIXED),
    (c"view.axesOrigin", AXES_ORIGIN),
    (c"camera", CAM_PLACE),
    (c"section", CAM_SECTION),
    (c"section-back-clipped", CAM_BACK_CLIP),
    (c"wall-elevation", CAM_WALL),
    (c"camera.openView", CAM_OPEN),
    (c"cameras.orthoOverview", CAM_ORTHO),
    (c"cameras.orthoFloorOverview", CAM_ORTHO_FLOOR),
    (c"cameras.elevationBack", CAM_BACK),
    (c"cameras.elevationLeft", CAM_LEFT),
    (c"cameras.elevationAll", CAM_ALL),
    (c"view.editActive", CAM_EDIT),
    (c"view.saveActive", CAM_SAVE),
    (c"cameras.resetSavedAll", CAM_RESET),
    (c"cameras.resetSavedPosition", CAM_POSITION),
    (c"cameras.showBar", CAM_BAR),
    (c"cameras.viewDefaults", CAM_DEFAULTS),
    (c"cameras.orbitalFromCamera", CAM_PATH),
    (c"annotate.autoInterior", DIM_AUTO_INSIDE),
    (c"annotate.deleteAutoDims", DIM_DELETE_AUTO),
    (c"annotate.deleteAllDims", DIM_DELETE_SHOWN),
    (c"annotate.tempDims", DIM_TEMP),
    (c"annotate.editExtensions", DIM_EXTENSIONS),
    (c"annotate.addText", DIM_TEXT),
    (c"annotate.markCenterline", DIM_MARK),
    (c"annotate.autoRoomDims", DIM_AUTO_ROOM),
    (c"dim-end-to-end", DIM_END),
    (c"dim-point-to-point", DIM_POINTS),
    (c"dim-interior", DIM_INTERIOR),
    (c"dim-baseline", DIM_BASELINE),
    (c"dim-running", DIM_RUNNING),
    (c"dim-centerline", DIM_CENTERLINE),
    (c"dim-angular", DIM_ANGLE),
    (c"dim-tape", DIM_TAPE),
    (c"annotate.noteTypes", NOTE_TYPES),
    (c"edit.findReplace", NOTE_FIND),
    (c"annotate.textMacros", NOTE_MACROS),
    (c"rich-text", NOTE_RICH),
    (c"leader-line", NOTE_LEADER),
    (c"callout", NOTE_CALLOUT),
    (c"marker", NOTE_MARK),
    (c"cad-point-marker", NOTE_POINT),
    (c"note", NOTE_FLAG),
    (c"note-schedule", NOTE_LIST),
    (c"label", NOTE_LABEL),
    (c"north-arrow", NOTE_NORTH),
    (c"revision-cloud", NOTE_CLOUD),
    (c"annotate.editTextInPlace", NOTE_INLINE),
    (c"cad.deleteTempPoints", CAD_CLEAR_POINTS),
    (c"cad.inputPoint", CAD_INPUT_POINT),
    (c"cad.inputLine", CAD_INPUT_LINE),
    (c"cad.inputArc", CAD_INPUT_ARC),
    (c"cad.arcMode.free", CAD_ARC_FREE),
    (c"cad.arcMode.center", CAD_ARC_CENTER),
    (c"cad.arcMode.startEndOn", CAD_ARC_THIRD),
    (c"cad.arcMode.tangent", CAD_ARC_TANGENT),
    (c"cad.arcMode.about", CAD_ARC_ABOUT),
    (c"cad.blockManagement", CAD_BLOCKS),
    (c"cad-line-arrow", CAD_ARROW),
    (c"cad-polyline", CAD_POLY),
    (c"cad-construction", CAD_GUIDE),
    (c"cad-spline", CAD_SPLINE),
    (c"cad-box", CAD_BOX),
    (c"cad-oval", CAD_OVAL),
    (c"cad-ellipse", CAD_ELLIPSE),
    (c"cad-circle-center", CAD_CIRCLE_RAD),
    (c"cad-point", CAD_POINT),
    (c"edit-stretch-cad", CAD_STRETCH),
    (c"edit-insert-cad-block", CAD_INSERT_BLOCK),
    (c"edit-cad-pick", CAD_PICK),
    (c"cad.makeBlock", CAD_MAKE_BLOCK),
    (c"cad.explodeBlock", CAD_EXPLODE),
    (c"cad.addBreak", CAD_BREAK),
    (c"cad.join", CAD_JOIN),
    (c"cad.fillet", CAD_FILLET),
    (c"cad.chamfer", CAD_CHAMFER),
    (c"cad.filletRadius", CAD_SET_RADIUS),
    (c"cad.trim", CAD_TRIM),
    (c"cad.extend", CAD_EXTEND),
    (c"cad.changeLineArc", CAD_LINE_ARC),
    (c"cad.closePolyline", CAD_CLOSE),
    (c"cad.simplify", CAD_SIMPLIFY),
    (c"cad.convertPolyline", CAD_CONVERT),
    (c"cad.offset", CAD_OFFSET),
    (c"cad.joinChains", CAD_JOIN_CHAINS),
    (c"plants.chooser", PLANT_CHOOSE),
    (c"plants.library", PLANT_LIBRARY),
    (c"plants.createImage", PLANT_IMAGE),
    (c"plants.growth", PLANT_GROW),
    (c"plants.hardinessZones", PLANT_ZONES),
    (c"site.showContours", SITE_CONTOURS),
    (c"site.deleteTerrain", SITE_DELETE),
    (c"site.propertyBearings", SITE_BEARINGS),
    (c"site.importTerrainData", SITE_IMPORT),
    (c"site-elev-spline", SITE_SPLINE),
    (c"site-elev-region", SITE_ELEVATION),
    (c"site-terrain-break", SITE_BREAK),
    (c"site-flat", SITE_FLAT),
    (c"site-raised", SITE_RAISED),
    (c"site-lowered", SITE_LOWERED),
    (c"site-hole", SITE_HOLE),
    (c"site-property-line", SITE_PROPERTY),
    (c"site-driveway-spline", SITE_DRIVE_CURVE),
    (c"site-driveway-polyline", SITE_DRIVE_LINE),
    (c"site-sidewalk-spline", SITE_WALK_CURVE),
    (c"site-sidewalk-polyline", SITE_WALK_LINE),
    (c"site-path", SITE_PATH),
    (c"site-feature-round", SITE_ROUND),
    (c"site-feature-kidney", SITE_KIDNEY),
    (c"site-garden-bed", SITE_BED),
    (c"site-garden-bed-round", SITE_BED_ROUND),
    (c"site-garden-bed-kidney", SITE_BED_KIDNEY),
    (c"site-grass", SITE_GRASS),
    (c"site-grass-round", SITE_GRASS_ROUND),
    (c"site-pond", SITE_POND),
    (c"site-pond-round", SITE_POND_ROUND),
    (c"site-pond-kidney", SITE_POND_KIDNEY),
    (c"site-stepping", SITE_STEP),
    (c"site-stepping-round", SITE_STEP_ROUND),
    (c"site-fence", SITE_FENCE),
    (c"site-terrain-wall", SITE_WALL),
    (c"site-terrain-wall-spline", SITE_WALL_CURVE),
    (c"site-retaining-wall", SITE_RETAIN),
    (c"site-retaining-wall-curved", SITE_RETAIN_CURVE),
    (c"site-terrain-curb", SITE_CURB),
    (c"site-terrain-curb-spline", SITE_CURB_CURVE),
    (c"site.placeRefPoint", SITE_SET_REF),
    (c"site.removeRefPoint", SITE_DEL_REF),
    (c"site.holesAroundBuildings", SITE_CUT_HOUSE),
    (c"plumbing.draw.vent", PIPE_VENT),
    (c"plumbing.draw.gas", PIPE_GAS),
    (c"hvac.draw.return-duct", DUCT_RETURN),
    (c"hvac.draw.flex-duct", DUCT_FLEX),
    (c"plumbing.connect", PIPE_CONNECT),
    (c"hvac.connect", DUCT_CONNECT),
    (c"plumbing.removeAuto", MEP_REMOVE),
    (c"plumbing.defaults", MEP_DEFAULTS),
    (c"plumbing.schedule", PIPE_SCHEDULE),
    (c"hvac.schedule", DUCT_SCHEDULE),
    (c"plumbing.show3d", PIPE_SHOW),
    (c"hvac.show3d", DUCT_SHOW),
    (c"mep.xray", MEP_XRAY),
    (c"electrical.interiorLights", EL_MASTER),
    (c"electrical.autoOutlets", EL_AUTO_OUTLET),
    (c"electrical.autoOutletsFloor", EL_FLOOR_OUTLETS),
    (c"electrical.autoLights", EL_AUTO_LIGHT),
    (c"electrical.lightsOn", EL_ON),
    (c"electrical.lightsOff", EL_OFF),
    (c"electrical.deleteWiring", EL_DELETE),
    (c"electrical.schedule", EL_SCHEDULE),
    (c"electrical.adjustLights", EL_ADJUST),
    (c"outlet", EL_OUTLET),
    (c"outlet-gfci", EL_GFCI),
    (c"outlet-220", EL_220),
    (c"switch", EL_SWITCH),
    (c"light", EL_LIGHT),
    (c"add-light", EL_ADD_LIGHT),
    (c"electrical.toGfci", EL_TO_GFCI),
    (c"electrical.to110", EL_TO_110),
    (c"electrical.adjustBrightness", EL_BRIGHTNESS),
    (c"electrical.lightSetFromSelection", EL_LIGHT_SET),
    (c"electrical.setDefault", EL_SET_DEFAULT),
    (c"electrical.resetCurvature", EL_RESET_BOW),
    (c"moldings.autoCornerBoards", TRIM_BOARDS),
    (c"moldings.autoQuoins", TRIM_QUOINS),
    (c"moldings.defaults", MOLD_DEFAULTS),
    (c"moldings.editSelected", MOLD_ROOMS),
    (c"moldings.resetSelected", MOLD_RESET),
    (c"moldings.report", MOLD_REPORT),
    (c"moldings.line", MOLD_LINE),
    (c"moldings.polyline", MOLD_PATH),
    (c"moldings.cornerBoards", TRIM_BOARD),
    (c"moldings.quoins", TRIM_QUOIN),
    (c"moldings.replace", MOLD_REPLACE),
    (c"moldings.makeRoomPolyline", MOLD_ROOM_PATH),
    (c"fixtures.library.appliances", FX_APPLIANCES),
    (c"fixtures.library.plumbing-fixtures", FX_PLUMBING),
    (c"fixtures.library.fireplaces", FX_FIREPLACES),
    (c"cabinets.defaults", CAB_DEFAULTS),
    (c"cabinets.schedule", CAB_SCHEDULE),
    (c"cabinets.library", CAB_LIBRARY),
    (c"custom-countertop", COUNTER_DRAW),
    (c"counter-hole", COUNTER_HOLE),
    (c"custom-backsplash", SPLASH_DRAW),
    (c"cabinet-base", CAB_BASE),
    (c"cabinet-wall", CAB_WALL),
    (c"cabinet-tall", CAB_TALL),
    (c"cabinet-island", CAB_ISLAND),
    (c"cabinet-vanity", CAB_VANITY),
    (c"cabinet-filler", CAB_FILLER),
    (c"wall-filler", CAB_WALL_FILLER),
    (c"tall-filler", CAB_TALL_FILLER),
    (c"shelf", CAB_SHELF),
    (c"partition", CAB_PARTITION),
    (c"cabinets.generateCountertop", CAB_GENERATE),
    (c"cabinets.openDoors", CAB_OPEN_DOORS),
    (c"cabinets.closeDoors", CAB_CLOSE_DOORS),
    (c"cabinets.openDrawers", CAB_OPEN_DRAWERS),
    (c"cabinets.closeDrawers", CAB_CLOSE_DRAWERS),
    (c"cabinets.setAsDefault", CAB_SET_DEFAULT),
    (c"materials.planMaterials", MAT_PLAN),
    (c"materials.new", MAT_NEW),
    (c"materials.edit", MAT_EDIT),
    (c"materials.import", MAT_IMPORT),
    (c"materials.scope.component", MAT_COMPONENT),
    (c"materials.scope.object", MAT_OBJECT),
    (c"materials.scope.room", MAT_ROOM),
    (c"materials.scope.floor", MAT_FLOOR),
    (c"materials.scope.plan", MAT_WHOLE),
    (c"materials.match", MAT_MATCH),
    (c"materials.blend", MAT_BLEND),
    (c"materials.createPlanLibrary", MAT_LIBRARY),
    (c"materials.replace", MAT_REPLACE),
    (c"materials.purgeTextures", MAT_PURGE),
    (c"paint-eyedropper", PAINT_PICK),
    (c"paint-adjust", PAINT_EDIT),
    (c"framing.show3d", SHOW_FRAME),
    (c"framing.buildAll", FRAME_ALL),
    (c"framing.plan", FRAME_PLAN),
    (c"framing.overview2", FRAME_ORTHO),
    (c"framing-joist", FRAME_JOIST),
    (c"framing-rafter", FRAME_RAFTER),
    (c"framing-roof-beam", FRAME_BEAM),
    (c"framing-blocking", FRAME_BLOCK),
    (c"framing-general", FRAME_GENERAL),
    (c"framing-bearing-line", FRAME_BEARING),
    (c"framing-joist-direction", FRAME_DIRECTION),
    (c"framing-roof-truss", FRAME_TRUSS),
    (c"framing-floor-truss", FRAME_FLOOR_TRUSS),
    (c"framing-girder-truss", FRAME_GIRDER),
    (c"framing-ref-marker", FRAME_REF),
    (c"framing.buildSelected", FRAME_SELECTED),
    (c"framing.buildParent", FRAME_PARENT),
    (c"deck-railing", DECK_RAIL),
    (c"porch", DRAW_PORCH),
    (c"site-patio", SITE_POLYGON),
    (c"railing", DRAW_RAILING),
    (c"stairs.autoStairwell", MAKE_WELL),
    (c"stairs.addBreakline", ADD_STAIR_BREAK),
    (c"stairs.removeBreakline", REMOVE_STAIR_BREAK),
    (c"column", STRUCT_COLUMN),
    (c"soffit", STRUCT_SOFFIT),
    (c"roofs.rebuild", REBUILD_ROOF),
    (c"roofs.autoRebuild", AUTO_ROOF),
    (c"roofs.editAll", EDIT_ROOFS),
    (c"roofs.deleteAuto", DELETE_ROOF),
    (c"roof-plane", ROOF_PLANE),
    (c"roof.gableLine", GABLE_LINE),
    (c"edit-roof-join", ROOF_JOIN_TOOL),
    (c"skylight", SKY_LIGHT),
    (c"roof.hole", ROOF_HOLE),
    (c"dormer", DORMER),
    (c"roof.floatingDormer", FLOAT_DORMER),
    (c"roofs.gableOverOpening", GABLE_WINDOW),
    (c"roofs.deleteGableOverOpening", REMOVE_GABLE),
    (c"roofs.join", JOIN_ROOFS),
    (c"roofs.gableWalls", GABLE_WALLS),
    (c"roofs.hipWalls", HIP_WALLS),
    (c"defaults.foundation", FOUNDATION_DEFAULTS),
    (c"foundation.build", BASEMENT),
    (c"foundation.auto", FOUNDATION_AUTO),
    (c"foundation.select", FOUNDATION_SELECT),
    (c"foundation.delete", FOUNDATION_REMOVE),
    (c"slab", SLAB_DRAW),
    (c"slab-with-footing", SLAB_EDGE),
    (c"slab-hole", SLAB_CUT),
    (c"pier-round", ROUND_PIER),
    (c"pad-square", SQUARE_PAD),
    (c"levels.roomTypes", ROOM_DEFINITIONS),
    (c"rooms.autoName", AUTO_ROOM_NAMES),
    (c"ceilings.menu", CEILING_MENU),
    (c"ceilings.flat", FLAT_CEILING),
    (c"ceilings.vaulted", VAULT_CEILING),
    (c"ceilings.cathedral", CATHEDRAL),
    (c"ceilings.tray", TRAY_CEILING),
    (c"ceilings.coffered", COFFER_CEILING),
    (c"ceilings.none", NO_CEILING),
    (c"roof.ceilingPlane", CEILING_PLANE),
    (c"roof.deleteCeilingPlanes", DELETE_CEILINGS),
    (c"dwl.makeMulled", MAKE_UNIT),
    (c"dwl.explodeMulled", EXPLODE_UNIT),
    (c"dwl.showOpen2d", OPEN_2D),
    (c"dwl.showClosed2d", CLOSE_2D),
    (c"dwl.showOpen3d", OPEN_3D),
    (c"dwl.showClosed3d", CLOSE_3D),
    (c"sliding-door", SLIDING_DOOR),
    (c"garage-door", GARAGE_DOOR),
    (c"bay-window", BAY_WINDOW),
    (c"bow-window", BOW_WINDOW),
    (c"walls.polygonRoom", POLYGON_ROOM),
    (c"walls.fixConnections", FIX_WALLS),
    (c"wallTypes.edit", WALL_TYPES_EDIT),
    (c"wall-hatching", WALL_HATCH),
    (c"wall-material-region", WALL_REGION),
    (c"slab-footing", SLAB_FOOTING),
    (c"pony-wall", PONY_WALL),
    (c"glass-wall", GLASS_WALL),
    (c"glass-pony-wall", GLASS_PONY),
    (c"curved-wall", CURVE_EXT),
    (c"curved-interior-wall", CURVE_INT),
    (c"curved-foundation-wall", CURVE_FOUND),
    (c"curved-half-wall", CURVE_HALF),
    (c"curved-pony-wall", CURVE_PONY),
    (c"polygon-room", POLYGON_ROOM),
    (c"edit.pasteHold", PASTE_HOLD),
    (c"edit.copyPasteInPlace", COPY_IN_PLACE),
    (c"edit.duplicate", DUPLICATE_ITEM),
    (c"edit.copyPaste", COPY_POSITION),
    (c"edit.pasteHoldPosition", PASTE_HOLD),
    (c"edit.selectNext", NEXT_HIT),
    (c"edit.transform", TRANSFORM),
    (c"edit.multipleCopy", MULTIPLE_COPY),
    (c"edit.parallel", PARALLEL_ITEM),
    (c"edit.p2pMove", POINT_MOVE),
    (c"edit.center", CENTER_ITEM),
    (c"edit.reflect", REFLECT_ITEM),
    (c"edit.addBreak", ADD_BREAK),
    (c"edit.layerProps", ENTITY_LAYER),
    (c"edit.align", ALIGN_ITEMS),
    (c"layer-painter", LAYER_PAINT),
    (c"layer-eyedropper", LAYER_PICK),
    (c"edit-p2p-move", POINT_MOVE),
    (c"edit-center", CENTER_ITEM),
    (c"edit-break", ADD_BREAK),
    (c"edit-parallel", PARALLEL_ITEM),
    (c"edit-reflect", REFLECT_ITEM),
    (c"paste-mode", POSITION_PASTE),
    (c"window-zoom", ZOOM_REGION),
    (c"window-pan", PAN_TOOL),
    (c"window.zoomIn", ZOOM_IN),
    (c"window.zoomOut", ZOOM_OUT),
    (c"window.undoZoom", ZOOM_BACK),
    (c"window.fillBuilding", FIT_BUILDING),
    (c"window.fillWindow", FIT),
    (c"window.fillSelected", ZOOM_SELECTION),
    (c"tools.objectSnaps", OBJECT_SNAPS),
    (c"tools.angleSnaps", ANGLE_SNAPS),
    (c"tools.gridSnaps", GRID_SNAPS),
    (c"tools.toolSearch", TOOL_SEARCH),
    (c"help.launch", HELP_KEYS),
    (c"view.refresh", REBUILD),
    (c"view.rebuild3d", REBUILD),
    (c"view.statusBar", TOGGLE_STATUS),
    (c"view.toolbars", TOGGLE_TOOLBARS),
    (c"file.info", FILE_DETAILS),
    (c"@PLAN_INFO", PLAN_INFO),
    (c"file.clearRecent", CLEAR_RECENT),
    (c"defaults.generalWall", WALL_DEFAULTS),
    (c"edit.openObject", SPEC),
    (c"file.new", NEW_PLAN),
    (c"file.open", OPEN_PLAN),
    (c"file.save", SAVE_PLAN),
    (c"file.saveAs", SAVE_AS),
    (c"edit.undo", UNDO),
    (c"edit.redo", REDO),
    (c"edit.cut", CUT),
    (c"edit.copy", COPY_ITEM),
    (c"edit.paste", PASTE),
    (c"edit.delete", DELETE_ITEM),
    (c"edit.selectAll", SELECT_ALL),
    (c"edit.prefs", PREFERENCES),
    (c"edit.defaults", DEFAULTS),
    (c"view.plan", PLAN_VIEW),
    (c"view.split", SPLIT_VIEW),
    (c"view.3d", ORBIT_VIEW),
    (c"view.walk", WALK_VIEW),
    (c"view.fit", FIT),
    (c"view.grid", GRID),
    (c"view.levelsAbove", SHOW_ABOVE),
    (c"view.frame3d", FIT_MODEL),
    (c"help.keys", KEY_EDITOR),
    (c"help.about", ABOUT),
    (c"openings.flipHinge", HINGE),
    (c"openings.flipSwing", SWING),
    (c"levels.addAbove", NEW_FLOOR),
    (c"levels.addBelow", INSERT_LEVEL),
    (c"levels.delete", REMOVE_LEVEL),
    (c"levels.exchangeAbove", SWAP_UP),
    (c"levels.exchangeBelow", SWAP_DOWN),
    (c"levels.settings", FLOOR_SPEC),
    (c"build.rebuild", REBUILD),
    (c"levels.reference", SHOW_GHOST),
    (c"levels.change", GO_TO_LEVEL),
    (c"levels.up", UP_FLOOR),
    (c"levels.down", DOWN_FLOOR),
    (c"view.actionHistory", DOCK_FIRST + P_HISTORY),
    (c"view.crosshairs", CROSSHAIRS),
    (c"view.color", COLOR_MODE),
    (c"annotate.autoExterior", AUTO_DIM),
    (c"annotate.dimDefaults", DIM_DEFAULTS),
    (c"cad.import", DXF_OPEN),
    (c"cad.exportDxf", DXF_FILE),
    (c"cad.exportDxfAll", DXF_ALL_FILE),
    (c"cad.export3d", MODEL_EXPORT),
    (c"@DXF3D_FILE", DXF3D_FILE),
    (c"cad.exportPlanImage", IMAGE_PLAN),
    (c"cad.toWalls", CAD_WALLS),
    (c"view.toolPalette", TOOLS_PANEL),
    (c"cameras.save", SAVE_CAMERA),
    (c"cameras.perspectiveOverview", ORBIT_VIEW),
    (c"cameras.floorOverview", FLOOR_VIEW),
    (c"cameras.isometric", ISO_VIEW),
    (c"cameras.panel", PROJECT_PANEL),
    (c"cameras.elevationFront", FRONT_VIEW),
    (c"cameras.elevationRight", SIDE_VIEW),
    (c"cameras.exitView", EXIT_CAMERA),
    (c"cameras.turntable", CAM_PATH),
    (c"cameras.panorama", PANORAMA_FILE),
    (c"cameras.recordPath", WALK_FILE),
    (c"chiefPlan.import", CHIEF_OPEN),
    (c"dwl.library", STYLE_LIBRARY),
    (c"electrical.defaults", ELECTRICAL_DEFAULTS),
    (c"estimating.all", ESTIMATE),
    (c"estimating.export", ESTIMATE_FILE),
    (c"framing.overview", FRAME_VIEW),
    (c"framing.settings", FRAMING_DEFAULTS),
    (c"interior.library", LIBRARY_PANEL),
    (c"ifc.import", IFC_OPEN),
    (c"ifc.export", IFC_FILE),
    (c"view.layout", SHEETS),
    (c"layout.open", SHEETS),
    (c"layout.titleBlock", LY_PAGE_INFO),
    (c"layout.exportSheetsPdf", PDF_FILE),
    (c"layout.print", PRINT_PLAN),
    (c"materials.library", MATERIAL_PANEL),
    (c"plumbing.draw.cold", COLD),
    (c"plumbing.draw.hot", HOT),
    (c"plumbing.draw.drain", DRAIN),
    (c"hvac.draw.supply-duct", DUCT),
    (c"rendering.sun.settings", SUN_SPEC),
    (c"rendering.technique.standard", SHADED),
    (c"rendering.technique.lines", LINE_MODE),
    (c"rendering.technique.clay", CLAY),
    (c"rendering.raytrace", R_TRACE),
    (c"roofs.build", ROOF),
    (c"rooms.areaSummary", AREA_LIST),
    (c"site.buildTerrain", SITE_BUILD),
    (c"site.terrainSpec", SITE_SETUP),
    (c"site.clearTerrain", SITE_CLEAR),
    (c"templates.new", USER_TEMPLATES),
    (c"templates.save", SAVE_TEMPLATE),
    (c"templates.saveDefaults", SAVE_DEFAULTS),
    (c"templates.importDefaults", IMPORT_DEFAULTS),
    (c"templates.resetDefaults", RESET_DEFAULTS),
    (c"wallTypes.reverseLayers", REVERSE_WALL),
    (c"edit-break-wall", BREAK_TOOL),
    (c"foundation-wall", FOUNDATION),
    (c"half-wall", HALF_WALL),
    (c"wall", EXTERIOR),
    (c"interior-wall", INTERIOR),
    (c"divider", DIVIDER),
    (c"room-rect", ROOM),
    (c"door", DOOR),
    (c"window", WINDOW_TOOL),
    (c"place-opening", OPENING),
    (c"select", SELECT_TOOL),
    (c"dim-manual", DIMENSION),
    (c"text", TEXT_TOOL),
    (c"arrow", ARROW),
    (c"place-object", PLACE),
    (c"cad-line", LINE_TOOL),
    (c"cad-rect", RECT_TOOL),
    (c"cad-circle", CIRCLE_TOOL),
    (c"cad-arc", ARC_TOOL),
    (c"walk-path", WALK_PATH),
    (c"deck", DECK),
    (c"patio", PATIO),
    (c"opening", OPENING),
    (c"wire", WIRE),
    (c"paint", PAINT_TOOL),
    (c"pipe", COLD),
    (c"duct", DUCT),
    (c"sun-angle", SUN_ANGLE),
    (c"site-terrain-perimeter", SITE_BOUNDARY),
    (c"site-build-terrain", SITE_BUILD),
    (c"site-elev-point", SITE_POINT),
    (c"site-elev-line", SITE_LINE),
    (c"site-hill", SITE_HILL),
    (c"site-valley", SITE_VALLEY),
    (c"site-driveway", DRIVE),
    (c"site-sidewalk", SIDEWALK),
    (c"stair", STAIR),
    (c"stair-straight", STAIR_KIND),
    (c"stair-l", STAIR_KIND + 1),
    (c"stair-u", STAIR_KIND + 2),
    (c"stair-winder", STAIR_KIND + 3),
    (c"stair-spiral", STAIR_KIND + 4),
    (c"stair-curved", STAIR_KIND + 5),
    (c"ramp", STAIR_KIND + 6),
    (c"landing", STAIR_KIND + 7),
    (c"beam", BEAM),
    (c"cameras.recordAlongPath", WALK_SELECTED_FILE),
];

fn command_for(library: PlanRef<'_>, name: &[u8]) -> i32 {
    if name == b"panel.layers" {
        return DOCK_FIRST + P_LAYERS;
    }
    if let Some(key) = name.strip_prefix(b"dwl.place.") {
        let styles = library.field(c"styles");
        return (0..styles.count())
            .find(|&i| styles.at(i).text(c"id").to_bytes() == key)
            .map_or(0, |i| STYLES + i);
    }
    if let Some(key) = name.strip_prefix(b"fixtures.place.") {
        let items = library.field(c"items");
        return (0..items.count())
            .find(|&i| items.at(i).key().is_some_and(|k| k.to_bytes() == key))
            .map_or(0, |i| LIBRARY_ITEM + i);
    }
    BINDINGS
        .iter()
        .find(|(id, _)| id.to_bytes() == name)
        .map_or(0, |&(_, cmd)| cmd)
}

/// # Safety
/// Call on the editor thread with a null or terminated action name.
#[no_mangle]
pub unsafe extern "C" fn command_id(name: *mut i8) -> i32 {
    if name.is_null() {
        return 0;
    }
    let name = unsafe { CStr::from_ptr(name) };
    if name.is_empty() {
        return 0;
    }
    command_for(
        unsafe { PlanRef::from_raw(scene_library().data) },
        name.to_bytes(),
    )
}

fn action_label(library: PlanRef<'_>, cmd: i32) -> &CStr {
    if cmd >= LIBRARY_ITEM {
        let items = library.field(c"items");
        if cmd - LIBRARY_ITEM < items.count() {
            return items.at(cmd - LIBRARY_ITEM).text(c"name");
        }
    }
    if (STYLES..UNITS_MENU).contains(&cmd) {
        return library.field(c"styles").at(cmd - STYLES).text(c"label");
    }
    let actions = library.field(c"actions");
    for &(name, bound) in BINDINGS {
        if bound != cmd {
            continue;
        }
        if let Some(action) = (0..actions.count())
            .map(|i| actions.at(i))
            .find(|a| a.is(c"id", name))
        {
            let label = action.text(c"label");
            if !label.is_empty() {
                return label;
            }
        }
    }
    match cmd {
        ORBIT_FILE => c"Record Orbit Video",
        EL_SELECTION_ON => c"Turn selected lights on",
        EL_SELECTION_OFF => c"Turn selected lights off",
        ROTATE_ITEM => c"Rotate",
        MIRROR => c"Reflect",
        SUN_ANGLE => c"Sun angle",
        BASEMENT => c"Build basement",
        ROOM_BOUNDARY => c"Room definition",
        DELETE_ROOF => c"Delete roofs",
        SHOW_GHOST => c"Reference display",
        _ if (WALL_TYPES..LAYER_SETS).contains(&cmd) => c"Change wall type",
        _ if (ROOM_TYPES..WALL_TYPES).contains(&cmd) => c"Change room type",
        _ if (UNITS_MENU..ROOM_TYPES).contains(&cmd) => c"Change units",
        _ if (LAYER_SETS..RECENT_PLAN).contains(&cmd) => c"Change layer set",
        _ => c"Edit plan",
    }
}

/// # Safety
/// Call on the editor thread. The label is read-only and valid while the catalog is loaded.
#[no_mangle]
pub unsafe extern "C" fn action_name(cmd: i32) -> *mut i8 {
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    action_label(library, cmd).as_ptr().cast_mut()
}

#[test]
fn standard_commands_work_before_loading_a_catalog() {
    let empty = unsafe { PlanRef::from_raw(null_mut()) };
    assert_eq!(command_for(empty, b"@EXIT_APP"), EXIT_APP);
    assert_eq!(command_for(empty, b"panel.layers"), DOCK_FIRST + P_LAYERS);
    assert_eq!(command_for(empty, b"fixtures.place.missing"), 0);
    assert_eq!(command_for(empty, b"dwl.place.missing"), 0);
    assert_eq!(action_label(empty, MIRROR), c"Reflect");
    assert_eq!(action_label(empty, -1), c"Edit plan");
}

#[no_mangle]
pub unsafe extern "C" fn action_keys(action: *mut Json) -> *mut Json {
    let custom: *mut Json = get(
        get(app().prefs.get(), c"hotkeys".as_ptr().cast_mut()),
        id(action),
    );
    if !custom.is_null() && (*custom).kind == ARRAY {
        return custom;
    }
    let mut keys: *mut Json = (if (is(
        app().prefs.get(),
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
            get(scene_library().data, c"actionKeys".as_ptr().cast_mut()),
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
    let actions: *mut Json = get(scene_library().data, c"actions".as_ptr().cast_mut());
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
                    matches[i as usize]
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
    let actions: *mut Json = get(scene_library().data, c"actions".as_ptr().cast_mut());
    let rows: *mut Json = node(ARRAY);
    if edit {
        let mut list: [EditAction; 128] = [EditAction::default(); 128];
        let n_actions: i32 = edit_actions(
            &raw mut list as *mut EditAction,
            ((size_of::<[EditAction; 128]>() / size_of::<EditAction>()) as i32),
        );
        {
            let mut i: i32 = 0;
            'cycle1: while i < n_actions {
                {
                    let item: EditAction = list[i as usize];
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
            None
        } else {
            Some(tool_rows)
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
const key_names: &[CommandsRecord845; 27] = &[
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
];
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
        base[0] = key as i8;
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
                if key_names[i as usize].code == key {
                    strcpy(&raw mut base as *mut i8, key_names[i as usize].token);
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
            s[{
                let old = n;
                n += 1;
                old
            } as usize] = toupper((*input as u8) as i32) as i8;
        }
        input = input.add(1);
    }
    s[n as usize] = 0 as i8;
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
                if _stricmp(base, key_names[i as usize].token) == 0 {
                    code = key_names[i as usize].code;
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

fn allowed(a: PlanRef<'_>, view: i32) -> bool {
    let layout: bool = view == SHEETS;
    let plan_view: bool = view == PLAN_VIEW;
    let three: bool = view == ORBIT_VIEW;
    if a.is(c"scope", c"layout") {
        return layout;
    }
    if a.is(c"scope", c"3d") {
        return three;
    }
    if a.is(c"scope", c"plan") {
        return plan_view;
    }
    if a.is(c"scope", c"model") {
        return (plan_view as i32) != 0 || (three as i32) != 0;
    }
    if a.is(c"category", c"tool") {
        return (plan_view as i32) != 0
            || (a.is(c"id", c"select") as i32) != 0
            || ((three as i32) != 0 && (a.flag(c"in3d") as i32) != 0);
    }
    if a.is(c"category", c"edit") {
        return plan_view;
    }
    return true;
}

#[no_mangle]
pub extern "C" fn shortcut_context() -> i32 {
    if !editor_available() {
        return 0;
    }
    let editor: *mut c_void = workspace_active();
    if !editor.is_null() {
        return if editor == workspace_find(SHEETS) {
            SHEETS
        } else {
            ESTIMATE
        };
    }
    return if app().view.get() == PLAN_VIEW {
        PLAN_VIEW
    } else {
        ORBIT_VIEW
    };
}

#[no_mangle]
pub unsafe extern "C" fn shortcut_token(view: i32, token: *mut i8) -> i32 {
    let actions: *mut Json = get(scene_library().data, c"actions".as_ptr().cast_mut());
    let custom: *mut Json = get(app().prefs.get(), c"hotkeys".as_ptr().cast_mut());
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
                if !action.is_null() && (allowed(PlanRef::from_raw(action), view) as i32) != 0 {
                    return command_id(id(action));
                }
            }
            i += 1;
        }
    }
    let classic: bool = is(
        app().prefs.get(),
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
                if rank >= priority
                    || !get(custom, id(a)).is_null()
                    || !allowed(PlanRef::from_raw(a), view)
                {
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
                if cmd == ADD_BREAK && (cad_selected(app().sel.get()) as i32) != 0 {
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
pub extern "C" fn hotkey_repeat(cmd: i32) -> bool {
    return (cmd >= NAV_FORWARD && cmd <= NAV_OUT)
        || cmd == ZOOM_IN
        || cmd == ZOOM_OUT
        || cmd == UNDO
        || cmd == REDO
        || cmd == LY_ZOOM_IN
        || cmd == LY_ZOOM_OUT;
}

#[no_mangle]
pub extern "C" fn gesture_key(key: i32, ctrl: bool, alt: bool) -> bool {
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
pub extern "C" fn alt_graph() -> bool {
    return ((GetKeyState(17) as i32) < 0 && (GetKeyState(165) as i32) < 0);
}

#[no_mangle]
pub unsafe extern "C" fn hotkey_text(a: *mut Json) -> *mut i8 {
    let bindings0: *mut Json = action_keys(a);
    let custom: *mut Json = get(app().prefs.get(), c"hotkeys".as_ptr().cast_mut());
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
                                    get(scene_library().data, c"actions".as_ptr().cast_mut()),
                                    (*item).key,
                                );
                                if !other.is_null()
                                    && (allowed(PlanRef::from_raw(other), shortcut_context())
                                        as i32)
                                        != 0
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
    const labels: &[[*mut i8; 2]; 6] = &[
        [c"NumAdd".as_ptr().cast_mut(), c"Num +".as_ptr().cast_mut()],
        [c"NumSub".as_ptr().cast_mut(), c"Num -".as_ptr().cast_mut()],
        [c"PageUp".as_ptr().cast_mut(), c"PgUp".as_ptr().cast_mut()],
        [c"PageDown".as_ptr().cast_mut(), c"PgDn".as_ptr().cast_mut()],
        [c"Delete".as_ptr().cast_mut(), c"Del".as_ptr().cast_mut()],
        [c"Insert".as_ptr().cast_mut(), c"Ins".as_ptr().cast_mut()],
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[[*mut i8; 2]; 6]>() / size_of::<[*mut i8; 2]>()) as i32)) {
            if strcmp(k, labels[i as usize][0]) == 0 {
                return labels[i as usize][1];
            }
            i += 1;
        }
    }
    return k;
}

static KEY_VIEWS: [i32; 4] = [PLAN_VIEW, ORBIT_VIEW, SHEETS, ESTIMATE];
const key_view_labels: &[*mut i8; 4] = &[
    c"Plan".as_ptr().cast_mut(),
    c"3D".as_ptr().cast_mut(),
    c"Layout".as_ptr().cast_mut(),
    c"Materials List".as_ptr().cast_mut(),
];
#[repr(C)]
#[derive(Copy, Clone)]
struct CommandsRecord1061 {
    pub keys: *mut i8,
    pub label: *mut i8,
    pub group: *mut i8,
    pub mask: u32,
}
const EDITOR_KEYS: [CommandsRecord1061; 20] = [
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
];
unsafe fn key_mask(a: *mut Json) -> u32 {
    let mut mask: u32 = 0u32;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 4]>() / size_of::<i32>()) as i32)) {
            if allowed(PlanRef::from_raw(a), KEY_VIEWS[i as usize]) {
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
                strcat(out, key_view_labels[i as usize]);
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
    let silent: *mut Json = if !get(
        get(app().prefs.get(), c"hotkeys".as_ptr().cast_mut()),
        id(a),
    )
    .is_null()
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
                                            && shortcut_token(KEY_VIEWS[j as usize], token)
                                                == command_id(id(a)))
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
    let old: *mut Json = copy(get(app().prefs.get(), c"hotkeys".as_ptr().cast_mut()));
    if count(map) != 0 {
        put(app().prefs.get(), c"hotkeys".as_ptr().cast_mut(), map);
    } else {
        drop(map);
        unset(app().prefs.get(), c"hotkeys".as_ptr().cast_mut());
    }
    if preferences_save() {
        drop(old);
        update_ui();
        return true;
    }
    if !old.is_null() {
        put(app().prefs.get(), c"hotkeys".as_ptr().cast_mut(), old);
    } else {
        unset(app().prefs.get(), c"hotkeys".as_ptr().cast_mut());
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
    let actions: *mut Json = get(scene_library().data, c"actions".as_ptr().cast_mut());
    let custom: *mut Json = get(app().prefs.get(), c"hotkeys".as_ptr().cast_mut());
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
                            let other: i32 = shortcut_token(KEY_VIEWS[i as usize], key);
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
                            swprintf(  &raw mut prompt  as *mut u16 , (((size_of::<[u16; 740]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("%hs runs %ls in %hs. Assign it to %ls instead in the views where both commands are available?"), key,   &raw mut name  as *mut u16 ,  key_view_labels[i as usize] ,   &raw mut title  as *mut u16 );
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
    let existing: *mut Json = get(app().prefs.get(), c"hotkeys".as_ptr().cast_mut());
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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
        ..Default::default()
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
#[derive(Copy, Clone, Default)]
struct KeyDialog {
    pub layout: DialogLayout,
    pub filling: bool,
    pub sort: i32,
    pub reverse: bool,
    pub rows: *mut Json,
}
const KEY_COLUMNS: [*mut i8; 4] = [
    c"label".as_ptr().cast_mut(),
    c"keys".as_ptr().cast_mut(),
    c"scope".as_ptr().cast_mut(),
    c"path".as_ptr().cast_mut(),
];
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
        ..Default::default()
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
            get(scene_library().data, c"actions".as_ptr().cast_mut()),
            num(r, c"entry".as_ptr().cast_mut()) as i32,
        )
    } else {
        null_mut::<Json>()
    });
}

unsafe fn key_detail(h: *mut c_void, d: *mut KeyDialog) {
    let row: *mut Json = key_row(h, d);
    let a: *mut Json = key_action(row);
    let custom: bool = !a.is_null()
        && !get(
            get(app().prefs.get(), c"hotkeys".as_ptr().cast_mut()),
            id(a),
        )
        .is_null();
    EnableWindow(
        GetDlgItem(h, 14),
        ((a != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    EnableWindow(GetDlgItem(h, 15), custom as i32);
    EnableWindow(
        GetDlgItem(h, 16),
        (count(get(app().prefs.get(), c"hotkeys".as_ptr().cast_mut())) > 0) as i32,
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
        text(a, KEY_COLUMNS[(*d).sort as usize]),
        text(b, KEY_COLUMNS[(*d).sort as usize]),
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
                                text(r, KEY_COLUMNS[j as usize]),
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
                    ..Default::default()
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
                            let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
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
            ..Default::default()
        };
        let mut pos: i32 = (if picked < 0 {
            0
        } else {
            (SendMessageW(list, (4096 + 83) as u32, -1i32 as u64, &raw mut f as i64) as i32)
        });
        pos = if pos < 0 { 0 } else { pos };
        {
            let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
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
            app().prefs.get(),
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
    let actions: *mut Json = get(scene_library().data, c"actions".as_ptr().cast_mut());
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
                if ((EDITOR_KEYS[i as usize].mask & views) == 0
                    || (i
                        == ((size_of::<[CommandsRecord1061; 20]>()
                            / size_of::<CommandsRecord1061>()) as i32)
                            - 1
                        && !is(
                            app().prefs.get(),
                            c"hotkeyPreset".as_ptr().cast_mut(),
                            c"classic".as_ptr().cast_mut(),
                        )))
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let row: *mut Json =
                    list_row((*d).rows, EDITOR_KEYS[i as usize].label, null_mut::<i8>());
                setstr(
                    row,
                    c"keys".as_ptr().cast_mut(),
                    EDITOR_KEYS[i as usize].keys,
                );
                setstr(
                    row,
                    c"scope".as_ptr().cast_mut(),
                    if EDITOR_KEYS[i as usize].mask == 2u32 {
                        c"3D".as_ptr().cast_mut()
                    } else {
                        c"Plan".as_ptr().cast_mut()
                    },
                );
                setstr(
                    row,
                    c"path".as_ptr().cast_mut(),
                    EDITOR_KEYS[i as usize].group,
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
        static anchors: [DialogAnchor; 10] = [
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
        ];
        d = lp as *mut KeyDialog;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).layout = dialog_layout(h, &anchors);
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
                        key_view_labels[i as usize],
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
        let mut bounds: tagRECT = tagRECT::default();
        GetClientRect(list, &raw mut bounds);
        static WIDTHS: [i32; 4] = [37, 22, 17, 24];
        const HEADINGS: [*mut u16; 4] = [
            wide_ptr!("Command"),
            wide_ptr!("Shortcut"),
            wide_ptr!("View"),
            wide_ptr!("Menu or group"),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut u16; 4]>() / size_of::<*mut u16>()) as i32)) {
                {
                    let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
                        mask: (4 | 2) as u32,
                        cx: ((bounds.right
                            - GetSystemMetricsForDpi(2, window_dpi(h) as u32)
                            - ui_px(4))
                            * WIDTHS[i as usize])
                            / 100,
                        pszText: HEADINGS[i as usize],
                        ..Default::default()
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
    if resize_dialog(h, (*d).layout, msg, wp, lp) {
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
        ..Default::default()
    };
    native_dialog(
        app().instance.get(),
        (221u16 as u64) as *mut u16,
        app().main.get(),
        key_proc,
        &raw mut d as i64,
    );
    drop(d.rows);
}

#[derive(Default)]
struct ToolChoice {
    tool: i32,
    variant: i32,
    item: i32,
    style: i32,
    stair: i32,
    closed: bool,
    finish: Option<SketchDone>,
    defaults: Option<json::Owned>,
    angle: f64,
}

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

#[derive(Default)]
struct ToolHistory {
    previous: VecDeque<ToolChoice>,
    next: VecDeque<ToolChoice>,
}

impl ToolHistory {
    fn push(&mut self, forward: bool, choice: ToolChoice) {
        let stack = if forward {
            &mut self.next
        } else {
            &mut self.previous
        };
        if stack.len() == 100 {
            stack.pop_front();
        }
        stack.push_back(choice);
    }

    fn pop(&mut self, forward: bool) -> Option<ToolChoice> {
        if forward {
            self.next.pop_back()
        } else {
            self.previous.pop_back()
        }
    }
}

thread_local! {
    static TOOL_HISTORY: RefCell<ToolHistory> = RefCell::default();
    static RESTORING_TOOL: Cell<bool> = const { Cell::new(false) };
    static ACTIVATING_VARIANT: Cell<i32> = const { Cell::new(0) };
    static ACTIVE_ITEM: Cell<i32> = const { Cell::new(-1) };
}

fn item_index(library: PlanRef<'_>, key: &CStr, item: *mut Json) -> i32 {
    library.field(key).child_index(item).unwrap_or(-1)
}

fn edit_variant(cmd: i32) -> bool {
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
    if (edit_variant(app().variant.get()) as i32) != 0 || app().edit_mode.get() != 0 {
        return ToolChoice {
            tool: SELECT_TOOL,
            item: -1i32,
            style: -1i32,
            ..Default::default()
        };
    }
    let library = PlanRef::from_raw(scene_library().data);
    let options = PlanRef::from_raw(app().tool_options.get());
    ToolChoice {
        tool: app().tool.get(),
        variant: app().variant.get(),
        item: ACTIVE_ITEM.get(),
        style: item_index(library, c"styles", app().style.get()),
        stair: app().stair_kind.get(),
        closed: app().sketch_closed.get(),
        finish: app().sketch_done.get(),
        defaults: json::Owned::scalar_fields(
            options,
            &[
                c"width", c"by", c"sides", c"size", c"render", c"profile", c"def", c"height",
                c"sill", c"library",
            ],
        ),
        angle: app().placement_angle.get(),
    }
}

#[no_mangle]
pub extern "C" fn reset_tool_history() {
    if !editor_available() {
        return;
    }
    TOOL_HISTORY.set(ToolHistory::default());
    app().have_click.set(false);
}

#[test]
fn tool_history_is_bounded_and_transfers_owned_choices() {
    let mut history = ToolHistory::default();
    for tool in 1..=125 {
        history.push(
            false,
            ToolChoice {
                tool,
                ..Default::default()
            },
        );
    }
    assert_eq!(history.previous.len(), 100);
    assert_eq!(history.previous.front().unwrap().tool, 26);
    let choice = history.pop(false).unwrap();
    history.push(true, choice);
    assert_eq!(history.pop(true).unwrap().tool, 125);
    assert!(history.pop(true).is_none());
}

#[no_mangle]
pub unsafe extern "C" fn choose_placement_item(item: *mut Json) {
    let index: i32 = item_index(PlanRef::from_raw(scene_library().data), c"items", item);
    if app().tool.get() == PLACE && index >= 0 && item != app().item.get() {
        ACTIVE_ITEM.set(index);
        app().item.set(item);
        if app().variant.get() == STRUCT_COLUMN || app().variant.get() == STRUCT_SOFFIT {
            app().structure_items.as_array_of_cells()
                [((app().variant.get() == STRUCT_SOFFIT) as i32) as usize]
                .set(item);
        }
        unset(app().tool_options.get(), c"width".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn activate_tool(base: i32) {
    let variant = ACTIVATING_VARIANT.get();
    if !RESTORING_TOOL.get()
        && !app().resume_tool.get()
        && (SELECT_TOOL..END_TOOLS).contains(&app().tool.get())
        && !edit_variant(variant)
    {
        let choice = tool_choice();
        if choice.tool != base || choice.variant != variant {
            TOOL_HISTORY.with_borrow_mut(|history| {
                history.push(false, choice);
                history.next.clear();
            });
        }
    }
    ACTIVE_ITEM.set(if base == PLACE {
        item_index(
            PlanRef::from_raw(scene_library().data),
            c"items",
            app().item.get(),
        )
    } else {
        -1
    });
    cancel_drag();
    if solar_drag(app().mouse_nav.get()) {
        nav_reset();
    }
    reset_variant();
    app().tool.set(base);
    app().stair_kind.set(0);
    app().style.set(null_mut::<Json>());
    if base != SELECT_TOOL {
        select_one(null_mut::<Json>());
    }
}

unsafe fn step_tool(forward: bool) -> bool {
    if RESTORING_TOOL.get() {
        return false;
    }
    // Take ownership before dispatch. set_tool may pump window messages,
    // change the document or clear the history while restoring this tool.
    while let Some(c) = TOOL_HISTORY.with_borrow_mut(|history| history.pop(forward)) {
        let item = at(
            get(scene_library().data, c"items".as_ptr().cast_mut()),
            c.item,
        );
        if (c.tool == app().tool.get() && c.variant == app().variant.get())
            || (c.tool == PLACE && item.is_null())
        {
            continue;
        }
        if c.variant == CAD_INSERT_BLOCK {
            let name = c.defaults.as_ref().map_or(c"", |d| d.view().text(c"def"));
            if PlanRef::from_raw(plan())
                .field(c"cadBlockDefs")
                .find_id(name)
                .is_null()
            {
                continue;
            }
        }
        if !app().resume_tool.get() {
            let current = tool_choice();
            TOOL_HISTORY.with_borrow_mut(|history| history.push(!forward, current));
        }
        let restored = scoped_value(&RESTORING_TOOL, true, || {
            let drawing = plan();
            if c.tool == PLACE {
                app().item.set(item);
            }
            set_tool(c.tool);
            if plan() != drawing || app().tool.get() != c.tool {
                return false;
            }
            app().stair_kind.set(c.stair);
            app().style.set(at(
                get(scene_library().data, c"styles".as_ptr().cast_mut()),
                c.style,
            ));
            app().variant.set(c.variant);
            app()
                .tool_options
                .set(c.defaults.map_or(null_mut(), json::Owned::into_raw));
            app().placement_angle.set(c.angle);
            app().sketch_closed.set(c.closed);
            app().sketch_done.set(c.finish);
            sync_device_placement();
            true
        });
        if restored {
            update_ui();
            redraw();
        }
        return restored;
    }
    false
}

fn temporary_mode(mode: i32) -> bool {
    return mode == POSITION_PASTE || mode == ZOOM_REGION || mode == PAN_TOOL;
}

#[no_mangle]
pub unsafe extern "C" fn edit_mode(mode: i32) {
    if mode == 0 && (app().resume_tool.get() as i32) != 0 && (step_tool(false) as i32) != 0 {
        return;
    }
    let resume: bool = (temporary_mode(mode) as i32) != 0
        && (if (temporary_mode(app().edit_mode.get()) as i32) != 0 {
            (app().resume_tool.get() as i32)
        } else {
            ((app().edit_mode.get() == 0
                && !edit_variant(app().variant.get())
                && (app().tool.get() != SELECT_TOOL || app().variant.get() != 0))
                as i32)
        }) != 0;
    if mode != 0 && (app().tool.get() != SELECT_TOOL || app().variant.get() != 0) {
        set_tool(SELECT_TOOL);
    } else {
        cancel_drag();
    }
    app().edit_mode.set(mode);
    app().edit_step.set(0);
    app().resume_tool.set(resume);
    {
        let value = false;
        app().paste.update(|mut state| {
            state.placed = value;
            state
        });
    };
    update_ui();
    redraw();
    if !app().canvas.get().is_null() {
        SetFocus(app().canvas.get());
    }
}

#[no_mangle]
pub unsafe extern "C" fn plane_pending() -> bool {
    return (app().variant.get() == CEILING_PLANE
        || app().variant.get() == ROOF_PLANE
        || app().variant.get() == GABLE_LINE)
        && (!get(app().tool_options.get(), c"a".as_ptr().cast_mut()).is_null()
            || !get(app().tool_options.get(), c"firstPt".as_ptr().cast_mut()).is_null());
}

#[no_mangle]
pub unsafe extern "C" fn tool_escape(forward: bool) -> bool {
    if temporary_mode(app().edit_mode.get()) {
        edit_mode(0);
        return true;
    }
    if walk_draft_key(27) {
        return true;
    }
    if app().variant.get() == NOTE_NORTH
        && !get(app().tool_options.get(), c"a".as_ptr().cast_mut()).is_null()
        && app().drag.get() == 0
    {
        let at0: V = pt(app().tool_options.get(), c"a".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"a".as_ptr().cast_mut());
        note_draw(at0, at0);
        cancel_drag();
    } else if (app().variant.get() == NOTE_LABEL
        && !get(app().tool_options.get(), c"a".as_ptr().cast_mut()).is_null())
        || app().copy_mode.get() != 0
        || app().edit_mode.get() != 0
        || app().drag.get() != 0
        || (app().chain.get() as i32) != 0
        || (app().bending.get() as i32) != 0
        || !app().wire.get().is_null()
    {
        cancel_drag();
    } else if edit_variant(app().variant.get()) {
        set_tool(SELECT_TOOL);
    } else if plane_pending() {
        unset(app().tool_options.get(), c"firstPt".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"a".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"b".as_ptr().cast_mut());
    } else if !app().sel.get().is_null() {
        select_one(null_mut::<Json>());
    } else if app().view.get() == PLAN_VIEW && (step_tool(forward) as i32) != 0 {
        return true;
    } else if app().tool.get() != SELECT_TOOL || app().variant.get() != 0 {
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
    drop(app().arc_track.take());
    drop(app().sketch.take());
    app().sketch_done.set(None);
    drop(app().tool_options.take());
    app().variant.set(0);
    app().corner_hover.set(false);
    app().placement_angle.set(0.0f64);
    app().bending.set(false);
}

#[no_mangle]
pub unsafe extern "C" fn start_variant(base: i32, cmd: i32, options: *mut Json) {
    scoped_value(&ACTIVATING_VARIANT, cmd, || set_tool(base));
    app().variant.set(cmd);
    app().tool_options.set(options);
    snprintf(
        app().action.as_ptr().cast::<i8>(),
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
        if !get(app().tool_options.get(), c"firstPt".as_ptr().cast_mut()).is_null() {
            return roof_draw(
                pt(app().tool_options.get(), c"firstPt".as_ptr().cast_mut()),
                p,
            );
        }
        if app().variant.get() == CEILING_PLANE {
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
        && cmd - LIBRARY_ITEM < count(get(scene_library().data, c"items".as_ptr().cast_mut()))
}
