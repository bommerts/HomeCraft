//! Live parametric designs for every "Cabinet" row of the public inventory.
//!
//! Each row becomes a library item and a `cabinets.types` preset with the same
//! ID. Placed units have no mesh: the cabinet engine draws them from the size,
//! front rows and finishes below, and the ordinary inspector edits them.
//!
//! The inventory has names only, so sizes and layouts are HomeCraft's own.
//! Cabinet codes such as SB36 or W362427 set the size where they state one.
//!
//! The engine limits some of the non-kitchen designs:
//! - A front row repeats one kind of cell, so a door cannot stand beside a
//!   half wall. Half-wall showers show the wall side and need an entry side.
//! - Enclosures are closed boxes with a back, two ends and a top.
//! - Arches, ladder cages, closet rods, sofa arms and table legs are reduced
//!   to straight panels, rails and recessed bases.
//! - Sofa backs and the vanity mirror are backsplashes. They appear only when
//!   the unit stands against a wall.
use super::inventory::{rows, Row};
use super::json::{Owned, PlanEdit, PlanRef};
use std::collections::HashSet;
use std::ffi::CString;

struct Design {
    name: &'static str,
    folder: &'static str,
    family: &'static str,
    kind: &'static str,
    /// Width, height and depth in inches.
    size: [f64; 3],
    elevation: f64,
    /// Rows from the top down. Each is a kind, an optional height, an optional
    /// count of equal cells and an optional style, such as "D6x2" or "W:glass".
    face: &'static str,
    /// Settings as key=value. A word starting with @ is one of the `STYLES`.
    options: &'static str,
}

/// Shared settings. Later words replace earlier ones.
const STYLES: &[(&str, &str)] = &[
    ("@plain", "construction=frameless doorStyle=slab hardware=none toeKick=false"),
    ("@shower", "construction=frameless doorStyle=glass flatSides=true toeHeight=4 toeDepth=0 mat.box=tile-white-12 mat.door=metal-chrome mat.hardware=metal-chrome"),
    ("@halfwall", "construction=frameless doorStyle=glass flatSides=true toeHeight=4 toeDepth=0 mat.box=tile-marble mat.door=tile-marble mat.hardware=metal-brushed"),
    ("@corner", "construction=frameless doorStyle=glass flatSides=true baseMolding=true toeHeight=4 toeDepth=0 mat.box=glass-clear mat.door=metal-chrome mat.hardware=metal-chrome sides.right=paneled"),
    ("@tub", "construction=frameless doorStyle=slab toeKick=false mat.box=tile-subway-white mat.door=porcelain-white mat.hardware=metal-chrome"),
    ("@hearth", "backsplash=none toeKick=false doorStyle=slab hardware=knob stile=4 overhang=5 counterThickness=4 mat.glass=fx-fireplace-glass mat.hardware=metal-black"),
    ("@brick", "mat.box=fx-firebrick mat.door=brick-red mat.countertop=wood-oak"),
    ("@stone", "mat.box=fx-firebrick mat.door=stone-ledgestone mat.countertop=wood-walnut"),
    ("@steel", "construction=frameless doorStyle=slab mat.box=metal-stainless mat.door=metal-stainless mat.hardware=metal-stainless"),
    ("@sofa", "@plain countertop=true counterEdge=bullnose overhang=1 counterThickness=6 backsplash=4in backsplashHeight=18"),
    ("@oak", "mat.box=wood-white-oak mat.door=wood-white-oak"),
    ("@walnut", "mat.box=wood-walnut mat.door=wood-walnut"),
    ("@black", "mat.box=cabinet-black mat.door=cabinet-black"),
];

/// In the order of the inventory. Repeated names are separate sizes.
#[rustfmt::skip]
const DESIGNS: &[(&str, &str, &str, &str, [f64; 3], f64, &str, &str)] = &[
    ("BWP Braced Wall Panel Tool (Cabinet)", "Structural", "tall", "drawer", [48., 96., 4.], 0., "P48 P", "@plain construction=framed mat.box=lumber-spf mat.door=osb"),
    ("Rabs Column Builder", "Architectural", "tall", "drawer", [12., 96., 12.], 0., "P", "doorStyle=shaker toeKick=false baseMolding=true crown=true sides.left=paneled sides.right=paneled sides.back=paneled"),
    ("Rabs Dynamic Stair Tread(Cabinet)", "Architectural", "shelf", "shelf", [36., 1.25, 11.25], 0., "", "mat.box=wood-oak"),
    ("Rabs Wainscot", "Paneling", "base", "drawer", [96., 35., 1.5], 0., "Px6", "toeKick=false baseMolding=true doorStyle=shaker overhang=0.75 counterThickness=1 backsplash=none mat.countertop=trim-white"),
    ("Apron Bath With Sliding Doors", "Baths", "tall", "drawer", [60., 78., 32.], 0., "P3 Rx2:glass P20", "@tub"),
    ("Apron Front Tub With Bypass Doors", "Baths", "tall", "drawer", [60., 76., 30.], 0., "Rx2:glass P17:shaker", "@tub"),
    ("Bath With Bypass Doors Closed", "Baths", "tall", "drawer", [66., 80., 32.], 0., "Rx3:glass P19", "@tub swingAngle=0"),
    ("Customizable Bath", "Baths", "tall", "drawer", [60., 84., 32.], 0., "O P20", "@tub"),
    ("Customizable Bath", "Baths", "tall", "drawer", [72., 96., 36.], 0., "O P22x3:shaker", "@tub mat.box=tile-marble"),
    ("K724 Tub With Surround", "Baths", "tall", "drawer", [60., 74., 34.], 0., "O P15", "@tub mat.box=plastic-white"),
    ("Top Mount Bath With Stone Deck", "Baths", "island", "island", [72., 20., 42.], 0., "Px3", "@plain doorStyle=shaker seating=0 fixture=sink sink=undermount sides.left=paneled sides.right=paneled sides.back=match-front mat.countertop=counter-marble mat.sink=porcelain-white"),
    ("Corner Shower With Half Wall Return and Terminating Wall-curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Rabs Framed Corner Glass Shower With Half Wall And Shelf Wall-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Rabs Framed Corner Glass Shower With Half Wall-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Rabs Framed Corner Shower With Privacy Glass-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Shower Corner Glass-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Shower Standard Corner With 2 Half Walls-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Shower Standard With Bypass Doors-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Shower Standard With Half Wall-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Shower Standard With Sliding Door-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Shower Standard-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Shower With Half Wall And Stone Vertical Cap-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Shower With Half Wall-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Shower With Partial Full Wall-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Shower With Return Half Wall-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Shower With Terminating Wall-Curbless", "Showers", "", "", [0.; 3], 0., "", ""),
    ("Corner Shower With Half Wall Return and Terminating Wall", "Showers", "tall", "drawer", [48., 84., 42.], 0., "O P42", "@halfwall doorStyle=slab sides.left=paneled"),
    ("Rabs Framed Corner Glass Shower With Half Wall", "Showers", "tall", "drawer", [48., 84., 48.], 0., "P:glass P36:slab", "@corner mat.door=metal-black"),
    ("Rabs Framed Corner Glass Shower With Half Wall And Shelf Wall", "Showers", "tall", "drawer", [54., 84., 48.], 0., "P:glass O12x3 P30:slab", "@corner construction=framed mat.door=metal-black"),
    ("Rabs Framed Corner Shower With Privacy Glass", "Showers", "tall", "drawer", [42., 84., 42.], 0., "Rx2:glass", "@corner mat.door=metal-black mat.hardware=metal-black mat.glass=glass-frosted"),
    ("Shower Corner Glass", "Showers", "tall", "drawer", [36., 80., 36.], 0., "R:glass", "@corner doors=1"),
    ("Shower Standard", "Showers", "tall", "drawer", [60., 84., 32.], 0., "O", "@shower"),
    ("Shower Standard Corner With 2 Half Walls", "Showers", "tall", "drawer", [48., 84., 48.], 0., "P:glass P42:slab", "@corner mat.door=tile-white-12 sides.left=match-front sides.right=match-front"),
    ("Shower Standard With Bypass Doors", "Showers", "tall", "drawer", [60., 80., 32.], 0., "Rx2:glass", "@shower"),
    ("Shower Standard With Half Wall", "Showers", "tall", "drawer", [60., 84., 32.], 0., "P:glass P42:slab", "@halfwall mat.box=tile-white-12 mat.door=tile-white-12"),
    ("Shower Standard With Sliding Door", "Showers", "tall", "drawer", [60., 84., 34.], 0., "P4:slab Rx2:glass", "@shower mat.door=metal-black mat.hardware=metal-black"),
    ("Shower With Half Wall", "Showers", "tall", "drawer", [60., 84., 36.], 0., "O P42:slab", "@halfwall"),
    ("Shower With Half Wall And Stone Vertical Cap", "Showers", "tall", "drawer", [60., 84., 36.], 0., "P:glass P3:slab P39:slab", "@halfwall mat.door=counter-marble"),
    ("Shower With Partial Full Wall", "Showers", "tall", "drawer", [72., 96., 36.], 0., "P24:slab O", "@halfwall"),
    ("Shower With Return Half Wall", "Showers", "tall", "drawer", [54., 84., 36.], 0., "O P36:slab", "@halfwall sides.right=match-front mat.box=tile-gray-24 mat.door=tile-gray-24"),
    ("Shower With Terminating Wall", "Showers", "tall", "drawer", [66., 96., 36.], 0., "O", "@halfwall doorStyle=slab sides.left=paneled sides.right=paneled"),
    ("Open Linen Shelves", "Bath", "tall", "linen", [24., 84., 16.], 0., "O", "mat.box=wood-white-oak"),
    ("008-Transom Window(Wall Cabinet)", "Showers", "wall", "wall", [48., 14., 4.5], 84., "Px3:glass", "@plain mat.box=trim-white mat.door=trim-white"),
    ("024-Rabs Operable Flip Up Shower Bench", "Showers", "shelf", "shelf", [18., 1.5, 14.], 17., "", "mat.box=wood-teak"),
    ("Bath Vanity Sink", "Bath", "vanity", "vanity", [36., 32.5, 21.], 0., "F6 W", "vanitySink=undermount"),
    ("Rabs Custom Offset Vanity", "Bath", "vanity", "vanity", [54., 34.5, 22.], 0., "F6x3 Rx3", "vanitySink=undermount hardware=knob mat.box=cabinet-navy mat.door=cabinet-navy mat.hardware=metal-brass"),
    ("Rabs Custom Vanity(Cabinet)", "Bath", "vanity", "vanity-double", [72., 34.5, 22.], 0., "F6x3 D9x3 Dx3", "vanitySink=undermount mat.countertop=counter-marble"),
    ("Rabs Dovetail Split Drawer Sink Assy", "Bath", "vanity", "vanity", [36., 34.5, 21.], 0., "F6 Dx2 Dx2", "vanitySink=integrated @oak"),
    ("Vanity With Slats", "Bath", "vanity", "vanity", [42., 33., 21.], 0., "Px6", "@plain toeKick=true vanitySink=vessel reveal=0.75 @walnut"),
    ("Example Bench and Shoe Storage", "Closet", "base", "base", [48., 17., 16.], 0., "Ox3 Ox3", "toeKick=false countertop=true counterThickness=2 overhang=0.5 backsplash=none mat.countertop=fabric-gray"),
    ("Example Corner Hanging Clothes Rod With Shelf", "Closet", "tall", "wall-corner", [48., 84., 48.], 0., "", "doorStyle=open toeKick=false"),
    ("Example Double Hanging Drawer Unit", "Closet", "tall", "drawer", [36., 84., 24.], 0., "O30 O D8 D8", "stile=3"),
    ("Example Hanging Shelf", "Closet", "wall", "wall", [48., 12., 14.], 72., "O", "stile=2"),
    ("Example Hanging Straight Unit", "Closet", "tall", "drawer", [36., 84., 24.], 0., "O12 O", "stile=3 toeKick=false"),
    ("Example Single Rod With 4 Drawer Closet Unit", "Closet", "tall", "drawer", [30., 84., 24.], 0., "O D8 D8 D8 D8", "stile=3"),
    ("Rabs Shoe Bench", "Closet", "base", "drawer", [42., 18., 15.], 0., "Ox3", "toeKick=false counterThickness=1.5 overhang=0.5 backsplash=none @oak mat.countertop=wood-white-oak"),
    ("Cafe Fridge with Double Drawer", "Appliances", "tall", "drawer", [36., 70., 29.], 0., "Rx2 D13 D15", "@steel toeHeight=2 toeDepth=2 mat.door=metal-white mat.hardware=metal-bronze"),
    ("117-Rabs Fireplace Dynamic Tool-Raised Firebox", "Fireplaces", "base", "drawer", [60., 52., 18.], 0., "P O28 P14", "@hearth @stone"),
    ("118-Rabs Fireplace Dynamic Tool-Mantle With Brick/Stone", "Fireplaces", "base", "drawer", [66., 54., 20.], 0., "P O30 P6", "@hearth mat.box=brick-red mat.door=stone-fieldstone overhang=8 counterThickness=6 mat.countertop=wood-oak"),
    ("119-Rabs Fireplace Dynamic Tool-Brick No Doors", "Fireplaces", "base", "drawer", [60., 50., 18.], 0., "P O30", "@hearth @brick"),
    ("120-Rabs Fireplace Dynamic Tool-Brick", "Fireplaces", "base", "drawer", [60., 50., 18.], 0., "P W30:glass", "@hearth @brick"),
    ("121-Rabs Fireplace Dynamic Tool-Recessed Center Top", "Fireplaces", "base", "drawer", [72., 58., 20.], 0., "O12x3 P4 W30:glass P", "@hearth mat.box=brick-painted-white mat.door=trim-white mat.countertop=trim-white"),
    ("122-Rabs Fireplace Dynamic Tool-With Toe", "Fireplaces", "base", "drawer", [60., 52., 18.], 0., "P W30:glass", "@hearth doorStyle=shaker toeKick=true toeHeight=4 toeDepth=3 mat.countertop=trim-white"),
    ("123-Rabs Fireplace Dynamic Tool-No Toe", "Fireplaces", "base", "drawer", [60., 48., 18.], 0., "P W30:glass", "@hearth doorStyle=shaker mat.countertop=trim-white"),
    ("Berkeley Fireplace", "Fireplaces", "base", "drawer", [64., 54., 16.], 0., "Px4:shaker O30 P", "@hearth mat.box=tile-zellige-green @oak mat.countertop=wood-white-oak"),
    ("Blackhawk Fireplace", "Fireplaces", "base", "drawer", [84., 60., 20.], 0., "P P4 W32:glass P", "@hearth mat.box=stone-granite-black mat.door=stone-stacked-slate mat.countertop=stone-granite-black counterThickness=2"),
    ("Brentwood Fireplace", "Fireplaces", "base", "drawer", [70., 56., 18.], 0., "Px3:raised W30:glass P5", "@hearth mat.box=tile-marble mat.door=trim-cream mat.countertop=trim-cream counterEdge=bevel"),
    ("Contra Costa Fireplace", "Fireplaces", "base", "drawer", [76., 50., 18.], 0., "P O28 P8", "@hearth mat.box=fx-firebrick mat.door=stucco-tan mat.countertop=wood-cedar counterThickness=5"),
    ("El Cerrito Fireplace", "Fireplaces", "base", "drawer", [58., 48., 16.], 0., "P O26x2 P5", "@hearth mat.box=tile-terracotta mat.door=stucco-white mat.countertop=tile-terracotta counterThickness=2"),
    ("Frankly Fireplace", "Fireplaces", "base", "drawer", [62., 52., 14.], 0., "Px2:slab O28 P10x2:slab", "@hearth mat.box=brick-black mat.door=cabinet-navy mat.countertop=wood-walnut counterThickness=2 overhang=3"),
    ("LA Fireplace", "Fireplaces", "base", "drawer", [96., 46., 16.], 0., "P O18 P16", "@hearth mat.box=metal-black mat.door=concrete-polished mat.countertop=counter-concrete counterThickness=2 overhang=0"),
    ("Linear Gas Fireplace(Cabinet)", "Fireplaces", "base", "drawer", [84., 42., 14.], 0., "P P15:glass P12", "@hearth mat.box=metal-black mat.door=tile-gray-24 mat.countertop=counter-quartz-gray counterThickness=1.5 overhang=1"),
    ("Pearson Fireplace", "Fireplaces", "base", "drawer", [66., 53., 17.], 0., "P5 P10x3:shaker O30 P", "@hearth mat.box=brick-painted-gray mat.door=cabinet-gray mat.countertop=wood-oak counterThickness=3"),
    ("Pharaoh Fireplace", "Fireplaces", "base", "drawer", [80., 62., 22.], 0., "P8 P6 P4 O34 P", "@hearth mat.box=fx-firebrick mat.door=stone-sandstone mat.countertop=stone-sandstone counterThickness=6 overhang=8"),
    ("Regal Fireplace", "Fireplaces", "base", "drawer", [72., 58., 20.], 0., "Px5:raised W32:glass P6", "@hearth mat.box=stone-marble-white mat.door=wood-mahogany mat.countertop=wood-mahogany overhang=7 counterEdge=bullnose baseMolding=true"),
    ("Rustic Fireplace", "Fireplaces", "base", "drawer", [72., 54., 24.], 0., "P O32 P4", "@hearth mat.box=stone-river-rock mat.door=stone-river-rock mat.countertop=floor-reclaimed counterThickness=8 overhang=6"),
    ("Twin Peaks Fireplace", "Fireplaces", "base", "drawer", [90., 56., 20.], 0., "P O30x2 P8", "@hearth mat.box=brick-tumbled mat.door=stone-ledgestone mat.countertop=wood-driftwood counterThickness=5"),
    ("Fire Pit", "Fireplaces", "island", "island", [48., 15., 48.], 0., "Px3", "@plain seating=0 fixture=cooktop overhang=2 counterThickness=2 sides.left=match-front sides.right=match-front sides.back=match-front mat.box=block-concrete mat.door=stone-ledgestone mat.countertop=concrete mat.cooktop=fx-embers"),
    ("Rabs Fireplace Hearth", "Fireplaces", "shelf", "shelf", [60., 1.5, 18.], 0., "", "mat.box=stone-slate"),
    ("Rabs Fireplace Hearth", "Fireplaces", "shelf", "shelf", [72., 12., 20.], 0., "", "mat.box=brick-red"),
    ("164-Rabs 36 GE Cafe Cooktop Base", "Kitchen", "island", "island", [36., 34.5, 24.], 0., "F5 D D", "seating=0 fixture=cooktop mat.hardware=metal-bronze"),
    ("171-Fridge Cabinet", "Kitchen", "tall", "fridge", [39., 90., 27.], 0., "", "panel=1.5 crown=true"),
    ("174-Rabs Panel With Face Frame", "Kitchen", "tall", "drawer", [24., 84., 2.], 0., "P", "doorStyle=shaker overlay=inset stile=3 toeKick=false"),
    ("186-Panel Front Fridge", "Appliances", "tall", "drawer", [36., 84., 25.], 0., "Rx2 D28", "doorStyle=shaker"),
    ("192-Le Mans Corner Cabinet Right", "Kitchen", "base", "corner", [42., 34.5, 24.], 0., "", "cornerType=blind"),
    ("193-Le Mans Corner Cabinet Left", "Kitchen", "base", "corner", [42., 34.5, 24.], 0., "", "cornerType=blind"),
    ("207-Rabs Pantry-1", "Kitchen", "tall", "pantry", [36., 90., 24.], 0., "W D8x2 D10 W24", "crown=true"),
    ("24x80 Euro Fridge", "Appliances", "tall", "drawer", [24., 80., 25.], 0., "R D28", "@steel toeHeight=3 doors=1"),
    ("38 - End Panel", "Kitchen", "partition", "partition", [0.75, 34.5, 24.], 0., "", "toeKick=false"),
    ("38 - End Panel", "Kitchen", "partition", "partition", [1.5, 34.5, 25.], 0., "", "toeKick=false"),
    ("BEADED INSET CABINET", "Kitchen", "base", "base", [30., 34.5, 24.], 0., "D6 W", "overlay=inset doorStyle=raised hardware=knob"),
    ("Cafe Double Oven Cabinet", "Kitchen", "tall", "oven", [33., 90., 24.], 0., "W A24 A28.5 D10", "mat.appliance=metal-white mat.hardware=metal-bronze"),
    ("Channel Base Cabinet", "Kitchen", "base", "drawer", [30., 34.5, 24.], 0., "O1.5 D13 O1.5 D", "construction=frameless doorStyle=slab hardware=none"),
    ("DB36-3 DRAWER BASE", "Kitchen", "base", "drawer", [36., 34.5, 24.], 0., "D6 D D", ""),
    ("DW End Panel Right", "Kitchen", "partition", "partition", [0.75, 34.5, 23.25], 0., "", "toeKick=false"),
    ("LS3612 CORNER BASE", "Kitchen", "base", "corner", [36., 34.5, 36.], 0., "", "cornerType=lazy-susan"),
    ("Rabs 173-Refrigerator with Operable Doors", "Appliances", "tall", "pantry", [36., 70., 30.], 0., "W D24", "@steel toeHeight=2 toeDepth=2 openDoors=true swingAngle=100 mat.box=plastic-white"),
    ("Rabs Dog Crate", "Kitchen", "base", "drawer", [36., 34.5, 24.], 0., "R:glass", "doors=1 toeKick=false mat.glass=fence-chainlink mat.countertop=wood-oak backsplash=none"),
    ("Rabs Full Wine Fridge With Lights and Operable Door(Cabinet)", "Appliances", "tall", "pantry", [24., 84., 24.], 0., "R:glass", "@steel doors=1 openDoors=true swingAngle=75 toeHeight=3 mat.box=fx-fridge-light"),
    ("Rabs Glass Display Column", "Kitchen", "tall", "pantry", [18., 84., 18.], 0., "R:glass", "doorStyle=glass doors=1 construction=frameless baseMolding=true sides.left=paneled sides.right=paneled mat.box=glass-clear mat.door=metal-black"),
    ("Rabs Panel Fridge With Vent", "Appliances", "tall", "drawer", [36., 84., 25.], 0., "P5x6:slab Rx2 D26", "doorStyle=shaker"),
    ("Rabs Recessed Door Wall Cabinet-Pocket Door", "Kitchen", "wall", "wall", [36., 36., 15.], 54., "W", "overlay=inset stile=3 openDoors=true swingAngle=90"),
    ("Rabs Wine Fridge With Large Vent(Cabinet)", "Appliances", "tall", "pantry", [24., 84., 24.], 0., "P12x6:slab R:glass", "@steel doors=1 toeHeight=3 mat.box=cabinet-black"),
    ("RRP9627*3/4", "Kitchen", "partition", "partition", [0.75, 96., 27.], 0., "", "toeKick=false"),
    ("SB36 SINK BASE", "Kitchen", "base", "sink", [36., 34.5, 24.], 0., "F6 W", "sink=double"),
    ("Sink Base Cabinet", "Kitchen", "base", "sink", [30., 34.5, 24.], 0., "F6 W", "sink=undermount"),
    ("Sink Base With Farm Sink", "Kitchen", "base", "sink", [36., 34.5, 24.], 0., "W", "sink=farmhouse mat.sink=porcelain-white"),
    ("The Laura Fridge", "Appliances", "tall", "drawer", [42., 90., 26.], 0., "W14 Rx2 D13 D13", "doorStyle=shaker mat.box=cabinet-sage mat.door=cabinet-sage mat.hardware=metal-brass"),
    ("The Laura Oven", "Kitchen", "tall", "oven", [33., 90., 26.], 0., "W A28.5 D8 D", "doorStyle=shaker mat.box=cabinet-sage mat.door=cabinet-sage mat.hardware=metal-brass"),
    ("Tray Divider Base Cabinet", "Kitchen", "base", "base", [18., 34.5, 24.], 0., "D6 Ox4", "stile=1"),
    ("W362427 FRIDGE UPPR CAB", "Kitchen", "wall", "wall", [36., 24., 27.], 72., "W", ""),
    ("Wall cabinet", "Kitchen", "wall", "wall", [30., 30., 12.], 54., "W", ""),
    ("Wall cabinet", "Kitchen", "wall", "wall", [18., 36., 12.], 54., "R", "doors=1"),
    ("Wall cabinet", "Kitchen", "wall", "wall", [36., 42., 12.], 54., "W12:glass W", "crown=true"),
    ("Wine Refer as Cabinet", "Appliances", "base", "base", [24., 34.5, 24.], 0., "R:glass", "@steel doors=1 mat.box=cabinet-black"),
    ("Z-Z-Z-Rabs Custom Arched Cabinet", "Kitchen", "tall", "pantry", [42., 90., 18.], 0., "P8:slab W48:glass W", "crown=true overlay=inset hardware=knob"),
    ("Rabs Adjustable Lattice", "Exterior", "tall", "drawer", [72., 36., 1.5], 0., "O6x6 O6x6 O6x6 O6x6 O6x6 Ox6", "toeKick=false stile=2 mat.box=wood-cedar"),
    ("Garage Door Builder(Cabinet)", "Doors", "tall", "drawer", [192., 84., 2.], 0., "P21x6:glass P21x6 P21x6 Px6", "toeKick=false construction=frameless doorStyle=raised hardware=none"),
    ("1.Rabs 6 Panel Door Builder", "Doors", "tall", "drawer", [36., 80., 1.75], 0., "P16x2 P32x2 Px2", "@plain doorStyle=raised reveal=0"),
    ("1.Rabs 8 Panel Door Builder-Horizontal", "Doors", "tall", "drawer", [36., 80., 1.75], 0., "P P P P P P P P", "@plain doorStyle=shaker reveal=0"),
    ("1.Rabs 8 Panel Door Builder-Vertical Sections", "Doors", "tall", "drawer", [36., 80., 1.75], 0., "Px4 Px4", "@plain doorStyle=shaker reveal=0"),
    ("1.Rabs Blank Door Builder", "Doors", "tall", "drawer", [36., 80., 1.75], 0., "P", "@plain reveal=0"),
    ("Door Builder-2", "Doors", "tall", "drawer", [36., 80., 1.75], 0., "P30 P", "@plain doorStyle=shaker reveal=0"),
    ("Door Builder-3", "Doors", "tall", "drawer", [36., 80., 1.75], 0., "P28x3:glass Px3", "@plain doorStyle=shaker reveal=0 mat.box=wood-oak mat.door=wood-oak"),
    ("Full height cabinet", "Ladders", "tall", "drawer", [18., 96., 3.], 0., "O12 O12 O12 O12 O12 O12 O12 O", "toeKick=false stile=2.5 mat.box=metal-galvanized"),
    ("Full height cabinet", "Ladders", "tall", "drawer", [20., 120., 4.], 0., "O12 O12 O12 O12 O12 O12 O12 O12 O12 O", "toeKick=false stile=3 mat.box=wood-oak"),
    ("Ladder With Cage", "Ladders", "tall", "drawer", [28., 144., 30.], 0., "O12 O12 O12 O12 O12 O12 O12 O12 O12 O12 O12 O", "toeKick=false stile=2.5 sides.left=match-front sides.right=match-front mat.box=metal-galvanized"),
    ("Rabs GE Washer Dryer Combo Ventless in Cabinet", "Laundry", "tall", "oven", [32., 90., 34.], 0., "W A46 D12", "mat.appliance=metal-gunmetal"),
    ("Wall cabinet", "Laundry", "wall", "wall", [36., 30., 14.], 54., "W O10", ""),
    ("Rabs Feature Wall-1(Cabinet)", "Paneling", "tall", "drawer", [120., 96., 2.], 0., "Px6 Px6 Px6", "@plain doorStyle=shaker mat.box=paint-navy mat.door=paint-navy"),
    ("Rabs Feature Wall-2(Cabinet)", "Paneling", "tall", "drawer", [144., 96., 2.], 0., "P6 P6 P6 P6 P6 P6 P6 P6 P6 P6 P6 P6 P6 P6 P6 P", "@plain reveal=0.75 mat.box=paint-black @walnut mat.box=paint-black"),
    ("Wainscot With Photo", "Paneling", "tall", "drawer", [96., 96., 2.], 0., "P60:glass P4:slab Px4", "@plain doorStyle=shaker baseMolding=true mat.glass=furn-art-landscape"),
    ("Ceiling Drop Down TV Cabinet", "Furniture", "wall", "wall", [60., 38., 8.], 58., "P6:slab P:glass", "@plain mat.box=metal-black mat.door=metal-black mat.glass=furn-tv-screen"),
    ("Rabs Murphy Bed", "Furniture", "tall", "drawer", [66., 88., 18.], 0., "P12x2:slab Px2 P20x2", "doorStyle=shaker crown=true @oak"),
    ("Rabs Custom Mirror Vanity", "Furniture", "base", "drawer", [48., 29., 18.], 0., "D6x3 Dx3 Dx3", "hardware=knob toeKick=false backsplash=4in backsplashHeight=40 mat.backsplash=mirror mat.countertop=cabinet-white"),
    ("Rabs Stylized Wood Inlay Cabinet", "Furniture", "tall", "linen", [40., 60., 18.], 0., "Rx2:raised D9x2 Rx2", "hardware=knob mat.box=wood-walnut mat.door=wood-cherry mat.hardware=metal-brass"),
    ("Rabs Penny Bookstand(Cabinet)", "Furniture", "tall", "linen", [32., 42., 13.], 0., "O13 O13 O", "stile=2 baseMolding=true"),
    ("Rabs Penny Dresser(Cabinet)", "Furniture", "base", "drawer", [56., 32., 19.], 0., "D8x3 Dx2 Dx2", "hardware=knob baseMolding=true backsplash=none counterThickness=1 mat.countertop=cabinet-white"),
    ("Rabs Penny Nightstand(Cabinet)", "Furniture", "base", "drawer", [22., 26., 17.], 0., "D7 O", "hardware=knob baseMolding=true backsplash=none counterThickness=1 mat.countertop=cabinet-white"),
    ("Rabs Adler Console", "Furniture", "base", "base", [72., 30., 18.], 0., "Rx4", "@plain hardware=knob toeKick=true toeHeight=5 backsplash=none mat.box=cabinet-white mat.hardware=metal-brass mat.countertop=counter-marble"),
    ("Rabs Credenza", "Furniture", "base", "base", [60., 29., 18.], 0., "Rx3", "toeHeight=5 backsplash=none counterThickness=1 @walnut mat.countertop=wood-walnut"),
    ("Rabs Credenza", "Furniture", "base", "base", [72., 31., 19.], 0., "D7x3 Rx3", "toeHeight=5 backsplash=none counterThickness=1 @oak mat.countertop=wood-white-oak"),
    ("Rabs Custom Credenza", "Furniture", "base", "base", [84., 32., 20.], 0., "D7x4 Rx4:glass", "toeHeight=4 backsplash=none counterThickness=1.25 @black mat.hardware=metal-brass mat.countertop=wood-walnut"),
    ("Rabs Low Credenza", "Furniture", "base", "drawer", [78., 19., 18.], 0., "Dx3", "@plain toeKick=true backsplash=none counterThickness=1 @walnut mat.countertop=wood-walnut"),
    ("Rabs Wood Bench Top", "Furniture", "shelf", "shelf", [60., 2.5, 15.], 15.5, "", "mat.box=wood-oak"),
    ("Via Roble Credenza (Cabinet)", "Furniture", "base", "base", [76., 30., 19.], 0., "O7x4 Rx4", "hardware=none toeHeight=6 toeDepth=4 backsplash=none counterThickness=1.5 @oak mat.countertop=wood-white-oak"),
    ("Rabs French Banquette", "Furniture", "base", "drawer", [66., 15., 22.], 0., "Px4:raised", "toeHeight=3 counterThickness=4 counterEdge=bullnose overhang=0.5 backsplashHeight=20 mat.countertop=fabric-linen mat.backsplash=fabric-linen"),
    ("Rabs Jonathan Adler Tabitha Console", "Furniture", "base", "base", [68., 32., 17.], 0., "Rx4:raised", "overlay=inset hardware=knob toeHeight=6 backsplash=none counterThickness=1 @black mat.countertop=counter-marble mat.hardware=metal-brass"),
    ("Rabs Configurable Couch", "Furniture", "base", "drawer", [84., 12., 36.], 0., "Px3", "@sofa mat.box=fabric-gray mat.door=fabric-gray mat.countertop=fabric-gray mat.backsplash=fabric-gray"),
    ("Rabs Couch From Base Cabinet-1", "Furniture", "base", "drawer", [72., 11., 34.], 0., "Px2", "@sofa mat.box=fabric-linen mat.door=fabric-linen mat.countertop=fabric-linen mat.backsplash=fabric-linen"),
    ("Rabs Couch From Base Cabinet-2", "Furniture", "base", "drawer", [84., 12., 38.], 0., "P", "@sofa toeKick=true toeHeight=4 mat.box=wood-walnut mat.door=leather-cognac mat.countertop=leather-cognac mat.backsplash=leather-cognac"),
    ("Rabs Couch From Base Cabinet-3", "Furniture", "base", "drawer", [96., 13., 38.], 0., "Dx3", "@sofa backsplashHeight=20 mat.box=fabric-navy mat.door=fabric-navy mat.countertop=fabric-navy mat.backsplash=fabric-navy"),
    ("Rabs Couch From Base Cabinet-4", "Furniture", "base", "drawer", [60., 12., 60.], 0., "Px2", "@sofa counterCorner=rounded counterCornerWidth=6 mat.box=velvet-green mat.door=velvet-green mat.countertop=velvet-green mat.backsplash=velvet-green"),
    ("Rabs Old Desk", "Furniture", "island", "island", [60., 29., 30.], 0., "D5x3 D9x3 Dx3", "seating=0 fixture=none hardware=cup toeHeight=3 counterThickness=1.25 sides.left=paneled sides.right=paneled sides.back=paneled mat.box=wood-mahogany mat.door=wood-mahogany mat.countertop=wood-mahogany mat.hardware=metal-brass"),
    ("Rabs Adjustable Speaker(Cabinet)", "Furniture", "tall", "drawer", [10., 40., 12.], 0., "P8:shaker P8:shaker P", "@plain mat.box=wood-walnut mat.door=fabric-charcoal"),
    ("Rabs Pool Table Swappable Legs", "Furniture", "island", "island", [100., 29., 56.], 0., "Px3", "@plain toeKick=true toeHeight=14 toeDepth=14 seating=0 fixture=none counterThickness=2 overhang=2 sides.left=paneled sides.right=paneled sides.back=match-front mat.box=wood-mahogany mat.door=wood-mahogany mat.countertop=fabric-green"),
    ("Shower Bench", "Showers", "base", "drawer", [42., 16., 15.], 0., "P", "@plain counterThickness=1.5 overhang=0.75 backsplash=none mat.box=tile-white-12 mat.door=tile-white-12 mat.countertop=counter-marble"),
];

/// Every paintable slot of a cabinet and its usual finish.
const FINISHES: &[(&str, &str)] = &[
    ("box", "cabinet-white"),
    ("door", "cabinet-white"),
    ("countertop", "counter-quartz-white"),
    ("backsplash", "tile-subway-white"),
    ("hardware", "metal-brushed"),
    ("sink", "metal-stainless"),
    ("faucet", "metal-chrome"),
    ("glass", "glass-clear"),
    ("appliance", "metal-stainless"),
    ("cooktop", "plastic-black"),
];

type Options = Vec<(String, String)>;

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        assert!(!c.is_control(), "Control character in {text:?}");
        if matches!(c, '"' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out + "\""
}

fn num(x: f64) -> String {
    assert!(x.is_finite());
    let rounded = (x * 1000.).round() / 1000.;
    if rounded == 0. {
        "0".into()
    } else {
        format!("{rounded}")
    }
}

fn list(values: &[f64]) -> String {
    let text: Vec<_> = values.iter().map(|&x| num(x)).collect();
    format!("[{}]", text.join(","))
}

/// The plain name of a curbless shower, if this is one.
fn curbed(name: &str) -> Option<&str> {
    name.strip_suffix("-Curbless")
        .or_else(|| name.strip_suffix("-curbless"))
}

fn design(entry: usize) -> Design {
    let (name, folder, ..) = DESIGNS[entry];
    // A curbless shower is its curbed twin on a flush floor.
    let source = match curbed(name) {
        Some(twin) => DESIGNS
            .iter()
            .find(|d| d.0 == twin)
            .unwrap_or_else(|| panic!("No curbed design for {name}")),
        None => &DESIGNS[entry],
    };
    let &(_, _, family, kind, size, elevation, face, options) = source;
    Design {
        name,
        folder,
        family,
        kind,
        size,
        elevation,
        face,
        options,
    }
}

fn read_options(text: &str, out: &mut Options) {
    for word in text.split_whitespace() {
        if word.starts_with('@') {
            let style = STYLES.iter().find(|(name, _)| *name == word);
            let (_, words) = style.unwrap_or_else(|| panic!("Unknown style {word}"));
            read_options(words, out);
            continue;
        }
        let (key, value) = word
            .split_once('=')
            .unwrap_or_else(|| panic!("Invalid setting {word}"));
        out.retain(|(k, _)| k != key);
        out.push((key.into(), value.into()));
    }
}

fn scalar(value: &str) -> String {
    if matches!(value, "true" | "false") || value.parse::<f64>().is_ok() {
        value.into()
    } else {
        quoted(value)
    }
}

/// The members of a settings group, or the ungrouped ones for an empty name.
fn members(options: &Options, group: &str) -> Vec<String> {
    options
        .iter()
        .filter_map(|(key, value)| {
            let (parent, name) = key.split_once('.').unwrap_or(("", key));
            (parent == group).then(|| format!("{}:{}", quoted(name), scalar(value)))
        })
        .collect()
}

fn front_rows(d: &Design, toe: f64) -> Vec<String> {
    let mut fixed = 0.;
    let mut flexible = false;
    let rows: Vec<_> = d
        .face
        .split_whitespace()
        .map(|word| {
            let (shape, style) = word.split_once(':').unwrap_or((word, ""));
            let kind = match shape.as_bytes()[0] {
                b'D' => "drawer",
                b'F' => "false-drawer",
                b'R' => "door",
                b'W' => "double-door",
                b'O' => "opening",
                b'P' => "blank",
                b'A' => "appliance",
                _ => panic!("Unknown front {word}"),
            };
            let (height, cells) = shape[1..].split_once('x').unwrap_or((&shape[1..], "1"));
            let cells: usize = cells.parse().unwrap();
            assert!((1..=6).contains(&cells), "{word} in {}", d.name);
            assert!(matches!(style, "" | "slab" | "shaker" | "raised" | "glass"));
            let mut text = format!("{{\"type\":\"{kind}\"");
            if height.is_empty() {
                flexible = true;
            } else {
                let height: f64 = height.parse().unwrap();
                assert!(height > 0.);
                fixed += height;
                text += &format!(",\"h\":{}", num(height));
            }
            if cells > 1 {
                text += &format!(",\"n\":{cells}");
            }
            if !style.is_empty() {
                text += &format!(",\"style\":\"{style}\"");
            }
            text + "}"
        })
        .collect();
    if !rows.is_empty() {
        let adjustable = matches!(
            d.kind,
            "base"
                | "drawer"
                | "sink"
                | "wall"
                | "pantry"
                | "linen"
                | "vanity"
                | "vanity-double"
                | "island"
                | "oven"
        );
        assert!(adjustable, "{} cannot have custom rows", d.name);
        assert!(rows.len() <= 32, "{}", d.name);
        // One row takes up any change of height.
        assert!(
            flexible && fixed + 2. < d.size[1] - toe,
            "{} is too short",
            d.name
        );
    }
    rows
}

/// Practical neighboring sizes, including the original one.
fn width_choices(w: f64) -> Vec<f64> {
    let mut out = if w < 4. {
        vec![0.75, 1., 1.5, 2., 3., w]
    } else {
        let step = if w < 60. {
            3.
        } else if w < 120. {
            6.
        } else {
            12.
        };
        (-3..=4)
            .map(|i| w + f64::from(i) * step)
            .filter(|x| *x >= w * 0.6)
            .collect()
    };
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

fn search_terms(row: Row, d: &Design) -> String {
    let mut seen = HashSet::new();
    let words: Vec<_> = [
        "x18",
        "cabinet",
        "configurable",
        "parametric",
        d.folder,
        d.family,
        d.kind,
    ]
    .into_iter()
    .chain(row.name.split(|c: char| !c.is_alphanumeric()))
    .chain(
        row.folder
            .rsplit('/')
            .next()
            .unwrap()
            .split(|c: char| !c.is_alphanumeric()),
    )
    .map(str::to_lowercase)
    .filter(|word| word.chars().count() > 1 && seen.insert(word.clone()))
    .map(|word| quoted(&word))
    .collect();
    format!("[{}]", words.join(","))
}

/// A plan icon for the browser. Placed units are drawn by the engine.
fn symbol(d: &Design, options: &Options) -> String {
    let [w, _, depth] = d.size;
    let (x, y) = (w / 2., depth / 2.);
    let poly = |points: &[[f64; 2]], closed: bool| {
        let points: Vec<_> = points
            .iter()
            .map(|p| format!("{{\"x\":{},\"y\":{}}}", num(p[0]), num(p[1])))
            .collect();
        format!(
            "{{\"k\":\"poly\",\"pts\":[{}],{}}}",
            points.join(","),
            if closed {
                "\"closed\":true,\"fill\":\"#ffffff\",\"stroke\":{\"color\":\"#2b2a27\",\"width\":1}"
            } else {
                "\"stroke\":{\"color\":\"#8d887e\",\"width\":0.5}"
            }
        )
    };
    let has = |key: &str, value: &str| options.iter().any(|(k, v)| k == key && v == value);
    if d.kind == "corner" && !has("cornerType", "blind") {
        let leg = 24f64.min(w.min(depth) - 6.);
        return poly(
            &[
                [-x, -y],
                [x, -y],
                [x, leg - y],
                [leg - x, leg - y],
                [leg - x, y],
                [-x, y],
            ],
            true,
        );
    }
    if d.kind == "wall-corner" {
        let leg = 12f64.min(x.min(y));
        return poly(
            &[[-x, -y], [x, -y], [x, leg - y], [leg - x, y], [-x, y]],
            true,
        );
    }
    let mut marks = vec![poly(&[[-x, -y], [x, -y], [x, y], [-x, y]], true)];
    if matches!(d.family, "shelf" | "partition") {
        return marks.remove(0);
    }
    if depth > 3. {
        marks.push(poly(&[[-x, y - 0.75], [x, y - 0.75]], false));
    }
    if d.kind == "corner" {
        let split = 24f64.min(w - 9.) - x;
        marks.push(poly(&[[split, -y], [split, y]], false));
    }
    if d.kind == "sink"
        || d.family == "vanity"
        || has("fixture", "sink")
        || has("fixture", "cooktop")
    {
        let bowls: &[f64] = if d.kind == "vanity-double" {
            &[-0.25, 0.25]
        } else {
            &[0.]
        };
        let half = [(w / bowls.len() as f64 / 2. - 4.).min(15.), depth * 0.3];
        for at in bowls {
            let ring: Vec<_> = (0..16)
                .map(|i| {
                    let turn = f64::from(i) * std::f64::consts::TAU / 16.;
                    [w * at + half[0] * turn.cos(), half[1] * turn.sin()]
                })
                .collect();
            let mut closed = ring.clone();
            closed.push(ring[0]);
            marks.push(poly(&closed, false));
        }
    }
    marks.join(",")
}

fn entry(row: Row, d: &Design, materials: &HashSet<String>) -> (String, String) {
    let mut options = Options::new();
    read_options(d.options, &mut options);
    if !matches!(d.folder, "Kitchen" | "Laundry" | "Bath") {
        read_options("noAutoFillers=true", &mut options);
    }
    if curbed(d.name).is_some() {
        read_options("toeKick=false", &mut options);
    }
    let get = |key: &str| {
        options
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    for (key, value) in &options {
        if let Some(slot) = key.strip_prefix("mat.") {
            assert!(FINISHES.iter().any(|(name, _)| *name == slot), "{key}");
            assert!(materials.contains(value), "Unknown finish {value}");
        }
    }
    let [w, h, depth] = d.size;
    let toe = if d.family == "wall" || d.kind == "fridge" || get("toeKick") == Some("false") {
        0.
    } else {
        get("toeHeight").map_or(4., |t| t.parse().unwrap())
    };
    let mut props = members(&options, "");
    for group in ["sides", "mat"] {
        let values = members(&options, group);
        if !values.is_empty() {
            props.push(format!("\"{group}\":{{{}}}", values.join(",")));
        }
    }
    let face = front_rows(d, toe);
    if !face.is_empty() {
        props.push(format!("\"face\":[{}]", face.join(",")));
    }
    let slots: Vec<_> = FINISHES
        .iter()
        .map(|&(slot, finish)| {
            let chosen = get(&format!("mat.{slot}")).unwrap_or(finish);
            format!("\"{slot}\":{}", quoted(chosen))
        })
        .collect();
    let common = format!(
        "\"id\":{},\"name\":{},\"category\":\"Cabinets/Configurable/{}\",\
         \"width\":{},\"height\":{},\"depth\":{},\"elevation\":{},\"keywords\":{}",
        quoted(&row.id()),
        quoted(row.name),
        d.folder,
        num(w),
        num(h),
        num(depth),
        num(d.elevation),
        search_terms(row, d)
    );
    let mut placed = vec!["\"_place\":true".to_owned()];
    placed.extend(props.iter().cloned());
    // Placement mirrors a corner unit when it meets a wall on its other side.
    let hand = if d.kind == "corner" && row.name.ends_with("Left") {
        ",\"mirrored\":true"
    } else {
        ""
    };
    let item = format!(
        "{{{common},\"layer\":\"cabinets\",\"mount\":\"floor\"{hand},\"defaultProps\":{{{}}},\
         \"slots\":{{{}}},\"symbol\":[{}]}}",
        placed.join(","),
        slots.join(","),
        symbol(d, &options)
    );
    let mut kind = format!(
        "{{{common},\"preset\":true,\"family\":\"{}\",\"type\":\"{}\",\"typeLabel\":{},\"widths\":{}",
        d.family,
        d.kind,
        quoted(row.name),
        list(&width_choices(w))
    );
    if matches!(d.family, "tall" | "wall") {
        kind += &format!(",\"heights\":{}", list(&[h, h + 6., h + 12.]));
    }
    kind += &format!(",\"defaultProps\":{{{}}}}}", props.join(","));
    (item, kind)
}

fn insert(mut target: PlanEdit<'_>, id: &str, text: &str) {
    let key = CString::new(id).unwrap();
    assert!(!target.view().has(&key), "Repeated cabinet {id}");
    let value = Owned::from_bytes(text.as_bytes())
        .unwrap_or_else(|| panic!("Invalid cabinet entry {id}: {text}"));
    target.replace(&key, value);
}

pub(super) fn extend(mut root: PlanEdit<'_>) {
    let materials: HashSet<String> = root
        .view()
        .field(c"materials")
        .children()
        .filter_map(PlanRef::key)
        .map(|name| name.to_str().unwrap().to_owned())
        .collect();
    let mut count = 0;
    for row in rows().filter(|row| row.kind == "Cabinet") {
        assert!(count < DESIGNS.len(), "No design for {}", row.name);
        let d = design(count);
        assert_eq!(d.name, row.name, "Cabinet designs are out of order");
        let id = row.id();
        let (item, kind) = entry(row, &d, &materials);
        insert(root.field(c"items"), &id, &item);
        insert(root.field(c"cabinets").field(c"types"), &id, &kind);
        count += 1;
    }
    assert_eq!(count, DESIGNS.len(), "Unused cabinet designs");
}
