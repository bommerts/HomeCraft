//! Build-time expansion of HomeCraft's live opening styles for X18 inventory
//! entries of kinds `Door Style`, `Door / Opening`, and `Window`.
//!
//! Each entry is appended to the catalog `styles` array as a live parametric
//! opening definition (no static mesh or 2D symbol baking is required because
//! HomeCraft generates 2D plan symbols, 3D models, schedules, and browser
//! previews live from `styles` + `resolved` defaults).
//!
//! Approximation limits for specialty items that exceed HomeCraft's native
//! parametric opening families are documented per entry in `note`:
//! - Split upper/lower Dutch door operation is modeled as a single hinged leaf.
//! - 5-panel cantina folding doors use the native 4-panel glazed bifold engine.
//! - Dog-ear clipped garage arches use a shallow Tudor arch approximation.
//! - 1-panel shaker and 2/4-panel raised faces map to native `shaker` (2-panel)
//!   and `six-panel` raised leaf profiles, differentiated by size, finish, and
//!   trim.
//! - Foundation vents, glass block walls, security grilles, and sunburst lites
//!   use native divided-lite grids and opaque or frosted glazing slots.
//! - Single/double bottom shower clips, commercial stall pilasters, window
//!   insect screens, wood parting stops, recessed pantry spice racks, and
//!   chalkboard trays are approximated with native jambs, deep leaves, or
//!   undercuts.

use super::{
    inventory::{rows, Row},
    json::{Owned, PlanEdit, PlanRef},
};
use std::collections::HashSet;
use std::ffi::{CStr, CString};

// ---------------------------------------------------------------------------
// Entry point

pub(super) fn extend(mut root: PlanEdit<'_>) {
    let valid_materials = collect_material_keys(root.view().field(c"materials"));
    let original_count = root.view().field(c"styles").count();
    let original_stamps = collect_stamps(root.view().field(c"styles"), original_count);
    let mut seen_ids = collect_style_ids(root.view().field(c"styles"));

    let mut added: i32 = 0;
    for row in rows() {
        if !matches!(row.kind, "Door Style" | "Door / Opening" | "Window") {
            continue;
        }
        let id = row.id();
        assert!(
            seen_ids.insert(id.clone()),
            "duplicate opening style id: {id}"
        );
        let spec = spec_for(row);
        validate_spec(&id, row.name, &spec, &valid_materials);
        let order = 100.0 + f64::from(added);
        let entry = build_style(row.name, Some(row.folder), &id, &spec, order);
        assert!(
            root.field(c"styles").append_owned(entry),
            "failed to append style {id}"
        );
        added += 1;
    }

    assert_eq!(added, 109, "unexpected number of opening designs");
    // Independent designs. Width-specific entries also support resizing
    // through the regular opening editor. Costs are planning allowances.
    for (key, label, panel, finish, windows, grid, cols, rows, glass) in [
        (
            "craftsman",
            "Craftsman divided lite",
            "shaker",
            "door-white",
            "top",
            "colonial",
            3,
            1,
            "clear",
        ),
        (
            "craftsman-cedar",
            "Craftsman cedar transom",
            "shaker",
            "wood-cedar",
            "top",
            "craftsman",
            3,
            1,
            "clear",
        ),
        (
            "craftsman-oak",
            "Craftsman oak six lite",
            "shaker",
            "door-oak",
            "top",
            "colonial",
            3,
            2,
            "frosted",
        ),
        (
            "prairie",
            "Prairie recessed",
            "shaker",
            "door-navy",
            "top",
            "prairie",
            3,
            2,
            "clear",
        ),
        (
            "carriage",
            "Carriage crossbuck",
            "crossbuck",
            "door-white",
            "top",
            "colonial",
            4,
            2,
            "clear",
        ),
        (
            "carriage-walnut",
            "Carriage diamond",
            "crossbuck",
            "wood-walnut",
            "top",
            "diamond",
            3,
            2,
            "clear",
        ),
        (
            "ranch",
            "Ranch long panel",
            "long",
            "door-white",
            "top",
            "colonial",
            4,
            2,
            "clear",
        ),
        (
            "grooved",
            "Grooved short panel",
            "grooved",
            "door-oak",
            "off",
            "none",
            1,
            1,
            "clear",
        ),
        (
            "plank",
            "Horizontal walnut plank",
            "plank",
            "wood-walnut",
            "off",
            "none",
            1,
            1,
            "clear",
        ),
        (
            "flush-left",
            "Flush steel left glass stack",
            "flush",
            "metal-black",
            "left",
            "none",
            1,
            1,
            "frosted",
        ),
        (
            "flush-right",
            "Flush steel right glass stack",
            "flush",
            "door-white",
            "right",
            "none",
            1,
            1,
            "tinted",
        ),
        (
            "full-view",
            "Full view aluminum",
            "flush",
            "metal-aluminum",
            "all",
            "none",
            1,
            1,
            "tinted",
        ),
    ] {
        for (feet, width, cost) in [(9, 108., 1550.), (16, 192., 2450.)] {
            let id = format!("door-garage-{key}-{feet}");
            let title = format!("{label} garage door {feet}x7");
            let glazed = windows != "off";
            let spec = StyleSpec::door("garage", "Doors/Garage", width, 84., cost)
                .casing(CasingSpec::garage()).hardware("black")
                .lites(grid, cols, rows, 0.85).garage_windows(glazed)
                .glazed(glazed, false).glass(glass).mat("leaf", finish)
                .sizes(&[(96.,84.),(108.,84.),(108.,96.),(192.,84.),(192.,96.),(216.,96.)])
                .kw(&["garage", "overhead", "sectional", label, panel, finish, grid, glass])
                .note("HomeCraft concept. Adjust panels and glazing under Specialty. Verify dimensions and prices with your supplier.");
            assert!(seen_ids.insert(id.clone()));
            validate_spec(&id, &title, &spec, &valid_materials);
            let mut style = build_style(&title, None, &id, &spec, 100. + f64::from(added));
            let mut resolved = style.edit().into_field(c"resolved");
            set_str(&mut resolved, c"garagePanel", panel);
            set_str(
                &mut resolved,
                c"garageLayout",
                if glazed { windows } else { "top" },
            );
            assert!(root.field(c"styles").append_owned(style));
            added += 1;
        }
    }
    assert_eq!(
        root.view().field(c"styles").count(),
        original_count + added,
        "unexpected style count after x_openings::extend"
    );
    let after_stamps = collect_stamps(root.view().field(c"styles"), original_count);
    assert_eq!(
        original_stamps, after_stamps,
        "x_openings modified an existing catalog style"
    );
}

fn collect_material_keys(materials: PlanRef<'_>) -> HashSet<String> {
    materials
        .children()
        .filter_map(|m| m.key())
        .map(|k| k.to_str().expect("utf8 material key").to_owned())
        .collect()
}

fn collect_style_ids(styles: PlanRef<'_>) -> HashSet<String> {
    let mut ids = HashSet::new();
    for item in styles.children() {
        let id = item.id().to_str().expect("utf8 style id").to_owned();
        assert!(
            !id.is_empty() && ids.insert(id),
            "invalid existing style id"
        );
    }
    ids
}

fn collect_stamps(styles: PlanRef<'_>, count: i32) -> Vec<u64> {
    (0..count).map(|i| styles.at(i).stamp(0)).collect()
}

// ---------------------------------------------------------------------------
// JSON helpers (preserving numeric string spellings via Owned::from_bytes)

fn cstr(s: &str) -> CString {
    CString::new(s).expect("catalog string must not contain interior NUL")
}

fn format_num(v: f64) -> String {
    assert!(v.is_finite(), "non-finite opening catalog number");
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
    edit.set_text(key, &cstr(v));
}

fn set_flag(edit: &mut PlanEdit<'_>, key: &CStr, v: bool) {
    edit.set_flag(key, v);
}

fn set_str_list(edit: &mut PlanEdit<'_>, key: &CStr, items: &[String]) {
    let mut arr = Owned::empty_array();
    {
        let mut e = arr.edit();
        for s in items {
            e.append_owned(Owned::text(&cstr(s)));
        }
    }
    edit.replace(key, arr);
}

fn set_sizes(edit: &mut PlanEdit<'_>, key: &CStr, sizes: &[(f64, f64)]) {
    let mut arr = Owned::empty_array();
    {
        let mut e = arr.edit();
        for &(w, h) in sizes {
            let mut pair = Owned::empty_array();
            {
                let mut pe = pair.edit();
                pe.append_owned(json_num(w));
                pe.append_owned(json_num(h));
            }
            e.append_owned(pair);
        }
    }
    edit.replace(key, arr);
}

// ---------------------------------------------------------------------------
// Style specification model

#[derive(Clone, Copy)]
struct CasingSpec {
    style: &'static str,
    width: f64,
    interior: bool,
    exterior: bool,
    ext_style: &'static str,
    ext_width: f64,
}

impl CasingSpec {
    const fn colonial_ext() -> Self {
        Self {
            style: "colonial",
            width: 3.5,
            interior: true,
            exterior: true,
            ext_style: "brickmould",
            ext_width: 2.0,
        }
    }

    const fn colonial_int() -> Self {
        Self {
            style: "colonial",
            width: 3.5,
            interior: true,
            exterior: true,
            ext_style: "colonial",
            ext_width: 3.5,
        }
    }

    const fn flat(width: f64, ext_width: f64) -> Self {
        Self {
            style: "flat",
            width,
            interior: true,
            exterior: true,
            ext_style: "flat",
            ext_width,
        }
    }

    const fn craftsman(width: f64, ext_width: f64) -> Self {
        Self {
            style: "craftsman",
            width,
            interior: true,
            exterior: true,
            ext_style: "flat",
            ext_width,
        }
    }

    const fn garage() -> Self {
        Self {
            style: "none",
            width: 3.5,
            interior: false,
            exterior: true,
            ext_style: "flat",
            ext_width: 5.5,
        }
    }

    const fn none() -> Self {
        Self {
            style: "none",
            width: 3.5,
            interior: false,
            exterior: false,
            ext_style: "none",
            ext_width: 2.0,
        }
    }
}

#[derive(Clone, Copy)]
struct LintelSpec {
    interior: bool,
    exterior: bool,
    width: f64,
    extend: f64,
}

impl LintelSpec {
    const fn none() -> Self {
        Self {
            interior: false,
            exterior: false,
            width: 5.5,
            extend: 0.75,
        }
    }

    const fn exterior(width: f64, extend: f64) -> Self {
        Self {
            interior: false,
            exterior: true,
            width,
            extend,
        }
    }
}

struct StyleSpec {
    kind: &'static str,
    family: &'static str,
    category: &'static str,
    width: f64,
    height: f64,
    sill: f64,
    design: Option<&'static str>,
    panels: Option<i32>,
    shape: Option<&'static str>,
    arch: &'static str,
    arch_rise: f64,
    lites: &'static str,
    lite_cols: i32,
    lite_rows: i32,
    muntin_width: f64,
    glass: &'static str,
    opaque_glass: &'static str,
    hardware: &'static str,
    casing: CasingSpec,
    lintel: LintelSpec,
    sill_trim: &'static str,
    open_angle: f64,
    open_pct: f64,
    show_open_2d: bool,
    show_open_3d: bool,
    pair: bool,
    door_panels: Option<&'static str>,
    bifold_panels: i32,
    garage_windows: bool,
    thickness: f64,
    undercut: f64,
    swing_both: bool,
    top_edge: bool,
    frame_width: f64,
    sash_width: f64,
    bottom_sash: f64,
    tempered: bool,
    fire_door: bool,
    glazed: bool,
    cost: f64,
    exterior_key: bool,
    mats: Vec<(&'static str, &'static str)>,
    sizes: Vec<(f64, f64)>,
    keywords: Vec<&'static str>,
    note: String,
}

impl StyleSpec {
    fn door(
        family: &'static str,
        category: &'static str,
        width: f64,
        height: f64,
        cost: f64,
    ) -> Self {
        let pair = family == "double";
        let swings = matches!(family, "hinged" | "double" | "entry" | "shower");
        Self {
            kind: "door",
            family,
            category,
            width,
            height,
            sill: 0.0,
            design: None,
            panels: None,
            shape: None,
            arch: "none",
            arch_rise: 0.0,
            lites: "none",
            lite_cols: 0,
            lite_rows: 0,
            muntin_width: 0.75,
            glass: "clear",
            opaque_glass: "auto",
            hardware: "nickel",
            casing: CasingSpec::colonial_ext(),
            lintel: LintelSpec::none(),
            sill_trim: "auto",
            open_angle: if swings { 90.0 } else { 0.0 },
            open_pct: 0.0,
            show_open_2d: true,
            show_open_3d: false,
            pair,
            door_panels: None,
            bifold_panels: 0,
            garage_windows: false,
            thickness: 1.75,
            undercut: 0.5,
            swing_both: false,
            top_edge: false,
            frame_width: 1.5,
            sash_width: 1.75,
            bottom_sash: 50.0,
            tempered: false,
            fire_door: false,
            glazed: false,
            cost,
            exterior_key: category == "Doors/Exterior",
            mats: Vec::new(),
            sizes: vec![(width, height)],
            keywords: Vec::new(),
            note: String::new(),
        }
    }

    fn window(
        family: &'static str,
        category: &'static str,
        width: f64,
        height: f64,
        sill: f64,
        cost: f64,
    ) -> Self {
        let casement = matches!(family, "casement" | "awning" | "hopper");
        Self {
            kind: "window",
            family,
            category,
            width,
            height,
            sill,
            design: None,
            panels: None,
            shape: None,
            arch: "none",
            arch_rise: 0.0,
            lites: "none",
            lite_cols: 0,
            lite_rows: 0,
            muntin_width: 0.75,
            glass: "clear",
            opaque_glass: "auto",
            hardware: "nickel",
            casing: CasingSpec::flat(3.5, 3.5),
            lintel: LintelSpec::none(),
            sill_trim: "auto",
            open_angle: if casement { 30.0 } else { 0.0 },
            open_pct: 0.0,
            show_open_2d: false,
            show_open_3d: false,
            pair: false,
            door_panels: None,
            bifold_panels: 0,
            garage_windows: false,
            thickness: 1.75,
            undercut: 0.5,
            swing_both: false,
            top_edge: false,
            frame_width: 1.5,
            sash_width: 1.75,
            bottom_sash: 50.0,
            tempered: false,
            fire_door: false,
            glazed: true,
            cost,
            exterior_key: false,
            mats: Vec::new(),
            sizes: vec![(width, height)],
            keywords: Vec::new(),
            note: String::new(),
        }
    }

    fn opening(family: &'static str, width: f64, height: f64, cost: f64) -> Self {
        let mut s = Self::door(family, "Openings", width, height, cost);
        s.kind = "opening";
        s.open_angle = 0.0;
        s.show_open_2d = false;
        s.show_open_3d = false;
        s.top_edge = true;
        s.casing = if family == "wrapped" {
            CasingSpec::none()
        } else {
            CasingSpec::colonial_int()
        };
        s
    }

    fn design(mut self, d: &'static str) -> Self {
        self.design = Some(d);
        self
    }

    fn panels(mut self, n: i32) -> Self {
        self.panels = Some(n);
        self
    }

    fn arch(mut self, arch: &'static str, rise: f64) -> Self {
        self.arch = arch;
        self.arch_rise = rise;
        self
    }

    fn lites(mut self, style: &'static str, cols: i32, rows: i32, muntin: f64) -> Self {
        self.lites = style;
        self.lite_cols = cols;
        self.lite_rows = rows;
        self.muntin_width = muntin;
        self
    }

    fn glass(mut self, glass: &'static str) -> Self {
        self.glass = glass;
        self
    }

    fn opaque_glass(mut self, mode: &'static str) -> Self {
        self.opaque_glass = mode;
        self
    }

    fn hardware(mut self, hw: &'static str) -> Self {
        self.hardware = hw;
        self
    }

    fn casing(mut self, c: CasingSpec) -> Self {
        self.casing = c;
        self
    }

    fn lintel(mut self, l: LintelSpec) -> Self {
        self.lintel = l;
        self
    }

    fn sill_trim(mut self, mode: &'static str) -> Self {
        self.sill_trim = mode;
        self
    }

    fn open_state(mut self, angle: f64, pct: f64, show_2d: bool, show_3d: bool) -> Self {
        self.open_angle = angle;
        self.open_pct = pct;
        self.show_open_2d = show_2d;
        self.show_open_3d = show_3d;
        self
    }

    fn fit(mut self, thickness: f64, undercut: f64) -> Self {
        self.thickness = thickness;
        self.undercut = undercut;
        self
    }

    fn frame(mut self, frame_width: f64, sash_width: f64) -> Self {
        self.frame_width = frame_width;
        self.sash_width = sash_width;
        self
    }

    fn glazed(mut self, glazed: bool, tempered: bool) -> Self {
        self.glazed = glazed;
        self.tempered = tempered;
        self
    }

    fn garage_windows(mut self, on: bool) -> Self {
        self.garage_windows = on;
        self
    }

    fn bifold(mut self, n: i32) -> Self {
        self.panels = Some(n);
        self.bifold_panels = n;
        self
    }

    fn mat(mut self, slot: &'static str, material: &'static str) -> Self {
        self.mats.push((slot, material));
        self
    }

    fn sizes(mut self, list: &[(f64, f64)]) -> Self {
        self.sizes = list.to_vec();
        self
    }

    fn kw(mut self, words: &[&'static str]) -> Self {
        self.keywords.extend_from_slice(words);
        self
    }

    fn note(mut self, text: impl Into<String>) -> Self {
        self.note = text.into();
        self
    }

    fn resolved_key(&self) -> &'static str {
        match self.family {
            "hinged" | "double" | "entry" => {
                if self.exterior_key {
                    "door-exterior"
                } else {
                    "door-interior"
                }
            }
            "cased" | "wrapped" => "doorway",
            "sliding" | "bypass" => {
                if self.exterior_key {
                    "sliding-exterior"
                } else {
                    "sliding-interior"
                }
            }
            "pocket" => "pocket",
            "bifold" => "bifold",
            "garage" => "garage",
            "fixed-door" => "fixed",
            "barn" => "barn",
            "shower" => "shower",
            "pass-through" => "pass-through",
            "niche" => "niche",
            "bay" => "bay",
            "box" => "box",
            "bow" => "bow",
            _ => "window",
        }
    }

    fn resolved_arch(&self) -> (&'static str, f64, f64) {
        if self.arch == "none" {
            return ("none", 0.0, self.height);
        }
        let max_rise = (self.height - 1.0).max(0.0);
        let rise = match self.arch {
            "round" => (self.width * 0.5).min(max_rise),
            "segment" => self.arch_rise.min(self.width * 0.5).min(max_rise),
            _ => self.arch_rise.min(max_rise),
        };
        if rise <= 0.25 {
            ("none", 0.0, self.height)
        } else {
            (self.arch, rise, self.height - rise)
        }
    }
}

// ---------------------------------------------------------------------------
// Validation

fn validate_spec(id: &str, label: &str, s: &StyleSpec, valid_materials: &HashSet<String>) {
    assert!(!id.is_empty() && !label.is_empty(), "empty id or label");
    assert!(
        matches!(s.kind, "door" | "window" | "opening"),
        "invalid kind {} for {id}",
        s.kind
    );
    assert!(
        matches!(
            s.family,
            "hinged"
                | "double"
                | "entry"
                | "cased"
                | "wrapped"
                | "bypass"
                | "sliding"
                | "pocket"
                | "bifold"
                | "garage"
                | "fixed-door"
                | "barn"
                | "shower"
                | "double-hung"
                | "single-hung"
                | "win-fixed"
                | "casement"
                | "awning"
                | "hopper"
                | "win-sliding"
                | "shaped"
                | "garden"
                | "pass-through"
                | "niche"
                | "bay"
                | "box"
                | "bow"
        ),
        "invalid family {} for {id}",
        s.family
    );
    assert!(
        s.width > 0.1 && s.width <= 400.0 && s.height > 0.1 && s.height <= 300.0,
        "invalid dimensions ({}, {}) for {id}",
        s.width,
        s.height
    );
    assert!(s.sill >= 0.0 && s.sill <= 300.0, "invalid sill for {id}");
    if s.kind != "window" {
        assert_eq!(s.sill, 0.0, "door/opening must have zero sill for {id}");
    }
    assert!(
        (0.0..=180.0).contains(&s.open_angle)
            && (0.0..=100.0).contains(&s.open_pct)
            && (0.25..=4.0).contains(&s.thickness)
            && (0.0..=12.0).contains(&s.undercut)
            && (0.5..=6.0).contains(&s.frame_width)
            && (0.5..=6.0).contains(&s.sash_width)
            && (0..=12).contains(&s.lite_cols)
            && (0..=12).contains(&s.lite_rows)
            && (0.25..=3.0).contains(&s.muntin_width)
            && (20.0..=80.0).contains(&s.bottom_sash),
        "out-of-range fit option for {id}"
    );
    if let Some(d) = s.design {
        assert!(
            matches!(
                d,
                "slab"
                    | "shaker"
                    | "six-panel"
                    | "half-lite"
                    | "full-lite"
                    | "craftsman"
                    | "louvered"
                    | "barn"
                    | "glass-slab"
            ),
            "invalid design {d} for {id}"
        );
    }
    assert!(
        matches!(
            s.arch,
            "none" | "round" | "elliptical" | "segment" | "gothic" | "tudor"
        ),
        "invalid arch {} for {id}",
        s.arch
    );
    assert!(
        matches!(
            s.lites,
            "none" | "colonial" | "prairie" | "craftsman" | "diamond"
        ),
        "invalid lites {} for {id}",
        s.lites
    );
    assert!(
        matches!(s.glass, "clear" | "frosted" | "tinted"),
        "invalid glass {} for {id}",
        s.glass
    );
    assert!(
        matches!(
            s.hardware,
            "nickel" | "chrome" | "black" | "bronze" | "brass" | "stainless" | "galvanized"
        ),
        "invalid hardware {} for {id}",
        s.hardware
    );
    assert!(
        matches!(
            s.sill_trim,
            "auto" | "none" | "stool-apron" | "exterior" | "both"
        ),
        "invalid sillTrim {} for {id}",
        s.sill_trim
    );
    for &(slot, mat) in &s.mats {
        assert!(!slot.is_empty(), "empty material slot for {id}");
        assert!(
            valid_materials.contains(mat),
            "unknown material '{mat}' for {id} slot '{slot}'"
        );
    }
    assert!(s.cost > 0.0 && s.cost.is_finite(), "invalid cost for {id}");
}

// ---------------------------------------------------------------------------
// JSON serialization

fn build_keywords(folder: Option<&str>, extra: &[&'static str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |word: &str| {
        let w = word.trim();
        if w.len() < 2 {
            return;
        }
        let lower = w.to_ascii_lowercase();
        if seen.insert(lower) {
            out.push(w.to_owned());
        }
    };
    for &w in extra {
        push(w);
    }
    let Some(folder) = folder else {
        return out;
    };
    for seg in folder.split('/') {
        let seg = seg.trim();
        if !matches!(
            seg,
            "Models" | "Architectural" | "Doors" | "Windows" | "Quick Tools"
        ) {
            for token in seg.split(|c: char| !c.is_ascii_alphanumeric() && c != '-') {
                if token.len() >= 3 && !token.eq_ignore_ascii_case("and") {
                    push(token);
                }
            }
        }
    }
    push("x18");
    out
}

fn build_casing(c: CasingSpec, full: bool) -> Owned {
    let mut obj = Owned::empty_object();
    {
        let mut e = obj.edit();
        set_str(&mut e, c"style", c.style);
        if full {
            set_num(&mut e, c"width", c.width);
        }
        set_flag(&mut e, c"interior", c.interior);
        set_flag(&mut e, c"exterior", c.exterior);
        if full || c.exterior {
            set_str(&mut e, c"extStyle", c.ext_style);
            set_num(&mut e, c"extWidth", c.ext_width);
        }
    }
    obj
}

fn build_style(label: &str, folder: Option<&str>, id: &str, s: &StyleSpec, order: f64) -> Owned {
    let (arch, rise, spring) = s.resolved_arch();
    let mut obj = Owned::empty_object();
    {
        let mut e = obj.edit();
        set_str(&mut e, c"id", id);
        set_str(&mut e, c"label", label);
        set_str(&mut e, c"kind", s.kind);

        let mut defs = Owned::empty_object();
        {
            let mut de = defs.edit();
            set_num(&mut de, c"width", s.width);
            set_num(&mut de, c"height", s.height);
            set_num(&mut de, c"sill", s.sill);
        }
        e.replace(c"defaults", defs);

        set_str(&mut e, c"category", s.category);
        set_num(&mut e, c"order", order);
        set_str(&mut e, c"family", s.family);

        if let Some(d) = s.design {
            set_str(&mut e, c"design", d);
        }
        if let Some(p) = s.panels {
            set_num(&mut e, c"panels", f64::from(p));
        }
        if let Some(sh) = s.shape {
            set_str(&mut e, c"shape", sh);
        }
        if arch != "none" {
            set_str(&mut e, c"arch", arch);
            set_num(&mut e, c"archRise", rise);
        }
        if s.lites != "none" {
            set_str(&mut e, c"lites", s.lites);
        }
        if !s.mats.is_empty() {
            let mut mats = Owned::empty_object();
            {
                let mut me = mats.edit();
                for &(slot, mat) in &s.mats {
                    set_str(&mut me, &cstr(slot), mat);
                }
            }
            e.replace(c"mats", mats);
        }
        if s.hardware != "nickel" {
            set_str(&mut e, c"hardware", s.hardware);
        }
        if !s.casing.interior || !s.casing.exterior {
            e.replace(c"casing", build_casing(s.casing, false));
        }
        if s.open_angle > 0.0 && !matches!(s.family, "hinged" | "double" | "entry") {
            set_num(&mut e, c"openAngle", s.open_angle);
        }
        if s.open_pct > 0.0 {
            set_num(&mut e, c"openPct", s.open_pct);
        }

        set_num(&mut e, c"cost", s.cost);
        let kws = build_keywords(folder, &s.keywords);
        set_str_list(&mut e, c"keywords", &kws);
        if !s.note.is_empty() {
            set_str(&mut e, c"note", &s.note);
        }
        set_sizes(&mut e, c"sizes", &s.sizes);

        let mut res = Owned::empty_object();
        {
            let mut re = res.edit();
            set_str(&mut re, c"key", s.resolved_key());
            set_str(&mut re, c"arch", arch);
            set_num(&mut re, c"rise", rise);
            set_num(&mut re, c"spring", spring);
            set_str(&mut re, c"lites", s.lites);
            set_str(&mut re, c"glass", s.glass);
            set_str(&mut re, c"hardware", s.hardware);
            re.replace(c"casing", build_casing(s.casing, true));
            set_str(&mut re, c"sillTrim", s.sill_trim);
            set_num(&mut re, c"openAngle", s.open_angle);
            set_num(&mut re, c"openPct", s.open_pct);
            set_flag(&mut re, c"showOpen2d", s.show_open_2d);
            set_flag(&mut re, c"showOpen3d", s.show_open_3d);
            set_flag(&mut re, c"pair", s.pair);
            if let Some(dp) = s.door_panels {
                set_str(&mut re, c"doorPanels", dp);
            }
            set_num(&mut re, c"bifoldPanels", f64::from(s.bifold_panels));
            set_num(&mut re, c"bayDepth", 16.0);
            set_num(&mut re, c"bowSections", 5.0);
            set_num(&mut re, c"bayAngle", 90.0);
            set_str(&mut re, c"bayCenter", "fixed");
            set_str(&mut re, c"baySides", "double-hung");
            set_str(&mut re, c"bayLabel", "single");
            set_flag(&mut re, c"garageWindows", s.garage_windows);
            set_num(&mut re, c"nicheDepth", 4.0);
            set_num(&mut re, c"thickness", s.thickness);
            set_num(&mut re, c"undercut", s.undercut);
            set_flag(&mut re, c"swingBoth", s.swing_both);
            set_str(&mut re, c"pairSwing", "both");
            set_flag(&mut re, c"swingFromCenter", false);
            set_str(&mut re, c"opaqueGlass", s.opaque_glass);
            set_flag(&mut re, c"topEdge", s.top_edge);

            let mut lintel = Owned::empty_object();
            {
                let mut le = lintel.edit();
                set_flag(&mut le, c"interior", s.lintel.interior);
                set_flag(&mut le, c"exterior", s.lintel.exterior);
                set_num(&mut le, c"width", s.lintel.width);
                set_num(&mut le, c"extend", s.lintel.extend);
            }
            re.replace(c"lintel", lintel);

            let mut shutters = Owned::empty_object();
            {
                let mut se = shutters.edit();
                set_str(&mut se, c"style", "none");
                set_num(&mut se, c"width", 0.0);
            }
            re.replace(c"shutters", shutters);

            let mut treat = Owned::empty_object();
            {
                let mut te = treat.edit();
                set_str(&mut te, c"kind", "none");
                set_str(&mut te, c"color", "#e9e2d4");
            }
            re.replace(c"treatment", treat);

            set_num(&mut re, c"frameWidth", s.frame_width);
            set_num(&mut re, c"sashWidth", s.sash_width);
            set_num(&mut re, c"liteCols", f64::from(s.lite_cols));
            set_num(&mut re, c"liteRows", f64::from(s.lite_rows));
            set_num(&mut re, c"muntinWidth", s.muntin_width);
            set_flag(&mut re, c"topSashOnly", false);
            set_num(&mut re, c"bottomSash", s.bottom_sash);
            set_flag(&mut re, c"tempered", s.tempered);
            // Egress designations and performance ratings require project data.
            set_flag(&mut re, c"egress", false);
            set_flag(&mut re, c"fireDoor", s.fire_door);
        }
        e.replace(c"resolved", res);
        set_flag(&mut e, c"glazed", s.glazed);
    }
    obj
}

// ---------------------------------------------------------------------------
// Series builders: Pocket Doors (18) & Surface Mounted Sliding Doors (17)

fn open_inches_from_name(name: &str) -> Option<f64> {
    if name.contains("Open 26\"") {
        Some(26.0)
    } else if name.contains("Open 18\"") {
        Some(18.0)
    } else {
        None
    }
}

fn pocket_door_spec(row: Row) -> StyleSpec {
    let name = row.name;
    let open_in = open_inches_from_name(name);
    let (design, width, thickness, casing, hw, leaf, cost, panel_desc, approx) =
        if name.contains("1 Panel") {
            (
                "shaker",
                30.0,
                1.375,
                CasingSpec::flat(3.0, 3.0),
                "black",
                "door-white",
                440.0,
                "1-panel shaker",
                " Native leaf profile renders a 2-panel shaker stile-and-rail relief.",
            )
        } else if name.contains("2 Panel") {
            (
                "shaker",
                32.0,
                1.375,
                CasingSpec::flat(3.5, 3.5),
                "nickel",
                "door-white",
                460.0,
                "2-panel shaker",
                "",
            )
        } else if name.contains("2 Raised") {
            (
                "six-panel",
                32.0,
                1.375,
                CasingSpec::colonial_int(),
                "brass",
                "door-white",
                480.0,
                "2-raised-panel",
                " Native leaf profile renders a multi-panel raised relief.",
            )
        } else if name.contains("4 Raised") {
            (
                "six-panel",
                34.0,
                1.5,
                CasingSpec::colonial_int(),
                "bronze",
                "door-oak",
                510.0,
                "4-raised-panel oak",
                " Native leaf profile renders a 6-panel raised relief.",
            )
        } else if name.contains("6 Raised") {
            (
                "six-panel",
                36.0,
                1.75,
                CasingSpec::colonial_int(),
                "nickel",
                "door-white",
                530.0,
                "6-raised-panel",
                "",
            )
        } else {
            (
                "slab",
                32.0,
                1.375,
                CasingSpec::flat(2.5, 2.5),
                "chrome",
                "door-white",
                390.0,
                "flush slab",
                "",
            )
        };

    let clear = width - 1.5;
    let (open_pct, show_open, pos_desc) = match open_in {
        Some(dist) => (
            (dist / clear * 100.0).round().clamp(10.0, 95.0),
            true,
            format!("open {dist:.0} in into wall pocket"),
        ),
        None => (0.0, false, "closed position".to_owned()),
    };

    StyleSpec::door("pocket", "Doors/Sliding & Folding", width, 80.0, cost)
        .design(design)
        .casing(casing)
        .hardware(hw)
        .fit(thickness, 0.5)
        .open_state(0.0, open_pct, show_open, show_open)
        .mat("leaf", leaf)
        .sizes(&[
            (28.0, 80.0),
            (30.0, 80.0),
            (32.0, 80.0),
            (36.0, 80.0),
            (32.0, 84.0),
        ])
        .kw(&["pocket", "sliding", "cavity", "pull", design])
        .note(format!(
            "{} pocket door with recessed edge pull in {}.{}",
            capitalize(panel_desc),
            pos_desc,
            approx
        ))
}

fn surface_door_spec(row: Row) -> StyleSpec {
    let name = row.name;
    let open_in = open_inches_from_name(name);
    let offset_in = if name.contains("-5\"") { 5 } else { 4 };
    let (design, width, thickness, casing, hw, leaf, cost, panel_desc, approx) =
        if name.contains("1 Panel") {
            (
            "shaker",
            32.0,
            1.5,
            CasingSpec::flat(3.0, 3.0),
            "black",
            "door-white",
            620.0,
            "1-panel shaker",
            " Native leaf profile renders a 2-panel shaker face; track offset is fixed at 3.6 in.",
        )
        } else if name.contains("2 Panel") {
            (
                "shaker",
                36.0,
                1.5,
                CasingSpec::flat(3.5, 3.5),
                "black",
                "door-white",
                660.0,
                "2-panel shaker",
                " Native barn track standoff is fixed at 3.6 in from wall face.",
            )
        } else if name.contains("2 Raised") {
            (
                "six-panel",
                34.0,
                1.75,
                CasingSpec::colonial_int(),
                "bronze",
                "door-white",
                690.0,
                "2-raised-panel",
                " Native leaf profile renders multi-panel raised relief; track standoff is 3.6 in.",
            )
        } else if name.contains("4 Raised") {
            (
                "six-panel",
                36.0,
                1.75,
                CasingSpec::colonial_int(),
                "bronze",
                "door-oak",
                730.0,
                "4-raised-panel oak",
                " Native leaf profile renders 6-panel raised relief; track standoff is 3.6 in.",
            )
        } else if name.contains("6 Raised") {
            (
                "six-panel",
                36.0,
                1.75,
                CasingSpec::colonial_int(),
                "black",
                "door-white",
                750.0,
                "6-raised-panel",
                " Native barn track standoff is fixed at 3.6 in from wall face.",
            )
        } else {
            (
                "slab",
                36.0,
                2.0,
                CasingSpec::flat(3.0, 3.0),
                "stainless",
                "door-wood",
                610.0,
                "flush wood slab",
                " Native barn track standoff is fixed at 3.6 in rather than 5 in.",
            )
        };

    // Native barn leaf span is width + 4 in.
    let span = width + 4.0;
    let (open_pct, show_open, pos_desc) = match open_in {
        Some(dist) => (
            (dist / span * 100.0).round().clamp(10.0, 95.0),
            true,
            format!("slid open {dist:.0} in"),
        ),
        None => (0.0, false, "closed over opening".to_owned()),
    };

    StyleSpec::door("barn", "Doors/Sliding & Folding", width, 84.0, cost)
        .design(design)
        .casing(casing)
        .hardware(hw)
        .fit(thickness, 0.75)
        .open_state(0.0, open_pct, show_open, show_open)
        .mat("leaf", leaf)
        .sizes(&[
            (30.0, 84.0),
            (32.0, 84.0),
            (36.0, 84.0),
            (42.0, 84.0),
            (36.0, 96.0),
        ])
        .kw(&["surface", "barn", "sliding", "track", "pull", design])
        .note(format!(
            "Surface-mounted {} sliding door (-{} in wall offset target) with pull hardware, {}.{}",
            panel_desc, offset_in, pos_desc, approx
        ))
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

// ---------------------------------------------------------------------------
// Per-row specification catalog (all 109 X18 opening rows)

fn spec_for(row: Row) -> StyleSpec {
    if row.folder.contains("Pocket Doors") {
        return pocket_door_spec(row);
    }
    if row.folder.contains("Surface Mounted") {
        return surface_door_spec(row);
    }

    match row.uuid {
        // --- Windows (6 rows of kind Window) ---
        // Foundation Vent
        "a518dc46-4558-b54e-9247-e67d99a67e12" => {
            StyleSpec::window("win-fixed", "Windows/Specialty", 16.0, 8.0, 6.0, 45.0)
                .lites("colonial", 4, 2, 0.4)
                .glass("tinted")
                .opaque_glass("opaque")
                .hardware("galvanized")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .frame(1.0, 0.75)
                .glazed(false, false)
                .mat("frame", "metal-galvanized")
                .mat("leaf", "metal-galvanized")
                .mat("glass", "metal-black")
                .sizes(&[(14.0, 6.0), (16.0, 6.0), (16.0, 8.0), (18.0, 8.0)])
                .kw(&["foundation", "vent", "crawlspace", "louver", "grille"])
                .note("Crawlspace foundation vent opening (16x8 in); louvered screen mesh is approximated with grid bars over an opaque grille.")
        }
        // Foundation Vent With Vapor Retarder
        "07ffdbcf-62e9-914b-80ae-8929e89a3ae1" => {
            StyleSpec::window("win-fixed", "Windows/Specialty", 16.0, 8.0, 8.0, 68.0)
                .lites("colonial", 4, 2, 0.45)
                .glass("frosted")
                .opaque_glass("opaque")
                .hardware("galvanized")
                .casing(CasingSpec {
                    style: "flat",
                    width: 1.5,
                    interior: true,
                    exterior: false,
                    ext_style: "none",
                    ext_width: 1.5,
                })
                .sill_trim("none")
                .frame(1.25, 0.85)
                .glazed(false, false)
                .mat("frame", "metal-galvanized")
                .mat("leaf", "metal-galvanized")
                .mat("casing", "trim-gray")
                .mat("glass", "paint-charcoal")
                .sizes(&[(16.0, 6.0), (16.0, 8.0), (18.0, 8.0)])
                .kw(&["foundation", "vent", "vapor", "retarder", "crawlspace"])
                .note("Foundation vent opening with interior vapor-retarder seal trim; internal baffle and liner are approximated via opaque recessed grille.")
        }
        // 14x6@Horiz
        "87a86225-04ac-924f-95c1-392484510fb0" => {
            StyleSpec::window("win-fixed", "Windows/Specialty", 14.0, 6.0, 72.0, 165.0)
                .casing(CasingSpec::flat(2.0, 2.0))
                .sill_trim("none")
                .frame(0.75, 0.75)
                .hardware("black")
                .mat("frame", "window-frame-black")
                .mat("leaf", "window-frame-black")
                .sizes(&[(14.0, 6.0), (24.0, 6.0), (36.0, 6.0)])
                .kw(&["14x6", "horizontal", "slot", "clerestory", "fixed"])
                .note("Horizontal 14x6 in narrow fixed clerestory or detail window opening.")
        }
        // Rabs Wood Sash Custom Window
        "2626c2fc-4080-e341-aa44-0c22abbf30f2" => {
            StyleSpec::window("double-hung", "Windows/Hung & Fixed", 36.0, 60.0, 28.0, 780.0)
                .lites("colonial", 3, 2, 0.85)
                .casing(CasingSpec {
                    style: "colonial",
                    width: 4.0,
                    interior: true,
                    exterior: true,
                    ext_style: "brickmould",
                    ext_width: 2.25,
                })
                .sill_trim("both")
                .hardware("brass")
                .frame(2.0, 2.25)
                .mat("frame", "window-frame-wood")
                .mat("leaf", "window-frame-wood")
                .mat("casing", "trim-wood")
                .sizes(&[(30.0, 54.0), (36.0, 60.0), (40.0, 66.0), (48.0, 60.0)])
                .kw(&["wood", "sash", "double-hung", "colonial", "custom"])
                .note("Custom wood-sash double-hung window with divided colonial lites and profiled wood casing.")
        }
        // Rabs Milgard Style Line Stretchable Slider with Screen
        "3a79cc22-ec39-3d41-9fdf-31284ea2f8d9" => {
            StyleSpec::window("win-sliding", "Windows/Sliding", 60.0, 48.0, 32.0, 540.0)
                .panels(2)
                .casing(CasingSpec::flat(2.5, 2.0))
                .frame(1.25, 1.25)
                .open_state(0.0, 35.0, false, false)
                .mat("frame", "window-frame-white")
                .mat("leaf", "window-frame-white")
                .sizes(&[(48.0, 36.0), (60.0, 48.0), (72.0, 48.0), (72.0, 60.0)])
                .kw(&["slider", "glider", "vinyl", "slim", "screen"])
                .note("Slim-profile 2-panel horizontal sliding window; separate insect screen mesh is not modeled by the native window generator.")
        }
        // Old Double Hung Wood Window WIth Stops
        "d09fdf31-f0ee-fb46-9d64-40c74b28cf8f" => {
            let mut s = StyleSpec::window(
                "double-hung",
                "Windows/Hung & Fixed",
                32.0,
                64.0,
                26.0,
                690.0,
            )
            .lites("colonial", 2, 2, 0.9)
            .casing(CasingSpec {
                style: "colonial",
                width: 4.5,
                interior: true,
                exterior: true,
                ext_style: "brickmould",
                ext_width: 2.5,
            })
            .sill_trim("both")
            .hardware("bronze")
            .frame(2.25, 2.5)
            .mat("frame", "wood-oak")
            .mat("leaf", "wood-oak")
            .mat("casing", "trim-wood")
            .sizes(&[(28.0, 56.0), (32.0, 64.0), (36.0, 68.0), (36.0, 72.0)])
            .kw(&["historic", "traditional", "wood", "double-hung", "stops"])
            .note("Historic tall wood double-hung window with deep jambs and wide casing; interior parting beads and stop strips are approximated by standard sash stops.");
            s.bottom_sash = 52.0;
            s
        }

        // --- Window-like Door / Opening rows (5 rows) ---
        // Grid Window With Sidelites
        "02427216-5c3a-9449-b81b-58464d97f2dd" => {
            StyleSpec::window("casement", "Windows/Casement & Awning", 84.0, 60.0, 24.0, 1680.0)
                .panels(3)
                .lites("colonial", 3, 3, 0.75)
                .casing(CasingSpec::craftsman(3.5, 3.5))
                .sill_trim("both")
                .hardware("black")
                .frame(1.75, 1.75)
                .mat("frame", "window-frame-black")
                .mat("leaf", "window-frame-black")
                .sizes(&[(72.0, 54.0), (84.0, 60.0), (96.0, 60.0), (108.0, 66.0)])
                .kw(&["grid", "sidelites", "triple", "divided-lite", "casement"])
                .note("Three-part divided-lite window assembly modeled as a 3-panel casement unit (fixed center picture sash with flanking side sashes).")
        }
        // Rabs Anderson Operable Casement Window
        "48e20c82-060c-4a4a-b439-6e71a34e1f2b" => {
            StyleSpec::window("casement", "Windows/Casement & Awning", 28.0, 54.0, 30.0, 620.0)
                .panels(1)
                .casing(CasingSpec {
                    style: "flat",
                    width: 3.5,
                    interior: true,
                    exterior: true,
                    ext_style: "brickmould",
                    ext_width: 2.0,
                })
                .sill_trim("both")
                .frame(1.75, 2.0)
                .open_state(45.0, 0.0, true, true)
                .mat("frame", "window-frame-white")
                .mat("leaf", "window-frame-white")
                .sizes(&[(24.0, 48.0), (28.0, 54.0), (30.0, 60.0), (36.0, 60.0)])
                .kw(&["casement", "operable", "crank", "open"])
                .note("Operable crank-out casement window shown open at 45 degrees in 2D and 3D.")
        }
        // Rabs Anderson Operable Sliding Window
        "452db19b-9c5a-ca40-ad03-8269133f1281" => {
            StyleSpec::window("win-sliding", "Windows/Sliding", 48.0, 42.0, 36.0, 590.0)
                .panels(2)
                .casing(CasingSpec {
                    style: "flat",
                    width: 3.5,
                    interior: true,
                    exterior: true,
                    ext_style: "brickmould",
                    ext_width: 2.0,
                })
                .sill_trim("both")
                .frame(1.75, 1.75)
                .open_state(0.0, 45.0, true, true)
                .mat("frame", "window-frame-white")
                .mat("leaf", "window-frame-white")
                .sizes(&[(36.0, 36.0), (48.0, 42.0), (60.0, 48.0), (72.0, 48.0)])
                .kw(&["sliding", "slider", "operable", "glider", "open"])
                .note("Operable 2-panel horizontal sliding window shown 45% open in 2D and 3D.")
        }
        // Rabs Glass Block Generator
        "dbbb9f87-c0e5-d54d-a07b-c88dc831423f" => {
            StyleSpec::window("win-fixed", "Windows/Specialty", 36.0, 36.0, 42.0, 490.0)
                .lites("colonial", 5, 5, 0.65)
                .glass("frosted")
                .opaque_glass("transparent")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .frame(1.0, 0.5)
                .glazed(true, true)
                .mat("frame", "paint-white")
                .mat("leaf", "paint-white")
                .mat("glass", "glass-frosted")
                .sizes(&[(24.0, 24.0), (32.0, 32.0), (36.0, 36.0), (48.0, 36.0), (48.0, 48.0)])
                .kw(&["glass block", "masonry", "frosted", "privacy", "bath"])
                .note("Glass block wall window approximated as a 5x5 frosted divided-lite fixed unit with mortar-width muntin grid.")
        }
        // Rabs Open Window(Door)
        "92e130f8-99ae-b141-8017-09dbe3b138ca" => {
            StyleSpec::window("casement", "Windows/Casement & Awning", 48.0, 48.0, 32.0, 880.0)
                .panels(2)
                .casing(CasingSpec::flat(3.5, 3.5))
                .hardware("black")
                .frame(1.5, 1.75)
                .open_state(75.0, 0.0, true, true)
                .mat("frame", "window-frame-black")
                .mat("leaf", "window-frame-black")
                .sizes(&[(36.0, 48.0), (48.0, 48.0), (60.0, 48.0), (60.0, 60.0)])
                .kw(&["open", "casement", "french window", "swinging", "operable"])
                .note("Wide-swinging double casement window shown open at 75 degrees in 2D and 3D.")
        }

        // --- Doorways & Pass-Throughs (2 rows) ---
        // 039-Jambless Doorway
        "55e1a224-628d-7641-91bc-bab8d4a0a601" => {
            StyleSpec::opening("wrapped", 36.0, 80.0, 85.0)
                .sill_trim("none")
                .sizes(&[(30.0, 80.0), (36.0, 80.0), (42.0, 80.0), (48.0, 84.0), (60.0, 96.0)])
                .kw(&["jambless", "drywall", "wrapped", "doorway", "passage", "no trim"])
                .note("Drywall-wrapped jambless passage opening with no interior or exterior casing.")
        }
        // Fireplace Passthrough Tool
        "6a634cad-18eb-5448-92b6-14620c84314c" => {
            StyleSpec::window(
                "pass-through",
                "Windows/Pass-Throughs & Niches",
                42.0,
                34.0,
                12.0,
                420.0,
            )
            .casing(CasingSpec::flat(2.5, 2.5))
            .sill_trim("none")
            .hardware("black")
            .glazed(false, false)
            .mat("frame", "metal-black")
            .mat("casing", "trim-black")
            .mat("lining", "paint-charcoal")
            .sizes(&[(36.0, 30.0), (42.0, 34.0), (48.0, 36.0), (60.0, 36.0)])
            .kw(&["fireplace", "passthrough", "see-through", "hearth", "opening"])
            .note("Double-sided fireplace wall pass-through cut above a 12 in hearth; firebox surround and burner are placed separately.")
        }

        // --- Commercial Bath & Shower Doors (12 rows) ---
        // Toilet Stall Door
        "ad53741b-067d-db4c-9293-26dbedf2ec2d" => {
            StyleSpec::door("hinged", "Doors/Specialty", 24.0, 70.0, 340.0)
                .design("slab")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("stainless")
                .fit(1.0, 12.0)
                .open_state(75.0, 0.0, true, false)
                .mat("leaf", "paint-gray")
                .mat("frame", "metal-stainless")
                .sizes(&[(24.0, 70.0), (26.0, 70.0), (32.0, 70.0), (36.0, 70.0)])
                .kw(&["toilet", "stall", "partition", "commercial", "restroom"])
                .note("Commercial restroom stall door with 12 in undercut clearance and stainless latch; partition pilasters and overhead headrail are approximated by standard jambs.")
        }
        // 012-Rabs Bath Door
        "6b99daa7-9874-6e44-ae4a-b1ace1b33513" => {
            StyleSpec::door("shower", "Doors/Specialty", 28.0, 76.0, 690.0)
                .design("glass-slab")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("chrome")
                .fit(0.375, 0.75)
                .open_state(90.0, 0.0, true, false)
                .glazed(true, true)
                .sizes(&[(24.0, 72.0), (28.0, 76.0), (30.0, 76.0), (32.0, 78.0)])
                .kw(&["bath", "tub", "shower", "glass", "frameless"])
                .note("Frameless 3/8 in tempered glass hinged bath enclosure door for wall-built alcove tubs.")
        }
        // 006-Rabs Shower Door Shut
        "25af08bc-66f6-9640-9a2c-f374fd64bb9f" => {
            StyleSpec::door("shower", "Doors/Specialty", 28.0, 78.0, 740.0)
                .design("glass-slab")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("chrome")
                .fit(0.375, 0.5)
                .open_state(0.0, 0.0, true, false)
                .glazed(true, true)
                .sizes(&[(24.0, 76.0), (28.0, 78.0), (30.0, 78.0), (32.0, 80.0)])
                .kw(&["shower", "glass", "frameless", "shut", "closed"])
                .note("Frameless 3/8 in tempered glass hinged shower door shown in the closed position.")
        }
        // 007-Rabs Shower Door Panel
        "433352e8-980c-5f49-a01e-06f13f2bfd85" => {
            StyleSpec::door("fixed-door", "Doors/Specialty", 24.0, 78.0, 480.0)
                .design("glass-slab")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("chrome")
                .fit(0.375, 0.25)
                .open_state(0.0, 0.0, false, false)
                .glazed(true, true)
                .mat("frame", "metal-chrome")
                .sizes(&[(14.0, 78.0), (18.0, 78.0), (24.0, 78.0), (30.0, 78.0), (36.0, 78.0)])
                .kw(&["shower", "fixed", "panel", "glass", "enclosure"])
                .note("Fixed frameless 3/8 in tempered glass shower enclosure panel.")
        }
        // 023- Rabs Shower Door Open
        "affa509c-4da3-e74f-950c-39b0631cc800" => {
            StyleSpec::door("shower", "Doors/Specialty", 28.0, 78.0, 740.0)
                .design("glass-slab")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("chrome")
                .fit(0.375, 0.5)
                .open_state(90.0, 0.0, true, true)
                .glazed(true, true)
                .sizes(&[(24.0, 76.0), (28.0, 78.0), (30.0, 78.0), (32.0, 80.0)])
                .kw(&["shower", "glass", "frameless", "open"])
                .note("Frameless 3/8 in tempered glass shower door shown swung open at 90 degrees in 2D and 3D.")
        }
        // 025-Shower Door Panel Single Bottom Bracket
        "c9c9f3ae-703d-a14e-a0e7-d8f8bbd4cc0a" => {
            StyleSpec::door("fixed-door", "Doors/Specialty", 22.0, 78.0, 460.0)
                .design("glass-slab")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("nickel")
                .fit(0.375, 0.25)
                .open_state(0.0, 0.0, false, false)
                .glazed(true, true)
                .mat("frame", "metal-brushed")
                .sizes(&[(16.0, 78.0), (22.0, 78.0), (28.0, 78.0)])
                .kw(&["shower", "panel", "fixed", "bracket", "glass"])
                .note("Fixed 22 in frameless glass shower panel (brushed nickel channel); single bottom U-clamp bracket hardware is approximated by the perimeter shower frame.")
        }
        // 027-Shower Door Panel Single Bottom Bracket
        "23b834c2-7c25-0a45-a58a-be90eeb3d129" => {
            StyleSpec::door("fixed-door", "Doors/Specialty", 26.0, 78.0, 510.0)
                .design("glass-slab")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("black")
                .fit(0.375, 0.25)
                .open_state(0.0, 0.0, false, false)
                .glazed(true, true)
                .mat("frame", "metal-black")
                .sizes(&[(20.0, 78.0), (26.0, 78.0), (32.0, 78.0)])
                .kw(&["shower", "panel", "fixed", "bracket", "black", "glass"])
                .note("Fixed 26 in frameless glass shower panel (matte black channel); single bottom bracket clip is approximated by the perimeter shower frame.")
        }
        // Rabs Double Bottom Hinge Shower Panel Door
        "45cb74a2-6c1c-6341-9c4f-1ee53ebfecfe" => {
            StyleSpec::door("shower", "Doors/Specialty", 30.0, 80.0, 860.0)
                .design("glass-slab")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("chrome")
                .fit(0.5, 0.5)
                .open_state(90.0, 0.0, true, false)
                .glazed(true, true)
                .sizes(&[(26.0, 78.0), (30.0, 80.0), (34.0, 80.0)])
                .kw(&["shower", "hinge", "heavy glass", "frameless"])
                .note("Heavy 1/2 in tempered glass hinged shower door; double bottom pivot hinges are approximated by standard side shower hinges.")
        }
        // Rabs Shower Door Closed
        "f7c3ce03-d10e-914e-a020-ed546b9ed0f3" => {
            StyleSpec::door("shower", "Doors/Specialty", 30.0, 76.0, 720.0)
                .design("glass-slab")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("nickel")
                .fit(0.375, 0.5)
                .open_state(0.0, 0.0, false, false)
                .glazed(true, true)
                .sizes(&[(24.0, 72.0), (28.0, 76.0), (30.0, 76.0), (36.0, 76.0)])
                .kw(&["shower", "glass", "closed", "frameless"])
                .note("Frameless brushed-nickel tempered glass shower door shown fully closed in 2D and 3D.")
        }
        // Rabs Shower Door Panel(Symbol For Updates)
        "c7b64154-42b9-3e4f-8b28-b515341bb693" => {
            StyleSpec::door("fixed-door", "Doors/Specialty", 30.0, 80.0, 520.0)
                .design("glass-slab")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("chrome")
                .fit(0.375, 0.25)
                .open_state(0.0, 0.0, false, false)
                .glazed(true, true)
                .mat("frame", "metal-chrome")
                .sizes(&[(24.0, 80.0), (30.0, 80.0), (36.0, 80.0)])
                .kw(&["shower", "panel", "fixed", "tall", "glass"])
                .note("Tall 30x80 in fixed frameless glass shower enclosure panel.")
        }
        // Rabs Single Bracket Shower Door Panel(Symbol for updates)
        "ca535c8b-1f9c-4840-b29a-482a89c2354f" => {
            StyleSpec::door("fixed-door", "Doors/Specialty", 24.0, 80.0, 495.0)
                .design("glass-slab")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("nickel")
                .fit(0.375, 0.25)
                .open_state(0.0, 0.0, false, false)
                .glazed(true, true)
                .mat("frame", "metal-brushed")
                .sizes(&[(18.0, 80.0), (24.0, 80.0), (30.0, 80.0)])
                .kw(&["shower", "panel", "bracket", "fixed", "tall", "glass"])
                .note("Tall 24x80 in fixed frameless glass shower panel; single bottom bracket clip is approximated by the perimeter clamp channel.")
        }
        // Rabs Slab Door(Glass For System)
        "b7cf70f2-9a71-1d46-9b54-b5db3c07aea6" => {
            let mut s = StyleSpec::door("shower", "Doors/Specialty", 28.0, 80.0, 760.0)
                .design("glass-slab")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("chrome")
                .fit(0.375, 0.5)
                .open_state(90.0, 0.0, true, false)
                .glazed(true, true)
                .sizes(&[(24.0, 78.0), (28.0, 80.0), (32.0, 80.0)])
                .kw(&["shower", "slab", "glass", "double-acting", "frameless"])
                .note("Double-acting frameless tempered glass slab door for modular shower enclosures.");
            s.swing_both = true;
            s
        }

        // --- Fence & Gate Doors (2 rows) ---
        // Brighton Belle(Door) for matching fence
        "db152b53-821a-934e-868a-974d548778a3" => {
            let mut s = StyleSpec::door("hinged", "Doors/Specialty", 42.0, 60.0, 460.0)
                .design("barn")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("black")
                .fit(1.5, 2.0)
                .mat("leaf", "door-white")
                .mat("frame", "trim-white")
                .sizes(&[(36.0, 48.0), (42.0, 60.0), (48.0, 60.0), (42.0, 72.0)])
                .kw(&["fence", "gate", "exterior", "railing", "picket"])
                .note("White exterior garden fence gate (42x60 in) with black latch; scalloped picket silhouette is approximated with vertical board gate geometry.");
            s.exterior_key = true;
            s
        }
        // Fence Door
        "3d3083e9-991b-484c-9f42-d63d7581f29a" => {
            let mut s = StyleSpec::door("hinged", "Doors/Specialty", 36.0, 72.0, 390.0)
                .design("barn")
                .casing(CasingSpec::none())
                .sill_trim("none")
                .hardware("black")
                .fit(1.75, 2.0)
                .mat("leaf", "wood-cedar")
                .mat("frame", "wood-cedar")
                .sizes(&[(36.0, 60.0), (36.0, 72.0), (42.0, 72.0), (48.0, 72.0)])
                .kw(&["fence", "gate", "cedar", "exterior", "plank"])
                .note("Vertical-plank cedar exterior fence gate (36x72 in) with Z-brace and black latch hardware.");
            s.exterior_key = true;
            s
        }

        // --- General / Specialty / Dutch / Storm / Cantina / Security Doors (8 rows) ---
        // Dutch Door-Rabs
        "6e623320-06b3-9c4e-82f6-38286bb0cc3e" => {
            StyleSpec::door("hinged", "Doors/Exterior", 36.0, 80.0, 1250.0)
                .design("half-lite")
                .lites("colonial", 3, 2, 0.75)
                .casing(CasingSpec::colonial_ext())
                .hardware("bronze")
                .fit(1.75, 0.25)
                .glazed(true, true)
                .mat("leaf", "door-wood")
                .sizes(&[(32.0, 80.0), (36.0, 80.0), (36.0, 84.0)])
                .kw(&["dutch", "split", "half-lite", "cottage", "exterior"])
                .note("Wood Dutch exterior door with 6-lite upper sash over lower panels; independent upper/lower split-leaf swing is approximated as a single hinged leaf.")
        }
        // Rabs Dutch Door
        "71b1c459-22c8-bd4f-ba1d-8b9d569b46a4" => {
            StyleSpec::door("hinged", "Doors/Exterior", 36.0, 84.0, 1380.0)
                .design("craftsman")
                .lites("craftsman", 0, 0, 0.75)
                .casing(CasingSpec::craftsman(3.5, 4.0))
                .hardware("black")
                .fit(1.75, 0.25)
                .glazed(true, true)
                .mat("leaf", "door-white")
                .sizes(&[(32.0, 80.0), (36.0, 80.0), (36.0, 84.0), (36.0, 96.0)])
                .kw(&["dutch", "craftsman", "split", "shelf", "exterior"])
                .note("Craftsman-profile painted Dutch entry door with upper lites and shelf rail; split upper/lower leaf operation is approximated as a single hinged leaf.")
        }
        // Grisham Storm Door With Frame
        "673325e4-7812-a347-89ef-a85b50455e5d" => {
            StyleSpec::door("hinged", "Doors/Exterior", 36.0, 80.0, 520.0)
                .design("full-lite")
                .casing(CasingSpec {
                    style: "flat",
                    width: 2.0,
                    interior: false,
                    exterior: true,
                    ext_style: "flat",
                    ext_width: 2.5,
                })
                .hardware("black")
                .fit(1.25, 0.25)
                .frame(2.0, 1.75)
                .glazed(true, true)
                .mat("leaf", "door-black")
                .mat("frame", "metal-black")
                .mat("casing", "metal-black")
                .sizes(&[(32.0, 80.0), (34.0, 80.0), (36.0, 80.0), (36.0, 84.0)])
                .kw(&["storm", "screen", "full-view", "exterior", "frame"])
                .note("Full-view metal storm door with exterior perimeter frame and tempered glass; pneumatic closer and sweep are omitted.")
        }
        // 5 Panel Cantina Door
        "739704c8-2ee9-a047-9e21-eabab839e5eb" => {
            let mut s = StyleSpec::door("bifold", "Doors/Sliding & Folding", 144.0, 84.0, 6800.0)
                .design("full-lite")
                .bifold(4)
                .casing(CasingSpec::flat(3.5, 3.5))
                .hardware("black")
                .fit(1.75, 0.25)
                .open_state(45.0, 0.0, true, false)
                .glazed(true, true)
                .mat("leaf", "window-frame-black")
                .mat("frame", "window-frame-black")
                .sizes(&[(96.0, 84.0), (120.0, 84.0), (144.0, 84.0), (168.0, 96.0)])
                .kw(&["cantina", "bifold", "folding", "patio", "accordion", "multi-panel"])
                .note("Wide folding glass patio wall (12x7 ft); native bifold engine renders 4 accordion glass leaves rather than 5.");
            s.exterior_key = true;
            s
        }
        // Rabs Security Door Openable
        "2c064599-1da1-434d-9cfb-a3ed113fd294" => {
            StyleSpec::door("hinged", "Doors/Exterior", 36.0, 80.0, 890.0)
                .design("full-lite")
                .lites("colonial", 4, 5, 0.5)
                .casing(CasingSpec::flat(2.5, 2.5))
                .hardware("black")
                .fit(1.75, 0.25)
                .open_state(90.0, 0.0, true, true)
                .glazed(true, true)
                .mat("leaf", "metal-iron")
                .mat("frame", "metal-black")
                .mat("casing", "metal-black")
                .sizes(&[(32.0, 80.0), (36.0, 80.0), (36.0, 84.0)])
                .kw(&["security", "iron", "steel", "operable", "storm"])
                .note("Operable steel security door shown open in 2D and 3D; perforated metal security screen is approximated with iron-toned grid bars.")
        }
        // Rabs Security Door Stretchable
        "c212c7d2-0d44-c147-b02e-32405417edee" => {
            StyleSpec::door("hinged", "Doors/Exterior", 36.0, 84.0, 920.0)
                .design("full-lite")
                .lites("diamond", 0, 0, 0.45)
                .casing(CasingSpec::flat(2.5, 2.5))
                .hardware("bronze")
                .fit(1.75, 0.25)
                .open_state(90.0, 0.0, true, false)
                .glazed(true, true)
                .mat("leaf", "metal-bronze")
                .mat("frame", "metal-bronze")
                .mat("casing", "metal-bronze")
                .sizes(&[(30.0, 80.0), (32.0, 80.0), (36.0, 80.0), (36.0, 84.0), (42.0, 96.0)])
                .kw(&["security", "stretchable", "diamond", "grille", "steel"])
                .note("Resizable steel security door with diamond lattice grille that scales parametrically to custom opening sizes.")
        }
        // Rolling Chalkboard
        "4d752557-162c-8a47-8157-86ec3377807c" => {
            StyleSpec::door("barn", "Doors/Specialty", 42.0, 84.0, 780.0)
                .design("slab")
                .casing(CasingSpec::flat(3.0, 3.0))
                .hardware("black")
                .fit(1.5, 0.75)
                .open_state(0.0, 0.0, true, true)
                .mat("leaf", "stone-slate")
                .mat("frame", "wood-oak")
                .mat("casing", "trim-wood")
                .sizes(&[(36.0, 84.0), (42.0, 84.0), (48.0, 84.0), (48.0, 96.0)])
                .kw(&["chalkboard", "rolling", "barn", "sliding", "slate"])
                .note("Surface-mounted sliding chalkboard door on exposed black rail with slate writing face; chalk tray lip is omitted.")
        }
        // Shelved Pantry Door
        "774c8e80-0001-b94b-8850-1ee4564caaf2" => {
            StyleSpec::door("hinged", "Doors/Specialty", 32.0, 80.0, 960.0)
                .design("shaker")
                .casing(CasingSpec::craftsman(3.5, 3.5))
                .hardware("nickel")
                .fit(3.5, 0.5)
                .mat("leaf", "door-white")
                .mat("frame", "trim-white")
                .sizes(&[(28.0, 80.0), (30.0, 80.0), (32.0, 80.0), (36.0, 80.0), (36.0, 84.0)])
                .kw(&["pantry", "shelved", "bookcase", "spice rack", "hidden"])
                .note("Deep-leaf (3.5 in) hinged pantry door; integrated interior spice shelving racks are not modeled by the native door leaf generator.")
        }

        // --- Double Arched Entry Doors (3 rows) ---
        // 24 in arched - Growing Lites
        "25af14da-d36b-3a4f-8ac6-d91cda5f52d5" => {
            StyleSpec::door("double", "Doors/Exterior", 48.0, 104.0, 2950.0)
                .design("full-lite")
                .arch("round", 24.0)
                .lites("colonial", 2, 4, 0.75)
                .casing(CasingSpec::colonial_ext())
                .hardware("bronze")
                .fit(1.75, 0.25)
                .glazed(true, true)
                .mat("leaf", "door-wood")
                .sizes(&[(48.0, 96.0), (48.0, 104.0), (48.0, 110.0)])
                .kw(&["arched", "double", "round top", "24 in", "lites", "entry"])
                .note("Double round-top arched entry door (pair of 24 in leaves, 48x104 in) with full-lite divided glass and arched transom.")
        }
        // 24 in arched - Growing Panel
        "00839deb-79f7-1a47-aa22-ed8e08b95a55" => {
            StyleSpec::door("double", "Doors/Exterior", 48.0, 104.0, 2650.0)
                .design("six-panel")
                .arch("round", 24.0)
                .casing(CasingSpec::colonial_ext())
                .hardware("bronze")
                .fit(1.75, 0.25)
                .glazed(false, false)
                .mat("leaf", "door-wood")
                .sizes(&[(48.0, 96.0), (48.0, 104.0), (48.0, 110.0)])
                .kw(&["arched", "double", "round top", "24 in", "panel", "entry"])
                .note("Double round-top arched raised-panel entry door (pair of 24 in leaves, 48x104 in).")
        }
        // 30 in arched - bigger lines
        "acf5ca76-1cb1-bd4b-9740-9861bfda8c9b" => {
            StyleSpec::door("double", "Doors/Exterior", 60.0, 110.0, 3450.0)
                .design("half-lite")
                .arch("round", 30.0)
                .lites("colonial", 2, 3, 1.25)
                .casing(CasingSpec::colonial_ext())
                .hardware("black")
                .fit(2.0, 0.25)
                .glazed(true, true)
                .mat("leaf", "door-wood")
                .sizes(&[(60.0, 104.0), (60.0, 110.0), (60.0, 120.0)])
                .kw(&["arched", "double", "round top", "30 in", "bold muntins", "entry"])
                .note("Double round-top arched entry door (pair of 30 in leaves, 60x110 in) with bold 1.25 in muntin bars.")
        }

        // --- General / Modern / Front Entry Doors (10 rows) ---
        // 1 Lite Patio Door 32 Complex
        "4b686d73-c076-8745-99b3-3b47b8026e6d" => {
            StyleSpec::door("hinged", "Doors/Exterior", 32.0, 80.0, 860.0)
                .design("full-lite")
                .casing(CasingSpec {
                    style: "colonial",
                    width: 3.5,
                    interior: true,
                    exterior: true,
                    ext_style: "brickmould",
                    ext_width: 2.25,
                })
                .lintel(LintelSpec::exterior(5.5, 1.0))
                .hardware("bronze")
                .fit(1.75, 0.25)
                .frame(1.75, 1.75)
                .glazed(true, true)
                .mat("leaf", "door-wood")
                .mat("frame", "trim-wood")
                .sizes(&[(32.0, 80.0), (32.0, 84.0), (32.0, 96.0)])
                .kw(&["patio", "1 lite", "32 in", "full-lite", "complex", "wood"])
                .note("32 in full-lite wood patio door with profiled colonial casing, exterior brickmould, and head lintel.")
        }
        // 1 Lite Patio Door 32 Simple
        "0183c0aa-678a-f64e-9558-5f920649b05a" => {
            StyleSpec::door("hinged", "Doors/Exterior", 32.0, 80.0, 690.0)
                .design("full-lite")
                .casing(CasingSpec::flat(3.0, 3.0))
                .hardware("nickel")
                .fit(1.75, 0.25)
                .glazed(true, true)
                .mat("leaf", "door-white")
                .sizes(&[(32.0, 80.0), (32.0, 84.0), (32.0, 96.0)])
                .kw(&["patio", "1 lite", "32 in", "full-lite", "simple"])
                .note("32 in full-lite painted patio door with clean flat casing.")
        }
        // 1 Lite Patio Door 36 Complex
        "277999dd-d4c1-9643-b8be-e1589dc498f0" => {
            StyleSpec::door("hinged", "Doors/Exterior", 36.0, 80.0, 920.0)
                .design("full-lite")
                .casing(CasingSpec {
                    style: "colonial",
                    width: 3.5,
                    interior: true,
                    exterior: true,
                    ext_style: "brickmould",
                    ext_width: 2.25,
                })
                .lintel(LintelSpec::exterior(5.5, 1.0))
                .hardware("bronze")
                .fit(1.75, 0.25)
                .frame(1.75, 1.75)
                .glazed(true, true)
                .mat("leaf", "door-wood")
                .mat("frame", "trim-wood")
                .sizes(&[(36.0, 80.0), (36.0, 84.0), (36.0, 96.0)])
                .kw(&["patio", "1 lite", "36 in", "full-lite", "complex", "wood"])
                .note("36 in full-lite wood patio door with profiled colonial casing, exterior brickmould, and head lintel.")
        }
        // 1 Lite Patio Door 36 Simple
        "c01f97f1-3ee3-944b-8adf-316394930396" => {
            StyleSpec::door("hinged", "Doors/Exterior", 36.0, 80.0, 740.0)
                .design("full-lite")
                .casing(CasingSpec::flat(3.0, 3.0))
                .hardware("nickel")
                .fit(1.75, 0.25)
                .glazed(true, true)
                .mat("leaf", "door-white")
                .sizes(&[(36.0, 80.0), (36.0, 84.0), (36.0, 96.0)])
                .kw(&["patio", "1 lite", "36 in", "full-lite", "simple"])
                .note("36 in full-lite painted patio door with clean flat casing.")
        }
        // Door (General Entry Doors)
        "78e4dc5f-de92-6c4e-b766-ae86494df3f3" => {
            StyleSpec::door("hinged", "Doors/Exterior", 36.0, 80.0, 620.0)
                .design("six-panel")
                .casing(CasingSpec::colonial_ext())
                .hardware("brass")
                .fit(1.75, 0.25)
                .mat("leaf", "door-wood")
                .sizes(&[(32.0, 80.0), (36.0, 80.0), (36.0, 84.0), (36.0, 96.0)])
                .kw(&["entry", "six-panel", "wood", "exterior"])
                .note("Standard 36x80 in 6-panel stained wood exterior entry door.")
        }
        // Rabs Rustic Door
        "11e14e9a-f7b4-9f48-bcf6-b6338df5a0b8" => {
            StyleSpec::door("hinged", "Doors/Exterior", 36.0, 96.0, 1850.0)
                .design("barn")
                .arch("segment", 6.0)
                .casing(CasingSpec::flat(4.5, 4.5))
                .hardware("black")
                .fit(2.25, 0.25)
                .mat("leaf", "wood-walnut")
                .mat("frame", "wood-walnut")
                .mat("casing", "trim-wood")
                .sizes(&[(36.0, 84.0), (36.0, 96.0), (42.0, 96.0)])
                .kw(&["rustic", "plank", "walnut", "arched", "entry"])
                .note("Heavy 2.25 in vertical-plank walnut entry door with 6 in segment arch and black iron hardware; decorative clavos and speakeasy grille are omitted.")
        }
        // Rabs TruStyle TS1000 Door
        "5e719695-ec9b-bc4b-9769-48bdce556fd4" => {
            StyleSpec::door("hinged", "Doors/Exterior", 36.0, 84.0, 840.0)
                .design("shaker")
                .casing(CasingSpec::flat(3.5, 3.5))
                .hardware("nickel")
                .fit(1.75, 0.25)
                .mat("leaf", "door-white")
                .sizes(&[(30.0, 80.0), (32.0, 80.0), (36.0, 80.0), (36.0, 84.0), (36.0, 96.0)])
                .kw(&["shaker", "ts1000", "stile", "rail", "modern", "entry"])
                .note("Architectural recessed-panel entry door inspired by single-panel stile-and-rail proportions; native engine draws a 2-panel shaker face.")
        }
        // Rabs Front Door-2
        "a71960fc-c7fe-4a45-87f5-d4682dcab558" => {
            StyleSpec::door("entry", "Doors/Exterior", 64.0, 96.0, 2750.0)
                .design("craftsman")
                .lites("craftsman", 0, 0, 0.75)
                .casing(CasingSpec::craftsman(4.0, 4.0))
                .hardware("black")
                .fit(1.75, 0.25)
                .glazed(true, true)
                .mat("leaf", "door-oak")
                .mat("frame", "trim-white")
                .sizes(&[(64.0, 80.0), (64.0, 96.0), (72.0, 96.0)])
                .kw(&["front", "entry", "craftsman", "sidelights", "transom"])
                .note("Craftsman oak front entry unit (64x96 in) with flanking glazed sidelights and overhead transom.")
        }
        // Rabs Modern Door-1
        "271b0dc7-cc5c-f04c-827b-5dcbf3607282" => {
            StyleSpec::door("hinged", "Doors/Exterior", 36.0, 96.0, 2150.0)
                .design("full-lite")
                .lites("colonial", 1, 5, 1.75)
                .glass("frosted")
                .casing(CasingSpec::flat(2.5, 2.5))
                .hardware("stainless")
                .fit(2.0, 0.25)
                .glazed(true, true)
                .mat("leaf", "door-black")
                .mat("frame", "trim-black")
                .mat("casing", "trim-black")
                .sizes(&[(36.0, 84.0), (36.0, 96.0), (42.0, 96.0)])
                .kw(&["modern", "contemporary", "frosted", "horizontal", "black", "entry"])
                .note("Contemporary 36x96 in matte black entry door with 5 horizontal frosted glass bands and stainless hardware.")
        }
        // Front Door-96236 (36 in x 96 in)
        "e36e23e2-8fb2-514a-902a-d242af5a37cf" => {
            StyleSpec::door("hinged", "Doors/Exterior", 36.0, 96.0, 1950.0)
                .design("half-lite")
                .lites("prairie", 0, 0, 0.75)
                .casing(CasingSpec {
                    style: "colonial",
                    width: 4.0,
                    interior: true,
                    exterior: true,
                    ext_style: "brickmould",
                    ext_width: 2.5,
                })
                .lintel(LintelSpec::exterior(6.0, 1.0))
                .hardware("bronze")
                .fit(2.0, 0.25)
                .glazed(true, true)
                .mat("leaf", "door-navy")
                .sizes(&[(36.0, 84.0), (36.0, 96.0), (42.0, 96.0)])
                .kw(&["front", "96x36", "tall", "prairie", "entry"])
                .note("Tall 36x96 in painted navy front entry door with prairie upper lites, brickmould, and exterior head lintel.")
        }

        // --- Slim Panels (6 rows) ---
        // 18" Slim Panel Complex
        "fbc8bc6d-cc53-1f4c-b6f2-d341ab5a4b6e" => {
            StyleSpec::door("hinged", "Doors/Exterior", 18.0, 80.0, 480.0)
                .design("six-panel")
                .casing(CasingSpec {
                    style: "colonial",
                    width: 3.5,
                    interior: true,
                    exterior: true,
                    ext_style: "brickmould",
                    ext_width: 2.25,
                })
                .hardware("bronze")
                .fit(1.75, 0.25)
                .mat("leaf", "door-wood")
                .sizes(&[(18.0, 80.0), (18.0, 84.0), (18.0, 96.0)])
                .kw(&["slim", "18 in", "narrow", "raised panel", "complex"])
                .note("Narrow 18 in raised-panel wood door leaf with profiled colonial casing and brickmould.")
        }
        // 18" Slim Panel Complex with Lites
        "b08dc807-ec2d-8a46-bebc-eefd94ce7b26" => {
            StyleSpec::door("hinged", "Doors/Exterior", 18.0, 80.0, 590.0)
                .design("half-lite")
                .lites("colonial", 1, 3, 0.6)
                .casing(CasingSpec {
                    style: "colonial",
                    width: 3.5,
                    interior: true,
                    exterior: true,
                    ext_style: "brickmould",
                    ext_width: 2.25,
                })
                .hardware("bronze")
                .fit(1.75, 0.25)
                .glazed(true, true)
                .mat("leaf", "door-wood")
                .sizes(&[(18.0, 80.0), (18.0, 84.0), (18.0, 96.0)])
                .kw(&["slim", "18 in", "narrow", "lites", "complex"])
                .note("Narrow 18 in wood half-lite door leaf with 3 stacked upper lites and profiled casing.")
        }
        // 18" Slim Panel Simple
        "4c11e71c-8f0c-d14a-bb64-737fc02a1565" => {
            StyleSpec::door("hinged", "Doors/Exterior", 18.0, 80.0, 390.0)
                .design("shaker")
                .casing(CasingSpec::flat(3.0, 3.0))
                .hardware("nickel")
                .fit(1.75, 0.25)
                .mat("leaf", "door-white")
                .sizes(&[(18.0, 80.0), (18.0, 84.0), (18.0, 96.0)])
                .kw(&["slim", "18 in", "narrow", "shaker", "simple"])
                .note("Narrow 18 in flat-panel painted door leaf with simple flat casing.")
        }
        // 18" Slim Panel Simple with Lights
        "2456cb51-452d-8348-9a32-eac507971b02" => {
            StyleSpec::door("hinged", "Doors/Exterior", 18.0, 80.0, 490.0)
                .design("full-lite")
                .lites("colonial", 1, 4, 0.55)
                .casing(CasingSpec::flat(3.0, 3.0))
                .hardware("nickel")
                .fit(1.75, 0.25)
                .glazed(true, true)
                .mat("leaf", "door-white")
                .sizes(&[(18.0, 80.0), (18.0, 84.0), (18.0, 96.0)])
                .kw(&["slim", "18 in", "narrow", "lights", "lites", "simple"])
                .note("Narrow 18 in full-lite painted door leaf with 4 stacked lites and flat casing.")
        }
        // 24in Panel Simple
        "226cc55a-5f85-7d45-a549-188bac69f5e3" => {
            StyleSpec::door("hinged", "Doors/Exterior", 24.0, 80.0, 440.0)
                .design("shaker")
                .casing(CasingSpec::flat(3.0, 3.0))
                .hardware("nickel")
                .fit(1.75, 0.25)
                .mat("leaf", "door-white")
                .sizes(&[(24.0, 80.0), (24.0, 84.0), (24.0, 96.0)])
                .kw(&["slim", "24 in", "shaker", "simple", "panel"])
                .note("24 in flat-panel painted door leaf with clean flat casing.")
        }
        // 24in Panel Simple with Lights
        "ea1bc4d6-77bd-a84e-b68c-ae1442cf81ee" => {
            StyleSpec::door("hinged", "Doors/Exterior", 24.0, 80.0, 560.0)
                .design("full-lite")
                .lites("colonial", 2, 4, 0.6)
                .casing(CasingSpec::flat(3.0, 3.0))
                .hardware("nickel")
                .fit(1.75, 0.25)
                .glazed(true, true)
                .mat("leaf", "door-white")
                .sizes(&[(24.0, 80.0), (24.0, 84.0), (24.0, 96.0)])
                .kw(&["slim", "24 in", "lights", "lites", "simple", "full-lite"])
                .note("24 in full-lite painted door leaf with 8-lite grid and flat casing.")
        }

        // --- Main Garage Doors (10 rows) ---
        // 4 Panel Glass Garage Door Double
        "f4dcde3a-cfeb-8a4d-9e2f-f7bdd917f70c" => {
            StyleSpec::door("garage", "Doors/Garage", 192.0, 84.0, 4200.0)
                .casing(CasingSpec::garage())
                .hardware("black")
                .glass("frosted")
                .garage_windows(true)
                .glazed(true, true)
                .mat("leaf", "metal-black")
                .mat("frame", "metal-black")
                .sizes(&[(192.0, 84.0), (216.0, 84.0), (192.0, 96.0)])
                .kw(&["garage", "glass", "modern", "aluminum", "double", "16x7"])
                .note("Modern full-view double garage door (16x7 ft) in matte black with frosted glass; native sectional generator glazes the top section and renders panels below.")
        }
        // 4 Panel Glass Garage Door Single
        "9dfde1e1-5f52-4d4b-8ada-07fb21d5154e" => {
            StyleSpec::door("garage", "Doors/Garage", 108.0, 84.0, 2400.0)
                .casing(CasingSpec::garage())
                .hardware("black")
                .glass("frosted")
                .garage_windows(true)
                .glazed(true, true)
                .mat("leaf", "metal-black")
                .mat("frame", "metal-black")
                .sizes(&[(96.0, 84.0), (108.0, 84.0), (108.0, 96.0)])
                .kw(&["garage", "glass", "modern", "aluminum", "single", "9x7"])
                .note("Modern full-view single garage door (9x7 ft) in matte black with frosted glass; native sectional generator glazes the top section and renders panels below.")
        }
        // Cedar Garage Double Door
        "7c01d102-9e3a-3d45-946d-8e1e9a32a5f7" => {
            StyleSpec::door("garage", "Doors/Garage", 192.0, 84.0, 3600.0)
                .casing(CasingSpec::garage())
                .hardware("black")
                .mat("leaf", "wood-cedar")
                .mat("frame", "wood-cedar")
                .mat("casing", "trim-wood")
                .sizes(&[(192.0, 84.0), (216.0, 84.0), (192.0, 96.0)])
                .kw(&["garage", "cedar", "wood", "double", "sectional", "16x7"])
                .note("Warm cedar double sectional overhead garage door (16x7 ft) with black hardware.")
        }
        // Cedar Garage Single Door
        "02528778-d823-ae4c-a1a8-ff2b70768f0e" => {
            StyleSpec::door("garage", "Doors/Garage", 108.0, 84.0, 2100.0)
                .casing(CasingSpec::garage())
                .hardware("black")
                .mat("leaf", "wood-cedar")
                .mat("frame", "wood-cedar")
                .mat("casing", "trim-wood")
                .sizes(&[(96.0, 84.0), (108.0, 84.0), (108.0, 96.0)])
                .kw(&["garage", "cedar", "wood", "single", "sectional", "9x7"])
                .note("Warm cedar single sectional overhead garage door (9x7 ft) with black hardware.")
        }
        // Door Panel For Garage Generator
        "9ff438ae-e4d8-4543-bd0d-4107251f9297" => {
            StyleSpec::door("garage", "Doors/Garage", 108.0, 84.0, 1150.0)
                .casing(CasingSpec::garage())
                .hardware("galvanized")
                .mat("leaf", "door-white")
                .sizes(&[(96.0, 84.0), (108.0, 84.0), (192.0, 84.0), (192.0, 96.0)])
                .kw(&["garage", "generator", "modular", "overhead", "sectional"])
                .note("Modular white sectional overhead garage door unit (9x7 ft) sized for parametric garage bays.")
        }
        // Garage Door - Double w/Glass Top Panel
        "15f5e6c1-e661-0a4a-9853-aa760c316745" => {
            StyleSpec::door("garage", "Doors/Garage", 192.0, 84.0, 2350.0)
                .casing(CasingSpec::garage())
                .hardware("galvanized")
                .lites("colonial", 2, 1, 0.75)
                .garage_windows(true)
                .glazed(true, true)
                .mat("leaf", "door-white")
                .sizes(&[(192.0, 84.0), (216.0, 84.0), (192.0, 96.0)])
                .kw(&["garage", "double", "glass", "top panel", "windows", "16x7"])
                .note("Double white sectional garage door (16x7 ft) with divided-lite glazed top section.")
        }
        // Johnson Garage Door Panel
        "a6e17549-df22-b646-8246-87c966dd2116" => {
            StyleSpec::door("garage", "Doors/Garage", 192.0, 96.0, 2950.0)
                .casing(CasingSpec::garage())
                .hardware("bronze")
                .lites("prairie", 0, 0, 0.75)
                .garage_windows(true)
                .glazed(true, true)
                .mat("leaf", "door-wood")
                .sizes(&[(108.0, 96.0), (192.0, 84.0), (192.0, 96.0)])
                .kw(&["garage", "wood", "tall", "16x8", "prairie", "sectional"])
                .note("Tall stained-wood 5-section overhead garage door (16x8 ft) with prairie glazed top section.")
        }
        // Rabs Carriage Dog Ear Door(Apply as Hinge Double Door With DogEar Arch)
        "72182ea5-c9db-f348-8c01-c3a19848e74d" => {
            let mut s = StyleSpec::door("double", "Doors/Garage", 108.0, 96.0, 2850.0)
                .design("barn")
                .arch("tudor", 12.0)
                .casing(CasingSpec::garage())
                .hardware("black")
                .fit(2.0, 0.25)
                .mat("leaf", "wood-cedar")
                .mat("frame", "wood-cedar")
                .mat("casing", "trim-wood")
                .sizes(&[(96.0, 96.0), (108.0, 96.0), (120.0, 96.0)])
                .kw(&["carriage", "dog ear", "arch", "double", "cedar", "garage"])
                .note("Swinging double cedar carriage garage door (9x8 ft); dog-ear clipped arch is approximated with a shallow 12 in Tudor arch.");
            s.exterior_key = true;
            s
        }
        // Rabs Cedar Single Carriage Door
        "0bf96204-65d0-3447-8067-b627fe490fab" => {
            let mut s = StyleSpec::door("double", "Doors/Garage", 108.0, 84.0, 2450.0)
                .design("barn")
                .casing(CasingSpec::garage())
                .hardware("black")
                .fit(2.0, 0.25)
                .mat("leaf", "wood-cedar")
                .mat("frame", "wood-cedar")
                .mat("casing", "trim-wood")
                .sizes(&[(96.0, 84.0), (108.0, 84.0), (108.0, 96.0)])
                .kw(&["carriage", "cedar", "swinging", "single bay", "garage"])
                .note("Swinging double-leaf cedar carriage door sized for a single 9x7 ft garage bay.");
            s.exterior_key = true;
            s
        }
        // Rabs Cedar Single Garage Carriage Door
        "e0ef8736-0435-7843-815e-eb7ae3ef949d" => {
            StyleSpec::door("garage", "Doors/Garage", 108.0, 96.0, 2650.0)
                .casing(CasingSpec::garage())
                .hardware("black")
                .lites("colonial", 2, 1, 0.75)
                .garage_windows(true)
                .glazed(true, true)
                .mat("leaf", "wood-cedar")
                .mat("frame", "wood-cedar")
                .mat("casing", "trim-wood")
                .sizes(&[(96.0, 84.0), (108.0, 84.0), (108.0, 96.0)])
                .kw(&["carriage", "cedar", "overhead", "garage", "windows", "9x8"])
                .note("Overhead cedar carriage-house single garage door (9x8 ft) with glazed colonial top section.")
        }

        // --- Recessed Overhead Garage Door Panels P01-P06 (6 rows) ---
        // Garage Door P01 (2-Panel)
        "0aa56177-82c6-b549-9bd8-812763d3b453" => {
            StyleSpec::door("garage", "Doors/Garage", 96.0, 84.0, 1050.0)
                .casing(CasingSpec::garage())
                .hardware("galvanized")
                .mat("leaf", "door-white")
                .sizes(&[(96.0, 84.0), (96.0, 96.0)])
                .kw(&["garage", "p01", "2-panel", "overhead", "recessed", "8x7"])
                .note("Compact 8x7 ft recessed sectional overhead garage door (P01 series).")
        }
        // Garage Door P02 (4-Panel)
        "13e90d36-18ca-be44-aab5-4825fc9b45ee" => {
            StyleSpec::door("garage", "Doors/Garage", 108.0, 84.0, 1180.0)
                .casing(CasingSpec::garage())
                .hardware("galvanized")
                .mat("leaf", "door-white")
                .sizes(&[(108.0, 84.0), (108.0, 96.0)])
                .kw(&["garage", "p02", "4-panel", "overhead", "recessed", "9x7"])
                .note("Standard 9x7 ft 4-panel recessed sectional overhead garage door (P02 series).")
        }
        // Garage Door P03 (4-Panel long)
        "3c660c6c-13cf-704d-baea-a07a37ee171e" => {
            StyleSpec::door("garage", "Doors/Garage", 120.0, 84.0, 1390.0)
                .casing(CasingSpec::garage())
                .hardware("galvanized")
                .garage_windows(true)
                .glazed(true, true)
                .mat("leaf", "trim-cream")
                .sizes(&[(120.0, 84.0), (120.0, 96.0)])
                .kw(&["garage", "p03", "4-panel long", "ranch", "overhead", "10x7"])
                .note("Wide single 10x7 ft long-panel recessed sectional overhead garage door with glazed top section (P03 series).")
        }
        // Garage Door P04 (6-Panel)
        "4ffe4622-6aef-1f44-b356-15b962dfcf0c" => {
            StyleSpec::door("garage", "Doors/Garage", 144.0, 84.0, 1580.0)
                .casing(CasingSpec::garage())
                .hardware("galvanized")
                .mat("leaf", "door-white")
                .sizes(&[(144.0, 84.0), (144.0, 96.0)])
                .kw(&["garage", "p04", "6-panel", "overhead", "recessed", "12x7"])
                .note("Intermediate 12x7 ft 6-panel recessed sectional overhead garage door (P04 series).")
        }
        // Garage Door P05 (8-Panel)
        "ab764519-0850-4244-a26a-e9ddf88d5632" => {
            StyleSpec::door("garage", "Doors/Garage", 192.0, 84.0, 1920.0)
                .casing(CasingSpec::garage())
                .hardware("galvanized")
                .mat("leaf", "door-white")
                .sizes(&[(192.0, 84.0), (216.0, 84.0), (192.0, 96.0)])
                .kw(&["garage", "p05", "8-panel", "double", "overhead", "16x7"])
                .note("Double 16x7 ft 8-panel recessed sectional overhead garage door (P05 series).")
        }
        // Garage Door P06 (Tall Overhead)
        "1bd9c7ca-27ac-a146-bb17-134a1f27cd55" => {
            StyleSpec::door("garage", "Doors/Garage", 192.0, 96.0, 2450.0)
                .casing(CasingSpec::garage())
                .hardware("black")
                .garage_windows(true)
                .glazed(true, true)
                .mat("leaf", "door-black")
                .sizes(&[(192.0, 96.0), (216.0, 96.0)])
                .kw(&["garage", "p06", "tall", "double", "black", "overhead", "16x8"])
                .note("Tall 16x8 ft 5-row matte black sectional overhead garage door with glazed top section (P06 series).")
        }

        // --- Interior Doors (4 rows) ---
        // Custom Commercial Glass Door
        "f9b2cdce-eb0d-c94e-8003-c06051345b9c" => {
            StyleSpec::door("hinged", "Doors/Hinged", 36.0, 84.0, 1350.0)
                .design("full-lite")
                .casing(CasingSpec::flat(2.0, 2.0))
                .hardware("stainless")
                .fit(1.75, 0.5)
                .frame(2.0, 2.0)
                .glazed(true, true)
                .mat("leaf", "metal-aluminum")
                .mat("frame", "metal-aluminum")
                .mat("casing", "metal-aluminum")
                .sizes(&[(36.0, 84.0), (36.0, 96.0), (42.0, 84.0)])
                .kw(&["commercial", "storefront", "aluminum", "office", "glass"])
                .note("Commercial full-lite brushed aluminum interior/office glass door (36x84 in) with tempered glazing.")
        }
        // Mirrored One Side Panel Door
        "ab3f8d97-b21b-a646-8ad3-0ea16e4cabd2" => {
            StyleSpec::door("hinged", "Doors/Hinged", 30.0, 80.0, 540.0)
                .design("slab")
                .casing(CasingSpec::colonial_int())
                .hardware("chrome")
                .fit(1.375, 0.5)
                .mat("leaf", "mirror")
                .mat("frame", "trim-white")
                .sizes(&[(24.0, 80.0), (28.0, 80.0), (30.0, 80.0), (32.0, 80.0), (36.0, 80.0)])
                .kw(&["mirror", "closet", "bedroom", "wardrobe", "slab"])
                .note("Bedroom/closet mirrored slab door; native door leaf applies the mirror finish on both faces rather than one side only.")
        }
        // Rabs Glass Partition
        "5e6c7eea-e14f-3240-a288-85e815e931f5" => {
            StyleSpec::door("fixed-door", "Doors/Specialty", 48.0, 96.0, 1180.0)
                .design("full-lite")
                .lites("colonial", 2, 4, 0.75)
                .casing(CasingSpec::flat(1.5, 1.5))
                .sill_trim("none")
                .hardware("black")
                .fit(1.5, 0.0)
                .open_state(0.0, 0.0, false, false)
                .glazed(true, true)
                .mat("leaf", "metal-black")
                .mat("frame", "metal-black")
                .mat("casing", "metal-black")
                .sizes(&[(36.0, 84.0), (48.0, 96.0), (60.0, 96.0), (72.0, 96.0)])
                .kw(&["partition", "office", "steel", "glass", "divider", "fixed"])
                .note("Fixed black steel-framed interior glass partition panel (48x96 in) with 2x4 divided lites.")
        }
        // Rabs Sun Door
        "12038e5d-6dc1-5b41-97f9-4347764292a1" => {
            StyleSpec::door("hinged", "Doors/Hinged", 32.0, 80.0, 760.0)
                .design("half-lite")
                .lites("diamond", 0, 0, 0.5)
                .casing(CasingSpec::colonial_int())
                .hardware("brass")
                .fit(1.75, 0.5)
                .glazed(true, true)
                .mat("leaf", "door-oak")
                .mat("frame", "trim-wood")
                .sizes(&[(30.0, 80.0), (32.0, 80.0), (36.0, 80.0)])
                .kw(&["sun", "sunburst", "decorative", "oak", "half-lite"])
                .note("Decorative interior half-lite oak door; radial sunburst muntins are approximated with diamond lattice lites.")
        }

        _ => panic!("Missing opening design for {row:?}"),
    }
}
