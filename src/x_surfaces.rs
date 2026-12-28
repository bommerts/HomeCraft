//! Runtime activation for X18 surface, drafting style, and wall/railing presets.
//!
//! Handles three inventory kinds from `native/x18.tsv`:
//! - `Line Style`: configures `settings.cadDefaults` (stroke dash, color, weight,
//!   layer, arrowheads, and setback offset distance), updates any unlocked
//!   selected CAD shapes, and selects the CAD line or guide drawing tool when
//!   no matching shapes are selected.
//! - `Fill Pattern`: configures `settings.cadDefaults` fill and hatch metadata,
//!   updates unlocked selected closed CAD shapes (solid fill or vector hatch)
//!   and selected walls (wall hatching), and selects the CAD rectangle tool when
//!   nothing matching is selected.
//! - `Wall / Railing Type`: registers or updates layered `wallTypes` using stock
//!   materials and framing definitions, configures `settings` (`exteriorWallType`,
//!   `interiorWallType`, `ponyDefaults`, `stairs`, `site`) and session presets
//!   (`wall_preset`, `deck_preset`, `site_preset`), updates unlocked selected
//!   walls/railings/fences/retaining walls, and selects the corresponding native
//!   drawing tool when nothing matching is selected.
//!
//! Approximation limits:
//! - Line Style: HomeCraft natively supports five stroke styles (`solid`,
//!   `dashed`, `dotted`, `center`, `hidden`) with hex color, line weight, layer,
//!   arrowheads, and CAD offset distance. Inline text-in-line markers (such as
//!   `-CL-`, `-PL-`, `-SB-`, `-X-`, or pipe labels) and paper-scale-independent
//!   dash lengths are approximated through native dash types, scale-calibrated
//!   weights, semantic layers, colors, and setback `cadDefaults.offset` values.
//! - Fill Pattern: HomeCraft natively renders solid hex fills (`fill`) and
//!   single-axis parallel vector hatching (`hatchAngle` in radians,
//!   `hatchSpacing` in plan inches) on closed CAD shapes, plus three wall hatch
//!   modes (`diagonal`, `cross`, `dense`). Complex multi-directional tile,
//!   mosaic, gravel, or shingle `.pat` fills are approximated with representative
//!   vector hatch angles, spacings, ink/tint colors, and wall hatch settings.
//!   Macro-driven entries (`CMU Wall Grout Fill (Macro Driven)`,
//!   `Exterior Surface(Macro Driven)`, `Interior Drywall(Macro Driven)`) are
//!   applied as static architectural fill presets; no external macros or scripts
//!   are evaluated. Because `CadStyle::apply` in `src/cad.rs` currently copies
//!   `fill` (not `hatchAngle` or `hatchSpacing`) onto newly drawn shapes, hatched
//!   fill presets store both a light tint `fill` and `hatchAngle`/`hatchSpacing`
//!   in `cadDefaults` while applying direct vector `hatchAngle`/`hatchSpacing`
//!   (with `fill` unset) to selected closed CAD shapes.
//! - Wall / Railing Type: Layered assemblies map directly to native `wallTypes`
//!   and `ponyDefaults`. Railings map to HomeCraft's native railing styles
//!   (`balusters`, `open`, `middle`, `solid`, `glass`, `cable`, plus deck
//!   `metal` and `horizontal`), `WallPreset`, and `DeckPreset`. Decorative
//!   baluster silhouettes, arched/oval panels, porch column extensions/overhangs,
//!   and custom 30x30x30 girder footings are approximated through thickness,
//!   height, newel/baluster widths, spacing, and `postToBeam` settings. Fences
//!   and landscape retaining walls map to native `SITE_FENCE` and `SITE_RETAIN`
//!   defaults and tools.

use crate::inventory::Row;
use crate::*;
use std::f64::consts::PI;
use std::ffi::{CStr, CString};

const KIND_LINE_STYLE: &str = "Line Style";
const KIND_FILL_PATTERN: &str = "Fill Pattern";
const KIND_WALL_RAILING: &str = "Wall / Railing Type";

const PRESET_EXTERIOR: usize = 0;
const PRESET_INTERIOR: usize = 1;
const PRESET_PONY: usize = 5;
const PRESET_DECK_RAIL: usize = 9;
const PRESET_DRAW_RAILING: usize = 10;

const DECK_SLOT_DECK: usize = 0;
const DECK_SLOT_PORCH: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
struct LineStyleSpec {
    dash: &'static CStr,
    color: &'static CStr,
    weight: f64,
    layer: &'static CStr,
    arrow_start: &'static CStr,
    arrow_end: &'static CStr,
    arrow_size: Option<f64>,
    offset: Option<f64>,
    construction: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FillPatternSpec {
    clear: bool,
    color: &'static CStr,
    weight: f64,
    fill: Option<&'static CStr>,
    hatch: Option<(f64, f64)>,
    wall_hatch: Option<&'static CStr>,
    layer: Option<&'static CStr>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct WallLayerSpec {
    name: &'static CStr,
    thickness: f64,
    material: &'static CStr,
    role: &'static CStr,
    stud: Option<&'static CStr>,
    spacing: Option<f64>,
    insulation: bool,
}

impl WallLayerSpec {
    const fn standard(name: &'static CStr, thickness: f64, material: &'static CStr) -> Self {
        Self {
            name,
            thickness,
            material,
            role: c"standard",
            stud: None,
            spacing: None,
            insulation: false,
        }
    }

    const fn cladding(name: &'static CStr, thickness: f64, material: &'static CStr) -> Self {
        Self {
            name,
            thickness,
            material,
            role: c"cladding",
            stud: None,
            spacing: None,
            insulation: false,
        }
    }

    const fn air(name: &'static CStr, thickness: f64) -> Self {
        Self {
            name,
            thickness,
            material: c"default",
            role: c"air",
            stud: None,
            spacing: None,
            insulation: false,
        }
    }

    const fn framing(
        name: &'static CStr,
        thickness: f64,
        stud: &'static CStr,
        spacing: f64,
        insulation: bool,
    ) -> Self {
        Self {
            name,
            thickness,
            material: c"lumber-spf",
            role: c"framing",
            stud: Some(stud),
            spacing: Some(spacing),
            insulation,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct WallAssemblySpec {
    use_kind: &'static CStr,
    main: usize,
    layers: &'static [WallLayerSpec],
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PonySpec {
    upper: WallAssemblySpec,
    lower: WallAssemblySpec,
    split_height: f64,
    align: &'static CStr,
    cap: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct RailingPresetSpec {
    deck: bool,
    porch: bool,
    style: &'static CStr,
    edge: &'static CStr,
    height: f64,
    thickness: f64,
    post_to_beam: bool,
    newels: bool,
    newel_width: f64,
    newel_spacing: f64,
    baluster_spacing: f64,
    baluster_width: f64,
    update_stair_defaults: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FencePresetSpec {
    style: &'static CStr,
    height: f64,
    post_spacing: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum WallOrRailingSpec {
    LayeredWall {
        assembly: WallAssemblySpec,
        interior_tool: bool,
        height_override: f64,
    },
    PonyWall(PonySpec),
    Railing(RailingPresetSpec),
    SiteFence(FencePresetSpec),
    SiteRetaining {
        height: f64,
    },
}

// ---------------------------------------------------------------------------
// Static wall layer assemblies
// ---------------------------------------------------------------------------

const LAYERS_BATH_WET_WALL: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"Ceramic Tile", 0.375, c"tile-subway-white"),
    WallLayerSpec::standard(c"Cement Backer Board", 0.5, c"cement-board"),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, true),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_SHOWER_TILED_BOTH: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"Ceramic Tile", 0.375, c"tile-subway-white"),
    WallLayerSpec::standard(c"Cement Backer Board", 0.5, c"cement-board"),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, false),
    WallLayerSpec::standard(c"Cement Backer Board", 0.5, c"cement-board"),
    WallLayerSpec::standard(c"Ceramic Tile", 0.375, c"tile-subway-white"),
];

const LAYERS_CABINET_CHASE_24: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"Cabinet Finish Face", 0.75, c"cabinet-white"),
    WallLayerSpec::standard(c"Cabinet Box Core", 22.5, c"plywood"),
    WallLayerSpec::standard(c"Cabinet Back", 0.75, c"cabinet-white"),
];

const LAYERS_POOL_PLATFORM_6: &[WallLayerSpec] = &[WallLayerSpec::standard(
    c"6\" Reinforced Concrete",
    6.0,
    c"concrete",
)];

const LAYERS_POOL_TILE_ONE_SIDE: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"Pool Tile", 0.5, c"tile-white-12"),
    WallLayerSpec::standard(c"8\" Reinforced Concrete", 8.0, c"concrete"),
];

const LAYERS_POOL_TILE_TWO_SIDES: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"Pool Tile", 0.5, c"tile-white-12"),
    WallLayerSpec::standard(c"8\" Reinforced Concrete", 8.0, c"concrete"),
    WallLayerSpec::standard(c"Pool Tile", 0.5, c"tile-white-12"),
];

const LAYERS_EXISTING_BRICK_2X4: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"Existing Brick Veneer", 3.625, c"brick-tumbled"),
    WallLayerSpec::air(c"Air Gap", 1.0),
    WallLayerSpec::standard(c"Plywood Sheathing", 0.5, c"plywood"),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, false),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_BRICK_RED_6: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"Red Brick Veneer", 3.625, c"brick-red"),
    WallLayerSpec::air(c"Air Gap", 0.5),
    WallLayerSpec::standard(c"OSB Sheathing", 0.5, c"osb"),
    WallLayerSpec::framing(c"2x6 Studs", 5.5, c"2x6", 16.0, true),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_2X4_EXISTING_STUCCO_PLY: &[WallLayerSpec] = &[
    WallLayerSpec::cladding(c"Existing Stucco", 0.875, c"stucco-tan"),
    WallLayerSpec::standard(c"Plywood Sheathing", 0.5, c"plywood"),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, false),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_2X4_NEW_SIDING_CSWSP: &[WallLayerSpec] = &[
    WallLayerSpec::cladding(c"Lap Siding", 0.75, c"siding-lap-gray"),
    WallLayerSpec::standard(c"CS-WSP Sheathing", 0.5, c"osb"),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, true),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_2X4_NEW_SIDING_RIGID_CSWSP: &[WallLayerSpec] = &[
    WallLayerSpec::cladding(c"Lap Siding", 0.75, c"siding-lap-gray"),
    WallLayerSpec::standard(c"Rigid Foam Insulation", 1.0, c"default"),
    WallLayerSpec::standard(c"CS-WSP Sheathing", 0.5, c"osb"),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, true),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_2X4_NEW_STUCCO_CSWSP: &[WallLayerSpec] = &[
    WallLayerSpec::cladding(c"Stucco Finish", 0.875, c"stucco-white"),
    WallLayerSpec::standard(c"CS-WSP Sheathing", 0.5, c"osb"),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, true),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_2X4_NEW_STUCCO_RIGID_CSWSP: &[WallLayerSpec] = &[
    WallLayerSpec::cladding(c"Stucco Finish", 0.875, c"stucco-white"),
    WallLayerSpec::standard(c"Rigid Foam Insulation", 1.0, c"default"),
    WallLayerSpec::standard(c"CS-WSP Sheathing", 0.5, c"osb"),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, true),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_CMU_8_FURRED_2: &[WallLayerSpec] = &[
    WallLayerSpec::cladding(c"Exterior Stucco", 0.5, c"stucco-gray"),
    WallLayerSpec::standard(c"8\" CMU Block", 7.625, c"block-concrete"),
    WallLayerSpec::framing(c"2\" Interior Furring", 1.5, c"2x2", 16.0, true),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_CBS_BLOCK_STUCCO: &[WallLayerSpec] = &[
    WallLayerSpec::cladding(c"Stucco", 0.75, c"stucco-white"),
    WallLayerSpec::standard(c"8\" Concrete Block", 7.625, c"block-concrete"),
    WallLayerSpec::standard(c"Furring Strips", 0.75, c"lumber-spf"),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_FIRE_4: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"5/8\" Type X Gypsum", 0.625, c"drywall"),
    WallLayerSpec::standard(c"5/8\" Type X Gypsum", 0.625, c"drywall"),
    WallLayerSpec::framing(c"2x4 Fire-Rated Studs", 3.5, c"2x4", 16.0, true),
    WallLayerSpec::standard(c"5/8\" Type X Gypsum", 0.625, c"drywall"),
];

const LAYERS_FRAME_3_5: &[WallLayerSpec] = &[WallLayerSpec::framing(
    c"2x4 Framing",
    3.5,
    c"2x4",
    16.0,
    false,
)];

const LAYERS_ICF_CORE: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"Exterior ICF Foam", 2.5, c"default"),
    WallLayerSpec::standard(c"6\" Concrete Core", 6.0, c"concrete"),
    WallLayerSpec::standard(c"Interior ICF Foam", 2.5, c"default"),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_ICF_SIDING: &[WallLayerSpec] = &[
    WallLayerSpec::cladding(c"Lap Siding", 0.75, c"siding-lap-gray"),
    WallLayerSpec::standard(c"Exterior ICF Foam", 2.5, c"default"),
    WallLayerSpec::standard(c"6\" Concrete Core", 6.0, c"concrete"),
    WallLayerSpec::standard(c"Interior ICF Foam", 2.5, c"default"),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_ICF_STONE: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"Stone Veneer", 1.5, c"stone-ledgestone"),
    WallLayerSpec::standard(c"Exterior ICF Foam", 2.5, c"default"),
    WallLayerSpec::standard(c"6\" Concrete Core", 6.0, c"concrete"),
    WallLayerSpec::standard(c"Interior ICF Foam", 2.5, c"default"),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_ICF_STUCCO: &[WallLayerSpec] = &[
    WallLayerSpec::cladding(c"Stucco Finish", 0.75, c"stucco-white"),
    WallLayerSpec::standard(c"Exterior ICF Foam", 2.5, c"default"),
    WallLayerSpec::standard(c"6\" Concrete Core", 6.0, c"concrete"),
    WallLayerSpec::standard(c"Interior ICF Foam", 2.5, c"default"),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_SIDING_4: &[WallLayerSpec] = &[
    WallLayerSpec::cladding(c"Lap Siding", 0.75, c"siding-lap-white"),
    WallLayerSpec::standard(c"OSB Sheathing", 0.4375, c"osb"),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, true),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_BOARD_BATTEN_4: &[WallLayerSpec] = &[
    WallLayerSpec::cladding(c"Board and Batten", 0.75, c"siding-board-batten-white"),
    WallLayerSpec::standard(c"OSB Sheathing", 0.5, c"osb"),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, true),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_SIDING_6: &[WallLayerSpec] = &[
    WallLayerSpec::cladding(c"Lap Siding", 0.75, c"siding-lap-gray"),
    WallLayerSpec::standard(c"OSB Sheathing", 0.5, c"osb"),
    WallLayerSpec::framing(c"2x6 Studs", 5.5, c"2x6", 16.0, true),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_STONE_WAINSCOT: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"Stone Veneer", 1.5, c"stone-ledgestone"),
    WallLayerSpec::standard(c"OSB Sheathing", 0.5, c"osb"),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, true),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_CONCRETE_FURRED_LOWER: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"8\" Concrete Wall", 8.0, c"concrete"),
    WallLayerSpec::framing(c"2x2 Furring", 1.5, c"2x2", 16.0, true),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_CONCRETE_STEM_8: &[WallLayerSpec] = &[WallLayerSpec::standard(
    c"8\" Concrete Stem Wall",
    8.0,
    c"concrete",
)];

const LAYERS_STONE_RETAINING: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"Fieldstone Face", 2.0, c"stone-fieldstone"),
    WallLayerSpec::standard(c"8\" Concrete Core", 8.0, c"concrete"),
    WallLayerSpec::standard(c"Fieldstone Back", 2.0, c"stone-fieldstone"),
];

const LAYERS_STONE_WALL_3D: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"Ledgestone Face", 2.0, c"stone-ledgestone"),
    WallLayerSpec::standard(c"8\" CMU Core", 8.0, c"block-concrete"),
    WallLayerSpec::standard(c"Ledgestone Face", 2.0, c"stone-ledgestone"),
];

const LAYERS_INTERIOR_2X4_GYP: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, false),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_INTERIOR_6: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
    WallLayerSpec::framing(c"2x6 Studs", 5.5, c"2x6", 16.0, false),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_FURRING_WALL: &[WallLayerSpec] = &[
    WallLayerSpec::framing(c"2x2 Furring", 1.5, c"2x2", 16.0, false),
    WallLayerSpec::standard(c"1/2\" Drywall", 0.5, c"drywall"),
];

const LAYERS_GLASS_BLOCK: &[WallLayerSpec] = &[WallLayerSpec::standard(
    c"4\" Glass Block",
    3.875,
    c"glass-clear",
)];

const LAYERS_PARTY_WALL: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"5/8\" Type X Gypsum", 0.625, c"drywall"),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, true),
    WallLayerSpec::air(c"Acoustic Air Space", 1.0),
    WallLayerSpec::framing(c"2x4 Studs", 3.5, c"2x4", 16.0, true),
    WallLayerSpec::standard(c"5/8\" Type X Gypsum", 0.625, c"drywall"),
];

const LAYERS_SOUNDBARRIER: &[WallLayerSpec] = &[
    WallLayerSpec::standard(c"5/8\" Acoustic Gypsum", 0.625, c"drywall"),
    WallLayerSpec::standard(c"5/8\" Acoustic Gypsum", 0.625, c"drywall"),
    WallLayerSpec::framing(c"2x4 Insulated Studs", 3.5, c"2x4", 16.0, true),
    WallLayerSpec::air(c"Resilient Channel", 0.5),
    WallLayerSpec::standard(c"5/8\" Acoustic Gypsum", 0.625, c"drywall"),
];

// ---------------------------------------------------------------------------
// Parsing helpers
// ---------------------------------------------------------------------------

fn deg(degrees: f64) -> f64 {
    degrees * (PI / 180.0)
}

fn cstring_clean(text: &str) -> CString {
    let clean: Vec<u8> = text.bytes().filter(|&b| b != 0).collect();
    CString::new(clean).unwrap_or_default()
}

/// Extract a trailing foot dimension such as `-05'`, `-10'`, `-25'` in inches.
fn parse_setback_inches(name: &str) -> Option<f64> {
    let bytes = name.as_bytes();
    let quote = bytes.iter().rposition(|&b| b == b'\'')?;
    let mut start = quote;
    while start > 0 && bytes[start - 1].is_ascii_digit() {
        start -= 1;
    }
    if start == quote {
        return None;
    }
    let feet: f64 = name[start..quote].parse().ok()?;
    (feet > 0.0 && feet <= 500.0).then_some(feet * 12.0)
}

/// Scale factor based on folder or name scale notation (`1/16`, `1/8`, `1/4`, `1/40`).
fn scale_weight_factor(folder: &str, name: &str) -> f64 {
    let combined = format!("{folder} {name}").to_ascii_lowercase();
    if combined.contains("1 & 40") || combined.contains("1/40") {
        1.25
    } else if combined.contains("1 & 4\"") || combined.contains("1/4") {
        1.2
    } else if combined.contains("1 & 8\"") || combined.contains("1/8") {
        1.0
    } else if combined.contains("1 & 16\"") || combined.contains("1/16") {
        0.85
    } else {
        1.0
    }
}

/// Parse a leading or hyphenated inch dimension (e.g. `12" Column`, `-16`, `at 12"`).
fn parse_inch_dimension(name: &str) -> Option<f64> {
    let bytes = name.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'"' && i > 0 && bytes[i - 1].is_ascii_digit() {
            let mut start = i;
            while start > 0 && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.') {
                start -= 1;
            }
            if let Ok(val) = name[start..i].parse::<f64>() {
                if val > 0.0 && val <= 120.0 {
                    return Some(val);
                }
            }
        }
    }
    None
}

fn round_weight(value: f64) -> f64 {
    ((value * 8.0).round() / 8.0).clamp(0.25, 24.0)
}

// ---------------------------------------------------------------------------
// Resolvers for the 3 inventory kinds
// ---------------------------------------------------------------------------

fn resolve_line_style(row: Row) -> LineStyleSpec {
    let lower = row.name.to_ascii_lowercase();
    let scale = scale_weight_factor(row.folder, row.name);
    let setback = parse_setback_inches(row.name);

    let base = LineStyleSpec {
        dash: c"solid",
        color: c"#2b2a26",
        weight: round_weight(1.0 * scale),
        layer: c"cad",
        arrow_start: c"none",
        arrow_end: c"none",
        arrow_size: None,
        offset: setback,
        construction: false,
    };

    if lower.contains("eq cad block") {
        return LineStyleSpec {
            dash: c"solid",
            color: c"#334155",
            weight: 0.75,
            layer: c"cad",
            arrow_start: c"tick",
            arrow_end: c"tick",
            arrow_size: Some(6.0),
            ..base
        };
    }
    if lower.contains("blank-line") {
        return LineStyleSpec {
            dash: c"dotted",
            color: c"#cbd5e1",
            weight: 0.25,
            layer: c"cad-construction",
            construction: true,
            ..base
        };
    }
    if lower.contains("pipe") {
        return LineStyleSpec {
            dash: c"dashed",
            color: c"#0369a1",
            weight: round_weight(1.5 * scale),
            layer: c"plumbing",
            ..base
        };
    }
    if lower.contains("cold water") {
        return LineStyleSpec {
            dash: c"dashed",
            color: c"#0284c7",
            weight: 1.5,
            layer: c"plumbing",
            ..base
        };
    }
    if lower.contains("heat duct") {
        return LineStyleSpec {
            dash: c"dashed",
            color: c"#ea580c",
            weight: 1.75,
            layer: c"hvac",
            ..base
        };
    }
    if lower.contains("heat medium") {
        return LineStyleSpec {
            dash: c"dotted",
            color: c"#dc2626",
            weight: 1.25,
            layer: c"hvac",
            ..base
        };
    }
    if lower.contains("bwp") {
        return LineStyleSpec {
            dash: c"solid",
            color: c"#991b1b",
            weight: 3.0,
            layer: c"framing-lines",
            ..base
        };
    }
    if lower.contains("braced wall") {
        return LineStyleSpec {
            dash: c"dashed",
            color: c"#b91c1c",
            weight: 2.5,
            layer: c"framing-lines",
            ..base
        };
    }
    if lower.contains("path of travel") {
        return LineStyleSpec {
            dash: c"dashed",
            color: c"#0f766e",
            weight: 1.5,
            layer: c"annotations",
            arrow_end: c"arrow",
            arrow_size: Some(10.0),
            ..base
        };
    }
    if lower.contains("above and below") {
        return LineStyleSpec {
            dash: c"hidden",
            color: c"#64748b",
            weight: 0.75,
            layer: c"cad",
            ..base
        };
    }
    if lower.contains("perimeter of existing house") {
        return LineStyleSpec {
            dash: c"hidden",
            color: c"#475569",
            weight: 1.5,
            layer: c"cad",
            ..base
        };
    }
    if lower.contains("house perimeter") {
        return LineStyleSpec {
            dash: c"solid",
            color: c"#1f2937",
            weight: 2.25,
            layer: c"cad",
            ..base
        };
    }
    if lower.contains("lot perimeter") {
        return LineStyleSpec {
            dash: c"center",
            color: c"#111827",
            weight: 2.0,
            layer: c"site",
            ..base
        };
    }
    if lower.contains("perimeter") {
        return LineStyleSpec {
            dash: c"solid",
            color: c"#334155",
            weight: 1.75,
            layer: c"cad",
            ..base
        };
    }
    if lower.contains("terrain") {
        return LineStyleSpec {
            dash: c"dashed",
            color: c"#65a30d",
            weight: 1.0,
            layer: c"contours",
            ..base
        };
    }
    if lower.starts_with("cl-") || lower.contains("center-line") || lower.contains("centerline") {
        return LineStyleSpec {
            dash: c"center",
            color: c"#334155",
            weight: round_weight(0.625 * scale),
            layer: c"cad",
            ..base
        };
    }
    if lower.contains(" rr") {
        return LineStyleSpec {
            dash: c"center",
            color: c"#1e293b",
            weight: round_weight(2.0 * scale),
            layer: c"site",
            ..base
        };
    }
    if lower.starts_with("pl-") || lower.starts_with("pl ") || lower.contains("plot") {
        return LineStyleSpec {
            dash: c"center",
            color: c"#111827",
            weight: round_weight(1.75 * scale),
            layer: c"site",
            ..base
        };
    }
    if lower.starts_with("sb-") || lower.contains("setback") {
        return LineStyleSpec {
            dash: c"dashed",
            color: c"#b45309",
            weight: round_weight(1.125 * scale),
            layer: c"site",
            offset: setback,
            ..base
        };
    }
    if lower.starts_with("x-") {
        return LineStyleSpec {
            dash: c"dashed",
            color: c"#6b7280",
            weight: round_weight(0.875 * scale),
            layer: c"site",
            ..base
        };
    }
    base
}

fn resolve_fill_pattern(row: Row) -> FillPatternSpec {
    let lower = row.name.to_ascii_lowercase();
    if lower == "no fill" || lower.contains("no fill") {
        return FillPatternSpec {
            clear: true,
            color: c"#2b2a26",
            weight: 1.0,
            fill: None,
            hatch: None,
            wall_hatch: None,
            layer: None,
        };
    }
    if lower.contains("white fill") {
        return FillPatternSpec {
            clear: false,
            color: c"#2b2a26",
            weight: 0.75,
            fill: Some(c"#ffffff"),
            hatch: None,
            wall_hatch: None,
            layer: None,
        };
    }
    if lower.contains("cabinet section") {
        return FillPatternSpec {
            clear: false,
            color: c"#5c4632",
            weight: 0.75,
            fill: Some(c"#e9dcc9"),
            hatch: None,
            wall_hatch: None,
            layer: None,
        };
    }
    if lower.contains("cmu wall grout") {
        return FillPatternSpec {
            clear: false,
            color: c"#3f444a",
            weight: 1.0,
            fill: Some(c"#8e9399"),
            hatch: None,
            wall_hatch: Some(c"cross"),
            layer: None,
        };
    }
    if lower.contains("exterior surface") {
        return FillPatternSpec {
            clear: false,
            color: c"#475569",
            weight: 0.75,
            fill: Some(c"#d9d4cb"),
            hatch: None,
            wall_hatch: None,
            layer: None,
        };
    }
    if lower.contains("interior drywall") {
        return FillPatternSpec {
            clear: false,
            color: c"#6b7280",
            weight: 0.75,
            fill: Some(c"#f2f0ec"),
            hatch: None,
            wall_hatch: None,
            layer: None,
        };
    }
    if lower.contains("foundation rebar") {
        return FillPatternSpec {
            clear: false,
            color: c"#111827",
            weight: 1.25,
            fill: Some(c"#374151"),
            hatch: None,
            wall_hatch: Some(c"dense"),
            layer: None,
        };
    }
    if lower.contains("anchor bolt2") {
        return FillPatternSpec {
            clear: false,
            color: c"#1e293b",
            weight: 1.0,
            fill: Some(c"#64748b"),
            hatch: None,
            wall_hatch: Some(c"dense"),
            layer: None,
        };
    }
    if lower.contains("anchor bolt") {
        return FillPatternSpec {
            clear: false,
            color: c"#334155",
            weight: 1.0,
            fill: Some(c"#94a3b8"),
            hatch: None,
            wall_hatch: Some(c"dense"),
            layer: None,
        };
    }
    if lower.contains("hardware plate") {
        return FillPatternSpec {
            clear: false,
            color: c"#1e293b",
            weight: 1.0,
            fill: Some(c"#6b7280"),
            hatch: None,
            wall_hatch: Some(c"dense"),
            layer: None,
        };
    }
    if lower.contains("hardware fill") {
        return FillPatternSpec {
            clear: false,
            color: c"#1f2937",
            weight: 1.0,
            fill: Some(c"#78828c"),
            hatch: None,
            wall_hatch: Some(c"dense"),
            layer: None,
        };
    }
    if lower.contains("sandringham") {
        return FillPatternSpec {
            clear: false,
            color: c"#7a5c3a",
            weight: 0.75,
            fill: Some(c"#dfcfb5"),
            hatch: Some((deg(45.0), 4.0)),
            wall_hatch: Some(c"diagonal"),
            layer: None,
        };
    }
    if lower.contains("stucco") {
        return FillPatternSpec {
            clear: false,
            color: c"#6e675b",
            weight: 0.5,
            fill: Some(c"#e7e1d5"),
            hatch: Some((deg(30.0), 1.5)),
            wall_hatch: Some(c"dense"),
            layer: None,
        };
    }
    if lower.contains("1/4") && lower.contains("hatch") {
        return FillPatternSpec {
            clear: false,
            color: c"#334155",
            weight: 0.75,
            fill: Some(c"#f0f0ed"),
            hatch: Some((deg(45.0), 3.0)),
            wall_hatch: Some(c"diagonal"),
            layer: None,
        };
    }
    if lower.contains("angle grid") {
        return FillPatternSpec {
            clear: false,
            color: c"#334155",
            weight: 0.75,
            fill: Some(c"#e8edf2"),
            hatch: Some((deg(45.0), 6.0)),
            wall_hatch: Some(c"cross"),
            layer: None,
        };
    }
    if lower.contains("angle hatch") {
        return FillPatternSpec {
            clear: false,
            color: c"#374151",
            weight: 0.75,
            fill: Some(c"#eceef0"),
            hatch: Some((deg(45.0), 4.0)),
            wall_hatch: Some(c"diagonal"),
            layer: None,
        };
    }
    if lower.contains("concrete fill below grade") {
        return FillPatternSpec {
            clear: false,
            color: c"#4b5563",
            weight: 0.75,
            fill: Some(c"#cfd4d9"),
            hatch: Some((deg(45.0), 3.0)),
            wall_hatch: Some(c"cross"),
            layer: None,
        };
    }
    if lower.contains("concrete") {
        return FillPatternSpec {
            clear: false,
            color: c"#52525b",
            weight: 0.75,
            fill: Some(c"#d8dce0"),
            hatch: Some((deg(60.0), 2.5)),
            wall_hatch: Some(c"dense"),
            layer: None,
        };
    }
    if lower.contains("earth") {
        return FillPatternSpec {
            clear: false,
            color: c"#6b4f35",
            weight: 0.75,
            fill: Some(c"#d6c7b2"),
            hatch: Some((deg(45.0), 4.5)),
            wall_hatch: Some(c"cross"),
            layer: None,
        };
    }
    if lower.contains("grade fill") {
        return FillPatternSpec {
            clear: false,
            color: c"#5c462e",
            weight: 0.75,
            fill: Some(c"#cfc0a8"),
            hatch: Some((deg(135.0), 3.5)),
            wall_hatch: Some(c"diagonal"),
            layer: None,
        };
    }
    if lower.contains("slab gravel") || lower.contains("gravel") {
        return FillPatternSpec {
            clear: false,
            color: c"#57534e",
            weight: 0.75,
            fill: Some(c"#c8c4bc"),
            hatch: Some((deg(120.0), 2.0)),
            wall_hatch: Some(c"dense"),
            layer: None,
        };
    }
    if lower.contains("plant fill") {
        return FillPatternSpec {
            clear: false,
            color: c"#3f6b32",
            weight: 0.75,
            fill: Some(c"#cde0c3"),
            hatch: Some((deg(30.0), 4.0)),
            wall_hatch: Some(c"diagonal"),
            layer: Some(c"plants"),
        };
    }
    if lower.contains("plywood") {
        return FillPatternSpec {
            clear: false,
            color: c"#8a6232",
            weight: 0.75,
            fill: Some(c"#e6cfa8"),
            hatch: Some((deg(0.0), 1.25)),
            wall_hatch: Some(c"dense"),
            layer: None,
        };
    }
    if lower.contains("wood pt bottom plate") {
        return FillPatternSpec {
            clear: false,
            color: c"#3f5228",
            weight: 0.75,
            fill: Some(c"#b9c69e"),
            hatch: Some((deg(135.0), 2.0)),
            wall_hatch: Some(c"cross"),
            layer: None,
        };
    }
    if lower.contains("wood pt") {
        return FillPatternSpec {
            clear: false,
            color: c"#4d6135",
            weight: 0.75,
            fill: Some(c"#c5cfb0"),
            hatch: Some((deg(45.0), 2.5)),
            wall_hatch: Some(c"diagonal"),
            layer: None,
        };
    }
    if lower.contains("wood wall framing") {
        return FillPatternSpec {
            clear: false,
            color: c"#8c6239",
            weight: 0.75,
            fill: Some(c"#ebd9bd"),
            hatch: Some((deg(45.0), 3.5)),
            wall_hatch: Some(c"diagonal"),
            layer: None,
        };
    }
    if lower.contains("jolie gold") {
        return FillPatternSpec {
            clear: false,
            color: c"#9a7b2c",
            weight: 0.75,
            fill: Some(c"#e8d7a8"),
            hatch: Some((deg(60.0), 3.0)),
            wall_hatch: Some(c"cross"),
            layer: None,
        };
    }
    if lower.contains("marazzi") || lower.contains("sapphire") {
        return FillPatternSpec {
            clear: false,
            color: c"#2b5b84",
            weight: 0.75,
            fill: Some(c"#bfd3e3"),
            hatch: Some((deg(0.0), 6.0)),
            wall_hatch: Some(c"diagonal"),
            layer: None,
        };
    }
    if lower.contains("marble copper") {
        return FillPatternSpec {
            clear: false,
            color: c"#9a5b3c",
            weight: 0.75,
            fill: Some(c"#ede7df"),
            hatch: Some((deg(45.0), 6.0)),
            wall_hatch: Some(c"cross"),
            layer: None,
        };
    }
    if lower.contains("praiano") {
        return FillPatternSpec {
            clear: false,
            color: c"#3c6278",
            weight: 0.75,
            fill: Some(c"#d8e2e8"),
            hatch: Some((deg(45.0), 5.0)),
            wall_hatch: Some(c"cross"),
            layer: None,
        };
    }
    if lower.contains("teramoda") {
        return FillPatternSpec {
            clear: false,
            color: c"#8c4a2f",
            weight: 0.75,
            fill: Some(c"#dfc4b0"),
            hatch: Some((deg(0.0), 4.5)),
            wall_hatch: Some(c"diagonal"),
            layer: None,
        };
    }
    if lower.contains("annica") {
        return FillPatternSpec {
            clear: false,
            color: c"#6b5e50",
            weight: 0.75,
            fill: Some(c"#e5ded4"),
            hatch: Some((deg(45.0), 4.0)),
            wall_hatch: Some(c"cross"),
            layer: None,
        };
    }
    if lower.contains("arabesque") {
        return FillPatternSpec {
            clear: false,
            color: c"#4b6475",
            weight: 0.75,
            fill: Some(c"#e2e8ec"),
            hatch: Some((deg(60.0), 3.5)),
            wall_hatch: Some(c"cross"),
            layer: None,
        };
    }
    if lower.contains("comp shingle") {
        return FillPatternSpec {
            clear: false,
            color: c"#3f444c",
            weight: 0.75,
            fill: Some(c"#b8bcc2"),
            hatch: Some((deg(0.0), 5.0)),
            wall_hatch: Some(c"diagonal"),
            layer: None,
        };
    }
    if lower.contains("shake shingle") {
        return FillPatternSpec {
            clear: false,
            color: c"#785633",
            weight: 0.75,
            fill: Some(c"#d4be9e"),
            hatch: Some((deg(0.0), 7.0)),
            wall_hatch: Some(c"diagonal"),
            layer: None,
        };
    }
    if lower.contains("zellige") {
        return FillPatternSpec {
            clear: false,
            color: c"#4a6b65",
            weight: 0.75,
            fill: Some(c"#dde6e3"),
            hatch: Some((deg(0.0), 4.0)),
            wall_hatch: Some(c"cross"),
            layer: None,
        };
    }
    if lower.contains("mosaic") {
        return FillPatternSpec {
            clear: false,
            color: c"#1f2937",
            weight: 0.75,
            fill: Some(c"#e2e4e6"),
            hatch: Some((deg(45.0), 1.5)),
            wall_hatch: Some(c"cross"),
            layer: None,
        };
    }
    FillPatternSpec {
        clear: false,
        color: c"#4b5563",
        weight: 0.75,
        fill: Some(c"#ecebe6"),
        hatch: Some((deg(45.0), 6.0)),
        wall_hatch: Some(c"diagonal"),
        layer: None,
    }
}

fn resolve_wall_or_railing(row: Row) -> WallOrRailingSpec {
    let lower = row.name.to_ascii_lowercase();
    let folder = row.folder.to_ascii_lowercase();

    // 1. Commercial bath stall partitions
    if lower.contains("stall partition pilaster") {
        return WallOrRailingSpec::Railing(RailingPresetSpec {
            deck: false,
            porch: false,
            style: c"solid",
            edge: c"railing",
            height: 82.0,
            thickness: 2.0,
            post_to_beam: false,
            newels: true,
            newel_width: 6.0,
            newel_spacing: 36.0,
            baluster_spacing: 4.0,
            baluster_width: 1.25,
            update_stair_defaults: false,
        });
    }
    if lower.contains("stall partition") {
        return WallOrRailingSpec::Railing(RailingPresetSpec {
            deck: false,
            porch: false,
            style: c"solid",
            edge: c"railing",
            height: 70.0,
            thickness: 1.5,
            post_to_beam: false,
            newels: true,
            newel_width: 2.0,
            newel_spacing: 60.0,
            baluster_spacing: 4.0,
            baluster_width: 1.25,
            update_stair_defaults: false,
        });
    }

    // 2. Bath and shower walls
    if lower.contains("shower curb") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"interior",
                main: 2,
                layers: LAYERS_SHOWER_TILED_BOTH,
            },
            interior_tool: true,
            height_override: 6.0,
        };
    }
    if lower.contains("shower half wall") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"interior",
                main: 2,
                layers: LAYERS_SHOWER_TILED_BOTH,
            },
            interior_tool: true,
            height_override: 42.0,
        };
    }
    if lower.contains("bath wall") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"interior",
                main: 2,
                layers: LAYERS_BATH_WET_WALL,
            },
            interior_tool: true,
            height_override: 0.0,
        };
    }

    // 3. Kitchen cabinet generator chase wall
    if lower.contains("cabinet generator") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"interior",
                main: 1,
                layers: LAYERS_CABINET_CHASE_24,
            },
            interior_tool: true,
            height_override: 34.5,
        };
    }

    // 4. Site fences and landscape retaining walls
    if lower.contains("rabs retaining wall") {
        return WallOrRailingSpec::SiteRetaining { height: 36.0 };
    }
    if lower.contains("bender board") {
        return WallOrRailingSpec::SiteFence(FencePresetSpec {
            style: c"horizontal",
            height: 12.0,
            post_spacing: 48.0,
        });
    }
    if lower.contains("hampton court") {
        return WallOrRailingSpec::SiteFence(FencePresetSpec {
            style: c"wrought-iron",
            height: 60.0,
            post_spacing: 96.0,
        });
    }
    if lower.contains("fence with post footings") {
        return WallOrRailingSpec::SiteFence(FencePresetSpec {
            style: c"privacy",
            height: 72.0,
            post_spacing: 72.0,
        });
    }
    if lower.contains("brighton belle") {
        return WallOrRailingSpec::SiteFence(FencePresetSpec {
            style: c"privacy",
            height: 72.0,
            post_spacing: 96.0,
        });
    }
    if lower.contains("redwood ridge fence") {
        return WallOrRailingSpec::SiteFence(FencePresetSpec {
            style: c"horizontal",
            height: 72.0,
            post_spacing: 72.0,
        });
    }

    // 5. Pool walls
    if lower.contains("pool platform") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"foundation",
                main: 0,
                layers: LAYERS_POOL_PLATFORM_6,
            },
            interior_tool: false,
            height_override: 36.0,
        };
    }
    if lower.contains("pool") && lower.contains("two sides") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"foundation",
                main: 1,
                layers: LAYERS_POOL_TILE_TWO_SIDES,
            },
            interior_tool: false,
            height_override: 60.0,
        };
    }
    if lower.contains("pool") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"foundation",
                main: 1,
                layers: LAYERS_POOL_TILE_ONE_SIDE,
            },
            interior_tool: false,
            height_override: 60.0,
        };
    }

    // 6. Pony walls
    if lower.contains("pony wall") && lower.contains("board and batten") {
        let split = parse_inch_dimension(row.name).unwrap_or(12.0);
        return WallOrRailingSpec::PonyWall(PonySpec {
            upper: WallAssemblySpec {
                use_kind: c"exterior",
                main: 2,
                layers: LAYERS_BOARD_BATTEN_4,
            },
            lower: WallAssemblySpec {
                use_kind: c"exterior",
                main: 2,
                layers: LAYERS_STONE_WAINSCOT,
            },
            split_height: split,
            align: c"main-inside",
            cap: true,
        });
    }
    if lower.contains("pony wall") {
        return WallOrRailingSpec::PonyWall(PonySpec {
            upper: WallAssemblySpec {
                use_kind: c"exterior",
                main: 2,
                layers: LAYERS_SIDING_6,
            },
            lower: WallAssemblySpec {
                use_kind: c"foundation",
                main: 0,
                layers: LAYERS_CONCRETE_FURRED_LOWER,
            },
            split_height: 48.0,
            align: c"main-inside",
            cap: true,
        });
    }

    // 7. Parapet and solid stucco railings
    if folder.contains("parapet") || lower.contains("railing, 2x4 existing stucco") {
        return WallOrRailingSpec::Railing(RailingPresetSpec {
            deck: false,
            porch: false,
            style: c"solid",
            edge: c"railing",
            height: 42.0,
            thickness: 5.375,
            post_to_beam: false,
            newels: false,
            newel_width: 5.375,
            newel_spacing: 0.0,
            baluster_spacing: 4.0,
            baluster_width: 1.25,
            update_stair_defaults: false,
        });
    }
    if lower.contains("railing, stucco-6") {
        return WallOrRailingSpec::Railing(RailingPresetSpec {
            deck: false,
            porch: false,
            style: c"solid",
            edge: c"railing",
            height: 42.0,
            thickness: 7.25,
            post_to_beam: false,
            newels: false,
            newel_width: 7.25,
            newel_spacing: 0.0,
            baluster_spacing: 4.0,
            baluster_width: 1.25,
            update_stair_defaults: false,
        });
    }

    // 8. Porch columns and porch railings
    if folder.contains("railings-porches") || lower.contains("porch") {
        let is_open = !lower.contains("porch railing")
            && !lower.contains("brick")
            && !lower.ends_with("_2")
            && !lower.ends_with("_3");
        let thickness = if lower.contains("stone support") {
            18.0
        } else if lower.contains("-16") {
            16.0
        } else if lower.contains("porch-12") {
            12.0
        } else if let Some(col) = parse_inch_dimension(row.name) {
            col.clamp(3.5, 24.0)
        } else if lower.contains("porch extension") {
            6.0
        } else {
            5.5
        };
        let post_spacing = if thickness >= 16.0 {
            120.0
        } else if thickness >= 15.0 {
            108.0
        } else if thickness >= 12.0 {
            96.0
        } else {
            72.0
        };
        return WallOrRailingSpec::Railing(RailingPresetSpec {
            deck: true,
            porch: true,
            style: c"balusters",
            edge: if is_open { c"open" } else { c"railing" },
            height: 36.0,
            thickness,
            post_to_beam: true,
            newels: true,
            newel_width: thickness,
            newel_spacing: post_spacing,
            baluster_spacing: 4.0,
            baluster_width: 1.25,
            update_stair_defaults: false,
        });
    }

    // 9. Deck edges and deck railings
    if lower == "deck edge" {
        return WallOrRailingSpec::Railing(RailingPresetSpec {
            deck: true,
            porch: false,
            style: c"balusters",
            edge: c"open",
            height: 36.0,
            thickness: 1.5,
            post_to_beam: false,
            newels: false,
            newel_width: 3.5,
            newel_spacing: 72.0,
            baluster_spacing: 4.0,
            baluster_width: 1.25,
            update_stair_defaults: false,
        });
    }
    if folder.contains("railings-deck")
        || lower.contains("deck railing")
        || lower.contains("post to beam")
    {
        let post_to_beam = lower.contains("post to beam") || lower.contains("girder");
        let (style, edge, height, thickness, post_spacing) = if lower.contains("cable") {
            (c"cable", c"railing", 36.0, 3.5, 72.0)
        } else if lower.contains("round metal") {
            (c"metal", c"railing", 36.0, 5.5, 84.0)
        } else if lower.contains("outboard") {
            (c"metal", c"railing", 42.0, 2.5, 72.0)
        } else if lower.contains("girder") || lower.contains("30x30x30") {
            (c"balusters", c"open", 36.0, 6.0, 120.0)
        } else if lower.contains("somerset") {
            (c"balusters", c"railing", 38.0, 4.0, 72.0)
        } else if post_to_beam {
            (c"balusters", c"railing", 36.0, 5.5, 96.0)
        } else {
            (c"balusters", c"railing", 36.0, 3.5, 72.0)
        };
        return WallOrRailingSpec::Railing(RailingPresetSpec {
            deck: true,
            porch: false,
            style,
            edge,
            height,
            thickness,
            post_to_beam,
            newels: true,
            newel_width: thickness.max(3.5),
            newel_spacing: post_spacing,
            baluster_spacing: 4.0,
            baluster_width: if style == c"metal" { 0.75 } else { 1.25 },
            update_stair_defaults: false,
        });
    }

    // 10. Column generator railing and interior/stair railings
    if lower.contains("column generator") {
        return WallOrRailingSpec::Railing(RailingPresetSpec {
            deck: false,
            porch: false,
            style: c"open",
            edge: c"railing",
            height: 96.0,
            thickness: 8.0,
            post_to_beam: false,
            newels: true,
            newel_width: 8.0,
            newel_spacing: 96.0,
            baluster_spacing: 4.0,
            baluster_width: 1.25,
            update_stair_defaults: false,
        });
    }
    if folder.contains("railings-interior")
        || lower.contains("railing")
        || lower.contains("spindle")
        || lower.contains("cable rail")
    {
        let (style, height, thickness, newel_width, baluster_spacing, baluster_width) =
            if lower.contains("glass") {
                (c"glass", 42.0, 2.5, 2.5, 4.0, 0.75)
            } else if lower.contains("cable") {
                (c"cable", 36.0, 3.0, 3.0, 4.0, 0.75)
            } else if lower.contains("interior-4") {
                (c"solid", 36.0, 4.5, 4.5, 4.0, 1.25)
            } else if lower.contains("avalon") {
                (c"middle", 38.0, 3.5, 4.0, 4.0, 1.0)
            } else if lower.contains("ovulare") {
                (c"middle", 36.0, 3.0, 3.5, 4.0, 0.75)
            } else if lower.contains("redwood ridge") {
                (c"middle", 36.0, 4.0, 4.0, 4.0, 1.25)
            } else if lower.contains("spindle") {
                (c"balusters", 36.0, 3.25, 3.5, 3.5, 1.25)
            } else if lower.contains("gatsby") {
                (c"balusters", 38.0, 3.5, 4.5, 4.0, 1.0)
            } else if lower.contains("twin peaks") {
                (c"balusters", 38.0, 4.0, 5.0, 4.0, 1.5)
            } else if lower.contains("atlanta") {
                (c"balusters", 36.0, 3.5, 4.5, 4.0, 1.25)
            } else if lower.contains("arches") {
                (c"balusters", 36.0, 3.5, 4.0, 4.0, 1.0)
            } else if lower.contains("railing_2") {
                (c"balusters", 36.0, 4.0, 4.0, 4.0, 1.25)
            } else {
                (c"balusters", 36.0, 3.5, 3.5, 4.0, 1.25)
            };
        return WallOrRailingSpec::Railing(RailingPresetSpec {
            deck: false,
            porch: false,
            style,
            edge: c"railing",
            height,
            thickness,
            post_to_beam: false,
            newels: true,
            newel_width,
            newel_spacing: 72.0,
            baluster_spacing,
            baluster_width,
            update_stair_defaults: true,
        });
    }

    // 11. Architectural layered wall types (exterior, interior, foundation, stone)
    if lower.contains("stem wall") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"foundation",
                main: 0,
                layers: LAYERS_CONCRETE_STEM_8,
            },
            interior_tool: false,
            height_override: 36.0,
        };
    }
    if lower.contains("stone retaining") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"foundation",
                main: 1,
                layers: LAYERS_STONE_RETAINING,
            },
            interior_tool: false,
            height_override: 42.0,
        };
    }
    if lower.contains("stone wall 3d") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 1,
                layers: LAYERS_STONE_WALL_3D,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("existing brick") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 3,
                layers: LAYERS_EXISTING_BRICK_2X4,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("brick red-6") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 3,
                layers: LAYERS_BRICK_RED_6,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("existing stucco") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 2,
                layers: LAYERS_2X4_EXISTING_STUCCO_PLY,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("siding") && lower.contains("rigid") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 3,
                layers: LAYERS_2X4_NEW_SIDING_RIGID_CSWSP,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("siding") && lower.contains("cs-wsp") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 2,
                layers: LAYERS_2X4_NEW_SIDING_CSWSP,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("stucco") && lower.contains("rigid") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 3,
                layers: LAYERS_2X4_NEW_STUCCO_RIGID_CSWSP,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("stucco") && lower.contains("cs-wsp") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 2,
                layers: LAYERS_2X4_NEW_STUCCO_CSWSP,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("cmu") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 1,
                layers: LAYERS_CMU_8_FURRED_2,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("cbs") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 1,
                layers: LAYERS_CBS_BLOCK_STUCCO,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("fire-4") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 2,
                layers: LAYERS_FIRE_4,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("frame-3 1/2") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 0,
                layers: LAYERS_FRAME_3_5,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("icf-siding") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 2,
                layers: LAYERS_ICF_SIDING,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("icf-stone") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 2,
                layers: LAYERS_ICF_STONE,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("icf-stucco") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 2,
                layers: LAYERS_ICF_STUCCO,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("icf") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 1,
                layers: LAYERS_ICF_CORE,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("siding-4") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"exterior",
                main: 2,
                layers: LAYERS_SIDING_4,
            },
            interior_tool: false,
            height_override: 0.0,
        };
    }
    if lower.contains("glass block") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"interior",
                main: 0,
                layers: LAYERS_GLASS_BLOCK,
            },
            interior_tool: true,
            height_override: 0.0,
        };
    }
    if lower.contains("party wall") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"interior",
                main: 1,
                layers: LAYERS_PARTY_WALL,
            },
            interior_tool: true,
            height_override: 0.0,
        };
    }
    if lower.contains("soundbarrier") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"interior",
                main: 2,
                layers: LAYERS_SOUNDBARRIER,
            },
            interior_tool: true,
            height_override: 0.0,
        };
    }
    if lower.contains("furring") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"interior",
                main: 0,
                layers: LAYERS_FURRING_WALL,
            },
            interior_tool: true,
            height_override: 0.0,
        };
    }
    if lower.contains("interior-6") {
        return WallOrRailingSpec::LayeredWall {
            assembly: WallAssemblySpec {
                use_kind: c"interior",
                main: 1,
                layers: LAYERS_INTERIOR_6,
            },
            interior_tool: true,
            height_override: 0.0,
        };
    }
    WallOrRailingSpec::LayeredWall {
        assembly: WallAssemblySpec {
            use_kind: c"interior",
            main: 1,
            layers: LAYERS_INTERIOR_2X4_GYP,
        },
        interior_tool: true,
        height_override: 0.0,
    }
}

// ---------------------------------------------------------------------------
// Plan mutation helpers (undoable and save/load safe)
// ---------------------------------------------------------------------------

fn is_closed_cad_shape(shape: PlanRef<'_>) -> bool {
    shape.flag(c"closed") || matches!(shape.text(c"kind").to_bytes(), b"circle" | b"ellipse")
}

fn is_layered_wall_row(wall: PlanRef<'_>) -> bool {
    wall.has(c"a")
        && wall.has(c"thickness")
        && !matches!(
            wall.text(c"kind").to_bytes(),
            b"divider" | b"railing" | b"deck-railing" | b"slab-footing"
        )
}

fn apply_line_style(
    lib: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    spec: LineStyleSpec,
    selection: &[*mut Json],
) -> (bool, usize) {
    let before = drawing.view().stamp(0);
    {
        let mut settings = drawing.ensure_object(c"settings");
        let mut defaults = settings.ensure_object(c"cadDefaults");
        defaults.set_text(c"dash", spec.dash);
        defaults.set_text(c"color", spec.color);
        defaults.set_number(c"weight", spec.weight);
        defaults.set_text(c"layer", spec.layer);
        defaults.set_text(c"arrowStart", spec.arrow_start);
        defaults.set_text(c"arrowEnd", spec.arrow_end);
        if let Some(size) = spec.arrow_size {
            defaults.set_number(c"arrowSize", size);
        }
        if let Some(offset) = spec.offset {
            defaults.set_number(c"offset", offset);
        }
    }
    let mut updated = 0;
    for &identity in selection {
        let Some((group, index, item)) = stored_entity(drawing.view(), identity) else {
            continue;
        };
        if group != c"cadShapes" || group_locked(lib, drawing.view(), group, item) {
            continue;
        }
        let open_line = !is_closed_cad_shape(item) && !item.is(c"kind", c"point");
        let mut group_rows = drawing.field(c"cadShapes");
        let mut shape = group_rows.at(index);
        shape.set_text(c"dash", spec.dash);
        shape.set_text(c"color", spec.color);
        shape.set_number(c"weight", spec.weight);
        shape.set_text(c"layer", spec.layer);
        if open_line {
            if spec.arrow_start == c"none" {
                shape.unset(c"arrowStart");
            } else {
                shape.set_text(c"arrowStart", spec.arrow_start);
            }
            if spec.arrow_end == c"none" {
                shape.unset(c"arrowEnd");
            } else {
                shape.set_text(c"arrowEnd", spec.arrow_end);
            }
        }
        updated += 1;
    }
    (drawing.view().stamp(0) != before, updated)
}

fn apply_fill_pattern(
    lib: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    spec: FillPatternSpec,
    selection: &[*mut Json],
) -> (bool, usize) {
    let before = drawing.view().stamp(0);
    {
        let mut settings = drawing.ensure_object(c"settings");
        let mut defaults = settings.ensure_object(c"cadDefaults");
        defaults.set_text(c"color", spec.color);
        defaults.set_number(c"weight", spec.weight);
        defaults.set_text(c"dash", c"solid");
        if let Some(layer) = spec.layer {
            defaults.set_text(c"layer", layer);
        }
        if spec.clear {
            defaults.unset(c"fill");
            defaults.unset(c"hatchAngle");
            defaults.unset(c"hatchSpacing");
        } else {
            if let Some(hex) = spec.fill {
                defaults.set_text(c"fill", hex);
            } else {
                defaults.unset(c"fill");
            }
            if let Some((angle, spacing)) = spec.hatch {
                defaults.set_number(c"hatchAngle", angle);
                defaults.set_number(c"hatchSpacing", spacing);
            } else {
                defaults.unset(c"hatchAngle");
                defaults.unset(c"hatchSpacing");
            }
        }
    }
    let mut updated = 0;
    for &identity in selection {
        let Some((group, index, item)) = stored_entity(drawing.view(), identity) else {
            continue;
        };
        if group_locked(lib, drawing.view(), group, item) {
            continue;
        }
        if group == c"cadShapes" && is_closed_cad_shape(item) {
            let mut group_rows = drawing.field(c"cadShapes");
            let mut shape = group_rows.at(index);
            if spec.clear {
                shape.unset(c"fill");
                shape.unset(c"hatchAngle");
                shape.unset(c"hatchSpacing");
            } else if let Some((angle, spacing)) = spec.hatch {
                shape.set_text(c"color", spec.color);
                shape.set_number(c"weight", spec.weight);
                shape.set_text(c"dash", c"solid");
                shape.unset(c"fill");
                shape.set_number(c"hatchAngle", angle);
                shape.set_number(c"hatchSpacing", spacing);
            } else if let Some(hex) = spec.fill {
                shape.set_text(c"color", spec.color);
                shape.set_number(c"weight", spec.weight);
                shape.set_text(c"fill", hex);
                shape.unset(c"hatchAngle");
                shape.unset(c"hatchSpacing");
            }
            if let Some(layer) = spec.layer {
                shape.set_text(c"layer", layer);
            }
            updated += 1;
        } else if group == c"walls" && !item.is(c"kind", c"divider") {
            let mut group_rows = drawing.field(c"walls");
            let mut wall = group_rows.at(index);
            if spec.clear {
                wall.unset(c"hatch");
                updated += 1;
            } else if let Some(hatch) = spec.wall_hatch {
                wall.set_text(c"hatch", hatch);
                updated += 1;
            } else if !wall.view().text(c"hatch").is_empty() {
                wall.unset(c"hatch");
                updated += 1;
            }
        }
    }
    (drawing.view().stamp(0) != before, updated)
}

fn build_wall_type_json(id: &CStr, name: &CStr, assembly: &WallAssemblySpec) -> json::Owned {
    let mut owned = json::Owned::empty_object();
    let mut row = owned.edit();
    row.set_text(c"id", id);
    row.set_text(c"name", name);
    let mut layers = row.require_array(c"layers");
    for spec in assembly.layers {
        let mut layer = layers.append_object();
        layer.set_text(c"name", spec.name);
        layer.set_number(c"thickness", spec.thickness);
        layer.set_text(c"material", spec.material);
        layer.set_text(c"role", spec.role);
        if spec.role == c"framing" {
            if let Some(stud) = spec.stud {
                layer.set_text(c"stud", stud);
            }
            if let Some(spacing) = spec.spacing {
                layer.set_number(c"spacing", spacing);
            }
            if spec.insulation {
                layer.set_flag(c"insulation", true);
            }
        }
    }
    row.set_number(c"main", assembly.main as f64);
    row.set_text(c"use", assembly.use_kind);
    owned
}

fn upsert_wall_type(
    mut drawing: PlanEdit<'_>,
    id: &CStr,
    name: &CStr,
    assembly: &WallAssemblySpec,
) -> Option<i32> {
    let built = build_wall_type_json(id, name, assembly);
    let mut types = drawing.require_array(c"wallTypes");
    if let Some(existing) = types.view().id_index(id) {
        if !types.view().at(existing).same_value(built.view()) {
            let _ = types.exchange(existing, built);
        }
        return Some(existing);
    }
    if types.view().count() >= MAX_WALL_TYPES {
        return None;
    }
    if types.append_owned(built) {
        Some(types.view().count() - 1)
    } else {
        None
    }
}

fn deck_compatible_style(style: &CStr) -> &'static CStr {
    match style.to_bytes() {
        b"metal" => c"metal",
        b"cable" => c"cable",
        b"glass" => c"glass",
        b"horizontal" | b"middle" => c"horizontal",
        _ => c"balusters",
    }
}

fn interior_compatible_style(style: &CStr) -> &'static CStr {
    match style.to_bytes() {
        b"open" => c"open",
        b"middle" | b"horizontal" => c"middle",
        b"solid" => c"solid",
        b"glass" => c"glass",
        b"cable" => c"cable",
        _ => c"balusters",
    }
}

fn apply_wall_or_railing(
    lib: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    row: Row,
    spec: &WallOrRailingSpec,
    selection: &[*mut Json],
) -> (bool, usize) {
    let before = drawing.view().stamp(0);
    let mut updated = 0;

    match *spec {
        WallOrRailingSpec::LayeredWall {
            assembly,
            interior_tool,
            height_override,
        } => {
            let type_id = cstring_clean(&row.id());
            let type_name = cstring_clean(&row.label());
            if let Some(target_idx) =
                upsert_wall_type(drawing.reborrow(), &type_id, &type_name, &assembly)
            {
                let width = wall_width(drawing.view().field(c"wallTypes").at(target_idx));
                {
                    let mut settings = drawing.ensure_object(c"settings");
                    if interior_tool {
                        settings.set_text(c"interiorWallType", &type_id);
                        settings.set_number(c"interiorWallThickness", width);
                    } else {
                        settings.set_text(c"exteriorWallType", &type_id);
                        settings.set_number(c"exteriorWallThickness", width);
                    }
                }
                let unlocked_walls: Vec<*mut Json> = selection
                    .iter()
                    .copied()
                    .filter(|&id| {
                        stored_entity(drawing.view(), id).is_some_and(|(group, _, item)| {
                            group == c"walls"
                                && is_layered_wall_row(item)
                                && !group_locked(lib, drawing.view(), group, item)
                        })
                    })
                    .collect();
                if !unlocked_walls.is_empty() {
                    let _ = assign_wall_type(
                        lib,
                        drawing.reborrow(),
                        target_idx,
                        unlocked_walls.iter().copied(),
                    );
                    if height_override > 0.0 {
                        for identity in &unlocked_walls {
                            if let Some((_, index, _)) = stored_entity(drawing.view(), *identity) {
                                drawing
                                    .field(c"walls")
                                    .at(index)
                                    .set_number(c"height", height_override);
                            }
                        }
                    }
                    updated = unlocked_walls.len();
                }
            }
        }
        WallOrRailingSpec::PonyWall(pony) => {
            let upper_id = cstring_clean(&row.id());
            let upper_name = cstring_clean(&row.label());
            let lower_id = cstring_clean(&format!("{}-lower", row.id()));
            let lower_name = cstring_clean(&format!("{} (Lower)", row.label()));
            let upper_idx =
                upsert_wall_type(drawing.reborrow(), &upper_id, &upper_name, &pony.upper);
            let lower_idx =
                upsert_wall_type(drawing.reborrow(), &lower_id, &lower_name, &pony.lower);
            if let (Some(u_idx), Some(_)) = (upper_idx, lower_idx) {
                let width = wall_width(drawing.view().field(c"wallTypes").at(u_idx));
                {
                    let mut settings = drawing.ensure_object(c"settings");
                    settings.set_text(c"exteriorWallType", &upper_id);
                    settings.set_number(c"exteriorWallThickness", width);
                    let mut pd = settings.ensure_object(c"ponyDefaults");
                    pd.set_text(c"lowerTypeId", &lower_id);
                    pd.set_number(c"height", pony.split_height);
                    pd.set_text(c"align", pony.align);
                    pd.set_flag(c"cap", pony.cap);
                }
                let unlocked_walls: Vec<*mut Json> = selection
                    .iter()
                    .copied()
                    .filter(|&id| {
                        stored_entity(drawing.view(), id).is_some_and(|(group, _, item)| {
                            group == c"walls"
                                && is_layered_wall_row(item)
                                && !group_locked(lib, drawing.view(), group, item)
                        })
                    })
                    .collect();
                if !unlocked_walls.is_empty() {
                    let _ = assign_wall_type(
                        lib,
                        drawing.reborrow(),
                        u_idx,
                        unlocked_walls.iter().copied(),
                    );
                    for identity in &unlocked_walls {
                        if let Some((_, index, _)) = stored_entity(drawing.view(), *identity) {
                            let mut group_rows = drawing.field(c"walls");
                            let mut wall = group_rows.at(index);
                            let mut p = wall.ensure_object(c"pony");
                            p.set_text(c"lowerTypeId", &lower_id);
                            p.set_number(c"height", pony.split_height);
                            p.set_text(c"align", pony.align);
                            p.set_flag(c"cap", pony.cap);
                        }
                    }
                    updated = unlocked_walls.len();
                }
            }
        }
        WallOrRailingSpec::Railing(rail) => {
            if !rail.deck && rail.update_stair_defaults {
                let mut settings = drawing.ensure_object(c"settings");
                let mut stairs = settings.ensure_object(c"stairs");
                stairs.set_text(c"railStyle", interior_compatible_style(rail.style));
                stairs.set_number(c"railHeight", rail.height);
            }
            for &identity in selection {
                let Some((group, index, item)) = stored_entity(drawing.view(), identity) else {
                    continue;
                };
                if group != c"walls" || group_locked(lib, drawing.view(), group, item) {
                    continue;
                }
                let kind = item.text(c"kind");
                if kind == c"deck-railing" {
                    let mut group_rows = drawing.field(c"walls");
                    let mut wall = group_rows.at(index);
                    wall.set_number(c"height", rail.height);
                    wall.set_number(c"thickness", rail.thickness);
                    let mut dr = wall.ensure_object(c"deckRail");
                    dr.set_text(c"edge", rail.edge);
                    dr.set_text(c"style", deck_compatible_style(rail.style));
                    dr.set_number(c"postSpacing", rail.newel_spacing.max(24.0));
                    if rail.post_to_beam {
                        dr.set_flag(c"postToBeam", true);
                    } else {
                        dr.unset(c"postToBeam");
                    }
                    updated += 1;
                } else if kind == c"railing" {
                    let mut group_rows = drawing.field(c"walls");
                    let mut wall = group_rows.at(index);
                    wall.set_number(c"height", rail.height);
                    wall.set_number(c"thickness", rail.thickness);
                    wall.set_text(c"railStyle", interior_compatible_style(rail.style));
                    wall.set_flag(c"newels", rail.newels);
                    wall.set_number(c"newelWidth", rail.newel_width.clamp(1.0, 24.0));
                    wall.set_number(c"newelSpacing", rail.newel_spacing);
                    wall.set_number(c"balusterSpacing", rail.baluster_spacing);
                    wall.set_number(c"balusterWidth", rail.baluster_width);
                    updated += 1;
                }
            }
        }
        WallOrRailingSpec::SiteFence(fence) => {
            {
                let mut settings = drawing.ensure_object(c"settings");
                let mut site = settings.ensure_object(c"site");
                site.set_text(c"fenceStyle", fence.style);
                site.set_number(c"fenceHeight", fence.height);
                site.set_number(c"postSpacing", fence.post_spacing);
            }
            for &identity in selection {
                let Some((group, index, item)) = stored_entity(drawing.view(), identity) else {
                    continue;
                };
                if group != c"fences" || group_locked(lib, drawing.view(), group, item) {
                    continue;
                }
                let mut group_rows = drawing.field(c"fences");
                let mut row_edit = group_rows.at(index);
                row_edit.set_text(c"style", fence.style);
                row_edit.set_number(c"height", fence.height);
                row_edit.set_number(c"postSpacing", fence.post_spacing);
                updated += 1;
            }
        }
        WallOrRailingSpec::SiteRetaining { height } => {
            {
                let mut settings = drawing.ensure_object(c"settings");
                let mut site = settings.ensure_object(c"site");
                site.set_number(c"terrainWallHeight", height);
            }
            for &identity in selection {
                let Some((group, index, item)) = stored_entity(drawing.view(), identity) else {
                    continue;
                };
                if group != c"terrainWalls"
                    || !item.is(c"kind", c"retaining")
                    || group_locked(lib, drawing.view(), group, item)
                {
                    continue;
                }
                drawing
                    .field(c"terrainWalls")
                    .at(index)
                    .set_number(c"height", height);
                updated += 1;
            }
        }
    }

    (drawing.view().stamp(0) != before, updated)
}

fn apply_session_wall_preset(editor: &App, spec: &WallOrRailingSpec) {
    let presets = editor.wall_preset.as_array_of_cells();
    match *spec {
        WallOrRailingSpec::LayeredWall {
            interior_tool,
            height_override,
            ..
        } => {
            let slot = if interior_tool {
                PRESET_INTERIOR
            } else {
                PRESET_EXTERIOR
            };
            presets[slot].set(WallPreset {
                width: 0.0,
                height: height_override,
                kind: 0,
                style: [0; 32],
            });
        }
        WallOrRailingSpec::PonyWall(_) => {
            presets[PRESET_PONY].set(WallPreset::default());
        }
        WallOrRailingSpec::Railing(rail) => {
            if rail.deck {
                let deck_style = deck_compatible_style(rail.style);
                presets[PRESET_DECK_RAIL].set(WallPreset {
                    width: rail.thickness,
                    height: rail.height,
                    kind: 0,
                    style: fixed_text(deck_style),
                });
                let deck_slot = if rail.porch {
                    DECK_SLOT_PORCH
                } else {
                    DECK_SLOT_DECK
                };
                let cell = &editor.deck_preset.as_array_of_cells()[deck_slot];
                let mut next = cell.get();
                next.style = fixed_text(deck_style);
                next.edges = fixed_text(rail.edge);
                next.rail = rail.height;
                cell.set(next);
            } else {
                let rail_style = interior_compatible_style(rail.style);
                presets[PRESET_DRAW_RAILING].set(WallPreset {
                    width: rail.thickness,
                    height: rail.height,
                    kind: 0,
                    style: fixed_text(rail_style),
                });
            }
        }
        WallOrRailingSpec::SiteFence(fence) => {
            let mut next = editor.site_preset.get();
            next.style = fixed_text(fence.style);
            next.height = fence.height;
            editor.site_preset.set(next);
        }
        WallOrRailingSpec::SiteRetaining { .. } => {}
    }
}

/// # Safety
/// Must be called on the editor thread with a live plan (or null, which returns
/// false) and no active borrows into the plan or selection.
pub(crate) unsafe fn activate(row: Row) -> bool {
    if !matches!(
        row.kind,
        KIND_LINE_STYLE | KIND_FILL_PATTERN | KIND_WALL_RAILING
    ) {
        return false;
    }
    if !on_editor_thread() || editor_busy() {
        return false;
    }
    let active_plan = plan();
    if active_plan.is_null() {
        return false;
    }

    let selection: Vec<*mut Json> = (0..selection_count()).map(|i| selected_at(i)).collect();
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };

    enum NextTool {
        None,
        Line,
        Guide,
        Rect,
        ExteriorWall,
        InteriorWall,
        PonyWall,
        DeckRail,
        DrawRailing,
        SiteFence,
        SiteRetain,
    }

    let (plan_changed, updated, next_tool, action_prefix) = match row.kind {
        KIND_LINE_STYLE => {
            let spec = resolve_line_style(row);
            let (modified, count) =
                unsafe { apply_line_style(lib, PlanEdit::from_raw(active_plan), spec, &selection) };
            let tool = if count > 0 {
                NextTool::None
            } else if spec.construction {
                NextTool::Guide
            } else {
                NextTool::Line
            };
            (modified, count, tool, "Line style")
        }
        KIND_FILL_PATTERN => {
            let spec = resolve_fill_pattern(row);
            let (modified, count) = unsafe {
                apply_fill_pattern(lib, PlanEdit::from_raw(active_plan), spec, &selection)
            };
            let tool = if count > 0 {
                NextTool::None
            } else {
                NextTool::Rect
            };
            (modified, count, tool, "Fill pattern")
        }
        KIND_WALL_RAILING => {
            let spec = resolve_wall_or_railing(row);
            let (modified, count) = unsafe {
                apply_wall_or_railing(lib, PlanEdit::from_raw(active_plan), row, &spec, &selection)
            };
            apply_session_wall_preset(&app(), &spec);
            let tool = if count > 0 {
                NextTool::None
            } else {
                match spec {
                    WallOrRailingSpec::LayeredWall { interior_tool, .. } => {
                        if interior_tool {
                            NextTool::InteriorWall
                        } else {
                            NextTool::ExteriorWall
                        }
                    }
                    WallOrRailingSpec::PonyWall(_) => NextTool::PonyWall,
                    WallOrRailingSpec::Railing(r) => {
                        if r.deck {
                            NextTool::DeckRail
                        } else {
                            NextTool::DrawRailing
                        }
                    }
                    WallOrRailingSpec::SiteFence(_) => NextTool::SiteFence,
                    WallOrRailingSpec::SiteRetaining { .. } => NextTool::SiteRetain,
                }
            };
            (modified, count, tool, "Wall type")
        }
        _ => return false,
    };

    if plan_changed {
        let label = cstring_clean(&format!("{action_prefix}: {}", row.label()));
        app().action.set(fixed_text(&label));
        if app().doc.get().current_step().is_some() {
            unsafe { changed(true) };
        } else {
            unsafe {
                normalize_cad(plan());
                repair_wall_types(
                    PlanRef::from_raw(scene_library().data),
                    PlanEdit::from_raw(plan()),
                    false,
                    false,
                );
            }
        }
    }

    if updated == 0 {
        unsafe {
            match next_tool {
                NextTool::None => {}
                NextTool::Line => set_tool(LINE_TOOL),
                NextTool::Guide => {
                    begin_variant(LINE_TOOL, CAD_GUIDE, Some(json::Owned::empty_object()))
                }
                NextTool::Rect => set_tool(RECT_TOOL),
                NextTool::ExteriorWall => set_tool(EXTERIOR),
                NextTool::InteriorWall => set_tool(INTERIOR),
                NextTool::PonyWall => {
                    let _ = wall_command(PONY_WALL);
                }
                NextTool::DeckRail => {
                    let _ = deck_command(DECK_RAIL);
                }
                NextTool::DrawRailing => {
                    let _ = stair_command(DRAW_RAILING);
                }
                NextTool::SiteFence => {
                    let _ = site_command(SITE_FENCE);
                }
                NextTool::SiteRetain => {
                    let _ = site_command(SITE_RETAIN);
                }
            }
        }
    }

    unsafe {
        dock_refresh(true);
        update_ui();
        redraw();
        status();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::rows;

    fn is_hex_color(value: &CStr) -> bool {
        let b = value.to_bytes();
        b.len() == 7 && b[0] == b'#' && b[1..].iter().all(|c| c.is_ascii_hexdigit())
    }

    fn find_row(kind: &str, name: &str) -> Row {
        rows()
            .find(|r| r.kind == kind && r.name == name)
            .unwrap_or_else(|| panic!("missing inventory row {kind}: {name}"))
    }

    fn base_plan() -> json::Owned {
        json::Owned::from_bytes(
            br#"{
                "version": 1,
                "levels": [{"id": "floor-1", "name": "Floor 1", "elevation": 0, "height": 96}],
                "settings": {"exteriorWallThickness": 6, "interiorWallThickness": 4.5},
                "wallTypes": [],
                "walls": [],
                "cadShapes": []
            }"#,
        )
        .unwrap()
    }

    struct TestEditorDoc {
        doc: Document,
        view: i32,
        level: i32,
        tool: i32,
        variant: i32,
        wall_preset: [WallPreset; 12],
        deck_preset: [DeckPreset; 3],
        site_preset: AppPart0,
        action: [i8; 128],
    }

    impl TestEditorDoc {
        unsafe fn install(drawing: json::Owned) -> Self {
            let editor = app();
            let saved = Self {
                doc: editor.doc.replace(unsafe { zeroed() }),
                view: editor.view.replace(PLAN_VIEW),
                level: editor.level.replace(0),
                tool: editor.tool.get(),
                variant: editor.variant.get(),
                wall_preset: editor.wall_preset.get(),
                deck_preset: editor.deck_preset.get(),
                site_preset: editor.site_preset.get(),
                action: editor.action.get(),
            };
            editor.clear_selection();
            let loaded = unsafe { load_drawing(editor.doc.as_ptr(), drawing) };
            assert!(loaded, "failed to load test drawing");
            saved
        }
    }

    impl Drop for TestEditorDoc {
        fn drop(&mut self) {
            let editor = app();
            editor.clear_selection();
            unsafe { release_doc(editor.doc.as_ptr()) };
            editor.doc.set(self.doc);
            editor.view.set(self.view);
            editor.level.set(self.level);
            editor.tool.set(self.tool);
            editor.variant.set(self.variant);
            editor.wall_preset.set(self.wall_preset);
            editor.deck_preset.set(self.deck_preset);
            editor.site_preset.set(self.site_preset);
            editor.action.set(self.action);
        }
    }

    #[test]
    fn every_inventory_surface_row_resolves_to_valid_native_spec() {
        let mut line_count = 0;
        let mut fill_count = 0;
        let mut wall_count = 0;
        let mut setback_offsets = 0;

        for row in rows() {
            match row.kind {
                KIND_LINE_STYLE => {
                    line_count += 1;
                    let s = resolve_line_style(row);
                    assert!(matches!(
                        s.dash.to_bytes(),
                        b"solid" | b"dashed" | b"dotted" | b"center" | b"hidden"
                    ));
                    assert!(is_hex_color(s.color));
                    assert!((0.25..=24.0).contains(&s.weight));
                    assert!(!s.layer.is_empty());
                    assert!(matches!(
                        s.arrow_start.to_bytes(),
                        b"none" | b"arrow" | b"open" | b"dot" | b"tick"
                    ));
                    assert!(matches!(
                        s.arrow_end.to_bytes(),
                        b"none" | b"arrow" | b"open" | b"dot" | b"tick"
                    ));
                    if let Some(off) = s.offset {
                        assert!((60.0..=300.0).contains(&off));
                        setback_offsets += 1;
                    }
                }
                KIND_FILL_PATTERN => {
                    fill_count += 1;
                    let f = resolve_fill_pattern(row);
                    assert!(is_hex_color(f.color));
                    assert!((0.25..=24.0).contains(&f.weight));
                    if let Some(hex) = f.fill {
                        assert!(is_hex_color(hex));
                    }
                    if let Some((angle, spacing)) = f.hatch {
                        assert!(angle.is_finite());
                        assert!(spacing > 0.0 && spacing <= 24.0);
                    }
                    if let Some(wh) = f.wall_hatch {
                        assert!(matches!(wh.to_bytes(), b"diagonal" | b"cross" | b"dense"));
                    }
                    if row.name.eq_ignore_ascii_case("no fill") {
                        assert!(f.clear);
                        assert!(f.fill.is_none());
                        assert!(f.hatch.is_none());
                    }
                }
                KIND_WALL_RAILING => {
                    wall_count += 1;
                    match resolve_wall_or_railing(row) {
                        WallOrRailingSpec::LayeredWall {
                            assembly,
                            height_override,
                            ..
                        } => {
                            assert!(matches!(
                                assembly.use_kind.to_bytes(),
                                b"interior" | b"exterior" | b"foundation" | b"railing" | b"other"
                            ));
                            assert!(!assembly.layers.is_empty());
                            assert!(assembly.main < assembly.layers.len());
                            assert!(height_override >= 0.0);
                            for l in assembly.layers {
                                assert!(l.thickness > 0.0);
                                assert!(!l.name.is_empty());
                                assert!(!l.material.is_empty());
                                assert!(matches!(
                                    l.role.to_bytes(),
                                    b"standard" | b"cladding" | b"framing" | b"air"
                                ));
                            }
                        }
                        WallOrRailingSpec::PonyWall(pony) => {
                            assert!(pony.split_height > 0.0);
                            assert!(pony.upper.main < pony.upper.layers.len());
                            assert!(pony.lower.main < pony.lower.layers.len());
                        }
                        WallOrRailingSpec::Railing(r) => {
                            assert!(r.height > 0.0 && r.thickness > 0.0);
                            assert!(matches!(
                                deck_compatible_style(r.style).to_bytes(),
                                b"balusters" | b"metal" | b"cable" | b"glass" | b"horizontal"
                            ));
                            assert!(matches!(
                                interior_compatible_style(r.style).to_bytes(),
                                b"balusters" | b"open" | b"middle" | b"solid" | b"glass" | b"cable"
                            ));
                            assert!(matches!(r.edge.to_bytes(), b"railing" | b"open"));
                        }
                        WallOrRailingSpec::SiteFence(f) => {
                            assert!(f.height >= 12.0 && f.post_spacing >= 24.0);
                            assert!(matches!(
                                f.style.to_bytes(),
                                b"picket"
                                    | b"privacy"
                                    | b"split-rail"
                                    | b"chain-link"
                                    | b"wrought-iron"
                                    | b"horizontal"
                            ));
                        }
                        WallOrRailingSpec::SiteRetaining { height } => {
                            assert!(height > 0.0);
                        }
                    }
                }
                _ => {}
            }
        }

        assert_eq!(line_count, 43);
        assert_eq!(fill_count, 38);
        assert_eq!(wall_count, 86);
        assert_eq!(setback_offsets, 11);
    }

    #[test]
    fn line_style_configures_cad_defaults_and_updates_unlocked_shapes() {
        let mut drawing = json::Owned::from_bytes(
            br#"{
                "levels": [{"id": "floor-1"}],
                "layerLocks": {"site": true},
                "cadShapes": [
                    {"id": "c1", "levelId": "floor-1", "kind": "line", "layer": "cad", "pts": [{"x": 0, "y": 0}, {"x": 48, "y": 0}]},
                    {"id": "c2", "levelId": "floor-1", "kind": "line", "layer": "site", "pts": [{"x": 0, "y": 12}, {"x": 48, "y": 12}]}
                ]
            }"#,
        )
        .unwrap();
        let c1 = drawing.view().field(c"cadShapes").at(0).as_ptr().cast_mut();
        let c2 = drawing.view().field(c"cadShapes").at(1).as_ptr().cast_mut();

        let sb15 = resolve_line_style(find_row(KIND_LINE_STYLE, "SB-1/8-15'"));
        assert_eq!(sb15.offset, Some(180.0));
        let (changed, updated) =
            apply_line_style(PlanRef::empty(), drawing.edit(), sb15, &[c1, c2]);
        assert!(changed);
        assert_eq!(updated, 1);

        let cad_defs = drawing.view().settings().field(c"cadDefaults");
        assert_eq!(cad_defs.text(c"dash"), c"dashed");
        assert_eq!(cad_defs.text(c"layer"), c"site");
        assert_eq!(cad_defs.num(c"offset"), 180.0);
        assert_eq!(
            drawing.view().field(c"cadShapes").at(0).text(c"dash"),
            c"dashed"
        );
        assert_eq!(drawing.view().field(c"cadShapes").at(1).text(c"dash"), c"");

        let travel = resolve_line_style(find_row(KIND_LINE_STYLE, "Path of Travel-Line Style"));
        let (changed_again, _) = apply_line_style(PlanRef::empty(), drawing.edit(), travel, &[]);
        assert!(changed_again);
        let pts = json::Owned::from_bytes(br#"[{"x":0,"y":0},{"x":24,"y":0}]"#).unwrap();
        let created = unsafe {
            cad_create(
                drawing.as_mut_ptr(),
                c"floor-1".as_ptr().cast_mut(),
                c"line".as_ptr().cast_mut(),
                pts.as_ptr().cast_mut(),
                false,
            )
        };
        assert!(!created.is_null());
        let created_ref = unsafe { PlanRef::from_raw(created) };
        assert_eq!(created_ref.text(c"dash"), c"dashed");
        assert_eq!(created_ref.text(c"arrowEnd"), c"arrow");
        assert_eq!(created_ref.text(c"layer"), c"annotations");
    }

    #[test]
    fn fill_pattern_applies_hatch_solid_and_clear_to_cad_and_walls() {
        let mut drawing = json::Owned::from_bytes(
            br#"{
                "levels": [{"id": "floor-1"}],
                "walls": [
                    {"id": "w1", "levelId": "floor-1", "a": {"x": 0, "y": 0}, "b": {"x": 120, "y": 0}, "thickness": 6}
                ],
                "cadShapes": [
                    {"id": "box1", "levelId": "floor-1", "kind": "polyline", "closed": true, "pts": [{"x": 0, "y": 0}, {"x": 24, "y": 0}, {"x": 24, "y": 24}, {"x": 0, "y": 24}]},
                    {"id": "line1", "levelId": "floor-1", "kind": "line", "pts": [{"x": 0, "y": 0}, {"x": 24, "y": 0}]}
                ]
            }"#,
        )
        .unwrap();
        let w1 = drawing.view().field(c"walls").at(0).as_ptr().cast_mut();
        let box1 = drawing.view().field(c"cadShapes").at(0).as_ptr().cast_mut();
        let line1 = drawing.view().field(c"cadShapes").at(1).as_ptr().cast_mut();

        let concrete =
            resolve_fill_pattern(find_row(KIND_FILL_PATTERN, "Concrete Fill Below Grade"));
        let (changed, updated) = apply_fill_pattern(
            PlanRef::empty(),
            drawing.edit(),
            concrete,
            &[w1, box1, line1],
        );
        assert!(changed);
        assert_eq!(updated, 2);
        let box_ref = drawing.view().field(c"cadShapes").at(0);
        assert!(box_ref.text(c"fill").is_empty());
        assert_eq!(box_ref.num(c"hatchSpacing"), 3.0);
        assert!((box_ref.num(c"hatchAngle") - deg(45.0)).abs() < 1e-9);
        assert!(drawing
            .view()
            .field(c"cadShapes")
            .at(1)
            .text(c"fill")
            .is_empty());
        assert_eq!(
            drawing.view().field(c"walls").at(0).text(c"hatch"),
            c"cross"
        );

        let white = resolve_fill_pattern(find_row(KIND_FILL_PATTERN, "White Fill"));
        let (changed, _) = apply_fill_pattern(PlanRef::empty(), drawing.edit(), white, &[box1]);
        assert!(changed);
        let box_ref = drawing.view().field(c"cadShapes").at(0);
        assert_eq!(box_ref.text(c"fill"), c"#ffffff");
        assert!(!box_ref.has(c"hatchSpacing"));

        let no_fill = resolve_fill_pattern(find_row(KIND_FILL_PATTERN, "No FIll"));
        let (changed, updated) =
            apply_fill_pattern(PlanRef::empty(), drawing.edit(), no_fill, &[w1, box1]);
        assert!(changed);
        assert_eq!(updated, 2);
        assert!(!drawing.view().field(c"cadShapes").at(0).has(c"fill"));
        assert!(!drawing.view().field(c"walls").at(0).has(c"hatch"));
        assert!(!drawing.view().settings().field(c"cadDefaults").has(c"fill"));
    }

    #[test]
    fn wall_types_pony_walls_and_save_load_round_trip() {
        let mut drawing = base_plan();

        let siding_row = find_row(KIND_WALL_RAILING, "Wall, 2x4 new siding o/rigid o/cs-wsp");
        let siding_spec = resolve_wall_or_railing(siding_row);
        let (changed, _) = apply_wall_or_railing(
            PlanRef::empty(),
            drawing.edit(),
            siding_row,
            &siding_spec,
            &[],
        );
        assert!(changed);
        let siding_id = cstring_clean(&siding_row.id());
        assert_eq!(
            drawing.view().settings().text(c"exteriorWallType"),
            siding_id.as_c_str()
        );
        assert!((drawing.view().settings().num(c"exteriorWallThickness") - 6.25).abs() < 1e-6);

        // Re-activating the same wall type must not duplicate entries in wallTypes.
        let count_before = drawing.view().field(c"wallTypes").count();
        let (changed_repeat, _) = apply_wall_or_railing(
            PlanRef::empty(),
            drawing.edit(),
            siding_row,
            &siding_spec,
            &[],
        );
        assert!(!changed_repeat);
        assert_eq!(drawing.view().field(c"wallTypes").count(), count_before);

        // Pony wall configures both upper and lower wallTypes and ponyDefaults.
        let pony_row = find_row(KIND_WALL_RAILING, "Pony Wall, Board And Batten-4 at 12\"");
        let pony_spec = resolve_wall_or_railing(pony_row);
        let (changed_pony, _) =
            apply_wall_or_railing(PlanRef::empty(), drawing.edit(), pony_row, &pony_spec, &[]);
        assert!(changed_pony);
        let pony_defs = drawing.view().settings().field(c"ponyDefaults");
        assert_eq!(pony_defs.num(c"height"), 12.0);
        assert!(pony_defs.flag(c"cap"));
        assert!(!drawing
            .view()
            .field(c"wallTypes")
            .find_id(pony_defs.text(c"lowerTypeId"))
            .is_null());

        // Save and reload round-trip preserves all wallTypes and settings.
        let encoded = drawing.view().encode_bounded(1024 * 1024).unwrap();
        let mut reloaded = json::Owned::from_bytes(encoded.as_bytes()).unwrap();
        repair_wall_types(PlanRef::empty(), reloaded.edit(), true, false);
        unsafe { normalize_cad(reloaded.as_mut_ptr()) };
        assert!(!reloaded
            .view()
            .field(c"wallTypes")
            .find_id(&siding_id)
            .is_null());
        assert_eq!(
            reloaded
                .view()
                .settings()
                .field(c"ponyDefaults")
                .num(c"height"),
            12.0
        );
    }

    #[test]
    fn activate_supports_runtime_presets_tools_and_undo() {
        with_test_editor(|| {
            let _guard = unsafe { TestEditorDoc::install(base_plan()) };

            // Non-surface kinds must return false without mutating the plan.
            let non_surface = rows().find(|r| r.kind == "Material").unwrap();
            assert!(!unsafe { activate(non_surface) });

            // 1. Line Style activates LINE_TOOL and commits undoable CAD defaults.
            let line_row = find_row(KIND_LINE_STYLE, "CL-1/8");
            assert!(unsafe { activate(line_row) });
            assert_eq!(app().tool.get(), LINE_TOOL);
            assert_eq!(
                unsafe { PlanRef::from_raw(plan()) }
                    .settings()
                    .field(c"cadDefaults")
                    .text(c"dash"),
                c"center"
            );
            assert!(unsafe { travel(app().doc.as_ptr(), -1) });
            assert!(unsafe { PlanRef::from_raw(plan()) }
                .settings()
                .field(c"cadDefaults")
                .text(c"dash")
                .is_empty());
            assert!(unsafe { travel(app().doc.as_ptr(), 1) });
            assert_eq!(
                unsafe { PlanRef::from_raw(plan()) }
                    .settings()
                    .field(c"cadDefaults")
                    .text(c"dash"),
                c"center"
            );

            // 2. Fill Pattern activates RECT_TOOL.
            let fill_row = find_row(KIND_FILL_PATTERN, "Earth Fill");
            assert!(unsafe { activate(fill_row) });
            assert_eq!(app().tool.get(), RECT_TOOL);
            assert_eq!(
                unsafe { PlanRef::from_raw(plan()) }
                    .settings()
                    .field(c"cadDefaults")
                    .num(c"hatchSpacing"),
                4.5
            );

            // 3. Railing configures DRAW_RAILING preset and creates matching railing.
            let rail_row = find_row(KIND_WALL_RAILING, "Rabs Cable Rail");
            assert!(unsafe { activate(rail_row) });
            assert_eq!(app().variant.get(), DRAW_RAILING);
            let rail_preset = app().wall_preset.as_array_of_cells()[PRESET_DRAW_RAILING].get();
            assert_eq!(fixed_cstr(&rail_preset.style), c"cable");
            assert_eq!(rail_preset.height, 36.0);
            assert_eq!(rail_preset.width, 3.0);

            let level_ptr = unsafe { PlanRef::from_raw(plan()) }
                .field(c"levels")
                .at(0)
                .as_ptr()
                .cast_mut();
            let drawn =
                unsafe { draw_railing(plan(), level_ptr, v(0.0, 0.0), v(120.0, 0.0), false) };
            assert!(!drawn.is_null());
            let drawn_ref = unsafe { PlanRef::from_raw(drawn) };
            assert_eq!(drawn_ref.text(c"railStyle"), c"cable");
            assert_eq!(drawn_ref.num(c"thickness"), 3.0);

            // 4. Porch railing configures DECK_RAIL and porch DeckPreset.
            let porch_row = find_row(
                KIND_WALL_RAILING,
                "15\" Column With 5\" Extension and 2\" Overhang",
            );
            assert!(unsafe { activate(porch_row) });
            assert_eq!(app().variant.get(), DECK_RAIL);
            let deck_rail_preset = app().wall_preset.as_array_of_cells()[PRESET_DECK_RAIL].get();
            assert_eq!(deck_rail_preset.width, 15.0);
            let porch_preset = app().deck_preset.as_array_of_cells()[DECK_SLOT_PORCH].get();
            assert_eq!(fixed_cstr(&porch_preset.edges), c"open");

            // 5. Fence configures site defaults, site_preset, and SITE_FENCE tool.
            let fence_row = find_row(KIND_WALL_RAILING, "Brighton Belle Privacy (Fence)");
            assert!(unsafe { activate(fence_row) });
            assert_eq!(app().variant.get(), SITE_FENCE);
            let site_preset = app().site_preset.get();
            assert_eq!(fixed_cstr(&site_preset.style), c"privacy");
            assert_eq!(site_preset.height, 72.0);
            assert_eq!(
                unsafe { PlanRef::from_raw(plan()) }
                    .settings()
                    .field(c"site")
                    .text(c"fenceStyle"),
                c"privacy"
            );
        });
    }
}
