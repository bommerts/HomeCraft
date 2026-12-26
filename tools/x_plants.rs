//! Build-time catalog extension for X18 inventory `Plant` (152) and
//! `Distribution Path` (13) entries.
//!
//! Child module of `tools/resources.rs`. Iterates `inventory::rows()` filtered
//! to `"Plant"` and `"Distribution Path"`, preserving all existing catalog
//! entries and order while appending species-aware HomeCraft equivalents:
//!
//! - Every `Plant` row becomes a live-generator species entry under `items`
//!   (`plant` metadata + material `slots`, no static `mesh` or `symbol`),
//!   integrated with HomeCraft's 3D plant generator, 2D botanical plan symbols,
//!   growth simulation (0..20 years), seasonal rendering, Plant Chooser,
//!   Plant Information inspector, and schedules.
//! - Every `Distribution Path` row becomes a procedural multi-plant linear
//!   planting group under `items` (`Plants/Planting Paths`), with a watertight
//!   species-aware 3D row mesh appended via `super::append_mesh` and a
//!   matching multi-canopy 2D plan symbol.
//!
//! Approximation limits:
//! - HomeCraft's live plant generator renders botanical silhouettes from 18
//!   procedural forms without separate ceramic/planter pot meshes; indoor and
//!   potted entries use compact container-scaled heights, spreads, and indoor
//!   hardiness ranges under `Plants/Indoor & Potted`.
//! - CAD tree entries render with both 2D botanical plan symbols and live 3D
//!   canopies (or camera-facing plant images when `plantRender` is `"image"`).
//!   Several CAD tree inventory rows carried placeholder scientific names in
//!   the source TSV; species profiles here follow the tree's actual name while
//!   retaining the inventory terms in `keywords` for searchability.
//! - `Distribution Path` entries represent fixed-length species-specific
//!   linear planting groups (4 to 7 plants along a mulch strip) because
//!   HomeCraft does not yet have an interactive polyline plant-distribution
//!   modifier; users can place, rotate, and array these groups along paths and
//!   borders.

use super::{
    inventory::{rows, Row},
    json::{Owned, PlanEdit, PlanRef},
};
use std::collections::HashSet;
use std::f64::consts::{PI, TAU};
use std::ffi::{CStr, CString};

const EXPECTED_PLANTS: usize = 152;
const EXPECTED_PATHS: usize = 13;
const MAX_PATH_SYMBOL_PRIMITIVES: usize = 28;

// ---------------------------------------------------------------------------
// JSON & numeric formatting helpers (matching tools/finishes.rs spellings)
// ---------------------------------------------------------------------------

fn cstr(s: &str) -> CString {
    CString::new(s).expect("catalog text must not contain interior NUL")
}

/// Format a finite number cleanly for JSON storage and `tools/resources.rs::compile`.
fn format_num(v: f64) -> String {
    assert!(v.is_finite(), "non-finite catalog number");
    if (v - v.round()).abs() < 1e-9 {
        let n = v.round() as i64;
        return format!("{n}");
    }
    let v = (v * 10000.0).round() / 10000.0;
    let v = if v == 0.0 { 0.0 } else { v };
    let mut s = format!("{v:.4}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    if s == "-0" {
        s = "0".to_string();
    }
    s
}

/// Format a small positive scale factor with high precision and no exponent.
fn format_precise(v: f64) -> String {
    assert!(v.is_finite() && v > 0.0, "invalid scale value {v}");
    let mut s = format!("{v:.10}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    s
}

fn json_num(v: f64) -> Owned {
    let s = format_num(v);
    Owned::from_bytes(s.as_bytes()).expect("valid JSON number literal")
}

fn json_precise(v: f64) -> Owned {
    let s = format_precise(v);
    Owned::from_bytes(s.as_bytes()).expect("valid JSON scale literal")
}

fn set_num(edit: &mut PlanEdit<'_>, key: &CStr, v: f64) {
    edit.replace(key, json_num(v));
}

fn set_precise(edit: &mut PlanEdit<'_>, key: &CStr, v: f64) {
    edit.replace(key, json_precise(v));
}

fn set_nums(edit: &mut PlanEdit<'_>, key: &CStr, values: &[f64]) {
    let mut arr = Owned::empty_array();
    {
        let mut e = arr.edit();
        for &v in values {
            assert!(e.append_owned(json_num(v)));
        }
    }
    edit.replace(key, arr);
}

fn set_str(edit: &mut PlanEdit<'_>, key: &CStr, v: &str) {
    let cs = cstr(v);
    edit.set_text(key, &cs);
}

/// Matches `src/plants.rs::Growth::at(5.0)` for initial 5-year catalog sizes.
fn growth_at_5(start: f64, mature: f64, years: f64) -> f64 {
    let frac = if years <= 0.0 {
        1.0
    } else {
        (1.0 - (-2.5 * (5.0 / years).min(1.0)).exp()) / (1.0 - (-2.5_f64).exp())
    };
    (start + (mature - start) * frac).round().max(1.0)
}

fn leaf_color_for(foliage: &str) -> &'static str {
    match foliage {
        "foliage-green" => "Green",
        "foliage-dark" | "foliage-conifer" => "Dark green",
        "foliage-light" => "Light green",
        "foliage-blue" => "Blue-green",
        "foliage-red" => "Red/purple",
        other => panic!("unexpected foliage material {other}"),
    }
}

fn type_label(kind: &str) -> &'static str {
    match kind {
        "deciduous-tree" => "Deciduous tree",
        "evergreen-tree" => "Evergreen tree",
        "palm" => "Palm",
        "shrub" => "Shrub",
        "perennial" => "Perennial",
        "grass" => "Ornamental grass",
        "groundcover" => "Groundcover",
        other => panic!("unexpected plant type {other}"),
    }
}

// ---------------------------------------------------------------------------
// Species-aware live plant profiles (152 Plant inventory rows)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct PlantProfile {
    botanical: &'static str,
    category: &'static str,
    kind: &'static str,
    form: &'static str,
    evergreen: bool,
    zones: [u8; 2],
    sun: &'static [&'static str],
    water: &'static str,
    height: f64,
    spread: f64,
    start_height: f64,
    start_spread: f64,
    years: f64,
    growth: &'static str,
    foliage: &'static str,
    bark: Option<&'static str>,
    fall_desc: Option<&'static str>,
    fall_mat: Option<&'static str>,
    bloom: Option<(&'static str, &'static str)>,
    flower_mat: Option<&'static str>,
    flower_colors: &'static [&'static str],
    blooms: &'static [&'static str],
    traits: &'static [&'static str],
    snap_to_walls: bool,
    description: &'static str,
}

impl PlantProfile {
    const fn base(
        botanical: &'static str,
        category: &'static str,
        kind: &'static str,
        form: &'static str,
        evergreen: bool,
        zones: [u8; 2],
        sun: &'static [&'static str],
        water: &'static str,
        height: f64,
        spread: f64,
        start_height: f64,
        start_spread: f64,
        years: f64,
        growth: &'static str,
        foliage: &'static str,
        description: &'static str,
    ) -> Self {
        Self {
            botanical,
            category,
            kind,
            form,
            evergreen,
            zones,
            sun,
            water,
            height,
            spread,
            start_height,
            start_spread,
            years,
            growth,
            foliage,
            bark: None,
            fall_desc: None,
            fall_mat: None,
            bloom: None,
            flower_mat: None,
            flower_colors: &[],
            blooms: &[],
            traits: &[],
            snap_to_walls: false,
            description,
        }
    }

    fn with_bark(mut self, bark: &'static str) -> Self {
        self.bark = Some(bark);
        self
    }

    fn with_fall(mut self, desc: Option<&'static str>, mat: &'static str) -> Self {
        self.fall_desc = desc;
        self.fall_mat = Some(mat);
        self
    }

    fn with_bloom(
        mut self,
        season: &'static str,
        color: &'static str,
        mat: &'static str,
        colors: &'static [&'static str],
        blooms: &'static [&'static str],
    ) -> Self {
        self.bloom = Some((season, color));
        self.flower_mat = Some(mat);
        self.flower_colors = colors;
        self.blooms = blooms;
        self
    }

    fn with_traits(mut self, traits: &'static [&'static str]) -> Self {
        self.traits = traits;
        self
    }

    fn with_snap(mut self, snap: bool) -> Self {
        self.snap_to_walls = snap;
        self
    }

    fn scaled(mut self, h: f64, s: f64, sh: f64, ss: f64, years: f64) -> Self {
        self.height = h;
        self.spread = s;
        self.start_height = sh;
        self.start_spread = ss;
        self.years = years;
        self
    }

    fn with_form(mut self, form: &'static str) -> Self {
        self.form = form;
        self
    }

    fn with_foliage(mut self, foliage: &'static str) -> Self {
        self.foliage = foliage;
        self
    }

    fn with_desc(mut self, desc: &'static str) -> Self {
        self.description = desc;
        self
    }

    fn with_cat(mut self, cat: &'static str) -> Self {
        self.category = cat;
        self
    }

    fn with_kind(mut self, kind: &'static str) -> Self {
        self.kind = kind;
        self
    }
}

fn classify_plant(row: Row) -> PlantProfile {
    let name = row.name;
    let uuid = row.uuid;
    let is_indoor = row.folder.contains("Plant Package-RD") || row.folder.contains("Potted Plants");
    let is_cad_tree = row.folder.contains("Rabs CAD Trees");

    // -----------------------------------------------------------------------
    // 1. Bushes, Shrubs, Perennials, Grasses, Groundcovers, Assys & Tools
    // -----------------------------------------------------------------------
    match name {
        "Abelmoschus esculentus 2" => PlantProfile::base(
            "Abelmoschus esculentus 'Clemson Spineless'",
            "Plants/Perennials & Grasses",
            "perennial",
            "clump-flower",
            false,
            [5, 11],
            &["full"],
            "medium",
            54.0,
            30.0,
            14.0,
            10.0,
            2.0,
            "fast",
            "foliage-green",
            "An upright warm-season kitchen garden okra with deeply lobed green leaves and hibiscus-like creamy yellow blooms.",
        )
        .with_fall(None, "foliage-dormant")
        .with_bloom("Summer", "Creamy yellow", "flower-yellow", &["Yellow"], &["Summer"])
        .with_traits(&["attracts pollinators"])
        .with_snap(true),

        "Airy Fothergilla" => PlantProfile::base(
            "Fothergilla major 'Mt. Airy'",
            "Plants/Shrubs",
            "shrub",
            "mound",
            false,
            [5, 8],
            &["full", "part"],
            "medium",
            60.0,
            54.0,
            18.0,
            16.0,
            8.0,
            "slow",
            "foliage-blue",
            "A compact native woodland shrub prized for honey-scented white spring bottlebrush blooms, blue-green summer foliage, and fiery orange-scarlet fall color.",
        )
        .with_bark("bark-brown")
        .with_fall(Some("Yellow, orange, and scarlet"), "foliage-orange")
        .with_bloom("Spring", "White bottlebrush", "flower-white", &["White"], &["Spring"])
        .with_traits(&["native", "fragrant", "attracts pollinators", "deer resistant"])
        .with_snap(true),

        "Aloe Vera-V1-Low Poly" => PlantProfile::base(
            "Aloe vera",
            "Plants/Perennials & Grasses",
            "perennial",
            "strappy",
            true,
            [9, 11],
            &["full", "part"],
            "low",
            18.0,
            20.0,
            7.0,
            8.0,
            3.0,
            "medium",
            "foliage-blue",
            "A compact architectural succulent rosette with thick gray-green serrated blades suited for sunny dry borders and containers.",
        )
        .with_traits(&["drought tolerant", "deer resistant"])
        .with_snap(true),

        "Aloe Vera-V2-Low Poly" => PlantProfile::base(
            "Aloe vera",
            "Plants/Perennials & Grasses",
            "perennial",
            "strappy",
            true,
            [9, 11],
            &["full", "part"],
            "low",
            28.0,
            26.0,
            9.0,
            10.0,
            4.0,
            "medium",
            "foliage-green",
            "A mature flowering aloe clump with fleshy arching green succulent blades and tall spring spikes of tubular coral-yellow blossoms.",
        )
        .with_bloom("Spring", "Coral-yellow", "flower-yellow", &["Yellow", "Orange"], &["Spring"])
        .with_traits(&["drought tolerant", "deer resistant", "attracts pollinators"])
        .with_snap(true),

        "Arborvitae Small-1" => arborvitae_base()
            .with_kind("shrub")
            .with_form("mound")
            .scaled(42.0, 42.0, 14.0, 14.0, 8.0)
            .with_foliage("foliage-green")
            .with_snap(true)
            .with_desc("A dwarf globe arborvitae with soft evergreen scale foliage forming a naturally rounded low foundation shrub."),

        "Arborvitae Small-2" => arborvitae_base()
            .with_kind("shrub")
            .with_form("conical")
            .scaled(78.0, 36.0, 20.0, 14.0, 10.0)
            .with_foliage("foliage-dark")
            .with_snap(true)
            .with_desc("A compact pyramidal dwarf arborvitae with dense dark green foliage suited for narrow entry beds and formal borders."),

        "Arborvitae-1" => {
            if uuid == "1251244e-9508-ec47-93e8-8915eac7a33d" {
                arborvitae_base()
                    .with_kind("evergreen-tree")
                    .with_form("columnar")
                    .scaled(156.0, 42.0, 36.0, 16.0, 12.0)
                    .with_foliage("foliage-green")
                    .with_desc("An Emerald Green columnar arborvitae with bright evergreen foliage sprays for tidy narrow privacy hedges.")
            } else {
                arborvitae_base()
                    .with_kind("evergreen-tree")
                    .with_form("conical")
                    .scaled(168.0, 48.0, 40.0, 18.0, 12.0)
                    .with_foliage("foliage-conifer")
                    .with_desc("A narrow pyramidal arborvitae screen with rich conifer-green tiered foliage and dense vertical habit.")
            }
        }

        "Arborvitae-2" => arborvitae_base()
            .with_kind("evergreen-tree")
            .with_form("columnar")
            .scaled(192.0, 54.0, 44.0, 18.0, 14.0)
            .with_foliage("foliage-dark")
            .with_desc("A tall dark-green columnar arborvitae retaining deep color through winter for full-height perimeter screening."),

        "Arborvitae-3" => arborvitae_base()
            .with_cat("Plants/Trees/Evergreen")
            .with_kind("evergreen-tree")
            .with_form("conical")
            .scaled(264.0, 84.0, 54.0, 24.0, 15.0)
            .with_foliage("foliage-green")
            .with_desc("A fast-growing pyramidal privacy arborvitae with vigorous feathery sprays forming a substantial windbreak."),

        "Arborvitae-4" => arborvitae_base()
            .with_kind("shrub")
            .with_form("columnar")
            .scaled(120.0, 42.0, 30.0, 16.0, 12.0)
            .with_foliage("foliage-light")
            .with_snap(true)
            .with_desc("A medium golden-green columnar arborvitae offering warm bright foliage contrast along garden walks."),

        "Arborvitae-5" => arborvitae_base()
            .with_cat("Plants/Trees/Evergreen")
            .with_kind("evergreen-tree")
            .with_form("conical")
            .scaled(180.0, 72.0, 42.0, 22.0, 14.0)
            .with_foliage("foliage-conifer")
            .with_desc("A broad pyramidal mature arborvitae with full lower boughs and resilient dark conifer-green needles."),

        "Arborvitae-6" => arborvitae_base()
            .with_kind("evergreen-tree")
            .with_form("columnar")
            .scaled(180.0, 36.0, 42.0, 14.0, 12.0)
            .with_foliage("foliage-dark")
            .with_desc("A slender sentinel columnar arborvitae designed for tight property lines and courtyard accent groupings."),

        "Arborvitae-Twisted" => arborvitae_base()
            .with_kind("shrub")
            .with_form("columnar")
            .scaled(132.0, 34.0, 36.0, 14.0, 10.0)
            .with_foliage("foliage-conifer")
            .with_snap(true)
            .with_desc("A sculptural narrow evergreen arborvitae with twisted fern-like sprays suited for formal entry accents."),

        "Berberis thunbergii var atropurpurea 2" => PlantProfile::base(
            "Berberis thunbergii var. atropurpurea",
            "Plants/Shrubs",
            "shrub",
            "mound",
            false,
            [4, 8],
            &["full", "part"],
            "low",
            48.0,
            60.0,
            16.0,
            18.0,
            6.0,
            "medium",
            "foliage-red",
            "A dense deciduous purple-leaf Japanese barberry shrub with arching burgundy foliage that turns deep crimson in fall.",
        )
        .with_bark("bark-brown")
        .with_fall(Some("Deep crimson and scarlet"), "foliage-scarlet")
        .with_traits(&["drought tolerant", "deer resistant", "urban tolerant"])
        .with_snap(true),

        "Boxwood 1" => boxwood_base()
            .with_form("upright-shrub")
            .scaled(60.0, 48.0, 18.0, 16.0, 10.0)
            .with_foliage("foliage-green")
            .with_desc("An upright evergreen common boxwood with dense fine-textured green leaves suited for unclipped or tall formal hedges."),

        "Boxwood Ball" => boxwood_base()
            .with_form("mound")
            .scaled(30.0, 30.0, 14.0, 14.0, 6.0)
            .with_foliage("foliage-dark")
            .with_desc("A tightly sheared spherical boxwood globe with deep glossy evergreen leaves for parterres and entry accents."),

        "Boxwood-10-CA" => boxwood_base()
            .with_form("mound")
            .scaled(48.0, 54.0, 18.0, 20.0, 10.0)
            .with_foliage("foliage-green")
            .with_desc("A mature broad mounding boxwood shrub with lush compact evergreen foliage for foundation beds and low hedges."),

        "Cactus V1" => PlantProfile::base(
            "Carnegiea gigantea",
            "Plants/Perennials & Grasses",
            "perennial",
            "columnar",
            true,
            [8, 11],
            &["full"],
            "low",
            84.0,
            22.0,
            24.0,
            10.0,
            15.0,
            "slow",
            "foliage-conifer",
            "An architectural upright desert cactus with pleated green stems suited for arid southwestern landscapes.",
        )
        .with_traits(&["native", "drought tolerant", "deer resistant"])
        .with_snap(true),

        "Cactus V2" => PlantProfile::base(
            "Opuntia engelmannii",
            "Plants/Perennials & Grasses",
            "perennial",
            "mound",
            true,
            [7, 11],
            &["full"],
            "low",
            36.0,
            48.0,
            12.0,
            16.0,
            6.0,
            "medium",
            "foliage-green",
            "A spreading prickly-pear cactus cluster with bold green pads and showy bright yellow spring flowers.",
        )
        .with_bloom("Spring", "Bright yellow", "flower-yellow", &["Yellow"], &["Spring"])
        .with_traits(&["native", "drought tolerant", "deer resistant", "attracts pollinators"])
        .with_snap(true),

        "Festuca Glauca" => PlantProfile::base(
            "Festuca glauca 'Elijah Blue'",
            "Plants/Perennials & Grasses",
            "grass",
            "grass",
            true,
            [4, 8],
            &["full"],
            "low",
            12.0,
            14.0,
            6.0,
            7.0,
            2.0,
            "medium",
            "foliage-blue",
            "A compact icy-blue evergreen ornamental fescue forming crisp hedgehog tufts with silvery-tan summer seed spikes.",
        )
        .with_bloom("Summer", "Silvery-tan spikes", "grass-plume", &[], &["Summer"])
        .with_traits(&["drought tolerant", "deer resistant"])
        .with_snap(true),

        "Gaura lindheimeri 1" => PlantProfile::base(
            "Gaura lindheimeri",
            "Plants/Perennials & Grasses",
            "perennial",
            "clump-flower",
            false,
            [5, 9],
            &["full"],
            "low",
            36.0,
            28.0,
            12.0,
            10.0,
            2.0,
            "fast",
            "foliage-green",
            "An airy drought-tolerant native perennial producing dancing butterfly-like white flowers on slender stems from summer into fall.",
        )
        .with_fall(None, "foliage-dormant")
        .with_bloom("Summer and Fall", "Airy white", "flower-white", &["White", "Pink"], &["Summer", "Fall"])
        .with_traits(&["native", "drought tolerant", "attracts pollinators", "deer resistant"])
        .with_snap(true),

        "Gembox Inkberry Holly Bush" => inkberry_base()
            .with_form("mound")
            .scaled(30.0, 34.0, 12.0, 14.0, 5.0)
            .with_foliage("foliage-dark")
            .with_desc("A dense dwarf native inkberry holly forming a naturally rounded dark-green mound suited as a boxwood alternative."),

        "Gembox Inkberry Holly Bush 1" => inkberry_base()
            .with_form("mound")
            .scaled(22.0, 24.0, 10.0, 12.0, 4.0)
            .with_foliage("foliage-green")
            .with_desc("A compact young Gem Box inkberry holly with bright green new spring tips for low borders and edging."),

        "Gembox Inkberry Holly Bush 2" => {
            if uuid == "1a9cd677-d4d6-7d48-b86d-e3c35a04643b" {
                inkberry_base()
                    .with_form("mound")
                    .scaled(36.0, 38.0, 14.0, 16.0, 6.0)
                    .with_foliage("foliage-dark")
                    .with_desc("A full mature Gem Box inkberry holly mound with glossy deep evergreen foliage to the ground.")
            } else {
                inkberry_base()
                    .with_form("upright-shrub")
                    .scaled(34.0, 30.0, 14.0, 12.0, 5.0)
                    .with_foliage("foliage-dark")
                    .with_bloom("Spring", "Subtle white", "flower-white", &["White"], &["Spring"])
                    .with_desc("An unclipped upright-branching Gem Box inkberry holly bearing tiny pollinator-friendly spring flowers.")
            }
        }

        "Gembox Inkberry Holly Bush 3" => inkberry_base()
            .with_form("mound")
            .scaled(32.0, 42.0, 12.0, 16.0, 6.0)
            .with_foliage("foliage-conifer")
            .with_desc("A broad spreading Gem Box inkberry holly variant suited for massed evergreen foundation plantings."),

        "Grass Patch 1" => PlantProfile::base(
            "Festuca arundinacea",
            "Plants/Groundcover",
            "groundcover",
            "mat",
            true,
            [4, 9],
            &["full", "part"],
            "medium",
            8.0,
            42.0,
            4.0,
            18.0,
            2.0,
            "fast",
            "foliage-light",
            "A low tufted turfgrass groundcover patch for naturalistic lawn transitions, path edges, and rock borders.",
        )
        .with_traits(&["urban tolerant"])
        .with_snap(true),

        "Ivy Wall Growth 1" => PlantProfile::base(
            "Hedera helix",
            "Plants/Groundcover",
            "groundcover",
            "upright-shrub",
            true,
            [4, 9],
            &["part", "shade"],
            "medium",
            60.0,
            36.0,
            24.0,
            16.0,
            4.0,
            "fast",
            "foliage-dark",
            "A climbing evergreen English ivy cluster with lobed deep-green foliage tailored for stone walls, fences, and shaded facades.",
        )
        .with_bark("bark-brown")
        .with_traits(&["shade tolerant", "deer resistant"])
        .with_snap(true),

        "Ivy Wall Growth 2" => PlantProfile::base(
            "Hedera helix",
            "Plants/Groundcover",
            "groundcover",
            "upright-shrub",
            true,
            [4, 9],
            &["part", "shade"],
            "medium",
            84.0,
            48.0,
            30.0,
            20.0,
            5.0,
            "fast",
            "foliage-green",
            "A tall mature English ivy wall drape with dense layered foliage covering masonry walls and garden trellises.",
        )
        .with_bark("bark-brown")
        .with_traits(&["shade tolerant", "deer resistant"])
        .with_snap(true),

        "Jack Spratt V1" => PlantProfile::base(
            "Phormium 'Jack Spratt'",
            "Plants/Perennials & Grasses",
            "perennial",
            "strappy",
            true,
            [8, 11],
            &["full", "part"],
            "low",
            22.0,
            24.0,
            10.0,
            10.0,
            3.0,
            "medium",
            "foliage-red",
            "A dwarf New Zealand flax forming an architectural tuft of narrow bronze-red sword blades for modern borders and coastal beds.",
        )
        .with_traits(&["drought tolerant", "salt tolerant", "deer resistant"])
        .with_snap(true),

        "Jack Spratt V2" => PlantProfile::base(
            "Phormium 'Jack Spratt'",
            "Plants/Perennials & Grasses",
            "perennial",
            "strappy",
            true,
            [8, 11],
            &["full", "part"],
            "low",
            30.0,
            34.0,
            12.0,
            14.0,
            4.0,
            "medium",
            "foliage-red",
            "A fuller mature Jack Spratt flax clump with gracefully arching dark reddish-bronze strap leaves.",
        )
        .with_traits(&["drought tolerant", "salt tolerant", "deer resistant"])
        .with_snap(true),

        "Juniper Bush" => juniper_base()
            .with_form("mound")
            .scaled(24.0, 54.0, 10.0, 20.0, 8.0)
            .with_foliage("foliage-conifer")
            .with_desc("A low spreading common juniper evergreen shrub with fragrant needle foliage for slopes, rockeries, and borders."),

        "Juniper Bush V2" => juniper_base()
            .with_form("mound")
            .scaled(36.0, 60.0, 14.0, 22.0, 10.0)
            .with_foliage("foliage-blue")
            .with_desc("A medium mounding silver-blue juniper with feathery evergreen boughs suited for dry sunny foundation beds."),

        "Juniper Bush V3" => juniper_base()
            .with_form("conical")
            .scaled(66.0, 40.0, 20.0, 16.0, 10.0)
            .with_foliage("foliage-dark")
            .with_desc("An upright pyramidal evergreen juniper with dense dark needle foliage for accent framing and low screening."),

        "Lavender Bush" => PlantProfile::base(
            "Lavandula angustifolia",
            "Plants/Perennials & Grasses",
            "perennial",
            "spiky",
            true,
            [5, 9],
            &["full"],
            "low",
            24.0,
            28.0,
            10.0,
            12.0,
            3.0,
            "medium",
            "foliage-blue",
            "A compact aromatic English lavender with silvery blue-green foliage and fragrant violet-purple summer flower spikes.",
        )
        .with_bloom("Summer", "Violet-purple spikes", "flower-purple", &["Purple"], &["Summer"])
        .with_traits(&["drought tolerant", "fragrant", "attracts pollinators", "deer resistant"])
        .with_snap(true),

        "Lavender Bush V2" => PlantProfile::base(
            "Lavandula angustifolia",
            "Plants/Perennials & Grasses",
            "perennial",
            "mound",
            true,
            [5, 9],
            &["full"],
            "low",
            34.0,
            38.0,
            14.0,
            16.0,
            4.0,
            "medium",
            "foliage-blue",
            "A full mature English lavender shrublet forming a generous silvery-blue mound crowned with abundant purple blossoms.",
        )
        .with_bloom("Summer", "Deep purple", "flower-purple", &["Purple"], &["Summer"])
        .with_traits(&["drought tolerant", "fragrant", "attracts pollinators", "deer resistant"])
        .with_snap(true),

        "Mugwart" => PlantProfile::base(
            "Artemisia vulgaris",
            "Plants/Perennials & Grasses",
            "perennial",
            "upright-shrub",
            false,
            [4, 9],
            &["full", "part"],
            "low",
            44.0,
            32.0,
            14.0,
            12.0,
            3.0,
            "fast",
            "foliage-light",
            "An aromatic upright herbaceous perennial with deeply cut silvery-green leaves suited for naturalized dry borders.",
        )
        .with_fall(None, "foliage-dormant")
        .with_traits(&["drought tolerant", "fragrant", "deer resistant"])
        .with_snap(true),

        "Red Tip Photinia Medium Bush" => PlantProfile::base(
            "Photinia x fraseri",
            "Plants/Shrubs",
            "shrub",
            "upright-shrub",
            true,
            [7, 9],
            &["full", "part"],
            "medium",
            96.0,
            72.0,
            30.0,
            24.0,
            8.0,
            "fast",
            "foliage-red",
            "A vigorous evergreen screening shrub recognized for glossy bronze-red new shoots and broad spring clusters of white flowers.",
        )
        .with_bark("bark-brown")
        .with_bloom("Spring", "White clusters", "flower-white", &["White"], &["Spring"])
        .with_traits(&["urban tolerant", "deer resistant"]),

        "Red Tip Photinia Small Bush" => PlantProfile::base(
            "Photinia x fraseri",
            "Plants/Shrubs",
            "shrub",
            "mound",
            true,
            [7, 9],
            &["full", "part"],
            "medium",
            48.0,
            44.0,
            18.0,
            16.0,
            5.0,
            "fast",
            "foliage-red",
            "A compact pruned Fraser photinia bush with vibrant crimson-bronze new growth and spring white flower panicles.",
        )
        .with_bark("bark-brown")
        .with_bloom("Spring", "White clusters", "flower-white", &["White"], &["Spring"])
        .with_traits(&["urban tolerant", "deer resistant"])
        .with_snap(true),

        "Reeds 1" => PlantProfile::base(
            "Phragmites australis",
            "Plants/Perennials & Grasses",
            "grass",
            "grass",
            false,
            [4, 10],
            &["full", "part"],
            "high",
            84.0,
            36.0,
            28.0,
            14.0,
            3.0,
            "fast",
            "foliage-green",
            "A tall waterside reed clump with upright cane-like blades and feathery tan autumn plumes for ponds and swales.",
        )
        .with_fall(Some("Golden straw"), "foliage-dormant")
        .with_bloom("Fall", "Feathery tan plumes", "grass-plume", &[], &["Fall"])
        .with_traits(&["attracts birds"])
        .with_snap(true),

        "Reeds 2" => PlantProfile::base(
            "Typha latifolia",
            "Plants/Perennials & Grasses",
            "grass",
            "grass",
            false,
            [3, 10],
            &["full"],
            "high",
            66.0,
            30.0,
            22.0,
            12.0,
            3.0,
            "fast",
            "foliage-light",
            "A vertical wetland cattail reed with sword-like pale green blades and dense summer seed spikes along water margins.",
        )
        .with_fall(Some("Warm tan"), "foliage-dormant")
        .with_bloom("Summer", "Brown spikes", "grass-plume", &[], &["Summer"])
        .with_traits(&["native", "attracts birds"])
        .with_snap(true),

        "Reeds 3" => PlantProfile::base(
            "Juncus effusus",
            "Plants/Perennials & Grasses",
            "grass",
            "grass",
            true,
            [4, 9],
            &["full", "part"],
            "high",
            42.0,
            32.0,
            14.0,
            12.0,
            3.0,
            "medium",
            "foliage-dark",
            "A clump-forming native soft rush with sleek dark-green cylindrical stems thriving in rain gardens and moist edges.",
        )
        .with_traits(&["native", "deer resistant"])
        .with_snap(true),

        "Reeds 4" => PlantProfile::base(
            "Juncus inflexus",
            "Plants/Perennials & Grasses",
            "grass",
            "grass",
            true,
            [5, 9],
            &["full", "part"],
            "high",
            28.0,
            24.0,
            10.0,
            10.0,
            2.0,
            "medium",
            "foliage-blue",
            "A compact blue-green marginal rush offering fine vertical texture around water features and wet stone edges.",
        )
        .with_traits(&["deer resistant"])
        .with_snap(true),

        "Rhododendron" => PlantProfile::base(
            "Rhododendron 'Cunningham's White'",
            "Plants/Shrubs",
            "shrub",
            "mound",
            true,
            [5, 8],
            &["part", "shade"],
            "medium",
            78.0,
            84.0,
            24.0,
            24.0,
            12.0,
            "slow",
            "foliage-dark",
            "A hardy broadleaf evergreen rhododendron with leathery dark leaves and abundant trusses of pure white spring blossoms.",
        )
        .with_bark("bark-brown")
        .with_bloom("Spring", "White trusses", "flower-white", &["White"], &["Spring"])
        .with_traits(&["shade tolerant", "attracts pollinators"]),

        "Rhododendron-Small" => PlantProfile::base(
            "Rhododendron 'Cunningham's White'",
            "Plants/Shrubs",
            "shrub",
            "mound",
            true,
            [5, 8],
            &["part", "shade"],
            "medium",
            40.0,
            44.0,
            16.0,
            18.0,
            8.0,
            "slow",
            "foliage-dark",
            "A compact young white-flowering rhododendron suited for shaded foundation plantings and woodland entry beds.",
        )
        .with_bark("bark-brown")
        .with_bloom("Spring", "White trusses", "flower-white", &["White"], &["Spring"])
        .with_traits(&["shade tolerant", "attracts pollinators"])
        .with_snap(true),

        "Siccum Spurge Bush" => spurge_base()
            .scaled(38.0, 30.0, 12.0, 10.0, 3.0)
            .with_foliage("foliage-green")
            .with_desc("A Himalayan Sikkim spurge perennial with red-tinted shoots, slender green foliage, and bright yellow summer bracts."),

        "Siccum Spurge Bush Large" => spurge_base()
            .scaled(52.0, 42.0, 16.0, 14.0, 4.0)
            .with_foliage("foliage-green")
            .with_desc("A large established clump of Sikkim spurge bringing bold architectural height and luminous yellow summer bracts."),

        "Siccum Spurge Bush Small" => spurge_base()
            .scaled(24.0, 20.0, 8.0, 8.0, 2.0)
            .with_foliage("foliage-light")
            .with_desc("A compact young Sikkim spurge clump with bright fresh spring growth and chartreuse-yellow summer flower heads."),

        "Tall Grass" => PlantProfile::base(
            "Calamagrostis x acutiflora 'Karl Foerster'",
            "Plants/Perennials & Grasses",
            "grass",
            "grass",
            false,
            [4, 9],
            &["full"],
            "low",
            60.0,
            26.0,
            18.0,
            10.0,
            3.0,
            "fast",
            "foliage-green",
            "An architectural upright feather reed grass sending narrow vertical golden wheat plumes high above neat green foliage.",
        )
        .with_fall(Some("Golden wheat"), "foliage-dormant")
        .with_bloom("Summer and Fall", "Golden wheat plumes", "grass-plume", &[], &["Summer", "Fall"])
        .with_traits(&["drought tolerant", "deer resistant", "urban tolerant"])
        .with_snap(true),

        "Tall Grass V2" => PlantProfile::base(
            "Calamagrostis x acutiflora 'Karl Foerster'",
            "Plants/Perennials & Grasses",
            "grass",
            "grass",
            false,
            [4, 9],
            &["full"],
            "low",
            54.0,
            38.0,
            16.0,
            14.0,
            3.0,
            "fast",
            "foliage-light",
            "A fuller arching clump of Karl Foerster reed grass with soft fountain-like blades and airy wheat-colored seed plumes.",
        )
        .with_fall(Some("Warm blonde"), "foliage-dormant")
        .with_bloom("Summer and Fall", "Warm blonde plumes", "grass-plume", &[], &["Summer", "Fall"])
        .with_traits(&["drought tolerant", "deer resistant", "urban tolerant"])
        .with_snap(true),

        "Weed-1" => PlantProfile::base(
            "Taraxacum officinale",
            "Plants/Groundcover",
            "groundcover",
            "mat",
            false,
            [3, 9],
            &["full", "part"],
            "low",
            10.0,
            14.0,
            4.0,
            6.0,
            1.0,
            "fast",
            "foliage-light",
            "A low naturalized meadow groundcover rosette with toothed green leaves and small yellow wildflower blooms.",
        )
        .with_fall(None, "foliage-dormant")
        .with_bloom("Spring and Summer", "Yellow", "flower-yellow", &["Yellow"], &["Spring", "Summer"])
        .with_traits(&["drought tolerant", "urban tolerant"])
        .with_snap(true),

        "Yucca Cane-Exterior Bush" => PlantProfile::base(
            "Yucca filamentosa",
            "Plants/Perennials & Grasses",
            "perennial",
            "strappy",
            true,
            [5, 10],
            &["full"],
            "low",
            48.0,
            42.0,
            16.0,
            16.0,
            5.0,
            "slow",
            "foliage-blue",
            "A rugged architectural exterior yucca with stiff blue-green sword blades and tall summer stalks of creamy white bell blooms.",
        )
        .with_bloom("Summer", "Creamy white bells", "flower-white", &["White"], &["Summer"])
        .with_traits(&["native", "drought tolerant", "deer resistant"])
        .with_snap(true),

        "Garden Bed Group 1" => PlantProfile::base(
            "Perennial Border Mix",
            "Plants/Perennials & Grasses",
            "perennial",
            "clump-flower",
            false,
            [4, 9],
            &["full", "part"],
            "medium",
            30.0,
            66.0,
            14.0,
            30.0,
            3.0,
            "fast",
            "foliage-green",
            "A layered perennial garden bed cluster pairing lush mounded foliage with repeating pink and white seasonal blossoms.",
        )
        .with_fall(None, "foliage-dormant")
        .with_bloom("Spring and Summer", "Mixed pink and white", "flower-pink", &["Pink", "White"], &["Spring", "Summer"])
        .with_traits(&["attracts pollinators"]),

        "Ground Mound" => PlantProfile::base(
            "Festuca rubra",
            "Plants/Groundcover",
            "groundcover",
            "mat",
            true,
            [3, 9],
            &["full", "part"],
            "low",
            16.0,
            72.0,
            10.0,
            48.0,
            2.0,
            "fast",
            "foliage-green",
            "A gentle turf-covered landscape berm mound used to shape low vegetated grading transitions in planting beds.",
        )
        .with_traits(&["drought tolerant"]),

        // -------------------------------------------------------------------
        // 2. Indoor, Houseplant & Potted Package Plants (32 rows)
        // -------------------------------------------------------------------
        "Rabs Araceae Aglaonema" => PlantProfile::base(
            "Aglaonema commutatum",
            "Plants/Indoor & Potted",
            "perennial",
            "hosta",
            true,
            [10, 12],
            &["part", "shade"],
            "medium",
            26.0,
            24.0,
            12.0,
            12.0,
            3.0,
            "slow",
            "foliage-green",
            "A low-light indoor Chinese evergreen with broad patterned lance-shaped leaves suited for interiors and shaded patios.",
        )
        .with_traits(&["shade tolerant"])
        .with_snap(true),

        "Rabs Cactus V1" => PlantProfile::base(
            "Echinocactus grusonii",
            "Plants/Indoor & Potted",
            "perennial",
            "mound",
            true,
            [9, 12],
            &["full", "part"],
            "low",
            16.0,
            18.0,
            8.0,
            9.0,
            8.0,
            "slow",
            "foliage-light",
            "A compact golden barrel cactus accent with ribbed spherical form suited for sunny interior planters and courtyards.",
        )
        .with_traits(&["drought tolerant"])
        .with_snap(true),

        "Rabs Cactus V2" => PlantProfile::base(
            "Cereus peruvianus",
            "Plants/Indoor & Potted",
            "perennial",
            "columnar",
            true,
            [9, 12],
            &["full", "part"],
            "low",
            44.0,
            14.0,
            16.0,
            8.0,
            10.0,
            "slow",
            "foliage-blue",
            "A medium upright blue-green columnar indoor cactus delivering clean vertical sculpture in sunlit living spaces.",
        )
        .with_traits(&["drought tolerant"])
        .with_snap(true),

        "Rabs Cactus V3" => PlantProfile::base(
            "Pachycereus marginatus",
            "Plants/Indoor & Potted",
            "perennial",
            "columnar",
            true,
            [9, 12],
            &["full", "part"],
            "low",
            64.0,
            16.0,
            22.0,
            9.0,
            12.0,
            "slow",
            "foliage-conifer",
            "A tall sculptural fence-post cactus accent scaled for contemporary corners, sunrooms, and dry terraces.",
        )
        .with_traits(&["drought tolerant"])
        .with_snap(true),

        "Rabs Calathea Sandariana" => PlantProfile::base(
            "Goeppertia ornata 'Sanderiana'",
            "Plants/Indoor & Potted",
            "perennial",
            "hosta",
            true,
            [10, 12],
            &["part", "shade"],
            "medium",
            24.0,
            22.0,
            10.0,
            10.0,
            3.0,
            "medium",
            "foliage-dark",
            "An ornamental indoor pinstripe calathea with glossy dark oval leaves thriving in indirect interior light.",
        )
        .with_traits(&["shade tolerant"])
        .with_snap(true),

        "Rabs Dracaena" => dracaena_base()
            .scaled(62.0, 32.0, 24.0, 14.0, 8.0)
            .with_foliage("foliage-green")
            .with_desc("A full-height architectural dragon tree dracaena with sword-like leaf tufts for bright indoor rooms."),

        "Rabs Dracaena-Small" => dracaena_base()
            .scaled(34.0, 22.0, 14.0, 10.0, 5.0)
            .with_foliage("foliage-light")
            .with_desc("A compact young dracaena accent with upright radiating green blades for tabletops and tight corners."),

        "Rabs Fan Palm" => PlantProfile::base(
            "Licuala grandis",
            "Plants/Indoor & Potted",
            "palm",
            "palm-fan",
            true,
            [10, 12],
            &["part", "shade"],
            "medium",
            72.0,
            54.0,
            24.0,
            20.0,
            8.0,
            "slow",
            "foliage-green",
            "A graceful Vanuatu fan palm with pleated circular emerald fronds suited for bright interiors and covered lanais.",
        )
        .with_bark("bark-brown")
        .with_traits(&["shade tolerant"])
        .with_snap(true),

        "Rabs Fiddle Leaf Fig Large V1" => fiddle_fig_base()
            .with_form("oval")
            .scaled(96.0, 44.0, 36.0, 18.0, 8.0)
            .with_foliage("foliage-dark")
            .with_desc("A tall upright indoor fiddle-leaf fig tree with broad violin-shaped dark green leaves for double-height corners."),

        "Rabs Fiddle Leaf Fig Large-V2" => fiddle_fig_base()
            .with_form("round")
            .scaled(90.0, 52.0, 34.0, 22.0, 8.0)
            .with_foliage("foliage-green")
            .with_desc("A fuller broad-crowned fiddle-leaf fig floor tree with lush branching canopy for living rooms and lobbies."),

        "Rabs Fiddle Leaf-Medium" => fiddle_fig_base()
            .with_form("oval")
            .scaled(60.0, 32.0, 24.0, 14.0, 6.0)
            .with_foliage("foliage-dark")
            .with_snap(true)
            .with_desc("A medium indoor fiddle-leaf fig scaled for residential corners, offices, and bright dining rooms."),

        "Rabs Golden Pathos" => PlantProfile::base(
            "Epipremnum aureum",
            "Plants/Indoor & Potted",
            "groundcover",
            "hosta",
            true,
            [10, 12],
            &["part", "shade"],
            "medium",
            22.0,
            28.0,
            10.0,
            12.0,
            3.0,
            "fast",
            "foliage-light",
            "A lush golden pothos indoor foliage plant with heart-shaped bright green leaves suited for shelves and planters.",
        )
        .with_traits(&["shade tolerant"])
        .with_snap(true),

        "Rabs Monstera-V1" => monstera_base()
            .with_form("hosta")
            .scaled(28.0, 30.0, 12.0, 14.0, 3.0)
            .with_foliage("foliage-green")
            .with_desc("A compact young Monstera deliciosa with bold broad tropical leaves suited for side tables and bright alcoves."),

        "Rabs Monstera-V2" => monstera_base()
            .with_form("hosta")
            .scaled(40.0, 42.0, 16.0, 18.0, 4.0)
            .with_foliage("foliage-dark")
            .with_desc("A medium indoor Monstera deliciosa with lush dark-green broad foliage forming an open floor clump."),

        "Rabs Monstera-V3" => monstera_base()
            .with_form("fern")
            .scaled(48.0, 50.0, 18.0, 20.0, 5.0)
            .with_foliage("foliage-green")
            .with_desc("An arching mature Monstera deliciosa with radiating sculptural tropical fronds for modern living areas."),

        "Rabs Monstera-V4" => monstera_base()
            .with_form("upright-shrub")
            .scaled(66.0, 46.0, 24.0, 18.0, 6.0)
            .with_foliage("foliage-dark")
            .with_desc("A tall climbing Swiss cheese plant specimen trained upright with dense deep-green tropical foliage."),

        "Rabs Monstera-V5" => monstera_base()
            .with_form("fern")
            .scaled(56.0, 58.0, 20.0, 22.0, 5.0)
            .with_foliage("foliage-dark")
            .with_desc("A broad statement Monstera deliciosa with sweeping dark emerald leaves for spacious interiors and sunrooms."),

        "Rabs Silver Dollar Eucalyptus" => PlantProfile::base(
            "Eucalyptus cinerea",
            "Plants/Shrubs",
            "shrub",
            "upright-shrub",
            true,
            [8, 11],
            &["full"],
            "low",
            78.0,
            54.0,
            24.0,
            18.0,
            6.0,
            "fast",
            "foliage-blue",
            "An aromatic multi-stemmed silver dollar eucalyptus shrub prized for round silvery-blue evergreen foliage.",
        )
        .with_bark("bark-gray")
        .with_traits(&["drought tolerant", "fragrant", "deer resistant"]),

        "Rabs Silver Dollar Eucalyptus Tree" => PlantProfile::base(
            "Eucalyptus cinerea",
            "Plants/Trees/Evergreen",
            "evergreen-tree",
            "oval",
            true,
            [8, 11],
            &["full"],
            "low",
            300.0,
            192.0,
            60.0,
            30.0,
            12.0,
            "fast",
            "foliage-blue",
            "A fast-growing ornamental silver dollar eucalyptus tree with luminous silvery-blue evergreen leaves and textured gray bark.",
        )
        .with_bark("bark-gray")
        .with_traits(&["drought tolerant", "fragrant", "deer resistant"]),

        "Rabs Snake Plant" => PlantProfile::base(
            "Dracaena trifasciata",
            "Plants/Indoor & Potted",
            "perennial",
            "strappy",
            true,
            [9, 12],
            &["part", "shade"],
            "low",
            32.0,
            16.0,
            14.0,
            8.0,
            4.0,
            "slow",
            "foliage-dark",
            "An architectural upright snake plant with stiff dark green sword blades that thrives in low-maintenance interiors.",
        )
        .with_traits(&["drought tolerant", "shade tolerant"])
        .with_snap(true),

        "Rabs Yucca Cane-Large" => PlantProfile::base(
            "Yucca gigantea",
            "Plants/Indoor & Potted",
            "palm",
            "palm-fan",
            true,
            [9, 12],
            &["full", "part"],
            "low",
            78.0,
            34.0,
            30.0,
            16.0,
            8.0,
            "slow",
            "foliage-green",
            "A tall spineless indoor yucca cane with woody stem and bold radiating crown of sword-shaped green leaves.",
        )
        .with_bark("bark-brown")
        .with_traits(&["drought tolerant"])
        .with_snap(true),

        "Rabs Yucca Cane-Medium" => PlantProfile::base(
            "Yucca gigantea",
            "Plants/Indoor & Potted",
            "perennial",
            "strappy",
            true,
            [9, 12],
            &["full", "part"],
            "low",
            52.0,
            26.0,
            20.0,
            12.0,
            6.0,
            "slow",
            "foliage-green",
            "A medium indoor yucca cane offering crisp architectural green blades for contemporary living rooms and patios.",
        )
        .with_bark("bark-brown")
        .with_traits(&["drought tolerant"])
        .with_snap(true),

        "Rabs Yucca Cane-Small" => PlantProfile::base(
            "Yucca gigantea",
            "Plants/Indoor & Potted",
            "perennial",
            "strappy",
            true,
            [9, 12],
            &["full", "part"],
            "low",
            30.0,
            18.0,
            12.0,
            10.0,
            4.0,
            "slow",
            "foliage-light",
            "A compact dwarf indoor yucca cane with bright spiky foliage suited for tabletop planters and entry consoles.",
        )
        .with_bark("bark-brown")
        .with_traits(&["drought tolerant"])
        .with_snap(true),

        "Rabs ZZ Plant V1" => PlantProfile::base(
            "Zamioculcas zamiifolia",
            "Plants/Indoor & Potted",
            "perennial",
            "fern",
            true,
            [9, 12],
            &["part", "shade"],
            "low",
            28.0,
            24.0,
            12.0,
            10.0,
            4.0,
            "slow",
            "foliage-dark",
            "A resilient ZZ plant with arching waxy dark-emerald pinnate stems tolerating low light and infrequent watering.",
        )
        .with_traits(&["drought tolerant", "shade tolerant"])
        .with_snap(true),

        "Plante+_20" => PlantProfile::base(
            "Philodendron hederaceum",
            "Plants/Indoor & Potted",
            "perennial",
            "hosta",
            true,
            [10, 12],
            &["part", "shade"],
            "medium",
            24.0,
            24.0,
            10.0,
            10.0,
            3.0,
            "medium",
            "foliage-green",
            "A compact ornamental potted foliage plant with lush heart-shaped green leaves scaled for interior staging.",
        )
        .with_traits(&["shade tolerant"])
        .with_snap(true),

        "Ficus Plant in Pot 1" => PlantProfile::base(
            "Ficus benjamina",
            "Plants/Indoor & Potted",
            "evergreen-tree",
            "round",
            true,
            [10, 12],
            &["full", "part"],
            "medium",
            60.0,
            36.0,
            24.0,
            16.0,
            6.0,
            "medium",
            "foliage-green",
            "A compact indoor weeping fig scaled for container placement with glossy green canopy and slender pale-gray trunk.",
        )
        .with_bark("bark-gray")
        .with_snap(true),

        "Ficus Plant In Pot 2" => PlantProfile::base(
            "Ficus benjamina",
            "Plants/Indoor & Potted",
            "evergreen-tree",
            "weeping",
            true,
            [10, 12],
            &["full", "part"],
            "medium",
            78.0,
            44.0,
            30.0,
            18.0,
            8.0,
            "medium",
            "foliage-dark",
            "A taller weeping fig interior specimen with graceful cascading dark-green branches suited for sunlit corners.",
        )
        .with_bark("bark-gray")
        .with_snap(true),

        "Rabs Aracea Small" => PlantProfile::base(
            "Aglaonema modestum",
            "Plants/Indoor & Potted",
            "perennial",
            "hosta",
            true,
            [10, 12],
            &["part", "shade"],
            "medium",
            18.0,
            18.0,
            8.0,
            8.0,
            2.0,
            "slow",
            "foliage-green",
            "A small container-scaled araceae foliage plant with neat lance-shaped leaves for shelves and desks.",
        )
        .with_traits(&["shade tolerant"])
        .with_snap(true),

        "Rabs Potted Araceae" => PlantProfile::base(
            "Spathiphyllum wallisii",
            "Plants/Indoor & Potted",
            "perennial",
            "hosta",
            true,
            [10, 12],
            &["part", "shade"],
            "medium",
            32.0,
            30.0,
            14.0,
            14.0,
            4.0,
            "medium",
            "foliage-dark",
            "A full container peace-lily araceae with glossy deep green leaves and crisp white indoor spathe blooms.",
        )
        .with_bloom("Summer", "White spathes", "flower-white", &["White"], &["Summer"])
        .with_traits(&["shade tolerant"])
        .with_snap(true),

        "Rabs Potted Dracaena" => dracaena_base()
            .scaled(48.0, 26.0, 20.0, 12.0, 6.0)
            .with_foliage("foliage-dark")
            .with_desc("A container-scaled dracaena with dark spiky strap foliage suited for modern interior pots and foyers."),

        "Rabs Potted Dracaena V2" => dracaena_base()
            .scaled(54.0, 30.0, 22.0, 14.0, 6.0)
            .with_foliage("foliage-light")
            .with_desc("A fuller multi-tuft container dracaena with bright chartreuse-edged strap leaves for sunlit rooms."),

        "Small Potted Pathos" => PlantProfile::base(
            "Epipremnum aureum",
            "Plants/Indoor & Potted",
            "groundcover",
            "hosta",
            true,
            [10, 12],
            &["part", "shade"],
            "medium",
            14.0,
            16.0,
            8.0,
            8.0,
            2.0,
            "fast",
            "foliage-light",
            "A compact tabletop golden pothos with fresh trailing green leaves suited for kitchen counters and bookshelves.",
        )
        .with_traits(&["shade tolerant"])
        .with_snap(true),

        // -------------------------------------------------------------------
        // 3. Rabs CAD Trees (21 rows, species-accurate silhouettes)
        // -------------------------------------------------------------------
        "Rabs CAD Tree-Acacia" => PlantProfile::base(
            "Acacia baileyana",
            "Plants/Trees/Evergreen",
            "evergreen-tree",
            "spreading",
            true,
            [8, 11],
            &["full"],
            "low",
            288.0,
            300.0,
            60.0,
            36.0,
            12.0,
            "fast",
            "foliage-blue",
            "A spreading silvery-blue evergreen acacia tree bearing fragrant golden-yellow spring flower puffs.",
        )
        .with_bark("bark-gray")
        .with_bloom("Spring", "Golden yellow", "flower-yellow", &["Yellow"], &["Spring"])
        .with_traits(&["drought tolerant", "fragrant"]),

        "Rabs CAD Tree-Birch" => PlantProfile::base(
            "Betula pendula",
            "Plants/Trees/Deciduous",
            "deciduous-tree",
            "weeping",
            false,
            [2, 7],
            &["full"],
            "medium",
            480.0,
            300.0,
            72.0,
            30.0,
            18.0,
            "fast",
            "foliage-light",
            "A graceful silver birch with white papery bark, pendulous twigs, and shimmering golden yellow autumn foliage.",
        )
        .with_bark("bark-birch")
        .with_fall(Some("Clear golden yellow"), "foliage-yellow"),

        "Rabs CAD Tree-Coast Live Oak" => PlantProfile::base(
            "Quercus agrifolia",
            "Plants/Trees/Evergreen",
            "evergreen-tree",
            "spreading",
            true,
            [8, 10],
            &["full"],
            "low",
            540.0,
            660.0,
            72.0,
            36.0,
            25.0,
            "medium",
            "foliage-dark",
            "A broad sculpted California coast live oak with twisted gray limbs and a dense evergreen dark-green shade canopy.",
        )
        .with_bark("bark-gray")
        .with_traits(&["native", "drought tolerant"]),

        "Rabs CAD Tree-Deciduous 1" => PlantProfile::base(
            "Acer platanoides",
            "Plants/Trees/Deciduous",
            "deciduous-tree",
            "round",
            false,
            [4, 8],
            &["full"],
            "medium",
            540.0,
            456.0,
            84.0,
            36.0,
            20.0,
            "medium",
            "foliage-green",
            "A symmetrical rounded deciduous shade tree with broad dense canopy and clear yellow autumn foliage.",
        )
        .with_bark("bark-gray")
        .with_fall(Some("Golden yellow"), "foliage-yellow")
        .with_traits(&["urban tolerant"]),

        "Rabs CAD Tree-Deciduous 3" => PlantProfile::base(
            "Tilia cordata",
            "Plants/Trees/Deciduous",
            "deciduous-tree",
            "oval",
            false,
            [3, 7],
            &["full", "part"],
            "medium",
            600.0,
            384.0,
            84.0,
            32.0,
            22.0,
            "medium",
            "foliage-dark",
            "An upright oval deciduous linden street tree with heart-shaped dark green leaves and warm bronze-yellow fall color.",
        )
        .with_bark("bark-brown")
        .with_fall(Some("Warm yellow-bronze"), "foliage-bronze")
        .with_traits(&["urban tolerant", "fragrant"]),

        "Rabs CAD Tree-Evergreen 1" => cad_evergreen(
            "Picea abies",
            "conical",
            660.0,
            264.0,
            72.0,
            28.0,
            25.0,
            "foliage-conifer",
            "bark-brown",
            "A tall pyramidal Norway spruce conifer with sweeping evergreen boughs suited for windbreaks and site plans.",
        ),

        "Rabs CAD Tree-Evergreen 2" => cad_evergreen(
            "Picea pungens",
            "conical",
            540.0,
            216.0,
            60.0,
            24.0,
            25.0,
            "foliage-blue",
            "bark-gray",
            "A crisp silvery-blue Colorado spruce forming a dense tiered cone for architectural evergreen accents.",
        ),

        "Rabs CAD Tree-Evergreen 3" => cad_evergreen(
            "Cupressus sempervirens",
            "columnar",
            480.0,
            84.0,
            72.0,
            18.0,
            18.0,
            "foliage-dark",
            "bark-gray",
            "A narrow columnar Italian cypress lending strong vertical exclamation along formal drives and Mediterranean walls.",
        ),

        "Rabs CAD Tree-Evergreen 4" => cad_evergreen(
            "Pinus ponderosa",
            "pine",
            720.0,
            360.0,
            78.0,
            34.0,
            25.0,
            "foliage-green",
            "bark-brown",
            "A rugged open-tiered western pine with tufted green needle clusters and tall furrowed trunk.",
        ),

        "Rabs CAD Tree-Evergreen 5" => cad_evergreen(
            "Abies balsamea",
            "conical",
            600.0,
            216.0,
            66.0,
            24.0,
            25.0,
            "foliage-dark",
            "bark-gray",
            "A slender aromatic balsam fir with spire-like dark green foliage ideal for northern woodland sites.",
        ),

        "Rabs CAD Tree-Evergreen 6" => cad_evergreen(
            "Thuja plicata",
            "conical",
            360.0,
            144.0,
            54.0,
            20.0,
            18.0,
            "foliage-green",
            "bark-brown",
            "A medium evergreen cedar tree with soft draping foliage sprays suitable for residential side-yard screening.",
        ),

        "Rabs CAD Tree-Evergreen-7" => cad_evergreen(
            "Juniperus scopulorum",
            "columnar",
            288.0,
            96.0,
            48.0,
            18.0,
            15.0,
            "foliage-blue",
            "bark-brown",
            "An upright silvery-blue Rocky Mountain juniper suited for dry narrow borders and xeric screens.",
        ),

        "Rabs CAD Tree-Evergreen-8" => PlantProfile::base(
            "Magnolia grandiflora",
            "Plants/Trees/Evergreen",
            "evergreen-tree",
            "oval",
            true,
            [7, 9],
            &["full", "part"],
            "medium",
            480.0,
            324.0,
            72.0,
            32.0,
            20.0,
            "medium",
            "foliage-dark",
            "A stately broadleaf evergreen southern magnolia with glossy dark foliage and large fragrant white summer flowers.",
        )
        .with_bark("bark-gray")
        .with_bloom("Summer", "Fragrant white", "flower-white", &["White"], &["Summer"])
        .with_traits(&["native", "fragrant"]),

        "Rabs CAD Tree-Grape Ivy" => PlantProfile::base(
            "Cissus rhombifolia",
            "Plants/Shrubs",
            "shrub",
            "upright-shrub",
            true,
            [9, 12],
            &["part", "shade"],
            "medium",
            96.0,
            48.0,
            24.0,
            16.0,
            5.0,
            "fast",
            "foliage-green",
            "A trained evergreen grape ivy arbor accent with glossy lobed green foliage for patios and trellises.",
        )
        .with_bark("bark-brown")
        .with_traits(&["shade tolerant"])
        .with_snap(true),

        "Rabs CAD Tree-Holly Oak Tree" => PlantProfile::base(
            "Quercus ilex",
            "Plants/Trees/Evergreen",
            "evergreen-tree",
            "round",
            true,
            [7, 10],
            &["full"],
            "low",
            540.0,
            480.0,
            72.0,
            36.0,
            25.0,
            "slow",
            "foliage-dark",
            "A dense rounded evergreen holly oak with dark leathery foliage and high tolerance for coastal wind and drought.",
        )
        .with_bark("bark-gray")
        .with_traits(&["drought tolerant", "salt tolerant"]),

        "Rabs CAD Tree-Home Oak Tree" => PlantProfile::base(
            "Quercus ilex",
            "Plants/Trees/Evergreen",
            "evergreen-tree",
            "spreading",
            true,
            [7, 10],
            &["full"],
            "low",
            480.0,
            540.0,
            72.0,
            40.0,
            25.0,
            "slow",
            "foliage-conifer",
            "A broad spreading Mediterranean holm oak providing year-round shade over courtyards and paved terraces.",
        )
        .with_bark("bark-gray")
        .with_traits(&["drought tolerant", "urban tolerant"]),

        "Rabs CAD Tree-Maple" => PlantProfile::base(
            "Acer rubrum",
            "Plants/Trees/Deciduous",
            "deciduous-tree",
            "oval",
            false,
            [3, 9],
            &["full", "part"],
            "medium",
            600.0,
            420.0,
            84.0,
            34.0,
            20.0,
            "fast",
            "foliage-green",
            "A fast-growing native red maple shade tree with tidy oval crown and brilliant scarlet autumn foliage.",
        )
        .with_bark("bark-gray")
        .with_fall(Some("Brilliant scarlet red"), "foliage-scarlet")
        .with_traits(&["native", "urban tolerant"]),

        "Rabs CAD Tree-Palm 1" => PlantProfile::base(
            "Washingtonia robusta",
            "Plants/Trees/Palms",
            "palm",
            "palm-fan",
            true,
            [9, 11],
            &["full"],
            "low",
            540.0,
            180.0,
            96.0,
            48.0,
            18.0,
            "fast",
            "foliage-green",
            "A tall slender Mexican fan palm crowned with radial pleated green fronds for warm coastal avenues.",
        )
        .with_bark("bark-brown")
        .with_traits(&["drought tolerant", "salt tolerant"]),

        "Rabs CAD Tree-Palm 2" => PlantProfile::base(
            "Phoenix canariensis",
            "Plants/Trees/Palms",
            "palm",
            "palm-feather",
            true,
            [9, 11],
            &["full"],
            "low",
            420.0,
            288.0,
            72.0,
            60.0,
            20.0,
            "slow",
            "foliage-dark",
            "A bold Canary Island date palm with stout trunk and sweeping crown of arching dark feather fronds.",
        )
        .with_bark("bark-brown")
        .with_traits(&["drought tolerant", "salt tolerant"]),

        "Rabs CAD Tree-Pine" => PlantProfile::base(
            "Pinus sylvestris",
            "Plants/Trees/Evergreen",
            "evergreen-tree",
            "pine",
            true,
            [3, 7],
            &["full"],
            "low",
            540.0,
            348.0,
            72.0,
            30.0,
            22.0,
            "medium",
            "foliage-blue",
            "A picturesque hardy Scots pine with open layered boughs, blue-green needles, and warm reddish-brown bark.",
        )
        .with_bark("bark-brown")
        .with_traits(&["drought tolerant", "deer resistant"]),

        "Rabs CAD Tree-Pomegranate" => PlantProfile::base(
            "Punica granatum",
            "Plants/Trees/Deciduous",
            "deciduous-tree",
            "round",
            false,
            [7, 10],
            &["full"],
            "low",
            180.0,
            144.0,
            48.0,
            28.0,
            10.0,
            "medium",
            "foliage-light",
            "A compact ornamental fruit tree bearing glossy bright green foliage, vivid orange-red summer flowers, and yellow fall color.",
        )
        .with_bark("bark-brown")
        .with_fall(Some("Bright yellow"), "foliage-yellow")
        .with_bloom("Summer", "Orange-red", "flower-orange", &["Orange", "Red"], &["Summer"])
        .with_traits(&["drought tolerant", "attracts pollinators"]),

        // -------------------------------------------------------------------
        // 4. Rabs Trees (44 rows, species & size/form variants)
        // -------------------------------------------------------------------
        "Rabs Birch Tree" => PlantProfile::base(
            "Betula nigra",
            "Plants/Trees/Deciduous",
            "deciduous-tree",
            "oval",
            false,
            [4, 9],
            &["full", "part"],
            "high",
            540.0,
            360.0,
            84.0,
            34.0,
            18.0,
            "fast",
            "foliage-green",
            "A heat-tolerant native river birch with peeling pale bark, airy upright crown, and clear golden yellow fall foliage.",
        )
        .with_bark("bark-birch")
        .with_fall(Some("Golden yellow"), "foliage-yellow")
        .with_traits(&["native"]),

        "Rabs Birch Tree V2" => PlantProfile::base(
            "Betula nigra",
            "Plants/Trees/Deciduous",
            "deciduous-tree",
            "spreading",
            false,
            [4, 9],
            &["full", "part"],
            "high",
            480.0,
            420.0,
            72.0,
            42.0,
            18.0,
            "fast",
            "foliage-light",
            "A broad multi-stemmed river birch specimen with bright white-tinted bark and wide dappled shade canopy.",
        )
        .with_bark("bark-white")
        .with_fall(Some("Warm buttery yellow"), "foliage-yellow")
        .with_traits(&["native"]),

        "Rabs Cedar Tree V4-Low Poly" => PlantProfile::base(
            "Cedrus deodara",
            "Plants/Trees/Evergreen",
            "evergreen-tree",
            "conical",
            true,
            [7, 9],
            &["full"],
            "low",
            600.0,
            300.0,
            72.0,
            32.0,
            25.0,
            "medium",
            "foliage-blue",
            "A stately pyramidal Deodar cedar with graceful blue-green needle tiers and softly drooping branch tips.",
        )
        .with_bark("bark-gray")
        .with_traits(&["drought tolerant", "deer resistant"]),

        "Rabs Cedar Tree-Low Poly V2" => PlantProfile::base(
            "Cedrus deodara",
            "Plants/Trees/Evergreen",
            "evergreen-tree",
            "pine",
            true,
            [7, 9],
            &["full"],
            "low",
            480.0,
            276.0,
            64.0,
            30.0,
            22.0,
            "medium",
            "foliage-conifer",
            "An open-tiered mature Deodar cedar variant with horizontal evergreen boughs and rich conifer-green needles.",
        )
        .with_bark("bark-brown")
        .with_traits(&["drought tolerant", "deer resistant"]),

        "Rabs Cedar-Weeping" => PlantProfile::base(
            "Cedrus deodara 'Pendula'",
            "Plants/Trees/Evergreen",
            "evergreen-tree",
            "weeping",
            true,
            [7, 9],
            &["full"],
            "low",
            240.0,
            216.0,
            48.0,
            30.0,
            15.0,
            "slow",
            "foliage-blue",
            "A dramatic weeping evergreen cedar with cascading blue-green foliage curtains for focal garden beds.",
        )
        .with_bark("bark-gray")
        .with_traits(&["drought tolerant", "deer resistant"]),

        "Rabs Cucumber Tree-Large" => cucumber_tree_base()
            .with_form("oval")
            .scaled(780.0, 540.0, 96.0, 36.0, 25.0)
            .with_desc("A grand mature native cucumber magnolia shade tree with bold oval crown, large glossy leaves, and subtle yellow-green spring flowers."),

        "Rabs Cucumber Tree-Small" => cucumber_tree_base()
            .with_form("round")
            .scaled(420.0, 312.0, 66.0, 30.0, 18.0)
            .with_desc("A compact young cucumber magnolia with neat rounded canopy suited for residential lawns and woodland margins."),

        "Rabs Douglas Fir" => douglas_fir_base()
            .scaled(900.0, 264.0, 84.0, 28.0, 30.0)
            .with_foliage("foliage-conifer")
            .with_desc("A towering mature Pacific Northwest Douglas fir with dense conical spire and deeply furrowed brown bark."),

        "Rabs Douglas Fir 1" => douglas_fir_base()
            .scaled(720.0, 228.0, 72.0, 26.0, 25.0)
            .with_foliage("foliage-dark")
            .with_desc("A mid-height established Douglas fir with lush dark evergreen tiers suited for perimeter groves."),

        "Rabs Douglas Fir 2" => douglas_fir_base()
            .scaled(504.0, 180.0, 60.0, 24.0, 20.0)
            .with_foliage("foliage-green")
            .with_desc("A young vigorous Douglas fir with bright green soft needles scaled for residential yards and slope plantings."),

        "Rabs Elm Tree" => PlantProfile::base(
            "Ulmus americana",
            "Plants/Trees/Deciduous",
            "deciduous-tree",
            "spreading",
            false,
            [3, 9],
            &["full"],
            "medium",
            780.0,
            660.0,
            96.0,
            42.0,
            25.0,
            "fast",
            "foliage-green",
            "A classic vase-shaped American elm with high arching limbs creating cathedral-like street and lawn shade.",
        )
        .with_bark("bark-gray")
        .with_fall(Some("Golden yellow"), "foliage-yellow")
        .with_traits(&["native", "urban tolerant"]),

        "Rabs Elm Tree V2" => PlantProfile::base(
            "Ulmus americana",
            "Plants/Trees/Deciduous",
            "deciduous-tree",
            "round",
            false,
            [3, 9],
            &["full"],
            "medium",
            660.0,
            540.0,
            84.0,
            36.0,
            22.0,
            "fast",
            "foliage-dark",
            "A full-crowned rounded American elm variant with dense dark green summer foliage and clear yellow autumn color.",
        )
        .with_bark("bark-gray")
        .with_fall(Some("Clear yellow"), "foliage-yellow")
        .with_traits(&["native", "urban tolerant"]),

        "Rabs Maple V3" => sugar_maple_base()
            .with_form("oval")
            .scaled(480.0, 336.0, 72.0, 30.0, 20.0)
            .with_foliage("foliage-green")
            .with_fall(Some("Bright golden orange"), "foliage-orange")
            .with_desc("A compact young sugar maple with tidy oval crown turning bright golden orange in autumn."),

        "Rabs Maple V7" => sugar_maple_base()
            .with_form("round")
            .scaled(660.0, 480.0, 84.0, 36.0, 25.0)
            .with_foliage("foliage-green")
            .with_fall(Some("Fiery scarlet and orange"), "foliage-scarlet")
            .with_desc("A mature rounded sugar maple shade tree delivering dense summer canopy and fiery scarlet autumn foliage."),

        "Rabs Maple V10" => sugar_maple_base()
            .with_form("spreading")
            .scaled(720.0, 576.0, 96.0, 42.0, 30.0)
            .with_foliage("foliage-dark")
            .with_fall(Some("Luminous autumn gold"), "foliage-yellow")
            .with_desc("A broad spreading estate sugar maple with deep green summer leaves and luminous golden fall color."),

        "Rabs Maple V11" => sugar_maple_base()
            .with_form("oval")
            .scaled(780.0, 492.0, 96.0, 36.0, 30.0)
            .with_foliage("foliage-light")
            .with_fall(Some("Rich copper-orange"), "foliage-autumn")
            .with_desc("A tall stately upright sugar maple with vigorous crown and rich copper-orange autumn display."),

        "Rabs Oak Low Poly Rab" => PlantProfile::base(
            "Quercus alba",
            "Plants/Trees/Deciduous",
            "deciduous-tree",
            "round",
            false,
            [3, 9],
            &["full"],
            "medium",
            720.0,
            660.0,
            84.0,
            36.0,
            30.0,
            "slow",
            "foliage-green",
            "A majestic native white oak with rounded crown, deeply lobed green leaves, and wine-russet autumn color.",
        )
        .with_bark("bark-gray")
        .with_fall(Some("Wine red and russet"), "foliage-bronze")
        .with_traits(&["native"]),

        "Rabs Oak Low Poly V2" => PlantProfile::base(
            "Quercus alba",
            "Plants/Trees/Deciduous",
            "deciduous-tree",
            "spreading",
            false,
            [3, 9],
            &["full"],
            "medium",
            660.0,
            720.0,
            84.0,
            42.0,
            30.0,
            "slow",
            "foliage-dark",
            "A wide-limbed mature white oak specimen spreading broadly across open lawns and estate landscapes.",
        )
        .with_bark("bark-gray")
        .with_fall(Some("Deep russet"), "foliage-autumn")
        .with_traits(&["native"]),

        "Rabs Oak-English" => PlantProfile::base(
            "Quercus robur",
            "Plants/Trees/Deciduous",
            "deciduous-tree",
            "oval",
            false,
            [4, 8],
            &["full"],
            "medium",
            660.0,
            540.0,
            84.0,
            34.0,
            28.0,
            "medium",
            "foliage-dark",
            "A sturdy English oak with stout furrowed brown trunk, dense dark green lobed foliage, and warm bronze fall color.",
        )
        .with_bark("bark-brown")
        .with_fall(Some("Warm bronze-brown"), "foliage-bronze")
        .with_traits(&["urban tolerant"]),

        "Rabs Oak-Live 1" => PlantProfile::base(
            "Quercus virginiana",
            "Plants/Trees/Evergreen",
            "evergreen-tree",
            "spreading",
            true,
            [8, 10],
            &["full"],
            "low",
            540.0,
            840.0,
            72.0,
            48.0,
            30.0,
            "medium",
            "foliage-dark",
            "A sprawling southern live oak with sweeping evergreen boughs spanning wide coastal avenues and lawns.",
        )
        .with_bark("bark-gray")
        .with_traits(&["native", "salt tolerant", "drought tolerant"]),

        "Rabs Oak-Live 2" => PlantProfile::base(
            "Quercus virginiana",
            "Plants/Trees/Evergreen",
            "evergreen-tree",
            "round",
            true,
            [8, 10],
            &["full"],
            "low",
            480.0,
            660.0,
            66.0,
            40.0,
            25.0,
            "medium",
            "foliage-green",
            "A rounded southern live oak specimen with dense year-round foliage suited for residential shade.",
        )
        .with_bark("bark-gray")
        .with_traits(&["native", "salt tolerant", "drought tolerant"]),

        "Rabs Palm Tree Large-1" => palm_base("Syagrus romanzoffiana", "palm-feather")
            .scaled(480.0, 240.0, 84.0, 48.0, 18.0)
            .with_foliage("foliage-green")
            .with_desc("A tall graceful queen palm with smooth ringed trunk and feathery arching bright green fronds."),

        "Rabs Palm Tree Large-2" => palm_base("Washingtonia robusta", "palm-fan")
            .scaled(564.0, 204.0, 96.0, 48.0, 20.0)
            .with_foliage("foliage-light")
            .with_desc("A soaring Mexican fan palm with high crown of radial pleated fronds for resort and coastal vistas."),

        "Rabs Palm Tree Medium" => palm_base("Archontophoenix cunninghamiana", "palm-feather")
            .scaled(336.0, 192.0, 66.0, 42.0, 15.0)
            .with_foliage("foliage-dark")
            .with_desc("A medium king palm with sleek trunk and lush dark emerald feather fronds suited for pool decks and patios."),

        "Rabs Palm Tree Small" => PlantProfile::base(
            "Trachycarpus fortunei",
            "Plants/Trees/Palms",
            "palm",
            "palm-fan",
            true,
            [7, 10],
            &["full", "part"],
            "medium",
            192.0,
            120.0,
            48.0,
            30.0,
            12.0,
            "slow",
            "foliage-conifer",
            "A cold-hardy compact windmill palm with fibrous trunk and neat deep-green fan fronds for sheltered courtyards.",
        )
        .with_bark("bark-brown")
        .with_traits(&["drought tolerant", "salt tolerant"]),

        "Rabs Pine Low Poly" => white_pine_base()
            .with_form("pine")
            .scaled(720.0, 384.0, 78.0, 34.0, 25.0)
            .with_foliage("foliage-conifer")
            .with_desc("A mature eastern white pine with horizontal plumed boughs and soft blue-green needle clusters."),

        "Rabs Pine Low Poly V2" => white_pine_base()
            .with_form("conical")
            .scaled(660.0, 312.0, 72.0, 30.0, 24.0)
            .with_foliage("foliage-green")
            .with_desc("A dense pyramidal eastern white pine retaining full lower evergreen boughs for tall natural screening."),

        "Rabs Pine Low Poly V3" => white_pine_base()
            .with_form("pine")
            .scaled(840.0, 444.0, 84.0, 38.0, 28.0)
            .with_foliage("foliage-dark")
            .with_desc("A towering old-growth eastern white pine with sculptural tiered branches and deep conifer-green crown."),

        "Rabs Pine Low Poly V4" => white_pine_base()
            .with_form("conical")
            .scaled(540.0, 264.0, 66.0, 28.0, 22.0)
            .with_foliage("foliage-blue")
            .with_desc("A glaucous blue-green eastern white pine variant with tidy symmetrical conical silhouette."),

        "Rabs Pine-Small" => white_pine_base()
            .with_form("conical")
            .scaled(288.0, 168.0, 48.0, 24.0, 15.0)
            .with_foliage("foliage-green")
            .with_desc("A compact young eastern white pine scaled for smaller yards, evergreen borders, and slope groupings."),

        "Rabs Red Oak Extra Large" => red_oak_base()
            .with_form("spreading")
            .scaled(960.0, 840.0, 108.0, 48.0, 30.0)
            .with_foliage("foliage-dark")
            .with_fall(Some("Deep crimson-russet"), "foliage-scarlet")
            .with_desc("A monumental estate northern red oak with broad spreading limbs and rich crimson-russet autumn foliage."),

        "Rabs Red Oak Tree Extra Large" => red_oak_base()
            .with_form("round")
            .scaled(912.0, 744.0, 102.0, 44.0, 30.0)
            .with_foliage("foliage-green")
            .with_fall(Some("Russet bronze-red"), "foliage-bronze")
            .with_desc("A grand full-canopy northern red oak offering high arching shade and classic bronze-red autumn color."),

        "Rabs Red Oak Tree Large" => red_oak_base()
            .with_form("round")
            .scaled(780.0, 624.0, 96.0, 38.0, 28.0)
            .with_foliage("foliage-green")
            .with_fall(Some("Russet red"), "foliage-bronze")
            .with_desc("A mature northern red oak shade tree with balanced rounded crown and glossy lobed green leaves."),

        "Rabs Red Oak Tree Large 2" => red_oak_base()
            .with_form("spreading")
            .scaled(744.0, 684.0, 90.0, 42.0, 28.0)
            .with_foliage("foliage-dark")
            .with_fall(Some("Deep red-orange"), "foliage-autumn")
            .with_desc("A wide-spreading mature northern red oak with stout branching and deep autumn red-orange display."),

        "Rabs Red Oak Tree Medium" => red_oak_base()
            .with_form("oval")
            .scaled(600.0, 468.0, 84.0, 34.0, 22.0)
            .with_foliage("foliage-green")
            .with_fall(Some("Warm red-russet"), "foliage-bronze")
            .with_desc("A mid-maturity northern red oak with upright oval crown suited for residential lawns and street plantings."),

        "Rabs Red Oak Tree Small" => red_oak_base()
            .with_form("oval")
            .scaled(420.0, 312.0, 72.0, 28.0, 18.0)
            .with_foliage("foliage-light")
            .with_fall(Some("Scarlet red"), "foliage-scarlet")
            .with_desc("A vigorous young northern red oak with fresh green summer leaves turning vivid scarlet in fall."),

        "Rabs Red Oak Tree Small 2" => red_oak_base()
            .with_form("round")
            .scaled(360.0, 288.0, 66.0, 26.0, 16.0)
            .with_foliage("foliage-green")
            .with_fall(Some("Russet orange"), "foliage-orange")
            .with_desc("A compact rounded young northern red oak scaled for front yards and courtyard framing."),

        "Rabs Red Oak Tree Small 3" => red_oak_base()
            .with_form("oval")
            .scaled(300.0, 228.0, 60.0, 24.0, 14.0)
            .with_foliage("foliage-green")
            .with_fall(Some("Bronze red"), "foliage-bronze")
            .with_desc("A slender nursery-stage northern red oak sapling ideal for new residential streetscapes."),

        "Rabs Redwood Tree Large" => redwood_base()
            .scaled(1080.0, 312.0, 96.0, 32.0, 30.0)
            .with_foliage("foliage-conifer")
            .with_desc("A soaring coast redwood conifer with narrow towering spire and thick cinnamon-brown bark."),

        "Rabs Redwood Tree Large 2" => redwood_base()
            .scaled(1020.0, 348.0, 90.0, 36.0, 30.0)
            .with_foliage("foliage-dark")
            .with_desc("A broad-based mature coast redwood with lush dark evergreen sprays extending low along the trunk."),

        "Rabs Redwood Tree Medium" => redwood_base()
            .scaled(720.0, 240.0, 78.0, 28.0, 25.0)
            .with_foliage("foliage-green")
            .with_desc("An established mid-height coast redwood bringing rich feathery evergreen texture to larger sites."),

        "Rabs Spring Snow Crabapple - Large" => crabapple_base()
            .with_form("spreading")
            .scaled(324.0, 300.0, 72.0, 34.0, 16.0)
            .with_foliage("foliage-green")
            .with_desc("A mature fruitless Spring Snow crabapple with broad spreading crown blanketed in fragrant pure white spring blossoms."),

        "Rabs Spring Snow Crabapple - Medium" => crabapple_base()
            .with_form("round")
            .scaled(240.0, 216.0, 60.0, 28.0, 14.0)
            .with_foliage("foliage-green")
            .with_desc("A medium rounded Spring Snow crabapple prized for clean fruitless habit and snowy white spring flowers."),

        "Rabs Spring Snow Crabapple - Small" => crabapple_base()
            .with_form("oval")
            .scaled(168.0, 144.0, 48.0, 24.0, 12.0)
            .with_foliage("foliage-light")
            .with_desc("A compact young Spring Snow crabapple scaled for entry walks, patio edges, and small urban lots."),

        other => {
            // Fallback for any future Plant inventory row added later.
            let (cat, kind, form, evergreen, h, s) = if is_indoor {
                ("Plants/Indoor & Potted", "perennial", "hosta", true, 30.0, 26.0)
            } else if is_cad_tree || row.folder.contains("Trees") {
                ("Plants/Trees/Deciduous", "deciduous-tree", "round", false, 480.0, 360.0)
            } else {
                ("Plants/Shrubs", "shrub", "mound", true, 42.0, 42.0)
            };
            let sci = if row.scientific.is_empty() {
                "Botanical cultivar"
            } else {
                row.scientific
            };
            let mut p = PlantProfile::base(
                sci,
                cat,
                kind,
                form,
                evergreen,
                [5, 9],
                &["full", "part"],
                "medium",
                h,
                s,
                (h * 0.25).max(8.0),
                (s * 0.3).max(8.0),
                10.0,
                "medium",
                "foliage-green",
                "An original HomeCraft procedural plant asset generated from inventory species metadata.",
            )
            .with_bark("bark-brown");
            if !evergreen {
                p = p.with_fall(Some("Warm autumn bronze"), "foliage-bronze");
            }
            let _ = other;
            p
        }
    }
}

fn arborvitae_base() -> PlantProfile {
    PlantProfile::base(
        "Thuja occidentalis",
        "Plants/Shrubs",
        "shrub",
        "columnar",
        true,
        [3, 8],
        &["full", "part"],
        "medium",
        156.0,
        42.0,
        36.0,
        16.0,
        12.0,
        "medium",
        "foliage-green",
        "An evergreen arborvitae with aromatic scale foliage.",
    )
    .with_bark("bark-brown")
    .with_traits(&["native", "deer resistant"])
}

fn boxwood_base() -> PlantProfile {
    PlantProfile::base(
        "Buxus sempervirens",
        "Plants/Shrubs",
        "shrub",
        "mound",
        true,
        [5, 9],
        &["full", "part"],
        "medium",
        36.0,
        36.0,
        14.0,
        14.0,
        8.0,
        "slow",
        "foliage-green",
        "An evergreen boxwood shrub.",
    )
    .with_bark("bark-brown")
    .with_traits(&["deer resistant", "urban tolerant"])
    .with_snap(true)
}

fn inkberry_base() -> PlantProfile {
    PlantProfile::base(
        "Ilex glabra 'Gem Box'",
        "Plants/Shrubs",
        "shrub",
        "mound",
        true,
        [5, 9],
        &["full", "part"],
        "medium",
        30.0,
        34.0,
        12.0,
        14.0,
        5.0,
        "slow",
        "foliage-dark",
        "A compact evergreen native inkberry holly.",
    )
    .with_bark("bark-brown")
    .with_traits(&["native", "deer resistant"])
    .with_snap(true)
}

fn juniper_base() -> PlantProfile {
    PlantProfile::base(
        "Juniperus communis",
        "Plants/Shrubs",
        "shrub",
        "mound",
        true,
        [2, 7],
        &["full"],
        "low",
        30.0,
        54.0,
        12.0,
        20.0,
        8.0,
        "slow",
        "foliage-conifer",
        "A hardy evergreen juniper shrub.",
    )
    .with_bark("bark-brown")
    .with_traits(&["native", "drought tolerant", "deer resistant"])
    .with_snap(true)
}

fn spurge_base() -> PlantProfile {
    PlantProfile::base(
        "Euphorbia sikkimensis",
        "Plants/Perennials & Grasses",
        "perennial",
        "upright-shrub",
        false,
        [5, 8],
        &["full", "part"],
        "medium",
        38.0,
        30.0,
        12.0,
        10.0,
        3.0,
        "medium",
        "foliage-green",
        "An upright Himalayan Sikkim spurge.",
    )
    .with_fall(Some("Warm orange-gold"), "foliage-orange")
    .with_bloom(
        "Summer",
        "Chartreuse-yellow bracts",
        "flower-yellow",
        &["Yellow"],
        &["Summer"],
    )
    .with_traits(&["deer resistant", "attracts pollinators"])
    .with_snap(true)
}

fn dracaena_base() -> PlantProfile {
    PlantProfile::base(
        "Dracaena draco",
        "Plants/Indoor & Potted",
        "perennial",
        "strappy",
        true,
        [10, 12],
        &["full", "part"],
        "low",
        48.0,
        26.0,
        20.0,
        12.0,
        6.0,
        "slow",
        "foliage-green",
        "An architectural indoor dracaena.",
    )
    .with_bark("bark-brown")
    .with_traits(&["drought tolerant"])
    .with_snap(true)
}

fn fiddle_fig_base() -> PlantProfile {
    PlantProfile::base(
        "Ficus lyrata",
        "Plants/Indoor & Potted",
        "evergreen-tree",
        "oval",
        true,
        [10, 12],
        &["full", "part"],
        "medium",
        84.0,
        44.0,
        30.0,
        18.0,
        8.0,
        "medium",
        "foliage-dark",
        "An indoor fiddle-leaf fig tree.",
    )
    .with_bark("bark-brown")
}

fn monstera_base() -> PlantProfile {
    PlantProfile::base(
        "Monstera deliciosa",
        "Plants/Indoor & Potted",
        "perennial",
        "hosta",
        true,
        [10, 12],
        &["part", "shade"],
        "medium",
        40.0,
        42.0,
        16.0,
        18.0,
        4.0,
        "medium",
        "foliage-green",
        "A tropical indoor Monstera deliciosa.",
    )
    .with_traits(&["shade tolerant"])
    .with_snap(true)
}

fn cad_evergreen(
    botanical: &'static str,
    form: &'static str,
    height: f64,
    spread: f64,
    sh: f64,
    ss: f64,
    years: f64,
    foliage: &'static str,
    bark: &'static str,
    desc: &'static str,
) -> PlantProfile {
    PlantProfile::base(
        botanical,
        "Plants/Trees/Evergreen",
        "evergreen-tree",
        form,
        true,
        [3, 8],
        &["full"],
        "low",
        height,
        spread,
        sh,
        ss,
        years,
        "medium",
        foliage,
        desc,
    )
    .with_bark(bark)
    .with_traits(&["drought tolerant", "deer resistant"])
}

fn cucumber_tree_base() -> PlantProfile {
    PlantProfile::base(
        "Magnolia acuminata",
        "Plants/Trees/Deciduous",
        "deciduous-tree",
        "oval",
        false,
        [4, 8],
        &["full", "part"],
        "medium",
        720.0,
        480.0,
        90.0,
        36.0,
        25.0,
        "medium",
        "foliage-green",
        "A native deciduous cucumber magnolia tree.",
    )
    .with_bark("bark-brown")
    .with_fall(Some("Golden yellow-bronze"), "foliage-yellow")
    .with_bloom(
        "Spring",
        "Greenish-yellow",
        "flower-yellow",
        &["Yellow"],
        &["Spring"],
    )
    .with_traits(&["native"])
}

fn douglas_fir_base() -> PlantProfile {
    PlantProfile::base(
        "Pseudotsuga menziesii",
        "Plants/Trees/Evergreen",
        "evergreen-tree",
        "conical",
        true,
        [4, 7],
        &["full"],
        "medium",
        720.0,
        240.0,
        72.0,
        26.0,
        25.0,
        "medium",
        "foliage-conifer",
        "A native Pacific Northwest Douglas fir.",
    )
    .with_bark("bark-brown")
    .with_traits(&["native"])
}

fn sugar_maple_base() -> PlantProfile {
    PlantProfile::base(
        "Acer saccharum",
        "Plants/Trees/Deciduous",
        "deciduous-tree",
        "oval",
        false,
        [3, 8],
        &["full", "part"],
        "medium",
        660.0,
        480.0,
        84.0,
        36.0,
        25.0,
        "medium",
        "foliage-green",
        "A classic native sugar maple shade tree.",
    )
    .with_bark("bark-gray")
    .with_fall(Some("Orange and scarlet"), "foliage-orange")
    .with_traits(&["native"])
}

fn palm_base(botanical: &'static str, form: &'static str) -> PlantProfile {
    PlantProfile::base(
        botanical,
        "Plants/Trees/Palms",
        "palm",
        form,
        true,
        [9, 11],
        &["full"],
        "low",
        420.0,
        216.0,
        72.0,
        42.0,
        18.0,
        "medium",
        "foliage-green",
        "A warm-climate ornamental palm tree.",
    )
    .with_bark("bark-brown")
    .with_traits(&["drought tolerant", "salt tolerant"])
}

fn white_pine_base() -> PlantProfile {
    PlantProfile::base(
        "Pinus strobus",
        "Plants/Trees/Evergreen",
        "evergreen-tree",
        "pine",
        true,
        [3, 8],
        &["full"],
        "low",
        720.0,
        360.0,
        78.0,
        32.0,
        25.0,
        "fast",
        "foliage-conifer",
        "A native eastern white pine.",
    )
    .with_bark("bark-brown")
    .with_traits(&["native"])
}

fn red_oak_base() -> PlantProfile {
    PlantProfile::base(
        "Quercus rubra",
        "Plants/Trees/Deciduous",
        "deciduous-tree",
        "round",
        false,
        [3, 8],
        &["full"],
        "medium",
        780.0,
        624.0,
        96.0,
        38.0,
        28.0,
        "medium",
        "foliage-green",
        "A vigorous native northern red oak.",
    )
    .with_bark("bark-brown")
    .with_fall(Some("Russet red"), "foliage-bronze")
    .with_traits(&["native", "urban tolerant"])
}

fn redwood_base() -> PlantProfile {
    PlantProfile::base(
        "Sequoia sempervirens",
        "Plants/Trees/Evergreen",
        "evergreen-tree",
        "conical",
        true,
        [7, 9],
        &["full", "part"],
        "medium",
        960.0,
        300.0,
        90.0,
        32.0,
        30.0,
        "fast",
        "foliage-conifer",
        "A towering native coast redwood.",
    )
    .with_bark("bark-brown")
    .with_traits(&["native"])
}

fn crabapple_base() -> PlantProfile {
    PlantProfile::base(
        "Malus 'Spring Snow'",
        "Plants/Trees/Deciduous",
        "deciduous-tree",
        "round",
        false,
        [4, 8],
        &["full"],
        "medium",
        240.0,
        216.0,
        60.0,
        28.0,
        14.0,
        "medium",
        "foliage-green",
        "A fruitless flowering Spring Snow crabapple.",
    )
    .with_bark("bark-brown")
    .with_fall(Some("Clear golden yellow"), "foliage-yellow")
    .with_bloom(
        "Spring",
        "Fragrant pure white",
        "flower-white",
        &["White"],
        &["Spring"],
    )
    .with_traits(&["fragrant", "attracts pollinators", "urban tolerant"])
}

fn push_unique_kw(out: &mut Vec<CString>, seen: &mut HashSet<String>, raw: &str) {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\u{2014}') {
        return;
    }
    let key = trimmed.to_ascii_lowercase();
    if seen.insert(key) {
        out.push(cstr(trimmed));
    }
}

fn build_plant_item(row: Row, spec: &PlantProfile) -> (CString, Owned) {
    let id_str = row.id();
    let id_c = cstr(&id_str);
    let spread_5 = growth_at_5(spec.start_spread, spec.spread, spec.years);
    let height_5 = growth_at_5(spec.start_height, spec.height, spec.years);

    let mut item = Owned::empty_object();
    {
        let mut e = item.edit();
        set_str(&mut e, c"id", &id_str);
        set_str(&mut e, c"name", row.name);
        set_str(&mut e, c"category", spec.category);
        set_num(&mut e, c"width", spread_5);
        set_num(&mut e, c"height", height_5);
        set_num(&mut e, c"depth", spread_5);
        set_str(&mut e, c"layer", "plants");
        set_str(&mut e, c"mount", "floor");

        {
            let mut slots = e.ensure_object(c"slots");
            set_str(&mut slots, c"trunk", spec.bark.unwrap_or("bark-brown"));
            set_str(&mut slots, c"foliage", spec.foliage);
            set_str(
                &mut slots,
                c"flowers",
                spec.flower_mat.unwrap_or("foliage-flowering"),
            );
            if !spec.evergreen {
                set_str(
                    &mut slots,
                    c"fall",
                    spec.fall_mat.unwrap_or("foliage-dormant"),
                );
            }
        }

        e.set_flag(c"snapToWalls", spec.snap_to_walls);

        let mut kw_seen = HashSet::new();
        let mut kw_owned = Vec::new();
        push_unique_kw(&mut kw_owned, &mut kw_seen, spec.botanical);
        push_unique_kw(&mut kw_owned, &mut kw_seen, type_label(spec.kind));
        push_unique_kw(
            &mut kw_owned,
            &mut kw_seen,
            if spec.evergreen {
                "evergreen"
            } else {
                "deciduous"
            },
        );
        push_unique_kw(&mut kw_owned, &mut kw_seen, "plant");
        push_unique_kw(&mut kw_owned, &mut kw_seen, "landscape");
        if !row.common.is_empty() {
            push_unique_kw(&mut kw_owned, &mut kw_seen, row.common);
        }
        if !row.scientific.is_empty() {
            push_unique_kw(&mut kw_owned, &mut kw_seen, row.scientific);
        }
        if !row.variety.is_empty() {
            push_unique_kw(&mut kw_owned, &mut kw_seen, row.variety);
        }
        if row.folder.contains("Potted Plants") || row.folder.contains("Plants-RD") {
            push_unique_kw(&mut kw_owned, &mut kw_seen, "indoor");
            push_unique_kw(&mut kw_owned, &mut kw_seen, "potted");
        }
        if row.folder.contains("CAD Trees") {
            push_unique_kw(&mut kw_owned, &mut kw_seen, "CAD tree");
        }
        if let Some((_, color)) = spec.bloom {
            push_unique_kw(&mut kw_owned, &mut kw_seen, "flowering");
            push_unique_kw(&mut kw_owned, &mut kw_seen, color);
        }
        for &tr in spec.traits {
            push_unique_kw(&mut kw_owned, &mut kw_seen, tr);
        }
        e.set_strings(c"keywords", kw_owned.iter().map(CString::as_c_str));

        {
            let mut p = e.ensure_object(c"plant");
            set_str(&mut p, c"id", &id_str);
            set_str(&mut p, c"name", row.name);
            set_str(&mut p, c"botanical", spec.botanical);
            set_str(&mut p, c"category", spec.category);
            set_str(&mut p, c"type", spec.kind);
            set_str(&mut p, c"form", spec.form);
            p.set_flag(c"evergreen", spec.evergreen);
            set_nums(
                &mut p,
                c"zones",
                &[f64::from(spec.zones[0]), f64::from(spec.zones[1])],
            );
            let sun_cs: Vec<CString> = spec.sun.iter().map(|s| cstr(s)).collect();
            p.set_strings(c"sun", sun_cs.iter().map(CString::as_c_str));
            set_str(&mut p, c"water", spec.water);
            set_num(&mut p, c"height", spec.height);
            set_num(&mut p, c"spread", spec.spread);
            {
                let mut start = p.ensure_object(c"start");
                set_num(&mut start, c"height", spec.start_height);
                set_num(&mut start, c"spread", spec.start_spread);
            }
            set_num(&mut p, c"years", spec.years);
            set_str(&mut p, c"growth", spec.growth);
            if let Some((season, color)) = spec.bloom {
                let mut bloom = p.ensure_object(c"bloom");
                set_str(&mut bloom, c"season", season);
                set_str(&mut bloom, c"color", color);
            }
            set_str(&mut p, c"foliage", spec.foliage);
            if let Some(bark) = spec.bark {
                set_str(&mut p, c"bark", bark);
            }
            if let Some(flower) = spec.flower_mat {
                set_str(&mut p, c"flower", flower);
            }
            if let Some(fall_desc) = spec.fall_desc {
                set_str(&mut p, c"fall", fall_desc);
            }
            set_str(&mut p, c"description", spec.description);
            set_str(&mut p, c"leafColor", leaf_color_for(spec.foliage));
            let fc_cs: Vec<CString> = spec.flower_colors.iter().map(|s| cstr(s)).collect();
            p.set_strings(c"flowerColors", fc_cs.iter().map(CString::as_c_str));
            let bl_cs: Vec<CString> = spec.blooms.iter().map(|s| cstr(s)).collect();
            p.set_strings(c"blooms", bl_cs.iter().map(CString::as_c_str));
            let tr_cs: Vec<CString> = spec.traits.iter().map(|s| cstr(s)).collect();
            p.set_strings(c"traits", tr_cs.iter().map(CString::as_c_str));
        }
    }

    (id_c, item)
}

// ---------------------------------------------------------------------------
// Procedural 3D mesh & 2D plan symbol builders for Distribution Path groups
// ---------------------------------------------------------------------------

struct MeshBuilder {
    verts: Vec<[f64; 3]>,
    faces: Vec<[u16; 4]>,
    slot_count: u16,
}

fn v3_sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn v3_cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn v3_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl MeshBuilder {
    fn new(slot_count: usize) -> Self {
        assert!((1..=8).contains(&slot_count));
        Self {
            verts: Vec::new(),
            faces: Vec::new(),
            slot_count: slot_count as u16,
        }
    }

    fn v(&mut self, x: f64, y: f64, z: f64) -> u16 {
        assert!(x.is_finite() && y.is_finite() && z.is_finite());
        let idx = u16::try_from(self.verts.len()).expect("vertex count overflow");
        self.verts.push([x, y, z]);
        idx
    }

    fn tri(&mut self, a: u16, b: u16, c: u16, slot: u16) {
        assert!(slot < self.slot_count);
        assert!(a != b && b != c && c != a);
        let n = v3_cross(
            v3_sub(self.verts[b as usize], self.verts[a as usize]),
            v3_sub(self.verts[c as usize], self.verts[a as usize]),
        );
        assert!(v3_dot(n, n) > 1e-8, "degenerate triangle in path mesh");
        self.faces.push([a, b, c, slot]);
    }

    fn quad(&mut self, a: u16, b: u16, c: u16, d: u16, slot: u16) {
        self.tri(a, b, c, slot);
        self.tri(a, c, d, slot);
    }

    /// Chamfered octagonal mulch planting bed sitting cleanly on y = 0..h.
    fn add_bed_strip(&mut self, hw: f64, hd: f64, h: f64, slot: u16) {
        let ch = (hd * 0.35).min(hw * 0.15).max(1.5);
        // CW in (x, +z) so top cap fan has +Y outward normal.
        let pts = [
            (-hw + ch, -hd),
            (hw - ch, -hd),
            (hw, -hd + ch),
            (hw, hd - ch),
            (hw - ch, hd),
            (-hw + ch, hd),
            (-hw, hd - ch),
            (-hw, -hd + ch),
        ];
        // Reverse to CW in (x, +z): (-hw+ch,-hd) -> (-hw,-hd+ch) -> (-hw,hd-ch) -> ...
        let ordered: [(f64, f64); 8] = [
            pts[0], pts[7], pts[6], pts[5], pts[4], pts[3], pts[2], pts[1],
        ];
        let mut bot = [0u16; 8];
        let mut top = [0u16; 8];
        for (i, &(x, z)) in ordered.iter().enumerate() {
            bot[i] = self.v(x, 0.0, z);
            top[i] = self.v(x, h, z);
        }
        for i in 1..7 {
            self.tri(top[0], top[i], top[i + 1], slot);
            self.tri(bot[0], bot[i + 1], bot[i], slot);
        }
        for i in 0..8 {
            let j = (i + 1) % 8;
            self.quad(bot[i], bot[j], top[j], top[i], slot);
        }
    }

    /// Watertight tapered cylinder/cone around `(cx, cz)` from `y0` to `y1`.
    fn add_frustum(
        &mut self,
        cx: f64,
        cz: f64,
        y0: f64,
        r0: f64,
        y1: f64,
        r1: f64,
        segs: usize,
        phase: f64,
        slot: u16,
    ) {
        assert!(segs >= 3 && y1 > y0 + 0.05 && (r0 > 0.05 || r1 > 0.05));
        let mut bot = Vec::with_capacity(segs);
        let mut top = Vec::with_capacity(segs);
        for i in 0..segs {
            let a = phase - TAU * (i as f64) / (segs as f64);
            let (cs, sn) = (a.cos(), a.sin());
            if r0 > 0.05 {
                bot.push(self.v(cx + cs * r0, y0, cz + sn * r0));
            }
            if r1 > 0.05 {
                top.push(self.v(cx + cs * r1, y1, cz + sn * r1));
            }
        }
        if r0 > 0.05 && r1 > 0.05 {
            let bc = self.v(cx, y0, cz);
            let tc = self.v(cx, y1, cz);
            for i in 0..segs {
                let j = (i + 1) % segs;
                self.quad(bot[i], bot[j], top[j], top[i], slot);
                self.tri(tc, top[i], top[j], slot);
                self.tri(bc, bot[j], bot[i], slot);
            }
        } else if r0 > 0.05 {
            let apex = self.v(cx, y1, cz);
            let bc = self.v(cx, y0, cz);
            for i in 0..segs {
                let j = (i + 1) % segs;
                self.tri(bot[i], bot[j], apex, slot);
                self.tri(bc, bot[j], bot[i], slot);
            }
        } else {
            let apex = self.v(cx, y0, cz);
            let tc = self.v(cx, y1, cz);
            for i in 0..segs {
                let j = (i + 1) % segs;
                self.tri(apex, top[j], top[i], slot);
                self.tri(tc, top[i], top[j], slot);
            }
        }
    }

    /// Watertight organically sculpted ellipsoid mound clamped above `floor_y`.
    fn add_mound(
        &mut self,
        cx: f64,
        cy: f64,
        cz: f64,
        rx: f64,
        ry: f64,
        rz: f64,
        rings: usize,
        segs: usize,
        phase: f64,
        rough: f64,
        floor_y: f64,
        slot: u16,
    ) {
        assert!(rings >= 2 && segs >= 5 && rx > 0.2 && ry > 0.2 && rz > 0.2);
        let mut grid: Vec<Vec<u16>> = Vec::with_capacity(rings);
        for r in 1..=rings {
            let frac = (r as f64) / ((rings + 1) as f64);
            let phi = -0.5 * PI + frac * PI;
            let (cp, sp) = (phi.cos(), phi.sin());
            let mut row = Vec::with_capacity(segs);
            for i in 0..segs {
                let theta = phase - TAU * (i as f64) / (segs as f64);
                let nx = cp * theta.cos();
                let ny = sp;
                let nz = cp * theta.sin();
                let wobble = 1.0
                    + rough
                        * ((2.7 * nx + 2.1 * nz + phase).sin() * (1.9 * ny - phase * 0.5).cos()
                            + 0.4 * (4.0 * theta + phase).cos());
                let x = cx + nx * rx * wobble;
                let y = (cy + ny * ry * wobble).max(floor_y);
                let z = cz + nz * rz * wobble;
                row.push(self.v(x, y, z));
            }
            grid.push(row);
        }
        let south = self.v(cx, (cy - ry).max(floor_y), cz);
        let north = self.v(cx, (cy + ry * (1.0 + rough * 0.35)).max(floor_y + 0.5), cz);
        for i in 0..segs {
            let j = (i + 1) % segs;
            self.tri(south, grid[0][j], grid[0][i], slot);
            self.tri(north, grid[rings - 1][i], grid[rings - 1][j], slot);
        }
        for r in 0..(rings - 1) {
            for i in 0..segs {
                let j = (i + 1) % segs;
                self.quad(grid[r][i], grid[r][j], grid[r + 1][j], grid[r + 1][i], slot);
            }
        }
    }

    /// Watertight star-lobed conifer bough tier tapering from `y0` to `y1`.
    fn add_conifer_tier(
        &mut self,
        cx: f64,
        cz: f64,
        y0: f64,
        y1: f64,
        r_outer: f64,
        r_inner: f64,
        lobes: usize,
        phase: f64,
        slot: u16,
    ) {
        let segs = lobes * 2;
        let mut rim = Vec::with_capacity(segs);
        for i in 0..segs {
            let a = phase - TAU * (i as f64) / (segs as f64);
            let r = if i % 2 == 0 { r_outer } else { r_inner };
            let drop = if i % 2 == 0 { 0.0 } else { (y1 - y0) * 0.14 };
            rim.push(self.v(cx + a.cos() * r, y0 + drop, cz + a.sin() * r));
        }
        let bc = self.v(cx, y0, cz);
        let apex = self.v(cx, y1, cz);
        for i in 0..segs {
            let j = (i + 1) % segs;
            self.tri(rim[i], rim[j], apex, slot);
            self.tri(bc, rim[j], rim[i], slot);
        }
    }

    /// Watertight two-segment arched 3D sword/grass blade prism.
    fn add_blade(
        &mut self,
        bx: f64,
        by: f64,
        bz: f64,
        az: f64,
        reach: f64,
        height: f64,
        half_w: f64,
        thick: f64,
        arch: f64,
        slot: u16,
    ) {
        let ox = az.cos();
        let oz = az.sin();
        let sx = -oz;
        let sz = ox;
        let b0 = self.v(bx + sx * half_w, by, bz + sz * half_w);
        let b1 = self.v(bx - sx * half_w, by, bz - sz * half_w);
        let b2 = self.v(bx + ox * thick, by, bz + oz * thick);

        let mx = bx + ox * reach * 0.52;
        let my = by + height * (0.62 + arch * 0.08);
        let mz = bz + oz * reach * 0.52;
        let mw = half_w * 0.62;
        let mt = thick * 0.62;
        let m0 = self.v(mx + sx * mw, my, mz + sz * mw);
        let m1 = self.v(mx - sx * mw, my, mz - sz * mw);
        let m2 = self.v(mx + ox * mt, my, mz + oz * mt);

        let tip = self.v(
            bx + ox * reach,
            by + height * (1.0 - arch * 0.18),
            bz + oz * reach,
        );

        let base = [b0, b1, b2];
        let mid = [m0, m1, m2];
        // Bottom cap (-Y outward)
        self.tri(b0, b1, b2, slot);
        // Side quads & tapered apex tris (outward normals)
        for i in 0..3 {
            let j = (i + 1) % 3;
            self.quad(base[j], base[i], mid[i], mid[j], slot);
            self.tri(mid[j], mid[i], tip, slot);
        }
    }

    fn finish(
        self,
        nominal_w: f64,
        nominal_d: f64,
        nominal_h: f64,
    ) -> (Vec<u8>, usize, usize, f64) {
        let count = self.verts.len();
        let triangles = self.faces.len();
        assert!((3..=65536).contains(&count), "invalid vertex count {count}");
        assert!(
            (1..=20000).contains(&triangles),
            "invalid triangle count {triangles}"
        );
        let mut xmin = f64::INFINITY;
        let mut xmax = f64::NEG_INFINITY;
        let mut ymin = f64::INFINITY;
        let mut ymax = f64::NEG_INFINITY;
        let mut zmin = f64::INFINITY;
        let mut zmax = f64::NEG_INFINITY;
        let mut max_abs = 0.0_f64;
        for &[x, y, z] in &self.verts {
            assert!(x.is_finite() && y.is_finite() && z.is_finite());
            assert!(y >= -1e-3, "path mesh dips below y=0 ({y})");
            xmin = xmin.min(x);
            xmax = xmax.max(x);
            ymin = ymin.min(y);
            ymax = ymax.max(y);
            zmin = zmin.min(z);
            zmax = zmax.max(z);
            max_abs = max_abs.max(x.abs()).max(y.abs()).max(z.abs());
        }
        let span_x = xmax - xmin;
        let span_z = zmax - zmin;
        let span_y = ymax - ymin;
        for (axis, drawn, size) in [
            ("width", span_x, nominal_w),
            ("depth", span_z, nominal_d),
            ("height", span_y, nominal_h),
        ] {
            assert!(
                drawn >= size * 0.5 - 1.0 && drawn <= size * 1.25 + 6.0,
                "path mesh {axis} {drawn:.2} outside tolerance for {size:.2}"
            );
        }
        assert!(
            (xmin + xmax).abs() <= nominal_w * 0.5 + 6.0
                && (zmin + zmax).abs() <= nominal_d * 0.5 + 6.0,
            "path mesh off-center"
        );
        assert!(max_abs > 1e-3);
        let scale = max_abs / 32767.0;

        let mut qverts = Vec::with_capacity(count);
        let mut bytes = Vec::with_capacity(count * 6 + triangles * 8);
        for &[x, y, z] in &self.verts {
            let qx = (x / scale).round().clamp(-32767.0, 32767.0) as i16;
            let qy = (y / scale).round().clamp(-32767.0, 32767.0) as i16;
            let qz = (z / scale).round().clamp(-32767.0, 32767.0) as i16;
            qverts.push([f64::from(qx), f64::from(qy), f64::from(qz)]);
            bytes.extend_from_slice(&qx.to_le_bytes());
            bytes.extend_from_slice(&qy.to_le_bytes());
            bytes.extend_from_slice(&qz.to_le_bytes());
        }
        for &[a, b, c, slot] in &self.faces {
            assert!((a as usize) < count && (b as usize) < count && (c as usize) < count);
            assert!(slot < self.slot_count);
            let n = v3_cross(
                v3_sub(qverts[b as usize], qverts[a as usize]),
                v3_sub(qverts[c as usize], qverts[a as usize]),
            );
            assert!(
                v3_dot(n, n) > 0.0,
                "path triangle collapsed after i16 quantization"
            );
            bytes.extend_from_slice(&a.to_le_bytes());
            bytes.extend_from_slice(&b.to_le_bytes());
            bytes.extend_from_slice(&c.to_le_bytes());
            bytes.extend_from_slice(&slot.to_le_bytes());
        }
        assert_eq!(bytes.len(), count * 6 + triangles * 8);
        assert_eq!(bytes.len() % 2, 0);
        (bytes, count, triangles, scale)
    }
}

struct SymBuilder {
    list: Owned,
}

impl SymBuilder {
    fn new() -> Self {
        Self {
            list: Owned::empty_array(),
        }
    }

    fn poly(
        &mut self,
        pts: &[(f64, f64)],
        fill: Option<&str>,
        stroke: &str,
        width: f64,
        closed: bool,
    ) {
        assert!(pts.len() >= 2);
        let mut node = Owned::empty_object();
        {
            let mut e = node.edit();
            set_str(&mut e, c"layer", "plants");
            set_str(&mut e, c"k", "poly");
            {
                let mut arr = e.ensure_array(c"pts");
                for &(x, y) in pts {
                    let mut p = arr.append_object();
                    set_num(&mut p, c"x", (x * 100.0).round() / 100.0);
                    set_num(&mut p, c"y", (y * 100.0).round() / 100.0);
                }
            }
            if let Some(fill_color) = fill {
                set_str(&mut e, c"fill", fill_color);
            }
            {
                let mut st = e.ensure_object(c"stroke");
                set_str(&mut st, c"color", stroke);
                set_num(&mut st, c"width", width);
            }
            if closed {
                e.set_flag(c"closed", true);
            }
        }
        assert!(self.list.edit().append_owned(node));
    }

    fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, stroke: &str, width: f64) {
        self.poly(&[(x0, y0), (x1, y1)], None, stroke, width, false);
    }

    fn bed_outline(&mut self, hw: f64, hd: f64, fill: &str, stroke: &str) {
        let ch = (hd * 0.35).min(hw * 0.15).max(1.5);
        self.poly(
            &[
                (-hw + ch, -hd),
                (hw - ch, -hd),
                (hw, -hd + ch),
                (hw, hd - ch),
                (hw - ch, hd),
                (-hw + ch, hd),
                (-hw, hd - ch),
                (-hw, -hd + ch),
            ],
            Some(fill),
            stroke,
            0.8,
            true,
        );
    }

    fn circle(&mut self, cx: f64, cy: f64, r: f64, fill: Option<&str>, stroke: &str, width: f64) {
        let mut node = Owned::empty_object();
        {
            let mut e = node.edit();
            set_str(&mut e, c"layer", "plants");
            set_str(&mut e, c"k", "arc");
            {
                let mut c = e.ensure_object(c"c");
                set_num(&mut c, c"x", (cx * 100.0).round() / 100.0);
                set_num(&mut c, c"y", (cy * 100.0).round() / 100.0);
            }
            set_num(&mut e, c"r", (r * 100.0).round() / 100.0);
            set_num(&mut e, c"a0", 0.0);
            set_num(&mut e, c"a1", 6.2832);
            if let Some(fill_color) = fill {
                set_str(&mut e, c"fill", fill_color);
            }
            {
                let mut st = e.ensure_object(c"stroke");
                set_str(&mut st, c"color", stroke);
                set_num(&mut st, c"width", width);
            }
        }
        assert!(self.list.edit().append_owned(node));
    }

    fn star(
        &mut self,
        cx: f64,
        cy: f64,
        r_out: f64,
        r_in: f64,
        lobes: usize,
        phase: f64,
        fill: &str,
        stroke: &str,
    ) {
        let mut pts = Vec::with_capacity(lobes * 2);
        for i in 0..(lobes * 2) {
            let a = phase + TAU * (i as f64) / ((lobes * 2) as f64);
            let r = if i % 2 == 0 { r_out } else { r_in };
            pts.push((cx + a.cos() * r, cy + a.sin() * r));
        }
        self.poly(&pts, Some(fill), stroke, 0.9, true);
    }

    fn finish(self) -> Owned {
        let n = self.list.view().count() as usize;
        assert!(
            (1..=MAX_PATH_SYMBOL_PRIMITIVES).contains(&n),
            "unexpected path symbol primitive count {n}"
        );
        self.list
    }
}

// ---------------------------------------------------------------------------
// 13 Species-aware Distribution Path planting groups
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum PathStyle {
    ClippedGlobe,
    WoodyShrub,
    ConiferTier,
    FloweringMound,
    SwordClump,
    TallGrassPlume,
    PatchyGrass,
}

#[derive(Clone, Copy)]
struct PathGroupSpec {
    species_common: &'static str,
    botanical: &'static str,
    style: PathStyle,
    count: usize,
    width: f64,
    depth: f64,
    height: f64,
    foliage: &'static str,
    accent: &'static str,
    bed: &'static str,
    sym_fill: &'static str,
    sym_stroke: &'static str,
    sym_accent: Option<&'static str>,
    unit_cost: f64,
    labor: f64,
}

fn classify_path(row: Row) -> PathGroupSpec {
    match row.name {
        "Berberis thunbergii var atropurpurea 2 - Distribution Path" => PathGroupSpec {
            species_common: "Japanese Barberry",
            botanical: "Berberis thunbergii var. atropurpurea",
            style: PathStyle::WoodyShrub,
            count: 5,
            width: 120.0,
            depth: 32.0,
            height: 36.0,
            foliage: "foliage-red",
            accent: "bark-brown",
            bed: "mulch",
            sym_fill: "#e8d1cf",
            sym_stroke: "#6f2c27",
            sym_accent: None,
            unit_cost: 210.0,
            labor: 95.0,
        },
        "Boxwood Ball - Distribution Path" => PathGroupSpec {
            species_common: "Boxwood Ball",
            botanical: "Buxus sempervirens",
            style: PathStyle::ClippedGlobe,
            count: 5,
            width: 120.0,
            depth: 26.0,
            height: 26.0,
            foliage: "foliage-dark",
            accent: "bark-brown",
            bed: "mulch",
            sym_fill: "#d6e5d0",
            sym_stroke: "#2d5230",
            sym_accent: Some("#4d7548"),
            unit_cost: 240.0,
            labor: 110.0,
        },
        "Festuca Glauca - Distribution Path" => PathGroupSpec {
            species_common: "Elijah Blue Fescue",
            botanical: "Festuca glauca 'Elijah Blue'",
            style: PathStyle::SwordClump,
            count: 6,
            width: 96.0,
            depth: 18.0,
            height: 14.0,
            foliage: "foliage-blue",
            accent: "grass-plume",
            bed: "mulch",
            sym_fill: "#d4e3e2",
            sym_stroke: "#3c5f5b",
            sym_accent: Some("#bca878"),
            unit_cost: 96.0,
            labor: 55.0,
        },
        "Gaura Lindheimary - Distribution Path" => PathGroupSpec {
            species_common: "White Gaura",
            botanical: "Gaura lindheimeri",
            style: PathStyle::FloweringMound,
            count: 5,
            width: 108.0,
            depth: 24.0,
            height: 32.0,
            foliage: "foliage-green",
            accent: "flower-white",
            bed: "mulch",
            sym_fill: "#dce9d2",
            sym_stroke: "#416834",
            sym_accent: Some("#f6f3eb"),
            unit_cost: 110.0,
            labor: 65.0,
        },
        "Gem Box Inkberry Holly - Distribution Path" => PathGroupSpec {
            species_common: "Gem Box Inkberry Holly",
            botanical: "Ilex glabra 'Gem Box'",
            style: PathStyle::WoodyShrub,
            count: 5,
            width: 120.0,
            depth: 30.0,
            height: 30.0,
            foliage: "foliage-dark",
            accent: "bark-brown",
            bed: "mulch",
            sym_fill: "#d2e2cc",
            sym_stroke: "#284d2a",
            sym_accent: None,
            unit_cost: 225.0,
            labor: 100.0,
        },
        "Jack Spratt - Distribution Path" => PathGroupSpec {
            species_common: "Jack Spratt Flax",
            botanical: "Phormium 'Jack Spratt'",
            style: PathStyle::SwordClump,
            count: 5,
            width: 108.0,
            depth: 24.0,
            height: 24.0,
            foliage: "foliage-red",
            accent: "foliage-bronze",
            bed: "mulch",
            sym_fill: "#e6d2cc",
            sym_stroke: "#6b3127",
            sym_accent: Some("#8a5a2e"),
            unit_cost: 175.0,
            labor: 80.0,
        },
        "Juniper-Large - Distribution Path" => PathGroupSpec {
            species_common: "Large Juniper",
            botanical: "Juniperus communis",
            style: PathStyle::ConiferTier,
            count: 4,
            width: 168.0,
            depth: 54.0,
            height: 48.0,
            foliage: "foliage-conifer",
            accent: "bark-brown",
            bed: "mulch",
            sym_fill: "#cedfd3",
            sym_stroke: "#294b3a",
            sym_accent: None,
            unit_cost: 320.0,
            labor: 140.0,
        },
        "Juniper-Medium - Distribution Path" => PathGroupSpec {
            species_common: "Medium Juniper",
            botanical: "Juniperus communis",
            style: PathStyle::ConiferTier,
            count: 5,
            width: 144.0,
            depth: 40.0,
            height: 32.0,
            foliage: "foliage-conifer",
            accent: "bark-brown",
            bed: "mulch",
            sym_fill: "#d2e2d7",
            sym_stroke: "#2d5240",
            sym_accent: None,
            unit_cost: 240.0,
            labor: 110.0,
        },
        "Juniper-Small - Distribution Path" => PathGroupSpec {
            species_common: "Small Juniper",
            botanical: "Juniperus communis",
            style: PathStyle::ConiferTier,
            count: 6,
            width: 120.0,
            depth: 28.0,
            height: 18.0,
            foliage: "foliage-blue",
            accent: "bark-brown",
            bed: "mulch",
            sym_fill: "#d5e4e2",
            sym_stroke: "#365c58",
            sym_accent: None,
            unit_cost: 180.0,
            labor: 90.0,
        },
        "Lavender - Distribution Path" => PathGroupSpec {
            species_common: "English Lavender",
            botanical: "Lavandula angustifolia",
            style: PathStyle::FloweringMound,
            count: 6,
            width: 108.0,
            depth: 24.0,
            height: 26.0,
            foliage: "foliage-blue",
            accent: "flower-purple",
            bed: "mulch",
            sym_fill: "#d8e3e0",
            sym_stroke: "#486360",
            sym_accent: Some("#8a62b8"),
            unit_cost: 135.0,
            labor: 70.0,
        },
        "Mugwart - Distribution Path" => PathGroupSpec {
            species_common: "Mugwort",
            botanical: "Artemisia vulgaris",
            style: PathStyle::WoodyShrub,
            count: 5,
            width: 120.0,
            depth: 28.0,
            height: 42.0,
            foliage: "foliage-light",
            accent: "bark-brown",
            bed: "mulch",
            sym_fill: "#e2ecd5",
            sym_stroke: "#57753b",
            sym_accent: None,
            unit_cost: 120.0,
            labor: 65.0,
        },
        "Patchy Grass - Distribution Path" => PathGroupSpec {
            species_common: "Patchy Grass",
            botanical: "Festuca arundinacea",
            style: PathStyle::PatchyGrass,
            count: 7,
            width: 120.0,
            depth: 24.0,
            height: 14.0,
            foliage: "foliage-light",
            accent: "grass-dry",
            bed: "mulch",
            sym_fill: "#e4edd5",
            sym_stroke: "#5d7a3a",
            sym_accent: Some("#9b9a5a"),
            unit_cost: 85.0,
            labor: 50.0,
        },
        "Tall Grass - Distribution Path" => PathGroupSpec {
            species_common: "Feather Reed Grass",
            botanical: "Calamagrostis x acutiflora 'Karl Foerster'",
            style: PathStyle::TallGrassPlume,
            count: 6,
            width: 120.0,
            depth: 24.0,
            height: 60.0,
            foliage: "foliage-green",
            accent: "grass-plume",
            bed: "mulch",
            sym_fill: "#dce9d3",
            sym_stroke: "#3f6532",
            sym_accent: Some("#d4bd8a"),
            unit_cost: 145.0,
            labor: 75.0,
        },
        _ => PathGroupSpec {
            species_common: "Border Planting",
            botanical: "Mixed border shrubs",
            style: PathStyle::WoodyShrub,
            count: 5,
            width: 120.0,
            depth: 28.0,
            height: 30.0,
            foliage: "foliage-green",
            accent: "bark-brown",
            bed: "mulch",
            sym_fill: "#dce9d3",
            sym_stroke: "#3f6532",
            sym_accent: None,
            unit_cost: 160.0,
            labor: 80.0,
        },
    }
}

fn build_path_geometry(spec: &PathGroupSpec, m: &mut MeshBuilder, s: &mut SymBuilder) {
    // Slots: 0 = foliage, 1 = accent (trunk/flowers/plumes), 2 = bed (mulch)
    let hw = spec.width * 0.5;
    let hd = spec.depth * 0.5;
    let bed_h = 1.4;
    let bed_hd = (hd * 0.72).max(4.5);
    m.add_bed_strip(hw, bed_hd, bed_h, 2);

    s.bed_outline(hw, bed_hd, "#ebe4d8", "#7d7263");
    s.line(-hw + 3.0, 0.0, hw - 3.0, 0.0, "#8f8373", 0.6);

    let n = spec.count;
    let margin = (spec.depth * 0.44).min(spec.width / (n as f64 * 1.4));
    let span = (spec.width - 2.0 * margin).max(1.0);

    for i in 0..n {
        let t = if n <= 1 {
            0.5
        } else {
            (i as f64) / ((n - 1) as f64)
        };
        let cx = -span * 0.5 + t * span;
        let phase = 0.65 + (i as f64) * 1.37;
        // Subtle deterministic organic Z offset so natural borders read as living rows.
        let cz = match spec.style {
            PathStyle::ClippedGlobe => 0.0,
            PathStyle::PatchyGrass => ((i as f64) * 2.1).sin() * (hd * 0.28),
            _ => ((i as f64) * 1.7).sin() * (hd * 0.10),
        };
        let scale = match spec.style {
            PathStyle::ClippedGlobe => 0.96 + 0.04 * ((i % 2) as f64),
            PathStyle::PatchyGrass => 0.68 + 0.32 * (((i * 3 + 1) % 4) as f64 / 3.0),
            _ => 0.90 + 0.10 * (((i * 2 + 1) % 3) as f64 / 2.0),
        };
        let r_base = (hd * 0.92)
            .min((span / ((n.saturating_sub(1)).max(1) as f64)) * 0.56)
            .max(3.5);
        let h_i = (spec.height * scale).max(6.0);

        match spec.style {
            PathStyle::ClippedGlobe => {
                let stem_h = (h_i * 0.22).max(3.0);
                m.add_frustum(
                    cx,
                    cz,
                    bed_h * 0.5,
                    r_base * 0.14,
                    stem_h,
                    r_base * 0.10,
                    6,
                    phase,
                    1,
                );
                let ball_r = ((h_i - stem_h * 0.55) * 0.5).min(r_base);
                let cy = (h_i - ball_r).max(bed_h + ball_r * 0.85);
                m.add_mound(
                    cx,
                    cy,
                    cz,
                    ball_r,
                    ball_r,
                    ball_r,
                    5,
                    8,
                    phase,
                    0.04,
                    bed_h + 1.0,
                    0,
                );
                s.circle(cx, cz, ball_r, Some(spec.sym_fill), spec.sym_stroke, 1.0);
                if let Some(acc) = spec.sym_accent {
                    s.circle(cx, cz, ball_r * 0.55, None, acc, 0.6);
                }
            }
            PathStyle::WoodyShrub => {
                let stem_h = (h_i * 0.38).max(4.0);
                m.add_frustum(
                    cx,
                    cz,
                    bed_h * 0.5,
                    r_base * 0.16,
                    stem_h,
                    r_base * 0.08,
                    6,
                    phase,
                    1,
                );
                // 3 overlapping leafy crown lobes per shrub.
                let cy_main = bed_h + (h_i - bed_h) * 0.50;
                let ry_main = (h_i - bed_h) * 0.46;
                m.add_mound(
                    cx,
                    cy_main,
                    cz,
                    r_base * 0.78,
                    ry_main,
                    r_base * 0.78,
                    4,
                    7,
                    phase,
                    0.16,
                    bed_h + 0.5,
                    0,
                );
                for k in 0..2 {
                    let a = phase + (k as f64) * PI + 0.4;
                    let lx = cx + a.cos() * r_base * 0.36;
                    let lz = cz + a.sin() * r_base * 0.32;
                    m.add_mound(
                        lx,
                        bed_h + (h_i - bed_h) * (0.40 + 0.14 * (k as f64)),
                        lz,
                        r_base * 0.58,
                        (h_i - bed_h) * 0.36,
                        r_base * 0.58,
                        3,
                        6,
                        phase + (k as f64) * 1.1,
                        0.15,
                        bed_h + 0.5,
                        0,
                    );
                }
                s.star(
                    cx,
                    cz,
                    r_base * 1.02,
                    r_base * 0.84,
                    7,
                    phase,
                    spec.sym_fill,
                    spec.sym_stroke,
                );
            }
            PathStyle::ConiferTier => {
                let trunk_h = (h_i * 0.32).max(4.0);
                m.add_frustum(
                    cx,
                    cz,
                    bed_h * 0.5,
                    r_base * 0.14,
                    trunk_h,
                    r_base * 0.08,
                    6,
                    phase,
                    1,
                );
                let tiers = [
                    (
                        bed_h + 1.0,
                        bed_h + (h_i - bed_h) * 0.52,
                        r_base * 1.04,
                        r_base * 0.70,
                    ),
                    (
                        bed_h + (h_i - bed_h) * 0.30,
                        bed_h + (h_i - bed_h) * 0.78,
                        r_base * 0.80,
                        r_base * 0.52,
                    ),
                    (
                        bed_h + (h_i - bed_h) * 0.56,
                        h_i,
                        r_base * 0.52,
                        r_base * 0.34,
                    ),
                ];
                for (k, &(y0, y1, ro, ri)) in tiers.iter().enumerate() {
                    m.add_conifer_tier(cx, cz, y0, y1, ro, ri, 6, phase + (k as f64) * 0.55, 0);
                }
                s.star(
                    cx,
                    cz,
                    r_base * 1.04,
                    r_base * 0.68,
                    8,
                    phase,
                    spec.sym_fill,
                    spec.sym_stroke,
                );
            }
            PathStyle::FloweringMound => {
                let leaf_h = (h_i - bed_h) * 0.62;
                let cy = bed_h + leaf_h * 0.54;
                m.add_mound(
                    cx,
                    cy,
                    cz,
                    r_base * 0.92,
                    leaf_h * 0.45,
                    r_base * 0.88,
                    4,
                    7,
                    phase,
                    0.14,
                    bed_h + 0.4,
                    0,
                );
                // Rising bloom spikes / blossom tufts reaching full plant height.
                let spikes = 5usize;
                for k in 0..spikes {
                    let a = phase + TAU * (k as f64) / (spikes as f64);
                    let rr = if k == 0 { 0.0 } else { r_base * 0.42 };
                    let sx = cx + a.cos() * rr;
                    let sz = cz + a.sin() * rr;
                    let y0 = bed_h + leaf_h * 0.68;
                    let y1 = h_i * (0.86 + 0.14 * ((k % 2) as f64));
                    m.add_frustum(sx, sz, y0, r_base * 0.14, y1, r_base * 0.04, 5, a, 1);
                }
                s.circle(
                    cx,
                    cz,
                    r_base * 0.95,
                    Some(spec.sym_fill),
                    spec.sym_stroke,
                    0.9,
                );
                if let Some(acc) = spec.sym_accent {
                    s.circle(cx, cz, r_base * 0.34, Some(acc), spec.sym_stroke, 0.6);
                }
            }
            PathStyle::SwordClump => {
                let blades = 9usize;
                for k in 0..blades {
                    let a = phase + TAU * (k as f64) / (blades as f64);
                    let outer = k % 2 == 0;
                    let reach = r_base * if outer { 0.98 } else { 0.68 };
                    let bh = (h_i - bed_h) * if outer { 0.84 } else { 0.98 };
                    let hw_b = (r_base * 0.14).max(0.8);
                    let th_b = (r_base * 0.09).max(0.5);
                    m.add_blade(cx, bed_h, cz, a, reach, bh, hw_b, th_b, 0.35, 0);
                }
                // Inner accent blades or seed spikes.
                for k in 0..3 {
                    let a = phase + 0.5 + TAU * (k as f64) / 3.0;
                    let reach = r_base * 0.42;
                    let bh = h_i - bed_h;
                    let hw_b = (r_base * 0.11).max(0.7);
                    let th_b = (r_base * 0.08).max(0.45);
                    m.add_blade(cx, bed_h, cz, a, reach, bh, hw_b, th_b, 0.15, 1);
                }
                s.star(
                    cx,
                    cz,
                    r_base * 1.0,
                    r_base * 0.48,
                    8,
                    phase,
                    spec.sym_fill,
                    spec.sym_stroke,
                );
            }
            PathStyle::TallGrassPlume => {
                let leaf_h = (h_i - bed_h) * 0.68;
                for k in 0..8 {
                    let a = phase + TAU * (k as f64) / 8.0;
                    let reach = r_base * (0.72 + 0.25 * ((k % 2) as f64));
                    m.add_blade(cx, bed_h, cz, a, reach, leaf_h, 0.95, 0.65, 0.45, 0);
                }
                // Tall vertical golden wheat plumes reaching h_i.
                for k in 0..4 {
                    let a = phase + 0.35 + TAU * (k as f64) / 4.0;
                    let sx = cx + a.cos() * r_base * 0.22;
                    let sz = cz + a.sin() * r_base * 0.22;
                    let y_stem = bed_h + leaf_h * 0.72;
                    let y_top = h_i * (0.90 + 0.10 * ((k % 2) as f64));
                    m.add_frustum(sx, sz, bed_h, 0.45, y_stem, 0.30, 4, a, 0);
                    m.add_frustum(sx, sz, y_stem - 0.5, 1.35, y_top, 0.35, 5, a, 1);
                }
                s.circle(
                    cx,
                    cz,
                    r_base * 0.92,
                    Some(spec.sym_fill),
                    spec.sym_stroke,
                    0.9,
                );
                if let Some(acc) = spec.sym_accent {
                    s.circle(cx, cz, r_base * 0.30, Some(acc), spec.sym_stroke, 0.6);
                }
            }
            PathStyle::PatchyGrass => {
                for k in 0..7 {
                    let a = phase + TAU * (k as f64) / 7.0;
                    let reach = r_base * (0.65 + 0.35 * ((k % 2) as f64));
                    let slot = if k % 3 == 0 { 1 } else { 0 };
                    let bh = (h_i - bed_h) * (0.72 + 0.28 * (((k + i) % 3) as f64 / 2.0));
                    m.add_blade(cx, bed_h, cz, a, reach, bh.max(4.0), 0.9, 0.6, 0.35, slot);
                }
                s.star(
                    cx,
                    cz,
                    r_base * 0.88,
                    r_base * 0.52,
                    6,
                    phase,
                    spec.sym_fill,
                    spec.sym_stroke,
                );
            }
        }
    }
}

fn build_path_item(row: Row, spec: &PathGroupSpec) -> (CString, Owned) {
    let id_str = row.id();
    let id_c = cstr(&id_str);
    let mut mesh = MeshBuilder::new(3);
    let mut sym = SymBuilder::new();
    build_path_geometry(spec, &mut mesh, &mut sym);
    let (bytes, count, triangles, scale) = mesh.finish(spec.width, spec.depth, spec.height);
    let offset = super::append_mesh(&bytes);

    let mut item = Owned::empty_object();
    {
        let mut e = item.edit();
        set_str(&mut e, c"id", &id_str);
        set_str(&mut e, c"name", row.name);
        set_str(&mut e, c"category", "Plants/Planting Paths");
        set_num(&mut e, c"width", spec.width);
        set_num(&mut e, c"depth", spec.depth);
        set_num(&mut e, c"height", spec.height);
        set_str(&mut e, c"layer", "plants");
        set_str(&mut e, c"mount", "floor");
        e.set_flag(c"snapToWalls", false);

        {
            let mut slots = e.ensure_object(c"slots");
            set_str(&mut slots, c"foliage", spec.foliage);
            set_str(&mut slots, c"accent", spec.accent);
            set_str(&mut slots, c"bed", spec.bed);
        }

        let mut kw_seen = HashSet::new();
        let mut kw_owned = Vec::new();
        for term in [
            spec.species_common,
            spec.botanical,
            "distribution path",
            "planting path",
            "planting group",
            "border",
            "hedge",
            "landscape",
            "plant",
        ] {
            push_unique_kw(&mut kw_owned, &mut kw_seen, term);
        }
        e.set_strings(c"keywords", kw_owned.iter().map(CString::as_c_str));
        e.replace(c"symbol", sym.finish());

        {
            let mut m_obj = e.ensure_object(c"mesh");
            set_num(&mut m_obj, c"offset", offset as f64);
            set_num(&mut m_obj, c"count", count as f64);
            set_num(&mut m_obj, c"triangles", triangles as f64);
            set_precise(&mut m_obj, c"scale", scale);
            let slot_cs = [cstr("foliage"), cstr("accent"), cstr("bed")];
            m_obj.set_strings(c"slots", slot_cs.iter().map(CString::as_c_str));
        }

        {
            let mut price = e.ensure_object(c"price");
            set_num(&mut price, c"unitCost", spec.unit_cost);
            set_num(&mut price, c"labor", spec.labor);
        }
    }

    (id_c, item)
}

// ---------------------------------------------------------------------------
// Build-time validation & catalog extension entry point
// ---------------------------------------------------------------------------

fn check_material(materials: PlanRef<'_>, name: &CStr, context: &str) {
    assert!(
        !materials.field(name).is_null(),
        "unknown material {name:?} in {context}"
    );
}

fn assert_valid_plant(
    item: PlanRef<'_>,
    materials: PlanRef<'_>,
    plant_types: PlanRef<'_>,
    plant_traits: &HashSet<String>,
) {
    let id = item.id().to_str().expect("UTF-8 plant id");
    assert!(id.starts_with("x18-") && id.len() < 64, "bad id {id}");
    assert!(
        item.text(c"category").to_bytes().starts_with(b"Plants/"),
        "plant category must be under Plants/: {id}"
    );
    assert!(
        !item.has(c"mesh") && !item.has(c"winter") && !item.has(c"symbol"),
        "plant must not carry mesh/winter/symbol: {id}"
    );
    assert!(
        item.num(c"width") > 0.0 && item.num(c"depth") > 0.0 && item.num(c"height") > 0.0,
        "non-positive plant size: {id}"
    );
    assert!(item.is(c"layer", c"plants") && item.is(c"mount", c"floor"));

    let sp = item.field(c"plant");
    assert!(!sp.is_null(), "missing plant metadata: {id}");
    let slug = sp.id().to_str().expect("UTF-8 plant slug");
    assert!(!slug.is_empty() && slug.len() < 64, "bad plant slug {slug}");
    let kind = sp.text(c"type");
    assert!(
        !plant_types.field(kind).is_null(),
        "unknown plant type in {id}"
    );
    let form = sp.text(c"form").to_str().expect("UTF-8 form");
    assert!(
        matches!(
            form,
            "round"
                | "oval"
                | "spreading"
                | "weeping"
                | "conical"
                | "pine"
                | "columnar"
                | "palm-fan"
                | "palm-feather"
                | "mound"
                | "upright-shrub"
                | "grass"
                | "hosta"
                | "fern"
                | "spiky"
                | "strappy"
                | "clump-flower"
                | "mat"
        ),
        "unsupported plant form {form} in {id}"
    );

    // Deciduous woody species must use forms that produce bare winter branches
    // (224..=700 faces) in src/plant_model.rs.
    let evergreen = sp.flag(c"evergreen");
    if !evergreen && (kind == c"deciduous-tree" || kind == c"shrub") {
        assert!(
            matches!(
                form,
                "round" | "oval" | "spreading" | "weeping" | "conical" | "mound" | "upright-shrub"
            ),
            "deciduous woody plant {id} uses non-bare winter form {form}"
        );
    }

    let zones = sp.field(c"zones");
    assert_eq!(zones.count(), 2);
    let (z0, z1) = (zones.at(0).as_number(0.0), zones.at(1).as_number(0.0));
    assert!((1.0..=13.0).contains(&z0) && (1.0..=13.0).contains(&z1) && z0 <= z1);

    let start = sp.field(c"start");
    assert!(
        start.num(c"height") > 0.0
            && start.num(c"spread") > 0.0
            && start.num(c"height") <= sp.num(c"height")
            && start.num(c"spread") <= sp.num(c"spread")
            && sp.num(c"years") > 0.0
    );
    let sun = sp.field(c"sun");
    assert!(sun.count() >= 1);
    for s in sun.children() {
        assert!(matches!(
            s.as_text().to_bytes(),
            b"full" | b"part" | b"shade"
        ));
    }
    assert!(matches!(
        sp.text(c"water").to_bytes(),
        b"low" | b"medium" | b"high"
    ));
    assert!(matches!(
        sp.text(c"growth").to_bytes(),
        b"slow" | b"medium" | b"fast"
    ));
    assert!(matches!(
        sp.text(c"leafColor").to_bytes(),
        b"Green" | b"Dark green" | b"Light green" | b"Blue-green" | b"Red/purple"
    ));
    for fc in sp.field(c"flowerColors").children() {
        assert!(matches!(
            fc.as_text().to_bytes(),
            b"White" | b"Pink" | b"Red" | b"Purple" | b"Blue" | b"Yellow" | b"Orange"
        ));
    }
    for bl in sp.field(c"blooms").children() {
        assert!(matches!(
            bl.as_text().to_bytes(),
            b"Winter" | b"Spring" | b"Summer" | b"Fall"
        ));
    }
    for tr in sp.field(c"traits").children() {
        let t = tr.as_text().to_str().expect("UTF-8 trait");
        assert!(plant_traits.contains(t), "unknown trait {t} in {id}");
    }

    let slots = item.field(c"slots");
    for req in [c"trunk", c"foliage", c"flowers"] {
        assert!(slots.has(req), "missing slot {req:?} in {id}");
        check_material(materials, slots.text(req), id);
    }
    if evergreen {
        assert!(
            !slots.has(c"fall"),
            "evergreen should not have fall slot: {id}"
        );
    } else {
        assert!(
            slots.has(c"fall"),
            "deciduous plant missing fall slot: {id}"
        );
        check_material(materials, slots.text(c"fall"), id);
    }
    check_material(materials, sp.text(c"foliage"), id);
    if sp.has(c"bark") {
        check_material(materials, sp.text(c"bark"), id);
    }
    if sp.has(c"flower") {
        check_material(materials, sp.text(c"flower"), id);
    }

    for field in [c"name", c"botanical", c"description"] {
        let text = sp.text(field).to_str().expect("UTF-8 plant text");
        assert!(!text.is_empty(), "empty {field:?} in {id}");
        assert!(!text.contains('\u{2014}'), "em dash forbidden in {id}");
    }
}

fn assert_valid_path_group(item: PlanRef<'_>, materials: PlanRef<'_>) {
    let id = item.id().to_str().expect("UTF-8 path id");
    assert!(id.starts_with("x18-") && id.len() < 64, "bad path id {id}");
    assert!(
        item.text(c"category").to_bytes().starts_with(b"Plants/"),
        "path category must be under Plants/: {id}"
    );
    assert!(
        !item.has(c"plant"),
        "path group must not carry plant field: {id}"
    );
    assert!(
        item.num(c"width") > 0.0 && item.num(c"depth") > 0.0 && item.num(c"height") > 0.0,
        "non-positive path dimensions: {id}"
    );
    let sym = item.field(c"symbol");
    assert!((1..=MAX_PATH_SYMBOL_PRIMITIVES).contains(&(sym.count() as usize)));
    let mesh = item.field(c"mesh");
    assert!(!mesh.is_null() && mesh.has(c"offset") && !mesh.has(c"stockOffset"));
    let offset = mesh.num(c"offset");
    assert!(offset >= 0.0 && offset.fract() == 0.0 && (offset as usize) % 2 == 0);
    let count = mesh.num(c"count") as usize;
    let tris = mesh.num(c"triangles") as usize;
    assert!((3..=65536).contains(&count) && (1..=20000).contains(&tris));
    assert!(mesh.num(c"scale") > 0.0);

    let item_slots = item.field(c"slots");
    let mesh_slots = mesh.field(c"slots");
    assert!(mesh_slots.count() >= 1);
    for slot in mesh_slots.children() {
        let name = slot.as_text();
        assert!(item_slots.has(name), "mesh slot {name:?} missing in {id}");
        check_material(materials, item_slots.text(name), id);
    }
}

/// Extend the merged catalog root with X18 `Plant` species variants and
/// `Distribution Path` planting groups, keeping all pre-existing entries first.
pub(super) fn extend(mut root: PlanEdit<'_>) {
    let original_count;
    let mut existing_ids = HashSet::new();
    let mut plant_traits = HashSet::new();

    {
        let view = root.view();
        let items = view.field(c"items");
        assert!(
            !items.is_null() && items.count() > 0,
            "catalog items missing"
        );
        original_count = items.count() as usize;
        for entry in items.children() {
            let key = entry.key().expect("item key missing");
            existing_ids.insert(key.to_str().expect("UTF-8 id").to_owned());
        }
        for tr in view.field(c"plantTraits").children() {
            plant_traits.insert(tr.as_text().to_str().expect("UTF-8 trait").to_owned());
        }
        assert!(!plant_traits.is_empty(), "plantTraits missing");
    }

    let mut prepared: Vec<(CString, Owned, bool)> = Vec::new();
    let mut plant_count = 0usize;
    let mut path_count = 0usize;

    for row in rows() {
        match row.kind {
            "Plant" => {
                let spec = classify_plant(row);
                let (key, item) = build_plant_item(row, &spec);
                let id_str = key.to_str().expect("UTF-8 id").to_owned();
                assert!(
                    existing_ids.insert(id_str),
                    "duplicate plant id {}",
                    row.id()
                );
                prepared.push((key, item, true));
                plant_count += 1;
            }
            "Distribution Path" => {
                let spec = classify_path(row);
                let (key, item) = build_path_item(row, &spec);
                let id_str = key.to_str().expect("UTF-8 id").to_owned();
                assert!(
                    existing_ids.insert(id_str),
                    "duplicate path id {}",
                    row.id()
                );
                prepared.push((key, item, false));
                path_count += 1;
            }
            _ => {}
        }
    }

    assert_eq!(
        plant_count, EXPECTED_PLANTS,
        "unexpected X18 Plant row count"
    );
    assert_eq!(
        path_count, EXPECTED_PATHS,
        "unexpected X18 Distribution Path row count"
    );

    {
        let view = root.view();
        let materials = view.field(c"materials");
        let plant_types = view.field(c"plantTypes");
        assert!(!materials.is_null() && !plant_types.is_null());
        for (_, item, is_plant) in &prepared {
            if *is_plant {
                assert_valid_plant(item.view(), materials, plant_types, &plant_traits);
            } else {
                assert_valid_path_group(item.view(), materials);
            }
        }
    }

    let added = prepared.len();
    {
        let mut items = root.field(c"items");
        for (key, item, _) in prepared {
            assert!(
                items.view().field(&key).is_null(),
                "item key already exists: {key:?}"
            );
            items.replace(&key, item);
        }
    }

    assert_eq!(
        root.view().field(c"items").count() as usize,
        original_count + added
    );
}
