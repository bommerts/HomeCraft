//! Original HomeCraft electrical, lighting, and MEP electrical-category models
//! corresponding to the 234 public Electrical entries in `native/x18.tsv`.
//!
//! Coordinate convention inherited from `tools/assemblies.rs`:
//! inches, with `x` along the wall, `y` into the room (`y = 0` at the wall),
//! and `z` upward (`z = 0` at the bottom of the fixture).
//!
//! Approximation limits:
//! - Decorative chandeliers, sculptural pendants, and branded sconces are
//!   modeled as lightweight, watertight geometric interpretations (< 400 faces
//!   typically) differentiated by fixture silhouette, numeric dimensions,
//!   lamp count, angle, finish, and folder context rather than proprietary CAD.
//! - Multi-bulb fixtures emit illumination through a single primary HomeCraft
//!   light source positioned at the fixture's optical center (matching the
//!   `Catalog::add` `Item::lamp` contract) with total combined lumens and
//!   active `light` slot materials that automatically dim when switched off.
//! - Non-lighting MEP and HVAC items categorized under Electrical in the public
//!   inventory (such as mini-splits, furnace, meters, water heater, and ducts)
//!   are modeled as simplified enclosures on their appropriate CAD layers
//!   without active light sources.

use super::*;

pub(super) fn add(c: &mut Catalog<'_>, row: Row) {
    let name = row.name;
    let folder = row.folder;

    if add_outlet(c, row, name) {
        return;
    }
    if add_switch(c, row, name, folder) {
        return;
    }
    if add_device(c, row, name) {
        return;
    }
    if add_mep(c, row, name) {
        return;
    }
    if add_recessed(c, row, name) {
        return;
    }
    if add_strip(c, row, name) {
        return;
    }
    if add_track(c, row, name) {
        return;
    }
    if add_commercial(c, row, name) {
        return;
    }
    if add_art_light(c, row, name) {
        return;
    }
    if add_exterior(c, row, name) {
        return;
    }
    if add_lamp(c, row, name) {
        return;
    }
    if add_chandelier(c, row, name) {
        return;
    }
    if add_pendant(c, row, name) {
        return;
    }
    if add_sconce(c, row, name, folder) {
        return;
    }

    // Fallback for any unexpected Electrical row: transitional wall sconce.
    let it = wall_lamp(
        elec(
            row,
            "Lighting/Wall",
            "electrical",
            "Lighting",
            "wall-sconce",
            "Transitional wall light fixture",
            "light,lighting,sconce,wall,electrical",
            120.,
        )
        .wall(66.)
        .paint(&[("metal", "metal-brushed")]),
        600.,
        0.,
        4.2,
        6.0,
        5.6,
        12.0,
    );
    c.add(it, |m| {
        wall_plate(m, "metal", 5.0, 5.0, 0.5, 3.5, true);
        m.rod("metal", at(0., 0.4, 6.0), at(0., 3.8, 6.0), 0.3);
        m.lathe("light", [0., 3.8], &[[1.6, 2.0], [1.6, 10.0]], 14);
        m.lathe("metal", [0., 3.8], &[[1.75, 1.6], [1.75, 2.1]], 14);
    });
}

// Item construction and light-position helpers

#[allow(clippy::too_many_arguments)]
fn elec(
    row: Row,
    category: &'static str,
    layer: &'static str,
    kind: &'static str,
    family: &'static str,
    note: &str,
    words: &'static str,
    cost: f64,
) -> Item {
    let mut it = x_item(row, category);
    it.layer = layer;
    it.kind = kind;
    it.family(family).note(note).words(words).cost(cost)
}

/// Ceiling-mounted light: `lighting.rs` computes `up = h - fromBase`, so
/// `fromBase` is distance downward from the ceiling (`z = h`).
fn ceiling_lamp(it: Item, lumens: f64, x: f64, y: f64, drop_from_ceiling: f64) -> Item {
    it.ceiling()
        .lamp(lumens, at(x, y, drop_from_ceiling.max(0.2)))
        .prop(r#""on":true"#)
}

/// Wall-mounted light spanning `y = 0..total_d` and `z = 0..total_h`:
/// `lighting.rs` computes `local.y = fromBase - depth*0.5` and `up = h*0.5 + y`.
fn wall_lamp(
    it: Item,
    lumens: f64,
    x: f64,
    out_from_wall: f64,
    bulb_z: f64,
    total_d: f64,
    total_h: f64,
) -> Item {
    let py = total_d * 0.5 + (bulb_z - total_h * 0.5);
    it.lamp(lumens, at(x, py, out_from_wall.max(0.2)))
        .prop(r#""on":true"#)
}

/// Floor- or countertop-mounted light spanning `z = 0..h`:
/// `lighting.rs` uses `(x, y, fromBase)` directly above base `z = 0`.
fn floor_lamp(it: Item, lumens: f64, x: f64, y: f64, bulb_z: f64) -> Item {
    it.lamp(lumens, at(x, y, bulb_z.max(0.2)))
        .prop(r#""on":true"#)
}

// Reusable watertight geometry primitives

fn wall_plate(m: &mut Mesh, slot: &'static str, w: f64, h: f64, d: f64, z0: f64, round: bool) {
    if round {
        let r = w.min(h) * 0.5;
        let zc = z0 + h * 0.5;
        m.disc(slot, at(0., 0., zc), at(0., d, zc), r);
    } else {
        m.block(slot, [-w * 0.5, w * 0.5], [0., d], [z0, z0 + h]);
    }
}

fn decora_plate(m: &mut Mesh, plate_slot: &'static str, w: f64, h: f64) {
    m.block(plate_slot, [-w * 0.5, w * 0.5], [0., 0.28], [0., h]);
    m.block(
        plate_slot,
        [-w * 0.44, w * 0.44],
        [0.24, 0.38],
        [0.22, h - 0.22],
    );
}

fn canopy_stem(
    m: &mut Mesh,
    slot: &'static str,
    total_h: f64,
    shade_top: f64,
    canopy_r: f64,
    r: f64,
) {
    let c_bot = (total_h - 0.9).max(shade_top + 0.5);
    m.lathe(
        slot,
        [0., 0.],
        &[
            [canopy_r, total_h],
            [canopy_r, total_h - 0.45],
            [(canopy_r * 0.65).max(r * 1.4), c_bot],
        ],
        16,
    );
    if c_bot > shade_top + 0.15 {
        m.rod(
            slot,
            at(0., 0., shade_top - 0.1),
            at(0., 0., c_bot + 0.1),
            r,
        );
    }
}

/// Open-bottom hollow conical shade (closed at top, open below) with inner lamp diffuser.
fn cone_shade(
    m: &mut Mesh,
    shade_slot: &'static str,
    light_slot: &'static str,
    r_bot: f64,
    r_top: f64,
    z0: f64,
    z1: f64,
    n: usize,
) {
    let mid_r = lerp(r_bot, r_top, 0.45);
    let mid_z = lerp(z0, z1, 0.45);
    let t = (r_bot * 0.07).clamp(0.18, 0.4);
    let r_top_in = (r_top - t).max(0.22);
    let r_bot_in = (r_bot - t).max(0.32);
    m.lathe(
        shade_slot,
        [0., 0.],
        &[
            [r_top_in, z1 - t.min((z1 - z0) * 0.25)],
            [(mid_r - t).max(0.28), mid_z],
            [r_bot_in, z0],
            [r_bot, z0],
            [mid_r, mid_z],
            [r_top, z1],
        ],
        n,
    );
    let lr = (r_bot * 0.42).clamp(0.55, 2.8);
    let lz0 = z0 + 0.45;
    let lz1 = (z0 + (z1 - z0) * 0.42).max(lz0 + 0.65);
    m.lathe(
        light_slot,
        [0., 0.],
        &[[lr * 0.7, lz0], [lr, (lz0 + lz1) * 0.5], [lr * 0.5, lz1]],
        12,
    );
}

/// Open-bottom hollow hemispherical dome shade with inner glowing diffuser.
fn dome_shade(
    m: &mut Mesh,
    shade_slot: &'static str,
    light_slot: &'static str,
    r: f64,
    z0: f64,
    h: f64,
    n: usize,
) {
    let t = (r * 0.06).clamp(0.22, 0.42);
    let mut q: Vec<P2> = (0..=5)
        .rev()
        .map(|i| {
            let a = FRAC_PI_2 * i as f64 / 5.0;
            [((r - t) * a.cos()).max(0.28), z0 + (h - t) * a.sin()]
        })
        .collect();
    q.extend((0..=5).map(|i| {
        let a = FRAC_PI_2 * i as f64 / 5.0;
        [(r * a.cos()).max(0.35), z0 + h * a.sin()]
    }));
    m.lathe(shade_slot, [0., 0.], &q, n);
    let lr = (r * 0.5).clamp(0.8, 4.0);
    m.lathe(
        light_slot,
        [0., 0.],
        &[
            [lr * 0.78, z0 + 0.4],
            [lr, z0 + h * 0.3],
            [lr * 0.48, z0 + h * 0.5],
        ],
        12,
    );
}

/// Hollow open-ended drum shade with recessed frosted bottom diffuser.
fn drum_shade(
    m: &mut Mesh,
    shade_slot: &'static str,
    light_slot: &'static str,
    r_bot: f64,
    r_top: f64,
    z0: f64,
    z1: f64,
    n: usize,
) {
    let t = (r_bot * 0.07).clamp(0.2, 0.42);
    let ring = |r: f64, z: f64| lift(&circle(0., 0., r, n), z);
    m.loft(
        shade_slot,
        &[
            ring(r_bot, z0),
            ring(r_top, z1),
            ring((r_top - t).max(0.25), z1),
            ring((r_bot - t).max(0.25), z0),
        ],
        true,
    );
    let lr = (r_bot - t - 0.1).max(0.4);
    m.lathe(light_slot, [0., 0.], &[[lr, z0 + 0.25], [lr, z0 + 0.7]], n);
}

fn globe_light(m: &mut Mesh, slot: &'static str, c: P3, r: f64) {
    let q: Vec<P2> = (0..=6)
        .map(|i| {
            let a = PI * i as f64 / 6.0;
            [(r * a.sin()).max(0.08), c[2] - r * a.cos()]
        })
        .collect();
    m.lathe(slot, [c[0], c[1]], &q, 12);
}

fn candle_bulb(m: &mut Mesh, metal_slot: &'static str, x: f64, y: f64, z0: f64, h: f64) {
    m.lathe(
        metal_slot,
        [x, y],
        &[[0.55, z0], [0.8, z0 + 0.45], [0.42, z0 + 0.6]],
        10,
    );
    let sleeve_h = (h * 0.62).max(1.2);
    m.lathe(
        "body",
        [x, y],
        &[[0.36, z0 + 0.55], [0.36, z0 + 0.55 + sleeve_h]],
        10,
    );
    let bz = z0 + 0.55 + sleeve_h;
    m.lathe(
        "light",
        [x, y],
        &[
            [0.24, bz],
            [0.44, bz + h * 0.14],
            [0.34, bz + h * 0.28],
            [0.09, bz + h * 0.38],
        ],
        10,
    );
}

fn crystal_drop(m: &mut Mesh, x: f64, y: f64, z_top: f64, len: f64, r: f64) {
    m.lathe(
        "glass",
        [x, y],
        &[
            [0.09, z_top - len],
            [r, z_top - len * 0.45],
            [r * 0.65, z_top - len * 0.15],
            [0.12, z_top],
        ],
        6,
    );
}

// 1. Outlets & Receptacles

fn add_outlet(c: &mut Catalog<'_>, row: Row, name: &str) -> bool {
    match name {
        "220V (W/H)" | "30 amp 220V Store SKU # 918137 Outlet" => {
            let wh = name.starts_with("220V");
            let it = elec(
                row,
                "Electrical/Outlets",
                "electrical",
                "Electrical",
                "outlet-240v",
                if wh {
                    "220V water heater power outlet"
                } else {
                    "30A 220V heavy-duty dryer or appliance receptacle"
                },
                "outlet,220v,240v,30 amp,receptacle,electrical,appliance",
                25.,
            )
            .wall(if wh { 18. } else { 24. })
            .paint(&[("body", "plastic-white"), ("trim", "plastic-black")]);
            c.add(it, |m| {
                decora_plate(m, "body", 4.5, 4.5);
                m.disc("trim", at(0., 0.34, 2.25), at(0., 0.72, 2.25), 1.12);
                for x in [-0.45, 0.45] {
                    m.block("body", [x - 0.1, x + 0.1], [0.68, 0.78], [2.4, 2.85]);
                }
                m.block("body", [-0.24, 0.24], [0.68, 0.78], [1.65, 1.9]);
            });
        }
        "Undermount Power Strip" => {
            let it = elec(
                row,
                "Electrical/Outlets",
                "electrical",
                "Electrical",
                "power-strip",
                "Under-cabinet linear multi-outlet power strip",
                "outlet,power strip,undermount,under cabinet,kitchen,electrical",
                85.,
            )
            .wall(52.)
            .paint(&[("metal", "metal-aluminum"), ("trim", "plastic-white")]);
            c.add(it, |m| {
                m.block("metal", [-9.0, 9.0], [0., 1.6], [0., 1.8]);
                for x in [-6.5, -2.2, 2.2, 6.5] {
                    m.block("trim", [x - 1.1, x + 1.1], [1.52, 1.72], [0.28, 1.52]);
                }
            });
        }
        "114-Hood Vent Outlet" => {
            let it = elec(
                row,
                "Electrical/Outlets",
                "electrical",
                "Electrical",
                "outlet-single",
                "Dedicated 110V range hood receptacle",
                "outlet,hood,vent,110v,kitchen,electrical,receptacle",
                15.,
            )
            .wall(72.)
            .paint(&[("body", "plastic-white"), ("trim", "plastic-black")]);
            c.add(it, |m| {
                decora_plate(m, "body", 2.75, 4.5);
                m.disc("body", at(0., 0.35, 2.25), at(0., 0.56, 2.25), 0.72);
                m.block("trim", [-0.3, -0.14], [0.52, 0.62], [2.15, 2.55]);
                m.block("trim", [0.14, 0.3], [0.52, 0.62], [2.15, 2.55]);
                m.disc("trim", at(0., 0.52, 1.9), at(0., 0.62, 1.9), 0.14);
            });
        }
        "Clothes Washer supply box Store SKU # 1000044827" => {
            let it = elec(
                row,
                "Electrical/Outlets",
                "fixtures",
                "Plumbing",
                "washer-box",
                "Recessed laundry washer outlet box with hot/cold valves and drain",
                "washer,laundry,outlet box,supply valves,drain,plumbing,electrical",
                65.,
            )
            .wall(42.)
            .water(42., 1.5, 2.0)
            .paint(&[
                ("body", "plastic-white"),
                ("trim", "paint-red"),
                ("accent", "paint-blue"),
                ("metal", "metal-brass"),
            ]);
            c.add(it, |m| {
                m.block("body", [-4.6, 4.6], [0., 0.45], [0., 6.6]);
                m.block("body", [-3.8, 3.8], [0.35, 2.2], [0.6, 6.0]);
                m.rod("metal", at(-2.0, 1.2, 0.8), at(-2.0, 1.2, 3.2), 0.36);
                m.rod("metal", at(0.2, 1.2, 0.8), at(0.2, 1.2, 3.2), 0.36);
                m.block("trim", [-2.6, -1.4], [1.4, 2.4], [3.0, 3.6]);
                m.block("accent", [-0.4, 0.8], [1.4, 2.4], [3.0, 3.6]);
                m.disc("metal", at(2.3, 0.8, 1.4), at(2.3, 2.3, 1.4), 0.9);
            });
        }
        "Decora AFCI Outlet" | "Decora GFCI Outlet" => {
            let gfci = name.contains("GFCI");
            let it = elec(
                row,
                "Electrical/Outlets",
                "electrical",
                "Electrical",
                if gfci { "outlet-gfci" } else { "outlet-afci" },
                if gfci {
                    "Decora GFCI ground-fault duplex receptacle"
                } else {
                    "Decora AFCI arc-fault duplex receptacle"
                },
                "outlet,decora,gfci,afci,receptacle,safety,electrical",
                25.,
            )
            .wall(if gfci { 42. } else { 12. })
            .paint(&[
                ("body", "plastic-white"),
                ("trim", "plastic-black"),
                (
                    "accent",
                    if gfci {
                        "paint-green"
                    } else {
                        "paint-light-gray"
                    },
                ),
            ]);
            c.add(it, |m| {
                decora_plate(m, "body", 2.75, 4.5);
                m.block("body", [-0.66, 0.66], [0.35, 0.52], [0.9, 3.6]);
                for z in [1.35, 3.15] {
                    m.block("trim", [-0.36, -0.22], [0.48, 0.58], [z - 0.14, z + 0.18]);
                    m.block("trim", [0.22, 0.36], [0.48, 0.58], [z - 0.14, z + 0.18]);
                }
                // TEST and RESET buttons between sockets
                m.block("accent", [-0.42, 0.42], [0.48, 0.6], [2.32, 2.58]);
                m.block("trim", [-0.42, 0.42], [0.48, 0.6], [1.94, 2.2]);
            });
        }
        "Decora D/W Outlet" | "Decora Disposal Outlet" | "Duplex Decorator Outlet" => {
            let elev = if name.contains("Duplex") { 12. } else { 16. };
            let it = elec(
                row,
                "Electrical/Outlets",
                "electrical",
                "Electrical",
                "outlet-decora",
                "Decorator rectangular duplex 120V receptacle",
                "outlet,decora,duplex,receptacle,120v,electrical",
                10.,
            )
            .wall(elev)
            .paint(&[("body", "plastic-white"), ("trim", "plastic-black")]);
            c.add(it, |m| {
                decora_plate(m, "body", 2.75, 4.5);
                m.block("body", [-0.66, 0.66], [0.35, 0.52], [0.92, 3.58]);
                for z in [1.55, 2.95] {
                    m.block("trim", [-0.36, -0.22], [0.48, 0.58], [z - 0.16, z + 0.18]);
                    m.block("trim", [0.22, 0.36], [0.48, 0.58], [z - 0.16, z + 0.18]);
                    m.disc("trim", at(0., 0.48, z - 0.34), at(0., 0.58, z - 0.34), 0.1);
                }
            });
        }
        "Dishwasher Outlet" | "Garbage Disposal Outlet" => {
            let it = elec(
                row,
                "Electrical/Outlets",
                "electrical",
                "Electrical",
                "outlet-duplex",
                "Standard duplex 120V appliance receptacle",
                "outlet,duplex,dishwasher,disposal,kitchen,120v,electrical",
                10.,
            )
            .wall(16.)
            .paint(&[("body", "plastic-white"), ("trim", "plastic-black")]);
            c.add(it, |m| {
                decora_plate(m, "body", 2.75, 4.5);
                for z in [1.52, 2.98] {
                    m.disc("body", at(0., 0.34, z), at(0., 0.52, z), 0.62);
                    m.block("trim", [-0.3, -0.18], [0.48, 0.58], [z - 0.12, z + 0.18]);
                    m.block("trim", [0.18, 0.3], [0.48, 0.58], [z - 0.12, z + 0.18]);
                }
            });
        }
        "Island Peninsula Pop-Up Outlet" => {
            let it = elec(
                row,
                "Electrical/Outlets",
                "electrical",
                "Electrical",
                "outlet-popup",
                "Countertop pop-up power grommet tower with duplex outlets and USB",
                "outlet,pop up,island,peninsula,countertop,kitchen,usb,electrical",
                135.,
            )
            .raised(36.)
            .island()
            .paint(&[("metal", "metal-brushed"), ("trim", "plastic-black")]);
            c.add(it, |m| {
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[2.1, 0.], [2.1, 0.3], [1.75, 0.45]],
                    18,
                );
                m.lathe("trim", [0., 0.], &[[1.65, 0.35], [1.65, 6.2]], 18);
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[1.95, 6.15], [1.95, 6.6], [1.75, 6.75]],
                    18,
                );
                for z in [1.8, 3.7, 5.1] {
                    m.block("metal", [-0.65, 0.65], [1.52, 1.74], [z - 0.5, z + 0.5]);
                }
            });
        }
        "Junction Box" => {
            let it = elec(
                row,
                "Electrical/Outlets",
                "electrical",
                "Electrical",
                "junction-box",
                "4-inch galvanized steel electrical junction box with cover plate",
                "junction box,j-box,electrical,wiring,rough in",
                15.,
            )
            .wall(48.)
            .paint(&[("metal", "metal-galvanized"), ("trim", "metal-gunmetal")]);
            c.add(it, |m| {
                m.block("metal", [-2.1, 2.1], [0., 1.8], [0.15, 4.35]);
                m.block("metal", [-2.35, 2.35], [1.75, 2.05], [0.0, 4.5]);
                for z in [1.35, 3.15] {
                    m.disc("trim", at(-2.15, 0.9, z), at(-2.0, 0.9, z), 0.38);
                    m.disc("trim", at(2.0, 0.9, z), at(2.15, 0.9, z), 0.38);
                }
            });
        }
        "Decorator 4 USB Charger" => {
            let it = elec(
                row,
                "Electrical/Outlets",
                "electrical",
                "Electrical",
                "outlet-usb",
                "Quad-port Decora wall USB charging receptacle",
                "outlet,usb,charger,decorator,wall,electrical",
                35.,
            )
            .wall(42.)
            .paint(&[("body", "plastic-white"), ("trim", "plastic-black")]);
            c.add(it, |m| {
                decora_plate(m, "body", 2.75, 4.5);
                m.block("body", [-0.66, 0.66], [0.35, 0.54], [0.92, 3.58]);
                for z in [1.4, 2.0, 2.6, 3.2] {
                    m.block("trim", [-0.4, 0.4], [0.5, 0.6], [z - 0.1, z + 0.1]);
                }
            });
        }
        _ => return false,
    }
    true
}

// 2. Switches, Dimmers & Sensors

fn add_switch(c: &mut Catalog<'_>, row: Row, name: &str, folder: &str) -> bool {
    match name {
        "Air Switch - Countertop" => {
            let it = elec(
                row,
                "Electrical/Switches",
                "electrical",
                "Electrical",
                "air-switch",
                "Countertop sink-deck garbage disposal pneumatic air switch button",
                "air switch,disposal,countertop,kitchen,sink,switch",
                45.,
            )
            .raised(36.)
            .island()
            .paint(&[("metal", "metal-brushed")]);
            c.add(it, |m| {
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[0.92, 0.], [0.92, 0.25], [0.76, 0.42]],
                    16,
                );
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[0.58, 0.38], [0.58, 0.85], [0.5, 0.95]],
                    16,
                );
            });
        }
        "Toggle Switch" => {
            let it = elec(
                row,
                "Electrical/Switches",
                "electrical",
                "Electrical",
                "switch-toggle",
                "Classic single-pole wall toggle switch",
                "switch,toggle,light switch,wall,electrical",
                10.,
            )
            .wall(46.)
            .paint(&[("body", "plastic-white")]);
            c.add(it, |m| {
                decora_plate(m, "body", 2.75, 4.5);
                m.block("body", [-0.22, 0.22], [0.34, 0.56], [1.82, 2.68]);
                m.tilt(at(0., 0.5, 2.25), -0.35, |m| {
                    m.block("body", [-0.16, 0.16], [0., 0.72], [-0.16, 0.22]);
                });
            });
        }
        "Z-Wave Dimmer Switch" | "Z-Wave Dimmer-3 Way Switch" => {
            let three_way = name.contains("3 Way");
            let it = elec(
                row,
                "Electrical/Switches",
                "electrical",
                "Electrical",
                "switch-zwave-dimmer",
                if three_way {
                    "Smart Z-Wave 3-way Decora paddle dimmer with LED level indicator"
                } else {
                    "Smart Z-Wave Decora paddle dimmer with LED level indicator"
                },
                "switch,dimmer,z-wave,smart,3-way,decora,electrical",
                55.,
            )
            .wall(46.)
            .paint(&[
                ("body", "plastic-white"),
                (
                    "accent",
                    if three_way {
                        "paint-blue"
                    } else {
                        "paint-green"
                    },
                ),
            ]);
            c.add(it, |m| {
                decora_plate(m, "body", 2.75, 4.5);
                m.block("body", [-0.62, 0.62], [0.36, 0.62], [0.95, 3.55]);
                m.block("accent", [0.46, 0.58], [0.58, 0.68], [1.3, 3.2]);
                if three_way {
                    m.block("accent", [-0.45, 0.25], [0.58, 0.68], [1.08, 1.2]);
                }
            });
        }
        "Z-Wave Double Switch" => {
            let it = elec(
                row,
                "Electrical/Switches",
                "electrical",
                "Electrical",
                "switch-zwave-double",
                "Smart Z-Wave dual stacked rocker wall switch",
                "switch,double switch,z-wave,smart,dual,electrical",
                65.,
            )
            .wall(46.)
            .paint(&[("body", "plastic-white"), ("trim", "plastic-gray")]);
            c.add(it, |m| {
                decora_plate(m, "body", 2.75, 4.5);
                m.block("body", [-0.64, 0.64], [0.36, 0.64], [2.36, 3.56]);
                m.block("body", [-0.64, 0.64], [0.36, 0.64], [0.94, 2.14]);
                m.block("trim", [-0.64, 0.64], [0.35, 0.54], [2.14, 2.36]);
            });
        }
        "Z-Wave Scene Controller" => {
            let it = elec(
                row,
                "Electrical/Switches",
                "electrical",
                "Electrical",
                "switch-scene",
                "Multi-button Z-Wave wall scene controller keypad",
                "scene controller,keypad,z-wave,smart,switch,automation,electrical",
                85.,
            )
            .wall(46.)
            .paint(&[("body", "plastic-white"), ("accent", "paint-blue")]);
            c.add(it, |m| {
                decora_plate(m, "body", 2.75, 4.5);
                for i in 0..5 {
                    let z = 0.92 + i as f64 * 0.54;
                    m.block("body", [-0.62, 0.62], [0.36, 0.62], [z, z + 0.44]);
                    m.block("accent", [0.42, 0.54], [0.58, 0.66], [z + 0.14, z + 0.3]);
                }
            });
        }
        "3-Way Sliding Dimmer" | "4-Way Sliding Dimmer" => {
            let four_way = name.starts_with('4');
            let it = elec(
                row,
                "Electrical/Switches",
                "electrical",
                "Electrical",
                "switch-dimmer",
                if four_way {
                    "4-way Decora wall dimmer with linear slide control"
                } else {
                    "3-way Decora wall dimmer with linear slide control"
                },
                "dimmer,switch,3-way,4-way,slider,wall,electrical",
                35.,
            )
            .wall(46.)
            .paint(&[("body", "plastic-white"), ("trim", "plastic-gray")]);
            c.add(it, |m| {
                decora_plate(m, "body", 2.75, 4.5);
                m.block("body", [-0.62, 0.25], [0.36, 0.6], [0.95, 3.55]);
                m.block("trim", [0.34, 0.56], [0.36, 0.54], [1.1, 3.4]);
                let kz = if four_way { 2.7 } else { 2.1 };
                m.block("body", [0.28, 0.64], [0.5, 0.82], [kz - 0.22, kz + 0.22]);
            });
        }
        "Humidistat" => {
            let it = elec(
                row,
                "Electrical/Switches",
                "electrical",
                "Electrical",
                "humidistat",
                "Wall-mounted humidity sensing fan controller",
                "humidistat,humidity,bath fan,sensor,switch,electrical",
                45.,
            )
            .wall(48.)
            .paint(&[("body", "plastic-white"), ("trim", "plastic-gray")]);
            c.add(it, |m| {
                decora_plate(m, "body", 2.9, 4.7);
                m.block("body", [-0.75, 0.75], [0.36, 0.72], [0.85, 3.85]);
                m.disc("trim", at(0., 0.68, 2.75), at(0., 0.94, 2.75), 0.52);
                for z in [1.1, 1.38, 1.66] {
                    m.block("trim", [-0.55, 0.55], [0.68, 0.78], [z, z + 0.12]);
                }
            });
        }
        "Leviton White Occupancy Sensor SKU # 691182" | "Vacancy Sensor" | "VACANCY SENSOR" => {
            if folder.contains("Commercial") {
                let it = elec(
                    row,
                    "Electrical/Devices",
                    "electrical",
                    "Electrical",
                    "ceiling-sensor",
                    "Commercial 360-degree ceiling-mounted vacancy and occupancy sensor",
                    "vacancy sensor,occupancy,motion,ceiling,commercial,electrical",
                    65.,
                )
                .ceiling()
                .paint(&[("body", "plastic-white"), ("soap", "glass-frosted")]);
                c.add(it, |m| {
                    m.lathe("body", [0., 0.], &[[2.3, 1.4], [2.3, 0.7], [1.8, 0.5]], 18);
                    m.lathe(
                        "soap",
                        [0., 0.],
                        &[[1.55, 0.55], [1.35, 0.2], [0.6, 0.0]],
                        16,
                    );
                });
            } else {
                let occ = name.contains("Occupancy");
                let it = elec(
                    row,
                    "Electrical/Switches",
                    "electrical",
                    "Electrical",
                    "wall-sensor",
                    if occ {
                        "Wall-mounted PIR occupancy motion sensor switch"
                    } else {
                        "Wall-mounted manual-on PIR vacancy sensor switch"
                    },
                    "occupancy,vacancy,sensor,motion,switch,decora,electrical",
                    35.,
                )
                .wall(46.)
                .paint(&[("body", "plastic-white"), ("soap", "glass-frosted")]);
                c.add(it, |m| {
                    decora_plate(m, "body", 2.75, 4.5);
                    m.block("body", [-0.66, 0.66], [0.36, 0.64], [0.95, 2.35]);
                    m.soft("soap", [-0.62, 0.62], [0.36, 0.92], [2.35, 3.55], 0.22);
                });
            }
        }
        _ => return false,
    }
    true
}

// 3. Safety Detectors, Panels, Meters, Transformers, EV, Generators & Speakers

fn add_device(c: &mut Catalog<'_>, row: Row, name: &str) -> bool {
    match name {
        "Z-Wave Compatable Smoke/CO detector" | "MM 01 SMOKE DETECTOR" | "MM 02 CO Detector" => {
            let co_only = name.contains("02 CO");
            let zwave = name.contains("Z-Wave");
            let it = elec(
                row,
                "Electrical/Devices",
                "electrical",
                "Electrical",
                "safety-detector",
                if zwave {
                    "Smart Z-Wave combination smoke and carbon monoxide detector"
                } else if co_only {
                    "Ceiling-mounted carbon monoxide alarm detector"
                } else {
                    "Ceiling-mounted photoelectric smoke detector alarm"
                },
                "smoke detector,co detector,alarm,fire,safety,z-wave,electrical",
                if zwave { 65. } else { 35. },
            )
            .ceiling()
            .paint(&[
                ("body", "plastic-white"),
                ("trim", "plastic-gray"),
                ("accent", if co_only { "paint-blue" } else { "paint-red" }),
            ]);
            c.add(it, |m| {
                if co_only {
                    m.soft("body", [-2.6, 2.6], [-2.6, 2.6], [0.3, 1.7], 0.55);
                    m.block("trim", [-1.5, 1.5], [-0.8, 0.8], [0.18, 0.34]);
                    m.disc("accent", at(1.6, 0., 0.16), at(1.6, 0., 0.34), 0.24);
                } else {
                    let r = if zwave { 2.85 } else { 2.65 };
                    m.lathe(
                        "body",
                        [0., 0.],
                        &[[r, 1.6], [r, 0.75], [r - 0.55, 0.25], [r - 0.9, 0.18]],
                        20,
                    );
                    m.lathe("trim", [0., 0.], &[[r - 0.22, 0.72], [r - 0.22, 1.15]], 18);
                    m.disc(
                        "accent",
                        at(0., 0., 0.0),
                        at(0., 0., 0.24),
                        if zwave { 0.85 } else { 0.42 },
                    );
                }
            });
        }
        "Rabs-Transformer-Dimmable LED" | "Transformer-Dimmable LED" => {
            let it = elec(
                row,
                "Electrical/Devices",
                "electrical",
                "Electrical",
                "led-transformer",
                "Low-voltage dimmable LED driver and transformer NEMA enclosure",
                "transformer,led driver,dimmable,low voltage,power supply,electrical",
                125.,
            )
            .wall(48.)
            .paint(&[("metal", "metal-black"), ("trim", "metal-gunmetal")]);
            c.add(it, |m| {
                m.block("metal", [-3.2, 3.2], [0., 3.2], [0.35, 8.95]);
                m.block("trim", [-3.35, 3.35], [0.1, 3.35], [8.15, 9.05]);
                m.block("trim", [-2.6, 2.6], [3.12, 3.38], [1.15, 7.55]);
                for x in [-1.8, 0., 1.8] {
                    m.disc("metal", at(x, 1.6, 0.0), at(x, 1.6, 0.4), 0.35);
                }
            });
        }
        "Generac 22 Kwh" => {
            let it = elec(
                row,
                "Electrical/Devices",
                "electrical",
                "Electrical",
                "generator",
                "22kW whole-home standby backup generator on composite pad",
                "generator,generac,22kw,standby,backup power,outdoor,electrical",
                5600.,
            )
            .island()
            .paint(&[
                ("concrete", "concrete"),
                ("body", "paint-taupe"),
                ("trim", "metal-black"),
            ]);
            c.add(it, |m| {
                m.block("concrete", [-25.5, 25.5], [-14.0, 14.0], [0., 3.0]);
                m.block("body", [-24.0, 24.0], [-12.5, 12.5], [3.0, 26.0]);
                // Slightly pitched weather lid
                let bot = lift(&rect(-24.4, 24.4, -12.8, 12.8), 26.0);
                let top = vec![
                    at(-24.0, -12.4, 29.0),
                    at(24.0, -12.4, 29.0),
                    at(24.0, 12.4, 27.6),
                    at(-24.0, 12.4, 27.6),
                ];
                m.loft("body", &[bot, top], false);
                for i in 0..5 {
                    let z = 9.0 + i as f64 * 2.8;
                    m.block("trim", [-24.2, -23.8], [-8.5, 8.5], [z, z + 1.2]);
                    m.block("trim", [23.8, 24.2], [-8.5, 8.5], [z, z + 1.2]);
                }
                m.block("trim", [13.0, 21.0], [12.3, 12.8], [16.0, 23.0]);
            });
        }
        "EV Charger" => {
            let it = elec(
                row,
                "Electrical/Devices",
                "electrical",
                "Electrical",
                "ev-charger",
                "Wall-mounted Level 2 electric vehicle charging station with holster",
                "ev charger,electric vehicle,wallbox,garage,240v,level 2,electrical",
                650.,
            )
            .wall(42.)
            .paint(&[
                ("body", "plastic-white"),
                ("trim", "plastic-black"),
                ("accent", "light-led-cool"),
            ]);
            c.add(it, |m| {
                m.soft("body", [-4.8, 4.8], [0., 4.2], [0., 14.5], 0.85);
                m.block("trim", [-3.6, 3.6], [3.9, 4.4], [1.4, 13.0]);
                m.block("accent", [-0.35, 0.35], [4.32, 4.52], [3.0, 11.2]);
                // Side charging plug holster
                m.block("trim", [4.6, 6.2], [0.8, 3.8], [5.2, 10.6]);
                m.rod("trim", at(5.4, 2.3, 0.5), at(5.4, 2.3, 5.4), 0.42);
            });
        }
        "101-Main Panel and Meter" => {
            let it = elec(
                row,
                "Electrical/Devices",
                "electrical",
                "Electrical",
                "main-panel",
                "Combination 200A main electrical service panel and utility meter socket",
                "main panel,meter,breaker panel,200a,service entrance,electrical",
                750.,
            )
            .wall(42.)
            .paint(&[
                ("metal", "paint-gray"),
                ("trim", "metal-gunmetal"),
                ("glass", "glass-clear"),
            ]);
            c.add(it, |m| {
                m.block("metal", [-9.0, 9.0], [0., 5.2], [0., 32.0]);
                m.block("trim", [-8.4, 8.4], [5.1, 5.5], [1.0, 18.5]);
                m.block("trim", [-8.4, 8.4], [5.1, 5.5], [19.2, 31.0]);
                // Meter socket glass dome on upper left
                m.disc("trim", at(-3.0, 5.4, 25.0), at(-3.0, 6.2, 25.0), 3.3);
                m.disc("glass", at(-3.0, 6.1, 25.0), at(-3.0, 9.0, 25.0), 3.0);
                m.disc("trim", at(-3.0, 6.2, 25.0), at(-3.0, 7.6, 25.0), 2.1);
            });
        }
        "Electric Meter" => {
            let it = elec(
                row,
                "Electrical/Devices",
                "electrical",
                "Electrical",
                "electric-meter",
                "Exterior utility electric kilowatt-hour meter in NEMA socket",
                "electric meter,utility,kwh,socket,exterior,electrical",
                185.,
            )
            .wall(54.)
            .paint(&[
                ("metal", "paint-gray"),
                ("trim", "metal-gunmetal"),
                ("glass", "glass-clear"),
            ]);
            c.add(it, |m| {
                m.block("metal", [-4.5, 4.5], [0., 4.2], [0., 13.5]);
                m.disc("trim", at(0., 4.1, 7.2), at(0., 5.0, 7.2), 3.4);
                m.disc("glass", at(0., 4.9, 7.2), at(0., 8.2, 7.2), 3.05);
                m.disc("trim", at(0., 5.0, 7.2), at(0., 6.6, 7.2), 2.2);
            });
        }
        "Electrical Sub-Panel - Recessed" => {
            let it = elec(
                row,
                "Electrical/Devices",
                "electrical",
                "Electrical",
                "sub-panel",
                "Flush-mounted recessed electrical breaker subpanel trim cover",
                "subpanel,sub-panel,breaker box,load center,recessed,electrical",
                320.,
            )
            .wall(48.)
            .paint(&[("metal", "paint-gray"), ("trim", "metal-gunmetal")]);
            c.add(it, |m| {
                m.block("metal", [-7.5, 7.5], [0., 0.85], [0., 24.0]);
                m.block("metal", [-6.4, 6.4], [0.78, 1.1], [1.2, 22.8]);
                m.block("trim", [4.8, 5.7], [1.05, 1.35], [10.8, 13.2]);
            });
        }
        "Fused A/C Disconnect" => {
            let it = elec(
                row,
                "Electrical/Devices",
                "electrical",
                "Electrical",
                "ac-disconnect",
                "Exterior NEMA 3R fused pull-out A/C electrical disconnect switch box",
                "ac disconnect,fused,hvac,shutoff,exterior,electrical",
                55.,
            )
            .wall(48.)
            .paint(&[("metal", "paint-gray"), ("trim", "metal-gunmetal")]);
            c.add(it, |m| {
                m.block("metal", [-2.75, 2.75], [0., 3.2], [0., 8.4]);
                m.block("trim", [-2.9, 2.9], [0.1, 3.45], [7.6, 8.6]);
                m.block("trim", [-0.7, 0.7], [3.15, 3.45], [0.8, 2.1]);
            });
        }
        "Gas Meter" => {
            let it = elec(
                row,
                "Mechanical/Plumbing",
                "plumbing",
                "Plumbing",
                "gas-meter",
                "Exterior diaphragm residential natural gas utility meter",
                "gas meter,natural gas,utility,exterior,plumbing,mep",
                260.,
            )
            .wall(24.)
            .gas()
            .paint(&[
                ("metal", "paint-gray"),
                ("pipe", "metal-iron"),
                ("glass", "glass-clear"),
            ]);
            c.add(it, |m| {
                m.soft("metal", [-5.2, 5.2], [1.2, 8.2], [0., 11.5], 0.8);
                m.block("glass", [-2.4, 2.4], [8.0, 8.6], [6.0, 8.8]);
                for x in [-3.0, 3.0] {
                    m.rod("pipe", at(x, 4.7, 11.2), at(x, 4.7, 15.6), 0.65);
                }
                m.rod("pipe", at(-3.0, 0., 15.2), at(-3.0, 4.7, 15.2), 0.65);
                m.rod("pipe", at(3.0, 0., 15.2), at(3.0, 4.7, 15.2), 0.65);
            });
        }
        "METER BOX" => {
            let it = elec(
                row,
                "Electrical/Devices",
                "electrical",
                "Electrical",
                "meter-box",
                "Exterior rectangular steel utility meter enclosure cabinet",
                "meter box,utility,enclosure,exterior,electrical",
                160.,
            )
            .wall(48.)
            .paint(&[("metal", "paint-gray"), ("trim", "metal-gunmetal")]);
            c.add(it, |m| {
                m.block("metal", [-6.0, 6.0], [0., 5.0], [0., 16.0]);
                m.block("trim", [-6.2, 6.2], [0.1, 5.3], [15.1, 16.2]);
                m.block("trim", [-4.8, 4.8], [4.92, 5.22], [1.2, 14.2]);
            });
        }
        "WATER METER" => {
            let it = elec(
                row,
                "Mechanical/Plumbing",
                "plumbing",
                "Plumbing",
                "water-meter",
                "Inline brass residential water utility meter with register dial",
                "water meter,utility,plumbing,inline,brass,mep",
                140.,
            )
            .island()
            .paint(&[
                ("brass", "metal-brass"),
                ("body", "paint-blue"),
                ("glass", "glass-clear"),
            ]);
            c.add(it, |m| {
                m.rod("brass", at(-5.5, 0., 2.2), at(5.5, 0., 2.2), 0.85);
                for x in [-5.0, 5.0] {
                    m.disc("brass", at(x - 0.4, 0., 2.2), at(x + 0.4, 0., 2.2), 1.35);
                }
                m.lathe("brass", [0., 0.], &[[2.6, 0.2], [2.8, 2.2], [2.2, 3.8]], 16);
                m.lathe("body", [0., 0.], &[[2.1, 3.7], [2.1, 5.2]], 16);
                m.lathe("glass", [0., 0.], &[[1.75, 5.15], [1.75, 5.45]], 16);
            });
        }
        "Rabs Dome Speaker" => {
            let it = elec(
                row,
                "Electrical/Devices",
                "electrical",
                "Electrical",
                "ceiling-speaker",
                "Flush-mounted architectural round ceiling speaker with micro-perf grille",
                "speaker,ceiling speaker,audio,sound,entertainment,dome,electrical",
                145.,
            )
            .ceiling()
            .paint(&[("body", "paint-white"), ("mesh", "paint-light-gray")]);
            c.add(it, |m| {
                m.lathe(
                    "body",
                    [0., 0.],
                    &[[4.2, 0.7], [4.2, 0.25], [3.6, 0.25]],
                    20,
                );
                m.lathe(
                    "mesh",
                    [0., 0.],
                    &[[3.65, 0.28], [3.5, 0.08], [2.2, 0.0]],
                    20,
                );
            });
        }
        _ => return false,
    }
    true
}

// 4. HVAC, Plumbing & Kitchen Equipment in Electrical Inventory

fn add_mep(c: &mut Catalog<'_>, row: Row, name: &str) -> bool {
    match name {
        "Sloped Hood w/ Strapping" => {
            let it = wall_lamp(
                elec(
                    row,
                    "Appliances/Kitchen",
                    "fixtures",
                    "Appliance",
                    "range-hood",
                    "Wall-mounted sloped range hood canopy with decorative metal strapping and task light",
                    "range hood,sloped hood,strapping,kitchen,vent,appliance",
                    1450.,
                )
                .wall(64.)
                .paint(&[
                    ("metal", "metal-stainless"),
                    ("brass", "metal-brass"),
                    ("trim", "metal-black"),
                ]),
                450.,
                0.,
                10.5,
                1.2,
                21.0,
                34.0,
            );
            c.add(it, |m| {
                m.block("metal", [-18.0, 18.0], [0., 21.0], [0.2, 4.2]);
                let r = |hw: f64, d: f64, z: f64| lift(&rect(-hw, hw, 0., d), z);
                m.loft(
                    "metal",
                    &[r(18.0, 21.0, 4.2), r(7.5, 11.5, 22.0), r(7.5, 11.5, 34.0)],
                    false,
                );
                // Decorative horizontal and vertical strapping bands
                m.block("brass", [-18.25, 18.25], [0., 21.25], [0.45, 1.55]);
                m.block("brass", [-18.25, 18.25], [0., 21.25], [3.2, 4.2]);
                for x in [-12.0, 0.0, 12.0] {
                    let top_x = x * 0.42;
                    m.rod("brass", at(x, 21.15, 4.0), at(top_x, 11.65, 22.0), 0.35);
                }
                // Underside baffle filter recess and task LED strip
                m.block("trim", [-15.0, 15.0], [3.0, 17.0], [0.0, 0.28]);
                m.block("light", [-11.0, 11.0], [17.4, 19.2], [0.05, 0.3]);
            });
        }
        "105-Mini-Split Air Handler" => {
            let it = elec(
                row,
                "Mechanical/HVAC",
                "hvac",
                "HVAC",
                "minisplit-head",
                "Wall-mounted ductless mini-split indoor air handler unit",
                "mini-split,air handler,ductless,hvac,ac,heat pump",
                950.,
            )
            .wall(84.)
            .paint(&[("body", "plastic-white"), ("trim", "plastic-gray")]);
            c.add(it, |m| {
                m.soft("body", [-17.0, 17.0], [0., 8.5], [0., 11.5], 0.9);
                m.block("trim", [-15.2, 15.2], [7.9, 8.7], [0.8, 2.3]);
                m.block("trim", [-15.2, 15.2], [1.2, 6.2], [11.2, 11.6]);
            });
        }
        "18\" GAS FURNACE" => {
            let it = elec(
                row,
                "Mechanical/HVAC",
                "hvac",
                "HVAC",
                "gas-furnace",
                "18-inch wide vertical upflow gas furnace cabinet with flue collar",
                "furnace,gas furnace,18 inch,hvac,heating,mechanical",
                1650.,
            )
            .gas()
            .paint(&[
                ("metal", "paint-charcoal"),
                ("trim", "metal-galvanized"),
                ("pipe", "metal-stainless"),
            ]);
            c.add(it, |m| {
                m.block("metal", [-9.0, 9.0], [0., 28.0], [0., 34.0]);
                m.block("trim", [-8.2, 8.2], [27.85, 28.25], [17.5, 32.8]);
                m.block("trim", [-8.2, 8.2], [27.85, 28.25], [1.2, 16.5]);
                for i in 0..4 {
                    let z = 20.0 + i as f64 * 2.2;
                    m.block("metal", [-6.2, 6.2], [28.1, 28.4], [z, z + 0.7]);
                }
                m.lathe("pipe", [0., 14.0], &[[2.5, 34.0], [2.5, 38.5]], 14);
            });
        }
        "Large Return Air" => {
            let it = elec(
                row,
                "Mechanical/HVAC",
                "hvac",
                "HVAC",
                "return-grille",
                "24x24 ceiling-mounted louvered return air filter grille",
                "return air,grille,vent,ceiling,hvac,register",
                85.,
            )
            .ceiling()
            .paint(&[("body", "paint-white"), ("trim", "paint-light-gray")]);
            c.add(it, |m| {
                m.block("body", [-12.0, 12.0], [-12.0, 12.0], [0.4, 1.4]);
                for i in 0..9 {
                    let y = -9.6 + i as f64 * 2.4;
                    m.block("trim", [-10.2, 10.2], [y - 0.5, y + 0.5], [0.0, 0.55]);
                }
            });
        }
        "Large Return Air Wall Mount" => {
            let it = elec(
                row,
                "Mechanical/HVAC",
                "hvac",
                "HVAC",
                "return-grille-wall",
                "24x18 wall-mounted louvered return air filter grille",
                "return air,wall mount,grille,vent,hvac,register",
                80.,
            )
            .wall(12.)
            .paint(&[("body", "paint-white"), ("trim", "paint-light-gray")]);
            c.add(it, |m| {
                m.block("body", [-12.0, 12.0], [0., 0.8], [0., 18.0]);
                for i in 0..8 {
                    let z = 2.0 + i as f64 * 2.0;
                    m.block("trim", [-10.4, 10.4], [0.65, 1.35], [z - 0.35, z + 0.35]);
                }
            });
        }
        "MINI-SPLIT CONDENSER" => {
            let it = elec(
                row,
                "Mechanical/HVAC",
                "hvac",
                "HVAC",
                "minisplit-condenser",
                "Outdoor side-discharge mini-split heat pump condenser unit",
                "mini-split,condenser,heat pump,outdoor,hvac,ac",
                1450.,
            )
            .island()
            .paint(&[
                ("concrete", "concrete"),
                ("body", "paint-light-gray"),
                ("trim", "metal-black"),
            ]);
            c.add(it, |m| {
                m.block("concrete", [-18.0, 18.0], [-8.0, 8.0], [0., 2.4]);
                m.block("body", [-16.5, 16.5], [-6.5, 6.5], [2.4, 24.4]);
                m.disc("trim", at(-4.5, 6.3, 13.8), at(-4.5, 7.1, 13.8), 8.2);
                m.disc("body", at(-4.5, 6.9, 13.8), at(-4.5, 7.4, 13.8), 2.4);
                m.block("trim", [8.0, 14.5], [6.3, 6.9], [6.0, 16.0]);
            });
        }
        "OUTDOOR A/C COMPRESSOR" => {
            let it = elec(
                row,
                "Mechanical/HVAC",
                "hvac",
                "HVAC",
                "ac-condenser",
                "Outdoor top-discharge square central A/C compressor condenser on pad",
                "ac compressor,condenser,outdoor,hvac,air conditioner",
                2200.,
            )
            .island()
            .paint(&[
                ("concrete", "concrete"),
                ("body", "paint-gray"),
                ("trim", "metal-black"),
            ]);
            c.add(it, |m| {
                m.block("concrete", [-16.5, 16.5], [-16.5, 16.5], [0., 2.6]);
                m.block("body", [-15.0, 15.0], [-15.0, 15.0], [2.6, 32.0]);
                m.block("trim", [-15.2, 15.2], [-15.2, 15.2], [30.2, 32.4]);
                m.lathe("trim", [0., 0.], &[[11.2, 32.2], [11.2, 33.0]], 20);
                m.lathe("body", [0., 0.], &[[3.0, 32.6], [3.0, 33.2]], 12);
            });
        }
        "Thermostat" => {
            let it = elec(
                row,
                "Mechanical/HVAC",
                "hvac",
                "HVAC",
                "thermostat",
                "Wall-mounted programmable smart digital thermostat",
                "thermostat,smart,hvac,temperature,control,wall",
                165.,
            )
            .wall(58.)
            .paint(&[("metal", "metal-brushed"), ("screen", "furn-tv-screen")]);
            c.add(it, |m| {
                m.soft("metal", [-2.6, 2.6], [0., 1.15], [0., 3.8], 0.5);
                m.block("screen", [-2.1, 2.1], [1.02, 1.24], [0.5, 3.3]);
            });
        }
        "4x12 Duct(Electrical)" => {
            let it = elec(
                row,
                "Mechanical/HVAC",
                "hvac",
                "HVAC",
                "duct-register",
                "4x12 inch rectangular register duct boot and slotted cover",
                "duct,4x12,register,vent,floor,hvac,mep",
                40.,
            )
            .island()
            .paint(&[("metal", "metal-galvanized"), ("trim", "metal-bronze")]);
            c.add(it, |m| {
                m.block("metal", [-5.8, 5.8], [-1.9, 1.9], [0., 3.2]);
                m.block("trim", [-6.6, 6.6], [-2.6, 2.6], [3.0, 3.45]);
                for i in 0..7 {
                    let x = -4.8 + i as f64 * 1.6;
                    m.block("metal", [x - 0.35, x + 0.35], [-1.7, 1.7], [3.38, 3.56]);
                }
            });
        }
        "Plumbing Vent To Exterior Places On Roof" => {
            let it = elec(
                row,
                "Mechanical/Plumbing",
                "plumbing",
                "Plumbing",
                "roof-vent",
                "Roof-penetrating plumbing DWV stack vent pipe with flashing boot",
                "plumbing vent,roof vent,stack,flashing,dwv,exterior",
                55.,
            )
            .island()
            .paint(&[("metal", "metal-black"), ("pipe", "plastic-black")]);
            c.add(it, |m| {
                m.block("metal", [-6.0, 6.0], [-7.0, 7.0], [0., 0.35]);
                m.lathe("metal", [0., 0.], &[[3.8, 0.3], [2.2, 4.2]], 16);
                m.lathe("pipe", [0., 0.], &[[1.75, 0.2], [1.75, 14.0]], 16);
            });
        }
        "BOSCH ES8 OR SIMILAR POINT-OF-USE HOT WATER HEATER" => {
            let it = elec(
                row,
                "Mechanical/Plumbing",
                "plumbing",
                "Plumbing",
                "water-heater-pou",
                "Compact 7-gallon under-sink point-of-use electric mini-tank water heater",
                "water heater,bosch,es8,point of use,mini tank,under sink,plumbing",
                360.,
            )
            .supply(18.0)
            .paint(&[
                ("body", "paint-white"),
                ("trim", "paint-charcoal"),
                ("metal", "metal-brass"),
            ]);
            c.add(it, |m| {
                m.soft("body", [-8.75, 8.75], [0., 14.5], [0., 17.5], 1.1);
                m.block("trim", [-4.5, 4.5], [14.3, 14.8], [3.0, 7.5]);
                m.disc("body", at(0., 14.7, 5.2), at(0., 15.2, 5.2), 1.3);
                for x in [-3.5, 3.5] {
                    m.rod("metal", at(x, 7.2, 17.2), at(x, 7.2, 19.6), 0.55);
                }
            });
        }
        _ => return false,
    }
    true
}

// 5. Recessed Downlights, Gimbals, Square LEDs, Puck Lights & Bath Fan Light

fn add_recessed(c: &mut Catalog<'_>, row: Row, name: &str) -> bool {
    match name {
        "LED 2" | "NORA 2\" RECESSED 882 LUMEN" => {
            let nora = name.contains("NORA");
            let lumens = if nora { 882. } else { 500. };
            let r = if nora { 1.65 } else { 1.5 };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "recessed-2",
                    if nora {
                        "2-inch architectural deep-baffle recessed LED downlight, 882 lumens"
                    } else {
                        "2-inch compact recessed LED ceiling downlight"
                    },
                    "recessed,led,2 inch,downlight,can,ceiling,light",
                    if nora { 85. } else { 40. },
                )
                .paint(&[("trim", "paint-white")]),
                lumens,
                0.,
                0.,
                1.2,
            );
            c.add(it, |m| {
                m.lathe(
                    "trim",
                    [0., 0.],
                    &[[r, 1.4], [r, 0.95], [r - 0.55, 0.95], [r - 0.55, 0.3]],
                    16,
                );
                m.lathe("light", [0., 0.], &[[r - 0.58, 0.25], [r - 0.58, 0.55]], 14);
            });
        }
        "LED 4" | "Recessed 4 Inch Can Light" => {
            let can = name.contains("Can");
            let r = if can { 2.7 } else { 2.55 };
            let h = if can { 2.4 } else { 1.2 };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "recessed-4",
                    if can {
                        "4-inch recessed stepped-baffle LED can downlight"
                    } else {
                        "4-inch slim recessed LED wafer downlight"
                    },
                    "recessed,4 inch,can light,led,wafer,downlight,ceiling",
                    if can { 45. } else { 30. },
                )
                .paint(&[("trim", "paint-white")]),
                750.,
                0.,
                0.,
                h - 0.15,
            );
            c.add(it, |m| {
                m.lathe(
                    "trim",
                    [0., 0.],
                    &[[r, h], [r, h - 0.35], [r - 0.72, h - 0.35], [r - 0.72, 0.2]],
                    18,
                );
                m.lathe("light", [0., 0.], &[[r - 0.76, 0.0], [r - 0.76, 0.3]], 16);
            });
        }
        "4 Inch Led Gymbal" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "recessed-gimbal",
                    "4-inch adjustable gimbal eyeball recessed LED downlight",
                    "gimbal,eyeball,recessed,4 inch,adjustable,led,downlight,ceiling",
                    50.,
                )
                .paint(&[("trim", "paint-white"), ("metal", "metal-black")]),
                700.,
                0.,
                0.,
                1.4,
            );
            c.add(it, |m| {
                m.lathe(
                    "trim",
                    [0., 0.],
                    &[[2.7, 1.5], [2.7, 1.05], [2.0, 1.05]],
                    18,
                );
                m.tilt(at(0., 0., 0.9), -0.35, |m| {
                    m.lathe("metal", [0., 0.], &[[1.65, -0.55], [1.75, 0.25]], 16);
                    m.lathe("light", [0., 0.], &[[1.38, -0.72], [1.38, -0.48]], 14);
                });
            });
        }
        "JUNO Square LED" | "Square Led Light" => {
            let large = name == "Square Led Light";
            let hs = if large { 4.2 } else { 2.75 };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "recessed-square",
                    if large {
                        "8-inch square architectural flush LED ceiling fixture"
                    } else {
                        "Square recessed LED downlight wafer trim"
                    },
                    "square,led,recessed,juno,downlight,ceiling,light",
                    if large { 75. } else { 55. },
                )
                .paint(&[("trim", "paint-white")]),
                if large { 1100. } else { 800. },
                0.,
                0.,
                1.1,
            );
            c.add(it, |m| {
                m.block("trim", [-hs, hs], [-hs, hs], [0.4, 1.3]);
                let li = hs - 0.65;
                m.block("light", [-li, li], [-li, li], [0.0, 0.48]);
            });
        }
        "RABS LED 6" | "DAMP / WET LOCATION LED 6" | "RABS HALO RECESSED LED NC" => {
            let wet = name.contains("WET");
            let halo = name.contains("HALO");
            let r = if wet { 3.85 } else { 3.7 };
            let h = if halo { 2.6 } else { 1.4 };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "recessed-6",
                    if wet {
                        "6-inch wet-location shower-rated recessed LED downlight with drop lens"
                    } else if halo {
                        "6-inch new-construction recessed LED downlight with stepped baffle"
                    } else {
                        "6-inch recessed LED ceiling downlight"
                    },
                    "recessed,6 inch,led,wet location,halo,can,downlight,ceiling",
                    if wet { 55. } else { 45. },
                )
                .paint(&[("trim", "paint-white")]),
                1050.,
                0.,
                0.,
                h - 0.15,
            );
            c.add(it, |m| {
                m.lathe(
                    "trim",
                    [0., 0.],
                    &[
                        [r, h],
                        [r, h - 0.42],
                        [r - 0.85, h - 0.42],
                        [r - 0.85, 0.35],
                    ],
                    20,
                );
                if wet {
                    m.lathe(
                        "light",
                        [0., 0.],
                        &[[r - 0.82, 0.38], [r - 1.1, 0.0], [r - 1.6, 0.0]],
                        18,
                    );
                } else {
                    m.lathe("light", [0., 0.], &[[r - 0.9, 0.1], [r - 0.9, 0.42]], 18);
                }
            });
        }
        "RABS PUCK LIGHT" | "Puck Light, Place on floor and offset" => {
            let floor_offset = name.contains("floor");
            let base = elec(
                row,
                if floor_offset {
                    "Lighting/Wall"
                } else {
                    "Lighting/Ceiling"
                },
                "electrical",
                "Lighting",
                "puck-light",
                "Low-profile round 2.75-inch LED puck accent light",
                "puck light,led,accent,cabinet,undercounter,recessed,light",
                30.,
            )
            .paint(&[("metal", "metal-white")]);
            let it = if floor_offset {
                floor_lamp(base.island(), 250., 0., 0., 0.25)
            } else {
                ceiling_lamp(base, 250., 0., 0., 0.65)
            };
            c.add(it, |m| {
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[1.4, 0.8], [1.4, 0.25], [1.05, 0.2]],
                    16,
                );
                m.lathe("light", [0., 0.], &[[1.02, 0.0], [1.02, 0.28]], 16);
            });
        }
        "Panasonic FV-11VQL6 WhisperLite Bathroom Fan w/ Light, 110 CFM" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "HVAC",
                    "bath-fan-light",
                    "110 CFM ceiling bathroom exhaust fan with integrated LED panel light",
                    "bath fan,exhaust fan,panasonic,whisperlite,110 cfm,light,ceiling",
                    245.,
                )
                .paint(&[("body", "paint-white"), ("trim", "paint-light-gray")]),
                850.,
                0.,
                0.,
                1.4,
            );
            c.add(it, |m| {
                m.soft("body", [-6.6, 6.6], [-6.6, 6.6], [0.45, 1.7], 0.6);
                m.block("trim", [-5.8, 5.8], [-5.8, 5.8], [0.35, 0.52]);
                m.block("light", [-3.6, 3.6], [-3.6, 3.6], [0.0, 0.45]);
            });
        }
        _ => return false,
    }
    true
}

// 6. Undercounter, Cabinet & Linear Strip Lights

fn add_strip(c: &mut Catalog<'_>, row: Row, name: &str) -> bool {
    if name.contains("InvisiLED") {
        let count: usize = if name.contains("11") {
            11
        } else if name.contains("7 ") {
            7
        } else if name.contains("5 ") {
            5
        } else {
            0
        };
        let vertical = count == 0;
        let lumens = match count {
            11 => 1500.,
            7 => 1050.,
            5 => 750.,
            _ => 900.,
        };
        let base = elec(
            row,
            "Lighting/Wall",
            "electrical",
            "Lighting",
            "led-strip-45",
            if vertical {
                "60-inch vertical 45-degree corner-angled architectural LED strip channel"
            } else {
                "60-inch 45-degree angled LED linear strip light bar"
            },
            "invisiled,led strip,45 degree,angled,cabinet,linear,wac,light",
            110. + count as f64 * 12.,
        )
        .wall(if vertical { 24. } else { 53. })
        .paint(&[("metal", "metal-aluminum")]);
        let it = if vertical {
            wall_lamp(base, lumens, 0., 1.2, 30.0, 0.72, 60.0)
        } else {
            wall_lamp(base, lumens, 0., 1.4, 0.6, 1.0, 1.0)
        };
        c.add(it, |m| {
            if vertical {
                // 11/16" (0.6875") 45-degree triangular corner channel, 60" tall
                let ch = vec![[-0.36, 0.0], [0.36, 0.0], [-0.36, 0.72]];
                m.prism("metal", &ch, 0.0, 60.0);
                let lens = vec![[-0.24, 0.62], [0.26, 0.12], [0.34, 0.2], [-0.16, 0.7]];
                m.prism("light", &lens, 0.4, 59.6);
            } else {
                // Horizontal 60" 45-degree angled under-cabinet bar with discrete emitter segments
                let sec = vec![[0.0, 1.0], [0.0, 0.0], [1.0, 1.0]];
                m.run("metal", &sec, -30.0, 30.0);
                let seg_w = 54.0 / count as f64;
                for i in 0..count {
                    let cx = -27.0 + seg_w * (i as f64 + 0.5);
                    let hw = (seg_w * 0.38).min(2.2);
                    let lsec = vec![[0.18, 0.18], [0.82, 0.82], [0.92, 0.72], [0.28, 0.08]];
                    m.run("light", &lsec, cx - hw, cx + hw);
                }
            }
        });
        return true;
    }

    match name {
        "Rabs Stackable Led Strip Light" | "Rabs Stackable LED" | "Rabs Under Counter Led" => {
            let w = if name.contains("Strip") { 24.0 } else { 18.0 };
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "undercabinet-led",
                    "Low-profile under-cabinet linear LED task light bar",
                    "under cabinet,undercounter,led strip,stackable,task light,kitchen",
                    65.,
                )
                .wall(53.)
                .paint(&[(
                    "metal",
                    if name.contains("Under") {
                        "metal-white"
                    } else {
                        "metal-aluminum"
                    },
                )]),
                if w > 20. { 650. } else { 520. },
                0.,
                1.6,
                0.45,
                2.2,
                1.0,
            );
            c.add(it, |m| {
                m.block("metal", [-w * 0.5, w * 0.5], [0., 2.2], [0.25, 1.0]);
                m.block("light", [-w * 0.46, w * 0.46], [0.4, 1.85], [0.0, 0.32]);
            });
        }
        "Rabs Vertical Rope Light for 36\" Upper" => {
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "cabinet-rope-light",
                    "36-inch vertical LED rope light channel for upper cabinet interiors",
                    "rope light,vertical,36 inch,cabinet light,led,upper cabinet",
                    55.,
                )
                .wall(54.)
                .paint(&[("metal", "metal-aluminum")]),
                600.,
                0.,
                1.1,
                18.0,
                0.85,
                36.0,
            );
            c.add(it, |m| {
                m.block("metal", [-0.4, 0.4], [0., 0.45], [0., 36.0]);
                m.rod("light", at(0., 0.58, 0.3), at(0., 0.58, 35.7), 0.28);
            });
        }
        _ => return false,
    }
    true
}

// 7. Track Lights & Rails

fn add_track(c: &mut Catalog<'_>, row: Row, name: &str) -> bool {
    match name {
        "TRACK LIGHT TRACK" | "RABBITS TRACK WITH NO ARMS" => {
            let feed = name.contains("NO ARMS");
            let w = if feed { 36.0 } else { 48.0 };
            let it = elec(
                row,
                "Lighting/Ceiling",
                "electrical",
                "Lighting",
                "track-rail",
                if feed {
                    "36-inch ceiling track lighting rail with center canopy feed and no heads"
                } else {
                    "48-inch ceiling linear H-track lighting rail"
                },
                "track light,rail,track,ceiling,lighting,component",
                if feed { 70. } else { 55. },
            )
            .ceiling()
            .paint(&[("metal", "metal-black"), ("trim", "metal-gunmetal")]);
            c.add(it, |m| {
                m.block("metal", [-w * 0.5, w * 0.5], [-0.75, 0.75], [0.15, 1.25]);
                m.block("trim", [-w * 0.48, w * 0.48], [-0.35, 0.35], [0.0, 0.22]);
                if feed {
                    m.lathe("metal", [0., 0.], &[[2.6, 1.25], [2.6, 0.7]], 16);
                }
            });
        }
        "TRACK LIGHT 0-0" | "TRACK LIGHT 0-30" | "TRACK LIGHT 0-45" | "TRACK LIGHT 30-45"
        | "TRACK LIGHT 45-30" => {
            let (pan_deg, tilt_deg): (f64, f64) = match name {
                "TRACK LIGHT 0-0" => (0., 0.),
                "TRACK LIGHT 0-30" => (0., 30.),
                "TRACK LIGHT 0-45" => (0., 45.),
                "TRACK LIGHT 30-45" => (30., 45.),
                _ => (45., 30.),
            };
            let pan = pan_deg.to_radians();
            let tilt = -tilt_deg.to_radians();
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "track-head",
                    "Adjustable directional cylindrical track spotlight head",
                    "track light,spotlight,head,directional,ceiling,lighting",
                    65.,
                )
                .paint(&[("metal", "metal-black")]),
                650.,
                0.,
                0.,
                5.4,
            );
            c.add(it, |m| {
                // Track connector block at top (z = 5.4..6.4), pivot at z = 3.2
                m.block("metal", [-0.9, 0.9], [-0.75, 0.75], [5.4, 6.4]);
                m.rod("metal", at(0., 0., 3.2), at(0., 0., 5.5), 0.25);
                m.place(at(0., 0., 3.1), pan, |m| {
                    m.tilt(at(0., 0., 0.), tilt, |m| {
                        m.lathe(
                            "metal",
                            [0., 0.],
                            &[[1.45, -2.2], [1.45, 1.8], [1.1, 2.0]],
                            14,
                        );
                        m.lathe("light", [0., 0.], &[[1.22, -2.35], [1.22, -2.0]], 14);
                    });
                });
            });
        }
        _ => return false,
    }
    true
}

// 8. Commercial Ceiling Lights

fn add_commercial(c: &mut Catalog<'_>, row: Row, name: &str) -> bool {
    match name {
        "DISCORD CEILING BAR LIGHTS" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "commercial-bar",
                    "Suspended architectural intersecting linear LED ceiling bar light",
                    "bar light,linear,commercial,led,suspended,ceiling,modern",
                    480.,
                )
                .paint(&[("metal", "metal-black")]),
                2600.,
                0.,
                0.,
                17.5,
            );
            c.add(it, |m| {
                // Main 48" bar and angled crossing 36" bar suspended by aircraft cables
                m.block("metal", [-24.0, 24.0], [-1.1, 1.1], [0.35, 2.0]);
                m.block("light", [-23.4, 23.4], [-0.8, 0.8], [0.0, 0.42]);
                m.place(at(0., 0., 0.), 0.55, |m| {
                    m.block("metal", [-18.0, 18.0], [-1.0, 1.0], [0.4, 1.95]);
                    m.block("light", [-17.4, 17.4], [-0.72, 0.72], [0.05, 0.45]);
                });
                for x in [-16.0, 16.0] {
                    m.rod("metal", at(x, 0., 1.9), at(x, 0., 18.0), 0.12);
                    m.lathe("metal", [x, 0.], &[[1.2, 18.0], [1.2, 17.5]], 12);
                }
            });
        }
        "GRID LIGHT" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "grid-troffer",
                    "2x4-foot recessed commercial LED ceiling grid troffer panel",
                    "grid light,troffer,2x4,commercial,office,led,ceiling",
                    165.,
                )
                .paint(&[("metal", "metal-white")]),
                3600.,
                0.,
                0.,
                1.4,
            );
            c.add(it, |m| {
                m.block("metal", [-24.0, 24.0], [-12.0, 12.0], [0.35, 1.6]);
                m.block("light", [-22.6, 22.6], [-10.6, 10.6], [0.0, 0.42]);
            });
        }
        _ => return false,
    }
    true
}

// 9. Art / Picture Lights

fn add_art_light(c: &mut Catalog<'_>, row: Row, name: &str) -> bool {
    match name {
        "Art Light" | "Halogen Art Light" => {
            let halogen = name.contains("Halogen");
            let w = if halogen { 12.0 } else { 16.0 };
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "art-light",
                    if halogen {
                        "Modern brushed-metal cantilevered halogen picture and art light"
                    } else {
                        "Classic brass gooseneck picture and gallery art light"
                    },
                    "art light,picture light,gallery,wall,halogen,sconce,lighting",
                    if halogen { 185. } else { 220. },
                )
                .wall(72.)
                .paint(&[(
                    "metal",
                    if halogen {
                        "metal-brushed"
                    } else {
                        "metal-brass"
                    },
                )]),
                if halogen { 450. } else { 400. },
                0.,
                7.2,
                3.2,
                8.8,
                5.4,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", 5.2, 3.0, 0.65, 1.0, false);
                for s in [-1., 1.] {
                    let ax = s * (w * 0.24);
                    if halogen {
                        m.rod("metal", at(ax, 0.55, 2.5), at(ax, 7.6, 3.8), 0.2);
                    } else {
                        let p = bend(
                            &[at(ax, 0.55, 2.2), at(ax, 4.2, 5.2), at(ax, 7.6, 4.1)],
                            1.5,
                        );
                        m.tube("metal", &p, 0.22, 8);
                    }
                }
                m.rod("metal", at(-w * 0.5, 7.8, 3.8), at(w * 0.5, 7.8, 3.8), 0.85);
                m.block("light", [-w * 0.44, w * 0.44], [7.2, 8.2], [2.85, 3.2]);
            });
        }
        _ => return false,
    }
    true
}

// 10. Exterior Lighting

fn add_exterior(c: &mut Catalog<'_>, row: Row, name: &str) -> bool {
    match name {
        "Exterior Sconce TBD" | "Exterior Lamp" => {
            let coach = name == "Exterior Lamp";
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Exterior",
                    "electrical",
                    "Lighting",
                    "exterior-lantern",
                    if coach {
                        "Traditional exterior carriage wall lantern with beveled glass"
                    } else {
                        "Transitional matte black exterior coach lantern wall sconce"
                    },
                    "exterior,lantern,sconce,porch light,outdoor,wall,lighting",
                    165.,
                )
                .wall(66.)
                .paint(&[("metal", if coach { "metal-bronze" } else { "metal-black" })]),
                750.,
                0.,
                5.2,
                7.2,
                8.4,
                15.0,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", 4.6, 7.0, 0.6, 4.2, false);
                m.rod("metal", at(0., 0.5, 9.8), at(0., 4.8, 9.8), 0.35);
                // Lantern cage + glass + peaked cap
                let n = if coach { 6 } else { 4 };
                m.lathe(
                    "metal",
                    [0., 4.8],
                    &[[3.5, 11.4], [3.5, 12.1], [0.55, 14.4], [0.25, 15.0]],
                    n,
                );
                m.lathe("metal", [0., 4.8], &[[2.6, 2.2], [3.0, 3.0], [2.6, 3.0]], n);
                m.lathe("glass", [0., 4.8], &[[2.65, 3.0], [3.15, 11.4]], n);
                candle_bulb(m, "metal", 0., 4.8, 4.2, 4.5);
            });
        }
        "Rabs Exterior Flood" => {
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Exterior",
                    "electrical",
                    "Lighting",
                    "exterior-flood",
                    "Twin-head exterior directional security floodlight",
                    "floodlight,exterior,security,outdoor,dual head,wall,light",
                    115.,
                )
                .wall(96.)
                .paint(&[("metal", "metal-bronze")]),
                2200.,
                0.,
                5.5,
                3.6,
                7.8,
                7.2,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", 4.8, 4.8, 0.8, 1.2, true);
                for s in [-1., 1.] {
                    m.rod("metal", at(0., 0.7, 3.6), at(s * 3.2, 3.2, 3.8), 0.32);
                    m.place(at(s * 3.4, 3.5, 3.8), s * 0.32, |m| {
                        m.tilt(at(0., 0., 0.), -0.55, |m| {
                            m.lathe(
                                "metal",
                                [0., 0.],
                                &[[1.0, 1.6], [1.95, -1.8], [1.75, -1.8], [0.9, 1.2]],
                                14,
                            );
                            m.lathe("light", [0., 0.], &[[1.65, -1.92], [1.65, -1.6]], 14);
                        });
                    });
                }
            });
        }
        "Thistle Exterior Pendant" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Exterior",
                    "electrical",
                    "Lighting",
                    "exterior-pendant",
                    "Exterior hanging cage lantern pendant with peaked roof and glass cylinder",
                    "exterior,pendant,lantern,porch,thistle,hanging,outdoor,light",
                    245.,
                )
                .paint(&[("metal", "metal-iron")]),
                800.,
                0.,
                0.,
                20.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 28.0, 15.2, 2.7, 0.25);
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[5.4, 11.4], [5.4, 12.0], [1.0, 15.2]],
                    8,
                );
                m.lathe("metal", [0., 0.], &[[4.6, 0.0], [4.6, 0.65]], 8);
                for i in 0..4 {
                    let a = TAU * i as f64 / 4. + FRAC_PI_4;
                    m.rod(
                        "metal",
                        at(4.4 * a.cos(), 4.4 * a.sin(), 0.5),
                        at(4.8 * a.cos(), 4.8 * a.sin(), 11.5),
                        0.2,
                    );
                }
                m.lathe("glass", [0., 0.], &[[3.0, 1.2], [3.0, 11.0]], 16);
                candle_bulb(m, "metal", 0., 0., 3.2, 5.2);
            });
        }
        "Thistle Exterior Sconce" | "Thistle Sconce" => {
            let ext = name.contains("Exterior");
            let h = if ext { 15.5 } else { 13.0 };
            let it = wall_lamp(
                elec(
                    row,
                    if ext {
                        "Lighting/Exterior"
                    } else {
                        "Lighting/Wall"
                    },
                    "electrical",
                    "Lighting",
                    "thistle-sconce",
                    if ext {
                        "Exterior wall-mounted open-cage lantern sconce with glass cylinder"
                    } else {
                        "Compact open-cage wall lantern sconce with glass cylinder"
                    },
                    "thistle,sconce,lantern,exterior,wall,cage,lighting",
                    if ext { 215. } else { 180. },
                )
                .wall(66.)
                .paint(&[("metal", "metal-iron")]),
                if ext { 700. } else { 600. },
                0.,
                5.0,
                h * 0.48,
                8.2,
                h,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", 4.6, 7.6, 0.6, h * 0.25, false);
                m.rod("metal", at(0., 0.5, h - 2.4), at(0., 4.6, h - 2.4), 0.3);
                m.lathe(
                    "metal",
                    [0., 4.6],
                    &[[3.8, h - 3.6], [3.8, h - 3.1], [0.8, h]],
                    8,
                );
                m.lathe("metal", [0., 4.6], &[[3.2, 0.6], [3.2, 1.1]], 8);
                for i in 0..4 {
                    let a = TAU * i as f64 / 4. + FRAC_PI_4;
                    m.rod(
                        "metal",
                        at(3.0 * a.cos(), 4.6 + 3.0 * a.sin(), 1.0),
                        at(3.4 * a.cos(), 4.6 + 3.4 * a.sin(), h - 3.4),
                        0.16,
                    );
                }
                m.lathe("glass", [0., 4.6], &[[2.1, 1.3], [2.1, h - 3.6]], 14);
                candle_bulb(m, "metal", 0., 4.6, 2.8, 4.4);
            });
        }
        "Rabs Cylinder Exterior Light-Up Only" | "Rabs Cylinder Exterior Sconce" => {
            let up_only = name.contains("Up Only");
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Exterior",
                    "electrical",
                    "Lighting",
                    "exterior-cylinder",
                    if up_only {
                        "Modern matte-black architectural exterior uplight cylinder wall sconce"
                    } else {
                        "Modern matte-black architectural exterior up-down cylinder wall sconce"
                    },
                    "cylinder,exterior,sconce,up down,uplight,modern,outdoor,wall",
                    155.,
                )
                .wall(66.)
                .paint(&[("metal", "metal-black")]),
                if up_only { 600. } else { 1000. },
                0.,
                4.2,
                if up_only { 11.5 } else { 7.0 },
                6.8,
                14.0,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", 3.6, 5.2, 0.6, 4.4, false);
                m.block("metal", [-0.85, 0.85], [0.5, 2.5], [6.1, 7.9]);
                m.lathe("metal", [0., 4.3], &[[2.4, 0.35], [2.4, 13.65]], 18);
                m.lathe("light", [0., 4.3], &[[2.1, 13.6], [2.1, 14.0]], 16);
                if up_only {
                    m.lathe("metal", [0., 4.3], &[[2.4, 0.0], [2.4, 0.4]], 18);
                } else {
                    m.lathe("light", [0., 4.3], &[[2.1, 0.0], [2.1, 0.4]], 16);
                }
            });
        }
        "Rabs Farmhouse Exterior Sconce" => {
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Exterior",
                    "electrical",
                    "Lighting",
                    "farmhouse-sconce",
                    "Gooseneck barn-style farmhouse exterior wall sconce with flared dome",
                    "farmhouse,barn light,gooseneck,exterior,sconce,outdoor,wall",
                    165.,
                )
                .wall(68.)
                .paint(&[("metal", "metal-black")]),
                750.,
                0.,
                11.0,
                4.2,
                17.0,
                13.5,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", 5.0, 5.0, 0.65, 5.0, true);
                let arm = bend(
                    &[
                        at(0., 0.5, 7.5),
                        at(0., 5.0, 13.2),
                        at(0., 11.0, 13.2),
                        at(0., 11.0, 8.2),
                    ],
                    2.6,
                );
                m.tube("metal", &arm, 0.32, 10);
                m.place(at(0., 11.0, 0.), 0., |m| {
                    cone_shade(m, "metal", "light", 6.0, 1.5, 2.2, 8.4, 18);
                });
            });
        }
        _ => return false,
    }
    true
}

// 11. Floor Lamps, Table Lamps & Light Bulb

fn add_lamp(c: &mut Catalog<'_>, row: Row, name: &str) -> bool {
    match name {
        "74.2\" Arched Floor Lamp" => {
            let it = floor_lamp(
                elec(
                    row,
                    "Lighting/Lamps",
                    "electrical",
                    "Lighting",
                    "floor-lamp-arched",
                    "74.2-inch sweeping arched floor lamp with marble base and dome shade",
                    "floor lamp,arched,arc lamp,standing lamp,living room,lighting",
                    320.,
                )
                .island()
                .paint(&[("stone", "stone-marble-white"), ("metal", "metal-brass")]),
                900.,
                0.,
                18.0,
                57.0,
            );
            c.add(it, |m| {
                m.lathe(
                    "stone",
                    [0., -14.0],
                    &[[7.0, 0.0], [7.0, 2.4], [6.6, 2.8]],
                    18,
                );
                let arc = bend(
                    &[
                        at(0., -14.0, 2.6),
                        at(0., -14.0, 48.0),
                        at(0., -5.0, 74.0),
                        at(0., 12.0, 74.0),
                        at(0., 18.0, 66.0),
                    ],
                    10.0,
                );
                m.tube("metal", &arc, 0.55, 10);
                m.place(at(0., 18.0, 0.), 0., |m| {
                    dome_shade(m, "metal", "light", 7.2, 56.0, 9.8, 18);
                });
            });
        }
        "Arney 68\" Floor Lamp" => {
            let it = floor_lamp(
                elec(
                    row,
                    "Lighting/Lamps",
                    "electrical",
                    "Lighting",
                    "floor-lamp",
                    "68-inch slender brass column floor lamp with linen drum shade",
                    "floor lamp,arney,68 inch,standing lamp,drum shade,lighting",
                    245.,
                )
                .island()
                .paint(&[("metal", "metal-brass"), ("fabric", "fabric-linen")]),
                850.,
                0.,
                0.,
                59.0,
            );
            c.add(it, |m| {
                m.lathe("metal", [0., 0.], &[[6.0, 0.], [6.0, 0.9], [1.4, 1.8]], 18);
                m.rod("metal", at(0., 0., 1.6), at(0., 0., 56.0), 0.55);
                drum_shade(m, "fabric", "light", 8.2, 7.6, 54.0, 68.0, 18);
            });
        }
        "Imre 62.5\" Tripod Floor Lamp" => {
            let it = floor_lamp(
                elec(
                    row,
                    "Lighting/Lamps",
                    "electrical",
                    "Lighting",
                    "floor-lamp-tripod",
                    "62.5-inch three-legged wood tripod floor lamp with drum shade",
                    "floor lamp,tripod,imre,62.5 inch,wood,mid century,lighting",
                    285.,
                )
                .island()
                .paint(&[
                    ("wood", "wood-walnut"),
                    ("metal", "metal-brass"),
                    ("fabric", "fabric-white"),
                ]),
                850.,
                0.,
                0.,
                55.0,
            );
            c.add(it, |m| {
                for i in 0..3 {
                    let a = TAU * i as f64 / 3.0 + 0.5;
                    m.rod(
                        "wood",
                        at(10.5 * a.cos(), 10.5 * a.sin(), 0.0),
                        at(1.2 * a.cos(), 1.2 * a.sin(), 49.0),
                        0.62,
                    );
                }
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[2.0, 48.0], [2.0, 50.0], [0.6, 52.0]],
                    14,
                );
                drum_shade(m, "fabric", "light", 9.0, 8.2, 50.5, 62.5, 18);
            });
        }
        "Rabs Glass Side Lamps" => {
            let it = floor_lamp(
                elec(
                    row,
                    "Lighting/Lamps",
                    "electrical",
                    "Lighting",
                    "table-lamp-glass",
                    "22-inch blown glass gourd bedside side lamp with linen drum shade",
                    "table lamp,side lamp,glass lamp,bedside,nightstand,lighting",
                    165.,
                )
                .island()
                .paint(&[
                    ("metal", "metal-brass"),
                    ("glass", "glass-clear"),
                    ("fabric", "fabric-white"),
                ]),
                600.,
                0.,
                0.,
                17.0,
            );
            c.add(it, |m| {
                m.lathe("metal", [0., 0.], &[[3.6, 0.0], [3.6, 0.6], [3.2, 0.8]], 16);
                m.lathe(
                    "glass",
                    [0., 0.],
                    &[[3.0, 0.7], [4.6, 4.5], [4.2, 9.2], [1.8, 12.6], [1.5, 13.5]],
                    16,
                );
                m.rod("metal", at(0., 0., 0.7), at(0., 0., 16.5), 0.35);
                drum_shade(m, "fabric", "light", 6.2, 5.6, 13.2, 22.0, 16);
            });
        }
        "Rabs Table Lamp" => {
            let it = floor_lamp(
                elec(
                    row,
                    "Lighting/Lamps",
                    "electrical",
                    "Lighting",
                    "table-lamp",
                    "26-inch ceramic baluster table lamp with tapered fabric shade",
                    "table lamp,lamp,bedside,living room,ceramic,lighting",
                    155.,
                )
                .island()
                .paint(&[
                    ("body", "ceramic-white"),
                    ("metal", "metal-brass"),
                    ("fabric", "fabric-linen"),
                ]),
                650.,
                0.,
                0.,
                20.0,
            );
            c.add(it, |m| {
                m.lathe(
                    "body",
                    [0., 0.],
                    &[[3.8, 0.0], [4.8, 3.0], [5.2, 8.0], [3.2, 13.5], [1.8, 15.8]],
                    16,
                );
                m.rod("metal", at(0., 0., 15.5), at(0., 0., 26.0), 0.3);
                drum_shade(m, "fabric", "light", 7.2, 5.6, 15.6, 25.0, 16);
            });
        }
        "Rabs Light Bulb" => {
            let it = floor_lamp(
                elec(
                    row,
                    "Lighting/Light Sources",
                    "light-sources",
                    "Lighting",
                    "light-bulb",
                    "A19 standard medium-base screw-in LED/incandescent light bulb",
                    "light bulb,bulb,a19,edison,lamp,light source",
                    15.,
                )
                .island()
                .paint(&[("metal", "metal-brass"), ("light", "light-bulb")]),
                800.,
                0.,
                0.,
                3.0,
            );
            c.add(it, |m| {
                m.lathe("metal", [0., 0.], &[[0.52, 0.0], [0.58, 1.1]], 12);
                m.lathe(
                    "light",
                    [0., 0.],
                    &[
                        [0.56, 1.05],
                        [0.95, 2.0],
                        [1.22, 3.1],
                        [1.0, 4.0],
                        [0.45, 4.4],
                    ],
                    14,
                );
            });
        }
        _ => return false,
    }
    true
}

// 12. Chandeliers & Semi-Flush Mounts

fn add_chandelier(c: &mut Catalog<'_>, row: Row, name: &str) -> bool {
    match name {
        // Semi-flush mounts
        "Aldridge Rectangular Chandelier" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "chandelier-rect",
                    "30-inch rectangular open-cage metal chandelier with four candle lights",
                    "chandelier,rectangular,cage,aldridge,semi flush,ceiling,lighting",
                    520.,
                )
                .paint(&[("metal", "metal-brass"), ("body", "ceramic-white")]),
                1400.,
                0.,
                0.,
                11.0,
            );
            c.add(it, |m| {
                m.block("metal", [-8.0, 8.0], [-2.5, 2.5], [17.2, 18.0]);
                for x in [-6.0, 6.0] {
                    m.rod("metal", at(x, 0., 12.0), at(x, 0., 17.4), 0.28);
                }
                // Open rectangular frame 30 x 14 x 12
                for z in [0.0, 11.4] {
                    m.block("metal", [-15.0, 15.0], [-7.0, -6.4], [z, z + 0.6]);
                    m.block("metal", [-15.0, 15.0], [6.4, 7.0], [z, z + 0.6]);
                    m.block("metal", [-15.0, -14.4], [-6.4, 6.4], [z, z + 0.6]);
                    m.block("metal", [14.4, 15.0], [-6.4, 6.4], [z, z + 0.6]);
                }
                for (x, y) in [(-14.7, -6.7), (14.7, -6.7), (-14.7, 6.7), (14.7, 6.7)] {
                    m.rod("metal", at(x, y, 0.3), at(x, y, 11.7), 0.28);
                }
                m.block("metal", [-12.0, 12.0], [-0.4, 0.4], [3.2, 3.8]);
                for x in [-9.6, -3.2, 3.2, 9.6] {
                    candle_bulb(m, "metal", x, 0., 3.7, 5.2);
                }
            });
        }
        "Mels Light" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "semi-flush",
                    "15-inch semi-flush milk-glass bowl ceiling light with brass collar",
                    "semi flush,ceiling light,bowl,milk glass,brass,lighting",
                    245.,
                )
                .paint(&[("metal", "metal-brass")]),
                950.,
                0.,
                0.,
                6.5,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 11.0, 6.8, 3.0, 0.45);
                m.lathe("metal", [0., 0.], &[[3.2, 6.5], [3.8, 7.4], [1.4, 8.2]], 16);
                m.lathe(
                    "light",
                    [0., 0.],
                    &[[2.2, 0.0], [6.2, 1.5], [7.5, 4.2], [6.8, 6.8], [3.0, 6.8]],
                    18,
                );
            });
        }
        "Rabs Ceiling Glass Cylinder" | "Rabs Semi Flush Metal Ceiling Cylinder Light" => {
            let metal_cyl = name.contains("Metal");
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "semi-flush-cylinder",
                    if metal_cyl {
                        "9-inch semi-flush spun-metal ceiling cylinder light with diffuser"
                    } else {
                        "10-inch semi-flush glass cylinder ceiling fixture with brass collar"
                    },
                    "semi flush,cylinder,ceiling light,glass,metal,modern,lighting",
                    195.,
                )
                .paint(&[(
                    "metal",
                    if metal_cyl {
                        "metal-black"
                    } else {
                        "metal-brass"
                    },
                )]),
                800.,
                0.,
                0.,
                6.2,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 10.5, 7.8, 2.8, 0.4);
                if metal_cyl {
                    drum_shade(m, "metal", "light", 4.5, 4.5, 0.0, 7.8, 18);
                } else {
                    m.lathe("metal", [0., 0.], &[[5.0, 7.4], [5.0, 8.1]], 18);
                    m.lathe("glass", [0., 0.], &[[4.9, 0.0], [4.9, 7.5]], 18);
                    globe_light(m, "light", at(0., 0., 3.8), 2.1);
                }
            });
        }
        "Square Crystal Chandelier" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "chandelier-crystal",
                    "16-inch square tiered crystal semi-flush ceiling chandelier",
                    "chandelier,crystal,square,semi flush,chrome,ceiling,lighting",
                    580.,
                )
                .paint(&[("metal", "metal-chrome")]),
                1500.,
                0.,
                0.,
                7.5,
            );
            c.add(it, |m| {
                m.block("metal", [-8.0, 8.0], [-8.0, 8.0], [11.6, 13.0]);
                m.block("light", [-5.4, 5.4], [-5.4, 5.4], [10.6, 11.7]);
                for ix in -2_i32..=2 {
                    for iy in -2_i32..=2 {
                        if ix.abs() == 2 || iy.abs() == 2 {
                            let dist = (ix.abs() + iy.abs()) as f64;
                            let len = 9.5 - dist * 1.1;
                            crystal_drop(m, ix as f64 * 3.4, iy as f64 * 3.4, 11.6, len, 0.55);
                        }
                    }
                }
                crystal_drop(m, 0., 0., 10.8, 9.8, 0.9);
            });
        }

        // Chandeliers
        "Aerial Chandelier" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "chandelier-sputnik",
                    "38-inch modern branching brass sputnik chandelier with six opal globes",
                    "chandelier,aerial,sputnik,modern,globe,brass,ceiling,lighting",
                    640.,
                )
                .paint(&[("metal", "metal-brass")]),
                1800.,
                0.,
                0.,
                16.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 24.0, 8.0, 2.8, 0.32);
                m.rod("metal", at(-14.0, 0., 8.0), at(14.0, 0., 8.0), 0.32);
                for (x, y, z) in [
                    (-15.5, 4.5, 11.0),
                    (-15.5, -4.5, 5.5),
                    (0.0, 7.5, 11.5),
                    (0.0, -7.5, 5.0),
                    (15.5, 4.5, 5.5),
                    (15.5, -4.5, 11.0),
                ] {
                    m.rod("metal", at(x * 0.65, 0., 8.0), at(x, y, z), 0.2);
                    globe_light(m, "light", at(x, y, z), 2.3);
                }
            });
        }
        "Arendela Chandelier"
        | "Rixensart 8-Light Crystal Chandelier"
        | "Lillian 3 Light Crystal Chandelier" => {
            let arms: usize = if name.contains("8-Light") {
                8
            } else if name.contains("3 Light") {
                3
            } else {
                6
            };
            let crystal = name.contains("Crystal");
            let r = match arms {
                8 => 15.5,
                3 => 7.8,
                _ => 13.5,
            };
            let h = match arms {
                8 => 32.0,
                3 => 20.0,
                _ => 28.0,
            };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "chandelier-candelabra",
                    if crystal {
                        "Multi-arm curved candelabra chandelier with crystal drops"
                    } else {
                        "Six-arm traditional curved iron and brass candelabra chandelier"
                    },
                    "chandelier,candelabra,crystal,dining,ceiling,lighting",
                    380. + arms as f64 * 85.,
                )
                .paint(&[
                    ("metal", if crystal { "metal-brass" } else { "metal-iron" }),
                    ("body", "ceramic-white"),
                ]),
                arms as f64 * 280.,
                0.,
                0.,
                h - 9.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", h, 14.0, 2.7, 0.28);
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[0.5, 3.0], [1.6, 5.0], [1.0, 9.0], [1.5, 12.0], [0.7, 14.2]],
                    12,
                );
                for i in 0..arms {
                    let a = TAU * i as f64 / arms as f64;
                    let (ca, sa) = (a.cos(), a.sin());
                    let arm = bend(
                        &[
                            at(1.1 * ca, 1.1 * sa, 6.2),
                            at(r * 0.65 * ca, r * 0.65 * sa, 3.8),
                            at(r * ca, r * sa, 7.6),
                        ],
                        2.5,
                    );
                    m.tube("metal", &arm, 0.22, 6);
                    candle_bulb(m, "metal", r * ca, r * sa, 7.6, 4.6);
                    if crystal {
                        crystal_drop(m, r * 0.92 * ca, r * 0.92 * sa, 7.2, 3.2, 0.5);
                    }
                }
                if crystal {
                    crystal_drop(m, 0., 0., 3.2, 3.2, 0.9);
                }
            });
        }
        "Caged Crystal CHANDELIERer" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "chandelier-cage-crystal",
                    "Open metal cage chandelier enclosing a tiered crystal drop core",
                    "chandelier,caged,crystal,lantern,ceiling,lighting",
                    680.,
                )
                .paint(&[("metal", "metal-bronze")]),
                1500.,
                0.,
                0.,
                15.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 26.0, 17.5, 2.7, 0.28);
                let top_ring: Vec<P3> = circle(0., 0., 7.0, 16)
                    .iter()
                    .map(|p| at(p[0], p[1], 16.5))
                    .collect();
                let mid_ring: Vec<P3> = circle(0., 0., 10.0, 16)
                    .iter()
                    .map(|p| at(p[0], p[1], 9.0))
                    .collect();
                let bot_ring: Vec<P3> = circle(0., 0., 6.0, 16)
                    .iter()
                    .map(|p| at(p[0], p[1], 2.0))
                    .collect();
                m.hoop("metal", &top_ring, 0.3, 6);
                m.hoop("metal", &mid_ring, 0.3, 6);
                m.hoop("metal", &bot_ring, 0.3, 6);
                for i in 0..6 {
                    let a = TAU * i as f64 / 6.0;
                    let (ca, sa) = (a.cos(), a.sin());
                    m.tube(
                        "metal",
                        &[
                            at(6.0 * ca, 6.0 * sa, 2.0),
                            at(10.0 * ca, 10.0 * sa, 9.0),
                            at(7.0 * ca, 7.0 * sa, 16.5),
                            at(1.0 * ca, 1.0 * sa, 17.5),
                        ],
                        0.22,
                        6,
                    );
                    crystal_drop(m, 4.2 * ca, 4.2 * sa, 13.5, 6.8, 0.65);
                }
                globe_light(m, "light", at(0., 0., 9.8), 2.5);
                crystal_drop(m, 0., 0., 7.2, 6.4, 0.9);
            });
        }
        "Cynara Chandelier" | "Rabs Viviana Chandelier" => {
            let viviana = name.contains("Viviana");
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "chandelier-tiered",
                    if viviana {
                        "Multi-tier draped brass ring chandelier with crystal drop accents"
                    } else {
                        "Sculptural tiered brass petal-ring chandelier"
                    },
                    "chandelier,tiered,brass,cynara,viviana,dining,ceiling,lighting",
                    720.,
                )
                .paint(&[("metal", "metal-brass")]),
                1500.,
                0.,
                0.,
                16.0,
            );
            c.add(it, |m| {
                let h = if viviana { 28.0 } else { 22.0 };
                canopy_stem(m, "metal", h, 14.4, 2.8, 0.32);
                for (r, z, th) in [(12.0, 12.0, 2.4), (9.2, 7.6, 2.4), (5.8, 3.4, 2.2)] {
                    drum_shade(m, "metal", "light", r, r * 0.96, z, z + th, 18);
                }
                if viviana {
                    for i in 0..8 {
                        let a = TAU * i as f64 / 8.0;
                        crystal_drop(m, 11.4 * a.cos(), 11.4 * a.sin(), 12.0, 3.2, 0.45);
                    }
                    crystal_drop(m, 0., 0., 3.6, 3.6, 0.85);
                }
            });
        }
        "Drum Shade Flush Chandelier" | "New Lamp with translucent shade" => {
            let flush = name.contains("Flush");
            let h = if flush { 10.5 } else { 24.0 };
            let r = if flush { 10.0 } else { 11.0 };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "chandelier-drum",
                    if flush {
                        "20-inch linen drum shade semi-flush chandelier with bottom diffuser"
                    } else {
                        "22-inch suspended translucent drum shade chandelier"
                    },
                    "drum shade,chandelier,translucent,flush,ceiling,lighting",
                    320.,
                )
                .paint(&[
                    ("metal", "metal-brass"),
                    (
                        "fabric",
                        if flush {
                            "fabric-linen"
                        } else {
                            "fabric-white"
                        },
                    ),
                ]),
                1200.,
                0.,
                0.,
                h - 3.5,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", h, 7.5, 2.8, 0.32);
                drum_shade(m, "fabric", "light", r, r * 0.96, 0.5, 7.5, 20);
                m.lathe("metal", [0., 0.], &[[0.55, 0.0], [0.55, 0.65]], 10);
            });
        }
        "GAVIN CHANDELIER" | "Rabs Cora Chandelier" => {
            let cora = name.contains("Cora");
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "chandelier-ring",
                    if cora {
                        "32-inch contemporary brushed-brass ring chandelier with six milk-glass globes"
                    } else {
                        "30-inch architectural ring chandelier with six frosted cylinder shades"
                    },
                    "chandelier,modern,ring,gavin,cora,brass,ceiling,lighting",
                    640.,
                )
                .paint(&[("metal", "metal-brass")]),
                1750.,
                0.,
                0.,
                18.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 26.0, 5.5, 2.8, 0.35);
                let ring_r = if cora { 14.0 } else { 13.0 };
                let ring: Vec<P3> = circle(0., 0., ring_r, 24)
                    .iter()
                    .map(|p| at(p[0], p[1], 5.5))
                    .collect();
                m.hoop("metal", &ring, 0.42, 8);
                for i in 0..3 {
                    let a = TAU * i as f64 / 3.0;
                    m.rod(
                        "metal",
                        at(0., 0., 5.5),
                        at(ring_r * a.cos(), ring_r * a.sin(), 5.5),
                        0.25,
                    );
                }
                for i in 0..6 {
                    let a = TAU * i as f64 / 6.0;
                    let (x, y) = (ring_r * a.cos(), ring_r * a.sin());
                    if cora {
                        globe_light(m, "light", at(x, y, 8.2), 2.2);
                    } else {
                        m.lathe("light", [x, y], &[[1.35, 5.9], [1.35, 11.4]], 12);
                    }
                }
            });
        }
        "Grand Lotus Oval Gold" | "Rousseau Large Oval Chandelier" => {
            let lotus = name.contains("Lotus");
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "chandelier-oval",
                    if lotus {
                        "40-inch oval gold statement chandelier with tiered lotus rings"
                    } else {
                        "44-inch minimalist oval brass chandelier with radial frosted glass rods"
                    },
                    "chandelier,oval,gold,brass,dining,linear,ceiling,lighting",
                    980.,
                )
                .paint(&[("metal", if lotus { "metal-gold" } else { "metal-brass" })]),
                2000.,
                0.,
                0.,
                16.0,
            );
            c.add(it, |m| {
                let h = 24.0;
                m.block("metal", [-10.0, 10.0], [-2.2, 2.2], [h - 0.8, h]);
                for x in [-8.0, 8.0] {
                    m.rod("metal", at(x, 0., 8.0), at(x, 0., h - 0.6), 0.25);
                }
                let (rx, ry) = if lotus { (20.0, 10.0) } else { (22.0, 9.0) };
                let path: Vec<P3> = (0..24)
                    .map(|i| {
                        let a = TAU * i as f64 / 24.0;
                        at(rx * a.cos(), ry * a.sin(), 6.5)
                    })
                    .collect();
                m.hoop("metal", &path, if lotus { 0.85 } else { 0.45 }, 8);
                if lotus {
                    let inner: Vec<P3> = (0..20)
                        .map(|i| {
                            let a = TAU * i as f64 / 20.0;
                            at(rx * 0.72 * a.cos(), ry * 0.72 * a.sin(), 3.2)
                        })
                        .collect();
                    m.hoop("metal", &inner, 0.75, 8);
                    for x in [-10.0, 0.0, 10.0] {
                        globe_light(m, "light", at(x, 0., 6.0), 2.4);
                    }
                } else {
                    for i in 0..8 {
                        let a = TAU * i as f64 / 8.0;
                        let (ca, sa) = (a.cos(), a.sin());
                        m.rod(
                            "light",
                            at((rx - 1.5) * ca, (ry - 1.0) * sa, 6.5),
                            at((rx + 3.0) * ca, (ry + 3.0) * sa, 6.5),
                            0.55,
                        );
                    }
                }
            });
        }
        "Rabs Alta Brass Dome Light" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "chandelier-dome",
                    "22-inch wide spun-brass architectural dome chandelier",
                    "dome light,brass,alta,chandelier,pendant,ceiling,lighting",
                    460.,
                )
                .paint(&[("metal", "metal-brass")]),
                1200.,
                0.,
                0.,
                21.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 26.0, 10.5, 2.8, 0.38);
                dome_shade(m, "metal", "light", 11.0, 0.0, 10.6, 20);
            });
        }
        "Rabs Anover Visual Comfort Fixture" | "Rabs Large Farmhouse Entry Light" => {
            let large = name.contains("Large");
            let s = if large { 12.0 } else { 9.0 };
            let h = if large { 36.0 } else { 28.0 };
            let cage_top = if large { 24.0 } else { 18.0 };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "foyer-lantern",
                    if large {
                        "24-inch tall black-iron open farmhouse foyer lantern chandelier"
                    } else {
                        "18-inch architectural brass cage foyer lantern chandelier"
                    },
                    "lantern,foyer,entry light,chandelier,farmhouse,visual comfort,ceiling",
                    if large { 680. } else { 540. },
                )
                .paint(&[
                    ("metal", if large { "metal-iron" } else { "metal-brass" }),
                    ("body", "ceramic-white"),
                ]),
                1600.,
                0.,
                0.,
                h - 10.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", h, cage_top + 3.0, 2.8, 0.3);
                for z in [0.0, cage_top] {
                    m.block("metal", [-s, s], [-s, -s + 0.65], [z, z + 0.65]);
                    m.block("metal", [-s, s], [s - 0.65, s], [z, z + 0.65]);
                    m.block("metal", [-s, -s + 0.65], [-s, s], [z, z + 0.65]);
                    m.block("metal", [s - 0.65, s], [-s, s], [z, z + 0.65]);
                }
                for (x, y) in [
                    (-s + 0.3, -s + 0.3),
                    (s - 0.3, -s + 0.3),
                    (-s + 0.3, s - 0.3),
                    (s - 0.3, s - 0.3),
                ] {
                    m.rod("metal", at(x, y, 0.3), at(x, y, cage_top + 0.3), 0.3);
                    m.rod(
                        "metal",
                        at(x, y, cage_top + 0.3),
                        at(0., 0., cage_top + 3.2),
                        0.25,
                    );
                }
                for (x, y) in [(-3.4, -3.4), (3.4, -3.4), (-3.4, 3.4), (3.4, 3.4)] {
                    candle_bulb(m, "metal", x, y, 4.5, 5.2);
                }
            });
        }
        "Rabs Custom Industrial Design Linear Pendant" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "chandelier-industrial",
                    "48-inch industrial black-iron linear truss island pendant with four lights",
                    "linear pendant,industrial,island light,chandelier,black iron,ceiling",
                    580.,
                )
                .paint(&[("metal", "metal-iron")]),
                1800.,
                0.,
                0.,
                22.0,
            );
            c.add(it, |m| {
                m.block("metal", [-12.0, 12.0], [-2.2, 2.2], [27.2, 28.0]);
                for x in [-10.0, 10.0] {
                    m.rod("metal", at(x, 0., 10.0), at(x, 0., 27.4), 0.32);
                }
                m.block("metal", [-24.0, 24.0], [-1.2, 1.2], [9.2, 10.4]);
                for x in [-18.0, -6.0, 6.0, 18.0] {
                    m.place(at(x, 0., 0.), 0., |m| {
                        cone_shade(m, "metal", "light", 4.6, 1.4, 2.0, 9.2, 14);
                    });
                }
            });
        }
        "Woody CHANDELIER" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "chandelier-wagon",
                    "30-inch rustic wood-and-iron wagon-wheel chandelier with six candle lights",
                    "chandelier,wood,wagon wheel,rustic,farmhouse,ceiling,lighting",
                    620.,
                )
                .paint(&[
                    ("wood", "wood-oak"),
                    ("metal", "metal-iron"),
                    ("body", "ceramic-white"),
                ]),
                1600.,
                0.,
                0.,
                20.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 28.0, 14.0, 2.8, 0.32);
                let ring: Vec<P3> = circle(0., 0., 14.2, 20)
                    .iter()
                    .map(|p| at(p[0], p[1], 4.5))
                    .collect();
                m.hoop("wood", &ring, 1.15, 8);
                for i in 0..6 {
                    let a = TAU * i as f64 / 6.0;
                    let (ca, sa) = (a.cos(), a.sin());
                    m.rod(
                        "metal",
                        at(0., 0., 14.2),
                        at(14.2 * ca, 14.2 * sa, 5.2),
                        0.2,
                    );
                    candle_bulb(m, "metal", 14.2 * ca, 14.2 * sa, 5.6, 4.8);
                }
            });
        }
        _ => return false,
    }
    true
}

// 13. Pendants & Pendant Parts

fn add_pendant(c: &mut Catalog<'_>, row: Row, name: &str) -> bool {
    match name {
        "Ceiling Pendant Drop and Canopy" => {
            let it = elec(
                row,
                "Lighting/Ceiling",
                "electrical",
                "Lighting",
                "pendant-part",
                "Ceiling pendant canopy plate, downrod drop stem, and lamp socket collar",
                "pendant,canopy,drop,downrod,lighting part,ceiling",
                45.,
            )
            .ceiling()
            .paint(&[("metal", "metal-black")]);
            c.add(it, |m| {
                canopy_stem(m, "metal", 24.0, 2.6, 2.75, 0.32);
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[1.15, 0.0], [1.15, 2.7], [0.6, 3.0]],
                    14,
                );
            });
        }
        "Rabs Folded Shade" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-folded",
                    "Faceted pleated origami-style folded pendant lamp shade",
                    "folded shade,pleated,pendant,shade,origami,ceiling,lighting",
                    165.,
                )
                .paint(&[("body", "paint-white"), ("metal", "metal-brass")]),
                650.,
                0.,
                0.,
                17.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 22.0, 9.2, 2.5, 0.2);
                // 12-faceted folded cone profile
                cone_shade(m, "body", "light", 7.2, 2.0, 0.0, 9.2, 12);
            });
        }
        "182-Rabs Half Bowl Pendant" | "GRAHAMS PENDANT LIGHT" | "Rabs Coco Pendant Light" => {
            let coco = name.contains("Coco");
            let graham = name.contains("GRAHAMS");
            let r = if coco { 7.5 } else { 7.0 };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-dome",
                    if coco {
                        "15-inch sculpted cream half-dome pendant light"
                    } else if graham {
                        "14-inch industrial matte-black dome pendant with brass collar"
                    } else {
                        "14-inch spun-metal hemispherical half-bowl pendant light"
                    },
                    "pendant,bowl,dome,island light,ceiling,lighting",
                    210.,
                )
                .paint(&[
                    (
                        "metal",
                        if graham {
                            "metal-black"
                        } else {
                            "metal-brushed"
                        },
                    ),
                    ("body", if coco { "paint-cream" } else { "metal-black" }),
                    ("brass", "metal-brass"),
                ]),
                800.,
                0.,
                0.,
                25.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, 8.2, 2.6, 0.24);
                m.lathe("brass", [0., 0.], &[[1.5, 7.6], [1.5, 9.2]], 14);
                dome_shade(m, "body", "light", r, 0.0, 8.0, 18);
            });
        }
        "Anders Pendant" | "Neo Pendant" | "Rabs Sculptural Cone Pendant" => {
            let tall = name.contains("Sculptural");
            let anders = name.contains("Anders");
            let sh_h = if tall { 13.5 } else { 9.5 };
            let r_bot = if anders { 6.2 } else { 5.8 };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-cone",
                    if anders {
                        "Scandinavian tapered metal cone pendant with wood top cap"
                    } else if tall {
                        "Tall sculptural flared matte cone pendant light"
                    } else {
                        "Minimalist tapered matte-black cone pendant with brass accent"
                    },
                    "pendant,cone,modern,island,kitchen,ceiling,lighting",
                    195.,
                )
                .paint(&[
                    (
                        "metal",
                        if anders {
                            "metal-brushed"
                        } else {
                            "metal-black"
                        },
                    ),
                    (
                        "wood",
                        if anders {
                            "wood-white-oak"
                        } else {
                            "metal-brass"
                        },
                    ),
                ]),
                750.,
                0.,
                0.,
                27.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 32.0, sh_h + 1.5, 2.5, 0.2);
                m.lathe("wood", [0., 0.], &[[1.4, sh_h], [1.1, sh_h + 1.8]], 14);
                cone_shade(m, "metal", "light", r_bot, 1.4, 0.0, sh_h, 18);
            });
        }
        "Barn Pendant" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-barn",
                    "16-inch industrial warehouse flared barn dome pendant",
                    "barn pendant,warehouse,industrial,farmhouse,kitchen,ceiling,light",
                    185.,
                )
                .paint(&[("metal", "metal-black")]),
                900.,
                0.,
                0.,
                27.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 32.0, 9.5, 2.7, 0.3);
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[
                        [1.2, 9.2],
                        [1.8, 5.2],
                        [6.8, 2.0],
                        [7.5, 0.0],
                        [8.0, 0.0],
                        [7.2, 2.2],
                        [3.6, 5.4],
                        [2.0, 8.8],
                        [1.4, 9.8],
                    ],
                    18,
                );
                globe_light(m, "light", at(0., 0., 2.2), 1.9);
            });
        }
        "Caprice Pendant"
        | "Quorum International Wide Mini Pendant"
        | "Rabs Wabanaki 1-Light Mini Pendant" => {
            let wide = name.contains("Wide");
            let mini = name.contains("Wabanaki");
            let r = if mini {
                3.3
            } else if wide {
                4.6
            } else {
                6.4
            };
            let sh_h = if mini {
                7.5
            } else if wide {
                6.0
            } else {
                8.5
            };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-bell",
                    "Flared bell-glass pendant light on slender ceiling downrod",
                    "pendant,mini pendant,bell,glass,island,kitchen,ceiling,light",
                    165.,
                )
                .paint(&[(
                    "metal",
                    if mini {
                        "metal-bronze"
                    } else if wide {
                        "metal-chrome"
                    } else {
                        "metal-brass"
                    },
                )]),
                650.,
                0.,
                0.,
                26.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, sh_h + 1.0, 2.5, 0.22);
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[1.6, sh_h - 0.2], [1.2, sh_h + 1.2]],
                    14,
                );
                cone_shade(m, "glass", "light", r, 1.5, 0.0, sh_h, 16);
            });
        }
        "Eliot Pendant Chandelier" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-chandelier",
                    "20-inch open circular geometric pendant chandelier with three candle lights",
                    "pendant chandelier,eliot,geometric,dining,ceiling,lighting",
                    480.,
                )
                .paint(&[("metal", "metal-brass"), ("body", "ceramic-white")]),
                1250.,
                0.,
                0.,
                22.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, 14.5, 2.8, 0.3);
                for (r, z) in [(9.8, 2.5), (10.2, 8.0), (8.2, 13.5)] {
                    let ring: Vec<P3> = circle(0., 0., r, 20)
                        .iter()
                        .map(|p| at(p[0], p[1], z))
                        .collect();
                    m.hoop("metal", &ring, 0.32, 6);
                }
                for i in 0..3 {
                    let a = TAU * i as f64 / 3.0;
                    let (ca, sa) = (a.cos(), a.sin());
                    m.rod(
                        "metal",
                        at(9.8 * ca, 9.8 * sa, 2.5),
                        at(8.2 * ca, 8.2 * sa, 13.5),
                        0.22,
                    );
                    candle_bulb(m, "metal", 4.2 * ca, 4.2 * sa, 4.5, 4.8);
                }
            });
        }
        "FLOS LC3" | "Rabs Sculptural Metal Pendant" => {
            let flos = name.starts_with("FLOS");
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-architectural",
                    if flos {
                        "Modernist Italian nested spun-metal architectural pendant"
                    } else {
                        "Layered stacked spun-metal sculptural disc pendant"
                    },
                    "pendant,modern,flos,architectural,layered,metal,ceiling,lighting",
                    420.,
                )
                .paint(&[(
                    "metal",
                    if flos {
                        "metal-aluminum"
                    } else {
                        "metal-brass"
                    },
                )]),
                950.,
                0.,
                0.,
                26.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 32.0, 9.0, 2.6, 0.22);
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[8.0, 2.4], [7.6, 3.0], [2.4, 8.8], [1.6, 9.2]],
                    20,
                );
                m.lathe("metal", [0., 0.], &[[5.4, 0.4], [5.0, 1.0], [3.6, 2.8]], 18);
                globe_light(m, "light", at(0., 0., 3.2), 2.4);
            });
        }
        "Glass Jar Pendant 01" | "Glass Jar Pendant 03" => {
            let wide = name.ends_with("03");
            let r = if wide { 4.7 } else { 3.5 };
            let sh_h = if wide { 10.5 } else { 8.8 };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-jar",
                    if wide {
                        "Wide apothecary blown glass jar pendant with exposed Edison bulb"
                    } else {
                        "Cylindrical clear glass jar pendant with bronze cap and Edison bulb"
                    },
                    "glass jar,pendant,apothecary,edison,kitchen,island,ceiling,light",
                    155.,
                )
                .paint(&[("metal", "metal-bronze"), ("light", "light-bulb")]),
                650.,
                0.,
                0.,
                25.5,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, sh_h + 1.0, 2.5, 0.2);
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[2.0, sh_h - 0.3], [2.0, sh_h + 1.1]],
                    16,
                );
                m.lathe(
                    "glass",
                    [0., 0.],
                    &[[r * 0.85, 0.0], [r, 1.2], [r, sh_h * 0.72], [2.0, sh_h]],
                    16,
                );
                m.lathe(
                    "light",
                    [0., 0.],
                    &[[0.85, 3.2], [1.15, 5.2], [0.6, 6.8]],
                    12,
                );
            });
        }
        "Luna Pendant Light" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-globe",
                    "12-inch opal white glass moon-globe pendant on slender brass stem",
                    "globe pendant,luna,opal glass,sphere,modern,ceiling,lighting",
                    245.,
                )
                .paint(&[("metal", "metal-brass")]),
                900.,
                0.,
                0.,
                24.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, 12.2, 2.6, 0.28);
                m.lathe("metal", [0., 0.], &[[1.6, 11.4], [1.2, 13.0]], 14);
                globe_light(m, "light", at(0., 0., 6.0), 6.0);
            });
        }
        "Mid-Century Modern Wood Drum Pendant Light" | "Rabs Mahalo Pendent" | "Robins Light" => {
            let wood = name.contains("Wood") || name.contains("Mahalo");
            let r = if name.contains("Wood") { 8.0 } else { 7.2 };
            let mut it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-drum",
                    if wood {
                        "Mid-century wood-toned drum pendant light with frosted bottom diffuser"
                    } else {
                        "14-inch tapered cream fabric drum pendant light with brass stem"
                    },
                    "drum pendant,wood,mid century,fabric,dining,ceiling,lighting",
                    265.,
                )
                .paint(&[("metal", "metal-brass")]),
                950.,
                0.,
                0.,
                24.0,
            );
            if wood {
                it = it.paint(&[(
                    "wood",
                    if name.contains("Mahalo") {
                        "wood-teak"
                    } else {
                        "wood-walnut"
                    },
                )]);
            } else {
                it = it.paint(&[("fabric", "fabric-cream")]);
            }
            c.add(it, |m| {
                canopy_stem(m, "metal", 28.0, 8.2, 2.6, 0.28);
                if wood {
                    drum_shade(m, "wood", "light", r, r * 0.92, 0.0, 8.2, 20);
                } else {
                    drum_shade(m, "fabric", "light", r, r * 0.85, 0.0, 8.6, 20);
                }
            });
        }
        "MINER PENDANT" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-miner",
                    "Industrial iron-cage miner pendant light with heavy cast top and glass guard",
                    "miner pendant,industrial,cage,iron,loft,ceiling,lighting",
                    235.,
                )
                .paint(&[("metal", "metal-iron"), ("light", "light-bulb")]),
                750.,
                0.,
                0.,
                24.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, 10.6, 2.7, 0.34);
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[4.6, 7.6], [4.6, 8.4], [2.4, 10.8]],
                    16,
                );
                m.lathe("glass", [0., 0.], &[[3.2, 1.4], [3.2, 7.8]], 14);
                m.lathe("light", [0., 0.], &[[1.2, 3.0], [1.4, 5.2], [0.8, 6.6]], 12);
                let bot: Vec<P3> = circle(0., 0., 3.8, 16)
                    .iter()
                    .map(|p| at(p[0], p[1], 0.8))
                    .collect();
                m.hoop("metal", &bot, 0.25, 6);
                for i in 0..4 {
                    let a = TAU * i as f64 / 4.0;
                    m.rod(
                        "metal",
                        at(3.8 * a.cos(), 3.8 * a.sin(), 0.8),
                        at(4.4 * a.cos(), 4.4 * a.sin(), 8.0),
                        0.2,
                    );
                }
            });
        }
        "Noguchi Akari Pendant" | "Rabs Nelso Saucer Pendant" => {
            let saucer = name.contains("Saucer");
            let r = if saucer { 11.2 } else { 9.0 };
            let sh_h = if saucer { 9.0 } else { 15.0 };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-lantern",
                    if saucer {
                        "22-inch wide ribbed mid-century bubble saucer pendant light"
                    } else {
                        "18-inch ribbed rice-paper Akari organic lantern pendant light"
                    },
                    "pendant,akari,noguchi,nelson,saucer,paper lantern,mid century,ceiling",
                    340.,
                )
                .paint(&[("metal", "metal-black")]),
                1100.,
                0.,
                0.,
                24.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, sh_h, 2.5, 0.18);
                let q: Vec<P2> = (0..=8)
                    .map(|i| {
                        let a = PI * i as f64 / 8.0;
                        [(r * a.sin()).max(2.2), sh_h * 0.5 - sh_h * 0.5 * a.cos()]
                    })
                    .collect();
                m.lathe("light", [0., 0.], &q, 20);
                m.lathe("metal", [0., 0.], &[[2.6, 0.0], [2.6, 0.45]], 16);
                m.lathe("metal", [0., 0.], &[[2.6, sh_h - 0.45], [2.6, sh_h]], 16);
            });
        }
        "Pendant Light TBD" | "Rabs Pendant" => {
            let cyl = name == "Rabs Pendant";
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-standard",
                    "Transitional kitchen island pendant light on ceiling drop stem",
                    "pendant,island,kitchen,ceiling,light,lighting",
                    145.,
                )
                .paint(&[("metal", "metal-brushed")]),
                750.,
                0.,
                0.,
                26.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, 9.0, 2.5, 0.24);
                if cyl {
                    m.lathe("metal", [0., 0.], &[[2.2, 8.4], [2.2, 9.4]], 14);
                    m.lathe("light", [0., 0.], &[[3.8, 0.0], [3.8, 8.5]], 16);
                } else {
                    cone_shade(m, "glass", "light", 5.0, 1.8, 0.0, 9.0, 16);
                }
            });
        }
        "Rabs - Christie Rise -Fall Pendant" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-pulley",
                    "Adjustable counterweight rise-and-fall pulley dome pendant light",
                    "rise and fall,pulley,counterweight,pendant,dining,ceiling,lighting",
                    285.,
                )
                .paint(&[("metal", "metal-brass"), ("body", "ceramic-white")]),
                850.,
                0.,
                0.,
                27.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 34.0, 8.0, 2.8, 0.16);
                // Counterweight ceramic weight halfway up the cord
                m.lathe(
                    "body",
                    [0., 0.],
                    &[[1.6, 17.5], [1.9, 19.5], [1.6, 21.5]],
                    14,
                );
                dome_shade(m, "metal", "light", 7.0, 0.0, 8.2, 18);
            });
        }
        "Rabs Arc Pendant Light" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-arc",
                    "36-inch curved architectural linear LED arc pendant light",
                    "arc pendant,linear,curved,modern,led,dining,ceiling,lighting",
                    390.,
                )
                .paint(&[("metal", "metal-black")]),
                1400.,
                0.,
                0.,
                24.0,
            );
            c.add(it, |m| {
                m.block("metal", [-8.0, 8.0], [-2.0, 2.0], [27.2, 28.0]);
                for x in [-11.0, 11.0] {
                    m.rod("metal", at(x, 0., 5.2), at(x * 0.65, 0., 27.4), 0.12);
                }
                let arc: Vec<P3> = (0..=10)
                    .map(|i| {
                        let t = -1.0 + 2.0 * i as f64 / 10.0;
                        at(t * 18.0, 0.0, 2.2 + t * t * 5.2)
                    })
                    .collect();
                m.tube("metal", &arc, 0.85, 10);
                let larc: Vec<P3> = arc.iter().map(|p| at(p[0], p[1], p[2] - 0.65)).collect();
                m.tube("light", &larc, 0.45, 8);
            });
        }
        "Rabs Bezel Frosted-1 Pendant Light"
        | "Rabs Bezel Frosted-2 Pendant Light"
        | "Rabs Bezel Perforated-1 Pendant Light"
        | "Rabs Bezel Perforated-2 Pendant Light" => {
            let perf = name.contains("Perforated");
            let v2 = name.contains("-2");
            let r = if v2 { 4.2 } else { 3.0 };
            let sh_h = if v2 { 11.5 } else { 10.0 };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-bezel",
                    if perf {
                        "Cylindrical perforated-metal bezel pendant with warm frosted inner core"
                    } else {
                        "Cylindrical frosted-glass pendant with machined metal bezel rings"
                    },
                    "bezel,pendant,frosted,perforated,cylinder,modern,ceiling,lighting",
                    if v2 { 235. } else { 195. },
                )
                .paint(&[(
                    "metal",
                    if perf && !v2 {
                        "metal-black"
                    } else {
                        "metal-brass"
                    },
                )]),
                if v2 { 850. } else { 650. },
                0.,
                0.,
                25.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, sh_h + 0.5, 2.5, 0.22);
                m.lathe("light", [0., 0.], &[[r * 0.86, 0.0], [r * 0.86, sh_h]], 16);
                m.lathe("metal", [0., 0.], &[[r, sh_h - 1.2], [r, sh_h + 0.5]], 16);
                if v2 || perf {
                    m.lathe("metal", [0., 0.], &[[r, 0.4], [r, 1.6]], 16);
                }
                if perf {
                    for i in 0..8 {
                        let a = TAU * i as f64 / 8.0;
                        m.rod(
                            "metal",
                            at(r * a.cos(), r * a.sin(), 1.2),
                            at(r * a.cos(), r * a.sin(), sh_h - 0.8),
                            0.16,
                        );
                    }
                }
            });
        }
        "Rabs Dining Room Chelton Light" | "Rabs Swag Dining Room Chelton Light" => {
            let swag = name.contains("Swag");
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-chelton",
                    if swag {
                        "38-inch three-light dining linear pendant with draped swag cord hook"
                    } else {
                        "38-inch three-light linear dining pendant with glass bell shades"
                    },
                    "dining light,chelton,linear pendant,3 light,swag,ceiling,lighting",
                    440.,
                )
                .paint(&[("metal", "metal-black")]),
                1450.,
                0.,
                0.,
                25.0,
            );
            c.add(it, |m| {
                m.block("metal", [-8.0, 8.0], [-2.0, 2.0], [29.2, 30.0]);
                for x in [-6.5, 6.5] {
                    m.rod("metal", at(x, 0., 10.0), at(x, 0., 29.4), 0.26);
                }
                if swag {
                    let cord = bend(
                        &[at(6.5, 0., 29.2), at(15.0, 0., 22.0), at(22.0, 0., 29.5)],
                        5.0,
                    );
                    m.tube("metal", &cord, 0.16, 6);
                    m.lathe("metal", [22.0, 0.], &[[1.2, 30.0], [1.2, 29.2]], 10);
                }
                m.block("metal", [-19.0, 19.0], [-0.8, 0.8], [9.4, 10.4]);
                for x in [-14.0, 0.0, 14.0] {
                    m.place(at(x, 0., 0.), 0., |m| {
                        cone_shade(m, "glass", "light", 4.5, 1.6, 1.5, 9.4, 14);
                    });
                }
            });
        }
        "Rabs Drop Pendant" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-drop",
                    "Blown-glass teardrop pendant light on slender cord",
                    "drop pendant,teardrop,glass,pendant,island,ceiling,lighting",
                    175.,
                )
                .paint(&[("metal", "metal-brushed")]),
                650.,
                0.,
                0.,
                25.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, 10.2, 2.4, 0.16);
                m.lathe(
                    "light",
                    [0., 0.],
                    &[[1.8, 0.0], [4.0, 2.2], [4.0, 5.2], [2.4, 8.6], [1.1, 10.4]],
                    16,
                );
            });
        }
        "Rabs Henry Light" | "Rabs Henry Light Painted" | "Rabs Henry Light-Frosted" => {
            let painted = name.contains("Painted");
            let frosted = name.contains("Frosted");
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-henry",
                    if frosted {
                        "13-inch frosted opal-glass flared pendant with brushed collar"
                    } else if painted {
                        "13-inch painted matte-white flared dome pendant with brass neck"
                    } else {
                        "13-inch industrial spun-metal flared dome pendant with perforated collar"
                    },
                    "henry light,pendant,dome,kitchen,island,frosted,painted,ceiling",
                    215.,
                )
                .paint(&[
                    (
                        "metal",
                        if frosted {
                            "metal-brushed"
                        } else {
                            "metal-brass"
                        },
                    ),
                    (
                        "body",
                        if frosted {
                            "glass-frosted"
                        } else if painted {
                            "paint-white"
                        } else {
                            "metal-black"
                        },
                    ),
                ]),
                800.,
                0.,
                0.,
                26.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, 9.6, 2.6, 0.24);
                m.lathe("metal", [0., 0.], &[[1.7, 7.6], [1.7, 9.8]], 14);
                cone_shade(m, "body", "light", 6.5, 1.8, 0.0, 7.8, 18);
            });
        }
        "Rabs Hoop Bowl Pendant" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-hoop",
                    "16-inch bowl pendant suspended inside a vertical circular brass hoop",
                    "hoop pendant,bowl,brass,modern,sculptural,ceiling,lighting",
                    295.,
                )
                .paint(&[("metal", "metal-brass")]),
                850.,
                0.,
                0.,
                23.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, 16.0, 2.6, 0.25);
                let hoop: Vec<P3> = (0..24)
                    .map(|i| {
                        let a = TAU * i as f64 / 24.0;
                        at(8.0 * a.cos(), 0.0, 8.0 + 8.0 * a.sin())
                    })
                    .collect();
                m.hoop("metal", &hoop, 0.34, 8);
                dome_shade(m, "metal", "light", 6.2, 4.5, 5.2, 16);
            });
        }
        "Rabs Pool Table Light" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pool-table-light",
                    "48-inch three-shade billiard and pool table pendant light bar",
                    "pool table light,billiard,game room,3 light,linear,pendant,ceiling",
                    420.,
                )
                .paint(&[("metal", "metal-brass"), ("body", "paint-forest")]),
                1650.,
                0.,
                0.,
                25.0,
            );
            c.add(it, |m| {
                m.block("metal", [-12.0, 12.0], [-2.2, 2.2], [29.2, 30.0]);
                for x in [-10.0, 10.0] {
                    m.rod("metal", at(x, 0., 10.0), at(x, 0., 29.4), 0.28);
                }
                m.rod("metal", at(-18.0, 0., 9.8), at(18.0, 0., 9.8), 0.52);
                for x in [-16.0, 0.0, 16.0] {
                    m.place(at(x, 0., 0.), 0., |m| {
                        cone_shade(m, "body", "light", 6.8, 1.8, 1.5, 9.6, 16);
                    });
                }
            });
        }
        "Rabs Sculptural Geo Pendant" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-geo",
                    "14-inch faceted octagonal geometric wireframe pendant with central opal globe",
                    "geometric,wireframe,sculptural,pendant,modern,ceiling,lighting",
                    285.,
                )
                .paint(&[("metal", "metal-brass")]),
                850.,
                0.,
                0.,
                23.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, 13.8, 2.6, 0.24);
                let mid: Vec<P3> = circle(0., 0., 7.0, 8)
                    .iter()
                    .map(|p| at(p[0], p[1], 7.0))
                    .collect();
                m.hoop("metal", &mid, 0.26, 6);
                for i in 0..8 {
                    let a = TAU * i as f64 / 8.0;
                    let (ca, sa) = (a.cos(), a.sin());
                    m.rod("metal", at(7.0 * ca, 7.0 * sa, 7.0), at(0., 0., 13.8), 0.2);
                    m.rod("metal", at(7.0 * ca, 7.0 * sa, 7.0), at(0., 0., 0.2), 0.2);
                }
                globe_light(m, "light", at(0., 0., 7.0), 3.0);
            });
        }
        "Rabs Sculptural Pebble Pendant" | "Rabs Sculptural Pendant" => {
            let pebble = name.contains("Pebble");
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-sculptural",
                    if pebble {
                        "15-inch organic flattened frosted-glass pebble pendant light"
                    } else {
                        "12-inch hourglass sculptural double-cone modern pendant light"
                    },
                    "sculptural,pebble,pendant,modern,organic,ceiling,lighting",
                    295.,
                )
                .paint(&[("metal", "metal-black")]),
                850.,
                0.,
                0.,
                24.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, 10.0, 2.5, 0.2);
                if pebble {
                    m.lathe(
                        "light",
                        [0., 0.],
                        &[[3.2, 0.0], [7.2, 1.8], [7.5, 4.4], [5.4, 7.2], [1.8, 8.2]],
                        18,
                    );
                } else {
                    cone_shade(m, "metal", "light", 5.8, 1.8, 0.0, 5.4, 16);
                    m.lathe(
                        "metal",
                        [0., 0.],
                        &[[1.8, 5.2], [5.0, 10.2], [4.6, 10.2], [1.6, 5.6]],
                        16,
                    );
                }
            });
        }
        "Rabs Short Drum Pendant-Finned" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-finned",
                    "16-inch low-profile drum pendant with vertical architectural radial fins",
                    "drum pendant,finned,short drum,architectural,modern,ceiling,lighting",
                    295.,
                )
                .paint(&[("wood", "wood-walnut"), ("metal", "metal-black")]),
                950.,
                0.,
                0.,
                24.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 28.0, 7.2, 2.6, 0.24);
                drum_shade(m, "metal", "light", 7.2, 7.2, 0.4, 7.2, 18);
                for i in 0..12 {
                    let a = TAU * i as f64 / 12.0;
                    m.place(at(0., 0., 0.), a, |m| {
                        m.block("wood", [7.1, 8.3], [-0.25, 0.25], [0.0, 7.4]);
                    });
                }
            });
        }
        "Simple Pendant" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-simple",
                    "Minimalist single exposed-bulb cord pendant light",
                    "simple pendant,cord pendant,minimalist,bulb,ceiling,lighting",
                    75.,
                )
                .paint(&[("metal", "metal-black"), ("light", "light-bulb")]),
                700.,
                0.,
                0.,
                27.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, 6.4, 2.4, 0.14);
                m.lathe("metal", [0., 0.], &[[1.15, 3.8], [1.15, 6.5]], 12);
                m.lathe(
                    "light",
                    [0., 0.],
                    &[[1.1, 3.8], [1.9, 1.8], [1.4, 0.3], [0.4, 0.0]],
                    14,
                );
            });
        }
        "Thell Douple Pendant" | "Urban Electric Double Arm Pendant" => {
            let urban = name.contains("Urban");
            let span = if urban { 14.0 } else { 10.5 };
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-double",
                    if urban {
                        "30-inch architectural twin-arm brass bar pendant with dual conical shades"
                    } else {
                        "22-inch twin double-shade linear pendant light"
                    },
                    "double pendant,twin,two light,island,bar,ceiling,lighting",
                    460.,
                )
                .paint(&[("metal", if urban { "metal-brass" } else { "metal-black" })]),
                1300.,
                0.,
                0.,
                25.0,
            );
            c.add(it, |m| {
                if urban {
                    canopy_stem(m, "metal", 30.0, 10.2, 2.8, 0.32);
                    m.rod("metal", at(-span, 0., 10.0), at(span, 0., 10.0), 0.35);
                } else {
                    m.block(
                        "metal",
                        [-span - 1.5, span + 1.5],
                        [-2.0, 2.0],
                        [29.2, 30.0],
                    );
                    for s in [-1., 1.] {
                        m.rod("metal", at(s * span, 0., 9.0), at(s * span, 0., 29.4), 0.2);
                    }
                }
                for s in [-1., 1.] {
                    m.place(at(s * span, 0., 0.), 0., |m| {
                        cone_shade(m, "metal", "light", 5.2, 1.6, 1.2, 9.6, 16);
                    });
                }
            });
        }
        "Visual Comfort Alabaster Pendant Decimated" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-alabaster",
                    "16-inch translucent alabaster stone bowl pendant suspended by three brass rods",
                    "alabaster,visual comfort,bowl pendant,stone,brass,ceiling,lighting",
                    680.,
                )
                .paint(&[("metal", "metal-brass")]),
                1100.,
                0.,
                0.,
                24.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, 18.0, 2.8, 0.3);
                m.lathe(
                    "light",
                    [0., 0.],
                    &[[2.4, 0.0], [6.8, 1.6], [8.0, 5.2], [7.2, 5.6], [2.4, 1.2]],
                    18,
                );
                let rim: Vec<P3> = circle(0., 0., 8.0, 18)
                    .iter()
                    .map(|p| at(p[0], p[1], 5.4))
                    .collect();
                m.hoop("metal", &rim, 0.32, 6);
                for i in 0..3 {
                    let a = TAU * i as f64 / 3.0;
                    m.rod(
                        "metal",
                        at(7.8 * a.cos(), 7.8 * a.sin(), 5.4),
                        at(0., 0., 18.0),
                        0.22,
                    );
                }
            });
        }
        "Visual Comfort Piatto Pendant" => {
            let it = ceiling_lamp(
                elec(
                    row,
                    "Lighting/Ceiling",
                    "electrical",
                    "Lighting",
                    "pendant-piatto",
                    "20-inch wide shallow flat-disc spun-metal pendant with glowing center globe",
                    "piatto,visual comfort,disc pendant,modern,ceiling,lighting",
                    490.,
                )
                .paint(&[("metal", "metal-brass")]),
                1000.,
                0.,
                0.,
                26.0,
            );
            c.add(it, |m| {
                canopy_stem(m, "metal", 30.0, 6.5, 2.6, 0.28);
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[10.2, 3.6], [10.2, 4.2], [4.5, 6.2], [1.6, 6.6]],
                    20,
                );
                globe_light(m, "light", at(0., 0., 2.8), 2.8);
            });
        }
        _ => return false,
    }
    true
}

// 14. Wall Sconces & Bathroom Vanity Lights

fn add_sconce(c: &mut Catalog<'_>, row: Row, name: &str, folder: &str) -> bool {
    let bath = folder.contains("Vanity");
    let elev = if name.contains("Vanity")
        || name.contains("VANITY")
        || name.contains("Sconce 3")
        || name.contains("Sconce 4")
    {
        76.0
    } else if bath {
        66.0
    } else {
        64.0
    };

    match name {
        "Globe" => {
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "sconce-globe",
                    "Minimalist opal glass sphere wall sconce on round brass backplate",
                    "globe,sconce,vanity,sphere,opal glass,wall,lighting",
                    135.,
                )
                .wall(elev)
                .paint(&[("metal", "metal-brass")]),
                600.,
                0.,
                4.2,
                3.25,
                7.2,
                6.5,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", 5.0, 5.0, 0.55, 0.75, true);
                m.disc("metal", at(0., 0.5, 3.25), at(0., 1.4, 3.25), 1.2);
                globe_light(m, "light", at(0., 4.0, 3.25), 3.2);
            });
        }
        "Large Modern Wall Pendant" => {
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "wall-pendant",
                    "Modern wall-mounted arched boom arm suspending a hanging dome shade",
                    "wall pendant,sconce,modern,boom arm,vanity,wall,lighting",
                    245.,
                )
                .wall(66.)
                .paint(&[("metal", "metal-black")]),
                750.,
                0.,
                7.5,
                5.5,
                11.5,
                20.0,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", 5.0, 5.0, 0.65, 11.0, true);
                let arm = bend(
                    &[
                        at(0., 0.5, 13.5),
                        at(0., 4.0, 19.6),
                        at(0., 7.5, 19.6),
                        at(0., 7.5, 10.5),
                    ],
                    2.5,
                );
                m.tube("metal", &arm, 0.26, 8);
                m.place(at(0., 7.5, 0.), 0., |m| {
                    cone_shade(m, "metal", "light", 4.0, 1.3, 2.0, 10.6, 16);
                });
            });
        }
        "Dillon Sconce 1" | "Dillon Sconce 2" | "Dillon Sconce 3" => {
            let v: u8 = if name.ends_with('3') {
                3
            } else if name.ends_with('2') {
                2
            } else {
                1
            };
            let (h, lumens) = match v {
                2 => (18.0, 850.),
                3 => (9.0, 950.),
                _ => (13.0, 600.),
            };
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "sconce-dillon",
                    match v {
                        2 => "Double-ended vertical frosted-tube architectural wall sconce",
                        3 => "Two-light horizontal frosted-cylinder vanity sconce",
                        _ => "Single frosted glass tube wall sconce on circular brass backplate",
                    },
                    "dillon,sconce,vanity,tube,frosted glass,brass,wall,lighting",
                    165. + v as f64 * 35.,
                )
                .wall(elev)
                .paint(&[("metal", "metal-brass")]),
                lumens,
                0.,
                3.8,
                h * 0.5,
                5.6,
                h,
            );
            c.add(it, |m| {
                if v == 3 {
                    wall_plate(m, "metal", 12.0, 4.6, 0.6, 2.2, false);
                    for x in [-4.0, 4.0] {
                        m.rod("metal", at(x, 0.5, 4.5), at(x, 3.8, 4.5), 0.25);
                        m.lathe("light", [x, 3.8], &[[1.4, 1.0], [1.4, 8.0]], 14);
                    }
                } else {
                    wall_plate(m, "metal", 4.8, 4.8, 0.6, h * 0.5 - 2.4, true);
                    m.rod("metal", at(0., 0.5, h * 0.5), at(0., 3.8, h * 0.5), 0.28);
                    m.lathe(
                        "metal",
                        [0., 3.8],
                        &[[1.55, h * 0.5 - 0.8], [1.55, h * 0.5 + 0.8]],
                        14,
                    );
                    if v == 2 {
                        m.lathe(
                            "light",
                            [0., 3.8],
                            &[[1.35, 0.4], [1.35, h * 0.5 - 0.7]],
                            14,
                        );
                        m.lathe(
                            "light",
                            [0., 3.8],
                            &[[1.35, h * 0.5 + 0.7], [1.35, h - 0.4]],
                            14,
                        );
                    } else {
                        m.lathe("light", [0., 3.8], &[[1.4, 2.0], [1.4, 12.2]], 14);
                    }
                }
            });
        }
        "Madison Sconce 1" | "Madison Sconce 2" | "Madison Sconce 3" | "Madison Sconce 4" => {
            let v: u8 = if name.ends_with('4') {
                4
            } else if name.ends_with('3') {
                3
            } else if name.ends_with('2') {
                2
            } else {
                1
            };
            let (h, lumens) = match v {
                4 => (10.5, 1350.),
                3 => (17.0, 700.),
                2 => (13.0, 950.),
                _ => (13.0, 600.),
            };
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "sconce-madison",
                    match v {
                        4 => "Three-light traditional shaded vanity sconce bar",
                        3 => "Tall slender column traditional wall sconce with tapered shade",
                        2 => "Twin-arm two-light traditional shaded wall sconce",
                        _ => "Traditional single-arm shaded wall sconce on oval backplate",
                    },
                    "madison,sconce,vanity,shade,traditional,wall,lighting",
                    155. + v as f64 * 45.,
                )
                .wall(elev)
                .paint(&[("metal", "metal-brushed"), ("fabric", "fabric-white")]),
                lumens,
                0.,
                4.6,
                h * 0.62,
                6.8,
                h,
            );
            c.add(it, |m| {
                let draw_head = |m: &mut Mesh, x: f64, z0: f64| {
                    m.rod("metal", at(x, 0.5, z0), at(x, 4.4, z0), 0.24);
                    m.rod("metal", at(x, 4.4, z0 - 0.8), at(x, 4.4, z0 + 2.2), 0.24);
                    m.place(at(x, 4.4, 0.), 0., |m| {
                        drum_shade(m, "fabric", "light", 2.3, 1.7, z0 + 1.4, z0 + 6.4, 14);
                    });
                };
                match v {
                    4 => {
                        wall_plate(m, "metal", 21.0, 4.4, 0.6, 2.2, false);
                        for x in [-8.0, 0.0, 8.0] {
                            draw_head(m, x, 3.8);
                        }
                    }
                    2 => {
                        wall_plate(m, "metal", 8.0, 5.2, 0.6, 2.6, false);
                        for x in [-3.4, 3.4] {
                            draw_head(m, x, 5.0);
                        }
                    }
                    3 => {
                        wall_plate(m, "metal", 4.6, 7.2, 0.6, 1.8, false);
                        m.rod("metal", at(0., 4.4, 1.0), at(0., 4.4, 9.6), 0.28);
                        draw_head(m, 0., 9.0);
                    }
                    _ => {
                        wall_plate(m, "metal", 4.6, 6.2, 0.6, 2.2, false);
                        draw_head(m, 0., 5.2);
                    }
                }
            });
        }
        "Murray Feiss Sconce 1" | "Murray Feiss Sconce 2" | "Murray Feiss Sconce 3" => {
            let n_lights: usize = if name.ends_with('3') {
                3
            } else if name.ends_with('2') {
                2
            } else {
                1
            };
            let w = match n_lights {
                3 => 22.0,
                2 => 14.0,
                _ => 5.2,
            };
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "sconce-vanity-bar",
                    "Polished-chrome bath vanity sconce with fluted glass tulip shades",
                    "murray feiss,sconce,vanity light,bath,chrome,glass,wall,lighting",
                    130. + n_lights as f64 * 55.,
                )
                .wall(elev)
                .paint(&[("metal", "metal-chrome")]),
                n_lights as f64 * 450.,
                0.,
                4.4,
                6.2,
                6.6,
                10.0,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", w, 4.6, 0.6, 1.4, n_lights == 1);
                let xs: Vec<f64> = match n_lights {
                    3 => vec![-8.0, 0.0, 8.0],
                    2 => vec![-4.2, 4.2],
                    _ => vec![0.0],
                };
                for x in xs {
                    m.rod("metal", at(x, 0.5, 3.6), at(x, 4.2, 3.6), 0.26);
                    m.lathe("metal", [x, 4.2], &[[1.2, 3.4], [1.4, 4.5]], 12);
                    m.lathe("light", [x, 4.2], &[[1.3, 4.4], [2.25, 9.6]], 14);
                }
            });
        }
        "Maya 3 Light Vanity By Visual Comfort" => {
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "vanity-3-light",
                    "24-inch three-light brass bath vanity bar with flared bell shades",
                    "maya,visual comfort,vanity light,3 light,bath,brass,wall,lighting",
                    385.,
                )
                .wall(76.)
                .paint(&[("metal", "metal-brass")]),
                1350.,
                0.,
                4.8,
                4.2,
                7.2,
                9.2,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", 23.0, 4.5, 0.6, 3.8, false);
                m.rod("metal", at(-9.5, 2.2, 6.2), at(9.5, 2.2, 6.2), 0.28);
                for x in [-8.5, 0.0, 8.5] {
                    m.rod("metal", at(x, 0.5, 6.2), at(x, 4.6, 6.2), 0.24);
                    m.place(at(x, 4.6, 0.), 0., |m| {
                        cone_shade(m, "glass", "light", 2.4, 1.1, 0.4, 6.0, 14);
                    });
                }
            });
        }
        "Rabs Modern Vanity Light-Falor" | "RALBAY VANITY LIGHT" => {
            let ralbay = name.contains("RALBAY");
            let w = if ralbay { 24.0 } else { 26.0 };
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "vanity-linear-led",
                    if ralbay {
                        "24-inch modern matte-black linear acrylic LED bath vanity bar"
                    } else {
                        "26-inch modern chrome and frosted-diffuser LED bath vanity bar"
                    },
                    "vanity light,modern,led,linear,bath,mirror,wall,lighting",
                    185.,
                )
                .wall(76.)
                .paint(&[(
                    "metal",
                    if ralbay {
                        "metal-black"
                    } else {
                        "metal-chrome"
                    },
                )]),
                1400.,
                0.,
                3.4,
                2.4,
                4.4,
                4.8,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", 5.4, 4.6, 0.7, 0.1, false);
                m.block("metal", [-w * 0.5, w * 0.5], [0.65, 2.1], [1.4, 3.4]);
                m.block("light", [-w * 0.48, w * 0.48], [2.0, 4.2], [1.0, 3.8]);
                if ralbay {
                    for x in [-w * 0.5, 0.0, w * 0.5] {
                        m.block("metal", [x - 0.35, x + 0.35], [1.9, 4.35], [0.9, 3.9]);
                    }
                }
            });
        }
        "Metalhead Sconce" | "Jones Sconce" => {
            let jones = name.contains("Jones");
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "sconce-task",
                    if jones {
                        "Mid-century articulated brass arm sconce with directional spun cone"
                    } else {
                        "Industrial matte-black articulated spotlight cone wall sconce"
                    },
                    "sconce,task light,adjustable,cone,metal,wall,lighting",
                    195.,
                )
                .wall(elev)
                .paint(&[("metal", if jones { "metal-brass" } else { "metal-black" })]),
                650.,
                0.,
                6.2,
                5.4,
                9.2,
                12.0,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", 4.8, 4.8, 0.65, 5.2, true);
                m.rod("metal", at(0., 0.5, 7.6), at(0., 5.2, 8.8), 0.28);
                m.place(at(0., 5.4, 8.6), 0., |m| {
                    m.tilt(at(0., 0., 0.), -0.35, |m| {
                        cone_shade(m, "metal", "light", 3.1, 1.1, -6.0, 0.4, 16);
                    });
                });
            });
        }
        "Arteriors Wall Sconce"
        | "Margaux Sconce"
        | "Rabs Charles Sconce"
        | "Rabs Florian Sconce By Troy Lighting" => {
            let florian = name.contains("Florian");
            let arteriors = name.contains("Arteriors");
            let margaux = name.contains("Margaux");
            let mut it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "sconce-designer",
                    if florian {
                        "Sculptural brass ribbon-loop wall sconce cradling an opal globe"
                    } else if arteriors {
                        "Sculptural brass wall sconce with curved arm and frosted glass cylinder"
                    } else if margaux {
                        "Curved-arm brass wall sconce with flared linen shade"
                    } else {
                        "Classic brass column wall sconce with slender arm and tailored shade"
                    },
                    "sconce,brass,designer,vanity,accent,wall,lighting",
                    285.,
                )
                .wall(elev)
                .paint(&[("metal", "metal-brass")]),
                650.,
                0.,
                4.2,
                8.2,
                6.4,
                15.0,
            );
            if !florian && !arteriors {
                it = it.paint(&[("fabric", "fabric-linen")]);
            }
            c.add(it, |m| {
                wall_plate(m, "metal", 5.0, 7.2, 0.6, 3.0, arteriors || margaux);
                if florian {
                    let loop_pts = bend(
                        &[
                            at(-0.45, 0.5, 6.2),
                            at(-2.8, 3.6, 11.5),
                            at(0., 4.2, 14.4),
                            at(2.8, 3.6, 11.5),
                            at(0.45, 0.5, 6.2),
                        ],
                        2.0,
                    );
                    m.tube("metal", &loop_pts, 0.24, 8);
                    globe_light(m, "light", at(0., 3.8, 7.8), 2.5);
                } else if arteriors {
                    let arm = bend(&[at(0., 0.5, 6.4), at(0., 4.0, 4.8), at(0., 4.0, 7.2)], 1.6);
                    m.tube("metal", &arm, 0.26, 8);
                    m.lathe("light", [0., 4.0], &[[1.65, 5.2], [1.65, 13.6]], 14);
                } else if margaux {
                    let arm = bend(&[at(0., 0.5, 5.8), at(0., 2.8, 4.2), at(0., 4.2, 8.6)], 1.6);
                    m.tube("metal", &arm, 0.24, 8);
                    m.place(at(0., 4.2, 0.), 0., |m| {
                        drum_shade(m, "fabric", "light", 3.0, 1.6, 8.2, 14.5, 14);
                    });
                } else {
                    m.rod("metal", at(0., 0.5, 6.5), at(0., 4.0, 6.5), 0.25);
                    m.rod("metal", at(0., 4.0, 2.2), at(0., 4.0, 9.2), 0.24);
                    m.place(at(0., 4.0, 0.), 0., |m| {
                        drum_shade(m, "fabric", "light", 2.4, 1.9, 8.2, 14.5, 14);
                    });
                }
            });
        }
        "Marion Graux Sconce" | "Alighieri Wall Sconce" | "Raps Canopy Sconce" => {
            let disc_style = name.contains("Alighieri");
            let canopy = name.contains("Canopy");
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "sconce-shield",
                    if disc_style {
                        "Sculptural hammered-gold disc sconce with warm perimeter halo glow"
                    } else if canopy {
                        "Domed metal canopy shield sconce casting warm downward wash"
                    } else {
                        "Artisanal ceramic cupped shield wall sconce with warm indirect glow"
                    },
                    "sconce,shield,indirect,ceramic,gold,canopy,wall,lighting",
                    240.,
                )
                .wall(elev)
                .paint(&[
                    (
                        "body",
                        if disc_style {
                            "metal-gold"
                        } else if canopy {
                            "metal-brass"
                        } else {
                            "ceramic-white"
                        },
                    ),
                    ("metal", "metal-brass"),
                ]),
                550.,
                0.,
                3.2,
                4.8,
                5.2,
                9.6,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", 4.4, 4.4, 0.6, 2.6, true);
                if disc_style {
                    m.disc("light", at(0., 0.6, 4.8), at(0., 2.2, 4.8), 2.8);
                    m.disc("body", at(0., 2.2, 4.8), at(0., 3.1, 4.8), 4.5);
                } else if canopy {
                    m.rod("metal", at(0., 0.5, 6.0), at(0., 3.0, 6.0), 0.25);
                    m.place(at(0., 3.0, 0.), 0., |m| {
                        dome_shade(m, "body", "light", 3.8, 3.2, 5.8, 16);
                    });
                } else {
                    m.disc("light", at(0., 0.8, 4.8), at(0., 3.2, 4.8), 2.0);
                    m.soft("body", [-3.4, 3.4], [2.4, 5.0], [1.2, 8.6], 1.1);
                }
            });
        }
        "Dominica Rectangle Sconce"
        | "Rabs Custom Sconce"
        | "Rabs Custom Sconce 2"
        | "Rabs-Steve Price Sconce"
        | "Sconce Shazia"
        | "Rabs Sconce-1" => {
            let twin = name.contains("Custom Sconce 2");
            let wood = name.contains("Steve Price");
            let shazia = name.contains("Shazia");
            let compact = name == "Rabs Sconce-1";
            let h = if shazia || twin {
                16.0
            } else if compact {
                11.0
            } else {
                13.5
            };
            let mut it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "sconce-linear",
                    if twin {
                        "Twin-tube modern linear architectural wall sconce"
                    } else if wood {
                        "Warm wood-and-brass architectural rectangular wall sconce"
                    } else if shazia {
                        "Slender 16-inch antique-brass vertical fluted wall sconce"
                    } else if compact {
                        "Compact 11-inch square-backplate architectural linear wall sconce"
                    } else {
                        "Rectangular architectural linear frosted-glass wall sconce"
                    },
                    "sconce,linear,rectangle,architectural,modern,vanity,wall,lighting",
                    215.,
                )
                .wall(elev)
                .paint(&[(
                    "metal",
                    if name.contains("Dominica") {
                        "metal-brushed"
                    } else if shazia || wood {
                        "metal-brass"
                    } else {
                        "metal-bronze"
                    },
                )]),
                700.,
                0.,
                3.4,
                h * 0.5,
                4.6,
                h,
            );
            if wood {
                it = it.paint(&[("wood", "wood-walnut")]);
            }
            c.add(it, |m| {
                let plate_w = if compact {
                    4.5
                } else if shazia {
                    4.2
                } else {
                    5.0
                };
                let plate_h = if compact { 4.5 } else { h * 0.72 };
                wall_plate(
                    m,
                    if wood { "wood" } else { "metal" },
                    plate_w,
                    plate_h,
                    0.75,
                    (h - plate_h) * 0.5,
                    false,
                );
                if twin {
                    for x in [-1.25, 1.25] {
                        m.rod("light", at(x, 3.2, 0.8), at(x, 3.2, h - 0.8), 0.72);
                        m.block(
                            "metal",
                            [x - 0.85, x + 0.85],
                            [0.6, 3.6],
                            [h * 0.5 - 0.6, h * 0.5 + 0.6],
                        );
                    }
                } else if shazia {
                    m.rod("light", at(0., 2.6, 1.0), at(0., 2.6, h - 1.0), 1.15);
                    m.block("metal", [-1.4, 1.4], [0.65, 3.9], [0.4, 1.15]);
                    m.block("metal", [-1.4, 1.4], [0.65, 3.9], [h - 1.15, h - 0.4]);
                } else {
                    m.block("light", [-1.5, 1.5], [0.7, 4.2], [1.0, h - 1.0]);
                    m.block("metal", [-1.7, 1.7], [0.65, 4.4], [0.4, 1.2]);
                    m.block("metal", [-1.7, 1.7], [0.65, 4.4], [h - 1.2, h - 0.4]);
                }
            });
        }
        "Rabs Gold Sconce"
        | "Rabs Art Deco Sconce"
        | "Rabs Double Hex Sconce"
        | "Rabs New Sconce" => {
            let deco = name.contains("Art Deco");
            let hex = name.contains("Hex");
            let gold = name.contains("Gold");
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "sconce-accent",
                    if deco {
                        "Geometric stepped Art Deco brass and frosted glass wall sconce"
                    } else if hex {
                        "Double-hexagon geometric brass wall sconce with twin vertical tubes"
                    } else if gold {
                        "Brushed-gold circular disc sconce with offset opal globe and stem"
                    } else {
                        "Minimalist black-and-brass architectural baton wall sconce"
                    },
                    "sconce,gold,art deco,geometric,modern,accent,wall,lighting",
                    245.,
                )
                .wall(elev)
                .paint(&[(
                    "metal",
                    if gold {
                        "metal-gold"
                    } else if deco || hex {
                        "metal-brass"
                    } else {
                        "metal-black"
                    },
                )]),
                700.,
                0.,
                3.6,
                7.5,
                5.4,
                15.0,
            );
            c.add(it, |m| {
                if deco {
                    wall_plate(m, "metal", 5.2, 6.8, 0.65, 3.2, false);
                    for (i, (w, h)) in [(5.4, 7.0), (3.8, 10.5), (2.2, 13.4)]
                        .into_iter()
                        .enumerate()
                    {
                        let y0 = 0.7 + i as f64 * 1.1;
                        m.block("light", [-w * 0.5, w * 0.5], [y0, y0 + 1.0], [1.2, h]);
                    }
                    m.block("metal", [-2.9, 2.9], [0.6, 4.2], [0.6, 1.5]);
                } else if hex {
                    wall_plate(m, "metal", 4.6, 5.2, 0.6, 4.9, false);
                    for z in [4.2, 10.8] {
                        let hx: Vec<P3> = circle(0., z, 3.0, 6)
                            .iter()
                            .map(|p| at(p[0], 3.2, p[1]))
                            .collect();
                        m.hoop("metal", &hx, 0.25, 6);
                    }
                    for x in [-1.1, 1.1] {
                        m.rod("light", at(x, 3.2, 1.4), at(x, 3.2, 13.6), 0.55);
                    }
                } else if gold {
                    wall_plate(m, "metal", 7.0, 7.0, 0.65, 4.0, true);
                    m.rod("metal", at(0., 1.8, 0.6), at(0., 1.8, 14.4), 0.25);
                    globe_light(m, "light", at(0., 3.1, 8.6), 2.2);
                } else {
                    wall_plate(m, "metal", 4.4, 4.4, 0.65, 5.3, true);
                    m.rod("metal", at(0., 0.5, 7.5), at(0., 3.2, 7.5), 0.24);
                    m.rod("light", at(-1.0, 3.4, 0.6), at(1.0, 3.4, 14.4), 0.8);
                }
            });
        }
        "Sonneman Angled Wedge Sconce" => {
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "sconce-wedge",
                    "Architectural chamfered angled wedge LED wall sconce",
                    "sonneman,wedge,angled,sconce,modern,led,wall,lighting",
                    235.,
                )
                .wall(elev)
                .paint(&[("metal", "metal-black")]),
                650.,
                0.,
                3.2,
                6.0,
                4.4,
                12.0,
            );
            c.add(it, |m| {
                // Triangular chamfered wedge section extruded vertically
                let sec = vec![[-2.2, 0.0], [2.2, 0.0], [1.4, 4.2], [-2.2, 1.8]];
                m.prism("metal", &sec, 0.35, 11.65);
                let lsec = vec![[-1.8, 0.3], [1.8, 0.3], [1.1, 3.6], [-1.8, 1.6]];
                m.prism("light", &lsec, 0.0, 0.4);
                m.prism("light", &lsec, 11.6, 12.0);
            });
        }
        "Wall Sconce TBD" | "Sconce TBD" => {
            let it = wall_lamp(
                elec(
                    row,
                    "Lighting/Wall",
                    "electrical",
                    "Lighting",
                    "sconce-standard",
                    "Transitional round-backplate cylinder glass wall sconce",
                    "sconce,wall light,vanity,cylinder,glass,wall,lighting",
                    135.,
                )
                .wall(elev)
                .paint(&[("metal", "metal-brushed")]),
                600.,
                0.,
                4.2,
                6.4,
                5.8,
                12.0,
            );
            c.add(it, |m| {
                wall_plate(m, "metal", 5.0, 5.0, 0.55, 2.8, true);
                m.rod("metal", at(0., 0.45, 5.3), at(0., 4.0, 5.3), 0.28);
                m.lathe("metal", [0., 4.0], &[[1.6, 4.4], [1.6, 5.4]], 14);
                m.lathe("light", [0., 4.0], &[[1.5, 5.3], [1.5, 11.6]], 14);
            });
        }
        _ => return false,
    }
    true
}
