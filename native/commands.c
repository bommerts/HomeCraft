#include "desktop.h"
#include <ctype.h>

/* Stable action names are shared with template metadata and shortcut preferences. */
typedef struct {
    const char *id;
    int cmd;
} Binding;
static const Binding bindings[] = {
    {"@EXIT_APP", EXIT_APP},
    {"@RECOVER", RECOVER},
    {"@IMPORT_PROFILE", IMPORT_PROFILE},
    {"@DWG_FILE", DWG_FILE},
    {"@DWG_ALL_FILE", DWG_ALL_FILE},
    {"@OBJ_FILE", OBJ_FILE},
    {"@GLB_FILE", GLB_FILE},
    {"@GLTF_FILE", GLTF_FILE},
    {"@USDZ_FILE", USDZ_FILE},
    {"@DAE_FILE", DAE_FILE},
    {"@STUDIO_FILE", STUDIO_FILE},
    {"@STL_FILE", STL_FILE},
    {"@TRACE_FILE", TRACE_FILE},
    {"@ORBIT_FILE", ORBIT_FILE},
    {"@CSV_FILE", CSV_FILE},
    {"@EDIT_SEARCH", EDIT_SEARCH},
    {"@ACTION_HISTORY", ACTION_HISTORY},
    {"@ROTATE_ITEM", ROTATE_ITEM},
    {"@MIRROR", MIRROR},
    {"@ROOM_BOUNDARY", ROOM_BOUNDARY},
    {"@STAIR_DOWN", STAIR_DOWN},
    {"@STAIR_DEFAULTS", STAIR_DEFAULTS},
    {"@DECK_DETAILS", DECK_DETAILS},
    {"@FRAME_LEVEL", FRAME_LEVEL},
    {"@FRAME_HEADERS", FRAME_HEADERS},
    {"@FRAME_KEEP", FRAME_KEEP},
    {"@CAB_FRONTS", CAB_FRONTS},
    {"@CAB_RESET", CAB_RESET},
    {"@MOLD_COVERINGS", MOLD_COVERINGS},
    {"@OPENING_DEFAULTS", OPENING_DEFAULTS},
    {"@FX_LAND", FX_LAND},
    {"@FX_REPORT", FX_REPORT},
    {"@SITE_UNDO_POINT", SITE_UNDO_POINT},
    {"@PLANT_SCHEDULE", PLANT_SCHEDULE},
    {"@PLANT_DEFAULTS", PLANT_DEFAULTS},
    {"@NOTE_ADD_LEADER", NOTE_ADD_LEADER},
    {"@NOTE_CLEAR_LEADERS", NOTE_CLEAR_LEADERS},
    {"@NOTE_STYLES", NOTE_STYLES},
    {"@NOTE_DEFAULTS", NOTE_DEFAULTS},
    {"@CAD_SPLIT_LINES", CAD_SPLIT_LINES},
    {"@CAD_TERRAIN", CAD_TERRAIN},
    {"@CAD_DEFAULTS", CAD_DEFAULTS},
    {"@NEW_LAYER", NEW_LAYER},
    {"@MANAGE_LAYERS", MANAGE_LAYERS},
    {"@LAYER_PRESETS", LAYER_PRESETS},
    {"@MAT_CATALOG", MAT_CATALOG},
    {"@MAT_KEEP", MAT_KEEP},
    {"@MAT_OPTIONS", MAT_OPTIONS},
    {"@PATH_FROM_CAD", PATH_FROM_CAD},
    {"@LOAD_CAMERA", LOAD_CAMERA},
    {"@TOGGLE_SIDE", TOGGLE_SIDE},
    {"edit.deleteObjects", DELETE_OBJECTS},
    {"view.lineWeights", SHOW_LINE_WEIGHTS},
    {"window.showInProjectBrowser", VIEW_PROJECT},
    {"materials.copySelected", MAT_DUPLICATE},
    {"materials.useDefault", MAT_RESTORE},
    {"edit.replaceFromLibrary", REPLACE_LIBRARY},
    {"file.autoArchives", AUTO_ARCHIVES},
    {"window.swap", VIEW_SWAP},
    {"window.nextTab", VIEW_NEXT},
    {"window.prevTab", VIEW_PREVIOUS},
    {"window.tabWindows", VIEW_TABS},
    {"window.tileH", VIEW_HORIZONTAL},
    {"window.tileV", VIEW_VERTICAL},
    {"window.view1", VIEW_FIRST + 0},
    {"window.view2", VIEW_FIRST + 1},
    {"window.view3", VIEW_FIRST + 2},
    {"window.view4", VIEW_FIRST + 3},
    {"window.view5", VIEW_FIRST + 4},
    {"window.view6", VIEW_FIRST + 5},
    {"window.view7", VIEW_FIRST + 6},
    {"window.view8", VIEW_FIRST + 7},
    {"window.moreWindows", VIEW_MORE},
    {"window.closeView", VIEW_CLOSE},
    {"window.closeAll3d", VIEW_CLOSE_3D},
    {"window.closeAll", VIEW_CLOSE_ALL},
    {"window.side.library-browser", DOCK_FIRST + 0},
    {"window.side.materials", DOCK_FIRST + 1},
    {"window.side.layers", DOCK_FIRST + 2},
    {"window.side.project-browser", DOCK_FIRST + 3},
    {"window.side.tool-palette", DOCK_FIRST + 4},
    {"window.side.properties", DOCK_FIRST + 5},
    {"window.side.action-history", DOCK_FIRST + 6},
    {"window.side.walkthrough-preview", DOCK_FIRST + 7},
    {"window.side.cameras", DOCK_FIRST + 8},
    {"window.side.estimate", DOCK_FIRST + 9},
    {"window.side.library", DOCK_FIRST + 10},
    {"window.side.openings-library", DOCK_FIRST + 11},
    {"window.restoreSideWindows", DOCK_RESTORE},
    {"layout.sendToLayout", LY_SEND},
    {"layout.draw.text", LY_TEXT},
    {"layout.draw.callout", LY_CALLOUT},
    {"layout.draw.dim", LY_DIM},
    {"layout.draw.line", LY_LINE},
    {"layout.draw.arrow", LY_ARROW},
    {"layout.draw.rect", LY_RECT},
    {"layout.draw.circle", LY_CIRCLE},
    {"layout.draw.cloud", LY_CLOUD},
    {"layout.draw.pageTable", LY_PAGES},
    {"layout.draw.revisionTable", LY_REVISIONS},
    {"layout.zoomIn", LY_ZOOM_IN},
    {"layout.zoomOut", LY_ZOOM_OUT},
    {"layout.fitSheet", LY_FIT},
    {"layout.addImage", LY_IMAGE},
    {"view.drawingSheet", LY_OUTLINE},
    {"file.newLayout", LY_NEW},
    {"layout.exportPlanPdf", LY_PLAN_PDF},
    {"layout.exportSheetPdf", LY_SHEET_PDF},
    {"file.printPreview", LY_PREVIEW},
    {"file.drawingSheetSetup", LY_SETUP},
    {"layout.newSheet", LY_AFTER},
    {"layout.insertBefore", LY_BEFORE},
    {"layout.duplicateSheet", LY_COPY},
    {"layout.deleteSheet", LY_DELETE},
    {"layout.exchangePrev", LY_UP},
    {"layout.exchangeNext", LY_DOWN},
    {"layout.changePage", LY_CHANGE},
    {"layout.renumber", LY_RENUMBER},
    {"layout.defaultSheets", LY_DEFAULTS},
    {"layout.editTitleBlock", LY_TITLE},
    {"layout.masterPage", LY_MASTER},
    {"layout.displayOptions", LY_DISPLAY},
    {"layout.addPlan", LY_PLAN},
    {"layout.add3d", LY_3D},
    {"layout.addElevation", LY_ELEVATION},
    {"layout.addSchedule", LY_SCHEDULE},
    {"layout.refresh3d", LY_UPDATE},
    {"layout.updateLive", LY_LIVE},
    {"layout.updatePlotLines", LY_PLOTS},
    {"layout.addRevision", LY_REVISION},
    {"layout.prevSheet", LY_PREV},
    {"layout.nextSheet", LY_NEXT},
    {"file.sample", SAMPLE_HOUSE},
    {"schedules.open", SCHEDULES},
    {"schedules.door", SCHED_DOOR},
    {"schedules.window", SCHED_WINDOW},
    {"schedules.roomFinish", SCHED_FINISH},
    {"schedules.wall", SCHED_WALL},
    {"schedules.note", SCHED_NOTE},
    {"estimating.floor", COST_FLOOR},
    {"estimating.selection", COST_SELECTED},
    {"estimating.room", COST_ROOM},
    {"estimating.prices", COST_MASTER},
    {"estimating.settings", COST_MANAGE},
    {"estimating.report", COST_REPORT},
    {"estimating.fromMaster", COST_PULL},
    {"estimating.toMaster", COST_PUSH},
    {"rendering.technique.pbr", R_PBR},
    {"rendering.technique.glass", R_GLASS},
    {"rendering.technique.technical", R_TECH},
    {"rendering.technique.watercolor", R_WATER},
    {"rendering.technique.handdrawn", R_HAND},
    {"rendering.technique.duotone", R_DUO},
    {"rendering.technique.next", R_NEXT},
    {"rendering.technique.prev", R_PREV},
    {"rendering.options", R_OPTIONS},
    {"rendering.reflections", R_REFLECT},
    {"rendering.depthCue", R_DEPTH},
    {"rendering.slider", R_SLICE},
    {"rendering.denoise", R_DENOISE},
    {"rendering.backdrop.rotate", R_ROTATE},
    {"rendering.handDrawnOnTop", R_EDGES},
    {"rendering.ao", R_AO},
    {"rendering.bloom", R_BLOOM},
    {"rendering.sun.sky", R_SKY},
    {"rendering.backdrop", R_BACKDROP},
    {"rendering.importBackdrop", R_IMPORT},
    {"rendering.saveImage", R_EXPORT},
    {"rendering.showBar", R_BAR},
    {"rendering.sun.dateTime", SUN_DATE},
    {"rendering.sun.study", SUN_STUDY},
    {"rendering.sun.images", SUN_IMAGES},
    {"rendering.sun.now", SUN_NOW},
    {"rendering.sun.toggle", SUN_ON},
    {"rendering.sun.move", SUN_MOVE},
    {"rendering.moon.move", MOON_MOVE},
    {"rendering.sun.nightLights", SUN_NIGHT},
    {"sunangle.makeShadow", SUN_SHAPE},
    {"sunangle.deleteShadow", SUN_CLEAR},
    {"cameras.vr", CAM_VR},
    {"cameras.recordStart", WALK_RECORD},
    {"cameras.recordPause", WALK_PAUSE},
    {"cameras.recordStop", WALK_STOP_RECORD},
    {"cameras.saveFrame", WALK_FRAME},
    {"cameras.playPath", WALK_PLAY},
    {"cameras.stopPlayback", WALK_STOP},
    {"cameras.deleteKeyFrame", WALK_KEY_DELETE},
    {"cameras.walkPreview", WALK_PREVIEW},
    {"cameras.addKeyFrame", WALK_KEY_ADD},
    {"view3d.tilt", NAV_TILT},
    {"cad.export3dImage", IMAGE_3D},
    {"view3d.orbit", NAV_ORBIT},
    {"view3d.pan", NAV_PAN},
    {"view3d.dolly", NAV_DOLLY},
    {"view3d.mouseTilt", NAV_TILT},
    {"view3d.centerOnPoint", NAV_CENTER},
    {"view3d.focus", NAV_FOCUS},
    {"view3d.focusSelected", NAV_SELECTION},
    {"view3d.keyOrbit", KEY_ORBIT},
    {"view3d.keyPan", KEY_PAN},
    {"view3d.keyDolly", KEY_DOLLY},
    {"view3d.keyTilt", KEY_TILT},
    {"view3d.moveForward", NAV_FORWARD},
    {"view3d.moveBack", NAV_BACK},
    {"view3d.moveLeft", NAV_LEFT},
    {"view3d.moveRight", NAV_RIGHT},
    {"view3d.moveUp", NAV_UP},
    {"view3d.moveDown", NAV_DOWN},
    {"view3d.orbitIn", NAV_IN},
    {"view3d.orbitOut", NAV_OUT},
    {"view3d.orbitUp", NAV_ORBIT_UP},
    {"view3d.orbitDown", NAV_ORBIT_DOWN},
    {"view3d.orbitLeft", NAV_ORBIT_LEFT},
    {"view3d.orbitRight", NAV_ORBIT_RIGHT},
    {"view3d.tiltUp", NAV_TILT_UP},
    {"view3d.tiltDown", NAV_TILT_DOWN},
    {"view3d.turnLeft", NAV_TURN_LEFT},
    {"view3d.turnRight", NAV_TURN_RIGHT},
    {"view3d.spin", NAV_SPIN},
    {"view3d.shadows", NAV_SHADOW},
    {"view3d.hideFacingWalls", NAV_HIDE},
    {"tools.captureView", NAV_CAPTURE},
    {"view.axesFloating", AXES_FLOAT},
    {"view.axesFixed", AXES_FIXED},
    {"view.axesOrigin", AXES_ORIGIN},
    {"camera", CAM_PLACE},
    {"section", CAM_SECTION},
    {"section-back-clipped", CAM_BACK_CLIP},
    {"wall-elevation", CAM_WALL},
    {"camera.openView", CAM_OPEN},
    {"cameras.orthoOverview", CAM_ORTHO},
    {"cameras.orthoFloorOverview", CAM_ORTHO_FLOOR},
    {"cameras.elevationBack", CAM_BACK},
    {"cameras.elevationLeft", CAM_LEFT},
    {"cameras.elevationAll", CAM_ALL},
    {"view.editActive", CAM_EDIT},
    {"view.saveActive", CAM_SAVE},
    {"cameras.resetSavedAll", CAM_RESET},
    {"cameras.resetSavedPosition", CAM_POSITION},
    {"cameras.showBar", CAM_BAR},
    {"cameras.viewDefaults", CAM_DEFAULTS},
    {"cameras.orbitalFromCamera", CAM_PATH},
    {"annotate.autoInterior", DIM_AUTO_INSIDE},
    {"annotate.deleteAutoDims", DIM_DELETE_AUTO},
    {"annotate.deleteAllDims", DIM_DELETE_SHOWN},
    {"annotate.tempDims", DIM_TEMP},
    {"annotate.editExtensions", DIM_EXTENSIONS},
    {"annotate.addText", DIM_TEXT},
    {"annotate.markCenterline", DIM_MARK},
    {"annotate.autoRoomDims", DIM_AUTO_ROOM},
    {"dim-end-to-end", DIM_END},
    {"dim-point-to-point", DIM_POINTS},
    {"dim-interior", DIM_INTERIOR},
    {"dim-baseline", DIM_BASELINE},
    {"dim-running", DIM_RUNNING},
    {"dim-centerline", DIM_CENTERLINE},
    {"dim-angular", DIM_ANGLE},
    {"dim-tape", DIM_TAPE},
    {"annotate.noteTypes", NOTE_TYPES},
    {"edit.findReplace", NOTE_FIND},
    {"annotate.textMacros", NOTE_MACROS},
    {"rich-text", NOTE_RICH},
    {"leader-line", NOTE_LEADER},
    {"callout", NOTE_CALLOUT},
    {"marker", NOTE_MARK},
    {"cad-point-marker", NOTE_POINT},
    {"note", NOTE_FLAG},
    {"note-schedule", NOTE_LIST},
    {"label", NOTE_LABEL},
    {"north-arrow", NOTE_NORTH},
    {"revision-cloud", NOTE_CLOUD},
    {"annotate.editTextInPlace", NOTE_INLINE},
    {"cad.deleteTempPoints", CAD_CLEAR_POINTS},
    {"cad.inputPoint", CAD_INPUT_POINT},
    {"cad.inputLine", CAD_INPUT_LINE},
    {"cad.inputArc", CAD_INPUT_ARC},
    {"cad.arcMode.free", CAD_ARC_FREE},
    {"cad.arcMode.center", CAD_ARC_CENTER},
    {"cad.arcMode.startEndOn", CAD_ARC_THIRD},
    {"cad.arcMode.tangent", CAD_ARC_TANGENT},
    {"cad.arcMode.about", CAD_ARC_ABOUT},
    {"cad.blockManagement", CAD_BLOCKS},
    {"cad-line-arrow", CAD_ARROW},
    {"cad-polyline", CAD_POLY},
    {"cad-construction", CAD_GUIDE},
    {"cad-spline", CAD_SPLINE},
    {"cad-box", CAD_BOX},
    {"cad-oval", CAD_OVAL},
    {"cad-ellipse", CAD_ELLIPSE},
    {"cad-circle-center", CAD_CIRCLE_RAD},
    {"cad-point", CAD_POINT},
    {"edit-stretch-cad", CAD_STRETCH},
    {"edit-insert-cad-block", CAD_INSERT_BLOCK},
    {"edit-cad-pick", CAD_PICK},
    {"cad.makeBlock", CAD_MAKE_BLOCK},
    {"cad.explodeBlock", CAD_EXPLODE},
    {"cad.addBreak", CAD_BREAK},
    {"cad.join", CAD_JOIN},
    {"cad.fillet", CAD_FILLET},
    {"cad.chamfer", CAD_CHAMFER},
    {"cad.filletRadius", CAD_SET_RADIUS},
    {"cad.trim", CAD_TRIM},
    {"cad.extend", CAD_EXTEND},
    {"cad.changeLineArc", CAD_LINE_ARC},
    {"cad.closePolyline", CAD_CLOSE},
    {"cad.simplify", CAD_SIMPLIFY},
    {"cad.convertPolyline", CAD_CONVERT},
    {"cad.offset", CAD_OFFSET},
    {"cad.joinChains", CAD_JOIN_CHAINS},
    {"plants.chooser", PLANT_CHOOSE},
    {"plants.library", PLANT_LIBRARY},
    {"plants.createImage", PLANT_IMAGE},
    {"plants.growth", PLANT_GROW},
    {"plants.hardinessZones", PLANT_ZONES},
    {"site.showContours", SITE_CONTOURS},
    {"site.deleteTerrain", SITE_DELETE},
    {"site.propertyBearings", SITE_BEARINGS},
    {"site.importTerrainData", SITE_IMPORT},
    {"site-elev-spline", SITE_SPLINE},
    {"site-elev-region", SITE_ELEVATION},
    {"site-terrain-break", SITE_BREAK},
    {"site-flat", SITE_FLAT},
    {"site-raised", SITE_RAISED},
    {"site-lowered", SITE_LOWERED},
    {"site-hole", SITE_HOLE},
    {"site-property-line", SITE_PROPERTY},
    {"site-driveway-spline", SITE_DRIVE_CURVE},
    {"site-driveway-polyline", SITE_DRIVE_LINE},
    {"site-sidewalk-spline", SITE_WALK_CURVE},
    {"site-sidewalk-polyline", SITE_WALK_LINE},
    {"site-path", SITE_PATH},
    {"site-feature-round", SITE_ROUND},
    {"site-feature-kidney", SITE_KIDNEY},
    {"site-garden-bed", SITE_BED},
    {"site-garden-bed-round", SITE_BED_ROUND},
    {"site-garden-bed-kidney", SITE_BED_KIDNEY},
    {"site-grass", SITE_GRASS},
    {"site-grass-round", SITE_GRASS_ROUND},
    {"site-pond", SITE_POND},
    {"site-pond-round", SITE_POND_ROUND},
    {"site-pond-kidney", SITE_POND_KIDNEY},
    {"site-stepping", SITE_STEP},
    {"site-stepping-round", SITE_STEP_ROUND},
    {"site-fence", SITE_FENCE},
    {"site-terrain-wall", SITE_WALL},
    {"site-terrain-wall-spline", SITE_WALL_CURVE},
    {"site-retaining-wall", SITE_RETAIN},
    {"site-retaining-wall-curved", SITE_RETAIN_CURVE},
    {"site-terrain-curb", SITE_CURB},
    {"site-terrain-curb-spline", SITE_CURB_CURVE},
    {"site.placeRefPoint", SITE_SET_REF},
    {"site.removeRefPoint", SITE_DEL_REF},
    {"site.holesAroundBuildings", SITE_CUT_HOUSE},
    {"plumbing.draw.vent", PIPE_VENT},
    {"plumbing.draw.gas", PIPE_GAS},
    {"hvac.draw.return-duct", DUCT_RETURN},
    {"hvac.draw.flex-duct", DUCT_FLEX},
    {"plumbing.connect", PIPE_CONNECT},
    {"hvac.connect", DUCT_CONNECT},
    {"plumbing.removeAuto", MEP_REMOVE},
    {"plumbing.defaults", MEP_DEFAULTS},
    {"plumbing.schedule", PIPE_SCHEDULE},
    {"hvac.schedule", DUCT_SCHEDULE},
    {"plumbing.show3d", PIPE_SHOW},
    {"hvac.show3d", DUCT_SHOW},
    {"mep.xray", MEP_XRAY},
    {"electrical.interiorLights", EL_MASTER},
    {"electrical.autoOutlets", EL_AUTO_OUTLET},
    {"electrical.autoOutletsFloor", EL_FLOOR_OUTLETS},
    {"electrical.autoLights", EL_AUTO_LIGHT},
    {"electrical.lightsOn", EL_ON},
    {"electrical.lightsOff", EL_OFF},
    {"electrical.deleteWiring", EL_DELETE},
    {"electrical.schedule", EL_SCHEDULE},
    {"electrical.adjustLights", EL_ADJUST},
    {"outlet", EL_OUTLET},
    {"outlet-gfci", EL_GFCI},
    {"outlet-220", EL_220},
    {"switch", EL_SWITCH},
    {"light", EL_LIGHT},
    {"add-light", EL_ADD_LIGHT},
    {"electrical.toGfci", EL_TO_GFCI},
    {"electrical.to110", EL_TO_110},
    {"electrical.adjustBrightness", EL_BRIGHTNESS},
    {"electrical.lightSetFromSelection", EL_LIGHT_SET},
    {"electrical.setDefault", EL_SET_DEFAULT},
    {"electrical.resetCurvature", EL_RESET_BOW},
    {"moldings.autoCornerBoards", TRIM_BOARDS},
    {"moldings.autoQuoins", TRIM_QUOINS},
    {"moldings.defaults", MOLD_DEFAULTS},
    {"moldings.editSelected", MOLD_ROOMS},
    {"moldings.resetSelected", MOLD_RESET},
    {"moldings.report", MOLD_REPORT},
    {"moldings.line", MOLD_LINE},
    {"moldings.polyline", MOLD_PATH},
    {"moldings.cornerBoards", TRIM_BOARD},
    {"moldings.quoins", TRIM_QUOIN},
    {"moldings.replace", MOLD_REPLACE},
    {"moldings.makeRoomPolyline", MOLD_ROOM_PATH},
    {"fixtures.library.appliances", FX_APPLIANCES},
    {"fixtures.library.plumbing-fixtures", FX_PLUMBING},
    {"fixtures.library.fireplaces", FX_FIREPLACES},
    {"cabinets.defaults", CAB_DEFAULTS},
    {"cabinets.schedule", CAB_SCHEDULE},
    {"cabinets.library", CAB_LIBRARY},
    {"custom-countertop", COUNTER_DRAW},
    {"counter-hole", COUNTER_HOLE},
    {"custom-backsplash", SPLASH_DRAW},
    {"cabinet-base", CAB_BASE},
    {"cabinet-wall", CAB_WALL},
    {"cabinet-tall", CAB_TALL},
    {"cabinet-island", CAB_ISLAND},
    {"cabinet-vanity", CAB_VANITY},
    {"cabinet-filler", CAB_FILLER},
    {"wall-filler", CAB_WALL_FILLER},
    {"tall-filler", CAB_TALL_FILLER},
    {"shelf", CAB_SHELF},
    {"partition", CAB_PARTITION},
    {"cabinets.generateCountertop", CAB_GENERATE},
    {"cabinets.openDoors", CAB_OPEN_DOORS},
    {"cabinets.closeDoors", CAB_CLOSE_DOORS},
    {"cabinets.openDrawers", CAB_OPEN_DRAWERS},
    {"cabinets.closeDrawers", CAB_CLOSE_DRAWERS},
    {"cabinets.setAsDefault", CAB_SET_DEFAULT},
    {"materials.planMaterials", MAT_PLAN},
    {"materials.new", MAT_NEW},
    {"materials.edit", MAT_EDIT},
    {"materials.import", MAT_IMPORT},
    {"materials.scope.component", MAT_COMPONENT},
    {"materials.scope.object", MAT_OBJECT},
    {"materials.scope.room", MAT_ROOM},
    {"materials.scope.floor", MAT_FLOOR},
    {"materials.scope.plan", MAT_WHOLE},
    {"materials.match", MAT_MATCH},
    {"materials.blend", MAT_BLEND},
    {"materials.createPlanLibrary", MAT_LIBRARY},
    {"materials.replace", MAT_REPLACE},
    {"materials.purgeTextures", MAT_PURGE},
    {"paint-eyedropper", PAINT_PICK},
    {"paint-adjust", PAINT_EDIT},
    {"framing.show3d", SHOW_FRAME},
    {"framing.buildAll", FRAME_ALL},
    {"framing.plan", FRAME_PLAN},
    {"framing.overview2", FRAME_ORTHO},
    {"framing-joist", FRAME_JOIST},
    {"framing-rafter", FRAME_RAFTER},
    {"framing-roof-beam", FRAME_BEAM},
    {"framing-blocking", FRAME_BLOCK},
    {"framing-general", FRAME_GENERAL},
    {"framing-bearing-line", FRAME_BEARING},
    {"framing-joist-direction", FRAME_DIRECTION},
    {"framing-roof-truss", FRAME_TRUSS},
    {"framing-floor-truss", FRAME_FLOOR_TRUSS},
    {"framing-girder-truss", FRAME_GIRDER},
    {"framing-ref-marker", FRAME_REF},
    {"framing.buildSelected", FRAME_SELECTED},
    {"framing.buildParent", FRAME_PARENT},
    {"deck-railing", DECK_RAIL},
    {"porch", DRAW_PORCH},
    {"site-patio", SITE_POLYGON},
    {"railing", DRAW_RAILING},
    {"stairs.autoStairwell", MAKE_WELL},
    {"stairs.addBreakline", ADD_STAIR_BREAK},
    {"stairs.removeBreakline", REMOVE_STAIR_BREAK},
    {"column", STRUCT_COLUMN},
    {"soffit", STRUCT_SOFFIT},
    {"roofs.rebuild", REBUILD_ROOF},
    {"roofs.autoRebuild", AUTO_ROOF},
    {"roofs.editAll", EDIT_ROOFS},
    {"roofs.deleteAuto", DELETE_ROOF},
    {"roof-plane", ROOF_PLANE},
    {"roof.gableLine", GABLE_LINE},
    {"edit-roof-join", ROOF_JOIN_TOOL},
    {"skylight", SKY_LIGHT},
    {"roof.hole", ROOF_HOLE},
    {"dormer", DORMER},
    {"roof.floatingDormer", FLOAT_DORMER},
    {"roofs.gableOverOpening", GABLE_WINDOW},
    {"roofs.deleteGableOverOpening", REMOVE_GABLE},
    {"roofs.join", JOIN_ROOFS},
    {"roofs.gableWalls", GABLE_WALLS},
    {"roofs.hipWalls", HIP_WALLS},
    {"defaults.foundation", FOUNDATION_DEFAULTS},
    {"foundation.build", BASEMENT},
    {"foundation.auto", FOUNDATION_AUTO},
    {"foundation.select", FOUNDATION_SELECT},
    {"foundation.delete", FOUNDATION_REMOVE},
    {"slab", SLAB_DRAW},
    {"slab-with-footing", SLAB_EDGE},
    {"slab-hole", SLAB_CUT},
    {"pier-round", ROUND_PIER},
    {"pad-square", SQUARE_PAD},
    {"levels.roomTypes", ROOM_DEFINITIONS},
    {"rooms.autoName", AUTO_ROOM_NAMES},
    {"ceilings.menu", CEILING_MENU},
    {"ceilings.flat", FLAT_CEILING},
    {"ceilings.vaulted", VAULT_CEILING},
    {"ceilings.cathedral", CATHEDRAL},
    {"ceilings.tray", TRAY_CEILING},
    {"ceilings.coffered", COFFER_CEILING},
    {"ceilings.none", NO_CEILING},
    {"roof.ceilingPlane", CEILING_PLANE},
    {"roof.deleteCeilingPlanes", DELETE_CEILINGS},
    {"dwl.makeMulled", MAKE_UNIT},
    {"dwl.explodeMulled", EXPLODE_UNIT},
    {"dwl.showOpen2d", OPEN_2D},
    {"dwl.showClosed2d", CLOSE_2D},
    {"dwl.showOpen3d", OPEN_3D},
    {"dwl.showClosed3d", CLOSE_3D},
    {"sliding-door", SLIDING_DOOR},
    {"garage-door", GARAGE_DOOR},
    {"bay-window", BAY_WINDOW},
    {"bow-window", BOW_WINDOW},
    {"walls.polygonRoom", POLYGON_ROOM},
    {"walls.fixConnections", FIX_WALLS},
    {"wallTypes.edit", WALL_TYPES_EDIT},
    {"wall-hatching", WALL_HATCH},
    {"wall-material-region", WALL_REGION},
    {"slab-footing", SLAB_FOOTING},
    {"pony-wall", PONY_WALL},
    {"glass-wall", GLASS_WALL},
    {"glass-pony-wall", GLASS_PONY},
    {"curved-wall", CURVE_EXT},
    {"curved-interior-wall", CURVE_INT},
    {"curved-foundation-wall", CURVE_FOUND},
    {"curved-half-wall", CURVE_HALF},
    {"curved-pony-wall", CURVE_PONY},
    {"polygon-room", POLYGON_ROOM},
    {"edit.pasteHold", PASTE_HOLD},
    {"edit.copyPasteInPlace", COPY_IN_PLACE},
    {"edit.duplicate", DUPLICATE_ITEM},
    {"edit.copyPaste", COPY_POSITION},
    {"edit.pasteHoldPosition", PASTE_HOLD},
    {"edit.selectNext", NEXT_HIT},
    {"edit.transform", TRANSFORM},
    {"edit.multipleCopy", MULTIPLE_COPY},
    {"edit.parallel", PARALLEL_ITEM},
    {"edit.p2pMove", POINT_MOVE},
    {"edit.center", CENTER_ITEM},
    {"edit.reflect", REFLECT_ITEM},
    {"edit.addBreak", ADD_BREAK},
    {"edit.layerProps", ENTITY_LAYER},
    {"edit.align", ALIGN_ITEMS},
    {"layer-painter", LAYER_PAINT},
    {"layer-eyedropper", LAYER_PICK},
    {"edit-p2p-move", POINT_MOVE},
    {"edit-center", CENTER_ITEM},
    {"edit-break", ADD_BREAK},
    {"edit-parallel", PARALLEL_ITEM},
    {"edit-reflect", REFLECT_ITEM},
    {"paste-mode", POSITION_PASTE},
    {"window-zoom", ZOOM_REGION},
    {"window-pan", PAN_TOOL},
    {"window.zoomIn", ZOOM_IN},
    {"window.zoomOut", ZOOM_OUT},
    {"window.undoZoom", ZOOM_BACK},
    {"window.fillBuilding", FIT_BUILDING},
    {"window.fillWindow", FIT},
    {"window.fillSelected", ZOOM_SELECTION},
    {"tools.objectSnaps", OBJECT_SNAPS},
    {"tools.angleSnaps", ANGLE_SNAPS},
    {"tools.gridSnaps", GRID_SNAPS},
    {"tools.toolSearch", TOOL_SEARCH},
    {"help.launch", HELP_KEYS},
    {"view.refresh", REBUILD},
    {"view.rebuild3d", REBUILD},
    {"view.statusBar", TOGGLE_STATUS},
    {"view.toolbars", TOGGLE_TOOLBARS},
    {"file.info", FILE_DETAILS},
    {"@PLAN_INFO", PLAN_INFO},
    {"file.clearRecent", CLEAR_RECENT},
    {"defaults.generalWall", WALL_DEFAULTS},
    {"edit.openObject", SPEC},
    {"file.new", NEW_PLAN},
    {"file.open", OPEN_PLAN},
    {"file.save", SAVE_PLAN},
    {"file.saveAs", SAVE_AS},
    {"edit.undo", UNDO},
    {"edit.redo", REDO},
    {"edit.cut", CUT},
    {"edit.copy", COPY_ITEM},
    {"edit.paste", PASTE},
    {"edit.delete", DELETE_ITEM},
    {"edit.selectAll", SELECT_ALL},
    {"edit.prefs", PREFERENCES},
    {"edit.defaults", DEFAULTS},
    {"view.plan", PLAN_VIEW},
    {"view.split", SPLIT_VIEW},
    {"view.3d", ORBIT_VIEW},
    {"view.walk", WALK_VIEW},
    {"view.fit", FIT},
    {"view.grid", GRID},
    {"view.levelsAbove", SHOW_ABOVE},
    {"view.frame3d", FIT_MODEL},
    {"help.keys", KEY_EDITOR},
    {"help.about", ABOUT},
    {"openings.flipHinge", HINGE},
    {"openings.flipSwing", SWING},
    {"levels.addAbove", NEW_FLOOR},
    {"levels.addBelow", INSERT_LEVEL},
    {"levels.delete", REMOVE_LEVEL},
    {"levels.exchangeAbove", SWAP_UP},
    {"levels.exchangeBelow", SWAP_DOWN},
    {"levels.settings", FLOOR_SPEC},
    {"build.rebuild", REBUILD},
    {"levels.reference", SHOW_GHOST},
    {"levels.change", GO_TO_LEVEL},
    {"levels.up", UP_FLOOR},
    {"levels.down", DOWN_FLOOR},
    {"view.actionHistory", DOCK_FIRST + P_HISTORY},
    {"view.crosshairs", CROSSHAIRS},
    {"view.color", COLOR_MODE},
    {"annotate.autoExterior", AUTO_DIM},
    {"annotate.dimDefaults", DIM_DEFAULTS},
    {"cad.import", DXF_OPEN},
    {"cad.exportDxf", DXF_FILE},
    {"cad.exportDxfAll", DXF_ALL_FILE},
    {"cad.export3d", MODEL_EXPORT},
    {"@DXF3D_FILE", DXF3D_FILE},
    {"cad.exportPlanImage", IMAGE_PLAN},
    {"cad.toWalls", CAD_WALLS},
    {"view.toolPalette", TOOLS_PANEL},
    {"cameras.save", SAVE_CAMERA},
    {"cameras.perspectiveOverview", ORBIT_VIEW},
    {"cameras.floorOverview", FLOOR_VIEW},
    {"cameras.isometric", ISO_VIEW},
    {"cameras.panel", PROJECT_PANEL},
    {"cameras.elevationFront", FRONT_VIEW},
    {"cameras.elevationRight", SIDE_VIEW},
    {"cameras.exitView", EXIT_CAMERA},
    {"cameras.turntable", CAM_PATH},
    {"cameras.panorama", PANORAMA_FILE},
    {"cameras.recordPath", WALK_FILE},
    {"chiefPlan.import", CHIEF_OPEN},
    {"dwl.library", STYLE_LIBRARY},
    {"electrical.defaults", ELECTRICAL_DEFAULTS},
    {"estimating.all", ESTIMATE},
    {"estimating.export", ESTIMATE_FILE},
    {"framing.overview", FRAME_VIEW},
    {"framing.settings", FRAMING_DEFAULTS},
    {"interior.library", LIBRARY_PANEL},
    {"ifc.import", IFC_OPEN},
    {"ifc.export", IFC_FILE},
    {"view.layout", SHEETS},
    {"layout.open", SHEETS},
    {"layout.titleBlock", LY_PAGE_INFO},
    {"layout.exportSheetsPdf", PDF_FILE},
    {"layout.print", PRINT_PLAN},
    {"materials.library", MATERIAL_PANEL},
    {"plumbing.draw.cold", COLD},
    {"plumbing.draw.hot", HOT},
    {"plumbing.draw.drain", DRAIN},
    {"hvac.draw.supply-duct", DUCT},
    {"rendering.sun.settings", SUN_SPEC},
    {"rendering.technique.standard", SHADED},
    {"rendering.technique.lines", LINE_MODE},
    {"rendering.technique.clay", CLAY},
    {"rendering.raytrace", R_TRACE},
    {"roofs.build", ROOF},
    {"rooms.areaSummary", AREA_LIST},
    {"site.buildTerrain", SITE_BUILD},
    {"site.terrainSpec", SITE_SETUP},
    {"site.clearTerrain", SITE_CLEAR},
    {"templates.new", USER_TEMPLATES},
    {"templates.save", SAVE_TEMPLATE},
    {"templates.saveDefaults", SAVE_DEFAULTS},
    {"templates.importDefaults", IMPORT_DEFAULTS},
    {"templates.resetDefaults", RESET_DEFAULTS},
    {"wallTypes.reverseLayers", REVERSE_WALL},
    {"edit-break-wall", BREAK_TOOL},
    {"foundation-wall", FOUNDATION},
    {"half-wall", HALF_WALL},
    {"wall", EXTERIOR},
    {"interior-wall", INTERIOR},
    {"divider", DIVIDER},
    {"room-rect", ROOM},
    {"door", DOOR},
    {"window", WINDOW_TOOL},
    {"place-opening", OPENING},
    {"select", SELECT_TOOL},
    {"dim-manual", DIMENSION},
    {"text", TEXT_TOOL},
    {"arrow", ARROW},
    {"place-object", PLACE},
    {"cad-line", LINE_TOOL},
    {"cad-rect", RECT_TOOL},
    {"cad-circle", CIRCLE_TOOL},
    {"cad-arc", ARC_TOOL},
    {"walk-path", WALK_PATH},
    {"deck", DECK},
    {"patio", PATIO},
    {"opening", OPENING},
    {"wire", WIRE},
    {"paint", PAINT_TOOL},
    {"pipe", COLD},
    {"duct", DUCT},
    {"sun-angle", SUN_ANGLE},
    {"site-terrain-perimeter", SITE_BOUNDARY},
    {"site-build-terrain", SITE_BUILD},
    {"site-elev-point", SITE_POINT},
    {"site-elev-line", SITE_LINE},
    {"site-hill", SITE_HILL},
    {"site-valley", SITE_VALLEY},
    {"site-driveway", DRIVE},
    {"site-sidewalk", SIDEWALK},
    {"stair", STAIR},
    {"stair-straight", STAIR_KIND},
    {"stair-l", STAIR_KIND + 1},
    {"stair-u", STAIR_KIND + 2},
    {"stair-winder", STAIR_KIND + 3},
    {"stair-spiral", STAIR_KIND + 4},
    {"stair-curved", STAIR_KIND + 5},
    {"ramp", STAIR_KIND + 6},
    {"landing", STAIR_KIND + 7},
    {"beam", BEAM},
    {"cameras.recordAlongPath", WALK_SELECTED_FILE},
};
static int by_key(Json *items, const char *key, bool object, int base) {
    EACH (items, i) {
        Json *o = at(items, i);
        const char *item = object ? o->key : id(o);
        if (item && SAME(item, key))
            return base + i;
    }
    return 0;
}
int command_id(const char *name) {
    if (!name || !*name)
        return 0;
    if (SAME(name, "panel.layers"))
        return DOCK_FIRST + P_LAYERS;
    if (!strncmp(name, "dwl.place.", 10))
        return by_key(get(app.lib.data, "styles"), name + 10, false, STYLES);
    if (!strncmp(name, "fixtures.place.", 15))
        return by_key(get(app.lib.data, "items"), name + 15, true, LIBRARY_ITEM);
    for (int i = 0; i < COUNT(bindings); i++)
        if (SAME(name, bindings[i].id))
            return bindings[i].cmd;
    return 0;
}
const char *action_name(int cmd) {
    if (cmd >= LIBRARY_ITEM && cmd < LIBRARY_ITEM + 1000)
        return text(at(get(app.lib.data, "items"), cmd - LIBRARY_ITEM), "name");
    if (cmd >= STYLES && cmd < UNITS_MENU)
        return text(at(get(app.lib.data, "styles"), cmd - STYLES), "label");
    for (int i = 0; i < COUNT(bindings); i++)
        if (bindings[i].cmd == cmd) {
            Json *a = find_id(get(app.lib.data, "actions"), bindings[i].id);
            if (*text(a, "label"))
                return text(a, "label");
        }
    switch (cmd) {
    case ORBIT_FILE:
        return "Record Orbit Video";
    case EL_SELECTION_ON:
        return "Turn selected lights on";
    case EL_SELECTION_OFF:
        return "Turn selected lights off";
    case ROTATE_ITEM:
        return "Rotate";
    case MIRROR:
        return "Reflect";
    case SUN_ANGLE:
        return "Sun angle";
    case BASEMENT:
        return "Build basement";
    case ROOM_BOUNDARY:
        return "Room definition";
    case DELETE_ROOF:
        return "Delete roofs";
    case SHOW_GHOST:
        return "Reference display";
    }
    if (cmd >= WALL_TYPES && cmd < LAYER_SETS)
        return "Change wall type";
    if (cmd >= ROOM_TYPES && cmd < WALL_TYPES)
        return "Change room type";
    if (cmd >= UNITS_MENU && cmd < ROOM_TYPES)
        return "Change units";
    if (cmd >= LAYER_SETS && cmd < RECENT_PLAN)
        return "Change layer set";
    return "Edit plan";
}
Json *action_keys(Json *action) {
    Json *custom = get(get(app.prefs, "hotkeys"), id(action));
    if (custom && custom->kind == ARRAY)
        return custom;
    Json *keys = is(app.prefs, "hotkeyPreset", "classic") ? get(action, "classicKeys") : NULL;
    if (!keys)
        keys = get(action, "keys");
    return keys ? keys : get(get(app.lib.data, "actionKeys"), id(action));
}
static void add_action_row(Json *rows, Json *a, const char *label, int cmd) {
    const char *menu = text(a, "menu"), *shortcut = hotkey_text(a);
    if (!*menu)
        menu = is(a, "category", "tool") ? "Draw" : is(a, "category", "edit") ? "Edit" : "Tools";
    char name[1024];
    snprintf(name, sizeof name, "%s   /   %s%s%s", menu, label, *shortcut ? "      " : "", shortcut);
    Json *r = list_row(rows, name, cmd ? text(a, "hint") : "This command is not available right now.");
    if (!cmd)
        setbool(r, "disabled", true);
    setnum(r, "cmd", cmd);
}
static void tool_rows(Json *rows, const wchar_t *query) {
    Json *actions = get(app.lib.data, "actions"), *matches[TOOL_MATCH_LIMIT];
    int n = *query ? tool_matches(query, matches, COUNT(matches)) : count(actions);
    for (int i = 0; i < n; i++) {
        Json *a = *query ? matches[i] : at(actions, i);
        const char *label = text(a, "search");
        int cmd = command_id(id(a));
        if (!*label || !cmd || cmd == TOOL_SEARCH || cmd == EDIT_SEARCH)
            continue;
        add_action_row(rows, a, label, toolbar_child_info(id(a), NULL, false, NULL));
    }
}
int search_action(bool edit) {
    Json *actions = get(app.lib.data, "actions"), *rows = node(ARRAY);
    if (edit) {
        EditAction list[EDIT_CAP];
        int n_actions = edit_actions(list, COUNT(list));
        for (int i = 0; i < n_actions; i++) {
            EditAction item = list[i];
            if (!item.cmd || !item.enabled || item.cmd == EDIT_SEARCH || item.cmd == TOOL_SEARCH)
                continue;
            Json *a = find_id(actions, id(item.definition));
            add_action_row(rows, a, text(item.definition, "label"), item.cmd);
        }
    }
    int n = choose_filtered(NULL, edit ? L"Edit Selection" : L"Tool Search", rows, 0, L"Run",
                            edit ? NULL : tool_rows);
    int cmd = (int)num(at(rows, n), "cmd");
    drop(rows);
    return cmd;
}

static const struct {
    int code;
    const char *token;
} key_names[] = {{VK_ADD, "NumAdd"},    {VK_SUBTRACT, "NumSub"}, {VK_DELETE, "Delete"}, {VK_SPACE, "Space"},
                 {VK_TAB, "Tab"},       {VK_OEM_3, "`"},         {VK_OEM_1, ";"},       {VK_OEM_7, "'"},
                 {VK_RETURN, "Enter"},  {VK_UP, "Up"},           {VK_DOWN, "Down"},     {VK_LEFT, "Left"},
                 {VK_RIGHT, "Right"},   {VK_OEM_COMMA, ","},     {VK_OEM_PERIOD, "."},  {VK_OEM_4, "["},
                 {VK_OEM_6, "]"},       {VK_OEM_5, "\\"},        {VK_OEM_MINUS, "-"},   {VK_OEM_PLUS, "="},
                 {VK_OEM_2, "/"},       {VK_HOME, "Home"},       {VK_END, "End"},       {VK_PRIOR, "PageUp"},
                 {VK_NEXT, "PageDown"}, {VK_INSERT, "Insert"},   {VK_BACK, "Backspace"}};
static bool key_token(int key, bool ctrl, bool shift, bool alt, char out[64]) {
    char base[24] = "";
    if (key >= VK_NUMPAD0 && key <= VK_NUMPAD9)
        key = key - VK_NUMPAD0 + '0';
    if (key == VK_OEM_3 && shift && !ctrl && !alt) {
        strcpy(out, "~");
        return true;
    }
    if ((key >= 'A' && key <= 'Z') || (key >= '0' && key <= '9'))
        base[0] = (char)key;
    else if (key >= VK_F1 && key <= VK_F24)
        snprintf(base, sizeof base, "F%d", key - VK_F1 + 1);
    else
        for (int i = 0; i < COUNT(key_names); i++)
            if (key_names[i].code == key)
                strcpy(base, key_names[i].token);
    if (!*base)
        return false;
    snprintf(out, 64, "%s%s%s%s", ctrl ? "Ctrl+" : "", alt ? "Alt+" : "", shift ? "Shift+" : "", base);
    return true;
}
bool normalize_key(const char *input, char out[64]) {
    char s[96];
    int n = 0;
    for (; *input; input++) {
        if (isspace((unsigned char)*input))
            continue;
        if (n >= COUNT(s) - 12)
            return false;
        s[n++] = (char)toupper((unsigned char)*input);
    }
    s[n] = 0;
    unsigned flags = 0;
    char *base = s, *delimiter;
    while ((delimiter = strchr(base, '+')) != NULL) {
        if (SAME(base, "NUM+")) {
            strcpy(base, "NumAdd");
            break;
        }
        *delimiter = 0;
        unsigned mask = SAME(base, "CTRL") || SAME(base, "CONTROL") || SAME(base, "CMD") ||
                                SAME(base, "CMDORCTRL") || SAME(base, "META")
                            ? 1
                        : SAME(base, "ALT") || SAME(base, "OPTION") ? 2
                        : SAME(base, "SHIFT")                       ? 4
                                                                    : 0;
        if (!mask || (flags & mask))
            return false;
        flags |= mask;
        base = delimiter + 1;
    }
    if (SAME(base, "~")) {
        base = "`";
        flags |= 4;
    }
    const char *aliases[][2] = {{"PGUP", "PageUp"},           {"PGDN", "PageDown"},  {"DEL", "Delete"},
                                {"RETURN", "Enter"},          {"INS", "Insert"},     {"NUMPADADD", "NumAdd"},
                                {"NUMPADSUBTRACT", "NumSub"}, {"NUM-", "NumSub"},    {"ARROWUP", "Up"},
                                {"ARROWDOWN", "Down"},        {"ARROWLEFT", "Left"}, {"ARROWRIGHT", "Right"}};
    for (int i = 0; i < COUNT(aliases); i++)
        if (SAME(base, aliases[i][0]))
            strcpy(base, aliases[i][1]);
    int code = 0;
    if (*base && !base[1] && isalnum((unsigned char)*base))
        code = (unsigned char)*base;
    else if (base[0] == 'F' && isdigit((unsigned char)base[1]) && strlen(base) <= 3 &&
             strspn(base + 1, "0123456789") == strlen(base + 1)) {
        int index = atoi(base + 1);
        if (index >= 1 && index <= 24)
            code = VK_F1 + index - 1;
    } else
        for (int i = 0; i < COUNT(key_names); i++)
            if (!_stricmp(base, key_names[i].token))
                code = key_names[i].code;
    if (!code || (code == VK_F4 && (flags & 2)) || (code == VK_TAB && (flags & 2)))
        return false;
    return key_token(code, (flags & 1) != 0, (flags & 4) != 0, (flags & 2) != 0, out);
}
static bool matches_key(Json *keys, const char *key) {
    EACH (keys, i)
        if (!_stricmp(str(at(keys, i)), key))
            return true;
    return false;
}
static bool allowed(Json *a, int view) {
    bool layout = view == SHEETS, plan_view = view == PLAN_VIEW, three = view == ORBIT_VIEW;
    if (is(a, "scope", "layout"))
        return layout;
    if (is(a, "scope", "3d"))
        return three;
    if (is(a, "scope", "plan"))
        return plan_view;
    if (is(a, "scope", "model"))
        return plan_view || three;
    if (is(a, "category", "tool"))
        return plan_view || is(a, "id", "select") || (three && flag(a, "in3d"));
    if (is(a, "category", "edit"))
        return plan_view;
    return true;
}
int shortcut_context(void) {
    HWND editor = workspace_active();
    if (editor)
        return editor == workspace_find(SHEETS) ? SHEETS : ESTIMATE;
    return app.view == PLAN_VIEW ? PLAN_VIEW : ORBIT_VIEW;
}
int shortcut_token(int view, const char *token) {
    Json *actions = get(app.lib.data, "actions"), *custom = get(app.prefs, "hotkeys");
    EACH (custom, i) {
        Json *list = at(custom, i);
        if (!list->key || !matches_key(list, token))
            continue;
        Json *action = find_id(actions, list->key);
        if (action && allowed(action, view))
            return command_id(id(action));
    }
    /* The keymap orders shared keys explicitly. Registry insertion order can
       change with the order features are loaded. */
    bool classic = is(app.prefs, "hotkeyPreset", "classic");
    int best = 0, priority = INT_MAX;
    EACH (actions, i) {
        Json *a = at(actions, i);
        int rank = (int)number(a, "keyRank", 1000);
        if (rank >= priority)
            continue;
        if (!matches_key(get(a, "keys"), token) && !matches_key(get(a, "silentKeys"), token)) {
            if (!classic || (view != PLAN_VIEW && is(a, "category", "tool")) ||
                !matches_key(get(a, "classicKeys"), token))
                continue;
            rank += 2000;
        }
        if (rank >= priority || get(custom, id(a)) || !allowed(a, view))
            continue;
        int cmd = command_id(id(a));
        if (!cmd)
            continue;
        if (cmd == ADD_BREAK && cad_selected(app.sel))
            continue;
        best = cmd;
        priority = rank;
    }
    return best;
}
int shortcut_for_view(int view, int key, bool ctrl, bool shift, bool alt) {
    char token[64];
    if (!key_token(key, ctrl, shift, alt, token))
        return 0;
    return shortcut_token(view, token);
}
int shortcut_command(int key, bool ctrl, bool shift, bool alt) {
    return shortcut_for_view(shortcut_context(), key, ctrl, shift, alt);
}
int layout_shortcut(int key, bool ctrl, bool shift, bool alt) {
    int cmd = shortcut_for_view(SHEETS, key, ctrl, shift, alt);
    return cmd >= LY_SEND && cmd <= LY_NEXT ? cmd : 0;
}
bool hotkey_repeat(int cmd) {
    return (cmd >= NAV_FORWARD && cmd <= NAV_OUT) || cmd == ZOOM_IN || cmd == ZOOM_OUT || cmd == UNDO ||
           cmd == REDO || cmd == LY_ZOOM_IN || cmd == LY_ZOOM_OUT;
}
bool gesture_key(int key, bool ctrl, bool alt) {
    if (key == VK_ESCAPE)
        return false;
    if (ctrl || alt)
        return true;
    return (key >= '0' && key <= '9') || (key >= 'A' && key <= 'Z') ||
           (key >= VK_NUMPAD0 && key <= VK_DIVIDE) || key == VK_DELETE || key == VK_BACK || key == VK_TAB ||
           key == VK_SPACE || key == VK_RETURN || (key >= VK_OEM_1 && key <= VK_OEM_3) ||
           (key >= VK_OEM_4 && key <= VK_OEM_8);
}
bool alt_graph(void) {
    return GetKeyState(VK_CONTROL) < 0 && GetKeyState(VK_RMENU) < 0;
}
const char *hotkey_text(Json *a) {
    Json *bindings0 = action_keys(a), *custom = get(app.prefs, "hotkeys");
    const char *k = "";
    EACH (bindings0, i) {
        const char *token = str(at(bindings0, i));
        if (!*token)
            continue;
        bool taken = false;
        EACH (custom, j) {
            Json *item = at(custom, j);
            if (item->key && !SAME(item->key, id(a)) && matches_key(item, token)) {
                Json *other = find_id(get(app.lib.data, "actions"), item->key);
                if (other && allowed(other, shortcut_context()) && command_id(item->key) != command_id(id(a))) {
                    taken = true;
                    break;
                }
            }
        }
        if (!taken) {
            k = token;
            break;
        }
    }
    static const char *const labels[][2] = {{"NumAdd", "Num +"},  {"NumSub", "Num -"}, {"PageUp", "PgUp"},
                                            {"PageDown", "PgDn"}, {"Delete", "Del"},   {"Insert", "Ins"}};
    for (int i = 0; i < COUNT(labels); i++)
        if (SAME(k, labels[i][0]))
            return labels[i][1];
    return k;
}

static const int key_views[] = {PLAN_VIEW, ORBIT_VIEW, SHEETS, ESTIMATE};
static const char *const key_view_labels[] = {"Plan", "3D", "Layout", "Materials List"};
static const struct {
    const char *keys, *label, *group;
    unsigned mask;
} editor_keys[] = {{"Esc", "Cancel, clear the selection or return to the previous tool", "Plan editing", 1},
                   {"Shift+Esc", "Go forward to the next tool", "Plan editing", 1},
                   {"Backspace", "Delete the selection or remove the last sketch point", "Plan editing", 1},
                   {"Enter", "Open the selected object", "Plan editing", 1},
                   {"Arrows", "Nudge by one snap grid step or scroll the plan", "Plan editing", 1},
                   {"Shift+Arrows", "Nudge by one drawing grid step", "Plan editing", 1},
                   {"Tab / Enter", "Enter coordinates or draw to a typed length", "Drawing walls", 1},
                   {"Shift+Click / Ctrl+Click", "Add to the selection or toggle an object", "Plan editing", 1},
                   {"Shift+Drag / Ctrl+Drag", "Add or toggle objects inside the marquee", "Plan editing", 1},
                   {"Right-click", "Select an object and open its context menu", "Plan editing", 1},
                   {"Both mouse buttons", "Cancel the current action", "Plan editing", 1},
                   {"Wheel", "Zoom about the pointer", "Navigation", 1},
                   {"Middle drag", "Pan the plan", "Navigation", 1},
                   {"Shift", "Restrict angles while drawing or dragging", "Hold keys", 1},
                   {"Ctrl", "Move without angle, grid or object snaps", "Hold keys", 1},
                   {"S", "Suspend object snaps", "Hold keys", 1},
                   {"Alt / Right drag", "Draw walls continuously", "Hold keys", 1},
                   {"W A S D / Arrows", "Move, hold Shift to run", "Walkthrough", 2},
                   {"Esc", "Release the mouse or leave the walkthrough", "Walkthrough", 2},
                   {"R / Shift+R", "Rotate the selection by 90 degrees", "Classic keys", 1}};
static unsigned key_mask(Json *a) {
    unsigned mask = 0;
    for (int i = 0; i < COUNT(key_views); i++)
        if (allowed(a, key_views[i]))
            mask |= 1u << i;
    return mask;
}
static void key_scope(unsigned mask, char out[96]) {
    out[0] = 0;
    if (mask == 15) {
        strcpy(out, "All views");
        return;
    }
    for (int i = 0; i < COUNT(key_views); i++)
        if (mask & (1u << i)) {
            if (*out)
                strcat(out, ", ");
            strcat(out, key_view_labels[i]);
        }
}
static bool append_token(char result[256], const char *key, const char *divider) {
    size_t length0 = strlen(result);
    if (!*key || length0 + strlen(key) + strlen(divider) >= 256)
        return false;
    if (length0)
        strcat(result, divider);
    strcat(result, key);
    return true;
}
static void keys_text(Json *a, char result[256], unsigned context, bool display) {
    Json *keys = action_keys(a);
    Json *silent = get(get(app.prefs, "hotkeys"), id(a)) ? NULL : get(a, "silentKeys");
    *result = 0;
    for (int k = 0; k < 2; k++) {
        Json *group = k ? silent : keys;
        EACH (group, i) {
            const char *token = str(at(group, i));
            if (!*token || (k && matches_key(keys, token)))
                continue;
            if (display) {
                bool used = false;
                for (int j = 0; j < COUNT(key_views); j++)
                    if ((context & (1u << j)) && shortcut_token(key_views[j], token) == command_id(id(a))) {
                        used = true;
                        break;
                    }
                if (!used)
                    continue;
            }
            if (!append_token(result, token, display ? " / " : " | "))
                return;
        }
    }
}
static bool save_hotkeys(HWND h, Json *map) {
    Json *old = copy(get(app.prefs, "hotkeys"));
    if (count(map))
        put(app.prefs, "hotkeys", map);
    else {
        drop(map);
        unset(app.prefs, "hotkeys");
    }
    if (preferences_save()) {
        drop(old);
        update_ui();
        return true;
    }
    if (old)
        put(app.prefs, "hotkeys", old);
    else
        unset(app.prefs, "hotkeys");
    native_prompt(h, L"Windows could not save the shortcut changes. The previous shortcuts are still in use.",
                  L"Keyboard Shortcuts", MB_OK | MB_ICONWARNING);
    return false;
}
static Json *parse_keys(const char *keys) {
    char text0[512];
    if (strlen(keys) >= sizeof text0)
        return NULL;
    strcpy(text0, keys);
    Json *result = node(ARRAY);
    char *part = text0;
    while (*part) {
        char *next = strchr(part, '|');
        if (next)
            *next++ = 0;
        char token[64];
        if (!normalize_key(part, token) || (next && !*next) ||
            (count(result) >= 4 && !matches_key(result, token))) {
            drop(result);
            return NULL;
        }
        if (!matches_key(result, token))
            push(result, string_value(token));
        if (!next)
            break;
        part = next;
    }
    return result;
}

static bool confirm_keys(HWND h, Json *a, Json *assign) {
    Json *actions = get(app.lib.data, "actions"), *custom = get(app.prefs, "hotkeys");
    unsigned mask = key_mask(a);
    EACH (custom, i) {
        Json *item = at(custom, i);
        if (!item->key || SAME(id(a), item->key))
            continue;
        Json *other = find_id(actions, item->key);
        if (!other || !(mask & key_mask(other)))
            continue;
        EACH (assign, j) {
            const char *key = str(at(assign, j));
            if (matches_key(item, key)) {
                wchar_t name[256], answer[512];
                wide(name, COUNT(name), text(other, "label"));
                swprintf(answer, COUNT(answer),
                         L"%hs is assigned to %ls in the same view. Change that shortcut first or choose "
                         L"another key.",
                         key, name);
                native_prompt(h, answer, L"Keyboard Shortcuts", MB_OK | MB_ICONWARNING);
                return false;
            }
        }
    }
    EACH (assign, j) {
        const char *key = str(at(assign, j));
        int own = command_id(id(a));
        if (matches_key(get(custom, id(a)), key))
            continue;
        for (int i = 0; i < COUNT(key_views); i++) {
            if (!(mask & (1u << i)))
                continue;
            int other = shortcut_token(key_views[i], key);
            if (!other || other == own)
                continue;
            wchar_t name[256], title[256], prompt[740];
            wide(name, COUNT(name), action_name(other));
            wide(title, COUNT(title), text(a, "label"));
            swprintf(prompt, COUNT(prompt),
                     L"%hs runs %ls in %hs. Assign it to %ls instead in the views where both commands are "
                     L"available?",
                     key, name, key_view_labels[i], title);
            if (native_prompt(h, prompt, L"Keyboard Shortcuts", MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) !=
                IDYES)
                return false;
            break;
        }
    }
    return true;
}
static Json *hotkey_map(void) {
    Json *existing = get(app.prefs, "hotkeys");
    return existing && existing->kind == OBJECT ? copy(existing) : node(OBJECT);
}
static bool edit_shortcut(HWND h, Json *a) {
    char keys[256], scope[96];
    keys_text(a, keys, 0, false);
    key_scope(key_mask(a), scope);
    const Setting f[] = {
        {L"Shortcut", "keys", L"Keys (separate with |)", LABEL},
        {L"Shortcut", "_views", L"Available in", READ_FIELD, 0, 0, 0, scope},
        {L"Shortcut", "_clear", L"Remove shortcut", READ_FIELD, 0, 0, 0, "Clear the Keys field to unassign."}};
    Json *data = node(OBJECT);
    setstr(data, "keys", keys);
    wchar_t title[256];
    wide(title, COUNT(title), text(a, "label"));
    Inspector ui = {title, data, f, COUNT(f), h};
    bool ok = false;
    while (inspect_settings(&ui)) {
        Json *assign = parse_keys(text(data, "keys"));
        if (!assign) {
            native_prompt(h,
                          L"Enter up to four keys, such as Ctrl+Shift+M or F10. Separate choices with | or "
                          L"leave the field empty.",
                          L"Keyboard Shortcuts", MB_OK | MB_ICONWARNING);
            continue;
        }
        if (!confirm_keys(h, a, assign)) {
            drop(assign);
            continue;
        }
        Json *map = hotkey_map();
        put(map, id(a), assign);
        ok = save_hotkeys(h, map);
        break;
    }
    drop(data);
    return ok;
}
typedef struct {
    DialogLayout layout;
    bool filling;
    int sort;
    bool reverse;
    Json *rows;
} KeyDialog;
static const char *const key_columns[] = {"label", "keys", "scope", "path"};
static Json *key_row(HWND h, KeyDialog *d) {
    HWND list = GetDlgItem(h, 10);
    LVITEMW q = {.mask = LVIF_PARAM, .iItem = ListView_GetNextItem(list, -1, LVNI_SELECTED)};
    return q.iItem >= 0 && ListView_GetItem(list, &q) ? at(d->rows, (int)q.lParam) : NULL;
}
static Json *key_action(Json *r) {
    return get(r, "entry") ? at(get(app.lib.data, "actions"), (int)num(r, "entry")) : NULL;
}
static void key_detail(HWND h, KeyDialog *d) {
    Json *row = key_row(h, d), *a = key_action(row);
    bool custom = a && get(get(app.prefs, "hotkeys"), id(a));
    EnableWindow(GetDlgItem(h, 14), a != NULL);
    EnableWindow(GetDlgItem(h, 15), custom);
    EnableWindow(GetDlgItem(h, 16), count(get(app.prefs, "hotkeys")) > 0);
    wchar_t description[1536];
    char text0[1536];
    const char *detail = text(a, "hint");
    snprintf(text0, sizeof text0, "%s%s", custom ? "Custom shortcut. " : "",
             *detail ? detail : text(row, "label"));
    wide(description, COUNT(description), text0);
    SetDlgItemTextW(h, 17, description);
}
static int CALLBACK compare_keys(LPARAM left, LPARAM right, LPARAM data) {
    KeyDialog *d = (KeyDialog *)data;
    Json *a = at(d->rows, (int)left), *b = at(d->rows, (int)right);
    int order = _stricmp(text(a, key_columns[d->sort]), text(b, key_columns[d->sort]));
    if (!order)
        order = _stricmp(text(a, "label"), text(b, "label"));
    return d->reverse ? -order : order;
}
static void fill_key_list(HWND h, KeyDialog *d, Json *selected0) {
    HWND list = GetDlgItem(h, 10);
    wchar_t query[256];
    GetDlgItemTextW(h, 11, query, COUNT(query));
    bool all = IsDlgButtonChecked(h, 13) == BST_CHECKED;
    int picked = -1;
    d->filling = true;
    SendMessageW(list, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(list);
    EACH (d->rows, i) {
        Json *r = at(d->rows, i);
        if (!all && !*text(r, "keys"))
            continue;
        wchar_t fields[4][512];
        bool match = !*query;
        for (int j = 0; j < COUNT(key_columns); j++) {
            wide(fields[j], COUNT(fields[j]), text(r, key_columns[j]));
            if (!match && *fields[j] &&
                FindNLSStringEx(LOCALE_NAME_INVARIANT, FIND_FROMSTART | NORM_IGNORECASE, fields[j], -1, query,
                                -1, NULL, NULL, NULL, 0) >= 0)
                match = true;
        }
        if (!match)
            continue;
        LVITEMW item = {.mask = LVIF_TEXT | LVIF_PARAM,
                        .iItem = ListView_GetItemCount(list),
                        .pszText = fields[0],
                        .lParam = i};
        int row = ListView_InsertItem(list, &item);
        if (row < 0)
            continue;
        for (int j = 1; j < COUNT(key_columns); j++)
            ListView_SetItemText(list, row, j, fields[j]);
        if (selected0 && key_action(r) == selected0)
            picked = i;
    }
    if (d->sort >= 0)
        ListView_SortItems(list, compare_keys, d);
    int n = ListView_GetItemCount(list);
    if (n) {
        LVFINDINFOW f = {.flags = LVFI_PARAM, .lParam = picked};
        int pos = picked < 0 ? 0 : ListView_FindItem(list, -1, &f);
        pos = pos < 0 ? 0 : pos;
        ListView_SetItemState(list, pos, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
        ListView_EnsureVisible(list, pos, FALSE);
    }
    wchar_t count0[128];
    swprintf(count0, COUNT(count0), L"%d %ls    %ls", n, n == 1 ? L"entry" : L"entries",
             is(app.prefs, "hotkeyPreset", "classic") ? L"Classic shortcuts" : L"Default shortcuts");
    SetDlgItemTextW(h, 18, count0);
    SendMessageW(list, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(list, NULL, TRUE);
    d->filling = false;
    key_detail(h, d);
}

static void key_rows(HWND h, KeyDialog *d, Json *selected0) {
    Json *actions = get(app.lib.data, "actions");
    int context = ComboBox_GetCurSel(GetDlgItem(h, 12));
    unsigned views = context > 0 && context <= COUNT(key_views) ? (1u << (context - 1)) : 15;
    drop(d->rows);
    d->rows = node(ARRAY);
    EACH (actions, i) {
        Json *a = at(actions, i);
        unsigned mask = key_mask(a);
        if (!(views & mask) || !command_id(id(a)))
            continue;
        char scope[96], keys[256];
        key_scope(mask, scope);
        keys_text(a, keys, mask & views, true);
        Json *row = list_row(d->rows, text(a, "label"), NULL);
        setnum(row, "entry", i);
        setstr(row, "keys", keys);
        setstr(row, "scope", scope);
        setstr(row, "path", *text(a, "path") ? text(a, "path") : text(a, "menu"));
    }
    for (int i = 0; i < COUNT(editor_keys); i++) {
        if (!(editor_keys[i].mask & views) ||
            (i == COUNT(editor_keys) - 1 && !is(app.prefs, "hotkeyPreset", "classic")))
            continue;
        Json *row = list_row(d->rows, editor_keys[i].label, NULL);
        setstr(row, "keys", editor_keys[i].keys);
        setstr(row, "scope", editor_keys[i].mask == 2 ? "3D" : "Plan");
        setstr(row, "path", editor_keys[i].group);
    }
    fill_key_list(h, d, selected0);
}
static void key_button(HWND h, KeyDialog *d, int cmd) {
    Json *a = key_action(key_row(h, d));
    bool changed0 = false;
    if (cmd == 16) {
        if (native_prompt(h, L"Restore all default keyboard shortcuts?", L"Keyboard Shortcuts",
                          MB_ICONQUESTION | MB_YESNO | MB_DEFBUTTON2) == IDYES)
            changed0 = save_hotkeys(h, NULL);
    } else if (a && cmd == 15) {
        Json *map = hotkey_map();
        unset(map, id(a));
        changed0 = save_hotkeys(h, map);
    } else if (a && cmd == 14)
        changed0 = edit_shortcut(h, a);
    if (changed0)
        key_rows(h, d, a);
}
static INT_PTR CALLBACK key_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    KeyDialog *d = (KeyDialog *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {
            {11, GROW_X}, {12, MOVE_X}, {13, MOVE_X},          {10, GROW_X | GROW_Y}, {14, MOVE_Y},
            {15, MOVE_Y}, {16, MOVE_Y}, {17, GROW_X | MOVE_Y}, {18, GROW_X | MOVE_Y}, {IDOK, MOVE_X | MOVE_Y}};
        d = (KeyDialog *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        init_dialog_layout(h, &d->layout, anchors, COUNT(anchors));
        SendDlgItemMessageW(h, 11, EM_SETLIMITTEXT, 255, 0);
        SendDlgItemMessageW(h, 11, EM_SETCUEBANNER, TRUE, (LPARAM)L"Find a shortcut, command or menu");
        HWND list = GetDlgItem(h, 10), combo = GetDlgItem(h, 12);
        ComboBox_AddString(combo, L"All views");
        for (int i = 0; i < COUNT(key_views); i++) {
            wchar_t title[48];
            wide(title, COUNT(title), key_view_labels[i]);
            ComboBox_AddString(combo, title);
        }
        ComboBox_SetCurSel(combo, 0);
        ListView_SetExtendedListViewStyle(list, LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP |
                                                    LVS_EX_HEADERDRAGDROP);
        RECT bounds;
        GetClientRect(list, &bounds);
        static const int widths[] = {37, 22, 17, 24};
        static const wchar_t *const headings[] = {L"Command", L"Shortcut", L"View", L"Menu or group"};
        for (int i = 0; i < COUNT(headings); i++) {
            LVCOLUMNW col = {
                .mask = LVCF_TEXT | LVCF_WIDTH,
                .pszText = (wchar_t *)headings[i],
                .cx = (bounds.right - GetSystemMetricsForDpi(SM_CXVSCROLL, window_dpi(h)) - ui_px(4)) *
                      widths[i] / 100};
            ListView_InsertColumn(list, i, &col);
        }
        key_rows(h, d, NULL);
        SetFocus(GetDlgItem(h, 11));
        return FALSE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp))
        return TRUE;
    if (msg == WM_NOTIFY && wp == 10 && !d->filling) {
        NMHDR *note = (NMHDR *)lp;
        if (note->code == LVN_ITEMCHANGED)
            key_detail(h, d);
        else if (note->code == NM_RETURN || (note->code == NM_DBLCLK && ((NMITEMACTIVATE *)lp)->iItem >= 0))
            key_button(h, d, 14);
        else if (note->code == LVN_COLUMNCLICK) {
            int col = ((NMLISTVIEW *)lp)->iSubItem;
            if (col < 0 || col >= COUNT(key_columns))
                return FALSE;
            d->reverse = d->sort == col && !d->reverse;
            d->sort = col;
            ListView_SortItems(note->hwndFrom, compare_keys, d);
            int i = ListView_GetNextItem(note->hwndFrom, -1, LVNI_SELECTED);
            if (i >= 0)
                ListView_EnsureVisible(note->hwndFrom, i, FALSE);
        } else
            return FALSE;
        return TRUE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int code = LOWORD(wp), notify = HIWORD(wp);
    if (code == IDCANCEL || code == IDOK)
        EndDialog(h, code);
    else if (code == 12 && notify == CBN_SELCHANGE)
        key_rows(h, d, key_action(key_row(h, d)));
    else if ((code == 11 && notify == EN_CHANGE) || (code == 13 && notify == BN_CLICKED))
        fill_key_list(h, d, key_action(key_row(h, d)));
    else if (code >= 14 && code <= 16 && notify == BN_CLICKED)
        key_button(h, d, code);
    else
        return FALSE;
    return TRUE;
}
void shortcut_editor(void) {
    KeyDialog d = {.sort = -1};
    native_dialog(app.instance, MAKEINTRESOURCEW(221), app.main, key_proc, (LPARAM)&d);
    drop(d.rows);
}

/* Store only repeatable tool choices. A floor change or undo can replace
   every object in the plan, so no entry may hold a plan object or a pick. */
typedef struct {
    int tool, variant, item, style, stair;
    bool closed;
    void (*finish)(Json *);
    Json *defaults;
    double angle;
} ToolChoice;
typedef struct {
    ToolChoice entry[100];
    int n;
} ToolStack;
static ToolStack previous_tools, next_tools;
static bool restoring_tool;
static int activating_variant, active_item = -1;
static int item_index(const char *key, Json *o) {
    if (o) {
        Json *list = get(app.lib.data, key);
        EACH (list, i)
            if (at(list, i) == o)
                return i;
    }
    return -1;
}
static bool edit_variant(int cmd) {
    switch (cmd) {
    case CAD_PICK:
    case CAD_BREAK:
    case CAD_TRIM:
    case CAD_EXTEND:
    case CAD_JOIN:
    case CAD_FILLET:
    case CAD_CHAMFER:
    case CAD_STRETCH:
    case JOIN_ROOFS:
    case ROOF_JOIN_TOOL:
    case NOTE_ADD_LEADER:
    case WALK_KEY_ADD:
    case WALK_KEY_DELETE:
        return true;
    }
    return false;
}
static ToolChoice tool_choice(void) {
    if (edit_variant(app.variant) || app.edit_mode)
        return (ToolChoice){.tool = SELECT_TOOL, .item = -1, .style = -1};
    ToolChoice c = {app.tool,           app.variant,       active_item,     item_index("styles", app.style),
                    app.stair_kind,     app.sketch_closed, app.sketch_done, NULL,
                    app.placement_angle};
    if (app.tool_options) {
        const char *names[] = {"width",   "by",  "sides",  "size", "render",
                               "profile", "def", "height", "sill", "library"};
        c.defaults = node(OBJECT);
        for (int i = 0; i < COUNT(names); i++) {
            Json *o = get(app.tool_options, names[i]);
            if (o && (o->kind == STRING || o->kind == NUMBER))
                put(c.defaults, names[i], copy(o));
        }
    }
    return c;
}
static void clear_tools(ToolStack *s) {
    while (s->n)
        drop(s->entry[--s->n].defaults);
}
void reset_tool_history(void) {
    clear_tools(&previous_tools);
    clear_tools(&next_tools);
    app.have_click = false;
}
static void push_tool(ToolStack *s, ToolChoice c) {
    if (s->n == COUNT(s->entry)) {
        drop(s->entry[0].defaults);
        memmove(s->entry, s->entry + 1, (size_t)(--s->n) * sizeof c);
    }
    s->entry[s->n++] = c;
}
void choose_placement_item(Json *item) {
    int index = item_index("items", item);
    if (app.tool == PLACE && index >= 0 && item != app.item) {
        active_item = index;
        app.item = item;
        if (app.variant == STRUCT_COLUMN || app.variant == STRUCT_SOFFIT)
            app.structure_items[app.variant == STRUCT_SOFFIT] = item;
        unset(app.tool_options, "width");
    }
}
void activate_tool(int base) {
    if (!restoring_tool && !app.resume_tool && app.tool >= SELECT_TOOL && app.tool < END_TOOLS &&
        !edit_variant(activating_variant)) {
        ToolChoice c = tool_choice();
        if (c.tool != base || c.variant != activating_variant) {
            push_tool(&previous_tools, c);
            clear_tools(&next_tools);
        } else
            drop(c.defaults);
    }
    active_item = base == PLACE ? item_index("items", app.item) : -1;
    cancel_drag();
    if (solar_drag(app.mouse_nav))
        nav_reset();
    reset_variant();
    app.tool = base;
    app.stair_kind = 0;
    app.style = NULL;
    if (base != SELECT_TOOL)
        select_one(NULL);
}
static bool step_tool(bool forward) {
    ToolStack *from = forward ? &next_tools : &previous_tools, *to = forward ? &previous_tools : &next_tools;
    while (from->n) {
        ToolChoice c = from->entry[--from->n];
        Json *item = at(get(app.lib.data, "items"), c.item);
        if ((c.tool == app.tool && c.variant == app.variant) || (c.tool == PLACE && !item) ||
            (c.variant == CAD_INSERT_BLOCK && !find_id(get(plan(), "cadBlockDefs"), text(c.defaults, "def")))) {
            drop(c.defaults);
            continue;
        }
        if (!app.resume_tool)
            push_tool(to, tool_choice());
        restoring_tool = true;
        if (c.tool == PLACE)
            app.item = item;
        set_tool(c.tool);
        app.stair_kind = c.stair;
        app.style = at(get(app.lib.data, "styles"), c.style);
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
static bool temporary_mode(int mode) {
    return mode == POSITION_PASTE || mode == ZOOM_REGION || mode == PAN_TOOL;
}
void edit_mode(int mode) {
    // Switching between temporary tools should not add Select to the Escape history.
    if (!mode && app.resume_tool && step_tool(false))
        return;
    bool resume =
        temporary_mode(mode) && (temporary_mode(app.edit_mode) ? app.resume_tool
                                                               : !app.edit_mode && !edit_variant(app.variant) &&
                                                                     (app.tool != SELECT_TOOL || app.variant));
    if (mode && (app.tool != SELECT_TOOL || app.variant))
        set_tool(SELECT_TOOL);
    else
        cancel_drag();
    app.edit_mode = mode;
    app.edit_step = 0;
    app.resume_tool = resume;
    app.paste.placed = false;
    update_ui();
    redraw();
    if (app.canvas)
        SetFocus(app.canvas);
}
bool plane_pending(void) {
    return (app.variant == CEILING_PLANE || app.variant == ROOF_PLANE || app.variant == GABLE_LINE) &&
           (get(app.tool_options, "a") || get(app.tool_options, "firstPt"));
}
bool tool_escape(bool forward) {
    if (temporary_mode(app.edit_mode)) {
        edit_mode(0);
        return true;
    }
    if (walk_draft_key(VK_ESCAPE))
        return true;
    if (app.variant == NOTE_NORTH && get(app.tool_options, "a") && !app.drag) {
        V at0 = pt(app.tool_options, "a");
        unset(app.tool_options, "a");
        note_draw(at0, at0);
        cancel_drag();
    } else if ((app.variant == NOTE_LABEL && get(app.tool_options, "a")) || app.copy_mode || app.edit_mode ||
               app.drag || app.chain || app.bending || app.wire) {
        cancel_drag();
    } else if (edit_variant(app.variant)) {
        set_tool(SELECT_TOOL);
    } else if (plane_pending()) {
        unset(app.tool_options, "firstPt");
        unset(app.tool_options, "a");
        unset(app.tool_options, "b");
    } else if (app.sel) {
        select_one(NULL);
    } else if (app.view == PLAN_VIEW && step_tool(forward)) {
        return true;
    } else if (app.tool != SELECT_TOOL || app.variant) {
        set_tool(SELECT_TOOL);
    } else
        return false;
    update_ui();
    redraw();
    return true;
}
void reset_variant(void) {
    drop(app.arc_track);
    app.arc_track = NULL;
    drop(app.sketch);
    app.sketch = NULL;
    app.sketch_done = NULL;
    drop(app.tool_options);
    app.tool_options = NULL;
    app.variant = 0;
    app.corner_hover = false;
    app.placement_angle = 0;
    app.bending = false;
}
void start_variant(int base, int cmd, Json *options) {
    activating_variant = cmd;
    set_tool(base);
    activating_variant = 0;
    app.variant = cmd;
    app.tool_options = options;
    snprintf(app.action, sizeof app.action, "%s", action_name(cmd));
    update_ui();
    redraw();
}
bool extra_command(int cmd) {
    if (layer_command(cmd))
        return true;
    if (layout_command(cmd))
        return true;
    if (schedule_command(cmd))
        return true;
    if (costs_command(cmd))
        return true;
    if (render_command(cmd))
        return true;
    if (solar_command(cmd))
        return true;
    if (vr_command(cmd))
        return true;
    if (walk_command(cmd))
        return true;
    if (nav_command(cmd))
        return true;
    if (camera_command(cmd))
        return true;
    if (dim_command(cmd))
        return true;
    if (note_command(cmd))
        return true;
    if (cad_command(cmd))
        return true;
    if (plant_command(cmd))
        return true;
    if (site_command(cmd))
        return true;
    if (survey_command(cmd))
        return true;
    if (mep_command(cmd))
        return true;
    if (lighting_command(cmd))
        return true;
    if (electrical_command(cmd))
        return true;
    if (molding_command(cmd))
        return true;
    if (fixture_command(cmd))
        return true;
    if (cabinet_command(cmd))
        return true;
    if (painter_command(cmd))
        return true;
    if (material_command(cmd))
        return true;
    if (frame_command(cmd))
        return true;
    if (deck_command(cmd))
        return true;
    if (stair_command(cmd))
        return true;
    if (structure_command(cmd))
        return true;
    if (roof_command(cmd))
        return true;
    if (foundation_command(cmd))
        return true;
    if (level_command(cmd))
        return true;
    if (room_command(cmd))
        return true;
    if (opening_command(cmd))
        return true;
    return wall_command(cmd);
}
bool extra_draw(V a, V b) {
    if (camera_draw(a, b))
        return true;
    if (dim_draw(a, b))
        return true;
    if (note_draw(a, b))
        return true;
    if (cad_draw(a, b))
        return true;
    if (site_draw(a, b))
        return true;
    if (molding_draw(a, b))
        return true;
    if (cabinet_draw(a, b))
        return true;
    if (frame_draw(a, b))
        return true;
    if (deck_draw(a, b))
        return true;
    if (stair_draw(a, b))
        return true;
    if (roof_draw(a, b))
        return true;
    return wall_draw(a, b);
}
bool extra_click(V p) {
    if (plane_pending()) {
        if (get(app.tool_options, "firstPt"))
            return roof_draw(pt(app.tool_options, "firstPt"), p);
        if (app.variant == CEILING_PLANE)
            return place_ceiling_plane(p);
    }
    if (solar_click(p))
        return true;
    if (walk_key_click(p))
        return true;
    if (dim_click(p))
        return true;
    if (note_click(p))
        return true;
    if (cad_click(p))
        return true;
    if (site_click(p))
        return true;
    if (survey_click(p))
        return true;
    if (electrical_click(p))
        return true;
    if (molding_click(p))
        return true;
    if (paint_click(p))
        return true;
    if (frame_click(p))
        return true;
    if (roof_click(p))
        return true;
    if (foundation_click(p))
        return true;
    return wall_click(p);
}
