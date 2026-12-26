//! Build-time expansion of HomeCraft's procedural material and molding catalog.
//!
//! Appends original, architecturally grounded residential finishes across all
//! 47 procedural generators and ~350+ real-section molding profiles after the
//! stock catalog merge, leaving every pre-existing entry first and untouched.

use super::json::{Owned, PlanEdit, PlanRef};
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};

// ---------------------------------------------------------------------------
// JSON / formatting helpers
// ---------------------------------------------------------------------------

fn cstr(s: &str) -> CString {
    CString::new(s).expect("catalog string must not contain interior NUL")
}

/// Format a finite number cleanly for both JSON storage and the compiled
/// catalog string pool. Using `Owned::from_bytes` guarantees every `NUMBER`
/// node carries a non-null `value` spelling for `tools/resources.rs::compile`.
fn format_num(v: f64) -> String {
    assert!(v.is_finite(), "non-finite catalog number");
    let v = (v * 10000.0).round() / 10000.0;
    let v = if v == 0.0 { 0.0 } else { v };
    if (v - v.round()).abs() < 1e-9 {
        format!("{}", v.round() as i64)
    } else {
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
}

fn json_num(v: f64) -> Owned {
    let s = format_num(v);
    Owned::from_bytes(s.as_bytes()).expect("valid JSON number literal")
}

fn set_num(edit: &mut PlanEdit<'_>, key: &CStr, v: f64) {
    edit.replace(key, json_num(v));
}

fn set_str(edit: &mut PlanEdit<'_>, key: &CStr, v: &str) {
    let cs = cstr(v);
    edit.set_text(key, &cs);
}

fn set_pair(edit: &mut PlanEdit<'_>, key: &CStr, a: f64, b: f64) {
    let mut arr = Owned::empty_array();
    {
        let mut e = arr.edit();
        e.append_owned(json_num(a));
        e.append_owned(json_num(b));
    }
    edit.replace(key, arr);
}

fn set_palette(edit: &mut PlanEdit<'_>, key: &CStr, hexes: &[&str]) {
    let mut arr = Owned::empty_array();
    {
        let mut e = arr.edit();
        for &h in hexes {
            assert_hex(h);
            let cs = cstr(h);
            e.append_owned(Owned::text(&cs));
        }
    }
    edit.replace(key, arr);
}

fn assert_hex(s: &str) {
    let b = s.as_bytes();
    assert!(
        b.len() == 7 && b[0] == b'#' && b[1..].iter().all(|c| c.is_ascii_hexdigit()),
        "invalid hex color: {s}"
    );
}

fn seed_for(id: &str) -> i32 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in id.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    ((h % 899_999_999) + 1000) as i32
}

/// Shift an `#rrggbb` hex color in brightness and warmth for authentic
/// derived grain, mortar, or patina shades without duplicating tables.
fn shift_hex(hex: &str, scale: f64, dr: i32, dg: i32, db: i32) -> String {
    assert_hex(hex);
    let r = i32::from_str_radix(&hex[1..3], 16).unwrap();
    let g = i32::from_str_radix(&hex[3..5], 16).unwrap();
    let b = i32::from_str_radix(&hex[5..7], 16).unwrap();
    let adj = |c: i32, d: i32| -> u8 {
        ((f64::from(c) * scale).round() as i32 + d).clamp(8, 250) as u8
    };
    format!("#{:02x}{:02x}{:02x}", adj(r, dr), adj(g, dg), adj(b, db))
}

fn blend_hex(a: &str, b: &str, t: f64) -> String {
    assert_hex(a);
    assert_hex(b);
    let parse = |h: &str, i: usize| i32::from_str_radix(&h[i..i + 2], 16).unwrap() as f64;
    let mix = |i: usize| -> u8 {
        (parse(a, i) * (1.0 - t) + parse(b, i) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    format!("#{:02x}{:02x}{:02x}", mix(1), mix(3), mix(5))
}

// ---------------------------------------------------------------------------
// Material registry and builder
// ---------------------------------------------------------------------------

enum ParamVal {
    Num(f64),
    Str(String),
    Bool(bool),
    List(Vec<String>),
}

struct MatSpec {
    id: String,
    name: String,
    category: String,
    color: String,
    roughness: f64,
    metalness: f64,
    texture: &'static str,
    tile: (f64, f64),
    bump: f64,
    opacity: Option<f64>,
    angle: Option<f64>,
    material_class: Option<&'static str>,
    params: Vec<(&'static str, ParamVal)>,
}

impl MatSpec {
    fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        category: impl Into<String>,
        color: impl Into<String>,
        texture: &'static str,
        tile: (f64, f64),
        roughness: f64,
        metalness: f64,
        bump: f64,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            category: category.into(),
            color: color.into(),
            roughness,
            metalness,
            texture,
            tile,
            bump,
            opacity: None,
            angle: None,
            material_class: None,
            params: Vec::new(),
        }
    }

    fn p_num(mut self, k: &'static str, v: f64) -> Self {
        self.params.push((k, ParamVal::Num(v)));
        self
    }

    fn p_str(mut self, k: &'static str, v: impl Into<String>) -> Self {
        self.params.push((k, ParamVal::Str(v.into())));
        self
    }

    fn p_bool(mut self, k: &'static str, v: bool) -> Self {
        self.params.push((k, ParamVal::Bool(v)));
        self
    }

    fn p_list(mut self, k: &'static str, items: &[&str]) -> Self {
        self.params.push((
            k,
            ParamVal::List(items.iter().map(|s| (*s).to_string()).collect()),
        ));
        self
    }

    fn opacity(mut self, v: f64) -> Self {
        self.opacity = Some(v);
        self
    }

    fn angle(mut self, deg: f64) -> Self {
        self.angle = Some(deg);
        self
    }

    fn class(mut self, c: &'static str) -> Self {
        self.material_class = Some(c);
        self
    }
}

struct MaterialRegistry<'a> {
    materials: PlanEdit<'a>,
    generators: HashSet<String>,
    used_generators: HashSet<String>,
    ids: HashSet<String>,
    names_in_cat: HashSet<(String, String)>,
    signatures: HashSet<String>,
    added: usize,
}

impl<'a> MaterialRegistry<'a> {
    fn new(materials: PlanEdit<'a>, generators: HashSet<String>) -> Self {
        let mut ids = HashSet::new();
        let mut names_in_cat = HashSet::new();
        let mut used_generators = HashSet::new();
        for item in materials.view().children() {
            let id = item.id().to_str().expect("utf8 id").to_string();
            let name = item.text(c"name").to_str().expect("utf8 name").to_string();
            let cat = item
                .text(c"category")
                .to_str()
                .expect("utf8 category")
                .to_string();
            let tex = item.text(c"texture").to_str().expect("utf8 tex");
            if !tex.is_empty() && generators.contains(tex) {
                used_generators.insert(tex.to_string());
            }
            assert!(ids.insert(id), "duplicate existing material id");
            names_in_cat.insert((cat, name));
        }
        Self {
            materials,
            generators,
            used_generators,
            ids,
            names_in_cat,
            signatures: HashSet::new(),
            added: 0,
        }
    }

    fn add(&mut self, spec: MatSpec) {
        assert!(!spec.id.is_empty() && spec.id.len() <= 96, "bad id: {}", spec.id);
        assert!(
            spec.id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            "material id must be kebab-case ASCII: {}",
            spec.id
        );
        assert!(
            !spec.name.is_empty() && spec.name.len() <= 96,
            "bad name: {}",
            spec.name
        );
        assert!(!spec.category.is_empty(), "empty category for {}", spec.id);
        assert_hex(&spec.color);
        assert!(
            self.generators.contains(spec.texture),
            "unknown generator {} for {}",
            spec.texture,
            spec.id
        );
        assert!(
            spec.tile.0 >= 0.5 && spec.tile.1 >= 0.5 && spec.tile.0 <= 2400.0 && spec.tile.1 <= 2400.0,
            "invalid tile {:?} for {}",
            spec.tile,
            spec.id
        );
        assert!(
            (0.02..=1.0).contains(&spec.roughness),
            "invalid roughness {} for {}",
            spec.roughness,
            spec.id
        );
        assert!(
            (0.0..=1.0).contains(&spec.metalness),
            "invalid metalness {} for {}",
            spec.metalness,
            spec.id
        );
        assert!(
            (0.0..=1.0).contains(&spec.bump),
            "invalid bump {} for {}",
            spec.bump,
            spec.id
        );
        if let Some(op) = spec.opacity {
            assert!((0.05..=1.0).contains(&op), "invalid opacity {op} for {}", spec.id);
        }
        assert!(
            self.ids.insert(spec.id.clone()),
            "duplicate material id: {}",
            spec.id
        );
        assert!(
            self.names_in_cat
                .insert((spec.category.clone(), spec.name.clone())),
            "duplicate material name '{}' in category '{}'",
            spec.name,
            spec.category
        );

        // Build canonical parameter signature (excluding seed) so we catch any
        // accidental duplicate visual definitions.
        let mut sig = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            spec.texture,
            spec.color,
            format_num(spec.tile.0),
            format_num(spec.tile.1),
            format_num(spec.roughness),
            format_num(spec.metalness),
            format_num(spec.bump),
            spec.opacity.map_or_else(|| "1".to_string(), format_num),
            spec.angle.map_or_else(|| "0".to_string(), format_num),
            spec.material_class.unwrap_or("")
        );
        for (k, v) in &spec.params {
            sig.push('|');
            sig.push_str(k);
            sig.push('=');
            match v {
                ParamVal::Num(n) => sig.push_str(&format_num(*n)),
                ParamVal::Str(s) => sig.push_str(s),
                ParamVal::Bool(b) => sig.push_str(if *b { "1" } else { "0" }),
                ParamVal::List(xs) => {
                    for x in xs {
                        sig.push_str(x);
                        sig.push(',');
                    }
                }
            }
        }
        assert!(
            self.signatures.insert(sig.clone()),
            "duplicate material parameters for {} ({sig})",
            spec.id
        );

        let mut obj = Owned::empty_object();
        {
            let mut e = obj.edit();
            set_str(&mut e, c"id", &spec.id);
            set_str(&mut e, c"name", &spec.name);
            set_str(&mut e, c"color", &spec.color);
            set_str(&mut e, c"category", &spec.category);
            set_num(&mut e, c"roughness", spec.roughness);
            set_num(&mut e, c"metalness", spec.metalness);
            set_str(&mut e, c"texture", spec.texture);
            set_pair(&mut e, c"tile", spec.tile.0, spec.tile.1);
            set_str(&mut e, c"tint", "#ffffff");
            set_num(&mut e, c"bump", spec.bump);
            if let Some(op) = spec.opacity {
                set_num(&mut e, c"opacity", op);
            }
            if let Some(ang) = spec.angle {
                set_num(&mut e, c"angle", ang);
            }
            if let Some(mc) = spec.material_class {
                set_str(&mut e, c"materialClass", mc);
            }

            let mut tp = Owned::empty_object();
            {
                let mut pe = tp.edit();
                set_str(&mut pe, c"color", &spec.color);
                for (k, v) in &spec.params {
                    let kc = cstr(k);
                    match v {
                        ParamVal::Num(n) => set_num(&mut pe, &kc, *n),
                        ParamVal::Str(s) => set_str(&mut pe, &kc, s),
                        ParamVal::Bool(b) => pe.set_flag(&kc, *b),
                        ParamVal::List(xs) => {
                            let refs: Vec<&str> = xs.iter().map(String::as_str).collect();
                            set_palette(&mut pe, &kc, &refs);
                        }
                    }
                }
                set_num(&mut pe, c"seed", f64::from(seed_for(&spec.id)));
            }
            e.replace(c"textureParams", tp);
        }

        let key = cstr(&spec.id);
        self.materials.replace(&key, obj);
        self.used_generators.insert(spec.texture.to_string());
        self.added += 1;
    }
}

// ---------------------------------------------------------------------------
// 1. Flooring / Wood (~255 materials)
// ---------------------------------------------------------------------------

struct WoodTone {
    slug: &'static str,
    label: &'static str,
    color: &'static str,
    grain: &'static str,
    joint: &'static str,
    rings_mul: f64,
    figure: f64,
    cathedral: f64,
}

const FLOOR_WOODS: &[WoodTone] = &[
    WoodTone { slug: "white-oak-nat", label: "Natural White Oak", color: "#c8a97e", grain: "#96744c", joint: "#5b442b", rings_mul: 1.0, figure: 1.2, cathedral: 0.35 },
    WoodTone { slug: "white-oak-raw", label: "Raw Matte White Oak", color: "#d5be9b", grain: "#a88f6b", joint: "#6e5c44", rings_mul: 1.0, figure: 1.1, cathedral: 0.25 },
    WoodTone { slug: "white-oak-smoked", label: "Smoked European Oak", color: "#766350", grain: "#4a3c2f", joint: "#2b221a", rings_mul: 1.1, figure: 1.3, cathedral: 0.3 },
    WoodTone { slug: "white-oak-fumed", label: "Fumed Charcoal Oak", color: "#58514a", grain: "#34302c", joint: "#1f1c19", rings_mul: 1.0, figure: 1.25, cathedral: 0.3 },
    WoodTone { slug: "white-oak-whitewash", label: "Whitewashed Oak", color: "#dcd3c4", grain: "#b7ab98", joint: "#8d8272", rings_mul: 0.95, figure: 1.1, cathedral: 0.25 },
    WoodTone { slug: "white-oak-driftwood", label: "Driftwood Gray Oak", color: "#a59b8f", grain: "#766d62", joint: "#4b453e", rings_mul: 1.0, figure: 1.35, cathedral: 0.3 },
    WoodTone { slug: "red-oak-select", label: "Select Red Oak", color: "#bf8f62", grain: "#865a36", joint: "#4e331d", rings_mul: 1.15, figure: 1.3, cathedral: 0.45 },
    WoodTone { slug: "red-oak-honey", label: "Honey Red Oak", color: "#c99652", grain: "#8f612b", joint: "#533716", rings_mul: 1.1, figure: 1.3, cathedral: 0.4 },
    WoodTone { slug: "red-oak-chestnut", label: "Chestnut Stained Oak", color: "#7d4f32", grain: "#4f2e1a", joint: "#2e1a0e", rings_mul: 1.1, figure: 1.3, cathedral: 0.4 },
    WoodTone { slug: "walnut-amer", label: "American Black Walnut", color: "#684b38", grain: "#3f2a1d", joint: "#241710", rings_mul: 0.9, figure: 1.5, cathedral: 0.45 },
    WoodTone { slug: "walnut-espresso", label: "Espresso Walnut", color: "#433126", grain: "#261a14", joint: "#160f0b", rings_mul: 0.9, figure: 1.4, cathedral: 0.35 },
    WoodTone { slug: "maple-hard", label: "Hard Sugar Maple", color: "#dec49c", grain: "#b89668", joint: "#7c6342", rings_mul: 0.85, figure: 0.95, cathedral: 0.15 },
    WoodTone { slug: "maple-warm", label: "Amber Rock Maple", color: "#cfa36c", grain: "#9c703e", joint: "#634525", rings_mul: 0.85, figure: 1.0, cathedral: 0.2 },
    WoodTone { slug: "hickory-rustic", label: "Character Hickory", color: "#b78b5e", grain: "#6e4a2b", joint: "#3d2817", rings_mul: 1.1, figure: 1.85, cathedral: 0.6 },
    WoodTone { slug: "hickory-pecan", label: "Natural Pecan Hickory", color: "#a67950", grain: "#664326", joint: "#3c2615", rings_mul: 1.05, figure: 1.75, cathedral: 0.55 },
    WoodTone { slug: "cherry-amer", label: "American Cherry", color: "#9c563a", grain: "#69321e", joint: "#3c1c10", rings_mul: 0.95, figure: 1.25, cathedral: 0.35 },
    WoodTone { slug: "jatoba", label: "Brazilian Cherry", color: "#873e29", grain: "#542214", joint: "#32130b", rings_mul: 0.9, figure: 1.15, cathedral: 0.2 },
    WoodTone { slug: "ash-nordic", label: "Nordic White Ash", color: "#d6cab6", grain: "#ab9b82", joint: "#736756", rings_mul: 1.2, figure: 1.4, cathedral: 0.4 },
    WoodTone { slug: "birch-yellow", label: "Yellow Birch", color: "#cba878", grain: "#9b7749", joint: "#634b2c", rings_mul: 0.9, figure: 1.1, cathedral: 0.2 },
    WoodTone { slug: "heart-pine", label: "Antique Heart Pine", color: "#bc854a", grain: "#7e4f23", joint: "#4b2e13", rings_mul: 1.25, figure: 1.45, cathedral: 0.5 },
    WoodTone { slug: "douglas-fir", label: "Vertical Grain Fir", color: "#c28c5c", grain: "#8f5c34", joint: "#56371e", rings_mul: 1.35, figure: 0.75, cathedral: 0.05 },
    WoodTone { slug: "teak-burmese", label: "Golden Teak", color: "#9c6d3e", grain: "#634121", joint: "#3b2613", rings_mul: 1.0, figure: 1.15, cathedral: 0.2 },
    WoodTone { slug: "acacia-hand", label: "Smoked Acacia", color: "#8d6847", grain: "#543a24", joint: "#312114", rings_mul: 1.05, figure: 1.9, cathedral: 0.55 },
    WoodTone { slug: "bamboo-caramel", label: "Carbonized Bamboo", color: "#b68854", grain: "#895e33", joint: "#53381d", rings_mul: 1.4, figure: 0.55, cathedral: 0.0 },
];

fn add_wood_flooring(reg: &mut MaterialRegistry<'_>) {
    // 1a. Narrow Strip Flooring (2.25" & 3.25", satin & semi-gloss)
    for (idx, w) in FLOOR_WOODS.iter().enumerate() {
        let (width_in, rows, tile_sz, boards, width_tag, width_slug) = if idx % 2 == 0 {
            (2.25, 32.0, 72.0, 1.8, "2 1/4\" Strip", "225")
        } else {
            (3.25, 24.0, 78.0, 1.5, "3 1/4\" Strip", "325")
        };
        let _ = width_in;
        for &(fin_slug, fin_label, rough, bump, bevel) in &[
            ("satin", "Satin", 0.44, 0.22, 1.2),
            ("matte", "Matte Oil", 0.68, 0.28, 1.6),
        ] {
            reg.add(
                MatSpec::new(
                    format!("flr-strip-{}-{width_slug}-{fin_slug}", w.slug),
                    format!("{} {width_tag} ({fin_label})", w.label),
                    "Flooring/Wood/Strip",
                    w.color,
                    "wood-planks",
                    (tile_sz, tile_sz),
                    rough,
                    0.0,
                    bump,
                )
                .p_str("color2", w.grain)
                .p_str("joint", w.joint)
                .p_num("rows", rows)
                .p_num("rings", (rows * 3.5 * w.rings_mul).round())
                .p_num("boards", boards)
                .p_num("variation", 0.13)
                .p_num("jointWidth", 1.3)
                .p_num("bevel", bevel)
                .p_num("figure", w.figure)
                .p_num("cathedral", w.cathedral),
            );
        }
    }

    // 1b. Wide Plank Flooring (5", 7", 9" engineered and solid wide plank)
    for w in FLOOR_WOODS {
        for &(fmt_slug, fmt_label, rows, tile_sz, boards, rough, bump, bevel, var) in &[
            ("5in-satin", "5\" Plank Satin", 16.0, 80.0, 1.4, 0.46, 0.26, 1.8, 0.14),
            ("7in-matte", "7\" Wide Plank Wire-Brushed", 12.0, 84.0, 1.2, 0.72, 0.36, 2.4, 0.16),
            ("9in-oil", "9\" Grand Plank Matte Oil", 10.0, 90.0, 1.1, 0.76, 0.34, 2.6, 0.17),
        ] {
            reg.add(
                MatSpec::new(
                    format!("flr-wide-{}-{fmt_slug}", w.slug),
                    format!("{} {fmt_label}", w.label),
                    "Flooring/Wood/Wide Plank",
                    w.color,
                    "wood-planks",
                    (tile_sz, tile_sz),
                    rough,
                    0.0,
                    bump,
                )
                .p_str("color2", w.grain)
                .p_str("joint", w.joint)
                .p_num("rows", rows)
                .p_num("rings", (rows * 4.2 * w.rings_mul).round())
                .p_num("boards", boards)
                .p_num("variation", var)
                .p_num("jointWidth", 1.6)
                .p_num("bevel", bevel)
                .p_num("figure", w.figure)
                .p_num("cathedral", w.cathedral),
            );
        }
    }

    // 1c. Herringbone Parquet (classic & grand scale)
    for w in FLOOR_WOODS.iter().take(18) {
        for &(fmt_slug, fmt_label, rows, ratio, tile_sz, rough, bump) in &[
            ("classic", "4x16 Herringbone", 8.0, 4.0, 45.25, 0.48, 0.28),
            ("grand", "5x25 Grand Herringbone", 6.0, 5.0, 56.57, 0.66, 0.32),
        ] {
            reg.add(
                MatSpec::new(
                    format!("flr-hb-{}-{fmt_slug}", w.slug),
                    format!("{} {fmt_label}", w.label),
                    "Flooring/Wood/Herringbone",
                    w.color,
                    "herringbone",
                    (tile_sz, tile_sz),
                    rough,
                    0.0,
                    bump,
                )
                .p_str("color2", w.grain)
                .p_str("joint", w.joint)
                .p_num("rows", rows)
                .p_num("ratio", ratio)
                .p_num("rings", (56.0 * w.rings_mul).round())
                .p_bool("chevron", false)
                .p_num("variation", 0.14)
                .p_num("jointWidth", 1.5),
            );
        }
    }

    // 1d. French Chevron Parquet
    for w in FLOOR_WOODS.iter().take(18) {
        for &(fmt_slug, fmt_label, rows, cols, tile_sz, rough) in &[
            ("narrow", "Narrow French Chevron", 10.0, 2.0, 40.0, 0.45),
            ("wide", "Wide Parisian Chevron", 6.0, 2.0, 52.0, 0.68),
        ] {
            reg.add(
                MatSpec::new(
                    format!("flr-chev-{}-{fmt_slug}", w.slug),
                    format!("{} {fmt_label}", w.label),
                    "Flooring/Wood/Chevron",
                    w.color,
                    "herringbone",
                    (tile_sz, tile_sz),
                    rough,
                    0.0,
                    0.30,
                )
                .p_str("color2", w.grain)
                .p_str("joint", w.joint)
                .p_num("rows", rows)
                .p_num("cols", cols)
                .p_num("rings", (52.0 * w.rings_mul).round())
                .p_bool("chevron", true)
                .p_num("variation", 0.15)
                .p_num("jointWidth", 1.6),
            );
        }
    }

    // 1e. Reclaimed, Hand-Scraped & Distressed Flooring
    let reclaimed: &[(&str, &str, &str, &str, &str, f64, f64)] = &[
        ("barn-oak", "Reclaimed Barnwood Oak", "#8b7256", "#57432e", "#2b2016", 12.0, 84.0),
        ("barn-gray", "Weathered Silo Oak", "#8c8479", "#5b554c", "#322e29", 12.0, 84.0),
        ("tobacco-oak", "Tobacco Barn Oak", "#6b4b34", "#3d281a", "#21150d", 10.0, 80.0),
        ("mill-pine", "Salvaged Mill Heart Pine", "#a87644", "#6b4623", "#3b2512", 12.0, 84.0),
        ("distressed-hickory", "Hand-Scraped Hickory", "#9c734b", "#5c3e23", "#342212", 14.0, 84.0),
        ("aged-chestnut", "Reclaimed Wormy Chestnut", "#8e6c4b", "#59412b", "#312316", 10.0, 80.0),
        ("salvaged-fir", "Salvaged Warehouse Fir", "#ab7b51", "#704a2b", "#3e2715", 14.0, 84.0),
        ("aged-elm", "Reclaimed Elm Plank", "#9e8568", "#6b553f", "#3a2e22", 12.0, 84.0),
        ("charred-floor", "Brushed Charred Oak", "#383431", "#1e1b19", "#12100f", 12.0, 84.0),
        ("coastal-pine", "Salt-Bleached Coastal Pine", "#c5baaa", "#948979", "#60584d", 12.0, 84.0),
        ("french-farmhouse", "Antique French Farmhouse Oak", "#a68a68", "#70593e", "#3d3020", 10.0, 90.0),
        ("distressed-walnut", "Hand-Scraped Heritage Walnut", "#5d4332", "#342318", "#1e130c", 12.0, 84.0),
    ];
    for &(slug, label, color, grain, joint, rows, tile_sz) in reclaimed {
        for &(fin_slug, fin_label, rough, bump, var) in &[
            ("raw", "Raw Distressed", 0.84, 0.45, 0.24),
            ("waxed", "Hand-Waxed Satin", 0.56, 0.36, 0.20),
        ] {
            reg.add(
                MatSpec::new(
                    format!("flr-recl-{slug}-{fin_slug}"),
                    format!("{label} ({fin_label})"),
                    "Flooring/Wood/Reclaimed & Rustic",
                    color,
                    "wood-planks",
                    (tile_sz, tile_sz),
                    rough,
                    0.0,
                    bump,
                )
                .p_str("color2", grain)
                .p_str("joint", joint)
                .p_num("rows", rows)
                .p_num("rings", rows * 4.5)
                .p_num("boards", 2.2)
                .p_num("variation", var)
                .p_num("jointWidth", 2.4)
                .p_num("bevel", 3.2)
                .p_num("figure", 1.85)
                .p_num("cathedral", 0.55),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Flooring / Tile (~295 materials)
// ---------------------------------------------------------------------------

fn add_tile_flooring(reg: &mut MaterialRegistry<'_>) {
    // 2a. Porcelain & Ceramic Floor Tile (12x12, 12x24 straight, 12x24 1/3 offset, 24x24)
    let porc_tones: &[(&str, &str, &str, &str, &str)] = &[
        ("ivory-lime", "Ivory Limestone Porcelain", "#ebe5d8", "#cfc8b9", "stone"),
        ("warm-sand", "Warm Sand Porcelain", "#d8cbb6", "#bab09d", "stone"),
        ("greige-cement", "Greige Cement Porcelain", "#c5beb2", "#a59e92", "concrete"),
        ("dove-matte", "Dove Gray Architectural Tile", "#bfc2c3", "#9ea2a4", "concrete"),
        ("pewter-stone", "Pewter Basalt Porcelain", "#7d8082", "#5c5f61", "stone"),
        ("charcoal-cement", "Charcoal Cement Porcelain", "#4c4e50", "#343638", "concrete"),
        ("pure-white", "Bright White Porcelain", "#f3f2ee", "#d8d6cf", "plain"),
        ("warm-taupe", "Warm Taupe Stone Tile", "#a89d8f", "#8a7f72", "stone"),
        ("slate-blue", "Nordic Slate-Blue Porcelain", "#6d7a84", "#515c64", "stone"),
        ("sage-clay", "Sage Ceramic Floor Tile", "#9ba897", "#7e8a7b", "plain"),
        ("obsidian", "Obsidian Matte Porcelain", "#333537", "#232527", "concrete"),
        ("bone-linen", "Bone Textile-Look Porcelain", "#e2dcd1", "#c5bfb4", "plain"),
    ];
    for &(slug, label, color, joint, surf) in porc_tones {
        for &(fmt_slug, fmt_label, tile, cols, rows, off, jw, rough, glaze) in &[
            ("12x12-matte", "12x12 Matte", (24.0, 24.0), 2.0, 2.0, 0.0, 3.0, 0.72, false),
            ("12x24-stack", "12x24 Stacked", (48.0, 48.0), 2.0, 4.0, 0.0, 2.5, 0.65, false),
            ("12x24-offset", "12x24 Running 1/3", (48.0, 48.0), 2.0, 4.0, 0.33, 2.5, 0.62, false),
            ("24x24-rect", "24x24 Large Rectified", (48.0, 48.0), 2.0, 2.0, 0.0, 1.8, 0.52, false),
            ("12x24-pol", "12x24 Polished", (48.0, 48.0), 2.0, 4.0, 0.5, 2.2, 0.16, true),
        ] {
            reg.add(
                MatSpec::new(
                    format!("tile-flr-{slug}-{fmt_slug}"),
                    format!("{label} {fmt_label}"),
                    "Flooring/Tile/Porcelain & Ceramic",
                    color,
                    "tile-grid",
                    tile,
                    rough,
                    0.0,
                    if glaze { 0.18 } else { 0.32 },
                )
                .p_str("joint", joint)
                .p_str("surface", surf)
                .p_num("cols", cols)
                .p_num("rows", rows)
                .p_num("offset", off)
                .p_num("jointWidth", jw)
                .p_num("variation", 0.05)
                .p_bool("glaze", glaze),
            );
        }
    }

    // 2b. Natural Stone Floor Tiles (Marble, Travertine, Slate, Limestone)
    let marble_tiles: &[(&str, &str, &str, &str, &str, f64, f64)] = &[
        ("carrara", "Carrara Marble", "#efeee9", "#9b9d9e", "#d4d2cb", 2.0, 7.0),
        ("calacatta-gold", "Calacatta Gold Marble", "#f4f1ea", "#b0966c", "#dcd7cc", 2.0, 6.5),
        ("statuario", "Statuario Marble", "#f6f5f1", "#7e8083", "#dad8d2", 2.0, 8.5),
        ("nero-marquina", "Nero Marquina Marble", "#28282a", "#dedcd6", "#1d1d1f", 2.0, 10.0),
        ("crema-marfil", "Crema Marfil Marble", "#e7dbc5", "#b7a283", "#cfc2aa", 3.0, 5.5),
        ("emperador-dark", "Dark Emperador Marble", "#5c483c", "#c8b39b", "#3d2f27", 3.0, 7.5),
        ("verde-alpi", "Verde Alpi Marble", "#2f4a3c", "#a8bca9", "#22362c", 3.0, 8.0),
        ("pietra-grey", "Pietra Grey Marble", "#62605d", "#dcd9d2", "#474644", 2.0, 10.0),
    ];
    for &(slug, label, color, vein, joint, veins, sharp) in marble_tiles {
        for &(fmt_slug, fmt_label, tile, cols, rows, off, rough, glaze) in &[
            ("12x12-pol", "12x12 Polished", (24.0, 24.0), 2.0, 2.0, 0.0, 0.12, true),
            ("12x24-honed", "12x24 Honed", (48.0, 48.0), 2.0, 4.0, 0.5, 0.46, false),
            ("24x24-pol", "24x24 Large Polished", (48.0, 48.0), 2.0, 2.0, 0.0, 0.10, true),
        ] {
            reg.add(
                MatSpec::new(
                    format!("tile-stn-mrb-{slug}-{fmt_slug}"),
                    format!("{label} Tile {fmt_label}"),
                    "Flooring/Tile/Natural Stone",
                    color,
                    "tile-grid",
                    tile,
                    rough,
                    0.0,
                    0.16,
                )
                .p_str("joint", joint)
                .p_str("surface", "marble")
                .p_str("vein", vein)
                .p_num("veins", veins)
                .p_num("sharp", sharp)
                .p_num("warp", 2.3)
                .p_num("cols", cols)
                .p_num("rows", rows)
                .p_num("offset", off)
                .p_num("jointWidth", 2.0)
                .p_num("variation", 0.04)
                .p_bool("glaze", glaze),
            );
        }
    }

    let trav_tiles: &[(&str, &str, &str, &str)] = &[
        ("ivory", "Ivory Travertine", "#e6dcc8", "#c8bea9"),
        ("classic-beige", "Classic Tuscan Travertine", "#d5c4a6", "#b6a68c"),
        ("noce", "Walnut Noce Travertine", "#9d8267", "#7d6751"),
        ("silver", "Silver Vein Travertine", "#b6b1a8", "#949087"),
        ("gold", "Golden Honey Travertine", "#d3b585", "#b2986e"),
        ("roman-scabos", "Autumn Scabos Travertine", "#be9b76", "#9a7d5e"),
    ];
    for &(slug, label, color, joint) in trav_tiles {
        for &(fmt_slug, fmt_label, tile, cols, rows, rough, bump) in &[
            ("18x18-honed", "18x18 Honed & Filled", (36.0, 36.0), 2.0, 2.0, 0.56, 0.28),
            ("12x24-tumbled", "12x24 Tumbled Unfilled", (48.0, 48.0), 2.0, 4.0, 0.78, 0.52),
        ] {
            reg.add(
                MatSpec::new(
                    format!("tile-stn-trav-{slug}-{fmt_slug}"),
                    format!("{label} {fmt_label}"),
                    "Flooring/Tile/Natural Stone",
                    color,
                    "tile-grid",
                    tile,
                    rough,
                    0.0,
                    bump,
                )
                .p_str("joint", joint)
                .p_str("surface", "travertine")
                .p_num("cols", cols)
                .p_num("rows", rows)
                .p_num("offset", 0.5)
                .p_num("jointWidth", 3.2)
                .p_num("variation", 0.08),
            );
        }
    }

    let slate_tiles: &[(&str, &str, &str, &str, &[&str])] = &[
        ("montauk-black", "Black Cleft Slate", "#3e4246", "#2a2d30", &["#383c40", "#454a4e", "#32363a", "#4e5255"]),
        ("vermont-green", "Vermont Green Slate", "#556158", "#3d4640", &["#525f56", "#606c62", "#47534b", "#5c655a"]),
        ("autumn-multi", "Multicolor Rustic Slate", "#6b6157", "#4d463f", &["#5d6468", "#7d604b", "#566159", "#8c7258", "#4e5154"]),
        ("california-gold", "California Gold Slate", "#807563", "#5c5448", &["#8b7a5e", "#6a6966", "#9a825c", "#595c5a"]),
        ("brazilian-gray", "Brazilian Blue-Gray Slate", "#5b636b", "#42484e", &["#576068", "#656e76", "#4d555c", "#6b7075"]),
        ("copper-slate", "Copper Rust Cleft Slate", "#785846", "#503c31", &["#7e5842", "#5c5856", "#8d684c", "#4b4d50"]),
    ];
    for &(slug, label, color, joint, pal) in slate_tiles {
        for &(fmt_slug, fmt_label, tile, cols, rows, off, rough) in &[
            ("12x12-cleft", "12x12 Natural Cleft", (24.0, 24.0), 2.0, 2.0, 0.0, 0.78),
            ("12x24-gauged", "12x24 Gauged Running", (48.0, 48.0), 2.0, 4.0, 0.5, 0.68),
        ] {
            reg.add(
                MatSpec::new(
                    format!("tile-stn-slt-{slug}-{fmt_slug}"),
                    format!("{label} {fmt_label}"),
                    "Flooring/Tile/Natural Stone",
                    color,
                    "tile-grid",
                    tile,
                    rough,
                    0.0,
                    0.55,
                )
                .p_str("joint", joint)
                .p_str("surface", "slate")
                .p_list("palette", pal)
                .p_num("cols", cols)
                .p_num("rows", rows)
                .p_num("offset", off)
                .p_num("jointWidth", 3.5)
                .p_num("variation", 0.10),
            );
        }
    }

    // 2c. Wood-Look Porcelain Plank Tile (6x36 & 8x48)
    let wood_tile_tones: &[(&str, &str, &str, &str, &str)] = &[
        ("white-oak", "White Oak Wood-Look Porcelain", "#c8ad89", "#947857", "#9a8a76"),
        ("weathered-drift", "Driftwood Gray Wood Porcelain", "#9f978c", "#70685e", "#77716a"),
        ("warm-walnut", "Warm Walnut Wood Porcelain", "#6d503d", "#453022", "#47372c"),
        ("bleached-ash", "Bleached Ash Wood Porcelain", "#d9d0c2", "#b0a594", "#b5aea2"),
        ("honey-hickory", "Honey Hickory Wood Porcelain", "#b88a5b", "#7c5633", "#856b52"),
        ("charcoal-oak", "Charcoal Smoked Wood Porcelain", "#4e4945", "#2f2c29", "#373432"),
        ("coastal-pine", "Coastal Whitewashed Wood Porcelain", "#cbc3b6", "#9a9183", "#a29b90"),
        ("espresso-teak", "Espresso Teak Wood Porcelain", "#4a372b", "#2c1f17", "#32261f"),
        ("chestnut-plank", "Chestnut Wood Porcelain", "#8c5c3e", "#5a3823", "#644838"),
        ("natural-birch", "Natural Birch Wood Porcelain", "#d2b890", "#a3875e", "#a99476"),
    ];
    for &(slug, label, color, vein, joint) in wood_tile_tones {
        for &(fmt_slug, fmt_label, tile, cols, rows, off) in &[
            ("6x36", "6x36 Plank", (72.0, 48.0), 2.0, 8.0, 0.33),
            ("8x48", "8x48 Large Plank", (96.0, 48.0), 2.0, 6.0, 0.33),
        ] {
            reg.add(
                MatSpec::new(
                    format!("tile-wood-{slug}-{fmt_slug}"),
                    format!("{label} {fmt_label}"),
                    "Flooring/Tile/Wood-Look Porcelain",
                    color,
                    "tile-grid",
                    tile,
                    0.64,
                    0.0,
                    0.34,
                )
                .p_str("joint", joint)
                .p_str("surface", "wood")
                .p_str("vein", vein)
                .p_num("rings", 46.0)
                .p_num("cols", cols)
                .p_num("rows", rows)
                .p_num("offset", off)
                .p_num("jointWidth", 1.8)
                .p_num("variation", 0.08),
            );
        }
    }

    // 2d. Terracotta & Quarry Tile
    let terra_tones: &[(&str, &str, &str, &str)] = &[
        ("saltillo-natural", "Mexican Saltillo Clay", "#c66f45", "#b8aa94"),
        ("saltillo-antique", "Antiqued Saltillo Clay", "#a85a3a", "#9c8f7b"),
        ("tuscan-cotto", "Tuscan Handmade Cotto", "#b96a48", "#c2b6a2"),
        ("spanish-red", "Spanish Terracotta", "#a64c34", "#b5a996"),
        ("french-rose", "Provencal Rose Cotto", "#c98b6d", "#ccc1b0"),
        ("quarry-red", "Commercial Quarry Red", "#8f3f30", "#6c6862"),
        ("quarry-buff", "Commercial Quarry Buff", "#c8ae88", "#9f9482"),
        ("quarry-charcoal", "Commercial Quarry Charcoal", "#474645", "#353433"),
        ("adobe-buff", "Southwest Buff Terracotta", "#cfa074", "#b8aa95"),
        ("smoked-clay", "Kiln-Smoked Terracotta", "#7e5544", "#8a7f72"),
    ];
    for &(slug, label, color, joint) in terra_tones {
        for &(fmt_slug, fmt_label, tile, cols, rows, off, rough, glaze) in &[
            ("12x12-matte", "12x12 Raw Matte", (24.0, 24.0), 2.0, 2.0, 0.0, 0.84, false),
            ("12x12-sealed", "12x12 Sealed Satin", (24.0, 24.0), 2.0, 2.0, 0.0, 0.34, true),
            ("6x6-quarry", "6x6 Offset", (24.0, 24.0), 4.0, 4.0, 0.5, 0.78, false),
        ] {
            reg.add(
                MatSpec::new(
                    format!("tile-terra-{slug}-{fmt_slug}"),
                    format!("{label} {fmt_label}"),
                    "Flooring/Tile/Terracotta & Quarry",
                    color,
                    "tile-grid",
                    tile,
                    rough,
                    0.0,
                    0.42,
                )
                .p_str("joint", joint)
                .p_str("surface", "terracotta")
                .p_num("cols", cols)
                .p_num("rows", rows)
                .p_num("offset", off)
                .p_num("jointWidth", 4.5)
                .p_num("variation", 0.12)
                .p_bool("glaze", glaze),
            );
        }
    }

    // 2e. Checkerboard Tile (Straight & 45-deg Diamond Harlequin)
    let checks: &[(&str, &str, &str, &str, &str, &str)] = &[
        ("carrara-nero", "Carrara & Nero Marble", "#efeee9", "#28282a", "#9f9e99", "marble"),
        ("calacatta-verde", "Calacatta & Verde Marble", "#f3f0e8", "#2d493b", "#a7a49b", "marble"),
        ("cream-emperador", "Crema & Emperador Marble", "#e8dcc6", "#5c483c", "#a39382", "marble"),
        ("limestone-slate", "Limestone & Slate Stone", "#ded6c5", "#474c50", "#9e988d", "stone"),
        ("bw-ceramic", "Classic Black & White Ceramic", "#f4f3ef", "#232325", "#b8b6b0", "glazed"),
        ("sage-ivory", "Sage & Ivory Ceramic", "#f1ece1", "#7a8d78", "#b9b4a8", "plain"),
        ("navy-white", "Navy & White Ceramic", "#f2f1ed", "#2b3b54", "#b5b4ae", "glazed"),
        ("terra-cream", "Terracotta & Cream Cotto", "#ebe2d0", "#b25f41", "#b5a994", "terracotta"),
        ("dove-charcoal", "Dove & Charcoal Concrete", "#d2d3d1", "#4b4e50", "#959796", "concrete"),
        ("blush-bone", "Blush & Bone Ceramic", "#efe9df", "#c79a8c", "#bfb5aa", "plain"),
        ("ochre-chalk", "Ochre & Chalk Stone", "#efeae0", "#b88d4c", "#b8ae9c", "stone"),
        ("forest-linen", "Forest & Linen Ceramic", "#ede7da", "#355143", "#a8a397", "glazed"),
    ];
    for &(slug, label, c1, c2, joint, surf) in checks {
        for &(fmt_slug, fmt_label, tile_sz, ang, rough) in &[
            ("12in", "12\" Straight Checkerboard", 24.0, None, if surf == "marble" || surf == "glazed" { 0.16 } else { 0.56 }),
            ("12in-diag", "12\" Diamond Checkerboard", 24.0, Some(45.0), if surf == "marble" || surf == "glazed" { 0.16 } else { 0.56 }),
            ("18in-diag", "18\" Grand Harlequin", 36.0, Some(45.0), if surf == "marble" { 0.22 } else { 0.52 }),
        ] {
            let mut m = MatSpec::new(
                format!("tile-chk-{slug}-{fmt_slug}"),
                format!("{label} {fmt_label}"),
                "Flooring/Tile/Checkerboard",
                c1,
                "checker",
                (tile_sz, tile_sz),
                rough,
                0.0,
                0.22,
            )
            .p_str("color2", c2)
            .p_str("joint", joint)
            .p_str("surface", surf)
            .p_num("cols", 2.0)
            .p_num("rows", 2.0)
            .p_num("jointWidth", 2.2)
            .p_num("variation", 0.04);
            if let Some(a) = ang {
                m = m.angle(a);
            }
            reg.add(m);
        }
    }

    // 2f. Hexagon Floor Tile (Large 8" & Medium 4" + Mixed Scatter)
    let floor_hexes: &[(&str, &str, &str, &str, &str, &str, f64)] = &[
        ("carrara", "Carrara Marble Hex", "#efeee9", "#8e9092", "#d0cec7", "marble", 0.0),
        ("matte-black", "Matte Black Porcelain Hex", "#2c2e30", "#45484b", "#404245", "plain", 0.0),
        ("white-scatter", "White & Charcoal Scatter Hex", "#f3f2ee", "#3c3e40", "#c9c7c0", "plain", 0.18),
        ("charcoal-cement", "Charcoal Concrete Hex", "#4d5052", "#676a6d", "#3a3c3e", "concrete", 0.12),
        ("dove-cement", "Dove Concrete Hex", "#c4c6c4", "#9c9fa0", "#9e9f9d", "concrete", 0.10),
        ("terracotta", "Terracotta Honeycomb Hex", "#b86442", "#9c4d32", "#c0b49f", "terracotta", 0.15),
        ("slate-cleft", "Natural Cleft Slate Hex", "#53585c", "#424649", "#3b3e41", "slate", 0.0),
        ("travertine", "Honed Travertine Hex", "#dcd0ba", "#c2b49b", "#beb39f", "travertine", 0.0),
        ("sage-matte", "Sage Matte Porcelain Hex", "#96a593", "#798876", "#b8c0b4", "plain", 0.08),
        ("navy-white", "Navy & White Accent Hex", "#2c3d57", "#ecebe6", "#a8aeb5", "plain", 0.22),
        ("sand-stone", "Sand Limestone Hex", "#d8ccb7", "#c4b69f", "#bbb09d", "stone", 0.0),
        ("blush-clay", "Blush Clay Matte Hex", "#d2a89a", "#bd8f80", "#c8bcb5", "terracotta", 0.10),
    ];
    for &(slug, label, c1, c2, joint, surf, mix_r) in floor_hexes {
        for &(sz_slug, sz_label, tile, pairs, rough) in &[
            ("4in", "4\" Hex", (16.0, 16.16), 4.0, if surf == "marble" { 0.22 } else { 0.65 }),
            ("8in", "8\" Large Hex", (24.0, 24.24), 2.0, if surf == "marble" { 0.26 } else { 0.62 }),
        ] {
            reg.add(
                MatSpec::new(
                    format!("tile-fhex-{slug}-{sz_slug}"),
                    format!("{label} {sz_label}"),
                    "Flooring/Tile/Hexagon",
                    c1,
                    "hex-tile",
                    tile,
                    rough,
                    0.0,
                    0.35,
                )
                .p_str("color2", c2)
                .p_str("joint", joint)
                .p_str("surface", surf)
                .p_num("pairs", pairs)
                .p_num("mix", mix_r)
                .p_num("jointWidth", 3.0)
                .p_num("variation", 0.05),
            );
        }
    }

    // 2g. Terrazzo Flooring (Fine Venetian, Medium Architectural, Bold Palladiana)
    let terrazzos: &[(&str, &str, &str, &[&str])] = &[
        ("venetian-white", "Venetian White Terrazzo", "#ece8df", &["#2f2f2f", "#8c8a85", "#c7b9a1", "#a5523f", "#6e7d73"]),
        ("warm-cream", "Mid-Century Cream Terrazzo", "#e5dac6", &["#a96e44", "#5c4938", "#c8a96e", "#f4efe5", "#6e6a61"]),
        ("minimal-gray", "Minimalist Dove Terrazzo", "#cfd1cf", &["#3c3e40", "#7d8082", "#eceee9", "#5c6063"]),
        ("charcoal-mono", "Charcoal Aggregate Terrazzo", "#3e4042", &["#e8e6e0", "#8e9092", "#222325", "#b8b4aa"]),
        ("sage-terra", "Sage & Terracotta Terrazzo", "#d8ddd3", &["#b86144", "#556b58", "#e8c48d", "#404542", "#f4f2ec"]),
        ("coastal-shell", "Coastal Blue & Shell Terrazzo", "#e6eaec", &["#4b6b82", "#8ca4b3", "#d4c8b4", "#2c3f52", "#f6f5f2"]),
        ("blush-brass", "Blush & Ochre Terrazzo", "#eadbd4", &["#b98a4a", "#a65947", "#524a48", "#f6f2ee", "#8e7b73"]),
        ("black-gold", "Nero & Gold Terrazzo", "#28282a", &["#c9a65a", "#e8e3d8", "#6d6a64", "#8e7240"]),
        ("sandstone-earth", "Desert Earth Terrazzo", "#d9c6ad", &["#9a5b3e", "#6b5542", "#c89b60", "#ebe3d5", "#4c433b"]),
        ("forest-emerald", "Emerald & Ivory Terrazzo", "#394d42", &["#ece8dc", "#97ad9a", "#c4a35d", "#24322a"]),
    ];
    for &(slug, label, color, pal) in terrazzos {
        for &(scale_slug, scale_label, cells, dens, big, rough, tile_sz) in &[
            ("fine", "Fine Chip Polished", 62.0, 0.48, 0.06, 0.14, 24.0),
            ("med", "Architectural Honed", 40.0, 0.52, 0.18, 0.44, 30.0),
            ("bold", "Palladiana Large Chip", 24.0, 0.56, 0.34, 0.24, 36.0),
        ] {
            reg.add(
                MatSpec::new(
                    format!("tile-terz-{slug}-{scale_slug}"),
                    format!("{label} ({scale_label})"),
                    "Flooring/Tile/Terrazzo",
                    color,
                    "terrazzo",
                    (tile_sz, tile_sz),
                    rough,
                    0.0,
                    0.05,
                )
                .p_list("palette", pal)
                .p_num("cells", cells)
                .p_num("density", dens)
                .p_num("big", big),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Wall Tile & Backsplash (~220 materials)
// ---------------------------------------------------------------------------

fn add_wall_tile(reg: &mut MaterialRegistry<'_>) {
    // 3a. Subway Tile across real formats, bonds, glazes, and grout colors
    let subway_colors: &[(&str, &str, &str, &str, &str)] = &[
        ("pure-white", "Pure White", "#f5f4f0", "#dedcd5", "#6a6c6e"),
        ("alabaster", "Warm Alabaster", "#eee8dc", "#d3cbbd", "#7b746a"),
        ("dove-gray", "Dove Gray", "#c7cacb", "#e3e4e2", "#595c5e"),
        ("sage", "Eucalyptus Sage", "#93a593", "#dce0d9", "#4f5a50"),
        ("emerald", "Deep Emerald", "#255849", "#d6dbd7", "#1b362e"),
        ("navy", "Midnight Navy", "#283954", "#d8dce0", "#1b2434"),
        ("cobalt", "Cobalt Blue", "#2f5785", "#dfe3e8", "#20334a"),
        ("slate-blue", "Coastal Slate Blue", "#6d8394", "#dce1e4", "#45525c"),
        ("terracotta", "Glazed Terracotta", "#b86446", "#dfd4c6", "#5e3d30"),
        ("blush", "Soft Blush", "#dfc2b8", "#ebe4df", "#7e6b66"),
        ("charcoal", "Charcoal", "#44474a", "#d0d2d3", "#27292b"),
        ("matte-black", "Matte Black", "#262729", "#c8c9ca", "#18191a"),
        ("cream", "Antique Cream", "#ede3ce", "#d5cab4", "#786e5c"),
        ("teal", "Deep Teal", "#2f6b70", "#d8e0e0", "#1f4246"),
        ("olive", "Botanical Olive", "#687354", "#d8dad0", "#424936"),
        ("ochre", "Warm Ochre", "#c79a4c", "#e0d6c0", "#6b5530"),
    ];
    for &(slug, label, color, light_grout, dark_grout) in subway_colors {
        // 3x6 Running Bond Glossy (light grout)
        reg.add(
            MatSpec::new(
                format!("wtile-sub-{slug}-3x6-run"),
                format!("{label} 3x6 Subway Glossy"),
                "Wall Tile/Subway",
                color,
                "subway",
                (24.0, 24.0),
                0.14,
                0.0,
                0.35,
            )
            .p_str("joint", light_grout)
            .p_num("cols", 4.0)
            .p_num("rows", 8.0)
            .p_num("offset", 0.5)
            .p_num("jointWidth", 3.0)
            .p_num("bevel", 4.5)
            .p_num("variation", 0.03)
            .p_str("surface", "glazed")
            .p_bool("glaze", true),
        );
        // 3x6 Running Bond with Contrasting Dark Grout & Bevel
        reg.add(
            MatSpec::new(
                format!("wtile-sub-{slug}-3x6-dark"),
                format!("{label} 3x6 Subway Dark Grout"),
                "Wall Tile/Subway",
                color,
                "subway",
                (24.0, 24.0),
                0.18,
                0.0,
                0.42,
            )
            .p_str("joint", dark_grout)
            .p_num("cols", 4.0)
            .p_num("rows", 8.0)
            .p_num("offset", 0.5)
            .p_num("jointWidth", 3.6)
            .p_num("bevel", 6.0)
            .p_num("variation", 0.04)
            .p_str("surface", "glazed")
            .p_bool("glaze", true),
        );
        // 2x8 Elongated Handmade Glossy
        reg.add(
            MatSpec::new(
                format!("wtile-sub-{slug}-2x8-hand"),
                format!("{label} 2x8 Elongated Subway"),
                "Wall Tile/Subway",
                color,
                "subway",
                (32.0, 16.0),
                0.20,
                0.0,
                0.44,
            )
            .p_str("joint", light_grout)
            .p_num("cols", 4.0)
            .p_num("rows", 8.0)
            .p_num("offset", 0.5)
            .p_num("jointWidth", 2.6)
            .p_num("bevel", 4.0)
            .p_num("variation", 0.11)
            .p_str("surface", "zellige")
            .p_bool("glaze", true),
        );
        // 4x12 Modern Stacked Matte
        reg.add(
            MatSpec::new(
                format!("wtile-sub-{slug}-4x12-stack"),
                format!("{label} 4x12 Stacked Matte"),
                "Wall Tile/Subway",
                color,
                "subway",
                (48.0, 32.0),
                0.56,
                0.0,
                0.26,
            )
            .p_str("joint", light_grout)
            .p_num("cols", 4.0)
            .p_num("rows", 8.0)
            .p_num("offset", 0.0)
            .p_num("jointWidth", 2.2)
            .p_num("bevel", 2.0)
            .p_num("variation", 0.03)
            .p_str("surface", "plain")
            .p_bool("glaze", false),
        );
        // 2x6 Vertical Stack Modern
        reg.add(
            MatSpec::new(
                format!("wtile-sub-{slug}-2x6-vert"),
                format!("{label} 2x6 Vertical Stack"),
                "Wall Tile/Subway",
                color,
                "subway",
                (12.0, 24.0),
                0.22,
                0.0,
                0.32,
            )
            .p_str("joint", light_grout)
            .p_num("cols", 6.0)
            .p_num("rows", 4.0)
            .p_num("offset", 0.0)
            .p_num("jointWidth", 2.6)
            .p_num("bevel", 3.0)
            .p_num("variation", 0.05)
            .p_str("surface", "glazed")
            .p_bool("glaze", true),
        );
    }

    // Marble & Stone Subway Backsplash
    for &(slug, label, color, vein, joint) in &[
        ("carrara-3x6", "Carrara Marble 3x6 Subway", "#efeee9", "#9a9c9e", "#d6d4cd"),
        ("calacatta-4x12", "Calacatta Gold 4x12 Subway", "#f4f1ea", "#b2976c", "#dcd7cc"),
        ("nero-3x6", "Nero Marquina 3x6 Subway", "#29292b", "#dedcd6", "#1d1d1f"),
        ("travertine-3x6", "Ivory Travertine 3x6 Subway", "#e3d8c3", "#b8aa90", "#cbc0ab"),
    ] {
        let is_trav = slug.starts_with("trav");
        let is_412 = slug.contains("4x12");
        reg.add(
            MatSpec::new(
                format!("wtile-sub-stn-{slug}"),
                label,
                "Wall Tile/Subway",
                color,
                "subway",
                if is_412 { (48.0, 32.0) } else { (24.0, 24.0) },
                if is_trav { 0.58 } else { 0.16 },
                0.0,
                0.28,
            )
            .p_str("joint", joint)
            .p_str("surface", if is_trav { "travertine" } else { "marble" })
            .p_str("vein", vein)
            .p_num("cols", 4.0)
            .p_num("rows", 8.0)
            .p_num("offset", 0.5)
            .p_num("jointWidth", 2.2)
            .p_num("variation", 0.06),
        );
    }

    // 3b. Handmade Zellige Wall Tile (4x4 Square & 2x6 Brick)
    let zelliges: &[(&str, &str, &str, &str)] = &[
        ("snow", "Snow White Zellige", "#f2efe8", "#dad5ca"),
        ("sea-salt", "Sea Salt Pearl Zellige", "#e5e6e0", "#c9cbc4"),
        ("moroccan-mint", "Moroccan Mint Zellige", "#9dbeb2", "#c8d5ce"),
        ("deep-teal", "Fez Deep Teal Zellige", "#266168", "#749295"),
        ("emerald", "Emerald Zellige", "#265c48", "#6d8c7f"),
        ("ocean-blue", "Mediterranean Blue Zellige", "#35658c", "#7e9bb0"),
        ("warm-sand", "Sahara Sand Zellige", "#d9c8ac", "#c2b39b"),
        ("blush-clay", "Rose Clay Zellige", "#cfa598", "#bf9f95"),
        ("terracotta", "Glazed Terracotta Zellige", "#b96647", "#aa7a66"),
        ("honey-ochre", "Saffron Honey Zellige", "#cca04f", "#bba476"),
        ("charcoal", "Graphite Charcoal Zellige", "#424548", "#5d6062"),
        ("olive-moss", "Olive Moss Zellige", "#6f7b58", "#8f967f"),
        ("cobalt", "Majorelle Cobalt Zellige", "#2b4f8c", "#7287ab"),
        ("plum", "Fig Aubergine Zellige", "#5c3b4c", "#836b77"),
    ];
    for &(slug, label, color, joint) in zelliges {
        for &(fmt_slug, fmt_label, tile, cols, rows, off) in &[
            ("4x4", "4x4 Square", (16.0, 16.0), 4.0, 4.0, 0.0),
            ("2x6", "2x6 Offset", (24.0, 16.0), 4.0, 8.0, 0.5),
        ] {
            reg.add(
                MatSpec::new(
                    format!("wtile-zel-{slug}-{fmt_slug}"),
                    format!("{label} {fmt_label}"),
                    "Wall Tile/Zellige & Handmade",
                    color,
                    "tile-grid",
                    tile,
                    0.16,
                    0.0,
                    0.48,
                )
                .p_str("joint", joint)
                .p_str("surface", "zellige")
                .p_num("cols", cols)
                .p_num("rows", rows)
                .p_num("offset", off)
                .p_num("jointWidth", 1.8)
                .p_num("bevel", 3.5)
                .p_num("variation", 0.15)
                .p_bool("glaze", true),
            );
        }
    }

    // 3c. Penny Round Wall & Shower Tile
    let pennies: &[(&str, &str, &str, &str, &str, f64, f64, f64)] = &[
        ("white-white", "Glossy White Penny Round", "#f5f4f0", "#e6e4de", "#d9d7d0", 0.0, 0.14, 0.0),
        ("white-charcoal", "White Penny Round (Dark Grout)", "#f5f4f0", "#e6e4de", "#4a4d50", 0.0, 0.16, 0.0),
        ("matte-black", "Matte Black Penny Round", "#26282a", "#3a3c3f", "#45484b", 0.0, 0.56, 0.0),
        ("cobalt", "Cobalt Glossy Penny Round", "#2d5584", "#406b9c", "#d5dbe0", 0.15, 0.14, 0.0),
        ("sage", "Sage Celadon Penny Round", "#90a491", "#788d79", "#d6ddd5", 0.12, 0.24, 0.0),
        ("seafoam", "Seafoam Glass Penny Round", "#9ec4be", "#7ea9a3", "#dce6e4", 0.15, 0.12, 0.0),
        ("dove-gray", "Dove Gray Satin Penny Round", "#c2c5c6", "#a8acab", "#e0e2e2", 0.10, 0.36, 0.0),
        ("navy-white", "Navy & White Scatter Penny", "#293b55", "#f0efe9", "#bfc4ca", 0.28, 0.18, 0.0),
        ("black-white", "Salt & Pepper Penny Round", "#f3f2ee", "#2c2e30", "#bab8b2", 0.22, 0.20, 0.0),
        ("emerald", "Emerald Jewel Penny Round", "#255a49", "#377360", "#cfd7d3", 0.14, 0.14, 0.0),
        ("blush", "Blush Ceramic Penny Round", "#dcbeb5", "#c8a499", "#e7dfd9", 0.10, 0.22, 0.0),
        ("cream-warm", "Warm Cream Penny Round", "#eee5d2", "#ddd0b8", "#cfc5b2", 0.08, 0.24, 0.0),
        ("copper-metal", "Antique Copper Penny Round", "#a86948", "#7d4b32", "#47372e", 0.25, 0.26, 0.65),
        ("champagne-metal", "Champagne Brass Penny Round", "#c7b07c", "#9e8859", "#695d46", 0.20, 0.24, 0.65),
        ("charcoal-matte", "Charcoal Matte Penny Round", "#45484b", "#5c6064", "#2c2e30", 0.10, 0.58, 0.0),
        ("teal-blend", "Ocean Teal Blend Penny Round", "#2e6d73", "#589499", "#ced8d8", 0.30, 0.16, 0.0),
    ];
    for &(slug, label, c1, c2, joint, mix_r, rough, metal) in pennies {
        for &(sz_slug, sz_label, pairs, tile_sz) in &[
            ("34in", "3/4\"", 8.0, 12.0),
            ("1in", "1\"", 6.0, 12.0),
        ] {
            reg.add(
                MatSpec::new(
                    format!("wtile-pen-{slug}-{sz_slug}"),
                    format!("{label} {sz_label}"),
                    "Wall Tile/Penny Round",
                    c1,
                    "penny-tile",
                    (tile_sz, tile_sz * 1.01),
                    rough,
                    metal,
                    0.42,
                )
                .p_str("color2", c2)
                .p_str("joint", joint)
                .p_num("pairs", pairs)
                .p_num("size", 0.84)
                .p_num("mix", mix_r)
                .p_num("variation", 0.05),
            );
        }
    }

    // 3d. Small Mosaic & Bath Hexagon Wall/Shower Tile (1", 2" hex & 2x2 grid)
    let mosaics: &[(&str, &str, &str, &str, &str, &str, f64)] = &[
        ("carrara", "Carrara Marble", "#efeee9", "#9a9c9e", "#d4d2cb", "marble", 0.0),
        ("calacatta", "Calacatta Gold Marble", "#f4f1ea", "#b4986d", "#ddd7cc", "marble", 0.0),
        ("white-gloss", "Glossy White Ceramic", "#f5f4f0", "#e6e5e0", "#d4d2cb", "glazed", 0.0),
        ("black-matte", "Matte Black Porcelain", "#282a2c", "#3e4144", "#44474a", "plain", 0.0),
        ("aqua-glass", "Aqua Glass Mosaic", "#85b9bf", "#649ca3", "#d7e3e4", "glazed", 0.25),
        ("seafoam-glass", "Seafoam Glass Mosaic", "#9ec4bc", "#7aa69d", "#dce6e3", "glazed", 0.22),
        ("cobalt-glass", "Cobalt Pool Glass Mosaic", "#2b598a", "#487ab0", "#d3dce4", "glazed", 0.28),
        ("slate-bath", "Natural Slate Shower", "#50565b", "#3d4246", "#3a3e42", "slate", 0.0),
        ("travertine-bath", "Tumbled Travertine", "#dfd3be", "#c4b59b", "#c2b6a0", "travertine", 0.0),
        ("pearl-glass", "Mother-of-Pearl Glass", "#eceae4", "#d6d9dc", "#dcdbd6", "glazed", 0.30),
        ("sage-ceramic", "Sage Satin Ceramic", "#93a492", "#7a8d79", "#d2d9d1", "plain", 0.14),
        ("charcoal-white", "Charcoal & White Mix", "#f2f1ed", "#3a3c3e", "#c2c0ba", "plain", 0.24),
    ];
    for &(slug, label, c1, c2, joint, surf, mix_r) in mosaics {
        // 1" Hexagon mosaic
        reg.add(
            MatSpec::new(
                format!("wtile-mos-hex1-{slug}"),
                format!("{label} 1\" Hex Mosaic"),
                "Wall Tile/Mosaic & Hex",
                c1,
                "hex-tile",
                (12.0, 12.12),
                if surf == "glazed" || surf == "marble" { 0.16 } else { 0.56 },
                0.0,
                0.38,
            )
            .p_str("color2", c2)
            .p_str("joint", joint)
            .p_str("surface", surf)
            .p_num("pairs", 8.0)
            .p_num("mix", mix_r)
            .p_num("jointWidth", 3.4)
            .p_num("variation", 0.05),
        );
        // 2" Hexagon mosaic
        reg.add(
            MatSpec::new(
                format!("wtile-mos-hex2-{slug}"),
                format!("{label} 2\" Hex Mosaic"),
                "Wall Tile/Mosaic & Hex",
                c1,
                "hex-tile",
                (16.0, 16.16),
                if surf == "glazed" || surf == "marble" { 0.18 } else { 0.58 },
                0.0,
                0.36,
            )
            .p_str("color2", c2)
            .p_str("joint", joint)
            .p_str("surface", surf)
            .p_num("pairs", 6.0)
            .p_num("mix", mix_r)
            .p_num("jointWidth", 3.0)
            .p_num("variation", 0.05),
        );
        // 2x2 Square Shower Floor/Wall Mosaic
        reg.add(
            MatSpec::new(
                format!("wtile-mos-sq2-{slug}"),
                format!("{label} 2x2 Mosaic"),
                "Wall Tile/Mosaic & Hex",
                c1,
                "tile-grid",
                (12.0, 12.0),
                if surf == "glazed" { 0.14 } else if surf == "marble" { 0.24 } else { 0.62 },
                0.0,
                0.40,
            )
            .p_str("color2", c2)
            .p_str("joint", joint)
            .p_str("surface", surf)
            .p_num("cols", 6.0)
            .p_num("rows", 6.0)
            .p_num("offset", 0.0)
            .p_num("mix", mix_r)
            .p_num("jointWidth", 3.5)
            .p_num("variation", 0.06)
            .p_bool("glaze", surf == "glazed"),
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Flooring / Carpet & Resilient (~140 materials)
// ---------------------------------------------------------------------------

fn add_carpet_and_resilient(reg: &mut MaterialRegistry<'_>) {
    let carpet_tones: &[(&str, &str, &str)] = &[
        ("soft-ivory", "Soft Ivory", "#e6dfd1"),
        ("warm-sand", "Warm Sand", "#d5c6ae"),
        ("oatmeal", "Natural Oatmeal", "#cbc0ac"),
        ("champagne", "Champagne", "#d8ccb9"),
        ("greige", "Warm Greige", "#beb5a7"),
        ("mushroom", "Mushroom Taupe", "#a79a8b"),
        ("silver-mist", "Silver Mist", "#c2c5c6"),
        ("dove-gray", "Dove Gray", "#a6a9ab"),
        ("pewter", "Pewter Gray", "#7e8285"),
        ("charcoal", "Charcoal", "#4c4f52"),
        ("slate-blue", "Slate Blue", "#6d7d8a"),
        ("coastal-navy", "Deep Navy", "#36455a"),
        ("sage", "Heathered Sage", "#8e9a89"),
        ("mocha", "Warm Mocha", "#7c6858"),
        ("camel", "Camel Wool", "#b8966e"),
        ("blush", "Soft Rose Quartz", "#c9b3ae"),
    ];

    for &(slug, label, color) in carpet_tones {
        // Plush Cut Pile
        reg.add(
            MatSpec::new(
                format!("crp-plush-{slug}"),
                format!("{label} Plush Carpet"),
                "Flooring/Carpet/Plush & Cut Pile",
                color,
                "carpet",
                (24.0, 24.0),
                0.96,
                0.0,
                0.38,
            )
            .p_num("variation", 0.05)
            .p_num("pile", 0.16),
        );
        // Textured Frieze Twist
        reg.add(
            MatSpec::new(
                format!("crp-frieze-{slug}"),
                format!("{label} Textured Frieze"),
                "Flooring/Carpet/Frieze & Textured",
                shift_hex(color, 0.96, 0, 0, 0),
                "carpet",
                (20.0, 20.0),
                0.98,
                0.0,
                0.52,
            )
            .p_num("variation", 0.11)
            .p_num("pile", 0.28),
        );
        // Berber Loop
        reg.add(
            MatSpec::new(
                format!("crp-berber-{slug}"),
                format!("{label} Berber Loop"),
                "Flooring/Carpet/Berber & Loop",
                color,
                "carpet",
                (18.0, 18.0),
                0.92,
                0.0,
                0.46,
            )
            .p_str("pattern", "berber")
            .p_num("variation", 0.07)
            .p_num("pile", 0.14),
        );
    }

    // Commercial Low-Pile Carpet Tiles
    for &(slug, label, color) in &[
        ("anthracite", "Anthracite Commercial Tile", "#3b3d40"),
        ("graphite", "Graphite Office Loop", "#54575b"),
        ("navy-comm", "Corporate Navy Loop", "#2e3c50"),
        ("stone-comm", "Warm Stone Office Loop", "#8d877e"),
        ("heather-blue", "Heathered Steel Loop", "#5c6c78"),
        ("espresso-comm", "Espresso Contract Loop", "#4b3f37"),
        ("moss-comm", "Moss Commercial Loop", "#5c6858"),
        ("oat-comm", "Oatmeal Contract Loop", "#b9b09f"),
    ] {
        reg.add(
            MatSpec::new(
                format!("crp-comm-{slug}"),
                label,
                "Flooring/Carpet/Berber & Loop",
                color,
                "carpet",
                (24.0, 24.0),
                0.90,
                0.0,
                0.30,
            )
            .p_str("pattern", "berber")
            .p_num("variation", 0.04)
            .p_num("pile", 0.09),
        );
    }

    // Resilient: Luxury Vinyl Plank (LVP)
    for &(slug, label, color, grain, joint) in &[
        ("coastal-oak", "Coastal Blonde Oak LVP", "#d2be9e", "#a48d6d", "#6e5d47"),
        ("natural-oak", "Natural European Oak LVP", "#c2a177", "#8e6d47", "#5a432a"),
        ("driftwood", "Driftwood Gray LVP", "#9c9388", "#6d655c", "#47413b"),
        ("warm-hickory", "Warm Hickory LVP", "#ae8257", "#6f4b2b", "#422b18"),
        ("smoked-walnut", "Smoked Walnut LVP", "#674e3d", "#3f2d21", "#261b13"),
        ("whitewash-pine", "Whitewashed Pine LVP", "#d5cdc0", "#aba191", "#7c7468"),
        ("honey-maple", "Honey Maple LVP", "#cca06b", "#996f3e", "#634625"),
        ("espresso-oak", "Espresso Oak LVP", "#47372c", "#2a1f18", "#1a130e"),
        ("greige-ash", "Greige Ash LVP", "#b3a89a", "#857a6d", "#575047"),
        ("rustic-chestnut", "Rustic Chestnut LVP", "#865c3e", "#553621", "#332013"),
        ("charcoal-ash", "Charcoal Ash LVP", "#53504d", "#33312f", "#1f1d1c"),
        ("amber-teak", "Amber Teak LVP", "#a67546", "#6e4927", "#412a16"),
    ] {
        reg.add(
            MatSpec::new(
                format!("res-lvp-{slug}"),
                format!("{label} 7\" Waterproof"),
                "Flooring/Resilient/Vinyl Plank & Sheet",
                color,
                "wood-planks",
                (84.0, 84.0),
                0.50,
                0.0,
                0.18,
            )
            .p_str("color2", grain)
            .p_str("joint", joint)
            .p_num("rows", 12.0)
            .p_num("rings", 48.0)
            .p_num("boards", 1.7)
            .p_num("variation", 0.08)
            .p_num("jointWidth", 1.0)
            .p_num("bevel", 1.0)
            .p_num("figure", 1.25)
            .p_num("cathedral", 0.25),
        );
    }

    // Resilient: Linoleum / Marmoleum, Rubber Gym, Commercial VCT, Epoxy Garage Flake
    let res_speckles: &[(&str, &str, &str, &[&str], f64, f64, f64, f64)] = &[
        ("lino-sage", "Natural Linoleum Sage", "#8d9d8b", &["#748573", "#a8b6a5", "#dce2d9"], 120.0, 0.35, 0.10, 0.45),
        ("lino-terra", "Natural Linoleum Terracotta", "#b46a4e", &["#995238", "#cb8569", "#dfd2c4"], 120.0, 0.35, 0.10, 0.45),
        ("lino-cream", "Natural Linoleum Warm Cream", "#e2dac9", &["#ccc2ad", "#f2ede3", "#b2a792"], 120.0, 0.32, 0.10, 0.42),
        ("lino-charcoal", "Natural Linoleum Charcoal", "#45484b", &["#2f3234", "#64686c", "#8c9094"], 120.0, 0.36, 0.10, 0.45),
        ("lino-navy", "Natural Linoleum Indigo", "#364a63", &["#26364a", "#516985", "#9fb0c2"], 120.0, 0.34, 0.10, 0.44),
        ("lino-ochre", "Natural Linoleum Ochre", "#c59d55", &["#a9823c", "#d9b674", "#e8dec8"], 120.0, 0.34, 0.10, 0.44),
        ("lino-dove", "Natural Linoleum Dove Gray", "#b8bcbd", &["#9da1a2", "#d0d3d4", "#e5e7e7"], 120.0, 0.34, 0.10, 0.44),
        ("lino-olive", "Natural Linoleum Olive", "#707b5a", &["#5a6447", "#8a9573", "#c4cab6"], 120.0, 0.34, 0.10, 0.44),
        ("gym-gray", "Rubber Gym Floor (Gray Fleck)", "#232426", &["#8c8f92", "#c8cacb", "#56595c"], 140.0, 0.28, 0.03, 0.82),
        ("gym-blue", "Rubber Gym Floor (Blue Fleck)", "#232426", &["#3d72a8", "#8cb0d4", "#5c6166"], 140.0, 0.28, 0.03, 0.82),
        ("gym-red", "Rubber Gym Floor (Red Fleck)", "#232426", &["#b8423a", "#d9827a", "#5e5c5c"], 140.0, 0.28, 0.03, 0.82),
        ("gym-white", "Rubber Gym Floor (White Fleck)", "#232426", &["#e6e6e4", "#9c9e9f", "#585a5c"], 140.0, 0.26, 0.03, 0.82),
        ("gym-green", "Rubber Gym Floor (Green Fleck)", "#232426", &["#4e8c57", "#8dbd93", "#565c58"], 140.0, 0.28, 0.03, 0.82),
        ("vct-cream", "Commercial VCT Cream Speckle", "#e5dfd0", &["#bfb6a2", "#9e9684", "#f5f2ea"], 160.0, 0.30, 0.06, 0.26),
        ("vct-gray", "Commercial VCT Light Gray", "#c6c8c9", &["#9a9d9f", "#737678", "#e2e4e5"], 160.0, 0.30, 0.06, 0.26),
        ("vct-blue", "Commercial VCT Slate Blue", "#7a8e9e", &["#5b6e7d", "#a4b5c2", "#d8e0e6"], 160.0, 0.30, 0.06, 0.26),
    ];
    for &(slug, label, color, pal, cells, dens, cloud, rough) in res_speckles {
        reg.add(
            MatSpec::new(
                format!("res-{slug}"),
                label,
                "Flooring/Resilient/Vinyl Plank & Sheet",
                color,
                "speckle",
                (24.0, 24.0),
                rough,
                0.0,
                if slug.starts_with("gym-") { 0.16 } else { 0.04 },
            )
            .p_list("palette", pal)
            .p_num("cells", cells)
            .p_num("density", dens)
            .p_num("cloud", cloud),
        );
    }

    // Epoxy Garage Flake Floors (terrazzo generator with epoxy gloss)
    for &(slug, label, color, pal) in &[
        ("gray-flake", "Epoxy Garage Floor Gray Flake", "#8f9396", &["#282a2c", "#e6e7e8", "#5f6366", "#b8bcbf"]),
        ("tan-flake", "Epoxy Garage Floor Saddle Tan", "#a89882", &["#473b2f", "#ebe5da", "#7c6b57", "#cabca8"]),
        ("blue-flake", "Epoxy Garage Floor Cobalt Flake", "#6b7d8e", &["#24364a", "#e4e8ec", "#4b6a88", "#9cb0c2"]),
        ("charcoal-flake", "Epoxy Garage Floor Charcoal", "#45484b", &["#1f2123", "#dcdfe0", "#7e8286", "#2e3033"]),
        ("quartz-flake", "Epoxy Garage Floor Quartz Blend", "#b5b0a6", &["#5c5852", "#f0eee9", "#8c877e", "#363431"]),
        ("terracotta-flake", "Epoxy Garage Floor Canyon", "#9e7762", &["#4f362a", "#e8dfd5", "#7a5846", "#c4a894"]),
    ] {
        reg.add(
            MatSpec::new(
                format!("res-epoxy-{slug}"),
                label,
                "Flooring/Resilient/Vinyl Plank & Sheet",
                color,
                "terrazzo",
                (18.0, 18.0),
                0.16,
                0.0,
                0.08,
            )
            .p_list("palette", pal)
            .p_num("cells", 72.0)
            .p_num("density", 0.62)
            .p_num("big", 0.12),
        );
    }
}

// ---------------------------------------------------------------------------
// 5. Countertops (~210 materials)
// ---------------------------------------------------------------------------

fn add_countertops(reg: &mut MaterialRegistry<'_>) {
    // 5a. Marble Slabs (Polished & Honed)
    let marbles: &[(&str, &str, &str, &str, Option<&str>, f64, f64, f64, f64)] = &[
        ("carrara-c", "Carrara White Marble", "#f0efe9", "#9a9c9e", None, 2.0, 2.4, 6.5, 0.45),
        ("carrara-venato", "Carrara Venato Marble", "#ecebe5", "#7f8285", None, 3.0, 2.6, 5.5, 0.55),
        ("calacatta-gold", "Calacatta Gold Marble", "#f5f2eb", "#9a958d", Some("#c2a266"), 2.0, 2.5, 7.5, 0.5),
        ("calacatta-viola", "Calacatta Viola Marble", "#f2eee9", "#69424f", Some("#8a6e6a"), 2.0, 2.9, 6.0, 0.6),
        ("statuario", "Statuario Bianco Marble", "#f6f5f2", "#6e7175", None, 1.0, 2.2, 9.5, 0.4),
        ("arabescato", "Arabescato Corchia Marble", "#efede7", "#7d7e7a", Some("#a69d8c"), 3.0, 3.0, 6.0, 0.65),
        ("nero-marquina", "Nero Marquina Marble", "#242527", "#e6e4de", None, 2.0, 2.0, 12.0, 0.45),
        ("emperador-dark", "Dark Emperador Marble", "#594538", "#c7b29a", Some("#9e7d5e"), 3.0, 2.8, 7.0, 0.6),
        ("emperador-light", "Light Emperador Marble", "#b59d84", "#7e6752", Some("#e2d4c2"), 3.0, 2.6, 6.5, 0.55),
        ("crema-marfil", "Crema Marfil Marble", "#e8dcc6", "#baa688", None, 3.0, 2.4, 5.0, 0.4),
        ("verde-alpi", "Verde Alpi Green Marble", "#2a4538", "#b2c6b4", Some("#5a7c66"), 3.0, 2.8, 8.0, 0.6),
        ("rosso-levanto", "Rosso Levanto Marble", "#5f3234", "#e4ded8", Some("#8d5b5a"), 2.0, 2.6, 9.0, 0.5),
        ("pietra-grey", "Pietra Grey Marble", "#605e5b", "#e3e0d9", None, 2.0, 2.1, 11.0, 0.45),
        ("danby-imperial", "Vermont Danby Marble", "#f3f0e8", "#a9a396", Some("#c9b896"), 2.0, 2.4, 6.0, 0.4),
        ("rainforest-green", "Rainforest Green Marble", "#4d5e48", "#8d633d", Some("#344031"), 4.0, 3.2, 7.0, 0.65),
        ("honey-onyx", "Honey Amber Onyx", "#d9b06e", "#f4e6cc", Some("#a67136"), 3.0, 2.7, 4.5, 0.5),
        ("lilac-marble", "Milas Lilac Marble", "#f1eff0", "#695568", None, 2.0, 2.5, 8.5, 0.5),
        ("breccia-capraia", "Breccia Capraia Marble", "#eee9e2", "#6b545a", Some("#9e835c"), 3.0, 3.1, 6.5, 0.6),
    ];
    for &(slug, label, c1, c2, c3, veins, warp, sharp, sec) in marbles {
        for &(fin_slug, fin_label, rough, bump) in &[
            ("pol", "Polished", 0.08, 0.02),
            ("honed", "Honed Matte", 0.44, 0.04),
        ] {
            let mut m = MatSpec::new(
                format!("cnt-mrb-{slug}-{fin_slug}"),
                format!("{label} ({fin_label})"),
                "Countertops/Marble",
                c1,
                "marble",
                (48.0, 48.0),
                rough,
                0.0,
                bump,
            )
            .p_str("color2", c2)
            .p_num("veins", veins)
            .p_num("warp", warp)
            .p_num("sharp", sharp)
            .p_num("secondary", sec)
            .p_num("cloud", 0.07);
            if let Some(gold) = c3 {
                m = m.p_str("color3", gold);
            }
            reg.add(m);
        }
    }

    // 5b. Engineered Quartz & Natural Quartzite
    let quartz_veined: &[(&str, &str, &str, &str, Option<&str>, f64, f64, f64)] = &[
        ("calacatta-cloud", "Calacatta Cloud Quartz", "#f5f4f0", "#b2b4b5", None, 2.0, 2.2, 6.0),
        ("calacatta-amber", "Calacatta Warm Vein Quartz", "#f6f3ed", "#a89f93", Some("#c6a772"), 2.0, 2.4, 7.0),
        ("statuario-qtz", "Statuario Dramatic Quartz", "#f7f6f3", "#7b7e82", None, 1.0, 2.0, 9.0),
        ("mist-white", "Soft Mist White Quartz", "#f2f1ec", "#c9c8c2", None, 2.0, 2.6, 4.5),
        ("charcoal-vein", "Charcoal Lightning Quartz", "#3f4144", "#c8cacb", None, 2.0, 2.1, 11.0),
        ("taj-mahal", "Taj Mahal Quartzite", "#e6dfd0", "#b8aa93", Some("#cbb58f"), 3.0, 2.8, 4.5),
        ("sea-pearl", "Sea Pearl Quartzite", "#c6cac4", "#8a9289", Some("#a4a89f"), 3.0, 2.7, 5.0),
        ("mont-blanc", "Mont Blanc Quartzite", "#ecebe6", "#a4a49e", None, 2.0, 2.5, 5.5),
        ("super-white", "Super White Dolomite", "#e1e2e0", "#8e9296", None, 3.0, 2.6, 6.0),
        ("perla-venata", "Perla Venata Quartzite", "#e2dacb", "#ad9e88", Some("#c4b296"), 3.0, 2.9, 5.0),
        ("blue-roma", "Blue Roma Quartzite", "#89949b", "#9b6f47", Some("#5d6870"), 2.0, 2.8, 8.5),
        ("warm-greige-qtz", "Greige Drift Quartz", "#cfc9be", "#9e9689", None, 2.0, 2.5, 5.0),
    ];
    for &(slug, label, c1, c2, c3, veins, warp, sharp) in quartz_veined {
        for &(fin_slug, fin_label, rough) in &[("pol", "Polished", 0.10), ("honed", "Satin Honed", 0.38)] {
            let mut m = MatSpec::new(
                format!("cnt-qtz-{slug}-{fin_slug}"),
                format!("{label} ({fin_label})"),
                "Countertops/Quartz & Quartzite",
                c1,
                "marble",
                (48.0, 48.0),
                rough,
                0.0,
                0.02,
            )
            .p_str("color2", c2)
            .p_num("veins", veins)
            .p_num("warp", warp)
            .p_num("sharp", sharp)
            .p_num("secondary", 0.4)
            .p_num("cloud", 0.06);
            if let Some(g) = c3 {
                m = m.p_str("color3", g);
            }
            reg.add(m);
        }
    }

    // Fine Speckled Engineered Quartz
    for &(slug, label, color, pal, rough) in &[
        ("pure-white-sp", "Frost White Speckled Quartz", "#f3f2ee", &["#dcdad4", "#c7c5be", "#ffffff"][..], 0.12),
        ("warm-sand-sp", "Warm Sand Speckled Quartz", "#dfd5c3", &["#b8aa94", "#968a76", "#f4efe5"], 0.14),
        ("pebble-gray-sp", "Pebble Gray Quartz", "#c4c5c2", &["#8f9290", "#6c6f6e", "#e4e5e3"], 0.14),
        ("concrete-matte-qtz", "Matte Concrete-Look Quartz", "#b8b6b0", &["#9a9892", "#d0cec8", "#7e7c76"], 0.48),
        ("charcoal-matte-qtz", "Matte Charcoal Quartz", "#4a4c4f", &["#323436", "#66696d", "#85888c"], 0.46),
        ("linen-matte-qtz", "Matte Linen Quartz", "#e5dfd3", &["#cac2b2", "#f2eee5", "#afa696"], 0.44),
        ("espresso-sp", "Espresso Crystal Quartz", "#4e4239", &["#2d241e", "#7a6a5d", "#b5a696"], 0.14),
        ("ocean-mist-sp", "Coastal Mist Quartz", "#d6dce0", &["#9eb0bc", "#6f8391", "#f0f3f5"], 0.14),
    ] {
        reg.add(
            MatSpec::new(
                format!("cnt-qtz-{slug}"),
                label,
                "Countertops/Quartz & Quartzite",
                color,
                "speckle",
                (24.0, 24.0),
                rough,
                0.0,
                0.02,
            )
            .p_list("palette", pal)
            .p_num("cells", 145.0)
            .p_num("density", 0.28)
            .p_num("cloud", 0.05),
        );
    }

    // 5c. Granite Slabs (Polished, Honed, and Leathered finishes)
    let granites: &[(&str, &str, &str, &[&str], f64, f64, f64)] = &[
        ("abs-black", "Absolute Black Granite", "#232325", &["#3b3c3e", "#161618", "#555658", "#2d2d2f"], 130.0, 0.35, 0.0),
        ("steel-gray", "Steel Gray Granite", "#5d6063", &["#36383a", "#8d9094", "#242628", "#b2b5b8"], 100.0, 0.50, 0.14),
        ("luna-pearl", "Luna Pearl Granite", "#b7b6b2", &["#6c6c6a", "#2e2f30", "#dcdbd7", "#94938e"], 115.0, 0.52, 0.10),
        ("colonial-white", "Colonial White Granite", "#dfdCD5", &["#94908a", "#5c4d4f", "#f2f0eb", "#6e6c69"], 105.0, 0.44, 0.12),
        ("river-white", "River White Granite", "#e5e3dd", &["#a6a49f", "#6a4c50", "#c8c6c0", "#545558"], 110.0, 0.42, 0.10),
        ("kashmir-white", "Kashmir White Granite", "#dcd7ce", &["#9b958b", "#5c4544", "#f0ede6", "#7a746c"], 108.0, 0.46, 0.12),
        ("santa-cecilia", "Santa Cecilia Gold Granite", "#bfa47c", &["#6c5439", "#2c241d", "#dfc9a6", "#8c6d4a"], 90.0, 0.54, 0.22),
        ("giallo-orn", "Giallo Ornamental Granite", "#cfb998", &["#7a634b", "#3a2e25", "#e8dac2", "#9e8568"], 95.0, 0.50, 0.18),
        ("ubatuba", "Ubatuba Dark Green Granite", "#28332c", &["#47584a", "#171e19", "#8c8258", "#35443a"], 92.0, 0.52, 0.20),
        ("baltic-brown", "Baltic Brown Granite", "#5c4436", &["#8f6b53", "#261c17", "#3d2c22", "#a8876d"], 70.0, 0.58, 0.30),
        ("tan-brown", "Tan Brown Granite", "#4f3a30", &["#855844", "#1f1917", "#332620", "#9c6d56"], 76.0, 0.55, 0.26),
        ("blue-pearl", "Blue Pearl Norwegian Granite", "#4c5a67", &["#7a91a6", "#2b343d", "#9fb3c4", "#3b4752"], 68.0, 0.56, 0.32),
        ("emerald-pearl", "Emerald Pearl Granite", "#2d3c37", &["#527065", "#1b2421", "#769488", "#3b4f48"], 72.0, 0.54, 0.28),
        ("caledonia", "Caledonia Granite", "#78736d", &["#4b4744", "#b0aba3", "#2d2b2a", "#968e84"], 96.0, 0.52, 0.18),
        ("dakota-mahog", "Dakota Mahogany Granite", "#754c3d", &["#472c23", "#a87764", "#2a1a15", "#8c5f4e"], 85.0, 0.54, 0.22),
        ("black-galaxy", "Black Galaxy Granite", "#1d1e20", &["#b89a5c", "#34363a", "#d6be86", "#27282b"], 125.0, 0.24, 0.0),
    ];
    for &(slug, label, color, pal, cells, flecks, big) in granites {
        for &(fin_slug, fin_label, rough, bump) in &[
            ("pol", "Polished", 0.08, 0.04),
            ("honed", "Honed", 0.44, 0.08),
            ("leath", "Leathered", 0.62, 0.20),
        ] {
            reg.add(
                MatSpec::new(
                    format!("cnt-grn-{slug}-{fin_slug}"),
                    format!("{label} ({fin_label})"),
                    "Countertops/Granite",
                    color,
                    "granite",
                    (24.0, 24.0),
                    rough,
                    0.0,
                    bump,
                )
                .p_list("palette", pal)
                .p_num("cells", cells)
                .p_num("flecks", flecks)
                .p_num("big", big),
            );
        }
    }

    // 5d. Soapstone & Cast Concrete Countertops
    for &(slug, label, c1, c2, rough) in &[
        ("soap-oiled", "Oiled Charcoal Soapstone", "#323537", "#9a9e9e", 0.36),
        ("soap-raw", "Unoiled Gray Soapstone", "#5b5f61", "#bcc0be", 0.68),
        ("soap-green", "Vermont Green Soapstone", "#3c4743", "#a8b4ad", 0.42),
        ("soap-belvedere", "Belvedere Vein Soapstone", "#2b2d2f", "#d2d0c8", 0.38),
        ("soap-stormy", "Stormy Blue Soapstone", "#464e54", "#b4bec4", 0.52),
        ("soap-slate", "Honed Black Slate Countertop", "#373a3d", "#63686c", 0.58),
    ] {
        reg.add(
            MatSpec::new(
                format!("cnt-{slug}"),
                label,
                "Countertops/Soapstone & Concrete",
                c1,
                "marble",
                (48.0, 48.0),
                rough,
                0.0,
                0.08,
            )
            .p_str("color2", c2)
            .p_num("veins", 3.0)
            .p_num("warp", 2.8)
            .p_num("sharp", 7.5)
            .p_num("secondary", 0.5)
            .p_num("cloud", 0.09),
        );
    }

    for &(slug, label, color, rough, pits) in &[
        ("conc-light", "Cast Concrete Countertop (Light Gray)", "#c4c1ba", 0.38, 0.35),
        ("conc-bone", "Cast Concrete Countertop (Warm Bone)", "#dad3c5", 0.40, 0.30),
        ("conc-putty", "Cast Concrete Countertop (Putty)", "#aba59a", 0.42, 0.40),
        ("conc-charcoal", "Cast Concrete Countertop (Charcoal)", "#4c4f51", 0.36, 0.45),
        ("conc-slate", "Cast Concrete Countertop (Slate Blue)", "#6e7880", 0.40, 0.35),
        ("conc-terra", "Pigmented Concrete Countertop (Terracotta)", "#a86b54", 0.44, 0.35),
        ("conc-basalt", "Cast Concrete Countertop (Dark Basalt)", "#36383a", 0.34, 0.50),
        ("conc-ivory", "Troweled Concrete Countertop (Ivory)", "#e3ddd1", 0.32, 0.20),
    ] {
        reg.add(
            MatSpec::new(
                format!("cnt-{slug}"),
                label,
                "Countertops/Soapstone & Concrete",
                color,
                "concrete",
                (48.0, 48.0),
                rough,
                0.0,
                0.14,
            )
            .p_num("stain", 0.14)
            .p_num("pits", pits)
            .p_num("broom", 0.0),
        );
    }

    // 5e. Butcher Block Countertops (Edge-Grain Narrow Stave, Wide Face-Grain, Herringbone)
    let bb_woods: &[(&str, &str, &str, &str, &str)] = &[
        ("maple", "Hard Maple", "#dec194", "#b5905c", "#8c6e44"),
        ("walnut", "American Walnut", "#6c4d39", "#402a1d", "#2a1b12"),
        ("white-oak", "White Oak", "#c5a57a", "#927048", "#644b2f"),
        ("red-oak", "Red Oak", "#bc8d60", "#855935", "#5a3b22"),
        ("cherry", "American Cherry", "#9f583c", "#6c341f", "#452012"),
        ("teak", "Burmese Teak", "#9a6c3e", "#634120", "#3f2914"),
        ("acacia", "Acacia", "#8e6948", "#563b25", "#382617"),
        ("beech", "European Beech", "#d4af86", "#a88057", "#7c5d3d"),
        ("ash", "White Ash", "#d4c7b0", "#a6957b", "#776a56"),
        ("smoked-oak", "Smoked Oak", "#6f5d4b", "#45382c", "#2b221a"),
    ];
    for &(slug, label, color, grain, joint) in bb_woods {
        // Edge-grain narrow stave (1.5" staves)
        reg.add(
            MatSpec::new(
                format!("cnt-bb-{slug}-edge"),
                format!("{label} Edge-Grain Butcher Block"),
                "Countertops/Butcher Block",
                color,
                "wood-planks",
                (36.0, 36.0),
                0.42,
                0.0,
                0.14,
            )
            .p_str("color2", grain)
            .p_str("joint", joint)
            .p_num("rows", 24.0)
            .p_num("rings", 72.0)
            .p_num("boards", 2.8)
            .p_num("variation", 0.14)
            .p_num("jointWidth", 0.8)
            .p_num("bevel", 0.4)
            .p_num("figure", 1.1)
            .p_num("cathedral", 0.1),
        );
        // Wide stave oiled face-grain
        reg.add(
            MatSpec::new(
                format!("cnt-bb-{slug}-wide"),
                format!("{label} Wide-Stave Butcher Block"),
                "Countertops/Butcher Block",
                color,
                "wood-planks",
                (42.0, 42.0),
                0.56,
                0.0,
                0.16,
            )
            .p_str("color2", grain)
            .p_str("joint", joint)
            .p_num("rows", 12.0)
            .p_num("rings", 48.0)
            .p_num("boards", 1.2)
            .p_num("variation", 0.11)
            .p_num("jointWidth", 0.7)
            .p_num("bevel", 0.4)
            .p_num("figure", 1.4)
            .p_num("cathedral", 0.35),
        );
        // Herringbone Butcher Block
        reg.add(
            MatSpec::new(
                format!("cnt-bb-{slug}-hb"),
                format!("{label} Herringbone Butcher Block"),
                "Countertops/Butcher Block",
                color,
                "herringbone",
                (24.0, 24.0),
                0.44,
                0.0,
                0.16,
            )
            .p_str("color2", grain)
            .p_str("joint", joint)
            .p_num("rows", 10.0)
            .p_num("ratio", 4.0)
            .p_num("rings", 64.0)
            .p_bool("chevron", false)
            .p_num("variation", 0.13)
            .p_num("jointWidth", 0.9),
        );
    }

    // 5f. Solid Surface Acrylic & Terrazzo Countertops
    for &(slug, label, color, pal, rough) in &[
        ("acrylic-glacier", "Solid Surface Glacier White", "#f2f1ed", &["#e2e0da", "#ffffff", "#d0cec7"][..], 0.24),
        ("acrylic-sand", "Solid Surface Desert Sand", "#ddd2be", &["#b8aa94", "#f0e8da", "#968a76"], 0.26),
        ("acrylic-pebble", "Solid Surface Pebble", "#c2bfb7", &["#8f8c85", "#e2e0da", "#6a6862"], 0.28),
        ("acrylic-slate", "Solid Surface Slate", "#6b7075", &["#4c5054", "#989da2", "#34373a"], 0.28),
        ("acrylic-bone", "Solid Surface Warm Bone", "#eae3d5", &["#cfc6b4", "#f7f3eb", "#b5ac9a"], 0.24),
        ("lam-linen", "Matte Laminate Linen Speckle", "#e4ded2", &["#c4bcb0", "#aba294", "#f2ede4"], 0.56),
        ("lam-graphite", "Matte Laminate Graphite", "#494c4f", &["#303234", "#686c70", "#8c9094"], 0.52),
        ("lam-sandstone", "Matte Laminate Sandstone", "#ccbda4", &["#a6957c", "#84755e", "#e4d8c4"], 0.54),
    ] {
        reg.add(
            MatSpec::new(
                format!("cnt-ss-{slug}"),
                label,
                "Countertops/Solid Surface & Laminate",
                color,
                "speckle",
                (20.0, 20.0),
                rough,
                0.0,
                0.02,
            )
            .p_list("palette", pal)
            .p_num("cells", 160.0)
            .p_num("density", 0.24)
            .p_num("cloud", 0.04),
        );
    }
    for &(slug, label, color, pal) in &[
        ("terz-white", "Terrazzo Countertop Classic White", "#eeebe3", &["#3a3a3c", "#9c9890", "#c9b596", "#6b7b72"][..]),
        ("terz-warm", "Terrazzo Countertop Warm Ochre", "#e6dcc9", &["#b06b42", "#59473a", "#cfa966", "#f4efe6"]),
        ("terz-gray", "Terrazzo Countertop Architectural Gray", "#c7c9c7", &["#383a3c", "#7c8082", "#eceee9", "#5c6062"]),
        ("terz-nero", "Terrazzo Countertop Charcoal Gold", "#2d2f31", &["#c9a65a", "#e8e4da", "#6d6f72", "#927642"]),
    ] {
        reg.add(
            MatSpec::new(
                format!("cnt-{slug}"),
                label,
                "Countertops/Solid Surface & Laminate",
                color,
                "terrazzo",
                (24.0, 24.0),
                0.14,
                0.0,
                0.03,
            )
            .p_list("palette", pal)
            .p_num("cells", 48.0)
            .p_num("density", 0.50)
            .p_num("big", 0.16),
        );
    }
}

// ---------------------------------------------------------------------------
// 6. Wood, Cabinets, Millwork & Lumber (~220 materials)
// ---------------------------------------------------------------------------

fn add_wood_and_millwork(reg: &mut MaterialRegistry<'_>) {
    // 6a. Hardwoods (Quartersawn/Rift Straight Grain vs Plainsawn Cathedral Grain)
    let hardwoods: &[(&str, &str, &str, &str, f64, f64)] = &[
        ("white-oak", "White Oak", "#c8a87c", "#8f6c43", 36.0, 1.2),
        ("red-oak", "Red Oak", "#bf8d5f", "#825430", 38.0, 1.3),
        ("black-walnut", "Black Walnut", "#654735", "#3b261a", 30.0, 1.5),
        ("hard-maple", "Hard Maple", "#dfc49b", "#b69262", 32.0, 0.95),
        ("cherry", "American Cherry", "#9e563a", "#67301c", 32.0, 1.25),
        ("hickory", "Hickory", "#b5885b", "#6a4526", 36.0, 1.85),
        ("white-ash", "White Ash", "#d5c7b1", "#a39177", 40.0, 1.35),
        ("yellow-birch", "Yellow Birch", "#cca878", "#9a7446", 30.0, 1.1),
        ("mahogany", "Honduran Mahogany", "#7d3d28", "#4c2013", 34.0, 1.15),
        ("sapele", "Ribbon Sapele", "#874830", "#552818", 44.0, 0.85),
        ("teak", "Burmese Teak", "#9a6c3e", "#603e1e", 34.0, 1.15),
        ("alder", "Knotty Alder", "#b88a62", "#7e5535", 32.0, 1.55),
        ("poplar", "Tulip Poplar", "#c4b68c", "#8d825a", 30.0, 1.1),
        ("beech", "Steamed Beech", "#d0a67c", "#9f754d", 34.0, 1.0),
        ("elm", "American Elm", "#a88864", "#6e5337", 38.0, 1.6),
        ("sycamore", "Quartered Sycamore", "#cfa982", "#9e7750", 42.0, 1.4),
        ("wenge", "African Wenge", "#3b2e26", "#1d1511", 46.0, 0.8),
        ("ebony", "Macassar Ebony", "#2e2825", "#5a4233", 42.0, 1.0),
        ("ipe", "Brazilian Ipe", "#6a4630", "#3e2618", 38.0, 1.1),
        ("smoked-oak", "Fumed Smoked Oak", "#6b5a49", "#3e3227", 36.0, 1.25),
    ];
    for &(slug, label, color, grain, rings, fig) in hardwoods {
        // Rift / Quartersawn Vertical Satin
        reg.add(
            MatSpec::new(
                format!("wd-hw-{slug}-rift"),
                format!("{label} (Rift-Sawn Satin)"),
                "Wood/Hardwoods",
                color,
                "wood-grain",
                (36.0, 36.0),
                0.44,
                0.0,
                0.14,
            )
            .p_str("color2", grain)
            .p_num("rings", rings)
            .p_bool("vertical", true)
            .p_num("figure", fig * 0.7)
            .p_num("cathedral", 0.0),
        );
        // Plainsawn Cathedral Natural Matte
        reg.add(
            MatSpec::new(
                format!("wd-hw-{slug}-cath"),
                format!("{label} (Cathedral Matte Oil)"),
                "Wood/Hardwoods",
                color,
                "wood-grain",
                (36.0, 36.0),
                0.68,
                0.0,
                0.20,
            )
            .p_str("color2", grain)
            .p_num("rings", (rings * 0.85).round())
            .p_bool("vertical", true)
            .p_num("figure", fig * 1.15)
            .p_num("cathedral", 0.65),
        );
        // Horizontal Grain Panel / Beam
        reg.add(
            MatSpec::new(
                format!("wd-hw-{slug}-horiz"),
                format!("{label} (Horizontal Grain)"),
                "Wood/Hardwoods",
                color,
                "wood-grain",
                (48.0, 36.0),
                0.52,
                0.0,
                0.16,
            )
            .p_str("color2", grain)
            .p_num("rings", rings)
            .p_bool("vertical", false)
            .p_num("figure", fig)
            .p_num("cathedral", 0.35),
        );
    }

    // 6b. Softwoods & Architectural Timbers
    let softwoods: &[(&str, &str, &str, &str, f64)] = &[
        ("douglas-fir", "Douglas Fir", "#c38c5b", "#8a562f", 42.0),
        ("western-cedar", "Western Red Cedar", "#a86d46", "#6f4225", 34.0),
        ("yellow-cedar", "Alaskan Yellow Cedar", "#d8c494", "#a8915f", 38.0),
        ("redwood", "California Redwood", "#9c5138", "#652d1c", 34.0),
        ("white-pine", "Eastern White Pine", "#dfc79b", "#b09060", 28.0),
        ("southern-pine", "Southern Yellow Pine", "#cfa368", "#966933", 36.0),
        ("hemlock", "Western Hemlock", "#cbb08c", "#997d5a", 40.0),
        ("cypress", "Bald Cypress", "#b89668", "#83633c", 34.0),
        ("spruce", "Sitka Spruce", "#dfd0b0", "#b39f78", 44.0),
        ("barn-beam", "Reclaimed Barn Timber", "#856d53", "#4e3c2a", 30.0),
        ("shou-sugi", "Shou Sugi Ban Charred Cedar", "#2d2a28", "#171514", 36.0),
        ("driftwood", "Bleached Coastal Driftwood", "#aba397", "#797166", 32.0),
    ];
    for &(slug, label, color, grain, rings) in softwoods {
        for &(fin_slug, fin_label, rough, bump, vert, cath) in &[
            ("planed", "Planed Satin", 0.56, 0.16, true, 0.25),
            ("rough", "Rough-Sawn Timber", 0.86, 0.36, false, 0.45),
        ] {
            reg.add(
                MatSpec::new(
                    format!("wd-sw-{slug}-{fin_slug}"),
                    format!("{label} ({fin_label})"),
                    "Wood/Softwoods & Timbers",
                    color,
                    "wood-grain",
                    (48.0, 36.0),
                    rough,
                    0.0,
                    bump,
                )
                .p_str("color2", grain)
                .p_num("rings", rings)
                .p_bool("vertical", vert)
                .p_num("figure", 1.25)
                .p_num("cathedral", cath),
            );
        }
    }

    // 6c. Cabinetry Finishes (Rift-Sawn Stained, Traditional Cathedral, Open-Pore Painted)
    let cab_stains: &[(&str, &str, &str, &str)] = &[
        ("rift-oak-nat", "Rift White Oak Natural", "#cbb089", "#987c56"),
        ("rift-oak-warm", "Rift White Oak Honey", "#be925d", "#885f33"),
        ("rift-oak-drift", "Rift White Oak Driftwood", "#a69c8e", "#766d61"),
        ("rift-oak-smoked", "Rift White Oak Smoked", "#6e5c4b", "#43362a"),
        ("rift-oak-espresso", "Rift White Oak Espresso", "#443429", "#271d16"),
        ("walnut-nat", "Clear Walnut Cabinetry", "#694c38", "#3e291c"),
        ("walnut-toasted", "Toasted Walnut Cabinetry", "#563d2d", "#312016"),
        ("cherry-autumn", "Autumn Cherry Cabinetry", "#965035", "#612c19"),
        ("cherry-cinnamon", "Cinnamon Cherry Cabinetry", "#82422b", "#502314"),
        ("maple-nat", "Clear Natural Maple", "#dfc59e", "#b89668"),
        ("maple-toasted", "Toasted Almond Maple", "#c49a6c", "#8f6840"),
        ("hickory-cab", "Rustic Hickory Cabinetry", "#b08458", "#6d4929"),
        ("alder-cab", "Knotty Alder Cabinetry", "#b5875e", "#7b5232"),
        ("ash-nordic", "Nordic Bleached Ash", "#d8cebd", "#aba08e"),
        ("mission-oak", "Quartersawn Mission Oak", "#96693d", "#603e1e"),
        ("cedar-clear", "Clear Western Cedar", "#a8714a", "#714528"),
    ];
    for &(slug, label, color, grain) in cab_stains {
        for &(fin_slug, fin_label, rough, cath) in &[
            ("matte", "Matte Clear", 0.62, 0.05),
            ("satin", "Satin Conversion Varnish", 0.34, 0.45),
        ] {
            reg.add(
                MatSpec::new(
                    format!("cab-wood-{slug}-{fin_slug}"),
                    format!("{label} ({fin_label})"),
                    "Cabinets/Stained Wood",
                    color,
                    "wood-grain",
                    (36.0, 36.0),
                    rough,
                    0.0,
                    0.12,
                )
                .p_str("color2", grain)
                .p_num("rings", 34.0)
                .p_bool("vertical", true)
                .p_num("figure", 1.1)
                .p_num("cathedral", cath),
            );
        }
    }

    // Open-Pore Painted Wood Cabinetry (visible oak/ash grain under cabinet paint)
    let cab_paints: &[(&str, &str, &str)] = &[
        ("pure-white", "Pure White", "#f2f1ec"),
        ("warm-alabaster", "Warm Alabaster", "#eee7da"),
        ("cream", "Antique Cream", "#e8ddc6"),
        ("greige", "Warm Greige", "#c8bfb1"),
        ("mushroom", "Mushroom Taupe", "#a99e90"),
        ("dove-gray", "Dove Gray", "#c1c4c5"),
        ("pewter", "Pewter Gray", "#7d8285"),
        ("charcoal", "Charcoal", "#424548"),
        ("matte-black", "Ink Black", "#26282a"),
        ("sage", "Eucalyptus Sage", "#8e9f8c"),
        ("olive", "Botanical Olive", "#657054"),
        ("forest", "Deep Forest Green", "#31493c"),
        ("navy", "Classic Navy", "#2a3b55"),
        ("slate-blue", "Slate Blue", "#677c8c"),
        ("coastal-mist", "Coastal Mist Blue", "#a9bcc7"),
        ("terracotta", "Muted Terracotta", "#b0684d"),
        ("ochre", "Muted Ochre", "#be9856"),
        ("plum", "Deep Plum", "#523b49"),
    ];
    for &(slug, label, color) in cab_paints {
        // Painted open-pore ash/oak grain
        reg.add(
            MatSpec::new(
                format!("cab-op-{slug}"),
                format!("{label} Painted Open-Grain Oak"),
                "Cabinets/Painted & Textured",
                color,
                "wood-grain",
                (36.0, 36.0),
                0.38,
                0.0,
                0.10,
            )
            .p_str("color2", shift_hex(color, 0.92, 0, 0, 0))
            .p_num("rings", 38.0)
            .p_bool("vertical", true)
            .p_num("figure", 0.9)
            .p_num("cathedral", 0.15),
        );
        // Smooth Satin Cabinet Enamel (subtle roller/spray paper microtexture)
        reg.add(
            MatSpec::new(
                format!("cab-enam-{slug}"),
                format!("{label} Satin Cabinet Enamel"),
                "Cabinets/Painted & Textured",
                color,
                "fiber",
                (24.0, 24.0),
                0.32,
                0.0,
                0.02,
            )
            .p_str("style", "paper"),
        );
    }

    // 6d. Trim & Millwork Finishes (Stained & Painted Trim)
    for &(slug, label, color, grain) in &[
        ("oak-nat", "Natural Oak Millwork", "#c49e72", "#8d6840"),
        ("oak-dark", "Dark Jacobean Oak Millwork", "#553f2d", "#322318"),
        ("walnut", "Stained Walnut Millwork", "#634634", "#3b271b"),
        ("cherry", "Traditional Cherry Millwork", "#955035", "#612c1a"),
        ("mahogany", "Estate Mahogany Millwork", "#773a26", "#481f12"),
        ("maple", "Clear Maple Millwork", "#dcc198", "#b39060"),
        ("fir", "Clear Vertical Fir Millwork", "#c28c5c", "#8c5932"),
        ("cedar", "Clear Cedar Millwork", "#a87049", "#724528"),
        ("pine", "Honey Pine Millwork", "#cfa165", "#966932"),
        ("whitewash", "Whitewashed Millwork", "#dad2c3", "#b2a795"),
    ] {
        reg.add(
            MatSpec::new(
                format!("trim-wd-{slug}"),
                label,
                "Trim & Millwork",
                color,
                "wood-grain",
                (36.0, 24.0),
                0.36,
                0.0,
                0.10,
            )
            .p_str("color2", grain)
            .p_num("rings", 36.0)
            .p_bool("vertical", false)
            .p_num("figure", 1.0)
            .p_num("cathedral", 0.2),
        );
    }
    for &(slug, label, color, rough) in &[
        ("sg-white", "Pure White Semi-Gloss Trim", "#f6f5f2", 0.24),
        ("sg-warm", "Warm Alabaster Semi-Gloss Trim", "#efe9dd", 0.24),
        ("sg-ivory", "Ivory Semi-Gloss Trim", "#efe6d3", 0.24),
        ("sg-putty", "Putty Semi-Gloss Trim", "#c9c0b2", 0.26),
        ("sg-gray", "Warm Gray Semi-Gloss Trim", "#b2b0ab", 0.26),
        ("sg-charcoal", "Charcoal Satin Trim", "#3e4144", 0.32),
        ("sg-black", "Matte Black Architectural Trim", "#242628", 0.42),
        ("sg-sage", "Heritage Sage Satin Trim", "#8b9b88", 0.30),
        ("sg-navy", "Heritage Navy Satin Trim", "#2c3d56", 0.30),
        ("sg-bronze", "Architectural Bronze Trim", "#4d433b", 0.34),
    ] {
        reg.add(
            MatSpec::new(
                format!("trim-pt-{slug}"),
                label,
                "Trim & Millwork",
                color,
                "fiber",
                (24.0, 24.0),
                rough,
                0.0,
                0.02,
            )
            .p_str("style", "paper"),
        );
    }

    // 6e. Structural Lumber, Plywood & OSB Sheathing (compact OSB count for fast tests)
    for &(slug, label, color, rough, bump) in &[
        ("osb-std", "Structural Wall OSB 7/16\"", "#caa670", 0.86, 0.28),
        ("osb-subfloor", "Moisture-Resistant Subfloor OSB", "#9ca876", 0.80, 0.24),
        ("osb-radiant", "Radiant-Backed Roof OSB", "#b5b4ae", 0.46, 0.18),
        ("osb-rim", "Engineered Rim Board OSB", "#b8905c", 0.84, 0.26),
        ("osb-cork", "Acoustic Wood-Wool Panel", "#d1c5ad", 0.94, 0.48),
        ("osb-charred", "Acoustic Charcoal Wood-Wool", "#434446", 0.94, 0.48),
        ("osb-sanded", "Sanded Architectural Strand Board", "#d4b786", 0.68, 0.14),
        ("osb-dark", "Stained Industrial Strand Board", "#785a3d", 0.72, 0.20),
    ] {
        reg.add(
            MatSpec::new(
                format!("lmb-{slug}"),
                label,
                "Lumber & Sheathing",
                color,
                "osb",
                (48.0, 48.0),
                rough,
                0.0,
                bump,
            ),
        );
    }
    for &(slug, label, color, grain, rough) in &[
        ("spf-stud", "Kiln-Dried SPF Framing Lumber", "#dec89d", "#b59668", 0.84),
        ("dfir-frame", "Douglas Fir Structural Lumber", "#c58f60", "#8d5b34", 0.80),
        ("syp-frame", "Southern Pine Structural Lumber", "#d1a66a", "#996c36", 0.80),
        ("pt-green", "Pressure-Treated Framing (Green)", "#98a274", "#6b734e", 0.86),
        ("pt-brown", "Pressure-Treated Framing (Brown)", "#9e7c58", "#6d5034", 0.86),
        ("lvl-beam", "Engineered LVL Structural Beam", "#cfa976", "#9f7848", 0.76),
        ("glulam-fir", "Architectural Glulam Beam", "#c48d59", "#8c592e", 0.58),
        ("ply-cdx", "CDX Structural Plywood", "#cfa978", "#9e774a", 0.84),
        ("ply-baltic", "Baltic Birch Cabinet Plywood", "#e2cca2", "#bd9e6e", 0.56),
        ("ply-marine", "Marine-Grade Okoume Plywood", "#ba7c58", "#875034", 0.54),
        ("mdf-raw", "Raw Interior MDF Panel", "#b99c7a", "#a28666", 0.88),
        ("cork-sheet", "Natural Cork Underlayment", "#b78e5d", "#8d663c", 0.90),
    ] {
        reg.add(
            MatSpec::new(
                format!("lmb-{slug}"),
                label,
                "Lumber & Sheathing",
                color,
                "wood-grain",
                (48.0, 48.0),
                rough,
                0.0,
                0.18,
            )
            .p_str("color2", grain)
            .p_num("rings", 34.0)
            .p_bool("vertical", false)
            .p_num("figure", 1.2)
            .p_num("cathedral", 0.3),
        );
    }
}

// ---------------------------------------------------------------------------
// 7. Siding & Exterior Cladding (~255 materials)
// ---------------------------------------------------------------------------

fn add_siding(reg: &mut MaterialRegistry<'_>) {
    let siding_paints: &[(&str, &str, &str)] = &[
        ("pure-white", "Historic White", "#f2f1ec"),
        ("warm-alabaster", "Warm Alabaster", "#ece6d9"),
        ("cream", "Colonial Cream", "#e7dec9"),
        ("sand", "Coastal Sand", "#d7cab3"),
        ("putty", "Warm Putty", "#c4baaa"),
        ("greige", "Architectural Greige", "#b7aea0"),
        ("dove-gray", "Dove Gray", "#b8bcbe"),
        ("pewter", "Pewter Gray", "#858a8e"),
        ("slate-gray", "Storm Slate", "#646c73"),
        ("charcoal", "Charcoal", "#414548"),
        ("iron-black", "Iron Ore Black", "#292b2d"),
        ("coastal-blue", "Coastal Blue", "#7d96a6"),
        ("harbor-blue", "Harbor Slate Blue", "#556d7e"),
        ("navy", "Evening Navy", "#2c3d55"),
        ("sage", "Heritage Sage", "#8d9c89"),
        ("olive", "Craftsman Olive", "#687255"),
        ("forest", "Evergreen Forest", "#354b3e"),
        ("barn-red", "Barn Red", "#7e332d"),
        ("heritage-gold", "Heritage Ochre", "#c59e5b"),
        ("taupe", "Mountain Taupe", "#8f8273"),
    ];

    // 7a. Fiber-Cement & Wood Lap Siding (4" Colonial Smooth, 6" Classic Woodgrain, 8" Modern Smooth)
    for &(slug, label, color) in siding_paints {
        for &(exp_slug, exp_label, boards, grain, shadow, rough) in &[
            ("4in-smooth", "4\" Colonial Smooth Lap", 12.0, 0.16, 0.50, 0.62),
            ("6in-grain", "6\" Woodgrain Lap", 8.0, 0.80, 0.56, 0.76),
            ("8in-modern", "8\" Wide Modern Lap", 6.0, 0.20, 0.48, 0.64),
        ] {
            reg.add(
                MatSpec::new(
                    format!("sid-lap-{slug}-{exp_slug}"),
                    format!("{label} {exp_label}"),
                    "Siding/Lap & Clapboard",
                    color,
                    "lap-siding",
                    (48.0, 48.0),
                    rough,
                    0.0,
                    0.60,
                )
                .p_num("boards", boards)
                .p_num("grain", grain)
                .p_num("shadow", shadow),
            );
        }
    }

    // Stained Natural Wood Bevel Lap Siding
    for &(slug, label, color, boards) in &[
        ("cedar-nat", "Natural Cedar Bevel Lap 6\"", "#a8724a", 8.0),
        ("cedar-honey", "Honey Stained Cedar Lap 6\"", "#b8824e", 8.0),
        ("cedar-aged", "Weathered Silver Cedar Lap 6\"", "#968e83", 8.0),
        ("redwood-lap", "California Redwood Lap 8\"", "#964f38", 6.0),
        ("walnut-lap", "Dark Walnut Stained Lap 6\"", "#5e4332", 8.0),
        ("charred-lap", "Charred Shou Sugi Ban Lap 6\"", "#2b2826", 8.0),
    ] {
        reg.add(
            MatSpec::new(
                format!("sid-lap-wd-{slug}"),
                label,
                "Siding/Lap & Clapboard",
                color,
                "lap-siding",
                (48.0, 48.0),
                0.82,
                0.0,
                0.68,
            )
            .p_num("boards", boards)
            .p_num("grain", 0.95)
            .p_num("shadow", 0.58),
        );
    }

    // 7b. Dutch Lap & Vinyl Siding
    for &(slug, label, color) in siding_paints.iter().take(16) {
        reg.add(
            MatSpec::new(
                format!("sid-dutch-{slug}"),
                format!("{label} 4.5\" Dutch Lap"),
                "Siding/Dutch Lap & Vinyl",
                color,
                "lap-siding",
                (45.0, 45.0),
                0.56,
                0.0,
                0.62,
            )
            .p_str("profile", "dutch")
            .p_num("boards", 10.0)
            .p_num("grain", 0.35)
            .p_num("shadow", 0.56),
        );
        reg.add(
            MatSpec::new(
                format!("sid-vinyl-{slug}"),
                format!("{label} Double-5\" Vinyl Siding"),
                "Siding/Dutch Lap & Vinyl",
                color,
                "lap-siding",
                (50.0, 50.0),
                0.48,
                0.0,
                0.54,
            )
            .p_str("profile", "vinyl")
            .p_num("boards", 10.0)
            .p_num("grain", 0.40)
            .p_num("shadow", 0.48),
        );
    }

    // 7c. Board & Batten Vertical Siding (12" Classic, 16" Farmhouse, 8" Narrow/Bead)
    for &(slug, label, color) in siding_paints {
        for &(fmt_slug, fmt_label, battens, width, grain) in &[
            ("12in", "12\" Board & Batten", 4.0, 0.18, 0.25),
            ("16in", "16\" Farmhouse Board & Batten", 3.0, 0.16, 0.30),
        ] {
            reg.add(
                MatSpec::new(
                    format!("sid-bb-{slug}-{fmt_slug}"),
                    format!("{label} {fmt_label}"),
                    "Siding/Board & Batten",
                    color,
                    "board-batten",
                    (48.0, 48.0),
                    0.68,
                    0.0,
                    0.62,
                )
                .p_num("battens", battens)
                .p_num("width", width)
                .p_num("grain", grain),
            );
        }
    }
    // Natural & Charred Wood Board & Batten + Narrow Interior Wainscot Board & Batten
    for &(slug, label, color, battens, width, grain) in &[
        ("cedar-rough", "Rough-Sawn Cedar Board & Batten 12\"", "#a67149", 4.0, 0.20, 0.90),
        ("cedar-silver", "Weathered Silver Board & Batten 12\"", "#948c82", 4.0, 0.20, 0.85),
        ("cypress-bb", "Natural Cypress Board & Batten 12\"", "#b59163", 4.0, 0.18, 0.80),
        ("espresso-bb", "Espresso Stained Board & Batten 12\"", "#49372c", 4.0, 0.18, 0.75),
        ("charred-bb", "Shou Sugi Ban Vertical Batten 8\"", "#292624", 6.0, 0.16, 0.85),
        ("redwood-bb", "Redwood Board & Batten 12\"", "#944e37", 4.0, 0.18, 0.85),
        ("white-8in", "Narrow 8\" Board & Batten White", "#f2f0ea", 6.0, 0.15, 0.18),
        ("charcoal-24in", "Wide 24\" Modern Panel & Batten Charcoal", "#3f4346", 2.0, 0.12, 0.15),
    ] {
        reg.add(
            MatSpec::new(
                format!("sid-bb-sp-{slug}"),
                label,
                "Siding/Board & Batten",
                color,
                "board-batten",
                (48.0, 48.0),
                0.76,
                0.0,
                0.66,
            )
            .p_num("battens", battens)
            .p_num("width", width)
            .p_num("grain", grain),
        );
    }

    // 7d. Cedar Shakes & Coastal Shingle Siding
    for &(slug, label, c1, c2, weath, rows, gap, aspect) in &[
        ("red-cedar-fresh", "Western Red Cedar Shingle Siding", "#aa754b", "#774d2c", 0.0, 8.0, 2.2, 0.85),
        ("red-cedar-stag", "Staggered Hand-Split Cedar Shake", "#9e6a42", "#6b4325", 0.08, 7.0, 3.0, 0.75),
        ("honey-cedar", "Honey Semi-Transparent Cedar Shingle", "#bd8a54", "#865c30", 0.0, 8.0, 2.2, 0.85),
        ("nantucket-gray", "Nantucket Bleached Gray Shingles", "#a49f96", "#78736b", 0.78, 9.0, 2.0, 0.90),
        ("cape-cod-silver", "Cape Cod Weathered Silver Shingles", "#939089", "#696762", 0.85, 8.0, 2.2, 0.85),
        ("driftwood-shake", "Driftwood Coastal Shake Siding", "#998f82", "#6c6358", 0.55, 8.0, 2.4, 0.82),
        ("white-shingle", "Painted White Coastal Shingles", "#f0eee8", "#dad7cf", 0.0, 9.0, 1.8, 0.92),
        ("navy-shingle", "Painted Navy Coastal Shingles", "#2d3f58", "#1e2c40", 0.0, 9.0, 1.8, 0.92),
        ("sage-shingle", "Painted Sage Craftsman Shingles", "#7c8d79", "#5c6c5a", 0.0, 9.0, 1.8, 0.92),
        ("pewter-shingle", "Painted Pewter Shingle Siding", "#787e82", "#595e62", 0.0, 9.0, 1.8, 0.92),
        ("charcoal-shingle", "Painted Charcoal Shingle Siding", "#3e4246", "#2a2d30", 0.0, 9.0, 1.8, 0.92),
        ("taupe-shingle", "Painted Warm Taupe Shingles", "#9a8d7e", "#766a5e", 0.0, 9.0, 1.8, 0.92),
        ("espresso-shake", "Espresso Stained Cedar Shakes", "#4d392d", "#2e2119", 0.0, 8.0, 2.5, 0.82),
        ("cypress-shake", "Natural Cypress Siding Shakes", "#b89568", "#84653f", 0.12, 8.0, 2.4, 0.84),
        ("forest-shingle", "Craftsman Forest Green Shingles", "#374d3f", "#24352a", 0.0, 9.0, 1.8, 0.92),
        ("barn-red-shingle", "Heritage Red Painted Shingles", "#7a352f", "#56221d", 0.0, 9.0, 1.8, 0.92),
    ] {
        reg.add(
            MatSpec::new(
                format!("sid-shk-{slug}"),
                label,
                "Siding/Shakes & Shingles",
                c1,
                "cedar-shake",
                (48.0, 56.0),
                0.88,
                0.0,
                0.78,
            )
            .p_str("color2", c2)
            .p_num("rows", rows)
            .p_num("weathered", weath)
            .p_num("variation", if weath > 0.0 || c2 != "#dad7cf" { 0.16 } else { 0.05 })
            .p_num("gap", gap)
            .p_num("aspect", aspect),
        );
    }

    // 7e. Exterior Stucco (Smooth Contemporary, Sand Float, Heavy Spanish Dash)
    let stucco_colors: &[(&str, &str, &str)] = &[
        ("pure-white", "Bright White", "#f2efe8"),
        ("warm-alabaster", "Warm Alabaster", "#eae2d4"),
        ("limestone", "Limestone Cream", "#e2d6c1"),
        ("santa-fe", "Santa Fe Adobe", "#cda07c"),
        ("terracotta", "Desert Terracotta", "#be7b5b"),
        ("tuscan-ochre", "Tuscan Ochre", "#d2aa6e"),
        ("desert-sand", "Desert Sand", "#d8c4a6"),
        ("warm-taupe", "Warm Taupe", "#a99b8b"),
        ("dove-gray", "Dove Gray", "#c2c3c0"),
        ("pewter", "Architectural Pewter", "#8d9092"),
        ("charcoal", "Modern Charcoal", "#4c4f52"),
        ("sage-wash", "Mediterranean Sage", "#a2ae9d"),
        ("coastal-mist", "Coastal Mist", "#c2cdd2"),
        ("peach-clay", "Mediterranean Peach", "#ddb398"),
    ];
    for &(slug, label, color) in stucco_colors {
        for &(fin_slug, fin_label, cells, rough_p, bump) in &[
            ("smooth", "Smooth Trowel Stucco", 14.0, 0.32, 0.35),
            ("sand", "Sand-Float Stucco", 24.0, 0.65, 0.65),
            ("dash", "Heavy Spanish Dash Stucco", 36.0, 0.95, 0.88),
        ] {
            reg.add(
                MatSpec::new(
                    format!("sid-stc-{slug}-{fin_slug}"),
                    format!("{label} {fin_label}"),
                    "Siding/Stucco & Plaster",
                    color,
                    "stucco",
                    (36.0, 36.0),
                    0.94,
                    0.0,
                    bump,
                )
                .p_num("cells", cells)
                .p_num("roughness", rough_p),
            );
        }
    }

    // 7f. Cabin Logs & Chinked Timbers
    for &(slug, label, c1, c2, joint, rows, chink) in &[
        ("pine-chink-8", "Honey Pine Chinked Log 8\"", "#be8d56", "#7f5830", "#dfd6c4", 6.0, 0.12),
        ("pine-tight-8", "Milled Swedish-Cope Pine Log 8\"", "#c49660", "#866037", "#5c4226", 6.0, 0.03),
        ("cedar-chink-8", "Western Red Cedar Chinked Log 8\"", "#a66d46", "#6b4024", "#d9d0be", 6.0, 0.12),
        ("cedar-heavy-12", "Massive Timber Cedar Log 12\"", "#9e653f", "#633b20", "#d6ccb8", 4.0, 0.14),
        ("oak-hewn-10", "Appalachian Hand-Hewn Oak Log", "#8d6a49", "#573d26", "#dcd4c4", 5.0, 0.15),
        ("silver-weath-8", "Weathered Mountain Silver Log", "#91897e", "#605950", "#cfc8ba", 6.0, 0.11),
        ("walnut-stain-8", "Dark Walnut Stained Cabin Log", "#5e4332", "#37251a", "#d2c8b6", 6.0, 0.12),
        ("walnut-tight-6", "Tight-Fit Dark Cabin Log 6\"", "#5c4130", "#352319", "#2a1b13", 8.0, 0.03),
        ("cypress-chink-8", "Golden Cypress Chinked Log", "#b89364", "#81603a", "#e0d8c8", 6.0, 0.12),
        ("espresso-timber", "Espresso Mountain Timber Log 10\"", "#47352a", "#281d16", "#cbc1b0", 5.0, 0.13),
        ("bleached-nordic", "Nordic Pale Pine Log 8\"", "#cfb996", "#9a825e", "#e5dfd2", 6.0, 0.06),
        ("driftwood-cabin", "Driftwood Cabin Chinked Log", "#9e9283", "#6a5f53", "#d9d2c4", 6.0, 0.12),
    ] {
        reg.add(
            MatSpec::new(
                format!("sid-log-{slug}"),
                label,
                "Siding/Log & Timber",
                c1,
                "log",
                (72.0, 48.0),
                0.84,
                0.0,
                0.90,
            )
            .p_str("color2", c2)
            .p_str("joint", joint)
            .p_num("rows", rows)
            .p_num("chink", chink),
        );
    }

    // 7g. Architectural Metal Wall Cladding
    for &(slug, label, color, panels, ribs, rough, metal) in &[
        ("black-12", "Matte Black Architectural Metal Panel 12\"", "#27292c", 4.0, 0.0, 0.44, 0.65),
        ("charcoal-16", "Charcoal Ribbed Metal Cladding 16\"", "#43474b", 3.0, 2.0, 0.42, 0.68),
        ("bronze-16", "Dark Bronze Metal Wall Panel 16\"", "#4a4038", 3.0, 1.0, 0.40, 0.72),
        ("galvalume-12", "Galvalume Corrugated Wall Panel 12\"", "#b2b6b9", 4.0, 3.0, 0.34, 0.80),
        ("zinc-16", "Quartz Zinc Architectural Cladding 16\"", "#8a8f94", 3.0, 0.0, 0.46, 0.74),
        ("corten-16", "Weathered Corten Steel Cladding 16\"", "#8c4a2e", 3.0, 0.0, 0.78, 0.35),
        ("copper-12", "Natural Copper Standing Panel 12\"", "#ad6a46", 4.0, 0.0, 0.32, 0.85),
        ("patina-12", "Verdigris Patinated Copper Panel 12\"", "#5f8c7d", 4.0, 0.0, 0.68, 0.45),
        ("white-16", "Architectural White Metal Cladding 16\"", "#ecebe6", 3.0, 2.0, 0.40, 0.45),
        ("silver-24", "Anodized Silver Wide Panel 24\"", "#c4c7ca", 2.0, 1.0, 0.34, 0.78),
    ] {
        reg.add(
            MatSpec::new(
                format!("sid-met-{slug}"),
                label,
                "Siding/Architectural Metal",
                color,
                "standing-seam",
                (48.0, 48.0),
                rough,
                metal,
                0.56,
            )
            .p_num("panels", panels)
            .p_num("ribs", ribs)
            .p_num("seam", 6.0),
        );
    }
}

// ---------------------------------------------------------------------------
// 8. Roofing (~165 materials)
// ---------------------------------------------------------------------------

fn add_roofing(reg: &mut MaterialRegistry<'_>) {
    // 8a. Architectural Dimensional Shingles & 3-Tab Shingles
    let shingle_tones: &[(&str, &str, &str, &[&str])] = &[
        ("onyx", "Onyx Black", "#2c2e31", &["#3c3f43", "#1e2022", "#474a4e"]),
        ("charcoal", "Estate Charcoal", "#424549", &["#565a5f", "#303236", "#64676b"]),
        ("pewter", "Pewter Gray", "#696e73", &["#7d8287", "#52565b", "#8a8e92"]),
        ("dove-gray", "Silver Birch Gray", "#8a8f93", &["#9ea3a7", "#6f7478", "#adb1b4"]),
        ("weathered-wood", "Weathered Wood", "#6d6358", &["#84786a", "#524a41", "#968a7b"]),
        ("driftwood", "Driftwood Blend", "#7b7369", &["#93897d", "#5e574f", "#a69c8e"]),
        ("barkwood", "Barkwood Brown", "#5a463a", &["#70594b", "#403128", "#826b5c"]),
        ("hickory", "Hickory Chestnut", "#6e4e3a", &["#87634c", "#4f3728", "#96725a"]),
        ("colonial-slate", "Colonial Slate", "#525860", &["#6a7079", "#3d4249", "#746d68"]),
        ("harbor-blue", "Harbor Blue", "#465868", &["#5a6e80", "#32414e", "#6a7c8c"]),
        ("hunter-green", "Hunter Forest Green", "#364b3e", &["#486051", "#25362c", "#586e60"]),
        ("terracotta", "Terracotta Clay", "#8c4a38", &["#a35c48", "#6b3628", "#b26e5a"]),
        ("desert-tan", "Desert Sand", "#a6947c", &["#bba990", "#85745f", "#c9b8a0"]),
        ("aged-copper", "Aged Copper Blend", "#7c5842", &["#966d54", "#5c3f2e", "#6a7b6c"]),
        ("sierra-gray", "Sierra Granite", "#5c5d5b", &["#727370", "#454644", "#86847d"]),
        ("burgundy-slate", "Heritage Burgundy", "#5c3b3d", &["#734c4e", "#43292b", "#825d5e"]),
    ];
    for &(slug, label, color, pal) in shingle_tones {
        // Dimensional architectural shingle
        reg.add(
            MatSpec::new(
                format!("rf-arch-{slug}"),
                format!("{label} Architectural Shingles"),
                "Roofing/Architectural Shingles",
                color,
                "shingles",
                (36.0, 40.0),
                0.94,
                0.0,
                0.72,
            )
            .p_list("palette", pal)
            .p_num("rows", 8.0)
            .p_num("tabs", 3.0)
            .p_num("variation", 0.12)
            .p_num("shadow", 0.58),
        );
        // Classic 3-Tab shingle
        reg.add(
            MatSpec::new(
                format!("rf-3tab-{slug}"),
                format!("{label} 3-Tab Shingles"),
                "Roofing/3-Tab Shingles",
                color,
                "shingles",
                (36.0, 40.0),
                0.92,
                0.0,
                0.56,
            )
            .p_list("palette", pal)
            .p_str("style", "3tab")
            .p_num("rows", 8.0)
            .p_num("tabs", 3.0)
            .p_num("variation", 0.07)
            .p_num("shadow", 0.45),
        );
    }

    // 8b. Standing Seam Metal Roofing (12" Narrow, 16" Standard, 16" Striated 2-Rib, 24" Wide)
    let metal_roofs: &[(&str, &str, &str, f64, f64)] = &[
        ("matte-black", "Matte Black", "#26282b", 0.44, 0.58),
        ("charcoal", "Charcoal Gray", "#42464a", 0.40, 0.62),
        ("galvalume", "Mill Galvalume", "#b5b9bc", 0.32, 0.82),
        ("dark-bronze", "Dark Bronze", "#463c34", 0.42, 0.65),
        ("forest-green", "Evergreen", "#2f4739", 0.42, 0.55),
        ("barn-red", "Colonial Barn Red", "#78312b", 0.44, 0.50),
        ("slate-blue", "Slate Blue", "#4e6272", 0.42, 0.56),
        ("ash-gray", "Ash Gray", "#8a8f94", 0.40, 0.62),
        ("warm-white", "Solar White", "#eceae4", 0.38, 0.40),
        ("champagne", "Champagne Metallic", "#c4b49a", 0.34, 0.75),
        ("copper-new", "Natural Standing-Seam Copper", "#ad6a46", 0.28, 0.88),
        ("copper-aged", "Verdigris Patinated Copper", "#5e8c7c", 0.68, 0.42),
        ("zinc-weath", "Pre-Weathered Zinc", "#7f858a", 0.48, 0.74),
        ("corten", "Weathered Corten Rust", "#8a4a2e", 0.80, 0.32),
    ];
    for &(slug, label, color, rough, metal) in metal_roofs {
        for &(prof_slug, prof_label, panels, ribs, seam) in &[
            ("12in", "12\" Narrow Seam", 4.0, 0.0, 5.5),
            ("16in-flat", "16\" Flat Pan Seam", 3.0, 0.0, 6.0),
            ("16in-rib", "16\" Double-Rib Striated", 3.0, 2.0, 6.0),
            ("24in", "24\" Wide Seam", 2.0, 1.0, 7.0),
        ] {
            reg.add(
                MatSpec::new(
                    format!("rf-ss-{slug}-{prof_slug}"),
                    format!("{label} {prof_label}"),
                    "Roofing/Standing Seam Metal",
                    color,
                    "standing-seam",
                    (48.0, 48.0),
                    rough,
                    metal,
                    0.62,
                )
                .p_num("panels", panels)
                .p_num("ribs", ribs)
                .p_num("seam", seam),
            );
        }
    }

    // 8c. Clay & Concrete Barrel Tile Roofing
    for &(slug, label, c1, c2, cols, rows, rough) in &[
        ("spanish-red", "Spanish Mission Terracotta", "#b45c3a", "#ca7e52", 6.0, 5.0, 0.74),
        ("tuscan-blend", "Tuscan Multi-Tone Clay Tile", "#a85c3e", "#c99666", 6.0, 5.0, 0.78),
        ("aged-terra", "Antiqued Weathered Clay Tile", "#98553b", "#7a5846", 6.0, 5.0, 0.86),
        ("california-buff", "California Buff Mission Tile", "#c99a6c", "#b2764c", 6.0, 5.0, 0.76),
        ("santa-barbara", "Santa Barbara Sun-Bleached Clay", "#cfa982", "#b87a56", 6.0, 5.0, 0.80),
        ("provincial-clay", "French Provincial Clay Tile", "#a64f38", "#844434", 8.0, 6.0, 0.76),
        ("espresso-tile", "Espresso Concrete S-Tile", "#4d3c32", "#634e41", 6.0, 5.0, 0.72),
        ("charcoal-tile", "Charcoal Concrete Barrel Tile", "#3f4246", "#54585c", 6.0, 5.0, 0.72),
        ("slate-tile", "Slate Gray Concrete S-Tile", "#646a70", "#7c8288", 6.0, 5.0, 0.74),
        ("emerald-glaze", "Glazed Emerald Spanish Tile", "#2a614e", "#3d7a64", 6.0, 5.0, 0.20),
        ("cobalt-glaze", "Glazed Cobalt Mediterranean Tile", "#2d5584", "#4670a0", 6.0, 5.0, 0.20),
        ("sandstone-tile", "Sandstone Concrete Barrel Tile", "#bfa88a", "#a68e70", 6.0, 5.0, 0.76),
        ("copper-clay", "Kiln-Flashed Copper Clay Tile", "#8f4e34", "#5c4a3d", 6.0, 5.0, 0.78),
        ("roman-pan", "Wide Roman Pan & Cover Tile", "#b86442", "#cca074", 4.0, 4.0, 0.76),
    ] {
        reg.add(
            MatSpec::new(
                format!("rf-bar-{slug}"),
                label,
                "Roofing/Clay & Concrete Tile",
                c1,
                "barrel-tile",
                (48.0, 48.0),
                rough,
                0.0,
                0.82,
            )
            .p_str("color2", c2)
            .p_num("cols", cols)
            .p_num("rows", rows)
            .p_num("variation", 0.14),
        );
    }

    // 8d. Natural & Composite Slate Roofing
    for &(slug, label, color, pal, cols, rows, rough) in &[
        ("vt-gray", "Vermont Unfading Gray Slate", "#5b6166", &["#50565b", "#646a70", "#565a60", "#4b5156"][..], 4.0, 8.0, 0.76),
        ("vt-green", "Vermont Weathering Green Slate", "#556158", &["#4c5950", "#616d62", "#6c6a5c", "#47534a"], 4.0, 8.0, 0.78),
        ("va-black", "Buckingham Virginia Black Slate", "#33363a", &["#2c2f33", "#3b3e42", "#26292c", "#42464a"], 4.0, 8.0, 0.72),
        ("pa-purple", "Pennsylvania Mottled Purple Slate", "#5c5258", &["#52484e", "#665c62", "#4b4e54", "#6b5f5c"], 4.0, 8.0, 0.78),
        ("welsh-blue", "Welsh Blue-Black Slate", "#3f4852", &["#37404a", "#48525d", "#333c45", "#4e5862"], 4.0, 8.0, 0.74),
        ("spanish-dark", "Spanish Charcoal Slate", "#3c3f42", &["#34373a", "#45484c", "#2f3235", "#4c5054"], 4.0, 8.0, 0.74),
        ("french-narrow", "French Chateau Narrow Slate", "#4a5056", &["#42484e", "#535960", "#3d4248", "#595f66"], 6.0, 10.0, 0.74),
        ("estate-multi", "Estate Multi-Color Blended Slate", "#5d5e5b", &["#4d5459", "#5c675d", "#6a5c5e", "#766958", "#474c50"], 4.0, 8.0, 0.80),
        ("autumn-blend", "Rustic Autumn Slate Blend", "#685e54", &["#565c60", "#7c6550", "#5b6458", "#88725a", "#4e5255"], 4.0, 8.0, 0.80),
        ("coastal-dove", "Coastal Dove Gray Slate", "#787f84", &["#6e757a", "#838a8f", "#666c71", "#8c9296"], 4.0, 8.0, 0.76),
        ("comp-black", "Composite Synthetic Slate Black", "#323538", &["#2e3134", "#383b3e", "#2b2e30"], 4.0, 8.0, 0.62),
        ("comp-weath", "Composite Synthetic Weathered Slate", "#646664", &["#5b5d5b", "#6e706d", "#555756"], 4.0, 8.0, 0.64),
    ] {
        reg.add(
            MatSpec::new(
                format!("rf-slt-{slug}"),
                label,
                "Roofing/Slate",
                color,
                "slate",
                (48.0, 48.0),
                rough,
                0.0,
                0.62,
            )
            .p_list("palette", pal)
            .p_num("cols", cols)
            .p_num("rows", rows)
            .p_num("variation", 0.14),
        );
    }

    // 8e. Wood Shake Roofing
    for &(slug, label, c1, c2, weath, rows) in &[
        ("cedar-fresh", "Hand-Split Western Red Cedar Shake", "#a67046", "#6f4526", 0.0, 7.0),
        ("cedar-aged", "Medium-Aged Cedar Roof Shake", "#8f6b4e", "#5c422e", 0.35, 7.0),
        ("cedar-silver", "Weathered Silver Cedar Roof Shake", "#8e887f", "#625d56", 0.80, 7.0),
        ("cedar-taper", "Taper-Sawn Red Cedar Shingle Roof", "#ad784d", "#784e2d", 0.05, 9.0),
        ("cedar-dark", "Dark Espresso Stained Cedar Shake", "#4e3b2f", "#2f221a", 0.0, 7.0),
        ("cypress-roof", "Heavy Cypress Roof Shake", "#b59164", "#7e5e39", 0.15, 7.0),
        ("driftwood-roof", "Coastal Driftwood Roof Shake", "#9a9286", "#6d665c", 0.65, 8.0),
        ("redwood-roof", "California Redwood Roof Shake", "#964e36", "#602d1d", 0.10, 7.0),
    ] {
        reg.add(
            MatSpec::new(
                format!("rf-shk-{slug}"),
                label,
                "Roofing/Wood Shake",
                c1,
                "cedar-shake",
                (48.0, 56.0),
                0.90,
                0.0,
                0.86,
            )
            .p_str("color2", c2)
            .p_num("rows", rows)
            .p_num("weathered", weath)
            .p_num("variation", 0.20)
            .p_num("gap", 3.0)
            .p_num("aspect", 0.78),
        );
    }

    // 8f. Flat Roof Membranes & Ballasted Systems
    for &(slug, label, color, tex, rough, bump) in &[
        ("tpo-white", "White TPO Single-Ply Membrane", "#eaeae5", "concrete", 0.56, 0.08),
        ("tpo-tan", "Tan TPO Single-Ply Membrane", "#d5cbb8", "concrete", 0.58, 0.08),
        ("epdm-black", "Black EPDM Rubber Roof Membrane", "#2f3133", "concrete", 0.76, 0.10),
        ("epdm-gray", "Gray EPDM Roof Membrane", "#7c8083", "concrete", 0.72, 0.10),
        ("modbit-gray", "Granulated Cap Sheet Gray", "#727578", "asphalt", 0.90, 0.35),
        ("modbit-tan", "Granulated Cap Sheet Tan", "#a49682", "asphalt", 0.90, 0.35),
        ("modbit-black", "Modified Bitumen Black", "#343638", "asphalt", 0.90, 0.38),
        ("bur-gravel", "Gravel-Ballasted Built-Up Roof", "#9a948a", "gravel", 0.95, 0.85),
    ] {
        let mut m = MatSpec::new(
            format!("rf-flat-{slug}"),
            label,
            "Roofing/Flat & Membrane",
            color,
            tex,
            (48.0, 48.0),
            rough,
            0.0,
            bump,
        );
        if tex == "concrete" {
            m = m.p_bool("joints", true).p_str("joint", shift_hex(color, 0.84, 0, 0, 0)).p_num("stain", 0.05).p_num("pits", 0.05);
        } else if tex == "asphalt" {
            m = m.p_str("aggregate", shift_hex(color, 1.35, 0, 0, 0)).p_num("density", 0.45);
        } else {
            m = m.p_list("palette", &["#a69f93", "#888278", "#beb7ac", "#746e66"]).p_num("cells", 64.0);
        }
        reg.add(m);
    }
}

// ---------------------------------------------------------------------------
// 9. Masonry & Brick (~160 materials)
// ---------------------------------------------------------------------------

fn add_masonry(reg: &mut MaterialRegistry<'_>) {
    // 9a. Regional Clay Brick across Modular (8"), Roman (12" thin), and Norman (12" std) formats
    let bricks: &[(&str, &str, &str, &str, &str, f64, f64)] = &[
        ("boston-red", "Boston Colonial Red Brick", "#974534", "#743123", "#c4bcb0", 0.14, 0.25),
        ("chicago-common", "Chicago Common Buff Brick", "#c29b78", "#9c6d4e", "#cfc7b9", 0.20, 0.35),
        ("savannah-old", "Old Savannah Tumbled Brick", "#a86b56", "#7a4c3e", "#d2c9ba", 0.22, 0.38),
        ("charleston-mix", "Charleston Multi-Blend Brick", "#9c5944", "#5c4238", "#c8bfb0", 0.24, 0.42),
        ("tudor-clinker", "English Tudor Clinker Brick", "#7c3c30", "#3f2622", "#b8b0a2", 0.24, 0.48),
        ("flemish-flash", "Flemish Kiln-Flashed Brick", "#8c4234", "#4d2f28", "#c2bab0", 0.20, 0.45),
        ("virginia-herit", "Virginia Heritage Clay Brick", "#9e4d3a", "#783828", "#cdc5b7", 0.15, 0.26),
        ("midwest-brown", "Midwest Wire-Cut Brown Brick", "#734e3e", "#4e3328", "#b4aca0", 0.14, 0.22),
        ("desert-adobe", "Southwest Adobe Tan Brick", "#bf956d", "#946d4c", "#d5cbb9", 0.16, 0.20),
        ("smoked-charcoal", "Smoked Charcoal Brick", "#48494c", "#2d2e30", "#7c7e80", 0.14, 0.30),
        ("ironspot", "Industrial Ironspot Brick", "#5c4842", "#352825", "#8a8680", 0.18, 0.40),
        ("limestone-cream", "Cream Limestone Brick", "#dbd0bc", "#bdb09a", "#cbc3b4", 0.10, 0.10),
        ("salmon-ant", "Antique Salmon Brick", "#b9735a", "#8e513e", "#d4cbbd", 0.18, 0.28),
        ("reclaimed-pale", "Reclaimed Pale Mill Brick", "#b89c86", "#8c705d", "#d8d1c4", 0.22, 0.34),
        ("dark-burgundy", "Oxblood Estate Brick", "#6b2e2c", "#451b1a", "#afa89e", 0.15, 0.32),
        ("warm-buff", "English Buff Clay Brick", "#c7ac84", "#9e835e", "#d6ceb8", 0.14, 0.18),
    ];
    for &(slug, label, c1, c2, joint, var, flash) in bricks {
        // Modular Running Bond (gray/buff mortar)
        reg.add(
            MatSpec::new(
                format!("msn-brk-{slug}-mod"),
                format!("{label} (Modular)"),
                "Masonry/Regional Clay Brick",
                c1,
                "brick",
                (32.0, 32.0),
                0.92,
                0.0,
                0.62,
            )
            .p_str("color2", c2)
            .p_str("joint", joint)
            .p_num("cols", 4.0)
            .p_num("courses", 12.0)
            .p_num("jointWidth", 5.0)
            .p_num("variation", var)
            .p_num("flash", flash),
        );
        // Modular with Dark Charcoal Mortar
        reg.add(
            MatSpec::new(
                format!("msn-brk-{slug}-dkm"),
                format!("{label} (Charcoal Mortar)"),
                "Masonry/Regional Clay Brick",
                c1,
                "brick",
                (32.0, 32.0),
                0.92,
                0.0,
                0.64,
            )
            .p_str("color2", c2)
            .p_str("joint", "#464749")
            .p_num("cols", 4.0)
            .p_num("courses", 12.0)
            .p_num("jointWidth", 5.0)
            .p_num("variation", var)
            .p_num("flash", flash),
        );
        // Roman Thin Elongated Brick (12" x 2")
        reg.add(
            MatSpec::new(
                format!("msn-brk-{slug}-roman"),
                format!("{label} (Roman Thin)"),
                "Masonry/Regional Clay Brick",
                c1,
                "brick",
                (36.0, 32.0),
                0.90,
                0.0,
                0.58,
            )
            .p_str("color2", c2)
            .p_str("joint", joint)
            .p_num("cols", 3.0)
            .p_num("courses", 16.0)
            .p_num("jointWidth", 4.4)
            .p_num("variation", var)
            .p_num("flash", flash),
        );
        // Norman Long Brick (12" x 2.67")
        reg.add(
            MatSpec::new(
                format!("msn-brk-{slug}-norman"),
                format!("{label} (Norman)"),
                "Masonry/Regional Clay Brick",
                c1,
                "brick",
                (36.0, 32.0),
                0.91,
                0.0,
                0.60,
            )
            .p_str("color2", c2)
            .p_str("joint", joint)
            .p_num("cols", 3.0)
            .p_num("courses", 12.0)
            .p_num("jointWidth", 4.8)
            .p_num("variation", var)
            .p_num("flash", flash),
        );
    }

    // 9b. Stacked & Glazed Contemporary Brick
    for &(slug, label, c1, c2, joint, courses, rough) in &[
        ("white-stack", "Mid-Century White Stacked Brick", "#ebe8e0", "#dad6cc", "#cbc7bd", 12.0, 0.86),
        ("buff-roman-stack", "Mid-Century Buff Roman Stack", "#cbb38f", "#b09670", "#d4cbb8", 16.0, 0.88),
        ("red-stack", "Modern Red Clay Stacked Brick", "#9b4b3a", "#7e392a", "#beb7aa", 12.0, 0.90),
        ("charcoal-stack", "Charcoal Architectural Stack Brick", "#434649", "#2e3032", "#353739", 12.0, 0.86),
        ("gray-wire-stack", "Silver Gray Wire-Cut Stack", "#9fa2a4", "#818588", "#797c7f", 16.0, 0.86),
        ("cream-glaze", "Glazed Cream Architectural Brick", "#efe8d8", "#e2d9c6", "#c4beb0", 12.0, 0.20),
        ("emerald-glaze", "Glazed Emerald Modern Brick", "#275848", "#1e4538", "#48524e", 12.0, 0.18),
        ("navy-glaze", "Glazed Navy Modern Brick", "#2a3c57", "#1e2c42", "#474f59", 12.0, 0.18),
        ("black-glaze", "Glazed Obsidian Brick", "#222325", "#18191b", "#2f3133", 12.0, 0.16),
        ("olive-glaze", "Glazed Olive Modern Brick", "#5c694a", "#475238", "#6c7065", 12.0, 0.20),
        ("cobalt-glaze", "Glazed Cobalt Architectural Brick", "#2f5785", "#224266", "#5a6875", 12.0, 0.18),
        ("terracotta-stack", "Terracotta Roman Stack Brick", "#b56446", "#924d34", "#c5b9a6", 16.0, 0.86),
    ] {
        reg.add(
            MatSpec::new(
                format!("msn-stk-{slug}"),
                label,
                "Masonry/Stacked & Contemporary Brick",
                c1,
                "brick",
                (36.0, 32.0),
                rough,
                0.0,
                if rough < 0.3 { 0.42 } else { 0.58 },
            )
            .p_str("color2", c2)
            .p_str("joint", joint)
            .p_str("bond", "stack")
            .p_num("cols", 3.0)
            .p_num("courses", courses)
            .p_num("jointWidth", 4.5)
            .p_num("variation", 0.08)
            .p_num("flash", 0.10),
        );
    }

    // 9c. Painted & Limewashed Brick
    for &(slug, label, color) in &[
        ("pure-white", "Painted Pure White Brick", "#f1f0eb"),
        ("warm-alabaster", "Painted Warm Alabaster Brick", "#ebe4d6"),
        ("cream", "Painted Antique Cream Brick", "#e4d9c3"),
        ("greige", "Painted Warm Greige Brick", "#c3bab0"),
        ("dove-gray", "Painted Dove Gray Brick", "#bdbec0"),
        ("pewter", "Painted Pewter Brick", "#82868a"),
        ("charcoal", "Painted Charcoal Brick", "#424548"),
        ("matte-black", "Painted Matte Black Brick", "#27292b"),
        ("sage", "Painted Sage Brick", "#8e9d8a"),
        ("navy", "Painted Deep Navy Brick", "#2c3c54"),
        ("blush", "Painted Terracotta Blush Brick", "#caa596"),
        ("olive", "Painted Heritage Olive Brick", "#667056"),
    ] {
        for &(bond_slug, bond_label, bond) in &[("run", "Running Bond", "running"), ("stack", "Stacked", "stack")] {
            reg.add(
                MatSpec::new(
                    format!("msn-pt-{slug}-{bond_slug}"),
                    format!("{label} ({bond_label})"),
                    "Masonry/Painted & Limewashed Brick",
                    color,
                    "brick",
                    (32.0, 32.0),
                    0.88,
                    0.0,
                    0.56,
                )
                .p_str("bond", bond)
                .p_bool("painted", true)
                .p_num("cols", 4.0)
                .p_num("courses", 12.0)
                .p_num("jointWidth", 4.8),
            );
        }
    }
    // Limewashed & German Smear Brick (heavy mortar wash over clay)
    for &(slug, label, c1, c2, joint) in &[
        ("german-smear", "German Smear Whitewashed Brick", "#ccb9aa", "#a87462", "#e8e3d9"),
        ("limewash-cream", "European Limewash Cream Brick", "#dfd7c8", "#c2aa96", "#ebe5da"),
        ("limewash-gray", "Chalky Gray Limewash Brick", "#c6c4be", "#99938b", "#dedcd6"),
        ("limewash-rose", "Antiqued Rose Limewash Brick", "#cfaea0", "#ab7060", "#e6ddd5"),
        ("limewash-buff", "Warm Buff Limewash Brick", "#d5c7b2", "#b3997c", "#e8e0d0"),
        ("limewash-charcoal", "Smoked Overgrouted Brick", "#6e6863", "#4c4642", "#9e988e"),
    ] {
        reg.add(
            MatSpec::new(
                format!("msn-lw-{slug}"),
                label,
                "Masonry/Painted & Limewashed Brick",
                c1,
                "brick",
                (32.0, 32.0),
                0.94,
                0.0,
                0.68,
            )
            .p_str("color2", c2)
            .p_str("joint", joint)
            .p_num("cols", 4.0)
            .p_num("courses", 12.0)
            .p_num("jointWidth", 8.5)
            .p_num("variation", 0.22)
            .p_num("flash", 0.25),
        );
    }

    // 9d. Concrete Masonry Units (CMU Block, Running & Stack, Smooth & Split-Face)
    let cmus: &[(&str, &str, &str, &str, &str)] = &[
        ("std-gray", "Standard Gray CMU", "#9e9f9d", "#8a8b89", "#787977"),
        ("arch-tan", "Architectural Tan CMU", "#c5b69e", "#b0a088", "#9a8d78"),
        ("warm-buff", "Limestone Buff CMU", "#d4c8b2", "#bfb39d", "#a89d8a"),
        ("charcoal", "Charcoal Architectural CMU", "#4c4f52", "#3b3e40", "#333638"),
        ("white-pt", "Painted White CMU", "#ecebe6", "#e4e3de", "#d4d3ce"),
        ("dove-pt", "Painted Dove Gray CMU", "#c2c4c5", "#b8babc", "#a8aaac"),
        ("terracotta", "Terracotta Pigmented CMU", "#a66c56", "#8d5845", "#7a584a"),
        ("olive-cmu", "Moss Pigmented CMU", "#7a8272", "#656d5e", "#5b6156"),
        ("obsidian", "Obsidian Split-Face CMU", "#343638", "#27292b", "#222426"),
        ("sandstone", "Sandstone Split-Face CMU", "#bfa88a", "#a68e70", "#96856e"),
    ];
    for &(slug, label, c1, c2, joint) in cmus {
        for &(bond_slug, bond_label, bond, jw, bump) in &[
            ("run", "8x16 Running", "running", 4.5, 0.56),
            ("stack", "8x16 Stacked", "stack", 4.2, 0.52),
            ("split", "8x16 Split-Face", "running", 5.5, 0.82),
        ] {
            reg.add(
                MatSpec::new(
                    format!("msn-cmu-{slug}-{bond_slug}"),
                    format!("{label} ({bond_label})"),
                    "Masonry/Concrete Block (CMU)",
                    c1,
                    "brick",
                    (48.0, 48.0),
                    0.94,
                    0.0,
                    bump,
                )
                .p_str("color2", c2)
                .p_str("joint", joint)
                .p_str("surface", "cmu")
                .p_str("bond", bond)
                .p_num("cols", 3.0)
                .p_num("courses", 6.0)
                .p_num("jointWidth", jw)
                .p_num("variation", if bond_slug == "split" { 0.14 } else { 0.08 })
                .p_num("flash", 0.0),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 10. Stone (~170 materials)
// ---------------------------------------------------------------------------

fn add_stone(reg: &mut MaterialRegistry<'_>) {
    // 10a. Regional Ashlar & Cut Stone (Honed Architectural, Dressed Classic, Rustic Pillowed)
    let ashlars: &[(&str, &str, &str, &str, &str, &[&str])] = &[
        ("indiana-lime", "Indiana Limestone", "#d5ccbc", "#beb4a2", "#ccc5b6", &["#d9d0c0", "#cbc2b2", "#dfd7c8", "#c2b8a6"]),
        ("cotswold-honey", "Cotswold Honey Limestone", "#cfb88e", "#b59d72", "#d4c7ac", &["#d4be94", "#c4ab7e", "#dcc9a3", "#b89f74"]),
        ("burgundy-french", "French Burgundy Limestone", "#dfd5c3", "#c8bca6", "#d8d0c0", &["#e3dac9", "#d4c8b4", "#ebe2d2", "#cabda8"]),
        ("austin-cream", "Texas Austin Cream Stone", "#e4dac6", "#cec2aa", "#ddd5c4", &["#e8dfc9", "#dad0ba", "#efe8d8", "#d0c4ad"]),
        ("pa-bluestone", "Pennsylvania Bluestone", "#6e7a82", "#58636b", "#92989c", &["#6a767e", "#7a848c", "#5d6870", "#767b78"]),
        ("colorado-buff", "Colorado Buff Sandstone", "#cbb28e", "#ae946e", "#cfc4b2", &["#d0b894", "#be9f78", "#d8c4a3", "#b09674"]),
        ("sedona-red", "Sedona Red Sandstone", "#b56a4c", "#8e4e36", "#c4a896", &["#bc7052", "#a25a3e", "#c68264", "#914f38"]),
        ("brownstone", "Urban Heritage Brownstone", "#7c5646", "#5e3f32", "#8e7f74", &["#825b4b", "#6e4b3c", "#8c6554", "#624336"]),
        ("tuscan-trav", "Tuscan Travertine Ashlar", "#d9c8ac", "#bfa989", "#d2c7b4", &["#dfd0b4", "#ccb798", "#e5d8c0", "#bfa988"]),
        ("basalt-dark", "Charcoal Basalt Ashlar", "#464a4e", "#35383b", "#5c6064", &["#45494d", "#515559", "#3c4044", "#585c60"]),
        ("silver-granite", "Silver Granite Ashlar", "#a6a9ab", "#888c8f", "#b8babc", &["#aaadaf", "#95999c", "#b6b9bb", "#8c9093"]),
        ("quartzite-warm", "Warm Quartzite Ashlar", "#b8ab98", "#998c7a", "#c4bcb0", &["#beb19e", "#a89b88", "#c8bcb0", "#9c8f7e"]),
        ("english-bath", "English Bath Oolitic Stone", "#d6c5a3", "#bfa984", "#d6cbb4", &["#dccca9", "#cab792", "#e2d4b4", "#bfa985"]),
        ("nordic-gray", "Nordic Architectural Stone", "#9a9e9e", "#7d8282", "#b0b4b4", &["#9fa3a3", "#8a8e8e", "#abb0b0", "#808484"]),
    ];
    for &(slug, label, c1, c2, joint, pal) in ashlars {
        for &(cut_slug, cut_label, courses, aspect, jw, rough_p, pillow, bump) in &[
            ("honed", "Smooth Cut Ashlar", 6.0, 2.4, 3.0, 0.35, 0.15, 0.42),
            ("dressed", "Dressed Course Ashlar", 8.0, 2.2, 5.5, 0.85, 0.50, 0.68),
            ("rustic", "Rustic Pillowed Ashlar", 7.0, 1.9, 8.0, 1.25, 0.85, 0.88),
        ] {
            reg.add(
                MatSpec::new(
                    format!("stn-ash-{slug}-{cut_slug}"),
                    format!("{label} ({cut_label})"),
                    "Stone/Ashlar & Cut Stone",
                    c1,
                    "ashlar",
                    (72.0, 72.0),
                    0.90,
                    0.0,
                    bump,
                )
                .p_str("color2", c2)
                .p_str("joint", joint)
                .p_list("palette", pal)
                .p_num("courses", courses)
                .p_num("aspect", aspect)
                .p_num("heightVar", 0.35)
                .p_num("widthVar", 0.45)
                .p_num("jointWidth", jw)
                .p_num("rough", rough_p)
                .p_num("pillow", pillow)
                .p_num("variation", 0.12),
            );
        }
    }

    // 10b. Dry-Stack Ledgestone & Stacked Stone
    let ledges: &[(&str, &str, &str, &str, &[&str])] = &[
        ("arctic-white", "Arctic White Quartzite", "#e4e3df", "#6c6e70", &["#ecebe7", "#d8d7d2", "#f2f1ed", "#cac9c4", "#deddd8"]),
        ("silver-mist", "Silver Mist Quartzite", "#a8acb0", "#3a3d40", &["#b4b8bc", "#969a9e", "#c2c6ca", "#83888c", "#aeb2b6"]),
        ("charcoal-slate", "Charcoal Stacked Slate", "#464a4e", "#1e2022", &["#44484c", "#54585c", "#383c40", "#5e6266", "#4c5054"]),
        ("rust-gold", "Rust & Gold Quartzite", "#967d62", "#2c251e", &["#a6845c", "#7c6a58", "#b4966e", "#635a52", "#9e734e"]),
        ("mountain-creek", "Mountain Creek Blend", "#8e8579", "#2a2723", &["#9a9082", "#7c756c", "#a89d8d", "#6d665e", "#94806c"]),
        ("coastal-lime", "Coastal Limestone Ledge", "#cec4b2", "#524d45", &["#d8cebc", "#c2b8a6", "#e0d7c6", "#b2a896", "#ccc2b0"]),
        ("desert-sand", "Desert Sandstone Ledge", "#bfa282", "#473b2f", &["#caa987", "#b09070", "#d4b898", "#9c7d5e", "#c4a686"]),
        ("appalachian", "Appalachian Gray Ledge", "#7d7f80", "#292a2b", &["#87898a", "#6e7173", "#949698", "#5f6264", "#82817e"]),
        ("autumn-blend", "Warm Autumn Stacked Stone", "#927c68", "#2d2620", &["#9e7d62", "#7a7670", "#b29270", "#6c5c4e", "#8c8274"]),
        ("midnight-basalt", "Midnight Basalt Ledge", "#323538", "#16181a", &["#323538", "#3e4246", "#282b2e", "#464a4e", "#383c40"]),
        ("ivory-trav", "Ivory Travertine Ledge", "#ddd1bc", "#645c50", &["#e4d8c4", "#d0c2ab", "#ebe0ce", "#c2b39b", "#dacdb7"]),
        ("river-slate", "River Slate Stacked Stone", "#626a70", "#222629", &["#646d74", "#545c62", "#747d84", "#4b5258", "#6b706e"]),
        ("cedar-ochre", "Ochre Canyon Ledge", "#a6855c", "#362b1f", &["#b49062", "#94744e", "#c2a072", "#7e6446", "#aa8960"]),
        ("glacial-gray", "Glacial Blue-Gray Ledge", "#7c8892", "#2c3136", &["#84909a", "#6d7882", "#929ea8", "#5f6972", "#7e8a94"]),
    ];
    for &(slug, label, color, joint, pal) in ledges {
        for &(scale_slug, scale_label, courses, aspect, jw, tile_sz) in &[
            ("fine", "Narrow Fireplace Ledge", 24.0, 7.5, 2.5, 36.0),
            ("std", "Standard Dry-Stack Ledge", 18.0, 6.5, 3.0, 48.0),
            ("heavy", "Heavy Exterior Ledge", 12.0, 5.2, 4.0, 54.0),
        ] {
            reg.add(
                MatSpec::new(
                    format!("stn-ldg-{slug}-{scale_slug}"),
                    format!("{label} ({scale_label})"),
                    "Stone/Ledgestone & Stacked",
                    color,
                    "ledgestone",
                    (tile_sz, tile_sz),
                    0.90,
                    0.0,
                    1.0,
                )
                .p_str("joint", joint)
                .p_list("palette", pal)
                .p_num("courses", courses)
                .p_num("aspect", aspect)
                .p_num("jointWidth", jw),
            );
        }
    }

    // 10c. Regional Fieldstone & Country Rubble
    let fields: &[(&str, &str, &str, &str, &[&str])] = &[
        ("new-england", "New England Fieldstone", "#989288", "#c2bbb0", &["#9a948a", "#807a72", "#aba498", "#6d6963", "#a2907c"]),
        ("hudson-granite", "Hudson Valley Granite Rubble", "#888a8c", "#babbb8", &["#8d9092", "#737679", "#9ea1a3", "#64676a", "#8a857e"]),
        ("pa-mossy", "Pennsylvania Mossy Fieldstone", "#88867a", "#b8b4a6", &["#8a887a", "#727868", "#9c9684", "#686a62", "#94846c"]),
        ("cotswold-rubble", "Cotswold Country Rubble", "#c8b38c", "#d6cbb4", &["#cfb992", "#baa27a", "#d9c6a0", "#ad9670", "#c4ae86"]),
        ("tuscan-farm", "Tuscan Farmhouse Rubble", "#bfa98c", "#d5cbb8", &["#c6b092", "#ab9478", "#d2be9f", "#988268", "#ba9e7c"]),
        ("montana-river", "Montana River Rock", "#8a847c", "#bab4aa", &["#8e8880", "#76716a", "#a49c92", "#62605c", "#98826e", "#7a8286"]),
        ("pnw-basalt", "Pacific Northwest Basalt Rubble", "#565a5e", "#8e9296", &["#565a5e", "#464a4e", "#666b70", "#3d4144", "#5f6264"]),
        ("rocky-cobble", "Rocky Mountain Creek Cobble", "#928678", "#c2b8aa", &["#9a8b7a", "#7e746a", "#ac9c88", "#6c645c", "#a0866a"]),
        ("carolina-creek", "Carolina Creek Stone", "#9e8e7a", "#c8bfb0", &["#a69580", "#8a7a68", "#b4a48e", "#766a5c", "#9e8468"]),
        ("provencal", "Provencal White Limestone Rubble", "#d6cebe", "#e2dcd0", &["#dcd4c4", "#c8bfae", "#e4ddd0", "#bab0a0", "#d2c9b8"]),
        ("whitewash-rubble", "Whitewashed Country Stone", "#dbd6cc", "#e6e2da", &["#dfdacf", "#cfc9be", "#e6e2da", "#c4beb2", "#d8d2c6"]),
        ("hill-country", "Texas Hill Country Limestone", "#d8cca8", "#e0d8c6", &["#dfd4b4", "#ccc0a0", "#e6dcc0", "#bfb292", "#d4c8a6"]),
        ("sedona-rubble", "Red Rock Canyon Rubble", "#ae6c50", "#c8b4a4", &["#b87456", "#98583e", "#c48466", "#844b36", "#a8684c"]),
        ("irish-gray", "Irish Coastal Gray Stone", "#7c8286", "#aeb4b6", &["#82888c", "#6c7276", "#92989c", "#5e6468", "#7c8080"]),
    ];
    for &(slug, label, color, joint, pal) in fields {
        for &(style_slug, style_label, cells, jw, pillow, stretch, tile_sz) in &[
            ("drystack", "Tight Dry-Stack", 6.0, 4.0, 0.85, 1.35, 54.0),
            ("mortared", "Standard Mortared", 6.0, 9.5, 0.78, 1.25, 60.0),
            ("overgrout", "Wide Overgrouted Country", 5.0, 15.0, 0.65, 1.20, 64.0),
        ] {
            reg.add(
                MatSpec::new(
                    format!("stn-fld-{slug}-{style_slug}"),
                    format!("{label} ({style_label})"),
                    "Stone/Fieldstone & Rubble",
                    color,
                    "fieldstone",
                    (tile_sz, tile_sz),
                    0.92,
                    0.0,
                    0.84,
                )
                .p_str("joint", if style_slug == "drystack" { "#353330" } else { joint })
                .p_list("palette", pal)
                .p_num("cells", cells)
                .p_num("stretch", stretch)
                .p_num("jointWidth", jw)
                .p_num("pillow", pillow)
                .p_num("variation", 0.14),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 11. Concrete, Paving & Decking (~170 materials)
// ---------------------------------------------------------------------------

fn add_concrete_paving_decking(reg: &mut MaterialRegistry<'_>) {
    // 11a. Architectural, Polished, Stained & Control-Joint Concrete
    let conc_tones: &[(&str, &str, &str, &str)] = &[
        ("nat-gray", "Natural Concrete", "#b8b5ad", "#706e68"),
        ("arch-light", "Architectural White Concrete", "#dad7cf", "#98968f"),
        ("warm-bone", "Warm Bone Concrete", "#d6cec0", "#8e877c"),
        ("warm-putty", "Putty Concrete", "#aba498", "#6d6860"),
        ("pewter", "Pewter Industrial Concrete", "#86898c", "#525558"),
        ("charcoal", "Charcoal Concrete", "#4c4f52", "#2c2e30"),
        ("amber-stain", "Acid-Stained Amber Concrete", "#a87d52", "#684c30"),
        ("terra-stain", "Acid-Stained Terracotta Concrete", "#a6644c", "#663c2c"),
        ("slate-stain", "Acid-Stained Slate Blue Concrete", "#687a86", "#414e56"),
        ("moss-stain", "Acid-Stained Moss Concrete", "#74806c", "#495243"),
        ("espresso-stain", "Acid-Stained Espresso Concrete", "#59483c", "#342922"),
        ("sandstone", "Desert Sandstone Concrete", "#c6b396", "#82745e"),
    ];
    for &(slug, label, color, joint) in conc_tones {
        for &(fin_slug, fin_label, rough, pits, stain, joints, bump, tile_sz) in &[
            ("cast", "Cast-in-Place Matte", 0.90, 0.65, 0.12, false, 0.36, 60.0),
            ("polished", "Polished Interior", 0.18, 0.15, 0.16, false, 0.08, 60.0),
            ("slab", "Control-Joint Slab", 0.86, 0.45, 0.10, true, 0.32, 72.0),
        ] {
            reg.add(
                MatSpec::new(
                    format!("cnc-{slug}-{fin_slug}"),
                    format!("{label} ({fin_label})"),
                    "Concrete & Paving/Architectural Concrete",
                    color,
                    "concrete",
                    (tile_sz, tile_sz),
                    rough,
                    0.0,
                    bump,
                )
                .p_str("joint", joint)
                .p_bool("joints", joints)
                .p_num("stain", stain)
                .p_num("pits", pits)
                .p_num("broom", 0.0),
            );
        }
    }

    // 11b. Broom-Finish Sidewalk, Driveway & Pool Deck Concrete
    for &(slug, label, color, joint, joints, broom_amt, tile_sz) in &[
        ("sidewalk", "Standard Broom-Finish Sidewalk", "#c2beb5", "#7a7770", true, 1.0, 60.0),
        ("driveway", "Heavy Broom Driveway Slab", "#b6b2a9", "#6e6b65", true, 1.3, 96.0),
        ("pool-cream", "Cool-Deck Pool Concrete Cream", "#e5dcc9", "#afa796", true, 0.75, 48.0),
        ("pool-sand", "Cool-Deck Pool Concrete Sand", "#d8c9b0", "#a29682", true, 0.80, 48.0),
        ("pool-ivory", "Cool-Deck Pool Concrete Ivory", "#ece6d8", "#bab4a6", false, 0.70, 48.0),
        ("patio-buff", "Warm Buff Broom Patio", "#cbbda6", "#8c816f", true, 0.95, 60.0),
        ("patio-gray", "Light Gray Broom Patio", "#c9cac8", "#828482", true, 0.90, 60.0),
        ("charcoal-broom", "Charcoal Broom Driveway", "#5a5d60", "#383a3c", true, 1.10, 72.0),
        ("terracotta-broom", "Terracotta Tinted Broom Patio", "#b37c62", "#78513e", true, 0.95, 60.0),
        ("seamless-gray", "Seamless Fine-Broom Concrete", "#bcb9b1", "#78756e", false, 0.85, 60.0),
        ("salt-finish", "Salt-Finish Pool Deck Concrete", "#d2c8b8", "#968e80", true, 0.45, 48.0),
        ("garage-apron", "Heavy Swept Garage Apron", "#a8a59e", "#66645e", true, 1.35, 72.0),
    ] {
        reg.add(
            MatSpec::new(
                format!("cnc-brm-{slug}"),
                label,
                "Concrete & Paving/Broom & Exterior Slab",
                color,
                "broom",
                (tile_sz, tile_sz),
                0.94,
                0.0,
                0.44,
            )
            .p_str("joint", joint)
            .p_bool("joints", joints)
            .p_num("stain", 0.08)
            .p_num("pits", 0.45)
            .p_num("broom", broom_amt),
        );
    }

    // 11c. Pavers across ALL 5 patterns (herringbone, basket, running, stack, random)
    let paver_bases: &[(&str, &str, &str, &str, &str, &[&str])] = &[
        ("clay-red", "Heritage Clay Brick Pavers", "#9e513c", "#c8bdab", "terracotta", &["#a65640", "#8d4432", "#b2644a", "#7d3d2d"]),
        ("clay-tan", "Autumn Blend Clay Pavers", "#b07b56", "#cdc2b0", "terracotta", &["#b8825c", "#9c6644", "#c4946c", "#8a5a3e"]),
        ("conc-gray", "Pewter Concrete Pavers", "#8e9192", "#b4b6b5", "concrete", &["#949798", "#7e8284", "#a2a5a6", "#74787a"]),
        ("conc-charcoal", "Charcoal Architectural Pavers", "#4c4f52", "#6e7174", "concrete", &["#4e5154", "#404346", "#5a5d60", "#383b3e"]),
        ("conc-sand", "Desert Sand Concrete Pavers", "#c9ba9e", "#d4cab8", "concrete", &["#d0c1a5", "#bca98b", "#d8cab0", "#ae9c80"]),
        ("bluestone", "Bluestone Courtyard Pavers", "#6c7880", "#9ea4a8", "slate", &["#6a767e", "#78848c", "#5d6870", "#767c7c"]),
        ("travertine", "Ivory Travertine Pool Pavers", "#dfd3be", "#cbc0ab", "travertine", &["#e4d9c4", "#d2c4ac", "#ebe1ce", "#c6b79f"]),
        ("granite", "Granite Cobble Pavers", "#94928e", "#bab8b2", "stone", &["#9a9894", "#82807c", "#a8a6a0", "#757470"]),
        ("tuscan-terra", "Tuscan Terracotta Courtyard Pavers", "#ba6b48", "#cfc3b0", "terracotta", &["#c2724e", "#a65b3c", "#cc825e", "#944f34"]),
        ("slate-multi", "Multicolor Slate Pavers", "#6b655c", "#8e887e", "slate", &["#5d6468", "#7d6450", "#58625a", "#8a745c"]),
    ];
    for &(slug, label, color, joint, surf, pal) in paver_bases {
        for &(pat_slug, pat_label, pat, rows, cols, tile) in &[
            ("hb", "Herringbone", "herringbone", 8.0, 4.0, (45.25, 45.25)),
            ("bsk", "Basket Weave", "basket", 4.0, 4.0, (36.0, 36.0)),
            ("run", "Running Bond", "running", 8.0, 4.0, (36.0, 36.0)),
            ("stk", "Modern Stack", "stack", 6.0, 3.0, (48.0, 48.0)),
            ("rnd", "Random Ashlar", "random", 6.0, 4.0, (60.0, 60.0)),
        ] {
            reg.add(
                MatSpec::new(
                    format!("pvr-{slug}-{pat_slug}"),
                    format!("{label} ({pat_label})"),
                    "Concrete & Paving/Pavers",
                    color,
                    "pavers",
                    tile,
                    0.88,
                    0.0,
                    0.62,
                )
                .p_str("joint", joint)
                .p_str("surface", surf)
                .p_str("pattern", pat)
                .p_list("palette", pal)
                .p_num("rows", rows)
                .p_num("cols", cols)
                .p_num("jointWidth", 3.6)
                .p_num("variation", 0.13),
            );
        }
    }

    // 11d. Asphalt & Stone Flagstone/Cobblestone Paving
    for &(slug, label, color, agg, dens, rough) in &[
        ("fresh", "Fresh Sealcoated Asphalt", "#2b2c2e", "#5c5e60", 0.16, 0.80),
        ("std", "Standard Driveway Asphalt", "#3e4042", "#8e908e", 0.32, 0.90),
        ("weathered", "Weathered Gray Asphalt", "#64676a", "#a8aaa8", 0.48, 0.94),
        ("chip-tan", "Rural Tan Chip-Seal Paving", "#9c8d78", "#cabda8", 0.56, 0.96),
        ("chip-red", "Red Aggregate Chip-Seal Paving", "#7e5548", "#b48474", 0.54, 0.96),
        ("porous", "Porous Permeable Asphalt", "#383a3d", "#747678", 0.44, 0.95),
    ] {
        reg.add(
            MatSpec::new(
                format!("asp-{slug}"),
                label,
                "Concrete & Paving/Asphalt & Stone Paving",
                color,
                "asphalt",
                (48.0, 48.0),
                rough,
                0.0,
                0.44,
            )
            .p_str("aggregate", agg)
            .p_num("density", dens),
        );
    }

    for &(slug, label, color, joint, pal, cells, jw) in &[
        ("az-flag", "Arizona Desert Flagstone Patio", "#c49c78", "#d2c6b4", &["#cc9e74", "#b48864", "#d6ae86", "#a47a58"][..], 5.0, 8.0),
        ("pa-flag", "Pennsylvania Bluestone Flagstone", "#6a767e", "#9ea4a8", &["#68747c", "#78828a", "#5c676e", "#767a78"], 5.0, 7.5),
        ("trav-flag", "Tumbled Travertine Flagstone", "#ddd0b8", "#c8bda8", &["#e2d6bf", "#cfc0a6", "#e8dec9", "#c2b298"], 5.0, 7.0),
        ("euro-cobble", "European Granite Cobblestone", "#7d7c78", "#a8a59e", &["#82817d", "#6c6b68", "#92908b", "#5e5d5a"], 11.0, 7.0),
        ("porphyry-cobble", "Porphyry Red-Gray Cobblestone", "#7c6864", "#a89e96", &["#856b64", "#6e6868", "#947870", "#5e5656"], 10.0, 7.0),
        ("slate-flag", "Rustic Slate Flagstone Walkway", "#5b6064", "#8a8d8e", &["#565c60", "#686c6e", "#4d5256", "#6c655c"], 5.0, 8.5),
        ("flag-grass", "Stepping Flagstone with Turf Joints", "#9a948a", "#587d3c", &["#a29c90", "#8a847a", "#b0a89c", "#7c776e"], 4.0, 16.0),
        ("flag-gravel", "Flagstone with Pea Gravel Joints", "#a49c8e", "#c4bbb0", &["#aca496", "#948c80", "#b8b0a2", "#867f74"], 4.0, 14.0),
    ] {
        reg.add(
            MatSpec::new(
                format!("pav-stn-{slug}"),
                label,
                "Concrete & Paving/Asphalt & Stone Paving",
                color,
                "fieldstone",
                (60.0, 60.0),
                0.88,
                0.0,
                0.76,
            )
            .p_str("joint", joint)
            .p_list("palette", pal)
            .p_num("cells", cells)
            .p_num("stretch", 1.1)
            .p_num("jointWidth", jw)
            .p_num("pillow", 0.55)
            .p_num("variation", 0.12),
        );
    }

    // 11e. Exterior Decking (Natural Wood & Composite)
    for &(slug, label, color, grain, rough) in &[
        ("cedar-fresh", "Western Red Cedar Decking (Fresh)", "#ad7348", "#764827", 0.80),
        ("cedar-weath", "Western Red Cedar Decking (Weathered)", "#948b7f", "#686056", 0.88),
        ("redwood", "California Redwood Decking", "#9a4e36", "#642d1c", 0.80),
        ("ipe-oiled", "Brazilian Ipe Decking (Oiled)", "#6d4830", "#422818", 0.56),
        ("ipe-weath", "Brazilian Ipe Decking (Silvered)", "#8c847a", "#5e5850", 0.84),
        ("cumaru", "Brazilian Cumaru Decking", "#9c683d", "#664022", 0.62),
        ("mahogany", "Philippine Mahogany Decking", "#844832", "#522819", 0.66),
        ("pt-new", "Pressure-Treated Pine Decking (New)", "#b5a074", "#84724c", 0.84),
        ("pt-aged", "Pressure-Treated Decking (Aged)", "#988e7c", "#6c6456", 0.88),
        ("thermo-ash", "Thermally Modified Ash Decking", "#78573d", "#4c3523", 0.72),
        ("cypress", "Bald Cypress Decking", "#b89668", "#82633d", 0.78),
        ("teak-marine", "Marine Teak Decking", "#9d6e40", "#664322", 0.54),
    ] {
        reg.add(
            MatSpec::new(
                format!("dck-wd-{slug}"),
                label,
                "Decking/Natural Wood",
                color,
                "wood-planks",
                (66.0, 66.0),
                rough,
                0.0,
                0.42,
            )
            .p_str("color2", grain)
            .p_str("joint", "#221f1c")
            .p_num("rows", 12.0)
            .p_num("rings", 48.0)
            .p_num("boards", 0.8)
            .p_num("variation", 0.14)
            .p_num("jointWidth", 3.6)
            .p_num("bevel", 2.0)
            .p_num("figure", 1.3)
            .p_num("cathedral", 0.3),
        );
    }

    for &(slug, label, color, grain) in &[
        ("driftwood", "Driftwood Gray Composite Decking", "#96918a", "#6e6962"),
        ("warm-cedar", "Warm Cedar Composite Decking", "#a66d46", "#74482b"),
        ("espresso", "Espresso Composite Decking", "#4c3b31", "#2e221b"),
        ("coastal-slate", "Coastal Slate Composite Decking", "#687076", "#495055"),
        ("honey-teak", "Honey Teak Composite Decking", "#b58652", "#835c32"),
        ("charcoal", "Charcoal Composite Decking", "#424548", "#2b2d30"),
        ("mahogany", "Mahogany Composite Decking", "#784232", "#4e281d"),
        ("sand-beach", "Beachwood Sand Composite Decking", "#c4b299", "#988770"),
        ("weathered-oak", "Weathered Oak Composite Decking", "#8b7f70", "#61574b"),
        ("island-mist", "Island Mist Silver Composite Decking", "#adb0b2", "#838689"),
        ("walnut-comp", "Roasted Walnut Composite Decking", "#644b3a", "#3f2e22"),
        ("redwood-comp", "Spiced Redwood Composite Decking", "#8c4a36", "#5e2f20"),
    ] {
        reg.add(
            MatSpec::new(
                format!("dck-cmp-{slug}"),
                label,
                "Decking/Composite",
                color,
                "wood-planks",
                (66.0, 66.0),
                0.66,
                0.0,
                0.34,
            )
            .p_str("color2", grain)
            .p_str("joint", "#1e1d1b")
            .p_num("rows", 12.0)
            .p_num("rings", 44.0)
            .p_num("boards", 0.5)
            .p_num("variation", 0.06)
            .p_num("jointWidth", 3.4)
            .p_num("bevel", 1.8)
            .p_num("figure", 1.15)
            .p_num("cathedral", 0.15),
        );
    }
}

// ---------------------------------------------------------------------------
// 12. Metal (~105 materials)
// ---------------------------------------------------------------------------

fn add_metals(reg: &mut MaterialRegistry<'_>) {
    // 12a. Brushed & Satin Architectural Metals (Fine Satin vs Coarse Brushed)
    let brushed_metals: &[(&str, &str, &str, f64, f64)] = &[
        ("stainless", "Stainless Steel", "#c2c5c8", 0.28, 0.88),
        ("nickel", "Brushed Nickel", "#b9b3a8", 0.32, 0.84),
        ("satin-brass", "Satin Brass", "#cca95a", 0.28, 0.86),
        ("champagne-bronze", "Champagne Bronze", "#bfa782", 0.34, 0.82),
        ("antique-brass", "Antique Aged Brass", "#9c8048", 0.44, 0.78),
        ("copper", "Brushed Architectural Copper", "#bd744c", 0.28, 0.88),
        ("aged-copper", "Statuary Aged Copper", "#7a4e3a", 0.48, 0.72),
        ("oil-bronze", "Oil-Rubbed Bronze", "#3d332c", 0.46, 0.72),
        ("blackened-steel", "Blackened Architectural Steel", "#2e3033", 0.42, 0.76),
        ("gunmetal", "Brushed Gunmetal", "#52565c", 0.34, 0.82),
        ("pewter", "Satin Pewter", "#96989a", 0.42, 0.78),
        ("titanium", "Brushed Titanium", "#8b8e90", 0.32, 0.84),
        ("anod-clear", "Clear Anodized Aluminum", "#cfd2d5", 0.30, 0.84),
        ("anod-black", "Black Anodized Aluminum", "#26282b", 0.36, 0.74),
        ("anod-bronze", "Dark Bronze Anodized Aluminum", "#494038", 0.38, 0.76),
        ("anod-champ", "Champagne Anodized Aluminum", "#c8bca4", 0.34, 0.80),
        ("chrome-satin", "Satin Chrome", "#d6d9dc", 0.18, 0.92),
        ("rose-gold", "Brushed Rose Gold", "#cca08e", 0.26, 0.86),
        ("zinc", "Brushed Architectural Zinc", "#8e9499", 0.44, 0.76),
        ("corten", "Weathered Corten Steel", "#8f4c2f", 0.82, 0.30),
        ("cast-iron", "Matte Cast Iron", "#3a3c3e", 0.68, 0.56),
        ("gold-leaf", "Brushed Warm Gold", "#d4b054", 0.22, 0.90),
    ];
    for &(slug, label, color, rough, metal) in brushed_metals {
        for &(grain_slug, grain_label, streak, tile_sz, d_rough, bump) in &[
            ("fine", "Fine Satin", 0.06, 12.0, 0.0, 0.04),
            ("coarse", "Coarse Directional", 0.18, 16.0, 0.08, 0.12),
            ("vert", "Vertical Brushed", 0.12, 12.0, 0.04, 0.08),
        ] {
            let mut m = MatSpec::new(
                format!("met-br-{slug}-{grain_slug}"),
                format!("{label} ({grain_label})"),
                "Metal/Brushed & Satin",
                color,
                "brushed",
                (tile_sz, tile_sz),
                (rough + d_rough).min(0.95),
                metal,
                bump,
            )
            .p_num("streak", streak);
            if grain_slug == "vert" {
                m = m.angle(90.0);
            }
            reg.add(m);
        }
    }

    // 12b. Galvanized, Spangled, Patinated & Hammered Metals
    let spangles: &[(&str, &str, &str, f64, f64, f64, f64)] = &[
        ("galv-bright", "Bright Hot-Dip Galvanized Steel", "#b8bcc0", 9.0, 0.07, 0.36, 0.82),
        ("galv-aged", "Weathered Matte Galvanized Steel", "#94989c", 11.0, 0.05, 0.58, 0.66),
        ("galvalume", "Architectural Galvalume Sheet", "#b0b4b8", 14.0, 0.06, 0.38, 0.80),
        ("zinc-quartz", "Pre-Weathered Quartz Zinc", "#8d9398", 12.0, 0.06, 0.52, 0.72),
        ("zinc-anthra", "Anthracite Architectural Zinc", "#4d5257", 12.0, 0.06, 0.50, 0.70),
        ("zinc-nat", "Natural Mill Zinc Sheet", "#a5abb0", 10.0, 0.07, 0.42, 0.78),
        ("tin-silver", "Hammered Silver Tin Ceiling", "#c6c9cc", 16.0, 0.09, 0.32, 0.84),
        ("tin-brass", "Hammered Antique Brass Tin", "#a6894e", 16.0, 0.10, 0.38, 0.78),
        ("tin-copper", "Hammered Copper Sheet", "#b8704a", 15.0, 0.10, 0.34, 0.82),
        ("tin-white", "Whitewashed Pressed Tin", "#e6e3da", 16.0, 0.08, 0.56, 0.25),
        ("pewter-ham", "Hammered Artisan Pewter", "#8d9092", 14.0, 0.09, 0.46, 0.74),
        ("verdigris", "Verdigris Patinated Copper", "#5c8c7c", 11.0, 0.11, 0.74, 0.38),
        ("bronze-ham", "Hammered Dark Bronze", "#4a3e35", 14.0, 0.10, 0.48, 0.70),
        ("lead-coated", "Lead-Coated Copper Sheet", "#7a7e82", 10.0, 0.06, 0.62, 0.64),
        ("stainless-ham", "Hammered Stainless Steel", "#bfc3c6", 15.0, 0.09, 0.30, 0.86),
        ("black-iron", "Forged Hammered Black Iron", "#323436", 14.0, 0.10, 0.66, 0.58),
    ];
    for &(slug, label, color, cells, contrast, rough, metal) in spangles {
        for &(sz_slug, sz_label, tile_sz, c_mul) in &[
            ("std", "Standard", 18.0, 1.0),
            ("fine", "Fine Scale", 10.0, 1.4),
        ] {
            reg.add(
                MatSpec::new(
                    format!("met-sp-{slug}-{sz_slug}"),
                    format!("{label} ({sz_label})"),
                    "Metal/Galvanized & Patinated",
                    color,
                    "spangle",
                    (tile_sz, tile_sz),
                    rough,
                    metal,
                    0.14,
                )
                .p_num("cells", (cells * c_mul).round())
                .p_num("contrast", contrast),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 13. Fabrics, Upholstery, Drapery & Leather (~240 materials)
// ---------------------------------------------------------------------------

fn add_fabrics_and_leather(reg: &mut MaterialRegistry<'_>) {
    let textile_tones: &[(&str, &str, &str, &str)] = &[
        ("ivory", "Warm Ivory", "#eee9de", "#e0d9ca"),
        ("oatmeal", "Natural Oatmeal", "#d5cab8", "#beb19c"),
        ("flax", "Belgian Flax", "#c7b9a2", "#ad9d84"),
        ("pure-white", "Crisp White", "#f4f3ef", "#e6e5df"),
        ("dove", "Dove Gray", "#c1c4c5", "#a7abac"),
        ("pewter", "Pewter Heather", "#82868a", "#666a6e"),
        ("charcoal", "Charcoal Slate", "#46494c", "#323538"),
        ("chambray", "Chambray Blue", "#7c94a8", "#b9c6d1"),
        ("navy", "Indigo Navy", "#2c3d55", "#1f2c3f"),
        ("slate-blue", "Nordic Slate Blue", "#5b7080", "#455766"),
        ("sage", "Eucalyptus Sage", "#8d9d8a", "#748472"),
        ("olive", "Moss Olive", "#687354", "#515a40"),
        ("forest", "Evergreen", "#334b3d", "#24372c"),
        ("terracotta", "Sienna Terracotta", "#b46548", "#944e35"),
        ("blush", "Dusty Rose", "#cfa99e", "#b88f83"),
        ("ochre", "Warm Ochre", "#c59b52", "#a67e3a"),
        ("camel", "Warm Camel", "#b8956a", "#99764d"),
        ("espresso", "Dark Espresso", "#4c3b31", "#352820"),
    ];

    // 13a. Plain Weave Linen, Cotton & Canvas
    for &(slug, label, c1, c2) in textile_tones {
        // Belgian Slub Linen
        reg.add(
            MatSpec::new(
                format!("fab-lin-{slug}"),
                format!("{label} Belgian Linen"),
                "Fabric/Linen & Cotton",
                c1,
                "fabric",
                (4.0, 4.0),
                0.94,
                0.0,
                0.28,
            )
            .p_str("color2", c2)
            .p_str("weave", "plain")
            .p_num("threads", 72.0)
            .p_num("slub", 0.42)
            .p_num("variation", 0.06),
        );
        // Smooth Cotton Duck / Percale
        reg.add(
            MatSpec::new(
                format!("fab-cot-{slug}"),
                format!("{label} Cotton Canvas"),
                "Fabric/Linen & Cotton",
                c1,
                "fabric",
                (3.0, 3.0),
                0.92,
                0.0,
                0.18,
            )
            .p_str("color2", shift_hex(c1, 0.96, 0, 0, 0))
            .p_str("weave", "plain")
            .p_num("threads", 112.0)
            .p_num("slub", 0.12)
            .p_num("variation", 0.03),
        );
    }

    // 13b. Twill, Wool Suiting & Denim
    for &(slug, label, c1, c2) in textile_tones {
        reg.add(
            MatSpec::new(
                format!("fab-twl-{slug}"),
                format!("{label} Heathered Wool Twill"),
                "Fabric/Twill & Wool",
                c1,
                "fabric",
                (5.0, 5.0),
                0.94,
                0.0,
                0.30,
            )
            .p_str("color2", c2)
            .p_str("weave", "twill")
            .p_num("threads", 88.0)
            .p_num("slub", 0.22)
            .p_num("variation", 0.07),
        );
        // Contrast Tweed / Suiting Twill
        reg.add(
            MatSpec::new(
                format!("fab-twd-{slug}"),
                format!("{label} Woven Tweed"),
                "Fabric/Twill & Wool",
                c1,
                "fabric",
                (6.0, 6.0),
                0.96,
                0.0,
                0.36,
            )
            .p_str("color2", blend_hex(c2, "#e8e3d8", 0.35))
            .p_str("weave", "twill")
            .p_num("threads", 64.0)
            .p_num("slub", 0.38)
            .p_num("variation", 0.09),
        );
    }

    // 13c. Boucle, Basketweave & Natural Jute/Sisal Rugs
    for &(slug, label, c1, c2) in textile_tones {
        reg.add(
            MatSpec::new(
                format!("fab-bcl-{slug}"),
                format!("{label} Chunky Boucle"),
                "Fabric/Boucle & Basketweave",
                c1,
                "fabric",
                (6.0, 6.0),
                0.96,
                0.0,
                0.46,
            )
            .p_str("color2", c2)
            .p_str("weave", "basket")
            .p_num("threads", 44.0)
            .p_num("slub", 0.56)
            .p_num("variation", 0.08),
        );
        reg.add(
            MatSpec::new(
                format!("fab-bsk-{slug}"),
                format!("{label} Outdoor Performance Basketweave"),
                "Fabric/Boucle & Basketweave",
                c1,
                "fabric",
                (4.5, 4.5),
                0.88,
                0.0,
                0.34,
            )
            .p_str("color2", blend_hex(c1, "#f4f2ec", 0.25))
            .p_str("weave", "basket")
            .p_num("threads", 72.0)
            .p_num("slub", 0.16)
            .p_num("variation", 0.04),
        );
    }
    // Natural Jute, Sisal & Seagrass Woven Rugs
    for &(slug, label, c1, c2, threads) in &[
        ("jute-nat", "Natural Braided Jute Rug", "#c4a87e", "#9e8158", 28.0),
        ("jute-bleached", "Bleached Coastal Jute Rug", "#dad0be", "#bfb39e", 30.0),
        ("sisal-herring", "Woven Sisal Boucle Rug", "#c9b592", "#a69270", 40.0),
        ("seagrass", "Natural Seagrass Basket Rug", "#b5a882", "#8e825f", 34.0),
        ("abaca-dark", "Dark Weave Abaca Rug", "#8f7556", "#665038", 32.0),
        ("hemp-gray", "Weathered Gray Hemp Rug", "#a6a298", "#807c74", 36.0),
    ] {
        reg.add(
            MatSpec::new(
                format!("fab-rug-{slug}"),
                label,
                "Fabric/Boucle & Basketweave",
                c1,
                "fabric",
                (12.0, 12.0),
                0.96,
                0.0,
                0.56,
            )
            .p_str("color2", c2)
            .p_str("weave", "basket")
            .p_num("threads", threads)
            .p_num("slub", 0.45)
            .p_num("variation", 0.10),
        );
    }

    // 13d. Velvet, Plush & Microfiber Suede
    let velvets: &[(&str, &str, &str)] = &[
        ("emerald", "Emerald Jewel", "#215745"),
        ("forest", "Deep Forest", "#2a4437"),
        ("navy", "Midnight Navy", "#243550"),
        ("sapphire", "Royal Sapphire", "#294e7c"),
        ("teal", "Peacock Teal", "#255e66"),
        ("burgundy", "Wine Burgundy", "#642832"),
        ("ruby", "Garnet Crimson", "#802b30"),
        ("rust", "Burnt Sienna", "#9c4b32"),
        ("ochre", "Antique Gold", "#b88a3c"),
        ("blush", "Dusty Rose", "#c49692"),
        ("plum", "Aubergine Plum", "#4d2f45"),
        ("champagne", "Champagne", "#d6cbb8"),
        ("dove", "Silver Dove", "#b4b7b9"),
        ("taupe", "Warm Taupe", "#8f8276"),
        ("charcoal", "Graphite Charcoal", "#3f4246"),
        ("ink-black", "Obsidian Velvet", "#222426"),
        ("olive", "Moss Velvet", "#576246"),
        ("cognac", "Amber Velvet", "#966139"),
    ];
    for &(slug, label, color) in velvets {
        // Lustrous Crushed / Silk Velvet
        reg.add(
            MatSpec::new(
                format!("fab-vlv-{slug}"),
                format!("{label} Plush Velvet"),
                "Fabric/Velvet & Suede",
                color,
                "velvet",
                (24.0, 24.0),
                0.76,
                0.0,
                0.12,
            )
            .p_num("sheen", 0.28),
        );
        // Matte Microfiber / Ultrasuede
        reg.add(
            MatSpec::new(
                format!("fab-suede-{slug}"),
                format!("{label} Microfiber Suede"),
                "Fabric/Velvet & Suede",
                shift_hex(color, 1.04, 0, 0, 0),
                "velvet",
                (18.0, 18.0),
                0.90,
                0.0,
                0.18,
            )
            .p_num("sheen", 0.12),
        );
    }

    // 13e. Drapery & Sheer Curtains
    for &(slug, label, color, op, threads) in &[
        ("sheer-white", "Pure White Sheer Voile", "#f6f5f2", 0.48, 144.0),
        ("sheer-ivory", "Warm Ivory Sheer Linen", "#efeae0", 0.52, 120.0),
        ("sheer-sand", "Coastal Sand Sheer Gauze", "#dfd5c5", 0.56, 108.0),
        ("sheer-gray", "Silver Mist Sheer Voile", "#d4d7d9", 0.52, 144.0),
        ("sheer-blush", "Soft Blush Sheer Voile", "#e8d8d2", 0.54, 132.0),
        ("sheer-sage", "Pale Sage Sheer Linen", "#d2dad0", 0.56, 120.0),
        ("sheer-charcoal", "Smoked Charcoal Sheer", "#5c6064", 0.58, 132.0),
        ("sheer-oat", "Oatmeal Open-Weave Linen Drape", "#d8cebe", 0.68, 84.0),
        ("drape-white", "Lined White Linen Drapery", "#f2f0ea", 1.0, 96.0),
        ("drape-oat", "Lined Oatmeal Linen Drapery", "#d8cebd", 1.0, 90.0),
        ("drape-navy", "Blackout Navy Drapery", "#283952", 1.0, 104.0),
        ("drape-charcoal", "Blackout Charcoal Drapery", "#404347", 1.0, 104.0),
        ("drape-sage", "Lined Sage Linen Drapery", "#8c9c89", 1.0, 92.0),
        ("drape-taupe", "Lined Warm Taupe Drapery", "#a49788", 1.0, 92.0),
    ] {
        let mut m = MatSpec::new(
            format!("fab-drp-{slug}"),
            label,
            "Fabric/Drapery & Sheers",
            color,
            "fabric",
            (4.0, 4.0),
            0.94,
            0.0,
            0.16,
        )
        .p_str("color2", shift_hex(color, 0.95, 0, 0, 0))
        .p_str("weave", "plain")
        .p_num("threads", threads)
        .p_num("slub", 0.24)
        .p_num("variation", 0.04);
        if op < 1.0 {
            m = m.opacity(op).class("translucent");
        }
        reg.add(m);
    }

    // 13f. Leather (Full-Grain, Distressed Pull-Up, Smooth Nappa, Heavy Pebbled)
    let leathers: &[(&str, &str, &str)] = &[
        ("cognac", "Cognac Saddle", "#8d522f"),
        ("whiskey", "Warm Whiskey", "#9e6236"),
        ("chestnut", "Heritage Chestnut", "#724129"),
        ("british-tan", "British Tan", "#a87042"),
        ("espresso", "Dark Espresso", "#3d2b22"),
        ("chocolate", "Rich Chocolate", "#52382b"),
        ("jet-black", "Jet Black", "#232426"),
        ("oxblood", "Oxblood Burgundy", "#5b2427"),
        ("tobacco", "Tobacco Brown", "#7d5538"),
        ("camel", "Warm Camel", "#b88a58"),
        ("ivory", "Cream Ivory", "#e6dfd2"),
        ("dove-gray", "Dove Gray", "#a6a9ab"),
        ("charcoal", "Charcoal", "#44474a"),
        ("navy", "Midnight Navy", "#28384e"),
        ("olive", "Heritage Olive", "#5a6045"),
        ("forest", "Club Forest Green", "#2c4235"),
    ];
    for &(slug, label, color) in leathers {
        // Full-Grain Saddle
        reg.add(
            MatSpec::new(
                format!("lth-fg-{slug}"),
                format!("{label} Full-Grain Leather"),
                "Leather/Full-Grain & Saddle",
                color,
                "leather",
                (8.0, 8.0),
                0.48,
                0.0,
                0.42,
            )
            .p_num("cells", 64.0)
            .p_num("crease", 0.50),
        );
        // Distressed Vintage Pull-Up
        reg.add(
            MatSpec::new(
                format!("lth-dist-{slug}"),
                format!("{label} Distressed Pull-Up Leather"),
                "Leather/Distressed & Pull-Up",
                shift_hex(color, 0.94, 4, 0, -2),
                "leather",
                (10.0, 10.0),
                0.62,
                0.0,
                0.64,
            )
            .p_num("cells", 52.0)
            .p_num("crease", 0.82),
        );
        // Smooth Aniline Nappa
        reg.add(
            MatSpec::new(
                format!("lth-nap-{slug}"),
                format!("{label} Smooth Nappa Leather"),
                "Leather/Smooth Nappa & Pebbled",
                color,
                "leather",
                (6.0, 6.0),
                0.34,
                0.0,
                0.22,
            )
            .p_num("cells", 96.0)
            .p_num("crease", 0.24),
        );
        // Heavy Pebbled Leather
        reg.add(
            MatSpec::new(
                format!("lth-peb-{slug}"),
                format!("{label} Pebbled Leather"),
                "Leather/Smooth Nappa & Pebbled",
                color,
                "leather",
                (8.0, 8.0),
                0.54,
                0.0,
                0.58,
            )
            .p_num("cells", 38.0)
            .p_num("crease", 0.62),
        );
    }
}

// ---------------------------------------------------------------------------
// 14. Wallpaper, Grasscloth, Damask & Venetian Plaster (~150 materials)
// ---------------------------------------------------------------------------

fn add_wallpaper_and_plaster(reg: &mut MaterialRegistry<'_>) {
    // 14a. Striped, Ticking & Pinstripe Wallpapers
    let stripes: &[(&str, &str, &str, &str)] = &[
        ("cream-linen", "Cream & Linen", "#efe9dc", "#d9ceb8"),
        ("ivory-gold", "Ivory & Champagne", "#f2ede1", "#d4be8e"),
        ("blue-white", "Coastal Blue & White", "#f4f3ef", "#8ca6ba"),
        ("navy-white", "Classic Navy & White", "#f2f1ed", "#2e415e"),
        ("sage-cream", "Botanical Sage & Cream", "#f0ece2", "#95a692"),
        ("dove-white", "Dove Gray & White", "#f4f4f2", "#bec2c4"),
        ("charcoal-pewter", "Charcoal & Pewter", "#525559", "#3c3f42"),
        ("blush-ivory", "Blush & Ivory", "#f3ede6", "#d8b5aa"),
        ("terra-sand", "Terracotta & Sand", "#ece2d3", "#be7254"),
        ("olive-oat", "Olive & Oatmeal", "#e6dfd0", "#737e5e"),
        ("black-white", "Graphic Black & White", "#f4f3ef", "#2b2d2f"),
        ("french-blue", "French Blue & Flax", "#e9e3d5", "#658199"),
        ("red-cream", "Heritage Red & Cream", "#efe7d8", "#9c3f38"),
        ("ochre-chalk", "Ochre & Chalk", "#f2ede2", "#c8a056"),
    ];
    for &(slug, label, c1, c2) in stripes {
        // Wide Georgian Stripe (4" bands)
        reg.add(
            MatSpec::new(
                format!("wp-str-wide-{slug}"),
                format!("{label} Georgian Wide Stripe"),
                "Wallpaper/Stripes & Ticking",
                c1,
                "wallpaper-stripes",
                (24.0, 24.0),
                0.86,
                0.0,
                0.05,
            )
            .p_str("color2", c2)
            .p_num("stripes", 3.0)
            .p_num("ratio", 0.50),
        );
        // French Ticking Stripe
        reg.add(
            MatSpec::new(
                format!("wp-str-tick-{slug}"),
                format!("{label} Ticking Stripe"),
                "Wallpaper/Stripes & Ticking",
                c1,
                "wallpaper-stripes",
                (18.0, 18.0),
                0.90,
                0.0,
                0.06,
            )
            .p_str("color2", c2)
            .p_num("stripes", 10.0)
            .p_num("ratio", 0.30),
        );
        // Fine Pinstripe
        reg.add(
            MatSpec::new(
                format!("wp-str-pin-{slug}"),
                format!("{label} Pinstripe"),
                "Wallpaper/Stripes & Ticking",
                c1,
                "wallpaper-stripes",
                (18.0, 18.0),
                0.84,
                0.0,
                0.04,
            )
            .p_str("color2", c2)
            .p_num("stripes", 12.0)
            .p_bool("pinstripe", true),
        );
    }

    // 14b. Grasscloth & Woven Natural Wallcoverings
    let grasscloths: &[(&str, &str, &str)] = &[
        ("nat-sisal", "Natural Sisal Grasscloth", "#ccb996"),
        ("honey-sea", "Honey Seagrass Grasscloth", "#c2a274"),
        ("warm-wheat", "Warm Wheat Grasscloth", "#d6c6a4"),
        ("bleached-white", "Bleached White Grasscloth", "#eae6dc"),
        ("coastal-sand", "Coastal Sand Grasscloth", "#d9ccb8"),
        ("dove-gray", "Dove Gray Grasscloth", "#bcbebd"),
        ("warm-taupe", "Warm Taupe Grasscloth", "#a49686"),
        ("slate-blue", "Slate Blue Grasscloth", "#6d8190"),
        ("deep-navy", "Deep Navy Grasscloth", "#2f4159"),
        ("sage", "Eucalyptus Sage Grasscloth", "#93a390"),
        ("moss", "Botanical Moss Grasscloth", "#6b785c"),
        ("charcoal", "Charcoal Woven Grasscloth", "#46494c"),
        ("terracotta", "Terracotta Dyed Grasscloth", "#b56e52"),
        ("espresso", "Espresso Bark Grasscloth", "#544236"),
        ("ochre", "Saffron Ochre Grasscloth", "#c49c56"),
        ("blush", "Soft Blush Grasscloth", "#d6b8ae"),
        ("teal", "Deep Teal Grasscloth", "#33696f"),
        ("silver-mist", "Silver-Tinted Grasscloth", "#c8cccf"),
    ];
    for &(slug, label, color) in grasscloths {
        for &(seam_slug, seam_label, seams, tile_w) in &[
            ("36in", "36\" Panel Roll", 1.0, 36.0),
            ("18in", "18\" Narrow Panel", 2.0, 36.0),
        ] {
            reg.add(
                MatSpec::new(
                    format!("wp-gc-{slug}-{seam_slug}"),
                    format!("{label} ({seam_label})"),
                    "Wallpaper/Grasscloth",
                    color,
                    "grasscloth",
                    (tile_w, 36.0),
                    0.92,
                    0.0,
                    0.34,
                )
                .p_num("seams", seams),
            );
        }
    }

    // 14c. Historic & Formal Damask Wallpapers (curated 22 entries for balanced test time)
    for &(slug, label, bg, fg, rough) in &[
        ("ivory-champ", "Ivory & Champagne Damask", "#f0eadc", "#d6c49e", 0.74),
        ("pearl-silver", "Pearl & Silver Silk Damask", "#eceee9", "#c8ccce", 0.68),
        ("cream-gold", "Georgian Cream & Gold Damask", "#efe6d2", "#c8a862", 0.70),
        ("linen-taupe", "Linen & Taupe Damask", "#e2d9c8", "#b2a490", 0.84),
        ("sage-cream", "Botanical Sage & Cream Damask", "#90a18e", "#dce2d8", 0.80),
        ("slate-mist", "Slate & Mist Damask", "#6b7e8c", "#b8c4cc", 0.78),
        ("navy-gold", "Formal Navy & Gold Damask", "#273750", "#b89c5c", 0.72),
        ("charcoal-pewter", "Charcoal & Pewter Damask", "#3c3f43", "#64686d", 0.74),
        ("burgundy-gold", "Victorian Burgundy & Gold Damask", "#5f272c", "#b49052", 0.72),
        ("emerald-brass", "Emerald & Antique Brass Damask", "#265242", "#ab9256", 0.72),
        ("blush-ivory", "Blush & Ivory Silk Damask", "#dfc2b8", "#f3ebe4", 0.74),
        ("blue-cream", "French Blue & Cream Damask", "#5a748a", "#ece6d8", 0.80),
        ("espresso-bronze", "Espresso & Bronze Damask", "#423229", "#7c6248", 0.74),
        ("white-silk", "White-on-White Tone Damask", "#f5f4f0", "#e6e4de", 0.64),
        ("dove-graphite", "Dove & Graphite Damask", "#c4c7c9", "#7c8084", 0.78),
        ("terra-ochre", "Terracotta & Ochre Damask", "#ab5f44", "#cfa260", 0.82),
        ("forest-olive", "Forest & Olive Damask", "#314739", "#5c6d54", 0.78),
        ("plum-silver", "Plum & Silver Damask", "#513447", "#9a8e96", 0.72),
        ("teal-gold", "Peacock Teal & Gold Damask", "#2a6066", "#b99c5e", 0.72),
        ("sand-wheat", "Sand & Wheat Damask", "#dfd3be", "#c2b092", 0.84),
        ("ink-slate", "Obsidian & Slate Damask", "#252729", "#484c50", 0.68),
        ("warm-gray-iv", "Warm Gray & Ivory Damask", "#ada79e", "#ece7dd", 0.80),
    ] {
        reg.add(
            MatSpec::new(
                format!("wp-dam-{slug}"),
                label,
                "Wallpaper/Damask",
                bg,
                "damask",
                (21.0, 21.0),
                rough,
                0.0,
                0.06,
            )
            .p_str("color2", fg),
        );
    }

    // 14d. Interior Venetian Plaster, Tadelakt, Limewash & Textured Wall Finishes
    let plasters: &[(&str, &str, &str)] = &[
        ("carrara-white", "Chalk White", "#f0ede6"),
        ("warm-ivory", "Warm Ivory", "#ece4d5"),
        ("limestone", "Limestone Bone", "#dfd6c4"),
        ("greige", "Warm Greige", "#c8bfb1"),
        ("mushroom", "Mushroom Clay", "#ae9f8e"),
        ("pale-sage", "Pale Sage", "#a7b4a2"),
        ("terracotta", "Sienna Clay", "#be7659"),
        ("ochre", "Warm Ochre", "#caa262"),
        ("slate-blue", "Misty Slate Blue", "#7c8e9b"),
        ("olive", "Tuscan Olive", "#798264"),
        ("blush", "Plaster Blush", "#d8b8ac"),
        ("charcoal", "Venetian Charcoal", "#4c4f52"),
        ("deep-teal", "Moroccan Teal", "#35666c"),
        ("dove-gray", "Dove Plaster", "#c2c4c3"),
    ];
    for &(slug, label, color) in plasters {
        // Burnished Satin Venetian Plaster
        reg.add(
            MatSpec::new(
                format!("plst-ven-{slug}"),
                format!("{label} Venetian Plaster"),
                "Wallpaper/Plaster & Limewash",
                color,
                "stucco",
                (42.0, 42.0),
                0.34,
                0.0,
                0.14,
            )
            .p_num("cells", 10.0)
            .p_num("roughness", 0.25),
        );
        // Chalky Matte Limewash
        reg.add(
            MatSpec::new(
                format!("plst-lime-{slug}"),
                format!("{label} Matte Limewash"),
                "Wallpaper/Plaster & Limewash",
                color,
                "stucco",
                (48.0, 48.0),
                0.95,
                0.0,
                0.24,
            )
            .p_num("cells", 16.0)
            .p_num("roughness", 0.42),
        );
        // Knockdown Painted Drywall Texture
        reg.add(
            MatSpec::new(
                format!("plst-kd-{slug}"),
                format!("{label} Knockdown Wall Texture"),
                "Wallpaper/Plaster & Limewash",
                color,
                "stucco",
                (28.0, 28.0),
                0.90,
                0.0,
                0.36,
            )
            .p_num("cells", 26.0)
            .p_num("roughness", 0.58),
        );
    }
}

// ---------------------------------------------------------------------------
// 15. Landscape, Ground, Water & Nature (~125 materials)
// ---------------------------------------------------------------------------

fn add_landscape_and_nature(reg: &mut MaterialRegistry<'_>) {
    // 15a. Regional Turf & Grass
    for &(slug, label, c1, c2, tile_sz) in &[
        ("ky-bluegrass", "Kentucky Bluegrass Lawn", "#4c7d32", "#759446", 72.0),
        ("tall-fescue", "Tall Fescue Lawn", "#568538", "#83964a", 72.0),
        ("bermuda", "Southern Bermuda Turf", "#5f8c3a", "#9aa052", 66.0),
        ("st-augustine", "Coastal St. Augustine Grass", "#527c34", "#7e9248", 60.0),
        ("zoysia", "Dense Zoysia Turf", "#648e3c", "#979c4f", 66.0),
        ("ryegrass", "Perennial Ryegrass Lawn", "#46762e", "#6b8c40", 72.0),
        ("shade-lawn", "Woodland Shade Grass", "#446b34", "#647a44", 72.0),
        ("putting-green", "Bentgrass Putting Green", "#4e8836", "#649844", 48.0),
        ("wild-meadow", "Wild Prairie Meadow Grass", "#768d42", "#b3a45a", 84.0),
        ("dormant-winter", "Dormant Winter Turf", "#9e9466", "#baa978", 72.0),
        ("moss-lawn", "Woodland Moss Groundcover", "#4e7036", "#6f8a48", 42.0),
        ("artificial-turf", "Synthetic Landscape Turf", "#4a8434", "#5c9242", 54.0),
    ] {
        reg.add(
            MatSpec::new(
                format!("gnd-grs-{slug}"),
                label,
                "Ground/Turf & Grass",
                c1,
                "grass",
                (tile_sz, tile_sz),
                0.96,
                0.0,
                0.52,
            )
            .p_str("color2", c2),
        );
    }

    // 15b. Landscaping Gravel, Crushed Stone & Pebbles
    for &(slug, label, color, pal, cells, tile_sz) in &[
        ("pea-gravel", "River Pea Gravel", "#a69c8e", &["#b5aa9a", "#8d8478", "#c8bfb0", "#7c746a", "#b49c80"][..], 72.0, 24.0),
        ("crush-lime", "Crushed Gray Limestone Driveway", "#a5a6a4", &["#b4b5b3", "#8c8e8c", "#c6c7c5", "#7a7c7b"], 56.0, 30.0),
        ("dg-gold", "California Gold Decomposed Granite", "#c4a678", &["#d0b486", "#ae9064", "#dcc296", "#9a7d56"], 110.0, 24.0),
        ("dg-gray", "Silver Decomposed Granite", "#a8aaa9", &["#b8baba", "#929494", "#c6c8c8", "#808282"], 110.0, 24.0),
        ("dg-rose", "Desert Rose Decomposed Granite", "#be927c", &["#cca08a", "#a67c68", "#d8b09c", "#946c58"], 110.0, 24.0),
        ("marble-chip", "White Marble Landscape Chips", "#e6e4de", &["#f2f0ea", "#d4d2cb", "#faf9f5", "#c4c2bc"], 54.0, 24.0),
        ("mex-black", "Mexican Black Beach Pebbles", "#3a3d40", &["#474b4e", "#2b2e30", "#565a5e", "#222426"], 34.0, 24.0),
        ("river-cobble", "Mixed River Cobble Stones", "#8c867c", &["#9e9588", "#747068", "#b2a898", "#62605c", "#a48a70"], 26.0, 30.0),
        ("lava-red", "Red Volcanic Lava Rock", "#7e463a", &["#945446", "#66362c", "#a66454", "#542c24"], 46.0, 24.0),
        ("slate-chips", "Blue-Gray Slate Landscape Chips", "#5c646c", &["#68717a", "#4d555c", "#788088", "#434a50"], 48.0, 24.0),
        ("bluestone-scr", "Bluestone Screenings Path", "#7a848c", &["#88929a", "#68727a", "#98a2aa", "#5c656c"], 88.0, 24.0),
        ("riprap", "Heavy Drainage Riprap Stone", "#8a8882", &["#9a9892", "#74726d", "#aaa8a2", "#62605c"], 18.0, 42.0),
    ] {
        reg.add(
            MatSpec::new(
                format!("gnd-grv-{slug}"),
                label,
                "Ground/Gravel & Stone",
                color,
                "gravel",
                (tile_sz, tile_sz),
                0.94,
                0.0,
                0.90,
            )
            .p_list("palette", pal)
            .p_num("cells", cells),
        );
    }

    // 15c. Mulch & Soil / Sand
    for &(slug, label, color, pal, cells) in &[
        ("hardwood", "Shredded Hardwood Bark Mulch", "#5c3d28", &["#6e482d", "#4b301f", "#7e5638", "#3d2618"][..], 38.0),
        ("black-dyed", "Black Dyed Hardwood Mulch", "#2a2827", &["#363432", "#1f1d1c", "#42403e", "#181716"], 38.0),
        ("red-cedar", "Red Cedar Bark Mulch", "#7c3f2a", &["#924c34", "#663220", "#a25a40", "#522719"], 36.0),
        ("pine-nuggets", "Pine Bark Nuggets", "#6b4730", &["#7e563b", "#563825", "#8e6446", "#452c1d"], 24.0),
        ("pine-straw", "Southern Pine Straw Needles", "#9e7346", &["#b28554", "#865e36", "#c29664", "#704d2b"], 52.0),
        ("cypress-blond", "Blond Cypress Mulch", "#b89668", &["#caa87a", "#9e7d52", "#d6b88c", "#8a6c46"], 38.0),
        ("playground", "Playground Wood Chips", "#c2a274", &["#d2b486", "#a8885c", "#dcc296", "#94764c"], 28.0),
        ("cocoa-shell", "Cocoa Bean Shell Mulch", "#4d3528", &["#5f4232", "#3c281e", "#6e4e3c", "#2f1f17"], 42.0),
    ] {
        reg.add(
            MatSpec::new(
                format!("gnd-mlc-{slug}"),
                label,
                "Ground/Mulch & Soil",
                color,
                "mulch",
                (30.0, 30.0),
                0.96,
                0.0,
                0.90,
            )
            .p_list("palette", pal)
            .p_num("cells", cells),
        );
    }

    for &(slug, label, c1, c2, pebbles, grain, ripples) in &[
        ("garden-loam", "Rich Garden Topsoil", "#544030", "#3c2c20", 0.15, 0.16, 0.0),
        ("georgia-clay", "Red Georgia Clay Soil", "#9c563a", "#783f29", 0.20, 0.14, 0.0),
        ("sandy-loam", "Sandy Loam Earth", "#9a7e5c", "#7a6144", 0.25, 0.16, 0.0),
        ("rocky-mtn", "Rocky Mountain Soil", "#7c6b5a", "#5c4e41", 0.65, 0.18, 0.0),
        ("desert-earth", "Arid Desert Hardpan Earth", "#be9b76", "#9c7c5a", 0.45, 0.16, 0.0),
        ("beach-white", "White Coral Beach Sand", "#ebe3d2", "#d6cbb6", 0.04, 0.12, 0.55),
        ("golden-sand", "Golden Coastal Sand", "#d8be90", "#bfa274", 0.06, 0.14, 0.60),
        ("zen-sand", "Zen Garden Raked Sand", "#e2dcd0", "#ccc5b8", 0.0, 0.10, 1.35),
        ("desert-dune", "Wind-Rippled Desert Sand", "#cfa572", "#b48a58", 0.0, 0.12, 1.15),
        ("river-silt", "Dark Riverbed Silt", "#62584c", "#494138", 0.35, 0.15, 0.25),
        ("peat-wet", "Moist Dark Peat Soil", "#3d3128", "#2a201a", 0.08, 0.18, 0.0),
        ("volcanic-ash", "Dark Volcanic Garden Soil", "#484442", "#33302e", 0.30, 0.20, 0.0),
    ] {
        reg.add(
            MatSpec::new(
                format!("gnd-soil-{slug}"),
                label,
                "Ground/Mulch & Soil",
                c1,
                "soil",
                (48.0, 48.0),
                0.96,
                0.0,
                0.54,
            )
            .p_str("color2", c2)
            .p_num("pebbles", pebbles)
            .p_num("grain", grain)
            .p_num("ripples", ripples),
        );
    }

    // 15d. Water Features & Pools
    for &(slug, label, c1, c2, op, tile_sz) in &[
        ("pool-turq", "Swimming Pool Turquoise Water", "#4aa6be", "#256d85", 0.72, 96.0),
        ("pool-cobalt", "Lap Pool Deep Cobalt Water", "#2d6ea0", "#1a4368", 0.78, 96.0),
        ("lagoon-teal", "Resort Lagoon Teal Water", "#389c9a", "#1f6466", 0.72, 96.0),
        ("beach-clear", "Shallow Coastal Clear Water", "#6ec2cc", "#41929e", 0.62, 84.0),
        ("pond-green", "Natural Garden Pond Water", "#456b52", "#264231", 0.84, 96.0),
        ("mtn-lake", "Mountain Lake Clear Blue", "#3d728e", "#22465c", 0.76, 120.0),
        ("reflect-dark", "Dark Mirror Reflecting Pool", "#2a3b44", "#182329", 0.88, 96.0),
        ("spa-aqua", "Hot Tub Spa Frosted Aqua", "#7bc8cf", "#4ba1ad", 0.70, 48.0),
        ("ocean-deep", "Deep Ocean Water", "#225374", "#12324a", 0.85, 144.0),
        ("fountain", "Clear Fountain Water", "#64b2c4", "#3c8498", 0.65, 60.0),
    ] {
        reg.add(
            MatSpec::new(
                format!("gnd-wat-{slug}"),
                label,
                "Ground/Water",
                c1,
                "water",
                (tile_sz, tile_sz),
                0.06,
                0.0,
                0.48,
            )
            .opacity(op)
            .class("water")
            .p_str("color2", c2),
        );
    }

    // 15e. Foliage, Hedges & Flowering Plants
    for &(slug, label, color, pal, flowers, cells, dens) in &[
        ("boxwood", "Trimmed Boxwood Hedge", "#4a7532", &["#4e7a35", "#3c6628", "#5e8a42", "#2f5420"][..], &[][..], 42.0, 0.0),
        ("privet", "Privet Privacy Hedge", "#527d38", &["#56823c", "#446e2e", "#689248", "#365c24"], &[], 36.0, 0.0),
        ("ivy-wall", "English Ivy Living Wall", "#3c662c", &["#426e30", "#2f5422", "#527c3c", "#26451b"], &[], 30.0, 0.0),
        ("laurel", "Cherry Laurel Shrub Foliage", "#3f6c30", &["#477636", "#335c26", "#588644", "#284a1e"], &[], 28.0, 0.0),
        ("holly", "Evergreen Holly Foliage", "#2f592c", &["#356330", "#264a23", "#42703c", "#1e3c1c"], &["#b82b28", "#cc3834"], 34.0, 0.16),
        ("jp-maple", "Japanese Maple Crimson Foliage", "#7e2d2a", &["#8f3430", "#682220", "#a2423a", "#521a18"], &[], 32.0, 0.0),
        ("autumn-gold", "Autumn Gold Tree Canopy", "#c48c34", &["#d49b3c", "#b07228", "#e0b04c", "#9c5624"], &[], 30.0, 0.0),
        ("olive-silver", "Mediterranean Olive Foliage", "#6e7e64", &["#7a8a70", "#5c6c54", "#8a9a80", "#4f5e48"], &[], 38.0, 0.0),
        ("eucalyptus", "Silver Dollar Eucalyptus", "#688278", &["#759086", "#587068", "#86a096", "#4b625a"], &[], 34.0, 0.0),
        ("conifer-pine", "Evergreen Conifer Needle Canopy", "#325232", &["#3a5c38", "#274228", "#466a42", "#1e341f"], &[], 48.0, 0.0),
        ("hydrangea-blue", "Blue Hydrangea Flowering Hedge", "#4a7334", &["#4e7838", "#3c642a", "#5c8644"], &["#749cc9", "#8cb2dc", "#628ab8"], 34.0, 0.42),
        ("hydrangea-pink", "Pink Hydrangea Flowering Hedge", "#4a7334", &["#4e7838", "#3c642a", "#5c8644"], &["#d995a6", "#e6adb9", "#c77d90"], 34.0, 0.42),
        ("hydrangea-white", "White Hydrangea Flowering Hedge", "#4a7334", &["#4e7838", "#3c642a", "#5c8644"], &["#f2f0ea", "#e4e6de", "#ffffff"], 34.0, 0.42),
        ("lavender", "French Lavender Border", "#5c7556", &["#647e5e", "#4e6649", "#728c6b"], &["#7c62a6", "#9178ba", "#6a5294"], 40.0, 0.48),
        ("rose-red", "Climbing Red Rose Hedge", "#3f6b2e", &["#457332", "#335924", "#52803e"], &["#b82b34", "#d03c44", "#962028"], 34.0, 0.34),
        ("rose-blush", "Garden Blush Rose Hedge", "#457034", &["#4b7838", "#39602a", "#588644"], &["#e6b6bc", "#f2ccd0", "#d69ca4"], 34.0, 0.36),
        ("bougainvillea", "Mediterranean Bougainvillea Vine", "#467032", &["#4d7838", "#385e28"], &["#c22a6e", "#d84486", "#a6205c"], 34.0, 0.50),
        ("jasmine", "Star Jasmine Flowering Vine", "#3c662e", &["#426e32", "#305424", "#507c3e"], &["#f6f5ef", "#ecebe2"], 38.0, 0.36),
        ("azalea", "Southern Azalea Bloom Shrub", "#446e32", &["#4a7536", "#375c28"], &["#d45a7c", "#e47896", "#bf4668"], 34.0, 0.44),
        ("marigold", "Marigold Garden Border", "#4b7534", &["#527d3a", "#3d6429"], &["#e09226", "#f0aa38", "#cc7a1c"], 38.0, 0.46),
    ] {
        let mut m = MatSpec::new(
            format!("nat-fol-{slug}"),
            label,
            if flowers.is_empty() { "Nature/Foliage & Hedges" } else { "Nature/Flowers" },
            color,
            "foliage",
            (24.0, 24.0),
            0.92,
            0.0,
            0.80,
        )
        .p_list("palette", pal)
        .p_num("cells", cells);
        if !flowers.is_empty() {
            m = m.p_list("flowers", flowers).p_num("density", dens);
        }
        reg.add(m);
    }

    // 15f. Tree Bark
    for &(slug, label, c1, c2, style) in &[
        ("white-oak", "White Oak Bark", "#7c746a", "#46403a", ""),
        ("red-pine", "Red Pine Furrowed Bark", "#7c5442", "#472c22", ""),
        ("red-cedar", "Western Red Cedar Bark", "#785340", "#462e22", ""),
        ("redwood", "Giant Redwood Fibrous Bark", "#804936", "#4b281c", ""),
        ("paper-birch", "White Paper Birch Bark", "#e4dfd4", "#403a34", "birch"),
        ("silver-birch", "European Silver Birch Bark", "#d8d4ca", "#383532", "birch"),
        ("river-birch", "River Birch Peeling Bark", "#b89678", "#5c4230", "birch"),
        ("sugar-maple", "Sugar Maple Gray Bark", "#72706c", "#42403e", ""),
        ("black-walnut", "Black Walnut Deep Bark", "#544840", "#2c2420", ""),
        ("aspen", "Quaking Aspen Pale Bark", "#d6d4c8", "#50524c", "birch"),
        ("eucalyptus", "Eucalyptus Mottled Bark", "#a89d8a", "#665e50", "birch"),
        ("driftwood", "Weathered Driftwood Bark", "#968e82", "#5d574e", ""),
    ] {
        let mut m = MatSpec::new(
            format!("nat-brk-{slug}"),
            label,
            "Nature/Bark",
            c1,
            "bark",
            (24.0, 36.0),
            0.94,
            0.0,
            0.95,
        )
        .p_str("color2", c2);
        if !style.is_empty() {
            m = m.p_str("style", style);
        }
        reg.add(m);
    }
}

// ---------------------------------------------------------------------------
// 16. Building Materials, Insulation & Acoustic Panels (~48 materials)
// ---------------------------------------------------------------------------

fn add_building_and_acoustics(reg: &mut MaterialRegistry<'_>) {
    // Gypsum, Backer, Insulation & Membranes
    for &(slug, label, color, style, rough, bump) in &[
        ("gyp-std", "Gypsum Drywall 1/2\" Unpainted", "#e9e7e0", "paper", 0.94, 0.06),
        ("gyp-green", "Moisture-Resistant Greenboard", "#b5ccb2", "paper", 0.92, 0.06),
        ("gyp-purple", "Mold-Resistant Purpleboard", "#b8aec4", "paper", 0.92, 0.06),
        ("gyp-typex", "Fire-Rated Type X Gypsum 5/8\"", "#dfd9cc", "paper", 0.94, 0.06),
        ("gyp-ext", "Exterior Fiberglass-Mat Sheathing", "#cfa858", "wrap", 0.88, 0.14),
        ("ins-pink", "Fiberglass Batt Insulation (Pink)", "#edb0ab", "", 0.98, 0.50),
        ("ins-yellow", "Fiberglass Batt Insulation (Yellow)", "#e6cf7e", "", 0.98, 0.50),
        ("ins-rockwool", "Mineral Wool Rockwool Batt", "#848066", "", 0.98, 0.55),
        ("ins-denim", "Recycled Cotton Denim Insulation", "#5d7694", "", 0.98, 0.52),
        ("ins-cellulose", "Blown Cellulose Insulation", "#9e9c96", "", 0.98, 0.58),
        ("ins-woodfiber", "Rigid Wood-Fiber Insulation Board", "#a8875c", "", 0.95, 0.44),
        ("wrap-house", "Woven Synthetic Housewrap", "#e8e8e6", "wrap", 0.72, 0.16),
        ("wrap-vapor", "Poly Vapor Barrier Membrane", "#d4dce2", "wrap", 0.48, 0.10),
        ("wrap-underlay", "Synthetic Roof Underlayment Gray", "#8a8f94", "wrap", 0.76, 0.20),
        ("wrap-felt", "Asphalt Saturated #30 Felt Paper", "#343638", "paper", 0.88, 0.22),
        ("wrap-ice", "Self-Adhered Ice & Water Shield", "#2a2c2e", "wrap", 0.64, 0.26),
        ("wrap-drain", "Dimpled Foundation Drainage Wrap", "#3a3d40", "wrap", 0.74, 0.38),
        ("soffit-fc", "Fiber-Cement Vented Soffit Panel", "#eceae4", "paper", 0.80, 0.12),
    ] {
        let mut m = MatSpec::new(
            format!("bld-{slug}"),
            label,
            "Building Materials/Gypsum & Insulation",
            color,
            "fiber",
            (36.0, 36.0),
            rough,
            0.0,
            bump,
        );
        if !style.is_empty() {
            m = m.p_str("style", style);
        }
        reg.add(m);
    }

    // Cement Backer & Acoustic Ceiling Tile
    for &(slug, label, color, pal) in &[
        ("act-white", "Acoustic Ceiling Tile (White Fissured)", "#eeede8", &["#c8c7c0", "#a6a59e", "#f7f6f2"][..]),
        ("act-black", "Acoustic Ceiling Tile (Theater Black)", "#26282a", &["#3c3e40", "#18191b", "#4c4f52"]),
        ("act-gray", "Acoustic Ceiling Tile (Studio Gray)", "#8e9194", &["#6c6f72", "#a8abae", "#56595c"]),
        ("cement-bkr", "Cement Backer Board 1/2\"", "#a6a49e", &["#8c8a84", "#bdbbb5", "#76746e"]),
    ] {
        reg.add(
            MatSpec::new(
                format!("bld-{slug}"),
                label,
                "Building Materials/Gypsum & Insulation",
                color,
                "speckle",
                (24.0, 24.0),
                0.94,
                0.0,
                0.28,
            )
            .p_list("palette", pal)
            .p_num("cells", 130.0)
            .p_num("density", 0.34)
            .p_num("cloud", 0.08),
        );
    }

    // Architectural Acoustic Felt Wall & Ceiling Panels
    for &(slug, label, color) in &[
        ("charcoal", "Charcoal Acoustic Felt Panel", "#3d4044"),
        ("heather-gray", "Heather Gray Acoustic Felt", "#94989c"),
        ("silver-mist", "Silver Mist Acoustic Felt", "#c2c5c8"),
        ("warm-ivory", "Warm Ivory Acoustic Felt", "#e6e0d4"),
        ("oatmeal", "Oatmeal Acoustic Felt", "#cfc4b2"),
        ("camel", "Camel Acoustic Felt", "#b59066"),
        ("navy", "Midnight Navy Acoustic Felt", "#2b3c54"),
        ("slate-blue", "Slate Blue Acoustic Felt", "#607687"),
        ("sage", "Eucalyptus Sage Acoustic Felt", "#889a86"),
        ("moss", "Forest Moss Acoustic Felt", "#526349"),
        ("terracotta", "Terracotta Acoustic Felt", "#b06246"),
        ("ochre", "Warm Ochre Acoustic Felt", "#c2984e"),
        ("blush", "Dusty Blush Acoustic Felt", "#cfa89e"),
        ("espresso", "Espresso Acoustic Felt", "#4d3c32"),
        ("burgundy", "Burgundy Acoustic Felt", "#6b2f35"),
        ("obsidian", "Obsidian Theater Felt", "#232527"),
    ] {
        reg.add(
            MatSpec::new(
                format!("bld-felt-{slug}"),
                label,
                "Building Materials/Acoustic Felt",
                color,
                "fiber",
                (24.0, 24.0),
                0.96,
                0.0,
                0.38,
            ),
        );
    }
}

// ---------------------------------------------------------------------------
// 17. Architectural Interior & Exterior Wall Finishes (roller-stippled paint)
//     Adds regional and sheen-distinct painted finishes using `fiber` paper
//     microtexture so every paint sheen renders with realistic surface response.
// ---------------------------------------------------------------------------

fn add_architectural_paints(reg: &mut MaterialRegistry<'_>) {
    let interior_palette: &[(&str, &str, &str)] = &[
        ("chantilly", "Crisp Gallery White", "#f6f5f1"),
        ("swiss-coffee", "Warm Cream White", "#efeae0"),
        ("greek-ivory", "Classic Ivory", "#f1ead9"),
        ("linen-white", "Soft Linen", "#ebe3d5"),
        ("accessible-sand", "Warm Sandstone", "#d7cbb8"),
        ("pale-oak", "Pale Greige", "#d8d1c5"),
        ("revere-pewter", "Classic Pewter Greige", "#bfb8aa"),
        ("edgecomb", "Soft Mushroom", "#cfc7b9"),
        ("balboa-mist", "Warm Silver Mist", "#d2cfc8"),
        ("stonington", "Cool Stone Gray", "#bec2c2"),
        ("coventry", "Architectural Gray", "#9ca2a3"),
        ("chelsea", "Deep Warm Gray", "#7d7b74"),
        ("kendall", "Charcoal Taupe", "#5d5a55"),
        ("wrought-iron", "Soft Charcoal Black", "#3b3d3f"),
        ("sea-salt", "Coastal Sea Salt", "#cdd6cf"),
        ("palladian", "Palladian Mist Blue", "#b8cbc8"),
        ("wythe-blue", "Heritage Coastal Blue", "#96b0ae"),
        ("van-courtland", "Colonial Slate Blue", "#6d8494"),
        ("hale-navy", "Heritage Deep Navy", "#2d3c4e"),
        ("october-mist", "Botanical Sage", "#a3ae99"),
        ("clary-sage", "Soft Clary Sage", "#9ea790"),
        ("pewter-green", "Deep Pewter Green", "#586357"),
        ("backwoods", "Deep Woodland Green", "#3b4a3c"),
        ("terracotta-clay", "Adobe Clay", "#bc7256"),
        ("warm-blush", "Soft Plaster Blush", "#dec4b9"),
        ("heritage-ochre", "Warm Heritage Ochre", "#cfa866"),
        ("spiced-plum", "Muted Plum", "#614754"),
        ("espresso-bean", "Rich Espresso", "#473932"),
    ];
    for &(slug, label, color) in interior_palette {
        for &(sh_slug, sh_label, rough, bump) in &[
            ("flat", "Flat Matte", 0.95, 0.04),
            ("eggshell", "Eggshell", 0.72, 0.03),
            ("satin", "Washable Satin", 0.48, 0.02),
        ] {
            reg.add(
                MatSpec::new(
                    format!("pt-int-{slug}-{sh_slug}"),
                    format!("{label} ({sh_label})"),
                    "Paint/Interior/Architectural",
                    color,
                    "fiber",
                    (30.0, 30.0),
                    rough,
                    0.0,
                    bump,
                )
                .p_str("style", "paper"),
            );
        }
    }

    // Architectural Exterior Trim, Door & Shutter Finishes
    for &(slug, label, color) in &[
        ("pure-white", "Exterior Pure White", "#f4f3ef"),
        ("warm-alabaster", "Exterior Alabaster", "#ede7da"),
        ("historic-cream", "Historic Colonial Cream", "#e7dec9"),
        ("putty", "Historic Putty", "#c5bcae"),
        ("slate-gray", "Exterior Storm Slate", "#646d74"),
        ("iron-ore", "Exterior Iron Black", "#2c2e30"),
        ("essex-green", "Historic Essex Green", "#2a3f34"),
        ("carriage-red", "Carriage House Red", "#782f2b"),
        ("coastal-navy", "Maritime Navy", "#283952"),
        ("harbor-blue", "Harbor Door Blue", "#4c6a80"),
        ("brass-ochre", "Colonial Ochre", "#be9248"),
        ("walnut-bronze", "Architectural Bronze", "#4a4037"),
        ("sage-shutter", "Craftsman Shutter Sage", "#778874"),
        ("charcoal-door", "Charcoal Entry Enamel", "#3c3f42"),
    ] {
        for &(sh_slug, sh_label, rough) in &[("satin", "Exterior Satin", 0.44), ("gloss", "Door & Trim Gloss", 0.16)] {
            reg.add(
                MatSpec::new(
                    format!("pt-ext-{slug}-{sh_slug}"),
                    format!("{label} ({sh_label})"),
                    "Paint/Exterior/Architectural",
                    color,
                    "fiber",
                    (24.0, 24.0),
                    rough,
                    0.0,
                    0.02,
                )
                .p_str("style", "paper"),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 18. Doors, Wall/Ceiling Paneling, Site Fencing & Fireplaces (~120 materials)
// ---------------------------------------------------------------------------

fn add_doors_paneling_site_fireplace(reg: &mut MaterialRegistry<'_>) {
    // 18a. Wood & Painted Doors
    for &(slug, label, color, grain, rough, cath) in &[
        ("knotty-alder", "Knotty Alder Entry Door", "#b28258", "#784e2e", 0.46, 0.55),
        ("mahogany-ext", "Honduran Mahogany Entry Door", "#783a26", "#481f12", 0.38, 0.35),
        ("douglas-fir", "Vertical-Grain Douglas Fir Door", "#c08958", "#88552e", 0.44, 0.10),
        ("white-oak-rift", "Rift White Oak Modern Door", "#c8a97e", "#937149", 0.48, 0.05),
        ("red-oak-door", "Stained Red Oak Panel Door", "#b58254", "#7b4e2b", 0.44, 0.45),
        ("walnut-door", "American Walnut Architectural Door", "#644634", "#3b261a", 0.42, 0.40),
        ("cherry-door", "Traditional Cherry Interior Door", "#985236", "#632e1a", 0.40, 0.35),
        ("cedar-garage", "Western Red Cedar Carriage Door", "#a66d46", "#6e4225", 0.62, 0.40),
        ("espresso-door", "Espresso Stained Wood Door", "#443328", "#261b14", 0.40, 0.30),
        ("driftwood-door", "Driftwood Coastal Wood Door", "#a3998d", "#746b60", 0.60, 0.35),
        ("barn-door", "Reclaimed Barnwood Sliding Door", "#866c52", "#523f2c", 0.78, 0.55),
        ("maple-door", "Natural Hard Maple Flush Door", "#dcc096", "#b38f5f", 0.44, 0.15),
    ] {
        reg.add(
            MatSpec::new(
                format!("dr-wd-{slug}"),
                label,
                "Doors & Windows/Wood Doors",
                color,
                "wood-grain",
                (36.0, 72.0),
                rough,
                0.0,
                0.14,
            )
            .p_str("color2", grain)
            .p_num("rings", 34.0)
            .p_bool("vertical", true)
            .p_num("figure", 1.25)
            .p_num("cathedral", cath),
        );
    }
    for &(slug, label, color, rough) in &[
        ("black-entry", "Satin Black Entry Door", "#242628", 0.34),
        ("navy-entry", "Maritime Navy Entry Door", "#273852", 0.30),
        ("red-entry", "Heritage Crimson Entry Door", "#7c2d2a", 0.26),
        ("forest-entry", "British Racing Green Door", "#264034", 0.28),
        ("sage-entry", "Craftsman Sage Entry Door", "#7b8e78", 0.36),
        ("slate-entry", "Coastal Slate Blue Entry Door", "#566e80", 0.34),
        ("charcoal-entry", "Charcoal Steel Entry Door", "#3c3f42", 0.38),
        ("white-entry", "Crisp White Entry Door", "#f3f2ee", 0.32),
        ("alabaster-int", "Warm Alabaster Interior Door", "#ede7da", 0.36),
        ("putty-int", "Warm Putty Interior Door", "#c4bab0", 0.38),
        ("bronze-clad", "Dark Bronze Clad Window & Door", "#463d35", 0.36),
        ("terra-entry", "Terracotta Entry Door", "#a85c42", 0.34),
    ] {
        reg.add(
            MatSpec::new(
                format!("dr-pt-{slug}"),
                label,
                "Doors & Windows/Painted Doors",
                color,
                "fiber",
                (24.0, 24.0),
                rough,
                0.0,
                0.02,
            )
            .p_str("style", "paper"),
        );
    }

    // 18b. Wall & Ceiling Paneling (Shiplap, T&G Soffit/Ceiling, Beadboard)
    for &(slug, label, color, boards, grain, rough) in &[
        ("white-6", "Farmhouse White 6\" Shiplap", "#f2f0ea", 8.0, 0.22, 0.56),
        ("alabaster-6", "Warm Alabaster 6\" Shiplap", "#ece6d9", 8.0, 0.22, 0.58),
        ("dove-6", "Dove Gray 6\" Shiplap", "#c2c5c6", 8.0, 0.24, 0.58),
        ("charcoal-6", "Charcoal Accent 6\" Shiplap", "#3e4144", 8.0, 0.26, 0.62),
        ("navy-6", "Coastal Navy 6\" Shiplap", "#2b3d56", 8.0, 0.24, 0.58),
        ("sage-6", "Botanical Sage 6\" Shiplap", "#8e9f8c", 8.0, 0.24, 0.58),
        ("cedar-6", "Natural Cedar 6\" Shiplap", "#a8724a", 8.0, 0.85, 0.72),
        ("whitewash-6", "Whitewashed Pine 6\" Shiplap", "#d8d0c2", 8.0, 0.75, 0.74),
        ("driftwood-6", "Driftwood Reclaimed 6\" Shiplap", "#9e9487", 8.0, 0.88, 0.80),
        ("smoked-6", "Smoked Oak 6\" Shiplap", "#6c5b4a", 8.0, 0.82, 0.70),
        ("knotty-pine-8", "Knotty Pine 8\" Wide Shiplap", "#cfa36a", 6.0, 0.85, 0.68),
        ("fir-6", "Clear Douglas Fir 6\" Shiplap", "#c28c5c", 8.0, 0.78, 0.62),
    ] {
        reg.add(
            MatSpec::new(
                format!("pnl-ship-{slug}"),
                label,
                "Wood/Wall & Ceiling Paneling",
                color,
                "lap-siding",
                (48.0, 48.0),
                rough,
                0.0,
                0.42,
            )
            .p_num("boards", boards)
            .p_num("grain", grain)
            .p_num("shadow", 0.38),
        );
    }
    for &(slug, label, color, grain, joint, rows, jw, rough) in &[
        ("tg-cedar", "Tongue & Groove Cedar Ceiling 6\"", "#a87148", "#724627", "#3f2614", 8.0, 2.2, 0.60),
        ("tg-fir", "Tongue & Groove Douglas Fir Ceiling 4\"", "#c28c5c", "#8b5830", "#4f311a", 12.0, 2.0, 0.56),
        ("tg-pine", "Tongue & Groove Knotty Pine Ceiling 6\"", "#d4ab72", "#9e733e", "#5b4122", 8.0, 2.2, 0.60),
        ("tg-cypress", "Tongue & Groove Cypress Soffit 6\"", "#b89566", "#82623c", "#4b3821", 8.0, 2.2, 0.64),
        ("tg-whitewash", "Whitewashed Pine Vaulted Ceiling 6\"", "#dcd4c5", "#b2a795", "#7d7468", 8.0, 2.2, 0.68),
        ("tg-hemlock", "Clear Western Hemlock Ceiling 4\"", "#c9ad88", "#967a56", "#5a4832", 12.0, 2.0, 0.54),
        ("tg-smoked", "Smoked Oak Ceiling Planks 6\"", "#6e5c4b", "#45372b", "#261e17", 8.0, 2.2, 0.62),
        ("slat-oak", "Acoustic White Oak Wood Slats", "#c6a67c", "#927048", "#1e1f21", 18.0, 6.5, 0.64),
        ("slat-walnut", "Acoustic American Walnut Wood Slats", "#684a37", "#3f2a1d", "#1b1c1e", 18.0, 6.5, 0.58),
        ("slat-cedar", "Architectural Cedar Slat Ceiling", "#a87048", "#724527", "#1c1c1e", 16.0, 6.0, 0.66),
        ("slat-smoked", "Acoustic Smoked Oak Wood Slats", "#5f5043", "#3a3028", "#191a1c", 18.0, 6.5, 0.64),
        ("slat-black", "Charred Black Architectural Wood Slats", "#32302e", "#1d1b1a", "#141517", 18.0, 6.5, 0.72),
    ] {
        reg.add(
            MatSpec::new(
                format!("pnl-{slug}"),
                label,
                "Wood/Wall & Ceiling Paneling",
                color,
                "wood-planks",
                (48.0, 48.0),
                rough,
                0.0,
                0.48,
            )
            .p_str("color2", grain)
            .p_str("joint", joint)
            .p_num("rows", rows)
            .p_num("rings", rows * 3.5)
            .p_num("boards", 0.6)
            .p_num("variation", 0.10)
            .p_num("jointWidth", jw)
            .p_num("bevel", 1.8)
            .p_num("figure", 1.15)
            .p_num("cathedral", 0.25),
        );
    }
    for &(slug, label, color, battens, grain) in &[
        ("white", "Painted White Beadboard 3\"", "#f2f1ec", 12.0, 0.18),
        ("cream", "Antique Cream Beadboard 3\"", "#eae1ce", 12.0, 0.18),
        ("coastal-blue", "Porch Ceiling Haint Blue Beadboard", "#bfd5dc", 12.0, 0.20),
        ("sage", "Cottage Sage Beadboard 3\"", "#95a592", 12.0, 0.20),
        ("dove", "Dove Gray Beadboard 3\"", "#c4c7c8", 12.0, 0.20),
        ("navy", "Nautical Navy Beadboard 3\"", "#2c3d56", 12.0, 0.20),
        ("charcoal", "Charcoal Wainscot Beadboard 3\"", "#404347", 12.0, 0.22),
        ("pine", "Natural Clear Pine Beadboard 3\"", "#d4ad76", 12.0, 0.78),
        ("cedar", "Western Cedar Beadboard 3\"", "#a8724a", 12.0, 0.80),
        ("whitewash", "Whitewashed Beadboard 3\"", "#dbd3c4", 12.0, 0.65),
        ("pewter", "Pewter Painted Beadboard 4\"", "#82878b", 9.0, 0.20),
        ("putty", "Warm Putty Beadboard 4\"", "#c4bab0", 9.0, 0.20),
    ] {
        reg.add(
            MatSpec::new(
                format!("pnl-bb-{slug}"),
                label,
                "Wood/Wall & Ceiling Paneling",
                color,
                "board-batten",
                (36.0, 36.0),
                0.56,
                0.0,
                0.46,
            )
            .p_num("battens", battens)
            .p_num("width", 0.14)
            .p_num("grain", grain),
        );
    }

    // 18c. Site Fencing & Landscape Retaining Walls
    for &(slug, label, color, grain, horiz, rows, jw) in &[
        ("cedar-vert", "Vertical Cedar Privacy Fence", "#a87248", "#724627", false, 9.0, 2.5),
        ("cedar-aged", "Weathered Silver Cedar Fence", "#968e82", "#686158", false, 9.0, 2.5),
        ("redwood-vert", "California Redwood Privacy Fence", "#964f38", "#622e1d", false, 9.0, 2.5),
        ("pt-vert", "Pressure-Treated Pine Fence", "#b29c70", "#826e49", false, 9.0, 2.5),
        ("cedar-horiz", "Modern Horizontal Cedar Slat Fence", "#a87148", "#724527", true, 12.0, 5.5),
        ("dark-horiz", "Charcoal Stained Horizontal Slat Fence", "#3d3c3a", "#252423", true, 12.0, 5.5),
        ("black-ranch", "Black Painted Ranch Rail Fence", "#27292b", "#1a1b1d", true, 8.0, 4.0),
        ("white-picket", "White Painted Wood Fence", "#f0efe9", "#d6d4cd", false, 12.0, 4.0),
        ("cypress-horiz", "Natural Cypress Horizontal Fence", "#b89566", "#82623c", true, 12.0, 5.0),
        ("espresso-vert", "Espresso Stained Privacy Fence", "#4c392e", "#2d2018", false, 9.0, 2.5),
        ("ipe-horiz", "Modern Brazilian Ipe Slat Screen", "#6c4830", "#422919", true, 14.0, 6.0),
        ("driftwood-horiz", "Coastal Driftwood Horizontal Fence", "#a29a8e", "#746c62", true, 12.0, 5.0),
    ] {
        let mut m = MatSpec::new(
            format!("site-fnc-{slug}"),
            label,
            "Site/Fencing & Retaining",
            color,
            "wood-planks",
            (54.0, 54.0),
            0.84,
            0.0,
            0.46,
        )
        .p_str("color2", grain)
        .p_str("joint", "#1e1d1b")
        .p_num("rows", rows)
        .p_num("rings", rows * 3.5)
        .p_num("boards", 0.5)
        .p_num("variation", 0.14)
        .p_num("jointWidth", jw)
        .p_num("bevel", 1.5)
        .p_num("figure", 1.25)
        .p_num("cathedral", 0.3);
        if !horiz {
            m = m.angle(90.0);
        }
        reg.add(m);
    }

    for &(slug, label, c1, c2, joint, pal) in &[
        ("ret-gray", "Split-Face Retaining Wall Block Gray", "#8e9192", "#747779", "#4a4d4f", &["#949798", "#808385", "#a0a3a4", "#727577"][..]),
        ("ret-buff", "Split-Face Retaining Wall Block Buff", "#c6b79c", "#ab9b80", "#6c6458", &["#cdbea3", "#b8a88c", "#d6c8ae", "#a6977c"]),
        ("ret-charcoal", "Split-Face Retaining Wall Block Charcoal", "#4c4f52", "#3a3d40", "#26282a", &["#505356", "#424548", "#5b5e62", "#383a3d"]),
        ("ret-autumn", "Split-Face Retaining Wall Autumn Blend", "#a48b72", "#826b56", "#52473d", &["#ad9276", "#8c7d6e", "#ba9e7c", "#74685e"]),
        ("ret-limestone", "Limestone Garden Retaining Wall", "#cfc5b4", "#b5aa98", "#7c756b", &["#d6ccbb", "#c2b8a6", "#dfd6c6", "#b2a896"]),
        ("ret-basalt", "Dark Basalt Landscape Block Wall", "#3c4044", "#2e3135", "#202225", &["#404448", "#34383c", "#4a4e52", "#2c2f33"]),
    ] {
        reg.add(
            MatSpec::new(
                format!("site-{slug}"),
                label,
                "Site/Fencing & Retaining",
                c1,
                "ashlar",
                (48.0, 48.0),
                0.94,
                0.0,
                0.86,
            )
            .p_str("color2", c2)
            .p_str("joint", joint)
            .p_list("palette", pal)
            .p_num("courses", 8.0)
            .p_num("aspect", 2.4)
            .p_num("heightVar", 0.05)
            .p_num("widthVar", 0.15)
            .p_num("jointWidth", 3.5)
            .p_num("rough", 1.3)
            .p_num("pillow", 0.65)
            .p_num("variation", 0.12),
        );
    }

    // 18d. Fireplaces & Hearth Finishes
    for &(slug, label, c1, c2, joint, bond) in &[
        ("fbox-buff", "Refractory Firebox Brick (Buff)", "#ccb892", "#b29c76", "#9a9080", "running"),
        ("fbox-soot", "Seasoned Soot-Darkened Firebox Brick", "#6e6458", "#473f38", "#524c44", "running"),
        ("fbox-charcoal", "Charcoal Refractory Firebox Brick", "#3e4042", "#2b2c2e", "#26282a", "running"),
        ("fbox-stack", "Modern Stacked Buff Firebrick", "#c7b28c", "#ad9772", "#8e8578", "stack"),
        ("fbox-red", "Traditional Red Firebrick", "#944d3c", "#6c3629", "#7c756c", "running"),
        ("fbox-aged", "Antiqued Aged Clay Firebrick", "#9a7a62", "#685040", "#7d7468", "running"),
    ] {
        reg.add(
            MatSpec::new(
                format!("fp-{slug}"),
                label,
                "Fireplaces",
                c1,
                "brick",
                (24.0, 24.0),
                0.94,
                0.0,
                0.60,
            )
            .p_str("color2", c2)
            .p_str("joint", joint)
            .p_str("bond", bond)
            .p_num("cols", 3.0)
            .p_num("courses", 10.0)
            .p_num("jointWidth", 3.2)
            .p_num("variation", 0.16)
            .p_num("flash", 0.35),
        );
    }
    for &(slug, label, color, joint, pal) in &[
        ("fbox-hb-buff", "Herringbone Buff Firebox Brick", "#cab58e", "#948b7c", &["#d0bc96", "#bca57e", "#c4ae86", "#a8926e"][..]),
        ("fbox-hb-soot", "Herringbone Seasoned Firebox Brick", "#6c6256", "#4a443c", &["#766a5c", "#585046", "#645a4e", "#464038"]),
        ("fbox-hb-char", "Herringbone Charcoal Firebox Brick", "#3c3e40", "#26282a", &["#444648", "#323436", "#3a3c3e", "#292b2d"]),
        ("fbox-hb-red", "Herringbone Traditional Red Firebox", "#964e3c", "#746e66", &["#a25642", "#844232", "#904a38", "#74392b"]),
    ] {
        reg.add(
            MatSpec::new(
                format!("fp-{slug}"),
                label,
                "Fireplaces",
                color,
                "pavers",
                (30.0, 30.0),
                0.94,
                0.0,
                0.62,
            )
            .p_str("joint", joint)
            .p_str("surface", "terracotta")
            .p_str("pattern", "herringbone")
            .p_list("palette", pal)
            .p_num("rows", 8.0)
            .p_num("cols", 4.0)
            .p_num("jointWidth", 3.0)
            .p_num("variation", 0.16),
        );
    }
    for &(slug, label, color, tex, rough, metal, bump) in &[
        ("hearth-blue", "Honed Bluestone Hearth Slab", "#657179", "concrete", 0.56, 0.0, 0.14),
        ("hearth-basalt", "Honed Black Basalt Hearth Slab", "#333639", "concrete", 0.50, 0.0, 0.12),
        ("hearth-lime", "Cast Limestone Mantel Surround", "#dfd6c4", "stucco", 0.80, 0.0, 0.22),
        ("hearth-conc", "Board-Formed Concrete Hearth Surround", "#a6a39c", "concrete", 0.78, 0.0, 0.28),
        ("hearth-steel", "Hot-Rolled Blackened Steel Surround", "#2e3134", "brushed", 0.44, 0.78, 0.08),
        ("hearth-bronze", "Patina Bronze Fireplace Surround", "#54453a", "brushed", 0.46, 0.74, 0.10),
        ("hearth-plaster", "Troweled Lime Fireplace Surround", "#ebe5d9", "stucco", 0.72, 0.0, 0.24),
        ("hearth-slate", "Thermal-Finish Charcoal Slate Hearth", "#3d4145", "concrete", 0.64, 0.0, 0.22),
    ] {
        let mut m = MatSpec::new(
            format!("fp-{slug}"),
            label,
            "Fireplaces",
            color,
            tex,
            (48.0, 48.0),
            rough,
            metal,
            bump,
        );
        if tex == "concrete" {
            m = m.p_num("stain", 0.14).p_num("pits", 0.28).p_num("broom", 0.0);
        } else if tex == "stucco" {
            m = m.p_num("cells", 14.0).p_num("roughness", 0.32);
        } else if tex == "brushed" {
            m = m.p_num("streak", 0.14);
        }
        reg.add(m);
    }
}

// ---------------------------------------------------------------------------
// PART 2: TRIM & MOLDING PROFILES (~352 new -> ~372 total)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Pt {
    x: f64,
    y: f64,
}

fn pt(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

fn cross2(a: Pt, b: Pt, c: Pt) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn dist2(a: Pt, b: Pt) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

/// Parametric 2D cross-section builder for moldings.
/// Points trace counter-clockwise starting at `(0, y0)`, moving along the
/// bottom edge, up the decorative front face, and closing at `(0, y1)`.
struct ProfileBuilder {
    pts: Vec<Pt>,
}

impl ProfileBuilder {
    fn new(x0: f64, y0: f64) -> Self {
        Self {
            pts: vec![pt(x0, y0)],
        }
    }

    fn last(&self) -> Pt {
        *self.pts.last().expect("profile has at least one point")
    }

    fn line_to(&mut self, x: f64, y: f64) -> &mut Self {
        let p = pt(x, y);
        if dist2(self.last(), p) > 1e-4 {
            self.pts.push(p);
        }
        self
    }

    /// Cubic Bezier from current point through control points `c1`, `c2` to `end`.
    fn cubic(&mut self, c1: Pt, c2: Pt, end: Pt, segs: usize) -> &mut Self {
        let p0 = self.last();
        for i in 1..=segs {
            let t = i as f64 / segs as f64;
            let u = 1.0 - t;
            let x = u * u * u * p0.x
                + 3.0 * u * u * t * c1.x
                + 3.0 * u * t * t * c2.x
                + t * t * t * end.x;
            let y = u * u * u * p0.y
                + 3.0 * u * u * t * c1.y
                + 3.0 * u * t * t * c2.y
                + t * t * t * end.y;
            self.line_to(x, y);
        }
        self
    }

    /// Circular arc centered at `(cx, cy)` with radii `(rx, ry)` from `a0` to `a1` radians.
    fn arc(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, a0: f64, a1: f64, segs: usize) -> &mut Self {
        for i in 1..=segs {
            let t = i as f64 / segs as f64;
            let a = a0 + (a1 - a0) * t;
            self.line_to(cx + rx * a.cos(), cy + ry * a.sin());
        }
        self
    }

    /// Convex quarter-ellipse (ovolo) going from current `(x0, y0)` to `(x1, y1)`.
    /// Bulges outward (+x) when ascending.
    fn ovolo_to(&mut self, x1: f64, y1: f64, segs: usize) -> &mut Self {
        let p0 = self.last();
        let dx = x1 - p0.x;
        let dy = y1 - p0.y;
        let k = 0.55228;
        let (c1, c2) = if dx < 0.0 {
            // Moving inward (toward wall) while ascending: bulge outward-up
            (pt(p0.x, p0.y + dy * k), pt(x1 - dx * k, y1))
        } else {
            // Moving outward while ascending: bulge outward-down
            (pt(p0.x + dx * k, p0.y), pt(x1, y1 - dy * k))
        };
        self.cubic(c1, c2, pt(x1, y1), segs)
    }

    /// Concave quarter-ellipse (cavetto / cove) going from current `(x0, y0)` to `(x1, y1)`.
    fn cove_to(&mut self, x1: f64, y1: f64, segs: usize) -> &mut Self {
        let p0 = self.last();
        let dx = x1 - p0.x;
        let dy = y1 - p0.y;
        let k = 0.55228;
        let (c1, c2) = if dx < 0.0 {
            // Moving inward while ascending: scoop inward
            (pt(p0.x + dx * k, p0.y), pt(x1, y1 - dy * k))
        } else {
            // Moving outward (like crown cove) while ascending: scoop inward-up
            (pt(p0.x, p0.y + dy * k), pt(x1 - dx * k, y1))
        };
        self.cubic(c1, c2, pt(x1, y1), segs)
    }

    /// S-curve cyma from current `(x0, y0)` to `(x1, y1)`.
    /// `recta = true` starts concave then finishes convex; `false` (reversa) is opposite.
    fn cyma_to(&mut self, x1: f64, y1: f64, recta: bool, segs: usize) -> &mut Self {
        let p0 = self.last();
        let mid = pt((p0.x + x1) * 0.5, (p0.y + y1) * 0.5);
        let half = (segs / 2).max(3);
        if recta {
            self.cove_to(mid.x, mid.y, half);
            self.ovolo_to(x1, y1, half);
        } else {
            self.ovolo_to(mid.x, mid.y, half);
            self.cove_to(x1, y1, half);
        }
        self
    }

    /// Projecting half-round bead between current `(x0, y0)` and `(x0, y1)` projecting by `proj`.
    fn bead_to(&mut self, y1: f64, proj: f64, segs: usize) -> &mut Self {
        let p0 = self.last();
        let cy = (p0.y + y1) * 0.5;
        let ry = (y1 - p0.y) * 0.5;
        let pi = std::f64::consts::PI;
        self.arc(p0.x, cy, proj, ry, -pi * 0.5, pi * 0.5, segs)
    }

    /// Recessed concave flute between current `(x0, y0)` and `(x0, y1)` indented by `depth`.
    fn flute_to(&mut self, y1: f64, depth: f64, segs: usize) -> &mut Self {
        let p0 = self.last();
        let cy = (p0.y + y1) * 0.5;
        let ry = (y1 - p0.y) * 0.5;
        let pi = std::f64::consts::PI;
        self.arc(p0.x, cy, depth, ry, pi * 1.5, pi * 0.5, segs)
    }

    /// Clean and normalize vertices:
    /// - Clamp tiny negative x to 0
    /// - Drop near-duplicate consecutive points
    /// - Drop near-collinear vertices (so `cap_triangles` clips every ear!)
    fn finish(mut self) -> Vec<Pt> {
        for p in &mut self.pts {
            p.x = (p.x * 10000.0).round() / 10000.0;
            p.y = (p.y * 10000.0).round() / 10000.0;
            if p.x.abs() < 1e-6 {
                p.x = 0.0;
            }
            if p.y.abs() < 1e-6 {
                p.y = 0.0;
            }
        }
        // Remove consecutive duplicates (including wrap-around)
        let mut clean: Vec<Pt> = Vec::with_capacity(self.pts.len());
        for p in self.pts {
            if clean.last().is_none_or(|&q| dist2(p, q) > 1e-4) {
                clean.push(p);
            }
        }
        while clean.len() > 1 && dist2(*clean.first().unwrap(), *clean.last().unwrap()) <= 1e-4 {
            clean.pop();
        }
        // Iteratively remove any collinear vertex (where |cross| < 1e-7)
        loop {
            let n = clean.len();
            if n <= 3 {
                break;
            }
            let mut removed = false;
            for i in 0..n {
                let a = clean[(i + n - 1) % n];
                let b = clean[i];
                let c = clean[(i + 1) % n];
                if cross2(a, b, c).abs() < 1e-7 {
                    clean.remove(i);
                    removed = true;
                    break;
                }
            }
            if !removed {
                break;
            }
        }
        clean
    }
}

/// Exact mirror of `src/moldings.rs::cap_triangles` ear-clipping count, used
/// by build-time assertions so every profile is guaranteed to match
/// `native/tests.c`'s `drawn == count(pts) * 12 - 4` check.
fn cap_triangles_count(outline: &[Pt]) -> usize {
    let mut ring = outline.to_vec();
    let mut count = 0usize;
    while ring.len() >= 3 {
        let n = ring.len();
        let mut clipped = false;
        for i in 0..n {
            let a = ring[(i + n - 1) % n];
            let b = ring[i];
            let c = ring[(i + 1) % n];
            if cross2(a, b, c) < 1e-10 {
                continue;
            }
            if (2..n - 1).any(|j| {
                let q = ring[(i + j) % n];
                cross2(a, b, q) >= -1e-9
                    && cross2(b, c, q) >= -1e-9
                    && cross2(c, a, q) >= -1e-9
            }) {
                continue;
            }
            count += 1;
            ring.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            break;
        }
    }
    count
}

fn segs_intersect(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let o1 = cross2(a, b, c);
    let o2 = cross2(a, b, d);
    let o3 = cross2(c, d, a);
    let o4 = cross2(c, d, b);
    (o1 * o2 < -1e-12) && (o3 * o4 < -1e-12)
}

fn polygon_area(pts: &[Pt]) -> f64 {
    let n = pts.len();
    let mut sum = 0.0;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        sum += a.x * b.y - b.x * a.y;
    }
    0.5 * sum
}

fn validate_profile_geometry(id: &str, kind: &str, size: f64, depth: f64, pts: &[Pt]) {
    assert!(
        (3..=64).contains(&pts.len()),
        "profile {id} has {} points (must be 3..=64)",
        pts.len()
    );
    assert!(size > 0.0 && size <= 36.0 && depth > 0.0 && depth <= 24.0, "bad dims for {id}");
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in pts {
        assert!(p.x.is_finite() && p.y.is_finite(), "non-finite pt in {id}");
        assert!(p.x >= -1e-5, "negative x={} in {id}", p.x);
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    assert!(min_x.abs() < 1e-3, "profile {id} not flush to wall x=0 (min_x={min_x})");
    assert!(
        (max_x - depth).abs() < 0.02,
        "profile {id} max_x={max_x} != depth={depth}"
    );
    assert!(
        ((max_y - min_y) - size).abs() < 0.02,
        "profile {id} span={} != size={size}",
        max_y - min_y
    );
    if kind == "crown" {
        assert!(
            max_y.abs() < 1e-3 && (min_y + size).abs() < 0.02,
            "crown profile {id} y range [{min_y}, {max_y}] must be [-{size}, 0]"
        );
    } else {
        assert!(
            min_y.abs() < 1e-3 && (max_y - size).abs() < 0.02,
            "profile {id} y range [{min_y}, {max_y}] must be [0, {size}]"
        );
    }
    let area = polygon_area(pts);
    assert!(area > 1e-4, "profile {id} not CCW positive area ({area})");
    // Non-self-intersecting check
    let n = pts.len();
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            assert!(
                !segs_intersect(a, b, pts[j], pts[(j + 1) % n]),
                "profile {id} self-intersects between edges {i} and {j}"
            );
        }
    }
    let caps = cap_triangles_count(pts);
    assert_eq!(
        caps,
        pts.len() - 2,
        "profile {id} ear-clipped {caps} tris, expected {}",
        pts.len() - 2
    );
}

struct ProfileRegistry<'a> {
    profiles: PlanEdit<'a>,
    ids: HashSet<String>,
    labels: HashSet<(String, String)>,
    added: usize,
}

impl<'a> ProfileRegistry<'a> {
    fn new(profiles: PlanEdit<'a>) -> Self {
        let mut ids = HashSet::new();
        let mut labels = HashSet::new();
        for item in profiles.view().children() {
            let id = item.id().to_str().expect("utf8 id").to_string();
            let folder = item.text(c"folder").to_str().expect("utf8 folder").to_string();
            let label = item.text(c"label").to_str().expect("utf8 label").to_string();
            assert!(ids.insert(id), "duplicate existing profile id");
            labels.insert((folder, label));
        }
        Self {
            profiles,
            ids,
            labels,
            added: 0,
        }
    }

    fn add(
        &mut self,
        id: impl Into<String>,
        kind: &'static str,
        folder: &'static str,
        label: impl Into<String>,
        size: f64,
        depth: f64,
        unit_cost: f64,
        pts: Vec<Pt>,
    ) {
        let id = id.into();
        let label = label.into();
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            "profile id must be kebab-case ASCII: {id}"
        );
        assert!(!label.is_empty() && label.len() <= 96, "bad label: {label}");
        assert!(unit_cost > 0.1 && unit_cost < 100.0, "bad cost {unit_cost} for {id}");
        validate_profile_geometry(&id, kind, size, depth, &pts);
        assert!(self.ids.insert(id.clone()), "duplicate profile id: {id}");
        assert!(
            self.labels.insert((folder.to_string(), label.clone())),
            "duplicate profile label '{label}' in folder '{folder}'"
        );

        let mut obj = Owned::empty_object();
        {
            let mut e = obj.edit();
            set_str(&mut e, c"id", &id);
            set_str(&mut e, c"kind", kind);
            set_str(&mut e, c"label", &label);
            set_num(&mut e, c"size", size);
            set_num(&mut e, c"unitCost", (unit_cost * 100.0).round() / 100.0);
            let mut pts_arr = Owned::empty_array();
            {
                let mut pe = pts_arr.edit();
                for p in &pts {
                    let mut po = Owned::empty_object();
                    {
                        let mut pte = po.edit();
                        set_num(&mut pte, c"x", p.x);
                        set_num(&mut pte, c"y", p.y);
                    }
                    pe.append_owned(po);
                }
            }
            e.replace(c"pts", pts_arr);
            set_str(&mut e, c"folder", folder);
            set_num(&mut e, c"depth", depth);
        }
        assert!(self.profiles.append_owned(obj), "failed to append profile {id}");
        self.added += 1;
    }
}

/// Format an inch dimension as clean architectural fraction (e.g. `5 1/4"`).
fn fmt_in(v: f64) -> String {
    let sixteenths = (v * 16.0).round() as i32;
    let whole = sixteenths / 16;
    let rem = sixteenths % 16;
    if rem == 0 {
        return format!("{whole}\"");
    }
    let (num, den) = match rem {
        8 => (1, 2),
        4 => (1, 4),
        12 => (3, 4),
        2 => (1, 8),
        6 => (3, 8),
        10 => (5, 8),
        14 => (7, 8),
        n => (n, 16),
    };
    if whole == 0 {
        format!("{num}/{den}\"")
    } else {
        format!("{whole} {num}/{den}\"")
    }
}

fn cost_for(size: f64, depth: f64, complexity: f64) -> f64 {
    let raw = 0.55 + (size * depth).powf(0.68) * 0.48 * complexity;
    (raw * 20.0).round() / 20.0
}

// --- Real Profile Section Generators ---

fn shape_base_ogee(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let body = h * 0.68;
    b.line_to(d, 0.0)
        .line_to(d, body)
        .cove_to(d * 0.72, body + h * 0.08, 4)
        .line_to(d * 0.72, body + h * 0.11)
        .cyma_to(d * 0.28, h - h * 0.02, false, 8)
        .line_to(d * 0.22, h)
        .line_to(0.0, h);
    b.finish()
}

fn shape_base_double_ogee(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let y1 = h * 0.56;
    let y2 = h * 0.76;
    b.line_to(d, 0.0)
        .line_to(d, y1)
        .cyma_to(d * 0.68, y2 - h * 0.02, true, 6)
        .line_to(d * 0.68, y2 + h * 0.02)
        .cyma_to(d * 0.30, h - h * 0.02, false, 6)
        .line_to(d * 0.24, h)
        .line_to(0.0, h);
    b.finish()
}

fn shape_base_stepped(h: f64, d: f64, steps: usize) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let body = h * 0.72;
    b.line_to(d, 0.0).line_to(d, body);
    let top_h = h - body;
    for s in 1..=steps {
        let t = s as f64 / (steps as f64 + 0.35);
        let x = d * (1.0 - t * 0.72);
        let y_prev = body + top_h * ((s - 1) as f64 / steps as f64);
        let y_next = body + top_h * (s as f64 / steps as f64);
        b.line_to(x, y_prev + top_h * 0.06).line_to(x, y_next);
    }
    b.line_to(0.0, h);
    b.finish()
}

fn shape_base_craftsman_bevel(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d, 0.0)
        .line_to(d, h * 0.76)
        .line_to(d * 0.78, h * 0.80)
        .line_to(d * 0.78, h * 0.90)
        .line_to(d * 0.42, h)
        .line_to(0.0, h);
    b.finish()
}

fn shape_base_reveal(h: f64, d: f64, grooves: usize) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d, 0.0);
    let top_start = h * 0.74;
    let g_h = (h * 0.045).clamp(0.12, 0.25);
    let g_d = d * 0.32;
    for i in 0..grooves {
        let y = top_start + i as f64 * (g_h * 2.2);
        if y + g_h * 1.4 < h {
            b.line_to(d, y)
                .line_to(d - g_d, y)
                .line_to(d - g_d, y + g_h)
                .line_to(d, y + g_h);
        }
    }
    b.line_to(d, h - 0.06)
        .line_to(d - 0.06, h)
        .line_to(0.0, h);
    b.finish()
}

fn shape_base_shadow_gap(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let gap = (h * 0.10).clamp(0.25, 0.45);
    b.line_to(d, 0.0)
        .line_to(d, h - gap)
        .line_to(d * 0.35, h - gap)
        .line_to(d * 0.35, h)
        .line_to(0.0, h);
    b.finish()
}

fn shape_base_beaded(h: f64, d: f64, double: bool) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let body = h * 0.72;
    b.line_to(d, 0.0).line_to(d, body);
    if double {
        b.line_to(d * 0.76, body + h * 0.02)
            .bead_to(body + h * 0.11, d * 0.16, 4)
            .line_to(d * 0.62, body + h * 0.13)
            .bead_to(body + h * 0.22, d * 0.14, 4)
            .ovolo_to(d * 0.28, h, 3);
    } else {
        b.line_to(d * 0.72, body + h * 0.02)
            .bead_to(body + h * 0.16, d * 0.22, 5)
            .ovolo_to(d * 0.32, h, 3);
    }
    b.line_to(0.0, h);
    b.finish()
}

fn shape_base_lambs_tongue(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let y1 = h * 0.64;
    b.line_to(d, 0.0)
        .line_to(d, y1)
        .ovolo_to(d * 0.78, y1 + h * 0.06, 3)
        .line_to(d * 0.52, y1 + h * 0.22)
        .cove_to(d * 0.36, h - h * 0.04, 4)
        .line_to(d * 0.28, h)
        .line_to(0.0, h);
    b.finish()
}

fn shape_base_sanitary_cove(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d, 0.0)
        .line_to(d, h * 0.08)
        .cove_to(d * 0.62, h * 0.26, 5)
        .line_to(d * 0.62, h - d * 0.28)
        .ovolo_to(d * 0.30, h, 4)
        .line_to(0.0, h);
    b.finish()
}

fn shape_base_clamshell(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d, 0.0)
        .line_to(d, h * 0.35)
        .cubic(pt(d, h * 0.72), pt(d * 0.72, h * 0.96), pt(d * 0.26, h), 8)
        .line_to(0.0, h);
    b.finish()
}

fn shape_base_victorian(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let y1 = h * 0.50;
    b.line_to(d, 0.0)
        .line_to(d, y1)
        .line_to(d * 0.84, y1 + h * 0.03)
        .bead_to(y1 + h * 0.11, d * 0.14, 4)
        .cove_to(d * 0.66, y1 + h * 0.24, 4)
        .line_to(d * 0.72, y1 + h * 0.27)
        .cyma_to(d * 0.32, h - h * 0.03, false, 6)
        .line_to(d * 0.24, h)
        .line_to(0.0, h);
    b.finish()
}

// --- Crown Profiles (y in [-h, 0], wall at x=0, ceiling at y=0) ---

fn shape_crown_cyma(h: f64, d: f64, recta: bool) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, -h);
    let foot = (d * 0.10).clamp(0.14, 0.42);
    let top_f = (h * 0.08).clamp(0.14, 0.38);
    b.line_to(foot, -h)
        .ovolo_to(foot * 1.45, -h + top_f * 0.9, 3)
        .line_to(foot * 1.55, -h + top_f * 1.3)
        .cyma_to(d - foot * 0.8, -top_f * 1.2, recta, 10)
        .line_to(d - foot * 0.4, -top_f)
        .line_to(d, -top_f)
        .line_to(d, 0.0)
        .line_to(0.0, 0.0);
    b.finish()
}

fn shape_crown_cove(h: f64, d: f64, stepped: bool) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, -h);
    let foot = (d * 0.10).clamp(0.14, 0.38);
    let top_f = (h * 0.08).clamp(0.14, 0.35);
    b.line_to(foot, -h);
    if stepped {
        b.line_to(foot, -h + top_f)
            .line_to(foot * 1.6, -h + top_f)
            .line_to(foot * 1.6, -h + top_f * 1.7)
            .cove_to(d - foot * 1.2, -top_f * 1.5, 8)
            .line_to(d - foot * 1.2, -top_f * 0.8)
            .line_to(d, -top_f * 0.8);
    } else {
        b.line_to(foot * 1.1, -h + top_f * 0.9)
            .cove_to(d, -top_f, 10);
    }
    b.line_to(d, 0.0).line_to(0.0, 0.0);
    b.finish()
}

fn shape_crown_stepped(h: f64, d: f64, steps: usize) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, -h);
    for i in 0..steps {
        let x0 = d * (i as f64 + 1.0) / steps as f64;
        let y0 = -h * (1.0 - i as f64 / steps as f64);
        let y1 = -h * (1.0 - (i as f64 + 1.0) / steps as f64);
        b.line_to(x0, y0).line_to(x0, y1);
    }
    b.line_to(0.0, 0.0);
    b.finish()
}

fn shape_crown_chamfer(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, -h);
    let foot = (d * 0.14).clamp(0.18, 0.45);
    let top_f = (h * 0.12).clamp(0.18, 0.42);
    b.line_to(foot, -h)
        .line_to(foot, -h + top_f)
        .line_to(d - foot * 0.5, -top_f)
        .line_to(d, -top_f)
        .line_to(d, 0.0)
        .line_to(0.0, 0.0);
    b.finish()
}

fn shape_crown_ornate(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, -h);
    let f = (d * 0.08).clamp(0.15, 0.35);
    let t = (h * 0.07).clamp(0.14, 0.34);
    b.line_to(f, -h)
        .line_to(f, -h + t)
        .ovolo_to(f * 2.2, -h + t * 2.4, 4)
        .line_to(f * 2.4, -h + t * 3.0)
        .cyma_to(d * 0.56, -h * 0.46, true, 6)
        .line_to(d * 0.62, -h * 0.44)
        .cove_to(d - f * 1.4, -t * 1.8, 5)
        .line_to(d - f * 0.8, -t * 1.1)
        .line_to(d, -t * 1.1)
        .line_to(d, 0.0)
        .line_to(0.0, 0.0);
    b.finish()
}

fn shape_crown_light_cove(h: f64, d: f64) -> Vec<Pt> {
    // Indirect LED cove crown with upper valance lip and ceiling shadow reveal
    let mut b = ProfileBuilder::new(0.0, -h);
    let lip = (h * 0.24).clamp(0.45, 1.1);
    let wall = (d * 0.16).clamp(0.32, 0.65);
    b.line_to(wall, -h)
        .cove_to(d, -lip, 8)
        .line_to(d, -lip * 0.35)
        .line_to(d - wall * 0.8, -lip * 0.35)
        .line_to(d - wall * 0.8, -lip * 0.72)
        .line_to(wall * 1.4, -lip * 0.72)
        .line_to(wall * 1.4, 0.0)
        .line_to(0.0, 0.0);
    b.finish()
}

fn shape_crown_craftsman(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, -h);
    b.line_to(d * 0.24, -h)
        .line_to(d * 0.24, -h * 0.78)
        .line_to(d * 0.58, -h * 0.62)
        .line_to(d * 0.58, -h * 0.34)
        .line_to(d, -h * 0.22)
        .line_to(d, 0.0)
        .line_to(0.0, 0.0);
    b.finish()
}

fn shape_crown_builtup(h: f64, d: f64) -> Vec<Pt> {
    // 2-piece built-up crown + lower frieze astragal
    let mut b = ProfileBuilder::new(0.0, -h);
    b.line_to(d * 0.16, -h)
        .line_to(d * 0.16, -h * 0.84)
        .bead_to(-h * 0.74, d * 0.08, 4)
        .line_to(d * 0.26, -h * 0.70)
        .cyma_to(d * 0.78, -h * 0.24, true, 8)
        .line_to(d * 0.82, -h * 0.16)
        .line_to(d, -h * 0.14)
        .line_to(d, 0.0)
        .line_to(0.0, 0.0);
    b.finish()
}

// --- Chair Rail, Wainscot Cap, Picture Rail & Plate Rail ---

fn shape_chair_colonial(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.48, 0.0)
        .ovolo_to(d * 0.76, h * 0.16, 4)
        .line_to(d * 0.80, h * 0.26)
        .bead_to(h * 0.74, d * 0.20, 6)
        .line_to(d * 0.76, h * 0.82)
        .ovolo_to(d * 0.48, h, 4)
        .line_to(0.0, h);
    b.finish()
}

fn shape_chair_ogee(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.42, 0.0)
        .cyma_to(d * 0.86, h * 0.34, false, 6)
        .line_to(d, h * 0.44)
        .line_to(d, h * 0.64)
        .cyma_to(d * 0.50, h, true, 6)
        .line_to(0.0, h);
    b.finish()
}

fn shape_chair_craftsman(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.65, 0.0)
        .line_to(d * 0.65, h * 0.20)
        .line_to(d, h * 0.24)
        .line_to(d, h * 0.82)
        .line_to(d * 0.72, h)
        .line_to(0.0, h);
    b.finish()
}

fn shape_chair_bevel(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.60, 0.0)
        .line_to(d, h * 0.18)
        .line_to(d, h * 0.82)
        .line_to(d * 0.60, h)
        .line_to(0.0, h);
    b.finish()
}

fn shape_wainscot_rabbet(h: f64, d: f64) -> Vec<Pt> {
    // True rabbeted wainscot cap that overlaps top edge of paneling
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let rab_x = (d * 0.36).clamp(0.32, 0.52);
    let rab_y = (h * 0.32).clamp(0.32, 0.55);
    b.line_to(rab_x, 0.0)
        .line_to(rab_x, rab_y * 0.25)
        .line_to(d * 0.80, rab_y * 0.25)
        .ovolo_to(d, h * 0.55, 4)
        .ovolo_to(d * 0.68, h, 4)
        .line_to(0.0, h);
    b.finish()
}

fn shape_picture_rail_hook(h: f64, d: f64) -> Vec<Pt> {
    // Classic picture rail with rounded upper hook bulb
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.45, 0.0)
        .cove_to(d * 0.68, h * 0.42, 4)
        .ovolo_to(d, h * 0.72, 4)
        .ovolo_to(d * 0.65, h, 4)
        .line_to(d * 0.42, h)
        .line_to(d * 0.42, h * 0.82)
        .line_to(d * 0.22, h * 0.82)
        .line_to(d * 0.22, h)
        .line_to(0.0, h);
    b.finish()
}

fn shape_plate_rail(h: f64, d: f64) -> Vec<Pt> {
    // Wall-mounted plate rail shelf with front lip and plate groove
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let back_t = (d * 0.24).clamp(0.50, 0.75);
    let shelf_y = h * 0.72;
    b.line_to(back_t, 0.0)
        .line_to(back_t, shelf_y - h * 0.14)
        .cove_to(d * 0.90, shelf_y, 5)
        .line_to(d, shelf_y)
        .line_to(d, h)
        .line_to(d * 0.82, h)
        .line_to(d * 0.82, shelf_y + (h - shelf_y) * 0.55)
        .line_to(d * 0.55, shelf_y + (h - shelf_y) * 0.55)
        .line_to(d * 0.55, h * 0.94)
        .line_to(0.0, h * 0.94)
        .line_to(0.0, h);
    b.finish()
}

// --- Boards ---

fn shape_board_eased(h: f64, d: f64, ease: f64) -> Vec<Pt> {
    let e = ease.min(d * 0.35).min(h * 0.20);
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d - e, 0.0)
        .line_to(d, e)
        .line_to(d, h - e)
        .line_to(d - e, h)
        .line_to(0.0, h);
    b.finish()
}

fn shape_board_beaded(h: f64, d: f64, double: bool) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let bead_h = (h * 0.09).clamp(0.22, 0.42);
    let recess = d * 0.14;
    b.line_to(d - recess, 0.0)
        .bead_to(bead_h, recess, 4)
        .line_to(d - recess * 0.7, bead_h + 0.06)
        .line_to(d, bead_h + 0.12);
    if double {
        b.line_to(d, h - bead_h - 0.12)
            .line_to(d - recess, h - bead_h - 0.06)
            .bead_to(h, recess, 4);
    } else {
        b.line_to(d, h - 0.06).line_to(d - 0.06, h);
    }
    b.line_to(0.0, h);
    b.finish()
}

fn shape_board_shiplap(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let lap = (h * 0.08).clamp(0.32, 0.50);
    b.line_to(d * 0.50, 0.0)
        .line_to(d * 0.50, lap)
        .line_to(d, lap)
        .line_to(d, h - lap)
        .line_to(d * 0.50, h - lap)
        .line_to(d * 0.50, h)
        .line_to(0.0, h);
    b.finish()
}

fn shape_board_vgroove(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let ch = (d * 0.28).clamp(0.14, 0.24);
    b.line_to(d - ch, 0.0)
        .line_to(d, ch)
        .line_to(d, h - ch)
        .line_to(d - ch, h)
        .line_to(0.0, h);
    b.finish()
}

// --- Casings (Door & Window Trim) ---

fn shape_casing_colonial(h: f64, d: f64) -> Vec<Pt> {
    // Classic 356-style Colonial casing: high outer edge, cyma dip, beaded inner edge
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.62, 0.0)
        .ovolo_to(d * 0.72, h * 0.12, 3)
        .cove_to(d * 0.56, h * 0.26, 3)
        .line_to(d * 0.58, h * 0.42)
        .cyma_to(d, h * 0.78, false, 6)
        .line_to(d, h * 0.90)
        .ovolo_to(d * 0.64, h, 4)
        .line_to(0.0, h);
    b.finish()
}

fn shape_casing_stepped(h: f64, d: f64, tiers: usize) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    for i in 0..tiers {
        let t0 = i as f64 / tiers as f64;
        let t1 = (i + 1) as f64 / tiers as f64;
        let x = d * (0.58 + 0.42 * (i as f64 / (tiers - 1).max(1) as f64));
        b.line_to(x, h * t0).line_to(x, h * t1);
    }
    b.line_to(0.0, h);
    b.finish()
}

fn shape_casing_fluted(h: f64, d: f64, flutes: usize) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let margin = h * 0.16;
    let span = h - 2.0 * margin;
    let pitch = span / flutes as f64;
    let f_w = pitch * 0.62;
    let f_d = (d * 0.22).clamp(0.10, 0.22);
    b.line_to(d, 0.0).line_to(d, margin);
    for i in 0..flutes {
        let y0 = margin + i as f64 * pitch + (pitch - f_w) * 0.5;
        b.line_to(d, y0).flute_to(y0 + f_w, f_d, 4);
    }
    b.line_to(d, h - 0.05)
        .line_to(d - 0.05, h)
        .line_to(0.0, h);
    b.finish()
}

fn shape_casing_reeded(h: f64, d: f64, reeds: usize) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let margin = h * 0.16;
    let span = h - 2.0 * margin;
    let pitch = span / reeds as f64;
    let r_proj = (d * 0.18).clamp(0.09, 0.18);
    let base_x = d - r_proj;
    b.line_to(base_x, 0.0).line_to(base_x, margin);
    for i in 0..reeds {
        let y0 = margin + i as f64 * pitch;
        b.bead_to(y0 + pitch * 0.85, r_proj, 4)
            .line_to(base_x, y0 + pitch);
    }
    b.line_to(base_x, h).line_to(0.0, h);
    b.finish()
}

fn shape_casing_backband(h: f64, d: f64) -> Vec<Pt> {
    // Rabbeted backband profile with wall-flush back and ogee outer edge
    let mut c = ProfileBuilder::new(0.0, 0.0);
    c.line_to(d * 0.48, 0.0)
        .line_to(d * 0.48, h * 0.44)
        .line_to(d * 0.84, h * 0.44)
        .ovolo_to(d, h * 0.64, 4)
        .cyma_to(d * 0.58, h, true, 6)
        .line_to(0.0, h);
    c.finish()
}

fn shape_casing_brickmold(h: f64, d: f64) -> Vec<Pt> {
    // Classic 180-style exterior brickmold with stepped cove & ovolo
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.64, 0.0)
        .line_to(d * 0.64, h * 0.24)
        .cove_to(d, h * 0.50, 5)
        .line_to(d, h * 0.76)
        .ovolo_to(d * 0.58, h, 5)
        .line_to(0.0, h);
    b.finish()
}

// --- Quarter Round, Shoe, Cove, Base Cap & Panel Moldings ---

fn shape_quarter_round(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d, 0.0)
        .arc(0.0, 0.0, d, h, 0.0, std::f64::consts::FRAC_PI_2, 8);
    b.finish()
}

fn shape_cove_inside(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d, 0.0)
        .line_to(d, h * 0.14)
        .cove_to(d * 0.14, h, 8)
        .line_to(0.0, h);
    b.finish()
}

fn shape_half_round(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let pi = std::f64::consts::PI;
    b.arc(0.0, h * 0.5, d, h * 0.5, -pi * 0.5, pi * 0.5, 10);
    b.finish()
}

fn shape_panel_bolection(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.42, 0.0)
        .ovolo_to(d, h * 0.34, 5)
        .line_to(d, h * 0.50)
        .cyma_to(d * 0.40, h * 0.90, true, 6)
        .line_to(d * 0.32, h)
        .line_to(0.0, h);
    b.finish()
}

fn shape_astragal(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.45, 0.0)
        .line_to(d * 0.45, h * 0.20)
        .bead_to(h * 0.80, d * 0.55, 8)
        .line_to(d * 0.45, h)
        .line_to(0.0, h);
    b.finish()
}

// --- Window Stools, Aprons, Sills ---

fn shape_window_stool(h: f64, d: f64, ogee: bool) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.82, 0.0);
    if ogee {
        b.cyma_to(d, h * 0.58, false, 6)
            .ovolo_to(d * 0.80, h, 4);
    } else {
        b.ovolo_to(d, h * 0.50, 5)
            .ovolo_to(d * 0.80, h, 5);
    }
    b.line_to(0.0, h);
    b.finish()
}

fn shape_exterior_sill(h: f64, d: f64) -> Vec<Pt> {
    // Sloped exterior sill with underside drip kerf
    let mut b = ProfileBuilder::new(0.0, 0.0);
    let drop = h * 0.24;
    b.line_to(d * 0.70, 0.0)
        .line_to(d * 0.70, h * 0.14)
        .line_to(d * 0.82, h * 0.14)
        .line_to(d * 0.82, 0.0)
        .line_to(d, 0.0)
        .line_to(d, h - drop)
        .line_to(0.0, h);
    b.finish()
}

// --- Handrails & Half-Wall Caps ---

fn shape_handrail_breadloaf(h: f64, d: f64) -> Vec<Pt> {
    // Classic 6010-style colonial handrail with side finger-grip coves
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.76, 0.0)
        .line_to(d * 0.84, h * 0.18)
        .cove_to(d * 0.72, h * 0.44, 4)
        .ovolo_to(d, h * 0.68, 4)
        .ovolo_to(d * 0.56, h, 5)
        .line_to(0.0, h);
    b.finish()
}

fn shape_handrail_oval(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.42, 0.0)
        .ovolo_to(d, h * 0.50, 6)
        .ovolo_to(d * 0.42, h, 6)
        .line_to(0.0, h);
    b.finish()
}

fn shape_wall_cap(h: f64, d: f64, ogee: bool) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.86, 0.0);
    if ogee {
        b.cyma_to(d, h * 0.52, true, 6)
            .ovolo_to(d * 0.84, h, 4);
    } else {
        b.line_to(d, h * 0.18)
            .line_to(d, h * 0.82)
            .line_to(d * 0.86, h);
    }
    b.line_to(0.0, h);
    b.finish()
}

// --- Exterior Water Table, Belly Band & Drip Cap ---

fn shape_water_table(h: f64, d: f64, beaded: bool) -> Vec<Pt> {
    // Exterior sloped water table with underside drip bevel
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.76, 0.0)
        .line_to(d, h * 0.08);
    if beaded {
        b.line_to(d, h * 0.52)
            .line_to(d * 0.84, h * 0.56)
            .bead_to(h * 0.70, d * 0.14, 4)
            .line_to(d * 0.78, h * 0.74);
    } else {
        b.line_to(d, h * 0.66);
    }
    b.line_to(d * 0.42, h).line_to(0.0, h);
    b.finish()
}

fn shape_drip_cap(h: f64, d: f64) -> Vec<Pt> {
    let mut b = ProfileBuilder::new(0.0, 0.0);
    b.line_to(d * 0.72, 0.0)
        .line_to(d * 0.72, h * 0.18)
        .line_to(d * 0.84, h * 0.18)
        .line_to(d * 0.84, 0.0)
        .line_to(d, 0.0)
        .line_to(d, h * 0.44)
        .line_to(d * 0.28, h)
        .line_to(0.0, h);
    b.finish()
}

fn add_trim_profiles(reg: &mut ProfileRegistry<'_>) {
    // 1. Base Moldings (+60 new -> 67 total with 7 existing)
    let base_folder = "Base Moldings";
    for &(h, d) in &[
        (3.25, 0.5625),
        (4.25, 0.5625),
        (6.25, 0.6875),
        (7.25, 0.75),
        (8.25, 0.75),
        (9.25, 0.875),
    ] {
        reg.add(
            format!("base-col-ogee-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Colonial Ogee Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.10),
            shape_base_ogee(h, d),
        );
    }
    for &(h, d) in &[
        (4.25, 0.625),
        (5.25, 0.6875),
        (6.25, 0.75),
        (7.25, 0.8125),
        (8.25, 0.875),
        (9.25, 0.9375),
    ] {
        reg.add(
            format!("base-dbl-ogee-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Georgian Double-Ogee Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.22),
            shape_base_double_ogee(h, d),
        );
    }
    for &(h, d) in &[
        (4.5, 0.6875),
        (5.5, 0.75),
        (6.5, 0.75),
        (7.5, 0.875),
        (8.5, 0.875),
        (9.5, 1.0),
    ] {
        reg.add(
            format!("base-craft-2s-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Craftsman 2-Step Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.05),
            shape_base_stepped(h, d, 2),
        );
        reg.add(
            format!("base-craft-3s-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Craftsman 3-Step Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.12),
            shape_base_stepped(h, d, 3),
        );
    }
    for &(h, d) in &[
        (4.25, 0.625),
        (5.25, 0.75),
        (6.25, 0.75),
        (7.25, 0.875),
        (8.25, 0.875),
    ] {
        reg.add(
            format!("base-craft-bev-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Mission Beveled Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.04),
            shape_base_craftsman_bevel(h, d),
        );
    }
    for &(h, d) in &[
        (3.0, 0.5),
        (4.0, 0.5625),
        (5.0, 0.625),
        (6.0, 0.75),
        (7.0, 0.75),
        (8.0, 0.875),
    ] {
        reg.add(
            format!("base-mod-rev1-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Modern Single-Reveal Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.02),
            shape_base_reveal(h, d, 1),
        );
    }
    for &(h, d) in &[(4.5, 0.625), (5.5, 0.75), (6.5, 0.75), (7.5, 0.875)] {
        reg.add(
            format!("base-mod-rev2-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Modern Double-Reveal Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.08),
            shape_base_reveal(h, d, 2),
        );
    }
    for &(h, d) in &[(3.5, 0.5), (4.5, 0.625), (5.5, 0.625), (6.5, 0.75), (7.5, 0.75)] {
        reg.add(
            format!("base-mod-shdw-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Architectural Shadow-Gap Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.15),
            shape_base_shadow_gap(h, d),
        );
    }
    for &(h, d) in &[(3.5, 0.5625), (4.25, 0.625), (5.25, 0.6875), (6.25, 0.75), (7.25, 0.8125)] {
        reg.add(
            format!("base-bead1-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Farmhouse Beaded Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.08),
            shape_base_beaded(h, d, false),
        );
    }
    for &(h, d) in &[(5.25, 0.6875), (6.25, 0.75), (7.25, 0.8125), (8.25, 0.875)] {
        reg.add(
            format!("base-bead2-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Coastal Double-Bead Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.16),
            shape_base_beaded(h, d, true),
        );
    }
    for &(h, d) in &[(4.25, 0.625), (5.25, 0.6875), (6.25, 0.75), (7.25, 0.875)] {
        reg.add(
            format!("base-lamb-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Lamb's Tongue Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.14),
            shape_base_lambs_tongue(h, d),
        );
    }
    for &(h, d) in &[(5.5, 0.75), (6.5, 0.8125), (7.5, 0.875), (9.25, 1.0), (11.25, 1.125)] {
        reg.add(
            format!("base-vict-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Victorian High Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.28),
            shape_base_victorian(h, d),
        );
    }
    for &(h, d) in &[(3.25, 0.5625), (4.25, 0.625), (5.25, 0.6875)] {
        reg.add(
            format!("base-clam-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Streamline Clamshell Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.02),
            shape_base_clamshell(h, d),
        );
    }
    for &(h, d) in &[(4.0, 0.75), (5.0, 0.875), (6.0, 0.875)] {
        reg.add(
            format!("base-cove-san-{}", (h * 100.0) as i32),
            "base",
            base_folder,
            format!("Sanitary Cove-Foot Base {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.12),
            shape_base_sanitary_cove(h, d),
        );
    }

    // 2. Crown Moldings (+66 new -> 72 total with 6 existing)
    let crown_folder = "Crown Moldings";
    for &(h, spring_ratio) in &[
        (2.75_f64, 0.78_f64),
        (3.25, 0.78),
        (4.25, 0.76),
        (4.625, 0.76),
        (5.5, 0.76),
        (6.25, 0.76),
        (7.5, 0.76),
        (8.25, 0.76),
        (9.25, 0.76),
    ] {
        let d = (h * spring_ratio * 16.0).round() / 16.0;
        reg.add(
            format!("crn-cyma38-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("Colonial Cyma Crown {} (38/52)", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.12),
            shape_crown_cyma(h, d, true),
        );
    }
    for &(h, spring_ratio) in &[
        (3.25_f64, 0.96_f64),
        (4.25, 0.96),
        (5.25, 0.96),
        (6.25, 0.96),
        (7.25, 0.96),
        (8.25, 0.96),
    ] {
        let d = (h * spring_ratio * 16.0).round() / 16.0;
        reg.add(
            format!("crn-cyma45-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("Georgian Deep Crown {} (45/45)", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.18),
            shape_crown_cyma(h, d, true),
        );
    }
    for &(h, d) in &[
        (3.25, 2.5),
        (4.25, 3.25),
        (5.25, 4.0),
        (6.25, 4.75),
        (7.25, 5.5),
    ] {
        reg.add(
            format!("crn-rev-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("Federal Cyma Reversa Crown {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.16),
            shape_crown_cyma(h, d, false),
        );
    }
    for &(h, d) in &[
        (2.25, 2.0),
        (2.75, 2.5),
        (3.25, 2.875),
        (4.25, 3.75),
        (4.625, 4.0),
        (5.25, 4.5),
        (6.25, 5.25),
        (7.25, 6.0),
    ] {
        reg.add(
            format!("crn-cove-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("Shaker Deep Cove Crown {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.06),
            shape_crown_cove(h, d, false),
        );
    }
    for &(h, d) in &[
        (3.25, 2.75),
        (4.25, 3.5),
        (5.25, 4.25),
        (6.25, 5.0),
        (7.25, 5.75),
    ] {
        reg.add(
            format!("crn-cove-stp-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("Stepped Fillet Cove Crown {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.12),
            shape_crown_cove(h, d, true),
        );
    }
    for &(h, d) in &[
        (2.5, 2.0),
        (3.5, 2.75),
        (4.5, 3.5),
        (5.5, 4.25),
        (6.5, 5.0),
    ] {
        reg.add(
            format!("crn-mod-2s-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("Modern 2-Step Crown {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.05),
            shape_crown_stepped(h, d, 2),
        );
        reg.add(
            format!("crn-deco-3s-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("Art Deco 3-Step Crown {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.14),
            shape_crown_stepped(h, d, 3),
        );
    }
    for &(h, d) in &[(4.5, 3.5), (5.5, 4.5), (7.0, 5.5)] {
        reg.add(
            format!("crn-zig-4s-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("Ziggurat 4-Step Crown {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.20),
            shape_crown_stepped(h, d, 4),
        );
    }
    for &(h, d) in &[(3.0, 2.5), (4.0, 3.25), (5.0, 4.0), (6.0, 4.75)] {
        reg.add(
            format!("crn-chmf-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("Contemporary Chamfer Crown {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.04),
            shape_crown_chamfer(h, d),
        );
    }
    for &(h, d) in &[(3.5, 2.75), (4.5, 3.5), (5.5, 4.25), (6.5, 5.0)] {
        reg.add(
            format!("crn-craft-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("Craftsman Stepped Cornice {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.12),
            shape_crown_craftsman(h, d),
        );
    }
    for &(h, d) in &[(4.5, 3.5), (5.5, 4.25), (6.5, 5.0), (8.0, 6.0), (9.5, 7.25)] {
        reg.add(
            format!("crn-vict-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("Victorian Ornate Crown {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.32),
            shape_crown_ornate(h, d),
        );
    }
    for &(h, d) in &[(5.5, 4.25), (6.5, 5.0), (7.5, 5.75), (9.0, 6.75)] {
        reg.add(
            format!("crn-bup-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("Built-Up 2-Piece Crown {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.35),
            shape_crown_builtup(h, d),
        );
    }
    for &(h, d) in &[(3.5, 3.25), (4.5, 4.0), (5.5, 4.75)] {
        reg.add(
            format!("crn-led-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("LED Indirect Light Cove {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.30),
            shape_crown_light_cove(h, d),
        );
    }
    for &(h, d) in &[(1.5, 1.25), (1.75, 1.5), (2.0, 1.75), (2.75, 2.25)] {
        reg.add(
            format!("crn-bed-{}", (h * 100.0) as i32),
            "crown",
            crown_folder,
            format!("Cabinet Bed Mold {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.05),
            shape_crown_cove(h, d, false),
        );
    }

    // 3. Chair Rails, Wainscot Caps & Picture Rails (+36 new -> 40 total with 4 existing)
    let chair_folder = "Chair Rails";
    for &(h, d) in &[(2.25, 0.875), (2.75, 1.0625), (3.25, 1.1875), (3.5, 1.25), (4.0, 1.375)] {
        reg.add(
            format!("chr-col-{}", (h * 100.0) as i32),
            "chair",
            chair_folder,
            format!("Colonial Astragal Chair Rail {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.14),
            shape_chair_colonial(h, d),
        );
    }
    for &(h, d) in &[(2.5, 1.0), (3.0, 1.125), (3.5, 1.25), (4.25, 1.375)] {
        reg.add(
            format!("chr-ogee-{}", (h * 100.0) as i32),
            "chair",
            chair_folder,
            format!("Georgian Ogee Chair Rail {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.18),
            shape_chair_ogee(h, d),
        );
    }
    for &(h, d) in &[(2.0, 0.875), (2.5, 1.0), (3.0, 1.0625), (3.5, 1.125), (4.0, 1.25)] {
        reg.add(
            format!("chr-craft-{}", (h * 100.0) as i32),
            "chair",
            chair_folder,
            format!("Craftsman Stepped Chair Rail {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.06),
            shape_chair_craftsman(h, d),
        );
    }
    for &(h, d) in &[(2.0, 0.75), (2.5, 0.875), (3.0, 0.875), (3.5, 1.0)] {
        reg.add(
            format!("chr-mod-{}", (h * 100.0) as i32),
            "chair",
            chair_folder,
            format!("Modern Beveled Dado Rail {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.00),
            shape_chair_bevel(h, d),
        );
    }
    for &(h, d) in &[
        (1.0, 1.0),
        (1.125, 1.125),
        (1.375, 1.25),
        (1.5, 1.375),
        (1.75, 1.5),
        (2.0, 1.5),
    ] {
        reg.add(
            format!("chr-wcap-rab-{}", (h * 100.0) as i32),
            "chair",
            chair_folder,
            format!("Rabbeted Wainscot Cap {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.10),
            shape_wainscot_rabbet(h, d),
        );
    }
    for &(h, d) in &[(1.25, 0.875), (1.5, 1.0), (1.75, 1.0), (2.0, 1.125)] {
        reg.add(
            format!("chr-wcap-craft-{}", (h * 100.0) as i32),
            "chair",
            chair_folder,
            format!("Craftsman Wainscot Ledge Cap {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.06),
            shape_chair_craftsman(h, d),
        );
    }
    for &(h, d) in &[(1.375, 0.75), (1.5, 0.8125), (2.0, 0.9375), (2.25, 1.0)] {
        reg.add(
            format!("chr-pic-hook-{}", (h * 100.0) as i32),
            "chair",
            chair_folder,
            format!("Hook-Groove Picture Rail {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.14),
            shape_picture_rail_hook(h, d),
        );
    }
    for &(h, d) in &[(2.5, 2.25), (3.0, 2.75), (3.5, 3.25), (4.0, 3.5)] {
        reg.add(
            format!("chr-plate-{}", (h * 100.0) as i32),
            "chair",
            chair_folder,
            format!("Display Plate Rail Shelf {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.24),
            shape_plate_rail(h, d),
        );
    }

    // 4. Boards (+28 new -> 31 total with 3 existing)
    let board_folder = "Boards";
    for &(nom, h, d) in &[
        ("1x2", 1.5, 0.75),
        ("1x3", 2.5, 0.75),
        ("1x5", 4.5, 0.75),
        ("1x10", 9.25, 0.75),
        ("1x12", 11.25, 0.75),
        ("5-4x4", 3.5, 1.0),
        ("5-4x6", 5.5, 1.0),
        ("5-4x8", 7.25, 1.0),
        ("5-4x10", 9.25, 1.0),
        ("5-4x12", 11.25, 1.0),
        ("2x4", 3.5, 1.5),
        ("2x6", 5.5, 1.5),
        ("2x8", 7.25, 1.5),
        ("2x10", 9.25, 1.5),
    ] {
        let nom_lbl = nom.replace("5-4", "5/4");
        reg.add(
            format!("brd-s4s-{nom}"),
            "board",
            board_folder,
            format!("{nom_lbl} S4S Board {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 0.85),
            shape_board_eased(h, d, 0.05),
        );
    }
    for &(nom, h, d) in &[("1x4", 3.5, 0.75), ("1x6", 5.5, 0.75), ("1x8", 7.25, 0.75), ("1x10", 9.25, 0.75)] {
        reg.add(
            format!("brd-chmf-{nom}"),
            "board",
            board_folder,
            format!("{nom} Chamfered Trim Board {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 0.92),
            shape_board_eased(h, d, 0.18),
        );
        reg.add(
            format!("brd-bead-{nom}"),
            "board",
            board_folder,
            format!("{nom} Double-Bead Board {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.02),
            shape_board_beaded(h, d, true),
        );
    }
    for &(nom, h, d) in &[("1x6", 5.5, 0.75), ("1x8", 7.25, 0.75), ("1x10", 9.25, 0.75)] {
        reg.add(
            format!("brd-ship-{nom}"),
            "board",
            board_folder,
            format!("{nom} Shiplap Board {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.00),
            shape_board_shiplap(h, d),
        );
        reg.add(
            format!("brd-vgrv-{nom}"),
            "board",
            board_folder,
            format!("{nom} V-Groove Plank {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 0.98),
            shape_board_vgroove(h, d),
        );
    }

    // 5. Casings (+50 new)
    let casing_folder = "Casings";
    for &(h, d) in &[
        (2.25, 0.625),
        (2.5, 0.6875),
        (2.75, 0.6875),
        (3.25, 0.75),
        (3.5, 0.75),
        (4.25, 0.875),
        (4.5, 0.875),
    ] {
        reg.add(
            format!("csg-col-{}", (h * 100.0) as i32),
            "casing",
            casing_folder,
            format!("Colonial Ogee Casing {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.12),
            shape_casing_colonial(h, d),
        );
    }
    for &(h, d) in &[
        (2.5, 0.6875),
        (3.0, 0.75),
        (3.25, 0.75),
        (3.5, 0.75),
        (4.25, 0.875),
        (4.5, 0.875),
        (5.25, 0.875),
    ] {
        reg.add(
            format!("csg-shkr-{}", (h * 100.0) as i32),
            "casing",
            casing_folder,
            format!("Craftsman Shaker Casing {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 0.96),
            shape_board_eased(h, d, 0.08),
        );
    }
    for &(h, d) in &[(2.75, 0.75), (3.25, 0.75), (3.5, 0.8125), (4.25, 0.875), (4.5, 0.9375)] {
        reg.add(
            format!("csg-stp2-{}", (h * 100.0) as i32),
            "casing",
            casing_folder,
            format!("Mission 2-Step Casing {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.06),
            shape_casing_stepped(h, d, 2),
        );
        reg.add(
            format!("csg-stp3-{}", (h * 100.0) as i32),
            "casing",
            casing_folder,
            format!("Art Deco 3-Step Casing {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.12),
            shape_casing_stepped(h, d, 3),
        );
    }
    for &(h, d, fl) in &[
        (3.25, 0.75, 3),
        (3.5, 0.75, 3),
        (4.25, 0.875, 4),
        (4.5, 0.875, 4),
        (5.25, 0.875, 5),
    ] {
        reg.add(
            format!("csg-flute-{}", (h * 100.0) as i32),
            "casing",
            casing_folder,
            format!("Fluted Pilaster Casing {} ({fl}-Flute)", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.24),
            shape_casing_fluted(h, d, fl),
        );
    }
    for &(h, d, rd) in &[(3.25, 0.75, 4), (3.5, 0.75, 4), (4.5, 0.875, 5)] {
        reg.add(
            format!("csg-reed-{}", (h * 100.0) as i32),
            "casing",
            casing_folder,
            format!("Federal Reeded Casing {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.22),
            shape_casing_reeded(h, d, rd),
        );
    }
    for &(h, d) in &[(2.25, 0.5625), (2.5, 0.625), (3.25, 0.6875), (3.5, 0.6875)] {
        reg.add(
            format!("csg-ranch-{}", (h * 100.0) as i32),
            "casing",
            casing_folder,
            format!("Ranch Clamshell Casing {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.00),
            shape_base_clamshell(h, d),
        );
    }
    for &(h, d) in &[(2.5, 0.625), (3.0, 0.6875), (3.5, 0.75), (4.0, 0.75)] {
        reg.add(
            format!("csg-mod-rev-{}", (h * 100.0) as i32),
            "casing",
            casing_folder,
            format!("Modern Shadow-Reveal Casing {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.06),
            shape_base_reveal(h, d, 1),
        );
    }
    for &(h, d) in &[(1.25, 1.0), (1.5, 1.125), (1.75, 1.25), (2.0, 1.375), (2.25, 1.5)] {
        reg.add(
            format!("csg-bbnd-{}", (h * 100.0) as i32),
            "casing",
            casing_folder,
            format!("Rabbeted Ogee Backband {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.18),
            shape_casing_backband(h, d),
        );
    }
    for &(h, d) in &[(2.0, 1.25), (2.25, 1.375), (3.5, 1.25), (4.5, 1.375)] {
        reg.add(
            format!("csg-brkm-{}", (h * 100.0) as i32),
            "casing",
            casing_folder,
            format!("Exterior Brickmold Casing {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.14),
            shape_casing_brickmold(h, d),
        );
    }
    for &(h, d) in &[(3.25, 0.75), (4.25, 0.875)] {
        reg.add(
            format!("csg-bead-{}", (h * 100.0) as i32),
            "casing",
            casing_folder,
            format!("Beaded Farmhouse Casing {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.08),
            shape_board_beaded(h, d, false),
        );
    }

    // 6. Base Caps & Shoes (+26 new)
    let shoe_folder = "Base Caps & Shoes";
    for &r in &[0.375, 0.5, 0.625, 0.75, 1.0, 1.25] {
        reg.add(
            format!("qtr-rnd-{}", (r * 1000.0) as i32),
            "base",
            shoe_folder,
            format!("Quarter Round {}", fmt_in(r)),
            r,
            r,
            cost_for(r, r, 0.88),
            shape_quarter_round(r, r),
        );
    }
    for &(h, d) in &[(0.875, 0.5), (1.0, 0.625), (1.25, 0.75)] {
        reg.add(
            format!("shoe-cls-{}", (h * 1000.0) as i32),
            "base",
            shoe_folder,
            format!("Classic Base Shoe {} x {}", fmt_in(d), fmt_in(h)),
            h,
            d,
            cost_for(h, d, 0.90),
            shape_quarter_round(h, d),
        );
    }
    for &(h, d) in &[(0.75, 0.5), (1.0, 0.5)] {
        reg.add(
            format!("shoe-mod-{}", (h * 1000.0) as i32),
            "base",
            shoe_folder,
            format!("Modern Square Base Shoe {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 0.86),
            shape_board_eased(h, d, 0.04),
        );
    }
    for &(h, d) in &[(0.75, 0.5), (1.0, 0.625)] {
        reg.add(
            format!("shoe-cove-{}", (h * 1000.0) as i32),
            "base",
            shoe_folder,
            format!("Cove Base Shoe {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 0.94),
            shape_cove_inside(h, d),
        );
    }
    for &r in &[0.5, 0.75, 1.0, 1.25, 1.5] {
        reg.add(
            format!("cove-in-{}", (r * 1000.0) as i32),
            "base",
            shoe_folder,
            format!("Inside Corner Cove {}", fmt_in(r)),
            r,
            r,
            cost_for(r, r, 0.92),
            shape_cove_inside(r, r),
        );
    }
    for &(h, d) in &[(1.25, 0.6875), (1.375, 0.75), (1.625, 0.875), (2.0, 1.0)] {
        reg.add(
            format!("bcap-ogee-{}", (h * 1000.0) as i32),
            "base",
            shoe_folder,
            format!("Colonial Ogee Base Cap {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.08),
            shape_base_ogee(h, d),
        );
    }
    for &(h, d) in &[(1.25, 0.75), (1.5, 0.875), (1.75, 1.0), (2.25, 1.125)] {
        reg.add(
            format!("bcap-craft-{}", (h * 1000.0) as i32),
            "base",
            shoe_folder,
            format!("Craftsman Stepped Base Cap {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.04),
            shape_base_stepped(h, d, 2),
        );
    }

    // 7. Panel & Wall Moldings (+28 new)
    let panel_folder = "Panel & Wall Moldings";
    for &(h, d) in &[(0.875, 0.5), (1.125, 0.625), (1.375, 0.75), (1.625, 0.875), (2.0, 1.0)] {
        reg.add(
            format!("pnl-bolec-{}", (h * 1000.0) as i32),
            "panel",
            panel_folder,
            format!("Bolection Raised Panel Mold {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.16),
            shape_panel_bolection(h, d),
        );
    }
    for &(h, d) in &[(0.75, 0.4375), (1.0, 0.5625), (1.25, 0.625), (1.5, 0.75), (2.0, 0.875)] {
        reg.add(
            format!("pnl-ogee-{}", (h * 1000.0) as i32),
            "panel",
            panel_folder,
            format!("Ogee Applied Panel Mold {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.10),
            shape_chair_ogee(h, d),
        );
    }
    for &(h, d) in &[(0.75, 0.5), (1.0, 0.625), (1.25, 0.75), (1.75, 0.875)] {
        reg.add(
            format!("pnl-mod-{}", (h * 1000.0) as i32),
            "panel",
            panel_folder,
            format!("Modern Stepped Panel Frame {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.02),
            shape_casing_stepped(h, d, 2),
        );
    }
    for &(h, d) in &[(0.5, 0.25), (0.75, 0.375), (1.0, 0.5), (1.25, 0.625), (1.5, 0.75)] {
        reg.add(
            format!("pnl-half-{}", (h * 1000.0) as i32),
            "panel",
            panel_folder,
            format!("Half-Round Bead Mold {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 0.92),
            shape_half_round(h, d),
        );
    }
    for &(h, d) in &[(1.0, 0.5), (1.25, 0.625), (1.5, 0.75), (1.75, 0.875)] {
        reg.add(
            format!("pnl-astr-{}", (h * 1000.0) as i32),
            "panel",
            panel_folder,
            format!("Classical Astragal Mold {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.12),
            shape_astragal(h, d),
        );
    }
    for &(h, d) in &[(1.125, 0.25), (1.375, 0.25), (1.75, 0.3125)] {
        reg.add(
            format!("pnl-lat-{}", (h * 1000.0) as i32),
            "panel",
            panel_folder,
            format!("Flat Lattice Strip {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 0.82),
            shape_board_eased(h, d, 0.03),
        );
    }
    for &(h, d) in &[(1.5, 0.5), (2.5, 0.625)] {
        reg.add(
            format!("pnl-bat-{}", (h * 1000.0) as i32),
            "panel",
            panel_folder,
            format!("Wainscot Wall Batten {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 0.92),
            shape_board_eased(h, d, 0.10),
        );
    }

    // 8. Sills, Stools & Aprons (+20 new)
    let sill_folder = "Sills, Stools & Aprons";
    for &(h, d) in &[(0.75, 2.25), (0.875, 3.25), (1.0, 4.25), (1.0, 5.25), (1.125, 6.25)] {
        reg.add(
            format!("sill-stool-bn-{}", (d * 100.0) as i32),
            "sill",
            sill_folder,
            format!("Bullnose Window Stool {} Deep", fmt_in(d)),
            h,
            d,
            cost_for(h, d, 1.12),
            shape_window_stool(h, d, false),
        );
    }
    for &(h, d) in &[(0.875, 3.25), (1.0, 4.25), (1.0, 5.25), (1.125, 6.25)] {
        reg.add(
            format!("sill-stool-og-{}", (d * 100.0) as i32),
            "sill",
            sill_folder,
            format!("Ogee Window Stool {} Deep", fmt_in(d)),
            h,
            d,
            cost_for(h, d, 1.18),
            shape_window_stool(h, d, true),
        );
    }
    for &(h, d) in &[(2.25, 0.75), (2.75, 0.75), (3.25, 0.875), (3.75, 0.875)] {
        reg.add(
            format!("sill-apr-col-{}", (h * 100.0) as i32),
            "sill",
            sill_folder,
            format!("Colonial Ogee Window Apron {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.08),
            shape_casing_colonial(h, d),
        );
    }
    for &(h, d) in &[(2.5, 0.75), (3.5, 0.875), (4.25, 0.875)] {
        reg.add(
            format!("sill-apr-craft-{}", (h * 100.0) as i32),
            "sill",
            sill_folder,
            format!("Craftsman Tapered Apron {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.02),
            shape_base_craftsman_bevel(h, d),
        );
    }
    for &(h, d) in &[(1.5, 3.5), (1.75, 4.5), (2.0, 5.5), (2.25, 6.5)] {
        reg.add(
            format!("sill-ext-{}", (d * 100.0) as i32),
            "sill",
            sill_folder,
            format!("Sloped Exterior Sub-Sill {} Deep", fmt_in(d)),
            h,
            d,
            cost_for(h, d, 1.24),
            shape_exterior_sill(h, d),
        );
    }

    // 9. Handrails & Half-Wall Caps (+16 new)
    let rail_folder = "Handrails & Caps";
    for &(h, d) in &[(2.25, 2.25), (2.375, 2.5), (2.625, 2.75)] {
        reg.add(
            format!("rail-col-{}", (h * 1000.0) as i32),
            "handrail",
            rail_folder,
            format!("Colonial Breadloaf Handrail {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.45),
            shape_handrail_breadloaf(h, d),
        );
    }
    for &(h, d) in &[(1.625, 2.25), (1.75, 2.5), (2.0, 2.75)] {
        reg.add(
            format!("rail-oval-{}", (h * 1000.0) as i32),
            "handrail",
            rail_folder,
            format!("Low-Profile Oval Handrail {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.32),
            shape_handrail_oval(h, d),
        );
    }
    for &(h, d) in &[(1.5, 1.5), (1.75, 1.75)] {
        reg.add(
            format!("rail-rnd-{}", (h * 1000.0) as i32),
            "handrail",
            rail_folder,
            format!("Round Wall-Mount Handrail {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.20),
            shape_half_round(h, d),
        );
    }
    for &(h, d) in &[(1.5, 2.25), (1.75, 2.5), (2.0, 2.75)] {
        reg.add(
            format!("rail-mod-{}", (h * 1000.0) as i32),
            "handrail",
            rail_folder,
            format!("Modern Rectangular Handrail {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.25),
            shape_board_eased(h, d, 0.14),
        );
    }
    for &(h, d) in &[(1.0, 5.5), (1.125, 6.5), (1.25, 7.25)] {
        reg.add(
            format!("cap-kw-bn-{}", (d * 100.0) as i32),
            "handrail",
            rail_folder,
            format!("Bullnose Kneewall Cap {} Wide", fmt_in(d)),
            h,
            d,
            cost_for(h, d, 1.28),
            shape_window_stool(h, d, false),
        );
    }
    for &(h, d) in &[(1.125, 5.5), (1.25, 6.5)] {
        reg.add(
            format!("cap-kw-og-{}", (d * 100.0) as i32),
            "handrail",
            rail_folder,
            format!("Ogee Half-Wall Cap {} Wide", fmt_in(d)),
            h,
            d,
            cost_for(h, d, 1.34),
            shape_wall_cap(h, d, true),
        );
    }

    // 10. Exterior Trim, Water Tables & Cornices (+22 new)
    let ext_folder = "Exterior Trim & Cornices";
    for &(h, d) in &[(2.25, 1.25), (3.25, 1.5), (4.25, 1.75), (5.25, 1.75), (7.25, 2.0)] {
        reg.add(
            format!("ext-wtbl-{}", (h * 100.0) as i32),
            "exterior",
            ext_folder,
            format!("Sloped Water Table {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.18),
            shape_water_table(h, d, false),
        );
    }
    for &(h, d) in &[(3.5, 1.5), (5.5, 1.75), (7.25, 2.0)] {
        reg.add(
            format!("ext-belly-{}", (h * 100.0) as i32),
            "exterior",
            ext_folder,
            format!("Beaded Belly Band {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.22),
            shape_water_table(h, d, true),
        );
    }
    for &(h, d) in &[(1.125, 1.625), (1.625, 2.0), (2.0, 2.5)] {
        reg.add(
            format!("ext-drip-{}", (h * 1000.0) as i32),
            "exterior",
            ext_folder,
            format!("Window Header Drip Cap {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.10),
            shape_drip_cap(h, d),
        );
    }
    for &(h, d) in &[(3.5, 1.5), (4.5, 1.75), (5.5, 2.0)] {
        reg.add(
            format!("ext-hdr-craft-{}", (h * 100.0) as i32),
            "exterior",
            ext_folder,
            format!("Craftsman Exterior Header {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.16),
            shape_base_stepped(h, d, 3),
        );
    }
    // Exterior eave/rake/soffit moldings use kind="crown" (mount at ceiling/soffit y=0)
    for &(h, d) in &[(2.5, 2.0), (3.5, 2.75), (4.5, 3.5)] {
        reg.add(
            format!("ext-rake-{}", (h * 100.0) as i32),
            "crown",
            ext_folder,
            format!("Exterior Rake Bed Mold {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.15),
            shape_crown_cove(h, d, true),
        );
    }
    for &(h, d) in &[(5.5, 4.25), (7.25, 5.5), (9.25, 7.0)] {
        reg.add(
            format!("ext-corn-{}", (h * 100.0) as i32),
            "crown",
            ext_folder,
            format!("Exterior Eave Cyma Cornice {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.28),
            shape_crown_cyma(h, d, true),
        );
    }
    for &(h, d) in &[(2.0, 1.75), (3.0, 2.5)] {
        reg.add(
            format!("ext-soffit-{}", (h * 100.0) as i32),
            "crown",
            ext_folder,
            format!("Exterior Soffit Cove {}", fmt_in(h)),
            h,
            d,
            cost_for(h, d, 1.06),
            shape_crown_cove(h, d, false),
        );
    }
}

// ---------------------------------------------------------------------------
// Final verification pass
// ---------------------------------------------------------------------------

fn snapshot_ids(list: PlanRef<'_>) -> Vec<String> {
    list.children()
        .map(|item| item.id().to_str().expect("utf8 id").to_string())
        .collect()
}

fn verify_extended_catalog(
    root: PlanRef<'_>,
    orig_materials: &[String],
    orig_profiles: &[String],
    generators: &HashSet<String>,
) {
    let materials = root.field(c"materials");
    let profiles = root.field(c"trim").field(c"profiles");

    // 1. Existing entries remain first and in exact original order.
    let all_mat_ids = snapshot_ids(materials);
    assert!(
        all_mat_ids.len() >= orig_materials.len() + 2600,
        "expected >= 2600 new materials, got {} new ({} total)",
        all_mat_ids.len() - orig_materials.len(),
        all_mat_ids.len()
    );
    assert_eq!(
        &all_mat_ids[..orig_materials.len()],
        orig_materials,
        "existing materials order/entries must remain untouched"
    );

    let all_prof_ids = snapshot_ids(profiles);
    assert!(
        (360..=400).contains(&all_prof_ids.len()),
        "expected ~370 total trim profiles, got {}",
        all_prof_ids.len()
    );
    assert_eq!(
        &all_prof_ids[..orig_profiles.len()],
        orig_profiles,
        "existing trim profiles order/entries must remain untouched"
    );

    // 2. Verify all 47 procedural generators are used, all new materials have
    //    valid texture/color/textureParams consistency, and no em dashes exist.
    let mut gen_counts: HashMap<String, usize> = HashMap::new();
    let mut seen_mat_ids = HashSet::new();
    let mut new_textured = 0usize;
    for (idx, item) in materials.children().enumerate() {
        let key = item.key().expect("material object key").to_str().unwrap();
        let id = item.id().to_str().unwrap();
        assert_eq!(key, id, "material key/id mismatch: {key} != {id}");
        assert!(seen_mat_ids.insert(id.to_string()), "duplicate material id {id}");

        let tex = item.text(c"texture").to_str().unwrap();
        if !tex.is_empty() && generators.contains(tex) {
            *gen_counts.entry(tex.to_string()).or_insert(0) += 1;
        }

        if idx >= orig_materials.len() {
            let name = item.text(c"name").to_str().unwrap();
            let cat = item.text(c"category").to_str().unwrap();
            let color = item.text(c"color").to_str().unwrap();
            assert!(!name.is_empty() && !cat.is_empty());
            assert_hex(color);
            assert!(
                generators.contains(tex),
                "new material {id} missing valid procedural generator: {tex}"
            );
            let tp = item.field(c"textureParams");
            assert_eq!(
                tp.text(c"color").to_str().unwrap(),
                color,
                "textureParams.color mismatch for {id}"
            );
            assert!(tp.num(c"seed") >= 1.0, "missing positive seed for {id}");
            let tile = item.field(c"tile");
            assert!(
                tile.count() == 2 && tile.at(0).scalar_number() > 0.0 && tile.at(1).scalar_number() > 0.0,
                "invalid tile for {id}"
            );
            new_textured += 1;
        }
    }
    assert!(
        new_textured >= 2600,
        "expected >= 2600 new procedurally textured finishes, got {new_textured}"
    );
    for g in generators {
        assert!(
            gen_counts.get(g).copied().unwrap_or(0) > 0,
            "procedural generator '{g}' unused across catalog"
        );
    }

    // 3. Verify all trim profiles have unique IDs and valid bounds.
    let mut seen_prof_ids = HashSet::new();
    for (idx, pr) in profiles.children().enumerate() {
        let id = pr.id().to_str().unwrap();
        assert!(seen_prof_ids.insert(id.to_string()), "duplicate profile id {id}");
        let pts = pr.field(c"pts");
        assert!((3..=64).contains(&pts.count()), "profile {id} pts out of bounds");
        assert!(pr.num(c"size") > 0.0 && pr.num(c"depth") > 0.0 && pr.num(c"unitCost") > 0.0);
        if idx >= orig_profiles.len() {
            let label = pr.text(c"label").to_str().unwrap();
            let folder = pr.text(c"folder").to_str().unwrap();
            assert!(!label.is_empty() && !folder.is_empty());
        }
    }
}

/// Extend the merged catalog with HomeCraft's procedural finishes and trim profiles.
pub(super) fn extend(mut root: PlanEdit<'_>) {
    let generators: HashSet<String> = root
        .view()
        .field(c"generators")
        .children()
        .map(|g| g.id().to_str().expect("utf8 generator id").to_string())
        .collect();
    assert!(!generators.is_empty(), "catalog generators missing");

    let orig_materials = snapshot_ids(root.view().field(c"materials"));
    let orig_profiles = snapshot_ids(root.view().field(c"trim").field(c"profiles"));

    {
        let mut mat_reg = MaterialRegistry::new(root.field(c"materials"), generators.clone());
        add_wood_flooring(&mut mat_reg);
        add_tile_flooring(&mut mat_reg);
        add_wall_tile(&mut mat_reg);
        add_carpet_and_resilient(&mut mat_reg);
        add_countertops(&mut mat_reg);
        add_wood_and_millwork(&mut mat_reg);
        add_siding(&mut mat_reg);
        add_roofing(&mut mat_reg);
        add_masonry(&mut mat_reg);
        add_stone(&mut mat_reg);
        add_concrete_paving_decking(&mut mat_reg);
        add_metals(&mut mat_reg);
        add_fabrics_and_leather(&mut mat_reg);
        add_wallpaper_and_plaster(&mut mat_reg);
        add_landscape_and_nature(&mut mat_reg);
        add_building_and_acoustics(&mut mat_reg);
        add_architectural_paints(&mut mat_reg);
        add_doors_paneling_site_fireplace(&mut mat_reg);
        assert!(
            mat_reg.added >= 2600,
            "material expansion added only {} finishes",
            mat_reg.added
        );
    }

    {
        let mut trim = root.field(c"trim");
        let mut prof_reg = ProfileRegistry::new(trim.field(c"profiles"));
        add_trim_profiles(&mut prof_reg);
        assert!(
            prof_reg.added >= 340,
            "profile expansion added only {} profiles",
            prof_reg.added
        );
    }

    verify_extended_catalog(root.view(), &orig_materials, &orig_profiles, &generators);
}
