//! Build-time landscaping catalog extension: 72 original botanical species
//! (integrated with HomeCraft's growth, seasonal, and 2D/3D plant system) and
//! 24 original landscape objects with procedural 3D meshes and 2D plan symbols.
//!
//! Integrated by `tools/resources.rs` after stock merge via:
//!   #[path = "landscaping.rs"]
//!   mod landscaping;
//!   landscaping::extend(PlanEdit::from_raw(root));
//!
//! Calls `super::append_mesh(bytes: &[u8]) -> usize` for each custom 3D mesh
//! using the `models.bin` layout read by `src/scene.rs` (`mesh.offset`, no
//! `stockOffset`).

use super::json::{Owned, PlanEdit, PlanRef};
use std::collections::HashSet;
use std::f64::consts::{PI, TAU};
use std::ffi::{CStr, CString};

const PREFIX: &str = "hc-garden-";
const MIN_TOTAL_SPECIES: usize = 152;
const MAX_SYMBOL_PRIMITIVES: usize = 20;

fn cstr(s: &str) -> CString {
    CString::new(s).expect("catalog text must not contain interior NUL")
}

/// Round-trip a newly constructed JSON object through HomeCraft's own encoder
/// and parser so every `NUMBER` node carries a canonical NUL-terminated text
/// spelling for `tools/resources.rs::compile`.
fn bake(item: Owned) -> Owned {
    let encoded = item
        .view()
        .encode_bounded(1024 * 1024)
        .expect("landscaping item failed to encode");
    Owned::from_bytes(encoded.as_bytes()).expect("landscaping item failed round-trip parse")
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
        "foliage-dark" => "Dark green",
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

fn category_for_type(kind: &str) -> &'static str {
    match kind {
        "deciduous-tree" => "Plants/Trees/Deciduous",
        "evergreen-tree" => "Plants/Trees/Evergreen",
        "palm" => "Plants/Trees/Palms",
        "shrub" => "Plants/Shrubs",
        "perennial" | "grass" => "Plants/Perennials & Grasses",
        "groundcover" => "Plants/Groundcover",
        other => panic!("unexpected plant type {other}"),
    }
}

struct PlantSpec {
    slug: &'static str,
    name: &'static str,
    botanical: &'static str,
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
    description: &'static str,
}

const PLANTS: &[PlantSpec] = &[
    // ==================== Deciduous Trees (16) ====================
    PlantSpec {
        slug: "pin-oak",
        name: "Pin Oak",
        botanical: "Quercus palustris",
        kind: "deciduous-tree",
        form: "round",
        evergreen: false,
        zones: [4, 8],
        sun: &["full"],
        water: "medium",
        height: 780.0,
        spread: 480.0,
        start_height: 96.0,
        start_spread: 36.0,
        years: 25.0,
        growth: "fast",
        foliage: "foliage-green",
        bark: Some("bark-gray"),
        fall_desc: Some("Russet to bronze red"),
        fall_mat: Some("foliage-bronze"),
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native", "urban tolerant"],
        description: "A pyramidal shade oak with deeply lobed glossy leaves, drooping lower limbs, and rich bronze-red autumn color.",
    },
    PlantSpec {
        slug: "bur-oak",
        name: "Bur Oak",
        botanical: "Quercus macrocarpa",
        kind: "deciduous-tree",
        form: "spreading",
        evergreen: false,
        zones: [3, 8],
        sun: &["full"],
        water: "low",
        height: 840.0,
        spread: 780.0,
        start_height: 84.0,
        start_spread: 36.0,
        years: 30.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: Some("bark-gray"),
        fall_desc: Some("Warm yellow-brown"),
        fall_mat: Some("foliage-bronze"),
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native", "drought tolerant", "urban tolerant"],
        description: "A rugged prairie oak with deeply furrowed corky bark, massive spreading branches, and fringed acorns.",
    },
    PlantSpec {
        slug: "american-beech",
        name: "American Beech",
        botanical: "Fagus grandifolia",
        kind: "deciduous-tree",
        form: "round",
        evergreen: false,
        zones: [3, 9],
        sun: &["full", "part"],
        water: "medium",
        height: 780.0,
        spread: 600.0,
        start_height: 84.0,
        start_spread: 36.0,
        years: 30.0,
        growth: "slow",
        foliage: "foliage-green",
        bark: Some("bark-gray"),
        fall_desc: Some("Golden copper"),
        fall_mat: Some("foliage-autumn"),
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native", "shade tolerant", "attracts birds"],
        description: "A stately woodland specimen tree famed for its smooth silvery-gray bark and crisp copper leaves that linger into winter.",
    },
    PlantSpec {
        slug: "black-gum",
        name: "Black Gum",
        botanical: "Nyssa sylvatica",
        kind: "deciduous-tree",
        form: "oval",
        evergreen: false,
        zones: [4, 9],
        sun: &["full", "part"],
        water: "medium",
        height: 540.0,
        spread: 360.0,
        start_height: 72.0,
        start_spread: 30.0,
        years: 25.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: Some("bark-gray"),
        fall_desc: Some("Glowing scarlet and orange"),
        fall_mat: Some("foliage-scarlet"),
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native", "attracts birds", "urban tolerant"],
        description: "An ornamental native tree with horizontal branching, glossy dark leaves, dark blue autumn fruit, and fiery scarlet fall foliage.",
    },
    PlantSpec {
        slug: "american-sweetgum",
        name: "American Sweetgum",
        botanical: "Liquidambar styraciflua",
        kind: "deciduous-tree",
        form: "oval",
        evergreen: false,
        zones: [5, 9],
        sun: &["full"],
        water: "medium",
        height: 780.0,
        spread: 540.0,
        start_height: 96.0,
        start_spread: 36.0,
        years: 25.0,
        growth: "medium",
        foliage: "foliage-green",
        bark: Some("bark-gray"),
        fall_desc: Some("Orange, crimson, and purple"),
        fall_mat: Some("foliage-orange"),
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native", "attracts birds"],
        description: "A tall symmetrical shade tree with star-shaped aromatic foliage that turns brilliant shades of orange, red, and burgundy in autumn.",
    },
    PlantSpec {
        slug: "trembling-aspen",
        name: "Trembling Aspen",
        botanical: "Populus tremuloides",
        kind: "deciduous-tree",
        form: "oval",
        evergreen: false,
        zones: [2, 7],
        sun: &["full"],
        water: "medium",
        height: 540.0,
        spread: 264.0,
        start_height: 84.0,
        start_spread: 30.0,
        years: 15.0,
        growth: "fast",
        foliage: "foliage-light",
        bark: Some("bark-white"),
        fall_desc: Some("Luminous golden yellow"),
        fall_mat: Some("foliage-yellow"),
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native"],
        description: "A cold-hardy mountain tree with chalky white bark and shimmering round leaves that flutter in light breezes and turn bright gold.",
    },
    PlantSpec {
        slug: "american-sycamore",
        name: "American Sycamore",
        botanical: "Platanus occidentalis",
        kind: "deciduous-tree",
        form: "spreading",
        evergreen: false,
        zones: [4, 9],
        sun: &["full"],
        water: "high",
        height: 960.0,
        spread: 780.0,
        start_height: 108.0,
        start_spread: 42.0,
        years: 25.0,
        growth: "fast",
        foliage: "foliage-green",
        bark: Some("bark-white"),
        fall_desc: Some("Golden tan"),
        fall_mat: Some("foliage-bronze"),
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native", "urban tolerant"],
        description: "A grand river-bottom shade tree recognized by its mottled white, cream, and tan exfoliating bark and broad canopy.",
    },
    PlantSpec {
        slug: "northern-catalpa",
        name: "Northern Catalpa",
        botanical: "Catalpa speciosa",
        kind: "deciduous-tree",
        form: "oval",
        evergreen: false,
        zones: [4, 8],
        sun: &["full", "part"],
        water: "medium",
        height: 660.0,
        spread: 420.0,
        start_height: 84.0,
        start_spread: 36.0,
        years: 20.0,
        growth: "fast",
        foliage: "foliage-green",
        bark: Some("bark-brown"),
        fall_desc: Some("Soft yellow"),
        fall_mat: Some("foliage-yellow"),
        bloom: Some(("Spring", "White")),
        flower_mat: Some("flower-white"),
        flower_colors: &["White"],
        blooms: &["Spring"],
        traits: &["native", "drought tolerant", "urban tolerant", "attracts pollinators"],
        description: "A bold landscape tree with oversized heart-shaped leaves and showy upright panicles of orchid-like white flowers in late spring.",
    },
    PlantSpec {
        slug: "flowering-crabapple",
        name: "Japanese Flowering Crabapple",
        botanical: "Malus floribunda",
        kind: "deciduous-tree",
        form: "spreading",
        evergreen: false,
        zones: [4, 8],
        sun: &["full"],
        water: "medium",
        height: 240.0,
        spread: 264.0,
        start_height: 60.0,
        start_spread: 30.0,
        years: 15.0,
        growth: "medium",
        foliage: "foliage-green",
        bark: Some("bark-brown"),
        fall_desc: Some("Yellow-gold"),
        fall_mat: Some("foliage-yellow"),
        bloom: Some(("Spring", "Pink to white")),
        flower_mat: Some("flower-pink"),
        flower_colors: &["Pink", "White"],
        blooms: &["Spring"],
        traits: &["attracts birds", "attracts pollinators", "fragrant"],
        description: "A compact ornamental tree covered in crimson buds opening to fragrant blush-pink blossoms in spring, followed by small fruit for birds.",
    },
    PlantSpec {
        slug: "star-magnolia",
        name: "Star Magnolia",
        botanical: "Magnolia stellata",
        kind: "deciduous-tree",
        form: "round",
        evergreen: false,
        zones: [4, 8],
        sun: &["full", "part"],
        water: "medium",
        height: 192.0,
        spread: 168.0,
        start_height: 48.0,
        start_spread: 30.0,
        years: 15.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: Some("bark-gray"),
        fall_desc: Some("Bronze yellow"),
        fall_mat: Some("foliage-bronze"),
        bloom: Some(("Spring", "White")),
        flower_mat: Some("flower-white"),
        flower_colors: &["White"],
        blooms: &["Spring"],
        traits: &["fragrant", "deer resistant"],
        description: "An early-blooming small specimen tree with multi-stemmed branching and abundant fragrant white star-shaped flowers before leaf-out.",
    },
    PlantSpec {
        slug: "japanese-stewartia",
        name: "Japanese Stewartia",
        botanical: "Stewartia pseudocamellia",
        kind: "deciduous-tree",
        form: "oval",
        evergreen: false,
        zones: [5, 8],
        sun: &["full", "part"],
        water: "medium",
        height: 360.0,
        spread: 264.0,
        start_height: 60.0,
        start_spread: 30.0,
        years: 20.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: Some("bark-brown"),
        fall_desc: Some("Orange, red, and burgundy"),
        fall_mat: Some("foliage-scarlet"),
        bloom: Some(("Summer", "White")),
        flower_mat: Some("flower-white"),
        flower_colors: &["White"],
        blooms: &["Summer"],
        traits: &["deer resistant"],
        description: "A four-season courtyard tree prized for camellia-like summer flowers, crimson fall foliage, and flaking cinnamon-and-gray bark.",
    },
    PlantSpec {
        slug: "american-hornbeam",
        name: "American Hornbeam",
        botanical: "Carpinus caroliniana",
        kind: "deciduous-tree",
        form: "round",
        evergreen: false,
        zones: [3, 9],
        sun: &["full", "part", "shade"],
        water: "medium",
        height: 300.0,
        spread: 264.0,
        start_height: 60.0,
        start_spread: 30.0,
        years: 20.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: Some("bark-gray"),
        fall_desc: Some("Yellow to orange-red"),
        fall_mat: Some("foliage-orange"),
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native", "shade tolerant", "urban tolerant"],
        description: "A refined understory tree with fluted blue-gray musclewood bark and finely serrated leaves that turn warm orange-red in fall.",
    },
    PlantSpec {
        slug: "golden-rain-tree",
        name: "Golden Rain Tree",
        botanical: "Koelreuteria paniculata",
        kind: "deciduous-tree",
        form: "spreading",
        evergreen: false,
        zones: [5, 9],
        sun: &["full"],
        water: "low",
        height: 384.0,
        spread: 384.0,
        start_height: 72.0,
        start_spread: 36.0,
        years: 15.0,
        growth: "medium",
        foliage: "foliage-green",
        bark: Some("bark-brown"),
        fall_desc: Some("Clear yellow"),
        fall_mat: Some("foliage-yellow"),
        bloom: Some(("Summer", "Golden yellow")),
        flower_mat: Some("flower-yellow"),
        flower_colors: &["Yellow"],
        blooms: &["Summer"],
        traits: &["drought tolerant", "urban tolerant", "salt tolerant", "attracts pollinators"],
        description: "A resilient street and patio tree bearing airy panicles of golden yellow summer blooms followed by papery lantern-like seed pods.",
    },
    PlantSpec {
        slug: "chinese-pistache",
        name: "Chinese Pistache",
        botanical: "Pistacia chinensis",
        kind: "deciduous-tree",
        form: "round",
        evergreen: false,
        zones: [6, 9],
        sun: &["full"],
        water: "low",
        height: 420.0,
        spread: 384.0,
        start_height: 72.0,
        start_spread: 30.0,
        years: 20.0,
        growth: "medium",
        foliage: "foliage-dark",
        bark: Some("bark-gray"),
        fall_desc: Some("Luminous orange and scarlet"),
        fall_mat: Some("foliage-orange"),
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["drought tolerant", "urban tolerant"],
        description: "A heat-tolerant medium shade tree with fine compound leaves that deliver reliable orange-red autumn color in warm climates.",
    },
    PlantSpec {
        slug: "desert-willow",
        name: "Desert Willow",
        botanical: "Chilopsis linearis",
        kind: "deciduous-tree",
        form: "spreading",
        evergreen: false,
        zones: [7, 10],
        sun: &["full"],
        water: "low",
        height: 264.0,
        spread: 240.0,
        start_height: 60.0,
        start_spread: 30.0,
        years: 10.0,
        growth: "fast",
        foliage: "foliage-light",
        bark: Some("bark-brown"),
        fall_desc: Some("Pale yellow"),
        fall_mat: Some("foliage-yellow"),
        bloom: Some(("Summer", "Pink and lavender")),
        flower_mat: Some("flower-pink"),
        flower_colors: &["Pink", "Purple"],
        blooms: &["Summer"],
        traits: &["native", "drought tolerant", "attracts pollinators", "fragrant"],
        description: "A Southwest xeric small tree with slender willow-like leaves and fragrant trumpet-shaped pink-lavender blooms through summer.",
    },
    PlantSpec {
        slug: "european-larch",
        name: "European Larch",
        botanical: "Larix decidua",
        kind: "deciduous-tree",
        form: "conical",
        evergreen: false,
        zones: [2, 6],
        sun: &["full"],
        water: "medium",
        height: 720.0,
        spread: 360.0,
        start_height: 84.0,
        start_spread: 30.0,
        years: 25.0,
        growth: "fast",
        foliage: "foliage-light",
        bark: Some("bark-brown"),
        fall_desc: Some("Golden yellow"),
        fall_mat: Some("foliage-yellow"),
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["deer resistant"],
        description: "A graceful deciduous conifer with soft bright green needle tufts in spring that turn rich golden yellow before shedding in autumn.",
    },
    // ==================== Evergreen Trees (11) ====================
    PlantSpec {
        slug: "western-redcedar",
        name: "Western Redcedar",
        botanical: "Thuja plicata",
        kind: "evergreen-tree",
        form: "conical",
        evergreen: true,
        zones: [5, 8],
        sun: &["full", "part"],
        water: "medium",
        height: 780.0,
        spread: 264.0,
        start_height: 72.0,
        start_spread: 30.0,
        years: 25.0,
        growth: "fast",
        foliage: "foliage-green",
        bark: Some("bark-brown"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native", "shade tolerant", "fragrant"],
        description: "A majestic Pacific Northwest evergreen with aromatic flat scale-like foliage, sweeping lower boughs, and fibrous reddish-brown bark.",
    },
    PlantSpec {
        slug: "white-fir",
        name: "White Fir",
        botanical: "Abies concolor",
        kind: "evergreen-tree",
        form: "conical",
        evergreen: true,
        zones: [3, 7],
        sun: &["full"],
        water: "low",
        height: 600.0,
        spread: 264.0,
        start_height: 60.0,
        start_spread: 24.0,
        years: 25.0,
        growth: "slow",
        foliage: "foliage-blue",
        bark: Some("bark-gray"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native", "drought tolerant", "deer resistant"],
        description: "A dense pyramidal conifer with soft silvery blue-green needles that tolerate heat and drought far better than most true firs.",
    },
    PlantSpec {
        slug: "austrian-pine",
        name: "Austrian Pine",
        botanical: "Pinus nigra",
        kind: "evergreen-tree",
        form: "pine",
        evergreen: true,
        zones: [4, 7],
        sun: &["full"],
        water: "low",
        height: 600.0,
        spread: 384.0,
        start_height: 60.0,
        start_spread: 30.0,
        years: 25.0,
        growth: "medium",
        foliage: "foliage-dark",
        bark: Some("bark-gray"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["drought tolerant", "salt tolerant", "urban tolerant"],
        description: "A stout, wind-resistant evergreen pine with stiff dark green needles and a broad flat-topped crown suited for coastal and urban sites.",
    },
    PlantSpec {
        slug: "japanese-black-pine",
        name: "Japanese Black Pine",
        botanical: "Pinus thunbergii",
        kind: "evergreen-tree",
        form: "pine",
        evergreen: true,
        zones: [5, 9],
        sun: &["full"],
        water: "low",
        height: 420.0,
        spread: 300.0,
        start_height: 60.0,
        start_spread: 30.0,
        years: 20.0,
        growth: "medium",
        foliage: "foliage-dark",
        bark: Some("bark-gray"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["salt tolerant", "drought tolerant"],
        description: "A sculptural coastal pine with irregular horizontal branching, dark green needles, and deeply fissured charcoal-gray bark.",
    },
    PlantSpec {
        slug: "scots-pine",
        name: "Scots Pine",
        botanical: "Pinus sylvestris",
        kind: "evergreen-tree",
        form: "pine",
        evergreen: true,
        zones: [3, 7],
        sun: &["full"],
        water: "low",
        height: 540.0,
        spread: 360.0,
        start_height: 60.0,
        start_spread: 30.0,
        years: 25.0,
        growth: "medium",
        foliage: "foliage-blue",
        bark: Some("bark-brown"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["drought tolerant", "deer resistant"],
        description: "A picturesque hardy pine with twisted blue-green needles and distinctive flaky orange-brown upper trunk bark.",
    },
    PlantSpec {
        slug: "blue-atlas-cedar",
        name: "Blue Atlas Cedar",
        botanical: "Cedrus atlantica",
        kind: "evergreen-tree",
        form: "conical",
        evergreen: true,
        zones: [6, 9],
        sun: &["full"],
        water: "low",
        height: 600.0,
        spread: 420.0,
        start_height: 72.0,
        start_spread: 36.0,
        years: 25.0,
        growth: "medium",
        foliage: "foliage-blue",
        bark: Some("bark-gray"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["drought tolerant", "deer resistant"],
        description: "An architectural evergreen specimen with upward-sweeping tiers of icy silvery-blue needles and upright barrel-shaped cones.",
    },
    PlantSpec {
        slug: "hinoki-cypress",
        name: "Hinoki Cypress",
        botanical: "Chamaecyparis obtusa",
        kind: "evergreen-tree",
        form: "conical",
        evergreen: true,
        zones: [4, 8],
        sun: &["full", "part"],
        water: "medium",
        height: 360.0,
        spread: 168.0,
        start_height: 48.0,
        start_spread: 24.0,
        years: 20.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: Some("bark-brown"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["deer resistant"],
        description: "A refined Japanese conifer with richly textured, fan-shaped dark emerald foliage layered in sculptural horizontal sprays.",
    },
    PlantSpec {
        slug: "incense-cedar",
        name: "Incense Cedar",
        botanical: "Calocedrus decurrens",
        kind: "evergreen-tree",
        form: "columnar",
        evergreen: true,
        zones: [5, 8],
        sun: &["full", "part"],
        water: "low",
        height: 660.0,
        spread: 156.0,
        start_height: 72.0,
        start_spread: 24.0,
        years: 25.0,
        growth: "medium",
        foliage: "foliage-green",
        bark: Some("bark-brown"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native", "drought tolerant", "fragrant"],
        description: "A tall, narrow Western conifer with fragrant rich green foliage sprays and cinnamon-brown furrowed bark, ideal for tall screens.",
    },
    PlantSpec {
        slug: "sweet-bay-laurel",
        name: "Sweet Bay Laurel",
        botanical: "Laurus nobilis",
        kind: "evergreen-tree",
        form: "oval",
        evergreen: true,
        zones: [8, 10],
        sun: &["full", "part"],
        water: "low",
        height: 264.0,
        spread: 168.0,
        start_height: 48.0,
        start_spread: 24.0,
        years: 15.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: Some("bark-gray"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["fragrant", "drought tolerant", "deer resistant"],
        description: "A classic Mediterranean broadleaf evergreen with aromatic culinary dark green leaves that responds well to formal hedging or courtyard training.",
    },
    PlantSpec {
        slug: "strawberry-tree",
        name: "Strawberry Tree",
        botanical: "Arbutus unedo",
        kind: "evergreen-tree",
        form: "round",
        evergreen: true,
        zones: [7, 10],
        sun: &["full", "part"],
        water: "low",
        height: 240.0,
        spread: 216.0,
        start_height: 48.0,
        start_spread: 30.0,
        years: 15.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: Some("bark-brown"),
        fall_desc: None,
        fall_mat: None,
        bloom: Some(("Fall and Winter", "White")),
        flower_mat: Some("flower-white"),
        flower_colors: &["White"],
        blooms: &["Fall", "Winter"],
        traits: &["drought tolerant", "salt tolerant", "attracts pollinators"],
        description: "A small gnarled Mediterranean evergreen with shredding red-brown bark, ivory urn-shaped autumn blossoms, and bright red round fruit.",
    },
    PlantSpec {
        slug: "cork-oak",
        name: "Cork Oak",
        botanical: "Quercus suber",
        kind: "evergreen-tree",
        form: "spreading",
        evergreen: true,
        zones: [8, 10],
        sun: &["full"],
        water: "low",
        height: 600.0,
        spread: 540.0,
        start_height: 72.0,
        start_spread: 36.0,
        years: 25.0,
        growth: "medium",
        foliage: "foliage-dark",
        bark: Some("bark-gray"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["drought tolerant", "urban tolerant"],
        description: "A handsome drought-hardy evergreen oak with deeply textured pale corky bark and an airy spreading canopy of dark holly-like leaves.",
    },
    // ==================== Palms (5) ====================
    PlantSpec {
        slug: "mediterranean-fan-palm",
        name: "Mediterranean Fan Palm",
        botanical: "Chamaerops humilis",
        kind: "palm",
        form: "palm-fan",
        evergreen: true,
        zones: [8, 11],
        sun: &["full", "part"],
        water: "low",
        height: 156.0,
        spread: 144.0,
        start_height: 36.0,
        start_spread: 36.0,
        years: 15.0,
        growth: "slow",
        foliage: "foliage-blue",
        bark: Some("bark-brown"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["drought tolerant", "salt tolerant", "deer resistant"],
        description: "A compact, clumping cold-tolerant fan palm with stiff silvery-green fronds, ideal for Mediterranean courtyards and coastal beds.",
    },
    PlantSpec {
        slug: "pindo-palm",
        name: "Pindo Palm",
        botanical: "Butia odorata",
        kind: "palm",
        form: "palm-feather",
        evergreen: true,
        zones: [8, 11],
        sun: &["full"],
        water: "low",
        height: 216.0,
        spread: 168.0,
        start_height: 48.0,
        start_spread: 42.0,
        years: 15.0,
        growth: "slow",
        foliage: "foliage-blue",
        bark: Some("bark-gray"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["drought tolerant", "salt tolerant"],
        description: "A stout, cold-hardy feather palm with gracefully recurved silvery-blue fronds and edible golden summer fruit clusters.",
    },
    PlantSpec {
        slug: "foxtail-palm",
        name: "Foxtail Palm",
        botanical: "Wodyetia bifurcata",
        kind: "palm",
        form: "palm-feather",
        evergreen: true,
        zones: [10, 12],
        sun: &["full"],
        water: "medium",
        height: 360.0,
        spread: 216.0,
        start_height: 72.0,
        start_spread: 48.0,
        years: 12.0,
        growth: "medium",
        foliage: "foliage-light",
        bark: Some("bark-gray"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["salt tolerant", "drought tolerant"],
        description: "A self-cleaning tropical palm with a smooth ringed gray trunk and lush, plumose bright green fronds resembling bushy fox tails.",
    },
    PlantSpec {
        slug: "king-palm",
        name: "King Palm",
        botanical: "Archontophoenix cunninghamiana",
        kind: "palm",
        form: "palm-feather",
        evergreen: true,
        zones: [9, 11],
        sun: &["full", "part"],
        water: "high",
        height: 480.0,
        spread: 192.0,
        start_height: 84.0,
        start_spread: 48.0,
        years: 15.0,
        growth: "fast",
        foliage: "foliage-green",
        bark: Some("bark-gray"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["urban tolerant"],
        description: "A slender, elegant subtropical feather palm with a clean ringed trunk and arching deep green fronds suited for tall courtyard groupings.",
    },
    PlantSpec {
        slug: "bismarck-palm",
        name: "Bismarck Palm",
        botanical: "Bismarckia nobilis",
        kind: "palm",
        form: "palm-fan",
        evergreen: true,
        zones: [9, 11],
        sun: &["full"],
        water: "low",
        height: 480.0,
        spread: 240.0,
        start_height: 60.0,
        start_spread: 48.0,
        years: 20.0,
        growth: "medium",
        foliage: "foliage-blue",
        bark: Some("bark-gray"),
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["drought tolerant", "salt tolerant"],
        description: "A dramatic architectural fan palm crowned with massive rigid silver-blue palmate fronds that command large lawns and entries.",
    },
    // ==================== Shrubs (16) ====================
    PlantSpec {
        slug: "oakleaf-hydrangea",
        name: "Oakleaf Hydrangea",
        botanical: "Hydrangea quercifolia",
        kind: "shrub",
        form: "upright-shrub",
        evergreen: false,
        zones: [5, 9],
        sun: &["part", "shade"],
        water: "medium",
        height: 78.0,
        spread: 84.0,
        start_height: 24.0,
        start_spread: 24.0,
        years: 6.0,
        growth: "medium",
        foliage: "foliage-dark",
        bark: Some("bark-brown"),
        fall_desc: Some("Mahogany and bronze"),
        fall_mat: Some("foliage-bronze"),
        bloom: Some(("Summer", "White aging pink")),
        flower_mat: Some("flower-white"),
        flower_colors: &["White", "Pink"],
        blooms: &["Summer"],
        traits: &["native", "shade tolerant", "attracts pollinators"],
        description: "A four-season native shrub with bold oak-shaped leaves, large conical white summer blooms, bronze-red fall color, and peeling bark.",
    },
    PlantSpec {
        slug: "red-osier-dogwood",
        name: "Red Osier Dogwood",
        botanical: "Cornus sericea",
        kind: "shrub",
        form: "upright-shrub",
        evergreen: false,
        zones: [2, 7],
        sun: &["full", "part"],
        water: "high",
        height: 96.0,
        spread: 108.0,
        start_height: 24.0,
        start_spread: 24.0,
        years: 5.0,
        growth: "fast",
        foliage: "foliage-green",
        bark: Some("bark-brown"),
        fall_desc: Some("Reddish purple"),
        fall_mat: Some("foliage-scarlet"),
        bloom: Some(("Spring", "White")),
        flower_mat: Some("flower-white"),
        flower_colors: &["White"],
        blooms: &["Spring"],
        traits: &["native", "attracts birds", "attracts pollinators"],
        description: "A vigorous cold-hardy shrub valued for flat white spring flower clusters, white berries, and vivid crimson winter stems.",
    },
    PlantSpec {
        slug: "common-ninebark",
        name: "Common Ninebark",
        botanical: "Physocarpus opulifolius",
        kind: "shrub",
        form: "upright-shrub",
        evergreen: false,
        zones: [3, 7],
        sun: &["full", "part"],
        water: "low",
        height: 96.0,
        spread: 96.0,
        start_height: 24.0,
        start_spread: 24.0,
        years: 5.0,
        growth: "fast",
        foliage: "foliage-red",
        bark: Some("bark-brown"),
        fall_desc: Some("Deep bronze"),
        fall_mat: Some("foliage-bronze"),
        bloom: Some(("Spring", "White to pale pink")),
        flower_mat: Some("flower-white"),
        flower_colors: &["White", "Pink"],
        blooms: &["Spring"],
        traits: &["native", "drought tolerant", "deer resistant", "attracts pollinators"],
        description: "A tough arching native shrub with peeling exfoliating bark, spring button-like flower clusters, and ornamental papery seed capsules.",
    },
    PlantSpec {
        slug: "old-fashioned-weigela",
        name: "Old Fashioned Weigela",
        botanical: "Weigela florida",
        kind: "shrub",
        form: "mound",
        evergreen: false,
        zones: [4, 8],
        sun: &["full"],
        water: "medium",
        height: 78.0,
        spread: 90.0,
        start_height: 24.0,
        start_spread: 24.0,
        years: 5.0,
        growth: "medium",
        foliage: "foliage-green",
        bark: None,
        fall_desc: Some("Soft tan"),
        fall_mat: Some("foliage-dormant"),
        bloom: Some(("Spring", "Rose pink")),
        flower_mat: Some("flower-pink"),
        flower_colors: &["Pink"],
        blooms: &["Spring"],
        traits: &["attracts pollinators", "deer resistant"],
        description: "A gracefully arching flowering shrub laden with rosy-pink funnel-shaped blooms in late spring that attract hummingbirds.",
    },
    PlantSpec {
        slug: "sweet-mock-orange",
        name: "Sweet Mock Orange",
        botanical: "Philadelphus coronarius",
        kind: "shrub",
        form: "upright-shrub",
        evergreen: false,
        zones: [4, 8],
        sun: &["full", "part"],
        water: "medium",
        height: 108.0,
        spread: 108.0,
        start_height: 24.0,
        start_spread: 24.0,
        years: 6.0,
        growth: "fast",
        foliage: "foliage-green",
        bark: Some("bark-brown"),
        fall_desc: Some("Clear yellow"),
        fall_mat: Some("foliage-yellow"),
        bloom: Some(("Spring", "White")),
        flower_mat: Some("flower-white"),
        flower_colors: &["White"],
        blooms: &["Spring"],
        traits: &["fragrant", "urban tolerant"],
        description: "A classic cottage-garden shrub cherished for its intensely citrus-scented pure white blossoms in late spring and early summer.",
    },
    PlantSpec {
        slug: "summersweet-clethra",
        name: "Summersweet Clethra",
        botanical: "Clethra alnifolia",
        kind: "shrub",
        form: "upright-shrub",
        evergreen: false,
        zones: [4, 9],
        sun: &["full", "part", "shade"],
        water: "high",
        height: 72.0,
        spread: 60.0,
        start_height: 18.0,
        start_spread: 18.0,
        years: 6.0,
        growth: "medium",
        foliage: "foliage-dark",
        bark: None,
        fall_desc: Some("Golden yellow"),
        fall_mat: Some("foliage-yellow"),
        bloom: Some(("Summer", "White")),
        flower_mat: Some("flower-white"),
        flower_colors: &["White"],
        blooms: &["Summer"],
        traits: &["native", "fragrant", "shade tolerant", "salt tolerant", "attracts pollinators"],
        description: "A wetland-tolerant native shrub producing sweetly spiced white flower spikes in mid-to-late summer and bright yellow fall foliage.",
    },
    PlantSpec {
        slug: "winterberry-holly",
        name: "Winterberry Holly",
        botanical: "Ilex verticillata",
        kind: "shrub",
        form: "upright-shrub",
        evergreen: false,
        zones: [3, 9],
        sun: &["full", "part"],
        water: "high",
        height: 96.0,
        spread: 96.0,
        start_height: 24.0,
        start_spread: 24.0,
        years: 7.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: Some("bark-gray"),
        fall_desc: Some("Yellow to dark bronze"),
        fall_mat: Some("foliage-bronze"),
        bloom: Some(("Spring", "White")),
        flower_mat: Some("flower-white"),
        flower_colors: &["White"],
        blooms: &["Spring"],
        traits: &["native", "attracts birds", "urban tolerant"],
        description: "A deciduous native holly prized for abundant glossy red berries that light up bare branches from autumn well into winter.",
    },
    PlantSpec {
        slug: "common-witch-hazel",
        name: "Common Witch Hazel",
        botanical: "Hamamelis virginiana",
        kind: "shrub",
        form: "upright-shrub",
        evergreen: false,
        zones: [3, 8],
        sun: &["full", "part", "shade"],
        water: "medium",
        height: 144.0,
        spread: 144.0,
        start_height: 36.0,
        start_spread: 30.0,
        years: 10.0,
        growth: "medium",
        foliage: "foliage-green",
        bark: Some("bark-gray"),
        fall_desc: Some("Bright yellow"),
        fall_mat: Some("foliage-yellow"),
        bloom: Some(("Fall", "Yellow")),
        flower_mat: Some("flower-yellow"),
        flower_colors: &["Yellow"],
        blooms: &["Fall"],
        traits: &["native", "fragrant", "shade tolerant"],
        description: "A large woodland native shrub that opens fragrant, spider-like ribbony yellow flowers in late autumn alongside golden fall leaves.",
    },
    PlantSpec {
        slug: "glossy-abelia",
        name: "Glossy Abelia",
        botanical: "Abelia x grandiflora",
        kind: "shrub",
        form: "mound",
        evergreen: true,
        zones: [6, 9],
        sun: &["full", "part"],
        water: "low",
        height: 60.0,
        spread: 60.0,
        start_height: 18.0,
        start_spread: 18.0,
        years: 5.0,
        growth: "medium",
        foliage: "foliage-dark",
        bark: None,
        fall_desc: None,
        fall_mat: None,
        bloom: Some(("Summer and Fall", "Blush white")),
        flower_mat: Some("flower-white"),
        flower_colors: &["White", "Pink"],
        blooms: &["Summer", "Fall"],
        traits: &["fragrant", "drought tolerant", "deer resistant", "attracts pollinators"],
        description: "A neat semi-evergreen foundation shrub with glossy bronzy-green leaves and a long season of fragrant pinkish-white bell flowers.",
    },
    PlantSpec {
        slug: "japanese-pieris",
        name: "Japanese Pieris",
        botanical: "Pieris japonica",
        kind: "shrub",
        form: "mound",
        evergreen: true,
        zones: [5, 8],
        sun: &["part", "shade"],
        water: "medium",
        height: 84.0,
        spread: 72.0,
        start_height: 24.0,
        start_spread: 24.0,
        years: 8.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: Some("bark-brown"),
        fall_desc: None,
        fall_mat: None,
        bloom: Some(("Spring", "White")),
        flower_mat: Some("flower-white"),
        flower_colors: &["White"],
        blooms: &["Spring"],
        traits: &["shade tolerant", "deer resistant"],
        description: "A refined broadleaf evergreen shrub with bronze-red new shoots and drooping clusters of fragrant ivory lily-of-the-valley blooms.",
    },
    PlantSpec {
        slug: "inkberry-holly",
        name: "Inkberry Holly",
        botanical: "Ilex glabra",
        kind: "shrub",
        form: "mound",
        evergreen: true,
        zones: [4, 9],
        sun: &["full", "part", "shade"],
        water: "medium",
        height: 60.0,
        spread: 60.0,
        start_height: 18.0,
        start_spread: 18.0,
        years: 6.0,
        growth: "medium",
        foliage: "foliage-dark",
        bark: None,
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native", "shade tolerant", "salt tolerant", "deer resistant"],
        description: "A versatile spineless native evergreen holly with fine dark green leaves, widely used as a hardy native alternative to boxwood.",
    },
    PlantSpec {
        slug: "oregon-grape",
        name: "Oregon Grape",
        botanical: "Mahonia aquifolium",
        kind: "shrub",
        form: "upright-shrub",
        evergreen: true,
        zones: [5, 8],
        sun: &["part", "shade"],
        water: "low",
        height: 60.0,
        spread: 48.0,
        start_height: 18.0,
        start_spread: 18.0,
        years: 5.0,
        growth: "medium",
        foliage: "foliage-dark",
        bark: None,
        fall_desc: None,
        fall_mat: None,
        bloom: Some(("Spring", "Bright yellow")),
        flower_mat: Some("flower-yellow"),
        flower_colors: &["Yellow"],
        blooms: &["Spring"],
        traits: &["native", "shade tolerant", "drought tolerant", "deer resistant", "attracts birds"],
        description: "A Pacific Northwest evergreen shrub with glossy holly-like leaves, fragrant yellow spring clusters, and dusty blue summer berries.",
    },
    PlantSpec {
        slug: "mountain-laurel",
        name: "Mountain Laurel",
        botanical: "Kalmia latifolia",
        kind: "shrub",
        form: "upright-shrub",
        evergreen: true,
        zones: [4, 9],
        sun: &["part", "shade"],
        water: "medium",
        height: 96.0,
        spread: 96.0,
        start_height: 24.0,
        start_spread: 24.0,
        years: 10.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: Some("bark-brown"),
        fall_desc: None,
        fall_mat: None,
        bloom: Some(("Spring", "Pink and white")),
        flower_mat: Some("flower-pink"),
        flower_colors: &["Pink", "White"],
        blooms: &["Spring"],
        traits: &["native", "shade tolerant", "attracts pollinators"],
        description: "A sculptural woodland evergreen with glossy leathery leaves and geometric clusters of fluted pink-and-white blossoms in late spring.",
    },
    PlantSpec {
        slug: "indian-hawthorn",
        name: "Indian Hawthorn",
        botanical: "Rhaphiolepis indica",
        kind: "shrub",
        form: "mound",
        evergreen: true,
        zones: [8, 10],
        sun: &["full", "part"],
        water: "low",
        height: 48.0,
        spread: 60.0,
        start_height: 15.0,
        start_spread: 18.0,
        years: 5.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: None,
        fall_desc: None,
        fall_mat: None,
        bloom: Some(("Spring", "Soft pink")),
        flower_mat: Some("flower-pink"),
        flower_colors: &["Pink", "White"],
        blooms: &["Spring"],
        traits: &["drought tolerant", "salt tolerant", "urban tolerant"],
        description: "A neat, leathery-leaved coastal evergreen shrub topped with starry pink spring blossoms and dark blue autumn berries.",
    },
    PlantSpec {
        slug: "texas-sage",
        name: "Texas Sage",
        botanical: "Leucophyllum frutescens",
        kind: "shrub",
        form: "mound",
        evergreen: true,
        zones: [8, 10],
        sun: &["full"],
        water: "low",
        height: 60.0,
        spread: 60.0,
        start_height: 18.0,
        start_spread: 18.0,
        years: 4.0,
        growth: "medium",
        foliage: "foliage-blue",
        bark: None,
        fall_desc: None,
        fall_mat: None,
        bloom: Some(("Summer and Fall", "Violet-purple")),
        flower_mat: Some("flower-purple"),
        flower_colors: &["Purple", "Pink"],
        blooms: &["Summer", "Fall"],
        traits: &["native", "drought tolerant", "deer resistant", "attracts pollinators"],
        description: "A silvery-leaved desert evergreen shrub that erupts into masses of lavender-purple flowers following summer humidity and rain.",
    },
    PlantSpec {
        slug: "shrubby-cinquefoil",
        name: "Shrubby Cinquefoil",
        botanical: "Dasiphora fruticosa",
        kind: "shrub",
        form: "mound",
        evergreen: false,
        zones: [2, 7],
        sun: &["full"],
        water: "low",
        height: 36.0,
        spread: 42.0,
        start_height: 12.0,
        start_spread: 15.0,
        years: 4.0,
        growth: "medium",
        foliage: "foliage-green",
        bark: None,
        fall_desc: Some("Muted bronze"),
        fall_mat: Some("foliage-dormant"),
        bloom: Some(("Summer and Fall", "Butter yellow")),
        flower_mat: Some("flower-yellow"),
        flower_colors: &["Yellow"],
        blooms: &["Summer", "Fall"],
        traits: &["native", "drought tolerant", "deer resistant", "salt tolerant", "attracts pollinators"],
        description: "A tough, ultra-hardy low mounding shrub with fine feathery leaves and nonstop cheerful yellow five-petaled blooms all summer.",
    },
    // ==================== Perennials (12) ====================
    PlantSpec {
        slug: "scarlet-bee-balm",
        name: "Scarlet Bee Balm",
        botanical: "Monarda didyma",
        kind: "perennial",
        form: "clump-flower",
        evergreen: false,
        zones: [4, 9],
        sun: &["full", "part"],
        water: "medium",
        height: 36.0,
        spread: 24.0,
        start_height: 10.0,
        start_spread: 8.0,
        years: 2.0,
        growth: "fast",
        foliage: "foliage-green",
        bark: None,
        fall_desc: None,
        fall_mat: Some("foliage-dormant"),
        bloom: Some(("Summer", "Scarlet red")),
        flower_mat: Some("flower-red"),
        flower_colors: &["Red"],
        blooms: &["Summer"],
        traits: &["native", "fragrant", "deer resistant", "attracts pollinators"],
        description: "An aromatic mint-family perennial crowned with shaggy scarlet flower heads that draw hummingbirds, bees, and butterflies.",
    },
    PlantSpec {
        slug: "dense-blazing-star",
        name: "Dense Blazing Star",
        botanical: "Liatris spicata",
        kind: "perennial",
        form: "spiky",
        evergreen: false,
        zones: [3, 9],
        sun: &["full"],
        water: "low",
        height: 36.0,
        spread: 18.0,
        start_height: 10.0,
        start_spread: 6.0,
        years: 2.0,
        growth: "medium",
        foliage: "foliage-green",
        bark: None,
        fall_desc: None,
        fall_mat: Some("foliage-dormant"),
        bloom: Some(("Summer", "Rose-purple")),
        flower_mat: Some("flower-purple"),
        flower_colors: &["Purple"],
        blooms: &["Summer"],
        traits: &["native", "drought tolerant", "attracts pollinators", "attracts birds"],
        description: "A vertical prairie perennial with grass-like foliage tufts and tall bottle-brush spikes of fuzzy rose-purple flowers.",
    },
    PlantSpec {
        slug: "common-yarrow",
        name: "Common Yarrow",
        botanical: "Achillea millefolium",
        kind: "perennial",
        form: "clump-flower",
        evergreen: false,
        zones: [3, 9],
        sun: &["full"],
        water: "low",
        height: 24.0,
        spread: 24.0,
        start_height: 8.0,
        start_spread: 8.0,
        years: 2.0,
        growth: "fast",
        foliage: "foliage-green",
        bark: None,
        fall_desc: None,
        fall_mat: Some("foliage-dormant"),
        bloom: Some(("Summer", "Warm yellow")),
        flower_mat: Some("flower-yellow"),
        flower_colors: &["Yellow", "White"],
        blooms: &["Summer"],
        traits: &["native", "drought tolerant", "deer resistant", "attracts pollinators"],
        description: "A carefree dry-border perennial with feathery aromatic foliage and flat-topped summer flower umbels that hold color in heat.",
    },
    PlantSpec {
        slug: "butterfly-milkweed",
        name: "Butterfly Milkweed",
        botanical: "Asclepias tuberosa",
        kind: "perennial",
        form: "clump-flower",
        evergreen: false,
        zones: [3, 9],
        sun: &["full"],
        water: "low",
        height: 24.0,
        spread: 20.0,
        start_height: 8.0,
        start_spread: 7.0,
        years: 3.0,
        growth: "medium",
        foliage: "foliage-green",
        bark: None,
        fall_desc: None,
        fall_mat: Some("foliage-dormant"),
        bloom: Some(("Summer", "Bright orange")),
        flower_mat: Some("flower-orange"),
        flower_colors: &["Orange"],
        blooms: &["Summer"],
        traits: &["native", "drought tolerant", "deer resistant", "attracts pollinators"],
        description: "An essential monarch butterfly host plant with deep taproots and blazing tangerine-orange flat flower clusters all summer.",
    },
    PlantSpec {
        slug: "new-england-aster",
        name: "New England Aster",
        botanical: "Symphyotrichum novae-angliae",
        kind: "perennial",
        form: "clump-flower",
        evergreen: false,
        zones: [4, 8],
        sun: &["full"],
        water: "medium",
        height: 48.0,
        spread: 30.0,
        start_height: 12.0,
        start_spread: 10.0,
        years: 2.0,
        growth: "fast",
        foliage: "foliage-green",
        bark: None,
        fall_desc: None,
        fall_mat: Some("foliage-dormant"),
        bloom: Some(("Fall", "Deep purple")),
        flower_mat: Some("flower-purple"),
        flower_colors: &["Purple"],
        blooms: &["Fall"],
        traits: &["native", "attracts pollinators", "deer resistant"],
        description: "A late-season prairie classic delivering masses of rich violet-purple daisy blooms with golden centers when migrating pollinators need nectar.",
    },
    PlantSpec {
        slug: "bleeding-heart",
        name: "Bleeding Heart",
        botanical: "Lamprocapnos spectabilis",
        kind: "perennial",
        form: "clump-flower",
        evergreen: false,
        zones: [3, 9],
        sun: &["part", "shade"],
        water: "medium",
        height: 30.0,
        spread: 30.0,
        start_height: 10.0,
        start_spread: 10.0,
        years: 3.0,
        growth: "medium",
        foliage: "foliage-light",
        bark: None,
        fall_desc: None,
        fall_mat: Some("foliage-dormant"),
        bloom: Some(("Spring", "Rose pink")),
        flower_mat: Some("flower-pink"),
        flower_colors: &["Pink"],
        blooms: &["Spring"],
        traits: &["shade tolerant", "deer resistant"],
        description: "A beloved woodland shade perennial with ferny blue-green leaves and arching stems hung with dangling rose-pink heart-shaped blossoms.",
    },
    PlantSpec {
        slug: "lenten-rose",
        name: "Lenten Rose",
        botanical: "Helleborus orientalis",
        kind: "perennial",
        form: "hosta",
        evergreen: true,
        zones: [4, 9],
        sun: &["part", "shade"],
        water: "low",
        height: 18.0,
        spread: 20.0,
        start_height: 6.0,
        start_spread: 8.0,
        years: 3.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: None,
        fall_desc: None,
        fall_mat: None,
        bloom: Some(("Winter and Spring", "Plum pink")),
        flower_mat: Some("flower-pink"),
        flower_colors: &["Pink", "Purple"],
        blooms: &["Winter", "Spring"],
        traits: &["shade tolerant", "deer resistant", "drought tolerant"],
        description: "A leathery evergreen shade perennial that blooms reliably in late winter and early spring with nodding cup-shaped rose and plum flowers.",
    },
    PlantSpec {
        slug: "christmas-fern",
        name: "Christmas Fern",
        botanical: "Polystichum acrostichoides",
        kind: "perennial",
        form: "fern",
        evergreen: true,
        zones: [3, 9],
        sun: &["part", "shade"],
        water: "medium",
        height: 24.0,
        spread: 24.0,
        start_height: 8.0,
        start_spread: 8.0,
        years: 3.0,
        growth: "medium",
        foliage: "foliage-dark",
        bark: None,
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native", "shade tolerant", "deer resistant"],
        description: "A sturdy native evergreen woodland fern with glossy leathery dark green fronds that stay handsome on shaded slopes through winter.",
    },
    PlantSpec {
        slug: "autumn-fern",
        name: "Autumn Fern",
        botanical: "Dryopteris erythrosora",
        kind: "perennial",
        form: "fern",
        evergreen: true,
        zones: [5, 9],
        sun: &["part", "shade"],
        water: "medium",
        height: 24.0,
        spread: 24.0,
        start_height: 8.0,
        start_spread: 8.0,
        years: 3.0,
        growth: "medium",
        foliage: "foliage-green",
        bark: None,
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["shade tolerant", "deer resistant"],
        description: "A semi-evergreen shade fern whose spring fronds unfurl in warm coppery-bronze tones before maturing to lush glossy green.",
    },
    PlantSpec {
        slug: "lily-of-the-nile",
        name: "Lily of the Nile",
        botanical: "Agapanthus praecox",
        kind: "perennial",
        form: "strappy",
        evergreen: true,
        zones: [8, 11],
        sun: &["full", "part"],
        water: "low",
        height: 36.0,
        spread: 28.0,
        start_height: 12.0,
        start_spread: 10.0,
        years: 3.0,
        growth: "medium",
        foliage: "foliage-dark",
        bark: None,
        fall_desc: None,
        fall_mat: None,
        bloom: Some(("Summer", "Sky blue")),
        flower_mat: Some("flower-blue"),
        flower_colors: &["Blue"],
        blooms: &["Summer"],
        traits: &["drought tolerant", "salt tolerant", "deer resistant"],
        description: "A bold warm-climate perennial forming dense clumps of arching strap leaves topped by globe-shaped umbels of clear blue summer blooms.",
    },
    PlantSpec {
        slug: "red-hot-poker",
        name: "Red Hot Poker",
        botanical: "Kniphofia uvaria",
        kind: "perennial",
        form: "spiky",
        evergreen: false,
        zones: [5, 9],
        sun: &["full"],
        water: "low",
        height: 36.0,
        spread: 24.0,
        start_height: 12.0,
        start_spread: 8.0,
        years: 3.0,
        growth: "medium",
        foliage: "foliage-green",
        bark: None,
        fall_desc: None,
        fall_mat: Some("foliage-dormant"),
        bloom: Some(("Summer", "Fiery orange-red")),
        flower_mat: Some("flower-orange"),
        flower_colors: &["Orange", "Red"],
        blooms: &["Summer"],
        traits: &["drought tolerant", "deer resistant", "attracts pollinators", "attracts birds"],
        description: "A striking architectural perennial with grassy leaf mounds and bold torch-like flower spikes glowing fiery orange and coral red.",
    },
    PlantSpec {
        slug: "blanket-flower",
        name: "Blanket Flower",
        botanical: "Gaillardia aristata",
        kind: "perennial",
        form: "clump-flower",
        evergreen: false,
        zones: [3, 10],
        sun: &["full"],
        water: "low",
        height: 20.0,
        spread: 20.0,
        start_height: 6.0,
        start_spread: 7.0,
        years: 2.0,
        growth: "fast",
        foliage: "foliage-green",
        bark: None,
        fall_desc: None,
        fall_mat: Some("foliage-dormant"),
        bloom: Some(("Summer and Fall", "Orange and crimson")),
        flower_mat: Some("flower-orange"),
        flower_colors: &["Orange", "Red", "Yellow"],
        blooms: &["Summer", "Fall"],
        traits: &["native", "drought tolerant", "salt tolerant", "deer resistant", "attracts pollinators"],
        description: "A heat-loving native prairie daisy blooming tirelessly from early summer to frost in vivid banded shades of orange, red, and gold.",
    },
    // ==================== Ornamental Grasses (6) ====================
    PlantSpec {
        slug: "switchgrass",
        name: "Switchgrass",
        botanical: "Panicum virgatum",
        kind: "grass",
        form: "grass",
        evergreen: false,
        zones: [4, 9],
        sun: &["full"],
        water: "low",
        height: 60.0,
        spread: 36.0,
        start_height: 18.0,
        start_spread: 12.0,
        years: 3.0,
        growth: "fast",
        foliage: "foliage-blue",
        bark: None,
        fall_desc: Some("Golden tan and burgundy"),
        fall_mat: Some("foliage-autumn"),
        bloom: Some(("Summer and Fall", "Airy beige plumes")),
        flower_mat: Some("grass-plume"),
        flower_colors: &[],
        blooms: &["Summer", "Fall"],
        traits: &["native", "drought tolerant", "salt tolerant", "deer resistant", "attracts birds"],
        description: "An upright native tallgrass forming clean architectural columns topped by cloud-like summer seed panicles and sturdy winter stems.",
    },
    PlantSpec {
        slug: "pink-muhly-grass",
        name: "Pink Muhly Grass",
        botanical: "Muhlenbergia capillaris",
        kind: "grass",
        form: "grass",
        evergreen: false,
        zones: [6, 10],
        sun: &["full"],
        water: "low",
        height: 36.0,
        spread: 36.0,
        start_height: 12.0,
        start_spread: 12.0,
        years: 2.0,
        growth: "fast",
        foliage: "foliage-green",
        bark: None,
        fall_desc: Some("Warm tan"),
        fall_mat: Some("foliage-dormant"),
        bloom: Some(("Fall", "Cotton-candy pink plumes")),
        flower_mat: Some("flower-pink"),
        flower_colors: &["Pink"],
        blooms: &["Fall"],
        traits: &["native", "drought tolerant", "salt tolerant", "deer resistant"],
        description: "A showstopping warm-season native grass with glossy fine blades that disappears under billowing clouds of rose-pink plumes in autumn.",
    },
    PlantSpec {
        slug: "prairie-dropseed",
        name: "Prairie Dropseed",
        botanical: "Sporobolus heterolepis",
        kind: "grass",
        form: "grass",
        evergreen: false,
        zones: [3, 9],
        sun: &["full"],
        water: "low",
        height: 30.0,
        spread: 30.0,
        start_height: 10.0,
        start_spread: 10.0,
        years: 3.0,
        growth: "slow",
        foliage: "foliage-green",
        bark: None,
        fall_desc: Some("Copper orange"),
        fall_mat: Some("foliage-orange"),
        bloom: Some(("Summer and Fall", "Fragrant tan panicles")),
        flower_mat: Some("grass-plume"),
        flower_colors: &[],
        blooms: &["Summer", "Fall"],
        traits: &["native", "fragrant", "drought tolerant", "deer resistant", "attracts birds"],
        description: "A refined fine-textured native bunchgrass with fountain-like emerald mounds, cilantro-scented late summer plumes, and copper fall color.",
    },
    PlantSpec {
        slug: "japanese-forest-grass",
        name: "Japanese Forest Grass",
        botanical: "Hakonechloa macra",
        kind: "grass",
        form: "grass",
        evergreen: false,
        zones: [5, 9],
        sun: &["part", "shade"],
        water: "medium",
        height: 16.0,
        spread: 24.0,
        start_height: 6.0,
        start_spread: 8.0,
        years: 3.0,
        growth: "slow",
        foliage: "foliage-light",
        bark: None,
        fall_desc: Some("Warm golden russet"),
        fall_mat: Some("foliage-yellow"),
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["shade tolerant", "deer resistant"],
        description: "A cascading shade-loving ornamental grass with luminous chartreuse bamboo-like blades that flow gracefully over stone borders and steps.",
    },
    PlantSpec {
        slug: "blue-oat-grass",
        name: "Blue Oat Grass",
        botanical: "Helictotrichon sempervirens",
        kind: "grass",
        form: "grass",
        evergreen: true,
        zones: [4, 8],
        sun: &["full"],
        water: "low",
        height: 28.0,
        spread: 28.0,
        start_height: 10.0,
        start_spread: 10.0,
        years: 3.0,
        growth: "medium",
        foliage: "foliage-blue",
        bark: None,
        fall_desc: None,
        fall_mat: None,
        bloom: Some(("Summer", "Wheat-tan plumes")),
        flower_mat: Some("grass-plume"),
        flower_colors: &[],
        blooms: &["Summer"],
        traits: &["drought tolerant", "deer resistant"],
        description: "A crisp spiky evergreen bunchgrass with steel-blue blades and arching oat-like summer flower spikes suited for modern xeric beds.",
    },
    PlantSpec {
        slug: "mexican-feather-grass",
        name: "Mexican Feather Grass",
        botanical: "Nassella tenuissima",
        kind: "grass",
        form: "grass",
        evergreen: false,
        zones: [7, 10],
        sun: &["full"],
        water: "low",
        height: 24.0,
        spread: 24.0,
        start_height: 8.0,
        start_spread: 8.0,
        years: 2.0,
        growth: "fast",
        foliage: "foliage-light",
        bark: None,
        fall_desc: Some("Silky blonde"),
        fall_mat: Some("foliage-dormant"),
        bloom: Some(("Summer", "Silky cream plumes")),
        flower_mat: Some("grass-plume"),
        flower_colors: &[],
        blooms: &["Summer"],
        traits: &["native", "drought tolerant", "deer resistant"],
        description: "An ultra-fine, hair-like xeric grass whose shimmering green-to-blonde filaments ripple continuously in the slightest breeze.",
    },
    // ==================== Groundcovers (6) ====================
    PlantSpec {
        slug: "bearberry",
        name: "Bearberry",
        botanical: "Arctostaphylos uva-ursi",
        kind: "groundcover",
        form: "mat",
        evergreen: true,
        zones: [2, 6],
        sun: &["full", "part"],
        water: "low",
        height: 8.0,
        spread: 48.0,
        start_height: 4.0,
        start_spread: 12.0,
        years: 4.0,
        growth: "slow",
        foliage: "foliage-dark",
        bark: None,
        fall_desc: None,
        fall_mat: None,
        bloom: Some(("Spring", "Pale pink")),
        flower_mat: Some("flower-pink"),
        flower_colors: &["Pink"],
        blooms: &["Spring"],
        traits: &["native", "drought tolerant", "salt tolerant", "deer resistant", "attracts birds"],
        description: "A rugged creeping evergreen native shrublet with small glossy leaves, dainty spring bells, and bright red berries on sandy slopes.",
    },
    PlantSpec {
        slug: "orange-stonecrop",
        name: "Orange Stonecrop",
        botanical: "Phedimus kamtschaticus",
        kind: "groundcover",
        form: "mat",
        evergreen: false,
        zones: [3, 8],
        sun: &["full"],
        water: "low",
        height: 6.0,
        spread: 20.0,
        start_height: 3.0,
        start_spread: 6.0,
        years: 2.0,
        growth: "fast",
        foliage: "foliage-green",
        bark: None,
        fall_desc: Some("Russet red"),
        fall_mat: Some("foliage-bronze"),
        bloom: Some(("Summer", "Golden orange")),
        flower_mat: Some("flower-yellow"),
        flower_colors: &["Yellow", "Orange"],
        blooms: &["Summer"],
        traits: &["drought tolerant", "deer resistant", "attracts pollinators"],
        description: "A tough succulent groundcover with scalloped glossy foliage and starry golden-orange summer flowers for rock gardens and green roofs.",
    },
    PlantSpec {
        slug: "creeping-jenny",
        name: "Creeping Jenny",
        botanical: "Lysimachia nummularia",
        kind: "groundcover",
        form: "mat",
        evergreen: false,
        zones: [3, 9],
        sun: &["full", "part", "shade"],
        water: "high",
        height: 4.0,
        spread: 24.0,
        start_height: 2.0,
        start_spread: 8.0,
        years: 2.0,
        growth: "fast",
        foliage: "foliage-light",
        bark: None,
        fall_desc: None,
        fall_mat: Some("foliage-yellow"),
        bloom: Some(("Summer", "Bright yellow")),
        flower_mat: Some("flower-yellow"),
        flower_colors: &["Yellow"],
        blooms: &["Summer"],
        traits: &["shade tolerant", "deer resistant"],
        description: "A luminous low-hugging groundcover with coin-shaped chartreuse leaves and cup-shaped yellow blossoms that soften stone edges.",
    },
    PlantSpec {
        slug: "wild-ginger",
        name: "Wild Ginger",
        botanical: "Asarum canadense",
        kind: "groundcover",
        form: "mat",
        evergreen: false,
        zones: [3, 7],
        sun: &["part", "shade"],
        water: "medium",
        height: 8.0,
        spread: 20.0,
        start_height: 3.0,
        start_spread: 6.0,
        years: 3.0,
        growth: "medium",
        foliage: "foliage-dark",
        bark: None,
        fall_desc: None,
        fall_mat: Some("foliage-dormant"),
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["native", "shade tolerant", "deer resistant"],
        description: "A lush woodland native carpet formed of velvety heart-shaped rich green leaves that thrive in deep shaded beds under mature trees.",
    },
    PlantSpec {
        slug: "lambs-ear",
        name: "Lamb's Ear",
        botanical: "Stachys byzantina",
        kind: "groundcover",
        form: "mat",
        evergreen: true,
        zones: [4, 8],
        sun: &["full"],
        water: "low",
        height: 12.0,
        spread: 24.0,
        start_height: 4.0,
        start_spread: 8.0,
        years: 2.0,
        growth: "fast",
        foliage: "foliage-blue",
        bark: None,
        fall_desc: None,
        fall_mat: None,
        bloom: Some(("Summer", "Soft purple")),
        flower_mat: Some("flower-purple"),
        flower_colors: &["Purple"],
        blooms: &["Summer"],
        traits: &["drought tolerant", "deer resistant", "attracts pollinators"],
        description: "A tactile border groundcover prized for its thick, velvety silver-gray leaves and woolly summer flower spikes.",
    },
    PlantSpec {
        slug: "mondo-grass",
        name: "Mondo Grass",
        botanical: "Ophiopogon japonicus",
        kind: "groundcover",
        form: "strappy",
        evergreen: true,
        zones: [6, 10],
        sun: &["full", "part", "shade"],
        water: "low",
        height: 10.0,
        spread: 14.0,
        start_height: 4.0,
        start_spread: 6.0,
        years: 2.0,
        growth: "medium",
        foliage: "foliage-dark",
        bark: None,
        fall_desc: None,
        fall_mat: None,
        bloom: None,
        flower_mat: None,
        flower_colors: &[],
        blooms: &[],
        traits: &["shade tolerant", "drought tolerant", "deer resistant"],
        description: "A dense, tufted dark emerald evergreen edging grass ideal for planting between stepping stones and lining formal garden walks.",
    },
];

fn build_plant_item(spec: &PlantSpec) -> (CString, Owned) {
    let id_str = format!("{PREFIX}{}", spec.slug);
    let id_c = cstr(&id_str);
    let slug_c = cstr(spec.slug);
    let name_c = cstr(spec.name);
    let bot_c = cstr(spec.botanical);
    let kind_c = cstr(spec.kind);
    let form_c = cstr(spec.form);
    let cat_str = category_for_type(spec.kind);
    let cat_c = cstr(cat_str);
    let water_c = cstr(spec.water);
    let growth_c = cstr(spec.growth);
    let foliage_c = cstr(spec.foliage);
    let leaf_c = cstr(leaf_color_for(spec.foliage));
    let desc_c = cstr(spec.description);

    let spread_5 = growth_at_5(spec.start_spread, spec.spread, spec.years);
    let height_5 = growth_at_5(spec.start_height, spec.height, spec.years);
    let snap = !matches!(spec.kind, "deciduous-tree" | "evergreen-tree" | "palm")
        && spec.spread <= 60.0;

    let mut item = Owned::empty_object();
    {
        let mut e = item.edit();
        e.set_text(c"id", &id_c);
        e.set_text(c"name", &name_c);
        e.set_text(c"category", &cat_c);
        e.set_number(c"width", spread_5);
        e.set_number(c"height", height_5);
        e.set_number(c"depth", spread_5);
        e.set_text(c"layer", c"plants");
        e.set_text(c"mount", c"floor");

        {
            let mut slots = e.ensure_object(c"slots");
            let trunk = cstr(spec.bark.unwrap_or("bark-brown"));
            let flowers = cstr(spec.flower_mat.unwrap_or("foliage-flowering"));
            slots.set_text(c"trunk", &trunk);
            slots.set_text(c"foliage", &foliage_c);
            slots.set_text(c"flowers", &flowers);
            if !spec.evergreen {
                let fall = cstr(spec.fall_mat.unwrap_or("foliage-dormant"));
                slots.set_text(c"fall", &fall);
            }
        }

        e.set_flag(c"snapToWalls", snap);

        let mut kw_owned: Vec<CString> = vec![
            bot_c.clone(),
            cstr(type_label(spec.kind)),
            cstr(if spec.evergreen { "evergreen" } else { "deciduous" }),
            cstr("plant"),
            cstr("landscape"),
        ];
        if let Some((_, color)) = spec.bloom {
            kw_owned.push(cstr("flowering"));
            kw_owned.push(cstr(color));
        }
        for &tr in spec.traits {
            kw_owned.push(cstr(tr));
        }
        e.set_strings(c"keywords", kw_owned.iter().map(CString::as_c_str));

        {
            let mut p = e.ensure_object(c"plant");
            p.set_text(c"id", &slug_c);
            p.set_text(c"name", &name_c);
            p.set_text(c"botanical", &bot_c);
            p.set_text(c"category", &cat_c);
            p.set_text(c"type", &kind_c);
            p.set_text(c"form", &form_c);
            p.set_flag(c"evergreen", spec.evergreen);
            p.set_numbers(c"zones", &[f64::from(spec.zones[0]), f64::from(spec.zones[1])]);
            let sun_cs: Vec<CString> = spec.sun.iter().map(|s| cstr(s)).collect();
            p.set_strings(c"sun", sun_cs.iter().map(CString::as_c_str));
            p.set_text(c"water", &water_c);
            p.set_number(c"height", spec.height);
            p.set_number(c"spread", spec.spread);
            {
                let mut start = p.ensure_object(c"start");
                start.set_number(c"height", spec.start_height);
                start.set_number(c"spread", spec.start_spread);
            }
            p.set_number(c"years", spec.years);
            p.set_text(c"growth", &growth_c);
            if let Some((season, color)) = spec.bloom {
                let mut bloom = p.ensure_object(c"bloom");
                let season_c = cstr(season);
                let color_c = cstr(color);
                bloom.set_text(c"season", &season_c);
                bloom.set_text(c"color", &color_c);
            }
            p.set_text(c"foliage", &foliage_c);
            if let Some(bark) = spec.bark {
                let bark_c = cstr(bark);
                p.set_text(c"bark", &bark_c);
            }
            if let Some(flower) = spec.flower_mat {
                let flower_c = cstr(flower);
                p.set_text(c"flower", &flower_c);
            }
            if let Some(fall_desc) = spec.fall_desc {
                let fall_c = cstr(fall_desc);
                p.set_text(c"fall", &fall_c);
            }
            p.set_text(c"description", &desc_c);
            p.set_text(c"leafColor", &leaf_c);
            let fc_cs: Vec<CString> = spec.flower_colors.iter().map(|s| cstr(s)).collect();
            p.set_strings(c"flowerColors", fc_cs.iter().map(CString::as_c_str));
            let bl_cs: Vec<CString> = spec.blooms.iter().map(|s| cstr(s)).collect();
            p.set_strings(c"blooms", bl_cs.iter().map(CString::as_c_str));
            let tr_cs: Vec<CString> = spec.traits.iter().map(|s| cstr(s)).collect();
            p.set_strings(c"traits", tr_cs.iter().map(CString::as_c_str));
        }
    }

    (id_c, bake(item))
}

// ============================================================================
// Procedural 3D Mesh Builder (original models.bin layout per src/scene.rs)
// ============================================================================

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

fn v3_norm(a: [f64; 3]) -> [f64; 3] {
    let len = v3_dot(a, a).sqrt();
    if len > 1e-12 {
        [a[0] / len, a[1] / len, a[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

impl MeshBuilder {
    fn new(slot_count: usize) -> Self {
        assert!(slot_count >= 1 && slot_count <= 32);
        Self {
            verts: Vec::new(),
            faces: Vec::new(),
            slot_count: slot_count as u16,
        }
    }

    fn v(&mut self, x: f64, y: f64, z: f64) -> u16 {
        assert!(x.is_finite() && y.is_finite() && z.is_finite());
        let idx = u16::try_from(self.verts.len()).expect("vertex index overflow");
        self.verts.push([x, y, z]);
        idx
    }

    /// Push a triangle with outward CCW winding `(b - a) x (c - a)`.
    fn tri(&mut self, a: u16, b: u16, c: u16, slot: u16) {
        assert!(slot < self.slot_count, "slot out of range");
        assert!(a != b && b != c && c != a, "degenerate triangle indices");
        let n = v3_cross(
            v3_sub(self.verts[b as usize], self.verts[a as usize]),
            v3_sub(self.verts[c as usize], self.verts[a as usize]),
        );
        assert!(v3_dot(n, n) > 1e-10, "zero-area triangle");
        self.faces.push([a, b, c, slot]);
    }

    /// Push a quad (a, b, c, d) in outward CCW order.
    fn quad(&mut self, a: u16, b: u16, c: u16, d: u16, slot: u16) {
        self.tri(a, b, c, slot);
        self.tri(a, c, d, slot);
    }

    /// Axis-aligned solid box [x0..x1] x [y0..y1] x [z0..z1] with outward normals.
    fn add_box(&mut self, x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64, slot: u16) {
        assert!(x1 > x0 + 1e-4 && y1 > y0 + 1e-4 && z1 > z0 + 1e-4);
        let p000 = self.v(x0, y0, z0);
        let p100 = self.v(x1, y0, z0);
        let p101 = self.v(x1, y0, z1);
        let p001 = self.v(x0, y0, z1);
        let p010 = self.v(x0, y1, z0);
        let p110 = self.v(x1, y1, z0);
        let p111 = self.v(x1, y1, z1);
        let p011 = self.v(x0, y1, z1);
        // +Y top
        self.quad(p010, p011, p111, p110, slot);
        // -Y bottom
        self.quad(p000, p100, p101, p001, slot);
        // +X right
        self.quad(p100, p110, p111, p101, slot);
        // -X left
        self.quad(p001, p011, p010, p000, slot);
        // +Z front
        self.quad(p001, p101, p111, p011, slot);
        // -Z back
        self.quad(p100, p000, p010, p110, slot);
    }

    /// Solid vertical prism over a 2D polygon in XZ (points ordered CCW when
    /// viewed from +Y, i.e., `signed_area(x, z) < 0` in right-handed Y-up;
    /// this helper normalizes winding automatically).
    fn add_poly_prism(&mut self, pts: &[(f64, f64)], y0: f64, y1: f64, slot: u16) {
        assert!(pts.len() >= 3 && y1 > y0 + 1e-4);
        // Compute signed area in (x, z). For +Y outward normal on top face,
        // consecutive vertices p[i], p[i+1] satisfy (p[i]-c) x (p[i+1]-c) has +Y,
        // meaning (dx_i * dz_next - dz_i * dx_next) < 0 (CW in (x, +z)).
        let mut area2 = 0.0;
        for i in 0..pts.len() {
            let (x0, z0) = pts[i];
            let (x1, z1) = pts[(i + 1) % pts.len()];
            area2 += x0 * z1 - x1 * z0;
        }
        let ordered: Vec<(f64, f64)> = if area2 > 0.0 {
            pts.iter().copied().rev().collect()
        } else {
            pts.to_vec()
        };
        let n = ordered.len();
        let mut bot = Vec::with_capacity(n);
        let mut top = Vec::with_capacity(n);
        for &(x, z) in &ordered {
            bot.push(self.v(x, y0, z));
            top.push(self.v(x, y1, z));
        }
        // Top cap (+Y) and bottom cap (-Y) using fan from vertex 0 (convex).
        for i in 1..n - 1 {
            self.tri(top[0], top[i], top[i + 1], slot);
            self.tri(bot[0], bot[i + 1], bot[i], slot);
        }
        // Side walls facing outward.
        for i in 0..n {
            let j = (i + 1) % n;
            self.quad(bot[i], bot[j], top[j], top[i], slot);
        }
    }

    /// Solid cylinder or frustum centered at `(cx, cz)` from `y0` to `y1`.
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
        assert!(segs >= 3 && y1 > y0 + 1e-4 && (r0 > 1e-3 || r1 > 1e-3));
        let mut bot = Vec::with_capacity(segs);
        let mut top = Vec::with_capacity(segs);
        for i in 0..segs {
            let a = phase - TAU * (i as f64) / (segs as f64);
            let (cs, sn) = (a.cos(), a.sin());
            if r0 > 1e-3 {
                bot.push(self.v(cx + cs * r0, y0, cz + sn * r0));
            }
            if r1 > 1e-3 {
                top.push(self.v(cx + cs * r1, y1, cz + sn * r1));
            }
        }
        if r0 > 1e-3 && r1 > 1e-3 {
            let bc = self.v(cx, y0, cz);
            let tc = self.v(cx, y1, cz);
            for i in 0..segs {
                let j = (i + 1) % segs;
                self.quad(bot[i], bot[j], top[j], top[i], slot);
                self.tri(tc, top[i], top[j], slot);
                self.tri(bc, bot[j], bot[i], slot);
            }
        } else if r0 > 1e-3 {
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

    /// Revolved lathe solid around `(cx, cz)` from a sequence of `(radius, y)`
    /// rings ordered bottom-to-top. Closes bottom and top when requested.
    fn add_lathe(
        &mut self,
        cx: f64,
        cz: f64,
        profile: &[(f64, f64)],
        segs: usize,
        phase: f64,
        cap_bot: bool,
        cap_top: bool,
        slot: u16,
    ) {
        assert!(profile.len() >= 2 && segs >= 3);
        let mut rings: Vec<Vec<u16>> = Vec::with_capacity(profile.len());
        for &(r, y) in profile {
            assert!(r > 1e-3);
            let mut ring = Vec::with_capacity(segs);
            for i in 0..segs {
                let a = phase - TAU * (i as f64) / (segs as f64);
                ring.push(self.v(cx + a.cos() * r, y, cz + a.sin() * r));
            }
            rings.push(ring);
        }
        for k in 0..rings.len() - 1 {
            for i in 0..segs {
                let j = (i + 1) % segs;
                self.quad(rings[k][i], rings[k][j], rings[k + 1][j], rings[k + 1][i], slot);
            }
        }
        if cap_bot {
            let bc = self.v(cx, profile[0].1, cz);
            for i in 0..segs {
                let j = (i + 1) % segs;
                self.tri(bc, rings[0][j], rings[0][i], slot);
            }
        }
        if cap_top {
            let last = rings.len() - 1;
            let tc = self.v(cx, profile[last].1, cz);
            for i in 0..segs {
                let j = (i + 1) % segs;
                self.tri(tc, rings[last][i], rings[last][j], slot);
            }
        }
    }

    /// Hollow cylindrical or polygonal ring wall from `y0` to `y1`.
    fn add_ring_wall(
        &mut self,
        cx: f64,
        cz: f64,
        y0: f64,
        y1: f64,
        r_in: f64,
        r_out: f64,
        segs: usize,
        phase: f64,
        slot: u16,
    ) {
        assert!(segs >= 3 && y1 > y0 + 1e-4 && r_out > r_in + 1e-3 && r_in > 1e-3);
        let mut ob = Vec::with_capacity(segs);
        let mut ot = Vec::with_capacity(segs);
        let mut ib = Vec::with_capacity(segs);
        let mut it = Vec::with_capacity(segs);
        for i in 0..segs {
            let a = phase - TAU * (i as f64) / (segs as f64);
            let (cs, sn) = (a.cos(), a.sin());
            ob.push(self.v(cx + cs * r_out, y0, cz + sn * r_out));
            ot.push(self.v(cx + cs * r_out, y1, cz + sn * r_out));
            ib.push(self.v(cx + cs * r_in, y0, cz + sn * r_in));
            it.push(self.v(cx + cs * r_in, y1, cz + sn * r_in));
        }
        for i in 0..segs {
            let j = (i + 1) % segs;
            // Outer wall
            self.quad(ob[i], ob[j], ot[j], ot[i], slot);
            // Inner wall (facing inward)
            self.quad(ib[j], ib[i], it[i], it[j], slot);
            // Top rim (+Y)
            self.quad(it[i], ot[i], ot[j], it[j], slot);
            // Bottom rim (-Y)
            self.quad(ob[i], ib[i], ib[j], ob[j], slot);
        }
    }

    /// Oriented rectangular 3D beam connecting `a` to `b`.
    fn add_beam(&mut self, a: [f64; 3], b: [f64; 3], half_u: f64, half_v: f64, slot: u16) {
        let dir = v3_sub(b, a);
        assert!(v3_dot(dir, dir) > 1e-6);
        let fwd = v3_norm(dir);
        let ref_up = if fwd[1].abs() > 0.92 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let u = v3_norm(v3_cross(fwd, ref_up));
        let v = v3_norm(v3_cross(u, fwd));
        let corners = [
            (-half_u, -half_v),
            (half_u, -half_v),
            (half_u, half_v),
            (-half_u, half_v),
        ];
        let mut pa = [0u16; 4];
        let mut pb = [0u16; 4];
        for (i, &(cu, cv)) in corners.iter().enumerate() {
            let ox = u[0] * cu + v[0] * cv;
            let oy = u[1] * cu + v[1] * cv;
            let oz = u[2] * cu + v[2] * cv;
            pa[i] = self.v(a[0] + ox, a[1] + oy, a[2] + oz);
            pb[i] = self.v(b[0] + ox, b[1] + oy, b[2] + oz);
        }
        // Check winding on end cap at `b`: (pb[1]-pb[0]) x (pb[2]-pb[0]) = u x v = fwd.
        self.quad(pb[0], pb[1], pb[2], pb[3], slot);
        self.quad(pa[3], pa[2], pa[1], pa[0], slot);
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.quad(pa[i], pa[j], pb[j], pb[i], slot);
        }
    }

    /// Sculpted organic faceted boulder sitting flat on y = 0.
    fn add_boulder(&mut self, rx: f64, ry: f64, rz: f64, seed: u32, slot: u16) {
        let rings = 5usize;
        let segs = 12usize;
        let mut grid: Vec<Vec<u16>> = Vec::new();
        let deform = |nx: f64, ny: f64, nz: f64| -> f64 {
            let s = f64::from(seed) * 0.73;
            1.0 + 0.14 * (2.3 * nx + 1.9 * nz + s).sin() * (1.7 * ny - s * 0.5).cos()
                + 0.08 * (4.1 * nx - 3.4 * nz + s * 1.3).cos()
        };
        let mut raw_rings: Vec<Vec<[f64; 3]>> = Vec::new();
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for r in 0..=rings {
            let phi = -0.35 * PI + (r as f64 / rings as f64) * (0.76 * PI);
            let (cp, sp) = (phi.cos(), phi.sin());
            let mut row = Vec::with_capacity(segs);
            for i in 0..segs {
                let theta = -TAU * (i as f64) / (segs as f64);
                let nx = cp * theta.cos();
                let ny = sp;
                let nz = cp * theta.sin();
                let k = deform(nx, ny, nz);
                let y = if r == 0 {
                    0.0
                } else {
                    ((ny + 0.45) * 0.69 * ry * k).max(0.0)
                };
                let scale_xy = if r == 0 { 0.82 } else { 1.0 };
                let pt = [nx * rx * k * scale_xy, y, nz * rz * k * scale_xy];
                min_y = min_y.min(pt[1]);
                max_y = max_y.max(pt[1]);
                row.push(pt);
            }
            raw_rings.push(row);
        }
        // Normalize vertical span to [0, ry] cleanly.
        let y_scale = ry / (max_y - min_y).max(1.0);
        for row in &mut raw_rings {
            let mut vrow = Vec::with_capacity(segs);
            for p in row.iter() {
                let x = p[0].clamp(-rx, rx);
                let y = ((p[1] - min_y) * y_scale).clamp(0.0, ry);
                let z = p[2].clamp(-rz, rz);
                vrow.push(self.v(x, y, z));
            }
            grid.push(vrow);
        }
        for r in 0..rings {
            for i in 0..segs {
                let j = (i + 1) % segs;
                self.quad(grid[r][i], grid[r][j], grid[r + 1][j], grid[r + 1][i], slot);
            }
        }
        let bc = self.v(0.0, 0.0, 0.0);
        let tc = self.v(0.0, ry, 0.0);
        for i in 0..segs {
            let j = (i + 1) % segs;
            self.tri(bc, grid[0][j], grid[0][i], slot);
            self.tri(tc, grid[rings][i], grid[rings][j], slot);
        }
    }

    /// Encode to little-endian `models.bin` bytes and assert all quantization
    /// and runtime invariants from `src/scene.rs::MeshSpan`.
    fn finish(self) -> (Vec<u8>, usize, usize, f64) {
        let count = self.verts.len();
        let triangles = self.faces.len();
        assert!((3..=65536).contains(&count), "invalid vertex count {count}");
        assert!(
            (1..=20000).contains(&triangles),
            "invalid triangle count {triangles}"
        );
        let mut max_abs = 0.0_f64;
        for &[x, y, z] in &self.verts {
            assert!(x.is_finite() && y.is_finite() && z.is_finite());
            assert!(y >= -1e-3, "mesh dips below ground y={y}");
            max_abs = max_abs.max(x.abs()).max(y.abs()).max(z.abs());
        }
        assert!(max_abs > 1e-3, "empty mesh bounds");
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
                "triangle collapsed after i16 quantization"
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

// ============================================================================
// Modest 2D Plan Symbol Builder (matches src/plan.rs::catalog_symbol)
// ============================================================================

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
            e.set_text(c"layer", c"test");
            e.set_text(c"k", c"poly");
            {
                let mut arr = e.ensure_array(c"pts");
                for &(x, y) in pts {
                    let mut p = arr.append_object();
                    p.set_number(c"x", (x * 100.0).round() / 100.0);
                    p.set_number(c"y", (y * 100.0).round() / 100.0);
                }
            }
            if let Some(fill_color) = fill {
                let fc = cstr(fill_color);
                e.set_text(c"fill", &fc);
            }
            {
                let mut st = e.ensure_object(c"stroke");
                let sc = cstr(stroke);
                st.set_text(c"color", &sc);
                st.set_number(c"width", width);
            }
            if closed {
                e.set_flag(c"closed", true);
            }
        }
        assert!(self.list.edit().append_owned(node));
    }

    fn rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, fill: Option<&str>, stroke: &str, w: f64) {
        self.poly(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], fill, stroke, w, true);
    }

    fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, stroke: &str, w: f64) {
        self.poly(&[(x0, y0), (x1, y1)], None, stroke, w, false);
    }

    fn ngon(
        &mut self,
        cx: f64,
        cy: f64,
        r: f64,
        sides: usize,
        phase: f64,
        fill: Option<&str>,
        stroke: &str,
        w: f64,
    ) {
        let pts: Vec<(f64, f64)> = (0..sides)
            .map(|i| {
                let a = phase + TAU * (i as f64) / (sides as f64);
                (cx + a.cos() * r, cy + a.sin() * r)
            })
            .collect();
        self.poly(&pts, fill, stroke, w, true);
    }

    fn circle(&mut self, cx: f64, cy: f64, r: f64, fill: Option<&str>, stroke: &str, w: f64) {
        let mut node = Owned::empty_object();
        {
            let mut e = node.edit();
            e.set_text(c"layer", c"test");
            e.set_text(c"k", c"arc");
            {
                let mut c = e.ensure_object(c"c");
                c.set_number(c"x", (cx * 100.0).round() / 100.0);
                c.set_number(c"y", (cy * 100.0).round() / 100.0);
            }
            e.set_number(c"r", (r * 100.0).round() / 100.0);
            e.set_number(c"a0", 0.0);
            e.set_number(c"a1", 6.283185);
            if let Some(fill_color) = fill {
                let fc = cstr(fill_color);
                e.set_text(c"fill", &fc);
            }
            {
                let mut st = e.ensure_object(c"stroke");
                let sc = cstr(stroke);
                st.set_text(c"color", &sc);
                st.set_number(c"width", w);
            }
        }
        assert!(self.list.edit().append_owned(node));
    }

    fn finish(self) -> Owned {
        let n = self.list.view().count() as usize;
        assert!(
            (1..=MAX_SYMBOL_PRIMITIVES).contains(&n),
            "symbol primitive count {n} out of modest bounds"
        );
        self.list
    }
}

// ============================================================================
// 24 Original Landscape Objects
// ============================================================================

struct ObjectSpec {
    slug: &'static str,
    name: &'static str,
    category: &'static str,
    width: f64,
    depth: f64,
    height: f64,
    slots: &'static [(&'static str, &'static str)],
    keywords: &'static [&'static str],
    unit_cost: f64,
    labor: f64,
    build: fn(&mut MeshBuilder, &mut SymBuilder),
}

const INK: &str = "#2b2a27";
const SUB: &str = "#78736a";
const WOOD_FILL: &str = "#f5efe6";
const STONE_FILL: &str = "#efede8";
const SOIL_FILL: &str = "#ded5c8";
const WATER_FILL: &str = "#d8ebf2";
const STEEL_FILL: &str = "#e8e9eb";

fn build_cedar_pergola(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 144 W x 120 D x 102 H; slots: 0=wood, 1=base
    let (hw, hd) = (72.0, 60.0);
    let posts = [
        (-hw + 12.0, -hd + 12.0),
        (hw - 12.0, -hd + 12.0),
        (hw - 12.0, hd - 12.0),
        (-hw + 12.0, hd - 12.0),
    ];
    for &(px, pz) in &posts {
        m.add_box(px - 6.0, 0.0, pz - 6.0, px + 6.0, 14.0, pz + 6.0, 1);
        m.add_box(px - 7.0, 14.0, pz - 7.0, px + 7.0, 16.0, pz + 7.0, 1);
        m.add_box(px - 2.75, 16.0, pz - 2.75, px + 2.75, 92.0, pz + 2.75, 0);
        // Knee braces along X and Z
        let sx = if px < 0.0 { 1.0 } else { -1.0 };
        let sz = if pz < 0.0 { 1.0 } else { -1.0 };
        m.add_beam([px, 70.0, pz], [px + sx * 18.0, 88.0, pz], 1.5, 2.0, 0);
        m.add_beam([px, 70.0, pz], [px, 88.0, pz + sz * 18.0], 1.5, 2.0, 0);
    }
    // Doubled carrier beams along X (front and back)
    for &pz in &[-hd + 12.0, hd - 12.0] {
        for &off in &[-3.75, 3.75] {
            m.add_box(-hw, 84.0, pz + off - 0.85, hw, 93.0, pz + off + 0.85, 0);
        }
    }
    // 9 overhead rafters spanning Z
    for i in 0..9 {
        let rx = -hw + 8.0 + (i as f64) * ((144.0 - 16.0) / 8.0);
        m.add_box(rx - 0.85, 92.0, -hd, rx + 0.85, 99.0, hd, 0);
    }
    // 9 top shade purlins spanning X
    for i in 0..9 {
        let pz = -hd + 6.0 + (i as f64) * ((120.0 - 12.0) / 8.0);
        m.add_box(-hw + 2.0, 99.0, pz - 0.75, hw - 2.0, 102.0, pz + 0.75, 0);
    }
    s.rect(-hw, -hd, hw, hd, Some(WOOD_FILL), INK, 1.0);
    for &(px, pz) in &posts {
        s.rect(px - 5.0, pz - 5.0, px + 5.0, pz + 5.0, Some(STONE_FILL), INK, 0.9);
    }
    for i in 0..7 {
        let rx = -hw + 18.0 + (i as f64) * 18.0;
        s.line(rx, -hd, rx, hd, SUB, 0.6);
    }
}

fn build_garden_entry_arbor(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 72 W x 36 D x 94 H; slots: 0=wood, 1=lattice
    let posts = [(-26.0, -14.0), (-26.0, 14.0), (26.0, -14.0), (26.0, 14.0)];
    for &(px, pz) in &posts {
        m.add_box(px - 2.0, 0.0, pz - 2.0, px + 2.0, 78.0, pz + 2.0, 0);
    }
    // Side lattice panels (x = -26 and x = +26)
    for &px in &[-26.0, 26.0] {
        for &y in &[12.0, 74.0] {
            m.add_box(px - 1.0, y, -12.0, px + 1.0, y + 2.0, 12.0, 0);
        }
        for i in 0..5 {
            let y = 22.0 + (i as f64) * 11.0;
            m.add_box(px - 0.4, y, -12.0, px + 0.4, y + 1.0, 12.0, 1);
        }
        for i in 0..3 {
            let z = -6.0 + (i as f64) * 6.0;
            m.add_box(px - 0.5, 14.0, z - 0.5, px + 0.5, 74.0, z + 0.5, 1);
        }
    }
    // Arched top beams on front and back + curved purlins
    let arch_segs = 8usize;
    let arch_pt = |i: usize| -> (f64, f64) {
        let t = (i as f64) / (arch_segs as f64);
        let x = -34.0 + 68.0 * t;
        let u = (t - 0.5) * 2.0;
        let y = 92.0 - 15.0 * u * u;
        (x, y)
    };
    for &pz in &[-14.0, 14.0] {
        for i in 0..arch_segs {
            let (x0, y0) = arch_pt(i);
            let (x1, y1) = arch_pt(i + 1);
            m.add_beam([x0, y0, pz], [x1, y1, pz], 1.5, 2.0, 0);
        }
    }
    for i in 0..=arch_segs {
        let (x, y) = arch_pt(i);
        m.add_box(x - 1.0, y + 0.5, -18.0, x + 1.0, y + 2.0, 18.0, 0);
    }
    s.rect(-36.0, -18.0, 36.0, 18.0, Some("#ffffff"), INK, 1.0);
    s.rect(-28.0, -16.0, -24.0, 16.0, Some(WOOD_FILL), INK, 0.8);
    s.rect(24.0, -16.0, 28.0, 16.0, Some(WOOD_FILL), INK, 0.8);
    for &x in &[-16.0, 0.0, 16.0] {
        s.line(x, -18.0, x, 18.0, SUB, 0.65);
    }
}

fn build_octagonal_gazebo(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 144 W x 144 D x 132 H; slots: 0=wood, 1=deck, 2=roof
    let phase = PI / 8.0;
    let r_deck = 66.0;
    let r_post = 60.0;
    let r_roof = 72.0;
    let ring = |r: f64| -> Vec<(f64, f64)> {
        (0..8)
            .map(|i| {
                let a = phase + TAU * (i as f64) / 8.0;
                (a.cos() * r, a.sin() * r)
            })
            .collect()
    };
    let deck_pts = ring(r_deck);
    m.add_poly_prism(&deck_pts, 0.0, 8.0, 1);
    let post_pts = ring(r_post);
    for &(px, pz) in &post_pts {
        m.add_box(px - 2.5, 8.0, pz - 2.5, px + 2.5, 92.0, pz + 2.5, 0);
    }
    // Perimeter beams + railings (leave side 0 open as entry!)
    for i in 0..8 {
        let j = (i + 1) % 8;
        let (x0, z0) = post_pts[i];
        let (x1, z1) = post_pts[j];
        // Upper fascia ring beam
        m.add_beam([x0, 90.0, z0], [x1, 90.0, z1], 2.0, 3.0, 0);
        if i == 0 {
            continue;
        }
        // Bottom and top railings + 3 balusters
        m.add_beam([x0, 12.0, z0], [x1, 12.0, z1], 1.2, 1.2, 0);
        m.add_beam([x0, 40.0, z0], [x1, 40.0, z1], 1.5, 1.2, 0);
        for k in 1..=3 {
            let t = (k as f64) / 4.0;
            let bx = x0 + (x1 - x0) * t;
            let bz = z0 + (z1 - z0) * t;
            m.add_box(bx - 0.75, 12.0, bz - 0.75, bx + 0.75, 40.0, bz + 0.75, 0);
        }
    }
    // Octagonal pitched roof + cupola cap
    m.add_frustum(0.0, 0.0, 91.0, r_roof, 124.0, 6.0, 8, phase, 2);
    m.add_frustum(0.0, 0.0, 124.0, 7.0, 132.0, 0.0, 8, phase, 0);

    s.ngon(0.0, 0.0, r_roof, 8, phase, Some(WOOD_FILL), INK, 1.0);
    s.ngon(0.0, 0.0, r_post, 8, phase, None, SUB, 0.7);
    for &(px, pz) in &post_pts {
        s.line(0.0, 0.0, px * 1.18, pz * 1.18, SUB, 0.6);
    }
    s.circle(0.0, 0.0, 6.0, Some("#ffffff"), INK, 0.8);
}

fn build_cedar_privacy_trellis(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 72 W x 6 D x 78 H; slots: 0=wood, 1=hardware
    // Steel ground shoes
    for &px in &[-33.5, 33.5] {
        m.add_box(px - 2.5, 0.0, -3.0, px + 2.5, 5.0, 3.0, 1);
        m.add_box(px - 2.0, 5.0, -2.0, px + 2.0, 76.0, 2.0, 0);
    }
    // Top cap rail and bottom rail
    m.add_box(-36.0, 76.0, -2.75, 36.0, 78.0, 2.75, 0);
    m.add_box(-31.5, 5.0, -1.5, 31.5, 8.0, 1.5, 0);
    // Horizontal privacy slats up to 58"
    for i in 0..9 {
        let y = 9.5 + (i as f64) * 5.2;
        m.add_box(-31.5, y, -0.75, 31.5, y + 4.2, 0.75, 0);
    }
    // Upper open trellis grid 58..76
    m.add_box(-31.5, 57.0, -1.2, 31.5, 59.0, 1.2, 0);
    for i in 1..6 {
        let x = -31.5 + (i as f64) * (63.0 / 6.0);
        m.add_box(x - 0.5, 59.0, -0.6, x + 0.5, 76.0, 0.6, 0);
    }
    m.add_box(-31.5, 67.0, -0.6, 31.5, 68.2, 0.6, 0);

    s.rect(-36.0, -3.0, 36.0, 3.0, Some(WOOD_FILL), INK, 1.0);
    s.rect(-36.0, -3.0, -31.0, 3.0, Some(STEEL_FILL), INK, 0.8);
    s.rect(31.0, -3.0, 36.0, 3.0, Some(STEEL_FILL), INK, 0.8);
    s.line(-31.0, 0.0, 31.0, 0.0, SUB, 0.6);
}

fn build_cedar_potting_bench(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 54 W x 24 D x 52 H; slots: 0=wood, 1=top
    let legs = [(-25.0, -10.0), (25.0, -10.0), (25.0, 10.0), (-25.0, 10.0)];
    for &(lx, lz) in &legs {
        let top_h = if lz < 0.0 { 52.0 } else { 34.0 };
        m.add_box(lx - 1.5, 0.0, lz - 1.5, lx + 1.5, top_h, lz + 1.5, 0);
    }
    // Lower storage shelf slats
    for i in 0..4 {
        let z = -8.5 + (i as f64) * 5.2;
        m.add_box(-23.5, 8.0, z, 23.5, 9.2, z + 4.2, 0);
    }
    // Apron + worktop frame + galvanized metal potting surface
    m.add_box(-26.0, 31.0, -11.5, 26.0, 34.0, 11.5, 0);
    m.add_box(-27.0, 34.0, -12.0, 27.0, 35.5, 12.0, 1);
    // Backsplash and side containment walls
    m.add_box(-26.5, 35.5, -12.0, 26.5, 45.0, -10.8, 0);
    m.add_box(-26.5, 35.5, -10.8, -25.3, 41.0, 4.0, 0);
    m.add_box(25.3, 35.5, -10.8, 26.5, 41.0, 4.0, 0);
    // Upper narrow shelf for pots and hand tools
    m.add_box(-27.0, 49.5, -12.0, 27.0, 51.2, -5.0, 0);

    s.rect(-27.0, -12.0, 27.0, 12.0, Some(STEEL_FILL), INK, 1.0);
    s.rect(-27.0, -12.0, 27.0, -5.0, Some(WOOD_FILL), INK, 0.8);
    s.rect(-22.0, -3.0, 22.0, 9.0, None, SUB, 0.7);
}

fn build_arched_garden_bridge(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 96 W x 42 D x 38 H; slots: 0=wood, 1=deck
    let arch_y = |x: f64| -> f64 {
        let u = x / 48.0;
        10.0 * (1.0 - u * u).max(0.0)
    };
    let segs = 12usize;
    // Twin curved stringers
    for &z in &[-18.0, 18.0] {
        for i in 0..segs {
            let x0 = -47.0 + 94.0 * (i as f64) / (segs as f64);
            let x1 = -47.0 + 94.0 * ((i + 1) as f64) / (segs as f64);
            m.add_beam([x0, arch_y(x0) + 2.0, z], [x1, arch_y(x1) + 2.0, z], 1.5, 1.8, 0);
        }
    }
    // 13 deck planks across width
    for i in 0..13 {
        let x = -44.0 + (i as f64) * (88.0 / 12.0);
        let y = arch_y(x) + 4.0;
        m.add_box(x - 2.8, y, -20.5, x + 2.8, y + 1.5, 20.5, 1);
    }
    // 6 posts and curved rails on both sides
    for &z in &[-19.5, 19.5] {
        for &px in &[-42.0, 0.0, 42.0] {
            let by = arch_y(px) + 4.0;
            m.add_box(px - 1.5, by, z - 1.5, px + 1.5, by + 22.5, z + 1.5, 0);
        }
        for i in 0..6 {
            let x0 = -42.0 + 84.0 * (i as f64) / 6.0;
            let x1 = -42.0 + 84.0 * ((i + 1) as f64) / 6.0;
            m.add_beam([x0, arch_y(x0) + 26.5, z], [x1, arch_y(x1) + 26.5, z], 1.4, 1.2, 0);
            m.add_beam([x0, arch_y(x0) + 16.5, z], [x1, arch_y(x1) + 16.5, z], 0.9, 0.9, 0);
        }
    }
    s.rect(-48.0, -21.0, 48.0, 21.0, Some(WOOD_FILL), INK, 1.0);
    s.line(-48.0, -18.0, 48.0, -18.0, INK, 0.8);
    s.line(-48.0, 18.0, 48.0, 18.0, INK, 0.8);
    for &x in &[-36.0, -24.0, -12.0, 0.0, 12.0, 24.0, 36.0] {
        s.line(x, -18.0, x, 18.0, SUB, 0.6);
    }
}

fn build_cedar_raised_bed(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 96 W x 48 D x 18 H; slots: 0=wood, 1=soil
    let (hw, hd) = (48.0, 24.0);
    for &(px, pz) in &[(-hw + 2.0, -hd + 2.0), (hw - 2.0, -hd + 2.0), (hw - 2.0, hd - 2.0), (-hw + 2.0, hd - 2.0)] {
        m.add_box(px - 2.0, 0.0, pz - 2.0, px + 2.0, 17.0, pz + 2.0, 0);
    }
    // 3 tiered planks around perimeter
    for tier in 0..3 {
        let y0 = (tier as f64) * 5.5;
        let y1 = y0 + 5.2;
        m.add_box(-hw, y0, -hd, hw, y1, -hd + 1.8, 0);
        m.add_box(-hw, y0, hd - 1.8, hw, y1, hd, 0);
        m.add_box(-hw, y0, -hd + 1.8, -hw + 1.8, y1, hd - 1.8, 0);
        m.add_box(hw - 1.8, y0, -hd + 1.8, hw, y1, hd - 1.8, 0);
    }
    // Top cap ledge
    m.add_box(-hw, 16.5, -hd, hw, 18.0, -hd + 3.5, 0);
    m.add_box(-hw, 16.5, hd - 3.5, hw, 18.0, hd, 0);
    m.add_box(-hw, 16.5, -hd + 3.5, -hw + 3.5, 18.0, hd - 3.5, 0);
    m.add_box(hw - 3.5, 16.5, -hd + 3.5, hw, 18.0, hd - 3.5, 0);
    // Soil bed
    m.add_box(-hw + 1.8, 0.0, -hd + 1.8, hw - 1.8, 14.5, hd - 1.8, 1);

    s.rect(-hw, -hd, hw, hd, Some(WOOD_FILL), INK, 1.0);
    s.rect(-hw + 3.5, -hd + 3.5, hw - 3.5, hd - 3.5, Some(SOIL_FILL), SUB, 0.8);
    s.line(-hw + 3.5, 0.0, hw - 3.5, 0.0, SUB, 0.5);
}

fn build_corten_raised_bed(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 72 W x 36 D x 24 H; slots: 0=metal, 1=soil
    let (hw, hd) = (36.0, 17.7);
    // Folded steel perimeter walls
    m.add_box(-hw, 0.0, -hd, hw, 23.0, -hd + 1.2, 0);
    m.add_box(-hw, 0.0, hd - 1.2, hw, 23.0, hd, 0);
    m.add_box(-hw, 0.0, -hd + 1.2, -hw + 1.2, 23.0, hd - 1.2, 0);
    m.add_box(hw - 1.2, 0.0, -hd + 1.2, hw, 23.0, hd - 1.2, 0);
    // Rolled top lip
    m.add_box(-hw, 23.0, -hd, hw, 24.0, -hd + 2.2, 0);
    m.add_box(-hw, 23.0, hd - 2.2, hw, 24.0, hd, 0);
    m.add_box(-hw, 23.0, -hd + 2.2, -hw + 2.2, 24.0, hd - 2.2, 0);
    m.add_box(hw - 2.2, 23.0, -hd + 2.2, hw, 24.0, hd - 2.2, 0);
    // Vertical seam ribs
    for &x in &[-18.0, 0.0, 18.0] {
        m.add_box(x - 0.5, 0.0, -18.0, x + 0.5, 23.0, -hd, 0);
        m.add_box(x - 0.5, 0.0, hd, x + 0.5, 23.0, 18.0, 0);
    }
    m.add_box(-hw + 1.2, 0.0, -hd + 1.2, hw - 1.2, 20.5, hd - 1.2, 1);

    s.rect(-hw, -18.0, hw, 18.0, Some("#ede1d6"), INK, 1.0);
    s.rect(-hw + 2.2, -15.8, hw - 2.2, 15.8, Some(SOIL_FILL), SUB, 0.8);
}

fn build_limestone_planter_trough(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 60 W x 20 D x 22 H; slots: 0=stone, 1=soil
    let (hw, hd) = (30.0, 10.0);
    // Plinth base
    m.add_box(-hw + 1.0, 0.0, -hd + 1.0, hw - 1.0, 3.0, hd - 1.0, 0);
    // Thick limestone walls
    m.add_box(-hw + 0.5, 3.0, -hd + 0.5, hw - 0.5, 19.5, -hd + 3.0, 0);
    m.add_box(-hw + 0.5, 3.0, hd - 3.0, hw - 0.5, 19.5, hd - 0.5, 0);
    m.add_box(-hw + 0.5, 3.0, -hd + 3.0, -hw + 3.0, 19.5, hd - 3.0, 0);
    m.add_box(hw - 3.0, 3.0, -hd + 3.0, hw - 0.5, 19.5, hd - 3.0, 0);
    // Projecting coping rim
    m.add_box(-hw, 19.5, -hd, hw, 22.0, -hd + 3.2, 0);
    m.add_box(-hw, 19.5, hd - 3.2, hw, 22.0, hd, 0);
    m.add_box(-hw, 19.5, -hd + 3.2, -hw + 3.2, 22.0, hd - 3.2, 0);
    m.add_box(hw - 3.2, 19.5, -hd + 3.2, hw, 22.0, hd - 3.2, 0);
    m.add_box(-hw + 3.0, 3.0, -hd + 3.0, hw - 3.0, 18.5, hd - 3.0, 1);

    s.rect(-hw, -hd, hw, hd, Some(STONE_FILL), INK, 1.0);
    s.rect(-hw + 3.2, -hd + 3.2, hw - 3.2, hd - 3.2, Some(SOIL_FILL), SUB, 0.8);
}

fn build_terracotta_urn(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 24 W x 24 D x 30 H; slots: 0=body, 1=soil
    let profile = [
        (7.5, 0.0),
        (7.5, 2.0),
        (4.8, 5.0),
        (4.4, 8.5),
        (8.5, 13.0),
        (10.8, 19.0),
        (10.2, 25.0),
        (12.0, 28.0),
        (12.0, 30.0),
        (10.2, 30.0),
        (9.5, 26.5),
    ];
    m.add_lathe(0.0, 0.0, &profile, 14, 0.0, true, false, 0);
    m.add_frustum(0.0, 0.0, 24.5, 9.4, 26.8, 9.6, 14, 0.0, 1);

    s.circle(0.0, 0.0, 12.0, Some("#f0dfd3"), INK, 1.0);
    s.circle(0.0, 0.0, 9.6, Some(SOIL_FILL), SUB, 0.8);
}

fn build_flagstone_stepping_path(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 96 W x 24 D x 2 H; slots: 0=stone
    let stones: &[&[(f64, f64)]] = &[
        &[(-47.0, -4.0), (-42.0, -10.5), (-32.0, -9.0), (-29.5, -1.0), (-34.0, 6.5), (-44.0, 5.0)],
        &[(-26.0, -5.0), (-20.0, -11.0), (-11.0, -8.5), (-9.0, 0.5), (-15.0, 8.0), (-24.5, 4.5)],
        &[(-7.5, -1.0), (-1.5, -9.0), (8.5, -7.5), (10.5, 2.5), (4.0, 10.5), (-5.5, 8.0)],
        &[(12.5, -6.5), (20.0, -11.5), (28.5, -7.5), (29.5, 1.5), (22.5, 7.5), (13.5, 3.0)],
        &[(31.5, -2.5), (38.0, -9.5), (46.5, -6.0), (47.5, 3.5), (40.5, 10.0), (32.0, 6.0)],
    ];
    for stone in stones {
        m.add_poly_prism(stone, 0.0, 2.0, 0);
        s.poly(stone, Some(STONE_FILL), INK, 0.9, true);
    }
}

fn build_natural_landscape_boulder(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 44 W x 34 D x 26 H; slots: 0=stone
    m.add_boulder(22.0, 26.0, 17.0, 17, 0);
    let outline = [
        (-21.0, -3.0),
        (-16.0, -14.0),
        (-2.0, -16.5),
        (14.0, -13.0),
        (21.5, -2.0),
        (17.0, 12.0),
        (4.0, 16.5),
        (-12.0, 14.0),
        (-20.0, 6.0),
    ];
    s.poly(&outline, Some(STONE_FILL), INK, 1.0, true);
    s.poly(&[(-11.0, -4.0), (0.0, -8.0), (11.0, -2.0), (5.0, 7.0), (-7.0, 5.0)], None, SUB, 0.7, true);
    s.line(-11.0, -4.0, -16.0, -14.0, SUB, 0.6);
    s.line(11.0, -2.0, 17.0, 12.0, SUB, 0.6);
}

fn build_cedar_compost_bin(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 42 W x 42 D x 36 H; slots: 0=wood, 1=compost
    let h = 21.0;
    for &(px, pz) in &[(-h + 1.5, -h + 1.5), (h - 1.5, -h + 1.5), (h - 1.5, h - 1.5), (-h + 1.5, h - 1.5)] {
        m.add_box(px - 1.5, 0.0, pz - 1.5, px + 1.5, 34.5, pz + 1.5, 0);
    }
    for i in 0..6 {
        let y0 = 1.0 + (i as f64) * 5.4;
        let y1 = y0 + 4.0;
        m.add_box(-h, y0, -h, h, y1, -h + 1.2, 0);
        m.add_box(-h, y0, h - 1.2, h, y1, h, 0);
        m.add_box(-h, y0, -h + 1.2, -h + 1.2, y1, h - 1.2, 0);
        m.add_box(h - 1.2, y0, -h + 1.2, h, y1, h - 1.2, 0);
    }
    // Slatted lid
    for i in 0..5 {
        let z0 = -h + 1.5 + (i as f64) * 8.0;
        m.add_box(-h, 34.5, z0, h, 36.0, z0 + 7.0, 0);
    }
    // Compost fill inside
    m.add_box(-h + 1.5, 0.0, -h + 1.5, h - 1.5, 24.0, h - 1.5, 1);

    s.rect(-h, -h, h, h, Some(WOOD_FILL), INK, 1.0);
    s.rect(-h + 2.5, -h + 2.5, h - 2.5, h - 2.5, None, SUB, 0.7);
    for &y in &[-10.5, 0.0, 10.5] {
        s.line(-h + 2.5, y, h - 2.5, y, SUB, 0.6);
    }
}

fn build_timber_rain_barrel(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 26 W x 26 D x 38 H; slots: 0=wood, 1=bands, 2=spigot
    let profile = [
        (10.0, 0.0),
        (11.0, 9.0),
        (11.6, 19.0),
        (11.0, 29.0),
        (10.2, 38.0),
        (9.2, 38.0),
        (9.2, 36.0),
    ];
    m.add_lathe(0.0, -1.0, &profile, 14, 0.0, true, true, 0);
    // 3 iron hoops
    for &(y, r) in &[(5.0, 10.9), (19.0, 11.8), (32.5, 11.0)] {
        m.add_ring_wall(0.0, -1.0, y - 0.8, y + 0.8, r - 0.5, r, 14, 0.0, 1);
    }
    // Brass spigot on +Z front
    m.add_box(-0.9, 6.5, 9.5, 0.9, 8.3, 12.8, 2);
    m.add_box(-0.7, 5.0, 11.4, 0.7, 7.0, 12.8, 2);

    s.circle(0.0, -1.0, 11.8, Some(WOOD_FILL), INK, 1.0);
    s.circle(0.0, -1.0, 9.2, Some(STEEL_FILL), SUB, 0.75);
    s.rect(-1.2, 9.5, 1.2, 13.0, Some("#d9c27e"), INK, 0.8);
}

fn build_tiered_stone_fountain(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 60 W x 60 D x 66 H; slots: 0=stone, 1=water
    let phase = PI / 8.0;
    // Octagonal ground basin
    m.add_frustum(0.0, 0.0, 0.0, 29.0, 3.0, 29.0, 8, phase, 0);
    m.add_ring_wall(0.0, 0.0, 3.0, 16.0, 24.5, 28.5, 8, phase, 0);
    m.add_ring_wall(0.0, 0.0, 16.0, 18.0, 23.5, 30.0, 8, phase, 0);
    // Basin water surface
    m.add_frustum(0.0, 0.0, 3.0, 24.4, 14.5, 24.4, 8, phase, 1);
    // Central pedestal and lower bowl
    let lower_col = [(8.5, 3.0), (6.5, 18.0), (5.5, 32.0), (17.5, 37.0), (18.5, 40.0), (16.5, 40.0), (14.5, 37.5)];
    m.add_lathe(0.0, 0.0, &lower_col, 12, 0.0, false, false, 0);
    m.add_frustum(0.0, 0.0, 36.0, 14.0, 38.5, 15.8, 12, 0.0, 1);
    // Upper pedestal, upper bowl, and finial
    let upper_col = [(5.0, 37.5), (3.8, 50.0), (10.5, 53.5), (11.2, 56.0), (9.5, 56.0), (8.2, 54.0)];
    m.add_lathe(0.0, 0.0, &upper_col, 12, 0.0, false, false, 0);
    m.add_frustum(0.0, 0.0, 53.0, 7.8, 55.0, 9.0, 12, 0.0, 1);
    m.add_frustum(0.0, 0.0, 54.0, 3.0, 62.0, 1.5, 10, 0.0, 0);
    m.add_frustum(0.0, 0.0, 62.0, 2.2, 66.0, 0.0, 10, 0.0, 0);

    s.ngon(0.0, 0.0, 30.0, 8, phase, Some(STONE_FILL), INK, 1.0);
    s.ngon(0.0, 0.0, 24.0, 8, phase, Some(WATER_FILL), SUB, 0.8);
    s.circle(0.0, 0.0, 18.0, Some(STONE_FILL), INK, 0.85);
    s.circle(0.0, 0.0, 11.0, Some(WATER_FILL), SUB, 0.75);
    s.circle(0.0, 0.0, 3.0, Some("#ffffff"), INK, 0.8);
}

fn build_courtyard_wall_fountain(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 44 W x 24 D x 58 H; slots: 0=stone, 1=water, 2=spout
    // Back stele panel sitting at -Z
    m.add_box(-20.0, 0.0, -12.0, 20.0, 48.0, -7.0, 0);
    // Stepped arched crest cap
    m.add_box(-21.5, 48.0, -12.0, 21.5, 51.0, -6.0, 0);
    m.add_box(-15.0, 51.0, -12.0, 15.0, 55.0, -6.5, 0);
    m.add_box(-9.0, 55.0, -12.0, 9.0, 58.0, -7.0, 0);
    // Catch basin walls projecting to +Z
    m.add_box(-21.0, 0.0, -7.0, 21.0, 3.0, 11.0, 0);
    m.add_box(-21.0, 3.0, 8.0, 21.0, 17.0, 11.0, 0);
    m.add_box(-21.0, 3.0, -7.0, -18.0, 17.0, 8.0, 0);
    m.add_box(18.0, 3.0, -7.0, 21.0, 17.0, 8.0, 0);
    // Coping rim
    m.add_box(-22.0, 17.0, 7.2, 22.0, 19.0, 12.0, 0);
    m.add_box(-22.0, 17.0, -7.0, -17.2, 19.0, 7.2, 0);
    m.add_box(17.2, 17.0, -7.0, 22.0, 19.0, 7.2, 0);
    // Water surface
    m.add_box(-18.0, 3.0, -7.0, 18.0, 15.5, 8.0, 1);
    // Bronze rosette plate and spout
    m.add_box(-4.0, 33.0, -7.0, 4.0, 41.0, -5.8, 2);
    m.add_box(-1.0, 36.0, -5.8, 1.0, 38.0, -1.5, 2);

    s.rect(-22.0, -12.0, 22.0, -6.5, Some(STONE_FILL), INK, 1.0);
    s.rect(-22.0, -6.5, 22.0, 12.0, Some(STONE_FILL), INK, 1.0);
    s.rect(-17.5, -6.5, 17.5, 7.5, Some(WATER_FILL), SUB, 0.8);
    s.line(0.0, -6.5, 0.0, -1.0, INK, 1.0);
}

fn build_pedestal_stone_birdbath(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 22 W x 22 D x 32 H; slots: 0=stone, 1=water
    let profile = [
        (7.5, 0.0),
        (7.5, 2.5),
        (5.5, 4.5),
        (3.4, 8.0),
        (2.8, 21.0),
        (4.2, 25.0),
        (10.5, 28.5),
        (11.0, 32.0),
        (9.6, 32.0),
        (8.6, 29.8),
    ];
    m.add_lathe(0.0, 0.0, &profile, 14, 0.0, true, false, 0);
    m.add_frustum(0.0, 0.0, 28.5, 8.2, 30.8, 9.2, 14, 0.0, 1);

    s.circle(0.0, 0.0, 11.0, Some(STONE_FILL), INK, 1.0);
    s.circle(0.0, 0.0, 9.2, Some(WATER_FILL), SUB, 0.8);
    s.circle(0.0, 0.0, 2.8, Some("#ffffff"), SUB, 0.6);
}

fn build_raised_stone_koi_pond(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 120 W x 84 D x 22 H; slots: 0=stone, 1=coping, 2=water
    let (hw, hd) = (60.0, 42.0);
    let wall = 10.0;
    // Outer stone walls + floor
    m.add_box(-hw, 0.0, -hd, hw, 2.5, hd, 0);
    m.add_box(-hw, 2.5, -hd, hw, 19.5, -hd + wall, 0);
    m.add_box(-hw, 2.5, hd - wall, hw, 19.5, hd, 0);
    m.add_box(-hw, 2.5, -hd + wall, -hw + wall, 19.5, hd - wall, 0);
    m.add_box(hw - wall, 2.5, -hd + wall, hw, 19.5, hd - wall, 0);
    // Flat flagstone coping cap
    m.add_box(-hw, 19.5, -hd, hw, 22.0, -hd + wall + 1.5, 1);
    m.add_box(-hw, 19.5, hd - wall - 1.5, hw, 22.0, hd, 1);
    m.add_box(-hw, 19.5, -hd + wall + 1.5, -hw + wall + 1.5, 22.0, hd - wall - 1.5, 1);
    m.add_box(hw - wall - 1.5, 19.5, -hd + wall + 1.5, hw, 22.0, hd - wall - 1.5, 1);
    // Recessed water volume
    m.add_box(-hw + wall, 2.5, -hd + wall, hw - wall, 17.5, hd - wall, 2);
    // Stepped stone waterfall weir at one end
    m.add_box(-hw + 3.0, 19.5, -14.0, -hw + 14.0, 28.0, 14.0, 0);
    m.add_box(-hw + 4.0, 28.0, -12.0, -hw + 16.5, 30.0, 12.0, 1);
    m.add_box(-hw + 14.0, 17.5, -9.0, -hw + 15.5, 28.0, 9.0, 2);

    s.rect(-hw, -hd, hw, hd, Some(STONE_FILL), INK, 1.0);
    s.rect(-hw + wall + 1.5, -hd + wall + 1.5, hw - wall - 1.5, hd - wall - 1.5, Some(WATER_FILL), INK, 0.85);
    s.rect(-hw + 3.0, -14.0, -hw + 16.5, 14.0, Some(STONE_FILL), INK, 0.8);
}

fn build_curved_stone_bench(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 64 W x 22 D x 18 H; slots: 0=stone
    let r_mid = 66.0;
    let half_span = 0.44; // radians each side
    let z_off = 63.0; // shift arc center so curved band fits cleanly inside z in [-11, 11]
    let arc_pt = |r: f64, a: f64| -> (f64, f64) { (r * a.sin(), z_off - r * a.cos()) };
    // 2 sculpted pedestal legs
    for &ang in &[-0.28_f64, 0.28_f64] {
        let mut pts = Vec::with_capacity(4);
        let da = 0.065;
        pts.push(arc_pt(r_mid - 6.0, ang - da));
        pts.push(arc_pt(r_mid + 6.0, ang - da));
        pts.push(arc_pt(r_mid + 6.0, ang + da));
        pts.push(arc_pt(r_mid - 6.0, ang + da));
        m.add_poly_prism(&pts, 0.0, 14.5, 0);
    }
    // 7-segment curved seat slab
    let segs = 7usize;
    let mut sym_outer = Vec::with_capacity(segs + 1);
    let mut sym_inner = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let a = -half_span + 2.0 * half_span * (i as f64) / (segs as f64);
        sym_outer.push(arc_pt(r_mid + 7.5, a));
        sym_inner.push(arc_pt(r_mid - 7.5, a));
    }
    for i in 0..segs {
        let quad = [sym_inner[i], sym_outer[i], sym_outer[i + 1], sym_inner[i + 1]];
        m.add_poly_prism(&quad, 14.5, 18.0, 0);
    }
    let mut band = sym_outer;
    band.extend(sym_inner.into_iter().rev());
    s.poly(&band, Some(STONE_FILL), INK, 1.0, true);
}

fn build_slatted_teak_bench(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 60 W x 25 D x 34 H; slots: 0=wood, 1=hardware
    let (hw, hd) = (30.0, 12.5);
    // Front and rear legs
    for &lx in &[-hw + 2.0, hw - 2.0] {
        m.add_box(lx - 1.5, 0.0, hd - 3.5, lx + 1.5, 24.5, hd - 0.5, 0);
        m.add_box(lx - 1.5, 0.0, -hd + 0.5, lx + 1.5, 34.0, -hd + 3.5, 0);
        // Side stretchers and armrests
        m.add_box(lx - 1.1, 6.0, -hd + 3.5, lx + 1.1, 8.0, hd - 3.5, 0);
        m.add_box(lx - 1.1, 15.0, -hd + 3.5, lx + 1.1, 17.5, hd - 3.5, 0);
        m.add_box(lx - 1.8, 24.5, -hd + 2.0, lx + 1.8, 26.5, hd, 0);
    }
    // Front and rear under-seat rails + bronze bolts
    m.add_box(-hw + 3.5, 15.0, hd - 3.0, hw - 3.5, 17.5, hd - 1.2, 0);
    m.add_box(-hw + 3.5, 15.0, -hd + 3.5, hw - 3.5, 17.5, -hd + 5.2, 0);
    for &lx in &[-hw + 2.0, hw - 2.0] {
        m.add_box(lx - 1.9, 15.8, hd - 2.4, lx + 1.9, 16.8, hd - 1.6, 1);
    }
    // 5 seat slats
    for i in 0..5 {
        let z = -hd + 4.8 + (i as f64) * 3.8;
        m.add_box(-hw + 3.5, 17.5, z, hw - 3.5, 18.8, z + 3.0, 0);
    }
    // 5 backrest slats
    for i in 0..5 {
        let y = 20.5 + (i as f64) * 2.7;
        m.add_box(-hw + 3.5, y, -hd + 1.2, hw - 3.5, y + 2.0, -hd + 2.4, 0);
    }

    s.rect(-hw, -hd, hw, hd, Some(WOOD_FILL), INK, 1.0);
    s.rect(-hw, -hd, -hw + 3.5, hd, Some(WOOD_FILL), INK, 0.85);
    s.rect(hw - 3.5, -hd, hw, hd, Some(WOOD_FILL), INK, 0.85);
    s.line(-hw + 3.5, -hd + 3.5, hw - 3.5, -hd + 3.5, INK, 0.85);
    s.line(-hw + 3.5, 2.0, hw - 3.5, 2.0, SUB, 0.6);
}

fn build_linear_stone_fire_table(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 60 W x 30 D x 20 H; slots: 0=stone, 1=top, 2=burner, 3=media
    let (hw, hd) = (30.0, 15.0);
    // Ledgestone base
    m.add_box(-hw + 2.0, 0.0, -hd + 2.0, hw - 2.0, 17.5, hd - 2.0, 0);
    // Limestone surround top leaving central recessed fire trough
    m.add_box(-hw, 17.5, -hd, hw, 20.0, -hd + 8.5, 1);
    m.add_box(-hw, 17.5, hd - 8.5, hw, 20.0, hd, 1);
    m.add_box(-hw, 17.5, -hd + 8.5, -hw + 10.0, 20.0, hd - 8.5, 1);
    m.add_box(hw - 10.0, 17.5, -hd + 8.5, hw, 20.0, hd - 8.5, 1);
    // Black steel burner pan & central burner tube
    m.add_box(-hw + 10.0, 16.5, -hd + 8.5, hw - 10.0, 18.0, hd - 8.5, 2);
    m.add_box(-hw + 10.8, 18.0, -hd + 9.2, hw - 10.8, 19.2, hd - 9.2, 3);
    m.add_box(-hw + 13.0, 19.2, -0.7, hw - 13.0, 20.0, 0.7, 2);

    s.rect(-hw, -hd, hw, hd, Some(STONE_FILL), INK, 1.0);
    s.rect(-hw + 10.0, -hd + 8.5, hw - 10.0, hd - 8.5, Some(STEEL_FILL), INK, 0.85);
    s.line(-hw + 13.0, 0.0, hw - 13.0, 0.0, INK, 1.0);
}

fn build_stone_grill_island(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 84 W x 32 D x 46 H; slots: 0=stone, 1=counter, 2=steel
    let (hw, hd) = (42.0, 16.0);
    // Stone masonry island base
    m.add_box(-hw + 1.0, 0.0, -hd + 1.5, hw - 1.0, 34.0, hd - 1.5, 0);
    // Cantilevered granite countertop (36" work height)
    m.add_box(-hw, 34.0, -hd, hw, 36.0, hd, 1);
    // Double stainless access doors on +Z front
    m.add_box(-16.0, 6.0, hd - 1.5, -0.6, 28.0, hd - 0.6, 2);
    m.add_box(0.6, 6.0, hd - 1.5, 16.0, 28.0, hd - 0.6, 2);
    // Built-in stainless grill firebox, control panel, and sloped hood
    m.add_box(-18.0, 30.0, hd - 1.5, 18.0, 35.5, hd, 2);
    m.add_box(-18.0, 36.0, -11.5, 18.0, 40.5, 11.5, 2);
    m.add_box(-17.5, 40.5, -11.0, 17.5, 46.0, 7.5, 2);
    // Hood handle bar
    m.add_box(-14.0, 41.0, 9.5, 14.0, 42.2, 10.8, 2);
    // Side burner lid on right counter
    m.add_box(24.0, 36.0, -8.0, 36.0, 37.2, 8.0, 2);

    s.rect(-hw, -hd, hw, hd, Some(STONE_FILL), INK, 1.0);
    s.rect(-18.0, -11.5, 18.0, 11.5, Some(STEEL_FILL), INK, 0.9);
    for &x in &[-10.0, 0.0, 10.0] {
        s.line(x, -10.0, x, 10.0, SUB, 0.6);
    }
    s.rect(24.0, -8.0, 36.0, 8.0, Some(STEEL_FILL), INK, 0.8);
}

fn build_concrete_bollard_planter(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 24 W x 24 D x 32 H; slots: 0=concrete, 1=accent, 2=soil
    // Tapered architectural concrete pedestal with shadow reveal
    m.add_box(-10.5, 0.0, -10.5, 10.5, 3.0, 10.5, 0);
    m.add_box(-11.5, 3.0, -11.5, 11.5, 24.0, 11.5, 0);
    // Corten reveal collar band
    m.add_box(-11.0, 24.0, -11.0, 11.0, 25.5, 11.0, 1);
    // Upper concrete planter walls
    m.add_box(-12.0, 25.5, -12.0, 12.0, 32.0, -9.5, 0);
    m.add_box(-12.0, 25.5, 9.5, 12.0, 32.0, 12.0, 0);
    m.add_box(-12.0, 25.5, -9.5, -9.5, 32.0, 9.5, 0);
    m.add_box(9.5, 25.5, -9.5, 12.0, 32.0, 9.5, 0);
    // Soil bed
    m.add_box(-9.5, 25.5, -9.5, 9.5, 30.2, 9.5, 2);

    s.rect(-12.0, -12.0, 12.0, 12.0, Some(STONE_FILL), INK, 1.0);
    s.rect(-9.5, -9.5, 9.5, 9.5, Some(SOIL_FILL), SUB, 0.8);
}

fn build_a_frame_garden_swing(m: &mut MeshBuilder, s: &mut SymBuilder) {
    // 84 W x 56 D x 76 H; slots: 0=wood, 1=chains
    // Twin cedar A-frames at x = -38 and x = +38
    for &ax in &[-38.0, 38.0] {
        for &fz in &[-25.5, 25.5] {
            m.add_box(ax - 2.2, 0.0, fz - 2.5, ax + 2.2, 2.0, fz + 2.5, 0);
        }
        m.add_beam([ax, 1.5, -25.5], [ax, 72.0, 0.0], 2.0, 2.0, 0);
        m.add_beam([ax, 1.5, 25.5], [ax, 72.0, 0.0], 2.0, 2.0, 0);
        m.add_box(ax - 1.5, 14.0, -22.0, ax + 1.5, 17.5, 22.0, 0);
        // Diagonal brace to top beam
        let sx = if ax < 0.0 { 1.0 } else { -1.0 };
        m.add_beam([ax, 54.0, 0.0], [ax + sx * 16.0, 72.0, 0.0], 1.5, 1.5, 0);
    }
    // Overhead ridge beam
    m.add_box(-42.0, 70.5, -2.5, 42.0, 76.0, 2.5, 0);
    // Suspended slatted bench seat (width 52", depth 22")
    let (bw, bd) = (26.0, 11.0);
    m.add_box(-bw, 17.5, -bd, bw, 19.5, bd, 0);
    m.add_box(-bw, 19.5, -bd, bw, 35.5, -bd + 2.0, 0);
    // Armrests
    for &sx in &[-bw + 1.2, bw - 1.2] {
        m.add_box(sx - 1.2, 19.5, bd - 2.5, sx + 1.2, 27.0, bd - 0.5, 0);
        m.add_box(sx - 1.5, 27.0, -bd + 2.0, sx + 1.5, 28.8, bd, 0);
    }
    // 4 steel suspension rods/chains from ridge beam to bench
    for &sx in &[-bw + 1.0, bw - 1.0] {
        m.add_beam([sx, 71.0, 0.0], [sx, 28.5, bd - 2.0], 0.45, 0.45, 1);
        m.add_beam([sx, 71.0, 0.0], [sx, 34.0, -bd + 1.0], 0.45, 0.45, 1);
    }

    s.rect(-42.0, -28.0, 42.0, 28.0, None, SUB, 0.7);
    s.line(-42.0, 0.0, 42.0, 0.0, INK, 1.0);
    s.rect(-40.0, -28.0, -36.0, 28.0, Some(WOOD_FILL), INK, 0.85);
    s.rect(36.0, -28.0, 40.0, 28.0, Some(WOOD_FILL), INK, 0.85);
    s.rect(-bw, -bd, bw, bd, Some(WOOD_FILL), INK, 1.0);
    s.line(-bw, -bd + 2.5, bw, -bd + 2.5, SUB, 0.7);
}

const OBJECTS: &[ObjectSpec] = &[
    // Outdoor/Garden Structures (6)
    ObjectSpec {
        slug: "cedar-pergola",
        name: "Cedar Pergola",
        category: "Outdoor/Garden Structures",
        width: 144.0,
        depth: 120.0,
        height: 102.0,
        slots: &[("wood", "wood-cedar"), ("base", "stone-limestone")],
        keywords: &["pergola", "shade structure", "patio cover", "trellis", "timber", "landscape"],
        unit_cost: 3400.0,
        labor: 1200.0,
        build: build_cedar_pergola,
    },
    ObjectSpec {
        slug: "garden-entry-arbor",
        name: "Garden Entry Arbor",
        category: "Outdoor/Garden Structures",
        width: 72.0,
        depth: 36.0,
        height: 94.0,
        slots: &[("wood", "trim-white"), ("lattice", "paint-white")],
        keywords: &["arbor", "arch", "trellis", "garden gate", "entry", "landscape"],
        unit_cost: 780.0,
        labor: 320.0,
        build: build_garden_entry_arbor,
    },
    ObjectSpec {
        slug: "octagonal-gazebo",
        name: "Octagonal Garden Gazebo",
        category: "Outdoor/Garden Structures",
        width: 144.0,
        depth: 144.0,
        height: 132.0,
        slots: &[
            ("wood", "wood-cedar"),
            ("deck", "decking-cedar"),
            ("roof", "roof-shingle-charcoal"),
        ],
        keywords: &["gazebo", "pavilion", "garden shelter", "octagonal", "backyard", "landscape"],
        unit_cost: 6800.0,
        labor: 2400.0,
        build: build_octagonal_gazebo,
    },
    ObjectSpec {
        slug: "cedar-privacy-trellis",
        name: "Cedar Privacy Trellis",
        category: "Outdoor/Garden Structures",
        width: 72.0,
        depth: 6.0,
        height: 78.0,
        slots: &[("wood", "wood-cedar"), ("hardware", "metal-black")],
        keywords: &["trellis", "privacy screen", "garden divider", "slat panel", "landscape"],
        unit_cost: 420.0,
        labor: 180.0,
        build: build_cedar_privacy_trellis,
    },
    ObjectSpec {
        slug: "cedar-potting-bench",
        name: "Cedar Potting Bench",
        category: "Outdoor/Garden Structures",
        width: 54.0,
        depth: 24.0,
        height: 52.0,
        slots: &[("wood", "wood-cedar"), ("top", "metal-galvanized")],
        keywords: &["potting bench", "garden table", "workstation", "horticulture", "landscape"],
        unit_cost: 360.0,
        labor: 0.0,
        build: build_cedar_potting_bench,
    },
    ObjectSpec {
        slug: "arched-garden-bridge",
        name: "Arched Garden Bridge",
        category: "Outdoor/Garden Structures",
        width: 96.0,
        depth: 42.0,
        height: 38.0,
        slots: &[("wood", "wood-cedar"), ("deck", "decking-cedar")],
        keywords: &["bridge", "footbridge", "pond bridge", "garden crossing", "landscape"],
        unit_cost: 1250.0,
        labor: 450.0,
        build: build_arched_garden_bridge,
    },
    // Outdoor/Yard and Garden (8)
    ObjectSpec {
        slug: "cedar-raised-bed",
        name: "Cedar Raised Garden Bed",
        category: "Outdoor/Yard and Garden",
        width: 96.0,
        depth: 48.0,
        height: 18.0,
        slots: &[("wood", "wood-cedar"), ("soil", "mulch")],
        keywords: &["raised bed", "vegetable garden", "planter bed", "kitchen garden", "landscape"],
        unit_cost: 320.0,
        labor: 140.0,
        build: build_cedar_raised_bed,
    },
    ObjectSpec {
        slug: "corten-raised-bed",
        name: "Corten Steel Raised Bed",
        category: "Outdoor/Yard and Garden",
        width: 72.0,
        depth: 36.0,
        height: 24.0,
        slots: &[("metal", "metal-corten"), ("soil", "mulch")],
        keywords: &["corten", "weathering steel", "raised bed", "modern planter", "landscape"],
        unit_cost: 640.0,
        labor: 160.0,
        build: build_corten_raised_bed,
    },
    ObjectSpec {
        slug: "limestone-planter-trough",
        name: "Limestone Planter Trough",
        category: "Outdoor/Yard and Garden",
        width: 60.0,
        depth: 20.0,
        height: 22.0,
        slots: &[("stone", "stone-limestone"), ("soil", "dirt")],
        keywords: &["planter", "trough", "stone planter", "courtyard", "landscape"],
        unit_cost: 580.0,
        labor: 120.0,
        build: build_limestone_planter_trough,
    },
    ObjectSpec {
        slug: "terracotta-garden-urn",
        name: "Terracotta Garden Urn",
        category: "Outdoor/Yard and Garden",
        width: 24.0,
        depth: 24.0,
        height: 30.0,
        slots: &[("body", "tile-terracotta"), ("soil", "dirt")],
        keywords: &["urn", "pot", "terracotta", "planter", "classical", "landscape"],
        unit_cost: 195.0,
        labor: 0.0,
        build: build_terracotta_urn,
    },
    ObjectSpec {
        slug: "flagstone-stepping-path",
        name: "Flagstone Stepping Path",
        category: "Outdoor/Yard and Garden",
        width: 96.0,
        depth: 24.0,
        height: 2.0,
        slots: &[("stone", "flagstone")],
        keywords: &["stepping stones", "flagstone", "garden path", "walkway", "hardscape"],
        unit_cost: 240.0,
        labor: 180.0,
        build: build_flagstone_stepping_path,
    },
    ObjectSpec {
        slug: "natural-landscape-boulder",
        name: "Natural Landscape Boulder",
        category: "Outdoor/Yard and Garden",
        width: 44.0,
        depth: 34.0,
        height: 26.0,
        slots: &[("stone", "stone-fieldstone")],
        keywords: &["boulder", "rock", "accent stone", "rockery", "xeriscape", "landscape"],
        unit_cost: 280.0,
        labor: 160.0,
        build: build_natural_landscape_boulder,
    },
    ObjectSpec {
        slug: "cedar-compost-bin",
        name: "Cedar Slatted Compost Bin",
        category: "Outdoor/Yard and Garden",
        width: 42.0,
        depth: 42.0,
        height: 36.0,
        slots: &[("wood", "wood-cedar"), ("compost", "mulch-black")],
        keywords: &["compost", "composter", "organic", "garden utility", "landscape"],
        unit_cost: 245.0,
        labor: 60.0,
        build: build_cedar_compost_bin,
    },
    ObjectSpec {
        slug: "timber-rain-barrel",
        name: "Timber Rain Barrel",
        category: "Outdoor/Yard and Garden",
        width: 26.0,
        depth: 26.0,
        height: 38.0,
        slots: &[
            ("wood", "wood-oak"),
            ("bands", "metal-iron"),
            ("spigot", "metal-brass"),
        ],
        keywords: &["rain barrel", "cistern", "water harvesting", "sustainability", "landscape"],
        unit_cost: 210.0,
        labor: 45.0,
        build: build_timber_rain_barrel,
    },
    // Outdoor/Water Features (4)
    ObjectSpec {
        slug: "tiered-stone-fountain",
        name: "Tiered Stone Fountain",
        category: "Outdoor/Water Features",
        width: 60.0,
        depth: 60.0,
        height: 66.0,
        slots: &[("stone", "stone-limestone"), ("water", "water")],
        keywords: &["fountain", "water feature", "courtyard", "tiered fountain", "landscape"],
        unit_cost: 2600.0,
        labor: 650.0,
        build: build_tiered_stone_fountain,
    },
    ObjectSpec {
        slug: "courtyard-wall-fountain",
        name: "Courtyard Wall Fountain",
        category: "Outdoor/Water Features",
        width: 44.0,
        depth: 24.0,
        height: 58.0,
        slots: &[
            ("stone", "stone-travertine"),
            ("water", "water"),
            ("spout", "metal-bronze"),
        ],
        keywords: &["wall fountain", "water feature", "courtyard", "basin", "landscape"],
        unit_cost: 1850.0,
        labor: 520.0,
        build: build_courtyard_wall_fountain,
    },
    ObjectSpec {
        slug: "pedestal-stone-birdbath",
        name: "Pedestal Stone Birdbath",
        category: "Outdoor/Water Features",
        width: 22.0,
        depth: 22.0,
        height: 32.0,
        slots: &[("stone", "stone-limestone"), ("water", "water")],
        keywords: &["birdbath", "garden ornament", "wildlife", "water feature", "landscape"],
        unit_cost: 165.0,
        labor: 0.0,
        build: build_pedestal_stone_birdbath,
    },
    ObjectSpec {
        slug: "raised-stone-koi-pond",
        name: "Raised Stone Koi Pond",
        category: "Outdoor/Water Features",
        width: 120.0,
        depth: 84.0,
        height: 30.0,
        slots: &[
            ("stone", "stone-fieldstone"),
            ("coping", "flagstone"),
            ("water", "water"),
        ],
        keywords: &["koi pond", "garden pond", "water garden", "waterfall", "landscape"],
        unit_cost: 5200.0,
        labor: 2200.0,
        build: build_raised_stone_koi_pond,
    },
    // Outdoor/Patio (6)
    ObjectSpec {
        slug: "curved-stone-bench",
        name: "Curved Stone Garden Bench",
        category: "Outdoor/Patio",
        width: 64.0,
        depth: 22.0,
        height: 18.0,
        slots: &[("stone", "stone-limestone")],
        keywords: &["bench", "stone bench", "curved bench", "garden seating", "landscape"],
        unit_cost: 540.0,
        labor: 120.0,
        build: build_curved_stone_bench,
    },
    ObjectSpec {
        slug: "slatted-teak-bench",
        name: "Slatted Teak Garden Bench",
        category: "Outdoor/Patio",
        width: 60.0,
        depth: 25.0,
        height: 34.0,
        slots: &[("wood", "wood-teak"), ("hardware", "metal-bronze")],
        keywords: &["bench", "teak bench", "park bench", "garden seating", "patio"],
        unit_cost: 690.0,
        labor: 0.0,
        build: build_slatted_teak_bench,
    },
    ObjectSpec {
        slug: "linear-stone-fire-table",
        name: "Linear Stone Fire Table",
        category: "Outdoor/Patio",
        width: 60.0,
        depth: 30.0,
        height: 20.0,
        slots: &[
            ("stone", "stone-ledgestone"),
            ("top", "stone-limestone"),
            ("burner", "metal-black"),
            ("media", "gravel"),
        ],
        keywords: &["fire table", "fire pit", "patio hearth", "outdoor living", "hardscape"],
        unit_cost: 1950.0,
        labor: 350.0,
        build: build_linear_stone_fire_table,
    },
    ObjectSpec {
        slug: "stone-grill-island",
        name: "Stone Grill Island",
        category: "Outdoor/Patio",
        width: 84.0,
        depth: 32.0,
        height: 46.0,
        slots: &[
            ("stone", "stone-ledgestone"),
            ("counter", "stone-granite-black"),
            ("steel", "metal-stainless"),
        ],
        keywords: &["outdoor kitchen", "grill island", "bbq", "patio", "hardscape"],
        unit_cost: 4800.0,
        labor: 1400.0,
        build: build_stone_grill_island,
    },
    ObjectSpec {
        slug: "concrete-bollard-planter",
        name: "Concrete Bollard Planter",
        category: "Outdoor/Patio",
        width: 24.0,
        depth: 24.0,
        height: 32.0,
        slots: &[
            ("concrete", "concrete-polished"),
            ("accent", "metal-corten"),
            ("soil", "mulch"),
        ],
        keywords: &["planter", "modern planter", "concrete", "entry", "patio"],
        unit_cost: 340.0,
        labor: 0.0,
        build: build_concrete_bollard_planter,
    },
    ObjectSpec {
        slug: "a-frame-garden-swing",
        name: "A-Frame Garden Swing",
        category: "Outdoor/Patio",
        width: 84.0,
        depth: 56.0,
        height: 76.0,
        slots: &[("wood", "wood-cedar"), ("chains", "metal-black")],
        keywords: &["swing", "porch swing", "garden swing", "backyard seating", "patio"],
        unit_cost: 920.0,
        labor: 240.0,
        build: build_a_frame_garden_swing,
    },
];

fn build_object_item(spec: &ObjectSpec) -> (CString, Owned) {
    let mut mesh = MeshBuilder::new(spec.slots.len());
    let mut sym = SymBuilder::new();
    (spec.build)(&mut mesh, &mut sym);
    for &[x, y, z] in &mesh.verts {
        assert!(
            x.abs() <= spec.width * 0.5 + 0.1
                && z.abs() <= spec.depth * 0.5 + 0.1
                && y >= -1e-3
                && y <= spec.height + 0.1,
            "mesh vertex ({x:.2}, {y:.2}, {z:.2}) exceeds catalog bounds ({}x{}x{}) for {}",
            spec.width,
            spec.depth,
            spec.height,
            spec.slug
        );
    }
    let (bytes, count, triangles, scale) = mesh.finish();
    let offset = super::append_mesh(&bytes);
    assert_eq!(offset % 2, 0, "append_mesh returned odd byte offset {offset}");

    let id_str = format!("{PREFIX}{}", spec.slug);
    let id_c = cstr(&id_str);
    let name_c = cstr(spec.name);
    let cat_c = cstr(spec.category);

    let mut item = Owned::empty_object();
    {
        let mut e = item.edit();
        e.set_text(c"id", &id_c);
        e.set_text(c"name", &name_c);
        e.set_text(c"category", &cat_c);
        e.set_number(c"width", spec.width);
        e.set_number(c"height", spec.height);
        e.set_number(c"depth", spec.depth);
        e.set_text(c"layer", c"furniture");
        {
            let mut slots = e.ensure_object(c"slots");
            for &(slot_name, mat_name) in spec.slots {
                let s_c = cstr(slot_name);
                let m_c = cstr(mat_name);
                slots.set_text(&s_c, &m_c);
            }
        }
        let kw_cs: Vec<CString> = spec.keywords.iter().map(|s| cstr(s)).collect();
        e.set_strings(c"keywords", kw_cs.iter().map(CString::as_c_str));
        e.replace(c"symbol", sym.finish());
        {
            let mut m_obj = e.ensure_object(c"mesh");
            m_obj.set_number(c"offset", offset as f64);
            m_obj.set_number(c"count", count as f64);
            m_obj.set_number(c"triangles", triangles as f64);
            m_obj.set_number(c"scale", scale);
            let slot_cs: Vec<CString> = spec.slots.iter().map(|(s, _)| cstr(s)).collect();
            m_obj.set_strings(c"slots", slot_cs.iter().map(CString::as_c_str));
        }
        {
            let mut price = e.ensure_object(c"price");
            price.set_number(c"unitCost", spec.unit_cost);
            price.set_number(c"labor", spec.labor);
        }
    }

    (id_c, bake(item))
}

fn check_material(materials: PlanRef<'_>, name: &CStr, context: &str) {
    assert!(
        !materials.field(name).is_null(),
        "unknown material {:?} in {context}",
        name
    );
}

fn assert_valid_plant(
    item: PlanRef<'_>,
    materials: PlanRef<'_>,
    plant_types: PlanRef<'_>,
    plant_traits: &HashSet<String>,
) {
    let id = item.id().to_str().expect("UTF-8 plant id");
    assert!(id.starts_with(PREFIX) && id.len() < 64, "bad id {id}");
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
    assert!(!plant_types.field(kind).is_null(), "unknown plant type in {id}");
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
        assert!(matches!(s.as_text().to_bytes(), b"full" | b"part" | b"shade"));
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
    if sp.flag(c"evergreen") {
        assert!(!slots.has(c"fall"), "evergreen should not have fall slot: {id}");
    } else {
        assert!(slots.has(c"fall"), "deciduous plant missing fall slot: {id}");
        check_material(materials, slots.text(c"fall"), id);
    }
    check_material(materials, sp.text(c"foliage"), id);
    if sp.has(c"bark") {
        check_material(materials, sp.text(c"bark"), id);
    }
    if sp.has(c"flower") {
        check_material(materials, sp.text(c"flower"), id);
    }

    // Ensure no new species text accidentally matches Red Oak's exact botanical test query.
    for field in [c"name", c"botanical", c"description"] {
        let lower = sp
            .text(field)
            .to_str()
            .expect("UTF-8 plant text")
            .to_ascii_lowercase();
        assert!(!lower.contains("quercus rubra"), "collides with Red Oak search in {id}");
        assert!(!lower.contains('\u{2014}'), "em dash forbidden in {id}");
    }
}

fn assert_valid_object(item: PlanRef<'_>, materials: PlanRef<'_>) {
    let id = item.id().to_str().expect("UTF-8 object id");
    assert!(id.starts_with(PREFIX) && id.len() < 64, "bad id {id}");
    assert!(
        item.text(c"category").to_bytes().starts_with(b"Outdoor/"),
        "landscape object category must be under Outdoor/: {id}"
    );
    assert!(!item.has(c"plant"), "landscape object must not have plant field: {id}");
    assert!(
        item.num(c"width") > 0.0 && item.num(c"depth") > 0.0 && item.num(c"height") > 0.0,
        "non-positive dimensions: {id}"
    );
    let sym = item.field(c"symbol");
    let sym_count = sym.count() as usize;
    assert!(
        (1..=MAX_SYMBOL_PRIMITIVES).contains(&sym_count),
        "unexpected symbol size {sym_count} in {id}"
    );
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

/// Extend the merged catalog root with original botanical species and landscape
/// objects, preserving all existing entries and their original order.
pub(super) fn extend(mut root: PlanEdit<'_>) {
    let original_count;
    let mut original_prefix: Vec<CString>;
    let mut seen_ids = HashSet::new();
    let mut seen_names = HashSet::new();
    let mut seen_plant_slugs = HashSet::new();
    let mut seen_botanicals = HashSet::new();
    let mut plant_traits = HashSet::new();
    let mut existing_species = 0usize;

    {
        let view = root.view();
        let items = view.field(c"items");
        assert!(!items.is_null() && items.count() > 0, "catalog items missing");
        original_count = items.count() as usize;
        original_prefix = Vec::with_capacity(original_count);

        for tr in view.field(c"plantTraits").children() {
            plant_traits.insert(tr.as_text().to_str().expect("UTF-8 trait").to_owned());
        }
        assert!(!plant_traits.is_empty(), "plantTraits missing");

        for entry in items.children() {
            let key = entry.key().expect("item key missing");
            original_prefix.push(key.to_owned());
            assert!(seen_ids.insert(key.to_str().expect("UTF-8 id").to_owned()));
            let name = entry.text(c"name").to_str().expect("UTF-8 name").to_ascii_lowercase();
            if !name.is_empty() {
                seen_names.insert(name);
            }
            let sp = entry.field(c"plant");
            if !sp.is_null() {
                existing_species += 1;
                seen_plant_slugs.insert(sp.id().to_str().expect("UTF-8 slug").to_ascii_lowercase());
                seen_botanicals.insert(
                    sp.text(c"botanical")
                        .to_str()
                        .expect("UTF-8 botanical")
                        .to_ascii_lowercase(),
                );
            }
        }
    }

    let mut prepared: Vec<(CString, Owned, bool)> = Vec::with_capacity(PLANTS.len() + OBJECTS.len());

    for spec in PLANTS {
        let (key, item) = build_plant_item(spec);
        let id_str = key.to_str().expect("UTF-8 id").to_owned();
        let name_lo = spec.name.to_ascii_lowercase();
        let slug_lo = spec.slug.to_ascii_lowercase();
        let bot_lo = spec.botanical.to_ascii_lowercase();
        assert!(seen_ids.insert(id_str), "duplicate item id {}", spec.slug);
        assert!(seen_names.insert(name_lo), "duplicate item name {}", spec.name);
        assert!(
            seen_plant_slugs.insert(slug_lo),
            "duplicate plant slug {}",
            spec.slug
        );
        assert!(
            seen_botanicals.insert(bot_lo),
            "duplicate botanical species {}",
            spec.botanical
        );
        prepared.push((key, item, true));
    }

    for spec in OBJECTS {
        let (key, item) = build_object_item(spec);
        let id_str = key.to_str().expect("UTF-8 id").to_owned();
        let name_lo = spec.name.to_ascii_lowercase();
        assert!(seen_ids.insert(id_str), "duplicate item id {}", spec.slug);
        assert!(seen_names.insert(name_lo), "duplicate item name {}", spec.name);
        prepared.push((key, item, false));
    }

    let added_total = prepared.len();
    {
        let view = root.view();
        let materials = view.field(c"materials");
        let plant_types = view.field(c"plantTypes");
        assert!(!materials.is_null() && !plant_types.is_null());
        for (_, item, is_plant) in &prepared {
            if *is_plant {
                assert_valid_plant(item.view(), materials, plant_types, &plant_traits);
            } else {
                assert_valid_object(item.view(), materials);
            }
        }
    }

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

    // Final catalog-level invariants: order preservation and species count.
    let view = root.view();
    let items = view.field(c"items");
    assert_eq!(items.count() as usize, original_count + added_total);
    for (i, expected_key) in original_prefix.iter().enumerate() {
        assert_eq!(
            items.at(i as i32).key(),
            Some(expected_key.as_c_str()),
            "existing item order changed at index {i}"
        );
    }
    let total_species = items
        .children()
        .filter(|entry| !entry.field(c"plant").is_null())
        .count();
    assert_eq!(total_species, existing_species + PLANTS.len());
    assert!(
        total_species >= MIN_TOTAL_SPECIES,
        "expected at least {MIN_TOTAL_SPECIES} species, got {total_species}"
    );
}
