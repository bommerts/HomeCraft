//! Original HomeCraft 3D building, millwork, structural, stair, solid, and
//! terrain-feature assemblies mapped to the public X18 inventory index.
//!
//! Geometry is built procedurally in inches using parent `Mesh` primitives
//! (watertight closed solids, outward winding, lightweight face counts, and
//! bounds within 0.02..399 inches per axis).
//!
//! Approximation limits:
//! - Models are original simplified architectural representations derived from
//!   public inventory names, folders, and nominal dimensions rather than
//!   proprietary third-party meshes.
//! - Branded vehicles, power tools, accessory house massings, human scale
//!   figures, and specialty hardware are stylized low-poly stand-ins intended
//!   for space planning, clearances, and elevation massing.
//! - Repeated inventory labels sharing the same kind, name, and folder reuse
//!   consistent geometry (deduplicated automatically by `Catalog::add`).

use super::*;

pub(super) fn add(c: &mut Catalog<'_>, row: Row) {
    match row.kind {
        "Terrain Feature" => add_terrain_feature(c, row),
        "3D Detail Object" => add_detail_3d(c, row),
        "Stair" => add_stair(c, row),
        "Solid" => add_solid(c, row),
        "3D Object" => add_3d_object(c, row),
        "Millwork" => add_millwork(c, row),
        other => panic!("Unexpected kind {other} routed to x_building"),
    }
}

/// Helper to build an extruded octagon / N-gon rod along arbitrary 3D points.
fn bar_pts(m: &mut Mesh, slot: &'static str, a: P3, b: P3, r: f64, sides: usize) {
    m.tube(slot, &[a, b], r, sides);
}

/// Builds a closed mitered rectangular frame in the X-Z plane extruded in Y.
fn frame_xz(
    m: &mut Mesh,
    slot: &'static str,
    x0: f64,
    x1: f64,
    z0: f64,
    z1: f64,
    y0: f64,
    y1: f64,
    t: f64,
) {
    m.block(slot, [x0, x1], [y0, y1], [z0, z0 + t]);
    m.block(slot, [x0, x1], [y0, y1], [z1 - t, z1]);
    m.block(slot, [x0, x0 + t], [y0, y1], [z0 + t, z1 - t]);
    m.block(slot, [x1 - t, x1], [y0, y1], [z0 + t, z1 - t]);
}

/// Builds a horizontal rectangular frame in the X-Y plane extruded in Z.
fn frame_xy(
    m: &mut Mesh,
    slot: &'static str,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    z0: f64,
    z1: f64,
    t: f64,
) {
    m.block(slot, [x0, x1], [y0, y0 + t], [z0, z1]);
    m.block(slot, [x0, x1], [y1 - t, y1], [z0, z1]);
    m.block(slot, [x0, x0 + t], [y0 + t, y1 - t], [z0, z1]);
    m.block(slot, [x1 - t, x1], [y0 + t, y1 - t], [z0, z1]);
}

// ============================================================================
// Terrain Feature (2 rows)
// ============================================================================

fn add_terrain_feature(c: &mut Catalog<'_>, row: Row) {
    match row.name {
        "Light Mowed Grass" => {
            let it = x_item(row, "Outdoor/Yard and Garden")
                .island()
                .paint(&[("plant", "grass-lush"), ("top", "grass-dry")]);
            c.add(it, |m| {
                // Beveled turf pad with alternating mowed stripe bands.
                let outer = rect(-72., 72., -72., 72.);
                let upper = rect(-70., 70., -70., 70.);
                m.loft("plant", &[lift(&outer, 0.), lift(&upper, 0.7)], false);
                for i in 0..4 {
                    let x0 = -66. + i as f64 * 36.;
                    m.block("top", [x0, x0 + 16.], [-69., 69.], [0.7, 0.9]);
                }
            });
        }
        "Paver that cuts terrain(Driveway)" => {
            let it = x_item(row, "Outdoor/Patio")
                .island()
                .paint(&[("concrete", "pavers-gray"), ("stone", "pavers-charcoal")]);
            c.add(it, |m| {
                // Recessed soldier-course perimeter border around driveway field.
                frame_xy(m, "stone", -48., 48., -72., 72., 0., 2.5, 6.);
                m.block("concrete", [-42., 42.], [-66., 66.], [0., 2.35]);
            });
        }
        _ => {
            let it = x_item(row, "Outdoor/Yard and Garden")
                .island()
                .paint(&[("plant", "grass-lush")]);
            c.add(it, |m| {
                m.block("plant", [-48., 48.], [-48., 48.], [0., 1.]);
            });
        }
    }
}

// ============================================================================
// 3D Detail Object (3 rows)
// ============================================================================

fn draw_cmu(m: &mut Mesh, w: f64, d: f64, h: f64, cores: usize, mud: bool) {
    let hw = w * 0.5;
    let hd = d * 0.5;
    let shell = 1.25;
    let z0 = if mud { 0.375 } else { 0. };
    if mud {
        m.block("crown", [-hw, hw + 0.375], [-hd, hd], [0., z0]);
        m.block("crown", [hw, hw + 0.375], [-hd, hd], [z0, z0 + h]);
    }
    // Front and back face shells.
    m.block("concrete", [-hw, hw], [-hd, -hd + shell], [z0, z0 + h]);
    m.block("concrete", [-hw, hw], [hd - shell, hd], [z0, z0 + h]);
    // End webs and optional center web leaving true through-cores.
    m.block(
        "concrete",
        [-hw, -hw + shell],
        [-hd + shell, hd - shell],
        [z0, z0 + h],
    );
    m.block(
        "concrete",
        [hw - shell, hw],
        [-hd + shell, hd - shell],
        [z0, z0 + h],
    );
    if cores >= 2 {
        m.block(
            "concrete",
            [-0.625, 0.625],
            [-hd + shell, hd - shell],
            [z0, z0 + h],
        );
    }
}

fn add_detail_3d(c: &mut Catalog<'_>, row: Row) {
    match row.name {
        "MM DETAIL CMU 8X8X16 (3D)" => {
            let it = x_item(row, "Structure/Foundation").paint(&[("concrete", "block-concrete")]);
            c.add(it, |m| draw_cmu(m, 15.625, 7.625, 7.625, 2, false));
        }
        "MM DETAIL CMU 8X8X16 3D W/ MUD" => {
            let it = x_item(row, "Structure/Foundation")
                .paint(&[("concrete", "block-concrete"), ("crown", "concrete")]);
            c.add(it, |m| draw_cmu(m, 15.625, 7.625, 7.625, 2, true));
        }
        "MM DETAIL CMU 8X8X8 3D" => {
            let it = x_item(row, "Structure/Foundation").paint(&[("concrete", "block-concrete")]);
            c.add(it, |m| draw_cmu(m, 7.625, 7.625, 7.625, 1, false));
        }
        _ => {
            let it = x_item(row, "Structure/Foundation").paint(&[("concrete", "block-concrete")]);
            c.add(it, |m| draw_cmu(m, 15.625, 7.625, 7.625, 2, false));
        }
    }
}

// ============================================================================
// Stair (6 rows)
// ============================================================================

fn draw_straight_stair(
    m: &mut Mesh,
    w: f64,
    steps: usize,
    rise: f64,
    run: f64,
    tread_slot: &'static str,
    stringer_slot: &'static str,
    closed_risers: bool,
    railing: usize, // 0 = none, 1 = commercial metal both, 2 = wood pickets both, 3 = single side wood, 4 = concrete cheek + metal rail
) {
    let hw = w * 0.5;
    let total_run = steps as f64 * run;
    let total_rise = steps as f64 * rise;

    if railing == 4 {
        // Monolithic stepped concrete body.
        for i in 0..steps {
            let y0 = i as f64 * run;
            let z1 = (i + 1) as f64 * rise;
            m.block(tread_slot, [-hw, hw], [y0, total_run], [0., z1]);
            // Subtle step nosing lip.
            m.block(tread_slot, [-hw, hw], [y0 - 0.6, y0 + 0.2], [z1 - 1.2, z1]);
        }
        // Low sloped concrete cheek walls on both sides.
        let cheek = vec![
            [0., 0.],
            [total_run, 0.],
            [total_run, total_rise + 8.],
            [0., rise + 8.],
        ];
        m.run(tread_slot, &cheek, -hw - 4., -hw);
        m.run(tread_slot, &cheek, hw, hw + 4.);
        // Metal grab handrail on right cheek wall.
        let rx = hw + 2.;
        for &t in &[0.08, 0.5, 0.92] {
            let y = total_run * t;
            let z = rise + 8. + (total_rise - rise) * t;
            bar_pts(
                m,
                stringer_slot,
                at(rx, y, z - 0.5),
                at(rx, y, z + 28.),
                0.6,
                8,
            );
        }
        bar_pts(
            m,
            stringer_slot,
            at(rx, 0., rise + 36.),
            at(rx, total_run, total_rise + 36.),
            0.75,
            8,
        );
        return;
    }

    // Twin sloped stringers.
    let stringer_depth = 10.;
    let stringer = vec![
        [0., 0.],
        [run * 1.1, 0.],
        [total_run, (total_rise - stringer_depth).max(rise)],
        [total_run, total_rise],
        [0., rise],
    ];
    let st_w = if railing == 1 { 2.0 } else { 1.75 };
    m.run(stringer_slot, &stringer, -hw, -hw + st_w);
    m.run(stringer_slot, &stringer, hw - st_w, hw);
    if railing == 2 {
        // Center third stringer for deck stair.
        m.run(stringer_slot, &stringer, -0.875, 0.875);
    }

    // Treads and optional risers.
    let nosing = if railing == 1 { 0.5 } else { 1.0 };
    let t_thick = if railing == 1 { 1.5 } else { 1.25 };
    for i in 0..steps {
        let y0 = i as f64 * run;
        let z1 = (i + 1) as f64 * rise;
        if railing == 2 {
            // Double-board redwood deck tread with drainage gap.
            let mid = y0 + run * 0.5;
            m.block(
                tread_slot,
                [-hw, hw],
                [y0 - nosing, mid - 0.25],
                [z1 - t_thick, z1],
            );
            m.block(
                tread_slot,
                [-hw, hw],
                [mid + 0.25, y0 + run],
                [z1 - t_thick, z1],
            );
        } else {
            m.block(
                tread_slot,
                [-hw, hw],
                [y0 - nosing, y0 + run],
                [z1 - t_thick, z1],
            );
        }
        if closed_risers {
            m.block(
                stringer_slot,
                [-hw + st_w, hw - st_w],
                [y0, y0 + 0.75],
                [i as f64 * rise, z1 - t_thick],
            );
        }
    }

    // Optional railings.
    let rail_sides: &[f64] = match railing {
        1 | 2 => &[-hw + 1.5, hw - 1.5],
        3 => &[hw - 1.5],
        _ => &[],
    };
    let rail_h = if railing == 1 { 42. } else { 36. };
    for &sx in rail_sides {
        // Bottom, middle, and top posts.
        let posts: &[f64] = if steps >= 10 {
            &[0.0, 0.5, 1.0]
        } else {
            &[0.0, 1.0]
        };
        for &t in posts {
            let y = t * (total_run - 2.) + 1.;
            let z0 = rise * (1. + t * (steps as f64 - 1.));
            if railing == 1 {
                bar_pts(
                    m,
                    stringer_slot,
                    at(sx, y, z0 - 2.),
                    at(sx, y, z0 + rail_h),
                    0.85,
                    8,
                );
            } else {
                m.block(
                    stringer_slot,
                    [sx - 1.75, sx + 1.75],
                    [y - 1.75, y + 1.75],
                    [z0 - 2., z0 + rail_h + 2.],
                );
            }
        }
        // Top rail + lower/mid rails.
        let y_a = 1.;
        let y_b = total_run - 1.;
        let z_a = rise;
        let z_b = total_rise;
        if railing == 1 {
            // Commercial top guardrail, mid-rail, and 34" grab rail.
            bar_pts(
                m,
                stringer_slot,
                at(sx, y_a, z_a + rail_h),
                at(sx, y_b, z_b + rail_h),
                0.9,
                8,
            );
            bar_pts(
                m,
                stringer_slot,
                at(sx, y_a, z_a + 34.),
                at(sx, y_b, z_b + 34.),
                0.75,
                8,
            );
            bar_pts(
                m,
                stringer_slot,
                at(sx, y_a, z_a + 20.),
                at(sx, y_b, z_b + 20.),
                0.65,
                8,
            );
            bar_pts(
                m,
                stringer_slot,
                at(sx, y_a, z_a + 8.),
                at(sx, y_b, z_b + 8.),
                0.65,
                8,
            );
        } else if railing == 2 {
            bar_pts(
                m,
                tread_slot,
                at(sx, y_a, z_a + rail_h),
                at(sx, y_b, z_b + rail_h),
                1.2,
                6,
            );
            bar_pts(
                m,
                tread_slot,
                at(sx, y_a, z_a + 5.),
                at(sx, y_b, z_b + 5.),
                0.9,
                6,
            );
            // Vertical deck pickets.
            let n = (steps * 2).min(14);
            for k in 1..n {
                let t = k as f64 / n as f64;
                let y = lerp(y_a, y_b, t);
                let z = lerp(z_a, z_b, t);
                m.block(
                    tread_slot,
                    [sx - 0.6, sx + 0.6],
                    [y - 0.6, y + 0.6],
                    [z + 4., z + rail_h],
                );
            }
        } else {
            bar_pts(
                m,
                tread_slot,
                at(sx, y_a, z_a + rail_h),
                at(sx, y_b, z_b + rail_h),
                1.1,
                6,
            );
            bar_pts(
                m,
                tread_slot,
                at(sx, y_a, z_a + 22.),
                at(sx, y_b, z_b + 22.),
                0.75,
                6,
            );
            bar_pts(
                m,
                tread_slot,
                at(sx, y_a, z_a + 10.),
                at(sx, y_b, z_b + 10.),
                0.75,
                6,
            );
        }
    }
}

fn add_stair(c: &mut Catalog<'_>, row: Row) {
    match row.name {
        "Stairs With No Railing" => {
            let it = x_item(row, "Stairs/Staircases")
                .paint(&[("wood", "wood-oak"), ("trim", "trim-white")]);
            c.add(it, |m| {
                draw_straight_stair(m, 42., 14, 7.5, 10.5, "wood", "trim", true, 0);
            });
        }
        "Commercial Exterior Stairs" => {
            let it = x_item(row, "Stairs/Staircases")
                .paint(&[("metal", "metal-galvanized"), ("frame", "metal-gunmetal")]);
            c.add(it, |m| {
                draw_straight_stair(m, 48., 12, 7.0, 11.0, "metal", "frame", false, 1);
                // Top landing platform.
                m.block("metal", [-24., 24.], [132., 168.], [82., 84.]);
                for x in [-22.5, 22.5] {
                    bar_pts(m, "frame", at(x, 166., 82.), at(x, 166., 126.), 0.85, 8);
                    bar_pts(m, "frame", at(x, 132., 126.), at(x, 166., 126.), 0.9, 8);
                    bar_pts(m, "frame", at(x, 132., 106.), at(x, 166., 106.), 0.65, 8);
                }
            });
        }
        "Redwood Exterior Staircase" => {
            let it = x_item(row, "Stairs/Staircases")
                .paint(&[("wood", "decking-cedar"), ("trim", "wood-mahogany")]);
            c.add(it, |m| {
                draw_straight_stair(m, 48., 7, 7.25, 11.0, "wood", "trim", false, 2);
            });
        }
        "Rabs Default Exterior Wood Stair" => {
            let it = x_item(row, "Stairs/Staircases")
                .paint(&[("wood", "decking-treated"), ("trim", "lumber-treated")]);
            c.add(it, |m| {
                draw_straight_stair(m, 42., 6, 7.25, 10.75, "wood", "trim", true, 3);
            });
        }
        "Rabs Exterior Concrete Staircase" => {
            let it = x_item(row, "Stairs/Staircases")
                .paint(&[("concrete", "concrete-broom"), ("frame", "metal-black")]);
            c.add(it, |m| {
                draw_straight_stair(m, 54., 6, 7.0, 12.0, "concrete", "frame", true, 4);
            });
        }
        "Pool Slope Tool" => {
            let it = x_item(row, "Outdoor/Pool & Spa")
                .island()
                .paint(&[("pan", "porcelain-white"), ("walls", "tile-zellige-white")]);
            c.add(it, |m| {
                // Sloped pool floor transition wedge (shallow deck to deep hopper).
                let prof = vec![
                    [0., 0.],
                    [144., 0.],
                    [144., 4.],
                    [96., 4.],
                    [36., 34.],
                    [0., 34.],
                ];
                m.run("pan", &prof, -60., 60.);
                // Shallow entry tiled step coping edge.
                m.block("walls", [-60., 60.], [0., 14.], [34., 36.]);
            });
        }
        _ => {
            let it = x_item(row, "Stairs/Staircases")
                .paint(&[("wood", "wood-oak"), ("trim", "trim-white")]);
            c.add(it, |m| {
                draw_straight_stair(m, 42., 8, 7.5, 10.5, "wood", "trim", true, 0);
            });
        }
    }
}

// ============================================================================
// Solid (15 rows)
// ============================================================================

/// Builds a classical fluted or faceted column (full-round or engaged half-round).
fn draw_fluted_column(m: &mut Mesh, slot: &'static str, r: f64, h: f64, half: bool, faceted: bool) {
    let base_h = 8.5;
    let cap_h = 7.5;
    let y0 = if half { 0. } else { -r - 1.5 };
    let y1 = r + 1.5;

    // Plinth base & upper torus/collar.
    m.block(slot, [-r - 1.5, r + 1.5], [y0, y1], [0., 4.5]);
    m.block(slot, [-r - 0.75, r + 0.75], [y0, r + 0.75], [4.5, base_h]);

    // Shaft profile.
    let shaft_ring = |rad: f64| -> Vec<P2> {
        if half {
            let mut pts = Vec::new();
            let segs = if faceted { 7 } else { 14 };
            for i in 0..=segs {
                let a = PI * i as f64 / segs as f64;
                let rr = if !faceted && i % 2 == 1 {
                    rad * 0.91
                } else {
                    rad
                };
                pts.push([rr * a.cos(), rr * a.sin()]);
            }
            pts
        } else {
            let segs = 24;
            (0..segs)
                .map(|i| {
                    let a = TAU * i as f64 / segs as f64;
                    let rr = if i % 2 == 1 { rad * 0.91 } else { rad };
                    [rr * a.cos(), rr * a.sin()]
                })
                .collect()
        }
    };
    let bot = shaft_ring(r);
    let top = shaft_ring(r * 0.90);
    m.loft(slot, &[lift(&bot, base_h), lift(&top, h - cap_h)], false);

    // Capital necking, echinus flare, and square abacus.
    m.block(
        slot,
        [-r - 0.5, r + 0.5],
        [y0, r + 0.5],
        [h - cap_h, h - 3.5],
    );
    m.block(slot, [-r - 1.75, r + 1.75], [y0, r + 1.75], [h - 3.5, h]);
}

fn add_solid(c: &mut Catalog<'_>, row: Row) {
    match row.name {
        "Rabs Roof Reflection and Parallel Tool" => {
            let it = x_item(row, "Shapes")
                .paint(&[("metal", "metal-aluminum"), ("accent", "metal-brass")]);
            c.add(it, |m| {
                // Dual-slope 6:12 gable reference wedge with ridge centerline bar.
                let gable = vec![[-24., 0.], [24., 0.], [24., 2.], [0., 14.], [-24., 2.]];
                m.face("metal", &gable, -18., 18.);
                m.block("accent", [-0.6, 0.6], [-18.5, 18.5], [13.2, 15.2]);
            });
        }
        "Room label sphere" => {
            let it = x_item(row, "Shapes")
                .raised(48.)
                .paint(&[("body", "paint-sky")]);
            c.add(it, |m| {
                m.ball("body", at(0., 0., 3.2), 3.0);
                m.lathe("body", [0., 0.], &[[1.4, 0.], [1.4, 0.4]], 10);
            });
        }
        "Fluted Column Anterior" => {
            let it = x_item(row, "Structure/Columns").paint(&[("mantel", "trim-white")]);
            c.add(it, |m| {
                draw_fluted_column(m, "mantel", 5.5, 96., true, false)
            });
        }
        "Interior Fluted Column" => {
            let it = x_item(row, "Structure/Columns").paint(&[("mantel", "trim-white")]);
            c.add(it, |m| {
                draw_fluted_column(m, "mantel", 5.5, 96., false, false)
            });
        }
        "Stream Of Water For Pool" => {
            let it = x_item(row, "Outdoor/Pool & Spa")
                .island()
                .paint(&[("glass", "water"), ("brass", "metal-brass")]);
            c.add(it, |m| {
                // Deck laminar nozzle escutcheon.
                m.lathe(
                    "brass",
                    [0., 0.],
                    &[[1.6, 0.], [1.6, 0.6], [0.9, 1.2], [0.7, 2.2]],
                    12,
                );
                // Parabolic arcing water jet stream.
                let path: Vec<P3> = (0..=12)
                    .map(|i| {
                        let t = i as f64 / 12.;
                        let y = t * 38.;
                        let z = 2.0 + 22.0 * (4. * t * (1. - t)) - 1.8 * t;
                        at(0., y, z.max(0.4))
                    })
                    .collect();
                m.pipe(
                    "glass",
                    &path,
                    |i| lerp(0.45, 0.72, i as f64 / 12.),
                    8,
                    false,
                );
            });
        }
        "200-Rabs Reflect About Tool" => {
            let it = x_item(row, "Shapes")
                .paint(&[("metal", "metal-aluminum"), ("accent", "paint-coral")]);
            c.add(it, |m| {
                // Vertical mirror-axis reference plate with center alignment flange.
                m.block("metal", [-0.4, 0.4], [-18., 18.], [0., 36.]);
                m.block("accent", [-1.5, 1.5], [-0.5, 0.5], [0., 36.]);
                m.block("accent", [-1.5, 1.5], [-18., 18.], [17.5, 18.5]);
            });
        }
        "Stool Seat" => {
            let it = x_item(row, "Furniture/Dining").paint(&[("wood", "wood-walnut")]);
            c.add(it, |m| {
                // Contoured saddle barstool seat built from parallel X profiles.
                let segs = 10;
                let rings: Vec<Vec<P3>> = (0..=segs)
                    .map(|i| {
                        let t = i as f64 / segs as f64;
                        let x = lerp(-8.5, 8.5, t);
                        let u = (t - 0.5) * 2.; // -1..1
                        let scoop = (1. - u * u) * 0.75;
                        let edge = 1.2 + u * u * 0.55;
                        vec![
                            at(x, -7.2, 0.2),
                            at(x, 7.2, 0.2),
                            at(x, 7.5, edge),
                            at(x, 3.0, 2.1 - scoop),
                            at(x, -3.0, 2.1 - scoop),
                            at(x, -7.5, edge),
                        ]
                    })
                    .collect();
                m.loft("wood", &rings, false);
            });
        }
        "Beam(Solid)" => {
            let it = x_item(row, "Structure/Arches & Beams").paint(&[("wood", "lumber-spf")]);
            c.add(it, |m| {
                // 6x12 nominal structural timber beam with chamfered lower arrises.
                let sec = vec![
                    [-2.4, 0.],
                    [2.4, 0.],
                    [2.75, 0.35],
                    [2.75, 11.25],
                    [-2.75, 11.25],
                    [-2.75, 0.35],
                ];
                m.face("wood", &sec, -48., 48.);
            });
        }
        "Arabesque Solid" => {
            let it = x_item(row, "Shapes").paint(&[("stone", "stone-marble-white")]);
            c.add(it, |m| {
                // Symmetric Moroccan lantern / arabesque ogee silhouette.
                let pts = vec![
                    [0., -7.0],
                    [2.2, -5.8],
                    [3.4, -3.8],
                    [5.6, -2.8],
                    [6.4, -1.2],
                    [6.4, 1.2],
                    [5.6, 2.8],
                    [3.4, 3.8],
                    [2.2, 5.8],
                    [0., 7.0],
                    [-2.2, 5.8],
                    [-3.4, 3.8],
                    [-5.6, 2.8],
                    [-6.4, 1.2],
                    [-6.4, -1.2],
                    [-5.6, -2.8],
                    [-3.4, -3.8],
                    [-2.2, -5.8],
                ];
                m.prism("stone", &pts, 0., 1.5);
            });
        }
        "Cylinder" => {
            let it = x_item(row, "Shapes").paint(&[("body", "paint-light-gray")]);
            c.add(it, |m| {
                m.prism("body", &circle(0., 0., 6., 24), 0., 24.);
            });
        }
        "Hexagon" => {
            let it = x_item(row, "Shapes").paint(&[("body", "paint-light-gray")]);
            c.add(it, |m| {
                m.prism("body", &circle(0., 0., 6., 6), 0., 12.);
            });
        }
        "Triangle" => {
            let it = x_item(row, "Shapes").paint(&[("body", "paint-light-gray")]);
            c.add(it, |m| {
                let q = vec![[-7., -4.04], [7., -4.04], [0., 8.08]];
                m.prism("body", &q, 0., 12.);
            });
        }
        "Area Light Emitter-Ceiling" => {
            let it = x_item(row, "Lighting/Light Sources")
                .ceiling()
                .lamp(1600., at(0., 0., 0.2))
                .paint(&[("frame", "metal-white"), ("light", "light-led-cool")]);
            c.add(it, |m| {
                frame_xy(m, "frame", -12., 12., -12., 12., 0.1, 0.8, 0.75);
                m.block("light", [-11.25, 11.25], [-11.25, 11.25], [0., 0.65]);
            });
        }
        "Area Light Emitter-Roof" => {
            let it = x_item(row, "Lighting/Light Sources")
                .ceiling()
                .lamp(2400., at(0., 0., 1.0))
                .paint(&[("frame", "metal-white"), ("light", "light-diffuser")]);
            c.add(it, |m| {
                m.tilt(at(0., 0., 5.0), 0.36, |m| {
                    frame_xy(m, "frame", -18., 18., -12., 12., 0.15, 0.9, 0.8);
                    m.block("light", [-17.2, 17.2], [-11.2, 11.2], [0., 0.75]);
                });
            });
        }
        "Emitter-Sphere" => {
            let it = x_item(row, "Lighting/Light Sources")
                .raised(72.)
                .lamp(1200., at(0., 0., 4.0))
                .paint(&[("light", "light-bulb")]);
            c.add(it, |m| {
                m.ball("light", at(0., 0., 4.0), 4.0);
            });
        }
        _ => {
            let it = x_item(row, "Shapes").paint(&[("body", "paint-light-gray")]);
            c.add(it, |m| {
                m.block("body", [-6., 6.], [-6., 6.], [0., 12.]);
            });
        }
    }
}

// ============================================================================
// 3D Object (52 rows)
// ============================================================================

fn draw_icf_form(m: &mut Mesh, len: f64) {
    let hl = len * 0.5;
    // Two 2.625" EPS foam side panels spaced 8" apart (13.25" overall width).
    m.block("body", [-hl, hl], [-6.625, -4.0], [0., 16.]);
    m.block("body", [-hl, hl], [4.0, 6.625], [0., 16.]);
    // Interlocking top nubs along both EPS faces and internal plastic web ties.
    let n = (len / 6.).round().max(2.) as usize;
    for i in 0..n {
        let x = lerp(-hl + 3., hl - 3., i as f64 / (n - 1).max(1) as f64);
        m.block("body", [x - 1.1, x + 1.1], [-5.8, -4.8], [16., 16.65]);
        m.block("body", [x - 1.1, x + 1.1], [4.8, 5.8], [16., 16.65]);
        // Internal cross-tie bridging the 8" concrete cavity.
        m.block("frame", [x - 0.35, x + 0.35], [-4.2, 4.2], [3.0, 4.2]);
        m.block("frame", [x - 0.35, x + 0.35], [-4.2, 4.2], [11.8, 13.0]);
    }
}

fn draw_vent_stack(m: &mut Mesh, dia: f64, h: f64, cap: bool, filter: bool) {
    let r = dia * 0.5;
    let fw = (dia + 8.).max(10.);
    let hf = fw * 0.5;
    // Roof flashing plate + sloped rubber boot collar.
    m.block("metal", [-hf, hf], [-hf - 1., hf + 1.], [0., 0.25]);
    m.lathe(
        "metal",
        [0., 0.],
        &[
            [r + 2.4, 0.25],
            [r + 1.8, 1.4],
            [r + 0.45, 3.6],
            [r + 0.4, 4.2],
        ],
        14,
    );
    // Vertical stack pipe.
    m.lathe("pipe", [0., 0.], &[[r, 0.3], [r, h]], 14);
    if cap {
        // Standoff struts + conical rain cap.
        for k in 0..3 {
            let a = TAU * k as f64 / 3.;
            bar_pts(
                m,
                "metal",
                at((r - 0.1) * a.cos(), (r - 0.1) * a.sin(), h - 0.5),
                at((r + 0.8) * a.cos(), (r + 0.8) * a.sin(), h + 2.6),
                0.22,
                6,
            );
        }
        m.lathe(
            "metal",
            [0., 0.],
            &[[r + 2.6, h + 2.4], [r + 2.6, h + 2.8], [0.25, h + 5.2]],
            14,
        );
    }
    if filter {
        // Activated-carbon odor filter canister + louvered weather cap.
        m.lathe(
            "body",
            [0., 0.],
            &[
                [r + 0.2, h - 0.5],
                [r + 1.4, h + 0.4],
                [r + 1.4, h + 7.5],
                [r + 0.2, h + 8.0],
            ],
            14,
        );
        m.lathe(
            "metal",
            [0., 0.],
            &[[r + 1.7, h + 7.8], [r + 1.7, h + 8.4], [0.3, h + 9.4]],
            14,
        );
    }
}

/// Draws a tapered Spanish/Mission half-barrel clay roof tile along Y.
fn draw_barrel_tile(
    m: &mut Mesh,
    slot: &'static str,
    x: f64,
    y0: f64,
    len: f64,
    z0: f64,
    r0: f64,
    r1: f64,
    thick: f64,
    inverted: bool,
) {
    let segs = 7;
    let arc_ring = |y: f64, rad: f64| -> Vec<P3> {
        let mut pts = Vec::with_capacity((segs + 1) * 2);
        let sign = if inverted { -1. } else { 1. };
        let z_off = if inverted { rad } else { 0. };
        for i in 0..=segs {
            let a = PI * i as f64 / segs as f64;
            pts.push(at(x + rad * a.cos(), y, z0 + z_off + sign * rad * a.sin()));
        }
        let ir = (rad - thick).max(0.2);
        for i in (0..=segs).rev() {
            let a = PI * i as f64 / segs as f64;
            pts.push(at(x + ir * a.cos(), y, z0 + z_off + sign * ir * a.sin()));
        }
        pts
    };
    m.loft(slot, &[arc_ring(y0, r0), arc_ring(y0 + len, r1)], false);
}

fn draw_feeder_line(m: &mut Mesh, len: f64, kind: usize) {
    // 0 = line only, 1 = with tensioner clamp, 2 = with tension tie / spool insulator
    let hl = len * 0.5;
    let sag = (len * 0.045).clamp(2.5, 11.0);
    let path: Vec<P3> = (0..=10)
        .map(|i| {
            let t = i as f64 / 10.;
            let x = lerp(-hl, hl, t);
            let z = 14. - sag * (4. * t * (1. - t));
            at(x, 0., z)
        })
        .collect();
    m.tube("pipe", &path, 0.55, 6);
    if kind == 1 {
        // Dead-end wedge tensioner + clevis anchor at left end.
        m.block("metal", [-hl - 4.5, -hl + 1.0], [-1.0, 1.0], [13.0, 15.0]);
        m.lathe("body", [-hl - 6.0, 0.], &[[1.3, 12.6], [1.3, 15.4]], 10);
        bar_pts(
            m,
            "metal",
            at(-hl - 9.0, 0., 14.0),
            at(-hl - 4.5, 0., 14.0),
            0.35,
            6,
        );
    } else if kind == 2 {
        // Porcelain spool insulator + clevis bracket + helical tie wraps.
        m.lathe(
            "body",
            [-hl - 1.5, 0.],
            &[[1.6, 12.2], [1.1, 13.4], [1.1, 14.6], [1.6, 15.8]],
            12,
        );
        m.block("metal", [-hl - 4.0, -hl - 0.5], [-0.9, 0.9], [15.5, 16.1]);
        m.block("metal", [-hl - 4.0, -hl - 0.5], [-0.9, 0.9], [11.9, 12.5]);
        m.block("metal", [-hl - 4.4, -hl - 3.6], [-0.9, 0.9], [11.9, 16.1]);
    }
}

fn draw_rock(m: &mut Mesh, sx: f64, sy: f64, sz: f64, seed: usize) {
    let n = 8;
    let ring = |z_frac: f64, r_scale: f64, layer: usize| -> Vec<P3> {
        (0..n)
            .map(|i| {
                let a = TAU * i as f64 / n as f64 + layer as f64 * 0.14;
                let jitter = 0.78 + 0.38 * vary(seed * 41 + layer * 13 + i);
                let x = sx * 0.5 * r_scale * jitter * a.cos();
                let y = sy * 0.5 * r_scale * jitter * a.sin();
                at(x, y, sz * z_frac)
            })
            .collect()
    };
    m.loft(
        "stone",
        &[
            ring(0.0, 0.92, 0),
            ring(0.28, 1.0, 1),
            ring(0.68, 0.80, 2),
            ring(1.0, 0.34, 3),
        ],
        false,
    );
}

fn draw_accessory_house(m: &mut Mesh, style: usize) {
    match style {
        0 => {
            // Downtown Piedmont: Craftsman cottage ADU (240" W x 192" D x 156" H).
            m.block("walls", [-120., 120.], [-96., 60.], [0., 104.]);
            // Front porch deck & steps.
            m.block("trim", [-120., 120.], [60., 96.], [0., 10.]);
            m.block("trim", [-30., 30.], [96., 108.], [0., 5.]);
            // Tapered craftsman porch columns.
            for x in [-106., -44., 44., 106.] {
                m.block("trim", [x - 5., x + 5.], [82., 92.], [10., 40.]);
                m.loft(
                    "trim",
                    &[
                        lift(&rect(x - 4., x + 4., 83., 91.), 40.),
                        lift(&rect(x - 3., x + 3., 84., 90.), 100.),
                    ],
                    false,
                );
            }
            // Porch header beam & gable roof.
            m.block("trim", [-120., 120.], [80., 94.], [100., 108.]);
            let gable = vec![
                [-132., 102.],
                [0., 156.],
                [132., 102.],
                [122., 98.],
                [0., 148.],
                [-122., 98.],
            ];
            m.face("top", &gable, -106., 106.);
            let fill = vec![[-120., 102.], [120., 102.], [0., 148.]];
            m.face("walls", &fill, -96., 60.);
            // Entry door & windows.
            m.block("wood", [-18., 18.], [59.5, 62.], [10., 90.]);
            for x in [-86., 66.] {
                m.block("trim", [x, x + 28.], [59.5, 61.5], [34., 82.]);
                m.block("glass", [x + 2.5, x + 25.5], [61.2, 62.], [36.5, 79.5]);
            }
        }
        1 => {
            // Hampel Hillside: Modern mono-pitch hillside ADU (264" W x 168" D x 150" H).
            // Stepped concrete hillside foundation plinth.
            m.block("concrete", [-132., 132.], [-84., 84.], [0., 24.]);
            // Main volume with sloped shed roofline.
            let body = vec![[-128., 24.], [128., 24.], [128., 114.], [-128., 144.]];
            m.face("walls", &body, -80., 64.);
            // Warm cedar front entry accent recess & small deck.
            m.block("wood", [-128., -36.], [60., 66.], [24., 118.]);
            m.block("wood", [-132., 132.], [64., 88.], [20., 24.]);
            // Mono-pitch metal shed roof with deep eaves.
            let roof = vec![[-142., 142.], [142., 110.], [142., 116.], [-142., 150.]];
            m.face("top", &roof, -92., 84.);
            // Wide sliding glass door wall + corner clerestory window.
            m.block("frame", [-18., 106.], [63.5, 66.], [24., 104.]);
            m.block("glass", [-14., 102.], [65.4, 66.2], [26., 100.]);
            m.block("frame", [-112., -52.], [65.5, 67.], [54., 102.]);
            m.block("glass", [-109., -55.], [66.6, 67.2], [57., 99.]);
        }
        _ => {
            // Johnson: Modern farmhouse gabled studio ADU (216" W x 180" D x 162" H).
            m.block("concrete", [-110., 110.], [-90., 94.], [0., 8.]);
            m.block("walls", [-108., 108.], [-88., 76.], [8., 104.]);
            let fill = vec![[-108., 104.], [108., 104.], [0., 156.]];
            m.face("walls", &fill, -88., 76.);
            let roof = vec![
                [-118., 100.],
                [0., 162.],
                [118., 100.],
                [110., 96.],
                [0., 154.],
                [-110., 96.],
            ];
            m.face("top", &roof, -96., 86.);
            // French double patio doors + flanking black-framed windows.
            m.block("frame", [-32., 32.], [75.5, 78.], [8., 90.]);
            m.block("glass", [-29., -2.], [77.4, 78.2], [14., 86.]);
            m.block("glass", [2., 29.], [77.4, 78.2], [14., 86.]);
            for x in [-86., 54.] {
                m.block("frame", [x, x + 32.], [75.5, 78.], [32., 88.]);
                m.block("glass", [x + 2.5, x + 29.5], [77.4, 78.2], [34.5, 85.5]);
            }
        }
    }
}

fn draw_wrx(m: &mut Mesh) {
    // 2003 Subaru Impreza WRX rally sedan: 68" W x 174" L x 57" H (Y = length, front at +Y).
    // Sculpted sedan body side profile extruded along X.
    let body = vec![
        [-87., 10.],
        [87., 10.],
        [87., 24.],
        [78., 32.],
        [34., 36.],
        [10., 55.],
        [-38., 55.],
        [-64., 37.],
        [-84., 35.],
        [-87., 22.],
    ];
    m.run("body", &body, -34., 34.);
    // Narrower greenhouse cabin taper on top.
    let cabin = vec![[32., 36.], [10., 56.], [-36., 56.], [-62., 37.]];
    m.run("glass", &cabin, -28., 28.);
    // Roof cap over glass cabin.
    m.block("body", [-27.5, 27.5], [-37., 11.], [54.5, 57.]);
    // Signature WRX hood scoop.
    let scoop = vec![[40., 34.5], [64., 32.5], [62., 38.5], [40., 37.5]];
    m.run("body", &scoop, -10., 10.);
    m.block("frame", [-8.5, 8.5], [61.5, 64.5], [33.5, 37.2]);
    // Signature rear WRX wing spoiler.
    m.block("body", [-31., -28.], [-83., -72.], [35., 47.]);
    m.block("body", [28., 31.], [-83., -72.], [35., 47.]);
    m.block("body", [-32., 32.], [-84., -73.], [45.5, 48.]);
    // Front grille, headlights, and taillights.
    m.block("frame", [-15., 15.], [86.5, 88.], [16., 25.]);
    for s in [-1.0_f64, 1.] {
        let xl = (s * 18.).min(s * 31.);
        let xh = (s * 18.).max(s * 31.);
        m.block("light", [xl, xh], [86., 87.8], [21., 28.]);
        m.block("accent", [xl, xh], [-87.8, -86.], [22., 29.]);
    }
    // Four wheels with gold rally rims.
    for &wy in &[-52., 54.] {
        for &sx in &[-1., 1.] {
            let x0 = if sx < 0. { -35. } else { 25.5 };
            let x1 = if sx < 0. { -25.5 } else { 35. };
            m.tube("rubber", &[at(x0, wy, 12.5), at(x1, wy, 12.5)], 12.5, 14);
            let rx0 = if sx < 0. { -35.4 } else { 28. };
            let rx1 = if sx < 0. { -28. } else { 35.4 };
            m.tube("brass", &[at(rx0, wy, 12.5), at(rx1, wy, 12.5)], 8.2, 10);
        }
    }
}

fn draw_r6(m: &mut Mesh) {
    // Yamaha R6 supersport motorcycle: 28" W x 80" L x 44" H (front at +Y).
    // Front and rear sport tires + alloy hubs.
    for &(wy, r, half_w) in &[(-27., 12.5, 3.8), (27., 12.0, 2.8)] {
        m.tube("rubber", &[at(-half_w, wy, r), at(half_w, wy, r)], r, 14);
        m.tube(
            "metal",
            &[at(-half_w - 0.3, wy, r), at(half_w + 0.3, wy, r)],
            r * 0.62,
            10,
        );
    }
    // Engine block & frame core.
    m.block("frame", [-5.5, 5.5], [-10., 12.], [10., 26.]);
    // Rear swingarm.
    for sx in [-4.5, 4.5] {
        bar_pts(m, "metal", at(sx, -27., 12.5), at(sx, -7., 16.), 1.1, 6);
    }
    // Angled twin front forks.
    for sx in [-3.4, 3.4] {
        bar_pts(m, "metal", at(sx, 27., 12.), at(sx, 16., 35.), 1.0, 8);
    }
    // Aerodynamic nose fairing + side fairings + sculpted fuel tank + upswept tail.
    let body = vec![
        [-38., 34.],
        [-22., 31.],
        [-10., 27.],
        [8., 36.],
        [24., 36.],
        [37., 29.],
        [24., 18.],
        [10., 14.],
        [-12., 22.],
        [-34., 31.],
    ];
    m.run("body", &body, -6.5, 6.5);
    // Tinted windscreen.
    let screen = vec![[17., 35.5], [29., 34.5], [22., 43.5], [14., 41.5]];
    m.run("glass", &screen, -5.2, 5.2);
    // Rider & pillion seats.
    m.block("seat", [-5.5, 5.5], [-16., -1.], [27.5, 30.5]);
    m.block("seat", [-4.8, 4.8], [-32., -20.], [32., 34.5]);
    // Clip-on handlebars.
    bar_pts(m, "frame", at(-13.5, 14., 34.), at(13.5, 14., 34.), 0.75, 8);
    // Right-side upswept exhaust muffler.
    bar_pts(m, "metal", at(6.8, -2., 12.), at(7.6, -24., 23.), 1.7, 8);
}

fn draw_tablesaw(m: &mut Mesh) {
    // DeWalt DWE7490 jobsite table saw on folding scissor stand (28" W x 26" D x 35" H).
    // Folding tubular X-stand legs.
    for &x in &[-11.5, 11.5] {
        bar_pts(m, "frame", at(x, -11., 0.5), at(x, 10., 22.5), 0.75, 8);
        bar_pts(m, "frame", at(x, 11., 0.5), at(x, -10., 22.5), 0.75, 8);
    }
    bar_pts(m, "frame", at(-12., -11., 0.7), at(12., -11., 0.7), 0.75, 8);
    bar_pts(m, "frame", at(-12., 11., 0.7), at(12., 11., 0.7), 0.75, 8);
    // Yellow molded saw housing & roll-cage frame.
    m.block("body", [-11.5, 11.5], [-10.5, 10.5], [22., 31.5]);
    // Cast aluminum tabletop + rack-and-pinion fence rails.
    m.block("metal", [-14., 14.], [-12., 12.], [31.5, 33.0]);
    bar_pts(
        m,
        "metal",
        at(-14., 12.6, 32.2),
        at(14., 12.6, 32.2),
        0.5,
        6,
    );
    bar_pts(
        m,
        "metal",
        at(-14., -12.6, 32.2),
        at(14., -12.6, 32.2),
        0.5,
        6,
    );
    // Rip fence on right side.
    m.block("body", [6.0, 8.2], [-12.5, 12.5], [33.0, 35.2]);
    // Circular saw blade & clear riving guard.
    m.block("metal", [-0.15, 0.15], [-4.5, 4.5], [33.0, 36.2]);
    m.block("glass", [-1.2, 1.2], [-5.2, 5.2], [33.1, 36.8]);
}

fn draw_compressor(m: &mut Mesh) {
    // Portable twin-tank horizontal air compressor (18" W x 21" D x 18" H).
    // Four rubber feet.
    for x in [-6.5, 6.5] {
        for y in [-7.5, 7.5] {
            m.lathe("rubber", [x, y], &[[1.1, 0.], [1.1, 1.4]], 8);
        }
    }
    // Twin horizontal teal air tanks.
    for &x in &[-4.4, 4.4] {
        m.tube("body", &[at(x, -9.5, 5.4), at(x, 9.5, 5.4)], 4.0, 14);
    }
    // Top saddle plate & cast-iron pump/motor block.
    m.block("frame", [-8.2, 8.2], [-7., 7.], [9.0, 10.0]);
    m.block("frame", [-5.5, 5.5], [-5.5, 5.5], [10.0, 15.8]);
    m.tube("metal", &[at(-5.8, 0., 13.0), at(5.8, 0., 13.0)], 2.6, 10);
    // Twin pressure gauges at front.
    for &x in &[-2.6, 2.6] {
        m.tube("metal", &[at(x, 6.5, 12.2), at(x, 8.0, 12.2)], 1.3, 10);
    }
    // Top roll-cage carry handle.
    let hdl = [
        at(-7.5, -5., 9.6),
        at(-7.5, -5., 17.6),
        at(7.5, -5., 17.6),
        at(7.5, -5., 9.6),
    ];
    m.tube("frame", &bend(&hdl, 1.2), 0.5, 8);
}

fn draw_person(m: &mut Mesh) {
    // Stylized low-poly architectural scale human standing figure (~65" H).
    // Feet & shoes.
    for &sx in &[-3.4, 3.4] {
        m.block("seat", [sx - 2.0, sx + 2.0], [-2.5, 5.5], [0., 2.5]);
        // Legs.
        m.loft(
            "seat",
            &[
                lift(&circle(sx, 0., 2.2, 8), 2.5),
                lift(&circle(sx, 0., 2.9, 8), 31.0),
            ],
            false,
        );
    }
    // Hips & torso.
    m.loft(
        "fabric",
        &[
            lift(&oval(&rays(6.5, 4.2, 2), [0., 0.], 6.5, 4.2, 2.), 30.0),
            lift(&oval(&rays(5.8, 3.8, 2), [0., 0.], 5.8, 3.8, 2.), 40.0),
            lift(&oval(&rays(7.8, 4.5, 2), [0., 0.], 7.8, 4.5, 2.), 53.5),
            lift(&oval(&rays(4.2, 3.2, 2), [0., 0.], 4.2, 3.2, 2.), 55.5),
        ],
        false,
    );
    // Arms slightly relaxed at sides.
    for &sx in &[-1., 1.] {
        bar_pts(
            m,
            "fabric",
            at(sx * 7.6, 0., 52.5),
            at(sx * 9.0, 0.8, 32.0),
            1.85,
            8,
        );
        m.ball("body", at(sx * 9.1, 1.0, 30.5), 1.5);
    }
    // Neck & head.
    m.lathe("body", [0., 0.], &[[1.8, 55.0], [1.7, 57.8]], 8);
    m.ball("body", at(0., 0.3, 61.5), 3.7);
}

fn add_3d_object(c: &mut Catalog<'_>, row: Row) {
    match row.name {
        "Rabs Skylight Overlay" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[
                ("frame", "metal-black"),
                ("metal", "metal-aluminum"),
                ("glass", "glass-clear"),
            ]);
            c.add(it, |m| {
                // Perimeter aluminum roof flashing apron.
                frame_xy(m, "metal", -18., 18., -28., 28., 0., 0.35, 4.5);
                // Raised black curb frame + sloped cap bezel.
                frame_xy(m, "frame", -14., 14., -24., 24., 0.35, 5.2, 2.0);
                // Insulated clear glazing panel.
                m.block("glass", [-12.2, 12.2], [-22.2, 22.2], [4.0, 5.0]);
            });
        }
        "Rabs Stretchable Column Base" => {
            let it = x_item(row, "Structure/Columns").paint(&[("mantel", "trim-white")]);
            c.add(it, |m| {
                m.block("mantel", [-6., 6.], [-6., 6.], [0., 4.5]);
                m.loft(
                    "mantel",
                    &[
                        lift(&rect(-5.6, 5.6, -5.6, 5.6), 4.5),
                        lift(&rect(-4.8, 4.8, -4.8, 4.8), 7.2),
                    ],
                    false,
                );
                m.block("mantel", [-4.5, 4.5], [-4.5, 4.5], [7.2, 10.0]);
            });
        }
        "Rabs Scupper" => {
            let it = x_item(row, "Structure/Roof & Chimney")
                .wall(108.)
                .paint(&[("metal", "metal-black")]);
            c.add(it, |m| {
                // Wall mounting flange.
                frame_xz(m, "metal", -5., 5., 0., 8., 0., 0.4, 1.25);
                // Rectangular through-wall discharge chute with sloped bottom drip lip.
                m.block("metal", [-3.75, 3.75], [0.4, 11.5], [1.25, 1.65]);
                m.block("metal", [-3.75, -3.35], [0.4, 10.5], [1.65, 6.75]);
                m.block("metal", [3.35, 3.75], [0.4, 10.5], [1.65, 6.75]);
                m.block("metal", [-3.75, 3.75], [0.4, 8.5], [6.35, 6.75]);
            });
        }
        "Rabs Yard Sign" => {
            let it = x_item(row, "Outdoor/Yard and Garden").island().paint(&[
                ("trim", "plastic-white"),
                ("body", "paint-navy"),
                ("metal", "metal-black"),
            ]);
            c.add(it, |m| {
                // Vertical 4x4 white vinyl post + pyramid finial cap + horizontal arm.
                m.block("trim", [-15., -11.], [-2., 2.], [0., 64.]);
                m.loft(
                    "trim",
                    &[
                        lift(&rect(-15.5, -10.5, -2.5, 2.5), 64.),
                        lift(&rect(-13.5, -12.5, -0.5, 0.5), 66.),
                    ],
                    false,
                );
                m.block("trim", [-15., 16.], [-1.5, 1.5], [56., 59.]);
                // Top rider sign bar.
                m.block("body", [-9., 15.], [-0.4, 0.4], [59., 64.]);
                // Hanging sign panel + suspension rings.
                for x in [-6., 12.] {
                    bar_pts(m, "metal", at(x, 0., 56.), at(x, 0., 53.), 0.25, 6);
                }
                m.block("body", [-9., 15.], [-0.4, 0.4], [35., 53.]);
            });
        }
        "Crimped Steel Cable" => {
            let it =
                x_item(row, "Stairs/Handrails & Brackets").paint(&[("metal", "metal-stainless")]);
            c.add(it, |m| {
                // Braided cable run + swaged terminal barrels & eye ends.
                bar_pts(m, "metal", at(-18., 0., 0.6), at(18., 0., 0.6), 0.16, 8);
                for &sx in &[-1., 1.] {
                    let a = sx * 13.5;
                    let b = sx * 17.8;
                    bar_pts(m, "metal", at(a, 0., 0.6), at(b, 0., 0.6), 0.42, 6);
                    m.block(
                        "metal",
                        [(sx * 17.5).min(sx * 19.2), (sx * 17.5).max(sx * 19.2)],
                        [-0.5, 0.5],
                        [0.1, 1.1],
                    );
                }
            });
        }
        "FB (126) 8 INCH HALF FORM" => {
            let it = x_item(row, "Structure/Foundation")
                .paint(&[("body", "rigid-foam"), ("frame", "plastic-black")]);
            c.add(it, |m| draw_icf_form(m, 24.));
        }
        "FB 8 INCH TYP FORM (125) 36 FACE" => {
            let it = x_item(row, "Structure/Foundation")
                .paint(&[("body", "rigid-foam"), ("frame", "plastic-black")]);
            c.add(it, |m| draw_icf_form(m, 36.));
        }
        "FB 8\" STRAIGHT FORM" => {
            let it = x_item(row, "Structure/Foundation")
                .paint(&[("body", "rigid-foam"), ("frame", "plastic-black")]);
            c.add(it, |m| draw_icf_form(m, 48.));
        }
        "3D - ROOF - PURLIN (180 FACES)" => {
            let it = x_item(row, "Structure/Arches & Beams")
                .paint(&[("wood", "lumber-spf"), ("metal", "metal-galvanized")]);
            c.add(it, |m| {
                // 4x6 roof purlin timber + galvanized Simpson-style steel hanger clips at both ends.
                m.block("wood", [-36., 36.], [-1.75, 1.75], [0.25, 5.75]);
                for &sx in &[-1., 1.] {
                    let x0 = if sx < 0. { -36.25 } else { 33.75 };
                    let x1 = if sx < 0. { -33.75 } else { 36.25 };
                    m.block("metal", [x0, x1], [-2.0, 2.0], [0., 0.25]);
                    m.block("metal", [x0, x1], [-2.0, -1.75], [0.25, 5.5]);
                    m.block("metal", [x0, x1], [1.75, 2.0], [0.25, 5.5]);
                    let fx0 = if sx < 0. { -36.5 } else { 36.25 };
                    let fx1 = if sx < 0. { -36.25 } else { 36.5 };
                    m.block("metal", [fx0, fx1], [-3.2, 3.2], [0., 6.0]);
                }
            });
        }
        "Rabs Firewood Stack" => {
            let it = x_item(row, "Fireplaces/Hearths and Accessories")
                .paint(&[("bark", "bark-brown"), ("firewood", "wood-pine")]);
            c.add(it, |m| {
                // 3 stacked rows (5-4-3 pyramid) of compact hexagonal firewood logs.
                for (r, cols) in [5usize, 4, 3].into_iter().enumerate() {
                    for k in 0..cols {
                        let x = (k as f64 - (cols as f64 - 1.) * 0.5) * 5.6;
                        let z = 2.6 + r as f64 * 4.8;
                        let rad = 2.3 + 0.35 * vary(r * 19 + k * 7 + 3);
                        m.tube("bark", &[at(x, -7.8, z), at(x, 7.8, z)], rad, 6);
                        m.tube("firewood", &[at(x, -8.0, z), at(x, 8.0, z)], rad * 0.84, 6);
                    }
                }
            });
        }
        "Rabs Old Shed" => {
            let it = x_item(row, "Outdoor/Garden Structures").island().paint(&[
                ("walls", "siding-shake-gray"),
                ("wood", "wood-driftwood"),
                ("trim", "wood-cedar"),
                ("top", "roof-shingle-weathered"),
                ("glass", "glass-tinted"),
            ]);
            c.add(it, |m| {
                // Rustic garden shed (108" W x 84" D x 102" H).
                m.block("wood", [-54., 54.], [-42., 42.], [0., 4.]);
                m.block("walls", [-52., 52.], [-40., 40.], [4., 76.]);
                let gfill = vec![[-52., 76.], [52., 76.], [0., 99.]];
                m.face("walls", &gfill, -40., 40.);
                let roof = vec![
                    [-60., 72.],
                    [0., 102.],
                    [60., 72.],
                    [55., 69.],
                    [0., 97.],
                    [-55., 69.],
                ];
                m.face("top", &roof, -48., 48.);
                // Double barn doors with Z-brace battens on front face.
                m.block("wood", [-24., -0.5], [40., 41.6], [4., 70.]);
                m.block("wood", [0.5, 24.], [40., 41.6], [4., 70.]);
                for &x in &[-12.25, 12.25] {
                    m.block("trim", [x - 11., x + 11.], [41.5, 42.3], [8., 11.5]);
                    m.block("trim", [x - 11., x + 11.], [41.5, 42.3], [62., 65.5]);
                }
                // Small 4-lite window on right wall.
                m.block("trim", [51.8, 53.2], [-12., 12.], [36., 60.]);
                m.block("glass", [52.8, 53.4], [-9.5, 9.5], [38.5, 57.5]);
            });
        }
        "Rock 2" => {
            let it = x_item(row, "Outdoor/Yard and Garden")
                .island()
                .paint(&[("stone", "stone-fieldstone")]);
            c.add(it, |m| draw_rock(m, 28., 22., 16., 202));
        }
        "Rock 3" => {
            let it = x_item(row, "Outdoor/Yard and Garden")
                .island()
                .paint(&[("stone", "stone-river-rock")]);
            c.add(it, |m| draw_rock(m, 36., 28., 22., 303));
        }
        "Plumbing Vent" => {
            let it = x_item(row, "Mechanical/Plumbing")
                .paint(&[("pipe", "plastic-black"), ("metal", "metal-galvanized")]);
            c.add(it, |m| draw_vent_stack(m, 3.0, 16., false, false));
        }
        "Cap Vent" => {
            let it = x_item(row, "Structure/Roof & Chimney")
                .paint(&[("metal", "metal-galvanized"), ("pipe", "metal-galvanized")]);
            c.add(it, |m| draw_vent_stack(m, 6.0, 6.5, true, false));
        }
        "Eyebrow Vent" => {
            let it = x_item(row, "Structure/Roof & Chimney")
                .paint(&[("metal", "roof-metal-black"), ("mesh", "metal-iron")]);
            c.add(it, |m| {
                // Flat flashing skirt.
                m.block("metal", [-11., 11.], [-9., 9.], [0., 0.35]);
                // Arched eyebrow hood extruded front-to-back with sloped rear.
                let arch_ring = |y: f64, h: f64| -> Vec<P3> {
                    (0..=8)
                        .map(|i| {
                            let a = PI * i as f64 / 8.;
                            at(8.5 * a.cos(), y, 0.35 + h * a.sin())
                        })
                        .collect()
                };
                m.loft("metal", &[arch_ring(-6.5, 1.2), arch_ring(6.0, 8.2)], false);
                // Recessed louver grille at front opening.
                for i in 0..4 {
                    let z = 1.4 + i as f64 * 1.5;
                    let hw = (8.0 * (1. - (z / 8.8).powi(2)).max(0.1).sqrt()).max(2.0);
                    m.block("mesh", [-hw, hw], [5.8, 6.3], [z, z + 0.55]);
                }
            });
        }
        "Main Stack" => {
            let it = x_item(row, "Mechanical/Plumbing")
                .paint(&[("pipe", "metal-iron"), ("metal", "metal-galvanized")]);
            c.add(it, |m| draw_vent_stack(m, 4.0, 24., false, false));
        }
        "Rabs Vent Stack" => {
            let it = x_item(row, "Mechanical/Plumbing")
                .paint(&[("pipe", "plastic-black"), ("metal", "metal-black")]);
            c.add(it, |m| draw_vent_stack(m, 3.0, 18., false, false));
        }
        "Single Stack" => {
            let it = x_item(row, "Mechanical/Plumbing")
                .paint(&[("pipe", "metal-galvanized"), ("metal", "metal-aluminum")]);
            c.add(it, |m| draw_vent_stack(m, 2.0, 14., false, false));
        }
        "Stack w/ Cap" => {
            let it = x_item(row, "Mechanical/Plumbing")
                .paint(&[("pipe", "metal-galvanized"), ("metal", "metal-stainless")]);
            c.add(it, |m| draw_vent_stack(m, 4.0, 18., true, false));
        }
        "Stack w/ Filter" => {
            let it = x_item(row, "Mechanical/Plumbing").paint(&[
                ("pipe", "plastic-black"),
                ("body", "plastic-gray"),
                ("metal", "metal-stainless"),
            ]);
            c.add(it, |m| draw_vent_stack(m, 4.0, 16., false, true));
        }
        "Rabs Wood Column" => {
            let it = x_item(row, "Structure/Columns")
                .paint(&[("wood", "wood-cedar"), ("trim", "wood-oak")]);
            c.add(it, |m| {
                m.block("trim", [-4.5, 4.5], [-4.5, 4.5], [0., 4.0]);
                let q = vec![
                    [-3.4, -3.75],
                    [3.4, -3.75],
                    [3.75, -3.4],
                    [3.75, 3.4],
                    [3.4, 3.75],
                    [-3.4, 3.75],
                    [-3.75, 3.4],
                    [-3.75, -3.4],
                ];
                m.prism("wood", &q, 4.0, 92.0);
                m.block("trim", [-4.5, 4.5], [-4.5, 4.5], [92.0, 96.0]);
            });
        }
        "Pool Grab Bars" => {
            let it = x_item(row, "Outdoor/Pool & Spa")
                .island()
                .paint(&[("metal", "metal-stainless")]);
            c.add(it, |m| {
                for &sx in &[-11., 11.] {
                    m.lathe("metal", [sx, 0.], &[[2.2, 0.], [2.2, 0.5]], 12);
                    m.lathe("metal", [sx, 24.], &[[2.2, 0.], [2.2, 0.5]], 12);
                    let path = [
                        at(sx, 0., 0.3),
                        at(sx, 0., 30.),
                        at(sx, 24., 30.),
                        at(sx, 24., 0.3),
                    ];
                    m.tube("metal", &bend(&path, 5.5), 0.95, 10);
                }
            });
        }
        "Pool Ladder" => {
            let it = x_item(row, "Outdoor/Pool & Spa").island().paint(&[
                ("metal", "metal-stainless"),
                ("pan", "plastic-white"),
                ("rubber", "rubber-black"),
            ]);
            c.add(it, |m| {
                for &sx in &[-10., 10.] {
                    m.lathe("metal", [sx, -10.], &[[2.0, 36.], [2.0, 36.5]], 10);
                    let path = [
                        at(sx, -10., 36.3),
                        at(sx, -10., 56.),
                        at(sx, 6., 56.),
                        at(sx, 6., 2.),
                    ];
                    m.tube("metal", &bend(&path, 4.5), 0.9, 10);
                    // Rubber wall bumper at lower rail tip.
                    m.tube("rubber", &[at(sx, 5.5, 2.5), at(sx, 0.5, 2.5)], 1.2, 8);
                }
                // Three non-slip treads.
                for &z in &[10., 21., 32.] {
                    m.block("pan", [-9.2, 9.2], [4.0, 8.2], [z, z + 1.1]);
                }
            });
        }
        "Rabs Downspout 45" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[("metal", "metal-white")]);
            c.add(it, |m| {
                // 3"x4" rectangular aluminum 45-degree elbow.
                let r0 = lift(&rect(-1.5, 1.5, -2.0, 2.0), 0.);
                let r1 = lift(&rect(-1.5, 1.5, -2.0, 2.0), 4.0);
                let r2 = lift(&rect(-1.5, 1.5, 3.0, 7.0), 9.0);
                let r3 = lift(&rect(-1.5, 1.5, 3.0, 7.0), 13.0);
                m.loft("metal", &[r0, r1, r2, r3], false);
            });
        }
        "Rabs Downspout Straight Section" => {
            let it = x_item(row, "Structure/Roof & Chimney")
                .paint(&[("metal", "metal-white"), ("accent", "metal-aluminum")]);
            c.add(it, |m| {
                m.block("metal", [-1.5, 1.5], [-2.0, 2.0], [0., 72.]);
                for &z in &[14., 58.] {
                    m.block("accent", [-2.6, 2.6], [-2.2, 2.2], [z, z + 1.2]);
                }
            });
        }
        "Mission Tile" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[("flue", "roof-tile-clay")]);
            if row.folder.ends_with("Mission") {
                // Paired pan + cap Mission barrel tile assembly.
                c.add(it, |m| {
                    draw_barrel_tile(m, "flue", 0., -9., 18., 0., 4.1, 3.7, 0.6, true);
                    draw_barrel_tile(m, "flue", 3.6, -9., 18., 1.8, 3.8, 3.4, 0.6, false);
                });
            } else {
                // Single barrel cap component.
                c.add(it, |m| {
                    draw_barrel_tile(m, "flue", 0., -9., 18., 0., 4.0, 3.5, 0.6, false);
                });
            }
        }
        "Mission Tile Inverted" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[("flue", "roof-tile-clay")]);
            c.add(it, |m| {
                draw_barrel_tile(m, "flue", 0., -9., 18., 0., 4.1, 3.6, 0.6, true);
            });
        }
        "Mission Tile Rake Assembly" => {
            let it = x_item(row, "Structure/Roof & Chimney")
                .paint(&[("flue", "roof-tile-clay"), ("wood", "wood-cedar")]);
            c.add(it, |m| {
                // Fascia starter board + two overlapping gable rake barrel tiles.
                m.block("wood", [-4.6, -3.4], [-18., 18.], [0., 6.0]);
                draw_barrel_tile(m, "flue", 0., -18., 18., 2.2, 4.0, 3.5, 0.6, false);
                draw_barrel_tile(m, "flue", 0., -2., 18., 3.0, 4.0, 3.5, 0.6, false);
            });
        }
        "Mission Tile Field" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[("flue", "roof-tile-clay")]);
            c.add(it, |m| {
                // 3-column x 2-course interlocking Spanish barrel tile field.
                for row_i in 0..2 {
                    let y0 = -16. + row_i as f64 * 15.;
                    let z = row_i as f64 * 1.4;
                    for col in 0..3 {
                        let x = (col as f64 - 1.) * 9.0;
                        draw_barrel_tile(m, "flue", x, y0, 17., z, 3.8, 3.4, 0.55, true);
                    }
                    for col in 0..2 {
                        let x = (col as f64 - 0.5) * 9.0;
                        draw_barrel_tile(m, "flue", x, y0, 17., z + 1.8, 3.8, 3.4, 0.55, false);
                    }
                }
            });
        }
        "Mission Tile Rake Left" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[("flue", "roof-tile-clay")]);
            c.add(it, |m| {
                draw_barrel_tile(m, "flue", 0., -9., 18., 2.5, 4.0, 3.5, 0.6, false);
                // Left vertical gable-rake return skirt.
                m.block("flue", [-4.0, -3.3], [-9., 9.], [0., 3.1]);
            });
        }
        "Mission Tile Rake Right" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[("flue", "roof-tile-clay")]);
            c.add(it, |m| {
                draw_barrel_tile(m, "flue", 0., -9., 18., 2.5, 4.0, 3.5, 0.6, false);
                // Right vertical gable-rake return skirt.
                m.block("flue", [3.3, 4.0], [-9., 9.], [0., 3.1]);
            });
        }
        "Mission Tile Ridge" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[("flue", "roof-tile-clay")]);
            c.add(it, |m| {
                draw_barrel_tile(m, "flue", 0., -9., 18., 0., 5.0, 4.5, 0.65, false);
            });
        }
        "Mission Tile Ridge Open" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[("flue", "roof-tile-clay")]);
            c.add(it, |m| {
                draw_barrel_tile(m, "flue", 0., -9., 18., 0., 5.2, 5.2, 0.6, false);
            });
        }
        "Mission Tile Ridge Solid" => {
            let it = x_item(row, "Structure/Roof & Chimney")
                .paint(&[("flue", "roof-tile-clay"), ("crown", "stucco-tan")]);
            c.add(it, |m| {
                draw_barrel_tile(m, "flue", 0., -9., 18., 0., 5.0, 4.6, 0.65, false);
                // Mortared closed front ridge end cap.
                let cap: Vec<P2> = (0..=8)
                    .map(|i| {
                        let a = PI * i as f64 / 8.;
                        [4.3 * a.cos(), 4.3 * a.sin()]
                    })
                    .collect();
                m.face("crown", &cap, 8.2, 9.0);
            });
        }
        "Rabs Main Feeder Line Only" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[("pipe", "rubber-black")]);
            c.add(it, |m| draw_feeder_line(m, 96., 0));
        }
        "Rabs Main Feeder Line Only Long" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[("pipe", "rubber-black")]);
            c.add(it, |m| draw_feeder_line(m, 168., 0));
        }
        "Rabs Main Feeder Line Only Extra Long" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[("pipe", "rubber-black")]);
            c.add(it, |m| draw_feeder_line(m, 264., 0));
        }
        "Rabs Long Main Feeder With Tensioner" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[
                ("pipe", "rubber-black"),
                ("metal", "metal-galvanized"),
                ("body", "ceramic-white"),
            ]);
            c.add(it, |m| draw_feeder_line(m, 168., 1));
        }
        "Rabs Main Feeder With Tension Tie" => {
            let it = x_item(row, "Structure/Roof & Chimney").paint(&[
                ("pipe", "rubber-black"),
                ("metal", "metal-galvanized"),
                ("body", "ceramic-white"),
            ]);
            c.add(it, |m| draw_feeder_line(m, 96., 2));
        }
        "Rabs Downtown Piedmont Accessory House" => {
            let it = x_item(row, "Outdoor/Garden Structures").island().paint(&[
                ("walls", "siding-lap-sage"),
                ("trim", "trim-white"),
                ("top", "roof-shingle-charcoal"),
                ("wood", "door-oak"),
                ("glass", "glass-tinted"),
            ]);
            c.add(it, |m| draw_accessory_house(m, 0));
        }
        "Rabs Hampel Hillside Accessory House" => {
            let it = x_item(row, "Outdoor/Garden Structures").island().paint(&[
                ("walls", "siding-board-batten-black"),
                ("wood", "wood-cedar"),
                ("concrete", "concrete"),
                ("top", "roof-metal-black"),
                ("glass", "glass-tinted"),
                ("frame", "window-frame-black"),
            ]);
            c.add(it, |m| draw_accessory_house(m, 1));
        }
        "Rabs Johnson Accessory House" => {
            let it = x_item(row, "Outdoor/Garden Structures").island().paint(&[
                ("walls", "siding-board-batten-white"),
                ("top", "roof-metal-black"),
                ("frame", "window-frame-black"),
                ("glass", "glass-tinted"),
                ("concrete", "concrete-broom"),
            ]);
            c.add(it, |m| draw_accessory_house(m, 2));
        }
        "2003 SUBARU IMPREZA WRX" => {
            let it = x_item(row, "Furniture/Garage").island().paint(&[
                ("body", "furn-car-paint-blue"),
                ("glass", "furn-car-glass"),
                ("rubber", "rubber-black"),
                ("brass", "metal-gold"),
                ("light", "furn-headlight"),
                ("accent", "furn-taillight"),
                ("frame", "plastic-black"),
            ]);
            c.add(it, draw_wrx);
        }
        "YAMAHA R6" => {
            let it = x_item(row, "Furniture/Garage").island().paint(&[
                ("body", "furn-car-paint-blue"),
                ("frame", "metal-black"),
                ("rubber", "rubber-black"),
                ("metal", "metal-aluminum"),
                ("glass", "glass-tinted"),
                ("seat", "leather-black"),
            ]);
            c.add(it, draw_r6);
        }
        "Dewalt+DWE7490+Tablesaw" => {
            let it = x_item(row, "Furniture/Garage").island().paint(&[
                ("body", "paint-yellow"),
                ("metal", "metal-aluminum"),
                ("frame", "metal-black"),
                ("glass", "acrylic-clear"),
            ]);
            c.add(it, draw_tablesaw);
        }
        "Makit Air Compressor" => {
            let it = x_item(row, "Furniture/Garage").island().paint(&[
                ("body", "paint-teal"),
                ("frame", "metal-black"),
                ("metal", "metal-chrome"),
                ("rubber", "rubber-black"),
            ]);
            c.add(it, draw_compressor);
        }
        "Joni Unprocessed" => {
            let it = x_item(row, "Decor/Accessories").island().paint(&[
                ("body", "paint-light-gray"),
                ("fabric", "fabric-chambray"),
                ("seat", "fabric-charcoal"),
            ]);
            c.add(it, draw_person);
        }
        _ => {
            let it =
                x_item(row, "Structure/Trim & Millwork").paint(&[("body", "paint-light-gray")]);
            c.add(it, |m| m.block("body", [-6., 6.], [-6., 6.], [0., 12.]));
        }
    }
}

// ============================================================================
// Millwork Helpers (used by 166 Millwork rows)
// ============================================================================

fn draw_chain_section(
    m: &mut Mesh,
    slot: &'static str,
    links: usize,
    with_cord: bool,
    link_h: f64,
) {
    let w = link_h * 0.42;
    let r = (link_h * 0.085).clamp(0.08, 0.16);
    for i in 0..links {
        let z0 = i as f64 * (link_h * 0.72);
        let z1 = z0 + link_h;
        let turn = if i % 2 == 0 { 0. } else { FRAC_PI_2 };
        m.place(at(0., 0., 0.), turn, |m| {
            let pts = [
                at(-w * 0.5, 0., z0 + w * 0.4),
                at(-w * 0.5, 0., z1 - w * 0.4),
                at(0., 0., z1),
                at(w * 0.5, 0., z1 - w * 0.4),
                at(w * 0.5, 0., z0 + w * 0.4),
                at(0., 0., z0),
            ];
            m.hoop(slot, &pts, r, 6);
        });
    }
    if with_cord {
        let top = (links as f64 - 1.) * (link_h * 0.72) + link_h + 0.3;
        let cord: Vec<P3> = (0..=6)
            .map(|i| {
                let t = i as f64 / 6.;
                let s = (t * PI * 3.).sin() * (w * 0.25);
                at(s, 0.12 * (t * PI * 3.).cos(), lerp(-0.2, top, t))
            })
            .collect();
        m.tube("pipe", &cord, 0.14, 6);
    }
}

fn draw_closet_bracket(m: &mut Mesh, slot: &'static str, x: f64, d: f64, z_top: f64) {
    // Wall cleat + top support arm + diagonal brace.
    m.block(slot, [x - 0.35, x + 0.35], [0., 0.85], [z_top - 10., z_top]);
    m.block(
        slot,
        [x - 0.35, x + 0.35],
        [0.85, d - 1.0],
        [z_top - 0.85, z_top],
    );
    bar_pts(
        m,
        slot,
        at(x, 0.85, z_top - 9.0),
        at(x, d - 2.0, z_top - 0.8),
        0.32,
        6,
    );
}

fn draw_closet_assembly(
    m: &mut Mesh,
    w: f64,
    d: f64,
    center_sup: bool,
    end_panel: bool,
    corner_mode: usize, // 0 = straight, 1 = L-corner, 2 = double-corner U
) {
    let hw = w * 0.5;
    let z_shelf = 12.;
    let z_rod = 9.0;
    let rod_y = d * 0.65;

    match corner_mode {
        0 => {
            // Straight closet shelf + full rod + end flanges.
            m.block("cabinet", [-hw, hw], [0., d], [z_shelf, z_shelf + 0.85]);
            bar_pts(
                m,
                "metal",
                at(-hw + 0.4, rod_y, z_rod),
                at(hw - 0.4, rod_y, z_rod),
                0.65,
                10,
            );
            for &sx in &[-hw + 0.4, hw - 0.4] {
                m.block(
                    "metal",
                    [sx - 0.4, sx + 0.4],
                    [rod_y - 1.1, rod_y + 1.1],
                    [z_rod - 1.1, z_rod + 1.1],
                );
            }
            if center_sup {
                draw_closet_bracket(m, "metal", 0., d, z_shelf);
            }
            if end_panel {
                m.block("cabinet", [hw - 0.85, hw], [0., d], [0., z_shelf]);
            }
        }
        1 => {
            // L-shaped corner closet shelf + perpendicular rods + corner support brackets.
            m.block("cabinet", [-18., 18.], [0., d], [z_shelf, z_shelf + 0.85]);
            m.block(
                "cabinet",
                [-18., -18. + d],
                [d, 36.],
                [z_shelf, z_shelf + 0.85],
            );
            bar_pts(
                m,
                "metal",
                at(-18. + rod_y, rod_y, z_rod),
                at(17.5, rod_y, z_rod),
                0.65,
                8,
            );
            bar_pts(
                m,
                "metal",
                at(-18. + rod_y, rod_y, z_rod),
                at(-18. + rod_y, 35.5, z_rod),
                0.65,
                8,
            );
            draw_closet_bracket(m, "metal", 0., d, z_shelf);
            m.place(at(-18., 24., 0.), -FRAC_PI_2, |m| {
                draw_closet_bracket(m, "metal", 0., d, z_shelf);
            });
        }
        _ => {
            // Double-corner U-shaped closet shelf + three connected rod runs + supports.
            m.block("cabinet", [-30., 30.], [0., d], [z_shelf, z_shelf + 0.85]);
            m.block(
                "cabinet",
                [-30., -30. + d],
                [d, 36.],
                [z_shelf, z_shelf + 0.85],
            );
            m.block(
                "cabinet",
                [30. - d, 30.],
                [d, 36.],
                [z_shelf, z_shelf + 0.85],
            );
            bar_pts(
                m,
                "metal",
                at(-30. + rod_y, rod_y, z_rod),
                at(30. - rod_y, rod_y, z_rod),
                0.65,
                8,
            );
            bar_pts(
                m,
                "metal",
                at(-30. + rod_y, rod_y, z_rod),
                at(-30. + rod_y, 35.5, z_rod),
                0.65,
                8,
            );
            bar_pts(
                m,
                "metal",
                at(30. - rod_y, rod_y, z_rod),
                at(30. - rod_y, 35.5, z_rod),
                0.65,
                8,
            );
            draw_closet_bracket(m, "metal", 0., d, z_shelf);
            m.place(at(-30., 24., 0.), -FRAC_PI_2, |m| {
                draw_closet_bracket(m, "metal", 0., d, z_shelf);
            });
            m.place(at(30., 24., 0.), FRAC_PI_2, |m| {
                draw_closet_bracket(m, "metal", 0., d, z_shelf);
            });
        }
    }
}

fn draw_drawer_box(
    m: &mut Mesh,
    w: f64,
    d: f64,
    h: f64,
    scoop: bool,
    dividers: bool,
    dovetail: bool,
    u_split: bool,
) {
    let hw = w * 0.5;
    let hd = d * 0.5;
    let t = 0.625;
    if u_split {
        // U-shaped vanity sink drawer box split around central plumbing drain cutout.
        let cw = 4.5; // half-width of 9" cutout
        let cd = 1.0; // back cutout runs from y=-hd to y=cd
                      // Left wing bottom & walls.
        m.block("wood", [-hw + t, -cw], [-hd + t, hd - t], [0.25, 0.75]);
        // Right wing bottom & walls.
        m.block("wood", [cw, hw - t], [-hd + t, hd - t], [0.25, 0.75]);
        // Front bridge bottom.
        m.block("wood", [-cw, cw], [cd, hd - t], [0.25, 0.75]);
        // Outer side walls & front wall.
        m.block("wood", [-hw, -hw + t], [-hd, hd], [0., h]);
        m.block("wood", [hw - t, hw], [-hd, hd], [0., h]);
        m.block("wood", [-hw + t, hw - t], [hd - t, hd], [0., h]);
        // Back partial walls flanking the U-cutout.
        m.block("wood", [-hw + t, -cw], [-hd, -hd + t], [0., h]);
        m.block("wood", [cw, hw - t], [-hd, -hd + t], [0., h]);
        // Inner U-cutout surround walls.
        m.block("wood", [-cw - t, -cw], [-hd + t, cd + t], [0., h]);
        m.block("wood", [cw, cw + t], [-hd + t, cd + t], [0., h]);
        m.block("wood", [-cw, cw], [cd, cd + t], [0., h]);
        return;
    }

    // Bottom panel.
    m.block("wood", [-hw + t, hw - t], [-hd + t, hd - t], [0.25, 0.75]);
    // Left, right, and back walls.
    m.block("wood", [-hw, -hw + t], [-hd, hd], [0., h]);
    m.block("wood", [hw - t, hw], [-hd, hd], [0., h]);
    m.block("wood", [-hw + t, hw - t], [-hd, -hd + t], [0., h]);

    if scoop {
        // Front wall with centered ergonomic finger-pull cutout scoop.
        let prof = vec![
            [-hw + t, 0.],
            [hw - t, 0.],
            [hw - t, h],
            [4.5, h],
            [3.2, (h - 1.35).max(1.2)],
            [-3.2, (h - 1.35).max(1.2)],
            [-4.5, h],
            [-hw + t, h],
        ];
        m.face("wood", &prof, hd - t, hd);
    } else {
        m.block("wood", [-hw + t, hw - t], [hd - t, hd], [0., h]);
    }

    if dividers {
        // 5-compartment cutlery organizer divider grid.
        let dh = (h - 0.6).max(1.5);
        m.block(
            "wood",
            [-hw + t, hw - t],
            [-hd + 5.5, -hd + 6.0],
            [0.75, dh],
        );
        for i in 1..4 {
            let x = lerp(-hw + t, hw - t, i as f64 / 4.);
            m.block(
                "wood",
                [x - 0.25, x + 0.25],
                [-hd + 6.0, hd - t],
                [0.75, dh],
            );
        }
    }

    if dovetail {
        // Contrasting walnut corner dovetail pin accents at front corners.
        for &sx in &[-1., 1.] {
            let x0 = if sx < 0. { -hw - 0.05 } else { hw - t };
            let x1 = if sx < 0. { -hw + t } else { hw + 0.05 };
            for i in 0..3 {
                let z = 0.8 + i as f64 * (h - 1.6) / 2.5;
                m.block("trim", [x0, x1], [hd - t - 0.05, hd + 0.05], [z, z + 0.6]);
            }
        }
    }
}

fn draw_wine_bottle(m: &mut Mesh, x: f64, y: f64, z: f64, tilt_deg: f64) {
    m.place(at(x, y, z), 0., |m| {
        m.tilt(at(0., 0., 0.), tilt_deg.to_radians(), |m| {
            // Bottle lying along Y (base at -Y, neck at +Y).
            m.tube("glass", &[at(0., -5.2, 0.), at(0., 1.8, 0.)], 1.45, 8);
            m.tube("glass", &[at(0., 1.8, 0.), at(0., 5.2, 0.)], 0.55, 8);
        });
    });
}

fn draw_wine_shelf(
    m: &mut Mesh,
    w: f64,
    d: f64,
    tiers: usize,
    slanted: bool,
    drawer_sides: bool,
    with_bottles: bool,
) {
    let hw = w * 0.5;
    let hd = d * 0.5;
    let tier_h = 5.5;
    let cols = ((w - 2.) / 4.2).floor().clamp(3., 6.) as usize;

    for t in 0..tiers {
        let z0 = t as f64 * tier_h;
        if slanted {
            let prof = vec![[-hd, z0 + 1.8], [hd, z0], [hd, z0 + 0.75], [-hd, z0 + 2.55]];
            m.run("wood", &prof, -hw, hw);
            // Front bottle retention lip.
            m.block("wood", [-hw, hw], [hd - 0.75, hd], [z0 + 0.75, z0 + 2.1]);
        } else {
            m.block("wood", [-hw, hw], [-hd, hd], [z0, z0 + 0.75]);
            // Cradle support rails.
            m.block(
                "wood",
                [-hw + 0.75, hw - 0.75],
                [-hd + 2.5, -hd + 3.5],
                [z0 + 0.75, z0 + 1.7],
            );
            m.block(
                "wood",
                [-hw + 0.75, hw - 0.75],
                [hd - 3.5, hd - 2.5],
                [z0 + 0.75, z0 + 1.5],
            );
        }
        if with_bottles {
            for i in 0..cols {
                let x = lerp(-hw + 2.5, hw - 2.5, i as f64 / (cols - 1).max(1) as f64);
                let bz = if slanted { z0 + 2.4 } else { z0 + 2.75 };
                draw_wine_bottle(m, x, 0., bz, if slanted { -9. } else { 0. });
            }
        }
    }
    if tiers > 1 || drawer_sides {
        let top_h = if drawer_sides {
            5.2
        } else {
            tiers as f64 * tier_h
        };
        m.block("wood", [-hw, -hw + 0.75], [-hd, hd], [0., top_h]);
        m.block("wood", [hw - 0.75, hw], [-hd, hd], [0., top_h]);
        if drawer_sides {
            m.block(
                "wood",
                [-hw + 0.75, hw - 0.75],
                [-hd, -hd + 0.75],
                [0., top_h],
            );
            m.block("wood", [-hw + 0.75, hw - 0.75], [hd - 0.75, hd], [0., 2.4]);
        }
    }
}

fn draw_plate_stack(
    m: &mut Mesh,
    slot: &'static str,
    x: f64,
    y: f64,
    z0: f64,
    r: f64,
    count: usize,
) {
    let h = count as f64 * 0.65;
    m.lathe(
        slot,
        [x, y],
        &[
            [r * 0.72, z0],
            [r, z0 + 0.45],
            [r, z0 + h],
            [r * 0.82, z0 + h + 0.18],
        ],
        12,
    );
}

fn draw_bowl_stack(
    m: &mut Mesh,
    slot: &'static str,
    x: f64,
    y: f64,
    z0: f64,
    r: f64,
    count: usize,
) {
    let h = 2.2 + count as f64 * 0.9;
    m.lathe(
        slot,
        [x, y],
        &[
            [r * 0.55, z0],
            [r * 0.92, z0 + 1.8],
            [r, z0 + h],
            [r * 0.85, z0 + h + 0.15],
        ],
        12,
    );
}

fn draw_mug(m: &mut Mesh, slot: &'static str, x: f64, y: f64, z0: f64) {
    m.lathe(
        slot,
        [x, y],
        &[[1.55, z0], [1.65, z0 + 3.8], [1.45, z0 + 3.9]],
        10,
    );
}

fn draw_jar(m: &mut Mesh, x: f64, y: f64, z0: f64, r: f64, h: f64) {
    m.lathe(
        "glass",
        [x, y],
        &[[r, z0], [r, z0 + h - 0.8], [r * 0.78, z0 + h]],
        10,
    );
    m.lathe(
        "wood",
        [x, y],
        &[[r * 0.86, z0 + h - 0.1], [r * 0.86, z0 + h + 0.75]],
        10,
    );
}

fn draw_book_row(m: &mut Mesh, x0: f64, x1: f64, y: f64, z0: f64, seed: usize, lean: bool) {
    let count = (((x1 - x0) / 1.45).floor() as usize).clamp(3, 10);
    let step = (x1 - x0) / count as f64;
    let slots = ["fabric", "body", "accent"];
    for i in 0..count {
        let bx = x0 + i as f64 * step;
        let bh = 7.5 + 3.2 * vary(seed * 31 + i * 7);
        let bd = 6.2 + 2.2 * vary(seed * 17 + i * 11);
        let s = slots[(seed + i) % 3];
        if lean && i == count - 1 {
            // Final volume leaning slightly inward.
            let prof = vec![
                [bx + 0.1, z0],
                [bx + step - 0.1, z0],
                [bx + step + 1.8, z0 + bh],
                [bx + 1.8, z0 + bh],
            ];
            m.face(s, &prof, y - bd * 0.5, y + bd * 0.5);
        } else {
            m.block(
                s,
                [bx + 0.08, bx + step - 0.08],
                [y - bd * 0.5, y + bd * 0.5],
                [z0, z0 + bh],
            );
        }
    }
}

fn draw_shelf_board(
    m: &mut Mesh,
    w: f64,
    d: f64,
    thick: f64,
    glass: bool,
    pins: bool,
    bevel: bool,
    supports: bool,
) -> f64 {
    let hw = w * 0.5;
    let slot = if glass { "glass" } else { "wood" };
    let z0 = if supports {
        6.0
    } else if pins {
        0.45
    } else {
        0.
    };
    if bevel {
        let prof = vec![
            [0., z0],
            [d - 0.5, z0],
            [d, z0 + thick * 0.5],
            [d - 0.35, z0 + thick],
            [0., z0 + thick],
        ];
        m.run(slot, &prof, -hw, hw);
    } else {
        m.block(slot, [-hw, hw], [0., d], [z0, z0 + thick]);
    }
    if pins {
        for &sx in &[-hw + 0.3, hw - 0.3] {
            for &py in &[2.0, d - 2.0] {
                m.block(
                    "metal",
                    [sx - 0.3, sx + 0.3],
                    [py - 0.4, py + 0.4],
                    [z0 - 0.45, z0],
                );
            }
        }
    }
    if supports {
        for &sx in &[-hw + 4.5, hw - 4.5] {
            let tri = vec![
                [0., 0.],
                [0.85, 0.],
                [d - 1.5, z0 - 0.7],
                [d - 1.5, z0],
                [0., z0],
            ];
            m.run("frame", &tri, sx - 0.45, sx + 0.45);
        }
    }
    z0 + thick
}

fn draw_lemans_shelf(m: &mut Mesh, w: f64, d: f64, left: bool) {
    // Kidney-shaped blind-corner pull-out swing tray.
    let s = if left { 1. } else { -1. };
    let hw = w * 0.5;
    let hd = d * 0.5;
    let pts: Vec<P2> = vec![
        [s * (-hw), -hd * 0.25],
        [s * (-hw * 0.85), hd * 0.65],
        [s * (-hw * 0.25), hd],
        [s * (hw * 0.45), hd * 0.92],
        [s * hw, hd * 0.35],
        [s * hw, -hd * 0.35],
        [s * (hw * 0.62), -hd],
        [s * (hw * 0.05), -hd * 0.85],
        [s * (-hw * 0.32), -hd * 0.42],
        [s * (-hw * 0.78), -hd * 0.65],
    ];
    let pts = if area2(&pts) < 0. {
        pts.into_iter().rev().collect()
    } else {
        pts
    };
    m.prism("cabinet", &pts, 0., 0.75);
    // Chrome gallery rail following perimeter.
    let rail: Vec<P3> = pts
        .iter()
        .map(|p| at(p[0] * 0.94, p[1] * 0.94, 2.35))
        .collect();
    m.hoop("metal", &rail, 0.22, 6);
    for &idx in &[0usize, 2, 4, 6, 8] {
        let p = pts[idx];
        bar_pts(
            m,
            "metal",
            at(p[0] * 0.94, p[1] * 0.94, 0.75),
            at(p[0] * 0.94, p[1] * 0.94, 2.35),
            0.2,
            6,
        );
    }
}

fn draw_sofa_cushion(m: &mut Mesh, w: f64, d: f64, h: f64, tilt_back: bool) {
    let hw = w * 0.5;
    let hd = d * 0.5;
    if tilt_back {
        m.tilt(at(0., 0., 0.), -0.18, |m| {
            m.soft("fabric", [-hw, hw], [-hd, hd], [0., h], 1.6);
        });
    } else {
        m.soft("fabric", [-hw, hw], [-hd, hd], [0., h], 1.4);
    }
}

fn draw_pillow(m: &mut Mesh, w: f64, d: f64, h: f64, yaw_deg: f64, y_off: f64) {
    let hw = w * 0.5;
    let hd = d * 0.5;
    m.place(at(0., y_off, 0.), yaw_deg.to_radians(), |m| {
        m.tilt(at(0., 0., 0.), -0.16, |m| {
            // Gently puffed pillow lofted bottom-to-top.
            let ring = |s: f64, dt: f64, z: f64| {
                lift(
                    &rounded(
                        -hw * s,
                        hw * s,
                        -hd * dt,
                        hd * dt,
                        (hd * dt * 0.8).max(0.15),
                        2,
                    ),
                    z,
                )
            };
            m.loft(
                "fabric",
                &[
                    ring(0.92, 0.25, 0.0),
                    ring(1.0, 0.95, h * 0.28),
                    ring(1.0, 1.0, h * 0.50),
                    ring(1.0, 0.92, h * 0.72),
                    ring(0.92, 0.25, h),
                ],
                false,
            );
        });
    });
}

fn draw_louver_vent(m: &mut Mesh, w: f64, d: f64, h: f64, slats_n: usize, cabinet_foot: bool) {
    let hw = w * 0.5;
    let frame_slot = if cabinet_foot { "cabinet" } else { "metal" };
    frame_xz(m, frame_slot, -hw, hw, 0., h, 0., d, 0.85);
    if cabinet_foot {
        // Flanking base cabinet foot stiles.
        m.block("cabinet", [-hw, -hw + 2.5], [0., d + 0.5], [0., h]);
        m.block("cabinet", [hw - 2.5, hw], [0., d + 0.5], [0., h]);
    }
    let inner_x = if cabinet_foot { hw - 2.6 } else { hw - 0.9 };
    for i in 0..slats_n {
        let z = lerp(1.1, h - 1.1, i as f64 / (slats_n - 1).max(1) as f64);
        let prof = vec![
            [0.2, z + 0.25],
            [d - 0.15, z - 0.25],
            [d - 0.15, z - 0.05],
            [0.2, z + 0.45],
        ];
        m.run("frame", &prof, -inner_x, inner_x);
    }
}

fn draw_hood_insert(m: &mut Mesh, w: f64, d: f64, h: f64, baffles: usize) {
    let hw = w * 0.5;
    let hd = d * 0.5;
    // Lower flush mounting flange + upper plenum housing.
    m.block("metal", [-hw, hw], [-hd, hd], [0., 1.2]);
    m.block(
        "metal",
        [-hw + 1.2, hw - 1.2],
        [-hd + 1.2, hd - 1.2],
        [1.2, h],
    );
    // Angled stainless grease baffle filter panels.
    let bw = (w - 4.0) / baffles as f64;
    for i in 0..baffles {
        let x0 = -hw + 2.0 + i as f64 * bw + 0.25;
        let x1 = x0 + bw - 0.5;
        let prof = vec![
            [-hd + 3.0, 2.2],
            [hd - 3.5, 0.6],
            [hd - 3.5, 1.3],
            [-hd + 3.0, 2.9],
        ];
        m.run("metal", &prof, x0, x1);
    }
    // Dual recessed LED task lights at front rail.
    for &lx in &[-hw * 0.5, hw * 0.5] {
        m.lathe("light", [lx, hd - 1.8], &[[1.1, -0.05], [1.1, 0.25]], 10);
    }
}

fn draw_window_frame(m: &mut Mesh, w: f64, d: f64, h: f64, sill: bool, muntin: bool) {
    let hw = w * 0.5;
    let hd = d * 0.5;
    // Outer jamb/head/sill frame.
    frame_xz(m, "frame", -hw, hw, 0., h, -hd, hd, 2.2);
    if sill {
        // Projecting sloped window sill nose.
        let sp = vec![[-hd, 0.], [hd + 1.2, -0.4], [hd + 1.2, 0.9], [-hd, 1.3]];
        m.run("frame", &sp, -hw - 1.0, hw + 1.0);
    }
    // Inner glazed pane.
    m.block(
        "glass",
        [-hw + 2.1, hw - 2.1],
        [-0.25, 0.25],
        [2.1, h - 2.1],
    );
    if muntin {
        m.block(
            "frame",
            [-hw + 2.1, hw - 2.1],
            [-0.55, 0.55],
            [h * 0.5 - 0.45, h * 0.5 + 0.45],
        );
    }
}

fn draw_post_footing(m: &mut Mesh, style: usize) {
    // 0 = Realistic Post with Footing (round concrete pier + flared spread + galv base)
    // 1 = Column Post With CC and BC (6x6 timber + galv top CC + bottom BC saddles)
    // 2 = Post with Footing and Through Bolt (square concrete pier + black knife plate + hex bolts)
    match style {
        0 => {
            // Flared spread footing + 12" cylindrical concrete pier.
            m.lathe(
                "concrete",
                [0., 0.],
                &[[9.0, 0.], [9.0, 5.0], [6.0, 7.0], [6.0, 18.0]],
                14,
            );
            // Galvanized steel post base saddle.
            m.block("metal", [-3.1, 3.1], [-3.1, 3.1], [18.0, 19.0]);
            m.block("metal", [-3.1, -2.75], [-2.5, 2.5], [19.0, 23.0]);
            m.block("metal", [2.75, 3.1], [-2.5, 2.5], [19.0, 23.0]);
            // 6x6 treated structural timber post.
            m.block("wood", [-2.75, 2.75], [-2.75, 2.75], [19.0, 96.0]);
        }
        1 => {
            // 6x6 structural post with Simpson BC base connector & CC column cap.
            m.block("wood", [-2.75, 2.75], [-2.75, 2.75], [0.4, 91.5]);
            // Bottom BC saddle.
            m.block("metal", [-3.1, 3.1], [-3.1, 3.1], [0., 0.4]);
            m.block("metal", [-3.1, -2.75], [-2.8, 2.8], [0.4, 5.5]);
            m.block("metal", [2.75, 3.1], [-2.8, 2.8], [0.4, 5.5]);
            // Top CC beam saddle cap (wider U-channel for carrying beam).
            m.block("metal", [-3.1, 3.1], [-3.1, 3.1], [86.0, 91.8]);
            m.block("metal", [-6.5, 6.5], [-3.1, 3.1], [91.5, 92.0]);
            m.block("metal", [-6.5, 6.5], [-3.1, -2.75], [92.0, 97.5]);
            m.block("metal", [-6.5, 6.5], [2.75, 3.1], [92.0, 97.5]);
        }
        _ => {
            // Square concrete pier footing + black steel U-bracket + hex through-bolts.
            m.block("concrete", [-7., 7.], [-7., 7.], [0., 16.0]);
            m.block("frame", [-3.2, 3.2], [-3.2, 3.2], [16.0, 16.6]);
            m.block("frame", [-3.2, -2.75], [-2.8, 2.8], [16.6, 23.5]);
            m.block("frame", [2.75, 3.2], [-2.8, 2.8], [16.6, 23.5]);
            // Twin hex through-bolts passing across post base.
            for &bz in &[19.0, 21.8] {
                bar_pts(m, "frame", at(-3.7, 0., bz), at(3.7, 0., bz), 0.45, 6);
            }
            m.block("wood", [-2.75, 2.75], [-2.75, 2.75], [16.6, 94.0]);
        }
    }
}

fn draw_railing_panel(m: &mut Mesh, style: &str) {
    match style {
        "daoust-42" | "cable-42" | "cable-36" | "cable-42-mid" => {
            let w = if style == "cable-42-mid" { 72. } else { 48. };
            let h = if style == "cable-36" { 36. } else { 42. };
            let hw = w * 0.5;
            // Top cap rail + bottom rail + end stiles.
            if style == "daoust-42" {
                m.block("wood", [-hw, hw], [-1.35, 1.35], [h - 1.5, h]);
                m.block("frame", [-hw, hw], [-0.9, 0.9], [h - 2.6, h - 1.5]);
            } else {
                m.block("frame", [-hw, hw], [-1.0, 1.0], [h - 1.6, h]);
            }
            m.block("frame", [-hw, hw], [-0.85, 0.85], [2.5, 3.7]);
            m.block("frame", [-hw, -hw + 1.2], [-0.85, 0.85], [2.5, h - 1.5]);
            m.block("frame", [hw - 1.2, hw], [-0.85, 0.85], [2.5, h - 1.5]);
            if style == "cable-42-mid" {
                m.block("frame", [-0.6, 0.6], [-0.85, 0.85], [0., h - 1.5]);
            }
            let cables = if h >= 40. { 11 } else { 9 };
            for i in 0..cables {
                let z = lerp(5.5, h - 3.5, i as f64 / (cables - 1) as f64);
                bar_pts(
                    m,
                    "metal",
                    at(-hw + 1.0, 0., z),
                    at(hw - 1.0, 0., z),
                    0.14,
                    6,
                );
            }
        }
        "cable-stair" => {
            // Sloped staircase cable railing panel (32-degree incline).
            let hw = 24.;
            let rise = 28.;
            let h = 36.;
            // Sloped top and bottom rails.
            let top = vec![
                [-hw, h - 1.6],
                [hw, h + rise - 1.6],
                [hw, h + rise],
                [-hw, h],
            ];
            let bot = vec![[-hw, 2.5], [hw, 2.5 + rise], [hw, 3.7 + rise], [-hw, 3.7]];
            m.face("frame", &top, -1.0, 1.0);
            m.face("frame", &bot, -0.85, 0.85);
            // Vertical end stiles.
            m.block("frame", [-hw, -hw + 1.2], [-0.85, 0.85], [2.5, h]);
            m.block(
                "frame",
                [hw - 1.2, hw],
                [-0.85, 0.85],
                [2.5 + rise, h + rise],
            );
            // 8 parallel sloped stainless cables.
            for i in 0..8 {
                let z0 = lerp(6.0, h - 3.5, i as f64 / 7.);
                bar_pts(
                    m,
                    "metal",
                    at(-hw + 1.0, 0., z0),
                    at(hw - 1.0, 0., z0 + rise),
                    0.14,
                    6,
                );
            }
        }
        "arches" => {
            // 48" W x 36" H wrought-iron panel with 4 repeating top arches.
            frame_xz(m, "frame", -24., 24., 2.5, 36., -0.75, 0.75, 1.25);
            for i in 0..4 {
                let cx = -18. + i as f64 * 12.;
                let x0 = cx - 6.;
                let x1 = cx + 6.;
                m.block("frame", [x0 - 0.35, x0 + 0.35], [-0.4, 0.4], [3.5, 28.5]);
                if i == 3 {
                    m.block("frame", [x1 - 0.35, x1 + 0.35], [-0.4, 0.4], [3.5, 28.5]);
                }
                let arc_pts: Vec<P3> = (0..=8)
                    .map(|k| {
                        let a = PI * k as f64 / 8.;
                        at(cx - 5.8 * a.cos(), 0., 28.5 + 5.8 * a.sin())
                    })
                    .collect();
                m.tube("frame", &arc_pts, 0.38, 6);
            }
        }
        "avalon" | "avalon-v2" => {
            let h = if style == "avalon-v2" { 42. } else { 36. };
            let frieze = h - 7.5;
            frame_xz(m, "frame", -24., 24., 2.5, h, -0.8, 0.8, 1.25);
            m.block("frame", [-23., 23.], [-0.65, 0.65], [frieze, frieze + 1.0]);
            if style == "avalon-v2" {
                m.block(
                    "frame",
                    [-23., 23.],
                    [-0.65, 0.65],
                    [frieze - 4.5, frieze - 3.6],
                );
            }
            // Geometric square rings in top frieze band.
            for i in 0..6 {
                let cx = -20. + i as f64 * 8.;
                frame_xz(
                    m,
                    "frame",
                    cx - 2.6,
                    cx + 2.6,
                    frieze + 1.4,
                    h - 1.6,
                    -0.45,
                    0.45,
                    0.55,
                );
            }
            // Vertical lower balusters.
            let n = if style == "avalon-v2" { 11 } else { 9 };
            for i in 0..n {
                let x = lerp(-20., 20., i as f64 / (n - 1) as f64);
                m.block("frame", [x - 0.35, x + 0.35], [-0.35, 0.35], [3.6, frieze]);
            }
        }
        "gatsby" => {
            // Art Deco geometric chevron & sunburst railing panel.
            frame_xz(m, "frame", -24., 24., 2.5, 36., -0.8, 0.8, 1.25);
            for &x in &[-12., 0., 12.] {
                m.block("frame", [x - 0.4, x + 0.4], [-0.45, 0.45], [3.6, 34.8]);
            }
            // Brass Deco chevrons & central diamond medallion.
            for &z in &[10., 19., 28.] {
                bar_pts(
                    m,
                    "brass",
                    at(-22.5, 0., z - 4.),
                    at(0., 0., z + 5.),
                    0.35,
                    6,
                );
                bar_pts(
                    m,
                    "brass",
                    at(22.5, 0., z - 4.),
                    at(0., 0., z + 5.),
                    0.35,
                    6,
                );
            }
            let dia = [
                at(0., 0., 12.),
                at(6.5, 0., 19.5),
                at(0., 0., 27.),
                at(-6.5, 0., 19.5),
            ];
            m.hoop("brass", &dia, 0.4, 6);
        }
        "ovulare" => {
            // Modern railing panel with 4 elongated vertical oval rings.
            frame_xz(m, "frame", -24., 24., 2.5, 36., -0.8, 0.8, 1.25);
            for i in 0..4 {
                let cx = -16.5 + i as f64 * 11.;
                let pts: Vec<P3> = (0..12)
                    .map(|k| {
                        let a = TAU * k as f64 / 12.;
                        at(cx + 4.3 * a.cos(), 0., 19.25 + 14.4 * a.sin())
                    })
                    .collect();
                m.hoop("frame", &pts, 0.42, 6);
            }
        }
        "dog-ear" => {
            // 72" W x 72" H wood dog-ear picket fence panel without side battens.
            m.block("wood", [-36., 36.], [-2.0, -0.5], [10., 13.5]);
            m.block("wood", [-36., 36.], [-2.0, -0.5], [56., 59.5]);
            for i in 0..12 {
                let x0 = -35.8 + i as f64 * 6.0;
                let x1 = x0 + 5.6;
                let prof = vec![
                    [x0, 0.],
                    [x1, 0.],
                    [x1, 69.5],
                    [x1 - 1.1, 72.0],
                    [x0 + 1.1, 72.0],
                    [x0, 69.5],
                ];
                m.face("wood", &prof, -0.5, 0.35);
            }
        }
        "cedar-slat" | "low-privacy" => {
            let h = if style == "low-privacy" { 42. } else { 72. };
            let rows = if style == "low-privacy" { 7 } else { 12 };
            // Black vertical perimeter frame stiles + horizontal spaced cedar slats.
            frame_xz(m, "frame", -36., 36., 0., h, -1.0, 1.0, 1.5);
            let step = (h - 3.6) / rows as f64;
            for i in 0..rows {
                let z0 = 1.8 + i as f64 * step + 0.35;
                let z1 = z0 + step - 0.85;
                m.block("wood", [-34.5, 34.5], [-0.45, 0.45], [z0, z1]);
            }
        }
        "glass-panel" => {
            // 48" W x 38" H tempered glass railing infill panel with 4 stainless standoffs + cap rail.
            m.block("glass", [-23.5, 23.5], [-0.25, 0.25], [2.5, 36.5]);
            m.block("metal", [-24., 24.], [-0.9, 0.9], [36.5, 38.0]);
            for &x in &[-18., 18.] {
                for &z in &[6., 30.] {
                    m.block(
                        "metal",
                        [x - 1.2, x + 1.2],
                        [-0.75, 0.75],
                        [z - 1.2, z + 1.2],
                    );
                }
            }
        }
        "redwood-ridge" | "redwood-offset" => {
            // 48" W x 36" H horizontal redwood slat railing panel (flush vs staggered shadowbox offset).
            let offset = style == "redwood-offset";
            frame_xz(m, "frame", -24., 24., 2.0, 36., -1.1, 1.1, 1.35);
            for i in 0..7 {
                let z0 = 3.8 + i as f64 * 4.4;
                let y_shift = if offset && i % 2 == 1 {
                    0.65
                } else if offset {
                    -0.65
                } else {
                    0.
                };
                m.block(
                    "wood",
                    [-22.65, 22.65],
                    [y_shift - 0.4, y_shift + 0.4],
                    [z0, z0 + 3.4],
                );
            }
        }
        _ => {
            // Twin Peaks Panel: twin mountain-gable peak chevron bars in black steel frame + cedar cap.
            frame_xz(m, "frame", -24., 24., 2.5, 34.5, -0.85, 0.85, 1.25);
            m.block("wood", [-24., 24.], [-1.35, 1.35], [34.5, 36.0]);
            m.block("frame", [-0.5, 0.5], [-0.5, 0.5], [3.6, 33.4]);
            for &cx in &[-11.5, 11.5] {
                bar_pts(m, "frame", at(cx - 11., 0., 4.0), at(cx, 0., 33.0), 0.5, 6);
                bar_pts(m, "frame", at(cx + 11., 0., 4.0), at(cx, 0., 33.0), 0.5, 6);
                bar_pts(
                    m,
                    "frame",
                    at(cx - 6.5, 0., 16.0),
                    at(cx + 6.5, 0., 16.0),
                    0.4,
                    6,
                );
            }
        }
    }
}

fn draw_newel_or_baluster(m: &mut Mesh, style: &str) {
    match style {
        "art-deco" => {
            // Stepped ziggurat Art Deco newel post with vertical brass inlays.
            m.block("wood", [-3.0, 3.0], [-3.0, 3.0], [0., 6.0]);
            m.block("wood", [-2.6, 2.6], [-2.6, 2.6], [6.0, 41.0]);
            m.block("wood", [-2.8, 2.8], [-2.8, 2.8], [41.0, 43.0]);
            m.block("wood", [-2.1, 2.1], [-2.1, 2.1], [43.0, 44.8]);
            m.block("wood", [-1.3, 1.3], [-1.3, 1.3], [44.8, 46.2]);
            for &sx in &[-1.2, 1.2] {
                m.block("brass", [sx - 0.2, sx + 0.2], [2.55, 2.75], [8.0, 39.0]);
                m.block("brass", [sx - 0.2, sx + 0.2], [-2.75, -2.55], [8.0, 39.0]);
            }
        }
        "atlanta-1" | "atlanta-2" => {
            let (s, h) = if style == "atlanta-2" {
                (3.1, 52.0)
            } else {
                (2.75, 48.0)
            };
            // Boxed Craftsman stair newel post with base plinth, recessed shaft, collar, and pyramid cap.
            m.block("trim", [-s - 0.5, s + 0.5], [-s - 0.5, s + 0.5], [0., 9.0]);
            m.block("trim", [-s, s], [-s, s], [9.0, h - 6.0]);
            // Recessed contrasting wood shaft panels on all 4 faces.
            m.block(
                "wood",
                [-s + 0.8, s - 0.8],
                [-s - 0.12, s + 0.12],
                [12.0, h - 9.0],
            );
            m.block(
                "wood",
                [-s - 0.12, s + 0.12],
                [-s + 0.8, s - 0.8],
                [12.0, h - 9.0],
            );
            // Neck collar & overhanging pyramid cap.
            m.block(
                "trim",
                [-s - 0.4, s + 0.4],
                [-s - 0.4, s + 0.4],
                [h - 6.0, h - 3.5],
            );
            if style == "atlanta-2" {
                m.block(
                    "wood",
                    [-s - 0.9, s + 0.9],
                    [-s - 0.9, s + 0.9],
                    [h - 3.5, h - 1.8],
                );
            }
            m.loft(
                "wood",
                &[
                    lift(&rect(-s - 0.8, s + 0.8, -s - 0.8, s + 0.8), h - 2.0),
                    lift(&rect(-0.8, 0.8, -0.8, 0.8), h),
                ],
                false,
            );
        }
        "capped-post" => {
            m.block("trim", [-2.75, 2.75], [-2.75, 2.75], [0., 5.0]);
            m.block("trim", [-2.25, 2.25], [-2.25, 2.25], [5.0, 41.5]);
            m.loft(
                "trim",
                &[
                    lift(&rect(-2.8, 2.8, -2.8, 2.8), 41.5),
                    lift(&rect(-0.6, 0.6, -0.6, 0.6), 44.0),
                ],
                false,
            );
        }
        "picket" => {
            m.block("wood", [-0.625, 0.625], [-0.625, 0.625], [0., 35.0]);
            m.loft(
                "wood",
                &[
                    lift(&rect(-0.625, 0.625, -0.625, 0.625), 35.0),
                    lift(&rect(-0.2, 0.2, -0.2, 0.2), 36.0),
                ],
                false,
            );
        }
        "r-03" => {
            // Roman turned classical stair newel post with square base and ball finial.
            m.block("wood", [-2.25, 2.25], [-2.25, 2.25], [0., 16.0]);
            m.lathe(
                "wood",
                [0., 0.],
                &[
                    [2.1, 16.0],
                    [1.7, 18.5],
                    [2.05, 22.0],
                    [1.55, 28.0],
                    [1.35, 36.0],
                    [1.85, 39.5],
                    [1.4, 41.5],
                    [2.1, 44.0],
                    [2.1, 45.2],
                    [1.2, 46.8],
                    [0.3, 48.0],
                ],
                12,
            );
        }
        "face-mount" => {
            // Fascia/face-mounted steel railing post with bottom L-plate.
            m.block("frame", [-1.25, 1.25], [-1.25, 1.25], [0., 48.0]);
            m.block("frame", [-2.5, 2.5], [-1.85, -1.25], [0., 9.0]);
            m.block("frame", [-1.5, 1.5], [-1.5, 1.5], [47.5, 48.2]);
        }
        "chain-link" => {
            // Round galvanized terminal fence post with domed cap and 3 tension bands.
            m.lathe(
                "metal",
                [0., 0.],
                &[[1.25, 0.], [1.25, 46.5], [1.35, 47.0], [0.4, 48.2]],
                12,
            );
            for &z in &[10., 24., 38.] {
                m.lathe("metal", [0., 0.], &[[1.45, z], [1.45, z + 0.85]], 12);
            }
        }
        "post-pier" => {
            // Stacked-stone masonry pier + limestone cap + white wood porch post.
            m.block("stone", [-7., 7.], [-7., 7.], [0., 26.0]);
            m.block("crown", [-8., 8.], [-8., 8.], [26.0, 28.5]);
            m.block("trim", [-3.2, 3.2], [-3.2, 3.2], [28.5, 31.5]);
            m.block("trim", [-2.75, 2.75], [-2.75, 2.75], [31.5, 70.0]);
            m.block("trim", [-3.2, 3.2], [-3.2, 3.2], [70.0, 72.5]);
        }
        "cable-post-42" | "daoust-post" => {
            let s = if style == "daoust-post" { 1.1 } else { 1.0 };
            // 42" steel cable-rail stanchion post with base flange & cable pass grommets.
            m.block("frame", [-2.4, 2.4], [-2.4, 2.4], [0., 0.45]);
            m.block("frame", [-s, s], [-s, s], [0.45, 42.0]);
            for i in 0..10 {
                let z = lerp(5.0, 38.5, i as f64 / 9.);
                bar_pts(
                    m,
                    "metal",
                    at(-s - 0.15, 0., z),
                    at(s + 0.15, 0., z),
                    0.2,
                    6,
                );
            }
        }
        "wood-baluster" => {
            // Custom chamfered wood baluster with square ends and octagonal center shaft.
            m.block("wood", [-0.75, 0.75], [-0.75, 0.75], [0., 6.0]);
            m.loft(
                "wood",
                &[
                    lift(&circle(0., 0., 0.78, 8), 6.0),
                    lift(&circle(0., 0., 0.62, 8), 30.0),
                ],
                false,
            );
            m.block("wood", [-0.75, 0.75], [-0.75, 0.75], [30.0, 36.0]);
        }
        "outboard-post" => {
            // Outboard fascia-offset railing post with steel standoff bracket.
            m.block("frame", [-2.2, 2.2], [-4.5, -3.9], [0., 8.5]);
            m.block("frame", [-1.6, 1.6], [-3.9, -1.75], [1.5, 7.0]);
            m.block("wood", [-1.75, 1.75], [-1.75, 1.75], [0., 46.0]);
            m.block("frame", [-2.0, 2.0], [-2.0, 2.0], [45.5, 46.3]);
        }
        _ => {
            // Spindle baluster with classic urn turning.
            m.block("wood", [-0.75, 0.75], [-0.75, 0.75], [0., 6.0]);
            m.lathe(
                "wood",
                [0., 0.],
                &[
                    [0.72, 6.0],
                    [0.52, 9.0],
                    [0.82, 13.5],
                    [0.48, 19.0],
                    [0.64, 24.5],
                    [0.45, 28.0],
                    [0.72, 30.0],
                ],
                10,
            );
            m.block("wood", [-0.75, 0.75], [-0.75, 0.75], [30.0, 36.0]);
        }
    }
}

// ============================================================================
// Millwork (166 rows)
// ============================================================================

fn add_millwork(c: &mut Catalog<'_>, row: Row) {
    match row.name {
        // Architectural Quick Tools
        "Rabs Lattice(Fixture)" => {
            let it = x_item(row, "Outdoor/Garden Structures").paint(&[("wood", "wood-cedar")]);
            c.add(it, |m| {
                frame_xz(m, "wood", -24., 24., 0., 48., -0.75, 0.75, 1.5);
                // Diagonal criss-cross lattice slats.
                for i in -3..=3 {
                    let off = i as f64 * 10.5;
                    let x0 = (-22.5_f64).max(-22.5 + off);
                    let x1 = (22.5_f64).min(22.5 + off);
                    let z0 = (1.5_f64).max(1.5 - off);
                    let z1 = (46.5_f64).min(46.5 - off);
                    if x1 - x0 > 3. && z1 - z0 > 3. {
                        bar_pts(m, "wood", at(x0, -0.25, z0), at(x1, -0.25, z1), 0.38, 4);
                        bar_pts(
                            m,
                            "wood",
                            at(x0, 0.25, 48. - z0),
                            at(x1, 0.25, 48. - z1),
                            0.38,
                            4,
                        );
                    }
                }
            });
        }

        // Bath Shower Floors
        "Sloped Shower Floor" | "Sloped Shower Floor Large" => {
            let w = if row.name.contains("Large") { 60. } else { 36. };
            let it = x_item(row, "Plumbing/Bath/Shower and Tub Parts")
                .paint(&[("walls", "tile-mosaic-marble"), ("metal", "metal-chrome")]);
            c.add(it, |m| {
                let hw = w * 0.5;
                let hd = 18.0;
                // Sloped pan lofted inward toward central drain depression.
                let outer = rect(-hw, hw, -hd, hd);
                let inner = rect(-2.4, 2.4, -2.4, 2.4);
                m.loft(
                    "walls",
                    &[
                        lift(&outer, 0.),
                        lift(&outer, 2.5),
                        lift(&inner, 1.4),
                        lift(&inner, 0.2),
                    ],
                    false,
                );
                m.block("metal", [-2.2, 2.2], [-2.2, 2.2], [1.3, 1.55]);
            });
        }

        // Chains for Distribution Path (Bath + CAD Moldings)
        "Low Poly Chain Section For Distribution Path" => {
            let it =
                x_item(row, "Decor/Bath Accessories/Fittings").paint(&[("brass", "metal-brass")]);
            c.add(it, |m| draw_chain_section(m, "brass", 2, false, 1.6));
        }
        "Rabs Low Poly Chain Section For Distribution Path" => {
            let it = x_item(row, "Structure/Trim & Millwork").paint(&[("frame", "metal-black")]);
            c.add(it, |m| draw_chain_section(m, "frame", 3, false, 1.8));
        }
        "Rabs Ultra Low Poly Chain With Cord" => {
            let it = x_item(row, "Structure/Trim & Millwork")
                .paint(&[("frame", "metal-black"), ("pipe", "rubber-black")]);
            c.add(it, |m| draw_chain_section(m, "frame", 4, true, 1.8));
        }
        "Rabs Ultra Low Poly Chain(Millwork) For Distribution Path" => {
            let it = x_item(row, "Structure/Trim & Millwork").paint(&[("frame", "metal-bronze")]);
            c.add(it, |m| draw_chain_section(m, "frame", 2, false, 1.9));
        }

        // Bath Vanity Face Symbols
        "Cove Symbol For Cabinet Faces" => {
            let it = x_item(row, "Cabinets/Bath").paint(&[("cabinet", "cabinet-white")]);
            c.add(it, |m| {
                // Concave cove profile molding strip for vanity drawer/door fronts.
                let sec = vec![
                    [0., 0.],
                    [1.0, 0.],
                    [0.7, 1.2],
                    [0.45, 3.0],
                    [0.7, 4.8],
                    [1.0, 6.0],
                    [0., 6.0],
                ];
                m.run("cabinet", &sec, -9., 9.);
            });
        }
        "Pyramid Symbol For Cabinet Faces" => {
            let it = x_item(row, "Cabinets/Bath").paint(&[("cabinet", "cabinet-white")]);
            c.add(it, |m| {
                // Beveled pyramid boss relief panel for cabinet face accents.
                let base = rect(-9., 9., 0., 6.);
                let apex = rect(-3., 3., 2.0, 4.0);
                let ring =
                    |q: &[P2], y: f64| q.iter().map(|p| at(p[0], y, p[1])).collect::<Vec<_>>();
                m.loft(
                    "cabinet",
                    &[ring(&base, 0.), ring(&base, 0.3), ring(&apex, 1.25)],
                    false,
                );
            });
        }

        // Closet System (9 rows)
        "Closet Rod" => {
            let it = x_item(row, "Closet/Fittings")
                .wall(66.)
                .paint(&[("metal", "metal-chrome")]);
            c.add(it, |m| {
                bar_pts(m, "metal", at(-18., 0., 1.2), at(18., 0., 1.2), 0.65, 12);
                for &x in &[-18.0, 18.0] {
                    m.block("metal", [x - 0.35, x + 0.35], [-1.1, 1.1], [0.1, 2.3]);
                }
            });
        }
        "Rabs Closet End Support" => {
            let it = x_item(row, "Closet/Fittings")
                .wall(60.)
                .paint(&[("cabinet", "cabinet-white"), ("metal", "metal-chrome")]);
            c.add(it, |m| {
                m.block("cabinet", [-0.45, 0.45], [0., 12.], [0., 12.]);
                m.block("metal", [-0.75, 0.75], [6.5, 9.0], [7.5, 10.0]);
            });
        }
        "Rabs Closet Rod and Shelf End to End" => {
            let it = x_item(row, "Closet/Fittings")
                .wall(60.)
                .paint(&[("cabinet", "cabinet-white"), ("metal", "metal-chrome")]);
            c.add(it, |m| draw_closet_assembly(m, 48., 12., false, false, 0));
        }
        "Rabs Closet Rod and shelf with Support" => {
            let it = x_item(row, "Closet/Fittings")
                .wall(60.)
                .paint(&[("cabinet", "cabinet-white"), ("metal", "metal-chrome")]);
            c.add(it, |m| draw_closet_assembly(m, 48., 12., true, false, 0));
        }
        "Rabs Closet Rod and shelf with Support and end" => {
            let it = x_item(row, "Closet/Fittings")
                .wall(60.)
                .paint(&[("cabinet", "cabinet-white"), ("metal", "metal-chrome")]);
            c.add(it, |m| draw_closet_assembly(m, 48., 12., true, true, 0));
        }
        "Rabs Closet Rod and Shelf with Support Corner" => {
            let it = x_item(row, "Closet/Fittings")
                .wall(60.)
                .paint(&[("cabinet", "cabinet-white"), ("metal", "metal-chrome")]);
            c.add(it, |m| draw_closet_assembly(m, 36., 12., true, false, 1));
        }
        "Rabs Closet Rod and Shelf with Support-Double Corner" => {
            let it = x_item(row, "Closet/Fittings")
                .wall(60.)
                .paint(&[("cabinet", "cabinet-white"), ("metal", "metal-chrome")]);
            c.add(it, |m| draw_closet_assembly(m, 60., 12., true, false, 2));
        }
        "Rabs Closet Rod Bracket" => {
            let it = x_item(row, "Closet/Fittings")
                .wall(60.)
                .paint(&[("metal", "metal-white")]);
            c.add(it, |m| {
                draw_closet_bracket(m, "metal", 0., 12., 10.5);
                // Underside J-hook rod saddle.
                m.block("metal", [-0.4, 0.4], [7.5, 9.5], [7.2, 8.2]);
            });
        }
        "Rabs Hangers" => {
            let it = x_item(row, "Closet/Fittings")
                .wall(60.)
                .paint(&[("wood", "wood-maple"), ("metal", "metal-chrome")]);
            c.add(it, |m| {
                // 6 spaced wooden garment hangers with chrome hooks.
                for i in 0..6 {
                    let x = -7.5 + i as f64 * 3.0;
                    bar_pts(m, "metal", at(x, 0., 7.8), at(x, 0., 10.6), 0.16, 6);
                    bar_pts(m, "wood", at(x, 0., 7.8), at(x, -8.2, 3.6), 0.42, 6);
                    bar_pts(m, "wood", at(x, 0., 7.8), at(x, 8.2, 3.6), 0.42, 6);
                    bar_pts(m, "wood", at(x, -7.8, 3.6), at(x, 7.8, 3.6), 0.35, 6);
                }
            });
        }

        // Appliance / General CAD Moldings & Parts
        "Refrigerator Dispenser" => {
            let it = x_item(row, "Appliances/Kitchen")
                .wall(42.)
                .paint(&[("metal", "metal-stainless"), ("frame", "plastic-black")]);
            c.add(it, |m| {
                // Recessed ice & water door dispenser niche.
                frame_xz(m, "metal", -4.5, 4.5, 0., 11., 0., 3.2, 1.0);
                m.block("frame", [-3.5, 3.5], [0., 0.6], [1.0, 10.0]);
                // Drip tray grate & dispensing paddle.
                m.block("metal", [-3.4, 3.4], [0.6, 3.0], [1.0, 1.5]);
                m.block("frame", [-1.6, 1.6], [0.6, 1.6], [2.4, 7.2]);
                // Top touch-control header strip.
                m.block("frame", [-3.5, 3.5], [2.6, 3.3], [9.6, 10.8]);
            });
        }
        "Daoust 42in Cable Rail Section" => {
            let it = x_item(row, "Stairs/Guardrails & Panels").paint(&[
                ("wood", "wood-white-oak"),
                ("frame", "metal-black"),
                ("metal", "metal-stainless"),
            ]);
            c.add(it, |m| draw_railing_panel(m, "daoust-42"));
        }
        "Daoust 42in post" => {
            let it = x_item(row, "Stairs/Newel Posts")
                .paint(&[("frame", "metal-black"), ("metal", "metal-stainless")]);
            c.add(it, |m| draw_newel_or_baluster(m, "daoust-post"));
        }
        "Mid Century Table Leg" => {
            let it = x_item(row, "Structure/Brackets & Corbels")
                .paint(&[("wood", "wood-walnut"), ("brass", "metal-brass")]);
            c.add(it, |m| {
                // Angled top mounting plate + splayed tapered round walnut leg + brass ferrule.
                m.block("brass", [-1.75, 1.75], [-1.75, 1.75], [27.6, 28.0]);
                m.loft(
                    "wood",
                    &[
                        lift(&circle(0., 2.2, 0.72, 10), 2.5),
                        lift(&circle(0., 0., 1.25, 10), 27.6),
                    ],
                    false,
                );
                m.loft(
                    "brass",
                    &[
                        lift(&circle(0., 2.4, 0.62, 10), 0.0),
                        lift(&circle(0., 2.2, 0.75, 10), 2.5),
                    ],
                    false,
                );
            });
        }
        "Penny Leg and Pilaster" => {
            let it =
                x_item(row, "Structure/Trim & Millwork").paint(&[("cabinet", "cabinet-white")]);
            c.add(it, |m| {
                // Turned furniture foot rising into fluted cabinet pilaster.
                m.lathe(
                    "cabinet",
                    [0., 0.],
                    &[[1.0, 0.], [1.45, 2.2], [0.95, 4.5], [1.4, 6.0]],
                    10,
                );
                m.block("cabinet", [-1.75, 1.75], [-1.75, 1.75], [6.0, 9.5]);
                m.block("cabinet", [-1.6, 1.6], [-1.6, 1.2], [9.5, 31.5]);
                for &fx in &[-0.95, 0., 0.95] {
                    m.block("cabinet", [fx - 0.25, fx + 0.25], [1.2, 1.65], [11.0, 30.0]);
                }
                m.block("cabinet", [-1.85, 1.85], [-1.85, 1.85], [31.5, 34.5]);
            });
        }
        "Penny Pilaster" => {
            let it =
                x_item(row, "Structure/Trim & Millwork").paint(&[("cabinet", "cabinet-white")]);
            c.add(it, |m| {
                m.block("cabinet", [-1.85, 1.85], [0., 1.5], [0., 3.5]);
                m.block("cabinet", [-1.7, 1.7], [0., 1.15], [3.5, 26.5]);
                for &fx in &[-1.0, 0., 1.0] {
                    m.block("cabinet", [fx - 0.25, fx + 0.25], [1.15, 1.45], [5.0, 25.0]);
                }
                m.block("cabinet", [-1.85, 1.85], [0., 1.5], [26.5, 30.0]);
            });
        }
        "Penny Toe" => {
            let it =
                x_item(row, "Structure/Trim & Millwork").paint(&[("cabinet", "cabinet-white")]);
            c.add(it, |m| {
                // Scalloped decorative furniture-style base cabinet toe-kick apron.
                let prof = vec![
                    [-12., 0.],
                    [-9., 0.],
                    [-7.5, 1.8],
                    [-4.0, 2.4],
                    [4.0, 2.4],
                    [7.5, 1.8],
                    [9., 0.],
                    [12., 0.],
                    [12., 4.5],
                    [-12., 4.5],
                ];
                m.face("cabinet", &prof, 0., 0.9);
            });
        }
        "Pitched Utility Rack" => {
            let it = x_item(row, "Wall Shelves/Bracketed")
                .wall(48.)
                .paint(&[("frame", "metal-black"), ("wood", "wood-oak")]);
            c.add(it, |m| {
                // Wall-mounted angled utility shelf rack with side frames & 3 pitched slats.
                for &sx in &[-14.5, 14.5] {
                    m.block("frame", [sx - 0.5, sx + 0.5], [0., 1.0], [0., 18.]);
                    bar_pts(m, "frame", at(sx, 0.8, 15.0), at(sx, 13.5, 9.5), 0.45, 6);
                    bar_pts(m, "frame", at(sx, 0.8, 2.0), at(sx, 12.0, 9.8), 0.4, 6);
                }
                for i in 0..3 {
                    let y = 3.2 + i as f64 * 3.8;
                    let z = 14.0 - i as f64 * 1.55;
                    m.block("wood", [-14.0, 14.0], [y - 1.2, y + 1.2], [z, z + 0.75]);
                }
            });
        }
        "Canvas Frame" => {
            let it = x_item(row, "Decor/Wall Decor")
                .wall(54.)
                .paint(&[("wood", "wood-oak"), ("fabric", "fabric-linen")]);
            c.add(it, |m| {
                frame_xz(m, "wood", -12., 12., 0., 30., 0., 1.75, 1.1);
                m.block("fabric", [-10.7, 10.7], [0.2, 1.45], [1.3, 28.7]);
            });
        }
        "POLY ASH 3 1/2\" OUTSIDE CORNER WITH 1/4 ROUND" => {
            let it = x_item(row, "Structure/Trim & Millwork").paint(&[("trim", "trim-white")]);
            c.add(it, |m| {
                // Exterior L-shaped 3.5" outside corner trim board with quarter-round corner bead.
                let sec = vec![
                    [0., 0.],
                    [3.5, 0.],
                    [3.5, 1.0],
                    [1.0, 1.0],
                    [1.0, 3.5],
                    [0., 3.5],
                ];
                m.prism("trim", &sec, 0., 96.0);
                // Quarter-round corner nose bead along outer arris.
                m.loft(
                    "trim",
                    &[
                        lift(&circle(0.35, 0.35, 0.45, 8), 0.),
                        lift(&circle(0.35, 0.35, 0.45, 8), 96.0),
                    ],
                    false,
                );
            });
        }
        "Rabs Art Deco Newel Post(Millwork)" => {
            let it = x_item(row, "Stairs/Newel Posts")
                .paint(&[("wood", "wood-ebony"), ("brass", "metal-brass")]);
            c.add(it, |m| draw_newel_or_baluster(m, "art-deco"));
        }

        // Fireplace Components (6 rows)
        "Fireplace Fire For Line Style(Millwork)" => {
            let it = x_item(row, "Fireplaces/Hearths and Accessories")
                .fire(450., at(0., 0., 5.5))
                .paint(&[("unit", "metal-black"), ("media", "glass-tinted")]);
            c.add(it, |m| {
                m.block("unit", [-18., 18.], [-4., 4.], [0., 1.5]);
                m.block("media", [-16.5, 16.5], [-3., 3.], [1.5, 2.3]);
                flames(m, at(0., 0., 2.2), 30., 3., 8.5);
            });
        }
        "FF-02" => {
            let it =
                x_item(row, "Fireplaces/Mantels and Surrounds").paint(&[("mantel", "trim-white")]);
            c.add(it, |m| {
                // Classical fluted fireplace surround pilaster with plinth & capital.
                m.block("mantel", [-3.2, 3.2], [0., 2.6], [0., 6.0]);
                m.block("mantel", [-2.8, 2.8], [0., 1.8], [6.0, 42.0]);
                for &fx in &[-1.7, 0., 1.7] {
                    m.block("mantel", [fx - 0.35, fx + 0.35], [1.8, 2.25], [8.0, 40.0]);
                }
                m.block("mantel", [-3.4, 3.4], [0., 2.8], [42.0, 48.0]);
            });
        }
        "Fireplace Mantle Stone" => {
            let it = x_item(row, "Fireplaces/Mantels and Surrounds")
                .wall(52.)
                .paint(&[("stone", "stone-limestone")]);
            c.add(it, |m| {
                // Cast-stone chiseled mantel shelf with dual stepped corbel brackets.
                m.soft("stone", [-33., 33.], [0., 11.], [6.0, 11.5], 0.45);
                for &sx in &[-24., 24.] {
                    let corb = vec![[0., 0.], [3.5, 0.], [8.5, 4.5], [8.5, 6.0], [0., 6.0]];
                    m.run("stone", &corb, sx - 2.75, sx + 2.75);
                }
            });
        }
        "2-Rabs Fireplace Logs With Fire(Insert at rear back of cabinet drawer)" => {
            let it = x_item(row, "Fireplaces/Hearths and Accessories").fire(650., at(0., 0., 8.5));
            c.add(it, |m| {
                log_fire(m, at(0., 0., 0.), 26., 14., 13., 1756);
            });
        }
        "Fire" => {
            let it = x_item(row, "Fireplaces/Hearths and Accessories").fire(520., at(0., 0., 6.0));
            c.add(it, |m| {
                embers(m, at(0., 0., 0.), 18., 10.);
                flames(m, at(0., 0., 0.8), 15., 6., 11.);
            });
        }
        "Rabs Fireplace Logs With Fire(Insert at back of cabinet drawer)" => {
            let it = x_item(row, "Fireplaces/Hearths and Accessories").fire(550., at(0., 0., 7.5));
            c.add(it, |m| {
                log_fire(m, at(0., 0., 0.), 20., 12., 11., 1759);
            });
        }

        // Kitchen Misc Cabinetry & Fixtures (22 rows)
        "Cabinet Box" => {
            let it = x_item(row, "Cabinets/Base")
                .paint(&[("cabinet", "cabinet-white"), ("wood", "wood-maple")]);
            c.add(it, |m| {
                // Open frameless base cabinet carcass (24" W x 24" D x 30" H).
                m.block("cabinet", [-12., -11.25], [0., 24.], [0., 30.]);
                m.block("cabinet", [11.25, 12.], [0., 24.], [0., 30.]);
                m.block("wood", [-11.25, 11.25], [0., 0.6], [0., 30.]);
                m.block("wood", [-11.25, 11.25], [0.6, 24.], [0., 0.75]);
                m.block("wood", [-11.25, 11.25], [0.6, 4.6], [29.25, 30.]);
                m.block("wood", [-11.25, 11.25], [20.0, 24.], [29.25, 30.]);
            });
        }
        "Dog Bed As Shelf" => {
            let it = x_item(row, "Kitchen/Organizers")
                .paint(&[("wood", "wood-oak"), ("fabric", "fabric-gray")]);
            c.add(it, |m| {
                // Built-in pet bed cabinet shelf with low wood rail & bolstered cushion.
                m.block("wood", [-13., 13.], [-10., 10.], [0., 0.85]);
                m.block("wood", [-13., -12.2], [-10., 10.], [0.85, 4.5]);
                m.block("wood", [12.2, 13.], [-10., 10.], [0.85, 4.5]);
                m.block("wood", [-12.2, 12.2], [-10., -9.2], [0.85, 4.5]);
                m.soft("fabric", [-11.6, 11.6], [-8.8, 9.2], [0.85, 4.8], 1.2);
                // Side bolster rims.
                m.soft("fabric", [-11.8, -8.5], [-8.8, 8.8], [4.2, 7.5], 0.9);
                m.soft("fabric", [8.5, 11.8], [-8.8, 8.8], [4.2, 7.5], 0.9);
                m.soft("fabric", [-8.5, 8.5], [-8.8, -5.8], [4.2, 7.5], 0.9);
            });
        }
        "Dog Feader on tracks" | "Dog Feeder On tracks" => {
            let wide = row.name.contains("Feeder");
            let w = if wide { 24. } else { 20. };
            let it = x_item(row, "Kitchen/Organizers").paint(&[
                ("cabinet", "cabinet-white"),
                ("metal", "metal-stainless"),
                ("frame", "metal-gunmetal"),
            ]);
            c.add(it, |m| {
                let hw = w * 0.5;
                // Pull-out lower drawer platform on twin metal roller tracks.
                m.block("cabinet", [-hw, hw], [-8.5, 8.5], [0.5, 5.2]);
                for &sx in &[-hw - 0.55, hw + 0.55] {
                    m.block("frame", [sx - 0.45, sx + 0.45], [-9.0, 8.2], [1.2, 3.0]);
                }
                // Two recessed stainless food & water bowls.
                let dx = w * 0.24;
                for &bx in &[-dx, dx] {
                    m.lathe(
                        "metal",
                        [bx, 0.],
                        &[[3.0, 4.6], [3.5, 5.2], [3.7, 5.6], [3.1, 5.6], [2.7, 4.8]],
                        12,
                    );
                }
            });
        }
        "Dog Feed" => {
            let it = x_item(row, "Kitchen/Organizers")
                .paint(&[("wood", "wood-maple"), ("metal", "metal-stainless")]);
            c.add(it, |m| {
                // Compact elevated pet bowl feeding tray with twin stainless bowls.
                m.block("wood", [-9., 9.], [-5.5, 5.5], [4.2, 5.2]);
                m.block("wood", [-9., -8.2], [-5.5, 5.5], [0., 4.2]);
                m.block("wood", [8.2, 9.], [-5.5, 5.5], [0., 4.2]);
                for &bx in &[-4.2, 4.2] {
                    m.lathe(
                        "metal",
                        [bx, 0.],
                        &[[3.0, 4.8], [3.3, 5.5], [2.9, 5.5], [2.5, 4.9]],
                        12,
                    );
                }
            });
        }
        "Drawer To Use As Shelf (millwork)" => {
            let it = x_item(row, "Kitchen/Organizers").paint(&[("wood", "wood-maple")]);
            c.add(it, |m| {
                draw_drawer_box(m, 24., 21., 3.5, true, false, false, false)
            });
        }
        "Drawer With Cutlery Dividers" => {
            let it = x_item(row, "Kitchen/Organizers").paint(&[("wood", "wood-maple")]);
            c.add(it, |m| {
                draw_drawer_box(m, 24., 21., 3.5, false, true, false, false)
            });
        }
        "Garza Shelf" => {
            let it = x_item(row, "Wall Shelves/Display")
                .wall(54.)
                .paint(&[("wood", "wood-white-oak"), ("light", "light-diffuser")]);
            c.add(it, |m| {
                // Thick modern floating shelf with recessed underside LED channel.
                m.block("wood", [-18., 18.], [0., 11.], [0.35, 2.5]);
                m.block("wood", [-18., 18.], [0., 3.0], [0., 0.35]);
                m.block("wood", [-18., 18.], [4.2, 11.], [0., 0.35]);
                m.block("light", [-16.5, 16.5], [3.0, 4.2], [0., 0.35]);
            });
        }
        "Glass Shelf Flush Rail" => {
            let it = x_item(row, "Cabinets/Shelves and Partitions")
                .paint(&[("glass", "glass-clear"), ("metal", "metal-brushed")]);
            c.add(it, |m| {
                frame_xy(m, "metal", -12., 12., 0., 12., 0., 0.65, 0.65);
                m.block("glass", [-11.35, 11.35], [0.65, 11.35], [0.15, 0.52]);
            });
        }
        "Glass Shelf(Millwork)" => {
            let it =
                x_item(row, "Cabinets/Shelves and Partitions").paint(&[("glass", "glass-clear")]);
            c.add(it, |m| {
                draw_shelf_board(m, 24., 11.5, 0.375, true, false, false, false);
            });
        }
        "Hood Insert as Millwork" => {
            let it = x_item(row, "Kitchen/Range Hoods")
                .wall(66.)
                .paint(&[("metal", "metal-stainless"), ("light", "light-led-cool")]);
            c.add(it, |m| draw_hood_insert(m, 28., 18., 11., 2));
        }
        "Rabs 18 inch Wine Display Double Stack" => {
            let it = x_item(row, "Kitchen/Organizers")
                .paint(&[("wood", "wood-walnut"), ("glass", "fx-bottle")]);
            c.add(it, |m| draw_wine_shelf(m, 18., 13., 2, true, false, true));
        }
        "Rabs 2 stack Wine Display Shef" => {
            let it = x_item(row, "Kitchen/Organizers")
                .paint(&[("wood", "wood-oak"), ("glass", "fx-bottle")]);
            c.add(it, |m| draw_wine_shelf(m, 24., 13., 2, false, false, true));
        }
        "Rabs Beautiful Drawer" => {
            let it = x_item(row, "Kitchen/Organizers")
                .paint(&[("wood", "wood-walnut"), ("metal", "metal-stainless")]);
            c.add(it, |m| {
                draw_drawer_box(m, 24., 21., 6.0, true, false, false, false);
                // Undermount soft-close steel slide rails.
                for &sx in &[-11.0, 11.0] {
                    m.block("metal", [sx - 0.5, sx + 0.5], [-10.0, 9.5], [-0.4, 0.25]);
                }
            });
        }
        "Rabs Double Wine Bottle Shelf" => {
            let it = x_item(row, "Kitchen/Organizers")
                .paint(&[("wood", "wood-maple"), ("glass", "fx-bottle")]);
            c.add(it, |m| draw_wine_shelf(m, 24., 14., 1, false, false, true));
        }
        "Rabs L Toe Leg" => {
            let it =
                x_item(row, "Structure/Trim & Millwork").paint(&[("cabinet", "cabinet-white")]);
            c.add(it, |m| {
                let l_sec = vec![
                    [0., 0.],
                    [4.5, 0.],
                    [4.5, 1.2],
                    [1.2, 1.2],
                    [1.2, 4.5],
                    [0., 4.5],
                ];
                m.prism("cabinet", &l_sec, 0., 4.5);
            });
        }
        "Rabs Offset Slat Toe" => {
            let it = x_item(row, "Structure/Trim & Millwork").paint(&[("wood", "wood-white-oak")]);
            c.add(it, |m| {
                m.block("wood", [-12., 12.], [0., 0.45], [0., 4.5]);
                for i in 0..4 {
                    let z0 = 0.25 + i as f64 * 1.08;
                    let y1 = if i % 2 == 0 { 1.15 } else { 0.85 };
                    m.block("wood", [-12., 12.], [0.45, y1], [z0, z0 + 0.78]);
                }
            });
        }
        "Rabs Turned Leg" => {
            let it = x_item(row, "Structure/Brackets & Corbels").paint(&[("wood", "wood-maple")]);
            c.add(it, |m| {
                m.block("wood", [-1.75, 1.75], [-1.75, 1.75], [0., 4.5]);
                m.lathe(
                    "wood",
                    [0., 0.],
                    &[
                        [1.5, 4.5],
                        [1.1, 7.5],
                        [1.7, 13.0],
                        [1.45, 21.0],
                        [1.1, 25.5],
                        [1.6, 28.0],
                    ],
                    12,
                );
                m.block("wood", [-1.75, 1.75], [-1.75, 1.75], [28.0, 34.5]);
            });
        }
        "Rabs Wine Display Shelf" => {
            let it = x_item(row, "Kitchen/Organizers")
                .paint(&[("wood", "wood-walnut"), ("glass", "fx-bottle")]);
            c.add(it, |m| draw_wine_shelf(m, 24., 13., 1, true, false, true));
        }
        "Rabs Wine Drawer With Wine" => {
            let it = x_item(row, "Kitchen/Organizers")
                .paint(&[("wood", "wood-oak"), ("glass", "fx-bottle")]);
            c.add(it, |m| draw_wine_shelf(m, 24., 21., 1, false, true, true));
        }
        "Wine Cellar Drawer" => {
            let it = x_item(row, "Kitchen/Organizers").paint(&[("wood", "wood-mahogany")]);
            c.add(it, |m| draw_wine_shelf(m, 24., 22., 1, false, true, false));
        }
        "Wine Cellar Tray" => {
            let it = x_item(row, "Kitchen/Organizers").paint(&[("wood", "wood-mahogany")]);
            c.add(it, |m| {
                m.block("wood", [-12., 12.], [-10., 10.], [0., 0.65]);
                frame_xy(m, "wood", -12., 12., -10., 10., 0.65, 2.8, 0.75);
                for &y in &[-5.0, 4.5] {
                    m.block("wood", [-11.2, 11.2], [y - 0.5, y + 0.5], [0.65, 1.9]);
                }
            });
        }

        // Kitchen Parts & Vents (5 rows)
        "Appliance Grill" => {
            let it = x_item(row, "Appliances/Kitchen")
                .paint(&[("metal", "metal-stainless"), ("frame", "metal-black")]);
            c.add(it, |m| draw_louver_vent(m, 30., 1.25, 6.0, 5, false));
        }
        "Rabs Wine Fridge Insert(Millwork Shelf)" => {
            let it = x_item(row, "Kitchen/Organizers")
                .paint(&[("wood", "wood-oak"), ("metal", "metal-chrome")]);
            c.add(it, |m| {
                // Wood front fascia + chrome wire bottle cradle rack.
                m.block("wood", [-10.5, 10.5], [8.0, 9.0], [0., 1.8]);
                bar_pts(m, "metal", at(-10.2, -9., 0.9), at(10.2, -9., 0.9), 0.22, 6);
                for i in 0..6 {
                    let x = lerp(-9.5, 9.5, i as f64 / 5.);
                    bar_pts(m, "metal", at(x, -9.0, 0.9), at(x, 8.0, 0.9), 0.18, 6);
                }
            });
        }
        "Refrigerator Lower Vent" => {
            let it = x_item(row, "Appliances/Kitchen")
                .paint(&[("metal", "metal-stainless"), ("frame", "metal-black")]);
            c.add(it, |m| draw_louver_vent(m, 36., 1.5, 4.5, 4, false));
        }
        "Refrigerator Lower Vent(Cabinet Foot)" => {
            let it = x_item(row, "Appliances/Kitchen")
                .paint(&[("cabinet", "cabinet-white"), ("frame", "metal-black")]);
            c.add(it, |m| draw_louver_vent(m, 36., 2.0, 4.5, 4, true));
        }
        "Refrigerator Vent" => {
            let it = x_item(row, "Appliances/Kitchen")
                .wall(84.)
                .paint(&[("metal", "metal-stainless"), ("frame", "metal-black")]);
            c.add(it, |m| draw_louver_vent(m, 36., 1.25, 8.0, 6, false));
        }

        // Range Hood Insert (1 row)
        "HPB3011-4_N Insert Range Hood 30\"(Millwork)" => {
            let it = x_item(row, "Kitchen/Range Hoods")
                .wall(66.)
                .paint(&[("metal", "metal-stainless"), ("light", "light-led-cool")]);
            c.add(it, |m| draw_hood_insert(m, 28.5, 19., 11.5, 3));
        }

        // Cabinet Doors-RD Column Wrap Filler (1 row)
        "3/4\" Mitered Fill for Column Wrap" => {
            let it =
                x_item(row, "Structure/Trim & Millwork").paint(&[("cabinet", "cabinet-white")]);
            c.add(it, |m| {
                let sec = vec![
                    [0., 0.],
                    [4.0, 0.],
                    [4.0, 0.75],
                    [0.75, 0.75],
                    [0.75, 4.0],
                    [0., 4.0],
                ];
                m.prism("cabinet", &sec, 0., 30.0);
            });
        }

        // Cabinet Drawer Boxes (4 rows)
        "4 1/8\" DRW BOX" => {
            let it = x_item(row, "Kitchen/Organizers").paint(&[("wood", "wood-maple")]);
            c.add(it, |m| {
                draw_drawer_box(m, 21., 21., 4.125, false, false, false, false)
            });
        }
        "8 1/8\" DRW BOX" => {
            let it = x_item(row, "Kitchen/Organizers").paint(&[("wood", "wood-maple")]);
            c.add(it, |m| {
                draw_drawer_box(m, 21., 21., 8.125, false, false, false, false)
            });
        }
        "Dovetail Drawer Box" => {
            let it = x_item(row, "Kitchen/Organizers")
                .paint(&[("wood", "wood-maple"), ("trim", "wood-walnut")]);
            c.add(it, |m| {
                draw_drawer_box(m, 21., 21., 6.0, false, false, true, false)
            });
        }
        "Drawer Box-Dovetail-Split For Drain" => {
            let it = x_item(row, "Cabinets/Bath").paint(&[("wood", "wood-maple")]);
            c.add(it, |m| {
                draw_drawer_box(m, 27., 21., 6.0, false, false, false, true)
            });
        }

        // Cabinet Toe Kicks & Feet (8 rows)
        "Beaded Toe Kick" => {
            let it =
                x_item(row, "Structure/Trim & Millwork").paint(&[("cabinet", "cabinet-white")]);
            c.add(it, |m| {
                let sec = vec![
                    [0., 0.],
                    [0.95, 0.],
                    [0.95, 3.3],
                    [0.65, 3.8],
                    [0.85, 4.15],
                    [0.65, 4.5],
                    [0., 4.5],
                ];
                m.run("cabinet", &sec, -18., 18.);
            });
        }
        "English Settee Leg" => {
            let it = x_item(row, "Structure/Brackets & Corbels").paint(&[("wood", "wood-walnut")]);
            c.add(it, |m| {
                m.lathe(
                    "wood",
                    [0., 0.],
                    &[
                        [1.05, 0.],
                        [0.85, 0.9],
                        [1.25, 3.2],
                        [1.05, 4.6],
                        [1.4, 6.0],
                    ],
                    10,
                );
            });
        }
        "Hairpin Leg" => {
            let it = x_item(row, "Structure/Brackets & Corbels").paint(&[("frame", "metal-black")]);
            c.add(it, |m| {
                m.block("frame", [-2.2, 2.2], [-2.2, 2.2], [5.7, 6.0]);
                let p = [at(-1.2, -1.2, 5.8), at(0.6, 0.6, 0.25), at(1.2, 1.2, 5.8)];
                m.tube("frame", &bend(&p, 0.5), 0.25, 8);
            });
        }
        "Rabs Adustable Cabinet Feet" => {
            let it = x_item(row, "Kitchen/Organizers").paint(&[("frame", "plastic-black")]);
            c.add(it, |m| {
                // Set of 4 European adjustable cabinet leveler feet.
                for &x in &[-10., 10.] {
                    for &y in &[-9., 9.] {
                        m.lathe(
                            "frame",
                            [x, y],
                            &[[1.15, 0.], [0.85, 0.5], [0.75, 3.8], [1.4, 4.2], [1.4, 4.5]],
                            8,
                        );
                    }
                }
            });
        }
        "Rabs Cabinet Radius Foot Front Side Only" => {
            let it =
                x_item(row, "Structure/Trim & Millwork").paint(&[("cabinet", "cabinet-white")]);
            c.add(it, |m| {
                // Decorative arched valance toe-kick foot along front edge.
                let prof = vec![
                    [-12., 0.],
                    [-9.5, 0.],
                    [-8.0, 2.0],
                    [-4.0, 3.0],
                    [0., 3.2],
                    [4.0, 3.0],
                    [8.0, 2.0],
                    [9.5, 0.],
                    [12., 0.],
                    [12., 4.5],
                    [-12., 4.5],
                ];
                m.face("cabinet", &prof, 0., 1.25);
            });
        }
        "Rabs Island Leg" => {
            let it = x_item(row, "Structure/Columns").paint(&[("wood", "wood-white-oak")]);
            c.add(it, |m| {
                m.block("wood", [-2.25, 2.25], [-2.25, 2.25], [0., 4.0]);
                m.loft(
                    "wood",
                    &[
                        lift(&rect(-1.85, 1.85, -1.85, 1.85), 4.0),
                        lift(&rect(-2.15, 2.15, -2.15, 2.15), 29.0),
                    ],
                    false,
                );
                m.block("wood", [-2.25, 2.25], [-2.25, 2.25], [29.0, 34.5]);
            });
        }
        "Rabs Metal Base Cabinet Foot (Millwork)" => {
            let it =
                x_item(row, "Structure/Brackets & Corbels").paint(&[("metal", "metal-brushed")]);
            c.add(it, |m| {
                m.lathe("metal", [0., 0.], &[[0.8, 0.], [0.8, 4.2]], 10);
                m.block("metal", [-1.35, 1.35], [-1.35, 1.35], [4.2, 4.5]);
            });
        }
        "Rabs Metal Base Cabinet Foot-Set Stretch To Fit (Millwork)" => {
            let it = x_item(row, "Kitchen/Organizers").paint(&[("frame", "metal-black")]);
            c.add(it, |m| {
                // Welded steel base cabinet plinth frame with 4 corner feet.
                frame_xy(m, "frame", -12., 12., -10., 10., 3.5, 4.5, 1.0);
                for &x in &[-11.5, 11.5] {
                    for &y in &[-9.5, 9.5] {
                        m.block("frame", [x - 0.5, x + 0.5], [y - 0.5, y + 0.5], [0., 3.5]);
                    }
                }
            });
        }

        // Le Mans Corner Cabinet Shelves (3 rows)
        "Rabs Le Mans Left Hinge Shelf" => {
            let it = x_item(row, "Kitchen/Organizers")
                .paint(&[("cabinet", "cabinet-white"), ("metal", "metal-chrome")]);
            c.add(it, |m| draw_lemans_shelf(m, 30., 18., true));
        }
        "Rabs Le Mans Right Hinge Shelf" => {
            let it = x_item(row, "Kitchen/Organizers")
                .paint(&[("cabinet", "cabinet-white"), ("metal", "metal-chrome")]);
            c.add(it, |m| draw_lemans_shelf(m, 30., 18., false));
        }
        "Rabs Le Mans Right Hinge Shelf-18" => {
            let it = x_item(row, "Kitchen/Organizers")
                .paint(&[("cabinet", "cabinet-white"), ("metal", "metal-chrome")]);
            c.add(it, |m| draw_lemans_shelf(m, 25., 16., false));
        }

        // Kitchen Shelves (26 rows)
        "Cooking Jars as Shelf(Millwork)" => {
            let it = x_item(row, "Wall Shelves/Display")
                .wall(54.)
                .paint(&[("wood", "wood-oak"), ("glass", "glass-clear")]);
            c.add(it, |m| {
                let z = draw_shelf_board(m, 24., 11., 0.85, false, false, false, false);
                for &(x, r, h) in &[
                    (-8.5, 2.0, 7.5),
                    (-4.0, 1.8, 6.2),
                    (0.5, 2.2, 8.2),
                    (5.2, 1.8, 5.5),
                    (9.2, 1.6, 6.8),
                ] {
                    draw_jar(m, x, 5.5, z, r, h);
                }
            });
        }
        "Plates As shelf" => {
            let it = x_item(row, "Wall Shelves/Display")
                .wall(54.)
                .paint(&[("wood", "wood-oak"), ("body", "ceramic-white")]);
            c.add(it, |m| {
                let z = draw_shelf_board(m, 24., 11.5, 0.85, false, false, false, false);
                draw_plate_stack(m, "body", -6.5, 5.8, z, 4.8, 6);
                draw_plate_stack(m, "body", 4.5, 5.8, z, 4.2, 5);
            });
        }
        "Rabs 1.5 inch Faced Shelf" => {
            let it = x_item(row, "Wall Shelves/Display")
                .wall(54.)
                .paint(&[("cabinet", "cabinet-white")]);
            c.add(it, |m| {
                m.block("cabinet", [-15., 15.], [0., 10.75], [0.25, 1.1]);
                // Thickened 1.5" front bullnose fascia lip.
                m.block("cabinet", [-15., 15.], [10.75, 11.6], [0., 1.5]);
            });
        }
        "Rabs Beveled Glass Shelf With Adjustment Pins" => {
            let it = x_item(row, "Cabinets/Shelves and Partitions")
                .paint(&[("glass", "glass-clear"), ("metal", "metal-chrome")]);
            c.add(it, |m| {
                draw_shelf_board(m, 24., 11.5, 0.45, true, true, true, false);
            });
        }
        "Rabs Beveled Shelf" => {
            let it = x_item(row, "Wall Shelves/Display")
                .wall(54.)
                .paint(&[("wood", "wood-white-oak")]);
            c.add(it, |m| {
                draw_shelf_board(m, 24., 11.5, 1.0, false, false, true, false);
            });
        }
        "Rabs Beveled Shelf With Supports" => {
            let it = x_item(row, "Wall Shelves/Bracketed")
                .wall(54.)
                .paint(&[("wood", "wood-white-oak"), ("frame", "metal-black")]);
            c.add(it, |m| {
                draw_shelf_board(m, 30., 11.5, 1.0, false, false, true, true);
            });
        }
        "Rabs Books as Shelf-1" => {
            let it = x_item(row, "Wall Shelves/Display").wall(54.).paint(&[
                ("wood", "wood-oak"),
                ("fabric", "fabric-navy"),
                ("body", "paint-cream"),
                ("accent", "paint-terracotta"),
            ]);
            c.add(it, |m| {
                let z = draw_shelf_board(m, 24., 11.0, 0.85, false, false, false, false);
                draw_book_row(m, -10.5, 9.0, 5.5, z, 2295, true);
            });
        }
        "Rabs Bookshelf Long-1" | "Rabs Bookshelf Long-2" | "Rabs Bookshelf Long-3" => {
            let var = if row.name.ends_with('1') {
                1usize
            } else if row.name.ends_with('2') {
                2
            } else {
                3
            };
            let it = x_item(row, "Wall Shelves/Display").wall(54.).paint(&[
                ("wood", "wood-white-oak"),
                ("fabric", "fabric-charcoal"),
                ("body", "paint-linen"),
                ("accent", "paint-sage"),
            ]);
            c.add(it, |m| {
                let z = draw_shelf_board(m, 36., 11.5, 1.0, false, false, false, false);
                match var {
                    1 => {
                        draw_book_row(m, -16.5, -2.5, 5.8, z, 101, true);
                        draw_book_row(m, 5.0, 16.5, 5.8, z, 102, false);
                        // Small ceramic vase between book groups.
                        m.lathe(
                            "body",
                            [1.5, 5.8],
                            &[[1.6, z], [2.4, z + 3.5], [1.2, z + 7.2]],
                            10,
                        );
                    }
                    2 => {
                        // Horizontal book stack on left + upright books on right.
                        m.block("fabric", [-15.5, -6.5], [2.5, 9.5], [z, z + 1.4]);
                        m.block("body", [-15.0, -7.0], [2.8, 9.2], [z + 1.4, z + 2.6]);
                        m.block("accent", [-14.2, -7.5], [3.2, 8.8], [z + 2.6, z + 3.7]);
                        draw_book_row(m, -2.0, 16.0, 5.8, z, 202, false);
                    }
                    _ => {
                        draw_book_row(m, -16.0, -5.0, 5.8, z, 303, false);
                        draw_bowl_stack(m, "body", 0.5, 5.8, z, 3.6, 1);
                        draw_book_row(m, 6.0, 15.0, 5.8, z, 304, true);
                    }
                }
            });
        }
        "Rabs Dishes as shelf" => {
            let it = x_item(row, "Wall Shelves/Display").wall(54.).paint(&[
                ("wood", "wood-maple"),
                ("body", "ceramic-white"),
                ("accent", "ceramic-black"),
            ]);
            c.add(it, |m| {
                let z = draw_shelf_board(m, 30., 11.5, 0.85, false, false, false, false);
                draw_plate_stack(m, "body", -9.0, 5.8, z, 4.8, 6);
                draw_bowl_stack(m, "accent", 1.0, 5.8, z, 3.4, 4);
                draw_mug(m, "body", 8.5, 5.8, z);
                draw_mug(m, "accent", 12.2, 5.8, z);
            });
        }
        "Rabs Dishes As Shelf Short-1"
        | "Rabs Dishes As Shelf Short-2"
        | "Rabs Dishes As Shelf Short-3" => {
            let var = if row.name.ends_with('1') {
                1usize
            } else if row.name.ends_with('2') {
                2
            } else {
                3
            };
            let it = x_item(row, "Wall Shelves/Display")
                .wall(54.)
                .paint(&[("wood", "wood-maple"), ("body", "ceramic-white")]);
            c.add(it, |m| {
                let z = draw_shelf_board(m, 18., 11.5, 0.85, false, false, false, false);
                match var {
                    1 => {
                        draw_plate_stack(m, "body", -4.2, 5.8, z, 4.2, 6);
                        draw_plate_stack(m, "body", 4.4, 5.8, z, 3.4, 5);
                    }
                    2 => {
                        draw_plate_stack(m, "body", -4.0, 5.8, z, 4.4, 5);
                        draw_bowl_stack(m, "body", 4.6, 5.8, z, 3.2, 4);
                    }
                    _ => {
                        draw_mug(m, "body", -5.5, 5.8, z);
                        draw_mug(m, "body", -1.5, 5.8, z);
                        draw_plate_stack(m, "body", 4.4, 5.8, z, 4.0, 4);
                    }
                }
            });
        }
        "Rabs Glass Shelf With Pins" => {
            let it = x_item(row, "Cabinets/Shelves and Partitions")
                .paint(&[("glass", "glass-clear"), ("metal", "metal-chrome")]);
            c.add(it, |m| {
                draw_shelf_board(m, 24., 11.5, 0.375, true, true, false, false);
            });
        }
        "Rabs Pinned Glass Shelf With Dishes Long-1"
        | "Rabs Pinned Glass Shelf With Dishes Long-2"
        | "Rabs Pinned Glass Shelf With Dishes Long-3" => {
            let var = if row.name.ends_with('1') {
                1usize
            } else if row.name.ends_with('2') {
                2
            } else {
                3
            };
            let it = x_item(row, "Cabinets/Shelves and Partitions").paint(&[
                ("glass", "glass-clear"),
                ("metal", "metal-chrome"),
                ("body", "ceramic-white"),
            ]);
            c.add(it, |m| {
                let z = draw_shelf_board(m, 36., 11.5, 0.375, true, true, false, false);
                match var {
                    1 => {
                        draw_plate_stack(m, "body", -11.5, 5.8, z, 4.8, 6);
                        draw_plate_stack(m, "body", 0.0, 5.8, z, 4.2, 5);
                        draw_bowl_stack(m, "body", 11.0, 5.8, z, 3.4, 4);
                    }
                    2 => {
                        draw_bowl_stack(m, "body", -11.5, 5.8, z, 3.5, 4);
                        for i in 0..4 {
                            let gx = -4.5 + i as f64 * 3.8;
                            m.lathe("glass", [gx, 5.8], &[[1.3, z], [1.5, z + 4.8]], 8);
                        }
                        draw_plate_stack(m, "body", 11.5, 5.8, z, 4.4, 5);
                    }
                    _ => {
                        draw_plate_stack(m, "body", -10.0, 5.8, z, 4.8, 7);
                        draw_mug(m, "body", 0.5, 5.8, z);
                        draw_mug(m, "body", 4.5, 5.8, z);
                        draw_bowl_stack(m, "body", 11.5, 5.8, z, 3.4, 3);
                    }
                }
            });
        }
        "Rabs Pinned Glass Shelf With Dishes Short-1"
        | "Rabs Pinned Glass Shelf With Dishes Short-2"
        | "Rabs Pinned Glass Shelf With Dishes Short-3"
        | "Rabs Pinned Glass Shelf With Dishes Short-4"
        | "Rabs Pinned Glass Shelf With Dishes Short-5" => {
            let var: usize = row
                .name
                .chars()
                .last()
                .and_then(|ch| ch.to_digit(10))
                .unwrap_or(1) as usize;
            let it = x_item(row, "Cabinets/Shelves and Partitions").paint(&[
                ("glass", "glass-clear"),
                ("metal", "metal-chrome"),
                ("body", "ceramic-white"),
            ]);
            c.add(it, |m| {
                let z = draw_shelf_board(m, 18., 11.5, 0.375, true, true, false, false);
                match var {
                    1 => {
                        draw_plate_stack(m, "body", -3.8, 5.8, z, 4.4, 5);
                        draw_mug(m, "body", 4.8, 5.8, z);
                    }
                    2 => {
                        draw_bowl_stack(m, "body", -4.2, 5.8, z, 3.3, 4);
                        draw_bowl_stack(m, "body", 4.2, 5.8, z, 3.3, 3);
                    }
                    3 => {
                        draw_plate_stack(m, "body", 0.0, 5.8, z, 4.8, 7);
                    }
                    4 => {
                        for &gx in &[-5.5, -1.8, 1.8] {
                            m.lathe("glass", [gx, 5.8], &[[1.3, z], [1.5, z + 4.5]], 8);
                        }
                        draw_mug(m, "body", 5.8, 5.8, z);
                    }
                    _ => {
                        draw_mug(m, "body", -5.2, 5.8, z);
                        draw_mug(m, "body", -1.2, 5.8, z);
                        draw_bowl_stack(m, "body", 4.5, 5.8, z, 3.4, 4);
                    }
                }
            });
        }
        "Wine Shelf Type 1" => {
            let it = x_item(row, "Kitchen/Organizers").paint(&[("wood", "wood-oak")]);
            c.add(it, |m| {
                // Scalloped notched horizontal wine cradle shelf.
                m.block("wood", [-12., 12.], [-6., 6.], [0., 0.75]);
                for &y in &[-4.2, 4.2] {
                    for i in 0..6 {
                        let x = lerp(-11.2, 11.2, i as f64 / 5.);
                        m.block("wood", [x - 0.5, x + 0.5], [y - 0.5, y + 0.5], [0.75, 2.8]);
                    }
                }
            });
        }
        "Wine Shelf Type 2" => {
            let it = x_item(row, "Kitchen/Organizers").paint(&[("wood", "wood-walnut")]);
            c.add(it, |m| {
                // X-lattice diamond wine cubby shelf insert.
                frame_xz(m, "wood", -12., 12., 0., 12., -6., 6., 0.75);
                for &cx in &[-6., 6.] {
                    let p1 = vec![
                        [cx - 5.2, 0.8],
                        [cx + 5.2, 11.2],
                        [cx + 4.6, 11.2],
                        [cx - 5.2, 1.4],
                    ];
                    let p2 = vec![
                        [cx - 5.2, 11.2],
                        [cx + 5.2, 0.8],
                        [cx + 4.6, 0.8],
                        [cx - 5.2, 10.6],
                    ];
                    m.face("wood", &p1, -5.6, 5.6);
                    m.face("wood", &p2, -5.6, 5.6);
                }
            });
        }

        // Landscaping Ledge Rock Brick
        "Rabs Stone Ledge Rock Brick For Distribution" => {
            let it = x_item(row, "Outdoor/Yard and Garden").paint(&[("stone", "stone-ledgestone")]);
            c.add(it, |m| {
                let back = rect(-7.0, 7.0, 0., 3.5);
                let front = rect(-6.4, 6.4, 0.3, 3.2);
                let ring =
                    |q: &[P2], y: f64| q.iter().map(|p| at(p[0], y, p[1])).collect::<Vec<_>>();
                m.loft(
                    "stone",
                    &[ring(&back, 0.), ring(&back, 4.0), ring(&front, 5.0)],
                    false,
                );
            });
        }

        // Window Treatments
        "Pleated Blinds Pulled" => {
            let it = x_item(row, "Decor/Window Treatments")
                .wall(72.)
                .paint(&[("fabric", "fabric-white"), ("trim", "metal-white")]);
            c.add(it, |m| {
                // Headrail, stacked accordion pleats, and bottom rail.
                m.block("trim", [-18., 18.], [0., 2.0], [6.8, 8.0]);
                for i in 0..6 {
                    let z = 1.2 + i as f64 * 0.9;
                    let y0 = if i % 2 == 0 { 0.1 } else { 0.45 };
                    let y1 = if i % 2 == 0 { 1.65 } else { 2.0 };
                    m.block("fabric", [-17.8, 17.8], [y0, y1], [z, z + 0.55]);
                }
                m.block("trim", [-18., 18.], [0.1, 1.9], [0., 0.85]);
            });
        }

        // Columns
        "Doric Faceted Half Column" => {
            let it = x_item(row, "Structure/Columns").paint(&[("mantel", "trim-white")]);
            c.add(it, |m| {
                draw_fluted_column(m, "mantel", 5.5, 96., true, true)
            });
        }

        // Garage Weather Stripping & Security / Sliding Doors
        "Rabs Garage Door Weather Stripping(Shutter-Millwork-Closed)" => {
            let it = x_item(row, "Structure/Trim & Millwork")
                .paint(&[("trim", "plastic-white"), ("rubber", "rubber-black")]);
            c.add(it, |m| {
                m.block("trim", [-0.75, 0.75], [0., 1.8], [0., 96.]);
                let flap = vec![[0.6, 0.4], [2.4, 1.3], [2.25, 1.6], [0.6, 0.85]];
                m.prism("rubber", &flap, 0., 96.);
            });
        }
        "Rabs Garage Weather Stripping(Millwork Closed Shutter)" => {
            let it = x_item(row, "Structure/Trim & Millwork")
                .paint(&[("trim", "trim-white"), ("rubber", "rubber-black")]);
            c.add(it, |m| {
                m.block("trim", [-0.65, 0.65], [0., 1.5], [0., 84.]);
                let flap = vec![[0.5, 0.3], [2.1, 1.1], [1.95, 1.4], [0.5, 0.7]];
                m.prism("rubber", &flap, 0., 84.);
            });
        }
        "Rabs Security Door" | "Rabs Security Door Half as Shutter" => {
            let half = row.name.contains("Half");
            let w = if half { 18. } else { 36. };
            let it = x_item(row, "Structure/Entry & Porch")
                .paint(&[("frame", "metal-black"), ("mesh", "metal-iron")]);
            c.add(it, |m| {
                let hw = w * 0.5;
                frame_xz(m, "frame", -hw, hw, 0., 80., -0.85, 0.85, 1.75);
                // Bottom steel kick plate.
                m.block("frame", [-hw + 1.75, hw - 1.75], [-0.5, 0.5], [1.75, 13.0]);
                // Security vertical pickets + perforated screen backing.
                m.block("mesh", [-hw + 1.8, hw - 1.8], [-0.15, 0.15], [13.0, 78.25]);
                let n = if half { 3 } else { 7 };
                for i in 0..n {
                    let x = lerp(-hw + 3.5, hw - 3.5, i as f64 / (n - 1).max(1) as f64);
                    m.block("frame", [x - 0.35, x + 0.35], [-0.45, 0.45], [13.0, 78.25]);
                }
                // Lockbox & mid cross rail.
                m.block("frame", [-hw + 1.75, hw - 1.75], [-0.6, 0.6], [36.0, 38.0]);
                m.block("frame", [hw - 4.5, hw - 1.75], [-0.85, 0.85], [34.0, 42.0]);
            });
        }
        "Surface Door Frame/Trim" => {
            let it = x_item(row, "Structure/Trim & Millwork")
                .paint(&[("trim", "trim-white"), ("frame", "metal-black")]);
            c.add(it, |m| {
                // Door perimeter casing jambs & header + flat-bar sliding barn door track.
                m.block("trim", [-19., -15.5], [0., 1.2], [0., 82.]);
                m.block("trim", [15.5, 19.], [0., 1.2], [0., 82.]);
                m.block("trim", [-19., 19.], [0., 1.4], [82., 86.]);
                m.block("frame", [-34., 34.], [1.4, 2.2], [83.2, 85.0]);
            });
        }

        // Ladder Rungs
        "Lower Rung" => {
            let it = x_item(row, "Structure/Trim & Millwork")
                .paint(&[("wood", "wood-oak"), ("frame", "metal-black")]);
            c.add(it, |m| {
                m.block("wood", [-8., 8.], [-1.6, 1.6], [0., 1.25]);
                for &sx in &[-8.35, 8.35] {
                    m.block("frame", [sx - 0.35, sx + 0.35], [-1.7, 1.7], [-0.3, 1.6]);
                }
            });
        }

        // Foundation & Framing Posts
        "Realistic Post with Footing" => {
            let it = x_item(row, "Structure/Foundation").paint(&[
                ("concrete", "concrete"),
                ("metal", "metal-galvanized"),
                ("wood", "lumber-treated"),
            ]);
            c.add(it, |m| draw_post_footing(m, 0));
        }
        "Column Post With CC and BC" => {
            let it = x_item(row, "Structure/Columns")
                .paint(&[("wood", "lumber-spf"), ("metal", "metal-galvanized")]);
            c.add(it, |m| draw_post_footing(m, 1));
        }
        "Post with Footing and Through Bolt" => {
            let it = x_item(row, "Structure/Foundation").paint(&[
                ("concrete", "concrete"),
                ("frame", "metal-black"),
                ("wood", "wood-cedar"),
            ]);
            c.add(it, |m| draw_post_footing(m, 2));
        }

        // Table Components
        "Scandinavian Table Leg" => {
            let it = x_item(row, "Structure/Brackets & Corbels").paint(&[("wood", "wood-ash")]);
            c.add(it, |m| {
                // Clean splayed tapered Scandinavian ash table leg with top apron tenon block.
                m.block("wood", [-1.6, 1.6], [-1.6, 1.6], [26.5, 28.5]);
                m.loft(
                    "wood",
                    &[
                        lift(&rounded(-0.65, 0.65, 1.8, 3.1, 0.3, 2), 0.0),
                        lift(&rounded(-1.35, 1.35, -1.35, 1.35, 0.4, 2), 26.5),
                    ],
                    false,
                );
            });
        }

        // Window Components (6 rows)
        "Anderson Casement Frame" => {
            let it = x_item(row, "Structure/Window Trim & Sills")
                .wall(36.)
                .paint(&[("frame", "window-frame-white"), ("glass", "glass-clear")]);
            c.add(it, |m| draw_window_frame(m, 30., 4.5, 48., true, false));
        }
        "Beam With Corbels Above Casing (Millwork)" => {
            let it = x_item(row, "Structure/Brackets & Corbels")
                .wall(82.)
                .paint(&[("wood", "wood-cedar")]);
            c.add(it, |m| {
                // Rustic timber window header lintel + twin curved support corbels.
                m.block("wood", [-24., 24.], [0., 6.0], [5.5, 11.5]);
                for &sx in &[-17., 17.] {
                    let corb = vec![[0., 0.], [2.0, 0.], [5.2, 3.8], [5.2, 5.5], [0., 5.5]];
                    m.run("wood", &corb, sx - 1.75, sx + 1.75);
                }
            });
        }
        "Corbel With Beam Above Window(Millwork)" => {
            let it = x_item(row, "Structure/Brackets & Corbels")
                .wall(82.)
                .paint(&[("wood", "wood-walnut")]);
            c.add(it, |m| {
                // Deeper craftsman header beam with stepped knee-brace corbels.
                m.block("wood", [-22., 22.], [0., 7.0], [6.5, 13.5]);
                for &sx in &[-15.5, 15.5] {
                    let corb = vec![
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 2.2],
                        [6.2, 4.8],
                        [6.2, 6.5],
                        [0., 6.5],
                    ];
                    m.run("wood", &corb, sx - 2.0, sx + 2.0);
                }
            });
        }
        "Rabs Anderson Slider Frame(as shutter)" => {
            let it = x_item(row, "Decor/Window Shutters")
                .wall(36.)
                .paint(&[("frame", "window-frame-black"), ("glass", "glass-clear")]);
            c.add(it, |m| draw_window_frame(m, 18., 3.0, 42., false, false));
        }
        "Rabs Casement Frame(As Shutter)" => {
            let it = x_item(row, "Decor/Window Shutters")
                .wall(36.)
                .paint(&[("frame", "window-frame-white"), ("glass", "glass-clear")]);
            c.add(it, |m| draw_window_frame(m, 18., 2.5, 48., false, true));
        }
        "Sash Stop" => {
            let it = x_item(row, "Structure/Window Trim & Sills").paint(&[("trim", "trim-white")]);
            c.add(it, |m| {
                let sec = vec![[0., 0.], [0.75, 0.], [0.75, 0.55], [0.5, 0.75], [0., 0.75]];
                m.prism("trim", &sec, 0., 36.0);
            });
        }

        // Bedroom Mattress Part (1 row)
        "Mattress Upper Half" => {
            let it = x_item(row, "Furniture/Bedroom").paint(&[("fabric", "fabric-white")]);
            c.add(it, |m| {
                m.soft("fabric", [-30., 30.], [-20., 20.], [0., 6.5], 1.5);
            });
        }

        // Living Room Sofa Builder Cushions & Pillows (8 rows)
        "Couch Cushion (Millwork)" => {
            let it = x_item(row, "Furniture/Living Room").paint(&[("fabric", "fabric-linen")]);
            c.add(it, |m| draw_sofa_cushion(m, 28., 28., 6.5, false));
        }
        "Pillow-Center (Millwork)" => {
            let it = x_item(row, "Furniture/Living Room").paint(&[("fabric", "fabric-chambray")]);
            c.add(it, |m| draw_pillow(m, 18., 6.0, 18., 0., 0.));
        }
        "Pillow-Left (Millwork)" => {
            let it = x_item(row, "Furniture/Living Room").paint(&[("fabric", "fabric-beige")]);
            c.add(it, |m| draw_pillow(m, 18., 6.0, 18., 18., 0.));
        }
        "Pillow-Left-Offset 6\" for Cushion Back Sofa (Millwork)" => {
            let it = x_item(row, "Furniture/Living Room").paint(&[("fabric", "fabric-beige")]);
            c.add(it, |m| draw_pillow(m, 18., 6.0, 18., 18., 6.));
        }
        "Pillow-Right(Millwork)" => {
            let it = x_item(row, "Furniture/Living Room").paint(&[("fabric", "fabric-beige")]);
            c.add(it, |m| draw_pillow(m, 18., 6.0, 18., -18., 0.));
        }
        "Pillow-Right-Offset 6\" for Cushion Back Sofa(Millwork)" => {
            let it = x_item(row, "Furniture/Living Room").paint(&[("fabric", "fabric-beige")]);
            c.add(it, |m| draw_pillow(m, 18., 6.0, 18., -18., 6.));
        }
        "Rabs Left Right Cushion Back (Millwork)" => {
            let it = x_item(row, "Furniture/Living Room").paint(&[("fabric", "fabric-linen")]);
            c.add(it, |m| draw_sofa_cushion(m, 28., 10.0, 18., true));
        }
        "Sofa Back Cushion (Millwork)" => {
            let it = x_item(row, "Furniture/Living Room").paint(&[("fabric", "fabric-linen")]);
            c.add(it, |m| draw_sofa_cushion(m, 28., 8.5, 19., true));
        }

        // Art Painting Parts / Photo Matting (3 rows)
        "Matting Only" => {
            let it = x_item(row, "Decor/Wall Decor")
                .wall(54.)
                .paint(&[("paper", "fabric-cream")]);
            c.add(it, |m| {
                frame_xz(m, "paper", -8., 8., 0., 20., 0., 0.25, 2.2);
            });
        }
        "Rabs Photo Matting" => {
            let it = x_item(row, "Decor/Wall Decor")
                .wall(54.)
                .paint(&[("paper", "fabric-white")]);
            c.add(it, |m| {
                frame_xz(m, "paper", -9., 9., 0., 22., 0., 0.35, 3.0);
            });
        }

        // Railing & Staircase Package: Newels (6 rows)
        "Atlanta Stair Newel 1" => {
            let it = x_item(row, "Stairs/Newel Posts")
                .paint(&[("wood", "wood-oak"), ("trim", "trim-white")]);
            c.add(it, |m| draw_newel_or_baluster(m, "atlanta-1"));
        }
        "Atlants Stair Newel 2" => {
            let it = x_item(row, "Stairs/Newel Posts")
                .paint(&[("wood", "wood-white-oak"), ("trim", "trim-white")]);
            c.add(it, |m| draw_newel_or_baluster(m, "atlanta-2"));
        }
        "Capped Post with Trim" => {
            let it = x_item(row, "Stairs/Newel Posts").paint(&[("trim", "trim-white")]);
            c.add(it, |m| draw_newel_or_baluster(m, "capped-post"));
        }
        "Picket" => {
            let it = x_item(row, "Stairs/Balusters & Spindles").paint(&[("wood", "wood-oak")]);
            c.add(it, |m| draw_newel_or_baluster(m, "picket"));
        }
        "R-03" => {
            let it = x_item(row, "Stairs/Newel Posts").paint(&[("wood", "wood-cherry")]);
            c.add(it, |m| draw_newel_or_baluster(m, "r-03"));
        }
        "Rabs Face Mount Post" => {
            let it = x_item(row, "Stairs/Newel Posts").paint(&[("frame", "metal-black")]);
            c.add(it, |m| draw_newel_or_baluster(m, "face-mount"));
        }

        // Railing & Staircase Package: Railing Components (6 rows)
        "Chain Link Newel" => {
            let it = x_item(row, "Stairs/Newel Posts").paint(&[("metal", "metal-galvanized")]);
            c.add(it, |m| draw_newel_or_baluster(m, "chain-link"));
        }
        "Post With Pier" => {
            let it = x_item(row, "Stairs/Newel Posts").paint(&[
                ("stone", "stone-ledgestone"),
                ("crown", "stone-limestone"),
                ("trim", "trim-white"),
            ]);
            c.add(it, |m| draw_newel_or_baluster(m, "post-pier"));
        }
        "Rabs 42 in Cable Rail Post" => {
            let it = x_item(row, "Stairs/Newel Posts")
                .paint(&[("frame", "metal-black"), ("metal", "metal-stainless")]);
            c.add(it, |m| draw_newel_or_baluster(m, "cable-post-42"));
        }
        "Rabs Custom Wood Baluster" => {
            let it = x_item(row, "Stairs/Balusters & Spindles").paint(&[("wood", "wood-oak")]);
            c.add(it, |m| draw_newel_or_baluster(m, "wood-baluster"));
        }
        "Rabs Outboard Railing Post" => {
            let it = x_item(row, "Stairs/Newel Posts")
                .paint(&[("frame", "metal-black"), ("wood", "wood-cedar")]);
            c.add(it, |m| draw_newel_or_baluster(m, "outboard-post"));
        }
        "Rabs Spindle Baluster" => {
            let it =
                x_item(row, "Stairs/Balusters & Spindles").paint(&[("wood", "wood-white-oak")]);
            c.add(it, |m| draw_newel_or_baluster(m, "spindle"));
        }

        // Railing & Staircase Package: Railing Panels Only (16 rows)
        "Arches Railing Panel(Millwork)" => {
            let it = x_item(row, "Stairs/Guardrails & Panels").paint(&[("frame", "metal-black")]);
            c.add(it, |m| draw_railing_panel(m, "arches"));
        }
        "Avalon Heights Railing Panel Only(Millwork)" => {
            let it = x_item(row, "Stairs/Guardrails & Panels").paint(&[("frame", "metal-black")]);
            c.add(it, |m| draw_railing_panel(m, "avalon"));
        }
        "Avalon Heights Railing Panel Only V2(Millwork)" => {
            let it = x_item(row, "Stairs/Guardrails & Panels").paint(&[("frame", "metal-bronze")]);
            c.add(it, |m| draw_railing_panel(m, "avalon-v2"));
        }
        "Cable Rail For Staircase" => {
            let it = x_item(row, "Stairs/Guardrails & Panels")
                .paint(&[("frame", "metal-black"), ("metal", "metal-stainless")]);
            c.add(it, |m| draw_railing_panel(m, "cable-stair"));
        }
        "Dog Ear Without Battens" => {
            let it = x_item(row, "Outdoor/Yard and Garden").paint(&[("wood", "wood-cedar")]);
            c.add(it, |m| draw_railing_panel(m, "dog-ear"));
        }
        "Gatsby Railing Panel(Millwork)" => {
            let it = x_item(row, "Stairs/Guardrails & Panels")
                .paint(&[("frame", "metal-black"), ("brass", "metal-brass")]);
            c.add(it, |m| draw_railing_panel(m, "gatsby"));
        }
        "Ovulare Railing Panel(Millwork)" => {
            let it = x_item(row, "Stairs/Guardrails & Panels").paint(&[("frame", "metal-black")]);
            c.add(it, |m| draw_railing_panel(m, "ovulare"));
        }
        "Rabs 42 in Cable Rail Panel" => {
            let it = x_item(row, "Stairs/Guardrails & Panels")
                .paint(&[("frame", "metal-black"), ("metal", "metal-stainless")]);
            c.add(it, |m| draw_railing_panel(m, "cable-42"));
        }
        "Rabs Cable Rail" => {
            let it = x_item(row, "Stairs/Guardrails & Panels")
                .paint(&[("frame", "metal-black"), ("metal", "metal-stainless")]);
            c.add(it, |m| draw_railing_panel(m, "cable-36"));
        }
        "Rabs Cable Rail 42 with Intermediate Post" => {
            let it = x_item(row, "Stairs/Guardrails & Panels")
                .paint(&[("frame", "metal-black"), ("metal", "metal-stainless")]);
            c.add(it, |m| draw_railing_panel(m, "cable-42-mid"));
        }
        "Rabs Cedar Slatted Fence Panel" => {
            let it = x_item(row, "Outdoor/Yard and Garden")
                .paint(&[("wood", "wood-cedar"), ("frame", "metal-black")]);
            c.add(it, |m| draw_railing_panel(m, "cedar-slat"));
        }
        "Rabs Glass Panel for Railing" => {
            let it = x_item(row, "Stairs/Guardrails & Panels")
                .paint(&[("glass", "glass-clear"), ("metal", "metal-stainless")]);
            c.add(it, |m| draw_railing_panel(m, "glass-panel"));
        }
        "Rabs Low Privacy Fence Panel" => {
            let it = x_item(row, "Outdoor/Yard and Garden")
                .paint(&[("wood", "wood-cedar"), ("frame", "metal-black")]);
            c.add(it, |m| draw_railing_panel(m, "low-privacy"));
        }
        "Redwood Ridge Panel Only ( Millwork )" => {
            let it = x_item(row, "Stairs/Guardrails & Panels")
                .paint(&[("wood", "wood-mahogany"), ("frame", "metal-black")]);
            c.add(it, |m| draw_railing_panel(m, "redwood-ridge"));
        }
        "Redwood Ridge Panel Only with offset ( Millwork )" => {
            let it = x_item(row, "Stairs/Guardrails & Panels")
                .paint(&[("wood", "wood-mahogany"), ("frame", "metal-black")]);
            c.add(it, |m| draw_railing_panel(m, "redwood-offset"));
        }
        "Twin Peaks Panel For Railing(Millwork)" => {
            let it = x_item(row, "Stairs/Guardrails & Panels")
                .paint(&[("frame", "metal-black"), ("wood", "wood-cedar")]);
            c.add(it, |m| draw_railing_panel(m, "twin-peaks"));
        }

        _ => {
            let it = x_item(row, "Structure/Trim & Millwork").paint(&[("wood", "wood-white-oak")]);
            c.add(it, |m| m.block("wood", [-6., 6.], [-1., 1.], [0., 12.]));
        }
    }
}
