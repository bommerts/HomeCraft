//! Build-time generator for original native residential catalog collections:
//! architectural quick components, window accessories, stair and railing parts,
//! and MEP fixtures. Each item carries quantized 3D geometry appended to the
//! shared models bank, a compact matching 2D plan symbol, and validated
//! material slots referencing only existing catalog materials.

use super::json::{Owned, PlanEdit, PlanRef};
use std::collections::{HashMap, HashSet};
use std::f64::consts::{PI, TAU};
use std::ffi::CString;

/// Extend the merged catalog root with native `hc-part-*` component models.
/// Preserves all existing items and their original order, appends custom
/// geometry via `super::append_mesh`, and runs full generator validation.
pub(super) fn extend(mut root: PlanEdit<'_>) {
    let valid_materials = collect_material_ids(root.view());
    let valid_layers = collect_layer_ids(root.view());
    let (existing_ids, initial_order) = collect_existing_items(root.view());

    assert!(
        !valid_materials.is_empty(),
        "components: catalog has no materials"
    );
    assert!(
        !valid_layers.is_empty(),
        "components: catalog has no layers"
    );
    assert!(
        !initial_order.is_empty(),
        "components: catalog has no base items"
    );

    let mut builder = CatalogBuilder {
        items: root.field(c"items"),
        valid_materials,
        valid_layers,
        existing_ids,
        added_ids: HashSet::new(),
        stats: BuildStats::default(),
    };

    add_architectural_components(&mut builder);
    add_window_accessories(&mut builder);
    add_stair_railing_parts(&mut builder);
    add_mep_fixtures(&mut builder);

    let added_count = builder.added_ids.len();
    let stats = builder.stats.clone();
    drop(builder);

    validate_final_catalog(root.view(), &initial_order, added_count, &stats);
}

fn collect_material_ids(root: PlanRef<'_>) -> HashSet<String> {
    let mut set = HashSet::new();
    for entry in root.field(c"materials").children() {
        if let Some(key) = entry.key() {
            if let Ok(s) = key.to_str() {
                set.insert(s.to_owned());
            }
        }
    }
    set
}

fn collect_layer_ids(root: PlanRef<'_>) -> HashSet<String> {
    let mut set = HashSet::new();
    for entry in root.field(c"layers").children() {
        if let Ok(s) = entry.id().to_str() {
            if !s.is_empty() {
                set.insert(s.to_owned());
            }
        }
    }
    set
}

fn collect_existing_items(root: PlanRef<'_>) -> (HashSet<String>, Vec<String>) {
    let mut ids = HashSet::new();
    let mut order = Vec::new();
    for entry in root.field(c"items").children() {
        let key = entry
            .key()
            .expect("components: existing item missing key")
            .to_str()
            .expect("components: existing item key not UTF-8")
            .to_owned();
        assert!(
            ids.insert(key.clone()),
            "components: duplicate existing item key {key}"
        );
        order.push(key);
    }
    (ids, order)
}

#[derive(Clone, Default)]
struct BuildStats {
    items: usize,
    total_verts: usize,
    total_tris: usize,
    total_mesh_bytes: usize,
    total_sym_prims: usize,
    categories: HashMap<String, usize>,
}

struct CatalogBuilder<'a> {
    items: PlanEdit<'a>,
    valid_materials: HashSet<String>,
    valid_layers: HashSet<String>,
    existing_ids: HashSet<String>,
    added_ids: HashSet<String>,
    stats: BuildStats,
}

#[derive(Clone, Copy)]
enum Mount {
    Floor,
    Wall,
    Ceiling,
}

impl Mount {
    fn as_str(self) -> &'static str {
        match self {
            Mount::Floor => "floor",
            Mount::Wall => "wall",
            Mount::Ceiling => "ceiling",
        }
    }
}

struct MepMeta {
    role: &'static str,
    abbr: &'static str,
    cost: f64,
}

struct ElecMeta {
    kind: &'static str,
    code: &'static str,
    description: &'static str,
    box_kind: &'static str,
    plate: bool,
    load: bool,
    cost: f64,
    lumens: Option<f64>,
    kelvin: Option<f64>,
}

struct LightSpec {
    kind: &'static str,
    lumens: f64,
    kelvin: f64,
    tilt: f64,
    direction: f64,
    cutoff: f64,
    dropoff: f64,
    from_base: f64,
    x: f64,
    y: f64,
}

struct FixtureMeta {
    hot: bool,
    cold: bool,
    drain: bool,
    vented: bool,
    supply_h: f64,
    drain_h: f64,
    drain_back: f64,
    supply_sz: f64,
    drain_sz: f64,
}

struct ItemSpec {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    w: f64,
    h: f64,
    d: f64,
    layer: &'static str,
    mount: Mount,
    elevation: f64,
    snap_to_walls: bool,
    slots: Vec<(&'static str, &'static str)>,
    keywords: Vec<&'static str>,
    price: Option<(f64, f64)>,
    mep: Option<MepMeta>,
    electrical: Option<ElecMeta>,
    lights: Vec<LightSpec>,
    fixture: Option<FixtureMeta>,
    mesh: MeshBuilder,
    sym: SymBuilder,
}

impl ItemSpec {
    #[allow(clippy::too_many_arguments)]
    fn new(
        id: &'static str,
        name: &'static str,
        category: &'static str,
        w: f64,
        h: f64,
        d: f64,
        layer: &'static str,
        mount: Mount,
    ) -> Self {
        Self {
            id,
            name,
            category,
            w,
            h,
            d,
            layer,
            mount,
            elevation: 0.0,
            snap_to_walls: matches!(mount, Mount::Wall),
            slots: Vec::new(),
            keywords: Vec::new(),
            price: None,
            mep: None,
            electrical: None,
            lights: Vec::new(),
            fixture: None,
            mesh: MeshBuilder::new(),
            sym: SymBuilder::new(),
        }
    }

    fn elev(mut self, e: f64) -> Self {
        self.elevation = e;
        self
    }

    fn snap(mut self, s: bool) -> Self {
        self.snap_to_walls = s;
        self
    }

    fn slots(mut self, pairs: &[(&'static str, &'static str)]) -> Self {
        self.slots.extend_from_slice(pairs);
        self
    }

    fn kw(mut self, words: &[&'static str]) -> Self {
        self.keywords.extend_from_slice(words);
        self
    }

    fn price(mut self, unit: f64, labor: f64) -> Self {
        self.price = Some((unit, labor));
        self
    }

    fn mep(mut self, role: &'static str, abbr: &'static str, cost: f64) -> Self {
        self.mep = Some(MepMeta { role, abbr, cost });
        self
    }

    #[allow(clippy::too_many_arguments)]
    fn elec(
        mut self,
        kind: &'static str,
        code: &'static str,
        description: &'static str,
        box_kind: &'static str,
        plate: bool,
        load: bool,
        cost: f64,
    ) -> Self {
        self.electrical = Some(ElecMeta {
            kind,
            code,
            description,
            box_kind,
            plate,
            load,
            cost,
            lumens: None,
            kelvin: None,
        });
        self
    }

    #[allow(clippy::too_many_arguments)]
    fn light(
        mut self,
        code: &'static str,
        description: &'static str,
        box_kind: &'static str,
        cost: f64,
        lumens: f64,
        kelvin: f64,
        sources: Vec<LightSpec>,
    ) -> Self {
        self.electrical = Some(ElecMeta {
            kind: "light",
            code,
            description,
            box_kind,
            plate: false,
            load: true,
            cost,
            lumens: Some(lumens),
            kelvin: Some(kelvin),
        });
        self.lights = sources;
        self
    }

    fn fixture(mut self, f: FixtureMeta) -> Self {
        self.fixture = Some(f);
        self
    }
}

fn cstr(s: &str) -> CString {
    assert!(!s.contains('\0'), "components: interior NUL in {s:?}");
    assert!(
        !s.contains('\u{2014}'),
        "components: em dash disallowed in {s:?}"
    );
    CString::new(s).expect("CString")
}

fn valid_id_slug(id: &str) -> bool {
    id.starts_with("hc-part-")
        && id.len() > 8
        && id.len() <= 56
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.ends_with('-')
        && !id.contains("--")
}

fn valid_hex_color(c: &str) -> bool {
    let b = c.as_bytes();
    b.len() == 7 && b[0] == b'#' && b[1..].iter().all(|x| x.is_ascii_hexdigit())
}

impl CatalogBuilder<'_> {
    fn add(&mut self, spec: ItemSpec) {
        let id = spec.id;
        assert!(valid_id_slug(id), "components: invalid item id {id:?}");
        assert!(
            !self.existing_ids.contains(id),
            "components: id collides with existing catalog item {id:?}"
        );
        assert!(
            self.added_ids.insert(id.to_owned()),
            "components: duplicate generated item id {id:?}"
        );
        assert!(
            !spec.name.trim().is_empty() && !spec.name.contains('\u{2014}'),
            "components: invalid name on {id}"
        );
        assert!(
            !spec.category.trim().is_empty() && !spec.category.contains('\u{2014}'),
            "components: invalid category on {id}"
        );
        assert!(
            spec.w.is_finite()
                && spec.h.is_finite()
                && spec.d.is_finite()
                && spec.w > 0.05
                && spec.h > 0.05
                && spec.d > 0.05,
            "components: non-positive or non-finite dimensions on {id}"
        );
        assert!(
            self.valid_layers.contains(spec.layer),
            "components: unknown layer {:?} on {id}",
            spec.layer
        );
        assert!(
            !spec.keywords.is_empty(),
            "components: empty keywords on {id}"
        );
        assert!(!spec.slots.is_empty(), "components: empty slots on {id}");

        let mut declared_slots = HashSet::new();
        for &(slot_name, mat_id) in &spec.slots {
            assert!(
                !slot_name.is_empty(),
                "components: empty slot name on {id}"
            );
            assert!(
                declared_slots.insert(slot_name),
                "components: duplicate slot {slot_name:?} on {id}"
            );
            assert!(
                self.valid_materials.contains(mat_id),
                "components: unknown material {mat_id:?} in slot {slot_name:?} on {id}"
            );
        }

        let built_mesh = spec.mesh.finalize(id, spec.w, spec.h, spec.d);
        assert!(
            !built_mesh.slots.is_empty(),
            "components: mesh has no slots on {id}"
        );
        let used_slots: HashSet<&str> = built_mesh.slots.iter().map(String::as_str).collect();
        for used in &used_slots {
            assert!(
                declared_slots.contains(used),
                "components: mesh references undeclared slot {used:?} on {id}"
            );
        }
        for &(slot_name, _) in &spec.slots {
            let allow_off = matches!(slot_name, "lensOff" | "bulbOff") && !spec.lights.is_empty();
            assert!(
                used_slots.contains(slot_name) || allow_off,
                "components: unused material slot {slot_name:?} on {id}"
            );
        }

        spec.sym.validate(id);

        // Assemble item via PlanEdit, then round-trip through JSON bytes so
        // every NUMBER node has its exact spelling populated for catalog.pack.
        let mut draft = Owned::empty_object();
        {
            let mut e = draft.edit();
            let id_c = cstr(id);
            let name_c = cstr(spec.name);
            let cat_c = cstr(spec.category);
            let layer_c = cstr(spec.layer);
            let mount_c = cstr(spec.mount.as_str());

            e.set_text(c"id", &id_c);
            e.set_text(c"name", &name_c);
            e.set_text(c"category", &cat_c);
            e.set_number(c"width", round3(spec.w));
            e.set_number(c"height", round3(spec.h));
            e.set_number(c"depth", round3(spec.d));
            e.set_text(c"layer", &layer_c);
            e.set_text(c"mount", &mount_c);
            if spec.elevation.abs() > 1e-6 {
                e.set_number(c"elevation", round3(spec.elevation));
            }
            if spec.snap_to_walls {
                e.set_flag(c"snapToWalls", true);
            }

            if !spec.lights.is_empty() {
                if let Some(ref el) = spec.electrical {
                    let mut dp = e.ensure_object(c"defaultProps");
                    dp.set_flag(c"on", true);
                    if let Some(lm) = el.lumens {
                        dp.set_number(c"lumens", lm);
                    }
                    if let Some(kv) = el.kelvin {
                        dp.set_number(c"kelvin", kv);
                    }
                }
            }

            {
                let mut slots_obj = e.ensure_object(c"slots");
                for &(slot_name, mat_id) in &spec.slots {
                    let sk = cstr(slot_name);
                    let mv = cstr(mat_id);
                    slots_obj.set_text(&sk, &mv);
                }
            }

            {
                let mut kws = e.ensure_array(c"keywords");
                for &kw in &spec.keywords {
                    let kc = cstr(kw);
                    kws.append_owned(Owned::text(&kc));
                }
            }

            spec.sym.write_into(e.ensure_array(c"symbol"));

            {
                let mut m = e.ensure_object(c"mesh");
                m.set_number(c"offset", built_mesh.offset as f64);
                m.set_number(c"count", built_mesh.vert_count as f64);
                m.set_number(c"triangles", built_mesh.tri_count as f64);
                m.set_number(c"scale", built_mesh.scale);
                let mut ms = m.ensure_array(c"slots");
                for s in &built_mesh.slots {
                    let sc = cstr(s);
                    ms.append_owned(Owned::text(&sc));
                }
            }

            if let Some((unit, labor)) = spec.price {
                let mut p = e.ensure_object(c"price");
                p.set_number(c"unitCost", unit);
                p.set_number(c"labor", labor);
            }

            if let Some(mep) = spec.mep {
                let mut mo = e.ensure_object(c"mep");
                let role_c = cstr(mep.role);
                let abbr_c = cstr(mep.abbr);
                mo.set_text(c"role", &role_c);
                mo.set_text(c"abbr", &abbr_c);
                mo.set_number(c"cost", mep.cost);
            }

            if let Some(el) = spec.electrical {
                let mut eo = e.ensure_object(c"electrical");
                let kind_c = cstr(el.kind);
                let code_c = cstr(el.code);
                let desc_c = cstr(el.description);
                let box_c = cstr(el.box_kind);
                eo.set_text(c"id", &id_c);
                eo.set_text(c"kind", &kind_c);
                eo.set_text(c"code", &code_c);
                eo.set_text(c"description", &desc_c);
                eo.set_text(c"mount", &mount_c);
                eo.set_text(c"box", &box_c);
                eo.set_flag(c"plate", el.plate);
                eo.set_flag(c"load", el.load);
                eo.set_number(c"cost", el.cost);
                if let Some(lm) = el.lumens {
                    eo.set_number(c"lumens", lm);
                }
                if let Some(kv) = el.kelvin {
                    eo.set_number(c"kelvin", kv);
                }
            }

            if !spec.lights.is_empty() {
                let mut ls = e.ensure_array(c"lights");
                for (idx, l) in spec.lights.iter().enumerate() {
                    let mut lo = ls.append_object();
                    let lname = cstr(&format!("Light {}", idx + 1));
                    let ltype = cstr(l.kind);
                    lo.set_text(c"name", &lname);
                    lo.set_text(c"type", &ltype);
                    lo.set_number(c"lumens", l.lumens);
                    lo.set_number(c"kelvin", l.kelvin);
                    lo.set_number(c"tilt", l.tilt);
                    lo.set_number(c"direction", l.direction);
                    lo.set_number(c"cutoff", l.cutoff);
                    lo.set_number(c"dropoff", l.dropoff);
                    lo.set_number(c"fromBase", round3(l.from_base));
                    lo.set_number(c"x", round3(l.x));
                    lo.set_number(c"y", round3(l.y));
                    lo.set_flag(c"on", true);
                    lo.set_flag(c"shadows", false);
                    lo.set_flag(c"showPosition", false);
                }
            }

            if let Some(fx) = spec.fixture {
                let mut fp = e.ensure_object(c"fixtureProfile");
                fp.set_flag(c"hot", fx.hot);
                fp.set_flag(c"cold", fx.cold);
                fp.set_flag(c"drain", fx.drain);
                fp.set_flag(c"vented", fx.vented);
                fp.set_number(c"supplyHeight", round3(fx.supply_h));
                fp.set_number(c"drainHeight", round3(fx.drain_h));
                fp.set_number(c"drainFromBack", round3(fx.drain_back));
                fp.set_number(c"supplySize", round3(fx.supply_sz));
                fp.set_number(c"drainSize", round3(fx.drain_sz));
            }
        }

        let encoded = draft
            .view()
            .encode_bounded(2 * 1024 * 1024)
            .unwrap_or_else(|| panic!("components: failed to encode item {id}"));
        let parsed = Owned::from_bytes(encoded.as_bytes())
            .unwrap_or_else(|| panic!("components: failed to parse encoded item {id}"));

        let id_c = cstr(id);
        assert!(
            self.items.view().field(&id_c).is_null(),
            "components: item {id} already present in items"
        );
        self.items.replace(&id_c, parsed);

        self.stats.items += 1;
        self.stats.total_verts += built_mesh.vert_count;
        self.stats.total_tris += built_mesh.tri_count;
        self.stats.total_mesh_bytes += built_mesh.byte_len;
        self.stats.total_sym_prims += spec.sym.prims.len();
        *self
            .stats
            .categories
            .entry(spec.category.to_owned())
            .or_insert(0) += 1;
    }
}

fn validate_final_catalog(
    root: PlanRef<'_>,
    initial_order: &[String],
    added_count: usize,
    stats: &BuildStats,
) {
    assert!(
        added_count >= 300 && added_count == stats.items,
        "components: expected >= 300 items, got {added_count}"
    );
    let items = root.field(c"items");
    let expected_total = initial_order.len() + added_count;
    assert_eq!(
        items.count() as usize,
        expected_total,
        "components: unexpected total item count"
    );

    // Verify existing entries and their exact original order were untouched.
    for (idx, expected_key) in initial_order.iter().enumerate() {
        let actual = items
            .at(idx as i32)
            .key()
            .expect("components: existing item lost key")
            .to_str()
            .expect("components: key utf8");
        assert_eq!(
            actual, expected_key,
            "components: existing item order disturbed at index {idx}"
        );
    }

    // Verify every newly appended item in place.
    let materials = root.field(c"materials");
    for idx in initial_order.len()..expected_total {
        let item = items.at(idx as i32);
        let key = item
            .key()
            .expect("components: new item missing key")
            .to_str()
            .expect("components: key utf8");
        let id = item.id().to_str().expect("components: id utf8");
        assert_eq!(key, id, "components: key/id mismatch on {key}");
        assert!(
            id.starts_with("hc-part-"),
            "components: missing hc-part- prefix on {id}"
        );
        assert!(
            !item.has(c"collection"),
            "components: native item {id} must not declare Sweet Home 3D collection"
        );
        let mesh = item.field(c"mesh");
        assert!(!mesh.has(c"stockOffset"), "components: stockOffset on {id}");
        let offset = mesh.num(c"offset");
        let count = mesh.num(c"count");
        let tris = mesh.num(c"triangles");
        let scale = mesh.num(c"scale");
        assert!(
            offset >= 0.0
                && offset.fract() == 0.0
                && (offset as usize) % 2 == 0
                && (3.0..=65535.0).contains(&count)
                && tris >= 1.0
                && scale.is_finite()
                && scale > 0.0,
            "components: invalid mesh descriptor on {id}"
        );
        assert!(
            item.field(c"symbol").count() >= 1,
            "components: empty symbol on {id}"
        );
        let slots = item.field(c"slots");
        assert!(slots.count() >= 1, "components: no slots on {id}");
        for slot in slots.children() {
            let mat = slot.as_text();
            assert!(
                !materials.field(mat).is_null(),
                "components: invalid material {mat:?} on {id}"
            );
        }
    }
}

fn round3(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

// ============================================================================
// 3D Geometry Engine (models.bin quantized i16 layout, outward CCW winding)
// ============================================================================

struct BuiltMesh {
    offset: usize,
    vert_count: usize,
    tri_count: usize,
    scale: f64,
    slots: Vec<String>,
    byte_len: usize,
}

struct MeshBuilder {
    verts: Vec<[f64; 3]>,
    tris: Vec<[u32; 4]>,
    slots: Vec<String>,
}

impl MeshBuilder {
    fn new() -> Self {
        Self {
            verts: Vec::new(),
            tris: Vec::new(),
            slots: Vec::new(),
        }
    }

    fn slot(&mut self, name: &str) -> u32 {
        if let Some(idx) = self.slots.iter().position(|s| s == name) {
            return idx as u32;
        }
        let idx = self.slots.len() as u32;
        self.slots.push(name.to_owned());
        idx
    }

    fn push_v(&mut self, x: f64, y: f64, z: f64) -> u32 {
        let idx = self.verts.len() as u32;
        self.verts.push([x, y, z]);
        idx
    }

    fn tri(&mut self, a: u32, b: u32, c: u32, s: u32) {
        if a != b && b != c && c != a {
            self.tris.push([a, b, c, s]);
        }
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32, s: u32) {
        self.tri(a, b, c, s);
        self.tri(a, c, d, s);
    }

    /// Axis-aligned box with outward normals matching shape-box convention.
    fn box_part(&mut self, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64, slot: &str) {
        let (x0, x1) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
        let (y0, y1) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
        let (z0, z1) = if z0 <= z1 { (z0, z1) } else { (z1, z0) };
        if (x1 - x0) < 1e-5 || (y1 - y0) < 1e-5 || (z1 - z0) < 1e-5 {
            return;
        }
        let s = self.slot(slot);
        let v0 = self.push_v(x1, y1, z1);
        let v1 = self.push_v(x1, y0, z1);
        let v2 = self.push_v(x1, y1, z0);
        let v3 = self.push_v(x1, y0, z0);
        let v4 = self.push_v(x0, y1, z0);
        let v5 = self.push_v(x0, y0, z0);
        let v6 = self.push_v(x0, y1, z1);
        let v7 = self.push_v(x0, y0, z1);
        // +X
        self.quad(v0, v1, v3, v2, s);
        // -X
        self.quad(v4, v5, v7, v6, s);
        // +Y
        self.quad(v4, v6, v0, v2, s);
        // -Y
        self.quad(v7, v5, v3, v1, s);
        // +Z
        self.quad(v6, v7, v1, v0, s);
        // -Z
        self.quad(v2, v3, v5, v4, s);
    }

    /// Tapered vertical rectangular frustum (great for tapered Craftsman shafts, hoods, caps).
    #[allow(clippy::too_many_arguments)]
    fn rect_frustum(
        &mut self,
        cx: f64,
        cz: f64,
        y0: f64,
        y1: f64,
        w0: f64,
        d0: f64,
        w1: f64,
        d1: f64,
        slot: &str,
    ) {
        let s = self.slot(slot);
        let (hx0, hz0) = (w0 * 0.5, d0 * 0.5);
        let (hx1, hz1) = (w1 * 0.5, d1 * 0.5);
        let b0 = self.push_v(cx - hx0, y0, cz - hz0);
        let b1 = self.push_v(cx + hx0, y0, cz - hz0);
        let b2 = self.push_v(cx + hx0, y0, cz + hz0);
        let b3 = self.push_v(cx - hx0, y0, cz + hz0);
        let t0 = self.push_v(cx - hx1, y1, cz - hz1);
        let t1 = self.push_v(cx + hx1, y1, cz - hz1);
        let t2 = self.push_v(cx + hx1, y1, cz + hz1);
        let t3 = self.push_v(cx - hx1, y1, cz + hz1);
        // Top (+Y) & bottom (-Y)
        self.quad(t0, t3, t2, t1, s);
        self.quad(b0, b1, b2, b3, s);
        // Four sloped sides: -Z, +X, +Z, -X
        self.quad(b1, b0, t0, t1, s);
        self.quad(b2, b1, t1, t2, s);
        self.quad(b3, b2, t2, t3, s);
        self.quad(b0, b3, t3, t0, s);
    }

    /// Vertical cylinder, cone, or elliptical frustum with outward normals.
    #[allow(clippy::too_many_arguments)]
    fn frustum(
        &mut self,
        cx: f64,
        cz: f64,
        y0: f64,
        y1: f64,
        rx0: f64,
        rz0: f64,
        rx1: f64,
        rz1: f64,
        sides: usize,
        phase: f64,
        cap_bot: bool,
        cap_top: bool,
        slot: &str,
    ) {
        let sides = sides.max(3);
        let s = self.slot(slot);
        let mut bot = Vec::with_capacity(sides);
        let mut top = Vec::with_capacity(sides);
        for i in 0..sides {
            let a = phase + TAU * (i as f64) / (sides as f64);
            let (ca, sa) = (a.cos(), a.sin());
            bot.push(self.push_v(cx + rx0 * ca, y0, cz + rz0 * sa));
            top.push(self.push_v(cx + rx1 * ca, y1, cz + rz1 * sa));
        }
        // Outward side winding: as angle increases from +X toward +Z,
        // (p[i+1] - p[i]) x (top[i] - p[i]) points outward!
        for i in 0..sides {
            let j = (i + 1) % sides;
            self.quad(bot[i], top[i], top[j], bot[j], s);
        }
        if cap_bot && rx0 > 1e-5 && rz0 > 1e-5 {
            let c = self.push_v(cx, y0, cz);
            for i in 0..sides {
                let j = (i + 1) % sides;
                self.tri(c, bot[i], bot[j], s);
            }
        }
        if cap_top && rx1 > 1e-5 && rz1 > 1e-5 {
            let c = self.push_v(cx, y1, cz);
            for i in 0..sides {
                let j = (i + 1) % sides;
                self.tri(c, top[j], top[i], s);
            }
        }
    }

    /// Classical fluted column or baluster shaft.
    #[allow(clippy::too_many_arguments)]
    fn fluted_shaft(
        &mut self,
        cx: f64,
        cz: f64,
        y0: f64,
        y1: f64,
        r0: f64,
        r1: f64,
        flutes: usize,
        depth: f64,
        slot: &str,
    ) {
        let flutes = flutes.max(6);
        let segs = flutes * 2;
        let s = self.slot(slot);
        let mut bot = Vec::with_capacity(segs);
        let mut top = Vec::with_capacity(segs);
        for i in 0..segs {
            let a = TAU * (i as f64) / (segs as f64);
            let d = if i % 2 == 1 { depth } else { 0.0 };
            let (ca, sa) = (a.cos(), a.sin());
            bot.push(self.push_v(cx + (r0 - d) * ca, y0, cz + (r0 - d) * sa));
            top.push(self.push_v(cx + (r1 - d * (r1 / r0.max(0.01))) * ca, y1, cz + (r1 - d * (r1 / r0.max(0.01))) * sa));
        }
        for i in 0..segs {
            let j = (i + 1) % segs;
            self.quad(bot[i], top[i], top[j], bot[j], s);
        }
        let cb = self.push_v(cx, y0, cz);
        let ct = self.push_v(cx, y1, cz);
        for i in 0..segs {
            let j = (i + 1) % segs;
            self.tri(cb, bot[i], bot[j], s);
            self.tri(ct, top[j], top[i], s);
        }
    }

    /// Surface of revolution around vertical axis (cx, cz).
    /// `profile` is ordered bottom-to-top as `(radius, y)` pairs.
    fn lathe(&mut self, cx: f64, cz: f64, profile: &[(f64, f64)], sides: usize, slot: &str) {
        if profile.len() < 2 {
            return;
        }
        let sides = sides.max(6);
        let s = self.slot(slot);
        let mut rings: Vec<Vec<u32>> = Vec::with_capacity(profile.len());
        for &(r, y) in profile {
            if r <= 1e-5 {
                let p = self.push_v(cx, y, cz);
                rings.push(vec![p]);
            } else {
                let mut ring = Vec::with_capacity(sides);
                for i in 0..sides {
                    let a = TAU * (i as f64) / (sides as f64);
                    ring.push(self.push_v(cx + r * a.cos(), y, cz + r * a.sin()));
                }
                rings.push(ring);
            }
        }
        // Bottom cap if first ring has radius > 0
        if rings[0].len() > 1 {
            let c = self.push_v(cx, profile[0].1, cz);
            for i in 0..sides {
                let j = (i + 1) % sides;
                self.tri(c, rings[0][i], rings[0][j], s);
            }
        }
        // Connect adjacent rings
        for k in 0..rings.len() - 1 {
            let lo = &rings[k];
            let hi = &rings[k + 1];
            match (lo.len(), hi.len()) {
                (1, 1) => {}
                (1, _) => {
                    for i in 0..sides {
                        let j = (i + 1) % sides;
                        self.tri(lo[0], hi[i], hi[j], s);
                    }
                }
                (_, 1) => {
                    for i in 0..sides {
                        let j = (i + 1) % sides;
                        self.tri(lo[i], hi[0], lo[j], s);
                    }
                }
                _ => {
                    for i in 0..sides {
                        let j = (i + 1) % sides;
                        self.quad(lo[i], hi[i], hi[j], lo[j], s);
                    }
                }
            }
        }
        // Top cap if last ring has radius > 0
        let last = rings.len() - 1;
        if rings[last].len() > 1 {
            let c = self.push_v(cx, profile[last].1, cz);
            for i in 0..sides {
                let j = (i + 1) % sides;
                self.tri(c, rings[last][j], rings[last][i], s);
            }
        }
    }

    /// Arbitrary 3D oriented cylinder or tapered tube from `a` to `b`.
    #[allow(clippy::too_many_arguments)]
    fn cyl_seg(
        &mut self,
        a: [f64; 3],
        b: [f64; 3],
        r0: f64,
        r1: f64,
        sides: usize,
        cap0: bool,
        cap1: bool,
        slot: &str,
    ) {
        let dir = sub3(b, a);
        let len = len3(dir);
        if len < 1e-5 {
            return;
        }
        let axis = scale3(dir, 1.0 / len);
        let (u, v) = ortho_basis(axis);
        let sides = sides.max(4);
        let s = self.slot(slot);
        let mut ring0 = Vec::with_capacity(sides);
        let mut ring1 = Vec::with_capacity(sides);
        for i in 0..sides {
            let ang = TAU * (i as f64) / (sides as f64);
            let radial = add3(scale3(u, ang.cos()), scale3(v, ang.sin()));
            let p0 = add3(a, scale3(radial, r0));
            let p1 = add3(b, scale3(radial, r1));
            ring0.push(self.push_v(p0[0], p0[1], p0[2]));
            ring1.push(self.push_v(p1[0], p1[1], p1[2]));
        }
        // Basis satisfies u x v = axis, so (ring0[j]-ring0[i]) x (ring1[i]-ring0[i]) points outward.
        for i in 0..sides {
            let j = (i + 1) % sides;
            self.quad(ring0[i], ring0[j], ring1[j], ring1[i], s);
        }
        if cap0 && r0 > 1e-5 {
            let c = self.push_v(a[0], a[1], a[2]);
            for i in 0..sides {
                let j = (i + 1) % sides;
                self.tri(c, ring0[j], ring0[i], s);
            }
        }
        if cap1 && r1 > 1e-5 {
            let c = self.push_v(b[0], b[1], b[2]);
            for i in 0..sides {
                let j = (i + 1) % sides;
                self.tri(c, ring1[i], ring1[j], s);
            }
        }
    }

    /// Sweep a circular tube along a 3D polyline using parallel-transport frames.
    fn sweep_tube(
        &mut self,
        pts: &[[f64; 3]],
        radius: f64,
        sides: usize,
        cap_start: bool,
        cap_end: bool,
        slot: &str,
    ) {
        if pts.len() < 2 || radius <= 1e-5 {
            return;
        }
        let sides = sides.max(5);
        let s = self.slot(slot);
        let mut tangents: Vec<[f64; 3]> = Vec::with_capacity(pts.len());
        for i in 0..pts.len() {
            let t = if i == 0 {
                sub3(pts[1], pts[0])
            } else if i + 1 == pts.len() {
                sub3(pts[i], pts[i - 1])
            } else {
                add3(norm3(sub3(pts[i], pts[i - 1])), norm3(sub3(pts[i + 1], pts[i])))
            };
            let n = norm3(t);
            tangents.push(if len3(n) < 1e-6 { [0.0, 1.0, 0.0] } else { n });
        }

        let (mut u, mut v) = ortho_basis(tangents[0]);
        let mut rings: Vec<Vec<u32>> = Vec::with_capacity(pts.len());
        for i in 0..pts.len() {
            if i > 0 {
                let t = tangents[i];
                let proj = sub3(u, scale3(t, dot3(u, t)));
                if len3(proj) > 1e-5 {
                    u = norm3(proj);
                    v = cross3(t, u);
                } else {
                    let (nu, nv) = ortho_basis(t);
                    u = nu;
                    v = nv;
                }
            }
            let mut ring = Vec::with_capacity(sides);
            for k in 0..sides {
                let ang = TAU * (k as f64) / (sides as f64);
                let radial = add3(scale3(u, ang.cos()), scale3(v, ang.sin()));
                let p = add3(pts[i], scale3(radial, radius));
                ring.push(self.push_v(p[0], p[1], p[2]));
            }
            rings.push(ring);
        }

        for r in 0..rings.len() - 1 {
            for i in 0..sides {
                let j = (i + 1) % sides;
                self.quad(rings[r][i], rings[r][j], rings[r + 1][j], rings[r + 1][i], s);
            }
        }
        if cap_start {
            let c = self.push_v(pts[0][0], pts[0][1], pts[0][2]);
            for i in 0..sides {
                let j = (i + 1) % sides;
                self.tri(c, rings[0][j], rings[0][i], s);
            }
        }
        if cap_end {
            let last = pts.len() - 1;
            let c = self.push_v(pts[last][0], pts[last][1], pts[last][2]);
            for i in 0..sides {
                let j = (i + 1) % sides;
                self.tri(c, rings[last][i], rings[last][j], s);
            }
        }
    }

    /// Extrude a simple 2D (x, y) polygon along Z from z0 to z1.
    fn extrude_xy(&mut self, poly: &[(f64, f64)], z0: f64, z1: f64, slot: &str) {
        let (z0, z1) = if z0 <= z1 { (z0, z1) } else { (z1, z0) };
        if poly.len() < 3 || (z1 - z0) < 1e-5 {
            return;
        }
        let pts = ensure_ccw(poly);
        let tris = ear_clip(&pts);
        if tris.is_empty() {
            return;
        }
        let s = self.slot(slot);
        let n = pts.len();
        let back: Vec<u32> = pts.iter().map(|&(x, y)| self.push_v(x, y, z0)).collect();
        let front: Vec<u32> = pts.iter().map(|&(x, y)| self.push_v(x, y, z1)).collect();
        // Front (+Z): CCW in XY gives +Z normal. Back (-Z): reverse winding.
        for &[a, b, c] in &tris {
            self.tri(front[a], front[b], front[c], s);
            self.tri(back[a], back[c], back[b], s);
        }
        // Sides: for CCW edge i -> j, outward normal is (dy, -dx, 0),
        // matched by quad(back[i], back[j], front[j], front[i]).
        for i in 0..n {
            let j = (i + 1) % n;
            self.quad(back[i], back[j], front[j], front[i], s);
        }
    }

    /// Extrude a simple 2D (x, z) polygon vertically along Y from y0 to y1.
    fn extrude_xz(&mut self, poly: &[(f64, f64)], y0: f64, y1: f64, slot: &str) {
        let (y0, y1) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
        if poly.len() < 3 || (y1 - y0) < 1e-5 {
            return;
        }
        let pts = ensure_ccw(poly);
        let tris = ear_clip(&pts);
        if tris.is_empty() {
            return;
        }
        let s = self.slot(slot);
        let n = pts.len();
        let bot: Vec<u32> = pts.iter().map(|&(x, z)| self.push_v(x, y0, z)).collect();
        let top: Vec<u32> = pts.iter().map(|&(x, z)| self.push_v(x, y1, z)).collect();
        // Note: in (x, y, z), (dx, 0, dz) x (dx2, 0, dz2) has Y = -(dx*dz2 - dz*dx2),
        // so CCW in (x, z) points -Y (bottom). Reverse for top (+Y).
        for &[a, b, c] in &tris {
            self.tri(bot[a], bot[b], bot[c], s);
            self.tri(top[a], top[c], top[b], s);
        }
        for i in 0..n {
            let j = (i + 1) % n;
            self.quad(bot[i], top[i], top[j], bot[j], s);
        }
    }

    /// Extrude a simple 2D (y, z) profile along X from x0 to x1.
    fn extrude_yz(&mut self, poly: &[(f64, f64)], x0: f64, x1: f64, slot: &str) {
        let (x0, x1) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
        if poly.len() < 3 || (x1 - x0) < 1e-5 {
            return;
        }
        let pts = ensure_ccw(poly);
        let tris = ear_clip(&pts);
        if tris.is_empty() {
            return;
        }
        let s = self.slot(slot);
        let n = pts.len();
        let left: Vec<u32> = pts.iter().map(|&(y, z)| self.push_v(x0, y, z)).collect();
        let right: Vec<u32> = pts.iter().map(|&(y, z)| self.push_v(x1, y, z)).collect();
        // In (x, y, z), CCW in (y, z) has +X cross product!
        for &[a, b, c] in &tris {
            self.tri(right[a], right[b], right[c], s);
            self.tri(left[a], left[c], left[b], s);
        }
        for i in 0..n {
            let j = (i + 1) % n;
            self.quad(left[i], left[j], right[j], right[i], s);
        }
    }

    /// Curved elliptical arch strip in XY extruded along Z.
    #[allow(clippy::too_many_arguments)]
    fn arch_ring(
        &mut self,
        cx: f64,
        cy: f64,
        rx_in: f64,
        ry_in: f64,
        rx_out: f64,
        ry_out: f64,
        a0: f64,
        a1: f64,
        segs: usize,
        z0: f64,
        z1: f64,
        slot: &str,
    ) {
        let segs = segs.max(4);
        let (z0, z1) = if z0 <= z1 { (z0, z1) } else { (z1, z0) };
        let s = self.slot(slot);
        let mut inner_b = Vec::with_capacity(segs + 1);
        let mut inner_f = Vec::with_capacity(segs + 1);
        let mut outer_b = Vec::with_capacity(segs + 1);
        let mut outer_f = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let a = a0 + (a1 - a0) * (i as f64) / (segs as f64);
            let (ca, sa) = (a.cos(), a.sin());
            inner_b.push(self.push_v(cx + rx_in * ca, cy + ry_in * sa, z0));
            inner_f.push(self.push_v(cx + rx_in * ca, cy + ry_in * sa, z1));
            outer_b.push(self.push_v(cx + rx_out * ca, cy + ry_out * sa, z0));
            outer_f.push(self.push_v(cx + rx_out * ca, cy + ry_out * sa, z1));
        }
        let ccw = a1 >= a0;
        for i in 0..segs {
            let (i0, i1) = if ccw { (i, i + 1) } else { (i + 1, i) };
            // Front (+Z)
            self.quad(inner_f[i0], outer_f[i0], outer_f[i1], inner_f[i1], s);
            // Back (-Z)
            self.quad(inner_b[i0], inner_b[i1], outer_b[i1], outer_b[i0], s);
            // Outer curve
            self.quad(outer_b[i0], outer_b[i1], outer_f[i1], outer_f[i0], s);
            // Inner curve
            self.quad(inner_b[i1], inner_b[i0], inner_f[i0], inner_f[i1], s);
        }
        // End caps when not a full closed loop
        if (a1 - a0).abs() < TAU - 1e-4 {
            let (start, end) = if ccw { (0, segs) } else { (segs, 0) };
            self.quad(inner_b[start], outer_b[start], outer_f[start], inner_f[start], s);
            self.quad(outer_b[end], inner_b[end], inner_f[end], outer_f[end], s);
        }
    }

    /// Horizontal tilted louver blades spanning x0..x1 and y0..y1 around z_mid.
    #[allow(clippy::too_many_arguments)]
    fn louver_slats(
        &mut self,
        x0: f64,
        x1: f64,
        y0: f64,
        y1: f64,
        z_mid: f64,
        slat_depth: f64,
        slat_thick: f64,
        count: usize,
        tilt_deg: f64,
        slot: &str,
    ) {
        let count = count.max(2);
        let step = (y1 - y0) / (count as f64);
        let rad = tilt_deg.to_radians();
        let (c, s) = (rad.cos(), rad.sin());
        let hd = slat_depth * 0.5;
        let ht = slat_thick * 0.5;
        for i in 0..count {
            let yc = y0 + step * (i as f64 + 0.5);
            // Slanted rectangle in (y, z) extruded along X.
            let corners = [(-hd, -ht), (hd, -ht), (hd, ht), (-hd, ht)];
            let poly: Vec<(f64, f64)> = corners
                .iter()
                .map(|&(dz, dy)| (yc + dy * c - dz * s, z_mid + dz * c + dy * s))
                .collect();
            self.extrude_yz(&poly, x0, x1, slot);
        }
    }

    /// Frame-and-panel front-facing assembly (doors, shutters, wainscot, boxes).
    #[allow(clippy::too_many_arguments)]
    fn frame_panel(
        &mut self,
        x0: f64,
        x1: f64,
        y0: f64,
        y1: f64,
        z0: f64,
        z1: f64,
        stile: f64,
        rail: f64,
        recess: f64,
        raised: bool,
        frame_slot: &str,
        panel_slot: &str,
    ) {
        // Outer stiles and rails
        self.box_part(x0, x0 + stile, y0, y1, z0, z1, frame_slot);
        self.box_part(x1 - stile, x1, y0, y1, z0, z1, frame_slot);
        self.box_part(x0 + stile, x1 - stile, y0, y0 + rail, z0, z1, frame_slot);
        self.box_part(x0 + stile, x1 - stile, y1 - rail, y1, z0, z1, frame_slot);
        let ix0 = x0 + stile;
        let ix1 = x1 - stile;
        let iy0 = y0 + rail;
        let iy1 = y1 - rail;
        let pz1 = (z1 - recess).max(z0 + 0.12);
        self.box_part(ix0, ix1, iy0, iy1, z0, pz1, panel_slot);
        if raised && (ix1 - ix0) > 2.0 && (iy1 - iy0) > 2.0 {
            let bev = ((ix1 - ix0).min(iy1 - iy0) * 0.16).min(1.25);
            self.box_part(
                ix0 + bev,
                ix1 - bev,
                iy0 + bev,
                iy1 - bev,
                pz1,
                z1 - recess * 0.2,
                panel_slot,
            );
        }
    }

    /// Quantize, deduplicate, validate, and append to the shared mesh bank.
    fn finalize(&self, id: &str, w: f64, h: f64, d: f64) -> BuiltMesh {
        assert!(!self.verts.is_empty(), "components: empty mesh on {id}");
        assert!(!self.tris.is_empty(), "components: zero triangles on {id}");
        assert!(!self.slots.is_empty(), "components: no mesh slots on {id}");

        let mut max_abs = 0.01_f64;
        for &[x, y, z] in &self.verts {
            assert!(
                x.is_finite() && y.is_finite() && z.is_finite(),
                "components: non-finite vertex on {id}"
            );
            max_abs = max_abs.max(x.abs()).max(y.abs()).max(z.abs());
        }
        // Catch mismatch between declared catalog dimensions and mesh bounds.
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut min_z = f64::INFINITY;
        let mut max_z = f64::NEG_INFINITY;
        for &[x, y, z] in &self.verts {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            min_z = min_z.min(z);
            max_z = max_z.max(z);
        }
        let (bw, bh, bd) = (max_x - min_x, max_y - min_y, max_z - min_z);
        assert!(
            min_y >= -0.6
                && bw > 0.05
                && bh > 0.05
                && bd > 0.05
                && (bw - w).abs() <= w * 0.25 + 0.6
                && (bh - h).abs() <= h * 0.25 + 0.6
                && (bd - d).abs() <= d * 0.25 + 0.6,
            "components: mesh bbox ({bw:.2} x {bd:.2} x {bh:.2}, min_y={min_y:.2}) mismatches declared ({w:.2} x {d:.2} x {h:.2}) on {id}"
        );

        let scale = max_abs / 32767.0;
        let mut qverts: Vec<[i16; 3]> = Vec::new();
        let mut dedup: HashMap<[i16; 3], u16> = HashMap::new();
        let mut remap: Vec<u16> = Vec::with_capacity(self.verts.len());

        for &[x, y, z] in &self.verts {
            let q = [
                (x / scale).round().clamp(-32767.0, 32767.0) as i16,
                (y / scale).round().clamp(-32767.0, 32767.0) as i16,
                (z / scale).round().clamp(-32767.0, 32767.0) as i16,
            ];
            let idx = *dedup.entry(q).or_insert_with(|| {
                let next = u16::try_from(qverts.len())
                    .unwrap_or_else(|_| panic!("components: >65535 vertices on {id}"));
                qverts.push(q);
                next
            });
            remap.push(idx);
        }

        let mut qtris: Vec<[u16; 4]> = Vec::with_capacity(self.tris.len());
        let slot_limit = self.slots.len() as u32;
        for &[a, b, c, slot] in &self.tris {
            assert!(slot < slot_limit, "components: slot out of range on {id}");
            let qa = remap[a as usize];
            let qb = remap[b as usize];
            let qc = remap[c as usize];
            if qa == qb || qb == qc || qc == qa {
                continue;
            }
            // Drop zero-area degenerate triangles after quantization.
            let pa = qverts[qa as usize];
            let pb = qverts[qb as usize];
            let pc = qverts[qc as usize];
            let ux = i64::from(pb[0]) - i64::from(pa[0]);
            let uy = i64::from(pb[1]) - i64::from(pa[1]);
            let uz = i64::from(pb[2]) - i64::from(pa[2]);
            let vx = i64::from(pc[0]) - i64::from(pa[0]);
            let vy = i64::from(pc[1]) - i64::from(pa[1]);
            let vz = i64::from(pc[2]) - i64::from(pa[2]);
            let cx = uy * vz - uz * vy;
            let cy = uz * vx - ux * vz;
            let cz = ux * vy - uy * vx;
            if cx == 0 && cy == 0 && cz == 0 {
                continue;
            }
            qtris.push([qa, qb, qc, slot as u16]);
        }

        assert!(
            (3..=65535).contains(&qverts.len()),
            "components: invalid quantized vertex count {} on {id}",
            qverts.len()
        );
        assert!(
            !qtris.is_empty(),
            "components: all triangles degenerated on {id}"
        );

        let byte_len = qverts.len() * 6 + qtris.len() * 8;
        let mut bytes = Vec::with_capacity(byte_len);
        for &[x, y, z] in &qverts {
            bytes.extend_from_slice(&x.to_le_bytes());
            bytes.extend_from_slice(&y.to_le_bytes());
            bytes.extend_from_slice(&z.to_le_bytes());
        }
        for &[a, b, c, s] in &qtris {
            bytes.extend_from_slice(&a.to_le_bytes());
            bytes.extend_from_slice(&b.to_le_bytes());
            bytes.extend_from_slice(&c.to_le_bytes());
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        assert_eq!(bytes.len(), byte_len);

        let offset = super::append_mesh(&bytes);
        assert_eq!(
            offset % 2,
            0,
            "components: unaligned mesh offset {offset} on {id}"
        );

        BuiltMesh {
            offset,
            vert_count: qverts.len(),
            tri_count: qtris.len(),
            scale,
            slots: self.slots.clone(),
            byte_len,
        }
    }
}

// --- 3D vector & 2D polygon ear-clipping helpers ---

fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale3(a: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn len3(a: [f64; 3]) -> f64 {
    dot3(a, a).sqrt()
}

fn norm3(a: [f64; 3]) -> [f64; 3] {
    let l = len3(a);
    if l < 1e-12 {
        [0.0, 0.0, 0.0]
    } else {
        scale3(a, 1.0 / l)
    }
}

/// Returns `(u, v)` orthonormal basis with `cross(u, v) == axis`.
fn ortho_basis(axis: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let helper = if axis[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let u = norm3(cross3(helper, axis));
    let v = cross3(axis, u);
    (u, v)
}

fn poly_area_2d(pts: &[(f64, f64)]) -> f64 {
    let mut sum = 0.0;
    for i in 0..pts.len() {
        let j = (i + 1) % pts.len();
        sum += pts[i].0 * pts[j].1 - pts[j].0 * pts[i].1;
    }
    sum * 0.5
}

fn ensure_ccw(poly: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut pts: Vec<(f64, f64)> = Vec::with_capacity(poly.len());
    for &p in poly {
        if pts
            .last()
            .is_none_or(|&q| (p.0 - q.0).abs() + (p.1 - q.1).abs() > 1e-6)
        {
            pts.push(p);
        }
    }
    if pts.len() > 2 {
        let first = pts[0];
        if let Some(&last) = pts.last() {
            if (first.0 - last.0).abs() + (first.1 - last.1).abs() <= 1e-6 {
                pts.pop();
            }
        }
    }
    if poly_area_2d(&pts) < 0.0 {
        pts.reverse();
    }
    pts
}

fn cross2(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

fn point_in_tri(p: (f64, f64), a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> bool {
    let c1 = cross2(a, b, p);
    let c2 = cross2(b, c, p);
    let c3 = cross2(c, a, p);
    c1 >= -1e-9 && c2 >= -1e-9 && c3 >= -1e-9
}

fn ear_clip(pts: &[(f64, f64)]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    let mut rem: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n - 2);
    let mut guard = n * n + 16;
    while rem.len() > 3 && guard > 0 {
        guard -= 1;
        let m = rem.len();
        let mut clipped = false;
        for i in 0..m {
            let prev = rem[(i + m - 1) % m];
            let curr = rem[i];
            let next = rem[(i + 1) % m];
            let (a, b, c) = (pts[prev], pts[curr], pts[next]);
            if cross2(a, b, c) <= 1e-9 {
                continue;
            }
            let mut inside = false;
            for &other in &rem {
                if other == prev || other == curr || other == next {
                    continue;
                }
                if point_in_tri(pts[other], a, b, c) {
                    inside = true;
                    break;
                }
            }
            if !inside {
                out.push([prev, curr, next]);
                rem.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            // Fallback fan for nearly collinear edges.
            for k in 1..rem.len() - 1 {
                out.push([rem[0], rem[k], rem[k + 1]]);
            }
            return out;
        }
    }
    if rem.len() == 3 {
        out.push([rem[0], rem[1], rem[2]]);
    }
    out
}

// ============================================================================
// Compact 2D Plan Symbol Engine (matching src/plan.rs catalog_symbol)
// ============================================================================

enum SymPrim {
    Poly {
        pts: Vec<(f64, f64)>,
        fill: Option<&'static str>,
        stroke: &'static str,
        width: f64,
        closed: bool,
    },
    Arc {
        cx: f64,
        cy: f64,
        r: f64,
        a0: f64,
        a1: f64,
        fill: Option<&'static str>,
        stroke: &'static str,
        width: f64,
        closed: bool,
    },
    Text {
        x: f64,
        y: f64,
        label: &'static str,
    },
}

struct SymBuilder {
    prims: Vec<SymPrim>,
}

const INK: &str = "#3d3a33";
const MID: &str = "#6f6a5f";
const LIGHT: &str = "#9a958a";
const WHITE: &str = "#ffffff";
const TINT_WARM: &str = "#f7f3eb";
const TINT_COOL: &str = "#eef4fa";
const TINT_GRAY: &str = "#f0efe9";
const BLUE_ACC: &str = "#2471a3";

impl SymBuilder {
    fn new() -> Self {
        Self { prims: Vec::new() }
    }

    fn rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, fill: Option<&'static str>, stroke: &'static str, width: f64) {
        self.prims.push(SymPrim::Poly {
            pts: vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)],
            fill,
            stroke,
            width,
            closed: true,
        });
    }

    fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, stroke: &'static str, width: f64) {
        self.prims.push(SymPrim::Poly {
            pts: vec![(x0, y0), (x1, y1)],
            fill: None,
            stroke,
            width,
            closed: false,
        });
    }

    fn poly(&mut self, pts: &[(f64, f64)], fill: Option<&'static str>, stroke: &'static str, width: f64, closed: bool) {
        self.prims.push(SymPrim::Poly {
            pts: pts.to_vec(),
            fill,
            stroke,
            width,
            closed,
        });
    }

    fn circle(&mut self, cx: f64, cy: f64, r: f64, fill: Option<&'static str>, stroke: &'static str, width: f64) {
        self.prims.push(SymPrim::Arc {
            cx,
            cy,
            r,
            a0: 0.0,
            a1: TAU,
            fill,
            stroke,
            width,
            closed: true,
        });
    }

    fn arc(&mut self, cx: f64, cy: f64, r: f64, a0: f64, a1: f64, fill: Option<&'static str>, stroke: &'static str, width: f64, closed: bool) {
        self.prims.push(SymPrim::Arc {
            cx,
            cy,
            r,
            a0,
            a1,
            fill,
            stroke,
            width,
            closed,
        });
    }

    fn text(&mut self, x: f64, y: f64, label: &'static str) {
        self.prims.push(SymPrim::Text { x, y, label });
    }

    // --- Architectural CAD symbol presets ---

    fn sym_square_post(&mut self, w: f64, d: f64) {
        let (hw, hd) = (w * 0.5, d * 0.5);
        self.rect(-hw, -hd, hw, hd, Some(WHITE), INK, 1.3);
        self.line(-hw, -hd, hw, hd, MID, 0.7);
        self.line(hw, -hd, -hw, hd, MID, 0.7);
    }

    fn sym_round_col(&mut self, w: f64, d: f64, plinth: bool) {
        let r = w.min(d) * 0.5;
        if plinth {
            self.rect(-w * 0.5, -d * 0.5, w * 0.5, d * 0.5, Some(WHITE), MID, 0.9);
            self.circle(0.0, 0.0, r * 0.78, Some(WHITE), INK, 1.3);
        } else {
            self.circle(0.0, 0.0, r, Some(WHITE), INK, 1.3);
            self.circle(0.0, 0.0, r * 0.72, None, LIGHT, 0.6);
        }
        self.line(-r * 0.45, 0.0, r * 0.45, 0.0, LIGHT, 0.6);
        self.line(0.0, -r * 0.45, 0.0, r * 0.45, LIGHT, 0.6);
    }

    fn sym_box_detail(&mut self, w: f64, d: f64, fill: &'static str) {
        let (hw, hd) = (w * 0.5, d * 0.5);
        self.rect(-hw, -hd, hw, hd, Some(fill), INK, 1.2);
        let inset = hw.min(hd) * 0.18;
        if inset > 0.25 {
            self.rect(-hw + inset, -hd + inset, hw - inset, hd - inset, None, LIGHT, 0.7);
        }
    }

    fn sym_slatted(&mut self, w: f64, d: f64, slats: usize, fill: &'static str) {
        let (hw, hd) = (w * 0.5, d * 0.5);
        self.rect(-hw, -hd, hw, hd, Some(fill), INK, 1.1);
        let n = slats.clamp(2, 6);
        for i in 1..n {
            let x = -hw + w * (i as f64) / (n as f64);
            self.line(x, -hd + 0.3, x, hd - 0.3, MID, 0.65);
        }
    }

    fn sym_wall_fixture(&mut self, w: f64, d: f64, fill: &'static str) {
        let (hw, hd) = (w * 0.5, d * 0.5);
        self.rect(-hw, -hd, hw, hd, Some(fill), INK, 1.2);
        self.line(-hw, -hd, hw, -hd, INK, 1.8);
    }

    fn sym_labeled_box(&mut self, w: f64, d: f64, fill: &'static str, label: &'static str) {
        let (hw, hd) = (w * 0.5, d * 0.5);
        self.rect(-hw, -hd, hw, hd, Some(fill), INK, 1.2);
        self.text(0.0, 0.0, label);
    }

    fn sym_labeled_circle(&mut self, r: f64, fill: &'static str, label: &'static str) {
        self.circle(0.0, 0.0, r, Some(fill), INK, 1.2);
        self.text(0.0, 0.0, label);
    }

    fn sym_rail_run(&mut self, w: f64, d: f64, posts: usize) {
        let (hw, hd) = (w * 0.5, d * 0.5);
        self.rect(-hw, -hd * 0.55, hw, hd * 0.55, Some(TINT_WARM), INK, 1.1);
        let n = posts.max(2);
        let ps = (d * 0.55).clamp(0.75, 2.5);
        for i in 0..n {
            let x = -hw + ps + (w - 2.0 * ps) * (i as f64) / ((n - 1) as f64);
            self.rect(x - ps, -ps, x + ps, ps, Some(WHITE), INK, 1.1);
        }
    }

    fn validate(&self, id: &str) {
        assert!(
            (1..=16).contains(&self.prims.len()),
            "components: symbol primitive count {} out of range [1,16] on {id}",
            self.prims.len()
        );
        for p in &self.prims {
            match p {
                SymPrim::Poly {
                    pts,
                    fill,
                    stroke,
                    width,
                    ..
                } => {
                    assert!(pts.len() >= 2 && pts.len() <= 24, "components: poly pts len on {id}");
                    assert!(width.is_finite() && *width > 0.0, "components: stroke width on {id}");
                    assert!(valid_hex_color(stroke), "components: invalid stroke {stroke} on {id}");
                    if let Some(f) = fill {
                        assert!(valid_hex_color(f), "components: invalid fill {f} on {id}");
                    }
                    for &(x, y) in pts {
                        assert!(x.is_finite() && y.is_finite(), "components: non-finite sym pt on {id}");
                    }
                }
                SymPrim::Arc {
                    cx,
                    cy,
                    r,
                    a0,
                    a1,
                    fill,
                    stroke,
                    width,
                    ..
                } => {
                    assert!(
                        cx.is_finite()
                            && cy.is_finite()
                            && r.is_finite()
                            && *r > 0.0
                            && a0.is_finite()
                            && a1.is_finite()
                            && width.is_finite()
                            && *width > 0.0,
                        "components: invalid arc on {id}"
                    );
                    assert!(valid_hex_color(stroke), "components: invalid stroke {stroke} on {id}");
                    if let Some(f) = fill {
                        assert!(valid_hex_color(f), "components: invalid fill {f} on {id}");
                    }
                }
                SymPrim::Text { x, y, label } => {
                    assert!(
                        x.is_finite() && y.is_finite() && !label.is_empty() && !label.contains('\u{2014}'),
                        "components: invalid sym text on {id}"
                    );
                }
            }
        }
    }

    fn write_into(&self, mut arr: PlanEdit<'_>) {
        for p in &self.prims {
            let mut o = arr.append_object();
            match p {
                SymPrim::Poly {
                    pts,
                    fill,
                    stroke,
                    width,
                    closed,
                } => {
                    o.set_text(c"k", c"poly");
                    {
                        let mut pa = o.ensure_array(c"pts");
                        for &(x, y) in pts {
                            let mut pt = pa.append_object();
                            pt.set_number(c"x", round3(x));
                            pt.set_number(c"y", round3(y));
                        }
                    }
                    if let Some(f) = fill {
                        let fc = cstr(f);
                        o.set_text(c"fill", &fc);
                    }
                    {
                        let mut st = o.ensure_object(c"stroke");
                        let sc = cstr(stroke);
                        st.set_text(c"color", &sc);
                        st.set_number(c"width", *width);
                    }
                    if *closed {
                        o.set_flag(c"closed", true);
                    }
                }
                SymPrim::Arc {
                    cx,
                    cy,
                    r,
                    a0,
                    a1,
                    fill,
                    stroke,
                    width,
                    closed,
                } => {
                    o.set_text(c"k", c"arc");
                    {
                        let mut c = o.ensure_object(c"c");
                        c.set_number(c"x", round3(*cx));
                        c.set_number(c"y", round3(*cy));
                    }
                    o.set_number(c"r", round3(*r));
                    o.set_number(c"a0", round3(*a0));
                    o.set_number(c"a1", round3(*a1));
                    if let Some(f) = fill {
                        let fc = cstr(f);
                        o.set_text(c"fill", &fc);
                    }
                    {
                        let mut st = o.ensure_object(c"stroke");
                        let sc = cstr(stroke);
                        st.set_text(c"color", &sc);
                        st.set_number(c"width", *width);
                    }
                    if *closed {
                        o.set_flag(c"closed", true);
                    }
                }
                SymPrim::Text { x, y, label } => {
                    o.set_text(c"k", c"text");
                    {
                        let mut at = o.ensure_object(c"at");
                        at.set_number(c"x", round3(*x));
                        at.set_number(c"y", round3(*y));
                    }
                    let lc = cstr(label);
                    o.set_text(c"text", &lc);
                }
            }
        }
    }
}

// ============================================================================
// COLLECTION 1: Architectural Quick Components (96 models)
// ============================================================================

fn add_architectural_components(b: &mut CatalogBuilder<'_>) {
    add_arch_columns(b);
    add_arch_arches_beams(b);
    add_arch_brackets_corbels(b);
    add_arch_trim_millwork(b);
    add_arch_roof_chimney(b);
    add_arch_entry_porch(b);
}

fn add_arch_columns(b: &mut CatalogBuilder<'_>) {
    let cat = "Structure/Columns";

    // 1-2: Fluted Doric Columns (10" and 12")
    for &(id, name, dia, cost) in &[
        ("hc-part-col-doric-fluted-10", "Fluted Doric Column 10\"", 10.0, 420.0),
        ("hc-part-col-doric-fluted-12", "Fluted Doric Column 12\"", 12.0, 520.0),
    ] {
        let plinth = dia * 1.32;
        let mut s = ItemSpec::new(id, name, cat, plinth, 96.0, plinth, "beams", Mount::Floor)
            .slots(&[("shaft", "trim-white"), ("base", "trim-cream"), ("capital", "trim-cream")])
            .kw(&["column", "doric", "fluted", "classical", "porch", "pillar"])
            .price(cost, 240.0);
        let hp = plinth * 0.5;
        let r_bot = dia * 0.5;
        let r_top = dia * 0.43;
        s.mesh.box_part(-hp, hp, 0.0, 4.5, -hp, hp, "base");
        s.mesh.lathe(0.0, 0.0, &[
            (r_bot * 1.26, 4.5), (r_bot * 1.26, 6.0), (r_bot * 1.12, 7.2),
            (r_bot * 1.18, 8.2), (r_bot, 9.2),
        ], 18, "base");
        s.mesh.fluted_shaft(0.0, 0.0, 9.2, 86.5, r_bot, r_top, 16, dia * 0.032, "shaft");
        s.mesh.lathe(0.0, 0.0, &[
            (r_top, 86.5), (r_top * 1.12, 88.0), (r_top * 1.08, 89.2),
            (r_top * 1.32, 91.5), (r_top * 1.35, 92.8),
        ], 18, "capital");
        let hc = plinth * 0.48;
        s.mesh.box_part(-hc, hc, 92.8, 96.0, -hc, hc, "capital");
        s.sym.sym_round_col(plinth, plinth, true);
        b.add(s);
    }

    // 3: Ionic Scroll Column 10"
    {
        let mut s = ItemSpec::new("hc-part-col-ionic-10", "Ionic Scroll Column 10\"", cat, 14.0, 96.0, 14.0, "beams", Mount::Floor)
            .slots(&[("shaft", "trim-white"), ("base", "trim-cream"), ("capital", "trim-cream")])
            .kw(&["column", "ionic", "volute", "scroll", "fluted", "classical"])
            .price(540.0, 260.0);
        s.mesh.box_part(-6.8, 6.8, 0.0, 4.5, -6.8, 6.8, "base");
        s.mesh.lathe(0.0, 0.0, &[(6.3, 4.5), (6.5, 5.8), (5.5, 7.2), (6.0, 8.4), (5.0, 9.4)], 16, "base");
        s.mesh.fluted_shaft(0.0, 0.0, 9.4, 86.0, 5.0, 4.3, 16, 0.32, "shaft");
        s.mesh.lathe(0.0, 0.0, &[(4.3, 86.0), (5.2, 88.2), (5.4, 90.0)], 16, "capital");
        s.mesh.box_part(-6.2, 6.2, 90.0, 93.2, -5.2, 5.2, "capital");
        // Paired Ionic volute scroll drums along X ends
        for &sx in &[-5.8, 5.8] {
            s.mesh.cyl_seg([sx, 90.2, -5.0], [sx, 90.2, 5.0], 2.3, 2.3, 12, true, true, "capital");
            s.mesh.cyl_seg([sx, 90.2, -5.3], [sx, 90.2, 5.3], 1.1, 1.1, 10, true, true, "shaft");
        }
        s.mesh.box_part(-6.8, 6.8, 93.2, 96.0, -6.2, 6.2, "capital");
        s.sym.sym_round_col(14.0, 14.0, true);
        b.add(s);
    }

    // 4: Fluted Square Column 8"
    {
        let mut s = ItemSpec::new("hc-part-col-square-fluted-8", "Fluted Square Column 8\"", cat, 10.5, 96.0, 10.5, "beams", Mount::Floor)
            .slots(&[("shaft", "trim-white"), ("trim", "trim-cream")])
            .kw(&["column", "square", "fluted", "porch", "trim"])
            .price(310.0, 210.0);
        s.mesh.box_part(-5.25, 5.25, 0.0, 7.0, -5.25, 5.25, "trim");
        s.mesh.box_part(-4.7, 4.7, 7.0, 10.0, -4.7, 4.7, "trim");
        s.mesh.box_part(-4.0, 4.0, 10.0, 87.0, -4.0, 4.0, "shaft");
        // Raised ribs creating recessed vertical flutes on all 4 faces
        for &pos in &[-2.8, -0.95, 0.95, 2.8] {
            s.mesh.box_part(pos - 0.32, pos + 0.32, 13.0, 84.0, 4.0, 4.35, "trim");
            s.mesh.box_part(pos - 0.32, pos + 0.32, 13.0, 84.0, -4.35, -4.0, "trim");
            s.mesh.box_part(4.0, 4.35, 13.0, 84.0, pos - 0.32, pos + 0.32, "trim");
            s.mesh.box_part(-4.35, -4.0, 13.0, 84.0, pos - 0.32, pos + 0.32, "trim");
        }
        s.mesh.box_part(-4.7, 4.7, 87.0, 91.0, -4.7, 4.7, "trim");
        s.mesh.box_part(-5.25, 5.25, 91.0, 96.0, -5.25, 5.25, "trim");
        s.sym.sym_square_post(10.5, 10.5);
        b.add(s);
    }

    // 5: Recessed-Panel Box Column 10"
    {
        let mut s = ItemSpec::new("hc-part-col-square-paneled-10", "Recessed-Panel Box Column 10\"", cat, 12.0, 96.0, 12.0, "beams", Mount::Floor)
            .slots(&[("shaft", "trim-white"), ("panel", "paint-white"), ("trim", "trim-cream")])
            .kw(&["column", "box", "paneled", "shaker", "porch", "wrap"])
            .price(360.0, 220.0);
        s.mesh.box_part(-6.0, 6.0, 0.0, 9.0, -6.0, 6.0, "trim");
        s.mesh.box_part(-5.4, 5.4, 9.0, 11.5, -5.4, 5.4, "trim");
        s.mesh.box_part(-4.4, 4.4, 11.5, 86.0, -4.4, 4.4, "panel");
        // Corner stiles + top/bottom/mid rails framing recessed panels
        for &(sx, sz) in &[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            s.mesh.box_part(sx * 3.1, sx * 5.0, 11.5, 86.0, sz * 3.1, sz * 5.0, "shaft");
        }
        for &(y0, y1) in &[(11.5, 15.0), (46.0, 49.5), (82.5, 86.0)] {
            s.mesh.box_part(-5.0, 5.0, y0, y1, -5.0, 5.0, "shaft");
        }
        s.mesh.box_part(-5.4, 5.4, 86.0, 90.0, -5.4, 5.4, "trim");
        s.mesh.box_part(-6.0, 6.0, 90.0, 96.0, -6.0, 6.0, "trim");
        s.sym.sym_square_post(12.0, 12.0);
        b.add(s);
    }

    // 6: Octagonal Porch Column 8"
    {
        let mut s = ItemSpec::new("hc-part-col-octagonal-8", "Octagonal Porch Column 8\"", cat, 10.0, 96.0, 10.0, "beams", Mount::Floor)
            .slots(&[("shaft", "trim-white"), ("trim", "trim-cream")])
            .kw(&["column", "octagonal", "victorian", "porch", "post"])
            .price(290.0, 190.0);
        s.mesh.box_part(-5.0, 5.0, 0.0, 10.0, -5.0, 5.0, "trim");
        s.mesh.frustum(0.0, 0.0, 10.0, 14.0, 4.8, 4.8, 4.1, 4.1, 8, PI / 8.0, true, true, "trim");
        s.mesh.frustum(0.0, 0.0, 14.0, 84.0, 4.0, 4.0, 3.6, 3.6, 8, PI / 8.0, true, true, "shaft");
        s.mesh.frustum(0.0, 0.0, 84.0, 89.0, 3.7, 3.7, 4.7, 4.7, 8, PI / 8.0, true, true, "trim");
        s.mesh.box_part(-5.0, 5.0, 89.0, 96.0, -5.0, 5.0, "trim");
        s.sym.sym_round_col(10.0, 10.0, true);
        b.add(s);
    }

    // 7: Chamfered Timber Post 6x6
    {
        let mut s = ItemSpec::new("hc-part-col-chamfered-post-6", "Chamfered Timber Post 6x6", cat, 7.0, 96.0, 7.0, "beams", Mount::Floor)
            .slots(&[("post", "wood-cedar"), ("hardware", "metal-black")])
            .kw(&["post", "timber", "chamfered", "6x6", "cedar", "porch"])
            .price(220.0, 160.0);
        // Steel post base saddle + flange
        s.mesh.box_part(-3.5, 3.5, 0.0, 0.5, -3.5, 3.5, "hardware");
        s.mesh.box_part(-3.0, 3.0, 0.5, 4.5, -3.0, 3.0, "hardware");
        // Lower square block
        s.mesh.box_part(-2.75, 2.75, 1.0, 16.0, -2.75, 2.75, "post");
        // Chamfered middle shaft (8-sided octagon inscribed in 5.5" square)
        let c = 2.75;
        let k = 1.95;
        let oct = [(-k, -c), (k, -c), (c, -k), (c, k), (k, c), (-k, c), (-c, k), (-c, -k)];
        s.mesh.extrude_xz(&oct, 16.0, 80.0, "post");
        // Upper square block + top collar strap
        s.mesh.box_part(-2.75, 2.75, 80.0, 96.0, -2.75, 2.75, "post");
        s.mesh.box_part(-3.0, 3.0, 91.0, 94.5, -3.0, 3.0, "hardware");
        s.sym.sym_square_post(7.0, 7.0);
        b.add(s);
    }

    // 8: Craftsman Column on Brick Pier
    {
        let mut s = ItemSpec::new("hc-part-col-craftsman-brick-16", "Craftsman Column on Brick Pier", cat, 16.0, 96.0, 16.0, "beams", Mount::Floor)
            .slots(&[("pier", "brick-red"), ("cap", "stone-limestone"), ("shaft", "trim-white"), ("trim", "trim-cream")])
            .kw(&["craftsman", "brick", "pier", "tapered", "column", "bungalow"])
            .price(520.0, 310.0);
        s.mesh.box_part(-8.0, 8.0, 0.0, 32.0, -8.0, 8.0, "pier");
        s.mesh.box_part(-8.6, 8.6, 32.0, 35.5, -8.6, 8.6, "cap");
        s.mesh.box_part(-6.0, 6.0, 35.5, 38.5, -6.0, 6.0, "trim");
        s.mesh.rect_frustum(0.0, 0.0, 38.5, 89.0, 10.5, 10.5, 7.2, 7.2, "shaft");
        s.mesh.box_part(-4.8, 4.8, 89.0, 92.5, -4.8, 4.8, "trim");
        s.mesh.box_part(-5.5, 5.5, 92.5, 96.0, -5.5, 5.5, "trim");
        s.sym.sym_square_post(16.0, 16.0);
        s.sym.rect(-5.2, -5.2, 5.2, 5.2, Some(WHITE), INK, 1.1);
        b.add(s);
    }

    // 9: Paired Craftsman Columns on Stone Pier
    {
        let mut s = ItemSpec::new("hc-part-col-craftsman-dbl-20", "Paired Craftsman Columns on Stone Pier", cat, 22.0, 96.0, 16.0, "beams", Mount::Floor)
            .slots(&[("pier", "stone-fieldstone"), ("cap", "stone-limestone"), ("shaft", "trim-white"), ("trim", "trim-cream")])
            .kw(&["craftsman", "double", "paired", "stone", "pier", "column", "porch"])
            .price(680.0, 360.0);
        s.mesh.box_part(-11.0, 11.0, 0.0, 32.0, -8.0, 8.0, "pier");
        s.mesh.box_part(-11.6, 11.6, 32.0, 35.5, -8.6, 8.6, "cap");
        for &cx in &[-5.2, 5.2] {
            s.mesh.box_part(cx - 4.0, cx + 4.0, 35.5, 38.5, -4.0, 4.0, "trim");
            s.mesh.rect_frustum(cx, 0.0, 38.5, 90.0, 7.0, 7.0, 5.0, 5.0, "shaft");
            s.mesh.box_part(cx - 3.6, cx + 3.6, 90.0, 93.0, -3.6, 3.6, "trim");
        }
        s.mesh.box_part(-10.0, 10.0, 93.0, 96.0, -4.2, 4.2, "trim");
        s.sym.rect(-11.0, -8.0, 11.0, 8.0, Some(TINT_GRAY), INK, 1.1);
        s.sym.rect(-8.7, -3.5, -1.7, 3.5, Some(WHITE), INK, 1.2);
        s.sym.rect(1.7, -3.5, 8.7, 3.5, Some(WHITE), INK, 1.2);
        b.add(s);
    }

    // 10: Steel Lally Column 4"
    {
        let mut s = ItemSpec::new("hc-part-col-steel-lally-4", "Steel Lally Column 4\"", cat, 8.0, 96.0, 8.0, "beams", Mount::Floor)
            .slots(&[("post", "metal-black"), ("plate", "metal-gunmetal")])
            .kw(&["lally", "steel", "basement", "post", "column", "structural"])
            .price(145.0, 150.0);
        s.mesh.box_part(-4.0, 4.0, 0.0, 0.6, -4.0, 4.0, "plate");
        s.mesh.frustum(0.0, 0.0, 0.6, 95.4, 2.0, 2.0, 2.0, 2.0, 16, 0.0, true, true, "post");
        s.mesh.box_part(-4.0, 4.0, 95.4, 96.0, -4.0, 4.0, "plate");
        s.sym.sym_round_col(8.0, 8.0, true);
        b.add(s);
    }

    // 11: Exposed Structural Steel H-Column 6"
    {
        let mut s = ItemSpec::new("hc-part-col-steel-h-6", "Structural Steel H-Column 6\"", cat, 9.0, 96.0, 9.0, "beams", Mount::Floor)
            .slots(&[("steel", "metal-black"), ("bolts", "metal-galvanized")])
            .kw(&["steel", "h-column", "i-beam", "structural", "industrial", "column"])
            .price(390.0, 260.0);
        s.mesh.box_part(-4.5, 4.5, 0.0, 0.75, -4.5, 4.5, "steel");
        s.mesh.box_part(-4.5, 4.5, 95.25, 96.0, -4.5, 4.5, "steel");
        // H-section flanges and center web
        s.mesh.box_part(-3.0, 3.0, 0.75, 95.25, -3.0, -2.4, "steel");
        s.mesh.box_part(-3.0, 3.0, 0.75, 95.25, 2.4, 3.0, "steel");
        s.mesh.box_part(-0.35, 0.35, 0.75, 95.25, -2.4, 2.4, "steel");
        for &(bx, bz) in &[(-3.5, -3.5), (3.5, -3.5), (3.5, 3.5), (-3.5, 3.5)] {
            s.mesh.frustum(bx, bz, 0.75, 1.5, 0.35, 0.35, 0.35, 0.35, 6, 0.0, true, true, "bolts");
        }
        s.sym.rect(-4.5, -4.5, 4.5, 4.5, Some(WHITE), MID, 0.8);
        s.sym.rect(-3.0, -3.0, 3.0, -2.2, Some(INK), INK, 0.8);
        s.sym.rect(-3.0, 2.2, 3.0, 3.0, Some(INK), INK, 0.8);
        s.sym.rect(-0.4, -2.2, 0.4, 2.2, Some(INK), INK, 0.8);
        b.add(s);
    }

    // 12-13: Wall Pilasters (Fluted 8" and Paneled 10")
    for &(id, name, w, fluted, cost) in &[
        ("hc-part-col-pilaster-fluted-8", "Fluted Wall Pilaster 8\"", 9.0, true, 185.0),
        ("hc-part-col-pilaster-paneled-10", "Paneled Wall Pilaster 10\"", 11.0, false, 210.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 96.0, 4.0, "moldings", Mount::Wall)
            .slots(&[("shaft", "trim-white"), ("trim", "trim-cream")])
            .kw(&["pilaster", "wall", "trim", "fluted", "column", "casing"])
            .price(cost, 120.0);
        let hw = w * 0.5;
        s.mesh.box_part(-hw, hw, 0.0, 8.0, -2.0, 2.0, "trim");
        s.mesh.box_part(-hw + 0.4, hw - 0.4, 8.0, 10.5, -2.0, 1.6, "trim");
        s.mesh.box_part(-hw + 0.8, hw - 0.8, 10.5, 87.0, -2.0, 1.0, "shaft");
        if fluted {
            for i in 0..4 {
                let x = -hw + 1.5 + (w - 3.0) * (i as f64) / 3.0;
                s.mesh.box_part(x - 0.3, x + 0.3, 13.0, 84.5, 1.0, 1.45, "trim");
            }
        } else {
            s.mesh.frame_panel(-hw + 0.8, hw - 0.8, 12.0, 85.5, 0.8, 1.5, 1.3, 1.8, 0.45, true, "trim", "shaft");
        }
        s.mesh.box_part(-hw + 0.4, hw - 0.4, 87.0, 91.0, -2.0, 1.6, "trim");
        s.mesh.box_part(-hw, hw, 91.0, 96.0, -2.0, 2.0, "trim");
        s.sym.sym_wall_fixture(w, 4.0, WHITE);
        b.add(s);
    }

    // 14: Architectural Column Plinth Pedestal 18"
    {
        let mut s = ItemSpec::new("hc-part-col-pedestal-plinth-18", "Stone Column Plinth Pedestal 18\"", cat, 18.0, 36.0, 18.0, "beams", Mount::Floor)
            .slots(&[("stone", "stone-ledgestone"), ("cap", "stone-limestone")])
            .kw(&["pedestal", "plinth", "pier", "stone", "porch", "column base"])
            .price(340.0, 240.0);
        s.mesh.box_part(-9.0, 9.0, 0.0, 3.0, -9.0, 9.0, "cap");
        s.mesh.box_part(-8.2, 8.2, 3.0, 32.0, -8.2, 8.2, "stone");
        s.mesh.box_part(-9.0, 9.0, 32.0, 34.5, -9.0, 9.0, "cap");
        s.mesh.rect_frustum(0.0, 0.0, 34.5, 36.0, 18.0, 18.0, 15.6, 15.6, "cap");
        s.sym.sym_box_detail(18.0, 18.0, TINT_GRAY);
        b.add(s);
    }
}

fn add_arch_arches_beams(b: &mut CatalogBuilder<'_>) {
    let cat = "Structure/Arches & Beams";

    // 1-2: Semicircular Cased Archways (48" and 72")
    for &(id, name, w, h, cost) in &[
        ("hc-part-arch-semicircular-48", "Semicircular Cased Archway 48\"", 48.0, 96.0, 380.0),
        ("hc-part-arch-semicircular-72", "Semicircular Cased Archway 72\"", 72.0, 102.0, 490.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, h, 8.0, "beams", Mount::Floor)
            .slots(&[("trim", "trim-white"), ("keystone", "trim-cream")])
            .kw(&["arch", "archway", "cased", "opening", "semicircular", "keystone"])
            .price(cost, 240.0);
        let hw = w * 0.5;
        let jamb = 4.0;
        let r_in = hw - jamb;
        let spring = h - hw;
        // Left & right jambs
        s.mesh.box_part(-hw, -r_in, 0.0, spring, -3.5, 3.5, "trim");
        s.mesh.box_part(r_in, hw, 0.0, spring, -3.5, 3.5, "trim");
        // Base plinth blocks
        s.mesh.box_part(-hw - 0.3, -r_in + 0.2, 0.0, 7.0, -4.0, 4.0, "keystone");
        s.mesh.box_part(r_in - 0.2, hw + 0.3, 0.0, 7.0, -4.0, 4.0, "keystone");
        // Semicircular arch casing
        s.mesh.arch_ring(0.0, spring, r_in, r_in, hw, hw, 0.0, PI, 20, -3.5, 3.5, "trim");
        s.mesh.arch_ring(0.0, spring, r_in + 0.4, r_in + 0.4, hw + 0.5, hw + 0.5, 0.0, PI, 20, 3.5, 4.0, "trim");
        s.mesh.arch_ring(0.0, spring, r_in + 0.4, r_in + 0.4, hw + 0.5, hw + 0.5, 0.0, PI, 20, -4.0, -3.5, "trim");
        // Tapered center keystone
        let key = [(-2.0, h - jamb - 0.6), (2.0, h - jamb - 0.6), (3.0, h + 1.0), (-3.0, h + 1.0)];
        s.mesh.extrude_xy(&key, -4.4, 4.4, "keystone");
        s.sym.rect(-hw, -4.0, -r_in, 4.0, Some(WHITE), INK, 1.2);
        s.sym.rect(r_in, -4.0, hw, 4.0, Some(WHITE), INK, 1.2);
        s.sym.line(-r_in, 0.0, r_in, 0.0, MID, 0.8);
        b.add(s);
    }

    // 3-4: Elliptical Cased Archways (60" and 96")
    for &(id, name, w, cost) in &[
        ("hc-part-arch-elliptical-60", "Elliptical Cased Archway 60\"", 60.0, 420.0),
        ("hc-part-arch-elliptical-96", "Elliptical Cased Archway 96\"", 96.0, 580.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 96.0, 8.0, "beams", Mount::Floor)
            .slots(&[("trim", "trim-white"), ("accent", "trim-cream")])
            .kw(&["arch", "elliptical", "cased", "passage", "opening", "trim"])
            .price(cost, 260.0);
        let hw = w * 0.5;
        let jamb = 4.2;
        let rx_in = hw - jamb;
        let ry_in = 14.0;
        let spring = 96.0 - ry_in - jamb;
        s.mesh.box_part(-hw, -rx_in, 0.0, spring, -3.6, 3.6, "trim");
        s.mesh.box_part(rx_in, hw, 0.0, spring, -3.6, 3.6, "trim");
        s.mesh.arch_ring(0.0, spring, rx_in, ry_in, hw, ry_in + jamb, 0.0, PI, 22, -3.6, 3.6, "trim");
        // Impost blocks at springline
        s.mesh.box_part(-hw - 0.5, -rx_in + 0.3, spring - 1.5, spring + 1.0, -4.0, 4.0, "accent");
        s.mesh.box_part(rx_in - 0.3, hw + 0.5, spring - 1.5, spring + 1.0, -4.0, 4.0, "accent");
        s.sym.rect(-hw, -4.0, -rx_in, 4.0, Some(WHITE), INK, 1.2);
        s.sym.rect(rx_in, -4.0, hw, 4.0, Some(WHITE), INK, 1.2);
        s.sym.line(-rx_in, 0.0, rx_in, 0.0, MID, 0.8);
        b.add(s);
    }

    // 5: Segmental Timber Archway 60"
    {
        let mut s = ItemSpec::new("hc-part-arch-segmental-60", "Segmental Timber Archway 60\"", cat, 60.0, 96.0, 8.0, "beams", Mount::Floor)
            .slots(&[("timber", "wood-cedar"), ("straps", "metal-black")])
            .kw(&["arch", "segmental", "timber", "craftsman", "cedar", "opening"])
            .price(460.0, 260.0);
        let spring = 82.0;
        s.mesh.box_part(-30.0, -25.0, 0.0, spring, -3.8, 3.8, "timber");
        s.mesh.box_part(25.0, 30.0, 0.0, spring, -3.8, 3.8, "timber");
        s.mesh.arch_ring(0.0, spring - 28.0, 35.0, 34.0, 41.0, 41.0, 0.92, PI - 0.92, 16, -3.8, 3.8, "timber");
        // Top timber lintel beam + iron straps
        s.mesh.box_part(-30.0, 30.0, 90.0, 96.0, -4.0, 4.0, "timber");
        for &sx in &[-24.0, 0.0, 24.0] {
            s.mesh.box_part(sx - 1.0, sx + 1.0, 89.6, 96.2, -4.2, 4.2, "straps");
        }
        s.sym.rect(-30.0, -4.0, -25.0, 4.0, Some(TINT_WARM), INK, 1.2);
        s.sym.rect(25.0, -4.0, 30.0, 4.0, Some(TINT_WARM), INK, 1.2);
        s.sym.line(-25.0, 0.0, 25.0, 0.0, MID, 0.8);
        b.add(s);
    }

    // 6: Four-Center Tudor Archway 60"
    {
        let mut s = ItemSpec::new("hc-part-arch-tudor-60", "Tudor Pointed Archway 60\"", cat, 60.0, 96.0, 8.0, "beams", Mount::Floor)
            .slots(&[("wood", "wood-oak"), ("trim", "wood-walnut")])
            .kw(&["arch", "tudor", "pointed", "gothic", "cased", "oak"])
            .price(480.0, 280.0);
        s.mesh.box_part(-30.0, -25.5, 0.0, 74.0, -3.6, 3.6, "wood");
        s.mesh.box_part(25.5, 30.0, 0.0, 74.0, -3.6, 3.6, "wood");
        // Left & right pointed arch haunches
        let left_arch = [
            (-30.0, 74.0), (-25.5, 74.0), (-24.5, 81.0), (-19.0, 86.5),
            (-9.0, 89.5), (0.0, 91.5), (0.0, 96.0), (-12.0, 95.0),
            (-23.0, 91.0), (-29.5, 84.0),
        ];
        let right_arch: Vec<(f64, f64)> = left_arch.iter().map(|&(x, y)| (-x, y)).collect();
        s.mesh.extrude_xy(&left_arch, -3.8, 3.8, "wood");
        s.mesh.extrude_xy(&right_arch, -3.8, 3.8, "wood");
        s.mesh.box_part(-30.5, -25.0, 72.5, 75.0, -4.0, 4.0, "trim");
        s.mesh.box_part(25.0, 30.5, 72.5, 75.0, -4.0, 4.0, "trim");
        s.sym.rect(-30.0, -4.0, -25.5, 4.0, Some(TINT_WARM), INK, 1.2);
        s.sym.rect(25.5, -4.0, 30.0, 4.0, Some(TINT_WARM), INK, 1.2);
        s.sym.line(-25.5, 0.0, 25.5, 0.0, MID, 0.8);
        b.add(s);
    }

    // 7-8: Hollow Box Ceiling Beams (72" and 120")
    for &(id, name, len, bh, straps, cost) in &[
        ("hc-part-beam-box-wood-72", "Hollow Box Ceiling Beam 6\"x8\" (72\")", 72.0, 8.0, false, 240.0),
        ("hc-part-beam-box-wood-120", "Hollow Box Ceiling Beam 6\"x10\" (120\")", 120.0, 10.0, true, 390.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, len, bh, 6.0, "beams", Mount::Ceiling)
            .slots(&[("beam", "wood-white-oak"), ("hardware", "metal-black")])
            .kw(&["beam", "ceiling", "box beam", "timber", "exposed", "wood"])
            .price(cost, 180.0);
        let hl = len * 0.5;
        s.mesh.box_part(-hl, hl, 0.0, bh, -3.0, 3.0, "beam");
        // Subtle chamfered crown strips along top ceiling contact
        s.mesh.box_part(-hl, hl, bh - 1.2, bh, -3.5, 3.5, "beam");
        if straps {
            for &sx in &[-hl * 0.6, 0.0, hl * 0.6] {
                s.mesh.box_part(sx - 1.2, sx + 1.2, -0.15, bh - 0.8, -3.25, 3.25, "hardware");
            }
        } else {
            // End mounting cleats
            s.mesh.box_part(-hl, -hl + 1.0, 0.5, bh - 0.5, -3.15, 3.15, "hardware");
            s.mesh.box_part(hl - 1.0, hl, 0.5, bh - 0.5, -3.15, 3.15, "hardware");
        }
        s.sym.sym_box_detail(len, 6.0, TINT_WARM);
        b.add(s);
    }

    // 9: Rough-Sawn Timber Beam with Iron Straps 96"
    {
        let mut s = ItemSpec::new("hc-part-beam-rough-cedar-96", "Rough-Sawn Cedar Beam with Straps 96\"", cat, 96.0, 10.0, 8.0, "beams", Mount::Ceiling)
            .slots(&[("timber", "wood-cedar"), ("straps", "metal-black"), ("bolts", "metal-gunmetal")])
            .kw(&["beam", "cedar", "timber", "straps", "rustic", "ceiling"])
            .price(410.0, 220.0);
        s.mesh.box_part(-48.0, 48.0, 0.0, 10.0, -4.0, 4.0, "timber");
        for &sx in &[-32.0, 0.0, 32.0] {
            s.mesh.box_part(sx - 1.5, sx + 1.5, -0.25, 9.8, -4.3, 4.3, "straps");
            for &by in &[2.5, 7.0] {
                s.mesh.box_part(sx - 0.45, sx + 0.45, by - 0.45, by + 0.45, -4.6, 4.6, "bolts");
            }
        }
        s.sym.sym_box_detail(96.0, 8.0, TINT_WARM);
        s.sym.line(-32.0, -4.0, -32.0, 4.0, INK, 1.0);
        s.sym.line(0.0, -4.0, 0.0, 4.0, INK, 1.0);
        s.sym.line(32.0, -4.0, 32.0, 4.0, INK, 1.0);
        b.add(s);
    }

    // 10: Exposed Glulam Ridge Beam 144"
    {
        let mut s = ItemSpec::new("hc-part-beam-glulam-ridge-144", "Exposed Glulam Ridge Beam 144\"", cat, 144.0, 14.0, 6.75, "beams", Mount::Ceiling)
            .slots(&[("beam", "wood-pine"), ("hanger", "metal-black")])
            .kw(&["glulam", "ridge", "beam", "structural", "cathedral", "timber"])
            .price(540.0, 290.0);
        s.mesh.box_part(-72.0, 72.0, 0.0, 14.0, -3.375, 3.375, "beam");
        // Heavy steel U-hangers at both ends
        for &ex in &[-70.0, 70.0] {
            s.mesh.box_part(ex - 2.0, ex + 2.0, -0.4, 13.8, -3.8, 3.8, "hanger");
        }
        s.sym.sym_box_detail(144.0, 6.75, TINT_WARM);
        b.add(s);
    }

    // 11: Exposed Steel I-Beam 8" (96")
    {
        let mut s = ItemSpec::new("hc-part-beam-steel-i-96", "Exposed Structural Steel I-Beam 96\"", cat, 96.0, 8.0, 6.0, "beams", Mount::Ceiling)
            .slots(&[("steel", "metal-black"), ("bolts", "metal-galvanized")])
            .kw(&["steel", "i-beam", "beam", "industrial", "structural", "loft"])
            .price(480.0, 280.0);
        s.mesh.box_part(-48.0, 48.0, 0.0, 0.65, -3.0, 3.0, "steel");
        s.mesh.box_part(-48.0, 48.0, 7.35, 8.0, -3.0, 3.0, "steel");
        s.mesh.box_part(-48.0, 48.0, 0.65, 7.35, -0.35, 0.35, "steel");
        // Web stiffener ribs & bolted splice plate
        for &sx in &[-32.0, 0.0, 32.0] {
            s.mesh.box_part(sx - 0.35, sx + 0.35, 0.65, 7.35, -2.8, 2.8, "steel");
        }
        for &bx in &[-1.5, 1.5] {
            for &by in &[2.5, 5.5] {
                s.mesh.cyl_seg([bx, by, -1.0], [bx, by, 1.0], 0.28, 0.28, 6, true, true, "bolts");
            }
        }
        s.sym.rect(-48.0, -3.0, 48.0, 3.0, Some(TINT_GRAY), INK, 1.2);
        s.sym.line(-48.0, 0.0, 48.0, 0.0, INK, 1.4);
        b.add(s);
    }

    // 12: Coffered Ceiling Grid Module 48"x48"
    {
        let mut s = ItemSpec::new("hc-part-beam-coffer-grid-48", "Coffered Ceiling Grid Module 48\"", cat, 48.0, 6.5, 48.0, "beams", Mount::Ceiling)
            .slots(&[("beam", "trim-white"), ("crown", "trim-cream"), ("ceiling", "paint-ceiling")])
            .kw(&["coffered", "ceiling", "grid", "beam", "panel", "molding"])
            .price(320.0, 220.0);
        // Outer perimeter beams
        s.mesh.box_part(-24.0, 24.0, 0.0, 6.0, -24.0, -20.5, "beam");
        s.mesh.box_part(-24.0, 24.0, 0.0, 6.0, 20.5, 24.0, "beam");
        s.mesh.box_part(-24.0, -20.5, 0.0, 6.0, -20.5, 20.5, "beam");
        s.mesh.box_part(20.5, 24.0, 0.0, 6.0, -20.5, 20.5, "beam");
        // Stepped interior crown ledge
        s.mesh.box_part(-20.5, 20.5, 3.8, 6.0, -20.5, -18.5, "crown");
        s.mesh.box_part(-20.5, 20.5, 3.8, 6.0, 18.5, 20.5, "crown");
        s.mesh.box_part(-20.5, -18.5, 3.8, 6.0, -18.5, 18.5, "crown");
        s.mesh.box_part(18.5, 20.5, 3.8, 6.0, -18.5, 18.5, "crown");
        // Recessed ceiling field
        s.mesh.box_part(-18.5, 18.5, 5.5, 6.5, -18.5, 18.5, "ceiling");
        s.sym.rect(-24.0, -24.0, 24.0, 24.0, Some(WHITE), INK, 1.2);
        s.sym.rect(-20.5, -20.5, 20.5, 20.5, None, MID, 0.9);
        s.sym.rect(-18.5, -18.5, 18.5, 18.5, None, LIGHT, 0.6);
        b.add(s);
    }

    // 13-16: Decorative Gable & Vaulted Timber Trusses
    // 13: King-Post Gable Truss 120"
    {
        let mut s = ItemSpec::new("hc-part-truss-king-post-120", "King-Post Timber Gable Truss 10'", cat, 120.0, 36.0, 6.0, "beams", Mount::Ceiling)
            .slots(&[("timber", "wood-cedar"), ("plates", "metal-black")])
            .kw(&["truss", "king post", "gable", "timber", "vaulted", "beam"])
            .price(850.0, 380.0);
        // Bottom tie beam
        s.mesh.box_part(-60.0, 60.0, 0.0, 6.0, -2.75, 2.75, "timber");
        // Center king post
        s.mesh.box_part(-3.0, 3.0, 6.0, 33.0, -2.75, 2.75, "timber");
        // Sloped top chords
        let lchord = [(-60.0, 4.0), (0.0, 36.0), (0.0, 30.0), (-52.0, 4.0)];
        let rchord = [(60.0, 4.0), (52.0, 4.0), (0.0, 30.0), (0.0, 36.0)];
        s.mesh.extrude_xy(&lchord, -2.75, 2.75, "timber");
        s.mesh.extrude_xy(&rchord, -2.75, 2.75, "timber");
        // Diagonal compression struts
        let lstrut = [(-2.5, 6.0), (-26.0, 19.0), (-23.0, 22.0), (-2.5, 10.5)];
        let rstrut: Vec<(f64, f64)> = lstrut.iter().map(|&(x, y)| (-x, y)).collect();
        s.mesh.extrude_xy(&lstrut, -2.25, 2.25, "timber");
        s.mesh.extrude_xy(&rstrut, -2.25, 2.25, "timber");
        // Steel gusset plates at apex & center tie
        s.mesh.box_part(-5.5, 5.5, 27.0, 34.5, -3.0, 3.0, "plates");
        s.mesh.box_part(-5.5, 5.5, 0.5, 9.0, -3.0, 3.0, "plates");
        s.sym.sym_box_detail(120.0, 6.0, TINT_WARM);
        s.sym.line(0.0, -3.0, 0.0, 3.0, INK, 1.2);
        b.add(s);
    }

    // 14: Queen-Post Gable Truss 144"
    {
        let mut s = ItemSpec::new("hc-part-truss-queen-post-144", "Queen-Post Timber Gable Truss 12'", cat, 144.0, 42.0, 6.0, "beams", Mount::Ceiling)
            .slots(&[("timber", "wood-cedar"), ("plates", "metal-black")])
            .kw(&["truss", "queen post", "gable", "timber", "great room"])
            .price(1050.0, 440.0);
        s.mesh.box_part(-72.0, 72.0, 0.0, 6.5, -2.75, 2.75, "timber");
        let lchord = [(-72.0, 4.5), (0.0, 42.0), (0.0, 35.5), (-63.0, 4.5)];
        let rchord: Vec<(f64, f64)> = lchord.iter().map(|&(x, y)| (-x, y)).collect();
        s.mesh.extrude_xy(&lchord, -2.75, 2.75, "timber");
        s.mesh.extrude_xy(&rchord, -2.75, 2.75, "timber");
        // Twin queen posts + straining beam
        s.mesh.box_part(-26.0, -20.5, 6.5, 27.5, -2.6, 2.6, "timber");
        s.mesh.box_part(20.5, 26.0, 6.5, 27.5, -2.6, 2.6, "timber");
        s.mesh.box_part(-20.5, 20.5, 22.0, 27.0, -2.6, 2.6, "timber");
        // Gusset plates
        s.mesh.box_part(-5.5, 5.5, 33.0, 40.0, -3.0, 3.0, "plates");
        s.mesh.box_part(-27.0, -19.5, 1.0, 9.0, -3.0, 3.0, "plates");
        s.mesh.box_part(19.5, 27.0, 1.0, 9.0, -3.0, 3.0, "plates");
        s.sym.sym_box_detail(144.0, 6.0, TINT_WARM);
        s.sym.line(-23.0, -3.0, -23.0, 3.0, INK, 1.0);
        s.sym.line(23.0, -3.0, 23.0, 3.0, INK, 1.0);
        b.add(s);
    }

    // 15: Cathedral Scissor Timber Truss 120"
    {
        let mut s = ItemSpec::new("hc-part-truss-scissor-120", "Cathedral Scissor Timber Truss 10'", cat, 120.0, 44.0, 6.0, "beams", Mount::Ceiling)
            .slots(&[("timber", "wood-white-oak"), ("plates", "metal-black")])
            .kw(&["truss", "scissor", "cathedral", "vaulted", "ceiling", "timber"])
            .price(960.0, 420.0);
        let ltop = [(-60.0, 4.0), (0.0, 44.0), (0.0, 38.0), (-54.0, 2.0)];
        let rtop: Vec<(f64, f64)> = ltop.iter().map(|&(x, y)| (-x, y)).collect();
        let lbot = [(-56.0, 0.0), (0.0, 24.0), (0.0, 19.0), (-56.0, 5.0)];
        let rbot: Vec<(f64, f64)> = lbot.iter().map(|&(x, y)| (-x, y)).collect();
        s.mesh.extrude_xy(&ltop, -2.75, 2.75, "timber");
        s.mesh.extrude_xy(&rtop, -2.75, 2.75, "timber");
        s.mesh.extrude_xy(&lbot, -2.5, 2.5, "timber");
        s.mesh.extrude_xy(&rbot, -2.5, 2.5, "timber");
        s.mesh.box_part(-2.8, 2.8, 21.0, 40.0, -2.5, 2.5, "timber");
        s.mesh.box_part(-5.5, 5.5, 18.0, 26.0, -3.0, 3.0, "plates");
        s.mesh.box_part(-5.5, 5.5, 36.0, 43.0, -3.0, 3.0, "plates");
        s.sym.sym_box_detail(120.0, 6.0, TINT_WARM);
        b.add(s);
    }

    // 16: Hammerbeam Arch Truss 120"
    {
        let mut s = ItemSpec::new("hc-part-truss-hammerbeam-120", "Hammerbeam Arch Timber Truss 10'", cat, 120.0, 48.0, 7.0, "beams", Mount::Ceiling)
            .slots(&[("timber", "wood-walnut"), ("plates", "metal-black")])
            .kw(&["truss", "hammerbeam", "arch", "gothic", "timber", "vaulted"])
            .price(1250.0, 490.0);
        let ltop = [(-60.0, 8.0), (0.0, 48.0), (0.0, 42.0), (-54.0, 6.0)];
        let rtop: Vec<(f64, f64)> = ltop.iter().map(|&(x, y)| (-x, y)).collect();
        s.mesh.extrude_xy(&ltop, -3.0, 3.0, "timber");
        s.mesh.extrude_xy(&rtop, -3.0, 3.0, "timber");
        // Horizontal hammer beams on both sides + pendant drops
        s.mesh.box_part(-60.0, -30.0, 6.0, 12.0, -3.0, 3.0, "timber");
        s.mesh.box_part(30.0, 60.0, 6.0, 12.0, -3.0, 3.0, "timber");
        s.mesh.box_part(-35.0, -30.0, 0.0, 24.0, -2.75, 2.75, "timber");
        s.mesh.box_part(30.0, 35.0, 0.0, 24.0, -2.75, 2.75, "timber");
        // Collar tie + central arch brace
        s.mesh.box_part(-32.0, 32.0, 22.0, 27.5, -2.75, 2.75, "timber");
        s.mesh.arch_ring(0.0, 10.0, 27.0, 14.0, 32.5, 19.0, 0.0, PI, 16, -2.2, 2.2, "timber");
        s.mesh.box_part(-5.0, 5.0, 40.0, 47.0, -3.4, 3.4, "plates");
        s.sym.sym_box_detail(120.0, 7.0, TINT_WARM);
        b.add(s);
    }
}

fn add_arch_brackets_corbels(b: &mut CatalogBuilder<'_>) {
    let cat = "Structure/Brackets & Corbels";

    // 1: Craftsman Straight Knee Brace 18"
    {
        let mut s = ItemSpec::new("hc-part-brk-knee-straight-18", "Craftsman Straight Knee Brace 18\"", cat, 5.5, 18.0, 18.0, "moldings", Mount::Wall)
            .elev(84.0)
            .slots(&[("wood", "wood-cedar"), ("bolts", "metal-black")])
            .kw(&["knee brace", "bracket", "craftsman", "timber", "eave", "corbel"])
            .price(85.0, 60.0);
        // Back wall post (-Z) and top arm (+Y)
        s.mesh.box_part(-2.25, 2.25, 0.0, 18.0, -9.0, -4.5, "wood");
        s.mesh.box_part(-2.25, 2.25, 13.5, 18.0, -9.0, 9.0, "wood");
        // 45-degree diagonal strut in YZ
        let strut = [(1.5, -4.5), (5.5, -4.5), (13.5, 4.5), (13.5, 8.2)];
        s.mesh.extrude_yz(&strut, -2.0, 2.0, "wood");
        s.mesh.cyl_seg([-2.5, 15.8, -6.7], [2.5, 15.8, -6.7], 0.45, 0.45, 6, true, true, "bolts");
        s.sym.sym_wall_fixture(5.5, 18.0, TINT_WARM);
        b.add(s);
    }

    // 2: Timber Curved Knee Brace 24"
    {
        let mut s = ItemSpec::new("hc-part-brk-knee-curved-24", "Timber Curved Knee Brace 24\"", cat, 5.5, 24.0, 24.0, "moldings", Mount::Wall)
            .elev(84.0)
            .slots(&[("wood", "wood-cedar")])
            .kw(&["knee brace", "curved", "arch", "bracket", "porch", "timber"])
            .price(125.0, 75.0);
        s.mesh.box_part(-2.5, 2.5, 0.0, 24.0, -12.0, -7.5, "wood");
        s.mesh.box_part(-2.5, 2.5, 19.5, 24.0, -12.0, 12.0, "wood");
        // Concave curved brace polygon in (y, z)
        let mut poly = vec![(1.0, -7.5), (19.5, 10.5), (19.5, 6.0)];
        for i in 0..=8 {
            let t = (i as f64) / 8.0;
            let a = PI * 0.5 * (1.0 - t);
            let y = 1.0 + 18.5 * (1.0 - a.cos());
            let z = 6.0 - 13.5 * (1.0 - a.sin());
            poly.push((y, z));
        }
        s.mesh.extrude_yz(&poly, -2.1, 2.1, "wood");
        s.sym.sym_wall_fixture(5.5, 24.0, TINT_WARM);
        b.add(s);
    }

    // 3: Stepped Craftsman Knee Brace 24"
    {
        let mut s = ItemSpec::new("hc-part-brk-knee-notched-24", "Stepped Craftsman Knee Brace 24\"", cat, 5.5, 24.0, 24.0, "moldings", Mount::Wall)
            .elev(84.0)
            .slots(&[("wood", "trim-white")])
            .kw(&["knee brace", "stepped", "notched", "craftsman", "gable", "corbel"])
            .price(115.0, 70.0);
        let profile = [
            (0.0, -12.0), (24.0, -12.0), (24.0, 12.0), (21.5, 12.0), (21.5, 9.5),
            (19.0, 9.5), (19.0, 7.0), (4.5, -7.5), (2.5, -7.5), (2.5, -9.8), (0.0, -9.8),
        ];
        s.mesh.extrude_yz(&profile, -2.5, 2.5, "wood");
        s.sym.sym_wall_fixture(5.5, 24.0, WHITE);
        b.add(s);
    }

    // 4-5: Exterior Gable Pediment Brackets (King & Curved 48")
    for &(id, name, curved, cost) in &[
        ("hc-part-brk-gable-king-48", "Exterior Gable Pediment Bracket 48\"", false, 210.0),
        ("hc-part-brk-gable-curved-48", "Arched Timber Gable Bracket 48\"", true, 245.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, 48.0, 20.0, 4.0, "moldings", Mount::Wall)
            .elev(108.0)
            .slots(&[("wood", "wood-cedar")])
            .kw(&["gable", "bracket", "pediment", "exterior", "trim", "roof"])
            .price(cost, 120.0);
        let ltop = [(-24.0, 0.0), (0.0, 20.0), (0.0, 16.0), (-20.0, 0.0)];
        let rtop: Vec<(f64, f64)> = ltop.iter().map(|&(x, y)| (-x, y)).collect();
        s.mesh.extrude_xy(&ltop, -1.8, 1.8, "wood");
        s.mesh.extrude_xy(&rtop, -1.8, 1.8, "wood");
        s.mesh.box_part(-2.0, 2.0, 1.5, 17.0, -1.8, 1.8, "wood");
        if curved {
            s.mesh.arch_ring(0.0, -30.0, 39.5, 34.5, 43.0, 37.5, 1.06, PI - 1.06, 14, -1.7, 1.7, "wood");
        } else {
            s.mesh.box_part(-22.0, 22.0, 0.0, 3.2, -1.8, 1.8, "wood");
        }
        s.sym.sym_wall_fixture(48.0, 4.0, TINT_WARM);
        b.add(s);
    }

    // 6-10: Sculpted Architectural Corbels (Scroll, Mission, Cove, Fluted, Cast Stone)
    // 6: Classical S-Scroll Wood Corbel 12"
    {
        let mut s = ItemSpec::new("hc-part-brk-corbel-scroll-12", "Classical S-Scroll Wood Corbel 12\"", cat, 5.0, 12.0, 8.0, "moldings", Mount::Wall)
            .elev(72.0)
            .slots(&[("wood", "wood-cherry")])
            .kw(&["corbel", "scroll", "classical", "shelf", "bracket", "mantel"])
            .price(75.0, 45.0);
        s.mesh.box_part(-2.5, 2.5, 10.6, 12.0, -4.0, 4.0, "wood");
        let prof = [
            (0.0, -4.0), (10.6, -4.0), (10.6, 3.5), (9.2, 3.8), (7.6, 3.2),
            (6.2, 1.6), (4.8, 0.5), (3.2, 0.8), (1.8, 0.2), (0.5, -1.2), (0.0, -2.5),
        ];
        s.mesh.extrude_yz(&prof, -2.0, 2.0, "wood");
        s.sym.sym_wall_fixture(5.0, 8.0, TINT_WARM);
        b.add(s);
    }

    // 7: Mission Stepped Wood Corbel 12"
    {
        let mut s = ItemSpec::new("hc-part-brk-corbel-mission-12", "Mission Stepped Wood Corbel 12\"", cat, 4.5, 12.0, 8.0, "moldings", Mount::Wall)
            .elev(72.0)
            .slots(&[("wood", "wood-oak")])
            .kw(&["corbel", "mission", "craftsman", "stepped", "bracket"])
            .price(68.0, 45.0);
        let prof = [
            (0.0, -4.0), (12.0, -4.0), (12.0, 4.0), (9.5, 4.0), (9.5, 2.0),
            (6.5, 2.0), (6.5, 0.0), (3.5, 0.0), (3.5, -2.0), (0.0, -2.0),
        ];
        s.mesh.extrude_yz(&prof, -2.25, 2.25, "wood");
        s.sym.sym_wall_fixture(4.5, 8.0, TINT_WARM);
        b.add(s);
    }

    // 8: Cove-Cut Architectural Corbel 10"
    {
        let mut s = ItemSpec::new("hc-part-brk-corbel-cove-10", "Cove-Cut Architectural Corbel 10\"", cat, 4.0, 10.0, 7.0, "moldings", Mount::Wall)
            .elev(72.0)
            .slots(&[("wood", "trim-white")])
            .kw(&["corbel", "cove", "kitchen", "hood", "cabinet", "bracket"])
            .price(58.0, 40.0);
        s.mesh.box_part(-2.0, 2.0, 8.8, 10.0, -3.5, 3.5, "wood");
        let prof = [
            (0.0, -3.5), (8.8, -3.5), (8.8, 3.0), (7.6, 3.0), (6.5, 1.5),
            (5.0, 0.2), (3.0, -0.5), (1.4, -0.6), (0.0, -1.8),
        ];
        s.mesh.extrude_yz(&prof, -1.7, 1.7, "wood");
        s.sym.sym_wall_fixture(4.0, 7.0, WHITE);
        b.add(s);
    }

    // 9: Fluted Mantel Corbel 14"
    {
        let mut s = ItemSpec::new("hc-part-brk-corbel-fluted-14", "Fluted Mantel Corbel 14\"", cat, 5.5, 14.0, 8.5, "moldings", Mount::Wall)
            .elev(42.0)
            .slots(&[("wood", "trim-white"), ("flutes", "trim-cream")])
            .kw(&["corbel", "fluted", "mantel", "fireplace", "shelf", "bracket"])
            .price(92.0, 50.0);
        s.mesh.box_part(-2.75, 2.75, 12.2, 14.0, -4.25, 4.25, "wood");
        let prof = [(0.0, -4.25), (12.2, -4.25), (12.2, 3.6), (7.5, 3.4), (3.0, 1.0), (0.0, -1.5)];
        s.mesh.extrude_yz(&prof, -2.3, 2.3, "wood");
        for &fx in &[-1.3, 0.0, 1.3] {
            s.mesh.box_part(fx - 0.28, fx + 0.28, 7.5, 11.8, 3.45, 3.85, "flutes");
        }
        s.sym.sym_wall_fixture(5.5, 8.5, WHITE);
        b.add(s);
    }

    // 10: Cast Stone Console Corbel 12"
    {
        let mut s = ItemSpec::new("hc-part-brk-corbel-stone-12", "Cast Stone Console Corbel 12\"", cat, 6.0, 12.0, 9.0, "moldings", Mount::Wall)
            .elev(72.0)
            .slots(&[("stone", "stone-limestone")])
            .kw(&["corbel", "stone", "limestone", "console", "exterior", "masonry"])
            .price(110.0, 85.0);
        s.mesh.box_part(-3.0, 3.0, 10.2, 12.0, -4.5, 4.5, "stone");
        let prof = [
            (0.0, -4.5), (10.2, -4.5), (10.2, 4.0), (7.5, 4.0), (6.5, 2.6),
            (3.5, 1.2), (1.8, -0.5), (0.0, -1.5),
        ];
        s.mesh.extrude_yz(&prof, -2.6, 2.6, "stone");
        s.sym.sym_wall_fixture(6.0, 9.0, TINT_GRAY);
        b.add(s);
    }

    // 11: Heavy-Duty Steel Countertop L-Bracket 14"
    {
        let mut s = ItemSpec::new("hc-part-brk-counter-steel-14", "Steel Countertop Support L-Bracket 14\"", cat, 2.5, 12.0, 14.0, "moldings", Mount::Wall)
            .elev(24.0)
            .slots(&[("steel", "metal-black"), ("bolts", "metal-stainless")])
            .kw(&["bracket", "countertop", "island", "overhang", "steel", "support"])
            .price(48.0, 35.0);
        s.mesh.box_part(-1.25, 1.25, 0.0, 12.0, -7.0, -6.5, "steel");
        s.mesh.box_part(-1.25, 1.25, 11.5, 12.0, -7.0, 7.0, "steel");
        // Welded triangular gusset web
        let gus = [(1.5, -6.5), (11.5, -6.5), (11.5, 4.5)];
        s.mesh.extrude_yz(&gus, -0.25, 0.25, "steel");
        for &by in &[2.5, 7.5] {
            s.mesh.cyl_seg([0.0, by, -6.5], [0.0, by, -6.1], 0.28, 0.28, 6, true, true, "bolts");
        }
        s.sym.sym_wall_fixture(2.5, 14.0, TINT_GRAY);
        b.add(s);
    }

    // 12: Flush Island Overhang Support Bracket 12"
    {
        let mut s = ItemSpec::new("hc-part-brk-counter-hidden-12", "Hidden Island Overhang Bracket 12\"", cat, 2.5, 4.0, 12.0, "moldings", Mount::Wall)
            .elev(32.0)
            .slots(&[("steel", "metal-gunmetal")])
            .kw(&["bracket", "hidden", "flush", "countertop", "island", "granite"])
            .price(42.0, 30.0);
        s.mesh.box_part(-1.25, 1.25, 0.0, 4.0, -6.0, -5.5, "steel");
        let arm = [(3.5, -5.5), (4.0, -5.5), (4.0, 6.0), (3.7, 6.0), (2.2, -5.5)];
        s.mesh.extrude_yz(&arm, -1.25, 1.25, "steel");
        s.sym.sym_wall_fixture(2.5, 12.0, TINT_GRAY);
        b.add(s);
    }

    // 13: Wrought-Iron Scroll Shelf Bracket 10"
    {
        let mut s = ItemSpec::new("hc-part-brk-shelf-iron-10", "Wrought-Iron Scroll Shelf Bracket 10\"", cat, 1.5, 10.0, 10.0, "moldings", Mount::Wall)
            .elev(60.0)
            .slots(&[("iron", "metal-black")])
            .kw(&["bracket", "shelf", "wrought iron", "scroll", "forged"])
            .price(34.0, 25.0);
        s.mesh.box_part(-0.6, 0.6, 0.0, 10.0, -5.0, -4.6, "iron");
        s.mesh.box_part(-0.6, 0.6, 9.6, 10.0, -5.0, 5.0, "iron");
        let scroll = [
            [0.0, 1.5, -4.5], [0.0, 3.0, -2.5], [0.0, 5.5, -1.5],
            [0.0, 7.8, 0.5], [0.0, 9.2, 3.2], [0.0, 8.2, 3.8],
        ];
        s.mesh.sweep_tube(&scroll, 0.24, 6, true, true, "iron");
        s.sym.sym_wall_fixture(1.5, 10.0, TINT_GRAY);
        b.add(s);
    }

    // 14: Porch Post Decorative Corner Bracket 14"
    {
        let mut s = ItemSpec::new("hc-part-brk-post-corner-14", "Porch Post Corner Spandrel Bracket 14\"", cat, 2.0, 14.0, 14.0, "moldings", Mount::Wall)
            .elev(82.0)
            .slots(&[("wood", "trim-white")])
            .kw(&["porch", "bracket", "victorian", "spandrel", "post", "trim"])
            .price(46.0, 35.0);
        s.mesh.box_part(-0.85, 0.85, 0.0, 14.0, -7.0, -5.2, "wood");
        s.mesh.box_part(-0.85, 0.85, 12.2, 14.0, -7.0, 7.0, "wood");
        // Curved arch web + turned spindle accent
        let brace = [(1.5, -5.2), (4.0, -5.2), (12.2, 3.0), (12.2, 5.5)];
        s.mesh.extrude_yz(&brace, -0.65, 0.65, "wood");
        s.mesh.cyl_seg([0.0, 8.5, -5.2], [0.0, 12.2, -1.5], 0.45, 0.45, 8, true, true, "wood");
        s.sym.sym_wall_fixture(2.0, 14.0, WHITE);
        b.add(s);
    }

    // 15: Decorative Exposed Rafter Tail 18"
    {
        let mut s = ItemSpec::new("hc-part-brk-rafter-tail-18", "Exposed Scrolled Rafter Tail 18\"", cat, 3.5, 7.5, 18.0, "moldings", Mount::Wall)
            .elev(96.0)
            .slots(&[("wood", "wood-cedar")])
            .kw(&["rafter tail", "eave", "craftsman", "roof", "beam", "exterior"])
            .price(55.0, 45.0);
        let prof = [
            (0.0, -9.0), (7.5, -9.0), (7.5, 9.0), (5.5, 9.0),
            (4.8, 7.0), (3.0, 5.5), (1.8, 3.0), (1.6, 0.0), (0.0, -2.0),
        ];
        s.mesh.extrude_yz(&prof, -1.75, 1.75, "wood");
        s.sym.sym_wall_fixture(3.5, 18.0, TINT_WARM);
        b.add(s);
    }

    // 16: Craftsman Eave Outlooker Bracket 24"
    {
        let mut s = ItemSpec::new("hc-part-brk-eave-outlooker-24", "Craftsman Eave Outlooker 24\"", cat, 5.5, 9.0, 24.0, "moldings", Mount::Wall)
            .elev(100.0)
            .slots(&[("wood", "wood-cedar")])
            .kw(&["outlooker", "eave", "gable", "craftsman", "bracket", "beam"])
            .price(78.0, 55.0);
        let prof = [
            (0.0, -12.0), (9.0, -12.0), (9.0, 12.0), (5.5, 12.0),
            (5.5, 9.0), (3.0, 6.0), (3.0, 2.0), (0.0, -1.5),
        ];
        s.mesh.extrude_yz(&prof, -2.75, 2.75, "wood");
        s.sym.sym_wall_fixture(5.5, 24.0, TINT_WARM);
        b.add(s);
    }
}

fn add_arch_trim_millwork(b: &mut CatalogBuilder<'_>) {
    let cat = "Structure/Trim & Millwork";

    // 1-2: Wainscot Panel Sections (Shaker & Raised-Panel 48"x36")
    for &(id, name, raised, cost) in &[
        ("hc-part-trim-wainscot-shaker-48", "Shaker Wainscot Panel Section 48\"", false, 165.0),
        ("hc-part-trim-wainscot-raised-48", "Raised-Panel Wainscot Section 48\"", true, 195.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, 48.0, 36.0, 2.0, "moldings", Mount::Wall)
            .slots(&[("trim", "trim-white"), ("panel", "paint-white")])
            .kw(&["wainscot", "wainscoting", "millwork", "paneling", "wall", "chair rail"])
            .price(cost, 110.0);
        // Baseboard & chair rail cap
        s.mesh.box_part(-24.0, 24.0, 0.0, 5.5, -1.0, 0.55, "trim");
        s.mesh.box_part(-24.0, 24.0, 33.5, 36.0, -1.0, 1.0, "trim");
        // Two framed panels side by side
        s.mesh.frame_panel(-24.0, 0.0, 5.5, 33.5, -1.0, 0.4, 2.8, 2.8, 0.55, raised, "trim", "panel");
        s.mesh.frame_panel(0.0, 24.0, 5.5, 33.5, -1.0, 0.4, 2.8, 2.8, 0.55, raised, "trim", "panel");
        s.sym.sym_wall_fixture(48.0, 2.0, WHITE);
        s.sym.line(0.0, -1.0, 0.0, 1.0, MID, 0.8);
        b.add(s);
    }

    // 3: Beadboard Wainscot Section 48"x36"
    {
        let mut s = ItemSpec::new("hc-part-trim-wainscot-bead-48", "Beadboard Wainscot Section 48\"", cat, 48.0, 36.0, 2.0, "moldings", Mount::Wall)
            .slots(&[("trim", "trim-white"), ("boards", "paint-white")])
            .kw(&["beadboard", "wainscot", "cottage", "wall", "millwork"])
            .price(145.0, 95.0);
        s.mesh.box_part(-24.0, 24.0, 0.0, 5.0, -1.0, 0.55, "trim");
        s.mesh.box_part(-24.0, 24.0, 33.8, 36.0, -1.0, 1.0, "trim");
        s.mesh.box_part(-24.0, 24.0, 5.0, 33.8, -1.0, -0.1, "boards");
        for i in 0..16 {
            let x0 = -24.0 + (i as f64) * 3.0 + 0.15;
            s.mesh.box_part(x0, x0 + 2.7, 5.0, 33.8, -0.1, 0.28, "boards");
        }
        s.sym.sym_slatted(48.0, 2.0, 6, WHITE);
        b.add(s);
    }

    // 4: Tall Board-and-Batten Wall Section 48"x60"
    {
        let mut s = ItemSpec::new("hc-part-trim-wainscot-batten-48", "Board-and-Batten Wall Section 48\"x60\"", cat, 48.0, 60.0, 2.5, "moldings", Mount::Wall)
            .slots(&[("trim", "trim-white"), ("wall", "paint-sage")])
            .kw(&["board and batten", "wainscot", "mudroom", "accent wall", "trim"])
            .price(185.0, 120.0);
        s.mesh.box_part(-24.0, 24.0, 0.0, 60.0, -1.25, -0.4, "wall");
        s.mesh.box_part(-24.0, 24.0, 0.0, 5.5, -0.4, 0.45, "trim");
        s.mesh.box_part(-24.0, 24.0, 55.5, 58.2, -0.4, 0.45, "trim");
        // Top display ledge shelf
        s.mesh.box_part(-24.0, 24.0, 58.2, 60.0, -0.4, 1.25, "trim");
        for &bx in &[-22.75, -7.5, 7.5, 22.75] {
            s.mesh.box_part(bx - 1.25, bx + 1.25, 5.5, 55.5, -0.4, 0.35, "trim");
        }
        s.sym.sym_wall_fixture(48.0, 2.5, WHITE);
        b.add(s);
    }

    // 5: Wood Slat Acoustic Wall Panel 48"x96"
    {
        let mut s = ItemSpec::new("hc-part-trim-accent-slat-48", "Wood Slat Acoustic Wall Panel 48\"x96\"", cat, 48.0, 96.0, 1.25, "moldings", Mount::Wall)
            .slots(&[("slats", "wood-white-oak"), ("backing", "fabric-charcoal")])
            .kw(&["acoustic", "slat", "wood wall", "modern", "panel", "accent"])
            .price(280.0, 120.0);
        s.mesh.box_part(-24.0, 24.0, 0.0, 96.0, -0.625, -0.2, "backing");
        for i in 0..20 {
            let x0 = -23.4 + (i as f64) * 2.4;
            s.mesh.box_part(x0, x0 + 1.4, 0.0, 96.0, -0.2, 0.625, "slats");
        }
        s.sym.sym_slatted(48.0, 1.25, 6, TINT_WARM);
        b.add(s);
    }

    // 6-7: Floating Timber Mantel Shelves (60" and 72")
    for &(id, name, w, corbels, cost) in &[
        ("hc-part-trim-mantel-beam-60", "Floating Timber Mantel Shelf 60\"", 60.0, false, 290.0),
        ("hc-part-trim-mantel-beam-72", "Timber Mantel Shelf with Corbels 72\"", 72.0, true, 390.0),
    ] {
        let h = if corbels { 14.0 } else { 6.5 };
        let mut s = ItemSpec::new(id, name, cat, w, h, 9.0, "moldings", Mount::Wall)
            .elev(48.0)
            .slots(&[("wood", "wood-walnut"), ("accent", "metal-black")])
            .kw(&["mantel", "fireplace", "shelf", "beam", "timber", "floating"])
            .price(cost, 130.0);
        let hw = w * 0.5;
        let top_y0 = if corbels { 7.5 } else { 0.0 };
        s.mesh.box_part(-hw, hw, top_y0, h, -4.5, 4.5, "wood");
        if corbels {
            for &cx in &[-hw + 10.0, hw - 10.0] {
                let prof = [(0.0, -4.5), (7.5, -4.5), (7.5, 3.2), (4.5, 2.5), (0.0, -1.5)];
                s.mesh.extrude_yz(&prof, cx - 2.2, cx + 2.2, "wood");
            }
            s.mesh.box_part(-hw + 4.0, hw - 4.0, top_y0 - 0.3, top_y0 + 0.3, -4.5, -4.1, "accent");
        } else {
            // Subtle shadow reveal cleat under floating beam
            s.mesh.box_part(-hw + 1.5, hw - 1.5, 0.0, 0.6, -4.5, -3.5, "accent");
        }
        s.sym.sym_wall_fixture(w, 9.0, TINT_WARM);
        b.add(s);
    }

    // 8-10: Full Fireplace Surrounds (Classical, Craftsman, Cast Stone)
    for &(id, name, w, style, mat_body, mat_trim, cost) in &[
        ("hc-part-trim-mantel-classic-64", "Classical Fluted Fireplace Surround 64\"", 64.0, 0u8, "trim-white", "trim-cream", 680.0),
        ("hc-part-trim-mantel-craft-66", "Craftsman Tapered Fireplace Surround 66\"", 66.0, 1u8, "wood-oak", "wood-walnut", 740.0),
        ("hc-part-trim-mantel-stone-68", "Cast Stone Fireplace Surround 68\"", 68.0, 2u8, "stone-limestone", "stone-travertine", 1150.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 54.0, 10.0, "moldings", Mount::Floor)
            .snap(true)
            .slots(&[("body", mat_body), ("trim", mat_trim)])
            .kw(&["mantel", "fireplace", "surround", "hearth", "millwork"])
            .price(cost, 280.0);
        let hw = w * 0.5;
        let open_hw = hw - 10.0;
        let open_h = 38.0;
        // Left & right legs
        if style == 1 {
            // Craftsman tapered legs
            s.mesh.rect_frustum(-hw + 5.0, -1.5, 0.0, open_h, 9.5, 6.0, 7.5, 5.2, "body");
            s.mesh.rect_frustum(hw - 5.0, -1.5, 0.0, open_h, 9.5, 6.0, 7.5, 5.2, "body");
        } else {
            s.mesh.box_part(-hw + 1.0, -open_hw, 0.0, open_h, -5.0, 2.0, "body");
            s.mesh.box_part(open_hw, hw - 1.0, 0.0, open_h, -5.0, 2.0, "body");
        }
        // Base plinths
        s.mesh.box_part(-hw + 0.5, -open_hw + 0.4, 0.0, 6.0, -5.0, 2.8, "trim");
        s.mesh.box_part(open_hw - 0.4, hw - 0.5, 0.0, 6.0, -5.0, 2.8, "trim");
        // Frieze breast board
        s.mesh.box_part(-hw + 1.0, hw - 1.0, open_h, 48.5, -5.0, 2.2, "body");
        if style == 0 {
            // Classical flutes on legs + dentil row under shelf
            for &leg_cx in &[-hw + 5.5, hw - 5.5] {
                for &dx in &[-2.0, 0.0, 2.0] {
                    s.mesh.box_part(leg_cx + dx - 0.35, leg_cx + dx + 0.35, 7.5, 36.5, 2.0, 2.45, "trim");
                }
            }
            for i in 0..14 {
                let dx = -hw + 4.0 + (w - 8.0) * (i as f64) / 13.0;
                s.mesh.box_part(dx - 0.7, dx + 0.7, 47.0, 49.0, 2.2, 3.2, "trim");
            }
        } else if style == 2 {
            // Cast stone keystone center + stepped jamb bands
            let key = [(-3.0, open_h - 0.8), (3.0, open_h - 0.8), (4.2, 48.8), (-4.2, 48.8)];
            s.mesh.extrude_xy(&key, -5.0, 3.4, "trim");
        } else {
            // Craftsman shelf corbels
            for &cx in &[-hw + 5.0, hw - 5.0] {
                let prof = [(39.0, -5.0), (49.5, -5.0), (49.5, 4.2), (45.0, 3.5), (39.0, 1.0)];
                s.mesh.extrude_yz(&prof, cx - 2.2, cx + 2.2, "trim");
            }
        }
        // Mantel top shelf
        s.mesh.box_part(-hw, hw, 48.5, 51.0, -5.0, 3.8, "trim");
        s.mesh.box_part(-hw - 0.8, hw + 0.8, 51.0, 54.0, -5.0, 5.0, "body");
        s.sym.rect(-hw, -5.0, hw, 5.0, Some(WHITE), INK, 1.2);
        s.sym.rect(-open_hw, -5.0, open_hw, 2.0, Some(TINT_GRAY), MID, 0.8);
        b.add(s);
    }

    // 11-13: Recessed Wall Niches (Arched, Rectangular, Shower)
    {
        let mut s = ItemSpec::new("hc-part-trim-niche-arch-18", "Arched Recessed Wall Niche 18\"x30\"", cat, 18.0, 30.0, 4.5, "moldings", Mount::Wall)
            .elev(42.0)
            .slots(&[("trim", "trim-white"), ("back", "paint-cream")])
            .kw(&["niche", "arched", "recessed", "alcove", "display", "wall"])
            .price(160.0, 140.0);
        // Back wall of alcove
        s.mesh.box_part(-7.5, 7.5, 2.0, 21.0, -2.25, -1.6, "back");
        // Side jambs + sill shelf
        s.mesh.box_part(-9.0, -7.2, 1.5, 21.0, -2.25, 2.0, "trim");
        s.mesh.box_part(7.2, 9.0, 1.5, 21.0, -2.25, 2.0, "trim");
        s.mesh.box_part(-9.5, 9.5, 0.0, 2.0, -2.25, 2.25, "trim");
        s.mesh.arch_ring(0.0, 21.0, 7.2, 7.2, 9.0, 9.0, 0.0, PI, 16, -2.25, 2.0, "trim");
        s.sym.sym_wall_fixture(18.0, 4.5, WHITE);
        s.sym.rect(-7.2, -1.8, 7.2, 1.2, Some(TINT_WARM), MID, 0.7);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-trim-niche-rect-24", "Rectangular Recessed Wall Niche 24\"x18\"", cat, 24.0, 18.0, 4.5, "moldings", Mount::Wall)
            .elev(48.0)
            .slots(&[("trim", "trim-white"), ("back", "paint-white"), ("shelf", "wood-oak")])
            .kw(&["niche", "recessed", "shelf", "display", "alcove", "wall"])
            .price(140.0, 120.0);
        s.mesh.box_part(-10.5, 10.5, 1.5, 16.5, -2.25, -1.6, "back");
        s.mesh.box_part(-12.0, -10.2, 1.2, 16.8, -2.25, 2.0, "trim");
        s.mesh.box_part(10.2, 12.0, 1.2, 16.8, -2.25, 2.0, "trim");
        s.mesh.box_part(-12.0, 12.0, 16.5, 18.0, -2.25, 2.0, "trim");
        s.mesh.box_part(-12.2, 12.2, 0.0, 1.6, -2.25, 2.25, "shelf");
        s.sym.sym_wall_fixture(24.0, 4.5, WHITE);
        s.sym.rect(-10.2, -1.8, 10.2, 1.2, Some(TINT_GRAY), MID, 0.7);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-trim-niche-shower-24", "Tiled Recessed Shower Niche 24\"x14\"", cat, 24.0, 14.0, 4.0, "fixtures", Mount::Wall)
            .elev(48.0)
            .slots(&[("tile", "tile-subway-white"), ("trim", "metal-brushed"), ("shelf", "glass-clear")])
            .kw(&["shower niche", "recessed", "tile", "bath", "caddy", "shelf"])
            .price(175.0, 180.0);
        s.mesh.box_part(-11.2, 11.2, 0.8, 13.2, -2.0, -1.4, "tile");
        s.mesh.box_part(-12.0, -11.2, 0.0, 14.0, -2.0, 2.0, "trim");
        s.mesh.box_part(11.2, 12.0, 0.0, 14.0, -2.0, 2.0, "trim");
        s.mesh.box_part(-11.2, 11.2, 0.0, 0.8, -2.0, 2.0, "trim");
        s.mesh.box_part(-11.2, 11.2, 13.2, 14.0, -2.0, 2.0, "trim");
        s.mesh.box_part(-11.1, 11.1, 6.8, 7.2, -1.4, 1.7, "shelf");
        s.sym.sym_wall_fixture(24.0, 4.0, TINT_COOL);
        b.add(s);
    }

    // 14: Ceiling Medallion Rosette 24"
    {
        let mut s = ItemSpec::new("hc-part-trim-medallion-24", "Ceiling Medallion Rosette 24\"", cat, 24.0, 1.75, 24.0, "moldings", Mount::Ceiling)
            .slots(&[("body", "trim-white"), ("accent", "trim-cream")])
            .kw(&["medallion", "ceiling", "rosette", "chandelier", "molding", "trim"])
            .price(95.0, 65.0);
        s.mesh.lathe(0.0, 0.0, &[
            (2.2, 0.0), (4.5, 0.1), (5.5, 0.45), (8.8, 0.6), (10.0, 0.95),
            (11.4, 1.25), (12.0, 1.75),
        ], 24, "body");
        // Radial rosette beads around middle ring
        for i in 0..12 {
            let a = TAU * (i as f64) / 12.0;
            s.mesh.frustum(7.2 * a.cos(), 7.2 * a.sin(), 0.25, 0.75, 0.9, 0.9, 0.6, 0.6, 8, 0.0, true, true, "accent");
        }
        s.sym.circle(0.0, 0.0, 12.0, Some(WHITE), INK, 1.1);
        s.sym.circle(0.0, 0.0, 7.5, None, MID, 0.7);
        s.sym.circle(0.0, 0.0, 2.2, None, LIGHT, 0.6);
        b.add(s);
    }

    // 15: Door Casing Plinth Block Pair 5"
    {
        let mut s = ItemSpec::new("hc-part-trim-plinth-pair-5", "Door Casing Plinth Block Pair 5\"", cat, 42.0, 9.0, 1.5, "moldings", Mount::Floor)
            .snap(true)
            .slots(&[("wood", "trim-white")])
            .kw(&["plinth", "block", "casing", "door trim", "baseboard", "millwork"])
            .price(44.0, 40.0);
        for &sx in &[-18.5, 18.5] {
            s.mesh.box_part(sx - 2.5, sx + 2.5, 0.0, 7.8, -0.75, 0.75, "wood");
            s.mesh.rect_frustum(sx, 0.0, 7.8, 9.0, 5.0, 1.5, 4.2, 1.1, "wood");
        }
        s.sym.rect(-21.0, -0.75, -16.0, 0.75, Some(WHITE), INK, 1.1);
        s.sym.rect(16.0, -0.75, 21.0, 0.75, Some(WHITE), INK, 1.1);
        b.add(s);
    }

    // 16: Molded Chair Rail Segment 96"
    {
        let mut s = ItemSpec::new("hc-part-trim-chair-rail-96", "Molded Chair Rail Segment 96\"", cat, 96.0, 3.5, 1.25, "moldings", Mount::Wall)
            .elev(34.0)
            .slots(&[("trim", "trim-white")])
            .kw(&["chair rail", "molding", "trim", "millwork", "wall"])
            .price(52.0, 55.0);
        let prof = [
            (0.0, -0.625), (3.5, -0.625), (3.5, 0.25), (2.7, 0.625),
            (1.9, 0.625), (1.3, 0.35), (0.6, 0.45), (0.0, 0.1),
        ];
        s.mesh.extrude_yz(&prof, -48.0, 48.0, "trim");
        s.sym.sym_wall_fixture(96.0, 1.25, WHITE);
        b.add(s);
    }
}

fn add_arch_roof_chimney(b: &mut CatalogBuilder<'_>) {
    let cat = "Structure/Roof & Chimney";

    // 1-6: Louvered Gable Vents (Octagon, Round, Half-Round, Rectangular, Triangular, Cathedral)
    // 1: Octagonal Gable Vent 22"
    {
        let mut s = ItemSpec::new("hc-part-roof-vent-oct-22", "Octagonal Louvered Gable Vent 22\"", cat, 22.0, 22.0, 2.5, "roof-trim", Mount::Wall)
            .elev(114.0)
            .slots(&[("frame", "trim-white"), ("louvers", "paint-gray")])
            .kw(&["gable vent", "octagon", "louver", "attic", "vent", "roof"])
            .price(115.0, 85.0);
        s.mesh.arch_ring(0.0, 11.0, 8.2, 8.2, 11.0, 11.0, PI / 8.0, TAU + PI / 8.0, 8, -1.25, 1.25, "frame");
        s.mesh.louver_slats(-7.4, 7.4, 3.6, 18.4, 0.0, 1.6, 0.25, 7, 32.0, "louvers");
        s.sym.sym_wall_fixture(22.0, 2.5, WHITE);
        b.add(s);
    }
    // 2: Round Gable Vent 24"
    {
        let mut s = ItemSpec::new("hc-part-roof-vent-round-24", "Round Louvered Gable Vent 24\"", cat, 24.0, 24.0, 2.5, "roof-trim", Mount::Wall)
            .elev(114.0)
            .slots(&[("frame", "trim-white"), ("louvers", "paint-gray"), ("keystones", "trim-cream")])
            .kw(&["gable vent", "round", "circle", "louver", "attic", "roof"])
            .price(130.0, 85.0);
        s.mesh.arch_ring(0.0, 12.0, 9.0, 9.0, 12.0, 12.0, 0.0, TAU, 20, -1.25, 1.25, "frame");
        for &(kx, ky) in &[(0.0, 22.6), (0.0, 1.4), (-10.6, 12.0), (10.6, 12.0)] {
            s.mesh.box_part(kx - 1.5, kx + 1.5, ky - 1.5, ky + 1.5, -1.25, 1.45, "keystones");
        }
        s.mesh.louver_slats(-8.2, 8.2, 3.8, 20.2, 0.0, 1.6, 0.25, 8, 32.0, "louvers");
        s.sym.sym_wall_fixture(24.0, 2.5, WHITE);
        b.add(s);
    }
    // 3: Half-Round Arch Gable Vent 36"
    {
        let mut s = ItemSpec::new("hc-part-roof-vent-half-36", "Half-Round Arch Gable Vent 36\"", cat, 36.0, 18.0, 2.5, "roof-trim", Mount::Wall)
            .elev(116.0)
            .slots(&[("frame", "trim-white"), ("louvers", "paint-gray")])
            .kw(&["gable vent", "half round", "arch", "louver", "attic"])
            .price(145.0, 95.0);
        s.mesh.box_part(-18.0, 18.0, 0.0, 2.4, -1.25, 1.25, "frame");
        s.mesh.arch_ring(0.0, 2.0, 13.5, 13.5, 16.0, 16.0, 0.0, PI, 16, -1.25, 1.25, "frame");
        s.mesh.louver_slats(-12.5, 12.5, 2.6, 14.5, 0.0, 1.5, 0.25, 6, 32.0, "louvers");
        s.sym.sym_wall_fixture(36.0, 2.5, WHITE);
        b.add(s);
    }
    // 4: Rectangular Louvered Gable Vent 18"x24"
    {
        let mut s = ItemSpec::new("hc-part-roof-vent-rect-18", "Rectangular Louvered Gable Vent 18\"x24\"", cat, 18.0, 24.0, 2.5, "roof-trim", Mount::Wall)
            .elev(112.0)
            .slots(&[("frame", "trim-white"), ("louvers", "paint-gray")])
            .kw(&["gable vent", "rectangular", "louver", "attic", "vent"])
            .price(95.0, 75.0);
        s.mesh.box_part(-9.0, -6.8, 0.0, 24.0, -1.25, 1.25, "frame");
        s.mesh.box_part(6.8, 9.0, 0.0, 24.0, -1.25, 1.25, "frame");
        s.mesh.box_part(-9.0, 9.0, 0.0, 2.2, -1.25, 1.25, "frame");
        s.mesh.box_part(-9.0, 9.0, 21.8, 24.0, -1.25, 1.25, "frame");
        s.mesh.louver_slats(-6.8, 6.8, 2.4, 21.6, 0.0, 1.6, 0.25, 9, 34.0, "louvers");
        s.sym.sym_slatted(18.0, 2.5, 5, WHITE);
        b.add(s);
    }
    // 5: Triangular Peak Gable Vent 48"x24"
    {
        let mut s = ItemSpec::new("hc-part-roof-vent-tri-48", "Triangular Peak Gable Vent 48\"x24\"", cat, 48.0, 24.0, 2.5, "roof-trim", Mount::Wall)
            .elev(118.0)
            .slots(&[("frame", "trim-white"), ("louvers", "paint-gray")])
            .kw(&["gable vent", "triangle", "peak", "louver", "attic"])
            .price(155.0, 95.0);
        s.mesh.box_part(-24.0, 24.0, 0.0, 2.4, -1.25, 1.25, "frame");
        let lside = [(-24.0, 0.0), (0.0, 24.0), (0.0, 20.8), (-19.2, 2.4)];
        let rside: Vec<(f64, f64)> = lside.iter().map(|&(x, y)| (-x, y)).collect();
        s.mesh.extrude_xy(&lside, -1.25, 1.25, "frame");
        s.mesh.extrude_xy(&rside, -1.25, 1.25, "frame");
        // Tapered stepped horizontal slats inside triangle
        for i in 0..6 {
            let y = 3.6 + (i as f64) * 2.6;
            let hw = (1.0 - y / 22.0) * 19.0;
            if hw > 2.5 {
                s.mesh.louver_slats(-hw, hw, y - 0.8, y + 0.8, 0.0, 1.4, 0.24, 1, 32.0, "louvers");
            }
        }
        s.sym.sym_wall_fixture(48.0, 2.5, WHITE);
        b.add(s);
    }
    // 6: Cathedral Arch Gable Vent 20"x30"
    {
        let mut s = ItemSpec::new("hc-part-roof-vent-cathedral-20", "Cathedral Arch Gable Vent 20\"x30\"", cat, 20.0, 30.0, 2.5, "roof-trim", Mount::Wall)
            .elev(112.0)
            .slots(&[("frame", "trim-white"), ("louvers", "paint-gray")])
            .kw(&["gable vent", "cathedral", "arch", "louver", "attic"])
            .price(135.0, 90.0);
        s.mesh.box_part(-10.0, -7.8, 0.0, 20.0, -1.25, 1.25, "frame");
        s.mesh.box_part(7.8, 10.0, 0.0, 20.0, -1.25, 1.25, "frame");
        s.mesh.box_part(-10.0, 10.0, 0.0, 2.2, -1.25, 1.25, "frame");
        s.mesh.arch_ring(0.0, 20.0, 7.8, 7.8, 10.0, 10.0, 0.0, PI, 14, -1.25, 1.25, "frame");
        s.mesh.louver_slats(-7.6, 7.6, 2.4, 20.0, 0.0, 1.5, 0.25, 8, 32.0, "louvers");
        s.mesh.louver_slats(-5.5, 5.5, 20.5, 26.5, 0.0, 1.4, 0.25, 3, 32.0, "louvers");
        s.sym.sym_wall_fixture(20.0, 2.5, WHITE);
        b.add(s);
    }

    // 7-8: Roof Cupolas (Louvered 24" & Windowed Pagoda 30")
    {
        let mut s = ItemSpec::new("hc-part-roof-cupola-louver-24", "Louvered Copper-Roof Cupola 24\"", cat, 26.0, 40.0, 26.0, "roof-trim", Mount::Floor)
            .slots(&[("body", "trim-white"), ("louvers", "paint-gray"), ("roof", "metal-copper")])
            .kw(&["cupola", "roof", "louvered", "copper", "barn", "garage"])
            .price(680.0, 320.0);
        s.mesh.box_part(-12.0, 12.0, 0.0, 11.0, -12.0, 12.0, "body");
        s.mesh.box_part(-12.6, 12.6, 11.0, 12.8, -12.6, 12.6, "body");
        // Corner posts + louvered mid section
        for &(cx, cz) in &[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            s.mesh.box_part(cx * 8.5, cx * 11.0, 12.8, 25.0, cz * 8.5, cz * 11.0, "body");
        }
        s.mesh.box_part(-9.5, 9.5, 13.0, 24.5, -9.5, 9.5, "louvers");
        s.mesh.louver_slats(-8.4, 8.4, 13.5, 24.0, 10.2, 1.3, 0.25, 5, 30.0, "body");
        s.mesh.louver_slats(-8.4, 8.4, 13.5, 24.0, -10.2, 1.3, 0.25, 5, -30.0, "body");
        // Overhanging cornice & hipped copper pyramid roof + finial
        s.mesh.box_part(-13.0, 13.0, 25.0, 27.2, -13.0, 13.0, "body");
        s.mesh.rect_frustum(0.0, 0.0, 27.2, 36.5, 26.0, 26.0, 1.2, 1.2, "roof");
        s.mesh.lathe(0.0, 0.0, &[(0.8, 36.5), (1.4, 38.0), (0.2, 40.0)], 10, "roof");
        s.sym.sym_square_post(26.0, 26.0);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-roof-cupola-window-30", "Windowed Pagoda Roof Cupola 30\"", cat, 32.0, 48.0, 32.0, "roof-trim", Mount::Floor)
            .slots(&[("body", "trim-white"), ("glass", "glass-clear"), ("roof", "metal-copper")])
            .kw(&["cupola", "windowed", "pagoda", "copper", "roof", "lantern"])
            .price(920.0, 380.0);
        s.mesh.box_part(-14.5, 14.5, 0.0, 12.0, -14.5, 14.5, "body");
        s.mesh.box_part(-15.2, 15.2, 12.0, 14.0, -15.2, 15.2, "body");
        for &(cx, cz) in &[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            s.mesh.box_part(cx * 10.5, cx * 13.5, 14.0, 29.0, cz * 10.5, cz * 13.5, "body");
        }
        s.mesh.box_part(-11.5, 11.5, 14.5, 28.5, -11.5, 11.5, "glass");
        // Muntin bars
        s.mesh.box_part(-0.5, 0.5, 14.0, 29.0, -12.2, 12.2, "body");
        s.mesh.box_part(-12.2, 12.2, 14.0, 29.0, -0.5, 0.5, "body");
        s.mesh.box_part(-16.0, 16.0, 29.0, 31.2, -16.0, 16.0, "body");
        // Pagoda 2-stage flared copper roof
        s.mesh.rect_frustum(0.0, 0.0, 31.2, 36.5, 32.0, 32.0, 16.0, 16.0, "roof");
        s.mesh.rect_frustum(0.0, 0.0, 36.5, 44.0, 16.0, 16.0, 1.2, 1.2, "roof");
        s.mesh.lathe(0.0, 0.0, &[(0.8, 44.0), (1.5, 45.8), (0.2, 48.0)], 10, "roof");
        s.sym.sym_square_post(32.0, 32.0);
        b.add(s);
    }

    // 9-11: Chimney Caps & Shrouds
    {
        let mut s = ItemSpec::new("hc-part-roof-chimney-cap-hip", "Hipped Copper Chimney Cap 24\"", cat, 24.0, 14.0, 24.0, "roof-trim", Mount::Floor)
            .slots(&[("cap", "metal-copper"), ("screen", "metal-black")])
            .kw(&["chimney cap", "copper", "hipped", "flue", "roof", "spark"])
            .price(340.0, 160.0);
        s.mesh.box_part(-10.5, 10.5, 0.0, 2.0, -10.5, 10.5, "cap");
        for &(cx, cz) in &[(-9.5, -9.5), (9.5, -9.5), (9.5, 9.5), (-9.5, 9.5)] {
            s.mesh.box_part(cx - 0.6, cx + 0.6, 2.0, 9.5, cz - 0.6, cz + 0.6, "cap");
        }
        // Spark arrestor screen rails
        for &y in &[4.5, 7.0] {
            s.mesh.box_part(-9.4, 9.4, y - 0.2, y + 0.2, -9.4, -9.0, "screen");
            s.mesh.box_part(-9.4, 9.4, y - 0.2, y + 0.2, 9.0, 9.4, "screen");
            s.mesh.box_part(-9.4, -9.0, y - 0.2, y + 0.2, -9.4, 9.4, "screen");
            s.mesh.box_part(9.0, 9.4, y - 0.2, y + 0.2, -9.4, 9.4, "screen");
        }
        s.mesh.rect_frustum(0.0, 0.0, 9.5, 14.0, 24.0, 24.0, 1.5, 1.5, "cap");
        s.sym.sym_square_post(24.0, 24.0);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-roof-chimney-cap-rect", "Galvanized Chimney Spark Arrestor 18\"x30\"", cat, 30.0, 13.0, 18.0, "roof-trim", Mount::Floor)
            .slots(&[("metal", "metal-galvanized"), ("screen", "metal-gunmetal")])
            .kw(&["chimney cap", "spark arrestor", "galvanized", "flue", "roof"])
            .price(185.0, 130.0);
        s.mesh.box_part(-13.5, 13.5, 0.0, 1.8, -7.5, 7.5, "metal");
        for &(cx, cz) in &[(-12.5, -6.5), (12.5, -6.5), (12.5, 6.5), (-12.5, 6.5)] {
            s.mesh.box_part(cx - 0.5, cx + 0.5, 1.8, 9.0, cz - 0.5, cz + 0.5, "metal");
        }
        s.mesh.box_part(-12.2, 12.2, 3.0, 8.2, -6.2, 6.2, "screen");
        s.mesh.rect_frustum(0.0, 0.0, 9.0, 13.0, 30.0, 18.0, 14.0, 2.0, "metal");
        s.sym.sym_box_detail(30.0, 18.0, TINT_GRAY);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-roof-chimney-shroud", "Architectural Chimney Chase Shroud 36\"x24\"", cat, 36.0, 22.0, 24.0, "roof-trim", Mount::Floor)
            .slots(&[("shroud", "metal-black"), ("inner", "metal-gunmetal")])
            .kw(&["chimney shroud", "chase cover", "modern", "roof", "flue"])
            .price(460.0, 220.0);
        s.mesh.box_part(-18.0, 18.0, 0.0, 2.5, -12.0, 12.0, "shroud");
        s.mesh.rect_frustum(0.0, 0.0, 2.5, 18.0, 32.0, 20.0, 24.0, 14.0, "shroud");
        s.mesh.box_part(-10.0, 10.0, 10.0, 19.5, -5.5, 5.5, "inner");
        s.mesh.box_part(-14.5, 14.5, 19.5, 22.0, -9.0, 9.0, "shroud");
        s.sym.sym_box_detail(36.0, 24.0, TINT_GRAY);
        b.add(s);
    }

    // 12-13: Terracotta Chimney Pots (Octagonal & Round)
    {
        let mut s = ItemSpec::new("hc-part-roof-chimney-pot-oct", "Octagonal Terracotta Chimney Pot 14\"", cat, 14.0, 26.0, 14.0, "roof-trim", Mount::Floor)
            .slots(&[("clay", "tile-terracotta")])
            .kw(&["chimney pot", "terracotta", "clay", "octagonal", "roof", "flue"])
            .price(260.0, 140.0);
        s.mesh.frustum(0.0, 0.0, 0.0, 4.0, 7.0, 7.0, 6.8, 6.8, 8, PI / 8.0, true, true, "clay");
        s.mesh.frustum(0.0, 0.0, 4.0, 20.0, 6.2, 6.2, 5.2, 5.2, 8, PI / 8.0, true, true, "clay");
        s.mesh.frustum(0.0, 0.0, 20.0, 23.0, 5.4, 5.4, 6.4, 6.4, 8, PI / 8.0, true, true, "clay");
        s.mesh.frustum(0.0, 0.0, 23.0, 26.0, 6.4, 6.4, 5.8, 5.8, 8, PI / 8.0, true, true, "clay");
        s.sym.sym_round_col(14.0, 14.0, false);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-roof-chimney-pot-round", "Round Crown Terracotta Chimney Pot 12\"", cat, 12.0, 24.0, 12.0, "roof-trim", Mount::Floor)
            .slots(&[("clay", "tile-terracotta")])
            .kw(&["chimney pot", "terracotta", "round", "clay", "flue", "roof"])
            .price(230.0, 130.0);
        s.mesh.lathe(0.0, 0.0, &[
            (6.0, 0.0), (6.0, 3.0), (5.3, 4.2), (4.6, 17.0),
            (5.5, 19.0), (5.2, 20.5), (5.8, 22.5), (5.4, 24.0),
        ], 16, "clay");
        s.sym.sym_round_col(12.0, 12.0, false);
        b.add(s);
    }

    // 14: Whirlybird Roof Turbine Vent 14"
    {
        let mut s = ItemSpec::new("hc-part-roof-turbine-14", "Roof Turbine Attic Vent 14\"", cat, 18.0, 18.0, 18.0, "roof-trim", Mount::Floor)
            .slots(&[("metal", "metal-aluminum"), ("vanes", "metal-galvanized")])
            .kw(&["turbine", "whirlybird", "roof vent", "attic", "ventilation"])
            .price(85.0, 110.0);
        s.mesh.box_part(-9.0, 9.0, 0.0, 0.5, -9.0, 9.0, "metal");
        s.mesh.frustum(0.0, 0.0, 0.5, 6.5, 6.2, 6.2, 6.0, 6.0, 14, 0.0, true, true, "metal");
        s.mesh.lathe(0.0, 0.0, &[
            (6.0, 6.5), (8.2, 9.5), (8.6, 12.5), (7.6, 15.5), (5.0, 17.5), (0.0, 18.0),
        ], 14, "vanes");
        s.sym.rect(-9.0, -9.0, 9.0, 9.0, Some(WHITE), MID, 0.8);
        s.sym.circle(0.0, 0.0, 8.2, Some(TINT_GRAY), INK, 1.1);
        b.add(s);
    }

    // 15: Low-Profile Roof Box Vent 12"
    {
        let mut s = ItemSpec::new("hc-part-roof-box-vent-12", "Low-Profile Roof Box Vent 12\"", cat, 16.0, 5.5, 16.0, "roof-trim", Mount::Floor)
            .slots(&[("hood", "roof-metal-black"), ("flange", "metal-black")])
            .kw(&["roof vent", "box vent", "slant back", "turtle vent", "attic"])
            .price(38.0, 85.0);
        s.mesh.box_part(-8.0, 8.0, 0.0, 0.4, -8.0, 8.0, "flange");
        let prof = [(0.4, -5.5), (5.5, -4.0), (4.2, 5.5), (0.4, 5.5)];
        s.mesh.extrude_yz(&prof, -6.0, 6.0, "hood");
        s.sym.sym_box_detail(16.0, 16.0, TINT_GRAY);
        b.add(s);
    }

    // 16: Shingle-Over Ridge Vent Section 48"
    {
        let mut s = ItemSpec::new("hc-part-roof-ridge-vent-48", "Roof Ridge Vent Section 48\"", cat, 48.0, 2.2, 12.0, "roof-trim", Mount::Floor)
            .slots(&[("vent", "plastic-black"), ("cap", "roof-shingle-charcoal")])
            .kw(&["ridge vent", "roof", "attic", "ventilation", "shingle"])
            .price(28.0, 45.0);
        let base = [(0.0, -6.0), (1.3, -4.5), (1.8, 0.0), (1.3, 4.5), (0.0, 6.0)];
        s.mesh.extrude_yz(&base, -24.0, 24.0, "vent");
        let cap = [(1.1, -5.2), (2.2, 0.0), (1.1, 5.2), (0.8, 5.2), (1.8, 0.0), (0.8, -5.2)];
        s.mesh.extrude_yz(&cap, -24.0, 24.0, "cap");
        s.sym.rect(-24.0, -6.0, 24.0, 6.0, Some(TINT_GRAY), INK, 1.0);
        s.sym.line(-24.0, 0.0, 24.0, 0.0, INK, 1.2);
        b.add(s);
    }

    // 17: Copper Downspout Leader Head 12"
    {
        let mut s = ItemSpec::new("hc-part-roof-leader-head-12", "Copper Downspout Leader Head 12\"", cat, 12.0, 14.0, 8.0, "roof-trim", Mount::Wall)
            .elev(96.0)
            .slots(&[("copper", "metal-copper")])
            .kw(&["leader head", "conductor head", "gutter", "downspout", "copper", "scupper"])
            .price(185.0, 95.0);
        s.mesh.box_part(-6.0, 6.0, 12.2, 14.0, -4.0, 4.0, "copper");
        s.mesh.box_part(-5.2, 5.2, 5.5, 12.2, -4.0, 3.3, "copper");
        s.mesh.rect_frustum(0.0, -0.5, 1.8, 5.5, 10.4, 7.2, 4.0, 3.6, "copper");
        s.mesh.box_part(-1.8, 1.8, 0.0, 1.8, -2.2, 1.2, "copper");
        s.sym.sym_wall_fixture(12.0, 8.0, TINT_WARM);
        b.add(s);
    }

    // 18: Concrete Downspout Splash Block 24"
    {
        let mut s = ItemSpec::new("hc-part-roof-splash-block-24", "Concrete Downspout Splash Block 24\"", cat, 12.0, 3.2, 24.0, "site", Mount::Floor)
            .slots(&[("concrete", "concrete-broom")])
            .kw(&["splash block", "downspout", "drainage", "gutter", "concrete"])
            .price(24.0, 20.0);
        s.mesh.box_part(-6.0, 6.0, 0.0, 1.2, -12.0, 12.0, "concrete");
        let side = [(1.2, -12.0), (3.2, -12.0), (1.6, 12.0), (1.2, 12.0)];
        s.mesh.extrude_yz(&side, -6.0, -4.6, "concrete");
        s.mesh.extrude_yz(&side, 4.6, 6.0, "concrete");
        s.mesh.box_part(-4.6, 4.6, 1.2, 3.0, -12.0, -10.5, "concrete");
        s.sym.sym_box_detail(12.0, 24.0, TINT_GRAY);
        b.add(s);
    }
}

fn add_arch_entry_porch(b: &mut CatalogBuilder<'_>) {
    let cat = "Structure/Entry & Porch";

    // 1: Peaked Colonial Door Pediment 48"
    {
        let mut s = ItemSpec::new("hc-part-entry-pediment-peak-48", "Peaked Colonial Door Pediment 48\"", cat, 48.0, 18.0, 5.5, "moldings", Mount::Wall)
            .elev(82.0)
            .slots(&[("trim", "trim-white"), ("field", "paint-white")])
            .kw(&["pediment", "door header", "colonial", "peaked", "entry", "trim"])
            .price(220.0, 140.0);
        s.mesh.box_part(-23.0, 23.0, 0.0, 4.5, -2.75, 1.2, "trim");
        let tymp = [(-22.0, 4.5), (22.0, 4.5), (0.0, 16.0)];
        s.mesh.extrude_xy(&tymp, -2.75, 0.8, "field");
        let lrake = [(-24.0, 4.5), (0.0, 18.0), (0.0, 15.2), (-20.0, 4.5)];
        let rrake: Vec<(f64, f64)> = lrake.iter().map(|&(x, y)| (-x, y)).collect();
        s.mesh.extrude_xy(&lrake, -2.75, 2.75, "trim");
        s.mesh.extrude_xy(&rrake, -2.75, 2.75, "trim");
        s.sym.sym_wall_fixture(48.0, 5.5, WHITE);
        b.add(s);
    }

    // 2: Broken Swan-Neck Door Pediment 48"
    {
        let mut s = ItemSpec::new("hc-part-entry-pediment-swan-48", "Broken Swan-Neck Door Pediment 48\"", cat, 48.0, 22.0, 5.5, "moldings", Mount::Wall)
            .elev(82.0)
            .slots(&[("trim", "trim-white"), ("urn", "trim-cream")])
            .kw(&["pediment", "swan neck", "georgian", "door header", "urn", "entry"])
            .price(310.0, 160.0);
        s.mesh.box_part(-23.5, 23.5, 0.0, 5.2, -2.75, 1.8, "trim");
        let lscroll = [
            (-24.0, 5.2), (-16.0, 11.0), (-8.5, 15.5), (-4.0, 17.5),
            (-4.0, 14.5), (-9.0, 12.2), (-16.0, 7.5), (-20.5, 5.2),
        ];
        let rscroll: Vec<(f64, f64)> = lscroll.iter().map(|&(x, y)| (-x, y)).collect();
        s.mesh.extrude_xy(&lscroll, -2.75, 2.75, "trim");
        s.mesh.extrude_xy(&rscroll, -2.75, 2.75, "trim");
        // Turned center urn finial
        s.mesh.box_part(-2.6, 2.6, 5.2, 8.8, -2.2, 1.8, "urn");
        s.mesh.lathe(0.0, 0.0, &[
            (1.6, 8.8), (1.0, 10.5), (2.4, 13.5), (2.6, 16.0), (1.2, 18.2), (1.8, 19.5), (0.3, 22.0),
        ], 12, "urn");
        s.sym.sym_wall_fixture(48.0, 5.5, WHITE);
        b.add(s);
    }

    // 3: Segmental Arch Door Pediment 48"
    {
        let mut s = ItemSpec::new("hc-part-entry-pediment-arch-48", "Segmental Arch Door Pediment 48\"", cat, 48.0, 14.0, 5.5, "moldings", Mount::Wall)
            .elev(82.0)
            .slots(&[("trim", "trim-white"), ("field", "trim-cream")])
            .kw(&["pediment", "arch", "segmental", "door header", "entry"])
            .price(240.0, 140.0);
        s.mesh.box_part(-24.0, 24.0, 0.0, 4.8, -2.75, 1.6, "trim");
        s.mesh.arch_ring(0.0, -22.0, 31.0, 31.0, 36.0, 36.0, 0.90, PI - 0.90, 16, -2.75, 2.75, "trim");
        s.mesh.arch_ring(0.0, -22.0, 28.0, 28.0, 31.0, 31.0, 0.90, PI - 0.90, 16, -2.75, 1.0, "field");
        s.sym.sym_wall_fixture(48.0, 5.5, WHITE);
        b.add(s);
    }

    // 4: Flat Dentil Door Header 44"
    {
        let mut s = ItemSpec::new("hc-part-entry-pediment-dentil-44", "Flat Dentil Door Header 44\"", cat, 44.0, 9.5, 4.5, "moldings", Mount::Wall)
            .elev(82.0)
            .slots(&[("trim", "trim-white"), ("dentils", "trim-cream")])
            .kw(&["header", "crosshead", "dentil", "door trim", "entablature"])
            .price(145.0, 95.0);
        s.mesh.box_part(-20.5, 20.5, 0.0, 6.8, -2.25, 0.8, "trim");
        s.mesh.box_part(-22.0, 22.0, 7.2, 9.5, -2.25, 2.25, "trim");
        for i in 0..15 {
            let x = -19.0 + (i as f64) * 2.71;
            s.mesh.box_part(x - 0.7, x + 0.7, 5.4, 7.2, 0.8, 1.7, "dentils");
        }
        s.sym.sym_wall_fixture(44.0, 4.5, WHITE);
        b.add(s);
    }

    // 5: Standing-Seam Metal Entry Canopy 60"
    {
        let mut s = ItemSpec::new("hc-part-entry-canopy-shed-60", "Standing-Seam Metal Entry Canopy 60\"", cat, 60.0, 20.0, 36.0, "objects", Mount::Wall)
            .elev(82.0)
            .slots(&[("roof", "roof-metal-black"), ("frame", "metal-black"), ("soffit", "wood-cedar")])
            .kw(&["canopy", "awning", "entry", "porch", "standing seam", "overhang"])
            .price(690.0, 280.0);
        let roof_prof = [(19.5, -18.0), (20.0, -18.0), (12.0, 18.0), (10.5, 18.0), (17.5, -18.0)];
        s.mesh.extrude_yz(&roof_prof, -30.0, 30.0, "roof");
        // Standing seam ribs
        for i in 0..6 {
            let rx = -27.5 + (i as f64) * 11.0;
            let rib = [(19.6, -18.0), (20.8, -18.0), (12.8, 18.0), (11.8, 18.0)];
            s.mesh.extrude_yz(&rib, rx - 0.4, rx + 0.4, "roof");
        }
        // Soffit underside + side steel brackets
        let sof = [(17.5, -18.0), (10.5, 18.0), (9.6, 18.0), (16.5, -18.0)];
        s.mesh.extrude_yz(&sof, -29.0, 29.0, "soffit");
        for &bx in &[-27.0, 27.0] {
            s.mesh.cyl_seg([bx, 0.0, -17.0], [bx, 11.5, 13.0], 0.7, 0.7, 6, true, true, "frame");
            s.mesh.box_part(bx - 1.2, bx + 1.2, 0.0, 18.0, -18.0, -16.8, "frame");
        }
        s.sym.sym_slatted(60.0, 36.0, 6, TINT_GRAY);
        b.add(s);
    }

    // 6: Bracketed Timber Gable Entry Portico 72"
    {
        let mut s = ItemSpec::new("hc-part-entry-canopy-gable-72", "Bracketed Timber Gable Portico 72\"", cat, 72.0, 34.0, 42.0, "objects", Mount::Wall)
            .elev(80.0)
            .slots(&[("timber", "wood-cedar"), ("roof", "roof-shingle-charcoal"), ("trim", "trim-white")])
            .kw(&["portico", "canopy", "gable", "entry", "porch", "overhang"])
            .price(1250.0, 480.0);
        // Gable roof slopes
        let lroof = [(-36.0, 14.0), (0.0, 34.0), (0.0, 30.5), (-34.0, 12.0)];
        let rroof: Vec<(f64, f64)> = lroof.iter().map(|&(x, y)| (-x, y)).collect();
        s.mesh.extrude_xy(&lroof, -21.0, 21.0, "roof");
        s.mesh.extrude_xy(&rroof, -21.0, 21.0, "roof");
        // Tie beam & decorative gable king post
        s.mesh.box_part(-32.0, 32.0, 11.0, 15.5, 16.0, 20.5, "timber");
        s.mesh.box_part(-2.2, 2.2, 15.5, 31.0, 16.5, 20.0, "timber");
        // Wall ledger + twin heavy knee braces
        s.mesh.box_part(-33.0, 33.0, 11.0, 15.5, -21.0, -17.5, "trim");
        for &bx in &[-28.0, 28.0] {
            s.mesh.box_part(bx - 2.2, bx + 2.2, 0.0, 15.0, -21.0, -17.5, "timber");
            s.mesh.box_part(bx - 2.2, bx + 2.2, 11.0, 15.0, -21.0, 18.0, "timber");
            let brace = [(1.5, -17.5), (5.5, -17.5), (11.5, 13.0), (11.5, 16.5)];
            s.mesh.extrude_yz(&brace, bx - 1.8, bx + 1.8, "timber");
        }
        s.sym.rect(-36.0, -21.0, 36.0, 21.0, Some(TINT_WARM), INK, 1.2);
        s.sym.line(0.0, -21.0, 0.0, 21.0, INK, 1.0);
        b.add(s);
    }

    // 7: Modern Glass & Steel Entry Awning 60"
    {
        let mut s = ItemSpec::new("hc-part-entry-canopy-glass-60", "Modern Glass & Steel Entry Awning 60\"", cat, 60.0, 24.0, 36.0, "objects", Mount::Wall)
            .elev(84.0)
            .slots(&[("glass", "glass-clear"), ("steel", "metal-stainless")])
            .kw(&["canopy", "glass", "modern", "awning", "entry", "stainless"])
            .price(890.0, 340.0);
        s.mesh.box_part(-30.0, 30.0, 2.0, 2.75, -18.0, 18.0, "glass");
        s.mesh.box_part(-30.0, 30.0, 1.2, 3.2, -18.0, -16.2, "steel");
        for &bx in &[-22.0, 22.0] {
            s.mesh.cyl_seg([bx, 2.5, 12.0], [bx, 22.0, -17.5], 0.4, 0.4, 8, true, true, "steel");
            s.mesh.frustum(bx, -17.5, 20.8, 23.2, 1.4, 0.6, 1.4, 0.6, 10, 0.0, true, true, "steel");
            s.mesh.box_part(bx - 1.2, bx + 1.2, 1.6, 3.1, 10.5, 13.5, "steel");
        }
        s.sym.rect(-30.0, -18.0, 30.0, 18.0, Some(TINT_COOL), INK, 1.1);
        s.sym.line(-22.0, -18.0, -22.0, 12.0, MID, 0.8);
        s.sym.line(22.0, -18.0, 22.0, 12.0, MID, 0.8);
        b.add(s);
    }

    // 8-9: House Address Plaques (Horizontal & Vertical)
    {
        let mut s = ItemSpec::new("hc-part-entry-address-horiz", "Modern Horizontal Address Plaque 16\"", cat, 16.0, 6.0, 1.2, "objects", Mount::Wall)
            .elev(66.0)
            .slots(&[("plate", "metal-black"), ("digits", "metal-brushed")])
            .kw(&["address", "house numbers", "plaque", "sign", "entry", "modern"])
            .price(85.0, 35.0);
        s.mesh.box_part(-8.0, 8.0, 0.0, 6.0, -0.6, 0.15, "plate");
        for &dx in &[-5.0, -1.7, 1.7, 5.0] {
            s.mesh.box_part(dx - 0.9, dx + 0.9, 1.3, 4.7, 0.15, 0.6, "digits");
        }
        s.sym.sym_wall_fixture(16.0, 1.2, TINT_GRAY);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-entry-address-vert", "Vertical Architectural Address Plaque 6\"x18\"", cat, 6.0, 18.0, 1.5, "objects", Mount::Wall)
            .elev(56.0)
            .slots(&[("base", "wood-cedar"), ("digits", "metal-black")])
            .kw(&["address", "vertical", "house numbers", "plaque", "modern", "entry"])
            .price(95.0, 35.0);
        s.mesh.box_part(-3.0, 3.0, 0.0, 18.0, -0.75, 0.25, "base");
        for &dy in &[3.0, 7.0, 11.0, 15.0] {
            s.mesh.box_part(-1.4, 1.4, dy - 1.2, dy + 1.2, 0.25, 0.75, "digits");
        }
        s.sym.sym_wall_fixture(6.0, 1.5, TINT_WARM);
        b.add(s);
    }

    // 10-12: Mailboxes & Parcel Lockbox
    {
        let mut s = ItemSpec::new("hc-part-entry-mailbox-wall", "Wall-Mount Architectural Mailbox 14\"", cat, 14.0, 11.0, 4.5, "objects", Mount::Wall)
            .elev(50.0)
            .slots(&[("body", "metal-black"), ("accent", "metal-brass")])
            .kw(&["mailbox", "wall", "entry", "porch", "post", "modern"])
            .price(110.0, 40.0);
        s.mesh.box_part(-7.0, 7.0, 0.0, 9.2, -2.25, 1.8, "body");
        let lid = [(9.2, -2.25), (11.0, -2.25), (9.8, 2.25), (8.9, 2.25)];
        s.mesh.extrude_yz(&lid, -7.2, 7.2, "body");
        s.mesh.box_part(-3.5, 3.5, 4.2, 5.2, 1.8, 2.1, "accent");
        s.sym.sym_wall_fixture(14.0, 4.5, TINT_GRAY);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-entry-mailbox-post", "Curbside Post Mailbox 10\"x52\"", cat, 10.0, 52.0, 22.0, "site", Mount::Floor)
            .slots(&[("post", "wood-cedar"), ("box", "metal-black"), ("flag", "paint-red")])
            .kw(&["mailbox", "curbside", "post", "exterior", "driveway", "entry"])
            .price(185.0, 110.0);
        s.mesh.box_part(-2.0, 2.0, 0.0, 44.0, -9.0, -5.0, "post");
        s.mesh.box_part(-2.0, 2.0, 38.0, 41.5, -9.0, 9.0, "post");
        let brace = [(28.0, -5.0), (31.0, -5.0), (38.0, 3.0), (38.0, 6.0)];
        s.mesh.extrude_yz(&brace, -1.6, 1.6, "post");
        // Arched mailbox body
        s.mesh.box_part(-4.5, 4.5, 41.5, 47.0, -9.5, 10.5, "box");
        s.mesh.cyl_seg([0.0, 47.0, -9.5], [0.0, 47.0, 10.5], 4.5, 4.5, 12, true, true, "box");
        // Red flag on side
        s.mesh.box_part(4.5, 4.9, 44.0, 50.5, 4.0, 5.0, "flag");
        s.mesh.box_part(4.5, 4.9, 48.5, 50.5, 5.0, 7.5, "flag");
        s.sym.rect(-4.5, -10.0, 4.5, 11.0, Some(TINT_GRAY), INK, 1.1);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-entry-parcel-box", "Porch Parcel Delivery Lockbox 18\"", cat, 18.0, 36.0, 16.0, "objects", Mount::Floor)
            .snap(true)
            .slots(&[("body", "metal-gunmetal"), ("door", "metal-black"), ("trim", "metal-brushed")])
            .kw(&["parcel", "package", "delivery", "drop box", "porch", "lockbox"])
            .price(340.0, 85.0);
        s.mesh.box_part(-9.0, 9.0, 0.0, 34.0, -8.0, 7.5, "body");
        let top = [(34.0, -8.0), (36.0, -8.0), (34.4, 8.0), (33.5, 8.0)];
        s.mesh.extrude_yz(&top, -9.3, 9.3, "door");
        // Upper drop chute flap + lower locked door
        s.mesh.box_part(-7.5, 7.5, 24.5, 31.5, 7.5, 8.0, "door");
        s.mesh.box_part(-7.5, 7.5, 3.0, 21.5, 7.5, 7.9, "door");
        s.mesh.box_part(-3.0, 3.0, 29.8, 30.6, 8.0, 8.4, "trim");
        s.sym.sym_box_detail(18.0, 16.0, TINT_GRAY);
        b.add(s);
    }

    // 13: Extruded Door Threshold Sill 36"
    {
        let mut s = ItemSpec::new("hc-part-entry-threshold-36", "Extruded Door Threshold Sill 36\"", cat, 36.0, 1.25, 5.5, "objects", Mount::Floor)
            .slots(&[("metal", "metal-bronze"), ("cap", "wood-oak")])
            .kw(&["threshold", "sill", "door", "transition", "weatherstrip"])
            .price(48.0, 45.0);
        let prof = [(0.0, -2.75), (1.1, -2.75), (1.1, -0.5), (0.65, 2.75), (0.0, 2.75)];
        s.mesh.extrude_yz(&prof, -18.0, 18.0, "metal");
        s.mesh.box_part(-18.0, 18.0, 0.9, 1.25, -2.5, -0.4, "cap");
        s.sym.sym_box_detail(36.0, 5.5, TINT_WARM);
        b.add(s);
    }

    // 14: Porch Skirt Diagonal Lattice Panel 48"x24"
    {
        let mut s = ItemSpec::new("hc-part-entry-lattice-48", "Porch Skirt Diagonal Lattice Panel 48\"", cat, 48.0, 24.0, 2.0, "objects", Mount::Floor)
            .slots(&[("frame", "trim-white"), ("lattice", "paint-white")])
            .kw(&["lattice", "porch skirt", "deck skirting", "privacy", "panel"])
            .price(95.0, 75.0);
        s.mesh.box_part(-24.0, 24.0, 0.0, 2.0, -1.0, 1.0, "frame");
        s.mesh.box_part(-24.0, 24.0, 22.0, 24.0, -1.0, 1.0, "frame");
        s.mesh.box_part(-24.0, -22.0, 2.0, 22.0, -1.0, 1.0, "frame");
        s.mesh.box_part(22.0, 24.0, 2.0, 22.0, -1.0, 1.0, "frame");
        // Crisscross diagonal lattice strips
        for i in -3..=3 {
            let x0 = (i as f64) * 6.5;
            let a1 = [((x0 - 10.0).max(-22.0)), 2.0, 0.15];
            let b1 = [((x0 + 10.0).min(22.0)), 22.0, 0.15];
            s.mesh.cyl_seg(a1, b1, 0.45, 0.45, 4, true, true, "lattice");
            let a2 = [((x0 + 10.0).min(22.0)), 2.0, -0.15];
            let b2 = [((x0 - 10.0).max(-22.0)), 22.0, -0.15];
            s.mesh.cyl_seg(a2, b2, 0.45, 0.45, 4, true, true, "lattice");
        }
        s.sym.sym_slatted(48.0, 2.0, 6, WHITE);
        b.add(s);
    }

    // 15: Exterior Corner Quoin Block Stack 12"x48"
    {
        let mut s = ItemSpec::new("hc-part-entry-quoin-corner-12", "Exterior Corner Quoin Stack 12\"x48\"", cat, 12.0, 48.0, 12.0, "moldings", Mount::Floor)
            .slots(&[("stone", "stone-limestone")])
            .kw(&["quoin", "corner", "masonry", "stone", "exterior", "trim"])
            .price(240.0, 160.0);
        for i in 0..4 {
            let y0 = (i as f64) * 12.0;
            let (wx, dz) = if i % 2 == 0 { (12.0, 8.0) } else { (8.0, 12.0) };
            s.mesh.box_part(-6.0, -6.0 + wx, y0 + 0.5, y0 + 11.5, -6.0, -6.0 + dz, "stone");
        }
        s.sym.poly(&[(-6.0, -6.0), (6.0, -6.0), (6.0, 2.0), (2.0, 2.0), (2.0, 6.0), (-6.0, 6.0)], Some(TINT_GRAY), INK, 1.2, true);
        b.add(s);
    }

    // 16: Precast Concrete Deck Pier Block 12"
    {
        let mut s = ItemSpec::new("hc-part-entry-pier-block-12", "Precast Concrete Deck Pier Block 12\"", cat, 12.0, 10.5, 12.0, "objects", Mount::Floor)
            .slots(&[("concrete", "concrete"), ("saddle", "metal-galvanized")])
            .kw(&["pier block", "footing", "deck", "post base", "concrete", "porch"])
            .price(22.0, 35.0);
        s.mesh.rect_frustum(0.0, 0.0, 0.0, 8.0, 12.0, 12.0, 8.0, 8.0, "concrete");
        s.mesh.box_part(-2.0, 2.0, 8.0, 8.4, -2.0, 2.0, "saddle");
        s.mesh.box_part(-2.0, -1.75, 8.0, 10.5, -2.0, 2.0, "saddle");
        s.mesh.box_part(1.75, 2.0, 8.0, 10.5, -2.0, 2.0, "saddle");
        s.sym.sym_square_post(12.0, 12.0);
        b.add(s);
    }
}

// ============================================================================
// COLLECTION 2: Window Accessories (84 models)
// ============================================================================

fn add_window_accessories(b: &mut CatalogBuilder<'_>) {
    add_win_shutters(b);
    add_win_boxes_awnings(b);
    add_win_hardware(b);
    add_win_treatments(b);
    add_win_trim_sills(b);
}

fn add_win_shutters(b: &mut CatalogBuilder<'_>) {
    let cat = "Decor/Window Shutters";

    // 1-4: Raised-Panel Exterior Shutter Pairs (36", 48", 60", 72")
    for &(id, name, h, cost) in &[
        ("hc-part-win-shut-raised-36", "Raised-Panel Exterior Shutters 36\"H", 36.0, 125.0),
        ("hc-part-win-shut-raised-48", "Raised-Panel Exterior Shutters 48\"H", 48.0, 155.0),
        ("hc-part-win-shut-raised-60", "Raised-Panel Exterior Shutters 60\"H", 60.0, 185.0),
        ("hc-part-win-shut-raised-72", "Raised-Panel Exterior Shutters 72\"H", 72.0, 215.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, 32.0, h, 1.5, "window-treatments", Mount::Wall)
            .elev(36.0)
            .slots(&[("frame", "shutter-paint"), ("panel", "paint-ext-charcoal")])
            .kw(&["shutter", "shutters", "raised panel", "exterior", "window", "colonial"])
            .price(cost, 85.0);
        let mid = h * 0.44;
        for &(x0, x1) in &[(-16.0, -1.0), (1.0, 16.0)] {
            s.mesh.frame_panel(x0, x1, 0.0, mid, -0.75, 0.75, 2.2, 2.4, 0.4, true, "frame", "panel");
            s.mesh.frame_panel(x0, x1, mid, h, -0.75, 0.75, 2.2, 2.4, 0.4, true, "frame", "panel");
        }
        s.sym.rect(-16.0, -0.75, -1.0, 0.75, Some(TINT_GRAY), INK, 1.1);
        s.sym.rect(1.0, -0.75, 16.0, 0.75, Some(TINT_GRAY), INK, 1.1);
        b.add(s);
    }

    // 5-7: Louvered Exterior Shutter Pairs (36", 48", 60")
    for &(id, name, h, slats, cost) in &[
        ("hc-part-win-shut-louver-36", "Louvered Exterior Shutters 36\"H", 36.0, 12usize, 130.0),
        ("hc-part-win-shut-louver-48", "Louvered Exterior Shutters 48\"H", 48.0, 16usize, 160.0),
        ("hc-part-win-shut-louver-60", "Louvered Exterior Shutters 60\"H", 60.0, 20usize, 195.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, 32.0, h, 1.5, "window-treatments", Mount::Wall)
            .elev(36.0)
            .slots(&[("frame", "shutter-paint"), ("louvers", "paint-ext-navy")])
            .kw(&["shutter", "louvered", "exterior", "window", "colonial"])
            .price(cost, 85.0);
        let mid = h * 0.46;
        for &(x0, x1) in &[(-16.0, -1.0), (1.0, 16.0)] {
            s.mesh.box_part(x0, x0 + 2.2, 0.0, h, -0.75, 0.75, "frame");
            s.mesh.box_part(x1 - 2.2, x1, 0.0, h, -0.75, 0.75, "frame");
            s.mesh.box_part(x0 + 2.2, x1 - 2.2, 0.0, 2.4, -0.75, 0.75, "frame");
            s.mesh.box_part(x0 + 2.2, x1 - 2.2, mid - 1.2, mid + 1.2, -0.75, 0.75, "frame");
            s.mesh.box_part(x0 + 2.2, x1 - 2.2, h - 2.4, h, -0.75, 0.75, "frame");
            s.mesh.louver_slats(x0 + 2.2, x1 - 2.2, 2.6, mid - 1.4, 0.0, 1.25, 0.22, slats / 2, 34.0, "louvers");
            s.mesh.louver_slats(x0 + 2.2, x1 - 2.2, mid + 1.4, h - 2.6, 0.0, 1.25, 0.22, slats / 2, 34.0, "louvers");
        }
        s.sym.rect(-16.0, -0.75, -1.0, 0.75, Some(TINT_GRAY), INK, 1.1);
        s.sym.rect(1.0, -0.75, 16.0, 0.75, Some(TINT_GRAY), INK, 1.1);
        b.add(s);
    }

    // 8: Louver-Over-Panel Exterior Shutters 54"H
    {
        let mut s = ItemSpec::new("hc-part-win-shut-combo-54", "Louver-Over-Panel Shutters 54\"H", cat, 32.0, 54.0, 1.5, "window-treatments", Mount::Wall)
            .elev(36.0)
            .slots(&[("frame", "paint-ext-forest"), ("panel", "paint-ext-forest"), ("louvers", "paint-ext-charcoal")])
            .kw(&["shutter", "combination", "louver", "panel", "exterior", "window"])
            .price(180.0, 90.0);
        for &(x0, x1) in &[(-16.0, -1.0), (1.0, 16.0)] {
            s.mesh.frame_panel(x0, x1, 0.0, 22.0, -0.75, 0.75, 2.2, 2.4, 0.4, true, "frame", "panel");
            s.mesh.box_part(x0, x0 + 2.2, 22.0, 54.0, -0.75, 0.75, "frame");
            s.mesh.box_part(x1 - 2.2, x1, 22.0, 54.0, -0.75, 0.75, "frame");
            s.mesh.box_part(x0 + 2.2, x1 - 2.2, 51.6, 54.0, -0.75, 0.75, "frame");
            s.mesh.louver_slats(x0 + 2.2, x1 - 2.2, 22.4, 51.2, 0.0, 1.2, 0.22, 11, 34.0, "louvers");
        }
        s.sym.rect(-16.0, -0.75, -1.0, 0.75, Some(TINT_GRAY), INK, 1.1);
        s.sym.rect(1.0, -0.75, 16.0, 0.75, Some(TINT_GRAY), INK, 1.1);
        b.add(s);
    }

    // 9-10: Board-and-Batten Exterior Shutters (48" and 60")
    for &(id, name, h, cost) in &[
        ("hc-part-win-shut-batten-48", "Board-and-Batten Shutters 48\"H", 48.0, 145.0),
        ("hc-part-win-shut-batten-60", "Board-and-Batten Shutters 60\"H", 60.0, 175.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, 30.0, h, 1.75, "window-treatments", Mount::Wall)
            .elev(36.0)
            .slots(&[("wood", "wood-cedar"), ("batten", "wood-walnut"), ("hardware", "metal-black")])
            .kw(&["shutter", "board and batten", "rustic", "farmhouse", "cedar", "window"])
            .price(cost, 85.0);
        for &(x0, x1) in &[(-15.0, -1.0), (1.0, 15.0)] {
            // 4 vertical boards with subtle V-groove gaps
            for i in 0..4 {
                let bx0 = x0 + (i as f64) * 3.5 + 0.1;
                s.mesh.box_part(bx0, bx0 + 3.3, 0.0, h, -0.875, 0.15, "wood");
            }
            // Top & bottom horizontal battens + Z-brace
            s.mesh.box_part(x0 + 0.5, x1 - 0.5, 5.5, 9.0, 0.15, 0.875, "batten");
            s.mesh.box_part(x0 + 0.5, x1 - 0.5, h - 9.0, h - 5.5, 0.15, 0.875, "batten");
            let zbrace = [(x0 + 1.0, 9.0), (x0 + 3.6, 9.0), (x1 - 1.0, h - 9.0), (x1 - 3.6, h - 9.0)];
            s.mesh.extrude_xy(&zbrace, 0.15, 0.85, "batten");
            s.mesh.box_part(x0 + 2.0, x1 - 2.0, 7.0, 7.6, 0.85, 0.95, "hardware");
        }
        s.sym.rect(-15.0, -0.875, -1.0, 0.875, Some(TINT_WARM), INK, 1.1);
        s.sym.rect(1.0, -0.875, 15.0, 0.875, Some(TINT_WARM), INK, 1.1);
        b.add(s);
    }

    // 11: Arched-Top Exterior Shutters 60"H
    {
        let mut s = ItemSpec::new("hc-part-win-shut-arch-60", "Arched-Top Exterior Shutters 60\"H", cat, 32.0, 60.0, 1.5, "window-treatments", Mount::Wall)
            .elev(36.0)
            .slots(&[("frame", "shutter-paint"), ("panel", "paint-ext-black")])
            .kw(&["shutter", "arched", "curved top", "exterior", "window"])
            .price(220.0, 95.0);
        // Left shutter with quarter-arch sloping down to left, right mirrored
        for &side in &[-1.0_f64, 1.0] {
            let x0 = if side < 0.0 { -16.0 } else { 1.0 };
            let x1 = if side < 0.0 { -1.0 } else { 16.0 };
            s.mesh.frame_panel(x0, x1, 0.0, 45.0, -0.75, 0.75, 2.2, 2.4, 0.4, true, "frame", "panel");
            let cx = if side < 0.0 { -1.0 } else { 1.0 };
            let (a0, a1) = if side < 0.0 { (PI * 0.5, PI) } else { (0.0, PI * 0.5) };
            s.mesh.arch_ring(cx, 45.0, 0.0, 0.0, 15.0, 15.0, a0, a1, 10, -0.75, 0.25, "panel");
            s.mesh.arch_ring(cx, 45.0, 12.6, 12.6, 15.0, 15.0, a0, a1, 10, -0.75, 0.75, "frame");
        }
        s.sym.rect(-16.0, -0.75, -1.0, 0.75, Some(TINT_GRAY), INK, 1.1);
        s.sym.rect(1.0, -0.75, 16.0, 0.75, Some(TINT_GRAY), INK, 1.1);
        b.add(s);
    }

    // 12-13: Bahama Hurricane Top-Hinged Shutters (36" and 48")
    for &(id, name, w, cost) in &[
        ("hc-part-win-shut-bahama-36", "Bahama Hurricane Shutter 36\"", 36.0, 290.0),
        ("hc-part-win-shut-bahama-48", "Bahama Hurricane Shutter 48\"", 48.0, 360.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 44.0, 18.0, "window-treatments", Mount::Wall)
            .elev(40.0)
            .slots(&[("frame", "paint-ext-sage"), ("louvers", "paint-ext-white"), ("arms", "metal-aluminum")])
            .kw(&["bahama", "bermuda", "shutter", "hurricane", "coastal", "awning", "window"])
            .price(cost, 120.0);
        let hw = w * 0.5;
        // Tilted-out louver panel from top (-9.0, y=44) down-out to (+9.0, y=4)
        let stile_prof = [(44.0, -9.0), (44.0, -7.2), (4.0, 9.0), (4.0, 7.2)];
        s.mesh.extrude_yz(&stile_prof, -hw, -hw + 2.2, "frame");
        s.mesh.extrude_yz(&stile_prof, hw - 2.2, hw, "frame");
        s.mesh.box_part(-hw, hw, 42.2, 44.0, -9.0, -6.5, "frame");
        s.mesh.box_part(-hw, hw, 3.2, 5.2, 6.8, 9.0, "frame");
        // Stepped louver blades along the angled face
        for i in 0..10 {
            let t = (i as f64 + 0.5) / 10.0;
            let y = 41.5 - t * 36.0;
            let z = -7.5 + t * 15.0;
            let slat = [(y + 0.8, z - 0.8), (y + 1.0, z + 0.7), (y - 0.8, z + 0.9), (y - 1.0, z - 0.6)];
            s.mesh.extrude_yz(&slat, -hw + 2.2, hw - 2.2, "louvers");
        }
        // Telescoping side prop arms
        for &sx in &[-hw + 1.2, hw - 1.2] {
            s.mesh.cyl_seg([sx, 2.0, -8.5], [sx, 8.5, 6.2], 0.35, 0.35, 6, true, true, "arms");
        }
        s.sym.sym_slatted(w, 18.0, 6, TINT_COOL);
        b.add(s);
    }

    // 14-16: Interior Plantation Shutters (2-Panel, 4-Panel Bi-Fold, Cafe-Height)
    for &(id, name, w, h, panels, cost) in &[
        ("hc-part-win-shut-plant-2p", "Interior Plantation Shutters 2-Panel 36\"x48\"", 36.0, 48.0, 2usize, 320.0),
        ("hc-part-win-shut-plant-4p", "Interior Plantation Shutters 4-Panel 60\"x54\"", 60.0, 54.0, 4usize, 520.0),
        ("hc-part-win-shut-plant-cafe", "Cafe-Height Plantation Shutters 36\"x26\"", 36.0, 26.0, 2usize, 240.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, h, 3.0, "window-treatments", Mount::Wall)
            .elev(36.0)
            .slots(&[("frame", "trim-white"), ("louvers", "paint-white"), ("rod", "trim-cream")])
            .kw(&["plantation shutters", "interior shutters", "louver", "window", "bifold"])
            .price(cost, 130.0);
        let hw = w * 0.5;
        // Outer casing frame
        s.mesh.box_part(-hw, -hw + 1.5, 0.0, h, -1.5, 1.5, "frame");
        s.mesh.box_part(hw - 1.5, hw, 0.0, h, -1.5, 1.5, "frame");
        s.mesh.box_part(-hw, hw, 0.0, 1.5, -1.5, 1.5, "frame");
        s.mesh.box_part(-hw, hw, h - 1.5, h, -1.5, 1.5, "frame");
        let pw = (w - 3.0) / (panels as f64);
        let slats = ((h - 6.0) / 3.4).round().clamp(5.0, 14.0) as usize;
        for i in 0..panels {
            let x0 = -hw + 1.5 + (i as f64) * pw + 0.15;
            let x1 = x0 + pw - 0.3;
            s.mesh.box_part(x0, x0 + 1.4, 1.5, h - 1.5, -1.1, 1.1, "frame");
            s.mesh.box_part(x1 - 1.4, x1, 1.5, h - 1.5, -1.1, 1.1, "frame");
            s.mesh.box_part(x0 + 1.4, x1 - 1.4, 1.5, 3.3, -1.1, 1.1, "frame");
            s.mesh.box_part(x0 + 1.4, x1 - 1.4, h - 3.3, h - 1.5, -1.1, 1.1, "frame");
            s.mesh.louver_slats(x0 + 1.4, x1 - 1.4, 3.5, h - 3.5, 0.0, 2.2, 0.28, slats, 18.0, "louvers");
            // Front tilt rod down center of each panel
            let cx = (x0 + x1) * 0.5;
            s.mesh.cyl_seg([cx, 3.5, 1.15], [cx, h - 3.5, 1.15], 0.22, 0.22, 6, true, true, "rod");
        }
        s.sym.sym_slatted(w, 3.0, panels * 2, WHITE);
        b.add(s);
    }

    // 17: Forged S-Scroll Shutter Dogs (Pair)
    {
        let mut s = ItemSpec::new("hc-part-win-shut-dog-pair", "Forged S-Scroll Shutter Dogs (Pair)", cat, 36.0, 7.0, 2.2, "window-treatments", Mount::Wall)
            .elev(36.0)
            .slots(&[("iron", "metal-black")])
            .kw(&["shutter dog", "tieback", "s-scroll", "hardware", "wrought iron", "window"])
            .price(38.0, 25.0);
        for &sx in &[-16.0, 16.0] {
            s.mesh.cyl_seg([sx, 3.5, -1.1], [sx, 3.5, 0.7], 0.28, 0.28, 8, true, true, "iron");
            let scroll = [
                [sx - 1.2, 0.6, 0.7], [sx + 0.8, 1.4, 0.7], [sx, 3.5, 0.7],
                [sx - 0.8, 5.6, 0.7], [sx + 1.2, 6.4, 0.7],
            ];
            s.mesh.sweep_tube(&scroll, 0.35, 6, true, true, "iron");
        }
        s.sym.circle(-16.0, 0.0, 1.1, Some(INK), INK, 0.8);
        s.sym.circle(16.0, 0.0, 1.1, Some(INK), INK, 0.8);
        b.add(s);
    }

    // 18: Exterior Shutter Strap Hinges & Pintles (Set of 4)
    {
        let mut s = ItemSpec::new("hc-part-win-shut-hinge-pair", "Shutter Strap Hinges & Pintles (Set of 4)", cat, 40.0, 42.0, 1.5, "window-treatments", Mount::Wall)
            .elev(38.0)
            .slots(&[("iron", "metal-black")])
            .kw(&["shutter hinge", "strap hinge", "pintle", "hardware", "window", "iron"])
            .price(64.0, 45.0);
        for &sy in &[4.0, 38.0] {
            for &side in &[-1.0_f64, 1.0] {
                let x0 = if side < 0.0 { -20.0 } else { 10.0 };
                let x1 = if side < 0.0 { -10.0 } else { 20.0 };
                let px = if side < 0.0 { -19.5 } else { 19.5 };
                s.mesh.box_part(x0, x1, sy - 0.75, sy + 0.75, 0.2, 0.65, "iron");
                s.mesh.cyl_seg([px, sy - 1.2, 0.2], [px, sy + 1.2, 0.2], 0.4, 0.4, 8, true, true, "iron");
            }
        }
        s.sym.rect(-20.0, -0.75, -10.0, 0.75, Some(INK), INK, 0.9);
        s.sym.rect(10.0, -0.75, 20.0, 0.75, Some(INK), INK, 0.9);
        b.add(s);
    }
}

fn add_win_boxes_awnings(b: &mut CatalogBuilder<'_>) {
    let cat = "Decor/Window Boxes & Awnings";

    // 1-2: Cedar Window Planter Boxes (36" and 48")
    for &(id, name, w, cost) in &[
        ("hc-part-win-box-cedar-36", "Cedar Window Planter Box 36\"", 36.0, 135.0),
        ("hc-part-win-box-cedar-48", "Cedar Window Planter Box 48\"", 48.0, 165.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 15.0, 10.0, "objects", Mount::Wall)
            .elev(26.0)
            .slots(&[("wood", "wood-cedar"), ("soil", "mulch"), ("foliage", "foliage-flowering"), ("bracket", "metal-black")])
            .kw(&["window box", "planter", "flower box", "cedar", "exterior", "window"])
            .price(cost, 65.0);
        let hw = w * 0.5;
        s.mesh.rect_frustum(0.0, 0.0, 2.0, 10.0, w - 2.0, 7.6, w, 10.0, "wood");
        s.mesh.box_part(-hw - 0.4, hw + 0.4, 9.4, 10.6, -5.0, 5.2, "wood");
        s.mesh.box_part(-hw + 1.2, hw - 1.2, 9.2, 10.2, -3.8, 3.8, "soil");
        // Foliage tufts along box
        let clumps = (w / 7.5).round() as usize;
        for i in 0..clumps {
            let cx = -hw + 4.5 + (w - 9.0) * (i as f64) / ((clumps - 1).max(1) as f64);
            s.mesh.frustum(cx, 0.2, 9.8, 14.5, 3.6, 3.2, 2.2, 2.0, 8, (i as f64) * 0.5, true, true, "foliage");
        }
        for &bx in &[-hw + 6.0, hw - 6.0] {
            s.mesh.box_part(bx - 0.7, bx + 0.7, 0.0, 2.2, -5.0, 3.5, "bracket");
            s.mesh.box_part(bx - 0.7, bx + 0.7, 0.0, 8.0, -5.0, -4.4, "bracket");
        }
        s.sym.sym_box_detail(w, 10.0, TINT_WARM);
        b.add(s);
    }

    // 3-4: Paneled Trim Window Boxes (36" and 60")
    for &(id, name, w, panels, cost) in &[
        ("hc-part-win-box-pvc-36", "Paneled Trim Window Box 36\"", 36.0, 2usize, 155.0),
        ("hc-part-win-box-pvc-60", "Paneled Trim Window Box 60\"", 60.0, 3usize, 225.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 16.0, 10.5, "objects", Mount::Wall)
            .elev(26.0)
            .slots(&[("box", "trim-white"), ("foliage", "foliage-green"), ("soil", "dirt")])
            .kw(&["window box", "planter", "white", "paneled", "pvc", "cottage", "window"])
            .price(cost, 70.0);
        let hw = w * 0.5;
        s.mesh.box_part(-hw, hw, 3.0, 11.0, -5.25, 4.75, "box");
        s.mesh.box_part(-hw - 0.6, hw + 0.6, 10.2, 11.6, -5.25, 5.25, "box");
        let pw = (w - 3.0) / (panels as f64);
        for i in 0..panels {
            let x0 = -hw + 1.5 + (i as f64) * pw + 0.5;
            s.mesh.frame_panel(x0, x0 + pw - 1.0, 3.8, 10.0, 4.4, 5.05, 1.0, 1.0, 0.35, true, "box", "box");
        }
        // Decorative corbel brackets underneath
        for &bx in &[-hw + 6.0, hw - 6.0] {
            let corb = [(0.0, -5.25), (3.2, -5.25), (3.2, 3.5), (1.4, 2.0), (0.0, -2.0)];
            s.mesh.extrude_yz(&corb, bx - 1.4, bx + 1.4, "box");
        }
        s.mesh.box_part(-hw + 1.2, hw - 1.2, 10.8, 11.5, -4.0, 4.0, "soil");
        for i in 0..(panels * 2) {
            let cx = -hw + 4.5 + (w - 9.0) * (i as f64) / ((panels * 2 - 1) as f64);
            s.mesh.frustum(cx, 0.0, 11.0, 15.8, 3.5, 3.2, 2.0, 1.8, 8, 0.3, true, true, "foliage");
        }
        s.sym.sym_box_detail(w, 10.5, WHITE);
        b.add(s);
    }

    // 5: Hammered Copper Window Box 36"
    {
        let mut s = ItemSpec::new("hc-part-win-box-copper-36", "Copper Window Box in Iron Cradle 36\"", cat, 36.0, 14.0, 10.0, "objects", Mount::Wall)
            .elev(26.0)
            .slots(&[("copper", "metal-copper"), ("iron", "metal-black"), ("foliage", "foliage-flowering")])
            .kw(&["window box", "copper", "planter", "wrought iron", "flower box"])
            .price(240.0, 75.0);
        s.mesh.rect_frustum(0.0, 0.0, 1.5, 9.5, 32.0, 7.2, 35.5, 9.6, "copper");
        // Iron cradle straps wrapping trough
        s.mesh.box_part(-18.0, 18.0, 8.6, 9.2, -5.0, 5.0, "iron");
        s.mesh.box_part(-16.5, 16.5, 1.1, 1.7, -3.9, 3.9, "iron");
        for &sx in &[-12.0, 0.0, 12.0] {
            s.mesh.box_part(sx - 0.5, sx + 0.5, 1.0, 9.5, 4.6, 5.0, "iron");
        }
        for i in 0..5 {
            let cx = -13.0 + (i as f64) * 6.5;
            s.mesh.frustum(cx, 0.0, 9.2, 13.8, 3.4, 3.2, 2.0, 2.0, 8, 0.4, true, true, "foliage");
        }
        s.sym.sym_box_detail(36.0, 10.0, TINT_WARM);
        b.add(s);
    }

    // 6: Wrought-Iron Hayrack Window Basket 36"
    {
        let mut s = ItemSpec::new("hc-part-win-box-iron-36", "Wrought-Iron Hayrack Window Basket 36\"", cat, 36.0, 14.0, 10.0, "objects", Mount::Wall)
            .elev(26.0)
            .slots(&[("iron", "metal-black"), ("liner", "mulch"), ("foliage", "foliage-flowering")])
            .kw(&["hayrack", "window box", "basket", "wrought iron", "planter"])
            .price(145.0, 60.0);
        s.mesh.rect_frustum(0.0, 0.0, 1.2, 9.0, 31.0, 6.4, 34.5, 9.2, "liner");
        s.mesh.box_part(-18.0, 18.0, 8.8, 9.4, -5.0, 5.0, "iron");
        for i in 0..7 {
            let x = -16.5 + (i as f64) * 5.5;
            let rib = [[x, 9.2, -4.8], [x, 1.0, -3.5], [x, 1.0, 3.2], [x, 9.2, 4.8]];
            s.mesh.sweep_tube(&rib, 0.26, 5, true, true, "iron");
        }
        for i in 0..5 {
            let cx = -13.0 + (i as f64) * 6.5;
            s.mesh.frustum(cx, 0.2, 8.8, 13.8, 3.5, 3.3, 2.1, 2.0, 8, 0.2, true, true, "foliage");
        }
        s.sym.sym_box_detail(36.0, 10.0, TINT_GRAY);
        b.add(s);
    }

    // 7: Limestone Sill Planter Trough 36"
    {
        let mut s = ItemSpec::new("hc-part-win-box-stone-36", "Limestone Sill Planter Trough 36\"", cat, 36.0, 13.5, 10.0, "objects", Mount::Wall)
            .elev(28.0)
            .slots(&[("stone", "stone-limestone"), ("foliage", "foliage-dark")])
            .kw(&["window box", "stone", "limestone", "trough", "planter", "sill"])
            .price(260.0, 95.0);
        s.mesh.box_part(-18.0, 18.0, 0.0, 2.0, -5.0, 5.0, "stone");
        s.mesh.box_part(-17.2, 17.2, 2.0, 8.2, -4.5, 4.5, "stone");
        s.mesh.box_part(-18.0, 18.0, 8.2, 9.8, -5.0, 5.0, "stone");
        for i in 0..4 {
            let cx = -12.0 + (i as f64) * 8.0;
            s.mesh.frustum(cx, 0.0, 9.4, 13.5, 3.6, 3.0, 2.4, 2.0, 8, 0.0, true, true, "foliage");
        }
        s.sym.sym_box_detail(36.0, 10.0, TINT_GRAY);
        b.add(s);
    }

    // 8-9: Striped Fabric Sloped Window Awnings (36" and 60")
    for &(id, name, w, cost) in &[
        ("hc-part-win-awn-slope-36", "Striped Fabric Sloped Window Awning 36\"", 36.0, 260.0),
        ("hc-part-win-awn-slope-60", "Striped Fabric Sloped Window Awning 60\"", 60.0, 380.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 28.0, 28.0, "objects", Mount::Wall)
            .elev(62.0)
            .slots(&[("fabric", "fabric-awning-stripe"), ("trim", "fabric-white"), ("frame", "metal-aluminum")])
            .kw(&["awning", "window awning", "fabric", "striped", "shade", "canopy"])
            .price(cost, 120.0);
        let hw = w * 0.5;
        let side = [(28.0, -14.0), (5.5, 14.0), (0.0, 14.0), (0.0, 13.2), (5.5, 13.2), (5.5, -14.0)];
        s.mesh.extrude_yz(&side, -hw, hw, "fabric");
        // Scalloped front valance bar
        s.mesh.box_part(-hw, hw, 0.0, 1.2, 13.4, 14.1, "trim");
        s.mesh.box_part(-hw, hw, 26.8, 28.0, -14.0, -13.0, "frame");
        s.sym.sym_slatted(w, 28.0, 6, TINT_COOL);
        b.add(s);
    }

    // 10: Dome Convex Fabric Window Awning 36"
    {
        let mut s = ItemSpec::new("hc-part-win-awn-dome-36", "Dome Convex Fabric Window Awning 36\"", cat, 36.0, 26.0, 26.0, "objects", Mount::Wall)
            .elev(62.0)
            .slots(&[("fabric", "fabric-navy"), ("trim", "fabric-white")])
            .kw(&["awning", "dome", "convex", "curved", "window", "canopy"])
            .price(310.0, 120.0);
        let mut prof = vec![(0.0, -13.0), (26.0, -13.0)];
        for i in 0..=8 {
            let a = PI * 0.5 * (1.0 - (i as f64) / 8.0);
            prof.push((5.0 + 21.0 * a.sin(), -13.0 + 26.0 * a.cos()));
        }
        prof.push((0.0, 13.0));
        prof.push((0.0, 12.2));
        prof.push((5.0, 12.2));
        prof.push((5.0, -12.2));
        s.mesh.extrude_yz(&prof, -18.0, 18.0, "fabric");
        s.mesh.box_part(-18.0, 18.0, 0.0, 1.2, 12.4, 13.1, "trim");
        s.sym.rect(-18.0, -13.0, 18.0, 13.0, Some(TINT_COOL), INK, 1.1);
        b.add(s);
    }

    // 11-12: Standing-Seam Metal Window Awnings (36" and 60")
    for &(id, name, w, ribs, cost) in &[
        ("hc-part-win-awn-metal-36", "Standing-Seam Metal Window Awning 36\"", 36.0, 5usize, 320.0),
        ("hc-part-win-awn-metal-60", "Standing-Seam Metal Window Awning 60\"", 60.0, 8usize, 460.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 18.0, 24.0, "objects", Mount::Wall)
            .elev(72.0)
            .slots(&[("roof", "roof-metal-black"), ("frame", "metal-black")])
            .kw(&["awning", "metal", "standing seam", "window", "modern", "hood"])
            .price(cost, 130.0);
        let hw = w * 0.5;
        let roof = [(18.0, -12.0), (6.5, 12.0), (5.0, 12.0), (16.5, -12.0)];
        s.mesh.extrude_yz(&roof, -hw, hw, "roof");
        for i in 0..ribs {
            let x = -hw + 1.5 + (w - 3.0) * (i as f64) / ((ribs - 1) as f64);
            let rib = [(18.8, -12.0), (7.3, 12.0), (6.4, 12.0), (17.9, -12.0)];
            s.mesh.extrude_yz(&rib, x - 0.35, x + 0.35, "roof");
        }
        // Side brackets
        for &bx in &[-hw + 1.0, hw - 1.0] {
            s.mesh.cyl_seg([bx, 0.5, -11.5], [bx, 6.0, 9.0], 0.45, 0.45, 6, true, true, "frame");
            s.mesh.box_part(bx - 0.7, bx + 0.7, 0.0, 17.5, -12.0, -11.2, "frame");
        }
        s.sym.sym_slatted(w, 24.0, 6, TINT_GRAY);
        b.add(s);
    }

    // 13: Concave Copper Bell Window Awning 42"
    {
        let mut s = ItemSpec::new("hc-part-win-awn-copper-42", "Concave Copper Bell Window Awning 42\"", cat, 42.0, 22.0, 24.0, "objects", Mount::Wall)
            .elev(70.0)
            .slots(&[("copper", "metal-copper"), ("frame", "metal-bronze")])
            .kw(&["awning", "copper", "concave", "bell", "window", "metal"])
            .price(540.0, 160.0);
        let mut prof = vec![(22.0, -12.0)];
        for i in 1..=7 {
            let t = (i as f64) / 7.0;
            let y = 22.0 - 17.0 * (1.0 - (1.0 - t).powi(2));
            let z = -12.0 + 24.0 * t;
            prof.push((y, z));
        }
        prof.push((3.5, 12.0));
        prof.push((3.5, 11.0));
        prof.push((19.5, -11.0));
        prof.push((19.5, -12.0));
        s.mesh.extrude_yz(&prof, -21.0, 21.0, "copper");
        for &bx in &[-20.0, 20.0] {
            s.mesh.cyl_seg([bx, 0.0, -11.5], [bx, 4.5, 9.5], 0.4, 0.4, 6, true, true, "frame");
        }
        s.sym.sym_slatted(42.0, 24.0, 5, TINT_WARM);
        b.add(s);
    }

    // 14: Aluminum Louvered Sun Awning 48"
    {
        let mut s = ItemSpec::new("hc-part-win-awn-louver-48", "Aluminum Louvered Sun Awning 48\"", cat, 48.0, 18.0, 24.0, "objects", Mount::Wall)
            .elev(72.0)
            .slots(&[("frame", "metal-white"), ("slats", "metal-aluminum")])
            .kw(&["awning", "louvered", "aluminum", "ventilated", "sunshade", "window"])
            .price(360.0, 130.0);
        let rail = [(18.0, -12.0), (5.5, 12.0), (4.0, 12.0), (16.5, -12.0)];
        s.mesh.extrude_yz(&rail, -24.0, -22.5, "frame");
        s.mesh.extrude_yz(&rail, 22.5, 24.0, "frame");
        s.mesh.box_part(-24.0, 24.0, 16.5, 18.0, -12.0, -10.5, "frame");
        for i in 0..8 {
            let t = (i as f64 + 0.5) / 8.0;
            let y = 16.8 - t * 11.5;
            let z = -10.8 + t * 21.6;
            let blade = [(y + 0.6, z - 1.3), (y - 0.5, z + 1.3), (y - 0.9, z + 1.1), (y + 0.2, z - 1.5)];
            s.mesh.extrude_yz(&blade, -22.5, 22.5, "slats");
        }
        s.sym.sym_slatted(48.0, 24.0, 6, WHITE);
        b.add(s);
    }

    // 15-16: Modern Architectural Brise-Soleil Sunshades (48" and 72")
    for &(id, name, w, cost) in &[
        ("hc-part-win-awn-brise-48", "Modern Architectural Brise-Soleil 48\"", 48.0, 480.0),
        ("hc-part-win-awn-brise-72", "Modern Architectural Brise-Soleil 72\"", 72.0, 680.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 6.0, 30.0, "objects", Mount::Wall)
            .elev(82.0)
            .slots(&[("frame", "metal-black"), ("blades", "metal-aluminum")])
            .kw(&["brise soleil", "sunshade", "cantilever", "modern", "louver", "window"])
            .price(cost, 180.0);
        let hw = w * 0.5;
        // Outrigger side & center arms
        for &ox in &[-hw + 1.2, 0.0, hw - 1.2] {
            let arm = [(0.0, -15.0), (6.0, -15.0), (3.5, 15.0), (1.5, 15.0)];
            s.mesh.extrude_yz(&arm, ox - 0.8, ox + 0.8, "frame");
        }
        // Horizontal airfoil shade blades
        for i in 0..7 {
            let z = -11.5 + (i as f64) * 4.2;
            let blade = [(4.2, z - 1.4), (2.2, z + 1.4), (1.7, z + 1.2), (3.7, z - 1.6)];
            s.mesh.extrude_yz(&blade, -hw + 1.2, hw - 1.2, "blades");
        }
        s.mesh.box_part(-hw, hw, 1.5, 3.8, 14.2, 15.0, "frame");
        s.sym.sym_slatted(w, 30.0, 6, TINT_GRAY);
        b.add(s);
    }
}

fn add_win_hardware(b: &mut CatalogBuilder<'_>) {
    let cat = "Decor/Window Hardware";

    // 1-2: Single Curtain Rods with Ball Finials (48" and 84")
    for &(id, name, w, cost) in &[
        ("hc-part-win-rod-ball-48", "Single Curtain Rod, Ball Finials 48\"", 48.0, 55.0),
        ("hc-part-win-rod-ball-84", "Single Curtain Rod, Ball Finials 84\"", 84.0, 82.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 3.0, 4.5, "window-treatments", Mount::Wall)
            .elev(86.0)
            .slots(&[("rod", "metal-black"), ("finial", "metal-brass")])
            .kw(&["curtain rod", "drapery rod", "finial", "ball", "hardware", "window"])
            .price(cost, 40.0);
        let hw = w * 0.5;
        s.mesh.cyl_seg([-hw + 2.0, 1.5, 1.5], [hw - 2.0, 1.5, 1.5], 0.55, 0.55, 10, true, true, "rod");
        // Turned sphere finials at each end
        for &ex in &[-hw + 1.2, hw - 1.2] {
            s.mesh.lathe(ex, 1.5, &[(0.0, 0.2), (1.1, 0.6), (1.35, 1.5), (1.1, 2.4), (0.0, 2.8)], 10, "finial");
        }
        // Wall brackets
        let bxs: Vec<f64> = if w > 60.0 { vec![-hw + 6.0, 0.0, hw - 6.0] } else { vec![-hw + 6.0, hw - 6.0] };
        for bx in bxs {
            s.mesh.box_part(bx - 0.6, bx + 0.6, 0.3, 2.7, -2.25, -1.75, "rod");
            s.mesh.cyl_seg([bx, 1.5, -1.75], [bx, 1.5, 1.5], 0.3, 0.3, 6, true, true, "rod");
        }
        s.sym.line(-hw, 1.2, hw, 1.2, INK, 1.4);
        s.sym.circle(-hw + 1.2, 1.2, 1.2, Some(WHITE), INK, 1.0);
        s.sym.circle(hw - 1.2, 1.2, 1.2, Some(WHITE), INK, 1.0);
        b.add(s);
    }

    // 3-4: Double Curtain Rods with Cap Finials (48" and 84")
    for &(id, name, w, cost) in &[
        ("hc-part-win-rod-dbl-48", "Double Curtain Rod, Cap Finials 48\"", 48.0, 78.0),
        ("hc-part-win-rod-dbl-84", "Double Curtain Rod, Cap Finials 84\"", 84.0, 110.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 3.0, 6.0, "window-treatments", Mount::Wall)
            .elev(86.0)
            .slots(&[("rod", "metal-brushed"), ("bracket", "metal-gunmetal")])
            .kw(&["double curtain rod", "drapery", "sheer", "hardware", "window"])
            .price(cost, 45.0);
        let hw = w * 0.5;
        // Front primary rod + rear sheer rod
        s.mesh.cyl_seg([-hw + 1.0, 1.5, 2.2], [hw - 1.0, 1.5, 2.2], 0.55, 0.55, 10, true, true, "rod");
        s.mesh.cyl_seg([-hw + 2.0, 1.5, -0.4], [hw - 2.0, 1.5, -0.4], 0.38, 0.38, 8, true, true, "rod");
        for &ex in &[-hw + 0.6, hw - 0.6] {
            s.mesh.cyl_seg([ex - 0.6, 1.5, 2.2], [ex + 0.6, 1.5, 2.2], 0.9, 0.9, 10, true, true, "bracket");
        }
        let bxs: Vec<f64> = if w > 60.0 { vec![-hw + 6.0, 0.0, hw - 6.0] } else { vec![-hw + 6.0, hw - 6.0] };
        for bx in bxs {
            s.mesh.box_part(bx - 0.6, bx + 0.6, 0.2, 2.8, -3.0, -2.5, "bracket");
            s.mesh.box_part(bx - 0.35, bx + 0.35, 1.15, 1.85, -2.5, 2.4, "bracket");
        }
        s.sym.line(-hw, 2.0, hw, 2.0, INK, 1.4);
        s.sym.line(-hw + 2.0, -0.4, hw - 2.0, -0.4, MID, 1.0);
        b.add(s);
    }

    // 5: French Return Wraparound Curtain Rod 48"
    {
        let mut s = ItemSpec::new("hc-part-win-rod-french-48", "French Return Wraparound Rod 48\"", cat, 48.0, 2.5, 4.0, "window-treatments", Mount::Wall)
            .elev(86.0)
            .slots(&[("rod", "metal-black")])
            .kw(&["french return", "wraparound", "blackout", "curtain rod", "window"])
            .price(68.0, 40.0);
        let path = [
            [-23.5, 1.25, -2.0], [-23.5, 1.25, 0.8], [-22.2, 1.25, 1.6],
            [22.2, 1.25, 1.6], [23.5, 1.25, 0.8], [23.5, 1.25, -2.0],
        ];
        s.mesh.sweep_tube(&path, 0.48, 8, true, true, "rod");
        for &ex in &[-23.5, 23.5] {
            s.mesh.cyl_seg([ex, 1.25, -2.0], [ex, 1.25, -1.6], 1.1, 1.1, 10, true, true, "rod");
        }
        s.sym.poly(&[(-23.5, -2.0), (-23.5, 1.6), (23.5, 1.6), (23.5, -2.0)], None, INK, 1.3, false);
        b.add(s);
    }

    // 6: Wrought-Iron Spear Finial Curtain Rod 60"
    {
        let mut s = ItemSpec::new("hc-part-win-rod-spear-60", "Wrought-Iron Spear Finial Rod 60\"", cat, 60.0, 3.5, 4.5, "window-treatments", Mount::Wall)
            .elev(86.0)
            .slots(&[("iron", "metal-black")])
            .kw(&["curtain rod", "spear", "arrow", "wrought iron", "finial", "window"])
            .price(76.0, 40.0);
        s.mesh.cyl_seg([-26.5, 1.75, 1.4], [26.5, 1.75, 1.4], 0.5, 0.5, 8, true, true, "iron");
        // Spear-point finials on both ends
        s.mesh.cyl_seg([-26.5, 1.75, 1.4], [-30.0, 1.75, 1.4], 1.3, 0.08, 4, true, true, "iron");
        s.mesh.cyl_seg([26.5, 1.75, 1.4], [30.0, 1.75, 1.4], 1.3, 0.08, 4, true, true, "iron");
        for &bx in &[-22.0, 22.0] {
            s.mesh.box_part(bx - 0.6, bx + 0.6, 0.2, 3.3, -2.25, -1.8, "iron");
            s.mesh.cyl_seg([bx, 1.75, -1.8], [bx, 1.75, 1.4], 0.3, 0.3, 6, true, true, "iron");
        }
        s.sym.line(-30.0, 1.2, 30.0, 1.2, INK, 1.3);
        b.add(s);
    }

    // 7: Brass Curtain Rod with Faceted Glass Finials 48"
    {
        let mut s = ItemSpec::new("hc-part-win-rod-crystal-48", "Brass Curtain Rod, Glass Finials 48\"", cat, 48.0, 3.2, 4.5, "window-treatments", Mount::Wall)
            .elev(86.0)
            .slots(&[("rod", "metal-brass"), ("crystal", "glass-clear")])
            .kw(&["curtain rod", "brass", "crystal", "glass finial", "drapery"])
            .price(92.0, 40.0);
        s.mesh.cyl_seg([-21.5, 1.6, 1.4], [21.5, 1.6, 1.4], 0.52, 0.52, 10, true, true, "rod");
        for &ex in &[-22.8, 22.8] {
            s.mesh.lathe(ex, 1.4, &[(0.0, 0.15), (1.1, 0.7), (1.45, 1.6), (1.1, 2.5), (0.0, 3.05)], 8, "crystal");
        }
        for &bx in &[-18.0, 18.0] {
            s.mesh.box_part(bx - 0.6, bx + 0.6, 0.3, 2.9, -2.25, -1.75, "rod");
            s.mesh.cyl_seg([bx, 1.6, -1.75], [bx, 1.6, 1.4], 0.28, 0.28, 6, true, true, "rod");
        }
        s.sym.line(-24.0, 1.2, 24.0, 1.2, INK, 1.3);
        s.sym.circle(-22.8, 1.2, 1.3, Some(TINT_COOL), INK, 0.9);
        s.sym.circle(22.8, 1.2, 1.3, Some(TINT_COOL), INK, 0.9);
        b.add(s);
    }

    // 8: 3-Section Bay Window Curtain Rod 96"
    {
        let mut s = ItemSpec::new("hc-part-win-rod-bay-96", "3-Section Bay Window Curtain Rod 96\"", cat, 96.0, 3.0, 24.0, "window-treatments", Mount::Wall)
            .elev(86.0)
            .slots(&[("rod", "metal-bronze"), ("finial", "metal-brass")])
            .kw(&["bay window", "curtain rod", "angled", "corner", "hardware"])
            .price(135.0, 65.0);
        let bay = [
            [-47.0, 1.5, 11.0], [-28.0, 1.5, -10.0], [28.0, 1.5, -10.0], [47.0, 1.5, 11.0],
        ];
        s.mesh.sweep_tube(&bay, 0.5, 8, true, true, "rod");
        for &(ex, ez) in &[(-47.0, 11.0), (47.0, 11.0)] {
            s.mesh.lathe(ex, ez, &[(0.0, 0.4), (1.1, 1.5), (0.0, 2.6)], 8, "finial");
        }
        s.sym.poly(&[(-47.0, 11.0), (-28.0, -10.0), (28.0, -10.0), (47.0, 11.0)], None, INK, 1.4, false);
        b.add(s);
    }

    // 9-10: Ceiling Drapery Track & Motorized Smart Track 72"
    for &(id, name, motor, cost) in &[
        ("hc-part-win-track-ceil-72", "Ceiling-Mount Drapery Track 72\"", false, 88.0),
        ("hc-part-win-track-motor-72", "Motorized Smart Drapery Track 72\"", true, 340.0),
    ] {
        let h = if motor { 10.0 } else { 1.5 };
        let mut s = ItemSpec::new(id, name, cat, 72.0, h, 2.5, "window-treatments", Mount::Ceiling)
            .slots(&[("track", "metal-white"), ("hardware", "metal-aluminum")])
            .kw(&["drapery track", "curtain track", "ceiling", "motorized", "smart", "window"])
            .price(cost, 80.0);
        s.mesh.box_part(-36.0, 36.0, h - 1.4, h, -1.0, 1.0, "track");
        for i in 0..9 {
            let x = -32.0 + (i as f64) * 8.0;
            s.mesh.box_part(x - 0.35, x + 0.35, h - 1.9, h - 1.4, -0.35, 0.35, "hardware");
        }
        if motor {
            s.mesh.box_part(32.5, 35.8, 0.0, h - 1.4, -1.25, 1.25, "hardware");
        }
        s.sym.sym_box_detail(72.0, 2.5, WHITE);
        b.add(s);
    }

    // 11-12: Drapery Holdbacks & Tieback Medallions (Pairs)
    {
        let mut s = ItemSpec::new("hc-part-win-holdback-pair", "Curved Metal Drapery Holdbacks (Pair)", cat, 46.0, 4.0, 5.0, "window-treatments", Mount::Wall)
            .elev(46.0)
            .slots(&[("metal", "metal-brass")])
            .kw(&["holdback", "tieback", "curtain", "drapery", "hardware", "window"])
            .price(42.0, 25.0);
        for &side in &[-1.0_f64, 1.0] {
            let bx = side * 21.0;
            s.mesh.box_part(bx - 0.8, bx + 0.8, 0.5, 3.5, -2.5, -2.0, "metal");
            let hook = [
                [bx, 2.0, -2.0], [bx, 2.0, 1.8], [bx - side * 2.5, 2.0, 2.3], [bx - side * 4.2, 2.0, 0.8],
            ];
            s.mesh.sweep_tube(&hook, 0.32, 8, true, true, "metal");
        }
        s.sym.rect(-23.0, -2.5, -17.0, 2.5, Some(TINT_WARM), INK, 1.0);
        s.sym.rect(17.0, -2.5, 23.0, 2.5, Some(TINT_WARM), INK, 1.0);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-win-rosette-pair", "Turned Tieback Medallions (Pair)", cat, 44.0, 4.0, 4.0, "window-treatments", Mount::Wall)
            .elev(46.0)
            .slots(&[("metal", "metal-bronze"), ("post", "metal-black")])
            .kw(&["tieback", "rosette", "medallion", "curtain", "knob", "window"])
            .price(36.0, 25.0);
        for &sx in &[-20.0, 20.0] {
            s.mesh.cyl_seg([sx, 2.0, -2.0], [sx, 2.0, 1.2], 0.4, 0.4, 8, true, true, "post");
            s.mesh.cyl_seg([sx, 2.0, 1.2], [sx, 2.0, 2.0], 1.8, 1.5, 12, true, true, "metal");
        }
        s.sym.circle(-20.0, 0.0, 1.8, Some(TINT_WARM), INK, 1.0);
        s.sym.circle(20.0, 0.0, 1.8, Some(TINT_WARM), INK, 1.0);
        b.add(s);
    }

    // 13-16: Window Cornices & Pelmets (Wood Crown 48/72, Upholstered 48, Craftsman 48)
    for &(id, name, w, cost) in &[
        ("hc-part-win-cornice-wood-48", "Crown-Molded Wood Window Cornice 48\"", 48.0, 195.0),
        ("hc-part-win-cornice-wood-72", "Crown-Molded Wood Window Cornice 72\"", 72.0, 275.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 9.0, 6.5, "window-treatments", Mount::Wall)
            .elev(82.0)
            .slots(&[("body", "trim-white"), ("crown", "trim-cream")])
            .kw(&["cornice", "pelmet", "valance", "wood", "crown", "window"])
            .price(cost, 85.0);
        let hw = w * 0.5;
        // Front fascia + side returns + dust board top
        s.mesh.box_part(-hw, hw, 0.0, 7.2, 1.8, 2.6, "body");
        s.mesh.box_part(-hw, -hw + 0.8, 0.0, 7.2, -3.25, 2.6, "body");
        s.mesh.box_part(hw - 0.8, hw, 0.0, 7.2, -3.25, 2.6, "body");
        s.mesh.box_part(-hw, hw, 6.8, 7.4, -3.25, 2.6, "body");
        // Projecting crown molding wrap
        s.mesh.box_part(-hw - 0.8, hw + 0.8, 7.2, 9.0, -3.25, 3.25, "crown");
        s.sym.sym_wall_fixture(w, 6.5, WHITE);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-win-cornice-uph-48", "Upholstered Fabric Window Pelmet 48\"", cat, 48.0, 10.0, 6.0, "window-treatments", Mount::Wall)
            .elev(82.0)
            .slots(&[("fabric", "fabric-linen"), ("piping", "fabric-navy")])
            .kw(&["pelmet", "cornice", "upholstered", "valance", "fabric", "window"])
            .price(220.0, 75.0);
        s.mesh.box_part(-24.0, 24.0, 0.4, 9.6, 1.6, 3.0, "fabric");
        s.mesh.box_part(-24.0, -22.8, 0.4, 9.6, -3.0, 3.0, "fabric");
        s.mesh.box_part(22.8, 24.0, 0.4, 9.6, -3.0, 3.0, "fabric");
        s.mesh.box_part(-24.0, 24.0, 9.0, 9.8, -3.0, 3.0, "fabric");
        // Contrasting welt piping along top & bottom edges
        s.mesh.box_part(-24.1, 24.1, 0.0, 0.5, 2.5, 3.1, "piping");
        s.mesh.box_part(-24.1, 24.1, 9.5, 10.0, 2.5, 3.1, "piping");
        s.sym.sym_wall_fixture(48.0, 6.0, TINT_WARM);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-win-cornice-craft-48", "Craftsman Timber Window Valance 48\"", cat, 48.0, 8.5, 7.0, "window-treatments", Mount::Wall)
            .elev(82.0)
            .slots(&[("wood", "wood-oak"), ("trim", "wood-walnut")])
            .kw(&["valance", "cornice", "craftsman", "oak", "shelf", "window"])
            .price(210.0, 85.0);
        s.mesh.box_part(-23.0, 23.0, 1.2, 7.0, 1.6, 2.5, "wood");
        s.mesh.box_part(-23.0, -22.0, 1.2, 7.0, -3.5, 2.5, "wood");
        s.mesh.box_part(22.0, 23.0, 1.2, 7.0, -3.5, 2.5, "wood");
        s.mesh.box_part(-24.0, 24.0, 7.0, 8.5, -3.5, 3.5, "trim");
        for &cx in &[-18.0, 18.0] {
            s.mesh.box_part(cx - 1.2, cx + 1.2, 0.0, 1.4, 1.6, 3.0, "trim");
        }
        s.sym.sym_wall_fixture(48.0, 7.0, TINT_WARM);
        b.add(s);
    }
}

fn add_win_treatments(b: &mut CatalogBuilder<'_>) {
    let cat = "Decor/Window Treatments";

    // 1-2: Woven Bamboo Roman Shades (36" and 48")
    for &(id, name, w, cost) in &[
        ("hc-part-win-trt-bamboo-36", "Woven Bamboo Roman Shade 36\"", 36.0, 145.0),
        ("hc-part-win-trt-bamboo-48", "Woven Bamboo Roman Shade 48\"", 48.0, 185.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 50.0, 3.0, "window-treatments", Mount::Wall)
            .elev(36.0)
            .slots(&[("bamboo", "wood-teak"), ("trim", "wood-walnut")])
            .kw(&["roman shade", "bamboo", "woven wood", "shade", "window treatment"])
            .price(cost, 45.0);
        let hw = w * 0.5;
        s.mesh.box_part(-hw, hw, 44.0, 50.0, -1.5, 1.5, "trim");
        // Cascading folded horizontal Roman shade pleats
        for i in 0..7 {
            let y1 = 44.0 - (i as f64) * 5.8;
            let y0 = (y1 - 6.2).max(2.0);
            let prof = [(y1, -0.6), (y0 + 1.2, 0.9), (y0, 0.3), (y0, -0.8), (y1, -1.0)];
            s.mesh.extrude_yz(&prof, -hw + 0.3, hw - 0.3, "bamboo");
        }
        s.sym.sym_wall_fixture(w, 3.0, TINT_WARM);
        b.add(s);
    }

    // 3: Top-Down Bottom-Up Cellular Shade 36"
    {
        let mut s = ItemSpec::new("hc-part-win-trt-tdbu-36", "Top-Down Bottom-Up Cellular Shade 36\"", cat, 36.0, 50.0, 2.5, "window-treatments", Mount::Wall)
            .elev(36.0)
            .slots(&[("rail", "plastic-white"), ("shade", "fabric-cream"), ("cord", "metal-brushed")])
            .kw(&["cellular shade", "top down", "honeycomb", "privacy", "window"])
            .price(165.0, 50.0);
        // Fixed top headrail, lowered floating middle rail, bottom rail
        s.mesh.box_part(-18.0, 18.0, 48.2, 50.0, -1.25, 1.25, "rail");
        s.mesh.box_part(-18.0, 18.0, 32.5, 34.0, -1.15, 1.15, "rail");
        s.mesh.box_part(-18.0, 18.0, 0.0, 1.5, -1.15, 1.15, "rail");
        // Honeycomb cellular accordion stack from y=1.5 to 32.5
        for i in 0..10 {
            let y0 = 1.5 + (i as f64) * 3.1;
            let cell = [(y0, -0.8), (y0 + 1.55, 0.9), (y0 + 3.1, -0.8), (y0 + 3.1, -1.1), (y0, -1.1)];
            s.mesh.extrude_yz(&cell, -17.8, 17.8, "shade");
        }
        // Tension side guide cords in open upper daylight gap
        for &cx in &[-15.5, 15.5] {
            s.mesh.cyl_seg([cx, 34.0, 0.0], [cx, 48.2, 0.0], 0.12, 0.12, 4, true, true, "cord");
        }
        s.sym.sym_wall_fixture(36.0, 2.5, WHITE);
        b.add(s);
    }

    // 4: Dual-Layer Zebra Sheer Shade 36"
    {
        let mut s = ItemSpec::new("hc-part-win-trt-zebra-36", "Dual-Layer Zebra Sheer Shade 36\"", cat, 36.0, 50.0, 3.2, "window-treatments", Mount::Wall)
            .elev(36.0)
            .slots(&[("cassette", "metal-white"), ("band", "fabric-gray"), ("sheer", "furn-sheer")])
            .kw(&["zebra shade", "layered shade", "banded", "roller", "modern", "window"])
            .price(175.0, 50.0);
        s.mesh.box_part(-18.0, 18.0, 46.8, 50.0, -1.6, 1.6, "cassette");
        s.mesh.box_part(-18.0, 18.0, 0.0, 1.4, -0.8, 0.8, "cassette");
        for i in 0..9 {
            let y0 = 1.4 + (i as f64) * 5.0;
            let slot = if i % 2 == 0 { "band" } else { "sheer" };
            s.mesh.box_part(-17.8, 17.8, y0, (y0 + 5.0).min(46.8), -0.35, 0.35, slot);
        }
        s.sym.sym_wall_fixture(36.0, 3.2, TINT_GRAY);
        b.add(s);
    }

    // 5: Solar Screen Roller Shade 48"
    {
        let mut s = ItemSpec::new("hc-part-win-trt-solar-48", "Solar Screen Roller Shade 48\"", cat, 48.0, 54.0, 3.0, "window-treatments", Mount::Wall)
            .elev(36.0)
            .slots(&[("fascia", "metal-aluminum"), ("screen", "fabric-charcoal")])
            .kw(&["solar shade", "roller shade", "sunscreen", "modern", "window"])
            .price(190.0, 55.0);
        s.mesh.box_part(-24.0, 24.0, 50.5, 54.0, -1.5, 1.5, "fascia");
        s.mesh.box_part(-23.6, 23.6, 1.5, 50.5, -0.25, 0.25, "screen");
        s.mesh.box_part(-23.8, 23.8, 0.0, 1.5, -0.55, 0.55, "fascia");
        s.sym.sym_wall_fixture(48.0, 3.0, TINT_GRAY);
        b.add(s);
    }

    // 6: Motorized Blackout Roller Shade with Side Channels 60"
    {
        let mut s = ItemSpec::new("hc-part-win-trt-motor-60", "Motorized Blackout Roller Shade 60\"", cat, 60.0, 60.0, 3.5, "window-treatments", Mount::Wall)
            .elev(32.0)
            .slots(&[("cassette", "metal-black"), ("shade", "fabric-charcoal")])
            .kw(&["motorized", "blackout", "roller shade", "smart", "media room", "window"])
            .price(420.0, 95.0);
        s.mesh.box_part(-30.0, 30.0, 56.0, 60.0, -1.75, 1.75, "cassette");
        // Side light-blocking U-channels
        s.mesh.box_part(-30.0, -28.6, 0.0, 56.0, -1.2, 1.2, "cassette");
        s.mesh.box_part(28.6, 30.0, 0.0, 56.0, -1.2, 1.2, "cassette");
        s.mesh.box_part(-28.8, 28.8, 1.4, 56.0, -0.3, 0.3, "shade");
        s.mesh.box_part(-28.8, 28.8, 0.0, 1.4, -0.7, 0.7, "cassette");
        s.sym.sym_wall_fixture(60.0, 3.5, TINT_GRAY);
        b.add(s);
    }

    // 7-10: Pinch-Pleat & Grommet Floor-Length Drapery Panels (48/84 and 48/72)
    for &(id, name, w, mat, grommet, cost) in &[
        ("hc-part-win-trt-drape-48", "Pinch-Pleat Blackout Drapes 48\"", 48.0, "fabric-navy", false, 240.0),
        ("hc-part-win-trt-drape-84", "Pinch-Pleat Blackout Drapes 84\"", 84.0, "fabric-gray", false, 340.0),
        ("hc-part-win-trt-grommet-48", "Grommet Linen Drapery Panels 48\"", 48.0, "fabric-linen", true, 190.0),
        ("hc-part-win-trt-grommet-72", "Grommet Linen Drapery Panels 72\"", 72.0, "fabric-beige", true, 260.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 92.0, 5.5, "window-treatments", Mount::Wall)
            .slots(&[("rod", "metal-black"), ("drape", mat), ("ring", "metal-brass")])
            .kw(&["drapes", "curtains", "drapery", "blackout", "linen", "window"])
            .price(cost, 65.0);
        let hw = w * 0.5;
        let pw = (w * 0.24).clamp(11.0, 20.0);
        // Rod & finials
        s.mesh.cyl_seg([-hw, 90.0, 0.6], [hw, 90.0, 0.6], 0.55, 0.55, 8, true, true, "rod");
        // Left & right wave-pleated curtain panels
        for &side in &[-1.0_f64, 1.0] {
            let x_start = if side < 0.0 { -hw + 1.5 } else { hw - 1.5 - pw };
            let folds = 5;
            let fw = pw / (folds as f64);
            for i in 0..folds {
                let fx0 = x_start + (i as f64) * fw;
                let zf = if i % 2 == 0 { 2.4 } else { -0.4 };
                let zb = if i % 2 == 0 { 1.3 } else { -1.4 };
                s.mesh.box_part(fx0, fx0 + fw + 0.15, 0.0, 89.2, zb, zf, "drape");
                if grommet {
                    s.mesh.cyl_seg([fx0 + fw * 0.5, 90.0, 0.0], [fx0 + fw * 0.5, 90.0, 1.2], 0.85, 0.85, 8, true, true, "ring");
                }
            }
            if !grommet {
                // Pinch-pleat header band + top rings
                s.mesh.box_part(x_start, x_start + pw, 84.5, 89.5, -0.5, 2.2, "drape");
                for i in 0..4 {
                    let rx = x_start + pw * (i as f64 + 0.5) / 4.0;
                    s.mesh.cyl_seg([rx, 90.0, 0.3], [rx, 90.0, 0.9], 0.78, 0.78, 8, true, true, "ring");
                }
            }
        }
        s.sym.line(-hw, 0.6, hw, 0.6, INK, 1.2);
        s.sym.rect(-hw + 1.5, -1.5, -hw + 1.5 + pw, 2.5, Some(TINT_WARM), INK, 1.0);
        s.sym.rect(hw - 1.5 - pw, -1.5, hw - 1.5, 2.5, Some(TINT_WARM), INK, 1.0);
        b.add(s);
    }

    // 11: Layered Sheer & Drape Window Set 72"
    {
        let mut s = ItemSpec::new("hc-part-win-trt-sheer-72", "Layered Sheer & Drape Set 72\"", cat, 72.0, 91.0, 4.8, "window-treatments", Mount::Wall)
            .slots(&[("rod", "metal-brass"), ("drape", "fabric-teal"), ("sheer", "furn-sheer")])
            .kw(&["drapes", "sheer", "layered", "curtains", "double rod", "window"])
            .price(340.0, 75.0);
        s.mesh.cyl_seg([-36.0, 90.0, 1.8], [36.0, 90.0, 1.8], 0.5, 0.5, 8, true, true, "rod");
        s.mesh.cyl_seg([-34.0, 90.0, -1.0], [34.0, 90.0, -1.0], 0.36, 0.36, 8, true, true, "rod");
        // Sheer center curtain across window
        s.mesh.box_part(-24.0, 24.0, 0.0, 89.5, -1.5, -0.5, "sheer");
        // Side drapes
        for &x0 in &[-34.5, 19.5] {
            for i in 0..4 {
                let fx = x0 + (i as f64) * 3.75;
                let z = if i % 2 == 0 { 2.8 } else { 0.8 };
                s.mesh.box_part(fx, fx + 3.85, 0.0, 89.5, z - 1.0, z, "drape");
            }
        }
        s.sym.rect(-24.0, -1.5, 24.0, -0.3, Some(WHITE), LIGHT, 0.7);
        s.sym.rect(-34.5, 0.2, -19.5, 3.0, Some(TINT_COOL), INK, 1.0);
        s.sym.rect(19.5, 0.2, 34.5, 3.0, Some(TINT_COOL), INK, 1.0);
        b.add(s);
    }

    // 12: Cafe Tier & Valance Kitchen Curtains 36"
    {
        let mut s = ItemSpec::new("hc-part-win-trt-tier-36", "Cafe Tier & Valance Kitchen Curtains 36\"", cat, 36.0, 44.0, 3.5, "window-treatments", Mount::Wall)
            .elev(38.0)
            .slots(&[("rod", "metal-black"), ("fabric", "fabric-chambray")])
            .kw(&["cafe curtain", "tier", "valance", "kitchen", "curtain", "window"])
            .price(85.0, 40.0);
        s.mesh.cyl_seg([-18.0, 43.0, 0.6], [18.0, 43.0, 0.6], 0.38, 0.38, 8, true, true, "rod");
        s.mesh.cyl_seg([-18.0, 23.0, 0.6], [18.0, 23.0, 0.6], 0.35, 0.35, 8, true, true, "rod");
        // Top gathered valance + lower half-height cafe tier
        for i in 0..6 {
            let x0 = -17.2 + (i as f64) * 5.73;
            let z = if i % 2 == 0 { 1.4 } else { -0.2 };
            s.mesh.box_part(x0, x0 + 5.8, 32.0, 43.2, z - 0.8, z, "fabric");
            s.mesh.box_part(x0, x0 + 5.8, 0.0, 23.2, z - 0.8, z, "fabric");
        }
        s.sym.sym_wall_fixture(36.0, 3.5, TINT_COOL);
        b.add(s);
    }

    // 13-14: French Door Sidelight & Hourglass Sash Curtains
    {
        let mut s = ItemSpec::new("hc-part-win-trt-sidelight-12", "French Door Sidelight Shade 12\"x64\"", cat, 12.0, 64.0, 1.8, "window-treatments", Mount::Wall)
            .elev(12.0)
            .slots(&[("rail", "plastic-white"), ("shade", "fabric-white")])
            .kw(&["sidelight", "french door", "cellular", "narrow", "shade", "window"])
            .price(95.0, 35.0);
        s.mesh.box_part(-6.0, 6.0, 62.5, 64.0, -0.9, 0.9, "rail");
        s.mesh.box_part(-6.0, 6.0, 0.0, 1.5, -0.9, 0.9, "rail");
        for i in 0..14 {
            let y0 = 1.5 + (i as f64) * 4.35;
            let cell = [(y0, -0.6), (y0 + 2.15, 0.65), (y0 + 4.35, -0.6), (y0 + 4.35, -0.85), (y0, -0.85)];
            s.mesh.extrude_yz(&cell, -5.8, 5.8, "shade");
        }
        s.sym.sym_wall_fixture(12.0, 1.8, WHITE);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-win-trt-door-24", "French Door Hourglass Sash Curtain 24\"", cat, 24.0, 62.0, 2.5, "window-treatments", Mount::Wall)
            .elev(14.0)
            .slots(&[("rod", "metal-brass"), ("fabric", "furn-sheer"), ("tie", "fabric-cream")])
            .kw(&["french door", "sash curtain", "hourglass", "sheer", "door window"])
            .price(88.0, 35.0);
        s.mesh.cyl_seg([-12.0, 61.2, 0.4], [12.0, 61.2, 0.4], 0.3, 0.3, 8, true, true, "rod");
        s.mesh.cyl_seg([-12.0, 0.8, 0.4], [12.0, 0.8, 0.4], 0.3, 0.3, 8, true, true, "rod");
        // Hourglass silhouette pinched at center tie
        let hour = [
            (-11.5, 0.8), (11.5, 0.8), (4.2, 30.0), (4.2, 32.0),
            (11.5, 61.2), (-11.5, 61.2), (-4.2, 32.0), (-4.2, 30.0),
        ];
        s.mesh.extrude_xy(&hour, -0.35, 0.75, "fabric");
        s.mesh.box_part(-4.8, 4.8, 29.5, 32.5, -0.5, 1.05, "tie");
        s.sym.sym_wall_fixture(24.0, 2.5, WHITE);
        b.add(s);
    }

    // 15-16: Skylight Pleated & Motorized Blackout Shades
    for &(id, name, w, d, mat, cost) in &[
        ("hc-part-win-trt-sky-24", "Skylight Pleated Shade 24\"x46\"", 24.0, 46.0, "fabric-white", 220.0),
        ("hc-part-win-trt-sky-36", "Skylight Motorized Blackout Blind 36\"x48\"", 36.0, 48.0, "fabric-charcoal", 390.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 2.5, d, "window-treatments", Mount::Ceiling)
            .slots(&[("frame", "metal-white"), ("shade", mat)])
            .kw(&["skylight", "shade", "blind", "roof window", "blackout", "pleated"])
            .price(cost, 110.0);
        let (hw, hd) = (w * 0.5, d * 0.5);
        s.mesh.box_part(-hw, -hw + 1.5, 0.0, 2.5, -hd, hd, "frame");
        s.mesh.box_part(hw - 1.5, hw, 0.0, 2.5, -hd, hd, "frame");
        s.mesh.box_part(-hw, hw, 0.0, 2.5, -hd, -hd + 2.4, "frame");
        s.mesh.box_part(-hw, hw, 0.0, 2.5, hd - 1.8, hd, "frame");
        for i in 0..8 {
            let z0 = -hd + 2.4 + (i as f64) * ((d - 4.2) / 8.0);
            let dz = (d - 4.2) / 8.0;
            let pleat = [(0.5, z0), (1.8, z0 + dz * 0.5), (0.5, z0 + dz), (0.2, z0 + dz), (0.2, z0)];
            s.mesh.extrude_yz(&pleat, -hw + 1.5, hw - 1.5, "shade");
        }
        s.sym.sym_slatted(w, d, 6, WHITE);
        b.add(s);
    }

    // 17: Sheer Vertical Wave Drapery 84" (for patio sliders)
    {
        let mut s = ItemSpec::new("hc-part-win-trt-vert-sheer", "Sheer Vertical Wave Drapery 84\"", cat, 84.0, 84.0, 4.5, "window-treatments", Mount::Wall)
            .slots(&[("track", "metal-white"), ("sheer", "furn-sheer"), ("vane", "fabric-white")])
            .kw(&["vertical", "sheer", "patio door", "slider", "drapery", "window"])
            .price(360.0, 85.0);
        s.mesh.box_part(-42.0, 42.0, 81.8, 84.0, -2.0, 2.0, "track");
        for i in 0..14 {
            let x = -39.0 + (i as f64) * 6.0;
            s.mesh.box_part(x - 0.3, x + 0.3, 0.0, 81.8, -1.8, 1.8, "vane");
            s.mesh.box_part(x - 2.9, x + 2.9, 0.0, 81.8, 1.6, 2.0, "sheer");
        }
        s.sym.sym_slatted(84.0, 4.5, 6, WHITE);
        b.add(s);
    }

    // 18: Arched Fanlight Pleated Transom Shade 36"
    {
        let mut s = ItemSpec::new("hc-part-win-trt-arch-fan", "Arched Fanlight Pleated Shade 36\"", cat, 36.0, 18.0, 1.8, "window-treatments", Mount::Wall)
            .elev(84.0)
            .slots(&[("frame", "plastic-white"), ("shade", "fabric-white")])
            .kw(&["arch", "fanlight", "transom", "half round", "pleated shade", "window"])
            .price(115.0, 40.0);
        s.mesh.box_part(-18.0, 18.0, 0.0, 1.2, -0.9, 0.9, "frame");
        s.mesh.arch_ring(0.0, 1.0, 1.6, 1.6, 17.6, 17.0, 0.0, PI, 16, -0.5, 0.5, "shade");
        // Radial sunburst pleats
        for i in 1..10 {
            let a = PI * (i as f64) / 10.0;
            s.mesh.cyl_seg([1.8 * a.cos(), 1.0 + 1.8 * a.sin(), 0.55], [17.0 * a.cos(), 1.0 + 16.5 * a.sin(), 0.55], 0.2, 0.2, 4, true, true, "frame");
        }
        s.sym.sym_wall_fixture(36.0, 1.8, WHITE);
        b.add(s);
    }
}

fn add_win_trim_sills(b: &mut CatalogBuilder<'_>) {
    let cat = "Structure/Window Trim & Sills";

    // 1-2: Precast Limestone Window Sills (36" and 60")
    for &(id, name, w, cost) in &[
        ("hc-part-win-sill-stone-36", "Precast Limestone Window Sill 36\"", 40.0, 115.0),
        ("hc-part-win-sill-stone-60", "Precast Limestone Window Sill 60\"", 64.0, 175.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 4.0, 7.0, "moldings", Mount::Wall)
            .elev(32.0)
            .slots(&[("stone", "stone-limestone")])
            .kw(&["window sill", "limestone", "precast", "masonry", "exterior", "trim"])
            .price(cost, 95.0);
        let hw = w * 0.5;
        // Sloped top wash + recessed drip groove under front nose
        let prof = [(0.0, -3.5), (4.0, -3.5), (4.0, -1.0), (3.1, 3.5), (0.0, 3.5), (0.0, 2.2), (0.5, 1.9), (0.0, 1.4)];
        s.mesh.extrude_yz(&prof, -hw, hw, "stone");
        s.sym.sym_wall_fixture(w, 7.0, TINT_GRAY);
        b.add(s);
    }

    // 3: Rowlock Brick Window Sill 36"
    {
        let mut s = ItemSpec::new("hc-part-win-sill-brick-36", "Rowlock Brick Window Sill 36\"", cat, 38.0, 4.5, 6.5, "moldings", Mount::Wall)
            .elev(32.0)
            .slots(&[("brick", "brick-red"), ("mortar", "concrete")])
            .kw(&["window sill", "rowlock", "brick", "masonry", "exterior"])
            .price(125.0, 110.0);
        s.mesh.box_part(-19.0, 19.0, 0.0, 3.6, -3.25, 2.7, "mortar");
        let prof = [(0.4, -3.25), (4.5, -3.25), (3.5, 3.25), (0.0, 3.25)];
        for i in 0..13 {
            let x0 = -18.8 + (i as f64) * 2.9;
            s.mesh.extrude_yz(&prof, x0, x0 + 2.5, "brick");
        }
        s.sym.sym_slatted(38.0, 6.5, 6, TINT_WARM);
        b.add(s);
    }

    // 4-5: Limestone Keystone Window Headers (36" and 60")
    for &(id, name, w, cost) in &[
        ("hc-part-win-hdr-keystone-36", "Limestone Keystone Window Header 36\"", 42.0, 165.0),
        ("hc-part-win-hdr-keystone-60", "Limestone Keystone Window Header 60\"", 66.0, 235.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 9.0, 4.5, "moldings", Mount::Wall)
            .elev(82.0)
            .slots(&[("lintel", "stone-limestone"), ("keystone", "stone-travertine")])
            .kw(&["window header", "lintel", "keystone", "stone", "masonry", "trim"])
            .price(cost, 120.0);
        let hw = w * 0.5;
        s.mesh.box_part(-hw, hw, 0.5, 8.0, -2.25, 1.4, "lintel");
        let key = [(-3.0, 0.0), (3.0, 0.0), (4.2, 9.0), (-4.2, 9.0)];
        s.mesh.extrude_xy(&key, -2.25, 2.25, "keystone");
        s.sym.sym_wall_fixture(w, 4.5, TINT_GRAY);
        b.add(s);
    }

    // 6-8: Exterior Window Headers & Pediments (Craftsman Crosshead, Peaked, Arched Sunburst)
    {
        let mut s = ItemSpec::new("hc-part-win-hdr-craft-36", "Craftsman Crosshead Window Header 36\"", cat, 44.0, 7.5, 3.8, "moldings", Mount::Wall)
            .elev(82.0)
            .slots(&[("trim", "trim-white"), ("cap", "trim-cream")])
            .kw(&["window header", "crosshead", "craftsman", "exterior", "trim"])
            .price(95.0, 70.0);
        s.mesh.box_part(-20.0, 20.0, 0.0, 5.2, -1.9, 0.8, "trim");
        s.mesh.box_part(-21.2, 21.2, 5.2, 6.2, -1.9, 1.4, "cap");
        s.mesh.box_part(-22.0, 22.0, 6.2, 7.5, -1.9, 1.9, "cap");
        s.sym.sym_wall_fixture(44.0, 3.8, WHITE);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-win-hdr-peak-36", "Peaked Colonial Window Pediment 36\"", cat, 44.0, 14.0, 4.2, "moldings", Mount::Wall)
            .elev(82.0)
            .slots(&[("trim", "trim-white"), ("field", "paint-white")])
            .kw(&["window pediment", "peaked", "colonial", "header", "exterior"])
            .price(145.0, 85.0);
        s.mesh.box_part(-20.5, 20.5, 0.0, 4.0, -2.1, 1.0, "trim");
        let tymp = [(-19.5, 4.0), (19.5, 4.0), (0.0, 12.2)];
        s.mesh.extrude_xy(&tymp, -2.1, 0.7, "field");
        let lrake = [(-22.0, 4.0), (0.0, 14.0), (0.0, 11.6), (-18.0, 4.0)];
        let rrake: Vec<(f64, f64)> = lrake.iter().map(|&(x, y)| (-x, y)).collect();
        s.mesh.extrude_xy(&lrake, -2.1, 2.1, "trim");
        s.mesh.extrude_xy(&rrake, -2.1, 2.1, "trim");
        s.sym.sym_wall_fixture(44.0, 4.2, WHITE);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-win-hdr-arch-36", "Arched Sunburst Window Pediment 36\"", cat, 42.0, 16.0, 4.0, "moldings", Mount::Wall)
            .elev(82.0)
            .slots(&[("trim", "trim-white"), ("rays", "trim-cream")])
            .kw(&["window pediment", "sunburst", "arch", "colonial", "fanlight"])
            .price(165.0, 90.0);
        s.mesh.box_part(-21.0, 21.0, 0.0, 3.2, -2.0, 1.5, "trim");
        s.mesh.arch_ring(0.0, 3.0, 10.2, 10.2, 13.0, 13.0, 0.0, PI, 16, -2.0, 2.0, "trim");
        s.mesh.arch_ring(0.0, 3.0, 0.0, 0.0, 10.2, 10.2, 0.0, PI, 16, -2.0, 0.5, "trim");
        for i in 1..8 {
            let a = PI * (i as f64) / 8.0;
            s.mesh.cyl_seg([2.0 * a.cos(), 3.0 + 2.0 * a.sin(), 0.7], [10.0 * a.cos(), 3.0 + 10.0 * a.sin(), 0.7], 0.35, 0.25, 5, true, true, "rays");
        }
        s.sym.sym_wall_fixture(42.0, 4.0, WHITE);
        b.add(s);
    }

    // 9: Interior Window Stool & Apron Trim 36"
    {
        let mut s = ItemSpec::new("hc-part-win-trim-stool-36", "Interior Window Stool & Apron 36\"", cat, 44.0, 5.2, 5.5, "moldings", Mount::Wall)
            .elev(31.0)
            .slots(&[("stool", "trim-white"), ("apron", "trim-cream")])
            .kw(&["window stool", "apron", "interior sill", "casing", "trim", "millwork"])
            .price(68.0, 55.0);
        s.mesh.box_part(-22.0, 22.0, 4.0, 5.2, -2.75, 2.75, "stool");
        s.mesh.box_part(-20.5, 20.5, 0.0, 4.0, -2.75, -1.6, "apron");
        s.sym.sym_wall_fixture(44.0, 5.5, WHITE);
        b.add(s);
    }

    // 10-11: Built-In Window Seat Benches (48" and 72")
    for &(id, name, w, panels, cost) in &[
        ("hc-part-win-seat-48", "Built-In Window Seat Bench 48\"", 48.0, 2usize, 580.0),
        ("hc-part-win-seat-72", "Built-In Window Seat Bench 72\"", 72.0, 3usize, 790.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 21.0, 20.0, "cabinets", Mount::Floor)
            .snap(true)
            .slots(&[("cabinet", "cabinet-white"), ("top", "wood-white-oak"), ("cushion", "fabric-linen")])
            .kw(&["window seat", "bench", "built-in", "storage", "bay window", "nook"])
            .price(cost, 240.0);
        let hw = w * 0.5;
        // Toe-kick plinth + paneled base box
        s.mesh.box_part(-hw, hw, 0.0, 3.5, -10.0, 7.2, "cabinet");
        s.mesh.box_part(-hw, hw, 3.5, 16.5, -10.0, 9.2, "cabinet");
        let pw = (w - 3.0) / (panels as f64);
        for i in 0..panels {
            let x0 = -hw + 1.5 + (i as f64) * pw + 0.5;
            s.mesh.frame_panel(x0, x0 + pw - 1.0, 4.2, 15.8, 8.8, 9.5, 1.5, 1.5, 0.4, false, "cabinet", "cabinet");
        }
        // Overhanging bench lid + tailored cushion
        s.mesh.box_part(-hw - 0.6, hw + 0.6, 16.5, 18.0, -10.0, 10.0, "top");
        s.mesh.box_part(-hw + 0.5, hw - 0.5, 18.0, 21.0, -9.4, 9.6, "cushion");
        s.sym.sym_box_detail(w, 20.0, TINT_WARM);
        b.add(s);
    }

    // 12-14: Basement Egress Window Wells (Galvanized, Terraced Stone, Clear Cover)
    {
        let mut s = ItemSpec::new("hc-part-win-well-galv-42", "Corrugated Steel Egress Window Well 42\"", cat, 46.0, 48.0, 36.0, "site", Mount::Floor)
            .snap(true)
            .slots(&[("steel", "metal-galvanized"), ("ladder", "metal-gunmetal"), ("gravel", "gravel-pea")])
            .kw(&["egress", "window well", "basement", "corrugated", "steel", "escape"])
            .price(340.0, 260.0);
        // Pea-gravel drainage floor
        let mut floor_pts = vec![(-21.0, -18.0), (21.0, -18.0)];
        for i in 0..=10 {
            let a = PI * (i as f64) / 10.0;
            floor_pts.push((21.0 * a.cos(), -18.0 + 34.0 * a.sin()));
        }
        s.mesh.extrude_xz(&floor_pts, 0.0, 3.0, "gravel");
        // Curved semicircular wall bands simulating horizontal corrugations
        for i in 0..10 {
            let y0 = 3.0 + (i as f64) * 4.5;
            let r_off = if i % 2 == 0 { 0.8 } else { 0.0 };
            for seg in 0..10 {
                let a0 = PI * (seg as f64) / 10.0;
                let a1 = PI * ((seg + 1) as f64) / 10.0;
                let p0 = ((21.0 + r_off) * a0.cos(), -18.0 + (34.0 + r_off) * a0.sin());
                let p1 = ((21.0 + r_off) * a1.cos(), -18.0 + (34.0 + r_off) * a1.sin());
                let q0 = ((22.4 + r_off) * a0.cos(), -18.0 + (35.4 + r_off) * a0.sin());
                let q1 = ((22.4 + r_off) * a1.cos(), -18.0 + (35.4 + r_off) * a1.sin());
                s.mesh.extrude_xz(&[p0, p1, q1, q0], y0, y0 + 4.5, "steel");
            }
        }
        // Escape ladder rails & rungs on front curved inner face
        s.mesh.cyl_seg([-5.0, 3.0, 14.5], [-5.0, 47.0, 14.5], 0.5, 0.5, 6, true, true, "ladder");
        s.mesh.cyl_seg([5.0, 3.0, 14.5], [5.0, 47.0, 14.5], 0.5, 0.5, 6, true, true, "ladder");
        for r in 0..4 {
            let ry = 10.0 + (r as f64) * 10.5;
            s.mesh.cyl_seg([-5.0, ry, 14.5], [5.0, ry, 14.5], 0.4, 0.4, 6, true, true, "ladder");
        }
        s.sym.arc(0.0, -18.0, 23.0, 0.0, PI, Some(TINT_GRAY), INK, 1.2, true);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-win-well-stone-48", "Terraced Stone Egress Window Well 48\"", cat, 52.0, 48.0, 40.0, "site", Mount::Floor)
            .snap(true)
            .slots(&[("stone", "stone-fieldstone"), ("cap", "stone-limestone"), ("gravel", "gravel-pea")])
            .kw(&["egress", "window well", "stone", "terraced", "basement", "escape"])
            .price(680.0, 420.0);
        // 3 terraced stepped tiers around semicircular recess
        s.mesh.box_part(-24.0, 24.0, 0.0, 3.0, -20.0, 18.0, "gravel");
        for tier in 0..3 {
            let y0 = 3.0 + (tier as f64) * 15.0;
            let r_in = 16.0 + (tier as f64) * 3.0;
            let r_out = 26.0;
            for seg in 0..8 {
                let a0 = PI * (seg as f64) / 8.0;
                let a1 = PI * ((seg + 1) as f64) / 8.0;
                let poly = [
                    (r_in * a0.cos(), -20.0 + r_in * 1.45 * a0.sin()),
                    (r_in * a1.cos(), -20.0 + r_in * 1.45 * a1.sin()),
                    (r_out * a1.cos(), -20.0 + r_out * 1.45 * a1.sin()),
                    (r_out * a0.cos(), -20.0 + r_out * 1.45 * a0.sin()),
                ];
                let slot = if tier == 2 { "cap" } else { "stone" };
                s.mesh.extrude_xz(&poly, y0, y0 + 15.0, slot);
            }
        }
        s.sym.arc(0.0, -20.0, 26.0, 0.0, PI, Some(TINT_GRAY), INK, 1.2, true);
        s.sym.arc(0.0, -20.0, 18.0, 0.0, PI, None, MID, 0.8, false);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-win-well-cover-44", "Clear Polycarbonate Window Well Cover 44\"", cat, 46.0, 5.0, 36.0, "site", Mount::Floor)
            .snap(true)
            .slots(&[("cover", "acrylic-clear"), ("rim", "metal-aluminum")])
            .kw(&["window well cover", "polycarbonate", "bubble", "egress", "basement"])
            .price(185.0, 60.0);
        let mut pts = vec![(-23.0, -18.0), (23.0, -18.0)];
        for i in 0..=10 {
            let a = PI * (i as f64) / 10.0;
            pts.push((23.0 * a.cos(), -18.0 + 36.0 * a.sin()));
        }
        s.mesh.extrude_xz(&pts, 0.0, 1.2, "rim");
        let inner: Vec<(f64, f64)> = pts.iter().map(|&(x, z)| (x * 0.94, (z + 18.0) * 0.94 - 18.0)).collect();
        s.mesh.extrude_xz(&inner, 1.2, 4.2, "cover");
        s.sym.arc(0.0, -18.0, 23.0, 0.0, PI, Some(TINT_COOL), INK, 1.1, true);
        b.add(s);
    }

    // 15-16: Window Security Grilles (Wrought Iron & Modern Horizontal Bar)
    for &(id, name, horiz, cost) in &[
        ("hc-part-win-grille-iron-36", "Wrought-Iron Window Security Grille 36\"x48\"", false, 240.0),
        ("hc-part-win-grille-mod-36", "Modern Horizontal Window Guard 36\"x48\"", true, 210.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, 36.0, 48.0, 2.5, "objects", Mount::Wall)
            .elev(36.0)
            .slots(&[("iron", "metal-black")])
            .kw(&["window grille", "security bars", "window guard", "wrought iron", "safety"])
            .price(cost, 95.0);
        // Perimeter welded frame + wall standoffs
        s.mesh.box_part(-18.0, -17.0, 0.0, 48.0, 0.2, 1.25, "iron");
        s.mesh.box_part(17.0, 18.0, 0.0, 48.0, 0.2, 1.25, "iron");
        s.mesh.box_part(-18.0, 18.0, 0.0, 1.0, 0.2, 1.25, "iron");
        s.mesh.box_part(-18.0, 18.0, 47.0, 48.0, 0.2, 1.25, "iron");
        for &(sx, sy) in &[(-17.5, 4.0), (17.5, 4.0), (-17.5, 44.0), (17.5, 44.0)] {
            s.mesh.box_part(sx - 0.6, sx + 0.6, sy - 0.6, sy + 0.6, -1.25, 0.2, "iron");
        }
        if horiz {
            for i in 1..10 {
                let y = (i as f64) * 4.8;
                s.mesh.box_part(-17.0, 17.0, y - 0.3, y + 0.3, 0.45, 1.05, "iron");
            }
            s.mesh.box_part(-0.4, 0.4, 1.0, 47.0, 0.4, 1.1, "iron");
        } else {
            for i in 1..8 {
                let x = -18.0 + (i as f64) * 4.5;
                s.mesh.box_part(x - 0.28, x + 0.28, 1.0, 47.0, 0.45, 1.0, "iron");
            }
            s.mesh.box_part(-17.0, 17.0, 23.5, 24.5, 0.4, 1.1, "iron");
        }
        s.sym.sym_slatted(36.0, 2.5, 5, TINT_GRAY);
        b.add(s);
    }
}

// ============================================================================
// COLLECTION 3: Stair & Railing Parts (88 models)
// ============================================================================

fn add_stair_railing_parts(b: &mut CatalogBuilder<'_>) {
    add_stair_newels(b);
    add_stair_balusters(b);
    add_stair_handrails(b);
    add_stair_guardrails(b);
    add_stair_treads_stringers(b);
}

fn add_stair_newels(b: &mut CatalogBuilder<'_>) {
    let cat = "Stairs/Newel Posts";

    // 1: Shaker Recessed-Panel Box Newel 6"
    {
        let mut s = ItemSpec::new("hc-part-str-newel-shaker-6", "Shaker Box Newel Post 6\"", cat, 7.5, 48.0, 7.5, "railings", Mount::Floor)
            .slots(&[("post", "wood-white-oak"), ("panel", "wood-oak"), ("cap", "wood-white-oak")])
            .kw(&["newel", "box newel", "shaker", "stair post", "railing"])
            .price(210.0, 110.0);
        s.mesh.box_part(-3.5, 3.5, 0.0, 7.5, -3.5, 3.5, "post");
        s.mesh.box_part(-2.5, 2.5, 7.5, 42.5, -2.5, 2.5, "panel");
        // Corner stiles + top/bottom rails creating recessed panels on all 4 faces
        for &(sx, sz) in &[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            s.mesh.box_part(sx * 1.9, sx * 3.0, 7.5, 42.5, sz * 1.9, sz * 3.0, "post");
        }
        s.mesh.box_part(-3.0, 3.0, 7.5, 10.2, -3.0, 3.0, "post");
        s.mesh.box_part(-3.0, 3.0, 39.8, 42.5, -3.0, 3.0, "post");
        // Neck collar + stepped cap
        s.mesh.box_part(-3.4, 3.4, 42.5, 44.5, -3.4, 3.4, "cap");
        s.mesh.box_part(-3.75, 3.75, 44.5, 46.5, -3.75, 3.75, "cap");
        s.mesh.rect_frustum(0.0, 0.0, 46.5, 48.0, 7.5, 7.5, 4.5, 4.5, "cap");
        s.sym.sym_square_post(7.5, 7.5);
        b.add(s);
    }

    // 2: Fluted Box Newel Post 6"
    {
        let mut s = ItemSpec::new("hc-part-str-newel-fluted-6", "Fluted Box Newel Post 6\"", cat, 7.5, 48.0, 7.5, "railings", Mount::Floor)
            .slots(&[("post", "trim-white"), ("cap", "wood-walnut")])
            .kw(&["newel", "fluted", "box newel", "stair", "railing", "classical"])
            .price(225.0, 110.0);
        s.mesh.box_part(-3.5, 3.5, 0.0, 8.0, -3.5, 3.5, "post");
        s.mesh.box_part(-2.8, 2.8, 8.0, 42.5, -2.8, 2.8, "post");
        for &p in &[-1.6, 0.0, 1.6] {
            s.mesh.box_part(p - 0.28, p + 0.28, 10.5, 40.0, 2.8, 3.1, "post");
            s.mesh.box_part(p - 0.28, p + 0.28, 10.5, 40.0, -3.1, -2.8, "post");
            s.mesh.box_part(2.8, 3.1, 10.5, 40.0, p - 0.28, p + 0.28, "post");
            s.mesh.box_part(-3.1, -2.8, 10.5, 40.0, p - 0.28, p + 0.28, "post");
        }
        s.mesh.box_part(-3.3, 3.3, 42.5, 44.5, -3.3, 3.3, "post");
        s.mesh.box_part(-3.75, 3.75, 44.5, 46.8, -3.75, 3.75, "cap");
        s.mesh.rect_frustum(0.0, 0.0, 46.8, 48.0, 7.5, 7.5, 5.2, 5.2, "cap");
        s.sym.sym_square_post(7.5, 7.5);
        b.add(s);
    }

    // 3: Craftsman Tapered Box Newel 6"
    {
        let mut s = ItemSpec::new("hc-part-str-newel-craft-6", "Craftsman Tapered Box Newel 6\"", cat, 8.0, 48.0, 8.0, "railings", Mount::Floor)
            .slots(&[("post", "wood-oak"), ("cap", "wood-walnut")])
            .kw(&["newel", "craftsman", "tapered", "mission", "stair", "railing"])
            .price(235.0, 110.0);
        s.mesh.box_part(-3.6, 3.6, 0.0, 6.5, -3.6, 3.6, "post");
        s.mesh.rect_frustum(0.0, 0.0, 6.5, 43.0, 6.6, 6.6, 5.0, 5.0, "post");
        s.mesh.box_part(-3.0, 3.0, 43.0, 44.8, -3.0, 3.0, "post");
        s.mesh.box_part(-4.0, 4.0, 44.8, 46.5, -4.0, 4.0, "cap");
        s.mesh.rect_frustum(0.0, 0.0, 46.5, 48.0, 8.0, 8.0, 2.0, 2.0, "cap");
        s.sym.sym_square_post(8.0, 8.0);
        b.add(s);
    }

    // 4: Chamfered Solid Wood Newel 5"
    {
        let mut s = ItemSpec::new("hc-part-str-newel-chamf-5", "Chamfered Solid Wood Newel 5\"", cat, 5.5, 48.0, 5.5, "railings", Mount::Floor)
            .slots(&[("post", "wood-maple")])
            .kw(&["newel", "chamfered", "square", "solid wood", "stair", "railing"])
            .price(155.0, 95.0);
        s.mesh.box_part(-2.5, 2.5, 0.0, 12.0, -2.5, 2.5, "post");
        let oct = [(-1.8, -2.5), (1.8, -2.5), (2.5, -1.8), (2.5, 1.8), (1.8, 2.5), (-1.8, 2.5), (-2.5, 1.8), (-2.5, -1.8)];
        s.mesh.extrude_xz(&oct, 12.0, 40.0, "post");
        s.mesh.box_part(-2.5, 2.5, 40.0, 45.5, -2.5, 2.5, "post");
        s.mesh.rect_frustum(0.0, 0.0, 45.5, 48.0, 5.5, 5.5, 1.0, 1.0, "post");
        s.sym.sym_square_post(5.5, 5.5);
        b.add(s);
    }

    // 5-8: Turned Wood Newel Posts (Pin-Top, Ball-Top, Acorn-Top, Federal Urn)
    for &(id, name, w, style, mat, cost) in &[
        ("hc-part-str-newel-pin-4", "Colonial Pin-Top Turned Newel 4\"", 4.0, 0u8, "wood-oak", 145.0),
        ("hc-part-str-newel-ball-5", "Ball-Top Turned Starting Newel 5\"", 5.0, 1u8, "wood-cherry", 175.0),
        ("hc-part-str-newel-acorn-5", "Acorn-Top Traditional Newel 5\"", 5.0, 2u8, "wood-walnut", 185.0),
        ("hc-part-str-newel-urn-5", "Federal Urn Turned Newel 5\"", 5.5, 3u8, "wood-mahogany", 215.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 48.0, w, "railings", Mount::Floor)
            .slots(&[("post", mat)])
            .kw(&["newel", "turned", "colonial", "starting post", "stair", "railing"])
            .price(cost, 100.0);
        let hw = w * 0.45;
        s.mesh.box_part(-hw, hw, 0.0, 16.0, -hw, hw, "post");
        let r = w * 0.44;
        let mut prof = vec![
            (r, 16.0), (r * 0.72, 18.0), (r * 0.95, 22.0), (r * 0.78, 28.0),
            (r * 0.65, 34.0), (r * 0.88, 36.5), (r * 0.75, 38.0),
        ];
        match style {
            0 => prof.extend_from_slice(&[(r * 0.78, 44.0), (r * 0.45, 45.5), (r * 0.45, 48.0)]),
            1 => prof.extend_from_slice(&[(r * 0.55, 40.5), (r * 1.05, 43.0), (r * 1.12, 45.0), (r * 0.85, 47.0), (0.0, 48.0)]),
            2 => prof.extend_from_slice(&[(r * 0.6, 40.0), (r * 1.05, 42.0), (r * 0.9, 44.0), (r * 0.65, 46.5), (0.0, 48.0)]),
            _ => prof.extend_from_slice(&[(r * 0.5, 40.5), (r * 1.1, 43.5), (r * 0.95, 45.5), (r * 0.4, 46.8), (r * 0.65, 47.5), (0.0, 48.0)]),
        }
        s.mesh.lathe(0.0, 0.0, &prof, 14, "post");
        s.sym.sym_round_col(w, w, true);
        b.add(s);
    }

    // 9: Half-Newel Wall Pilaster Post 4"
    {
        let mut s = ItemSpec::new("hc-part-str-newel-half-4", "Half-Newel Wall Pilaster Post 4\"", cat, 5.5, 46.0, 3.0, "railings", Mount::Wall)
            .slots(&[("post", "wood-oak"), ("cap", "wood-walnut")])
            .kw(&["half newel", "wall newel", "pilaster", "stair", "railing", "termination"])
            .price(115.0, 75.0);
        s.mesh.box_part(-2.5, 2.5, 0.0, 6.5, -1.5, 1.3, "post");
        s.mesh.box_part(-2.1, 2.1, 6.5, 42.5, -1.5, 1.0, "post");
        s.mesh.box_part(-2.75, 2.75, 42.5, 45.0, -1.5, 1.5, "cap");
        s.mesh.box_part(-2.2, 2.2, 45.0, 46.0, -1.5, 1.1, "cap");
        s.sym.sym_wall_fixture(5.5, 3.0, TINT_WARM);
        b.add(s);
    }

    // 10: Tall Landing Box Newel 6"x56"
    {
        let mut s = ItemSpec::new("hc-part-str-newel-land-6", "Tall Landing Box Newel 6\"x56\"", cat, 7.5, 56.0, 7.5, "railings", Mount::Floor)
            .slots(&[("post", "trim-white"), ("cap", "wood-oak")])
            .kw(&["landing newel", "tall newel", "box newel", "stair", "railing"])
            .price(245.0, 120.0);
        s.mesh.box_part(-3.5, 3.5, 0.0, 9.0, -3.5, 3.5, "post");
        s.mesh.box_part(-2.8, 2.8, 9.0, 50.5, -2.8, 2.8, "post");
        s.mesh.box_part(-3.4, 3.4, 50.5, 52.8, -3.4, 3.4, "post");
        s.mesh.box_part(-3.75, 3.75, 52.8, 54.8, -3.75, 3.75, "cap");
        s.mesh.rect_frustum(0.0, 0.0, 54.8, 56.0, 7.5, 7.5, 4.8, 4.8, "cap");
        s.sym.sym_square_post(7.5, 7.5);
        b.add(s);
    }

    // 11-13: Modern Steel, Brushed Stainless & Wrought-Iron Newels
    {
        let mut s = ItemSpec::new("hc-part-str-newel-steel-3", "Modern Square Steel Newel 3\"", cat, 5.0, 42.0, 5.0, "railings", Mount::Floor)
            .slots(&[("steel", "metal-black"), ("bolts", "metal-stainless")])
            .kw(&["newel", "steel", "modern", "black", "square", "railing", "post"])
            .price(165.0, 90.0);
        s.mesh.box_part(-2.5, 2.5, 0.0, 0.45, -2.5, 2.5, "steel");
        s.mesh.box_part(-1.5, 1.5, 0.45, 41.6, -1.5, 1.5, "steel");
        s.mesh.box_part(-1.7, 1.7, 41.6, 42.0, -1.7, 1.7, "steel");
        for &(bx, bz) in &[(-1.9, -1.9), (1.9, -1.9), (1.9, 1.9), (-1.9, 1.9)] {
            s.mesh.frustum(bx, bz, 0.45, 0.85, 0.22, 0.22, 0.22, 0.22, 6, 0.0, true, true, "bolts");
        }
        s.sym.sym_square_post(5.0, 5.0);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-newel-ss-2", "Brushed Stainless Round Rail Post 2\"", cat, 4.5, 42.0, 4.5, "railings", Mount::Floor)
            .slots(&[("steel", "metal-stainless")])
            .kw(&["newel", "stainless", "round post", "modern", "cable rail", "railing"])
            .price(185.0, 95.0);
        s.mesh.frustum(0.0, 0.0, 0.0, 0.8, 2.25, 2.25, 2.1, 2.1, 14, 0.0, true, true, "steel");
        s.mesh.frustum(0.0, 0.0, 0.8, 39.5, 1.0, 1.0, 1.0, 1.0, 14, 0.0, true, true, "steel");
        // Top rail saddle pin & U-cradle
        s.mesh.frustum(0.0, 0.0, 39.5, 41.2, 0.38, 0.38, 0.38, 0.38, 10, 0.0, true, true, "steel");
        s.mesh.box_part(-1.4, 1.4, 41.2, 42.0, -0.85, 0.85, "steel");
        s.sym.sym_round_col(4.5, 4.5, false);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-newel-iron-sc", "Wrought-Iron Scroll Starting Newel", cat, 9.0, 44.0, 5.0, "railings", Mount::Floor)
            .slots(&[("iron", "metal-black"), ("finial", "metal-brass")])
            .kw(&["newel", "wrought iron", "scroll", "volute", "stair", "railing"])
            .price(220.0, 110.0);
        s.mesh.box_part(-2.2, 2.2, 0.0, 0.5, -2.2, 2.2, "iron");
        s.mesh.box_part(-0.85, 0.85, 0.5, 41.5, -0.85, 0.85, "iron");
        // Decorative forged side scroll volute at base
        let scroll = [
            [0.8, 12.0, 0.0], [3.6, 9.5, 0.0], [4.2, 5.0, 0.0], [2.4, 2.2, 0.0], [1.4, 3.8, 0.0], [2.4, 5.2, 0.0],
        ];
        s.mesh.sweep_tube(&scroll, 0.32, 6, true, true, "iron");
        s.mesh.lathe(0.0, 0.0, &[(0.8, 41.5), (1.3, 42.8), (0.0, 44.0)], 10, "finial");
        s.sym.rect(-2.2, -2.2, 4.5, 2.2, Some(TINT_GRAY), INK, 1.1);
        b.add(s);
    }

    // 14-16: Exterior Deck Post Sleeves (4x4 Pyramid, 6x6 Ball Cap, 4x4 Solar Cap Light)
    for &(id, name, w, ball, cost) in &[
        ("hc-part-str-newel-deck-4", "Exterior Deck Post Sleeve 4x4", 6.0, false, 85.0),
        ("hc-part-str-newel-deck-6", "Exterior Porch Post Sleeve 6x6", 8.0, true, 125.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 42.0, w, "railings", Mount::Floor)
            .slots(&[("sleeve", "trim-white"), ("cap", "trim-cream")])
            .kw(&["deck post", "post sleeve", "porch", "exterior", "railing", "newel"])
            .price(cost, 65.0);
        let hs = w * 0.36;
        let hb = w * 0.5;
        s.mesh.box_part(-hb, hb, 0.0, 3.5, -hb, hb, "cap");
        s.mesh.box_part(-hs, hs, 3.5, 38.0, -hs, hs, "sleeve");
        s.mesh.box_part(-hb * 0.92, hb * 0.92, 38.0, 39.5, -hb * 0.92, hb * 0.92, "cap");
        if ball {
            s.mesh.lathe(0.0, 0.0, &[(1.2, 39.5), (2.2, 40.6), (2.0, 41.6), (0.0, 42.0)], 12, "cap");
        } else {
            s.mesh.rect_frustum(0.0, 0.0, 39.5, 42.0, w * 0.92, w * 0.92, 0.8, 0.8, "cap");
        }
        s.sym.sym_square_post(w, w);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-newel-solar-4", "Solar-Lit Deck Post with Cap Light 4x4", cat, 6.0, 43.0, 6.0, "railings", Mount::Floor)
            .slots(&[("sleeve", "decking-composite-brown"), ("cap", "metal-bronze"), ("lens", "light-diffuser")])
            .kw(&["deck post", "solar", "post cap light", "exterior", "railing"])
            .price(115.0, 70.0);
        s.mesh.box_part(-3.0, 3.0, 0.0, 3.2, -3.0, 3.0, "sleeve");
        s.mesh.box_part(-2.2, 2.2, 3.2, 38.5, -2.2, 2.2, "sleeve");
        s.mesh.box_part(-2.8, 2.8, 38.5, 39.5, -2.8, 2.8, "cap");
        s.mesh.box_part(-2.4, 2.4, 39.5, 41.2, -2.4, 2.4, "lens");
        s.mesh.rect_frustum(0.0, 0.0, 41.2, 43.0, 5.8, 5.8, 2.2, 2.2, "cap");
        s.sym.sym_square_post(6.0, 6.0);
        b.add(s);
    }
}

fn add_stair_balusters(b: &mut CatalogBuilder<'_>) {
    let cat = "Stairs/Balusters & Spindles";

    // 1-3: Square & Tapered Wood Balusters
    for &(id, name, w, tapered, cost) in &[
        ("hc-part-str-bal-sq-125", "Square Wood Baluster 1.25\"", 1.25, false, 12.0),
        ("hc-part-str-bal-sq-175", "Heavy Square Wood Baluster 1.75\"", 1.75, false, 18.0),
        ("hc-part-str-bal-taper", "Craftsman Tapered Wood Baluster", 1.75, true, 22.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 36.0, w, "railings", Mount::Floor)
            .slots(&[("wood", "wood-white-oak")])
            .kw(&["baluster", "spindle", "square", "wood", "stair", "railing"])
            .price(cost, 15.0);
        let hw = w * 0.5;
        if tapered {
            s.mesh.box_part(-hw, hw, 0.0, 7.0, -hw, hw, "wood");
            s.mesh.rect_frustum(0.0, 0.0, 7.0, 31.0, w, w, w * 0.65, w * 0.65, "wood");
            s.mesh.box_part(-hw * 0.65, hw * 0.65, 31.0, 36.0, -hw * 0.65, hw * 0.65, "wood");
        } else {
            s.mesh.box_part(-hw, hw, 0.0, 36.0, -hw, hw, "wood");
        }
        s.sym.sym_square_post(w, w);
        b.add(s);
    }

    // 4-6: Turned Wood Balusters (Colonial Vase, Georgian, Federal Fluted)
    for &(id, name, style, mat, cost) in &[
        ("hc-part-str-bal-col", "Colonial Vase Turned Baluster", 0u8, "trim-white", 16.0),
        ("hc-part-str-bal-georg", "Georgian Collar Turned Baluster", 1u8, "wood-cherry", 20.0),
        ("hc-part-str-bal-fed", "Federal Fluted Wood Baluster", 2u8, "trim-white", 24.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, 1.5, 36.0, 1.5, "railings", Mount::Floor)
            .slots(&[("wood", mat)])
            .kw(&["baluster", "spindle", "turned", "colonial", "stair", "railing"])
            .price(cost, 16.0);
        s.mesh.box_part(-0.7, 0.7, 0.0, 8.0, -0.7, 0.7, "wood");
        if style == 2 {
            s.mesh.fluted_shaft(0.0, 0.0, 8.0, 29.0, 0.68, 0.52, 8, 0.08, "wood");
            s.mesh.lathe(0.0, 0.0, &[(0.52, 29.0), (0.68, 30.2), (0.48, 31.5), (0.48, 36.0)], 10, "wood");
        } else if style == 0 {
            s.mesh.lathe(0.0, 0.0, &[
                (0.68, 8.0), (0.42, 9.8), (0.76, 13.5), (0.58, 17.5), (0.4, 23.0),
                (0.65, 25.5), (0.42, 28.0), (0.52, 31.0), (0.46, 36.0),
            ], 12, "wood");
        } else {
            s.mesh.lathe(0.0, 0.0, &[
                (0.68, 8.0), (0.52, 10.0), (0.72, 11.5), (0.48, 13.0), (0.56, 20.0),
                (0.72, 22.0), (0.46, 24.0), (0.68, 28.5), (0.48, 30.5), (0.48, 36.0),
            ], 12, "wood");
        }
        s.sym.sym_round_col(1.5, 1.5, true);
        b.add(s);
    }

    // 7-13: Wrought-Iron Balusters (Plain, Single-Basket, Double-Basket, Twist, Knuckle, S-Scroll, Oval)
    for &(id, name, style, cost) in &[
        ("hc-part-str-bal-iron-sq", "Plain Square Iron Baluster 1/2\"", 0u8, 14.0),
        ("hc-part-str-bal-iron-b1", "Single-Basket Wrought-Iron Baluster", 1u8, 20.0),
        ("hc-part-str-bal-iron-b2", "Double-Basket Wrought-Iron Baluster", 2u8, 24.0),
        ("hc-part-str-bal-iron-tw", "Single-Twist Iron Baluster", 3u8, 18.0),
        ("hc-part-str-bal-iron-kn", "Single-Knuckle Iron Baluster", 4u8, 18.0),
        ("hc-part-str-bal-iron-sc", "S-Scroll Wrought-Iron Baluster", 5u8, 26.0),
        ("hc-part-str-bal-iron-ov", "Ribbon Oval Iron Baluster", 6u8, 24.0),
    ] {
        let w = match style {
            5 => 4.2,
            6 => 3.2,
            1 | 2 => 2.6,
            _ => 1.5,
        };
        let d = if matches!(style, 1 | 2) { 2.6 } else { 1.5 };
        let mut s = ItemSpec::new(id, name, cat, w, 36.0, d, "railings", Mount::Floor)
            .slots(&[("iron", "metal-black"), ("shoe", "metal-gunmetal")])
            .kw(&["baluster", "iron", "wrought iron", "spindle", "stair", "railing"])
            .price(cost, 16.0);
        // Base & top mounting shoes
        s.mesh.box_part(-0.7, 0.7, 0.0, 1.1, -0.7, 0.7, "shoe");
        s.mesh.box_part(-0.7, 0.7, 34.9, 36.0, -0.7, 0.7, "shoe");
        match style {
            0 => s.mesh.box_part(-0.28, 0.28, 1.1, 34.9, -0.28, 0.28, "iron"),
            1 | 2 => {
                s.mesh.box_part(-0.26, 0.26, 1.1, 34.9, -0.26, 0.26, "iron");
                let centers: &[f64] = if style == 1 { &[18.0] } else { &[13.0, 24.0] };
                for &cy in centers {
                    for k in 0..4 {
                        let a = (k as f64) * PI * 0.5;
                        let (ca, sa) = (a.cos(), a.sin());
                        let pts = [
                            [0.0, cy - 3.2, 0.0],
                            [1.05 * ca, cy - 1.4, 1.05 * sa],
                            [1.15 * ca, cy, 1.15 * sa],
                            [1.05 * ca, cy + 1.4, 1.05 * sa],
                            [0.0, cy + 3.2, 0.0],
                        ];
                        s.mesh.sweep_tube(&pts, 0.14, 5, true, true, "iron");
                    }
                }
            }
            3 => {
                s.mesh.box_part(-0.28, 0.28, 1.1, 10.5, -0.28, 0.28, "iron");
                s.mesh.box_part(-0.28, 0.28, 25.5, 34.9, -0.28, 0.28, "iron");
                // Helical twisted section in center
                for k in 0..2 {
                    let phase = (k as f64) * PI;
                    let pts: Vec<[f64; 3]> = (0..=12).map(|i| {
                        let t = (i as f64) / 12.0;
                        let ang = phase + t * TAU * 1.5;
                        [0.32 * ang.cos(), 10.5 + t * 15.0, 0.32 * ang.sin()]
                    }).collect();
                    s.mesh.sweep_tube(&pts, 0.2, 5, true, true, "iron");
                }
            }
            4 => {
                s.mesh.frustum(0.0, 0.0, 1.1, 34.9, 0.28, 0.28, 0.28, 0.28, 8, 0.0, true, true, "iron");
                s.mesh.lathe(0.0, 0.0, &[(0.3, 15.5), (0.72, 17.0), (0.85, 18.0), (0.72, 19.0), (0.3, 20.5)], 10, "shoe");
            }
            5 => {
                s.mesh.box_part(-0.26, 0.26, 1.1, 8.5, -0.26, 0.26, "iron");
                s.mesh.box_part(-0.26, 0.26, 27.5, 34.9, -0.26, 0.26, "iron");
                let scroll = [
                    [0.0, 8.5, 0.0], [-1.7, 11.5, 0.0], [-1.5, 15.0, 0.0], [0.0, 18.0, 0.0],
                    [1.5, 21.0, 0.0], [1.7, 24.5, 0.0], [0.0, 27.5, 0.0],
                ];
                s.mesh.sweep_tube(&scroll, 0.26, 6, true, true, "iron");
            }
            _ => {
                s.mesh.box_part(-0.26, 0.26, 1.1, 10.0, -0.26, 0.26, "iron");
                s.mesh.box_part(-0.26, 0.26, 26.0, 34.9, -0.26, 0.26, "iron");
                let lloop = [[0.0, 10.0, 0.0], [-1.4, 14.0, 0.0], [-1.4, 22.0, 0.0], [0.0, 26.0, 0.0]];
                let rloop = [[0.0, 10.0, 0.0], [1.4, 14.0, 0.0], [1.4, 22.0, 0.0], [0.0, 26.0, 0.0]];
                s.mesh.sweep_tube(&lloop, 0.24, 6, true, true, "iron");
                s.mesh.sweep_tube(&rloop, 0.24, 6, true, true, "iron");
            }
        }
        s.sym.circle(0.0, 0.0, 0.7, Some(INK), INK, 0.9);
        b.add(s);
    }

    // 14: Stainless Cable Rail Intermediate Stanchion
    {
        let mut s = ItemSpec::new("hc-part-str-bal-cable", "Cable Rail Stainless Stanchion", cat, 2.5, 36.0, 2.5, "railings", Mount::Floor)
            .slots(&[("steel", "metal-stainless"), ("grommet", "metal-black")])
            .kw(&["cable rail", "stanchion", "intermediate post", "stainless", "railing"])
            .price(68.0, 35.0);
        s.mesh.box_part(-1.25, 1.25, 0.0, 0.35, -1.25, 1.25, "steel");
        s.mesh.box_part(-0.45, 0.45, 0.35, 36.0, -0.75, 0.75, "steel");
        for i in 0..9 {
            let y = 4.0 + (i as f64) * 3.5;
            s.mesh.cyl_seg([-0.6, y, 0.0], [0.6, y, 0.0], 0.16, 0.16, 6, true, true, "grommet");
        }
        s.sym.sym_square_post(2.5, 2.5);
        b.add(s);
    }

    // 15: Frameless Glass Pool/Deck Spigot Clamp
    {
        let mut s = ItemSpec::new("hc-part-str-bal-spigot", "Frameless Glass Rail Spigot Clamp", cat, 4.0, 7.0, 4.0, "railings", Mount::Floor)
            .slots(&[("steel", "metal-stainless"), ("gasket", "rubber-black")])
            .kw(&["spigot", "glass clamp", "frameless", "pool fence", "railing", "hardware"])
            .price(58.0, 35.0);
        s.mesh.box_part(-2.0, 2.0, 0.0, 0.6, -2.0, 2.0, "steel");
        s.mesh.box_part(-1.0, 1.0, 0.6, 3.0, -1.0, 1.0, "steel");
        // Split U-clamp jaws for glass slab
        s.mesh.box_part(-1.0, 1.0, 3.0, 7.0, -1.0, -0.32, "steel");
        s.mesh.box_part(-1.0, 1.0, 3.0, 7.0, 0.32, 1.0, "steel");
        s.mesh.box_part(-0.95, 0.95, 3.0, 6.8, -0.32, 0.32, "gasket");
        s.sym.sym_square_post(4.0, 4.0);
        b.add(s);
    }

    // 16: Exterior Cedar Deck Picket 2x2
    {
        let mut s = ItemSpec::new("hc-part-str-bal-picket", "Exterior Cedar Deck Picket 2x2", cat, 1.5, 36.0, 1.5, "railings", Mount::Floor)
            .slots(&[("wood", "wood-cedar")])
            .kw(&["picket", "baluster", "cedar", "deck", "exterior", "railing"])
            .price(8.0, 10.0);
        s.mesh.box_part(-0.75, 0.75, 0.0, 34.5, -0.75, 0.75, "wood");
        s.mesh.rect_frustum(0.0, 0.0, 34.5, 36.0, 1.5, 1.5, 0.5, 0.5, "wood");
        s.sym.sym_square_post(1.5, 1.5);
        b.add(s);
    }
}

fn add_stair_handrails(b: &mut CatalogBuilder<'_>) {
    let cat = "Stairs/Handrails & Brackets";

    // 1-5: Handrail Profile Runs 72" (Colonial 6010, Contemporary Square, Round Wood, Stainless Tube, Forged Iron)
    {
        let mut s = ItemSpec::new("hc-part-str-rail-6010-72", "Colonial 6010 Profiled Handrail 72\"", cat, 72.0, 2.4, 2.25, "railings", Mount::Wall)
            .elev(34.0)
            .slots(&[("wood", "wood-oak")])
            .kw(&["handrail", "6010", "colonial", "molded", "stair", "railing"])
            .price(95.0, 65.0);
        // Authentic breadloaf 6010 handrail cross-section in (y, z)
        let prof = [
            (0.0, -0.9), (0.0, 0.9), (0.8, 0.9), (1.1, 0.68), (1.55, 1.12),
            (2.1, 0.95), (2.4, 0.45), (2.4, -0.45), (2.1, -0.95),
            (1.55, -1.12), (1.1, -0.68), (0.8, -0.9),
        ];
        s.mesh.extrude_yz(&prof, -36.0, 36.0, "wood");
        s.sym.sym_box_detail(72.0, 2.25, TINT_WARM);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-rail-mod-72", "Contemporary Square-Top Handrail 72\"", cat, 72.0, 2.0, 2.4, "railings", Mount::Wall)
            .elev(34.0)
            .slots(&[("wood", "wood-white-oak")])
            .kw(&["handrail", "modern", "contemporary", "square", "stair", "railing"])
            .price(98.0, 65.0);
        let prof = [(0.0, -1.0), (0.0, 1.0), (1.7, 1.2), (2.0, 1.0), (2.0, -1.0), (1.7, -1.2)];
        s.mesh.extrude_yz(&prof, -36.0, 36.0, "wood");
        s.sym.sym_box_detail(72.0, 2.4, TINT_WARM);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-rail-rnd-72", "Round Wood Grip Handrail 1.75\" (72\")", cat, 72.0, 1.75, 1.75, "railings", Mount::Wall)
            .elev(34.0)
            .slots(&[("wood", "wood-maple")])
            .kw(&["handrail", "round", "ada", "grip", "stair", "railing"])
            .price(78.0, 55.0);
        s.mesh.cyl_seg([-36.0, 0.875, 0.0], [36.0, 0.875, 0.0], 0.875, 0.875, 12, true, true, "wood");
        s.sym.sym_box_detail(72.0, 1.75, TINT_WARM);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-rail-ss-72", "Brushed Stainless Tube Handrail 72\"", cat, 72.0, 1.5, 1.5, "railings", Mount::Wall)
            .elev(34.0)
            .slots(&[("steel", "metal-stainless")])
            .kw(&["handrail", "stainless", "tube", "modern", "ada", "railing"])
            .price(125.0, 65.0);
        s.mesh.cyl_seg([-36.0, 0.75, 0.0], [36.0, 0.75, 0.0], 0.75, 0.75, 12, true, true, "steel");
        s.sym.sym_box_detail(72.0, 1.5, TINT_GRAY);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-rail-iron-72", "Molded Wrought-Iron Cap Rail 72\"", cat, 72.0, 1.25, 2.0, "railings", Mount::Wall)
            .elev(34.0)
            .slots(&[("iron", "metal-black")])
            .kw(&["handrail", "wrought iron", "cap rail", "molded", "railing"])
            .price(110.0, 65.0);
        let prof = [(0.0, -0.7), (0.0, 0.7), (0.6, 1.0), (1.05, 0.85), (1.25, 0.4), (1.25, -0.4), (1.05, -0.85), (0.6, -1.0)];
        s.mesh.extrude_yz(&prof, -36.0, 36.0, "iron");
        s.sym.sym_box_detail(72.0, 2.0, TINT_GRAY);
        b.add(s);
    }

    // 6-10: Handrail Fittings (Left/Right Volutes, Gooseneck, Turnout, Wall-Return)
    for &(id, name, mirror) in &[
        ("hc-part-str-fit-volute-l", "Handrail Left-Hand Volute Fitting", -1.0_f64),
        ("hc-part-str-fit-volute-r", "Handrail Right-Hand Volute Fitting", 1.0_f64),
    ] {
        let mut s = ItemSpec::new(id, name, cat, 11.0, 2.5, 8.0, "railings", Mount::Floor)
            .elev(34.0)
            .slots(&[("wood", "wood-oak")])
            .kw(&["volute", "handrail fitting", "scroll", "starting", "stair"])
            .price(145.0, 85.0);
        let pts: Vec<[f64; 3]> = (0..=16).map(|i| {
            let t = (i as f64) / 16.0;
            let a = t * TAU * 1.15;
            let r = 3.6 * (1.0 - t * 0.72);
            [mirror * (-4.5 + t * 5.0 + r * a.cos()), 1.25, r * a.sin()]
        }).collect();
        s.mesh.sweep_tube(&pts, 1.0, 8, true, true, "wood");
        s.sym.circle(mirror * 1.5, 0.0, 3.6, Some(TINT_WARM), INK, 1.1);
        s.sym.circle(mirror * 1.5, 0.0, 1.6, None, MID, 0.7);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-fit-goose", "Handrail 90-Degree Gooseneck Fitting", cat, 10.0, 12.0, 2.4, "railings", Mount::Floor)
            .elev(30.0)
            .slots(&[("wood", "wood-oak")])
            .kw(&["gooseneck", "handrail fitting", "elbow", "landing", "stair"])
            .price(125.0, 75.0);
        let pts = [
            [-4.8, 1.2, 0.0], [-1.5, 3.0, 0.0], [0.0, 6.0, 0.0], [0.8, 9.8, 0.0], [4.8, 10.8, 0.0],
        ];
        s.mesh.sweep_tube(&pts, 1.05, 8, true, true, "wood");
        s.sym.sym_box_detail(10.0, 2.4, TINT_WARM);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-fit-turnout", "Handrail Starting Turnout Fitting", cat, 10.0, 2.4, 6.0, "railings", Mount::Floor)
            .elev(34.0)
            .slots(&[("wood", "wood-oak")])
            .kw(&["turnout", "handrail fitting", "easing", "stair", "railing"])
            .price(95.0, 65.0);
        let pts = [[-4.8, 1.2, 0.0], [-1.2, 1.2, 0.0], [1.8, 1.2, 1.0], [4.2, 1.2, 2.4]];
        s.mesh.sweep_tube(&pts, 1.05, 8, true, true, "wood");
        s.sym.poly(&[(-4.8, -1.0), (1.5, -1.0), (4.5, 2.2), (3.5, 3.0), (0.8, 1.0), (-4.8, 1.0)], Some(TINT_WARM), INK, 1.1, true);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-fit-return", "Wall-Return Handrail End Rosette", cat, 4.5, 4.5, 4.0, "railings", Mount::Wall)
            .elev(34.0)
            .slots(&[("wood", "wood-oak"), ("rosette", "wood-walnut")])
            .kw(&["wall return", "rosette", "ada", "handrail", "end cap", "stair"])
            .price(48.0, 40.0);
        s.mesh.box_part(-2.25, 2.25, 0.0, 4.5, -2.0, -1.35, "rosette");
        let ret = [[0.0, 2.25, -1.35], [0.0, 2.25, 1.2], [2.2, 2.25, 1.2]];
        s.mesh.sweep_tube(&ret, 0.9, 8, true, true, "wood");
        s.sym.sym_wall_fixture(4.5, 4.0, TINT_WARM);
        b.add(s);
    }

    // 11-13: Wall-Mounted Handrail Brackets (Cast Brass, Matte Black, ADA Stainless)
    for &(id, name, mat, modern, cost) in &[
        ("hc-part-str-hbrk-brass", "Heavy Cast Brass Handrail Bracket", "metal-brass", false, 28.0),
        ("hc-part-str-hbrk-black", "Modern Matte Black Handrail Bracket", "metal-black", true, 24.0),
        ("hc-part-str-hbrk-ss", "ADA Stainless Handrail Bracket", "metal-stainless", true, 32.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, 2.4, 3.8, 3.6, "railings", Mount::Wall)
            .elev(32.0)
            .slots(&[("metal", mat)])
            .kw(&["handrail bracket", "wall bracket", "stair hardware", "railing"])
            .price(cost, 25.0);
        if modern {
            s.mesh.box_part(-1.1, 1.1, 0.0, 3.0, -1.8, -1.45, "metal");
            let arm = [[0.0, 1.1, -1.45], [0.0, 1.1, 0.9], [0.0, 3.4, 0.9]];
            s.mesh.sweep_tube(&arm, 0.28, 8, true, true, "metal");
        } else {
            s.mesh.cyl_seg([0.0, 1.5, -1.8], [0.0, 1.5, -1.4], 1.2, 1.2, 12, true, true, "metal");
            let arm = [[0.0, 1.5, -1.4], [0.0, 0.8, 0.2], [0.0, 2.0, 1.1], [0.0, 3.5, 1.1]];
            s.mesh.sweep_tube(&arm, 0.3, 8, true, true, "metal");
        }
        s.mesh.box_part(-1.0, 1.0, 3.3, 3.8, 0.2, 1.8, "metal");
        s.sym.sym_wall_fixture(2.4, 3.6, TINT_GRAY);
        b.add(s);
    }

    // 14-16: Complete Wall-Mounted Stair Handrail Kits (36", 72", 96")
    for &(id, name, w, brackets, cost) in &[
        ("hc-part-str-wrail-36", "Wall-Mounted Stair Handrail Kit 36\"", 36.0, 2usize, 115.0),
        ("hc-part-str-wrail-72", "Wall-Mounted Stair Handrail Kit 72\"", 72.0, 3usize, 185.0),
        ("hc-part-str-wrail-96", "Wall-Mounted Stair Handrail Kit 96\"", 96.0, 4usize, 235.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 4.5, 4.0, "railings", Mount::Wall)
            .elev(34.0)
            .slots(&[("rail", "wood-white-oak"), ("bracket", "metal-black")])
            .kw(&["wall handrail", "grab rail", "stair rail", "ada", "railing kit"])
            .price(cost, 85.0);
        let hw = w * 0.5;
        let path = [
            [-hw + 0.5, 3.5, -2.0], [-hw + 0.5, 3.5, 1.1],
            [hw - 0.5, 3.5, 1.1], [hw - 0.5, 3.5, -2.0],
        ];
        s.mesh.sweep_tube(&path, 0.85, 10, true, true, "rail");
        for i in 0..brackets {
            let x = -hw + 6.0 + (w - 12.0) * (i as f64) / ((brackets - 1) as f64);
            s.mesh.box_part(x - 0.8, x + 0.8, 0.0, 2.6, -2.0, -1.65, "bracket");
            let arm = [[x, 1.0, -1.65], [x, 1.0, 1.1], [x, 2.8, 1.1]];
            s.mesh.sweep_tube(&arm, 0.25, 6, true, true, "bracket");
        }
        s.sym.poly(&[(-hw, -2.0), (-hw, 1.2), (hw, 1.2), (hw, -2.0)], None, INK, 1.3, false);
        b.add(s);
    }

    // 17-18: Exterior Entry Step Wrought-Iron Grab Rails (2-Step and 3-Step)
    for &(id, name, w, rise, cost) in &[
        ("hc-part-str-step-rail-2", "Exterior 2-Step Wrought-Iron Handrail", 30.0, 14.0, 185.0),
        ("hc-part-str-step-rail-3", "Exterior 3-Step Wrought-Iron Handrail", 42.0, 21.0, 240.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 36.0 + rise, 4.0, "railings", Mount::Floor)
            .slots(&[("iron", "metal-black")])
            .kw(&["step rail", "porch rail", "wrought iron", "exterior", "handrail", "grab rail"])
            .price(cost, 120.0);
        let hw = w * 0.5;
        // Front low post + rear high post with base flanges
        s.mesh.box_part(-hw, -hw + 4.0, 0.0, 0.45, -2.0, 2.0, "iron");
        s.mesh.box_part(-hw + 1.4, -hw + 2.6, 0.45, 36.0, -0.6, 0.6, "iron");
        s.mesh.box_part(hw - 4.0, hw, rise, rise + 0.45, -2.0, 2.0, "iron");
        s.mesh.box_part(hw - 2.6, hw - 1.4, rise + 0.45, 36.0 + rise, -0.6, 0.6, "iron");
        // Sloped top handrail with front decorative scroll + lower parallel bar
        let top = [
            [-hw - 2.5, 33.0, 0.0], [-hw - 1.0, 35.8, 0.0], [-hw + 2.0, 36.0, 0.0],
            [hw - 2.0, 36.0 + rise, 0.0], [hw + 1.5, 36.0 + rise, 0.0],
        ];
        s.mesh.sweep_tube(&top, 0.65, 8, true, true, "iron");
        s.mesh.cyl_seg([-hw + 2.0, 26.0, 0.0], [hw - 2.0, 26.0 + rise, 0.0], 0.35, 0.35, 6, true, true, "iron");
        s.sym.sym_rail_run(w, 4.0, 2);
        b.add(s);
    }
}

fn add_stair_guardrails(b: &mut CatalogBuilder<'_>) {
    let cat = "Stairs/Guardrails & Panels";

    // 1-2: Traditional Wood Balustrade Sections (48" and 72")
    for &(id, name, w, nbal, cost) in &[
        ("hc-part-str-grd-wood-48", "Traditional Wood Balustrade 48\"x36\"", 48.0, 9usize, 320.0),
        ("hc-part-str-grd-wood-72", "Traditional Wood Balustrade 72\"x36\"", 72.0, 14usize, 460.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 36.0, 4.5, "railings", Mount::Floor)
            .slots(&[("rail", "wood-oak"), ("baluster", "trim-white"), ("post", "wood-oak")])
            .kw(&["guardrail", "balustrade", "wood railing", "stair", "balcony", "railing"])
            .price(cost, 160.0);
        let hw = w * 0.5;
        for &px in &[-hw + 2.0, hw - 2.0] {
            s.mesh.box_part(px - 2.0, px + 2.0, 0.0, 36.0, -2.0, 2.0, "post");
            s.mesh.box_part(px - 2.25, px + 2.25, 34.5, 36.0, -2.25, 2.25, "rail");
        }
        s.mesh.box_part(-hw + 2.0, hw - 2.0, 33.2, 35.6, -1.25, 1.25, "rail");
        s.mesh.box_part(-hw + 2.0, hw - 2.0, 2.2, 3.8, -1.1, 1.1, "rail");
        let span = w - 8.0;
        for i in 0..nbal {
            let x = -hw + 4.0 + span * (i as f64 + 0.5) / (nbal as f64);
            s.mesh.box_part(x - 0.55, x + 0.55, 3.8, 33.2, -0.55, 0.55, "baluster");
        }
        s.sym.sym_rail_run(w, 4.5, 2);
        b.add(s);
    }

    // 3-4: Wrought-Iron Picket Guardrails (48"x36" and 72"x42")
    for &(id, name, w, h, nbal, cost) in &[
        ("hc-part-str-grd-iron-48", "Wrought-Iron Picket Guardrail 48\"x36\"", 48.0, 36.0, 10usize, 340.0),
        ("hc-part-str-grd-iron-72", "Wrought-Iron Picket Guardrail 72\"x42\"", 72.0, 42.0, 15usize, 510.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, h, 3.0, "railings", Mount::Floor)
            .slots(&[("iron", "metal-black")])
            .kw(&["guardrail", "wrought iron", "picket", "balcony", "stair", "railing"])
            .price(cost, 170.0);
        let hw = w * 0.5;
        for &px in &[-hw + 1.2, hw - 1.2] {
            s.mesh.box_part(px - 1.2, px + 1.2, 0.0, h, -1.2, 1.2, "iron");
        }
        s.mesh.box_part(-hw, hw, h - 1.5, h, -1.1, 1.1, "iron");
        s.mesh.box_part(-hw + 1.2, hw - 1.2, 3.0, 4.2, -0.7, 0.7, "iron");
        let span = w - 4.8;
        for i in 0..nbal {
            let x = -hw + 2.4 + span * (i as f64 + 0.5) / (nbal as f64);
            s.mesh.box_part(x - 0.28, x + 0.28, 4.2, h - 1.5, -0.28, 0.28, "iron");
        }
        s.sym.sym_rail_run(w, 3.0, 2);
        b.add(s);
    }

    // 5-6: Modern Horizontal Steel Bar Railings (48"x36" and 72"x42")
    for &(id, name, w, h, bars, cost) in &[
        ("hc-part-str-grd-horiz-48", "Horizontal Steel Bar Railing 48\"x36\"", 48.0, 36.0, 7usize, 390.0),
        ("hc-part-str-grd-horiz-72", "Horizontal Steel Bar Railing 72\"x42\"", 72.0, 42.0, 8usize, 560.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, h, 3.5, "railings", Mount::Floor)
            .slots(&[("steel", "metal-black"), ("cap", "wood-white-oak")])
            .kw(&["horizontal railing", "modern", "steel bar", "guardrail", "stair"])
            .price(cost, 180.0);
        let hw = w * 0.5;
        for &px in &[-hw + 1.25, hw - 1.25] {
            s.mesh.box_part(px - 1.0, px + 1.0, 0.0, h - 1.5, -1.0, 1.0, "steel");
        }
        s.mesh.box_part(-hw, hw, h - 1.6, h, -1.4, 1.4, "cap");
        for i in 0..bars {
            let y = 4.0 + (h - 8.5) * (i as f64) / ((bars - 1) as f64);
            s.mesh.box_part(-hw + 1.0, hw - 1.0, y - 0.25, y + 0.25, -0.25, 0.25, "steel");
        }
        s.sym.sym_rail_run(w, 3.5, 2);
        b.add(s);
    }

    // 7-8: Stainless Cable Railing Sections (48"x36" and 72"x42")
    for &(id, name, w, h, cables, cost) in &[
        ("hc-part-str-grd-cable-48", "Stainless Cable Railing 48\"x36\"", 48.0, 36.0, 9usize, 440.0),
        ("hc-part-str-grd-cable-72", "Stainless Cable Railing 72\"x42\"", 72.0, 42.0, 11usize, 620.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, h, 3.5, "railings", Mount::Floor)
            .slots(&[("post", "metal-black"), ("cable", "metal-stainless"), ("cap", "wood-cedar")])
            .kw(&["cable railing", "wire rail", "stainless", "deck", "modern", "guardrail"])
            .price(cost, 210.0);
        let hw = w * 0.5;
        for &px in &[-hw + 1.25, hw - 1.25] {
            s.mesh.box_part(px - 1.0, px + 1.0, 0.0, h - 1.6, -1.0, 1.0, "post");
        }
        s.mesh.box_part(-hw, hw, h - 1.6, h, -1.5, 1.5, "cap");
        for i in 0..cables {
            let y = 3.5 + (h - 7.0) * (i as f64) / ((cables - 1) as f64);
            s.mesh.cyl_seg([-hw + 1.0, y, 0.0], [hw - 1.0, y, 0.0], 0.12, 0.12, 5, true, true, "cable");
        }
        s.sym.sym_rail_run(w, 3.5, 2);
        b.add(s);
    }

    // 9-10: Frameless Tempered Glass Guardrails (48"x36" and 72"x42")
    for &(id, name, w, h, cost) in &[
        ("hc-part-str-grd-glass-48", "Frameless Glass Guardrail 48\"x36\"", 48.0, 36.0, 580.0),
        ("hc-part-str-grd-glass-72", "Frameless Glass Guardrail 72\"x42\"", 72.0, 42.0, 840.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, h, 3.0, "railings", Mount::Floor)
            .slots(&[("shoe", "metal-aluminum"), ("glass", "glass-clear"), ("cap", "metal-stainless")])
            .kw(&["glass railing", "frameless", "guardrail", "balcony", "modern", "deck"])
            .price(cost, 240.0);
        let hw = w * 0.5;
        s.mesh.box_part(-hw, hw, 0.0, 4.2, -1.5, 1.5, "shoe");
        s.mesh.box_part(-hw + 0.3, hw - 0.3, 4.2, h - 0.8, -0.32, 0.32, "glass");
        s.mesh.box_part(-hw, hw, h - 0.9, h, -0.65, 0.65, "cap");
        s.sym.rect(-hw, -1.5, hw, 1.5, Some(TINT_COOL), INK, 1.1);
        s.sym.line(-hw, 0.0, hw, 0.0, BLUE_ACC, 0.9);
        b.add(s);
    }

    // 11: Post-and-Clamp Glass Guardrail 48"x36"
    {
        let mut s = ItemSpec::new("hc-part-str-grd-postgl-48", "Post-and-Clamp Glass Guardrail 48\"x36\"", cat, 48.0, 36.0, 3.5, "railings", Mount::Floor)
            .slots(&[("post", "metal-stainless"), ("glass", "glass-clear")])
            .kw(&["glass railing", "post", "clamp", "stainless", "guardrail", "modern"])
            .price(520.0, 220.0);
        for &px in &[-22.5, 22.5] {
            s.mesh.frustum(px, 0.0, 0.0, 34.5, 1.0, 1.0, 1.0, 1.0, 10, 0.0, true, true, "post");
            s.mesh.frustum(px, 0.0, 0.0, 0.7, 2.0, 2.0, 1.8, 1.8, 10, 0.0, true, true, "post");
            for &cy in &[8.0, 28.0] {
                let cx = if px < 0.0 { px + 1.4 } else { px - 1.4 };
                s.mesh.box_part(cx - 0.9, cx + 0.9, cy - 1.1, cy + 1.1, -0.7, 0.7, "post");
            }
        }
        s.mesh.cyl_seg([-24.0, 35.2, 0.0], [24.0, 35.2, 0.0], 0.85, 0.85, 10, true, true, "post");
        s.mesh.box_part(-20.8, 20.8, 3.5, 32.5, -0.28, 0.28, "glass");
        s.sym.sym_rail_run(48.0, 3.5, 2);
        b.add(s);
    }

    // 12: Chippendale Fretwork Deck Rail 48"x36"
    {
        let mut s = ItemSpec::new("hc-part-str-grd-chip-48", "Chippendale Fretwork Deck Rail 48\"x36\"", cat, 48.0, 36.0, 4.5, "railings", Mount::Floor)
            .slots(&[("frame", "trim-white"), ("fret", "paint-white")])
            .kw(&["chippendale", "fretwork", "porch railing", "deck", "traditional", "lattice"])
            .price(390.0, 180.0);
        for &px in &[-22.0, 22.0] {
            s.mesh.box_part(px - 2.0, px + 2.0, 0.0, 36.0, -2.0, 2.0, "frame");
        }
        s.mesh.box_part(-24.0, 24.0, 33.5, 36.0, -2.0, 2.0, "frame");
        s.mesh.box_part(-22.0, 22.0, 3.0, 5.2, -1.5, 1.5, "frame");
        // Chippendale X-cross + diamond fretwork bars
        s.mesh.cyl_seg([-20.0, 5.2, 0.0], [20.0, 33.5, 0.0], 0.6, 0.6, 4, true, true, "fret");
        s.mesh.cyl_seg([20.0, 5.2, 0.0], [-20.0, 33.5, 0.0], 0.6, 0.6, 4, true, true, "fret");
        s.mesh.cyl_seg([0.0, 5.2, 0.0], [20.0, 19.3, 0.0], 0.5, 0.5, 4, true, true, "fret");
        s.mesh.cyl_seg([0.0, 5.2, 0.0], [-20.0, 19.3, 0.0], 0.5, 0.5, 4, true, true, "fret");
        s.mesh.cyl_seg([0.0, 33.5, 0.0], [20.0, 19.3, 0.0], 0.5, 0.5, 4, true, true, "fret");
        s.mesh.cyl_seg([0.0, 33.5, 0.0], [-20.0, 19.3, 0.0], 0.5, 0.5, 4, true, true, "fret");
        s.mesh.box_part(-0.6, 0.6, 5.2, 33.5, -0.6, 0.6, "fret");
        s.sym.sym_rail_run(48.0, 4.5, 2);
        b.add(s);
    }

    // 13: Craftsman Slat Porch Railing 48"x36"
    {
        let mut s = ItemSpec::new("hc-part-str-grd-craft-48", "Craftsman Slat Porch Railing 48\"x36\"", cat, 48.0, 36.0, 4.5, "railings", Mount::Floor)
            .slots(&[("rail", "wood-cedar"), ("slats", "wood-cedar")])
            .kw(&["craftsman", "slat railing", "cedar", "porch", "deck", "guardrail"])
            .price(310.0, 150.0);
        for &px in &[-22.0, 22.0] {
            s.mesh.box_part(px - 2.0, px + 2.0, 0.0, 36.0, -2.0, 2.0, "rail");
        }
        s.mesh.box_part(-24.0, 24.0, 33.2, 36.0, -2.25, 2.25, "rail");
        s.mesh.box_part(-22.0, 22.0, 3.0, 5.5, -1.6, 1.6, "rail");
        for i in 0..7 {
            let x = -18.0 + (i as f64) * 6.0;
            s.mesh.box_part(x - 1.75, x + 1.75, 5.5, 33.2, -0.5, 0.5, "slats");
        }
        s.sym.sym_rail_run(48.0, 4.5, 2);
        b.add(s);
    }

    // 14: Timber & Welded-Mesh (Hog-Wire) Deck Railing 48"x36"
    {
        let mut s = ItemSpec::new("hc-part-str-grd-hog-48", "Timber & Welded-Mesh Deck Railing 48\"x36\"", cat, 48.0, 36.0, 4.5, "railings", Mount::Floor)
            .slots(&[("wood", "wood-cedar"), ("wire", "metal-black")])
            .kw(&["hog wire", "welded mesh", "farmhouse", "deck railing", "cedar", "guardrail"])
            .price(295.0, 145.0);
        for &px in &[-22.0, 22.0] {
            s.mesh.box_part(px - 2.0, px + 2.0, 0.0, 36.0, -2.0, 2.0, "wood");
        }
        s.mesh.box_part(-24.0, 24.0, 33.5, 36.0, -2.2, 2.2, "wood");
        s.mesh.box_part(-22.0, 22.0, 3.0, 5.0, -1.5, 1.5, "wood");
        // Grid wire infill
        for i in 0..9 {
            let x = -18.0 + (i as f64) * 4.5;
            s.mesh.box_part(x - 0.14, x + 0.14, 5.0, 33.5, -0.14, 0.14, "wire");
        }
        for j in 0..6 {
            let y = 9.0 + (j as f64) * 4.5;
            s.mesh.box_part(-20.0, 20.0, y - 0.14, y + 0.14, -0.14, 0.14, "wire");
        }
        s.sym.sym_rail_run(48.0, 4.5, 2);
        b.add(s);
    }

    // 15-16: Juliet Balcony Railings (Wrought Iron 48" & Glass-Steel 72")
    {
        let mut s = ItemSpec::new("hc-part-str-grd-juliet-48", "Juliet Balcony Wrought-Iron Rail 48\"", cat, 48.0, 40.0, 10.0, "railings", Mount::Wall)
            .elev(0.0)
            .slots(&[("iron", "metal-black")])
            .kw(&["juliet balcony", "french balcony", "wrought iron", "window rail", "exterior"])
            .price(460.0, 190.0);
        // Projecting U-shaped balcony frame
        s.mesh.box_part(-24.0, 24.0, 38.2, 40.0, 3.8, 5.0, "iron");
        s.mesh.box_part(-24.0, 24.0, 0.0, 1.5, 3.8, 5.0, "iron");
        for &sx in &[-24.0, 23.0] {
            s.mesh.box_part(sx, sx + 1.0, 38.2, 40.0, -5.0, 5.0, "iron");
            s.mesh.box_part(sx, sx + 1.0, 0.0, 1.5, -5.0, 5.0, "iron");
            s.mesh.box_part(sx, sx + 1.0, 0.0, 40.0, -5.0, -4.0, "iron");
            s.mesh.box_part(sx, sx + 1.0, 0.0, 40.0, 4.0, 5.0, "iron");
        }
        for i in 0..10 {
            let x = -20.5 + (i as f64) * 4.55;
            s.mesh.box_part(x - 0.28, x + 0.28, 1.5, 38.2, 4.1, 4.7, "iron");
        }
        s.sym.poly(&[(-24.0, -5.0), (-24.0, 5.0), (24.0, 5.0), (24.0, -5.0)], Some(TINT_GRAY), INK, 1.2, false);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-grd-juliet-72", "Juliet Balcony Glass & Steel Rail 72\"", cat, 72.0, 42.0, 6.0, "railings", Mount::Wall)
            .elev(0.0)
            .slots(&[("steel", "metal-stainless"), ("glass", "glass-clear")])
            .kw(&["juliet balcony", "glass", "modern", "french door", "exterior", "guardrail"])
            .price(680.0, 240.0);
        s.mesh.box_part(-36.0, 36.0, 0.0, 40.5, 1.6, 2.3, "glass");
        s.mesh.box_part(-36.0, 36.0, 40.5, 42.0, 1.2, 2.7, "steel");
        for &sx in &[-33.0, 33.0] {
            for &sy in &[6.0, 34.0] {
                s.mesh.cyl_seg([sx, sy, -3.0], [sx, sy, 2.8], 0.9, 0.9, 10, true, true, "steel");
            }
        }
        s.sym.rect(-36.0, 1.0, 36.0, 3.0, Some(TINT_COOL), INK, 1.1);
        b.add(s);
    }

    // 17: Landing Guardrail 90-Degree Corner Return 36"
    {
        let mut s = ItemSpec::new("hc-part-str-grd-corner-36", "Landing Guardrail 90-Deg Corner 36\"", cat, 36.0, 36.0, 36.0, "railings", Mount::Floor)
            .slots(&[("post", "wood-oak"), ("baluster", "metal-black")])
            .kw(&["corner railing", "landing", "guardrail", "90 degree", "balustrade", "stair"])
            .price(420.0, 190.0);
        // Corner newel at (-16, -16), runs along +X to +18 and +Z to +18
        s.mesh.box_part(-18.0, -14.0, 0.0, 36.0, -18.0, -14.0, "post");
        s.mesh.box_part(-18.0, 18.0, 33.5, 36.0, -17.5, -14.5, "post");
        s.mesh.box_part(-17.5, -14.5, 33.5, 36.0, -18.0, 18.0, "post");
        s.mesh.box_part(-14.0, 18.0, 2.2, 3.8, -17.0, -15.0, "post");
        s.mesh.box_part(-17.0, -15.0, 2.2, 3.8, -14.0, 18.0, "post");
        for i in 0..7 {
            let off = -11.0 + (i as f64) * 4.5;
            s.mesh.box_part(off - 0.3, off + 0.3, 3.8, 33.5, -16.3, -15.7, "baluster");
            s.mesh.box_part(-16.3, -15.7, 3.8, 33.5, off - 0.3, off + 0.3, "baluster");
        }
        s.sym.rect(-18.0, -18.0, 18.0, -14.0, Some(TINT_WARM), INK, 1.1);
        s.sym.rect(-18.0, -14.0, -14.0, 18.0, Some(TINT_WARM), INK, 1.1);
        b.add(s);
    }

    // 18: Deck / Stair Safety Railing Gate 36"
    {
        let mut s = ItemSpec::new("hc-part-str-grd-gate-36", "Safety Railing Gate 36\"x36\"", cat, 36.0, 36.0, 3.0, "railings", Mount::Floor)
            .slots(&[("frame", "metal-black"), ("latch", "metal-brass")])
            .kw(&["railing gate", "deck gate", "stair gate", "safety", "picket"])
            .price(210.0, 95.0);
        s.mesh.box_part(-18.0, -16.2, 0.0, 36.0, -1.0, 1.0, "frame");
        s.mesh.box_part(16.2, 18.0, 0.0, 36.0, -1.0, 1.0, "frame");
        s.mesh.box_part(-16.2, 16.2, 2.5, 4.0, -0.8, 0.8, "frame");
        s.mesh.box_part(-16.2, 16.2, 34.0, 36.0, -1.0, 1.0, "frame");
        for i in 0..7 {
            let x = -13.0 + (i as f64) * 4.33;
            s.mesh.box_part(x - 0.28, x + 0.28, 4.0, 34.0, -0.28, 0.28, "frame");
        }
        // Latch & hinges
        s.mesh.box_part(14.5, 17.5, 29.0, 32.0, -1.4, 1.4, "latch");
        s.mesh.box_part(-18.4, -17.4, 6.0, 9.0, -1.2, 1.2, "latch");
        s.mesh.box_part(-18.4, -17.4, 27.0, 30.0, -1.2, 1.2, "latch");
        s.sym.sym_rail_run(36.0, 3.0, 2);
        b.add(s);
    }
}

fn add_stair_treads_stringers(b: &mut CatalogBuilder<'_>) {
    let cat = "Stairs/Treads, Risers & Stringers";

    // 1-2: Bullnose Starting Steps (Single-End & Double-End)
    for &(id, name, w, double, cost) in &[
        ("hc-part-str-trd-bull-1", "Single-End Bullnose Starting Step 42\"", 42.0, false, 240.0),
        ("hc-part-str-trd-bull-2", "Double-End Bullnose Starting Step 48\"", 48.0, true, 295.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 7.5, 13.0, "stairs", Mount::Floor)
            .slots(&[("tread", "wood-oak"), ("riser", "trim-white")])
            .kw(&["starting step", "bullnose", "stair tread", "foyer", "stair"])
            .price(cost, 130.0);
        let hw = w * 0.5;
        let r_end = 6.2;
        let x_left = -hw + r_end;
        let x_right = if double { hw - r_end } else { hw };
        // Main rectangular riser & tread
        s.mesh.box_part(x_left, x_right, 0.0, 6.4, -5.5, 5.2, "riser");
        s.mesh.box_part(x_left, x_right, 6.4, 7.5, -6.2, 6.5, "tread");
        // Rounded D-end bullnose on left (and right when double)
        s.mesh.frustum(x_left, 0.0, 0.0, 6.4, 5.2, 5.2, 5.2, 5.2, 14, 0.0, true, true, "riser");
        s.mesh.frustum(x_left, 0.15, 6.4, 7.5, 6.3, 6.3, 6.3, 6.3, 14, 0.0, true, true, "tread");
        if double {
            s.mesh.frustum(x_right, 0.0, 0.0, 6.4, 5.2, 5.2, 5.2, 5.2, 14, 0.0, true, true, "riser");
            s.mesh.frustum(x_right, 0.15, 6.4, 7.5, 6.3, 6.3, 6.3, 6.3, 14, 0.0, true, true, "tread");
        }
        s.sym.rect(x_left, -6.2, x_right, 6.5, Some(TINT_WARM), INK, 1.1);
        s.sym.circle(x_left, 0.15, 6.3, Some(TINT_WARM), INK, 1.1);
        if double {
            s.sym.circle(x_right, 0.15, 6.3, Some(TINT_WARM), INK, 1.1);
        }
        b.add(s);
    }

    // 3: Curved Flared Starting Step 48"
    {
        let mut s = ItemSpec::new("hc-part-str-trd-curve", "Curved Flared Starting Step 48\"", cat, 48.0, 7.5, 16.0, "stairs", Mount::Floor)
            .slots(&[("tread", "wood-cherry"), ("riser", "trim-white")])
            .kw(&["starting step", "curved", "flared", "foyer", "stair tread"])
            .price(340.0, 150.0);
        let poly = [
            (-24.0, -6.0), (24.0, -6.0), (24.0, 4.0), (16.0, 7.5),
            (0.0, 8.0), (-16.0, 7.5), (-24.0, 4.0),
        ];
        let inner: Vec<(f64, f64)> = poly.iter().map(|&(x, z)| (x * 0.94, z - 0.8)).collect();
        s.mesh.extrude_xz(&inner, 0.0, 6.4, "riser");
        s.mesh.extrude_xz(&poly, 6.4, 7.5, "tread");
        s.sym.poly(&poly, Some(TINT_WARM), INK, 1.1, true);
        b.add(s);
    }

    // 4-6: Solid Hardwood Box Stair Treads & Risers (36", 42", 48")
    for &(id, name, w, cost) in &[
        ("hc-part-str-trd-box-36", "Hardwood Stair Tread & Riser 36\"", 36.0, 85.0),
        ("hc-part-str-trd-box-42", "Hardwood Stair Tread & Riser 42\"", 42.0, 98.0),
        ("hc-part-str-trd-box-48", "Hardwood Stair Tread & Riser 48\"", 48.0, 115.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 7.5, 11.5, "stairs", Mount::Floor)
            .slots(&[("tread", "wood-white-oak"), ("riser", "trim-white")])
            .kw(&["stair tread", "riser", "bullnose", "hardwood", "step"])
            .price(cost, 45.0);
        let hw = w * 0.5;
        s.mesh.box_part(-hw, hw, 0.0, 6.4, 3.8, 4.6, "riser");
        s.mesh.box_part(-hw, hw, 6.4, 7.5, -5.75, 5.2, "tread");
        s.mesh.cyl_seg([-hw, 6.95, 5.2], [hw, 6.95, 5.2], 0.55, 0.55, 8, true, true, "tread");
        s.sym.sym_box_detail(w, 11.5, TINT_WARM);
        b.add(s);
    }

    // 7-9: Floating Timber, Industrial Steel & Laminated Glass Stair Treads
    {
        let mut s = ItemSpec::new("hc-part-str-trd-float-42", "Floating Thick-Slab Walnut Tread 42\"", cat, 42.0, 4.5, 11.5, "stairs", Mount::Floor)
            .slots(&[("tread", "wood-walnut"), ("bracket", "metal-black")])
            .kw(&["floating stair", "tread", "modern", "walnut", "open riser", "step"])
            .price(185.0, 75.0);
        s.mesh.box_part(-4.5, 4.5, 0.0, 1.5, -4.5, 4.5, "bracket");
        s.mesh.box_part(-21.0, 21.0, 1.5, 4.5, -5.75, 5.75, "tread");
        s.sym.sym_box_detail(42.0, 11.5, TINT_WARM);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-trd-steel-36", "Industrial Ribbed Steel Stair Tread 36\"", cat, 36.0, 2.2, 11.0, "stairs", Mount::Floor)
            .slots(&[("steel", "metal-gunmetal"), ("nosing", "metal-aluminum")])
            .kw(&["steel tread", "industrial", "metal stair", "grate", "step"])
            .price(125.0, 55.0);
        s.mesh.box_part(-18.0, 18.0, 1.4, 2.2, -5.5, 5.5, "steel");
        s.mesh.box_part(-18.0, -17.2, 0.0, 1.4, -5.5, 5.5, "steel");
        s.mesh.box_part(17.2, 18.0, 0.0, 1.4, -5.5, 5.5, "steel");
        s.mesh.box_part(-18.0, 18.0, 0.0, 2.2, 4.8, 5.5, "nosing");
        s.sym.sym_slatted(36.0, 11.0, 5, TINT_GRAY);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-trd-glass-42", "Laminated Glass Floating Stair Tread 42\"", cat, 42.0, 2.5, 11.5, "stairs", Mount::Floor)
            .slots(&[("glass", "glass-frosted"), ("mount", "metal-stainless")])
            .kw(&["glass tread", "floating stair", "modern", "laminated", "step"])
            .price(340.0, 110.0);
        s.mesh.box_part(-21.0, 21.0, 1.0, 2.5, -5.75, 5.75, "glass");
        for &sx in &[-14.0, 14.0] {
            for &sz in &[-3.2, 3.2] {
                s.mesh.frustum(sx, sz, 0.0, 1.2, 1.2, 1.2, 1.0, 1.0, 10, 0.0, true, true, "mount");
            }
        }
        s.sym.sym_box_detail(42.0, 11.5, TINT_COOL);
        b.add(s);
    }

    // 10: 3-Step Pie Winder Tread Set 36"x36"
    {
        let mut s = ItemSpec::new("hc-part-str-trd-winder", "3-Step Pie Winder Tread Set 36\"x36\"", cat, 36.0, 22.5, 36.0, "stairs", Mount::Floor)
            .slots(&[("tread", "wood-oak"), ("riser", "trim-white")])
            .kw(&["winder", "pie steps", "turn", "corner stair", "treads"])
            .price(480.0, 240.0);
        // Three 30-degree radiating steps pivoting around corner (-18, -18)
        let w1 = [(-18.0, -18.0), (18.0, -18.0), (18.0, 2.8)];
        let w2 = [(-18.0, -18.0), (18.0, 2.8), (18.0, 18.0), (2.8, 18.0)];
        let w3 = [(-18.0, -18.0), (2.8, 18.0), (-18.0, 18.0)];
        for (idx, poly) in [w1.as_slice(), w2.as_slice(), w3.as_slice()].iter().enumerate() {
            let y0 = (idx as f64) * 7.5;
            s.mesh.extrude_xz(poly, y0, y0 + 6.4, "riser");
            s.mesh.extrude_xz(poly, y0 + 6.4, y0 + 7.5, "tread");
        }
        s.sym.rect(-18.0, -18.0, 18.0, 18.0, Some(TINT_WARM), INK, 1.2);
        s.sym.line(-18.0, -18.0, 18.0, 2.8, INK, 1.0);
        s.sym.line(-18.0, -18.0, 2.8, 18.0, INK, 1.0);
        b.add(s);
    }

    // 11-12: Stair Landing Platforms (36"x36" and 72"x36")
    for &(id, name, w, cost) in &[
        ("hc-part-str-land-36", "Square Stair Landing Platform 36\"x36\"", 36.0, 320.0),
        ("hc-part-str-land-72", "Half-Turn Stair Landing Platform 72\"x36\"", 72.0, 560.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 9.0, 36.0, "stairs", Mount::Floor)
            .slots(&[("deck", "wood-white-oak"), ("apron", "trim-white")])
            .kw(&["landing", "platform", "stair landing", "switchback", "half turn"])
            .price(cost, 190.0);
        let hw = w * 0.5;
        s.mesh.box_part(-hw + 0.5, hw - 0.5, 0.0, 7.6, -17.5, 17.5, "apron");
        s.mesh.box_part(-hw, hw, 7.6, 9.0, -18.0, 18.0, "deck");
        s.sym.sym_box_detail(w, 36.0, TINT_WARM);
        b.add(s);
    }

    // 13-15: Open Sawtooth Stringer, Mono-Stringer Steel Spine & Closed Skirtboard
    {
        let mut s = ItemSpec::new("hc-part-str-string-open", "Open Notched Sawtooth Stringer (6-Step)", cat, 66.0, 48.0, 2.0, "stairs", Mount::Floor)
            .slots(&[("wood", "lumber-spf")])
            .kw(&["stringer", "sawtooth", "notched", "carriage", "stair framing"])
            .price(110.0, 85.0);
        // 6-step sawtooth staircase stringer polygon in XY
        let mut poly = vec![(-33.0, 0.0)];
        for i in 0..6 {
            let x0 = -33.0 + (i as f64) * 10.5;
            let y1 = ((i + 1) as f64) * 7.5;
            poly.push((x0, y1));
            poly.push((x0 + 10.5, y1));
        }
        poly.push((33.0, 45.0));
        poly.push((33.0, 34.0));
        poly.push((-20.0, 0.0));
        s.mesh.extrude_xy(&poly, -1.0, 1.0, "wood");
        s.sym.sym_box_detail(66.0, 2.0, TINT_WARM);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-string-mono", "Modern Steel Mono-Stringer Spine Beam", cat, 72.0, 52.0, 8.0, "stairs", Mount::Floor)
            .slots(&[("steel", "metal-black")])
            .kw(&["mono stringer", "steel spine", "floating stair", "modern", "stringer"])
            .price(980.0, 420.0);
        let spine = [(-36.0, 0.0), (26.0, 46.0), (36.0, 46.0), (36.0, 38.0), (-24.0, 0.0)];
        s.mesh.extrude_xy(&spine, -3.0, 3.0, "steel");
        for i in 0..6 {
            let x = -28.0 + (i as f64) * 10.5;
            let y = 7.5 * (i as f64 + 1.0);
            s.mesh.box_part(x - 4.0, x + 4.0, y - 0.6, y, -4.0, 4.0, "steel");
        }
        s.sym.sym_box_detail(72.0, 8.0, TINT_GRAY);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-skirt-closed", "Closed Stair Skirtboard Trim Run", cat, 72.0, 52.0, 1.25, "stairs", Mount::Wall)
            .slots(&[("trim", "trim-white")])
            .kw(&["skirtboard", "closed stringer", "stair trim", "millwork"])
            .price(135.0, 95.0);
        let poly = [(-36.0, 0.0), (-36.0, 11.5), (24.0, 52.0), (36.0, 52.0), (36.0, 40.5), (-22.0, 0.0)];
        s.mesh.extrude_xy(&poly, -0.625, 0.625, "trim");
        s.sym.sym_wall_fixture(72.0, 1.25, WHITE);
        b.add(s);
    }

    // 16: Spiral Stair Center Column & 10-Step Full-Turn Module
    {
        let mut s = ItemSpec::new("hc-part-str-spiral-mod", "Spiral Stair Center Column & 10-Step Module", cat, 60.0, 108.0, 60.0, "stairs", Mount::Floor)
            .slots(&[("steel", "metal-black"), ("tread", "wood-white-oak")])
            .kw(&["spiral stair", "helical", "column", "radial treads", "staircase"])
            .price(1850.0, 620.0);
        // Central steel pole
        s.mesh.frustum(0.0, 0.0, 0.0, 108.0, 2.25, 2.25, 2.25, 2.25, 14, 0.0, true, true, "steel");
        // 10 radiating pie treads covering full 360 degrees (X & Z in [-30, 30]) + spindles + helical rail
        let mut rail_pts = Vec::with_capacity(10);
        for i in 0..10 {
            let a0 = (i as f64) * TAU / 10.0;
            let a1 = a0 + TAU / 10.0;
            let y = 7.4 * (i as f64 + 1.0);
            let tread = [
                (2.2 * a0.cos(), 2.2 * a0.sin()),
                (30.0 * a0.cos(), 30.0 * a0.sin()),
                (30.0 * a1.cos(), 30.0 * a1.sin()),
                (2.2 * a1.cos(), 2.2 * a1.sin()),
            ];
            s.mesh.extrude_xz(&tread, y - 1.5, y, "tread");
            let am = (a0 + a1) * 0.5;
            let top_y = y + 33.4;
            s.mesh.cyl_seg([28.5 * am.cos(), y, 28.5 * am.sin()], [28.5 * am.cos(), top_y, 28.5 * am.sin()], 0.35, 0.35, 6, true, true, "steel");
            rail_pts.push([28.5 * am.cos(), top_y, 28.5 * am.sin()]);
        }
        s.mesh.sweep_tube(&rail_pts, 0.65, 8, true, true, "steel");
        s.sym.circle(0.0, 0.0, 30.0, Some(TINT_WARM), INK, 1.2);
        s.sym.circle(0.0, 0.0, 2.5, Some(INK), INK, 1.0);
        for i in 0..10 {
            let a = (i as f64) * TAU / 10.0;
            s.sym.line(2.5 * a.cos(), 2.5 * a.sin(), 30.0 * a.cos(), 30.0 * a.sin(), MID, 0.7);
        }
        b.add(s);
    }

    // 17: Pull-Down Attic Folding Stair Hatch 25"x54"
    {
        let mut s = ItemSpec::new("hc-part-str-attic-hatch", "Pull-Down Attic Stair Hatch 25\"x54\"", cat, 25.5, 4.0, 54.0, "stairs", Mount::Ceiling)
            .slots(&[("frame", "trim-white"), ("door", "paint-ceiling"), ("hardware", "metal-brushed")])
            .kw(&["attic stair", "pull down", "folding ladder", "access hatch", "ceiling"])
            .price(320.0, 220.0);
        s.mesh.box_part(-12.75, 12.75, 0.5, 4.0, -27.0, 27.0, "frame");
        s.mesh.box_part(-11.0, 11.0, 0.2, 1.2, -25.2, 25.2, "door");
        // Pull ring eye hook
        s.mesh.cyl_seg([0.0, -0.4, 18.0], [0.0, 0.2, 18.0], 0.55, 0.55, 8, true, true, "hardware");
        s.sym.sym_box_detail(25.5, 54.0, WHITE);
        s.sym.line(-12.75, -27.0, 12.75, 27.0, LIGHT, 0.7);
        s.sym.line(12.75, -27.0, -12.75, 27.0, LIGHT, 0.7);
        b.add(s);
    }

    // 18-19: Rolling Library Ladder & Wall Loft Access Ladder
    {
        let mut s = ItemSpec::new("hc-part-str-lib-ladder", "Rolling Library Ladder & Track 96\"", cat, 20.0, 96.0, 18.0, "stairs", Mount::Floor)
            .snap(true)
            .slots(&[("wood", "wood-walnut"), ("hardware", "metal-brass")])
            .kw(&["library ladder", "rolling ladder", "bookshelf", "track", "access"])
            .price(580.0, 160.0);
        // Top mounting rail bar across width
        s.mesh.cyl_seg([-10.0, 92.0, -8.0], [10.0, 92.0, -8.0], 0.5, 0.5, 8, true, true, "hardware");
        // Angled side stringers from bottom front (+Z) up to top rail (-Z)
        for &sx in &[-7.5, 7.5] {
            s.mesh.cyl_seg([sx, 1.5, 7.8], [sx, 92.0, -7.8], 0.8, 0.8, 6, true, true, "wood");
            // Top hook roller & bottom wheel
            s.mesh.cyl_seg([sx, 92.0, -8.6], [sx, 92.0, -7.2], 1.1, 1.1, 8, true, true, "hardware");
            s.mesh.cyl_seg([sx - 0.5, 1.5, 7.8], [sx + 0.5, 1.5, 7.8], 1.5, 1.5, 10, true, true, "hardware");
        }
        // 8 flat grooved steps along angled rails
        for i in 0..8 {
            let t = (i as f64 + 0.8) / 8.8;
            let y = 1.5 + t * 89.0;
            let z = 7.8 - t * 15.6;
            s.mesh.box_part(-7.2, 7.2, y - 0.45, y + 0.45, z - 1.5, z + 1.5, "wood");
        }
        s.sym.sym_slatted(20.0, 18.0, 5, TINT_WARM);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-str-loft-ladder", "Wall-Mount Loft Access Ladder 96\"", cat, 18.0, 96.0, 10.0, "stairs", Mount::Floor)
            .snap(true)
            .slots(&[("steel", "metal-black"), ("rungs", "wood-white-oak")])
            .kw(&["loft ladder", "bunk ladder", "mezzanine", "access", "stair"])
            .price(340.0, 110.0);
        for &sx in &[-8.0, 8.0] {
            s.mesh.box_part(sx - 0.75, sx + 0.75, 0.0, 96.0, 1.5, 3.8, "steel");
            s.mesh.box_part(sx - 0.75, sx + 0.75, 92.0, 96.0, -5.0, 3.8, "steel");
        }
        for i in 0..8 {
            let y = 10.0 + (i as f64) * 10.8;
            s.mesh.box_part(-7.5, 7.5, y - 0.55, y + 0.55, 1.2, 4.2, "rungs");
        }
        s.sym.sym_wall_fixture(18.0, 10.0, TINT_GRAY);
        b.add(s);
    }

    // 20: Precast Concrete 3-Step Entry Stoop 48"
    {
        let mut s = ItemSpec::new("hc-part-str-ext-steps-3", "Precast Concrete 3-Step Entry Stoop 48\"", cat, 48.0, 22.5, 48.0, "stairs", Mount::Floor)
            .snap(true)
            .slots(&[("concrete", "concrete-broom"), ("nosing", "concrete-polished")])
            .kw(&["concrete steps", "stoop", "porch steps", "exterior", "entry", "3-step"])
            .price(680.0, 320.0);
        // Step 1 (lowest front), Step 2 (mid), Top landing (rear)
        s.mesh.box_part(-24.0, 24.0, 0.0, 7.5, 12.0, 24.0, "concrete");
        s.mesh.box_part(-24.0, 24.0, 0.0, 15.0, 0.0, 12.0, "concrete");
        s.mesh.box_part(-24.0, 24.0, 0.0, 22.5, -24.0, 0.0, "concrete");
        // Subtle front nosing caps
        s.mesh.box_part(-24.0, 24.0, 6.8, 7.6, 22.5, 24.3, "nosing");
        s.mesh.box_part(-24.0, 24.0, 14.3, 15.1, 10.5, 12.3, "nosing");
        s.mesh.box_part(-24.0, 24.0, 21.8, 22.6, -1.5, 0.3, "nosing");
        s.sym.rect(-24.0, -24.0, 24.0, 24.0, Some(TINT_GRAY), INK, 1.2);
        s.sym.line(-24.0, 0.0, 24.0, 0.0, INK, 1.0);
        s.sym.line(-24.0, 12.0, 24.0, 12.0, INK, 1.0);
        b.add(s);
    }
}

// ============================================================================
// COLLECTION 4: MEP Fixtures (96 models)
// ============================================================================

fn add_mep_fixtures(b: &mut CatalogBuilder<'_>) {
    add_mep_hvac(b);
    add_mep_plumbing(b);
    add_mep_elec_panels(b);
    add_mep_elec_devices(b);
    add_mep_plumbing_fixtures(b);
    add_mep_lighting(b);
}

fn add_mep_hvac(b: &mut CatalogBuilder<'_>) {
    let cat = "Mechanical/HVAC";

    // 1-2: Hydronic Radiant Floor Manifolds (4-Loop and 8-Loop)
    for &(id, name, w, loops, cost) in &[
        ("hc-part-mep-rad-man-4", "Hydronic Radiant Floor Manifold, 4-Loop", 18.0, 4usize, 420.0),
        ("hc-part-mep-rad-man-8", "Hydronic Radiant Floor Manifold, 8-Loop", 28.0, 8usize, 680.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 16.0, 5.5, "hvac", Mount::Wall)
            .elev(42.0)
            .slots(&[("manifold", "metal-brass"), ("bracket", "metal-gunmetal"), ("hot", "paint-red"), ("cold", "paint-blue")])
            .kw(&["radiant", "manifold", "hydronic", "floor heat", "pex", "hvac"])
            .mep("hvac-equipment", "RM", cost);
        let hw = w * 0.5;
        s.mesh.box_part(-hw, hw, 1.0, 15.0, -2.75, -2.1, "bracket");
        s.mesh.cyl_seg([-hw + 1.2, 11.8, 0.2], [hw - 1.2, 11.8, 0.2], 0.9, 0.9, 10, true, true, "manifold");
        s.mesh.cyl_seg([-hw + 1.2, 5.2, 0.2], [hw - 1.2, 5.2, 0.2], 0.9, 0.9, 10, true, true, "manifold");
        for i in 0..loops {
            let x = -hw + 3.2 + (w - 6.4) * (i as f64) / ((loops - 1) as f64);
            s.mesh.frustum(x, 0.2, 12.6, 14.8, 0.42, 0.42, 0.42, 0.42, 8, 0.0, true, true, "hot");
            s.mesh.frustum(x, 0.2, 2.2, 4.4, 0.42, 0.42, 0.42, 0.42, 8, 0.0, true, true, "cold");
        }
        s.sym.sym_labeled_box(w, 5.5, TINT_WARM, "RM");
        b.add(s);
    }

    // 3: Ceiling-Mount HRV / ERV Ventilator
    {
        let mut s = ItemSpec::new("hc-part-mep-hrv-ceil", "Ceiling-Mount HRV / ERV Ventilator", cat, 30.0, 12.0, 24.0, "hvac", Mount::Ceiling)
            .slots(&[("body", "metal-galvanized"), ("collar", "metal-aluminum"), ("trim", "metal-black")])
            .kw(&["hrv", "erv", "ventilator", "fresh air", "ceiling", "hvac"])
            .mep("hvac-equipment", "HRV", 1450.0);
        s.mesh.box_part(-13.5, 13.5, 0.0, 12.0, -12.0, 12.0, "body");
        s.mesh.box_part(-12.5, 12.5, -0.3, 0.3, -10.5, 10.5, "trim");
        for &cz in &[-5.5, 5.5] {
            s.mesh.cyl_seg([-15.0, 6.0, cz], [-13.5, 6.0, cz], 2.8, 2.8, 12, true, true, "collar");
            s.mesh.cyl_seg([13.5, 6.0, cz], [15.0, 6.0, cz], 2.8, 2.8, 12, true, true, "collar");
        }
        s.sym.sym_labeled_box(30.0, 24.0, TINT_COOL, "HRV");
        b.add(s);
    }

    // 4: Whole-House Attic Exhaust Fan 24"
    {
        let mut s = ItemSpec::new("hc-part-mep-attic-fan", "Whole-House Attic Exhaust Fan 24\"", cat, 26.0, 8.0, 26.0, "hvac", Mount::Ceiling)
            .slots(&[("frame", "paint-white"), ("louvers", "metal-white"), ("housing", "metal-galvanized")])
            .kw(&["whole house fan", "attic fan", "exhaust", "cooling", "ceiling", "hvac"])
            .mep("hvac-equipment", "WHF", 720.0);
        s.mesh.box_part(-13.0, 13.0, 0.0, 1.2, -13.0, 13.0, "frame");
        s.mesh.box_part(-11.0, 11.0, 1.2, 8.0, -11.0, 11.0, "housing");
        s.mesh.louver_slats(-11.2, 11.2, 0.1, 1.1, 0.0, 2.0, 0.2, 4, 25.0, "louvers");
        s.sym.sym_labeled_box(26.0, 26.0, WHITE, "WHF");
        b.add(s);
    }

    // 5: Inline Duct Booster Fan 6"
    {
        let mut s = ItemSpec::new("hc-part-mep-inline-fan", "Inline Duct Booster Fan 6\"", cat, 12.0, 10.0, 10.0, "hvac", Mount::Ceiling)
            .slots(&[("body", "metal-galvanized"), ("box", "plastic-black")])
            .kw(&["inline fan", "duct booster", "exhaust fan", "bath fan", "hvac"])
            .mep("hvac-equipment", "IF", 195.0);
        s.mesh.cyl_seg([-6.0, 5.0, 0.0], [-3.8, 5.0, 0.0], 3.0, 3.0, 12, true, true, "body");
        s.mesh.cyl_seg([-3.8, 5.0, 0.0], [3.8, 5.0, 0.0], 4.8, 4.8, 14, true, true, "body");
        s.mesh.cyl_seg([3.8, 5.0, 0.0], [6.0, 5.0, 0.0], 3.0, 3.0, 12, true, true, "body");
        s.mesh.box_part(-2.0, 2.0, 8.0, 10.0, -1.8, 1.8, "box");
        s.sym.sym_labeled_box(12.0, 10.0, TINT_GRAY, "IF");
        b.add(s);
    }

    // 6-8: Ducted Dehumidifier, Steam Humidifier, In-Duct UV-C Air Purifier
    {
        let mut s = ItemSpec::new("hc-part-mep-dehum", "Whole-Home Ducted Dehumidifier", cat, 32.0, 18.0, 18.0, "hvac", Mount::Floor)
            .slots(&[("cabinet", "paint-greige"), ("collar", "metal-galvanized"), ("panel", "plastic-black")])
            .kw(&["dehumidifier", "whole home", "ducted", "humidity", "hvac"])
            .mep("hvac-equipment", "DH", 1650.0);
        s.mesh.box_part(-14.0, 14.0, 1.0, 18.0, -9.0, 9.0, "cabinet");
        s.mesh.cyl_seg([-16.0, 9.5, 0.0], [-14.0, 9.5, 0.0], 4.5, 4.5, 12, true, true, "collar");
        s.mesh.cyl_seg([14.0, 9.5, 0.0], [16.0, 9.5, 0.0], 4.5, 4.5, 12, true, true, "collar");
        s.mesh.box_part(-4.0, 4.0, 11.0, 15.0, 9.0, 9.4, "panel");
        s.sym.sym_labeled_box(32.0, 18.0, TINT_COOL, "DH");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-humid", "Duct-Mounted Steam Humidifier", cat, 14.0, 18.0, 10.0, "hvac", Mount::Wall)
            .elev(48.0)
            .slots(&[("body", "paint-white"), ("trim", "paint-charcoal"), ("pipe", "metal-copper")])
            .kw(&["humidifier", "steam", "duct", "whole home", "hvac"])
            .mep("hvac-equipment", "HUM", 780.0);
        s.mesh.box_part(-7.0, 7.0, 2.0, 16.5, -5.0, 4.5, "body");
        s.mesh.box_part(-5.5, 5.5, 12.0, 15.0, 4.5, 5.0, "trim");
        s.mesh.frustum(0.0, 0.0, 16.5, 18.0, 1.1, 1.1, 1.1, 1.1, 10, 0.0, true, true, "pipe");
        s.mesh.frustum(-3.0, 0.0, 0.0, 2.0, 0.5, 0.5, 0.5, 0.5, 8, 0.0, true, true, "pipe");
        s.sym.sym_labeled_box(14.0, 10.0, WHITE, "HUM");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-uv-air", "In-Duct UV-C Air Purifier", cat, 10.0, 8.0, 4.5, "hvac", Mount::Wall)
            .elev(60.0)
            .slots(&[("plate", "metal-stainless"), ("box", "plastic-black"), ("led", "light-led-cool")])
            .kw(&["uv", "air purifier", "iaq", "duct", "hvac", "sanitizer"])
            .mep("hvac-equipment", "UV", 380.0);
        s.mesh.box_part(-5.0, 5.0, 0.0, 8.0, -2.25, -1.6, "plate");
        s.mesh.box_part(-3.8, 3.8, 1.2, 6.8, -1.6, 2.0, "box");
        s.mesh.box_part(-1.5, 1.5, 3.5, 4.5, 2.0, 2.25, "led");
        s.sym.sym_labeled_box(10.0, 4.5, TINT_COOL, "UV");
        b.add(s);
    }

    // 9-10: Ceiling Cassette & Floor-Console Mini-Split Indoor Units
    {
        let mut s = ItemSpec::new("hc-part-mep-cassette", "Ceiling Cassette Mini-Split 24\"", cat, 24.0, 3.0, 24.0, "hvac", Mount::Ceiling)
            .slots(&[("body", "plastic-white"), ("grille", "paint-light-gray")])
            .kw(&["mini split", "ceiling cassette", "ductless", "heat pump", "hvac"])
            .mep("hvac-equipment", "MC", 1350.0);
        s.mesh.box_part(-12.0, 12.0, 1.0, 3.0, -12.0, 12.0, "body");
        s.mesh.box_part(-11.2, 11.2, 0.0, 1.0, -11.2, 11.2, "body");
        // Center intake grille + 4 perimeter discharge slots
        s.mesh.box_part(-6.5, 6.5, -0.1, 0.2, -6.5, 6.5, "grille");
        s.mesh.box_part(-8.5, 8.5, -0.1, 0.2, 8.4, 9.8, "grille");
        s.mesh.box_part(-8.5, 8.5, -0.1, 0.2, -9.8, -8.4, "grille");
        s.mesh.box_part(8.4, 9.8, -0.1, 0.2, -8.5, 8.5, "grille");
        s.mesh.box_part(-9.8, -8.4, -0.1, 0.2, -8.5, 8.5, "grille");
        s.sym.sym_labeled_box(24.0, 24.0, WHITE, "MC");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-floor-ms", "Floor-Console Mini-Split Unit 28\"", cat, 28.0, 24.0, 8.5, "hvac", Mount::Floor)
            .snap(true)
            .slots(&[("body", "plastic-white"), ("vent", "plastic-gray")])
            .kw(&["mini split", "floor console", "ductless", "heat pump", "hvac"])
            .mep("hvac-equipment", "MS", 1250.0);
        s.mesh.box_part(-14.0, 14.0, 0.0, 24.0, -4.25, 3.8, "body");
        s.mesh.box_part(-11.5, 11.5, 20.5, 23.2, 3.6, 4.25, "vent");
        s.mesh.box_part(-11.5, 11.5, 1.2, 3.8, 3.6, 4.25, "vent");
        s.sym.sym_labeled_box(28.0, 8.5, WHITE, "MS");
        b.add(s);
    }

    // 11: Smart Wall Thermostat
    {
        let mut s = ItemSpec::new("hc-part-mep-thermostat", "Smart Wall Thermostat", cat, 4.0, 4.0, 1.2, "hvac", Mount::Wall)
            .elev(54.0)
            .slots(&[("bezel", "metal-brushed"), ("screen", "plastic-black")])
            .kw(&["thermostat", "smart", "nest", "ecobee", "control", "hvac"])
            .mep("terminal", "T", 240.0);
        s.mesh.cyl_seg([0.0, 2.0, -0.6], [0.0, 2.0, 0.45], 1.85, 1.85, 16, true, true, "bezel");
        s.mesh.cyl_seg([0.0, 2.0, 0.45], [0.0, 2.0, 0.6], 1.55, 1.55, 16, true, true, "screen");
        s.sym.sym_labeled_circle(2.2, WHITE, "T");
        b.add(s);
    }

    // 12-14: Hydronic Panel Radiator, Vertical Column Radiator, Heated Towel Warmer Rail
    {
        let mut s = ItemSpec::new("hc-part-mep-rad-panel", "Compact Hydronic Panel Radiator 36\"", cat, 36.0, 24.0, 4.5, "hvac", Mount::Wall)
            .elev(4.0)
            .slots(&[("body", "paint-white"), ("valve", "metal-chrome")])
            .kw(&["radiator", "hydronic", "panel radiator", "heater", "hvac"])
            .mep("terminal", "RAD", 460.0);
        s.mesh.box_part(-17.0, 17.0, 1.5, 23.5, -1.8, 2.0, "body");
        for i in 0..11 {
            let x = -15.0 + (i as f64) * 3.0;
            s.mesh.box_part(x - 0.55, x + 0.55, 2.0, 23.0, 1.9, 2.25, "body");
        }
        s.mesh.cyl_seg([-18.0, 3.0, 0.0], [-16.8, 3.0, 0.0], 0.6, 0.6, 8, true, true, "valve");
        s.mesh.cyl_seg([16.8, 3.0, 0.0], [18.0, 3.0, 0.0], 0.6, 0.6, 8, true, true, "valve");
        s.sym.sym_slatted(36.0, 4.5, 6, WHITE);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-rad-vert", "Tall Vertical Column Radiator 18\"x60\"", cat, 18.0, 60.0, 4.5, "hvac", Mount::Wall)
            .elev(4.0)
            .slots(&[("body", "paint-charcoal"), ("valve", "metal-chrome")])
            .kw(&["radiator", "vertical", "column", "hydronic", "designer", "hvac"])
            .mep("terminal", "RAD", 680.0);
        s.mesh.cyl_seg([-8.2, 3.5, 0.4], [8.2, 3.5, 0.4], 0.8, 0.8, 8, true, true, "body");
        s.mesh.cyl_seg([-8.2, 57.5, 0.4], [8.2, 57.5, 0.4], 0.8, 0.8, 8, true, true, "body");
        for &bx in &[-6.0, 6.0] {
            for &by in &[8.0, 52.0] {
                s.mesh.cyl_seg([bx, by, -2.1], [bx, by, 0.4], 0.35, 0.35, 6, true, true, "valve");
            }
        }
        for i in 0..7 {
            let x = -7.2 + (i as f64) * 2.4;
            s.mesh.frustum(x, 0.4, 2.5, 59.5, 0.72, 1.35, 0.72, 1.35, 10, 0.0, true, true, "body");
        }
        s.mesh.frustum(-7.8, 0.4, 0.0, 3.0, 0.5, 0.5, 0.5, 0.5, 8, 0.0, true, true, "valve");
        s.mesh.frustum(7.8, 0.4, 0.0, 3.0, 0.5, 0.5, 0.5, 0.5, 8, 0.0, true, true, "valve");
        s.sym.sym_slatted(18.0, 4.5, 6, TINT_GRAY);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-rad-towel", "Heated Towel Warmer Rail 20\"x36\"", cat, 20.0, 36.0, 4.5, "hvac", Mount::Wall)
            .elev(36.0)
            .slots(&[("rail", "metal-chrome")])
            .kw(&["towel warmer", "heated rail", "bath", "hydronic", "radiator", "hvac"])
            .mep("terminal", "TW", 390.0);
        for &sx in &[-9.2, 9.2] {
            s.mesh.frustum(sx, 1.4, 0.0, 36.0, 0.65, 0.65, 0.65, 0.65, 10, 0.0, true, true, "rail");
            for &sy in &[4.0, 32.0] {
                s.mesh.cyl_seg([sx, sy, -2.25], [sx, sy, 1.4], 0.45, 0.45, 8, true, true, "rail");
            }
        }
        for i in 0..9 {
            let y = 3.5 + (i as f64) * 3.6;
            s.mesh.cyl_seg([-9.2, y, 1.4], [9.2, y, 1.4], 0.4, 0.4, 8, true, true, "rail");
        }
        s.sym.sym_wall_fixture(20.0, 4.5, WHITE);
        b.add(s);
    }

    // 15-17: Toe-Kick Heater, Recessed Electric Wall Heater, Garage Ceiling Unit Heater
    {
        let mut s = ItemSpec::new("hc-part-mep-toekick", "Cabinet Toe-Kick Heater 18\"", cat, 18.0, 3.6, 12.0, "hvac", Mount::Floor)
            .snap(true)
            .slots(&[("grille", "metal-black"), ("box", "metal-galvanized")])
            .kw(&["toe kick", "heater", "kickspace", "kitchen", "bath", "hvac"])
            .mep("terminal", "TK", 290.0);
        s.mesh.box_part(-8.4, 8.4, 0.0, 3.4, -6.0, 5.2, "box");
        s.mesh.box_part(-9.0, 9.0, 0.0, 3.6, 5.2, 5.9, "grille");
        s.mesh.louver_slats(-7.8, 7.8, 0.6, 3.0, 5.7, 0.6, 0.16, 4, 20.0, "grille");
        s.sym.sym_labeled_box(18.0, 12.0, TINT_GRAY, "TK");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-wall-heat", "Recessed Electric Wall Fan Heater 12\"x16\"", cat, 12.0, 16.0, 2.0, "hvac", Mount::Wall)
            .elev(10.0)
            .slots(&[("grille", "paint-white"), ("dial", "plastic-black")])
            .kw(&["wall heater", "electric heater", "bath", "fan heater", "hvac"])
            .mep("terminal", "WH", 210.0);
        s.mesh.box_part(-6.0, 6.0, 0.0, 16.0, -1.0, 0.7, "grille");
        s.mesh.louver_slats(-4.8, 4.8, 2.0, 12.0, 0.6, 0.6, 0.16, 7, 25.0, "grille");
        s.mesh.cyl_seg([3.5, 13.8, 0.7], [3.5, 13.8, 1.0], 0.65, 0.65, 10, true, true, "dial");
        s.sym.sym_wall_fixture(12.0, 2.0, WHITE);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-garage-ht", "Ceiling-Hung Garage Unit Heater", cat, 18.0, 16.0, 14.0, "hvac", Mount::Ceiling)
            .slots(&[("body", "paint-ext-gray"), ("louvers", "metal-black"), ("bracket", "metal-gunmetal")])
            .kw(&["garage heater", "unit heater", "shop heater", "ceiling", "hvac"])
            .mep("hvac-equipment", "UH", 580.0);
        s.mesh.box_part(-9.0, 9.0, 0.0, 12.0, -7.0, 6.4, "body");
        s.mesh.louver_slats(-7.6, 7.6, 1.2, 10.8, 6.6, 1.2, 0.2, 5, -18.0, "louvers");
        // Hanging ceiling yoke
        s.mesh.box_part(-9.5, -8.5, 6.0, 15.2, -1.0, 1.0, "bracket");
        s.mesh.box_part(8.5, 9.5, 6.0, 15.2, -1.0, 1.0, "bracket");
        s.mesh.box_part(-9.5, 9.5, 15.0, 16.0, -1.5, 1.5, "bracket");
        s.sym.sym_labeled_box(18.0, 14.0, TINT_GRAY, "UH");
        b.add(s);
    }

    // 18-19: Wood Stove Wall Flue Thimble & Motorized HVAC Zone Damper
    {
        let mut s = ItemSpec::new("hc-part-mep-thimble", "Wood Stove Wall Flue Thimble 12\"", cat, 14.0, 14.0, 4.0, "hvac", Mount::Wall)
            .elev(72.0)
            .slots(&[("plate", "metal-black"), ("flue", "metal-stainless")])
            .kw(&["thimble", "flue", "wood stove", "chimney pass through", "hvac"])
            .mep("hvac-equipment", "FL", 165.0);
        s.mesh.box_part(-7.0, 7.0, 0.0, 14.0, -2.0, -1.4, "plate");
        s.mesh.cyl_seg([0.0, 7.0, -1.6], [0.0, 7.0, 2.0], 3.6, 3.6, 14, true, true, "flue");
        s.sym.sym_wall_fixture(14.0, 4.0, TINT_GRAY);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-damper-8", "Motorized HVAC Zone Damper 8\"", cat, 10.0, 11.0, 10.0, "hvac", Mount::Ceiling)
            .slots(&[("duct", "metal-galvanized"), ("motor", "paint-red")])
            .kw(&["zone damper", "motorized", "duct", "hvac", "zoning"])
            .mep("hvac-equipment", "ZD", 185.0);
        s.mesh.cyl_seg([-5.0, 4.5, 0.0], [5.0, 4.5, 0.0], 4.0, 4.0, 14, true, true, "duct");
        s.mesh.box_part(-2.2, 2.2, 8.2, 11.0, -2.2, 2.2, "motor");
        s.sym.sym_labeled_box(10.0, 10.0, TINT_GRAY, "ZD");
        b.add(s);
    }

    // 20-24: Linear Slot Diffusers (24/48), Round Cone Diffuser, Cast Brass Floor Grille, Exterior Exhaust Hood
    for &(id, name, w, cost) in &[
        ("hc-part-mep-slot-24", "Linear Slot Ceiling Diffuser 24\"", 24.0, 95.0),
        ("hc-part-mep-slot-48", "Linear Slot Ceiling Diffuser 48\"", 48.0, 145.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 2.2, 4.5, "hvac", Mount::Ceiling)
            .slots(&[("frame", "paint-white"), ("slot", "metal-black")])
            .kw(&["linear diffuser", "slot diffuser", "modern", "ceiling", "supply", "hvac"])
            .mep("supply-register", "SD", cost);
        let hw = w * 0.5;
        s.mesh.box_part(-hw, hw, 0.0, 0.5, -2.25, 2.25, "frame");
        s.mesh.box_part(-hw + 1.0, hw - 1.0, 0.5, 2.2, -1.6, 1.6, "slot");
        s.mesh.box_part(-hw + 0.8, hw - 0.8, -0.05, 0.3, -1.2, -0.35, "slot");
        s.mesh.box_part(-hw + 0.8, hw - 0.8, -0.05, 0.3, 0.35, 1.2, "slot");
        s.sym.rect(-hw, -2.25, hw, 2.25, Some(WHITE), INK, 1.0);
        s.sym.line(-hw + 1.0, -0.7, hw - 1.0, -0.7, BLUE_ACC, 0.9);
        s.sym.line(-hw + 1.0, 0.7, hw - 1.0, 0.7, BLUE_ACC, 0.9);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-cone-diff", "Round Ceiling Cone Diffuser 12\"", cat, 14.0, 2.5, 14.0, "hvac", Mount::Ceiling)
            .slots(&[("metal", "metal-white"), ("plenum", "metal-black")])
            .kw(&["cone diffuser", "round", "ceiling", "supply", "hvac", "register"])
            .mep("supply-register", "CD", 78.0);
        s.mesh.lathe(0.0, 0.0, &[(7.0, 2.5), (6.4, 1.6), (4.8, 1.0), (2.4, 0.4), (0.0, 0.0)], 16, "metal");
        s.mesh.frustum(0.0, 0.0, 1.4, 2.5, 4.2, 4.2, 4.2, 4.2, 12, 0.0, true, true, "plenum");
        s.sym.circle(0.0, 0.0, 7.0, Some(WHITE), INK, 1.1);
        s.sym.circle(0.0, 0.0, 4.2, None, BLUE_ACC, 0.8);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-grille-br", "Cast Brass Decorative Floor Grille 12\"x4\"", cat, 13.5, 0.6, 5.5, "hvac", Mount::Floor)
            .slots(&[("brass", "metal-brass"), ("damper", "metal-black")])
            .kw(&["floor grille", "register", "brass", "decorative", "vent", "hvac"])
            .mep("supply-register", "FG", 68.0);
        s.mesh.box_part(-6.75, 6.75, 0.0, 0.45, -2.75, 2.75, "brass");
        s.mesh.box_part(-5.5, 5.5, 0.0, 0.52, -1.7, 1.7, "damper");
        for i in 0..7 {
            let x = -4.5 + (i as f64) * 1.5;
            s.mesh.box_part(x - 0.18, x + 0.18, 0.35, 0.6, -1.8, 1.8, "brass");
        }
        s.sym.sym_slatted(13.5, 5.5, 5, TINT_WARM);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-ext-hood", "Exterior Wall Exhaust Hood 6\"", cat, 8.5, 8.5, 4.5, "hvac", Mount::Wall)
            .elev(48.0)
            .slots(&[("hood", "metal-aluminum"), ("damper", "metal-gunmetal")])
            .kw(&["exhaust hood", "dryer vent", "wall cap", "exterior", "louver", "hvac"])
            .mep("hvac-equipment", "EX", 45.0);
        s.mesh.box_part(-4.25, 4.25, 0.0, 8.5, -2.25, -1.75, "hood");
        let hood = [(1.2, -1.75), (7.5, -1.75), (5.5, 2.25), (1.2, 2.25)];
        s.mesh.extrude_yz(&hood, -3.2, 3.2, "hood");
        s.mesh.box_part(-2.8, 2.8, 1.2, 5.2, 1.2, 1.9, "damper");
        s.sym.sym_wall_fixture(8.5, 4.5, TINT_GRAY);
        b.add(s);
    }
}

fn add_mep_plumbing(b: &mut CatalogBuilder<'_>) {
    let cat = "Mechanical/Plumbing";

    // 1: PEX Home-Run Plumbing Manifold Panel
    {
        let mut s = ItemSpec::new("hc-part-mep-pex-man", "PEX Home-Run Plumbing Manifold Panel", cat, 16.0, 26.0, 4.5, "plumbing", Mount::Wall)
            .elev(44.0)
            .slots(&[("panel", "plastic-gray"), ("hot", "paint-red"), ("cold", "paint-blue"), ("brass", "metal-brass")])
            .kw(&["pex", "manifold", "home run", "plumbing", "distribution", "shutoff"])
            .mep("plumbing-equipment", "PM", 480.0);
        s.mesh.box_part(-8.0, 8.0, 0.0, 26.0, -2.25, -1.4, "panel");
        s.mesh.box_part(-5.2, -1.2, 3.0, 23.0, -1.4, 1.6, "hot");
        s.mesh.box_part(1.2, 5.2, 3.0, 23.0, -1.4, 1.6, "cold");
        for i in 0..6 {
            let y = 5.0 + (i as f64) * 3.1;
            s.mesh.cyl_seg([-7.4, y, 0.2], [-5.2, y, 0.2], 0.35, 0.35, 6, true, true, "brass");
            s.mesh.cyl_seg([5.2, y, 0.2], [7.4, y, 0.2], 0.35, 0.35, 6, true, true, "brass");
        }
        s.sym.sym_labeled_box(16.0, 4.5, TINT_COOL, "PM");
        b.add(s);
    }

    // 2: Domestic Hot Water Recirculation Pump
    {
        let mut s = ItemSpec::new("hc-part-mep-recirc", "Hot Water Recirculation Pump", cat, 8.0, 6.2, 5.4, "plumbing", Mount::Wall)
            .elev(54.0)
            .slots(&[("motor", "paint-red"), ("volute", "metal-bronze"), ("box", "plastic-black")])
            .kw(&["recirculation pump", "circulator", "hot water", "hydronic", "plumbing"])
            .mep("plumbing-equipment", "RP", 285.0);
        s.mesh.cyl_seg([-4.0, 2.4, -0.4], [4.0, 2.4, -0.4], 1.3, 1.3, 10, true, true, "volute");
        s.mesh.cyl_seg([0.0, 2.4, -1.8], [0.0, 2.4, 3.0], 2.2, 2.0, 12, true, true, "motor");
        s.mesh.box_part(-1.4, 1.4, 4.2, 6.2, -0.2, 2.2, "box");
        s.sym.sym_labeled_circle(3.8, TINT_WARM, "RP");
        b.add(s);
    }

    // 3-4: Thermal Expansion Tanks (2 gal & 4.5 gal)
    for &(id, name, dia, h, cost) in &[
        ("hc-part-mep-exp-2", "Thermal Expansion Tank, 2 gal", 8.5, 13.5, 95.0),
        ("hc-part-mep-exp-5", "Thermal Expansion Tank, 4.5 gal", 11.5, 16.5, 145.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, dia, h, dia, "plumbing", Mount::Wall)
            .elev(60.0)
            .slots(&[("tank", "paint-blue"), ("nipple", "metal-brass")])
            .kw(&["expansion tank", "thermal", "water heater", "hydronic", "plumbing"])
            .mep("plumbing-equipment", "ET", cost);
        let r = dia * 0.5;
        s.mesh.lathe(0.0, 0.0, &[
            (0.0, 0.0), (r * 0.68, 0.6), (r, 2.2), (r, h - 3.6), (r * 0.68, h - 1.8), (0.65, h - 1.4),
        ], 14, "tank");
        s.mesh.frustum(0.0, 0.0, h - 1.4, h, 0.55, 0.55, 0.55, 0.55, 8, 0.0, true, true, "nipple");
        s.sym.sym_labeled_circle(r, TINT_COOL, "ET");
        b.add(s);
    }

    // 5-6: Whole-House Cartridge Water Filters (Single & Dual-Stage)
    for &(id, name, w, count, cost) in &[
        ("hc-part-mep-filt-1", "Whole-House Water Filter (Single)", 8.0, 1usize, 185.0),
        ("hc-part-mep-filt-2", "Dual-Stage Whole-House Water Filter", 16.0, 2usize, 340.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 24.0, 8.0, "plumbing", Mount::Wall)
            .elev(42.0)
            .slots(&[("housing", "paint-blue"), ("head", "plastic-black"), ("bracket", "metal-stainless")])
            .kw(&["water filter", "sediment", "carbon", "whole house", "filtration", "plumbing"])
            .mep("plumbing-equipment", "WF", cost);
        let hw = w * 0.5;
        s.mesh.box_part(-hw, hw, 19.5, 24.0, -4.0, 2.0, "bracket");
        for i in 0..count {
            let cx = if count == 1 { 0.0 } else { -3.8 + (i as f64) * 7.6 };
            s.mesh.frustum(cx, 0.4, 17.5, 21.5, 3.3, 3.3, 3.1, 3.1, 12, 0.0, true, true, "head");
            s.mesh.lathe(cx, 0.4, &[(0.0, 0.0), (2.4, 0.8), (2.9, 17.5)], 12, "housing");
        }
        s.sym.sym_labeled_box(w, 8.0, TINT_COOL, "WF");
        b.add(s);
    }

    // 7: UV Whole-House Water Sterilizer
    {
        let mut s = ItemSpec::new("hc-part-mep-uv-water", "UV Whole-House Water Sterilizer", cat, 10.0, 32.0, 6.0, "plumbing", Mount::Wall)
            .elev(38.0)
            .slots(&[("chamber", "metal-stainless"), ("cap", "plastic-black"), ("box", "paint-white")])
            .kw(&["uv", "water sterilizer", "purifier", "filtration", "well", "plumbing"])
            .mep("plumbing-equipment", "UV", 620.0);
        s.mesh.frustum(-1.8, 0.4, 1.5, 30.5, 2.0, 2.0, 2.0, 2.0, 14, 0.0, true, true, "chamber");
        s.mesh.frustum(-1.8, 0.4, 0.0, 1.8, 2.2, 2.2, 2.2, 2.2, 12, 0.0, true, true, "cap");
        s.mesh.frustum(-1.8, 0.4, 30.2, 32.0, 2.2, 2.2, 2.2, 2.2, 12, 0.0, true, true, "cap");
        s.mesh.box_part(1.4, 5.0, 14.0, 22.0, -3.0, 1.5, "box");
        s.sym.sym_labeled_box(10.0, 6.0, TINT_COOL, "UV");
        b.add(s);
    }

    // 8: Under-Sink Reverse Osmosis System
    {
        let mut s = ItemSpec::new("hc-part-mep-ro-sink", "Under-Sink Reverse Osmosis System", cat, 16.0, 16.0, 12.0, "plumbing", Mount::Floor)
            .slots(&[("tank", "paint-white"), ("filter", "plastic-white"), ("head", "paint-blue")])
            .kw(&["reverse osmosis", "ro", "under sink", "water filter", "drinking", "plumbing"])
            .mep("plumbing-equipment", "RO", 340.0);
        // Storage tank on right + 3 filter canisters on left
        s.mesh.lathe(3.2, 0.0, &[(0.0, 0.0), (4.2, 1.2), (4.6, 12.5), (3.4, 15.0), (0.6, 16.0)], 14, "tank");
        for i in 0..3 {
            let cx = -6.2 + (i as f64) * 2.7;
            s.mesh.frustum(cx, -1.5, 1.0, 11.5, 1.2, 1.2, 1.2, 1.2, 10, 0.0, true, true, "filter");
        }
        s.mesh.box_part(-7.8, -0.2, 11.5, 14.2, -3.2, 0.2, "head");
        s.sym.sym_labeled_box(16.0, 12.0, TINT_COOL, "RO");
        b.add(s);
    }

    // 9-10: Sewage Ejector Basin & Battery-Backup Sump Pump
    {
        let mut s = ItemSpec::new("hc-part-mep-sewage", "Sealed Sewage Ejector Basin & Pump", cat, 22.0, 32.0, 22.0, "plumbing", Mount::Floor)
            .slots(&[("lid", "plastic-black"), ("pipe", "plastic-white"), ("valve", "metal-brass")])
            .kw(&["sewage ejector", "pit", "basin", "basement bath", "pump", "plumbing"])
            .mep("plumbing-equipment", "SEJ", 980.0);
        s.mesh.frustum(0.0, 0.0, 0.0, 2.2, 11.0, 11.0, 11.0, 11.0, 16, 0.0, true, true, "lid");
        s.mesh.frustum(-3.5, 0.0, 2.2, 32.0, 1.2, 1.2, 1.2, 1.2, 10, 0.0, true, true, "pipe");
        s.mesh.frustum(3.5, 0.0, 2.2, 32.0, 1.2, 1.2, 1.2, 1.2, 10, 0.0, true, true, "pipe");
        s.mesh.frustum(-3.5, 0.0, 12.0, 16.5, 1.65, 1.65, 1.65, 1.65, 10, 0.0, true, true, "valve");
        s.sym.sym_labeled_circle(11.0, TINT_GRAY, "SEJ");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-sump-bu", "Battery-Backup Sump Pump System", cat, 24.0, 30.0, 20.0, "plumbing", Mount::Floor)
            .slots(&[("lid", "plastic-black"), ("pipe", "plastic-white"), ("battery", "paint-charcoal")])
            .kw(&["sump pump", "battery backup", "basement", "drainage", "pump", "plumbing"])
            .mep("plumbing-equipment", "SP", 760.0);
        s.mesh.frustum(-3.0, 0.0, 0.0, 2.0, 9.0, 9.0, 9.0, 9.0, 14, 0.0, true, true, "lid");
        s.mesh.frustum(-5.0, 0.0, 2.0, 30.0, 1.0, 1.0, 1.0, 1.0, 10, 0.0, true, true, "pipe");
        s.mesh.frustum(-1.0, 0.0, 2.0, 24.0, 0.9, 0.9, 0.9, 0.9, 10, 0.0, true, true, "pipe");
        s.mesh.box_part(5.5, 12.0, 0.0, 11.5, -5.0, 5.0, "battery");
        s.sym.sym_labeled_box(24.0, 20.0, TINT_GRAY, "SP");
        b.add(s);
    }

    // 11-13: Backflow Preventer (RPZ), Pressure Reducing Valve (PRV), Main Ball Valve
    {
        let mut s = ItemSpec::new("hc-part-mep-rpz", "Backflow Preventer / RPZ Assembly", cat, 16.5, 8.0, 4.2, "plumbing", Mount::Wall)
            .elev(36.0)
            .slots(&[("brass", "metal-brass"), ("handle", "paint-blue")])
            .kw(&["backflow", "rpz", "irrigation", "check valve", "plumbing"])
            .mep("plumbing-equipment", "RPZ", 380.0);
        s.mesh.cyl_seg([-8.0, 5.0, 0.0], [8.0, 5.0, 0.0], 1.25, 1.25, 10, true, true, "brass");
        s.mesh.frustum(0.0, 0.0, 0.0, 4.5, 1.4, 1.4, 1.8, 1.8, 10, 0.0, true, true, "brass");
        for &vx in &[-5.5, 5.5] {
            s.mesh.frustum(vx, 0.0, 5.0, 7.6, 0.55, 0.55, 0.55, 0.55, 8, 0.0, true, true, "brass");
            s.mesh.box_part(vx - 0.3, vx + 2.5, 7.2, 7.9, -0.35, 0.35, "handle");
        }
        s.sym.sym_labeled_box(16.5, 4.2, TINT_WARM, "RPZ");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-prv", "Pressure Reducing Valve (PRV) Station", cat, 10.0, 7.4, 3.6, "plumbing", Mount::Wall)
            .elev(36.0)
            .slots(&[("brass", "metal-brass"), ("gauge", "paint-white")])
            .kw(&["prv", "pressure reducing valve", "water regulator", "plumbing"])
            .mep("plumbing-equipment", "PRV", 210.0);
        s.mesh.cyl_seg([-5.0, 1.2, 0.0], [5.0, 1.2, 0.0], 0.9, 0.9, 10, true, true, "brass");
        s.mesh.lathe(0.0, 0.0, &[(1.7, 1.2), (1.3, 5.4), (0.6, 7.4)], 12, "brass");
        s.mesh.cyl_seg([3.0, 3.2, -0.4], [3.0, 3.2, 1.2], 1.2, 1.2, 12, true, true, "gauge");
        s.sym.sym_labeled_box(10.0, 3.6, TINT_WARM, "PRV");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-ball-vlv", "Brass Main Shutoff Ball Valve", cat, 8.0, 4.2, 2.6, "plumbing", Mount::Wall)
            .elev(36.0)
            .slots(&[("brass", "metal-brass"), ("handle", "paint-red")])
            .kw(&["ball valve", "shutoff", "main valve", "water", "plumbing"])
            .mep("plumbing-fixture", "BV", 85.0);
        s.mesh.cyl_seg([-4.0, 1.1, 0.0], [4.0, 1.1, 0.0], 0.85, 0.85, 10, true, true, "brass");
        s.mesh.frustum(0.0, 0.0, 1.1, 3.6, 1.2, 1.2, 0.7, 0.7, 8, 0.0, true, true, "brass");
        s.mesh.box_part(-0.4, 3.8, 3.5, 4.2, -0.35, 0.35, "handle");
        s.sym.sym_labeled_box(8.0, 2.6, TINT_WARM, "BV");
        b.add(s);
    }

    // 14-15: Freeze-Proof Yard Hydrant & Dual Hot/Cold Exterior Hose Box
    {
        let mut s = ItemSpec::new("hc-part-mep-hydrant", "Freeze-Proof Exterior Yard Hydrant", cat, 3.8, 32.0, 12.0, "site", Mount::Floor)
            .slots(&[("pipe", "metal-galvanized"), ("head", "paint-red"), ("spout", "metal-brass")])
            .kw(&["yard hydrant", "freeze proof", "spigot", "farm", "garden", "plumbing"])
            .mep("plumbing-fixture", "HYD", 195.0);
        s.mesh.frustum(0.0, -1.5, 0.0, 25.0, 0.9, 0.9, 0.9, 0.9, 10, 0.0, true, true, "pipe");
        s.mesh.box_part(-1.6, 1.6, 24.5, 29.0, -3.2, 0.5, "head");
        s.mesh.cyl_seg([0.0, 28.5, -1.5], [0.0, 31.8, -5.8], 0.45, 0.45, 8, true, true, "head");
        s.mesh.cyl_seg([0.0, 26.2, 0.5], [0.0, 24.2, 5.2], 0.65, 0.55, 8, true, true, "spout");
        s.sym.sym_labeled_circle(3.5, TINT_COOL, "HYD");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-bib-dbl", "Recessed Dual Hot/Cold Exterior Hose Box", cat, 10.0, 8.0, 4.0, "plumbing", Mount::Wall)
            .elev(20.0)
            .slots(&[("box", "metal-stainless"), ("hot", "paint-red"), ("cold", "paint-blue"), ("brass", "metal-brass")])
            .kw(&["hose bib", "hot cold", "dog wash", "exterior", "spigot", "plumbing"])
            .mep("plumbing-fixture", "HB2", 240.0);
        s.mesh.box_part(-5.0, 5.0, 0.0, 8.0, -2.0, 1.2, "box");
        s.mesh.cyl_seg([-2.4, 4.0, 1.2], [-2.4, 4.0, 2.0], 0.9, 0.9, 10, true, true, "hot");
        s.mesh.cyl_seg([2.4, 4.0, 1.2], [2.4, 4.0, 2.0], 0.9, 0.9, 10, true, true, "cold");
        s.mesh.cyl_seg([0.0, 2.4, 1.2], [0.0, 1.5, 2.2], 0.55, 0.55, 8, true, true, "brass");
        s.sym.sym_wall_fixture(10.0, 4.0, TINT_COOL);
        b.add(s);
    }

    // 16-18: Washing Machine Pan, Water Heater Drain Pan, Grease Interceptor
    {
        let mut s = ItemSpec::new("hc-part-mep-pan-wash", "Washing Machine Floor Drain Pan 30\"x32\"", cat, 30.0, 2.5, 32.0, "plumbing", Mount::Floor)
            .slots(&[("pan", "plastic-white"), ("drain", "metal-brass")])
            .kw(&["drain pan", "washer pan", "laundry", "flood", "plumbing"])
            .mep("plumbing-fixture", "WP", 65.0);
        s.mesh.box_part(-15.0, 15.0, 0.0, 0.35, -16.0, 16.0, "pan");
        s.mesh.box_part(-15.0, -14.2, 0.35, 2.5, -16.0, 16.0, "pan");
        s.mesh.box_part(14.2, 15.0, 0.35, 2.5, -16.0, 16.0, "pan");
        s.mesh.box_part(-14.2, 14.2, 0.35, 2.5, -16.0, -15.2, "pan");
        s.mesh.box_part(-14.2, 14.2, 0.35, 2.5, 15.2, 16.0, "pan");
        s.mesh.frustum(0.0, 12.0, 0.3, 0.65, 1.1, 1.1, 1.1, 1.1, 10, 0.0, true, true, "drain");
        s.sym.sym_box_detail(30.0, 32.0, WHITE);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-pan-wh", "Water Heater Round Drain Pan 24\"", cat, 25.0, 2.5, 24.0, "plumbing", Mount::Floor)
            .slots(&[("pan", "metal-aluminum"), ("drain", "metal-brass")])
            .kw(&["water heater pan", "drain pan", "catch pan", "plumbing"])
            .mep("plumbing-fixture", "WHP", 48.0);
        s.mesh.frustum(0.0, 0.0, 0.0, 0.35, 12.0, 12.0, 12.0, 12.0, 18, 0.0, true, true, "pan");
        s.mesh.frustum(0.0, 0.0, 0.35, 2.5, 12.0, 12.0, 12.0, 12.0, 18, 0.0, false, false, "pan");
        s.mesh.frustum(0.0, 0.0, 2.25, 2.5, 11.4, 11.4, 12.0, 12.0, 18, 0.0, false, false, "pan");
        s.mesh.cyl_seg([11.5, 1.1, 0.0], [13.0, 1.1, 0.0], 0.55, 0.55, 8, true, true, "drain");
        s.sym.circle(0.0, 0.0, 12.0, Some(WHITE), INK, 1.1);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-mep-grease", "Under-Sink Grease Interceptor Trap 20\"", cat, 20.0, 15.0, 14.0, "plumbing", Mount::Floor)
            .slots(&[("tank", "paint-blue-gray"), ("lid", "metal-gunmetal"), ("pipe", "metal-black")])
            .kw(&["grease trap", "interceptor", "kitchen", "drain", "plumbing"])
            .mep("plumbing-equipment", "GT", 380.0);
        s.mesh.box_part(-9.0, 9.0, 0.0, 14.0, -7.0, 7.0, "tank");
        s.mesh.box_part(-9.4, 9.4, 14.0, 15.0, -7.4, 7.4, "lid");
        s.mesh.cyl_seg([-10.5, 10.5, 0.0], [-9.0, 10.5, 0.0], 1.2, 1.2, 10, true, true, "pipe");
        s.mesh.cyl_seg([9.0, 9.0, 0.0], [10.5, 9.0, 0.0], 1.2, 1.2, 10, true, true, "pipe");
        s.sym.sym_labeled_box(20.0, 14.0, TINT_GRAY, "GT");
        b.add(s);
    }

    // 19-20: Garage Trench Drain 36" & Linear Tile-In Shower Drain 36"
    for &(id, name, w, d, mat, abbr, cost) in &[
        ("hc-part-mep-trench-36", "Garage Floor Trench Drain 36\"", 36.0, 5.5, "metal-galvanized", "TD", 185.0),
        ("hc-part-mep-lin-drn-36", "Linear Tile-In Shower Drain 36\"", 36.0, 2.75, "metal-brushed", "LD", 240.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, 1.5, d, "plumbing", Mount::Floor)
            .slots(&[("grate", mat), ("channel", "plastic-black")])
            .kw(&["trench drain", "linear drain", "floor drain", "shower", "garage", "plumbing"])
            .mep("plumbing-fixture", abbr, cost);
        let (hw, hd) = (w * 0.5, d * 0.5);
        s.mesh.box_part(-hw, hw, 0.0, 1.2, -hd, hd, "channel");
        s.mesh.box_part(-hw, hw, 1.2, 1.5, -hd, -hd + 0.45, "grate");
        s.mesh.box_part(-hw, hw, 1.2, 1.5, hd - 0.45, hd, "grate");
        for i in 0..12 {
            let x = -hw + 1.5 + (w - 3.0) * (i as f64) / 11.0;
            s.mesh.box_part(x - 0.6, x + 0.6, 1.2, 1.5, -hd + 0.45, hd - 0.45, "grate");
        }
        s.sym.sym_slatted(w, d, 6, TINT_GRAY);
        b.add(s);
    }

    // 21-22: Recessed Plumbing Wall Access Panels (14"x14" and 14"x29")
    for &(id, name, h, cost) in &[
        ("hc-part-mep-access-14", "Plumbing Wall Access Panel 14\"x14\"", 14.0, 48.0),
        ("hc-part-mep-access-29", "Tall Plumbing Valve Access Panel 14\"x29\"", 29.0, 75.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, 14.0, h, 1.0, "plumbing", Mount::Wall)
            .elev(24.0)
            .slots(&[("frame", "metal-white"), ("door", "paint-white"), ("latch", "metal-chrome")])
            .kw(&["access panel", "service door", "plumbing", "shutoff", "wall"])
            .mep("plumbing-fixture", "AP", cost);
        s.mesh.frame_panel(-7.0, 7.0, 0.0, h, -0.5, 0.5, 1.0, 1.0, 0.15, false, "frame", "door");
        s.mesh.cyl_seg([5.0, h * 0.5, 0.35], [5.0, h * 0.5, 0.55], 0.4, 0.4, 8, true, true, "latch");
        s.sym.sym_wall_fixture(14.0, 1.0, WHITE);
        b.add(s);
    }
}

fn add_mep_elec_panels(b: &mut CatalogBuilder<'_>) {
    let cat = "Electrical/Panels & Distribution";

    // 1-2: Main Breaker Load Center 200A & Subpanel 100A
    for &(id, name, w, h, code, desc, cost) in &[
        ("hc-part-el-panel-200", "Main Breaker Load Center 200A", 15.5, 36.0, "MDP", "200A Main breaker load center, 40-space", 650.0),
        ("hc-part-el-sub-100", "Electrical Subpanel 100A", 14.5, 22.0, "SUB", "100A Subpanel, 20-space", 340.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, h, 4.2, "electrical", Mount::Wall)
            .elev(42.0)
            .slots(&[("cabinet", "paint-gray"), ("door", "paint-light-gray"), ("latch", "metal-black")])
            .kw(&["breaker panel", "load center", "electrical panel", "main panel", "subpanel"])
            .elec("device", code, desc, "wall", false, false, cost);
        let hw = w * 0.5;
        s.mesh.box_part(-hw, hw, 0.0, h, -2.1, 1.6, "cabinet");
        s.mesh.box_part(-hw + 1.0, hw - 1.0, 1.2, h - 1.2, 1.6, 2.1, "door");
        s.mesh.box_part(hw - 2.6, hw - 1.6, h * 0.5 - 1.2, h * 0.5 + 1.2, 2.0, 2.3, "latch");
        s.sym.sym_labeled_box(w, 4.2, TINT_GRAY, code);
        b.add(s);
    }

    // 3-4: Manual Generator Transfer Switch & 200A Automatic Transfer Switch (ATS)
    for &(id, name, w, h, code, desc, cost) in &[
        ("hc-part-el-xfr-man", "Manual Generator Transfer Switch (10-Circuit)", 12.0, 16.0, "MTS", "Manual 10-circuit generator transfer switch", 520.0),
        ("hc-part-el-xfr-ats", "Automatic Transfer Switch (ATS) 200A", 18.0, 28.0, "ATS", "200A Automatic generator transfer switch", 1150.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, w, h, 6.0, "electrical", Mount::Wall)
            .elev(46.0)
            .slots(&[("cabinet", "paint-gray"), ("panel", "metal-black"), ("meter", "paint-white")])
            .kw(&["transfer switch", "generator", "ats", "backup power", "electrical"])
            .elec("device", code, desc, "wall", false, false, cost);
        let hw = w * 0.5;
        s.mesh.box_part(-hw, hw, 0.0, h, -3.0, 2.6, "cabinet");
        s.mesh.box_part(-hw + 2.0, hw - 2.0, h * 0.3, h * 0.72, 2.6, 3.0, "panel");
        s.mesh.box_part(-hw + 2.5, hw - 2.5, h * 0.76, h * 0.9, 2.6, 3.0, "meter");
        s.sym.sym_labeled_box(w, 6.0, TINT_GRAY, code);
        b.add(s);
    }

    // 5-6: Exterior Electric Meter Socket & AC Disconnect Box
    {
        let mut s = ItemSpec::new("hc-part-el-meter", "Exterior Electric Meter Socket Base", cat, 11.0, 16.0, 7.5, "electrical", Mount::Wall)
            .elev(52.0)
            .slots(&[("box", "paint-ext-gray"), ("dome", "glass-clear"), ("face", "plastic-black")])
            .kw(&["electric meter", "utility", "meter base", "service entrance", "electrical"])
            .elec("device", "MTR", "200A Utility electric meter socket base", "wall", false, false, 290.0);
        s.mesh.box_part(-5.5, 5.5, 0.0, 16.0, -3.75, 0.6, "box");
        s.mesh.cyl_seg([0.0, 8.2, 0.6], [0.0, 8.2, 2.4], 3.3, 3.2, 14, true, true, "face");
        s.mesh.cyl_seg([0.0, 8.2, 0.6], [0.0, 8.2, 3.75], 3.55, 3.4, 14, true, true, "dome");
        s.sym.sym_labeled_box(11.0, 7.5, TINT_GRAY, "M");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-el-ac-disc", "Exterior AC Disconnect Pull-Out Box", cat, 6.0, 8.5, 3.5, "electrical", Mount::Wall)
            .elev(48.0)
            .slots(&[("box", "paint-ext-gray"), ("latch", "metal-black")])
            .kw(&["ac disconnect", "hvac disconnect", "pull out", "nema 3r", "electrical"])
            .elec("device", "DISC", "60A Non-fused outdoor AC disconnect box", "wall", false, false, 65.0);
        s.mesh.box_part(-3.0, 3.0, 0.0, 8.0, -1.75, 1.5, "box");
        s.mesh.box_part(-3.2, 3.2, 7.6, 8.5, -1.75, 1.75, "box");
        s.mesh.box_part(-1.0, 1.0, 0.6, 1.8, 1.5, 1.75, "latch");
        s.sym.sym_labeled_box(6.0, 3.5, TINT_GRAY, "D");
        b.add(s);
    }

    // 7-8: Level 2 EV Wallbox Charger & Freestanding Dual EV Pedestal
    {
        let mut s = ItemSpec::new("hc-part-el-ev-wall", "Level 2 EV Wallbox Charger 48A", cat, 10.0, 16.0, 5.5, "electrical", Mount::Wall)
            .elev(46.0)
            .slots(&[("body", "paint-white"), ("face", "plastic-black"), ("led", "light-led-cool"), ("cable", "rubber-black")])
            .kw(&["ev charger", "electric vehicle", "wallbox", "tesla", "j1772", "garage"])
            .elec("outlet", "EV", "Level 2 EV wallbox charger, 48A 240V", "wall", false, true, 680.0);
        s.mesh.box_part(-4.8, 4.8, 1.0, 16.0, -2.75, 1.8, "body");
        s.mesh.box_part(-4.0, 4.0, 2.2, 15.0, 1.8, 2.4, "face");
        s.mesh.box_part(-0.4, 0.4, 6.0, 12.0, 2.4, 2.6, "led");
        // Coiled side cable holster loop
        let loop_pts = [
            [4.8, 8.0, 0.0], [5.4, 4.0, 0.5], [4.8, 0.4, 0.0], [4.2, 4.0, -0.5], [4.8, 8.0, 0.0],
        ];
        s.mesh.sweep_tube(&loop_pts, 0.42, 6, true, true, "cable");
        s.sym.sym_labeled_box(10.0, 5.5, TINT_COOL, "EV");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-el-ev-ped", "Dual EV Charger Pedestal Post", cat, 14.0, 54.0, 10.0, "electrical", Mount::Floor)
            .slots(&[("post", "metal-black"), ("head", "paint-white"), ("led", "light-led-cool")])
            .kw(&["ev charger", "pedestal", "dual", "electric vehicle", "driveway", "garage"])
            .elec("outlet", "EV2", "Freestanding dual Level 2 EV charger pedestal", "none", false, true, 1450.0);
        s.mesh.box_part(-5.5, 5.5, 0.0, 1.0, -5.0, 5.0, "post");
        s.mesh.box_part(-3.2, 3.2, 1.0, 54.0, -2.2, 2.2, "post");
        s.mesh.box_part(-4.5, 4.5, 36.0, 51.0, 2.2, 4.5, "head");
        s.mesh.box_part(-4.5, 4.5, 36.0, 51.0, -4.5, -2.2, "head");
        s.mesh.box_part(-0.5, 0.5, 41.0, 47.0, 4.5, 4.8, "led");
        s.sym.sym_labeled_box(14.0, 10.0, TINT_COOL, "EV");
        b.add(s);
    }

    // 9-11: Home Energy Battery Wall Unit, Solar String Inverter, Whole-Home Surge Protector
    {
        let mut s = ItemSpec::new("hc-part-el-battery", "Home Energy Storage Battery Wall Unit", cat, 29.0, 45.0, 6.5, "electrical", Mount::Wall)
            .elev(12.0)
            .slots(&[("body", "paint-white"), ("side", "metal-black"), ("led", "light-led-cool")])
            .kw(&["home battery", "powerwall", "energy storage", "solar", "backup", "electrical"])
            .elec("device", "BAT", "13.5 kWh Wall-mounted home battery storage", "wall", false, false, 7800.0);
        s.mesh.box_part(-14.5, 14.5, 0.0, 45.0, -3.25, 2.6, "side");
        s.mesh.box_part(-13.8, 13.8, 0.4, 44.6, 2.6, 3.25, "body");
        s.mesh.box_part(13.8, 14.5, 16.0, 28.0, 2.6, 3.2, "led");
        s.sym.sym_labeled_box(29.0, 6.5, TINT_COOL, "BAT");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-el-inverter", "Solar String Inverter Wall Unit", cat, 16.0, 22.0, 8.0, "electrical", Mount::Wall)
            .elev(48.0)
            .slots(&[("body", "paint-white"), ("sink", "metal-black"), ("dial", "paint-red")])
            .kw(&["solar inverter", "pv", "string inverter", "renewable", "electrical"])
            .elec("device", "INV", "7.6 kW Grid-tie solar string inverter", "wall", false, false, 1850.0);
        s.mesh.box_part(-8.0, 8.0, 2.0, 22.0, -4.0, -2.0, "sink");
        s.mesh.box_part(-7.6, 7.6, 3.0, 21.5, -2.0, 3.8, "body");
        s.mesh.cyl_seg([0.0, 5.0, 3.8], [0.0, 5.0, 4.4], 1.4, 1.4, 10, true, true, "dial");
        s.sym.sym_labeled_box(16.0, 8.0, TINT_WARM, "INV");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-el-surge", "Whole-Home Surge Protection Device", cat, 4.0, 5.0, 3.0, "electrical", Mount::Wall)
            .elev(52.0)
            .slots(&[("body", "plastic-gray"), ("led", "paint-green")])
            .kw(&["surge protector", "spd", "panel", "lightning", "electrical"])
            .elec("device", "SPD", "Type 1/2 Whole-home surge protection device", "wall", false, false, 165.0);
        s.mesh.box_part(-2.0, 2.0, 0.0, 5.0, -1.5, 1.5, "body");
        s.mesh.cyl_seg([-0.8, 3.5, 1.4], [-0.8, 3.5, 1.6], 0.3, 0.3, 8, true, true, "led");
        s.mesh.cyl_seg([0.8, 3.5, 1.4], [0.8, 3.5, 1.6], 0.3, 0.3, 8, true, true, "led");
        s.sym.sym_labeled_box(4.0, 3.0, TINT_GRAY, "SP");
        b.add(s);
    }

    // 12-14: Structured Media Enclosures (28" & 42") and Wall 6U Network Rack
    for &(id, name, h, code, cost) in &[
        ("hc-part-el-media-28", "Structured Media Enclosure 28\"", 28.0, "SM28", 185.0),
        ("hc-part-el-media-42", "Structured Media Enclosure 42\"", 42.0, "SM42", 265.0),
    ] {
        let mut s = ItemSpec::new(id, name, cat, 15.5, h, 4.0, "electrical", Mount::Wall)
            .elev(40.0)
            .slots(&[("cabinet", "metal-white"), ("vent", "paint-light-gray")])
            .kw(&["structured media", "low voltage", "network", "patch panel", "smart home"])
            .elec("device", code, "Recessed structured media wiring enclosure", "wall", false, false, cost);
        s.mesh.box_part(-7.75, 7.75, 0.0, h, -2.0, 1.5, "cabinet");
        s.mesh.box_part(-7.0, 7.0, 1.0, h - 1.0, 1.5, 2.0, "cabinet");
        s.mesh.box_part(-4.8, 4.8, h * 0.2, h * 0.8, 1.9, 2.08, "vent");
        s.sym.sym_labeled_box(15.5, 4.0, WHITE, "SM");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-el-rack-6u", "Wall-Mount 6U Network Patch Rack", cat, 23.5, 14.0, 18.0, "electrical", Mount::Wall)
            .elev(60.0)
            .slots(&[("frame", "metal-black"), ("switch", "metal-gunmetal"), ("led", "light-led-cool")])
            .kw(&["network rack", "6u", "patch panel", "server", "ethernet", "closet"])
            .elec("device", "NET", "6U Wall-mounted network equipment rack", "wall", false, true, 320.0);
        s.mesh.box_part(-11.75, 11.75, 0.0, 14.0, -9.0, 8.5, "frame");
        for i in 0..3 {
            let y0 = 2.0 + (i as f64) * 3.6;
            s.mesh.box_part(-10.2, 10.2, y0, y0 + 2.8, 8.2, 9.0, "switch");
        }
        s.mesh.box_part(-8.0, 8.0, 10.2, 10.6, 8.9, 9.1, "led");
        s.sym.sym_labeled_box(23.5, 18.0, TINT_GRAY, "NET");
        b.add(s);
    }

    // 15-18: Doorbell Chime, Exterior Weatherproof GFCI Box, Pop-Up Counter Grommet, Brass Floor Box
    {
        let mut s = ItemSpec::new("hc-part-el-chime", "Doorbell Chime & Resonator Box", cat, 8.5, 12.0, 2.6, "electrical", Mount::Wall)
            .elev(74.0)
            .slots(&[("cover", "trim-white"), ("tubes", "metal-brass")])
            .kw(&["doorbell", "chime", "bell", "entry", "electrical"])
            .elec("device", "CHM", "Wired two-note doorbell chime box", "wall", false, false, 75.0);
        s.mesh.box_part(-4.25, 4.25, 5.5, 12.0, -1.3, 1.3, "cover");
        s.mesh.frustum(-1.6, 0.0, 0.0, 5.5, 0.45, 0.45, 0.45, 0.45, 8, 0.0, true, true, "tubes");
        s.mesh.frustum(1.6, 0.0, 1.2, 5.5, 0.45, 0.45, 0.45, 0.45, 8, 0.0, true, true, "tubes");
        s.sym.sym_labeled_box(8.5, 2.6, WHITE, "CH");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-el-wp-gfci", "Exterior In-Use Weatherproof GFCI Box", cat, 3.6, 5.5, 3.4, "electrical", Mount::Wall)
            .elev(18.0)
            .slots(&[("box", "plastic-gray"), ("cover", "acrylic-clear")])
            .kw(&["gfci", "weatherproof", "in-use cover", "exterior outlet", "bubble cover"])
            .elec("outlet", "WP", "Weatherproof in-use GFCI outdoor receptacle", "wall", true, true, 48.0);
        s.mesh.box_part(-1.8, 1.8, 0.0, 5.5, -1.7, -0.8, "box");
        s.mesh.box_part(-1.7, 1.7, 0.2, 5.3, -0.8, 1.7, "cover");
        s.sym.sym_labeled_box(3.6, 3.4, TINT_COOL, "WP");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-el-popup", "Countertop Pop-Up Power Grommet", cat, 4.5, 6.5, 4.5, "electrical", Mount::Floor)
            .elev(36.0)
            .slots(&[("bezel", "metal-brushed"), ("tower", "plastic-black")])
            .kw(&["pop up", "countertop outlet", "island", "grommet", "usb", "electrical"])
            .elec("outlet", "POP", "Pop-up countertop GFCI & USB power tower", "none", false, true, 165.0);
        s.mesh.frustum(0.0, 0.0, 0.0, 0.4, 2.25, 2.25, 2.1, 2.1, 14, 0.0, true, true, "bezel");
        s.mesh.frustum(0.0, 0.0, 0.4, 6.1, 1.65, 1.65, 1.65, 1.65, 14, 0.0, true, true, "tower");
        s.mesh.frustum(0.0, 0.0, 6.1, 6.5, 1.9, 1.9, 1.9, 1.9, 14, 0.0, true, true, "bezel");
        s.sym.sym_labeled_circle(2.25, TINT_GRAY, "P");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-el-floor-br", "Recessed Brass Floor Duplex Box", cat, 5.0, 0.5, 5.0, "electrical", Mount::Floor)
            .slots(&[("brass", "metal-brass"), ("lid", "metal-bronze")])
            .kw(&["floor outlet", "brass", "recessed", "duplex", "living room", "electrical"])
            .elec("outlet", "FLR", "Recessed solid brass floor duplex receptacle", "floor", true, true, 125.0);
        s.mesh.box_part(-2.5, 2.5, 0.0, 0.3, -2.5, 2.5, "brass");
        s.mesh.frustum(-1.0, 0.0, 0.3, 0.5, 0.8, 0.8, 0.8, 0.8, 12, 0.0, true, true, "lid");
        s.mesh.frustum(1.0, 0.0, 0.3, 0.5, 0.8, 0.8, 0.8, 0.8, 12, 0.0, true, true, "lid");
        s.sym.sym_labeled_box(5.0, 5.0, TINT_WARM, "F");
        b.add(s);
    }
}

fn add_mep_elec_devices(b: &mut CatalogBuilder<'_>) {
    let cat = "Electrical/Devices";

    // 1: Smart Video Doorbell
    {
        let mut s = ItemSpec::new("hc-part-el-doorbell", "Smart Video Doorbell", cat, 2.0, 5.2, 1.1, "electrical", Mount::Wall)
            .elev(48.0)
            .slots(&[("body", "metal-gunmetal"), ("lens", "plastic-black"), ("ring", "light-led-cool")])
            .kw(&["video doorbell", "smart", "camera", "ring", "entry", "security"])
            .elec("device", "VDB", "Smart Wi-Fi video doorbell camera", "wall", false, false, 185.0);
        s.mesh.box_part(-1.0, 1.0, 0.0, 5.2, -0.55, 0.45, "body");
        s.mesh.cyl_seg([0.0, 3.8, 0.45], [0.0, 3.8, 0.55], 0.55, 0.55, 10, true, true, "lens");
        s.mesh.cyl_seg([0.0, 1.4, 0.45], [0.0, 1.4, 0.55], 0.62, 0.62, 10, true, true, "ring");
        s.sym.sym_labeled_box(2.4, 1.6, TINT_COOL, "DB");
        b.add(s);
    }

    // 2: Exterior Security Floodlight Camera
    {
        let mut s = ItemSpec::new("hc-part-el-cam-flood", "Security Floodlight Camera", cat, 11.0, 7.5, 6.5, "electrical", Mount::Wall)
            .elev(96.0)
            .slots(&[("body", "paint-white"), ("lens", "light-diffuser"), ("cam", "plastic-black")])
            .kw(&["floodlight", "security camera", "motion", "exterior", "smart"])
            .elec("device", "CAM", "Exterior dual-head LED floodlight security camera", "wall", false, true, 240.0);
        s.mesh.cyl_seg([0.0, 4.5, -3.25], [0.0, 4.5, -2.4], 2.2, 2.0, 12, true, true, "body");
        for &sx in &[-3.6, 3.6] {
            s.mesh.box_part(sx - 2.0, sx + 2.0, 4.2, 7.2, -1.5, 2.2, "body");
            s.mesh.box_part(sx - 1.7, sx + 1.7, 4.5, 6.9, 2.2, 2.4, "lens");
        }
        s.mesh.frustum(0.0, 0.5, 0.0, 3.8, 1.5, 1.5, 1.4, 1.4, 12, 0.0, true, true, "body");
        s.mesh.cyl_seg([0.0, 1.8, 1.5], [0.0, 1.8, 2.4], 0.9, 0.9, 10, true, true, "cam");
        s.sym.sym_labeled_box(11.0, 6.5, WHITE, "CAM");
        b.add(s);
    }

    // 3: Ceiling Occupancy / Motion Sensor
    {
        let mut s = ItemSpec::new("hc-part-el-occ-ceil", "Ceiling Occupancy / Motion Sensor", cat, 4.5, 1.6, 4.5, "electrical", Mount::Ceiling)
            .slots(&[("body", "plastic-white"), ("lens", "glass-frosted")])
            .kw(&["occupancy sensor", "motion", "ceiling", "lighting control", "electrical"])
            .elec("device", "OCC", "360-degree ceiling occupancy motion sensor", "ceiling", false, false, 68.0);
        s.mesh.frustum(0.0, 0.0, 0.8, 1.6, 2.25, 2.25, 2.25, 2.25, 14, 0.0, true, true, "body");
        s.mesh.lathe(0.0, 0.0, &[(0.0, 0.0), (1.3, 0.35), (1.6, 0.8)], 12, "lens");
        s.sym.sym_labeled_circle(2.25, WHITE, "OS");
        b.add(s);
    }

    // 4-5: Entry Intercom Keypad & In-Wall Audio Volume Control
    {
        let mut s = ItemSpec::new("hc-part-el-keypad", "Security & Intercom Wall Keypad", cat, 6.5, 4.8, 1.2, "electrical", Mount::Wall)
            .elev(52.0)
            .slots(&[("body", "plastic-white"), ("screen", "plastic-black")])
            .kw(&["keypad", "security", "alarm", "intercom", "panel", "smart home"])
            .elec("device", "KP", "Wall-mounted security and entry keypad", "wall", false, false, 165.0);
        s.mesh.box_part(-3.25, 3.25, 0.0, 4.8, -0.6, 0.45, "body");
        s.mesh.box_part(-2.6, 2.6, 0.8, 4.1, 0.45, 0.6, "screen");
        s.sym.sym_labeled_box(6.5, 1.6, WHITE, "KP");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-el-audio-vol", "In-Wall Audio Volume Control Dial", cat, 2.8, 4.5, 1.5, "electrical", Mount::Wall)
            .elev(48.0)
            .slots(&[("plate", "plastic-white"), ("knob", "metal-brushed")])
            .kw(&["volume control", "audio", "speaker", "rotary", "wall plate", "electrical"])
            .elec("device", "VOL", "In-wall impedance-matching speaker volume control", "wall", true, false, 58.0);
        s.mesh.box_part(-1.4, 1.4, 0.0, 4.5, -0.75, -0.35, "plate");
        s.mesh.cyl_seg([0.0, 2.25, -0.35], [0.0, 2.25, 0.75], 0.75, 0.68, 12, true, true, "knob");
        s.sym.sym_labeled_box(2.8, 1.5, WHITE, "VC");
        b.add(s);
    }

    // 6-7: Recessed TV Media Wall Box & Under-Cabinet Angled Power Strip
    {
        let mut s = ItemSpec::new("hc-part-el-tv-recess", "Recessed TV Media & Power Wall Box", cat, 5.2, 5.2, 3.5, "electrical", Mount::Wall)
            .elev(56.0)
            .slots(&[("trim", "plastic-white"), ("recess", "plastic-black")])
            .kw(&["recessed outlet", "tv box", "media", "hdmi", "cable pass through"])
            .elec("outlet", "TVB", "Recessed dual-gang TV power and low-voltage box", "wall", true, true, 54.0);
        s.mesh.frame_panel(-2.6, 2.6, 0.0, 5.2, -1.75, 1.75, 0.65, 0.65, 2.6, false, "trim", "recess");
        s.sym.sym_labeled_box(5.2, 3.5, WHITE, "TV");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-el-plugmold", "Under-Cabinet Angled Power Strip 36\"", cat, 36.0, 2.0, 2.2, "electrical", Mount::Wall)
            .elev(52.0)
            .slots(&[("body", "metal-aluminum"), ("outlets", "plastic-white")])
            .kw(&["plugmold", "under cabinet", "power strip", "kitchen", "outlet", "electrical"])
            .elec("outlet", "PM", "36-inch angled under-cabinet power strip", "none", false, true, 125.0);
        let prof = [(0.0, -1.1), (2.0, -1.1), (2.0, 1.1), (0.0, -0.2)];
        s.mesh.extrude_yz(&prof, -18.0, 18.0, "body");
        for i in 0..5 {
            let x = -14.0 + (i as f64) * 7.0;
            s.mesh.box_part(x - 1.2, x + 1.2, 0.7, 1.6, -0.1, 0.65, "outlets");
        }
        s.sym.sym_wall_fixture(36.0, 2.2, TINT_GRAY);
        b.add(s);
    }

    // 8-9: Central Vacuum Wall Inlet & Garage Central Vacuum Canister Unit
    {
        let mut s = ItemSpec::new("hc-part-el-cvac-in", "Central Vacuum Wall Inlet Valve", cat, 3.5, 5.2, 1.0, "electrical", Mount::Wall)
            .elev(14.0)
            .slots(&[("plate", "plastic-white"), ("port", "plastic-gray")])
            .kw(&["central vac", "vacuum", "wall inlet", "valve", "cleaning"])
            .elec("device", "CV", "Central vacuum low-voltage wall inlet valve", "wall", true, false, 38.0);
        s.mesh.box_part(-1.75, 1.75, 0.0, 5.2, -0.5, 0.25, "plate");
        s.mesh.cyl_seg([0.0, 2.6, 0.25], [0.0, 2.6, 0.5], 1.1, 1.1, 12, true, true, "port");
        s.sym.sym_labeled_box(3.5, 1.5, WHITE, "CV");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-el-cvac-unit", "Garage Central Vacuum Power Unit", cat, 15.0, 40.0, 15.0, "electrical", Mount::Wall)
            .elev(24.0)
            .slots(&[("motor", "metal-brushed"), ("canister", "paint-charcoal"), ("pipe", "plastic-white")])
            .kw(&["central vacuum", "power unit", "canister", "garage", "vac"])
            .elec("device", "CVU", "Central vacuum garage canister power unit", "wall", false, true, 890.0);
        s.mesh.frustum(0.0, 0.0, 0.0, 18.0, 6.8, 6.8, 7.2, 7.2, 16, 0.0, true, true, "canister");
        s.mesh.frustum(0.0, 0.0, 18.0, 38.0, 7.2, 7.2, 7.2, 7.2, 16, 0.0, true, true, "motor");
        s.mesh.cyl_seg([7.0, 32.0, 0.0], [8.5, 32.0, 0.0], 1.2, 1.2, 10, true, true, "pipe");
        s.sym.sym_labeled_circle(7.5, TINT_GRAY, "CV");
        b.add(s);
    }

    // 10-12: Radon Mitigation Fan, Hardwired CO Detector, Concealed Fire Sprinkler Head
    {
        let mut s = ItemSpec::new("hc-part-el-radon", "Radon Mitigation Inline Fan & Manometer", cat, 12.0, 36.0, 12.0, "hvac", Mount::Wall)
            .elev(36.0)
            .slots(&[("pipe", "plastic-white"), ("fan", "plastic-gray"), ("gauge", "paint-blue")])
            .kw(&["radon", "mitigation", "fan", "manometer", "basement", "vent"])
            .mep("hvac-equipment", "RAD", 420.0);
        s.mesh.frustum(0.0, 0.0, 0.0, 36.0, 2.2, 2.2, 2.2, 2.2, 12, 0.0, true, true, "pipe");
        s.mesh.lathe(0.0, 0.0, &[(2.3, 14.0), (5.8, 17.5), (5.8, 22.5), (2.3, 26.0)], 14, "fan");
        s.mesh.box_part(2.2, 3.6, 6.0, 12.0, -0.5, 0.5, "gauge");
        s.sym.sym_labeled_circle(6.0, TINT_COOL, "RN");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-el-co-alarm", "Hardwired Carbon Monoxide Detector", cat, 5.2, 5.2, 1.6, "electrical", Mount::Wall)
            .elev(60.0)
            .slots(&[("body", "plastic-white"), ("screen", "plastic-black")])
            .kw(&["carbon monoxide", "co detector", "alarm", "safety", "life safety"])
            .elec("device", "CO", "Hardwired carbon monoxide alarm with digital display", "wall", false, false, 45.0);
        s.mesh.box_part(-2.6, 2.6, 0.0, 5.2, -0.8, 0.65, "body");
        s.mesh.box_part(-1.5, 1.5, 2.2, 3.6, 0.65, 0.8, "screen");
        s.sym.sym_labeled_box(5.2, 1.6, WHITE, "CO");
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-el-sprinkler", "Concealed Ceiling Fire Sprinkler Head", cat, 3.5, 1.0, 3.5, "plumbing", Mount::Ceiling)
            .slots(&[("plate", "paint-white"), ("ring", "metal-chrome")])
            .kw(&["fire sprinkler", "concealed", "life safety", "ceiling", "suppression"])
            .mep("plumbing-fixture", "FS", 85.0);
        s.mesh.frustum(0.0, 0.0, 0.2, 1.0, 1.75, 1.75, 1.75, 1.75, 14, 0.0, true, true, "ring");
        s.mesh.frustum(0.0, 0.0, 0.0, 0.25, 1.55, 1.55, 1.55, 1.55, 14, 0.0, true, true, "plate");
        s.sym.sym_labeled_circle(2.0, WHITE, "FS");
        b.add(s);
    }
}

fn add_mep_plumbing_fixtures(b: &mut CatalogBuilder<'_>) {
    // 1-3: Kitchen Specialty Faucets (Pot Filler, Pull-Down Spring, Instant Hot Tap)
    {
        let mut s = ItemSpec::new("hc-part-plm-pot-fill", "Wall-Mount Articulated Pot Filler Faucet", "Plumbing/Kitchen", 4.6, 5.8, 14.0, "fixtures", Mount::Wall)
            .elev(50.0)
            .slots(&[("metal", "metal-brass")])
            .kw(&["pot filler", "faucet", "kitchen", "stove", "wall mount", "plumbing"])
            .price(340.0, 165.0)
            .fixture(FixtureMeta { hot: false, cold: true, drain: false, vented: false, supply_h: 50.0, drain_h: 0.0, drain_back: 0.0, supply_sz: 0.5, drain_sz: 0.0 });
        s.mesh.cyl_seg([0.0, 3.0, -7.0], [0.0, 3.0, -6.3], 1.5, 1.3, 12, true, true, "metal");
        let arm = [
            [0.0, 3.0, -6.3], [0.0, 3.0, -1.5], [2.4, 3.0, 2.5], [0.0, 3.0, 6.2], [0.0, 0.0, 6.2],
        ];
        s.mesh.sweep_tube(&arm, 0.45, 8, true, true, "metal");
        s.mesh.frustum(0.0, -4.5, 3.4, 5.8, 0.35, 0.35, 0.35, 0.35, 8, 0.0, true, true, "metal");
        s.mesh.frustum(0.0, 6.2, 3.4, 5.8, 0.35, 0.35, 0.35, 0.35, 8, 0.0, true, true, "metal");
        s.sym.line(0.0, -7.0, 0.0, 6.2, INK, 1.3);
        s.sym.circle(0.0, 6.2, 0.9, Some(WHITE), INK, 1.0);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-plm-pull-kit", "Pull-Down Spring-Neck Kitchen Faucet", "Plumbing/Kitchen", 4.4, 20.0, 10.5, "fixtures", Mount::Floor)
            .elev(36.0)
            .slots(&[("metal", "metal-stainless"), ("spring", "metal-black")])
            .kw(&["kitchen faucet", "pull down", "spring neck", "commercial", "sink", "plumbing"])
            .price(285.0, 130.0);
        s.mesh.frustum(0.0, -3.5, 0.0, 7.0, 1.1, 1.1, 0.85, 0.85, 12, 0.0, true, true, "metal");
        let neck = [
            [0.0, 6.8, -3.5], [0.0, 15.0, -3.5], [0.0, 19.2, -1.0],
            [0.0, 19.2, 2.5], [0.0, 15.0, 4.5], [0.0, 9.5, 4.5],
        ];
        s.mesh.sweep_tube(&neck, 0.48, 8, true, true, "spring");
        s.mesh.frustum(0.0, 4.5, 7.0, 9.8, 1.0, 1.0, 0.65, 0.65, 10, 0.0, true, true, "metal");
        s.mesh.cyl_seg([0.9, 3.6, -3.5], [2.9, 5.2, -3.5], 0.28, 0.22, 6, true, true, "metal");
        s.sym.circle(0.0, -3.5, 1.3, Some(WHITE), INK, 1.1);
        s.sym.line(0.0, -3.5, 0.0, 4.5, INK, 1.2);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-plm-hot-tap", "Instant Hot & Filtered Water Tap", "Plumbing/Kitchen", 2.8, 10.5, 5.5, "fixtures", Mount::Floor)
            .elev(36.0)
            .slots(&[("metal", "metal-chrome")])
            .kw(&["instant hot", "filtered water", "drinking faucet", "ro tap", "kitchen"])
            .price(210.0, 95.0);
        s.mesh.frustum(0.0, -1.8, 0.0, 2.0, 0.9, 0.9, 0.6, 0.6, 10, 0.0, true, true, "metal");
        s.mesh.cyl_seg([0.5, 1.5, -1.8], [2.0, 2.5, -1.8], 0.22, 0.18, 6, true, true, "metal");
        let neck = [[0.0, 1.8, -1.8], [0.0, 8.8, -1.8], [0.0, 10.2, 0.2], [0.0, 9.2, 2.4], [0.0, 7.6, 2.4]];
        s.mesh.sweep_tube(&neck, 0.28, 8, true, true, "metal");
        s.sym.circle(0.0, -1.8, 0.9, Some(WHITE), INK, 1.0);
        s.sym.line(0.0, -1.8, 0.0, 2.4, INK, 1.0);
        b.add(s);
    }

    // 4-12: Bath Plumbing Fixtures (Roman Tub Filler, Floor Tub Filler, Thermostatic Valve, Rain Shower, Slide Bar, Body Jets, Shower Bench, Urinal, Mop Basin)
    {
        let mut s = ItemSpec::new("hc-part-plm-tub-roman", "Deck-Mount Roman Tub Filler Faucet", "Plumbing/Bath", 14.0, 9.5, 10.0, "fixtures", Mount::Floor)
            .elev(22.0)
            .slots(&[("metal", "metal-nickel-polished")])
            .kw(&["roman tub", "tub filler", "faucet", "deck mount", "bath", "plumbing"])
            .price(390.0, 165.0);
        let spout = [[0.0, 0.0, -3.0], [0.0, 7.5, -2.5], [0.0, 9.2, 0.5], [0.0, 7.2, 4.2], [0.0, 5.5, 4.5]];
        s.mesh.sweep_tube(&spout, 0.72, 10, true, true, "metal");
        for &hx in &[-5.2, 5.2] {
            s.mesh.frustum(hx, -3.0, 0.0, 3.2, 1.2, 1.2, 0.7, 0.7, 10, 0.0, true, true, "metal");
            s.mesh.cyl_seg([hx - 1.6, 2.8, -3.0], [hx + 1.6, 2.8, -3.0], 0.26, 0.26, 6, true, true, "metal");
            s.mesh.cyl_seg([hx, 2.8, -4.6], [hx, 2.8, -1.4], 0.26, 0.26, 6, true, true, "metal");
        }
        s.sym.circle(-5.2, -3.0, 1.2, Some(WHITE), INK, 1.0);
        s.sym.circle(5.2, -3.0, 1.2, Some(WHITE), INK, 1.0);
        s.sym.line(0.0, -3.0, 0.0, 4.5, INK, 1.3);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-plm-tub-floor", "Freestanding Floor-Mount Tub Filler", "Plumbing/Bath", 8.0, 42.0, 12.0, "fixtures", Mount::Floor)
            .slots(&[("metal", "metal-black")])
            .kw(&["tub filler", "freestanding", "floor mount", "soaking tub", "faucet", "bath"])
            .price(580.0, 240.0)
            .fixture(FixtureMeta { hot: true, cold: true, drain: false, vented: false, supply_h: 0.0, drain_h: 0.0, drain_back: 0.0, supply_sz: 0.5, drain_sz: 0.0 });
        s.mesh.frustum(0.0, -3.0, 0.0, 1.0, 2.8, 2.8, 2.4, 2.4, 14, 0.0, true, true, "metal");
        s.mesh.frustum(0.0, -3.0, 1.0, 35.0, 0.95, 0.95, 0.9, 0.9, 12, 0.0, true, true, "metal");
        let spout = [[0.0, 34.5, -3.0], [0.0, 40.5, -2.5], [0.0, 41.5, 1.2], [0.0, 38.5, 5.2], [0.0, 36.2, 5.4]];
        s.mesh.sweep_tube(&spout, 0.6, 8, true, true, "metal");
        // Handheld wand cradled on right side
        s.mesh.cyl_seg([2.4, 27.0, -3.0], [2.4, 34.5, -3.0], 0.45, 0.65, 8, true, true, "metal");
        s.sym.circle(0.0, -3.0, 2.8, Some(TINT_GRAY), INK, 1.1);
        s.sym.line(0.0, -3.0, 0.0, 5.4, INK, 1.3);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-plm-shw-valve", "Thermostatic Shower Valve & Diverter Trim", "Plumbing/Bath", 6.5, 10.5, 3.2, "fixtures", Mount::Wall)
            .elev(44.0)
            .slots(&[("metal", "metal-brushed")])
            .kw(&["shower valve", "thermostatic", "diverter", "trim", "bath", "plumbing"])
            .price(320.0, 165.0);
        s.mesh.box_part(-3.25, 3.25, 0.0, 10.5, -1.6, -1.2, "metal");
        s.mesh.cyl_seg([0.0, 3.2, -1.2], [0.0, 3.2, 1.4], 1.15, 1.05, 12, true, true, "metal");
        s.mesh.cyl_seg([0.0, 7.6, -1.2], [0.0, 7.6, 1.2], 0.95, 0.85, 12, true, true, "metal");
        s.sym.sym_wall_fixture(6.5, 3.2, WHITE);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-plm-shw-rain", "Ceiling Rainfall Shower Head 12\"", "Plumbing/Bath", 12.0, 8.0, 12.0, "fixtures", Mount::Ceiling)
            .slots(&[("metal", "metal-chrome")])
            .kw(&["rain shower", "rainfall", "ceiling shower", "head", "bath", "plumbing"])
            .price(260.0, 130.0);
        s.mesh.frustum(0.0, 0.0, 7.4, 8.0, 1.4, 1.4, 1.4, 1.4, 10, 0.0, true, true, "metal");
        s.mesh.frustum(0.0, 0.0, 0.6, 7.4, 0.45, 0.45, 0.45, 0.45, 10, 0.0, true, true, "metal");
        s.mesh.box_part(-6.0, 6.0, 0.0, 0.65, -6.0, 6.0, "metal");
        s.sym.sym_box_detail(12.0, 12.0, TINT_COOL);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-plm-shw-slide", "Slide-Bar Handheld Shower Assembly", "Plumbing/Bath", 4.5, 28.0, 5.5, "fixtures", Mount::Wall)
            .elev(48.0)
            .slots(&[("metal", "metal-brushed"), ("face", "plastic-gray")])
            .kw(&["handheld shower", "slide bar", "wand", "bath", "ada", "plumbing"])
            .price(220.0, 110.0);
        s.mesh.frustum(0.0, -0.4, 1.5, 26.5, 0.45, 0.45, 0.45, 0.45, 10, 0.0, true, true, "metal");
        for &sy in &[2.0, 26.0] {
            s.mesh.cyl_seg([0.0, sy, -2.75], [0.0, sy, -0.4], 0.75, 0.55, 10, true, true, "metal");
        }
        s.mesh.cyl_seg([0.0, 14.0, 0.5], [0.0, 21.5, 2.2], 0.42, 0.65, 8, true, true, "metal");
        s.mesh.cyl_seg([0.0, 22.0, 2.0], [0.0, 22.0, 2.7], 1.8, 1.8, 12, true, true, "face");
        s.sym.sym_wall_fixture(4.5, 5.5, WHITE);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-plm-shw-jets", "Recessed Shower Body Spray Jets (3-Pack)", "Plumbing/Bath", 4.0, 32.0, 2.0, "fixtures", Mount::Wall)
            .elev(36.0)
            .slots(&[("metal", "metal-chrome"), ("nozzle", "plastic-gray")])
            .kw(&["body spray", "shower jets", "spa", "bath", "plumbing"])
            .price(295.0, 180.0);
        for &sy in &[2.0, 16.0, 30.0] {
            s.mesh.cyl_seg([0.0, sy, -1.0], [0.0, sy, 0.2], 1.8, 1.7, 12, true, true, "metal");
            s.mesh.cyl_seg([0.0, sy, 0.2], [0.0, sy, 0.9], 1.1, 0.9, 10, true, true, "nozzle");
        }
        s.sym.sym_wall_fixture(4.0, 2.0, TINT_COOL);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-plm-shw-bench", "Folding Teak & Steel Shower Bench 20\"", "Plumbing/Bath", 20.0, 18.0, 14.0, "fixtures", Mount::Wall)
            .elev(17.5)
            .slots(&[("wood", "wood-teak"), ("frame", "metal-stainless")])
            .kw(&["shower bench", "folding seat", "ada", "teak", "bath", "accessibility"])
            .price(290.0, 110.0);
        s.mesh.box_part(-9.5, 9.5, 14.0, 17.5, -7.0, -6.2, "frame");
        for i in 0..4 {
            let z0 = -5.6 + (i as f64) * 3.1;
            s.mesh.box_part(-10.0, 10.0, 16.8, 18.0, z0, z0 + 2.5, "wood");
        }
        for &sx in &[-8.2, 8.2] {
            s.mesh.cyl_seg([sx, 0.5, -6.5], [sx, 16.8, 4.8], 0.5, 0.5, 8, true, true, "frame");
        }
        s.sym.sym_slatted(20.0, 14.0, 4, TINT_WARM);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-plm-urinal", "Wall-Hung Porcelain Urinal", "Plumbing/Bath", 14.5, 32.0, 14.0, "fixtures", Mount::Wall)
            .elev(22.0)
            .slots(&[("china", "porcelain-white"), ("valve", "metal-chrome")])
            .kw(&["urinal", "porcelain", "flushometer", "bath", "commercial", "plumbing"])
            .price(440.0, 240.0)
            .fixture(FixtureMeta { hot: false, cold: true, drain: true, vented: true, supply_h: 50.0, drain_h: 24.0, drain_back: 2.0, supply_sz: 0.75, drain_sz: 2.0 });
        s.mesh.box_part(-7.25, 7.25, 2.0, 24.0, -7.0, -3.5, "china");
        s.mesh.box_part(-7.25, -5.6, 2.0, 23.0, -3.5, 5.5, "china");
        s.mesh.box_part(5.6, 7.25, 2.0, 23.0, -3.5, 5.5, "china");
        s.mesh.rect_frustum(0.0, 0.0, 0.0, 6.0, 11.0, 10.0, 14.5, 14.0, "china");
        // Chrome top flushometer valve
        s.mesh.frustum(0.0, -3.0, 24.0, 31.0, 0.7, 0.7, 0.7, 0.7, 10, 0.0, true, true, "valve");
        s.mesh.cyl_seg([0.0, 30.0, -7.0], [0.0, 30.0, -2.5], 0.6, 0.6, 8, true, true, "valve");
        s.mesh.cyl_seg([0.0, 29.5, -2.5], [3.5, 29.5, -2.5], 0.3, 0.3, 6, true, true, "valve");
        s.sym.sym_box_detail(14.5, 14.0, WHITE);
        b.add(s);
    }
    {
        let mut s = ItemSpec::new("hc-part-plm-mop-sink", "Floor-Mount Utility Mop Service Basin 24\"", "Plumbing/Bath", 24.0, 34.0, 24.0, "fixtures", Mount::Floor)
            .snap(true)
            .slots(&[("basin", "tile-terrazzo"), ("faucet", "metal-chrome"), ("drain", "metal-stainless")])
            .kw(&["mop sink", "service basin", "utility", "janitor", "mudroom", "dog wash", "plumbing"])
            .price(390.0, 240.0)
            .fixture(FixtureMeta { hot: true, cold: true, drain: true, vented: true, supply_h: 28.0, drain_h: 0.0, drain_back: 12.0, supply_sz: 0.5, drain_sz: 3.0 });
        s.mesh.box_part(-12.0, 12.0, 0.0, 2.5, -12.0, 12.0, "basin");
        s.mesh.box_part(-12.0, -10.2, 2.5, 10.5, -12.0, 12.0, "basin");
        s.mesh.box_part(10.2, 12.0, 2.5, 10.5, -12.0, 12.0, "basin");
        s.mesh.box_part(-10.2, 10.2, 2.5, 10.5, -12.0, -10.2, "basin");
        s.mesh.box_part(-10.2, 10.2, 2.5, 10.5, 10.2, 12.0, "basin");
        s.mesh.frustum(0.0, 0.0, 2.4, 2.7, 2.2, 2.2, 2.2, 2.2, 12, 0.0, true, true, "drain");
        // Wall service faucet above basin
        s.mesh.cyl_seg([-4.0, 28.0, -11.5], [4.0, 28.0, -11.5], 0.65, 0.65, 8, true, true, "faucet");
        s.mesh.cyl_seg([0.0, 28.0, -11.5], [0.0, 26.5, -3.5], 0.55, 0.55, 8, true, true, "faucet");
        s.sym.sym_box_detail(24.0, 24.0, TINT_COOL);
        s.sym.circle(0.0, 0.0, 2.2, Some(WHITE), INK, 0.9);
        b.add(s);
    }
}

fn add_mep_lighting(b: &mut CatalogBuilder<'_>) {
    // 1: Gimbal Adjustable 4" Recessed Downlight
    {
        let mut s = ItemSpec::new("hc-part-lt-gimbal-4", "Gimbal Adjustable 4\" Downlight", "Lighting/Ceiling", 5.2, 1.6, 5.2, "electrical", Mount::Ceiling)
            .slots(&[("trim", "metal-black"), ("lens", "light-diffuser"), ("lensOff", "glass-frosted")])
            .kw(&["gimbal", "recessed", "eyeball", "accent", "downlight", "ceiling", "light"])
            .light("G4", "4-inch adjustable gimbal LED downlight, 700 lm", "none", 38.0, 700.0, 3000.0, vec![
                LightSpec { kind: "spot", lumens: 700.0, kelvin: 3000.0, tilt: -72.0, direction: 0.0, cutoff: 75.0, dropoff: 0.7, from_base: 0.8, x: 0.0, y: 0.0 },
            ]);
        s.mesh.frustum(0.0, 0.0, 1.1, 1.6, 2.6, 2.6, 2.6, 2.6, 16, 0.0, true, true, "trim");
        s.mesh.frustum(0.0, 0.2, 0.2, 1.2, 1.5, 1.4, 1.6, 1.6, 14, 0.0, true, true, "trim");
        s.mesh.frustum(0.0, 0.25, 0.0, 0.25, 1.3, 1.2, 1.3, 1.2, 12, 0.0, true, true, "lens");
        s.sym.circle(0.0, 0.0, 2.6, Some(WHITE), INK, 1.1);
        s.sym.circle(0.0, 0.4, 1.3, None, MID, 0.8);
        b.add(s);
    }

    // 2: Linear Recessed LED Ceiling Slot 48"
    {
        let mut s = ItemSpec::new("hc-part-lt-linear-48", "Linear Recessed LED Ceiling Slot 48\"", "Lighting/Ceiling", 48.0, 1.4, 3.0, "electrical", Mount::Ceiling)
            .slots(&[("channel", "metal-white"), ("lens", "light-diffuser"), ("lensOff", "glass-frosted")])
            .kw(&["linear light", "led slot", "architectural", "modern", "recessed", "ceiling"])
            .light("LIN", "48-inch recessed architectural linear LED slot, 2400 lm", "none", 195.0, 2400.0, 3000.0, vec![
                LightSpec { kind: "spot", lumens: 1200.0, kelvin: 3000.0, tilt: -90.0, direction: 0.0, cutoff: 120.0, dropoff: 0.6, from_base: 0.4, x: -12.0, y: 0.0 },
                LightSpec { kind: "spot", lumens: 1200.0, kelvin: 3000.0, tilt: -90.0, direction: 0.0, cutoff: 120.0, dropoff: 0.6, from_base: 0.4, x: 12.0, y: 0.0 },
            ]);
        s.mesh.box_part(-24.0, 24.0, 0.4, 1.4, -1.5, 1.5, "channel");
        s.mesh.box_part(-23.2, 23.2, 0.0, 0.45, -0.85, 0.85, "lens");
        s.sym.sym_box_detail(48.0, 3.0, TINT_WARM);
        b.add(s);
    }

    // 3: Architectural Track Light Rail (3-Head) 48"
    {
        let mut s = ItemSpec::new("hc-part-lt-track-48", "Architectural Track Light Rail (3-Head) 48\"", "Lighting/Ceiling", 48.0, 7.5, 4.5, "electrical", Mount::Ceiling)
            .slots(&[("track", "metal-black"), ("lens", "light-diffuser"), ("lensOff", "glass-frosted")])
            .kw(&["track light", "spotlight", "rail", "gallery", "ceiling", "lighting"])
            .light("TRK", "48-inch 3-head directional LED track light, 1800 lm", "ceiling", 175.0, 1800.0, 3000.0, vec![
                LightSpec { kind: "spot", lumens: 600.0, kelvin: 3000.0, tilt: -65.0, direction: 0.0, cutoff: 65.0, dropoff: 0.7, from_base: 3.0, x: -15.0, y: 0.0 },
                LightSpec { kind: "spot", lumens: 600.0, kelvin: 3000.0, tilt: -65.0, direction: 0.0, cutoff: 65.0, dropoff: 0.7, from_base: 3.0, x: 0.0, y: 0.0 },
                LightSpec { kind: "spot", lumens: 600.0, kelvin: 3000.0, tilt: -65.0, direction: 0.0, cutoff: 65.0, dropoff: 0.7, from_base: 3.0, x: 15.0, y: 0.0 },
            ]);
        s.mesh.box_part(-24.0, 24.0, 6.4, 7.5, -0.75, 0.75, "track");
        for &hx in &[-15.0, 0.0, 15.0] {
            s.mesh.frustum(hx, 0.0, 4.5, 6.4, 0.35, 0.35, 0.35, 0.35, 8, 0.0, true, true, "track");
            s.mesh.cyl_seg([hx, 4.8, -1.4], [hx, 1.6, 1.8], 1.35, 1.45, 10, true, true, "track");
            s.mesh.cyl_seg([hx, 1.6, 1.8], [hx, 1.3, 2.05], 1.25, 1.25, 10, true, true, "lens");
        }
        s.sym.line(-24.0, 0.0, 24.0, 0.0, INK, 1.3);
        for &hx in &[-15.0, 0.0, 15.0] {
            s.sym.circle(hx, 0.0, 1.6, Some(WHITE), INK, 1.0);
        }
        b.add(s);
    }

    // 4: Garage 4-ft Dual-Tube LED Shop Light
    {
        let mut s = ItemSpec::new("hc-part-lt-shop-48", "Garage 4-ft Dual-Tube LED Shop Light", "Lighting/Ceiling", 48.0, 5.5, 7.5, "electrical", Mount::Ceiling)
            .slots(&[("hood", "metal-white"), ("lens", "light-led-cool"), ("lensOff", "glass-frosted"), ("chain", "metal-galvanized")])
            .kw(&["shop light", "garage light", "led tube", "utility", "ceiling", "workbench"])
            .light("SHP", "4-foot 5000 lm dual-tube LED garage shop light", "ceiling", 65.0, 5000.0, 4000.0, vec![
                LightSpec { kind: "spot", lumens: 2500.0, kelvin: 4000.0, tilt: -90.0, direction: 0.0, cutoff: 130.0, dropoff: 0.55, from_base: 0.6, x: -12.0, y: 0.0 },
                LightSpec { kind: "spot", lumens: 2500.0, kelvin: 4000.0, tilt: -90.0, direction: 0.0, cutoff: 130.0, dropoff: 0.55, from_base: 0.6, x: 12.0, y: 0.0 },
            ]);
        let hood = [(1.2, -3.75), (3.0, -2.5), (3.0, 2.5), (1.2, 3.75), (0.9, 3.75), (2.6, 2.3), (2.6, -2.3), (0.9, -3.75)];
        s.mesh.extrude_yz(&hood, -24.0, 24.0, "hood");
        s.mesh.cyl_seg([-23.2, 1.4, -1.3], [23.2, 1.4, -1.3], 0.55, 0.55, 8, true, true, "lens");
        s.mesh.cyl_seg([-23.2, 1.4, 1.3], [23.2, 1.4, 1.3], 0.55, 0.55, 8, true, true, "lens");
        for &cx in &[-18.0, 18.0] {
            s.mesh.cyl_seg([cx, 3.0, 0.0], [cx, 5.5, 0.0], 0.2, 0.2, 6, true, true, "chain");
        }
        s.sym.sym_labeled_box(48.0, 7.5, TINT_COOL, "SHP");
        b.add(s);
    }

    // 5: Backlit LED Bathroom Vanity Mirror 36"x30"
    {
        let mut s = ItemSpec::new("hc-part-lt-mirror-36", "Backlit LED Vanity Mirror 36\"x30\"", "Lighting/Wall", 36.0, 30.0, 1.8, "electrical", Mount::Wall)
            .elev(42.0)
            .slots(&[("mirror", "mirror"), ("lens", "light-diffuser"), ("lensOff", "glass-frosted"), ("frame", "metal-aluminum")])
            .kw(&["led mirror", "backlit", "vanity mirror", "bath", "illuminated", "light"])
            .light("LMR", "36x30 Backlit LED bathroom vanity mirror, 1600 lm", "wall", 340.0, 1600.0, 3500.0, vec![
                LightSpec { kind: "point", lumens: 1600.0, kelvin: 3500.0, tilt: 0.0, direction: 0.0, cutoff: 140.0, dropoff: 0.65, from_base: 15.0, x: 0.0, y: 1.4 },
            ]);
        s.mesh.box_part(-16.5, 16.5, 1.5, 28.5, -0.9, 0.3, "frame");
        s.mesh.box_part(-18.0, 18.0, 0.0, 30.0, 0.3, 0.8, "mirror");
        // Perimeter glowing frosted halo band
        s.mesh.box_part(-16.8, 16.8, 1.0, 2.2, 0.8, 0.9, "lens");
        s.mesh.box_part(-16.8, 16.8, 27.8, 29.0, 0.8, 0.9, "lens");
        s.mesh.box_part(-16.8, -15.6, 2.2, 27.8, 0.8, 0.9, "lens");
        s.mesh.box_part(15.6, 16.8, 2.2, 27.8, 0.8, 0.9, "lens");
        s.sym.sym_wall_fixture(36.0, 1.8, TINT_COOL);
        b.add(s);
    }

    // 6: Recessed Architectural LED Step Light
    {
        let mut s = ItemSpec::new("hc-part-lt-step-led", "Recessed LED Stair Step Light", "Lighting/Wall", 4.8, 3.0, 0.9, "electrical", Mount::Wall)
            .elev(10.0)
            .slots(&[("trim", "metal-black"), ("lens", "light-amber"), ("lensOff", "glass-frosted")])
            .kw(&["step light", "stair light", "led", "recessed", "night light", "wall"])
            .light("STP", "Recessed louvered LED stair step light, 120 lm", "wall", 45.0, 120.0, 2700.0, vec![
                LightSpec { kind: "spot", lumens: 120.0, kelvin: 2700.0, tilt: -55.0, direction: 0.0, cutoff: 95.0, dropoff: 0.7, from_base: 1.5, x: 0.0, y: 0.6 },
            ]);
        s.mesh.box_part(-2.4, 2.4, 0.0, 3.0, -0.45, 0.25, "trim");
        s.mesh.box_part(-1.8, 1.8, 0.5, 2.4, 0.25, 0.4, "lens");
        s.mesh.louver_slats(-1.8, 1.8, 0.5, 2.5, 0.35, 0.4, 0.14, 3, 35.0, "trim");
        s.sym.sym_wall_fixture(4.8, 0.9, TINT_WARM);
        b.add(s);
    }

    // 7: Exterior Up-Down Cylinder Wall Sconce
    {
        let mut s = ItemSpec::new("hc-part-lt-updown", "Exterior Up-Down Cylinder Sconce", "Lighting/Exterior", 5.0, 14.0, 6.8, "electrical", Mount::Wall)
            .elev(66.0)
            .slots(&[("metal", "metal-black"), ("lens", "light-diffuser"), ("lensOff", "glass-frosted")])
            .kw(&["up down sconce", "cylinder light", "modern", "exterior", "porch light"])
            .light("UDS", "Modern exterior up-down LED cylinder sconce, 1100 lm", "wall", 145.0, 1100.0, 3000.0, vec![
                LightSpec { kind: "spot", lumens: 550.0, kelvin: 3000.0, tilt: -90.0, direction: 0.0, cutoff: 75.0, dropoff: 0.65, from_base: 0.4, x: 0.0, y: 1.0 },
                LightSpec { kind: "spot", lumens: 550.0, kelvin: 3000.0, tilt: 90.0, direction: 0.0, cutoff: 75.0, dropoff: 0.65, from_base: 13.6, x: 0.0, y: 1.0 },
            ]);
        s.mesh.box_part(-1.8, 1.8, 4.5, 9.5, -3.4, -2.8, "metal");
        s.mesh.box_part(-0.8, 0.8, 6.2, 7.8, -2.8, 0.0, "metal");
        s.mesh.frustum(0.0, 0.9, 0.4, 13.6, 2.4, 2.4, 2.4, 2.4, 16, 0.0, true, true, "metal");
        s.mesh.frustum(0.0, 0.9, 0.0, 0.4, 2.1, 2.1, 2.1, 2.1, 14, 0.0, true, true, "lens");
        s.mesh.frustum(0.0, 0.9, 13.6, 14.0, 2.1, 2.1, 2.1, 2.1, 14, 0.0, true, true, "lens");
        s.sym.circle(0.0, 0.9, 2.5, Some(TINT_WARM), INK, 1.1);
        b.add(s);
    }

    // 8: Exterior Wet-Rated Soffit Downlight 4"
    {
        let mut s = ItemSpec::new("hc-part-lt-soffit-4", "Exterior Wet-Rated Soffit Downlight 4\"", "Lighting/Exterior", 5.2, 1.2, 5.2, "electrical", Mount::Ceiling)
            .slots(&[("trim", "metal-bronze"), ("lens", "light-diffuser"), ("lensOff", "glass-frosted")])
            .kw(&["soffit light", "exterior downlight", "eave", "porch", "wet rated", "led"])
            .light("SOF", "4-inch wet-rated bronze exterior soffit downlight, 650 lm", "none", 32.0, 650.0, 3000.0, vec![
                LightSpec { kind: "spot", lumens: 650.0, kelvin: 3000.0, tilt: -90.0, direction: 0.0, cutoff: 110.0, dropoff: 0.65, from_base: 0.4, x: 0.0, y: 0.0 },
            ]);
        s.mesh.frustum(0.0, 0.0, 0.35, 1.2, 2.6, 2.6, 2.6, 2.6, 14, 0.0, true, true, "trim");
        s.mesh.frustum(0.0, 0.0, 0.0, 0.4, 1.75, 1.75, 1.75, 1.75, 14, 0.0, true, true, "lens");
        s.sym.circle(0.0, 0.0, 2.6, Some(TINT_WARM), INK, 1.1);
        b.add(s);
    }
}
