use super::*;

fn each_look() -> impl Iterator<Item = (&'static Family, &'static Preset, json::Owned)> {
    FAMILIES.iter().flat_map(|f| {
        f.presets.iter().map(move |p| {
            let mut settings = f.new_settings();
            f.write_preset(p, settings.edit());
            (f, p, settings)
        })
    })
}

fn look(kind: &CStr, changes: &[(&CStr, f64)], layout: &CStr) -> Surface {
    let family = FAMILIES.iter().find(|f| f.id == kind).unwrap();
    let mut settings = family.new_settings();
    if !layout.is_empty() {
        settings.edit().set_text(c"layout", layout);
    }
    for (key, value) in changes {
        settings.edit().set_number(key, *value);
    }
    Surface::new(recipe(settings.view()).unwrap())
}

fn layouts(family: &Family) -> Vec<CString> {
    family
        .layouts
        .to_str()
        .unwrap()
        .split('|')
        .map(|part| encoded(part.split_once('=').unwrap().0))
        .collect()
}

fn material(kind: usize) -> json::Owned {
    let mut draft = new_material(PlanRef::empty(), &FAMILIES[kind]);
    draft.edit().field(SETTINGS).set_text(c"resolution", c"256");
    draft
}

/// Follow the same steps as the dialog, without its windows.
fn store(plan: &mut json::Owned, mut draft: json::Owned) -> CString {
    start_finish(PlanRef::empty(), draft.edit());
    assert!(finish_picture(draft.edit()));
    let draft = PendingFinish::new(draft).install_for_test(plan.edit()).unwrap();
    store_definition(plan.edit(), PlanRef::empty(), None, draft).unwrap()
}

#[test]
fn presets_name_real_settings_with_values_in_range() {
    for (family, preset, settings) in each_look() {
        for part in [preset.values, family.base].into_iter().flat_map(|v| v.split(';')) {
            let (key, value) = part.split_once('=').unwrap();
            let key = encoded(key);
            if key.as_c_str() == c"layout" {
                assert!(option_exists(family.layouts, &encoded(value)), "{}", preset.id);
            } else if COLORS.iter().any(|(name, _)| *name == key.as_c_str()) {
                assert!(parse_color(value.as_bytes(), false).is_some(), "{}", preset.id);
            } else {
                let p = family.params().find(|p| p.key == key.as_c_str()).expect(preset.id);
                if p.kind == CHOICE {
                    assert!(option_exists(family.options(p.key), &encoded(value)));
                } else {
                    let n: f64 = value.parse().unwrap();
                    assert!((p.low..=p.high).contains(&n), "{} {part}", preset.id);
                }
            }
        }
        let cleaned = clean(settings.view()).unwrap();
        for part in settings.view().children() {
            let other = cleaned.view().field(part.key().unwrap());
            assert_eq!(part.scalar_number(), other.scalar_number());
            assert_eq!(part.as_text(), other.as_text());
        }
        assert_eq!(settings.view().count(), cleaned.view().count());
    }
}

#[test]
fn the_same_settings_always_paint_the_same_pixels() {
    for (_, preset, mut settings) in each_look() {
        let first = paint(&Surface::new(recipe(settings.view()).unwrap()), 96, 256);
        let again = paint(&Surface::new(recipe(settings.view()).unwrap()), 96, 256);
        assert_eq!(first.colors, again.colors, "{}", preset.id);
        assert_eq!(first.relief, again.relief, "{}", preset.id);
        assert!(first.colors.iter().all(|c| c >> 24 == 255));
        settings.edit().set_number(c"seed", 77.);
        let other = paint(&Surface::new(recipe(settings.view()).unwrap()), 96, 256);
        assert_ne!(first.colors, other.colors, "{}", preset.id);
    }
}

#[test]
fn opposite_edges_continue_into_each_other() {
    for (_, preset, settings) in each_look() {
        let s = Surface::new(recipe(settings.view()).unwrap());
        // A step over the seam may be no rougher than steps of the same
        // length elsewhere. Float rounding allows a rare odd pixel.
        let e = 0.0015;
        let gap = |a: ([f32; 3], f32), b: ([f32; 3], f32)| {
            (0..3).map(|i| (a.0[i] - b.0[i]).abs()).sum::<f32>() + (a.1 - b.1).abs()
        };
        const N: usize = 400;
        // Neighboring units may differ, but only where an edge runs.
        let edge = |a: (u32, f32), b: (u32, f32)| a.0 != b.0 && a.1 < 0.03 && b.1 < 0.03;
        let rough = |at: &dyn Fn(f32) -> [(f32, f32); 2]| {
            (0..N)
                .filter(|&i| {
                    let [a, b] = at((i as f32 + 0.37) / N as f32);
                    !edge(s.probe(a.0, a.1), s.probe(b.0, b.1))
                        && gap(s.texel(a.0, a.1), s.texel(b.0, b.1)) > 0.12
                })
                .count()
        };
        let (w, h) = (s.width, s.height);
        let across = rough(&|t| [(w - e, t * h), (e, t * h)]);
        let down = rough(&|t| [(t * w, h - e), (t * w, e)]);
        let mut most = [0, 0];
        for k in 1..60 {
            let (x, y) = (w * k as f32 / 60.3, h * k as f32 / 60.3);
            most[0] = most[0].max(rough(&|t| [(x - e, t * h), (x + e, t * h)]));
            most[1] = most[1].max(rough(&|t| [(t * w, y - e), (t * w, y + e)]));
        }
        assert!(across <= most[0] + 4, "{} {across} {most:?}", preset.id);
        assert!(down <= most[1] + 4, "{} {down} {most:?}", preset.id);
        // The same unit is found on both sides wherever it spans the seam.
        for i in 0..N {
            let y = (i as f32 + 0.41) / N as f32 * s.height;
            let ((a, da), (b, db)) = (s.probe(s.width - e, y), s.probe(e, y));
            if da > 0.03 && db > 0.03 {
                assert_eq!(a, b, "{} at {y}", preset.id);
            }
        }
    }
}

#[test]
fn units_and_joints_have_the_entered_size() {
    // Count courses up the middle of a brick wall texture and measure each.
    let s = look(c"masonry", &[(c"wear", 0.), (c"rough", 0.)], c"running");
    let step = 0.005;
    let mut runs = Vec::new();
    let (mut start, mut last) = (0., s.probe(1.1, 0.).1 > 0.);
    let n = (s.height / step) as usize;
    for i in 1..n {
        let y = i as f32 * step;
        let brick = s.probe(1.1, y).1 > 0.;
        if brick != last {
            runs.push((last, y - start));
            (start, last) = (y, brick);
        }
    }
    let courses = (s.height / 2.625).round();
    assert!((s.height - courses * 2.625).abs() < 1e-3);
    // The first run starts in the middle of a joint.
    for (brick, size) in &runs[1..] {
        let expected = if *brick { 2.25 } else { 0.375 };
        assert!((size - expected).abs() < 0.02, "{brick} {size}");
    }
    assert!(runs.len() as f32 >= courses);
    let bricks = s.width / 8.;
    assert!((bricks - bricks.round()).abs() < 1e-4);

    // Metric sizes work the same way: 200 x 100 mm tile with 3 mm grout.
    let mm = 1. / 25.4;
    let s = look(
        c"tile",
        &[(c"length", 200. * mm), (c"width", 100. * mm), (c"joint", 3. * mm)],
        c"grid",
    );
    let across = f64::from(s.width) / (203. * mm);
    let down = f64::from(s.height) / (103. * mm);
    assert!((across - across.round()).abs() < 1e-4 && (down - down.round()).abs() < 1e-4);

    // A herringbone board keeps both its length and its width.
    for kind in [c"wood", c"tile"] {
        let s = look(kind, &[(c"length", 18.), (c"width", 3.), (c"joint", 0.)], c"herringbone");
        let mut area = std::collections::HashMap::<u32, f64>::new();
        let n = 700;
        let cell = f64::from(s.width) * f64::from(s.height) / f64::from(n * n);
        for i in 0..n * n {
            let x = ((i % n) as f32 + 0.5) / n as f32 * s.width;
            let y = ((i / n) as f32 + 0.5) / n as f32 * s.height;
            let (id, d) = s.probe(x, y);
            assert!((-1e-3..=1.501).contains(&d));
            *area.entry(id).or_default() += cell;
        }
        assert!(area.values().all(|a| (a - 54.).abs() < 1.5), "{:?}", area.values());
    }
}

#[test]
fn every_layout_is_visible_and_different() {
    for family in &FAMILIES {
        let mut seen: Vec<(CString, Vec<u32>)> = Vec::new();
        for layout in layouts(family) {
            let mut settings = family.new_settings();
            settings.edit().set_text(c"layout", &layout);
            settings.edit().set_number(c"length", 8.);
            settings.edit().set_number(c"width", if family.mark == 't' { 4. } else { 2.5 });
            settings.edit().set_number(c"joint", 0.25);
            let s = Surface::new(recipe(settings.view()).unwrap());
            let mut colors = vec![0; 128 * 128];
            let mut relief = vec![0; 128 * 128];
            s.paint(128, &mut colors, &mut relief);
            let (low, high) = relief
                .iter()
                .fold((255, 0), |(a, b), &z| (z.min(a), z.max(b)));
            assert!(high - low > 40, "{layout:?} has no relief");
            let distinct: std::collections::HashSet<_> = colors.iter().collect();
            assert!(distinct.len() > 60, "{layout:?} is nearly blank");
            for (name, other) in &seen {
                let changed = colors
                    .iter()
                    .zip(other)
                    .filter(|(a, b)| (0..3).any(|i| ((*a >> (i * 8)) & 255).abs_diff((*b >> (i * 8)) & 255) > 12))
                    .count();
                assert!(changed > 1200, "{layout:?} looks like {name:?}");
            }
            seen.push((layout, colors));
        }
    }
}

#[test]
fn damaged_settings_are_clamped_and_stay_paintable() {
    let mut item = json::Owned::from_bytes(
        br##"{"id":"custom:a","name":"A","color":"#808080","generator":{"kind":"tile","layout":"nope",
        "length":1e300,"width":-4,"joint":99,"vein":"x","seed":1.5e18,"color":"red","body":"lava","junk":[1,2,3],
        "resolution":"99999"}}"##,
    )
    .unwrap();
    sanitize(item.edit());
    let s = item.view().field(SETTINGS);
    assert!(s.field(c"junk").is_null() && s.is(c"layout", c"grid") && s.is(c"body", c"stone"));
    assert_eq!((s.num(c"length"), s.num(c"width"), s.num(c"joint")), (240., 0.25, 4.));
    assert!(s.is(c"resolution", c"1024") && s.num(c"seed") == 999_999.);
    let stamp = item.view().stamp(0);
    sanitize(item.edit());
    assert_eq!(item.view().stamp(0), stamp);
    item.edit().field(SETTINGS).set_text(c"kind", c"lava");
    sanitize(item.edit());
    assert!(!item.view().has(SETTINGS));

    // Extremes of every number, in every layout, finish quickly and keep
    // each repeat bounded.
    for family in &FAMILIES {
        for layout in layouts(family) {
            for (length, width, joint) in
                [(240., 0.25, 0.), (0.5, 96., 4.), (0.5, 0.25, 4.), (240., 96., 4.)]
            {
                for high in [false, true] {
                    let mut settings = family.new_settings();
                    let mut edit = settings.edit();
                    for p in family.params().filter(|p| p.kind != CHOICE) {
                        edit.set_number(p.key, if high { p.high } else { p.low });
                    }
                    edit.set_text(c"layout", &layout);
                    edit.set_number(c"length", length);
                    edit.set_number(c"width", width);
                    edit.set_number(c"joint", joint);
                    let s = Surface::new(recipe(settings.view()).unwrap());
                    assert!((0.5..=2000.).contains(&s.width), "{layout:?} {}", s.width);
                    assert!((0.5..=2000.).contains(&s.height), "{layout:?} {}", s.height);
                    let (w, h) = s.pixels(64, 2048);
                    assert!(w >= 8 && h >= 8 && w * h < 64 * 64 * 2);
                    let image = paint(&s, 64, 256);
                    assert!(image.colors.iter().all(|c| c >> 24 == 255));
                    let (rgb, z) = s.texel(s.width * 0.3, s.height * 0.7);
                    assert!(rgb.iter().chain([&z]).all(|c| c.is_finite()), "{layout:?} {length} {width} {joint} {high} {rgb:?} {z}");
                }
            }
        }
    }
}

#[test]
fn a_stored_material_reopens_and_keeps_its_relief() {
    with_test_editor(|| {
        for kind in 0..FAMILIES.len() {
            let mut plan = json::Owned::from_bytes(br#"{"customMaterials":[],"textures":[]}"#).unwrap();
            let key = store(&mut plan, material(kind));
            let bytes = plan.view().encode_bounded(4 << 20).unwrap();
            let mut plan = json::Owned::from_bytes(bytes.as_bytes()).unwrap();
            crate::materials::normalize_finishes(plan.edit());
            let item = plan.view().field(c"customMaterials").find_id(&key);
            assert!(is_generated(item) && !item.has(c"_edit"));
            let settings = item.field(SETTINGS);
            assert!(clean(settings).unwrap().view().same_value(settings));
            let library = PlanRef::empty();
            for missing in [false, true] {
                let source = if missing { PlanRef::empty() } else { plan.view() };
                let mut map = crate::materials::surface_map(library, item);
                assert!(crate::textures::prepare_texture(&mut map, library, item, source, 256, false));
                assert!(!map.relief.is_null());
                let s = Surface::new(recipe(item.field(SETTINGS)).unwrap());
                assert!((map.tile.x - f64::from(s.width)).abs() < 1e-3);
                assert!((map.tile.y - f64::from(s.height)).abs() < 1e-3);
                // SAFETY: the map was just prepared and owns its buffers.
                unsafe { free_material_map(&mut map) };
            }
            // Without a stored pattern, line views follow the unit size.
            let pattern = crate::textures::finish_pattern(item);
            let p = item.field(SETTINGS);
            assert!((pattern.view().num(c"width") - p.num(c"length") - p.num(c"joint")).abs() < 0.01);
        }
    });
}

#[test]
fn redrawing_replaces_the_old_image_and_shares_equal_ones() {
    with_test_editor(|| {
        let mut plan = json::Owned::from_bytes(br#"{"customMaterials":[],"textures":[]}"#).unwrap();
        let key = store(&mut plan, material(1));
        let size = |plan: &json::Owned| plan.view().encode_bounded(8 << 20).unwrap().as_bytes().len();
        let before = size(&plan);
        for seed in 2..8 {
            let mut draft = plan
                .view()
                .field(c"customMaterials")
                .find_id(&key)
                .duplicate()
                .unwrap();
            draft.edit().field(SETTINGS).set_number(c"seed", f64::from(seed));
            assert_eq!(store(&mut plan, draft), key);
            assert_eq!(plan.view().field(c"textures").count(), 1);
            assert_eq!(plan.view().field(c"customMaterials").count(), 1);
            let linked = crate::materials::picture_id(plan.view().field(c"customMaterials").at(0));
            assert_eq!(linked, Some(plan.view().field(c"textures").at(0).id()));
            assert!(size(&plan) < before * 5 / 4);
        }
        // A copy with the same look uses the image that is already there.
        let mut copy = plan.view().field(c"customMaterials").at(0).duplicate().unwrap();
        copy.edit().set_text(c"id", c"custom:copy");
        let twin = store(&mut plan, copy);
        assert_eq!(plan.view().field(c"textures").count(), 1);
        // Redrawing one of the two must leave the other one's image alone.
        let mut draft = plan
            .view()
            .field(c"customMaterials")
            .find_id(&twin)
            .duplicate()
            .unwrap();
        draft.edit().field(SETTINGS).set_number(c"seed", 99.);
        store(&mut plan, draft);
        assert_eq!(plan.view().field(c"textures").count(), 2);
        let rows = plan.view().field(c"customMaterials");
        assert_ne!(rows.at(0).text(c"texture"), rows.at(1).text(c"texture"));
        // Making them equal again drops the image nobody uses.
        let mut draft = rows.at(1).duplicate().unwrap();
        draft.edit().field(SETTINGS).set_number(c"seed", 7.);
        store(&mut plan, draft);
        assert_eq!(plan.view().field(c"textures").count(), 1);
        // An imported photo is never removed this way.
        plan.edit()
            .field(c"textures")
            .at(0)
            .unset(c"generated");
        let mut draft = plan.view().field(c"customMaterials").at(0).duplicate().unwrap();
        draft.edit().set_text(c"id", &key);
        draft.edit().field(SETTINGS).set_number(c"seed", 50.);
        store(&mut plan, draft);
        assert_eq!(plan.view().field(c"textures").count(), 2);
    });
}

#[test]
fn presets_load_and_edits_turn_them_into_custom() {
    let mut work = material(0);
    start_finish(PlanRef::empty(), work.edit());
    work.edit().field(c"_edit").set_text(c"preset", c"oak");
    work.edit().field(SETTINGS).set_text(c"preset", c"walnut");
    follow_edits(work.edit(), false);
    assert!(work.view().is(c"name", c"Walnut"));
    assert!(work.view().field(SETTINGS).is(c"color", c"#7a5337"));
    work.edit().field(SETTINGS).set_number(c"width", 7.);
    follow_edits(work.edit(), true);
    let s = work.view().field(SETTINGS);
    assert!(s.is(c"preset", c"custom") && s.num(c"width") == 7. && s.num(c"seed") != 1.);
    work.edit().set_text(c"name", c"Hall floor");
    work.edit().field(SETTINGS).set_text(c"preset", c"maple");
    follow_edits(work.edit(), false);
    assert!(work.view().is(c"name", c"Hall floor"));
    assert_eq!(work.view().field(SETTINGS).num(c"width"), 3.25);
}

#[test]
fn applying_replaces_room_finishes_on_the_chosen_side() {
    let mut plan = json::Owned::from_bytes(
        br#"{"walls":[{"id":"w1"},{"id":"w2","kind":"railing"}],"roomTags":[{"id":"r1"}],
        "materials":{"w1:left@r1":"a","w1:right@r1":"b","w1:cap":"c"}}"#,
    )
    .unwrap();
    let owners: Vec<_> = {
        let p = plan.view();
        [p.field(c"walls").at(0), p.field(c"walls").at(1), p.field(c"roomTags").at(0)]
            .into_iter()
            .map(|o| (o.id().to_owned(), surface_slots(p, o)))
            .collect()
    };
    assert!(owners[1].1.is_empty());
    assert_eq!(use_choices(&owners).view().count(), 7);
    apply_to(plan.edit(), &owners, c"left", c"custom:x");
    let m = plan.view().field(c"materials");
    assert!(m.is(c"w1:left", c"custom:x") && m.field(c"w1:left@r1").is_null());
    assert!(m.is(c"w1:right@r1", c"b") && m.is(c"w1:cap", c"c") && m.count() == 3);
    apply_to(plan.edit(), &owners, c"both", c"custom:y");
    apply_to(plan.edit(), &owners, c"floor", c"custom:z");
    let m = plan.view().field(c"materials");
    assert!(m.is(c"w1:right", c"custom:y") && m.is(c"r1:floor", c"custom:z") && m.count() == 4);
}

/// Opt-in: write a contact sheet of every preset to HOMECRAFT_SHEETS.
#[test]
fn contact_sheets() {
    let Some(dir) = std::env::var_os("HOMECRAFT_SHEETS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let save = |name: &str, w: usize, h: usize, pixels: &[u32]| {
        let path: Vec<u16> = dir.join(name).to_string_lossy().encode_utf16().collect();
        let spec =
            crate::textures::ImageSpec::new(w as i32, h as i32, PlanRef::empty()).unwrap();
        let path = DrawingPath::new(&path).unwrap();
        assert!(crate::textures::save_pixels(&path, spec, pixels, || false));
    };
    for family in &FAMILIES {
        const SIDE: usize = 480;
        let looks: Vec<_> = each_look().filter(|(f, _, _)| f.id == family.id).collect();
        for (sheet, looks) in looks.chunks(6).enumerate() {
            let (w, h) = (SIDE * 3 + 20, SIDE * 2 + 10);
            let mut out = vec![0xffffffff; w * h];
            for (n, (_, preset, settings)) in looks.iter().enumerate() {
                let s = Surface::new(recipe(settings.view()).unwrap());
                let start = std::time::Instant::now();
                let image = paint(&s, 1024, 2048);
                eprintln!(
                    "{} {} {:.1}x{:.1} in {}x{} {:?}",
                    n, preset.id, s.width, s.height, image.width, image.height, start.elapsed()
                );
                // One square view, larger than the repeat, with a light
                // from the upper left on the relief.
                let view = s.width.max(s.height) * 1.25;
                let (iw, ih) = (image.width as usize, image.height as usize);
                let at = |x: f32, y: f32| {
                    let i = (x.rem_euclid(s.width) / s.width * iw as f32) as usize % iw;
                    let j = (y.rem_euclid(s.height) / s.height * ih as f32) as usize % ih;
                    j * iw + i
                };
                let d = view / SIDE as f32;
                for j in 0..SIDE {
                    for i in 0..SIDE {
                        let mut sum = [0f32; 3];
                        for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                            let (x, y) = ((i as f32 + dx) * d, (j as f32 + dy) * d);
                            let z = |x, y| f32::from(image.relief[at(x, y)]) / 255.;
                            let slope = z(x + d, y + d) - z(x - d, y - d);
                            let light = (1. + slope * 0.7).clamp(0.55, 1.4);
                            let c = image.colors[at(x, y)];
                            for (k, sum) in sum.iter_mut().enumerate() {
                                *sum += ((c >> (16 - 8 * k)) & 255) as f32 * light / 4.;
                            }
                        }
                        let [r, g, b] = sum.map(|c| c.min(255.) as u32);
                        let (ox, oy) = ((n % 3) * (SIDE + 10) + i, (n / 3) * (SIDE + 10) + j);
                        out[oy * w + ox] = 0xff000000 | r << 16 | g << 8 | b;
                    }
                }
            }
            save(
                &format!("{}-{}.png", family.id.to_string_lossy(), sheet + 1),
                w,
                h,
                &out,
            );
        }
    }
}
