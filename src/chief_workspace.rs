//! Translate known Chief file command numbers, never native window messages.
//! Unknown entries stay visible for review and manual assignment.
use super::*;

/// Only commands whose HomeCraft action does the same job.
fn action(id: u32) -> Option<&'static str> {
    Some(match id {
        101 => "file.new",
        102 => "file.open",
        105 => "file.save",
        106 => "cad.exportDxf",
        108 => "view3d.focusSelected",
        109 => "layout.print",
        112 => "layout.sendToLayout",
        113 => "cad.exportPlanImage",
        115 => "window.closeView",
        118 => "cad.exportDxfAll",
        149 => "cameras.panorama",
        152 => "annotate.textMacros",
        162 => "layout.refresh3d",
        167 => "annotate.noteTypes",
        172 => "custom-backsplash",
        177 => "rendering.technique.clay",
        183 => "cad-construction",
        191 => "rendering.denoise",
        197 => "cad.simplify",
        199 => "rendering.sun.settings",
        201 => "cad-point",
        202 => "cad-line",
        203 => "cad-arc",
        204 => "cad.arcMode.about",
        205 => "cad-box",
        206 => "cad-oval",
        207 => "cad-circle",
        209 => "north-arrow",
        210 => "cad-circle-center",
        211 => "framing-blocking",
        213 => "cad-line-arrow",
        215 => "column",
        216 => "sun-angle",
        218 => "cad-rect",
        219 => "framing-general",
        220 => "framing-roof-beam",
        221 => "beam",
        224 => "roofs.editAll",
        227 => "framing-floor-truss",
        228 => "roof.ceilingPlane",
        230 => "roof-plane",
        231 => "roofs.join",
        232 => "roof.gableLine",
        233 => "framing-rafter",
        234 => "framing-joist",
        235 => "framing-bearing-line",
        236 => "framing-joist-direction",
        237 => "edit.parallel",
        238 => "framing-roof-truss",
        240 => "levels.down",
        241 => "levels.up",
        242 => "edit.multipleCopy",
        249 => "cad.changeLineArc",
        263 => "cad.import",
        265 => "edit.p2pMove",
        267 => "edit.reflect",
        268 => "cad.fillet",
        269 => "cad.chamfer",
        271 => "site-driveway-spline",
        272 => "site-driveway-polyline",
        274 => "cad.join",
        275 => "edit.addBreak",
        280 => "cad.extend",
        281 => "cad.trim",
        283 => "cad-spline",
        285 => "cad.closePolyline",
        292 => "moldings.makeRoomPolyline",
        300 => "cad.filletRadius",
        305 => "annotate.autoRoomDims",
        308 => "rendering.sun.toggle",
        309 => "view.axesFloating",
        310 => "view.axesFixed",
        311 => "electrical.adjustLights",
        312 => "view.axesOrigin",
        314 => "view3d.shadows",
        321 => "materials.scope.component",
        322 => "ramp",
        329 => "partition",
        330 => "cabinet-base",
        331 => "cabinet-tall",
        332 => "cabinet-wall",
        333 => "shelf",
        334 => "soffit",
        335 => "door",
        336 => "sliding-door",
        337 => "dwl.place.door-pocket",
        338 => "dwl.place.door-bifold-2",
        339 => "garage-door",
        341 => "window",
        342 => "bay-window",
        343 => "dwl.place.window-box",
        344 => "bow-window",
        351 => "pier-round",
        352 => "pad-square",
        355 => "wall-hatching",
        356 => "moldings.cornerBoards",
        357 => "moldings.quoins",
        359 => "select",
        360 => "wall",
        362 => "curved-wall",
        363 => "divider",
        365 => "railing",
        367 => "edit-break-wall",
        368 => "half-wall",
        369 => "curved-half-wall",
        380 => "roofs.build",
        382 => "framing.settings",
        383 => "dwl.place.door-fixed",
        393 => "landing",
        394 => "cameras.floorOverview",
        395 => "cameras.perspectiveOverview",
        396 => "framing.overview",
        400 => "view.refresh",
        401 => "window-zoom",
        402 => "window.undoZoom",
        403 => "window.zoomOut",
        404 => "view.fit",
        406 => "window.side.layers",
        409 => "cad.detailManagement",
        410 => "levels.reference",
        413 => "add-light",
        415 => "view.toolbars",
        422 => "paint-adjust",
        424 => "skylight",
        426 => "cameras.viewDefaults",
        427 => "view.color",
        431 => "camera",
        434 => "window.swap",
        435 => "roof.floatingDormer",
        436 => "dormer",
        438 => "interior.library",
        439 => "edit.prefs",
        441 => "custom-countertop",
        443 => "slab",
        444 => "slab-with-footing",
        450 => "cameras.playPath",
        454 => "marker",
        456 => "dim-interior",
        459 => "dim-manual",
        460 => "text",
        461 => "callout",
        462 => "outlet",
        463 => "outlet-220",
        464 => "light",
        465 => "switch",
        468 => "wire",
        471 => "cad.blockManagement",
        472 => "view3d.orbitIn",
        473 => "view3d.orbitOut",
        474 => "view.crosshairs",
        477 => "slab-hole",
        479 => "build.rebuild",
        482 => "framing.buildSelected",
        484 => "view3d.orbitUp",
        485 => "view3d.orbitDown",
        486 => "view3d.orbitLeft",
        487 => "view3d.orbitRight",
        488 => "view3d.tiltUp",
        489 => "view3d.tiltDown",
        490 => "view3d.moveForward",
        491 => "view3d.moveBack",
        492 => "view3d.moveLeft",
        493 => "view3d.moveRight",
        494 => "view3d.turnLeft",
        495 => "view3d.turnRight",
        496 => "view3d.moveUp",
        497 => "view3d.moveDown",
        500 => "customize.toolbars",
        503 => "stair-straight",
        505 => "tools.objectSnaps",
        507 => "tools.angleSnaps",
        516 => "cabinets.defaults",
        518 => "levels.settings",
        519 => "defaults.foundation",
        520 => "electrical.defaults",
        521 => "schedules.window",
        528 => "schedules.door",
        534 => "schedules.note",
        546 => "stair",
        562 => "note",
        564 => "estimating.export",
        569 => "estimating.prices",
        570 => "materials.planMaterials",
        574 => "estimating.settings",
        575 => "estimating.toMaster",
        576 => "estimating.fromMaster",
        581 => "openings.flipHinge",
        582 => "openings.flipSwing",
        590 => "window.zoomIn",
        642 => "electrical.autoOutlets",
        644 => "edit.deleteObjects",
        648 => "annotate.autoExterior",
        650 => "edit.selectNext",
        651 => "edit.openObject",
        652 => "edit.copyPaste",
        654 => "edit.delete",
        655 => "edit.undo",
        656 => "cad.makeBlock",
        658 => "cad.explodeBlock",
        659 => "dim-end-to-end",
        663 => "edit.center",
        664 => "roofs.gableOverOpening",
        667 => "edit.redo",
        668 => "cad.toWalls",
        680 => "levels.addAbove",
        681 => "levels.addBelow",
        683 => "foundation.build",
        685 => "levels.change",
        686 => "layout.changePage",
        691 => "dim-angular",
        693 => "cabinets.generateCountertop",
        713 => "cameras.orthoOverview",
        714 => "cameras.orthoFloorOverview",
        715 => "framing.overview2",
        716 => "section",
        717 => "section-back-clipped",
        718 => "wall-elevation",
        720 => "cameras.elevationAll",
        723 => "roof.hole",
        725 => "rendering.technique.standard",
        727 => "rendering.technique.duotone",
        728 => "rendering.technique.technical",
        729 => "cameras.elevationFront",
        730 => "cameras.elevationBack",
        731 => "cameras.elevationLeft",
        732 => "cameras.elevationRight",
        734 => "dim-centerline",
        738 => "dwl.place.opening-pass-through",
        739 => "rendering.technique.lines",
        741 => "rendering.technique.watercolor",
        742 => "rendering.technique.handdrawn",
        743 => "rendering.technique.pbr",
        744 => "schedules.wall",
        757 => "dim-point-to-point",
        762 => "edit.transform",
        765 => "dim-baseline",
        766 => "cad-point-marker",
        767 => "framing-ref-marker",
        769 => "site-fence",
        771 => "pony-wall",
        777 => "cabinets.schedule",
        781 => "electrical.schedule",
        790 => "foundation-wall",
        791 => "interior-wall",
        792 => "curved-foundation-wall",
        793 => "curved-interior-wall",
        794 => "curved-pony-wall",
        797 => "wallTypes.edit",
        798 => "schedules.roomFinish",
        803 => "help.launch",
        807 => "help.about",
        816 => "rendering.options",
        818 => "rendering.technique.glass",
        820 => "view3d.orbit",
        821 => "view3d.pan",
        822 => "view3d.dolly",
        831 => "site-terrain-perimeter",
        834 => "site-elev-point",
        835 => "site-elev-line",
        836 => "site-elev-spline",
        843 => "site-elev-region",
        848 => "site-sidewalk",
        849 => "site-sidewalk-polyline",
        857 => "site-driveway",
        861 => "site-hole",
        875 => "cad.convertPolyline",
        880 => "tools.gridSnaps",
        918 => "window.side.layers",
        4001 => "window.tileH",
        4005 => "window.tileV",
        15046 => "view.statusBar",
        20001 => "site-raised",
        20002 => "site-lowered",
        20003 => "site-hill",
        20004 => "site-valley",
        20005 => "site-flat",
        20008 => "site-garden-bed-round",
        20009 => "site-garden-bed-kidney",
        20010 => "site-pond-round",
        20011 => "stairs.autoStairwell",
        20012 => "deck-railing",
        20016 => "layout.draw.pageTable",
        20019 => "view.toolPalette",
        20022 => "roofs.gableWalls",
        20023 => "roofs.hipWalls",
        20027 => "site-feature-kidney",
        20029 => "layout.titleBlock",
        20031 => "annotate.addText",
        20034 => "layout.exchangeNext",
        20035 => "layout.exchangePrev",
        20041 => "paint-eyedropper",
        20043 => "window-pan",
        20051 => "opening",
        20054 => "file.drawingSheetSetup",
        20056 => "layout.nextSheet",
        20057 => "layout.prevSheet",
        20059 => "window.side.project-browser",
        20063 => "view.lineWeights",
        20064 => "view.drawingSheet",
        20065 => "rendering.slider",
        20075 => "layer-painter",
        20076 => "site-terrain-break",
        20077 => "plants.createImage",
        20080 => "site-retaining-wall",
        20081 => "site-retaining-wall-curved",
        20082 => "moldings.line",
        20083 => "moldings.polyline",
        20088 => "edit.replaceFromLibrary",
        20092 => "arrow",
        20093 => "annotate.tempDims",
        20105 => "file.printPreview",
        20108 => "view.grid",
        20109 => "cad.arcMode.startEndOn",
        20110 => "cad.arcMode.center",
        20111 => "cad.arcMode.tangent",
        20122 => "edit.defaults",
        20123 => "plants.growth",
        20125 => "plants.hardinessZones",
        20130 => "layout.newSheet",
        20134 => "plants.chooser",
        20136 => "window.fillBuilding",
        20137 => "layout.insertBefore",
        20138 => "layout.deleteSheet",
        20140 => "window.nextTab",
        20150 => "view3d.spin",
        20152 => "window.prevTab",
        20154 => "cameras.turntable",
        20155 => "cabinet-filler",
        20156 => "tall-filler",
        20157 => "wall-filler",
        20160 => "wall-material-region",
        20168 => "defaults.generalWall",
        20175 => "file.projectInformation",
        20178 => "templates.new",
        20180 => "templates.save",
        20184 => "view.rebuild3d",
        20185 => "view3d.tilt",
        20187 => "view3d.keyOrbit",
        20188 => "view3d.keyTilt",
        20189 => "view3d.keyDolly",
        20190 => "view3d.keyPan",
        20194 => "edit.cut",
        20195 => "edit.copy",
        20196 => "edit.paste",
        20199 => "edit.pasteHold",
        20201 => "site-garden-bed",
        20202 => "site-pond-kidney",
        20204 => "site-sidewalk-spline",
        20206 => "site-terrain-wall",
        20207 => "site-terrain-wall-spline",
        20208 => "site-terrain-curb",
        20209 => "site-terrain-curb-spline",
        20210 => "site-stepping",
        20211 => "site-stepping-round",
        20229 => "leader-line",
        20237 => "rich-text",
        20249 => "revision-cloud",
        20261 => "dwl.showOpen3d",
        20262 => "dwl.showClosed3d",
        20300 => "layout.addRevision",
        20301 => "layout.draw.revisionTable",
        20302 => "file.info",
        20307 => "stairs.addBreakline",
        20308 => "stairs.removeBreakline",
        20311 => "cabinets.openDoors",
        20312 => "cabinets.closeDoors",
        20313 => "cabinets.openDrawers",
        20314 => "cabinets.closeDrawers",
        20317 => "dwl.place.window-niche",
        20325 => "rendering.reflections",
        20329 => "view.saveActive",
        20330 => "cameras.save",
        20338 => "edit.pasteHoldPosition",
        20345 => "dwl.place.door-barn",
        20347 => "dwl.place.door-shower",
        20351 => "view.editActive",
        20356 => "layout.duplicateSheet",
        20357 => "outlet-gfci",
        20358 => "electrical.toGfci",
        20359 => "electrical.to110",
        20370 => "site-grass",
        20371 => "site-grass-round",
        20401 => "rendering.handDrawnOnTop",
        21000 => "edit.findReplace",
        22992 => "cameras.resetSavedPosition",
        22993 => "cameras.resetSavedAll",
        22996 => "dim-running",
        22998 => "slab-footing",
        23399 => "window.tabWindows",
        23406 => "polygon-room",
        23422 => "annotate.editExtensions",
        23428 => "edit.selectAll",
        23431 => "cad.arcMode.free",
        23432 => "cad-ellipse",
        23435 => "walk-path",
        23436 => "cameras.addKeyFrame",
        23441 => "materials.scope.object",
        23442 => "materials.scope.room",
        23443 => "materials.scope.floor",
        23444 => "materials.scope.plan",
        23446 => "edit.copyPasteInPlace",
        23447 => "dwl.explodeMulled",
        23452 => "dwl.makeMulled",
        23454 => "paint",
        23462 => "cameras.recordPath",
        23463 => "help.keys",
        23474 => "help.keys",
        23479 => "materials.blend",
        23492 => "edit.align",
        23493 => "customize.import",
        23498 => "edit.layerProps",
        23631 => "sunangle.makeShadow",
        23674 => "site.holesAroundBuildings",
        23707 => "glass-wall",
        23709 => "glass-pony-wall",
        23716 => "estimating.selection",
        23739 => "annotate.markCenterline",
        23746 => "view3d.hideFacingWalls",
        23777 => "materials.copySelected",
        23806 => "window.fillSelected",
        23841 => "file.open",
        23878 => "rendering.depthCue",
        23887 => "estimating.report",
        23902 => "framing-girder-truss",
        23912 => "tools.toolSearch",
        23935 => "view.actionHistory",
        24021 => "site.placeRefPoint",
        24023 => "electrical.adjustBrightness",
        24132 => "electrical.lightSetFromSelection",
        24134 => "dwl.showOpen2d",
        24135 => "dwl.showClosed2d",
        _ => return None,
    })
}
/// Parent buttons open a tool group, or start its first tool.
fn button(id: u32) -> Option<&'static str> {
    Some(match id {
        20221 => "family.wall",
        20218 => "family.railing",
        376 => "family.door",
        377 => "family.window",
        378 => "family.roof",
        379 => "family.framing",
        385 => "family.stairs",
        386 => "family.cabinet",
        387 => "family.electrical",
        388 => "family.dimension",
        389 => "family.text",
        398 => "family.cad",
        399 => "cad-arc",
        423 => "annotate.autoExterior",
        542 => "family.trim",
        543 => "family.floor",
        547 => "cad-rect",
        549 => "cad-circle",
        709 => "family.section",
        710 => "family.camera",
        724 => "family.technique",
        759 => "family.walkthrough",
        760 => "cad-point",
        839 => "family.elevation",
        828 => "family.elevationData",
        20030 => "family.terrainModifier",
        829 => "family.terrainFeature",
        20127 => "family.plant",
        20212 => "family.gardenBed",
        20369 => "family.grassRegion",
        20213 => "family.waterFeature",
        20214 => "site-stepping",
        20215 => "family.terrainWall",
        273 => "family.driveway",
        358 => "family.slab",
        695 => "family.sidewalk",
        20219 => "site-fence",
        796 => "curved-wall",
        825 => "view3d.orbit",
        20332 => "@planView",
        _ => return action(id),
    })
}
/// Layout pages have their own drawing tools, and the ray trace toolbar saves
/// the picture of the 3D view.
fn placed(section: &str, id: u32) -> Option<&'static str> {
    Some(match (section, id) {
        ("pages", 389) => "layout.draw.text",
        ("pages", 398) => "layout.draw.line",
        ("pages", 547) => "layout.draw.rect",
        ("pages", 549) => "layout.draw.circle",
        ("pages", 20249) => "layout.draw.cloud",
        ("pages", 283 | 399 | 760) => return None,
        ("rendering", 113) => "cad.export3dImage",
        _ => return button(id),
    })
}
/// The matching drawing tool of a layout page, or the CAD version of Add Break.
pub(super) fn companion(id: &CStr) -> Option<&'static CStr> {
    Some(match id.to_bytes() {
        b"text" => c"layout.draw.text",
        b"cad-line" => c"layout.draw.line",
        b"cad-rect" => c"layout.draw.rect",
        b"cad-circle" => c"layout.draw.circle",
        b"edit.addBreak" => c"cad.addBreak",
        _ => return None,
    })
}
/// Names of common commands without a HomeCraft match, for the review only.
fn known(id: u32) -> Option<&'static str> {
    Some(match id {
        114 => "Print Image",
        208 => "Cross Box",
        212 => "Edit Layout Lines",
        214 => "Plan Footprint",
        217 => "Insulation Box",
        293 => "Bring To Front",
        315 => "Marquee Select Similar",
        316 => "Select All Similar",
        327 => "Layer Set Management",
        358 => "Slab Tools",
        376 => "Door Tools",
        377 => "Window Tools",
        378 => "Roof Tools",
        379 => "General Framing Tools",
        385 => "Stair Tools",
        386 => "Cabinet Tools",
        387 => "Electrical Tools",
        388 => "Dimension Tools",
        389 => "Text Tools",
        391 => "Camera View Lighting Tools",
        398 => "Line Tools",
        399 => "Arc Tools",
        412 => "Ruby Console",
        423 => "Automatic Dimension Tools",
        440 => "Camera View Options",
        445 => "Add to Library",
        448 => "Build House",
        481 => "Delete Surface",
        499 => "Connect CAD Segments",
        509 => "Referenced Plans/Layouts",
        511 => "General Plan/Layout Defaults",
        542 => "Trim Tools",
        543 => "Floor Tools",
        547 => "Box Tools",
        549 => "Circle Tools",
        550 => "Materials List Tools",
        559 => "Save Thumbnail Image",
        573 => "Material Defaults",
        586 => "Structural Member Reporting",
        603 => "Porch",
        604 => "Deck",
        608 => "Living Room",
        609 => "Dining Room",
        610 => "Family Room",
        611 => "Kitchen",
        613 => "Bathroom",
        616 => "Bedroom",
        618 => "Office",
        619 => "Entry",
        620 => "Hallway",
        621 => "Closet",
        624 => "Laundry Room",
        626 => "Garage",
        633 => "Stairwell",
        646 => "Edit Area",
        662 => "Connect Walls",
        675 => "Match Properties",
        676 => "Apply Properties",
        687 => "Current CAD Layer",
        694 => "Road Tools",
        695 => "Sidewalk Tools",
        696 => "Explode 3D Solid",
        700 => "Arc Centers and Ends",
        707 => "Default Sets",
        708 => "Active Defaults",
        709 => "Orthographic View Tools",
        710 => "Camera View Tools",
        724 => "Rendering Techniques",
        759 => "Walkthrough Tools",
        760 => "Point Tools",
        768 => "CAD Detail From View",
        773 => "Align Text Left",
        774 => "Center Text",
        775 => "Align Text Right",
        778 => "Schedule Tools",
        796 => "Curved Wall Tools",
        814 => "Auto Detail",
        817 => "Adjust Image Properties",
        825 => "Move Camera With Mouse",
        828 => "Terrain Elevation Tools",
        829 => "Terrain Feature Tools",
        839 => "Terrain Tools",
        868 => "Disconnect Selected Edge",
        873 => "CPU Ray Trace",
        2000 => "Default Configuration",
        2001 => "Terrain Configuration",
        2002 => "Space Planning Configuration",
        15049 => "Join and Lap Ends",
        20030 => "Terrain Modifier Tools",
        20066 => "Start Time Logging",
        20067 => "Stop Time Logging",
        20068 => "View Time Log",
        20090 => "Check Spelling",
        20094 => "Endpoint Snaps",
        20095 => "Midpoint Snaps",
        20096 => "Center Snaps",
        20097 => "Quadrant Snaps",
        20098 => "On Object Snaps",
        20099 => "Tangent Extensions",
        20100 => "Perpendicular Extensions",
        20101 => "Orthogonal Extensions",
        20102 => "Point/Marker Snaps",
        20103 => "Intersection Snaps",
        20113 => "Default Edit Mode",
        20114 => "Concentric Edit Mode",
        20115 => "Resize Edit Mode",
        20116 => "Fillet Edit Mode",
        20120 => "Bumping/Pushing",
        20127 => "Plant Tools",
        20131 => "Sprinkler Tools",
        20158 => "Roof Framing Tools",
        20159 => "Floor/Ceiling Framing Tools",
        20181 => "Active Layer Set Control",
        20183 => "3D Solid Tools",
        20186 => "Active Default Set Control",
        20200 => "Paste Special",
        20212 => "Garden Bed Tools",
        20213 => "Water Feature Tools",
        20214 => "Stepping Stone Tools",
        20215 => "Terrain Wall and Curb Tools",
        20218 => "Railing and Deck Tools",
        20219 => "Fencing Tools",
        20220 => "Active Dimension Defaults Control",
        20221 => "Straight Wall Tools",
        20223 => "Clear Snaps",
        20240 => "Select Objects By Center",
        20241 => "Select Contained Objects",
        20242 => "Select Intersected Objects",
        20252 => "Adjust Effects",
        20332 => "Saved Plan View Control",
        20336 => "Pause Ray Trace",
        20337 => "Start/Resume Ray Trace",
        20369 => "Grass Tools",
        23457 => "Align With Wall Above",
        23458 => "Align With Wall Below",
        23466 => "Object Eyedropper",
        23467 => "Select Properties To Paint",
        23641 => "Structural Member Reporting Control",
        23644 => "Send To Back",
        23743 => "Point To Point Center",
        23750 => "Add Object(s) to Style Palette",
        23818 => "Referenced Plans/Layouts",
        23844 => "Save Entire Project",
        23951 => "Hide Selected Edge",
        23958 => "New Project",
        23959 => "Add New Plan to Project",
        23998 => "Move Object (Local)",
        24000 => "Move Object's Label (Local)",
        24027 => "Interactive Material Editor",
        _ => return None,
    })
}
fn unmapped(id: u32) -> String {
    format!("Chief #{id}")
}
pub(super) fn is_unmapped(name: &str) -> bool {
    name.starts_with("Chief #")
}
/// A readable name for a command that is still unassigned.
pub(super) fn title(name: &str) -> &str {
    name.strip_prefix("Chief #")
        .and_then(|id| known(id.parse().ok()?))
        .unwrap_or(name)
}
/// HomeCraft always uses these keys for the same action.
fn fixed(id: u32, keys: &str) -> Option<&'static str> {
    match (id, keys) {
        (20151, "Esc") => Some("Cancel Selection/Previous Command"),
        (20142, "Shift+Esc") => Some("Next Command"),
        _ => None,
    }
}
/// Undo the XML escapes, then use HomeCraft's names for the number pad.
/// Its digits are the same shortcut as the digits above the letters.
fn key_name(keys: &str) -> String {
    let mut keys = keys
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    if let Some(at) = keys.rfind("Num+") {
        let name = match &keys[at + 4..] {
            "+" => "NumAdd",
            "-" => "NumSub",
            digit if digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit() => digit,
            _ => return keys,
        }
        .to_owned();
        keys.truncate(at);
        keys += &name;
    }
    keys
}
fn section(group: &str) -> Option<&'static str> {
    Some(match group {
        "File Management" => "standard",
        "Zoom" => "view",
        "Resources" => "sideWindows",
        "Snap Toggles" => "snaps",
        "Floor Up/Down" => "floor",
        "Cameras and Navigation" | "Camera Tools" => "3d",
        "Ray Trace" => "rendering",
        "Edit" | "Edit Modes" => "edit",
        "Plan Setup" => "planView",
        "Page Management" => "layoutViews",
        "Architectural Features" | "Architectural Tools" => "architectural",
        "Annotate" | "Annotations & CAD" | "Arc Creation Modes" => "annotation",
        "Terrain Features" => "terrain",
        "Terrain" => "extendedBuild",
        "Layout" => "pages",
        "Materials List" => "materialsList",
        "Toggle Modes" => "view",
        "Active Saved Plans" | "Active Saved Plan Views" | "Saved Plan Views" => "planView",
        "Active Default Set Control"
        | "Active Default Sets"
        | "Active Default Set Control Toolbar"
        | "Active Layer Set Control Toolbar" => "viewTab",
        _ => return None,
    })
}
impl Input {
    pub(super) fn chief_keys(&mut self, text: &str) -> Result<(), &'static str> {
        if text.contains("<!") || !text.contains("<UserHotkeys") || !text.contains("</UserHotkeys>")
        {
            return Err("Choose a Chief Architect hotkey XML export.");
        }
        let field = |part: &str, name: &str| {
            part.split_once(&format!("<{name}>"))
                .and_then(|(_, s)| s.split_once(&format!("</{name}>")))
                .map(|(s, _)| s.trim().to_string())
        };
        for part in text.split("<command>").skip(1).take(8193) {
            let Some((body, _)) = part.split_once("</command>") else {
                return Err("Incomplete hotkey XML.");
            };
            let Some(keys) = field(body, "keyCodes").filter(|s| !s.is_empty()) else {
                continue;
            };
            let id = field(body, "id")
                .and_then(|s| s.parse::<u32>().ok())
                .ok_or("Invalid command number.")?;
            if keys.len() > 512 || self.len() >= 2048 {
                return Err("Too many or oversized shortcuts.");
            }
            if let Some(name) = fixed(id, &keys) {
                let row = format!("{name}   {keys}");
                if !self.fixed.contains(&row) {
                    self.fixed.push(row);
                }
                continue;
            }
            let name = action(id)
                .map(str::to_owned)
                .unwrap_or_else(|| unmapped(id));
            self.keys.push((name, key_name(&keys)));
        }
        self.native_keys = true;
        Ok(())
    }
    pub(super) fn chief_bar(&mut self, name: &str, text: &str) -> Result<(), &'static str> {
        let mut lines = text.lines().skip(3);
        let mut groups = Vec::new();
        while let Some(label) = lines.next() {
            let label = label.trim();
            if label.is_empty() || label == "Buttons" {
                break;
            }
            if label.len() > 180 || groups.len() >= 128 {
                return Err("This toolbar configuration is too large.");
            }
            let _views = lines.next().ok_or("Missing toolbar views.")?;
            let ids = lines.next().ok_or("Missing toolbar commands.")?;
            if ids.len() > 8192 {
                return Err("This toolbar has too many buttons.");
            }
            groups.push((label, ids));
        }
        let config = if groups.iter().any(|(s, _)| *s == "Terrain Features") {
            "terrain"
        } else if groups.iter().any(|(s, _)| *s == "Terrain") {
            "extended"
        } else {
            "default"
        };
        if self.configuration.is_some() {
            return Err("Select one toolbar configuration at a time.");
        }
        self.configuration = Some((name.to_owned(), config.to_string()));
        for (label, ids) in groups {
            for id in ids.split_ascii_whitespace() {
                if self.len() >= 2048 {
                    return Err("Limit the import to 2,048 entries.");
                }
                let id = id.parse::<u32>().map_err(|_| "Invalid toolbar command.")?;
                let Some(group) = section(label) else {
                    self.skipped
                        .push(format!("{label}   {}", title(&unmapped(id))));
                    continue;
                };
                let target = placed(group, id)
                    .map(str::to_owned)
                    .unwrap_or_else(|| unmapped(id));
                self.buttons.push((group.to_string(), target));
            }
        }
        Ok(())
    }
}

/// Translate the data-only part of a macro. Nothing is ever run. A live
/// expression starts with a sign that the plan strips when it is stored.
pub(super) fn macro_value(row: PlanRef) -> Result<String, String> {
    use crate::smart_macros::{translate, Translated, LIVE_SIGN};
    let raw = row
        .text(c"Value")
        .to_str()
        .map_err(|_| "the text is damaged")?;
    Ok(match translate(raw, row.flag(c"ShouldEval"))? {
        Translated::Live(source) => format!("{LIVE_SIGN}{source}"),
        Translated::Text(text) | Translated::Manual(text, _) => text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::action_views;
    #[test]
    fn sample_workspace_formats() {
        let mut input = Input::default();
        input.read("keys.xml","<UserHotkeys><command><id>360</id><keyCodes>W, A</keyCodes></command><command><id>99999</id><keyCodes>G</keyCodes></command></UserHotkeys>").unwrap();
        assert_eq!(input.keys[0].0, "wall");
        assert!(input.keys[1].0.starts_with("Chief #"));
        input.read("One.toolbar","Chief Toolbar File: 9.0\nProduct\nff\nArchitectural Features\n0\n359 20221 376\n\nButtons\n").unwrap();
        assert_eq!(input.buttons[1].1, "family.wall");
        input.read("macros.json",r#"{"Macros":[{"Name":"alias","ShouldEval":true,"Value":"macros.project_name"},{"Name":"size","ShouldEval":true,"Value":"obj.width.round('in')"},{"Name":"unsafe","ShouldEval":true,"Value":"system('ignored')"}]}"#).unwrap();
        assert_eq!(input.notes[0].1, "%project_name%");
        assert_eq!(input.notes[1].1, "\u{1}width.round(\"in\")");
        assert_eq!(input.skipped.len(), 1);
    }
    #[test]
    fn every_mapped_command_exists_and_runs() {
        let library = json::Owned::from_bytes(include_bytes!("../native/library.json")).unwrap();
        let library = library.view();
        let families = library.property(c"toolbars.families");
        let runs = |id: &CStr| {
            !library.field(c"actions").find_id(id).is_null() && toolbar_command(library, id) > 0
        };
        let mut mapped = 0;
        for id in 0..=30_000 {
            if let Some(target) = action(id) {
                let target = CString::new(target).unwrap();
                assert!(runs(&target), "{id} {target:?}");
                assert!(
                    crate::commands::command_for(library, target.to_bytes()) != 0,
                    "{id} {target:?}"
                );
                assert!(action_views(library, &target) != 0, "{id} {target:?}");
                assert!(known(id).is_none(), "{id} has a name but is mapped");
                mapped += 1;
            }
            for section in ["pages", "rendering", "architectural"] {
                let Some(target) = placed(section, id) else {
                    continue;
                };
                let target = CString::new(target).unwrap();
                assert!(
                    target.as_c_str() == c"@planView"
                        || families.children().any(|f| f.is(c"family", &target))
                        || runs(&target),
                    "{section} {id} {target:?}"
                );
            }
        }
        assert!(mapped > 280);
        for id in [c"text", c"cad-line", c"cad-rect", c"cad-circle", c"edit.addBreak"] {
            assert!(runs(id) && runs(companion(id).unwrap()));
        }
    }
    #[test]
    fn commands_map_by_what_they_do() {
        for (id, target) in [
            (21000, "edit.findReplace"),
            (683, "foundation.build"),
            (394, "cameras.floorOverview"),
            (714, "cameras.orthoFloorOverview"),
            (757, "dim-point-to-point"),
            (459, "dim-manual"),
            (546, "stair"),
            (503, "stair-straight"),
        ] {
            assert_eq!(action(id), Some(target), "{id}");
        }
        // Solids, new projects and room boxes have no equivalent.
        for id in [20183, 23958, 603, 604] {
            assert_eq!(button(id), None, "{id}");
        }
        assert_eq!(placed("pages", 389), Some("layout.draw.text"));
        assert_eq!(placed("annotation", 389), Some("family.text"));
        assert_eq!(title("Chief #23958"), "New Project");
        assert_eq!(title("Chief #99999"), "Chief #99999");
        for (from, to) in [
            ("Num++", "NumAdd"),
            ("Ctrl+Num+-", "Ctrl+NumSub"),
            ("Ctrl+Num+1", "Ctrl+1"),
            ("Num+*", "Num+*"),
            ("&amp;", "&"),
            ("W, A", "W, A"),
        ] {
            assert_eq!(key_name(from), to);
        }
    }
    #[test]
    fn local_workspace_samples() {
        let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
            return;
        };
        let library = json::Owned::from_bytes(include_bytes!("../native/library.json")).unwrap();
        let empty = json::Owned::empty_object();
        let tables = Tables {
            library: library.view(),
            prefs: empty.view(),
        };
        let root = std::path::PathBuf::from(&root);
        let mut seen = 0;
        for (name, kind) in [("Hotkeys.xml", "X18"), ("UserHotkeys.xml", "X17")] {
            let mut data = Input::default();
            data.read(name, &std::fs::read_to_string(root.join(name)).unwrap())
                .unwrap();
            let total = data.keys.len();
            let fixed = data.fixed.len();
            // Settle every conflict in favor of the first command listed.
            let mut review = Review::new(tables, data.clone(), empty.view(), c"plan");
            let conflicts = review.conflicts.len();
            assert!(review.rows.len() >= data.len());
            let ready = review.changes;
            for _ in 0..8 {
                for conflict in &review.conflicts {
                    data.choices.insert(conflict.id.clone(), true);
                }
                review = Review::new(tables, data.clone(), empty.view(), c"plan");
            }
            assert!(!review.conflicts.iter().any(keys::Conflict::undecided));
            eprintln!("Hotkeys {kind}: {ready}/{} imported, {fixed} already built in, {conflicts} conflicts, {} shortcuts released", total + fixed, review.released);
            seen += 1;
        }
        for entry in std::fs::read_dir(root.join("Toolbars")).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".toolbar") {
                continue;
            }
            let mut data = Input::default();
            data.read(&name, &std::fs::read_to_string(entry.path()).unwrap())
                .unwrap();
            let total = data.len();
            let review = Review::new(tables, data, empty.view(), c"plan");
            assert_eq!(review.rows.len(), total);
            eprintln!("Toolbar {seen}: {}/{total} buttons imported", review.changes);
            seen += 1;
        }
        for entry in std::fs::read_dir(&root).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with("MACROS.json") {
                continue;
            }
            let mut data = Input::default();
            data.read(&name, &std::fs::read_to_string(entry.path()).unwrap())
                .unwrap();
            eprintln!("Macros {seen}: {}/{}", data.notes.len(), data.len());
            seen += 1;
        }
        assert!(seen > 6);
    }
}
