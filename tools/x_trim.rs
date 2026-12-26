//! Molding sections for the X18 inventory, one editable profile per row.
//!
//! Each section is drawn from the public name, folder and any dimensions they
//! give. Sizes the name leaves open use common North American stock sizes, so
//! coded names such as CA-35 or FP12 are HomeCraft designs in that role, not
//! copies of a manufacturer's drawing. Rows that repeat a product name may
//! share a section.
//!
//! A profile is one closed outline swept along a path. That sets the limits:
//! * Dentils, chain links, rivets and scallops cannot repeat along the run.
//!   They appear as the continuous section through one unit.
//! * Pipes keep a hairline seam on the wall side, as an outline has no holes.
//! * Grouped pipes, links and slats are joined by thin webs or a backer.
//! * Turned parts measure outward from the axis. Sweep one around a small
//!   closed path with the profile facing out to form the solid.
//! * Curtains have horizontal folds, because paths are level.
//! * Crowns named by face width use a 38/52 degree spring angle.
//! * Light, text and pattern helpers supply only their housing or strip.

use super::{
    inventory::{rows, Row},
    json::{Owned, PlanEdit},
};
use std::collections::HashSet;
use std::f64::consts::{PI, TAU};
use std::ffi::{CStr, CString};

type Point = [f64; 2];

/// The first letter of a design selects its native type and folder. An
/// upper-case letter hangs the section from the ceiling as a crown.
fn role(code: &str) -> (&'static str, &'static str, f64) {
    let (kind, folder, rate) = match code.to_ascii_lowercase().as_str() {
        "b" => ("base", "Base Moldings", 1.1),
        "u" => ("base", "Base Caps & Shoes", 1.),
        "c" => ("crown", "Crown Moldings", 1.15),
        "h" => ("chair", "Chair Rails", 1.12),
        "o" => ("board", "Boards", 0.85),
        "s" => ("casing", "Casings", 1.1),
        "p" => ("panel", "Panel & Wall Moldings", 1.1),
        "i" => ("sill", "Sills, Stools & Aprons", 1.2),
        "r" => ("handrail", "Handrails & Caps", 1.3),
        "x" => ("exterior", "Exterior Trim & Cornices", 1.2),
        "g" => ("exterior", "Roof Edges, Flashing & Gutters", 0.9),
        "a" => ("exterior", "Masonry & Pool Profiles", 1.),
        "m" => ("panel", "Mantel Moldings", 1.25),
        "k" => ("panel", "Cabinet Moldings", 1.2),
        "e" => ("panel", "Counter & Edge Profiles", 1.4),
        "w" => ("casing", "Window & Door Sections", 1.2),
        "l" => ("panel", "Lighting Profiles", 1.3),
        "t" => ("panel", "Turned Profiles", 1.),
        "n" => ("panel", "Pipes & Rounds", 1.1),
        "z" => ("panel", "Specialty Sections", 1.),
        _ => panic!("Unknown molding role {code}"),
    };
    let kind = if code.as_bytes()[0].is_ascii_uppercase() {
        "crown"
    } else {
        kind
    };
    (kind, folder, rate)
}

/// Inches, with x out from the wall and y up. After the role letter and the
/// optional words `flip` (upside down) and `back` (front to back):
///   M x y, L x y, H x, V y   start, line, horizontal and vertical line
///   Q x y, P x y             quarter ellipse leaving level, or upright
///   S x y, T x y             reverse curves: P then Q, or Q then P
///   A x y b                  half ellipse bulging b to the right of travel
///   W t                      treat the path as sheet stock of thickness t
/// Whole shapes: box w h r, round d n, tube d wall n, stack count d pitch
/// web n, slats count depth height pitch backer slope.
/// Entries follow the order of the Molding rows in native/x18.tsv.
#[rustfmt::skip]
const DESIGNS: &[(&str, &str)] = &[
    ("Rabs Quick Wainscot 1(Molding)", "p H .75 V 4.75 P .5 5.25 H .25 V 33 H .625 V 34.5 Q 1.25 35 V 35.75 H 0"),
    ("Rabs Cove Base Molding", "b H 1 V .1 Q .25 1 V 4 H 0"),
    ("Chain Link Molding", "z stack 2 .25 .75 .1 10"),
    ("West Elm Mirror Edge", "w H .75 V 1.25 H .625 V .125 H 0"),
    ("Rabs Super Low Poly Chain Link(Molding)", "z stack 2 .25 .75 .1 6"),
    ("Cove Molding For Cabinets", "k H .125 P .75 .625 V .75 H 0"),
    ("Mirror Beveled Edge Molding", "w H .0625 L .25 1 V 2 H 0"),
    ("Pyramid Molding", "z L .75 .75 L 0 1.5"),
    ("3d Cladding: Single Soldier Brick", "a H 3.25 V .375 H 3.625 V 8 H 0"),
    ("Hood Profile-1", "k H 18 V 3 H 17 Q 8 24 V 30 H 0"),
    ("Refrigerator gasket", "z H .375 V .125 H .25 A .25 .5 .125 V .5625 A .25 .9375 .125 V 1 H .3125 V 1.125 H 0"),
    ("1/4 Round", "u H .75 P 0 .75"),
    ("1/4 Round Flipped", "u M .75 0 V .75 Q 0 0"),
    ("1/4 Round Upside Down", "u Q .75 .75 H 0"),
    ("1x10", "o box .75 9.25 .0625"),
    ("1x12", "o box .75 11.25 .0625"),
    ("1x4", "o box .75 3.5 .0625"),
    ("1x6", "o box .75 5.5 .0625"),
    ("1x8", "o box .75 7.25 .0625"),
    ("2x10", "o box 1.5 9.25 .125"),
    ("2x12", "o box 1.5 11.25 .125"),
    ("2x2", "o box 1.5 1.5 .125"),
    ("2x4", "o box 1.5 3.5 .125"),
    ("2x6", "o box 1.5 5.5 .125"),
    ("2x6 Sill", "i box 5.5 1.5 .125"),
    ("2x8", "o box 1.5 7.25 .125"),
    ("90 Angled Baseboard-CAD", "b H 1.5 V .5 H .5 V 4 H 0"),
    ("Base With Reglet", "b H .625 V 4.25 H .25 V 4.625 H .625 V 5.25 H 0"),
    ("Brenlo 2051D Base Molding 8.5x7/8", "b H .875 V 6.25 P .625 6.6 V 6.9 S .25 8.25 V 8.5 H 0"),
    ("CA-30 upside down-CAD", "s flip H .35 V .3 S .6 1.2 V 2.6 A .6 3 .12 V 3.1 H .75 V 3.5 H 0"),
    ("E38 Baseboard-CAD", "b H .625 V 3.6 H .5 V 3.8 A .5 4.2 .1 V 4.3 Q .2 5.3 V 5.5 H 0"),
    ("HD Model# 350368-CAD", "b H .5625 V 2.2 L .45 2.35 V 2.5 P .15 3.25 H 0"),
    ("Molding", "b H .5 V 3.75 L .25 4.25 H 0"),
    ("Quarter Round Molding", "u H .5 P 0 .5"),
    ("Beam", "o box 6 8 .25"),
    ("Brick Cap Flashing", "g W .05 M 0 3 V 2 L 4.25 1.75 V .25 L 4.6 0"),
    ("Brick Cap Molding-CAD", "a H .5 V .4 H 1 V 1.25 Q 2 2 V 3.25 L 0 3.75"),
    ("Brick Ledge-CAD", "a H 4 V 2.25 L 0 3"),
    ("Rabs Brick Course", "a H 3.25 V .375 H 3.625 V 2.625 H 3.25 V 3 H 3.625 V 5.25 H 0"),
    ("Rabs Brick Ledge", "a H 4.5 V 2.5 L 4.1 2.75 H 0"),
    ("Rabs Brick Ledge Offset", "a H 1.5 V 1 H 3 V 2 H 4.5 V 3.25 L 0 3.75"),
    ("Rabs Brick Rowlock Sill (Molding)", "a M 0 .8 L 4.6 0 L 5.2 3.4 L 0 4.3"),
    ("Rabs Brick Sill Row Lock (Molding)", "a M 0 0 H 3.6 V .5 L 4.9 .3 L 5.2 2.5 L 0 3.3"),
    ("Ca-05 Ceiling Molding-CAD", "C H .3 P .6 .4 V .6 S 2.2 2.4 V 2.75 H 0"),
    ("Ceiling Molding-CAD", "C H .375 V .3 Q .75 .7 V .9 P 2 2 V 2.25 H 0"),
    ("Brenlo Chair Rail 186", "h H .3 V .35 Q .7 .8 V 1.1 A .7 1.7 .3 V 2 P .3 2.5 V 2.75 H 0"),
    ("Chair Rail 1", "h H .375 S .75 1 V 1.3 H 1 V 1.7 P .75 1.9 V 2.2 S .375 3 H 0"),
    ("Chair Rail 2", "h H .25 V .3 A .25 .8 .2 P .9 1.3 V 1.7 L .25 2 V 2.5 H 0"),
    ("T Chair Rail-Wire Molding-CAD", "h H .375 V 2.25 H 1.25 V 3 H .375 V 5.25 H 0"),
    ("Channel Molding", "z H 1.5 V .1875 H .1875 V 1.3125 H 1.5 V 1.5 H 0"),
    ("Coffer Ceiling-CAD", "C H 3.5 V 4 H 4.25 P 6 5.5 V 6 H 0"),
    ("Coffer Molding for Edges of Ceiling", "C H .75 V 3.5 P 3 5.25 V 5.5 H 0"),
    ("Coffer Upper-CAD", "C H .75 V .5 Q 1.5 1.25 V 1.6 H 2 V 3 H 0"),
    ("Ceiling Cove Molding", "C H .375 P 3.625 3.25 V 3.625 H 0"),
    ("Cove with Short Flat Section (Molding)", "C H .25 V .75 P 1.75 2.25 V 2.5 H 0"),
    ("Brenlo Crown Molding", "C H .3 V .4 H .5 T 2.6 3 V 3.2 H 2.9 V 3.5 H 0"),
    ("Cove Ceiling-CAD", "C H .5 V .5 P 5 5 H 5.5 V 5.5 H 0"),
    ("Cove Molding-CAD", "C H .2 V .15 P 1.6 1.55 H 1.75 V 1.75 H 0"),
    ("Crown 7", "C H .4 V .4 A .4 1 .2 V 1.3 T 4.6 5.6 V 6 H 5 V 7 H 0"),
    ("Fell 1st Floor molding-CAD", "C H .5 V 2 A .5 2.5 .2 V 2.7 P 2 4 V 4.3 Q 2.6 5 V 5.5 H 0"),
    ("Flipped Base and CM03", "C H .5 V .3 Q .2 1 V 3.25 H .75 V 3.6 T 3 5.6 V 6 H 0"),
    ("HD Model # VM049C-12MDF", "C H .25 V .2 H .4 P 2.3 2.4 V 2.55 H 2.5 V 2.75 H 0"),
    ("Inverted Baseboard for Stacking (Molding)", "C flip H .625 V 3.9 P .45 4.2 V 4.4 S .15 5.1 V 5.25 H 0"),
    ("Madeleine Convent Molding-CAD", "C H .4 V .6 A .4 1.4 .25 V 1.7 H .8 P 2.6 3.4 V 3.7 H 3 V 4.25 H 0"),
    ("orac crown-CAD", "C H .3 P 1 1 H 1.4 P 2.6 2.4 H 3 P 3.8 3.4 V 3.75 H 0"),
    ("Rabs 3d Dentil 0.5x1", "C H .5 V .5 H .625 V 1.5 H 1.125 V 2 H 0"),
    ("Stacked Crown - Curved Profile (Molding)", "C H .5 V 1.5 Q 1.25 2.25 V 2.6 P 3.25 4.75 V 5 H 3.5 V 5.5 H 0"),
    ("Stacked Molding", "C H .75 V 3 H 1.25 V 4 H 2 V 5 H 0"),
    ("Stacked Molding-CAD", "C H .5 V 2.5 L 1 3 V 3.4 T 3 5.5 V 5.75 H 0"),
    ("Eased Curb", "a H 6 V 4.75 P 4.75 6 H 0"),
    ("Dentil Corbels", "C H 1 V .5 Q 4 4 V 5 H 5 V 6 H 0"),
    ("Dentils", "C H .375 V 1 H .5 V 2 H 1.25 V 2.5 H 1.5 V 3 H 0"),
    ("Rabs Dentil 0.5x1", "C H .375 V 1 H .875 V 1.5 H 0"),
    ("Rabs Dentil Molding 1/2x1", "C H .25 V .25 H .5 V 1.25 H .75 V 1.5 H 0"),
    ("CA-30-CAD", "s H .35 V .3 S .6 1.2 V 2.6 A .6 3 .12 V 3.1 H .75 V 3.5 H 0"),
    ("E38 Casing-CAD", "s H .3 V .4 A .3 .8 .12 V 1 H .5 V 2.6 S .875 3.4 V 4 H 0"),
    ("HD Model # 108378-CAD", "s H .3125 L .5625 1.25 V 1.8 P .4 2.25 H 0"),
    ("3d gutter With Gutter Guard", "g W .06 M 5.2 5 H 0 V 0 H 3.3 S 5 3.8 V 4.8"),
    ("Gutter Guard (Molding)", "g W .04 M 0 .5 L 5 .1 V 0 H 5.25 V .3"),
    ("Gutter with Guard and Flashing (Molding Profile)", "g W .06 M 0 7 V 5 H 5"),
    ("Rabs 3d Gutter 2-Ogee-CAD", "g W .06 M 0 5 V 0 H 3 S 5 4 V 5 H 4.5"),
    ("Rabs 3d Gutter-Straight-CAD", "g W .06 M 0 5 V 0 H 5 V 5 H 4.5"),
    ("Rabs Downspout 1-CAD", "g box 3 2 .25"),
    ("Rabs Downspout 1-Turned-CAD", "g box 2 3 .25"),
    ("White Gutter with Guard (Molding)", "g W .08 M 0 5 V 0 H 5 V 4.75 L .4 5.1"),
    ("Chamfered Edge 3/8 Glass", "e H 1 V 0 L 1.0625 .0625 V .3125 L 1 .375 H 0"),
    ("Cove Molding For Cabinets", "k H .1 V .1 P .85 .85 H 1 V 1 H 0"),
    ("Ogee", "e H .75 V .25 S 1.5 1 V 1.25 H 0"),
    ("Pyramid Molding-CAD", "z H .125 L .875 .75 L .125 1.5 H 0"),
    ("Schluter Edge Molding", "e H .0625 V .375 H .5 V .4375 H 0"),
    ("Slight Round Radius", "e box 1.5 1.25 .125"),
    ("Stone Ledge (Molding)", "a H 2 L 2.2 .4 L 2.05 .9 L 2.35 1.4 L 2.15 1.9 L 2.25 2.25 H 0"),
    ("T Edge (Molding)", "e H .5 V .5 H 1.25 V .75 H .5 V 1.25 H 0"),
    ("Parapet Cant", "g H 4 L 0 4"),
    ("Parapet Cap", "g W .06 M 0 0 L .4 .5 V 3.5 L 8 4.25 V .5 L 8.4 0"),
    ("Rabs Skylight Frame", "w H 1.5 V 3.5 H 2.25 V 5.5 H 1.75 V 4 H 0"),
    ("Cone Base- Apply to round CAD as molding", "t H 1.25 V .2 P .5 1.2 V 1.5 H 0"),
    ("Handle Molding-Apply to round CAD as molding", "t H .5 V .15 Q .25 .6 V 1.5 Q .4 2.2 V 3 P 0 3.6"),
    ("Spindle-Apply to round CAD as molding", "t H .75 V 4 P .4 4.6 A .4 5.2 .3 S .65 9 V 14 S .4 22 A .4 22.6 .3 Q .75 23.2 V 28 H 0"),
    ("Cap", "r H 5.5 V 1 L 2.75 1.75 L 0 1"),
    ("Handrail", "r H 1.75 Q 1.4 .5 P 2.25 1.1 V 1.6 P 1.6 2.25 H .65 Q 0 1.6 V 1.1 Q .35 .5 P 0 0"),
    ("Molding", "r H 1.5 V 1.5 P .75 2.5 P 0 1.5"),
    ("Triple Bypass Track", "w H 5.25 V 2 H 5.125 V .125 H 3.5625 V 2 H 3.4375 V .125 H 1.8125 V 2 H 1.6875 V .125 H .125 V 2 H 0"),
    ("Molding", "t H 3 V .5 H 2.75 V 1.5 S 2 3 V 27 Q 2.6 28 V 29 H 3 V 30 H 0"),
    ("Turned Leg", "t H .75 S 1.25 3 V 20 P .9 21 A .9 22 .35 V 22.5 H 1.5 V 28 H 0"),
    ("Turned Leg", "t H .5 P .9 2 S 1.4 14 V 20 Q 1 21 A 1 22 .5 V 22.5 H 1.75 V 28 H 0"),
    ("Turned Leg Profile", "t H .6 V .4 A .6 1.6 .5 V 2 S .9 9 A .9 10 .4 V 10.4 S 1.5 23 V 28 H 0"),
    ("Turned Post 1-CAD", "t H 1.75 V 6 L 1.25 6.5 A 1.25 7.5 .4 S 1 20 A 1 21 .5 L 1.75 22.5 V 34 H 0"),
    ("Turned Post 2-CAD", "t H 1.75 V 8 Q 1.1 9 V 9.5 S 1.6 16 S 1.1 26 V 27 P 1.75 28 V 36 H 0"),
    ("Light Rail With Light", "l H .75 V .5 H 1.5 V 0 H 1.75 V 2 H 1.25 V .75 H .75 V 2 H 0"),
    ("Rabs Chamfer Light Rail", "k H .5 L .75 .25 V 1.5 H 0"),
    ("Rabs Chamfer Light Rail-Short", "k H .5 L .75 .25 V .75 H 0"),
    ("Light Bulb Holder(Molding)", "l H .55 V .5 H .7 V 1.8 H .6 V 2.25 H 0"),
    ("Outer Shell", "l W .08 M .7 0 H 1 L 2.5 4 V 5"),
    ("Rabs Exterior Lintel", "a H 1 V 6.5 H 1.5 V 7.25 H 2 V 8 H 0"),
    ("Stacked Lintel (Molding)", "a H .75 V 5 H 1.25 V 5.75 Q 2 6.5 V 7 H 2.5 V 8 L 0 8.4"),
    ("Medallion", "t H 9 V .25 P 8.4 .6 H 7 Q 6 1.1 H 4 P 3.2 1.6 H 2 P 0 2.2"),
    ("Chamfer-CAD", "u H .75 L 0 .75"),
    ("Dentil", "C H .5 V .5 H 1 V 1.5 H 0"),
    ("Eased Large Edge", "e box 3 3 .5"),
    ("Fixture Creation-CAD", "t H 2.5 V .25 H 2.25 V .75 S .5 2 V 4 A .5 4.6 .25 V 6 H 0"),
    ("Garage Door Threshold", "g H 5 V .1 L 3.4 .75 H 3 V .55 H 2 V .75 H 1.6 L 0 .1"),
    ("Garage Door Weather Stripping", "g H .375 V 1.6 L 1.4 1.1 V 1.25 L .375 2 V 2.25 H 0"),
    ("Keyed Square(Molding)", "z H .6 V .4 H .9 V 0 H 1.5 V .6 H 1.1 V .9 H 1.5 V 1.5 H .9 V 1.1 H .6 V 1.5 H 0 V .9 H .4 V .6 H 0"),
    ("Lamp Base", "t H 3 V .4 P 2.4 .9 Q .8 2.2 P .5 2.8 V 3.5 H 0"),
    ("Lamp Socket Profile For Extrusion", "l H .65 V .3 H .55 V .5 H .65 V .8 H .55 V 1 H .65 V 1.3 Q .9 1.6 V 2.5 H 0"),
    ("Light Canopy", "l W .08 M 2.5 0 V .4 P .3 1.6 H 0"),
    ("Light Canopy Single Wall", "l H 2.5 V .25 P 2.2 .5 H 0"),
    ("Miter Molding Profile", "z H .75 V .75 L 0 1.5"),
    ("Molding", "z H .5 V 1.5 L .25 2 H 0"),
    ("Molding", "z H .25 A .25 1.25 .5 H .25 V 1.5 H 0"),
    ("Molding", "z H .375 V .25 Q .75 .75 V 1.25 P .375 1.75 V 2 H 0"),
    ("Rabs Metal Banding", "z H .125 V 2 H 0"),
    ("Rabs Rivet Banding", "z H .125 V .6 A .125 1.4 .3 V 2 H 0"),
    ("Rabs Rivet Banding-Reversed", "z back H .125 V .6 A .125 1.4 .3 V 2 H 0"),
    ("Railing Turned 90", "r M .5 0 A .5 1.5 .4 H 0 A 0 0 .4"),
    ("Stacked Trim - Beveled Block Profile With Light (Molding)", "l H .75 V 1 H 1 V .6 H 1.4 V 1 H 1.75 L 2.25 1.75 V 3 L 1.75 3.5 H 0"),
    ("Upside Down Step", "z H 2 V .75 H 1.25 V 1.5 H .5 V 2.25 H 0"),
    ("Hald Circle with Flat Portion", "z H .25 A .25 1.75 .75 V 2 H 0"),
    ("Soft Radius", "z box .5 .5 .25"),
    ("Eased Edge All Sides Strap", "z box .25 2 .09"),
    ("Low Poly Round generator for symbols", "z round .5 6"),
    ("Sincere Cabinets Single Bead Light Rail SBM8", "k H .75 V .5 H .625 A .625 .875 .125 H .75 V 1.5 H .5 V 2 H 0"),
    ("Chain Link Molding", "z stack 2 .375 1.1 .12 10"),
    ("Hex 3/32", "z round .09375 6"),
    ("Penny Scallop Bottom Edge", "w H .25 V 4 H 0 V 3 A 0 2 -.18 A 0 1 -.18 A 0 0 -.18"),
    ("Poker Pad Rail", "r H 3.25 V .5 P 4 1.25 A 3 2.6 .5 Q 2 2.1 H 0"),
    ("Rebar Cage (Molding)", "z stack 3 .5 3 .1 8"),
    ("Stair Rung CAD", "z round 1.25 16"),
    ("Trellis Generator (Molding)", "z slats 7 .75 1.5 2.5 .25 0"),
    ("picture frame 1", "p H .5 V .3 H .375 V .5 Q .75 1 A .75 1.4 .15 V 1.5 L .5 1.9 H .75 V 2.25 H 0"),
    (r#"1.5" Pipe"#, "n tube 1.9 .145 20"),
    (r#"1.5" Pipe Molding"#, "n round 1.5 24"),
    (r#"1.5" Plumbing Lines-3 stack"#, "n stack 3 1.9 3 .25 8"),
    (r#"1/2" Round Pipe Molding"#, "n round .5 16"),
    (r#"1/4" Round Pipe Molding"#, "n round .25 12"),
    (r#"3" Pipe"#, "n tube 3.5 .216 24"),
    (r#"3/4" Pipe"#, "n tube 1.05 .113 16"),
    (r#"4" Pipe"#, "n tube 4.5 .237 28"),
    ("6 Sided Polygon for Round", "n round 1 6"),
    ("10 3/4 FRIEZE FOR PORCH 4 5/8 CROWN", "X H 1 V 7.1 H 1.15 V 7.4 T 3.6 10.35 H 3.82 V 10.75 H 0"),
    ("5/4 x12 boral", "o box 1 11.25 .0625"),
    ("5/4X12 FRIEZE WITH 4 5/8 CROWN", "X H 1 V 7.6 H 1.15 V 7.9 T 3.6 10.85 H 3.82 V 11.25 H 0"),
    ("LINTEL START", "x H 1 V 3.5 H 1.5 V 4.5 H 0"),
    ("POLYASH BARGE BOARD WITH DRIP EDGE", "x H 1 V 7.75 H 1.75 V 7.5 H 2 V 9 L 0 9.25"),
    ("POLYASH D105 QUATER ROUND 11/16", "u H .6875 P 0 .6875"),
    ("POLYASH D154 NOSE & COVE", "u H .3 P .75 .5 V .7 A .75 1.1 .2 H 0"),
    (r#"POLYASH D164 BASE CAP 1 3/8""#, "u H .6875 V .3 P .5 .5 V .6 S .1 1.3 V 1.375 H 0"),
    ("POLYASH D180 BRICK MOULDING", "s H .75 V .25 Q .9 .5 V .7 S 1.25 1.6 V 2 H 0"),
    ("POLYASH D197 DRIP CAP", "x H 1 V .1 H 1.1 V 0 H 1.5 V .4 L .4 .9 V 1.625 H 0"),
    ("POLYASH D210 SHINGLE MOULD", "x H .25 V .2 S .6875 1.2 V 1.5 H 0"),
    (r#"POLYASH D24 NOSE & COVE 3/4""#, "u H .2 P .55 .35 A .55 .75 .2 H 0"),
    ("POLYASH D269 THICK SUBSILL", "i M 0 .75 L .4 0 H 2.4 V .25 H 2.6 V 0 H 3.1 V 1.4 L 0 2"),
    ("POLYASH D269 THICK SUBSILL WITH 5/4X4 APRON", "i H 1 V 3.5 H 2.4 V 3.75 H 2.6 V 3.5 H 3.1 V 4.9 L 0 5.5"),
    ("POLYASH D31 MODIFIED 1/4 ROUND", "u H .5 V .15 P .1 .75 H 0"),
    ("POLYASH D32 1 3/16 COVE", "u H .15 P 1 .85 H 1.1875 V 1.1875 H 0"),
    (r#"POLYASH D45 5 1/4" CROWN"#, "C H .3 V .35 T 2.95 3.8 H 3.23 V 4.14 H 0"),
    ("POLYASH D47 4 5/8 CROWN", "C H .25 V .3 T 2.57 3.35 H 2.82 V 3.65 H 0"),
    (r#"POLYASH D52 2 1/2" CROWN"#, "C H .15 V .2 T 1.4 1.8 H 1.54 V 1.97 H 0"),
    ("POLYASH D69 SUBSILL", "i M 0 .6 L .3 0 H 1.7 V .2 H 1.9 V 0 H 2.3 V 1.1 L 0 1.6"),
    ("POLYASH D69 SUBSILL W/5/4 X4 APRON", "i H 1 V 3.5 H 1.7 V 3.7 H 1.9 V 3.5 H 2.3 V 4.6 L 0 5.1"),
    ("POLYASH D75 1 9/16 BED MOULD", "C H .15 V .2 Q .55 .6 V .7 P 1.15 1.25 V 1.5625 H 0"),
    (r#"POLYASH D80 COVE 4 1/4""#, "C H .25 V .25 P 2.9 3 H 3.1 V 3.25 H 0"),
    ("POLYASH D8578 11/16 NOSE & COVE", "u H .15 P .45 .3 A .45 .6 .15 V .6875 H 0"),
    ("POLYASH D93 11/16X11/16", "u box .6875 .6875 .0625"),
    (r#"POLYASH DB49 3 1/2" CROWN"#, "C H .2 V .25 A .2 .65 .15 V .75 T 1.95 2.55 H 2.15 V 2.76 H 0"),
    ("polyash lintel stack", "x H 1 V 5.5 H 1.5 V 6.25 H 2 V 7 Q 2.75 7.6 V 8 L 0 8.4"),
    ("POLYASH LINTEL STACK", "x H 1 V 7.25 H 1.25 V 7.75 P 2.5 9 V 9.5 H 3 V 10.25 L 0 10.75"),
    ("PORCH BEAMS", "x box 7.5 9.25 .0625"),
    ("WINDOW LINTEL FLASHING", "g W .04 M 0 3 V .5 L 1.75 .25 V 0 H 2"),
    ("Flat T Pool Profile (Molding)", "a H .75 V 6 H 6 V 6.5 H 0"),
    ("Pool Cove Base", "a H 3 Q .25 3 V 4 H 0"),
    ("Rabs Chain Link Molding", "z stack 2 .3125 1 .12 10"),
    ("Rabs Super Low Poly Chain Link(Molding)", "z stack 2 .3125 1 .12 5"),
    ("Clipped Rafter Tail", "x H 1.5 V 1.5 L 5.5 3.5 V 5.5 H 0"),
    ("CLIPPED RAFTER TAIL 5.5X4.5", "x H 1.25 V 1.25 L 4.5 3.25 V 5.5 H 0"),
    (r#"7/8" Corrugated Metal Roof (Molding)"#, "g W .05 A 0 1.335 .4375 A 0 2.67 -.4375 A 0 4.005 .4375"),
    ("Rabs Drip Edge", "g W .04 M .25 0 L 0 .15 V 1.5 H 2"),
    ("Rabs Standing Seam Ridge", "g H .125 L .4 .2 V 1.5 H 1.6 V 1.65 H .4 V 3 H 0"),
    ("4 in 12 Shadow Board Spanish Molding", "x H .75 V 4 L 1 4.083 V 5.25 L 0 5.6"),
    ("Bow Shadow Board", "x M 0 0 Q 1 2 V 5.5 H 0"),
    ("Decorative Shoe Molding", "u H .5 V .15 A .5 .4 .1 P .1 .75 H 0"),
    ("Square Base Shoe", "u box .5 .75 0"),
    ("Stepped Molding", "u H .75 V .375 H .5 V .75 H .25 V 1.125 H 0"),
    (r#"10" Lap Siding Molding Profile"#, "x L .75 0 L .25 10 H 0"),
    ("50's Wood Wall Paneling Molding Profile", "p H .5 V 1.7 L .3 1.85 V 2.15 L .5 2.3 V 5.6 H .25 V 6 H 0"),
    ("Mirror Beveled Edge Molding", "w H .0625 L .1875 .75 V 1.5 H 0"),
    ("Old School Exterior Sill", "i M 0 .5 H 1.75 V .25 H 2 V .5 H 2.75 V 1.75 L 0 2.5"),
    ("Rabs Old School Exterior Sill", "i M 0 1 L .5 0 H 3.5 V .3 H 3.75 V 0 H 4.5 V 1.5 L 0 2.25"),
    ("Rabs Old School interior Sill", "i H .6 V 2.25 H .75 V 2.5 H 2.5 A 2.5 3.375 .4375 H 0"),
    ("Sill With Stops", "i H 5 V 1 L 3 1.4 V 2 H 2 V 1.6 H 1.5 V 2.4 H 0"),
    ("stucco sill", "i H 1.25 V .5 H 1.5 V .1 H 2 V 1.75 P 1.5 2.25 L 0 2.75"),
    ("Threshold Sill Molding", "i H 5 L 3.75 .5 H 1.25 L 0 0"),
    ("End Table Profile", "t H .75 Q 1.2 2 V 17 P .8 18 V 18.5 H 9 V 19 P 8.5 19.75 H 0"),
    ("Half Radius Round Up", "z Q .75 .75 P 0 1.5"),
    ("Brenlo Mould 133 Panel Mold", "p H .3 V .15 A .3 .45 .12 V .5 S .6 1 V 1.1 A .6 1.33 .12 V 1.33 H 0"),
    ("Wainscot Top Molding", "p H .5 V 1.5 H .75 P 1.25 2 V 2.4 A 1.25 2.75 .15 H 0"),
    ("Window Sash and Frame For Storefronts", "w H 4.5 V 1.75 H 2.75 V 1.25 H 1.75 V 1.75 H 0"),
    ("Custom Stile", "k H .75 V 1.75 L .5 2 V 2.25 H 0"),
    ("Facet Molding", "z H .25 L .75 .4 L .9 1 L .6 1.6 L .2 1.8 H 0"),
    ("Flat 1.25 Bar", "o box .25 1.25 0"),
    ("Molding", "z H .5 V .5 P .25 1 V 1.5 H 0"),
    (r#"Rabs 6" Flat Stock Molding"#, "o box .75 6 0"),
    ("Rabs Blank Molding", "o box 1 1 0"),
    ("Rabs Custom", "z H .5 V .6 H .8 V 1 Q .5 1.4 V 2 H 0"),
    ("Rafter Tail", "x H 1.5 V 1 Q 3.5 2.5 V 3.5 H 5 V 5.5 H 0"),
    ("Skylight CounterFlash", "g W .04 M 0 4 V .5 H .5 V 0"),
    ("Skylight Counterflash", "g W .04 M 0 4 V 1.5 L 2 1.2 V 0"),
    ("Slatted Molding Generator", "z slats 8 .75 1.5 .75 .25 0"),
    ("1900 LINTEL (EXT)", "a H 1 V 6 H 1.75 V 6.5 H 2.25 V 7.5 L 0 8"),
    ("1900 LINTEL Molding", "a H .75 V 5.25 H 1.25 V 5.6 S 2 6.6 V 7.25 H 0"),
    ("1900 SILL", "i H .75 V 2.75 H 2 V 3 H 2.2 V 2.75 H 2.75 V 4 L 0 4.75"),
    ("Place Molding Street Name", "z H 4 V .0625 H 0"),
    ("Pattern-Fill Stamp", "z H 1 V .0625 H 0"),
    ("3dFP1", "m H .5 V .5 H 1 V 1.25 H 1.5 V 2 H 2.5 V 3 H 0"),
    ("3dFP2", "m H .5 V .4 Q 1.25 1.2 V 1.5 H 1.75 V 2 P 3 3.25 V 3.75 H 0"),
    ("3dFP3", "m H .75 V 1 A .75 1.75 .375 V 2 T 3 4 V 4.5 H 0"),
    ("3dFP4", "m H .75 V 2 H 1.5 V 2.75 H 1 V 3.25 H 2.5 V 4.5 H 0"),
    ("3dFP5", "m H 1 V 3 L 3 5 V 5.75 H 0"),
    ("3dFP6", "m H .5 P 1.5 1 H 1.75 V 1.4 P 2.75 2.4 H 3 V 3 H 0"),
    ("3dFP7", "m H .75 V 3.5 A .75 4 .25 V 4.25 P 3.5 6.5 H 3.75 V 7 H 0"),
    ("FP01", "m H .5 P 2.5 2 V 2.5 H 0"),
    ("FP02", "m H .5 Q 2.5 2 V 2.5 H 0"),
    ("FP03", "m H .5 V .25 S 2.75 2.75 V 3 H 0"),
    ("FP04", "m H .5 V .25 T 2.5 2.75 H 2.75 V 3 H 0"),
    ("FP05", "m H .5 V .5 L 2.5 2.5 V 3 H 0"),
    ("FP06", "m H .75 V .75 H 1.5 V 1.5 H 2.25 V 2.25 H 0"),
    ("FP07", "m H .5 A .5 .5 .25 P 2 2 V 2.5 H 0"),
    ("FP08", "m H .5 V .5 Q 1.25 1.25 V 1.5 Q 2.5 2.5 V 3 H 0"),
    ("FP09", "m H .5 V .5 P 1.5 1.5 H 1.75 P 2.75 2.5 V 3 H 0"),
    ("FP10", "m H .5 V 1 H .75 V 1.25 T 3 3.5 V 4 H 3.25 V 4.5 H 0"),
    ("FP11", "m H .75 V 2.5 H 1.25 V 3 Q 2 3.75 V 4 H 0"),
    ("FP12", "m H .75 V 2.5 A .75 3 .25 V 3.25 P 2.5 4.75 V 5 H 0"),
    ("FP13", "m H .5 V .5 H 2 V 1 H 1.5 V 1.5 H 3 V 2.5 H 0"),
    ("FP14", "m H 1 V .5 L 1.5 1 V 1.5 L 2.25 2.25 V 3 L 3 3.75 V 4.25 H 0"),
    ("FP15", "m H .5 S 1.5 1.5 V 1.75 S 2.75 3 V 3.25 H 0"),
    ("FP16", "m H .75 V 1 A .75 1.4 .2 A .75 1.8 .2 V 2 P 2.25 3.25 V 3.75 H 0"),
    ("FP17", "m H 1 V 4 H 1.25 V 4.25 Q 2 5 V 5.25 P 3.25 6.25 V 6.75 H 0"),
    ("FP18", "m H .5 V .75 L 1 1 V 1.75 H 1.75 V 2 T 3.5 4 V 4.5 H 0"),
    ("FP19", "m H .5 V .5 A .5 1.5 .5 V 1.75 H 1.5 V 2.25 H 2.5 V 3.25 H 0"),
    ("FP20", "m H .75 V 2 A .75 3 -.4 V 3.5 H 1.5 V 4 P 2.5 5 V 5.5 H 0"),
    ("FP21", "m H .75 V 1 A .75 1.5 -.25 V 1.75 A .75 2.25 -.25 V 2.5 A .75 3 -.25 V 3.25 H 1.75 V 4 H 0"),
    ("FP22", "m H .5 V .4 P 2 2.25 V 2.6 Q 2.75 3.25 V 3.5 H 3 V 4 H 0"),
    ("FP23", "m H 1.25 V .5 P .75 1 V 3 H 1.25 V 3.5 S 3 5.25 V 5.75 H 0"),
    ("FP24", "m H 6 V .5 A 6 2 .75 V 2.5 H 0"),
    ("Wood Mantle as Molding", "m H 7.5 V 2.5 P 7 3 H 0"),
    ("Beaded Rail Stile Molding", "k H .625 A .625 .25 .125 H .75 V 2 H 0"),
    ("Cabinet Beaded Molding 1", "k H .75 V 1.25 A .75 1.5 .125 H 0"),
    ("Cabinet Beaded Molding 2", "k H .75 V .125 H .625 A .625 .375 .125 H .75 V 1.5 H 0"),
    ("Cabinet Beaded Molding 3", "k H .75 V 1 H .6875 A .6875 1.375 .1875 H .5 V 1.5 H 0"),
    ("Cabinet Beaded Molding 4", "k H .5 A .5 .25 .125 V .3125 A .5 .5625 .125 V .625 H .75 V 1.5 H 0"),
    ("Cabinet Beaded Stile 2", "k H .625 A .625 .25 .125 H .75 V 1.75 H .625 A .625 2 .125 H 0"),
    ("Wedge Triangle Molding", "z H .75 L 0 1.5"),
    ("CM10 CROWN MOLDING", "K H .25 V .3 H .4 T 2.4 2.7 V 2.8 H 2.625 V 3 H 0"),
    ("CM34-3 FILLER", "k H .75 V 3 H 0"),
    ("TK8 TOE KICK", "k box .5 8 .03"),
    ("TLR8-A", "k H .25 V .5 Q .75 1 V 2 H 0"),
    ("Chelton Cabinet Inner Profile", "k H .5 V .25 S .75 .75 V 1 H 0"),
    ("Chelton Cabinte Outer Profile", "k H .75 V 1.75 P .5 2 V 2.1 S .25 2.5 H 0"),
    ("FRAMED MOLDING FOR CABINET DOORS", "k H .5 V .125 H .75 V 2 L .375 2.375 H .25 V 2.5 H 0"),
    ("RABS RECESSED 2 INCH FRAME WITH OGEE", "k H .75 V 1.5 S .3 1.9 V 2 H 0"),
    ("Sincere Light Mold LM", "k H .75 V .5 H .5 V 1.25 P .75 1.5 V 1.75 H 0"),
    ("SINCERE SINGLE BEAD MOLD SBM8", "k H .75 V .75 H .625 A .625 1 .125 H .75 V 1.25 H 0"),
    ("Rabs Hood Banding", "k H .75 V 2.5 H .625 V 2.75 H .75 V 3 H 0"),
    ("Rabs Hood Upper Molding", "K H .5 V .5 Q 1 1 V 1.25 P 2.75 3 V 3.5 H 0"),
    ("Rabs Hood Upper Portion 1", "k H 14 V 1 S 7 16 V 18 H 0"),
    ("Rabs Lower Hood Molding Piece", "k H 1.5 V 1 A 1.5 2 .5 V 2.25 H 1 V 3.5 P 1.5 4 V 4.25 H 0"),
    ("Detailed Cabinet Leg. Set to 1/2 circle", "t H .75 V .25 A .75 1 .4 Q .5 1.5 S 1.25 3 V 3.25 H 1.5 V 4 H 0"),
    ("Adjustable Flat Crown With Flat Stock Stacked Molding", "K H .75 V 3 H 1 V 3.5 L 2.75 5.25 V 5.5 H 0"),
    ("Adjustable Stacked Cabinet Crown (Molding)", "K H .75 V 2 H 1 V 2.25 T 2.5 4 V 4.25 H 0"),
    ("Flat Crown With Flat Molding Stack", "K H .75 V 2.5 H 1.5 V 3.5 H 0"),
    ("Rabs Cabinet Crown 8'", "K H .25 V .25 P 2 2 V 2.25 H 2.25 V 2.5 H 0"),
    ("Typical Cabinet Crown Stack", "K H .75 V 1.5 A .75 1.875 .1875 V 2 T 2.75 4.25 H 3 V 4.5 H 0"),
    ("6cm Double Bead Bullnose Edge", "e H 1.5 A 1.5 1.125 .5625 V 1.235 A 1.5 2.36 .5625 H 0"),
    ("CA-31", "e H 1.5 A 1.5 1.25 .625 H 0"),
    ("CA-35", "e H 1.5 V .75 P 1 1.25 H 0"),
    ("CA-36", "e H 1.125 V .2 S 1.75 1 V 1.25 H 0"),
    ("CA-37", "e H 1.75 V .5 S 1.125 1.25 H 0"),
    ("CA-38", "e H 1.25 Q 1.75 .5 V 1.25 H 0"),
    ("CA-39", "e H 1 P 1.75 1 V 1.25 H 0"),
    ("CA-40", "e H 1.75 V .75 H 1.5 P 1 1.25 H 0"),
    ("CA-41", "e H 1.25 V .25 Q 1.75 .75 V .875 P 1.375 1.25 H 0"),
    ("CA-42", "e H 1.5 V .3 A 1.5 .95 .3 V 1.25 H 0"),
    ("Concrete Edge Molding", "a box 2 2.5 .2"),
    ("Cove Molding For Cabinets-CAD", "k H .15 P 1.25 1.1 V 1.25 H 0"),
    ("Eased Edge", "e H 1.4375 L 1.5 .0625 V 1.1875 L 1.4375 1.25 H 0"),
    ("Rabs Receding Edge", "e H .75 L 1.75 1 V 1.25 H 0"),
    ("Rabs Tile Countertop Edge", "e H 1.5 V 1.5 H 1.375 V 1.625 H 1.625 V 1.875 P 1.5 2 H 0"),
    ("Schluter Edge Profile", "e W .06 M 1 0 H 0 V .4 P .4 .8 H .5"),
    ("L-Shaped Molded Flush Filler - WMFT", "k H 3 V .75 H .75 V 3 H 0"),
    ("Mirror Panel Generator(Molding)", "w H .1875 L .25 .5 V 23.5 L .1875 24 H 0"),
    ("Rabs Louvered Panel Molding", "x slats 7 .75 3 1 .25 1"),
    ("Beam As Molding", "o box 8 10 .5"),
    ("Angle Led Light Rail Channel", "l W .06 M .7 0 H 0 V .7 L .2 .75"),
    ("Rabs Under-Cabinet Outlet Strip (Molding)", "l H 1.25 L 1.75 .5 V 1.75 H 0"),
    ("Commercial Door Frame", "w H 5.75 V 2 H 3.9 V 1.4 H 1.85 V 2 H 0"),
    ("Door Track", "w H 1.75 V 2 H 1.6 V .15 H .95 V 1.4 H .8 V .15 H .15 V 2 H 0"),
    ("Molding", "z H 1.5 V .25 H .25 V 2.75 H 1.5 V 3 H 0"),
    ("Molding", "z round 1.125 12"),
    ("Molding", "z H .35 A .35 1.25 .4 H 0"),
    ("Molding", "z box 1 3 .2"),
    ("flood light bulb", "l H .5 V .75 S 1.875 3.5 V 4.25 P 0 4.75"),
    ("track light molding", "l H 1.4 V .4 H 1.2 V .15 H .85 V .75 H .55 V .15 H .2 V .4 H 0"),
    ("V Shaped Fin Molding", "l W .06 M 2 0 L 0 .75 L 2 1.5"),
    ("V shaped Molding For Fins", "l W .125 M 3 0 L 0 1.5 L 3 3"),
    ("Cant Wedge", "g H 3.5 L 0 3.5"),
    ("Parapet Cant Flashing", "g W .04 M 0 8 V 4 L 4 0 H 8"),
    ("Parapet Tar at Cant", "g W .125 M 0 6 V 4 L 4 0 H 6"),
    ("Spanish Tile Molding", "g W .5 M 0 0 A 8 0 -3"),
    ("Spanish Tile Rake Molding Side 1", "g W .5 M 0 4 A 8 4 -3.5 V 0"),
    ("Spanish Tile Rake Molding Side 2", "g back W .5 M 0 4 A 8 4 -3.5 V 0"),
    ("Rabs Pool Band", "a H .375 V 6 H 0"),
    ("Rabs Pool Cap", "a H 12 A 12 2 1 H 0"),
    ("Rabs Pool Cap With Apron", "a H 10 V 6 H 11.25 A 11.25 8.25 1.125 H 0"),
    ("Rabs Pool Deck", "a H 36 V 4 H 0"),
    ("Mission Ridge Tile Molding", "g W .5 M 0 0 A 10 0 -4.5"),
    ("Mission Tile Ridge Cap", "g W .625 M 0 0 V 1 A 9 1 -4.5 V 0"),
    ("Roof Drip Edge-Flashing (Shadow Board Molding)", "g W .05 M 1.25 0 L 1 .3 V 3 H 3"),
    ("Shadow Board", "x H .75 V 4.5 H 1.5 V 7.25 H 0"),
    ("Rabs 3d Gutter 2", "g W .06 M 0 5 V 0 H 3.6 V 1 H 4.2 V 2.5 H 5 V 5 H 4.4"),
    ("Rabs Spanish Rake Tile(Dont typically use)", "g W .5 M 0 2 A 6 2 -3 V 0"),
    ("Rabs Spanish Tile Ends (Shadow Board)", "g W .5 M 0 0 A 6 0 -2.5 H 7 A 13 0 -2.5"),
    ("Rabs Spanish Tile Rake Molding", "g W .5 M 0 5 A 7 5 -3.5 V 0"),
    ("Rabs Spanish Tile Ridge Cap Molding", "g W .5 M 0 0 L 1 1.5 A 9 1.5 -3.5 L 10 0"),
    ("Rabs Spanish Tile Ridge Cap Molding-Reversed", "g flip W .5 M 0 0 L 1 1.5 A 9 1.5 -3.5 L 10 0"),
    ("Anderson Exterior Sash", "w H 1.375 V 1.75 L 1 2.125 H .75 V 1.75 H .3 V 2.125 H 0"),
    ("Anderson Exterior Slider Sash", "w H 1.125 V 1.5 L .9 1.75 H .6 V 1.4 H .3 V 2.25 H 0"),
    ("Anderson Interior Casement Frame", "w H 2.75 V .75 H 1.75 V 1.25 H 1 V 1.75 H 0"),
    ("Anderson Interior Sash", "w H 1.25 V 1.6 S .9 2.125 H .6 V 1.75 H 0"),
    ("Anderson Interior Slider Frame", "w H 3.25 V .5 H 2.5 V 1.25 H 2.25 V .5 H 1.25 V 1.25 H 1 V .5 H .75 V 1.5 H 0"),
    ("Andersron Exterior Casement Frame", "w H 3 V 1 L 2.5 1.25 H 1.25 V 2 H 0"),
    ("Bottom Sash", "w M 0 .2 L 1.375 0 V 2.75 L 1.1 3 H .8 V 2.6 H .5 V 3 H 0"),
    ("Bottom Track Profile", "w H 3.25 V 1.25 H 3.1 V .15 H 1.75 V .9 H 1.6 V .15 H .15 V 1.5 H 0"),
    ("Head Jamb Profile", "w H 4.5 V 1.5 H 4 V .75 H 2.5 V 1.25 H 2.25 V .75 H .5 V 1.5 H 0"),
    ("Inset Sash", "w H 1.375 V .375 H 1 V 1.5 H .75 V 2 H 0"),
    ("SASH", "w H 1.375 V 1.75 S 1.05 2.05 V 2.25 H .7 V 1.8 H .4 V 2.25 H 0"),
    ("SASH", "w H 1.75 V 1.75 S 1.4 2.15 V 2.375 H .9 V 1.85 H .5 V 2.375 H 0"),
    ("Sash Profile 1", "w H 1.375 V 1.5 L .95 2 H 0"),
    ("Sill Profile", "i H 5.5 V .75 L 3.5 1.1 V 1.6 H 2.9 V 1.2 H 1.5 V 1.8 H 0"),
    ("Sill Profile 2", "i M 0 .5 L .5 0 H 5 V .25 H 5.2 V 0 H 6 V 1.25 L 2 2 V 2.5 H 0"),
    ("Top Sash", "w H 1.375 V 1.5 S 1.05 1.8 V 2 H .7 V 1.6 H .4 V 2 H 0"),
    ("Top Track Profile", "w flip H 3.25 V 2 H 3.1 V .15 H 1.75 V 1.6 H 1.6 V .15 H .15 V 2 H 0"),
    ("Top Track Profile 2", "w flip H 3.75 V 2 H 3.5 V .25 H 2.625 V 1.75 H 2.375 V .25 H 1.375 V 1.75 H 1.125 V .25 H .25 V 2 H 0"),
    ("Expandable Pleated Curtain", "w W .06 M 2 0 L 0 1.5 L 2 3 L 0 4.5 L 2 6 L 0 7.5 L 2 9 L 0 10.5 L 2 12"),
    ("Extendable Pleated Curtain (Molding)", "w W .06 M 3 0 L 0 3 L 3 6 L 0 9 L 3 12 L 0 15 L 3 18 L 0 21 L 3 24 L 0 27 L 3 30"),
    ("Rabs Curtain(Molding)", "w H .5 V 4 H .375 V 78 H .75 V 78.25 A .75 79.75 .5 V 80 P .375 82 V 84 H 0"),
    ("flat screen backing", "z H .5 V 2 L 1.5 3 V 17 L .5 18 V 20 H 0"),
    ("Eased Curb Ramp", "a H 12 V .1 L .6 6 H 0"),
    ("Brick Ledge 2", "a H 5.5 V 2 L 5 2.5 H 0"),
    ("Brick Ledge, Shallow", "a H 2 V 2 L 0 2.4"),
    ("Volute Buster", "r box 3 1.25 .3"),
    ("Volute Generator", "r H .5 V .2 P 1 .6 V .9 A .75 2.1 .7 P 0 1.6"),
    ("Emitter Molding", "l box 1 .125 0"),
    ("Rabs Add Light Molding", "l H .75 V .125 H .625 V .5 H .125 V .125 H 0"),
];

fn arc(out: &mut Vec<Point>, center: Point, r: Point, from: f64, to: f64, n: usize) {
    out.extend((0..=n).map(|i| {
        let a = from + (to - from) * i as f64 / n as f64;
        [center[0] + r[0] * a.cos(), center[1] + r[1] * a.sin()]
    }));
}

/// A quarter ellipse to `b` that leaves the last point level or upright.
fn quarter(out: &mut Vec<Point>, b: Point, level: bool, n: usize) {
    let a = *out.last().unwrap();
    for i in 1..=n {
        let t = PI / 2. * i as f64 / n as f64;
        let (fast, slow) = (t.sin(), 1. - t.cos());
        let (x, y) = if level { (fast, slow) } else { (slow, fast) };
        out.push([a[0] + (b[0] - a[0]) * x, a[1] + (b[1] - a[1]) * y]);
    }
}

/// Offset an open path to its left, with mitered corners, and close it.
fn thicken(path: &mut Vec<Point>, t: f64) {
    path.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
    let normals: Vec<Point> = path
        .windows(2)
        .map(|p| {
            let d = [p[1][0] - p[0][0], p[1][1] - p[0][1]];
            let len = d[0].hypot(d[1]);
            [-d[1] / len, d[0] / len]
        })
        .collect();
    for i in (0..path.len()).rev() {
        let a = normals[i.saturating_sub(1)];
        let b = normals[i.min(normals.len() - 1)];
        let scale = t / (1. + a[0] * b[0] + a[1] * b[1]);
        let p = path[i];
        path.push([p[0] + (a[0] + b[0]) * scale, p[1] + (a[1] + b[1]) * scale]);
    }
}

fn outline(design: &str) -> Vec<Point> {
    let mut words = design.split_ascii_whitespace().peekable();
    let flip = words.next_if_eq(&"flip").is_some();
    let back = words.next_if_eq(&"back").is_some();
    let mut out = Vec::new();
    let mut sheet = None;
    while let Some(word) = words.next() {
        let mut num = || -> f64 { words.next().unwrap().parse().unwrap() };
        if out.is_empty() && matches!(word, "L" | "H" | "V" | "Q" | "P" | "S" | "T" | "A") {
            out.push([0., 0.]);
        }
        let last = out.last().copied().unwrap_or_default();
        match word {
            "W" => sheet = Some(num()),
            "M" | "L" => out.push([num(), num()]),
            "H" => out.push([num(), last[1]]),
            "V" => out.push([last[0], num()]),
            "Q" | "P" => quarter(&mut out, [num(), num()], word == "Q", 5),
            "S" | "T" => {
                let end = [num(), num()];
                let mid = [(last[0] + end[0]) / 2., (last[1] + end[1]) / 2.];
                quarter(&mut out, mid, word == "T", 4);
                quarter(&mut out, end, word == "S", 4);
            }
            "A" => {
                let (end, bulge) = ([num(), num()], num());
                let d = [end[0] - last[0], end[1] - last[1]];
                let len = d[0].hypot(d[1]);
                for i in 1..=8 {
                    let a = PI * f64::from(i) / 8.;
                    let (along, side) = ((1. - a.cos()) / 2., bulge * a.sin() / len);
                    out.push([
                        last[0] + d[0] * along + d[1] * side,
                        last[1] + d[1] * along - d[0] * side,
                    ]);
                }
            }
            "box" => {
                let (w, h, r) = (num(), num(), num());
                let n = if r > 0. { 3 } else { 0 };
                for (i, c) in [[w - r, r], [w - r, h - r], [r, h - r], [r, r]]
                    .into_iter()
                    .enumerate()
                {
                    let a = (i as f64 - 1.) * PI / 2.;
                    if n == 0 {
                        out.push(c);
                    } else {
                        arc(&mut out, c, [r, r], a, a + PI / 2., n);
                    }
                }
            }
            "round" => {
                let (d, n) = (num(), num() as usize);
                arc(
                    &mut out,
                    [d / 2.; 2],
                    [d / 2.; 2],
                    -PI,
                    PI - TAU / n as f64,
                    n - 1,
                );
            }
            "tube" => {
                let (d, wall, n) = (num(), num(), num() as usize);
                let (r, inner) = (d / 2., d / 2. - wall);
                let half = 0.005;
                let (a, b) = ((half / r).asin(), (half / inner).asin());
                arc(&mut out, [r; 2], [r; 2], a - PI, PI - a, n);
                arc(&mut out, [r; 2], [inner; 2], PI - b, b - PI, n);
            }
            "stack" => {
                let (count, d, pitch, web, n) = (num() as i32, num(), num(), num(), num() as usize);
                let r = d / 2.;
                let gap = (web / d).asin();
                let edge = |last| if last { PI / 2. } else { PI / 2. - gap };
                for i in 0..count {
                    let c = [r, r + pitch * f64::from(i)];
                    arc(&mut out, c, [r; 2], -edge(i == 0), edge(i + 1 == count), n);
                }
                for i in (0..count).rev() {
                    let c = [r, r + pitch * f64::from(i)];
                    arc(
                        &mut out,
                        c,
                        [r; 2],
                        PI - edge(i + 1 == count),
                        PI + edge(i == 0),
                        n,
                    );
                }
            }
            "slats" => {
                let (count, depth, height) = (num() as i32, num(), num());
                let (pitch, backer, slope) = (num(), num(), num());
                out.push([0., 0.]);
                for i in 0..count {
                    let y = (height + pitch) * f64::from(i) + slope;
                    out.extend([
                        [backer, y],
                        [depth, y - slope],
                        [depth, y - slope + height],
                        [backer, y + height],
                    ]);
                }
                out.push([0., out.last().unwrap()[1]]);
            }
            _ => panic!("Unknown command {word}"),
        }
    }
    if let Some(t) = sheet {
        thicken(&mut out, t);
    }
    for p in &mut out {
        if back {
            p[0] = -p[0];
        }
        if flip {
            p[1] = -p[1];
        }
    }
    out
}

fn cross(a: Point, b: Point, c: Point) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Stand the section on the floor or hang it from the ceiling, flush to the
/// wall and counterclockwise. Returns its height and depth.
fn seat(points: &mut Vec<Point>, crown: bool) -> Point {
    let edge = |points: &[Point], axis: usize| {
        points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
            (lo.min(p[axis]), hi.max(p[axis]))
        })
    };
    let (left, _) = edge(points, 0);
    let (low, high) = edge(points, 1);
    let base = if crown { high } else { low };
    for p in points.iter_mut() {
        // Match the four decimals stored in the catalog. Avoid negative zero.
        *p = [p[0] - left, p[1] - base].map(|v| (v * 1e4).round() / 1e4 + 0.);
    }
    // Merge repeated and straight-line points, which have no ear to clip.
    while let Some(i) = (0..points.len()).find(|&i| {
        let n = points.len();
        cross(points[(i + n - 1) % n], points[i], points[(i + 1) % n]).abs() < 1e-7
    }) {
        points.remove(i);
    }
    let n = points.len();
    if (0..n)
        .map(|i| cross([0.; 2], points[i], points[(i + 1) % n]))
        .sum::<f64>()
        < 0.
    {
        points.reverse();
    }
    let (low, high) = edge(points, 1);
    [high - low, edge(points, 0).1]
}

/// Mirrors the end caps in src/moldings.rs. A section that cannot be fully
/// triangulated would leave a hole at every open end.
fn caps(points: &[Point]) -> usize {
    let mut ring = points.to_vec();
    let mut count = 0;
    while ring.len() >= 3 {
        let n = ring.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            cross(a, b, c) >= 1e-10
                && !(2..n - 1).any(|j| {
                    let q = ring[(i + j) % n];
                    cross(a, b, q) >= -1e-9 && cross(b, c, q) >= -1e-9 && cross(c, a, q) >= -1e-9
                })
        });
        let Some(i) = ear else { break };
        ring.remove(i);
        count += 1;
    }
    count
}

fn check(name: &str, points: &[Point], [size, depth]: Point) {
    let n = points.len();
    assert!((3..=64).contains(&n), "{name}: {n} points");
    assert!(
        (0.02..=120.).contains(&size) && (0.02..=60.).contains(&depth),
        "{name}: {size} x {depth}"
    );
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        for j in i + 2..n - usize::from(i == 0) {
            let (c, d) = (points[j], points[(j + 1) % n]);
            assert!(
                cross(a, b, c) * cross(a, b, d) >= -1e-12
                    || cross(c, d, a) * cross(c, d, b) >= -1e-12,
                "{name}: edges {i} and {j} cross"
            );
        }
    }
    assert_eq!(caps(points), n - 2, "{name}: cannot cap the section");
}

fn text(edit: &mut PlanEdit<'_>, key: &CStr, value: &str) {
    edit.set_text(key, &CString::new(value).unwrap());
}

/// The catalog compiler needs the written spelling of every number.
fn number(edit: &mut PlanEdit<'_>, key: &CStr, value: f64) {
    let value = (value * 1e4).round() / 1e4 + 0.;
    edit.replace(
        key,
        Owned::from_bytes(value.to_string().as_bytes()).unwrap(),
    );
}

fn profile(row: Row, design: &str) -> Owned {
    let (code, shape) = design.split_once(' ').unwrap();
    let (kind, folder, rate) = role(code);
    let mut points = outline(shape);
    let [size, depth] = seat(&mut points, kind == "crown");
    check(row.name, &points, [size, depth]);
    let mut result = Owned::empty_object();
    let mut edit = result.edit();
    text(&mut edit, c"id", &row.id());
    text(&mut edit, c"kind", kind);
    text(&mut edit, c"label", row.name);
    text(&mut edit, c"folder", folder);
    number(&mut edit, c"size", size);
    number(&mut edit, c"depth", depth);
    // The estimating curve of the other catalog profiles, to 5 cents a foot.
    let cost = 0.55 + (size * depth).powf(0.68) * 0.48 * rate;
    number(&mut edit, c"unitCost", (cost * 20.).round() / 20.);
    let mut ring = Owned::empty_array();
    for [x, y] in points {
        let mut point = Owned::empty_object();
        number(&mut point.edit(), c"x", x);
        number(&mut point.edit(), c"y", y);
        ring.edit().append_owned(point);
    }
    edit.replace(c"pts", ring);
    result
}

pub(super) fn extend(mut root: PlanEdit<'_>) {
    let mut trim = root.field(c"trim");
    let mut profiles = trim.field(c"profiles");
    let mut ids: HashSet<_> = profiles
        .view()
        .children()
        .map(|p| p.id().to_owned())
        .collect();
    let mut designs = DESIGNS.iter();
    for row in rows().filter(|row| row.kind == "Molding") {
        let &(name, design) = designs.next().expect("A molding has no design");
        assert_eq!(row.name, name, "Molding designs are out of order");
        let item = profile(row, design);
        assert!(
            ids.insert(item.view().id().to_owned()),
            "Repeated profile {}",
            row.id()
        );
        assert!(profiles.append_owned(item));
    }
    assert_eq!(designs.len(), 0, "Unused molding designs");
}
