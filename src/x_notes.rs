//! Library notes, text macros, markers and callouts.
//!
//! Every entry becomes ordinary HomeCraft data: a text note, a marker, a
//! callout or a named text macro that the native editors can change. An
//! entry of the Macro kind registers `%x18.name%`, so one edit in Text
//! Macros or Detail Designations updates every note that uses it. Nothing
//! in the library is run as code.
//!
//! The wording is original and generic. It holds blanks and reminders, not
//! engineering values, and makes no claim about any building code.
//!
//! Limits:
//! * Object, room and wall names are copied when the note is placed.
//! * Floor elevations and plate heights are stored for each floor. Placing
//!   any note that uses the same field again recalculates it.
use crate::inventory::{rows, Row};
use crate::*;
use std::collections::HashSet;
use std::ffi::{CStr, CString};

const PREFIX: &str = "x18.";
/// The macro editor accepts no more than this.
const MAX_MACROS: i32 = 1024;
/// Longer lines wrap at this many characters.
const COLUMNS: usize = 60;
const DETAIL_FOLDER: &str = "Pro Plan Tools/Detail Annotations Designated From Plan";

/// Editable wording for each entry that has no special behavior.
#[rustfmt::skip]
const WORDS: &[(&str, &str)] = &[
    // Library instructions
    ("Instructions", "CLOSET SYSTEM NOTES\n1. Place a closet section against the wall.\n2. Open its specification to set width, depth and height.\n3. Add rods, shelves and drawers, then check door and drawer clearance.\n4. Confirm field dimensions before ordering."),
    ("1.Fireplace Tool Instructions", "FIREPLACE NOTES\n1. Choose the firebox or insert and place it at the wall.\n2. Set the opening, then add the surround, hearth and mantel.\n3. Take all clearances from the instructions for the selected unit.\n4. Show the vent or chimney route on the plan."),
    ("0.Free Sample Pack", "FIREPLACE SAMPLE LIST\nUnit: ____\nOpening W x H: ____\nSurround: ____\nHearth: ____\nMantel: ____\nVent route: ____"),
    ("Rabs Le Mans Blind Corner Cabinet Instructions", "BLIND CORNER PULL-OUT NOTES\n1. Mark the blind side and the door hinge side.\n2. Confirm the clear door opening and inside cabinet depth.\n3. Check that the trays swing clear of handles and appliances.\n4. Match the hardware size to the supplier's cabinet chart."),
    ("0.Info", "DOOR BUILDER NOTES\nSet width, height and thickness first. Then choose the panel layout, stile and rail sizes, glass and finish.\nDoor mark: ____   Swing: ____   Hardware: ____"),
    ("Information and instructions", "WAINSCOT AND PANELING NOTES\nPanel height: ____\nStile width: ____   Rail width: ____\nSpace panels evenly between corners and casings. Adjust end stiles so no narrow panel remains."),
    ("Instructions For Custom Items in Toolbars", "CUSTOM SHELF FINISHES\n1. Place the shelf and select it.\n2. Open its specification and choose the shelf and bracket finishes.\n3. Use the material painter to repeat a finish on other shelves."),
    // Reference lists
    ("Abbreviations-Acronyms", "ABBREVIATIONS\nAFF = above finish floor\nBM = beam\nCL = centerline\nCLG = ceiling\nCONC = concrete\nDIA = diameter\nEQ = equal\nEXT = exterior\nFF = finish floor\nGWB = gypsum wall board\nHDR = header\nINT = interior\nNTS = not to scale\nOC = on center\nPT = preservative treated\nRO = rough opening\nTYP = typical\nUNO = unless noted otherwise\nVIF = verify in field"),
    ("Applicable Codes", "APPLICABLE CODES\nConfirm the adopted editions and local amendments with the building department.\nResidential: ____\nEnergy: ____\nPlumbing: ____\nMechanical: ____\nElectrical: ____\nFire: ____"),
    // Structural hardware and tables
    ("SIMPSON STHD14", "STHD14 STRAP TYPE HOLD-DOWN\nLocation: ____   Quantity: ____\nPlace before the concrete pour. Take edge distance, embedment and fasteners from the current manufacturer data and the engineer's plan."),
    ("MM ENG TABLE HOLD DOWN 01", "HOLD-DOWN TABLE\nMARK | HARDWARE | POST | FASTENERS | ANCHOR\nHD1 | ____ | ____ | ____ | ____\nHD2 | ____ | ____ | ____ | ____\nHD3 | ____ | ____ | ____ | ____\nValues by the project engineer."),
    ("MM ENG TABLE SHEARWALL", "SHEAR WALL TABLE\nMARK | SHEATHING | EDGE NAILS | FIELD NAILS | SILL ANCHORS\nSW1 | ____ | ____ | ____ | ____\nSW2 | ____ | ____ | ____ | ____\nSW3 | ____ | ____ | ____ | ____\nValues by the project engineer."),
    ("MM ENG TEXT SHEARWALL NOTES", "SHEAR WALL NOTES\n1. Wall marks refer to the shear wall table.\n2. Block all panel edges where the table calls for it.\n3. Do not overdrive nails through the panel face.\n4. Keep hold-downs tight to the end posts.\n5. Leave panel nailing exposed until it has been inspected."),
    ("CS-WSP", "CS-WSP\nContinuously sheathed braced wall, wood structural panels. Length and nailing per bracing plan."),
    ("SW1", "SW1\nShear wall type 1. See shear wall table."),
    ("SW2", "SW2\nShear wall type 2. See shear wall table."),
    // Foundation plan text
    ("MM PLAN FND TEXT 8\" CONC WALL", "8\" CONCRETE WALL\nFooting and reinforcing per foundation plan."),
    ("MM PLAN FND TEXT ANCHOR BOLTS", "ANCHOR BOLTS\nDiameter: ____   Embedment: ____   Spacing: ____\nPlace a bolt near each plate end and splice."),
    ("MM PLAN FND TEXT HOLD DOWNS", "HOLD-DOWN\nMark: ____\nSet the anchor before the pour and align it with the end post above."),
    ("MM PLAN FND TEXT SLOPE TO DOOR", "SLOPE SLAB TO DOOR\nSlope: ____"),
    ("MM PLAN FND TEXT THICKENED SLAB", "THICKENED SLAB AT BEARING LINE\nWidth: ____   Depth: ____   Reinforcing: ____"),
    ("MM PLAN FND TEXT VENT AT CORNERS", "FOUNDATION VENT\nPlace near the corner for cross ventilation. Keep clear of beams and hold-downs."),
    ("MM PLAN FND TEXT VENT CALCS", "CRAWL SPACE VENT CALCULATION\nFloor area: ____\nRequired vent ratio: ____\nRequired net free area: ____\nNet free area of each vent: ____\nVents provided: ____"),
    ("MM PLAN FND TEXT VENTILATION NOTES", "CRAWL SPACE VENTILATION NOTES\n1. Space vents for air flow across the whole crawl space.\n2. Cover the ground with a lapped vapor retarder.\n3. Screen all vents.\n4. Keep insulation clear of the openings."),
    // Floor and roof plan text
    ("MM PLAN NOTE ALT FURNACE FROM GAS", "ALTERNATE HEATING EQUIPMENT\nReplace the gas furnace with: ____\nRevise circuits, condensate drain, vents and duct sizes to suit."),
    ("MM PLAN ROOF TRUSS TYP", "MANUFACTURED ROOF TRUSSES, TYPICAL\nSpacing: ____   Pitch: ____   Heel height: ____\nLayout and bracing per truss drawings."),
    ("MM PLAN TEXT FIREPLACE", "FIREPLACE\nUnit: ____   Fuel: ____\nHearth, clearances and vent per manufacturer."),
    ("MM PLAN TEXT GARAGE SLAB", "GARAGE SLAB\nThickness: ____   Reinforcing: ____\nSlope to vehicle door. Compact the base before the pour."),
    ("MM PLAN TEXT HEADER 4X10", "4X10 HEADER\nGrade: ____   Trimmers each end: ____"),
    ("MM PLAN TEXT HEADER SPEC", "HEADER\nSize: ____   Grade: ____   Trimmers each end: ____\nUse this size unless another is shown on the plan."),
    ("MM PLAN TEXT STAIR DATA", "STAIR DATA\nRisers: ____ at ____\nTreads: ____ at ____\nClear width: ____   Headroom: ____\nHandrail height: ____"),
    // Section text at two drawing scales
    ("MM SECTION 1/2 TYP ROOF", "TYPICAL ROOF ASSEMBLY\nRoofing: ____\nUnderlayment: ____\nRoof sheathing: ____\nTrusses or rafters: ____\nInsulation: ____\nVapor retarder: ____\nCeiling board: ____"),
    ("MM SECTION 1/2 TYP ROOF CONNECTORS AND VENTING", "ROOF CONNECTORS AND VENTING\nTie each truss or rafter to the top plate: ____\nBlock between members, with vent openings where shown.\nBaffle at each vented bay.\nEave vent area: ____\nRidge or upper vent area: ____"),
    ("MM SECTION 1/2 TYP STAIRS", "TYPICAL STAIR\nRiser: ____   Tread: ____   Nosing: ____\nStringers: ____\nTread and riser material: ____\nHandrail and returns: ____\nGuard: ____\nFinish at enclosed space below: ____"),
    ("MM SECTION 1/4 TYP ROOF", "TYPICAL ROOF\nRoofing on underlayment and sheathing. Framing and insulation per plan."),
    ("MM SECTION 1/4 TYP ROOF CONNECTORS AND VENTING", "ROOF TIES AND VENTS\nTie each member to the plate. Keep a clear air path from eave to ridge."),
    ("MM SECTION 1/4 TYP STAIRS", "TYPICAL STAIR\nRise ____, run ____. Handrail and guard per plan."),
    ("MM SECTION TYP DECK", "TYPICAL DECK\nDecking: ____\nJoists: ____\nBeam: ____\nPosts and footings: ____\nLedger fasteners: ____\nFlash the ledger and slope the surface away from the house."),
    ("MM SECTION TYP EXT WALL 1/2 SCALE", "TYPICAL EXTERIOR WALL\nSiding: ____\nDrainage gap: ____\nWeather barrier: ____\nSheathing: ____\nStuds: ____\nCavity insulation: ____\nVapor retarder: ____\nInterior board: ____"),
    ("MM SECTION TYP EXTERIOR WALL 1/4 SCALE", "TYPICAL EXTERIOR WALL\nSiding, weather barrier, sheathing, insulated studs and interior board. See wall schedule."),
    ("MM SECTION TYP FLOOR STRUCTURE", "TYPICAL FLOOR STRUCTURE\nJoists: ____\nSpacing: ____\nRim: ____\nBeams: ____\nBlock over supports and below braced walls."),
    ("MM SECTION TYP FLOOR SYS", "TYPICAL FLOOR SYSTEM\nFinish floor: ____\nSubfloor, glued and fastened: ____\nFraming: ____\nInsulation or sound batt: ____\nCeiling below: ____"),
    ("MM SECTION TYP FOUNDATION", "TYPICAL FOUNDATION\nSill plate and seal: ____\nAnchor bolts: ____\nStem wall: ____\nFooting: ____\nReinforcing: ____\nDampproofing: ____\nDrain: ____\nBear on undisturbed or approved soil."),
    // Plan review reminders
    ("MM TEXT CODE ATTIC ACCESS", "ATTIC ACCESS\nOpening size: ____   Headroom above: ____\nWeatherstrip and insulate the hatch. Verify size with the local code."),
    ("MM TEXT CODE CLG HEIGHTS", "CEILING HEIGHTS\nHabitable rooms: ____\nBaths and laundry: ____\nBelow beams and ducts: ____\nVerify minimum heights with the local code."),
    ("MM TEXT CODE CRAWL SPACE ACCESS", "CRAWL SPACE ACCESS\nOpening size: ____\nLocation: ____\nProvide a path to equipment. Verify size with the local code."),
    ("MM TEXT CODE EGRESS WINDOW CODE", "ESCAPE WINDOW CHECK\nClear opening area: ____\nClear width: ____   Clear height: ____\nSill height: ____\nCompare with the local code and the window maker's clear opening data."),
    ("MM TEXT CODE FIRE DOOR", "DOOR BETWEEN GARAGE AND HOUSE\nDoor type or rating: ____\nSelf-closing: ____\nVerify requirements with the local code."),
    ("MM TEXT CODE LANDINGS", "DOOR AND STAIR LANDINGS\nWidth: ____   Depth: ____\nStep down at door: ____   Slope: ____\nVerify limits with the local code."),
    ("MM TEXT CODE MIN ROOM SIZE", "ROOM SIZE CHECK\nRoom: ____\nFloor area: ____   Least dimension: ____\nVerify minimum sizes with the local code."),
    ("MM TEXT CODE SMOKE DETECTION 01", "SMOKE AND CARBON MONOXIDE ALARMS\nShow alarms in and near sleeping areas and on each floor.\nPower and backup: ____   Interconnection: ____\nVerify locations with the local code."),
    ("MM TEXT CODE TYPE-X GWB", "TYPE X GYPSUM BOARD\nThickness: ____   Layers: ____\nLocation: ____\nTreat joints and penetrations as the selected assembly requires."),
    ("MM TEXT CODE UNDER STAIR GWB", "ENCLOSED SPACE BELOW STAIR\nCover walls, underside of stair and soffits with gypsum board.\nThickness: ____"),
    ("MM TEXT CODE WATER HEATER BRACED", "WATER HEATER BRACING\nBrace the upper and lower parts of the tank to framing.\nStrap type: ____   Fasteners: ____\nKeep straps clear of the controls."),
    // General notes
    ("MM TEXT NOTE EROSION CONTROL", "EROSION CONTROL\n1. Install perimeter controls before clearing.\n2. Protect drains and the site entrance.\n3. Cover stockpiles and exposed slopes.\n4. Inspect after rain and repair as needed.\n5. Remove controls after the soil is stable."),
    ("MM TEXT NOTE EXTERIOR FINISHES", "EXTERIOR FINISHES\nSiding: ____   Trim: ____   Color: ____\nFlash all openings and horizontal joints. Keep finishes above grade and roof surfaces."),
    ("MM TEXT NOTE LUMBER SPECIES", "LUMBER SPECIES AND GRADE\nStuds: ____\nPlates: ____\nJoists and rafters: ____\nBeams and headers: ____\nPosts: ____\nUse treated lumber where exposed or against concrete."),
    ("MM TEXT NOTE TRUSS NOTES", "TRUSS NOTES\n1. Provide sealed truss drawings and a layout plan.\n2. Follow the bracing shown on those drawings.\n3. Do not cut or alter a truss without written design.\n4. Show equipment, storage and overbuild loads to the designer."),
    ("PG 1 GEN NOTES 01", "GENERAL NOTES, SHEET 1\n1. Verify all dimensions and conditions on site.\n2. Written dimensions govern over scaled ones.\n3. Report conflicts before starting the work.\n4. Coordinate openings, blocking and utilities between trades.\n5. Wind design data by the project engineer: ____"),
    ("WSEC 6 CREDITS ELEC AIR / GAS WATER", "ENERGY CREDIT WORKSHEET\nSpace heating: electric air system\nWater heating: gas\nTarget credits: 6.0\nEnvelope option: ____ credits: ____\nAir leakage option: ____ credits: ____\nHeating option: ____ credits: ____\nWater heating option: ____ credits: ____\nTotal: ____\nVerify options and credits with the adopted energy code."),
    ("WSEC ELECTRIC HEAT PUMP / GAS WATER OPTION: 6.0 CREDITS", "HEAT PUMP CREDIT WORKSHEET\nSpace heating: electric heat pump\nWater heating: gas\nTarget credits: 6.0\nHeat pump rating: ____\nWater heater rating: ____\nSelected options: ____\nCredits claimed: ____\nVerify options and credits with the adopted energy code."),
    // Braced wall annotations
    ("BWP NOTE-STRONG WALL", "Prefabricated braced panel. Model: ____ Anchors and top connection per manufacturer."),
    ("BWP NOTE-TRUSS CONNECTION", "Connect trusses to the braced wall below with blocking or framing anchors: ____"),
    ("BWP NOTE-Typical End Condition", "Braced wall end condition. End studs, corner return and hold-down: ____"),
    ("FRAMING NOTE", "Framing note: ____ See framing plan."),
    ("Anchor Bolt Requirements-BWP", "Braced panel anchor bolts. Size: ____ Spacing: ____ Plate washer: ____"),
    ("Cripple Wall Requirement-BWP", "Cripple wall below braced panel. Height: ____ Sheathing and nailing: ____"),
    ("Edge Nailing-BWP", "Panel edge nailing. Nail: ____ Spacing: ____ Block unsupported edges."),
    ("Foundation Sill Plate-BWP", "Treated sill plate below braced panel. Size: ____ Anchor through plate."),
    ("Hardware Fasteners and Clips-BWP", "Framing clips at braced panel. Clip: ____ Fasteners: ____ Spacing: ____"),
    ("Hardware Requirement-BWP", "Braced panel hold-down. Model: ____ Post: ____ Anchor: ____"),
    ("Intermediate Connections-BWP", "Nailing at intermediate studs. Nail: ____ Spacing: ____"),
    ("Laminated Studs at Abutted Panels-BWP", "Join doubled studs where panels meet. Fastener: ____ Spacing: ____"),
    ("Nail Per Schedu-BWP", "Nail braced panel per schedule. Schedule mark: ____"),
    ("Threaded Rod-BWP", "Continuous threaded rod. Diameter: ____ Bearing plate and coupler: ____"),
    // Standards block
    ("Cal Green Standards", "CALGREEN PROJECT CHECKLIST\nWater use: ____\nConstruction waste: ____\nMoisture control: ____\nLow emitting materials: ____\nVerify the adopted edition and required forms with the building department."),
    ("Standards - Cal-Green", "GREEN BUILDING NOTES\n1. Record diverted construction waste.\n2. Protect ducts and absorbent materials from dust and moisture.\n3. Keep product data for paints, sealants, flooring and composite wood.\n4. Give the owner an operation and maintenance manual."),
    ("Standards - Conrete", "CONCRETE\n1. Strength and exposure class: ____\n2. Reinforcing grade and cover: ____\n3. Remove loose soil and standing water before the pour.\n4. Secure anchors and reinforcing before placing concrete.\n5. Cure and protect from heat, frost and rapid drying."),
    ("Standards - Demolition", "DEMOLITION\n1. Identify hazardous materials before work starts.\n2. Shut off and cap affected utilities.\n3. Shore structure before removing support.\n4. Protect finishes and trees that remain.\n5. Patch disturbed surfaces to match."),
    ("Standards - Disclaimer", "DRAWING USE\nThese drawings describe design intent for this project only. The builder shall verify site conditions, dimensions and local requirements. Engineering and approvals are provided by others where required."),
    ("Standards - Excavation and Backfill", "EXCAVATION AND BACKFILL\n1. Locate utilities before digging.\n2. Bear footings on undisturbed or approved soil.\n3. Slope or shore excavations for safety.\n4. Place backfill in compacted lifts.\n5. Brace walls before backfilling."),
    ("Standards - Framing", "FRAMING\n1. Lumber species and grade: ____\n2. Align bearing points through each floor to the foundation.\n3. Provide solid blocking at supports, rails and fixtures.\n4. Use compatible fasteners in treated lumber."),
    ("Standards - Framing Continued", "FRAMING, CONTINUED\n5. Keep holes and notches within the member maker's limits.\n6. Lap or tie top plates at joints and corners.\n7. Brace walls until floors and roof are complete.\n8. Install engineered members as their drawings direct."),
    ("Standards - General", "GENERAL\n1. Verify dimensions and conditions on site.\n2. Written dimensions govern over scaled ones.\n3. Ask for direction if drawings conflict.\n4. Keep the approved drawings on site."),
    ("Standards - General Notes and Specification", "GENERAL NOTES AND SPECIFICATIONS\nProject: ____\nScope: ____\nAllowances: ____\nOwner supplied items: ____\nSubstitutions: submit product data for review before ordering.\nCloseout: provide warranties, manuals and finish schedules."),
    ("Standards - General Plumbing and HVAC", "PLUMBING AND HVAC COORDINATION\n1. Coordinate pipes and ducts with framing before rough-in.\n2. Seal penetrations at floors, ceilings and exterior walls.\n3. Provide access to valves, cleanouts, filters and equipment.\n4. Show condensate and relief drain ends."),
    ("Standards - Glazing", "GLAZING\n1. Show safety glass at hazardous locations.\n2. U-factor: ____   SHGC: ____\n3. Confirm rough openings and clear openings with the window maker.\n4. Leave labels in place until inspection."),
    ("Standards - Kitchen Cabinet", "KITCHEN CABINETS\n1. Field measure after wall board and before ordering.\n2. Confirm appliance sizes and door swings.\n3. Block walls for upper cabinets and panels.\n4. Finish: ____   Hardware: ____   Countertop: ____"),
    ("Standards - Mechanical", "MECHANICAL\n1. Size equipment from a load calculation.\n2. Seal and insulate ducts outside conditioned space.\n3. Exhaust baths, kitchen and dryer to the exterior.\n4. Balance the system and record air flows."),
    ("Standards - Miscellaneous", "MISCELLANEOUS\nHouse numbers: ____\nMailbox: ____\nGutters and downspouts: ____\nAttic and crawl access: ____\nBlocking for owner items: ____"),
    ("Standards - Plumbing", "PLUMBING\n1. Fixtures: see schedule.\n2. Provide shutoffs at each fixture and a labeled main valve.\n3. Protect pipes from freezing and fasteners.\n4. Test supply and waste lines before covering them.\n5. Water heater type and size: ____"),
    ("Standards - Railing", "RAILINGS\n1. Guard height: ____   Handrail height: ____\n2. Largest opening: ____\n3. Anchor posts to solid framing.\n4. Return handrail ends to the wall or a post.\nVerify limits with the local code."),
    ("Standards - Site and Grading", "SITE AND GRADING\n1. Confirm property lines, setbacks and easements.\n2. Slope finish grade away from the building.\n3. Direct roof water to: ____\n4. Protect trees and adjacent property.\n5. Restore disturbed areas."),
    ("Standards - Wall Panel", "WALL PANELS\n1. Panel type and thickness: ____\n2. Edge nailing: ____   Field nailing: ____\n3. Leave the panel maker's gap at joints.\n4. Block edges where scheduled.\n5. Drive nails flush with the panel face."),
    ("Standards - Window and Door", "WINDOWS AND DOORS\n1. Sizes and marks: see schedules.\n2. Confirm rough openings with the supplier.\n3. Flash sills, sides and heads so each layer laps to drain.\n4. Set units plumb and air seal the gap.\n5. Confirm swing and hardware before ordering."),
    // Detail annotations
    ("Barrier - Roof", "Roof underlayment, lap to drain: ____"),
    ("Barrier - Slab1", "Vapor retarder below slab, lap and tape: ____"),
    ("Barrier - Wall", "Weather resistive barrier, lap to drain: ____"),
    ("Deck - Column Cap 1", "Deck post cap at beam: ____"),
    ("Deck - Footing 1", "Deck footing, size and depth: ____"),
    ("Deck - Post 1", "Treated deck post, size: ____"),
    ("Deck - Post Base 1", "Standoff deck post base: ____"),
    ("Finishes - Exterior", "Exterior wall finish: ____"),
    ("Finishes - Roof", "Finish roofing: ____"),
    ("Finishes Interior", "Interior wall finish: ____"),
    ("Foundation - Rebar 1", "Foundation reinforcing, size and spacing: ____"),
    ("Foundations - Footing Height", "Footing thickness: ____"),
    ("Foundations - Footing Post", "Isolated post footing, size: ____"),
    ("Foundations - Footing To Grade", "Bottom of footing to finish grade: ____"),
    ("Foundations - Footing Width", "Footing width: ____"),
    ("Foundations - Framing To Grade", "Clearance from framing to finish grade: ____"),
    ("Foundations - Slab Gravel1", "Compacted gravel below slab, depth: ____"),
    ("Foundations - Slab Reinforcement", "Slab reinforcement and support: ____"),
    ("Foundations - Slab_1", "Concrete slab thickness and strength: ____"),
    ("Foundations - Stem Wall Width", "Stem wall width: ____"),
    ("Framing - Beam 1", "Main beam, size and grade: ____"),
    ("Framing - Beam 2", "Secondary beam, size and grade: ____"),
    ("Framing - Beam 3", "Built-up beam, plies and fasteners: ____"),
    ("Framing - Beam 4", "Engineered beam, size and maker: ____"),
    ("Framing - Ceiling Joists 1", "Ceiling joists, size and spacing: ____"),
    ("Framing - Ceiling Joists 2", "Ceiling joists with ties to rafters: ____"),
    ("Framing - Floor 1", "Floor joists, size and spacing: ____"),
    ("Framing - General Framing Member", "Framing member, size and grade: ____"),
    ("Framing - Girder 1", "Floor girder, size and support: ____"),
    ("Framing - Header 1", "Opening header, size and trimmers: ____"),
    ("Framing - ICF", "Insulated concrete form wall, core and reinforcing: ____"),
    ("Framing - Rafter", "Rafters, size and spacing: ____"),
    ("Framing - Roof", "Roof framing, type and spacing: ____"),
    ("Framing - Roof At Wall 1", "Roof framing tie at bearing wall: ____"),
    ("Framing - Wall 1", "Exterior wall studs, size and spacing: ____"),
    ("Framing - Wall 2", "Interior wall studs, size and spacing: ____"),
    ("Framing - Wall Bottom Plate", "Wall bottom plate, size and fasteners: ____"),
    ("Framing - Wall Sill Plate", "Treated sill plate on sill seal: ____"),
    ("Hardware - Anchor Bolt 1", "Anchor bolt, diameter, embedment and spacing: ____"),
    ("Hardware - Column Cap", "Column cap, model and fasteners: ____"),
    ("Hardware - Plate Connection", "Framing anchor at top plate: ____"),
    ("Hardware - Plate Connection 1", "Strap across plate joint: ____"),
    ("Hardware - Post Base", "Post base, model and anchor: ____"),
    ("Insulation -Wall Floor 2", "Upper floor wall insulation, R-value: ____"),
    ("Insulation - Continuous", "Continuous exterior insulation, R-value: ____"),
    ("Insulation - Floor 2", "Upper floor cavity insulation, R-value: ____"),
    ("Insulation - Roof", "Roof or attic insulation, R-value: ____"),
    ("Insulation - Wall Floor 1", "Main floor wall insulation, R-value: ____"),
    ("Insulation Floor 1", "Main floor cavity insulation, R-value: ____"),
    ("Nails 1", "Sheathing edge nails, type and spacing: ____"),
    ("Nails 2", "Sheathing field nails, type and spacing: ____"),
    ("Nails 3", "Sill or bottom plate nails, type and spacing: ____"),
    ("Nails 4", "Top plate lap nails, type and quantity: ____"),
    ("Nails 5", "Joist or rafter toenails, type and quantity: ____"),
    ("Sheathing - Floor 1", "Subfloor, thickness and span rating: ____"),
    ("Sheathing - Roof", "Roof sheathing, thickness and span rating: ____"),
    ("Sheathing - Wall", "Wall sheathing, thickness and type: ____"),
    ("Surfaces - Exterior Floor 1", "Main level exterior walking surface: ____"),
    ("Surfaces - Exterior Floor 2", "Upper level exterior walking surface: ____"),
    ("Surfaces - Interior", "Interior floor finish: ____"),
    ("Vent At Eave", "Eave vent, net free area: ____"),
];

/// A value that differs by floor, kept in the floor text of its macro.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Measure {
    ElevationFractions,
    ElevationWhole,
    PlateHeight,
    NumberFormats,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum RoomLabel {
    Name,
    Numbered,
    Data,
}

#[derive(Clone, Debug, PartialEq)]
enum Job {
    /// Wording that belongs to one note.
    Note {
        text: String,
        leader: bool,
    },
    /// Wording shared by every note that names the macro.
    Field {
        text: String,
        leader: bool,
    },
    Measured(Measure),
    FloorMarker(Measure),
    Breaker {
        amps: &'static str,
        poles: &'static str,
    },
    Survey {
        style: &'static CStr,
        text: &'static CStr,
        lower: &'static CStr,
    },
    Rose,
    WallCallout,
    LabelCallout {
        arrow: bool,
    },
    Room(RoomLabel),
    ObjectInfo,
    PlanInfo,
    /// Open the native macro list, which shows each current value.
    MacroList,
    /// Start the native text tool that draws its own leader.
    LeaderTool,
    ClearUnused,
    RestoreMissing,
}

fn c_text(value: impl Into<Vec<u8>>) -> CString {
    CString::new(value).unwrap_or_default()
}

fn search_words(folder: &str) -> Option<&'static str> {
    const LISTS: [(&str, &str); 4] = [
        ("Fireplace", "FIREPLACE SEARCH WORDS\nfireplace, insert, firebox, stove\nsurround, hearth, mantel, chimney\nstone, brick, tile, linear, corner"),
        ("Kitchen", "KITCHEN SEARCH WORDS\nbase, wall, tall, corner, island\nsink, range, hood, refrigerator, dishwasher\ndrawer, pull-out, shaker, slab, panel"),
        ("Models/Decor", "ACCESSORY STRUCTURE SEARCH WORDS\nshed, pergola, gazebo, pavilion\ngreenhouse, playhouse, coop, arbor\nwood, metal, open, enclosed"),
        ("Shelf", "SHELF SEARCH WORDS\nshelf, floating, bracket, corner\nbookcase, cubby, ledge, rod\nwood, glass, metal, painted"),
    ];
    LISTS
        .iter()
        .find(|(start, _)| folder.starts_with(start))
        .map(|list| list.1)
}

fn wording(row: Row) -> Option<String> {
    if let Some(version) = row.name.strip_prefix("Version ") {
        return Some(format!(
            "LIBRARY SET: {}\nCatalog label: {version}\nPrinted: %date%",
            row.path()
        ));
    }
    if row.name == "Search Attributes" {
        return search_words(row.folder).map(str::to_owned);
    }
    if row.name == "MM TEXT NOTE VENTILATION" {
        // The inventory has two notes with this name in the same folder.
        return Some(
            if row.uuid.starts_with("062e977a") {
                "ATTIC VENTILATION\nVented area: ____   Vent ratio: ____\nLower vents: ____   Upper vents: ____\nKeep insulation clear of the air path."
            } else {
                "ROOM VENTILATION\nBath fan air flow: ____\nKitchen hood air flow: ____\nWhole house fan and control: ____\nRun exhaust ducts to the exterior."
            }
            .to_owned(),
        );
    }
    WORDS
        .iter()
        .find(|(name, _)| *name == row.name)
        .map(|(_, text)| (*text).to_owned())
}

fn job(row: Row) -> Option<Job> {
    let special = match (row.kind, row.name) {
        ("Macro", "Clear All Globals") => Some(Job::ClearUnused),
        ("Macro", "260909-All Macros Fix Errors") => Some(Job::RestoreMissing),
        ("Macro", "Example Inline Number Formatter") => Some(Job::Measured(Measure::NumberFormats)),
        ("Macro", "Plate Height Dimension") => Some(Job::Measured(Measure::PlateHeight)),
        ("Macro", "Rabs Anno Tool") => Some(Job::LeaderTool),
        ("Text", "213-Object Info Macro") => Some(Job::ObjectInfo),
        ("Text", "214-Rabs Macro Search") => Some(Job::MacroList),
        ("Text", "Information Tool") => Some(Job::PlanInfo),
        ("Text", "Rabs Rich Text Room Label") => Some(Job::Room(RoomLabel::Name)),
        ("Text", "Rabs Rich Text Room Label With Number") => Some(Job::Room(RoomLabel::Numbered)),
        ("Text", "MM PLAN TEXT ROOM LABEL") => Some(Job::Room(RoomLabel::Data)),
        ("Callout", "Callout Rose") => Some(Job::Rose),
        ("Callout", "Callout To Populate Detail From Arrow To Wall") => Some(Job::WallCallout),
        ("Callout", "Rabs Label Callout") => Some(Job::LabelCallout { arrow: false }),
        ("Callout", "Rabs Label Callout With Arrow") => Some(Job::LabelCallout { arrow: true }),
        ("Marker", "Rabs Finish Floor Marker-Fractions") => {
            Some(Job::FloorMarker(Measure::ElevationFractions))
        }
        ("Marker", "Rabs Finish Floor Marker-Whole Numbers") => {
            Some(Job::FloorMarker(Measure::ElevationWhole))
        }
        ("Marker", "GPS Marker") => Some(Job::Survey {
            style: c"point",
            text: c"GPS",
            lower: c"N ____  E ____",
        }),
        ("CAD Annotation", "GPS Known Datum") => Some(Job::Survey {
            style: c"target",
            text: c"KNOWN DATUM",
            lower: c"N ____  E ____  EL ____",
        }),
        _ => None,
    };
    if special.is_some() {
        return special;
    }
    match row.kind {
        "CAD Annotation" => {
            if let Some((amps, poles)) = row.name.split_once(" Amp ") {
                let poles = match poles {
                    "Single" => "1P",
                    "Double" => "2P",
                    _ => return None,
                };
                return Some(Job::Breaker { amps, poles });
            }
            wording(row).map(|text| Job::Note { text, leader: true })
        }
        "Text" => wording(row).map(|text| Job::Note {
            text,
            leader: false,
        }),
        "Macro" => wording(row).map(|text| Job::Field {
            text,
            leader: row.folder == DETAIL_FOLDER,
        }),
        _ => None,
    }
}

/// A readable name that stays unique when library entries share a label.
fn macro_name(row: Row) -> CString {
    macro_key(row, &row.label())
}

// Older plans can still refer to a field by its original library spelling.
fn macro_names(row: Row) -> impl Iterator<Item = CString> {
    let current = macro_name(row);
    let old = macro_key(row, row.name);
    let legacy = (current != old).then_some(old);
    std::iter::once(current).chain(legacy)
}

fn macro_key(row: Row, label: &str) -> CString {
    let mut slug = String::new();
    for c in label.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('_') {
            slug.push('_');
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let slug = slug.trim_end_matches('_');
    let serial: String = row.uuid.chars().take(8).collect();
    c_text(format!("{PREFIX}{slug}_{serial}"))
}

fn reference(name: &CStr) -> CString {
    c_text(macro_reference(name.to_bytes()))
}

impl Measure {
    fn text(self, plan: PlanRef<'_>, level: PlanRef<'_>) -> String {
        let unit = plan_units(plan);
        let metric = unit >= MM;
        let elevation = level.num(c"elevation");
        let height = level.num(c"height");
        let sign = if elevation > 0. { "+" } else { "" };
        match self {
            Self::ElevationFractions if metric => {
                format!("{sign}{}", plan_length_text(plan, elevation))
            }
            Self::ElevationFractions => {
                format!("{sign}{}", measurement_text(elevation, unit, 16, 0))
            }
            Self::ElevationWhole if metric => {
                format!("{sign}{}", measurement_text(elevation, MM, 1, 0))
            }
            Self::ElevationWhole => format!("{sign}{}", measurement_text(elevation, unit, 1, 0)),
            Self::PlateHeight => plan_length_text(plan, height).into_owned(),
            Self::NumberFormats => format!(
                "{height:.3} in = {:.3} ft = {} = {:.0} mm",
                height / 12.,
                measurement_text(height, FEET, 8, 0),
                height * 25.4
            ),
        }
    }

    fn row(self, plan: PlanRef<'_>, name: &CStr) -> json::Owned {
        let mut entry = json::Owned::empty_object();
        let mut out = entry.edit();
        out.set_text(c"name", name);
        out.set_text(c"value", c"Not set on this floor");
        let mut floors = json::Owned::empty_object();
        for level in plan.field(c"levels").children() {
            if !level.id().is_empty() {
                floors
                    .edit()
                    .set_text(level.id(), &c_text(self.text(plan, level)));
            }
        }
        if floors.view().count() != 0 {
            out.replace(FLOOR_TEXT, floors);
        }
        entry
    }
}

/// The macro an entry registers, and whether its value is calculated.
fn macro_row(plan: PlanRef<'_>, row: Row, name: &CStr) -> Option<(json::Owned, bool)> {
    match job(row)? {
        Job::Field { text, .. } => {
            let mut entry = json::Owned::empty_object();
            entry.edit().set_text(c"name", name);
            entry.edit().set_text(c"value", &c_text(text));
            Some((entry, false))
        }
        Job::Measured(measure) | Job::FloorMarker(measure) => {
            Some((measure.row(plan, name), true))
        }
        _ => None,
    }
}

/// Facts about the selection, copied before a view or tool can change it.
#[derive(Default)]
struct Subject {
    name: String,
    details: String,
    room: bool,
    wall: Option<CString>,
}

fn wall_name(plan: PlanRef<'_>, wall: PlanRef<'_>) -> String {
    let kind = wall.text(c"typeId");
    if !kind.is_empty() {
        let name = plan.field(c"wallTypes").find_id(kind).text(c"name");
        if !name.is_empty() {
            return name.to_string_lossy().into_owned();
        }
    }
    "Wall".to_owned()
}

impl Subject {
    fn read<'a>(
        lib: PlanRef<'a>,
        plan: PlanRef<'a>,
        rooms: PlanRef<'_>,
        item: PlanRef<'a>,
    ) -> Option<Self> {
        if item.is_null() {
            return None;
        }
        let transient = rooms
            .field(c"roomTags")
            .child_index(item.as_ptr().cast_mut())
            .is_some();
        let group = if transient {
            c"roomTags"
        } else {
            entity_location(plan, item)?.0
        };
        if matches!(group.to_bytes(), b"annotations" | b"dimensions") {
            return None;
        }
        let kind = type_for_group(group).to_string_lossy().into_owned();
        let room = group == c"roomTags";
        let is_wall = group == c"walls";
        let name = if room {
            RoomProfiles::new(lib, lib, plan)
                .room_name(item)
                .to_string_lossy()
                .into_owned()
        } else if is_wall {
            wall_name(plan, item)
        } else {
            let catalog = if group == c"objects" {
                catalog_definition(lib, item).text(c"name")
            } else {
                c""
            };
            [item.text(c"label"), item.text(c"name"), catalog]
                .into_iter()
                .find(|s| !s.is_empty())
                .map_or_else(|| kind.clone(), |s| s.to_string_lossy().into_owned())
        };
        let mut details = format!("OBJECT INFORMATION\nType: {kind}\nName: {name}");
        let mut line = |label: &str, inches: f64| {
            details.push_str(&format!("\n{label}: {}", plan_length_text(plan, inches)));
        };
        if is_wall {
            line("Length", dist(item.point(c"a"), item.point(c"b")));
        }
        for (label, key) in [
            ("Width", c"width"),
            ("Depth", c"depth"),
            ("Height", c"height"),
        ] {
            if item.num(key) > 0. {
                line(label, item.num(key));
            }
        }
        Some(Self {
            name,
            details,
            room,
            wall: (is_wall && !item.id().is_empty()).then(|| item.id().to_owned()),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum AddError {
    /// The plan has other data where notes or macros belong.
    Unsuitable,
    TooManyMacros,
    NoSelection,
    NoWall,
}

impl AddError {
    fn message(self) -> &'static [u16] {
        match self {
            Self::Unsuitable => {
                wide_str!("This plan cannot store the library note. Nothing was added.")
            }
            Self::TooManyMacros => {
                wide_str!("The plan has too many text macros. Delete unused macros first.")
            }
            Self::NoSelection => {
                wide_str!(
                    "Select a wall, room or other plan object first, then choose this note again."
                )
            }
            Self::NoWall => wide_str!("Draw a wall on this floor before adding this callout."),
        }
    }
}

/// Where new notes go and the text settings they start with.
struct Placement<'a> {
    lib: PlanRef<'a>,
    plan: PlanRef<'a>,
    level: i32,
    at: V,
}

struct Notes {
    notes: Vec<json::Owned>,
    /// A macro to register, and whether to refresh a stored value.
    field: Option<(json::Owned, bool)>,
}

impl Placement<'_> {
    fn size(&self) -> f64 {
        let fallback = self
            .plan
            .settings()
            .field(c"textDefaults")
            .number(c"size", 6.);
        text_style(self.lib, self.plan, PlanRef::empty()).number(c"size", fallback)
    }

    fn note(&self, kind: &CStr, at: V, size: f64) -> json::Owned {
        let mut body = json::Owned::empty_object();
        let mut note = body.edit();
        note.set_text(c"id", &entity_name(b'a'));
        note.set_text(c"levelId", self.plan.field(c"levels").at(self.level).id());
        note.set_text(c"kind", kind);
        note.set_point(c"at", at);
        note.set_number(c"size", size);
        body
    }

    /// `shown` decides the wrapping, as `source` can be a short reference.
    fn text(&self, source: &CStr, shown: &str, leader: bool) -> json::Owned {
        let size = self.size();
        let at = if leader {
            add(self.at, v(4. * size, -6. * size))
        } else {
            self.at
        };
        let mut body = self.note(c"text", at, size);
        let mut note = body.edit();
        note.set_text(c"text", source);
        note.set_text(c"align", c"left");
        let style = text_style(self.lib, self.plan, PlanRef::empty()).id();
        if !style.is_empty() {
            note.set_text(c"style", style);
        }
        if shown.lines().any(|line| line.chars().count() > COLUMNS) {
            note.set_flag(c"rich", true);
            note.set_number(c"width", COLUMNS as f64 * 0.6 * size);
        }
        if leader {
            let mut leaders = note.require_array(c"leaders");
            let mut row = leaders.append_object();
            row.set_text(c"head", c"arrow");
            row.require_array(c"pts").append_owned(owned_point(self.at));
        }
        body
    }

    /// A tip inside the symbol draws no leader.
    fn callout(&self, at: V, tip: V, shape: &CStr, text: &CStr, lower: &CStr) -> json::Owned {
        let mut body = self.note(c"callout", at, self.size());
        let mut note = body.edit();
        note.set_point(c"tip", tip);
        note.set_text(c"shape", shape);
        note.set_text(c"arrow", c"arrow");
        note.set_text(c"text", text);
        note.set_text(c"lower", lower);
        body
    }

    fn marker(&self, style: &CStr, text: &CStr, lower: &CStr) -> json::Owned {
        let mut body = self.note(c"marker", self.at, 2. * self.size());
        let mut note = body.edit();
        note.set_text(c"style", style);
        note.set_text(c"text", text);
        note.set_text(c"lower", lower);
        body
    }

    fn here(&self, item: PlanRef<'_>) -> bool {
        item.is(c"levelId", self.plan.field(c"levels").at(self.level).id())
    }

    /// The selected wall, or the closest one on this floor.
    fn wall(&self, subject: Option<&Subject>) -> Option<PlanRef<'_>> {
        let walls = self.plan.field(c"walls");
        if let Some(id) = subject.and_then(|s| s.wall.as_ref()) {
            let wall = walls.find_id(id);
            if !wall.is_null() {
                return Some(wall);
            }
        }
        let gap = |wall: PlanRef<'_>| {
            dist(
                self.at,
                closest(self.at, wall.point(c"a"), wall.point(c"b")),
            )
        };
        walls
            .children()
            .filter(|&wall| self.here(wall))
            .min_by(|&a, &b| gap(a).total_cmp(&gap(b)))
    }

    /// The first number from 101 (201 upstairs) that no note shows.
    fn room_number(&self) -> i32 {
        let used: HashSet<i32> = self
            .plan
            .field(c"annotations")
            .children()
            .flat_map(|note| {
                note.text(c"text")
                    .to_string_lossy()
                    .lines()
                    .filter_map(|line| line.trim().parse().ok())
                    .collect::<Vec<i32>>()
            })
            .collect();
        let mut number = (self.level.max(0) + 1) * 100 + 1;
        while used.contains(&number) {
            number += 1;
        }
        number
    }

    fn room(&self, label: RoomLabel, subject: Option<&Subject>) -> json::Owned {
        let name = subject
            .filter(|s| s.room)
            .map_or("ROOM NAME", |s| s.name.as_str());
        let words = match label {
            RoomLabel::Name => name.to_owned(),
            RoomLabel::Numbered => format!("{name}\n{}", self.room_number()),
            RoomLabel::Data => format!("{name}\nFloor: ____\nCeiling: ____"),
        };
        let mut body = self.text(&c_text(words.as_str()), &words, false);
        body.edit().set_text(c"align", c"center");
        if label == RoomLabel::Name || label == RoomLabel::Numbered {
            body.edit().set_flag(c"rich", true);
            body.edit().set_number(c"width", 24. * 0.6 * self.size());
            body.edit().set_flag(c"bold", true);
        }
        body
    }

    fn plan_info(&self) -> json::Owned {
        let count = |group: &CStr| {
            self.plan
                .field(group)
                .children()
                .filter(|&item| self.here(item))
                .count()
        };
        let words = format!(
            "PLAN INFORMATION\nFile: %file%\nFloor: %floor_name%\nPrinted: %date%\nWalls: {}\nObjects: {}\nStairs: {}",
            count(c"walls"),
            count(c"objects"),
            count(c"stairs"),
        );
        self.text(&c_text(words.as_str()), &words, false)
    }

    /// Build detached notes. `None` means the entry places nothing.
    fn build(&self, row: Row, subject: Option<&Subject>) -> Option<Result<Notes, AddError>> {
        let macros = self.plan.settings().field(c"textMacros");
        let name = macro_names(row)
            .find(|key| macros.children().any(|entry| entry.is(c"name", key)))
            .unwrap_or_else(|| macro_name(row));
        let mut field = None;
        let notes = match job(row)? {
            Job::Note { text, leader } => {
                vec![self.text(&c_text(text.as_str()), &text, leader)]
            }
            Job::Field { text, leader } => {
                field = macro_row(self.plan, row, &name);
                vec![self.text(&reference(&name), &text, leader)]
            }
            Job::Measured(measure) => {
                field = macro_row(self.plan, row, &name);
                let label = if measure == Measure::PlateHeight {
                    "PLATE HEIGHT: "
                } else {
                    "WALL HEIGHT: "
                };
                let mut source = label.as_bytes().to_vec();
                source.extend_from_slice(reference(&name).as_bytes());
                vec![self.text(&c_text(source), label, false)]
            }
            Job::FloorMarker(_) => {
                field = macro_row(self.plan, row, &name);
                vec![self.marker(c"level", c"%floor_name% FINISH FLOOR", &reference(&name))]
            }
            Job::Survey { style, text, lower } => vec![self.marker(style, text, lower)],
            Job::Breaker { amps, poles } => vec![self.callout(
                self.at,
                self.at,
                c"box",
                &c_text(format!("{amps}A {poles}")),
                c"CKT ____",
            )],
            Job::Rose => {
                let reach = 2.4 * self.size();
                (0..4_i32)
                    .map(|i| {
                        // Up first, then clockwise. Y grows down the page.
                        let angle = f64::from(i - 1) * std::f64::consts::FRAC_PI_2;
                        let at = add(self.at, rotate(v(reach, 0.), angle));
                        let number = c_text((i + 1).to_string());
                        let mut body = self.callout(at, at, c"circle", &number, c"A-1");
                        body.edit().set_number(c"hat", angle);
                        body
                    })
                    .collect()
            }
            Job::WallCallout => {
                let Some(wall) = self.wall(subject) else {
                    return Some(Err(AddError::NoWall));
                };
                let (a, b) = (wall.point(c"a"), wall.point(c"b"));
                let tip = mul(add(a, b), 0.5);
                let out = perp(unit(sub(b, a)));
                let at = add(tip, mul(out, 8. * self.size()));
                let label = c_text(wall_name(self.plan, wall));
                vec![self.callout(at, tip, c"box", &label, c"DETAIL 1 / A-1")]
            }
            Job::LabelCallout { arrow } => {
                let label = c_text(subject.map_or("LABEL", |s| s.name.as_str()));
                let size = self.size();
                let at = if arrow {
                    add(self.at, v(8. * size, -6. * size))
                } else {
                    self.at
                };
                vec![self.callout(at, self.at, c"bubble", &label, c"")]
            }
            Job::Room(label) => vec![self.room(label, subject)],
            Job::ObjectInfo => {
                let Some(subject) = subject else {
                    return Some(Err(AddError::NoSelection));
                };
                vec![self.text(&c_text(subject.details.as_str()), &subject.details, false)]
            }
            Job::PlanInfo => vec![self.plan_info()],
            Job::MacroList | Job::LeaderTool | Job::ClearUnused | Job::RestoreMissing => {
                return None;
            }
        };
        Some(Ok(Notes { notes, field }))
    }
}

fn macros_editable(plan: PlanRef<'_>) -> bool {
    plan.settings().kind() == OBJECT
        && matches!(plan.settings().field(c"textMacros").kind(), NIL | ARRAY)
}

/// All checks come before the first edit. An existing macro keeps wording
/// the user may have changed. Only a calculated value is replaced.
/// Returns the first new annotation and how many follow.
fn install(mut drawing: PlanEdit<'_>, added: Notes) -> Result<(i32, i32), AddError> {
    let plan = drawing.view();
    if plan.kind() != OBJECT || !matches!(plan.field(c"annotations").kind(), NIL | ARRAY) {
        return Err(AddError::Unsuitable);
    }
    if let Some((entry, calculated)) = added.field {
        if !macros_editable(plan) {
            return Err(AddError::Unsuitable);
        }
        let macros = plan.settings().field(c"textMacros");
        let index = macros
            .children()
            .position(|m| m.is(c"name", entry.view().text(c"name")));
        if index.is_none() && macros.count() >= MAX_MACROS {
            return Err(AddError::TooManyMacros);
        }
        let mut settings = drawing.field(c"settings");
        let mut list = settings.require_array(c"textMacros");
        match index {
            Some(index) if calculated => {
                list.exchange(index as i32, entry);
            }
            Some(_) => {}
            None => {
                list.append_owned(entry);
            }
        }
    }
    let mut list = drawing.require_array(c"annotations");
    let first = list.view().count();
    for note in added.notes {
        list.append_owned(note);
    }
    Ok((first, list.view().count() - first))
}

/// Add the names of library macros that this text refers to.
fn library_references(text: &CStr, found: &mut HashSet<Vec<u8>>) {
    let start = b"%x18.";
    let mut rest = text.to_bytes();
    while let Some(i) = rest.windows(start.len()).position(|w| w == start) {
        let name = &rest[i + 1..];
        let Some(end) = name.iter().position(|&c| c == b'%') else {
            return;
        };
        if valid_macro_name(&name[..end]) {
            found.insert(name[..end].to_vec());
        }
        // The closing sign may also open the next reference.
        rest = &name[end..];
    }
}

/// Text anywhere in the plan counts, including details and layout sheets.
fn all_references(plan: PlanRef<'_>) -> HashSet<Vec<u8>> {
    let mut found = HashSet::new();
    for node in plan.subtree() {
        library_references(node.as_text(), &mut found);
    }
    found
}

/// Remove library macros that nothing uses. Other macros are kept.
fn clear_unused(mut drawing: PlanEdit<'_>) -> Result<i32, AddError> {
    if !macros_editable(drawing.view()) {
        return Err(AddError::Unsuitable);
    }
    let original = drawing.view().settings().field(c"textMacros").count();
    // The prefix alone does not identify a library field. Users may also
    // choose it for their own macros, even before installing any presets.
    let known: HashSet<CString> = rows()
        .filter(|row| matches!(row.kind, "Macro" | "Marker"))
        .filter(|&row| {
            matches!(
                job(row),
                Some(Job::Field { .. } | Job::Measured(_) | Job::FloorMarker(_))
            )
        })
        .flat_map(macro_names)
        .collect();
    let mut left = original;
    while left != 0 {
        // One macro may be used only by another that was just removed.
        let used = all_references(drawing.view());
        let mut settings = drawing.field(c"settings");
        let mut list = settings.require_array(c"textMacros");
        list.retain_rows(|m| {
            let name = m.text(c"name");
            !known.contains(name) || used.contains(name.to_bytes())
        });
        let now = list.view().count();
        if now == 0 {
            settings.unset(c"textMacros");
        }
        if now == left {
            break;
        }
        left = now;
    }
    Ok(original - left)
}

/// Register library macros that notes name but the plan does not define,
/// for example after copying a note from another plan.
fn restore_missing(mut drawing: PlanEdit<'_>) -> Result<i32, AddError> {
    let plan = drawing.view();
    if !macros_editable(plan) {
        return Err(AddError::Unsuitable);
    }
    let mut missing = all_references(plan);
    let macros = plan.settings().field(c"textMacros");
    for entry in macros.children() {
        missing.remove(entry.text(c"name").to_bytes());
    }
    if missing.is_empty() {
        return Ok(0);
    }
    let entries: Vec<_> = rows()
        .filter(|row| matches!(row.kind, "Macro" | "Marker"))
        .flat_map(|row| macro_names(row).map(move |key| (row, key)))
        .filter(|(_, key)| missing.contains(key.to_bytes()))
        .filter_map(|(row, key)| macro_row(plan, row, &key))
        .collect();
    let count = entries.len() as i32;
    if count == 0 {
        return Ok(0);
    }
    if macros.count() + count > MAX_MACROS {
        return Err(AddError::TooManyMacros);
    }
    let mut settings = drawing.field(c"settings");
    let mut list = settings.require_array(c"textMacros");
    for (entry, _) in entries {
        list.append_owned(entry);
    }
    Ok(count)
}

/// # Safety
/// Call on the editor thread with no borrow of the drawing.
unsafe fn tell(message: &str) {
    let mut units: Vec<u16> = message.encode_utf16().chain([0]).collect();
    // SAFETY: the message is terminated and lives until the dialog closes.
    unsafe { notice(units.as_mut_ptr()) };
}

/// # Safety
/// Call on the editor thread with no borrow of the drawing.
unsafe fn maintain(restore: bool) {
    // SAFETY: the editor thread owns the drawing and the edit ends here.
    let drawing = unsafe { PlanEdit::from_raw(plan()) };
    let result = if restore {
        restore_missing(drawing)
    } else {
        clear_unused(drawing)
    };
    match result {
        Ok(0) => {
            let message = if restore {
                "No library text macros are missing."
            } else {
                "No unused library text macros were found."
            };
            unsafe { tell(message) };
        }
        Ok(count) => {
            app().action.set(fixed_text(if restore {
                c"Restore library macros"
            } else {
                c"Clear unused library macros"
            }));
            let verb = if restore { "Restored" } else { "Removed" };
            unsafe {
                changed(true);
                tell(&format!("{verb} library text macros: {count}."));
            }
        }
        Err(error) => unsafe { notice(error.message().as_ptr().cast_mut()) },
    }
}

/// Place a library note, or run its command. Returns false for a row of
/// another kind. A true result can also mean that a message explained why
/// nothing was added.
///
/// # Safety
/// Run on the editor thread. No borrow of the drawing or selection may
/// span this call, which can switch views, open a dialog and edit the plan.
pub(crate) unsafe fn activate(row: Row) -> bool {
    let Some(job) = job(row) else {
        return false;
    };
    if !on_editor_thread() || visiting_specs() || plan().is_null() {
        return true;
    }
    match job {
        Job::MacroList => {
            unsafe { note_command(NOTE_MACROS) };
            return true;
        }
        Job::ClearUnused | Job::RestoreMissing => {
            unsafe { maintain(job == Job::RestoreMissing) };
            return true;
        }
        _ => {}
    }
    // SAFETY: the selection is live. Only owned facts leave this block.
    let subject = unsafe {
        Subject::read(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().room_refs.get()),
            PlanRef::from_raw(app().sel.get()),
        )
    };
    let drawing = plan();
    // SAFETY: nothing is borrowed while the desktop changes views.
    unsafe { show_view(PLAN_VIEW) };
    if app().view.get() != PLAN_VIEW || plan() != drawing {
        return true;
    }
    if job == Job::LeaderTool {
        unsafe { note_command(NOTE_LEADER) };
        return true;
    }
    // The new note can be dragged into place at once.
    if !unsafe { switch_tool(SELECT_TOOL) } || plan() != drawing {
        return true;
    }
    // SAFETY: detached notes are built from shared reads that end here.
    let (built, locked) = {
        let (lib, plan) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(drawing),
            )
        };
        let place = Placement {
            lib,
            plan,
            level: app().level.get(),
            at: app().center.get(),
        };
        let Some(built) = place.build(row, subject.as_ref()) else {
            return true;
        };
        let locked = built.as_ref().is_ok_and(|added| {
            added
                .notes
                .iter()
                .any(|note| group_locked(lib, plan, c"annotations", note.view()))
        });
        (built, locked)
    };
    if locked {
        unsafe { notice(wide_ptr!("Unlock the text layer before adding this note.")) };
        return true;
    }
    // SAFETY: the editor owns the drawing and no shared read is alive.
    let result = built.and_then(|added| install(unsafe { PlanEdit::from_raw(drawing) }, added));
    match result {
        Ok((first, count)) => {
            // SAFETY: the rows are live until the next edit. The borrow
            // ends before the commit refreshes the editor.
            unsafe {
                let mut root = PlanEdit::from_raw(drawing);
                let mut list = root.field(c"annotations");
                select_one(list.at(first).as_mut_ptr());
                for i in 1..count {
                    app().add_secondary(list.at(first + i).as_mut_ptr());
                }
            }
            app().action.set(fixed_text(c"Add library note"));
            unsafe { changed(true) };
        }
        Err(error) => unsafe { notice(error.message().as_ptr().cast_mut()) },
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [&str; 5] = ["Macro", "Text", "CAD Annotation", "Marker", "Callout"];

    fn assigned() -> impl Iterator<Item = Row> {
        rows().filter(|row| KINDS.contains(&row.kind))
    }

    fn named(name: &str) -> Row {
        assigned().find(|row| row.name == name).unwrap()
    }

    fn sample() -> json::Owned {
        json::Owned::from_bytes(
            br#"{"levels":[{"id":"L1","name":"Main","elevation":0,"height":109.125},
            {"id":"L2","name":"Upper","elevation":121.3,"height":97.125}],"settings":{},
            "walls":[{"id":"near","levelId":"L1","typeId":"T","a":{"x":0,"y":20},"b":{"x":100,"y":20}},
            {"id":"far","levelId":"L1","a":{"x":0,"y":900},"b":{"x":100,"y":900}},
            {"id":"other","levelId":"L2","a":{"x":0,"y":1},"b":{"x":100,"y":1}}],
            "wallTypes":[{"id":"T","name":"Brick wall"}]}"#,
        )
        .unwrap()
    }

    fn build(plan: PlanRef<'_>, row: Row, subject: Option<&Subject>) -> Result<Notes, AddError> {
        Placement {
            lib: PlanRef::empty(),
            plan,
            level: 0,
            at: v(50., 0.),
        }
        .build(row, subject)
        .unwrap()
    }

    fn place(plan: &mut json::Owned, name: &str) -> (i32, i32) {
        let built = build(plan.view(), named(name), None).unwrap();
        install(plan.edit(), built).unwrap()
    }

    fn shown(plan: PlanRef<'_>, note: i32, key: &CStr) -> String {
        let note = plan.field(c"annotations").at(note);
        expanded_text(plan, note.text(c"levelId"), note.text(key))
            .into_string()
            .unwrap()
    }

    #[test]
    fn every_assigned_row_has_a_job_and_other_kinds_do_not() {
        let mut counts = [0; 5];
        for row in rows() {
            let assigned = KINDS.iter().position(|&kind| kind == row.kind);
            assert_eq!(job(row).is_some(), assigned.is_some(), "{}", row.name);
            if let Some(i) = assigned {
                counts[i] += 1;
            }
        }
        assert_eq!(counts, [101, 68, 20, 3, 4]);
    }

    #[test]
    fn wording_is_used_distinct_and_makes_no_approval_claim() {
        let mut names = HashSet::new();
        let mut words = HashSet::new();
        for row in assigned() {
            let name = macro_name(row);
            assert!(valid_macro_name(name.to_bytes()), "{name:?}");
            assert!(!name.to_string_lossy().contains("rabs"));
            assert!(names.insert(name));
            let Some(Job::Note { text, .. } | Job::Field { text, .. }) = job(row) else {
                continue;
            };
            assert!(!text.trim().is_empty());
            assert!(words.insert(text.clone()), "repeated: {text}");
            assert!(!text.contains('\0') && !text.contains('\u{2014}'));
            let lower = text.to_lowercase();
            for claim in ["complies", "compliant", "code approved", "meets code"] {
                assert!(!lower.contains(claim), "{text}");
            }
        }
        for (name, _) in WORDS {
            assert!(assigned().any(|row| row.name == *name), "unused: {name}");
        }
    }

    #[test]
    fn every_placed_entry_is_visible_native_data() {
        let plan = sample();
        let subject = Subject {
            name: "Pantry".into(),
            details: "OBJECT INFORMATION".into(),
            ..Subject::default()
        };
        for row in assigned() {
            let place = Placement {
                lib: PlanRef::empty(),
                plan: plan.view(),
                level: 0,
                at: v(50., 0.),
            };
            let Some(built) = place.build(row, Some(&subject)) else {
                continue;
            };
            let built = built.unwrap();
            assert!(!built.notes.is_empty());
            for note in &built.notes {
                let note = note.view();
                assert!(note.is(c"levelId", c"L1") && !note.id().is_empty());
                assert!(!note.text(c"text").is_empty(), "{}", row.name);
                assert!(note.num(c"size") > 0.);
                assert!([c"text", c"callout", c"marker"]
                    .iter()
                    .any(|&kind| note.is(c"kind", kind)));
            }
        }
    }

    #[test]
    fn a_macro_is_registered_once_and_keeps_edited_wording() {
        let mut plan = sample();
        place(&mut plan, "Framing - Rafter");
        assert_eq!(
            shown(plan.view(), 0, c"text"),
            "Rafters, size and spacing: ____"
        );
        assert_eq!(
            plan.view()
                .field(c"annotations")
                .at(0)
                .field(c"leaders")
                .count(),
            1
        );
        plan.edit()
            .field(c"settings")
            .field(c"textMacros")
            .at(0)
            .set_text(c"value", c"2x10 at 16 in");
        assert_eq!(place(&mut plan, "Framing - Rafter"), (1, 1));
        assert_eq!(plan.view().settings().field(c"textMacros").count(), 1);
        for note in 0..2 {
            assert_eq!(shown(plan.view(), note, c"text"), "2x10 at 16 in");
        }
    }

    #[test]
    fn earlier_catalog_macros_still_restore_and_keep_their_saved_names() {
        let mut plan = sample();
        let row = named("Rabs Finish Floor Marker-Whole Numbers");
        let legacy = macro_key(row, row.name);
        let current = macro_name(row);
        assert_ne!(current, legacy);
        place(&mut plan, row.name);
        assert!(plan
            .view()
            .settings()
            .field(c"textMacros")
            .at(0)
            .is(c"name", &current));
        plan.edit().field(c"settings").unset(c"textMacros");
        plan.edit()
            .field(c"annotations")
            .at(0)
            .set_text(c"lower", &reference(&legacy));
        assert_eq!(restore_missing(plan.edit()).unwrap(), 1);
        place(&mut plan, row.name);
        let fields = plan.view().settings().field(c"textMacros");
        assert_eq!(fields.count(), 1);
        assert!(fields.at(0).is(c"name", &legacy));
        assert!(!shown(plan.view(), 0, c"lower").contains('%'));
        assert_eq!(
            shown(plan.view(), 0, c"lower"),
            shown(plan.view(), 1, c"lower")
        );
    }

    #[test]
    fn calculated_fields_follow_the_floor_and_refresh_when_placed_again() {
        let mut plan = sample();
        place(&mut plan, "Example Inline Number Formatter");
        assert_eq!(
            shown(plan.view(), 0, c"text"),
            "WALL HEIGHT: 109.125 in = 9.094 ft = 9' 1 1/8\" = 2772 mm"
        );
        plan.edit()
            .field(c"annotations")
            .at(0)
            .set_text(c"levelId", c"L2");
        assert!(shown(plan.view(), 0, c"text").contains("97.125 in"));
        plan.edit()
            .field(c"levels")
            .at(1)
            .set_number(c"height", 120.);
        place(&mut plan, "Example Inline Number Formatter");
        assert!(shown(plan.view(), 0, c"text").contains("120.000 in"));
        assert_eq!(plan.view().settings().field(c"textMacros").count(), 1);
        place(&mut plan, "Rabs Finish Floor Marker-Whole Numbers");
        let marker = plan.view().field(c"annotations").at(2);
        assert!(marker.is(c"style", c"level"));
        assert_eq!(shown(plan.view(), 2, c"text"), "Main FINISH FLOOR");
        assert!(!shown(plan.view(), 2, c"lower").contains('%'));
    }

    #[test]
    fn callouts_point_at_the_right_wall_and_the_rose_faces_four_ways() {
        let mut plan = sample();
        let row = named("Callout To Populate Detail From Arrow To Wall");
        let near = build(plan.view(), row, None).unwrap();
        assert!(near.notes[0].view().is(c"text", c"Brick wall"));
        assert_eq!(near.notes[0].view().point(c"tip").y, 20.);
        let chosen = Subject {
            wall: Some(c"far".to_owned()),
            ..Subject::default()
        };
        let far = build(plan.view(), row, Some(&chosen)).unwrap();
        assert_eq!(far.notes[0].view().point(c"tip").y, 900.);
        assert_eq!(place(&mut plan, "Callout Rose"), (0, 4));
        let top = plan.view().field(c"annotations").at(0);
        assert!(top.point(c"at").y < 0. && top.num(c"hat") < 0.);
        plan.edit().unset(c"walls");
        assert_eq!(build(plan.view(), row, None).err(), Some(AddError::NoWall));
    }

    #[test]
    fn room_numbers_advance_and_object_info_needs_a_selection() {
        let mut plan = sample();
        let name = "Rabs Rich Text Room Label With Number";
        place(&mut plan, name);
        place(&mut plan, name);
        assert_eq!(shown(plan.view(), 0, c"text"), "ROOM NAME\n101");
        assert_eq!(shown(plan.view(), 1, c"text"), "ROOM NAME\n102");
        let row = named("213-Object Info Macro");
        assert_eq!(
            build(plan.view(), row, None).err(),
            Some(AddError::NoSelection)
        );
        let wall = plan.view().field(c"walls").at(0);
        let subject = Subject::read(PlanRef::empty(), plan.view(), PlanRef::empty(), wall).unwrap();
        assert_eq!(subject.name, "Brick wall");
        assert!(subject.details.contains("\nLength: "));
        assert_eq!(subject.wall.as_deref(), Some(c"near"));
    }

    #[test]
    fn maintenance_removes_only_unused_library_macros_and_restores_missing_ones() {
        let mut plan = sample();
        place(&mut plan, "Nails 1");
        place(&mut plan, "Nails 2");
        plan.edit()
            .field(c"settings")
            .field(c"textMacros")
            .append_object()
            .set_text(c"name", c"x18.mine");
        assert_eq!(clear_unused(plan.edit()), Ok(0));
        plan.edit().field(c"annotations").remove(0);
        assert_eq!(clear_unused(plan.edit()), Ok(1));
        let macros = plan.view().settings().field(c"textMacros");
        assert_eq!(macros.count(), 2);
        assert!(macros.at(1).is(c"name", c"x18.mine"));
        plan.edit().field(c"settings").unset(c"textMacros");
        assert_eq!(restore_missing(plan.edit()), Ok(1));
        assert_eq!(restore_missing(plan.edit()), Ok(0));
        assert!(shown(plan.view(), 0, c"text").starts_with("Sheathing field nails"));
    }

    #[test]
    fn unsuitable_or_full_plans_are_not_changed() {
        for source in [
            &br#"{"settings":{},"annotations":7}"#[..],
            br#"{"settings":{"textMacros":7}}"#,
            br#"{}"#,
        ] {
            let mut plan = json::Owned::from_bytes(source).unwrap();
            let stamp = plan.view().stamp(0);
            let built = build(plan.view(), named("Nails 1"), None).unwrap();
            assert_eq!(install(plan.edit(), built), Err(AddError::Unsuitable));
            assert_eq!(plan.view().stamp(0), stamp);
        }
        let mut plan = sample();
        let mut full = json::Owned::empty_array();
        for _ in 0..MAX_MACROS {
            full.edit().append_object();
        }
        plan.edit().field(c"settings").replace(c"textMacros", full);
        let stamp = plan.view().stamp(0);
        let built = build(plan.view(), named("Nails 1"), None).unwrap();
        assert_eq!(install(plan.edit(), built), Err(AddError::TooManyMacros));
        assert_eq!(plan.view().stamp(0), stamp);
    }
}
