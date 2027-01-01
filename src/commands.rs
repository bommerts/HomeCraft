use crate::*;
use std::ffi::{CStr, CString};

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
    (c"view3d.resetHouse", RESET_HOUSE),
    (c"view3d.aboveGround", ORBIT_ABOVE_GROUND),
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
    (c"cad.detailManagement", CAD_DETAILS),
    (c"cad.detailDesignations", DETAIL_DESIGNATIONS),
    (c"cad.detailSheet", DETAIL_SHEET),
    (c"tools.projectStandards", PROJECT_STANDARDS),
    (c"tools.stylePalettes", STYLE_PALETTES),
    (c"tools.x18Library", X18_LIBRARY),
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
    (c"decks.edges", PORCH_EDGE),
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
    (c"roofs.drainage", ROOF_DRAINAGE),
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
    (c"wall-material-band", WALL_BAND),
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
    (c"file.projectInformation", PLAN_INFO),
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
    (c"customize.toolbars", CUSTOM_TOOLBARS),
    (c"customize.workspaces", CUSTOM_WORKSPACES),
    (c"cad.detailBrowser", DETAIL_BROWSER),
    (c"cad.importDetail", IMPORT_DETAILS),
    (c"cad.exportDetail", EXPORT_DETAIL),
    (c"layout.titleOptions", LAYOUT_OPTIONS),
    (c"help.guide", TOOL_GUIDE),
    (c"customize.import", IMPORT_WORKSPACE),
    (c"library.personal", PERSONAL_LIBRARY),
    (c"file.trace", TRACE_PLAN),
    (c"file.importProject", PROJECT_IMPORT),
    (c"cad.redlines", REDLINES),
    (c"tools.wallInsulation", WALL_INSULATION),
    (c"materials.generator", MATERIAL_GENERATOR),
    (c"tools.assistantReview", ASSISTANT_REVIEW),
    (c"estimating.importPriced", ESTIMATE_IMPORT),
    (c"annotate.smartMacros", SMART_MACROS),
    (c"annotate.objectProperties", OBJECT_PROPERTIES),
    (c"annotate.viewLabels", VIEW_LABELS),
    (c"build.assemblies", ASSEMBLIES),
    (c"tools.drawingInspector", DRAWING_INSPECTOR),
    (c"tools.officeStandards", OFFICE_STANDARDS),
    (c"tools.compareRevisions", COMPARE_REVISIONS),
    (c"tools.renovation", RENOVATION),
    (c"layout.generateSet", GENERATE_SET),
    (c"estimating.complete", COMPLETE_ESTIMATE),
    (c"help.checkUpdates", CHECK_UPDATES),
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
    (c"binaryPlan.import", BINARY_PLAN_OPEN),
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

pub(crate) fn command_for(library: PlanRef<'_>, name: &[u8]) -> i32 {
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

pub(crate) fn action_label(library: PlanRef<'_>, cmd: i32) -> &CStr {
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
/// The scene catalog must remain readable while copying its label.
pub unsafe fn remember_action(cmd: i32) {
    if on_editor_thread() {
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        app().action.set(fixed_text(action_label(library, cmd)));
    }
}

pub fn remember_selection_action(open: bool) {
    if on_editor_thread() {
        app().action.set(fixed_text(if open {
            c"Object specification"
        } else {
            c"Move or resize"
        }));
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

/// A read of the current shortcut tables. No token or preference is
/// retained across an edit, a window message, or a switch of documents.
#[derive(Clone, Copy)]
pub(crate) struct ShortcutMap<'a> {
    pub(crate) library: PlanRef<'a>,
    prefs: PlanRef<'a>,
    view: i32,
}

impl<'a> ShortcutMap<'a> {
    pub(crate) fn new(library: PlanRef<'a>, prefs: PlanRef<'a>, view: i32) -> Self {
        Self {
            library,
            prefs,
            view,
        }
    }

    fn custom(self) -> PlanRef<'a> {
        self.prefs.field(c"hotkeys")
    }

    fn bindings(self, action: PlanRef<'a>) -> PlanRef<'a> {
        let custom = self.custom().field(action.id());
        if custom.kind() == ARRAY {
            return custom;
        }
        if self.prefs.is(c"hotkeyPreset", c"classic") {
            let classic = action.field(c"classicKeys");
            if !classic.is_null() {
                return classic;
            }
        }
        let keys = action.field(c"keys");
        if !keys.is_null() {
            keys
        } else {
            self.library.field(c"actionKeys").field(action.id())
        }
    }

    pub(crate) fn caption(self, action: PlanRef<'a>) -> &'a CStr {
        let keys = self.bindings(action);
        let actions = self.library.field(c"actions");
        let id = action.id();
        for token in keys
            .children()
            .map(|k| k.as_text())
            .filter(|k| !k.is_empty())
        {
            let taken = self.custom().children().any(|list| {
                let Some(other) = list.key() else {
                    return false;
                };
                if id == other || !has_binding(list, token) {
                    return false;
                }
                let entry = actions.find_id(other);
                !entry.is_null()
                    && allowed(entry, self.view)
                    && command_for(self.library, other.to_bytes())
                        != command_for(self.library, id.to_bytes())
            });
            if !taken {
                return match token.to_bytes() {
                    b"NumAdd" => c"Num +",
                    b"NumSub" => c"Num -",
                    b"PageUp" => c"PgUp",
                    b"PageDown" => c"PgDn",
                    b"Delete" => c"Del",
                    b"Insert" => c"Ins",
                    _ => token,
                };
            }
        }
        c""
    }

    fn sequence(self, prefix: &[u8]) -> (bool, i32) {
        let mut longer = false;
        let mut exact = 0;
        for list in self.custom().children() {
            let Some(id) = list.key() else { continue };
            for key in list.children() {
                let bytes = key.as_text().to_bytes();
                if bytes.len() < 4 || bytes.get(1) != Some(&b',') || !bytes.starts_with(prefix) {
                    continue;
                }
                let action = self.library.field(c"actions").find_id(id);
                if action.is_null() || !allowed(action, self.view) {
                    continue;
                }
                if bytes.len() > prefix.len() {
                    longer = true
                } else {
                    exact = command_for(self.library, id.to_bytes())
                }
            }
        }
        (longer, exact)
    }

    fn resolve(self, token: &CStr, mut selected_cad: impl FnMut() -> bool) -> i32 {
        let actions = self.library.field(c"actions");
        let custom = self.custom();
        for list in custom.children() {
            let Some(name) = list.key() else { continue };
            if !has_binding(list, token) {
                continue;
            }
            let action = actions.find_id(name);
            if !action.is_null() && allowed(action, self.view) {
                let cmd = command_for(self.library, action.id().to_bytes());
                // Lines, arcs and polylines have their own Add Break.
                if cmd == ADD_BREAK && selected_cad() {
                    continue;
                }
                return cmd;
            }
        }
        let classic = self.prefs.is(c"hotkeyPreset", c"classic");
        let mut best = 0;
        let mut priority = i32::MAX;
        for action in actions.children() {
            let mut rank = action.number(c"keyRank", 1000.) as i32;
            if rank >= priority {
                continue;
            }
            if !has_binding(action.field(c"keys"), token)
                && !has_binding(action.field(c"silentKeys"), token)
            {
                if !classic
                    || (self.view != PLAN_VIEW && action.is(c"category", c"tool"))
                    || !has_binding(action.field(c"classicKeys"), token)
                {
                    continue;
                }
                rank = rank.saturating_add(2000);
            }
            if rank >= priority
                || !custom.field(action.id()).is_null()
                || !allowed(action, self.view)
            {
                continue;
            }
            let cmd = command_for(self.library, action.id().to_bytes());
            if cmd == 0 || (cmd == ADD_BREAK && selected_cad()) {
                continue;
            }
            best = cmd;
            priority = rank;
        }
        best
    }
}

fn has_binding(keys: PlanRef<'_>, token: &CStr) -> bool {
    keys.children().any(|k| {
        k.as_text()
            .to_bytes()
            .eq_ignore_ascii_case(token.to_bytes())
    })
}

/// # Safety
/// On the editor thread, supply a live action. The returned read-only
/// array is borrowed until the action, library or preferences change.
#[no_mangle]
pub unsafe extern "C" fn action_keys(action: *mut Json) -> *mut Json {
    // SAFETY: nothing dispatches between reading and resolving the keys.
    unsafe {
        let map = ShortcutMap::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().prefs.get()),
            0,
        );
        map.bindings(PlanRef::from_raw(action)).as_ptr().cast_mut()
    }
}

fn action_choice(keys: ShortcutMap<'_>, action: PlanRef<'_>, label: &CStr, cmd: i32) -> ListChoice {
    let menu = action.text(c"menu");
    let menu = if !menu.is_empty() {
        menu
    } else if action.is(c"category", c"tool") {
        c"Draw"
    } else if action.is(c"category", c"edit") {
        c"Edit"
    } else {
        c"Tools"
    };
    let shortcut = keys.caption(action);
    let spacer = if shortcut.is_empty() { c"" } else { c"      " };
    let name = joined_label(&[menu, c"   /   ", label, spacer, shortcut]);
    let hint = if cmd != 0 {
        action.text(c"hint")
    } else {
        c"This command is not available right now."
    };
    ListChoice::new(&name, hint, cmd, cmd != 0)
}

/// Preserve the native 1024-byte search label limit, even for a malformed
/// input whose last UTF-8 code point crosses the boundary.
pub(crate) fn joined_label(parts: &[&CStr]) -> CString {
    bounded_label(parts, 1023)
}

unsafe fn tool_choices(query: &[u16]) -> Vec<ListChoice> {
    let keys = ShortcutMap::new(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(app().prefs.get()),
        shortcut_context(),
    );
    let actions = keys.library.field(c"actions");
    let indices = if query.is_empty() {
        (0..actions.count()).collect()
    } else {
        matching_tools(query, keys.library, TOOL_MATCH_LIMIT as usize)
    };
    let mut rows = Vec::new();
    for index in indices {
        let a = actions.at(index);
        let label = a.text(c"search");
        let cmd = command_for(keys.library, a.id().to_bytes());
        if label.is_empty() || matches!(cmd, 0 | TOOL_SEARCH | EDIT_SEARCH) {
            continue;
        }
        // SAFETY: the toolbar query only checks availability on this thread.
        let enabled = unsafe {
            toolbar_child_info(a.id().as_ptr().cast_mut(), null_mut(), false, null_mut())
        };
        rows.push(action_choice(keys, a, label, enabled));
    }
    rows
}

/// # Safety
/// Use the current editor thread while the command catalog is loaded.
#[no_mangle]
pub unsafe extern "C" fn search_action(edit: bool) -> i32 {
    if visiting_specs() || !on_editor_thread() {
        return 0;
    }
    let prompt = if edit {
        // SAFETY: query the current selection before opening the command prompt.
        let list = unsafe {
            selection_actions(PlanRef::from_raw(scene_library().data), EDIT_CAP as usize)
        };
        let keys = ShortcutMap::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().prefs.get()),
            shortcut_context(),
        );
        let actions = keys.library.field(c"actions");
        let mut rows = Vec::new();
        for item in list {
            if !item.enabled || matches!(item.cmd, 0 | EDIT_SEARCH | TOOL_SEARCH) {
                continue;
            }
            let def = item.definition;
            rows.push(action_choice(
                keys,
                actions.find_id(def.id()),
                def.text(c"label"),
                item.cmd,
            ));
        }
        ChoicePrompt::new(wide_str!("Edit Selection"), rows, 0, wide_str!("Run"))
    } else {
        ChoicePrompt::new(wide_str!("Tool Search"), Vec::new(), 0, wide_str!("Run"))
            .filtered(|query| unsafe { tool_choices(query) })
    };
    // SAFETY: the modal editor resolves its own default owner.
    unsafe { prompt.show(null_mut()) }.max(0)
}

const KEY_NAMES: &[(i32, &[u8])] = &[
    (107, b"NumAdd"),
    (109, b"NumSub"),
    (46, b"Delete"),
    (32, b"Space"),
    (9, b"Tab"),
    (192, b"`"),
    (186, b";"),
    (222, b"'"),
    (13, b"Enter"),
    (38, b"Up"),
    (40, b"Down"),
    (37, b"Left"),
    (39, b"Right"),
    (188, b","),
    (190, b"."),
    (219, b"["),
    (221, b"]"),
    (220, b"\\"),
    (189, b"-"),
    (187, b"="),
    (191, b"/"),
    (36, b"Home"),
    (35, b"End"),
    (33, b"PageUp"),
    (34, b"PageDown"),
    (45, b"Insert"),
    (8, b"Backspace"),
];

const KEY_ALIASES: &[(&[u8], &[u8])] = &[
    (b"PGUP", b"PageUp"),
    (b"PGDN", b"PageDown"),
    (b"DEL", b"Delete"),
    (b"RETURN", b"Enter"),
    (b"INS", b"Insert"),
    (b"NUMPADADD", b"NumAdd"),
    (b"NUMPADSUBTRACT", b"NumSub"),
    (b"NUM-", b"NumSub"),
    (b"ARROWUP", b"Up"),
    (b"ARROWDOWN", b"Down"),
    (b"ARROWLEFT", b"Left"),
    (b"ARROWRIGHT", b"Right"),
];

// Keep the legacy field size at the native boundary. Internally a key is
// always a complete, terminated token, including any modifiers.
#[derive(Clone, Debug, PartialEq, Eq)]
struct KeyToken([u8; 64]);

impl KeyToken {
    fn as_cstr(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.0).unwrap_or_default()
    }

    fn physical(key: i32, ctrl: bool, shift: bool, alt: bool) -> Option<Self> {
        let mut token = Self([0; 64]);
        let mut pos = 0;
        let mut append = |bytes: &[u8]| {
            let end = pos + bytes.len();
            token
                .0
                .get_mut(..63)?
                .get_mut(pos..end)?
                .copy_from_slice(bytes);
            pos = end;
            Some(())
        };
        if key == 192 && shift && !ctrl && !alt {
            append(b"~")?;
            return Some(token);
        }
        if ctrl {
            append(b"Ctrl+")?;
        }
        if alt {
            append(b"Alt+")?;
        }
        if shift {
            append(b"Shift+")?;
        }
        match key {
            96..=105 => append(&[b'0' + (key - 96) as u8])?,
            65..=90 | 48..=57 => append(&[key as u8])?,
            112..=135 => {
                let number = (key - 111) as u8;
                append(b"F")?;
                if number >= 10 {
                    append(&[b'0' + number / 10])?;
                }
                append(&[b'0' + number % 10])?;
            }
            _ => append(KEY_NAMES.iter().find(|(code, _)| *code == key)?.1)?,
        }
        Some(token)
    }

    fn parse(input: &[u8]) -> Option<Self> {
        if input.len() > 1 && input.contains(&b',') && !input.ends_with(b"+,") {
            let mut keys = Self([0; 64]);
            let mut n = 0;
            for part in input.split(|b| *b == b',') {
                let key = part.trim_ascii();
                if n >= 3
                    || key.len() != 1
                    || !key[0].is_ascii_alphanumeric()
                    || n == 0 && !key[0].is_ascii_alphabetic()
                {
                    return None;
                }
                if n > 0 {
                    keys.0[n * 3 - 2] = b',';
                    keys.0[n * 3 - 1] = b' ';
                }
                keys.0[n * 3] = key[0].to_ascii_uppercase();
                n += 1;
            }
            return Some(keys);
        }
        let mut bytes = [0; 84];
        let mut used = 0;
        for &byte in input {
            if byte.is_ascii_whitespace() || byte == 11 {
                continue;
            }
            *bytes.get_mut(used)? = byte.to_ascii_uppercase();
            used += 1;
        }
        let mut base = &bytes[..used];
        let mut flags = 0;
        while let Some(separator) = base.iter().position(|&c| c == b'+') {
            if base == b"NUM+" {
                base = b"NumAdd";
                break;
            }
            let flag = match &base[..separator] {
                b"CTRL" | b"CONTROL" | b"CMD" | b"CMDORCTRL" | b"META" => 1,
                b"ALT" | b"OPTION" => 2,
                b"SHIFT" => 4,
                _ => return None,
            };
            if flags & flag != 0 {
                return None;
            }
            flags |= flag;
            base = &base[separator + 1..];
        }
        if base == b"~" {
            base = b"`";
            flags |= 4;
        }
        if let Some((_, name)) = KEY_ALIASES.iter().find(|(alias, _)| *alias == base) {
            base = name;
        }
        let code = match base {
            [letter] if letter.is_ascii_alphanumeric() => i32::from(*letter),
            [b'F', digits @ ..]
                if (1..=2).contains(&digits.len()) && digits.iter().all(u8::is_ascii_digit) =>
            {
                let n = digits
                    .iter()
                    .fold(0, |acc, digit| acc * 10 + i32::from(digit - b'0'));
                if !(1..=24).contains(&n) {
                    return None;
                }
                111 + n
            }
            _ => {
                KEY_NAMES
                    .iter()
                    .find(|(_, name)| name.eq_ignore_ascii_case(base))?
                    .0
            }
        };
        if matches!(code, 115 | 9) && flags & 2 != 0 {
            return None;
        }
        Self::physical(code, flags & 1 != 0, flags & 4 != 0, flags & 2 != 0)
    }
}

fn parse_keys(keys: &CStr) -> Option<Vec<KeyToken>> {
    if keys.to_bytes().len() >= 512 {
        return None;
    }
    let mut result = Vec::new();
    if !keys.is_empty() {
        for part in keys.to_bytes().split(|&c| c == b'|') {
            let key = KeyToken::parse(part)?;
            if !result.contains(&key) {
                if result.len() == 4 {
                    return None;
                }
                result.push(key);
            }
        }
    }
    Some(result)
}

/// # Safety
/// Supply a terminated input and space for 64 bytes at out. They may overlap.
#[no_mangle]
pub unsafe extern "C" fn normalize_key(input: *mut i8, out: *mut i8) -> bool {
    if input.is_null() || out.is_null() {
        return false;
    }
    // SAFETY: finish reading the input before touching the output.
    let Some(token) = KeyToken::parse(unsafe { CStr::from_ptr(input) }.to_bytes()) else {
        return false;
    };
    let bytes = token.as_cstr().to_bytes_with_nul();
    // SAFETY: the result comes from local storage and fits in the caller's 64 bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out.cast(), bytes.len());
    }
    true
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
        return plan_view || three;
    }
    if a.is(c"category", c"tool") {
        return plan_view || a.is(c"id", c"select") || (three && a.flag(c"in3d"));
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

/// # Safety
/// Pass a terminated shortcut token on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn shortcut_token(view: i32, token: *mut i8) -> i32 {
    if token.is_null() {
        return 0;
    }
    // SAFETY: binding lookup only reads the current tables and selection.
    unsafe {
        ShortcutMap::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().prefs.get()),
            view,
        )
        .resolve(CStr::from_ptr(token), || cad_selected(app().sel.get()))
    }
}

/// Resolve a custom two- or three-stroke shortcut on the editor thread.
pub fn shortcut_sequence(prefix: &[u8]) -> (bool, i32) {
    if !editor_available() {
        return (false, 0);
    }
    unsafe {
        read_shortcuts(|map, _| {
            ShortcutMap {
                view: shortcut_context(),
                ..map
            }
            .sequence(prefix)
        })
    }
}

#[no_mangle]
pub unsafe extern "C" fn shortcut_for_view(
    view: i32,
    key: i32,
    ctrl: bool,
    shift: bool,
    alt: bool,
) -> i32 {
    let Some(token) = KeyToken::physical(key, ctrl, shift, alt) else {
        return 0;
    };
    // SAFETY: the shortcut is complete and lives through this lookup.
    unsafe {
        ShortcutMap::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().prefs.get()),
            view,
        )
        .resolve(token.as_cstr(), || cad_selected(app().sel.get()))
    }
}

#[no_mangle]
pub unsafe extern "C" fn shortcut_command(key: i32, ctrl: bool, shift: bool, alt: bool) -> i32 {
    return shortcut_for_view(shortcut_context(), key, ctrl, shift, alt);
}

#[no_mangle]
pub unsafe extern "C" fn layout_shortcut(key: i32, ctrl: bool, shift: bool, alt: bool) -> i32 {
    let cmd: i32 = shortcut_for_view(SHEETS, key, ctrl, shift, alt);
    return if (LY_SEND..=LY_NEXT).contains(&cmd) || matches!(cmd, LAYOUT_OPTIONS | PLAN_INFO) {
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

/// # Safety
/// Borrow a live command on the editor thread. The result is read-only
/// and expires on the next edit of the key bindings or command tables.
#[no_mangle]
pub unsafe extern "C" fn hotkey_text(a: *mut Json) -> *mut i8 {
    // SAFETY: caller keeps the action available through lookup.
    let view = shortcut_context();
    unsafe {
        ShortcutMap::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().prefs.get()),
            view,
        )
        .caption(PlanRef::from_raw(a))
        .as_ptr()
        .cast_mut()
    }
}

static KEY_VIEWS: [i32; 4] = [PLAN_VIEW, ORBIT_VIEW, SHEETS, ESTIMATE];
const KEY_VIEW_LABELS: [&CStr; 4] = [c"Plan", c"3D", c"Layout", c"Materials List"];

struct EditorKey {
    keys: &'static CStr,
    label: &'static CStr,
    group: &'static CStr,
    mask: u32,
}
const EDITOR_KEYS: [EditorKey; 20] = [
    EditorKey {
        keys: c"Esc",
        label: c"Cancel, clear the selection or return to the previous tool",
        group: c"Plan editing",
        mask: 1,
    },
    EditorKey {
        keys: c"Shift+Esc",
        label: c"Go forward to the next tool",
        group: c"Plan editing",
        mask: 1,
    },
    EditorKey {
        keys: c"Backspace",
        label: c"Delete the selection or remove the last sketch point",
        group: c"Plan editing",
        mask: 1,
    },
    EditorKey {
        keys: c"Enter",
        label: c"Open the selected object",
        group: c"Plan editing",
        mask: 1,
    },
    EditorKey {
        keys: c"Arrows",
        label: c"Nudge by one snap grid step or scroll the plan",
        group: c"Plan editing",
        mask: 1,
    },
    EditorKey {
        keys: c"Shift+Arrows",
        label: c"Nudge by one drawing grid step",
        group: c"Plan editing",
        mask: 1,
    },
    EditorKey {
        keys: c"Tab / Enter",
        label: c"Enter coordinates or draw to a typed length",
        group: c"Drawing walls",
        mask: 1,
    },
    EditorKey {
        keys: c"Shift+Click / Ctrl+Click",
        label: c"Add to the selection or toggle an object",
        group: c"Plan editing",
        mask: 1,
    },
    EditorKey {
        keys: c"Shift+Drag / Ctrl+Drag",
        label: c"Add or toggle objects inside the marquee",
        group: c"Plan editing",
        mask: 1,
    },
    EditorKey {
        keys: c"Right-click",
        label: c"Select an object and open its context menu",
        group: c"Plan editing",
        mask: 1,
    },
    EditorKey {
        keys: c"Both mouse buttons",
        label: c"Cancel the current action",
        group: c"Plan editing",
        mask: 1,
    },
    EditorKey {
        keys: c"Wheel",
        label: c"Zoom about the pointer",
        group: c"Navigation",
        mask: 1,
    },
    EditorKey {
        keys: c"Middle drag",
        label: c"Pan the plan",
        group: c"Navigation",
        mask: 1,
    },
    EditorKey {
        keys: c"Shift",
        label: c"Restrict angles while drawing or dragging",
        group: c"Hold keys",
        mask: 1,
    },
    EditorKey {
        keys: c"Ctrl",
        label: c"Move without angle, grid or object snaps",
        group: c"Hold keys",
        mask: 1,
    },
    EditorKey {
        keys: c"S",
        label: c"Suspend object snaps",
        group: c"Hold keys",
        mask: 1,
    },
    EditorKey {
        keys: c"Alt / Right drag",
        label: c"Draw walls continuously",
        group: c"Hold keys",
        mask: 1,
    },
    EditorKey {
        keys: c"W A S D / Arrows",
        label: c"Move, hold Shift to run",
        group: c"Walkthrough",
        mask: 2,
    },
    EditorKey {
        keys: c"Esc",
        label: c"Release the mouse or leave the walkthrough",
        group: c"Walkthrough",
        mask: 2,
    },
    EditorKey {
        keys: c"R / Shift+R",
        label: c"Rotate the selection by 90 degrees",
        group: c"Classic keys",
        mask: 1,
    },
];
fn key_mask(a: PlanRef<'_>) -> u32 {
    KEY_VIEWS.iter().enumerate().fold(0, |mask, (i, &view)| {
        mask | (u32::from(allowed(a, view)) << i)
    })
}

fn key_scope(mask: u32) -> CString {
    if mask == 15 {
        return c"All views".into();
    }
    let names: Vec<_> = KEY_VIEW_LABELS
        .iter()
        .enumerate()
        .filter(|(i, _)| mask & (1 << i) != 0)
        .map(|(_, name)| name.to_bytes())
        .collect();
    CString::new(names.join(&b", "[..])).unwrap_or_default()
}

struct KeyRow {
    fields: [CString; 4],
    shortcut: Option<EditableKey>,
}

struct EditableKey {
    id: CString,
    keys: CString,
    hint: CString,
    aliases: CString,
    custom: bool,
}

impl KeyRow {
    fn id(&self) -> Option<&CStr> {
        self.shortcut.as_ref().map(|item| item.id.as_c_str())
    }

    fn compare(&self, other: &Self, column: usize) -> std::cmp::Ordering {
        name_order(&self.fields[column], &other.fields[column])
            .then_with(|| name_order(&self.fields[0], &other.fields[0]))
    }

    fn description(&self) -> Vec<u16> {
        let mut detail = Vec::new();
        let mut label = &self.fields[0];
        if let Some(item) = &self.shortcut {
            if item.custom {
                detail.extend("Custom shortcut. ".encode_utf16());
            }
            if !item.hint.is_empty() {
                label = &item.hint;
            }
        }
        detail.extend(windows_units(label).take(1535 - detail.len()));
        detail.push(0);
        detail
    }
}

#[derive(Default)]
struct KeyDialog {
    layout: DialogFrame,
    sort: Option<usize>,
    reverse: bool,
    rows: Vec<KeyRow>,
    can_reset: bool,
    classic: bool,
}

impl KeyDialog {
    fn tags(&self) -> Vec<i64> {
        list_tags(&self.rows, self.reverse, |a, b| match self.sort {
            Some(col) => a.compare(b, col),
            None => std::cmp::Ordering::Equal,
        })
    }

    fn column(&mut self, column: i32) -> bool {
        if !(0..4).contains(&column) {
            return false;
        }
        self.reverse = self.sort == Some(column as usize) && !self.reverse;
        self.sort = Some(column as usize);
        true
    }

    fn refresh(&mut self, keys: ShortcutMap<'_>, context: i32, selected_cad: bool) {
        let views = if (1..=4).contains(&context) {
            1 << (context - 1)
        } else {
            15
        };
        self.can_reset = keys.custom().count() > 0;
        self.classic = keys.prefs.is(c"hotkeyPreset", c"classic");
        self.rows.clear();
        for action in keys.library.field(c"actions").children() {
            let mask = key_mask(action);
            if mask & views == 0 || command_for(keys.library, action.id().to_bytes()) == 0 {
                continue;
            }
            let path = action.text(c"path");
            let path = if path.is_empty() {
                action.text(c"menu")
            } else {
                path
            };
            self.rows.push(KeyRow {
                fields: [
                    action.text(c"label").into(),
                    keys.keys_text(action, Some(mask & views), selected_cad),
                    key_scope(mask),
                    path.into(),
                ],
                shortcut: Some(EditableKey {
                    id: action.id().into(),
                    keys: keys.keys_text(action, None, selected_cad),
                    hint: action.text(c"hint").into(),
                    aliases: action.text(c"aliases").into(),
                    custom: !keys.custom().field(action.id()).is_null(),
                }),
            });
        }
        let count = EDITOR_KEYS.len() - usize::from(!self.classic);
        for item in &EDITOR_KEYS[..count] {
            if item.mask & views != 0 {
                self.rows.push(KeyRow {
                    fields: [
                        item.label.into(),
                        item.keys.into(),
                        key_scope(item.mask),
                        item.group.into(),
                    ],
                    shortcut: None,
                });
            }
        }
    }
}

#[derive(Debug)]
enum KeyWarning {
    InUse(String),
    Reassign(String),
}

impl ShortcutMap<'_> {
    fn keys_text(self, action: PlanRef<'_>, display: Option<u32>, selected_cad: bool) -> CString {
        let bindings = self.bindings(action);
        let extra = self.custom().field(action.id()).is_null();
        let silent = action
            .field(c"silentKeys")
            .children()
            .filter(|key| extra && !has_binding(bindings, key.as_text()));
        let mut result = Vec::new();
        let command = command_for(self.library, action.id().to_bytes());
        for key in bindings.children().chain(silent) {
            let token = key.as_text();
            if token.is_empty() {
                continue;
            }
            if let Some(mask) = display {
                let active = KEY_VIEWS.iter().enumerate().any(|(i, &view)| {
                    mask & (1 << i) != 0
                        && Self { view, ..self }.resolve(token, || selected_cad) == command
                });
                if !active {
                    continue;
                }
            }
            if result.len() + token.to_bytes().len() + 3 >= 256 {
                break;
            }
            if !result.is_empty() {
                result.extend(if display.is_some() { b" / " } else { b" | " });
            }
            result.extend_from_slice(token.to_bytes());
        }
        CString::new(result).unwrap_or_default()
    }

    // Resolve every conflict while the current tables are stable. A prompt
    // may dispatch more messages, so no row or catalog borrow may escape.
    fn conflicts(
        self,
        id: &CStr,
        assign: &[KeyToken],
        selected_cad: bool,
    ) -> Option<Vec<KeyWarning>> {
        let actions = self.library.field(c"actions");
        let action = actions.find_id(id);
        if action.is_null() {
            return None;
        }
        let mask = key_mask(action);
        for entry in self.custom().children() {
            let Some(name) = entry.key() else { continue };
            if name == id {
                continue;
            }
            let other = actions.find_id(name);
            if other.is_null() || mask & key_mask(other) == 0 {
                continue;
            }
            if let Some(key) = assign.iter().find(|k| has_binding(entry, k.as_cstr())) {
                return Some(vec![KeyWarning::InUse(format!(
                    "{} is assigned to {} in the same view. Change that shortcut first or choose another key.",
                    key.as_cstr().to_string_lossy(), other.text(c"label").to_string_lossy()))]);
            }
        }
        let mut warnings = Vec::new();
        let own = command_for(self.library, id.to_bytes());
        for key in assign {
            let token = key.as_cstr();
            if has_binding(self.custom().field(id), token) {
                continue;
            }
            for (i, &view) in KEY_VIEWS.iter().enumerate() {
                if mask & (1 << i) == 0 {
                    continue;
                }
                let other = Self { view, ..self }.resolve(token, || selected_cad);
                if other == 0 || other == own {
                    continue;
                }
                warnings.push(KeyWarning::Reassign(format!(
                    "{} runs {} in {}. Assign it to {} instead in the views where both commands are available?",
                    token.to_string_lossy(), action_label(self.library, other).to_string_lossy(),
                    KEY_VIEW_LABELS[i].to_string_lossy(), action.text(c"label").to_string_lossy())));
                break;
            }
        }
        Some(warnings)
    }
}

// The closure must be a read-only operation on the editor thread. The
// higher-ranked borrow prevents returning a reference into the live tables.
unsafe fn read_shortcuts<R>(read: impl for<'a> FnOnce(ShortcutMap<'a>, bool) -> R) -> R {
    let map = unsafe {
        ShortcutMap::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().prefs.get()),
            PLAN_VIEW,
        )
    };
    read(map, unsafe { cad_selected(app().sel.get()) })
}

enum KeyChange<'a> {
    Assign(&'a CStr, &'a [KeyToken]),
    Reset(&'a CStr),
    ResetAll,
}

impl KeyChange<'_> {
    fn apply(self, mut prefs: PlanEdit<'_>) -> Option<json::Owned> {
        let old = prefs.view().field(c"hotkeys").duplicate();
        if prefs.view().field(c"hotkeys").kind() != OBJECT {
            prefs.replace(c"hotkeys", json::Owned::empty_object());
        }
        match self {
            Self::Assign(id, keys) => prefs
                .field(c"hotkeys")
                .set_strings(id, keys.iter().map(KeyToken::as_cstr)),
            Self::Reset(id) => prefs.field(c"hotkeys").unset(id),
            Self::ResetAll => prefs.unset(c"hotkeys"),
        }
        if prefs.view().field(c"hotkeys").count() == 0 {
            prefs.unset(c"hotkeys");
        }
        old
    }
}

fn restore_keys(mut prefs: PlanEdit<'_>, old: Option<json::Owned>) {
    if let Some(old) = old {
        prefs.replace(c"hotkeys", old);
    } else {
        prefs.unset(c"hotkeys");
    }
}

unsafe fn save_hotkeys(window: DialogWindow<'_>, change: KeyChange<'_>) -> bool {
    if !window.is_live() {
        return false;
    }
    // SAFETY: on the editor thread. No borrow of the live preferences
    // overlaps disk I/O, a UI update or another message dispatch.
    let old = change.apply(unsafe { PlanEdit::from_raw(app().prefs.get()) });
    if unsafe { preferences_save() } {
        unsafe { update_ui() };
        return true;
    }
    restore_keys(unsafe { PlanEdit::from_raw(app().prefs.get()) }, old);
    if window.is_live() {
        unsafe {
            native_prompt(
                window.handle,
                wide_ptr!(
            "Windows could not save the shortcut changes. The previous shortcuts are still in use."
        ),
                wide_ptr!("Keyboard Shortcuts"),
                48,
            );
        }
    }
    false
}

unsafe fn confirm_keys(window: DialogWindow<'_>, id: &CStr, keys: &[KeyToken]) -> bool {
    // SAFETY: the read returns only owned messages.
    let Some(warnings) = (unsafe { read_shortcuts(|map, cad| map.conflicts(id, keys, cad)) })
    else {
        return false;
    };
    for warning in warnings {
        if !window.is_live() {
            return false;
        }
        let (message, flags) = match warning {
            KeyWarning::InUse(text) => (text, 48),
            KeyWarning::Reassign(text) => (text, 4 | 32 | 256),
        };
        let mut message: Vec<_> = message.encode_utf16().chain([0]).collect();
        // SAFETY: the local terminated message outlives the modal prompt.
        let answer = unsafe {
            native_prompt(
                window.handle,
                message.as_mut_ptr(),
                wide_ptr!("Keyboard Shortcuts"),
                flags,
            )
        };
        if flags == 48 || answer != 6 {
            return false;
        }
    }
    window.is_live()
}

unsafe fn edit_shortcut(window: DialogWindow<'_>, row: &KeyRow, item: &EditableKey) -> bool {
    let mut fields = [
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
            options: row.fields[2].as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Shortcut"),
            path: c"_clear".as_ptr().cast_mut(),
            label: wide_ptr!("Remove shortcut"),
            type_: READ_FIELD,
            options: c"Clear the Keys field to unassign.".as_ptr().cast_mut(),
            ..Default::default()
        },
    ];
    let mut data = json::Owned::empty_object();
    data.edit().set_text(c"keys", &item.keys);
    let mut title = [0; 256];
    write_wide(&mut title, &row.fields[0]);
    let mut ui = Inspector {
        title: title.as_mut_ptr(),
        target: data.as_mut_ptr(),
        fields: fields.as_mut_ptr(),
        count: fields.len() as i32,
        owner: window.handle,
        ..Default::default()
    };
    // SAFETY: the row, descriptors and private draft live through each
    // modal edit. The parent cannot change rows during nested dispatch.
    while window.is_live() && unsafe { inspect_settings(&raw mut ui) } && window.is_live() {
        let Some(assign) = parse_keys(data.view().text(c"keys")) else {
            unsafe {
                native_prompt(window.handle, wide_ptr!("Use Ctrl+Shift+M, F10 or a sequence like W, A. Separate up to four keys or sequences with | or leave empty."), wide_ptr!("Keyboard Shortcuts"), 48);
            }
            continue;
        };
        if unsafe { confirm_keys(window, &item.id, &assign) } {
            return unsafe { save_hotkeys(window, KeyChange::Assign(&item.id, &assign)) };
        }
    }
    false
}

fn key_match(fields: &[[u16; 512]; 4], query: &[u16]) -> bool {
    fields
        .iter()
        .any(|f| SearchLocale::Invariant.contains(f, query))
}

unsafe fn key_row(h: *mut c_void, d: &KeyDialog) -> Option<&KeyRow> {
    // SAFETY: the keyboard dialog uses a single-selection list in slot 10.
    let index = unsafe {
        let list = GetDlgItem(h, 10);
        let selected = SendMessageW(list, 4096 + 12, u64::MAX, 2) as i32;
        list_row_number(list, selected, d.rows.len())?
    };
    d.rows.get(index)
}

unsafe fn key_detail(h: *mut c_void, d: &KeyDialog) {
    let row = unsafe { key_row(h, d) };
    let item = row.and_then(|r| r.shortcut.as_ref());
    let mut description = row.map_or_else(|| vec![0], KeyRow::description);
    // SAFETY: the dialog owns these controls. SetDlgItemText copies the
    // terminated description before the local buffer goes away.
    unsafe {
        EnableWindow(GetDlgItem(h, 14), item.is_some() as i32);
        EnableWindow(
            GetDlgItem(h, 15),
            item.is_some_and(|item| item.custom) as i32,
        );
        EnableWindow(GetDlgItem(h, 16), d.can_reset as i32);
        SetDlgItemTextW(h, 17, description.as_mut_ptr());
    }
}

unsafe fn fill_key_list(window: DialogWindow<'_>, d: &KeyDialog, selected: Option<&CStr>) {
    let h = window.handle;
    let mut query = [0; 256];
    // SAFETY: the query buffer has exactly the reported length. The control
    // may send notifications, but the callback holds the only dialog edit.
    let (list, all) = unsafe {
        let list = GetDlgItem(h, 10);
        GetDlgItemTextW(h, 11, query.as_mut_ptr(), query.len() as i32);
        let all = IsDlgButtonChecked(h, 13) == 1;
        SendMessageW(list, 11, 0, 0);
        SendMessageW(list, 4096 + 9, 0, 0);
        (list, all)
    };
    let mut picked = None;
    for (row, tag) in d.rows.iter().zip(d.tags()) {
        if !all && row.fields[1].is_empty() {
            continue;
        }
        let mut fields = [[0; 512]; 4];
        for (out, field) in fields.iter_mut().zip(&row.fields) {
            write_wide(out, field);
        }
        if !key_match(&fields, &query) {
            let Some(shortcut) = row.shortcut.as_ref().filter(|k| !k.aliases.is_empty()) else {
                continue;
            };
            let mut aliases = [0; 512];
            write_wide(&mut aliases, &shortcut.aliases);
            if !SearchLocale::Invariant.contains(&aliases, &query) {
                continue;
            }
        }
        if !window.is_live() {
            return;
        }
        // SAFETY: all four local strings are terminated, and the tag
        // contains only integers. Windows copies them synchronously.
        let pos = unsafe { insert_tagged_row(list, fields.each_ref().map(|f| &f[..]), tag) };
        if pos >= 0 && selected.is_some() && row.id() == selected {
            picked = Some(tag);
        }
    }
    if !window.is_live() {
        return;
    }
    // SAFETY: only local structures are used in the list messages. Find
    // the stable item tag after sorting so the selection follows the row.
    let n = unsafe {
        if d.sort.is_some() {
            sort_tagged_list(list, None);
        }
        let n = SendMessageW(list, 4096 + 4, 0, 0) as i32;
        if n > 0 {
            let pos = picked.map_or(0, |tag| {
                let mut find = tagLVFINDINFOW {
                    flags: 1,
                    lParam: tag,
                    ..Default::default()
                };
                SendMessageW(list, 4096 + 83, u64::MAX, &raw mut find as i64).max(0) as u64
            });
            let mut state = tagLVITEMW {
                stateMask: 3,
                state: 3,
                ..Default::default()
            };
            SendMessageW(list, 4096 + 43, pos, &raw mut state as i64);
            SendMessageW(list, 4096 + 19, pos, 0);
        }
        n
    };
    let units = if n == 1 { "entry" } else { "entries" };
    let preset = if d.classic { "Classic" } else { "Default" };
    let mut status: Vec<_> = format!("{n} {units}    {preset} shortcuts")
        .encode_utf16()
        .chain([0])
        .collect();
    if window.is_live() {
        // SAFETY: restore redraw after the synchronous list update.
        unsafe {
            SetDlgItemTextW(h, 18, status.as_mut_ptr());
            SendMessageW(list, 11, 1, 0);
            InvalidateRect(list, null_mut(), 1);
            key_detail(h, d);
        }
    }
}

unsafe fn refresh_keys(window: DialogWindow<'_>, d: &mut KeyDialog, selected: Option<&CStr>) {
    let context = unsafe { SendDlgItemMessageW(window.handle, 12, 327, 0, 0) } as i32;
    // SAFETY: build owned rows without calling Windows while inspecting the tables.
    unsafe {
        read_shortcuts(|map, cad| d.refresh(map, context, cad));
        fill_key_list(window, d, selected);
    }
}

unsafe fn key_button(window: DialogWindow<'_>, d: &mut KeyDialog, cmd: i32) {
    let h = window.handle;
    let row = unsafe { key_row(h, d) };
    let selected = row.and_then(KeyRow::id).map(CStr::to_owned);
    // SAFETY: editor dispatch is exclusive. Child dialogs own their
    // changes and check that the parent is still live before committing.
    let changed = unsafe {
        match (cmd, row, row.and_then(|r| r.shortcut.as_ref())) {
            (16, _, _) => {
                native_prompt(
                    h,
                    wide_ptr!("Restore all default keyboard shortcuts?"),
                    wide_ptr!("Keyboard Shortcuts"),
                    32 | 4 | 256,
                ) == 6
                    && save_hotkeys(window, KeyChange::ResetAll)
            }
            (15, _, Some(item)) => save_hotkeys(window, KeyChange::Reset(&item.id)),
            (14, Some(row), Some(item)) => edit_shortcut(window, row, item),
            _ => false,
        }
    };
    if changed && window.is_live() {
        unsafe {
            refresh_keys(window, d, selected.as_deref());
        }
    }
}

unsafe fn key_init(window: DialogWindow<'_>, d: &mut KeyDialog) {
    let h = window.handle;
    static ANCHORS: [DialogAnchor; 10] = [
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

    // SAFETY: this dialog resource defines the controls, their IDs and
    // styles. All titles are terminated and copied before each send returns.
    unsafe {
        d.layout = dialog_layout(h, &ANCHORS);
        SendDlgItemMessageW(h, 11, 197, 255, 0);
        SendDlgItemMessageW(
            h,
            11,
            5377,
            1,
            wide_ptr!("Find a shortcut, command or menu") as i64,
        );
        let list = GetDlgItem(h, 10);
        let combo = GetDlgItem(h, 12);
        SendMessageW(combo, 323, 0, wide_ptr!("All views") as i64);
        for name in KEY_VIEW_LABELS {
            let mut title = [0; 48];
            write_wide(&mut title, name);
            SendMessageW(combo, 323, 0, title.as_ptr() as i64);
        }
        SendMessageW(combo, 334, 0, 0);
        SendMessageW(list, 4096 + 54, 0, 32 | 65536 | 16384 | 16);
        let mut bounds = tagRECT::default();
        GetClientRect(list, &raw mut bounds);
        let width = bounds.right - GetSystemMetricsForDpi(2, window_dpi(h) as u32) - ui_px(4);
        let headings = [
            (37, wide_ptr!("Command")),
            (22, wide_ptr!("Shortcut")),
            (17, wide_ptr!("View")),
            (24, wide_ptr!("Menu or group")),
        ];
        for (i, (weight, title)) in headings.into_iter().enumerate() {
            let mut col = tagLVCOLUMNW {
                mask: 4 | 2,
                cx: width * weight / 100,
                pszText: title,
                ..Default::default()
            };
            SendMessageW(list, 4096 + 97, i as u64, &raw mut col as i64);
        }
        refresh_keys(window, d, None);
        if window.is_live() {
            SetFocus(GetDlgItem(h, 11));
        }
    }
}

unsafe fn key_proc(window: DialogWindow<'_>, d: &mut KeyDialog, msg: u32, wp: u64, lp: i64) -> i64 {
    let h = window.handle;
    if msg == 272 {
        unsafe {
            key_init(window, d);
        }
        return 0;
    }
    if unsafe { resize_dialog(h, d.layout, msg, wp, lp) } {
        return 1;
    }
    if msg == 78 && wp == 10 && lp != 0 {
        // SAFETY: WM_NOTIFY lends the matching header and the payload
        // selected by its code. Copy the fields before sending more messages.
        let note = unsafe { (lp as *const tagNMHDR).read() };
        if note.hwndFrom != unsafe { GetDlgItem(h, 10) } || note.idFrom != 10 {
            return 0;
        }
        match note.code as i32 {
            -101 => unsafe {
                key_detail(h, d);
            },
            -4 => unsafe {
                key_button(window, d, 14);
            },
            -3 if unsafe { (*(lp as *const tagNMITEMACTIVATE)).iItem } >= 0 => unsafe {
                key_button(window, d, 14);
            },
            -108 => {
                let column = unsafe { (*(lp as *const tagNMLISTVIEW)).iSubItem };
                if !d.column(column) {
                    return 0;
                }
                let tags = d.tags();
                unsafe {
                    sort_tagged_list(note.hwndFrom, Some(&tags));
                    let i = SendMessageW(note.hwndFrom, 4096 + 12, u64::MAX, 2);
                    if i >= 0 {
                        SendMessageW(note.hwndFrom, 4096 + 19, i as u64, 0);
                    }
                }
            }
            _ => return 0,
        }
        return 1;
    }
    if msg != 273 {
        return 0;
    }
    let code = (wp & 65535) as i32;
    let notify = ((wp >> 16) & 65535) as i32;
    // SAFETY: all controls belong to this live dialog. Preserve an owned
    // selection across replacement of the visible rows.
    unsafe {
        match (code, notify) {
            (1 | 2, _) => {
                EndDialog(h, i64::from(code));
            }
            (12, 1) => {
                let id = key_row(h, d).and_then(KeyRow::id).map(CStr::to_owned);
                refresh_keys(window, d, id.as_deref());
            }
            (11, 768) | (13, 0) => fill_key_list(window, d, key_row(h, d).and_then(KeyRow::id)),
            (14..=16, 0) => key_button(window, d, code),
            _ => return 0,
        }
    }
    1
}

/// # Safety
/// The desktop and preferences must be initialized for this modal edit.
#[no_mangle]
pub unsafe extern "C" fn shortcut_editor() {
    if !on_editor_thread() {
        return;
    }
    let _guard = EditorGuard::enter();
    let state = std::cell::RefCell::new(KeyDialog::default());
    // SAFETY: the registration owns the state. Notifications during a
    // refill, sort or nested inspector cannot start a second edit.
    unsafe {
        run_dialog(app().main.get(), 221, move |window, msg, wp, lp| {
            if !window.is_live() {
                return 0;
            }
            let Ok(mut d) = state.try_borrow_mut() else {
                return 0;
            };
            key_proc(window, &mut d, msg, wp, lp)
        });
    }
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
    static TOOL_CHANGE: Cell<u64> = const { Cell::new(0) };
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

/// # Safety
/// Run on the editor thread with a live catalog. The tool exclusively
/// owns its options, which must be independent of the catalog.
pub(crate) unsafe fn select_placement_item(item: PlanRef<'_>) -> bool {
    let editor = app();
    if editor.tool.get() != PLACE || item.is_null() {
        return false;
    }
    let items = unsafe { PlanRef::from_raw(scene_library().data) }.field(c"items");
    let Some(index) = items.child_index(item.as_ptr().cast_mut()) else {
        return false;
    };
    let identity = items.at(index).as_ptr().cast_mut();
    if editor.item.get() != identity {
        ACTIVE_ITEM.set(index);
        editor.item.set(identity);
        let variant = editor.variant.get();
        if matches!(variant, STRUCT_COLUMN | STRUCT_SOFFIT) {
            editor.structure_items.as_array_of_cells()[usize::from(variant == STRUCT_SOFFIT)]
                .set(identity);
        }
        // SAFETY: no messages are sent during this option change.
        unsafe { PlanEdit::from_raw(editor.tool_options.get()) }.unset(c"width");
    }
    true
}

/// # Safety
/// Called on the editor thread with initialized catalog and tool options.
/// The input is an identity and may have left the catalog.
#[no_mangle]
pub unsafe extern "C" fn choose_placement_item(item: *mut Json) {
    if !editor_available() {
        return;
    }
    let row = unsafe { PlanRef::from_raw(scene_library().data) }
        .field(c"items")
        .resolve_child(item);
    unsafe { select_placement_item(row) };
}

pub(crate) fn tool_generation() -> u64 {
    TOOL_CHANGE.get()
}

/// A nested command can select the same tool on the same plan. Matching
/// just the tool number or plan address would overwrite that newer choice.
#[derive(Clone, Copy)]
struct ToolChange {
    generation: u64,
    plan: *mut Json,
    instance: u32,
}

impl ToolChange {
    fn next() -> Self {
        let doc = app().doc.get();
        Self {
            generation: TOOL_CHANGE.get().wrapping_add(1),
            plan: doc.plan,
            instance: doc.instance,
        }
    }
    fn begin() -> Self {
        let pending = Self::next();
        TOOL_CHANGE.set(pending.generation);
        pending
    }
    fn current(self) -> bool {
        if !editor_available() || TOOL_CHANGE.get() != self.generation {
            return false;
        }
        let doc = app().doc.get();
        doc.plan == self.plan && doc.instance == self.instance
    }
    fn selected(self, base: i32) -> bool {
        self.current() && app().tool.get() == base
    }
}

unsafe fn activate(base: i32) -> Option<ToolChange> {
    if !editor_available() {
        return None;
    }
    let request = ToolChange::begin();
    let variant = ACTIVATING_VARIANT.replace(0);
    let editor = app();
    if !RESTORING_TOOL.get()
        && !editor.resume_tool.get()
        && (SELECT_TOOL..END_TOOLS).contains(&editor.tool.get())
        && !edit_variant(variant)
    {
        let choice = unsafe { tool_choice() };
        if choice.tool != base || choice.variant != variant {
            TOOL_HISTORY.with_borrow_mut(|history| {
                history.push(false, choice);
                history.next.clear();
            });
        }
    }
    unsafe { cancel_drag() };
    if !request.current() {
        return None;
    }
    if solar_drag(editor.mouse_nav.get()) {
        unsafe { nav_reset() };
        if !request.current() {
            return None;
        }
    }
    ACTIVE_ITEM.set(if base == PLACE {
        item_index(
            unsafe { PlanRef::from_raw(scene_library().data) },
            c"items",
            editor.item.get(),
        )
    } else {
        -1
    });
    unsafe { clear_variant() };
    editor.tool.set(base);
    editor.stair_kind.set(0);
    editor.style.set(null_mut());
    if base != SELECT_TOOL {
        editor.clear_selection();
    }
    Some(request)
}

/// # Safety
/// The native host owns the desktop and its tool state on this thread.
#[no_mangle]
pub unsafe extern "C" fn activate_tool(base: i32) {
    unsafe { activate(base) };
}

/// # Safety
/// Called by the desktop host with live control handles and document.
/// Each control call may synchronously start a different tool.
pub unsafe fn select_desktop_tool(command: i32) {
    // begin_tool publishes the completed variant and its options together.
    let variant_pending = ACTIVATING_VARIANT.get() != 0;
    let Some(request) = (unsafe { activate(command) }) else {
        return;
    };
    if !workspace_active().is_null() {
        unsafe { show_view(PLAN_VIEW) };
        if !request.selected(command) {
            return;
        }
    }
    let editor = app();
    if editor.view.get() != PLAN_VIEW
        && !matches!(command, PAINT_TOOL | SELECT_TOOL)
        && !camera_placement(command)
    {
        let electrical = command == PLACE
            && unsafe { PlanRef::from_raw(scene_library().data) }
                .field(c"items")
                .resolve_child(editor.item.get())
                .has(c"electrical");
        if !electrical {
            unsafe { show_view(PLAN_VIEW) };
            if !request.selected(command) {
                return;
            }
        }
    }
    if !variant_pending {
        unsafe { update_ui() };
    }
    if !request.selected(command) {
        return;
    }
    let focus = if editor.view.get() == PLAN_VIEW {
        editor.canvas.get()
    } else {
        editor.gl.get()
    };
    if !focus.is_null() {
        unsafe { SetFocus(focus) };
    }
    if !variant_pending && request.selected(command) {
        unsafe { redraw() };
    }
}

unsafe fn step_tool(forward: bool) -> bool {
    if RESTORING_TOOL.get() {
        return false;
    }
    // Take ownership before dispatch. set_tool may pump window messages,
    // change the document or clear the history while restoring this tool.
    while let Some(c) = TOOL_HISTORY.with_borrow_mut(|history| history.pop(forward)) {
        let item = unsafe { PlanRef::from_raw(scene_library().data) }
            .field(c"items")
            .at(c.item)
            .as_ptr()
            .cast_mut();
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
            let pending = ToolChange::next();
            if c.tool == PLACE {
                app().item.set(item);
            }
            set_tool(c.tool);
            if !pending.selected(c.tool) {
                return false;
            }
            app().stair_kind.set(c.stair);
            let style = unsafe { PlanRef::from_raw(scene_library().data) }
                .field(c"styles")
                .at(c.style);
            app().style.set(style.as_ptr().cast_mut());
            app().variant.set(c.variant);
            unsafe { replace_tool_options(c.defaults) };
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

/// Detach all three native ownership slots before retiring them.
unsafe fn clear_variant() {
    let editor = app();
    let retired = [
        editor.arc_track.take(),
        editor.sketch.take(),
        editor.tool_options.take(),
    ];
    editor.sketch_done.set(None);
    editor.variant.set(0);
    editor.corner_hover.set(false);
    editor.placement_angle.set(0.0);
    editor.bending.set(false);
    for root in retired {
        // Each slot holds its own detached tree or null.
        std::mem::drop(unsafe { json::Owned::take_root(root) });
    }
}

/// # Safety
/// Clear only the active editor's exclusively owned tool state.
#[no_mangle]
pub unsafe extern "C" fn reset_variant() {
    if !editor_available() {
        return;
    }
    ToolChange::begin();
    unsafe { clear_variant() };
}

/// # Safety
/// Both roots must be independent of the document and any active callback.
unsafe fn replace_tool_options(next: Option<json::Owned>) {
    let previous = app()
        .tool_options
        .replace(next.map_or(null_mut(), json::Owned::into_raw));
    std::mem::drop(unsafe { json::Owned::take_root(previous) });
}

/// # Safety
/// The editor thread owns the tool and drawing. Do not keep any editor
/// borrows across the host call. A nested selection invalidates this request.
pub(crate) unsafe fn switch_tool(base: i32) -> bool {
    if !editor_available() {
        return false;
    }
    let pending = ToolChange::next();
    unsafe { set_tool(base) };
    pending.selected(base)
}

/// Retain ownership until the host has completed the intended activation.
/// In particular, an intervening activation with the same base tool wins.
unsafe fn begin_tool(
    base: i32,
    cmd: i32,
    options: Option<json::Owned>,
    sketch: Option<(bool, Option<SketchDone>)>,
) {
    if !editor_available() {
        return;
    }
    let pending = ToolChange::next();
    scoped_value(&ACTIVATING_VARIANT, cmd, || unsafe { set_tool(base) });
    if !pending.selected(base) {
        return;
    }
    let editor = app();
    editor.variant.set(cmd);
    unsafe { replace_tool_options(options) };
    if let Some((closed, finish)) = sketch {
        editor.sketch_closed.set(closed);
        editor.sketch_done.set(finish);
    }
    unsafe {
        remember_action(cmd);
        update_ui();
    }
    if pending.selected(base) {
        unsafe { redraw() };
    }
}

/// # Safety
/// Run on the editing thread. No drawing or selection borrow may span
/// the host's set_tool call.
pub(crate) unsafe fn begin_variant(base: i32, cmd: i32, options: Option<json::Owned>) {
    unsafe { begin_tool(base, cmd, options, None) };
}

/// # Safety
/// The finish procedure must accept a temporary, exclusively borrowed
/// point list on the editing thread and must not retain or release it.
pub(crate) unsafe fn begin_sketch(
    base: i32,
    cmd: i32,
    closed: bool,
    finish: Option<SketchDone>,
    options: Option<json::Owned>,
) {
    unsafe { begin_tool(base, cmd, options, Some((closed, finish))) };
}

/// # Safety
/// The host transfers a detached, editable options root or null. The
/// caller must not access it again, even when activation is interrupted.
#[no_mangle]
pub unsafe extern "C" fn start_variant(base: i32, cmd: i32, options: *mut Json) {
    let options = unsafe { json::Owned::take_root(options) };
    unsafe { begin_variant(base, cmd, options) };
}

#[no_mangle]
pub unsafe extern "C" fn extra_command(cmd: i32) -> bool {
    match cmd {
        PERSONAL_LIBRARY => {
            unsafe { crate::browsers::personal_library() };
            return true;
        }
        PROJECT_IMPORT => {
            unsafe { crate::project_import::show() };
            return true;
        }
        REDLINES => {
            unsafe { crate::redlines::show() };
            return true;
        }
        WALL_INSULATION => {
            unsafe { crate::insulation::show() };
            return true;
        }
        MATERIAL_GENERATOR => {
            unsafe { crate::material_generator::show() };
            return true;
        }
        ASSISTANT_REVIEW => {
            unsafe { crate::assistant::show() };
            return true;
        }
        ESTIMATE_IMPORT => {
            unsafe { crate::price_import::show() };
            return true;
        }
        SMART_MACROS => {
            unsafe { crate::smart_macros::show() };
            return true;
        }
        OBJECT_PROPERTIES => {
            unsafe { crate::property_browser::show() };
            return true;
        }
        VIEW_LABELS => {
            unsafe { crate::view_labels::show() };
            return true;
        }
        ASSEMBLIES => {
            unsafe { crate::construction::show() };
            return true;
        }
        DRAWING_INSPECTOR => {
            unsafe { crate::drawing_check::show() };
            return true;
        }
        OFFICE_STANDARDS => {
            unsafe { crate::office_standards::show() };
            return true;
        }
        COMPARE_REVISIONS => {
            unsafe { crate::revisions::show() };
            return true;
        }
        RENOVATION => {
            unsafe { crate::renovation::show() };
            return true;
        }
        GENERATE_SET => {
            unsafe { crate::sheet_sets::show() };
            return true;
        }
        COMPLETE_ESTIMATE => {
            unsafe { crate::estimate_review::show() };
            return true;
        }
        TRACE_PLAN => {
            unsafe { crate::floor_import::show() };
            return true;
        }
        DETAIL_BROWSER | IMPORT_DETAILS | EXPORT_DETAIL => {
            unsafe { crate::standards::detail_library::command(cmd) };
            return true;
        }
        CAD_DETAILS => {
            unsafe { crate::blocks::manage_details() };
            return true;
        }
        DETAIL_DESIGNATIONS => {
            unsafe { crate::designations::manage_designations() };
            return true;
        }
        DETAIL_SHEET => {
            unsafe { crate::detail_sheets::create_detail_sheet() };
            return true;
        }
        PROJECT_STANDARDS => {
            unsafe { crate::standards::manage_standards() };
            return true;
        }
        X18_LIBRARY => {
            unsafe { crate::browsers::choose_inventory_entry() };
            return true;
        }
        STYLE_PALETTES => {
            unsafe { crate::palettes::manage_palettes() };
            return true;
        }
        _ => {}
    }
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
    if cabinet_action(cmd) {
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
    if draw_counter(a, b) {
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

/// The current drawing, preferences and transient selection are borrowed
/// only during command calculation. All output is owned before any send.
struct CommandContext<'a> {
    library: PlanRef<'a>,
    drawing: PlanRef<'a>,
    preferences: PlanRef<'a>,
    lens: PlanRef<'a>,
    refs: PlanRef<'a>,
    faces: FaceView<'a>,
    slots: Vec<Option<SelectedRow<'a>>>,
    render: json::Owned,
    has_points: bool,
    band_clipboard: bool,
}

impl<'a> CommandContext<'a> {
    /// # Safety
    /// The editor owns each input until this snapshot has been evaluated.
    /// Do not pump messages, edit or change views during that interval.
    unsafe fn read(editor: &'a App) -> Self {
        let (library, drawing, preferences, lens, refs, faces, tabs, preview, points) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(editor.prefs.get()),
                PlanRef::from_raw(editor.lens.get()),
                PlanRef::from_raw(editor.room_refs.get()),
                FaceView::from_raw(editor.faces.as_ptr()),
                PlanRef::from_raw(editor.render_tabs.get()),
                PlanRef::from_raw(editor.render_preview.get()),
                PlanRef::from_raw(editor.cad_points.get()),
            )
        };
        let slots = unsafe { selection_slots(drawing, editor) };
        let render = effective_render_settings(
            library,
            drawing,
            lens,
            tabs.field(&render_slot_name()),
            preview,
        );
        Self {
            library,
            drawing,
            preferences,
            lens,
            refs,
            faces,
            slots,
            render,
            has_points: points.count() != 0,
            band_clipboard: unsafe { PlanRef::from_raw(editor.clipboard.get()) }.flag(c"wallBand"),
        }
    }

    fn plan_actions(&self, actions: &mut CommandState) {
        let editor = app();
        let (library, drawing) = (self.library, self.drawing);
        let levels = drawing.field(c"levels");
        let level = editor.level.get();
        let floor = levels.at(level).id();
        let up = level.saturating_add(1);
        let down = level.saturating_sub(1);
        let locks = drawing.field(c"layerLocks");
        let terrain = drawing.field(c"terrain");
        let foundation = drawing.field(c"foundation");
        let site = !terrain.is_null() && !group_locked(library, drawing, c"terrain", terrain);
        let clear = site && !terrain.flag(c"cleared");
        let foundation_locked = group_locked(library, drawing, c"foundation", foundation);
        let built = foundation.flag(c"built") && !foundation_locked;
        let can_delete = removable_level(levels, level)
            && (!foundation.is(c"levelId", floor) || !foundation_locked);
        let workspace = workspace_active();
        let editing = workspace.is_null();
        let flat = editing && editor.view.get() == PLAN_VIEW;
        let rooms = editing && trim_selection(library, drawing, self.refs, self.faces).is_some();
        let trim = !locks.flag(c"corner-trim");
        let electrical = !locks.flag(c"electrical");
        let flip = editing
            && self.slots.iter().flatten().any(|slot| {
                wall_has_layers(drawing, slot.row)
                    && !group_locked(library, drawing, slot.group, slot.row)
            });
        let selected = self.slots.first().is_some_and(Option::is_some);
        let target = selected || note_selected(drawing, self.lens);
        let access = CopyAccess::check(drawing, level, &self.slots);
        let layout = !editing && workspace == workspace_find(SHEETS);
        let copy = layout || (editing && access.copy);
        let paste = layout || (editing && !editor.clipboard.get().is_null());
        let doc = editor.doc.get();
        let (arrow, shadow) = solar_actions(drawing);
        actions.enabled.extend([
            (REMOVE_LEVEL, can_delete),
            (SWAP_UP, can_exchange_levels_for(drawing, level, up)),
            (SWAP_DOWN, can_exchange_levels_for(drawing, level, down)),
            (REVERSE_WALL, flip),
            (DELETE_OBJECTS, flat),
            (CAD_INPUT_LINE, flat),
            (CAD_WALLS, has_wall_sources(drawing)),
            (ZOOM_SELECTION, flat && selected),
            (ZOOM_BACK, editor.zoom_count.get() > 0),
            (SPEC, editing && target),
            (EL_AUTO_LIGHT, electrical),
            (EL_FLOOR_OUTLETS, electrical),
            (EL_AUTO_OUTLET, electrical),
            (TRIM_BOARDS, trim),
            (TRIM_QUOINS, trim),
            (TRIM_BOARD, trim),
            (TRIM_QUOIN, trim),
            (MOLD_ROOMS, rooms),
            (MOLD_RESET, rooms),
            (DIM_DELETE_AUTO, has_dimensions(drawing, floor, true)),
            (DIM_DELETE_SHOWN, has_dimensions(drawing, floor, false)),
            (SITE_SETUP, site),
            (SITE_CONTOURS, site),
            (SITE_CLEAR, clear),
            (SITE_DELETE, clear),
            (MEP_REMOVE, has_auto_runs(library, drawing, level)),
            (VIEW_CLOSE, view_active() != 0),
            (VIEW_CLOSE_ALL, view_count() > 1),
            (VIEW_CLOSE_3D, view_has_3d()),
            (COPY_IN_PLACE, editing && access.in_place),
            (DUPLICATE_ITEM, copy),
            (PASTE_HOLD, paste && (layout || !self.band_clipboard)),
            (UNDO, doc.current > 0),
            (REDO, doc.current < doc.last),
            (CUT, layout || (editing && access.cut)),
            (COPY_ITEM, layout || (editing && access.allows(COPY_ITEM))),
            (DELETE_ITEM, !editing || target),
            (PASTE, paste),
            (UP_FLOOR, up < levels.count()),
            (DOWN_FLOOR, level > 0),
            (
                ROTATE_ITEM,
                editing && rotation_available(drawing, level, &self.slots),
            ),
            (DELETE_CEILINGS, editable_ceilings(library, drawing)),
            (CAD_CLEAR_POINTS, self.has_points),
            (EL_DELETE, has_wiring(drawing, level)),
            (SUN_SHAPE, arrow),
            (SUN_CLEAR, shadow),
            (FOUNDATION_AUTO, built),
            (FOUNDATION_SELECT, built),
            (FOUNDATION_REMOVE, built),
            (
                ROOF_DRAINAGE,
                editing
                    && self.slots.len() == 1
                    && self.slots[0].as_ref().is_some_and(|s| {
                        s.group == c"roofPlanes"
                            && !s.row.has(c"dormerId")
                            && !group_locked(library, drawing, s.group, s.row)
                    }),
            ),
            (
                EDIT_ROOFS,
                first_editable_roof(library, drawing, false).is_some(),
            ),
            (
                DELETE_ROOF,
                first_editable_roof(library, drawing, true).is_some(),
            ),
        ]);
        let ceiling = if editing {
            ceiling_action(library, drawing, self.refs, self.faces)
        } else {
            0
        };
        for cmd in FLAT_CEILING..=NO_CEILING {
            actions.enabled.push((cmd, ceiling != 0));
            actions.checked.push((cmd, cmd == ceiling));
        }
        actions.checked.extend([
            (
                FOUNDATION_AUTO,
                foundation.flag(c"built") && foundation.flag(c"auto"),
            ),
            (AUTO_ROOF, drawing.settings().flag(c"autoRoof")),
            (SITE_CONTOURS, terrain.flag(c"showContours")),
            (PIPE_SHOW, layer_visible(drawing, c"plumbing", true)),
            (DUCT_SHOW, layer_visible(drawing, c"hvac", true)),
            (MEP_XRAY, editor.mep_xray.get()),
        ]);
        cost_actions(actions, drawing, self.refs);
        layout_actions(actions, drawing);
    }

    fn display_actions(&self, actions: &mut CommandState) {
        let editor = app();
        let prefs = self.preferences;
        let view = editor.view.get();
        let frame = view == FRAME_VIEW;
        let ortho = orthographic(view, self.lens);
        actions.checked.extend([
            (TOGGLE_TOOLBARS, prefs.option(c"showToolbars", true)),
            (TOGGLE_STATUS, prefs.option(c"showStatusBar", true)),
            (SHOW_LINE_WEIGHTS, !editor.thin_lines.get()),
            (GRID_SNAPS, prefs.option(c"gridSnaps", true)),
            (OBJECT_SNAPS, prefs.option(c"objectSnaps", true)),
            (EL_AUTO_OUTLET, editor.variant.get() == EL_AUTO_OUTLET),
            (CAM_VR, vr_active()),
            (
                SHOW_FRAME,
                frame || layer_visible(self.drawing, c"framing", true),
            ),
            (
                FRAME_PLAN,
                self.drawing.is(c"activeLayerSet", c"framing-plan"),
            ),
            (FRAME_VIEW, frame && !ortho),
            (FRAME_ORTHO, frame && ortho),
            (ANGLE_SNAPS, prefs.option(c"angleSnaps", true)),
            (SPLIT_VIEW, editor.tiled.get()),
            (CAM_BAR, prefs.option(c"cameraBar", true)),
            (AXES_FLOAT, prefs.option(c"axesFloating", true)),
            (AXES_FIXED, prefs.flag(c"axesFixed")),
            (AXES_ORIGIN, prefs.flag(c"axesOrigin")),
            (NAV_SPIN, editor.spin.get() != 0.0),
            (SHOW_ABOVE, !editor.hide_above.get()),
            (CROSSHAIRS, editor.crosshairs.get()),
            (COLOR_MODE, editor.monochrome.get()),
            (STAIR_DOWN, editor.stair_down.get()),
            (GRID, editor.grid.get()),
            (LY_OUTLINE, prefs.flag(c"layoutDrawingSheet")),
            (SHOW_GHOST, editor.ghost.get()),
            (DIM_TEMP, prefs.option(c"temporaryDimensions", true)),
            (TOGGLE_SIDE, editor.side.get()),
        ]);
        let arc = arc_mode(prefs);
        actions
            .checked
            .extend((CAD_ARC_FREE..=CAD_ARC_ABOUT).map(|id| (id, id == arc)));
        let units = plan_units(self.drawing);
        actions
            .checked
            .extend((0..5).map(|i| (UNITS_MENU + i, i == units)));
        let paint = prefs.field(c"materials");
        actions.checked.extend([
            (MAT_MATCH, paint.option(c"match", true)),
            (MAT_BLEND, paint.flag(c"blend")),
        ]);
        let selected = material_scope(paint, editor.variant.get() == PAINT_EDIT);
        for (i, key) in [c"component", c"object", c"room", c"floor", c"plan"]
            .into_iter()
            .enumerate()
        {
            actions
                .checked
                .push((MAT_COMPONENT + i as i32, key == selected));
        }
        panel_actions(actions);
    }

    fn collect(self, panel: *mut Json) -> CommandState {
        let editor = app();
        let mut actions = CommandState::default();
        self.plan_actions(&mut actions);
        self.display_actions(&mut actions);
        let recording = recording_active();
        let paused = recording_paused();
        actions.enabled.extend([
            (WALK_RECORD, !recording),
            (WALK_PAUSE, recording),
            (WALK_FRAME, paused),
            (WALK_STOP_RECORD, recording),
            (WALK_STOP, walk_playing()),
        ]);
        actions.checked.push((WALK_PAUSE, paused));
        camera_actions(&mut actions, self.library, self.drawing, self.lens, panel);
        render_actions(
            &mut actions,
            self.render.view(),
            self.lens,
            self.preferences,
        );
        actions.check_button(ButtonBar::Camera, NAV_SPIN, editor.spin.get() != 0.0);
        let lighting = LightSettings::read(self.preferences, editor.lights_mode.get());
        let lights = lighting.enabled(
            self.drawing,
            editor.view.get(),
            Some(|| (self.render, editor.yaw.get())),
        );
        actions.checked.push((EL_MASTER, lights));
        actions
    }
}

fn camera_caption(lens: PlanRef<'_>, view: i32, tiled: i32, walker: bool) -> [u16; 256] {
    const VIEWS: [&CStr; 8] = [
        c"Floor Plan",
        c"3D Overview",
        c"Walkthrough",
        c"Framing",
        c"Front Elevation",
        c"Side Elevation",
        c"Isometric",
        c"Floor Overview",
    ];
    let active = if view == PLAN_VIEW { tiled } else { view };
    let name = lens.text(c"name");
    let label = if !name.is_empty() {
        name
    } else if view == WALK_VIEW && !walker {
        c"Full Camera"
    } else if !lens.is_null() && matches!(active, FRAME_VIEW | FLOOR_VIEW | ISO_VIEW) {
        camera_name(lens)
    } else {
        let index = active.saturating_sub(PLAN_VIEW) as usize;
        VIEWS.get(index).copied().unwrap_or(VIEWS[0])
    };
    let mut caption = [0; 256];
    write_wide(&mut caption, label);
    caption
}

/// # Safety
/// Called on the editor thread with live model and toolbar owners.
/// Reading the plan must finish before any Windows control can reenter.
pub unsafe fn refresh_commands() {
    if !on_editor_thread() {
        return;
    }
    let editor = app();
    let panel = unsafe { walk_panel_path() };
    let source = unsafe { CommandContext::read(&editor) };
    let mut caption = camera_caption(
        source.lens,
        editor.view.get(),
        editor.tiled_view.get(),
        walker_view(),
    );
    let commands = source.collect(panel);
    let view = ViewMark::capture();
    let title = editor.camera_title.get();
    let main = editor.main.get();
    unsafe { commands.apply(GetMenu(main)) };
    if view.current()
        && editor.main.get() == main
        && !title.is_null()
        && editor.camera_title.get() == title
    {
        // The control copies this owned, terminated string synchronously.
        unsafe { SetWindowTextW(title, caption.as_mut_ptr()) };
    }
}

#[test]
fn camera_caption_uses_the_active_view_and_bounds_custom_names() {
    let empty = PlanRef::empty();
    for (view, tiled, walker, expected) in [
        (WALK_VIEW, PLAN_VIEW, false, c"Full Camera"),
        (WALK_VIEW, PLAN_VIEW, true, c"Walkthrough"),
        (PLAN_VIEW, ISO_VIEW, false, c"Isometric"),
        (PLAN_VIEW, i32::MIN, false, c"Floor Plan"),
        (i32::MAX, PLAN_VIEW, true, c"Floor Plan"),
    ] {
        let mut want = [0; 256];
        write_wide(&mut want, expected);
        assert_eq!(camera_caption(empty, view, tiled, walker), want);
    }
    let mut lens = json::Owned::empty_object();
    lens.edit()
        .set_text(c"name", &CString::new("Q".repeat(600)).unwrap());
    assert_eq!(camera_caption(lens.view(), WALK_VIEW, 0, false)[255], 0);
}

#[cfg(test)]
mod shortcut_map_tests {
    use super::*;

    #[test]
    fn custom_shortcuts_override_defaults_only_in_their_views() {
        let library=json::Owned::from_bytes(br#"{"actions":[{"id":"wall","scope":"plan","keys":["K","Delete"]},{"id":"door","scope":"model","keys":["K","PageUp"]}]}"#).unwrap();
        let prefs = json::Owned::from_bytes(br#"{"hotkeys":{"wall":["k"]}}"#).unwrap();
        let keys = ShortcutMap::new(library.view(), prefs.view(), PLAN_VIEW);
        let door = library.view().field(c"actions").at(1);
        assert_eq!(keys.resolve(c"K", || false), EXTERIOR);
        assert_eq!(keys.caption(door), c"PgUp");
        let three = ShortcutMap {
            view: ORBIT_VIEW,
            ..keys
        };
        assert_eq!(three.resolve(c"k", || false), DOOR);
        assert_eq!(three.caption(door), c"K");
        assert_eq!(keys.resolve(c"Delete", || false), 0);
    }

    #[test]
    fn classic_and_silent_keys_resolve_with_their_original_priority() {
        let library=json::Owned::from_bytes(br#"{"actions":[{"id":"wall","category":"tool","classicKeys":["F","X"]},{"id":"door","keys":["F"],"silentKeys":["Q"]}]}"#).unwrap();
        let prefs = json::Owned::from_bytes(br#"{"hotkeyPreset":"classic"}"#).unwrap();
        let keys = ShortcutMap::new(library.view(), prefs.view(), PLAN_VIEW);
        assert_eq!(keys.resolve(c"X", || false), EXTERIOR);
        assert_eq!(keys.resolve(c"F", || false), DOOR);
        assert_eq!(keys.resolve(c"q", || false), DOOR);
        let model = ShortcutMap {
            view: ORBIT_VIEW,
            ..keys
        };
        assert_eq!(model.resolve(c"X", || false), 0);
    }

    #[test]
    fn assignable_key_combinations_round_trip_through_the_editor() {
        for key in 0..=255 {
            for flags in 0..8 {
                let Some(token) =
                    KeyToken::physical(key, flags & 1 != 0, flags & 4 != 0, flags & 2 != 0)
                else {
                    continue;
                };
                let bytes = token.as_cstr().to_bytes();
                assert!(!bytes.is_empty() && bytes.len() < 64);
                let expected = (!matches!(key, 115 | 9) || flags & 2 == 0).then_some(token.clone());
                assert_eq!(
                    KeyToken::parse(bytes),
                    expected,
                    "virtual key {key}, flags {flags}"
                );
            }
        }
        for code in [i32::MIN, -1, 256, i32::MAX] {
            assert!(KeyToken::physical(code, true, false, false).is_none());
        }
    }

    #[test]
    fn ordered_sequences_require_complete_strokes() {
        let lib =
            json::Owned::from_bytes(br#"{"actions":[{"id":"wall","category":"tool"}]}"#).unwrap();
        let mut prefs = json::Owned::empty_object();
        let keys = parse_keys(c"w,a|W, B, 2").unwrap();
        KeyChange::Assign(c"wall", &keys).apply(prefs.edit());
        let map = ShortcutMap::new(lib.view(), prefs.view(), PLAN_VIEW);
        assert_eq!(map.sequence(b"W"), (true, 0));
        assert_eq!(map.sequence(b"W, B"), (true, 0));
        assert_eq!(map.sequence(b"W, A"), (false, EXTERIOR));
        assert_eq!(map.sequence(b"W, B, 2"), (false, EXTERIOR));
        assert_eq!(map.sequence(b"W, C"), (false, 0));
        assert!(parse_keys(c"W,,B").is_none());
        assert!(parse_keys(c"A,B,C,D").is_none());
    }

    #[test]
    fn shortcut_parser_limits_unique_keys_without_counting_aliases_twice() {
        let tokens = parse_keys(c"CmdOrCtrl + PgUp|Num +|option+INS|f01|Ctrl+PageUp|F1").unwrap();
        let keys: Vec<_> = tokens.iter().map(KeyToken::as_cstr).collect();
        assert_eq!(keys, [c"Ctrl+PageUp", c"NumAdd", c"Alt+Insert", c"F1"]);
        assert!(parse_keys(c"").unwrap().is_empty());
        for bad in [
            c"F25",
            c"F00",
            c"F001",
            c"F1|",
            c"|F1",
            c"A||B",
            c"   ",
            c"A|B|C|D|E",
            c"Ctrl+Meta+R",
            c"Shift+Shift+X",
            c"Ctrl+Option+F4",
            c"\xff",
        ] {
            assert!(parse_keys(bad).is_none(), "{bad:?}");
        }
        assert!(KeyToken::parse(&[b'X'; 85]).is_none());
        assert_eq!(
            KeyToken::parse(b"\x0bmeta\t+\tDEL\n").unwrap().as_cstr(),
            c"Ctrl+Delete"
        );
        for size in [511, 512] {
            let text = CString::new(format!("{}K", " ".repeat(size - 1))).unwrap();
            assert_eq!(parse_keys(&text).is_some(), size == 511);
        }
    }

    #[test]
    fn applying_resetting_and_rolling_back_shortcuts_preserves_other_preferences() {
        let mut prefs =
            json::Owned::from_bytes(br#"{"unrelated":19,"hotkeys":{"door":["Q"]}}"#).unwrap();
        let assign = parse_keys(c"Ctrl+N | F9").unwrap();
        let old = KeyChange::Assign(c"wall", &assign).apply(prefs.edit());
        assert_eq!(prefs.view().field(c"hotkeys").field(c"wall").count(), 2);
        KeyChange::Assign(c"door", &[]).apply(prefs.edit());
        assert_eq!(prefs.view().field(c"hotkeys").field(c"door").kind(), ARRAY);
        KeyChange::Reset(c"wall").apply(prefs.edit());
        assert!(prefs.view().field(c"hotkeys").field(c"wall").is_null());
        KeyChange::ResetAll.apply(prefs.edit());
        assert!(prefs.view().field(c"hotkeys").is_null());
        restore_keys(prefs.edit(), old);
        assert_eq!(prefs.view().num(c"unrelated"), 19.);
        assert_eq!(
            prefs
                .view()
                .field(c"hotkeys")
                .field(c"door")
                .at(0)
                .as_text(),
            c"Q"
        );
        KeyChange::Reset(c"door").apply(prefs.edit());
        assert!(prefs.view().field(c"hotkeys").is_null());
    }

    #[test]
    fn shortcut_rows_and_warning_messages_survive_table_replacement() {
        let mut dialog = KeyDialog::default();
        let (block, ask) = {
            let library = json::Owned::from_bytes(br#"{"actions":[
                {"id":"wall","label":"Wall","scope":"plan","keys":["A"],"hint":"Draw a wall"},
                {"id":"door","label":"Door","scope":"model","keys":["B"],"silentKeys":["b","F5"],"menu":"Build"}
            ]}"#).unwrap();
            let prefs = json::Owned::from_bytes(br#"{"hotkeys":{"wall":["F6"]}}"#).unwrap();
            let map = ShortcutMap::new(library.view(), prefs.view(), PLAN_VIEW);
            let f6 = parse_keys(c"F6").unwrap();
            dialog.refresh(map, 3, false);
            assert!(dialog.rows.iter().all(|r| r.shortcut.is_none()));
            dialog.refresh(map, 1, false);
            let blocked = map.conflicts(c"door", &f6, false).unwrap();
            let ask = map
                .conflicts(c"wall", &parse_keys(c"B").unwrap(), false)
                .unwrap();
            assert!(map.conflicts(c"missing", &f6, false).is_none());
            (blocked, ask)
        };
        assert!(
            matches!(&block[..], [KeyWarning::InUse(text)] if text.contains("F6 is assigned to Wall"))
        );
        assert!(matches!(&ask[..], [KeyWarning::Reassign(text)] if text.contains("in Plan.")));
        let wall = &dialog.rows[0];
        assert_eq!(wall.id(), Some(c"wall"));
        assert_eq!(wall.fields[1].as_c_str(), c"F6");
        assert_eq!(
            String::from_utf16(&wall.description()).unwrap(),
            "Custom shortcut. Draw a wall\0"
        );
        let door = &dialog.rows[1];
        assert_eq!(door.fields[1].as_c_str(), c"B / F5");
        assert_eq!(door.fields[2].as_c_str(), c"Plan, 3D");
        assert_eq!(door.fields[3].as_c_str(), c"Build");
        assert_eq!(door.shortcut.as_ref().unwrap().keys.as_c_str(), c"B | F5");
        assert!(!dialog.column(-1) && !dialog.column(4));
        assert!(dialog.column(0) && !dialog.reverse);
        let before = dialog.tags();
        assert!(dialog.column(0) && dialog.reverse);
        let after = dialog.tags();
        assert!(before[0] > before[1] && after[0] < after[1]);
        assert_eq!(list_tag_index(after[1], dialog.rows.len()), Some(1));
    }

    #[test]
    fn keyboard_search_observes_utf16_buffer_limits_and_invariant_case() {
        let mut fields = [[0; 512]; 4];
        fields[0] = [b'M' as u16; 512];
        write_wide(&mut fields[3], c"Build");
        assert!(key_match(&fields, &[]));
        assert!(key_match(&fields, &[b'm' as u16; 512]));
        assert!(!key_match(&fields, &[b'M' as u16; 513]));
        assert!(key_match(&fields, &[b'u' as u16, b'I' as u16, 0, 42]));
    }
}

/// Workspace transfers share the keyboard editor's parser, views and lookup.
/// None if a key is not assignable. The result has one to four shortcuts.
pub(crate) fn import_keys(raw: &CStr) -> Option<Vec<CString>> {
    let keys = parse_keys(raw)?;
    (!keys.is_empty()).then(|| keys.iter().map(|k| k.as_cstr().into()).collect())
}

pub(crate) fn assign_keys(mut prefs: PlanEdit, id: &CStr, keys: &[CString]) {
    if prefs.view().field(c"hotkeys").kind() != OBJECT {
        prefs.replace(c"hotkeys", json::Owned::empty_object());
    }
    prefs
        .field(c"hotkeys")
        .set_strings(id, keys.iter().map(CString::as_c_str));
}

/// One bit for each of the plan, 3D, layout and materials list views.
pub(crate) fn action_views(library: PlanRef, id: &CStr) -> u32 {
    let action = library.field(c"actions").find_id(id);
    if action.is_null() {
        0
    } else {
        key_mask(action)
    }
}

pub(crate) fn view_names(mask: u32) -> CString {
    key_scope(mask)
}

/// The shortcuts in effect for an action, custom or built in.
pub(crate) fn action_bindings(library: PlanRef, prefs: PlanRef, id: &CStr) -> Vec<CString> {
    let map = ShortcutMap::new(library, prefs, PLAN_VIEW);
    map.bindings(library.field(c"actions").find_id(id))
        .children()
        .map(|k| k.as_text().to_owned())
        .filter(|k| !k.is_empty())
        .collect()
}

/// The command that a shortcut or sequence runs in one of the four views.
pub(crate) fn key_command(library: PlanRef, prefs: PlanRef, view: usize, key: &CStr) -> i32 {
    let map = ShortcutMap::new(library, prefs, KEY_VIEWS[view]);
    if key.to_bytes().get(1) == Some(&b',') {
        map.sequence(key.to_bytes()).1
    } else {
        map.resolve(key, || false)
    }
}

pub(crate) fn command_views(a: PlanRef) -> CString {
    key_scope(key_mask(a))
}
