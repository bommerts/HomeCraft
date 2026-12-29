use super::*;
use config::{FIELD, MAX_TEMPLATE};

/// A 20 by 15 foot house with a wall across it. The front is at y = 180.
const HOUSE: &str = r##"{
 "levels":[{"id":"L1","name":"First Floor","elevation":0,"height":96},
  {"id":"L2","name":"Second Floor","elevation":108,"height":96}],
 "settings":{"textMacros":[]},
 "wallTypes":[
  {"id":"T1","name":"Exterior 2x6","layers":[
   {"name":"Brick","material":"brick","thickness":4},
   {"name":"Studs","material":"stud","thickness":5.5,"role":"framing"}]},
  {"id":"T2","name":"Interior 2x4","layers":[{"name":"Studs","material":"stud","thickness":3.5}]}],
 "walls":[
  {"id":"W1","levelId":"L1","typeId":"T1","thickness":9.5,"height":96,"a":{"x":0,"y":0},"b":{"x":240,"y":0}},
  {"id":"W2","levelId":"L1","typeId":"T1","thickness":9.5,"height":96,"a":{"x":240,"y":0},"b":{"x":240,"y":180}},
  {"id":"W3","levelId":"L1","typeId":"T1","thickness":9.5,"height":96,"a":{"x":240,"y":180},"b":{"x":0,"y":180}},
  {"id":"W4","levelId":"L1","typeId":"T1","thickness":9.5,"height":96,"a":{"x":0,"y":180},"b":{"x":0,"y":0}},
  {"id":"W5","levelId":"L1","typeId":"T2","thickness":3.5,"height":96,"a":{"x":120,"y":0},"b":{"x":120,"y":180}}],
 "openings":[
  {"id":"D1","kind":"door","wallId":"W3","offset":60,"width":36,"height":80,"sill":0},
  {"id":"N1","kind":"window","wallId":"W1","offset":60,"width":48,"height":36,"sill":44},
  {"id":"D2","kind":"door","wallId":"W5","offset":90,"width":30,"height":80,"sill":0}],
 "roomTags":[{"id":"R1","name":"Office","levelId":"L1","at":{"x":60,"y":90}}],
 "roofPlanes":[{"id":"P1","levelId":"L1","pitch":6,"thickness":9,"baseHeight":96,
   "baseA":{"x":252,"y":192},"baseB":{"x":-12,"y":192},"up":{"x":0,"y":-1},
   "outline":[{"x":252,"y":192},{"x":-12,"y":192},{"x":-12,"y":90},{"x":252,"y":90}]}],
 "slabs":[{"id":"S1","levelId":"L1","top":-1,"thickness":4,
   "pts":[{"x":0,"y":0},{"x":240,"y":0},{"x":240,"y":180},{"x":0,"y":180}]}],
 "annotations":[]
}"##;

/// Looks from the front at y > 180 toward smaller y.
const FRONT: &str = r##"{"kind":"orthographic","view":"elevation",
 "section":{"a":{"x":300,"y":300},"b":{"x":-60,"y":300},"look":1}}"##;
/// Cuts through both rooms and the wall between them.
const CUT: &str = r##"{"kind":"orthographic","view":"section",
 "section":{"a":{"x":300,"y":100},"b":{"x":-60,"y":100},"look":1}}"##;

fn json(text: &str) -> json::Owned {
    json::Owned::from_bytes(text.as_bytes()).unwrap()
}

fn house(labels: &str) -> json::Owned {
    let mut plan = json(HOUSE);
    if !labels.is_empty() {
        plan.edit().field(c"settings").replace(FIELD, json(labels));
    }
    plan
}

fn stored(plan: PlanRef<'_>) -> String {
    let bytes = plan.encode_bounded(1 << 20).unwrap();
    std::str::from_utf8(bytes.as_bytes()).unwrap().to_owned()
}

fn said(labels: &[ViewLabel]) -> Vec<String> {
    let mut all: Vec<_> = labels
        .iter()
        .map(|label| {
            let lines: Vec<_> = label.lines.iter().map(|l| l.to_string_lossy()).collect();
            lines.join("|")
        })
        .collect();
    all.sort();
    all
}

fn on_plan(plan: &json::Owned) -> Vec<ViewLabel> {
    let view = plan.view();
    plan_labels(view, view.field(c"levels").at(0), &[])
}

fn seen_from(plan: &json::Owned, camera: &str) -> Vec<ViewLabel> {
    let camera = json(camera);
    // Both cameras look toward smaller y, so x grows to the left on paper.
    sight_labels(plan.view(), camera.view(), front_right(), &[], None)
}

/// Right of a view whose forward direction is (0, -1).
fn front_right() -> V {
    v(1., 0.)
}

fn overlap(a: &ViewLabel, b: &ViewLabel) -> bool {
    let shape = |label: &ViewLabel| {
        let width = label
            .lines
            .iter()
            .map(|l| paper_width(l, false, false))
            .fold(0., f64::max);
        FrameLabelBox {
            center: label.center,
            axis: rotate(v(1., 0.), label.angle),
            half_width: width * label.size * 0.5,
            half_height: label.lines.len() as f64 * LINE * label.size * 0.5,
            wall: false,
        }
    };
    note_overlap(shape(a), shape(b))
}

fn all_clear(labels: &[ViewLabel]) {
    for (i, a) in labels.iter().enumerate() {
        for b in &labels[i + 1..] {
            assert!(!overlap(a, b), "{:?} covers {:?}", a.lines, b.lines);
        }
    }
}

#[test]
fn a_plan_without_choices_has_no_labels() {
    let plan = house("");
    assert!(on_plan(&plan).is_empty());
    assert!(seen_from(&plan, FRONT).is_empty());
    assert!(!shows_plan_labels(plan.view()) && !shows_sight_labels(plan.view()));
    // Choices for one view leave the others alone.
    let plan = house(r##"{"plan":{"walls":{"on":true}}}"##);
    assert!(!on_plan(&plan).is_empty());
    assert!(seen_from(&plan, FRONT).is_empty() && seen_from(&plan, CUT).is_empty());
}

#[test]
fn every_built_in_template_can_be_read() {
    for info in &CLASSES {
        let usual = View::ALL.into_iter().filter_map(|view| info.usual(view));
        for text in usual.chain(info.starts().iter().map(|&(_, text)| text)) {
            if let Err(problem) = Template::read(text) {
                panic!("{}: {text}: {problem}", info.title);
            }
        }
        assert!(ORDER.contains(&info.class));
    }
}

#[test]
fn the_same_object_reads_differently_in_each_view() {
    let mut plan = house(
        r##"{"plan":{"doors":{"on":true,"text":"\"#{view} #{width}\""}},
            "elevation":{"doors":{"on":true,"text":"\"#{view} #{width}\""}},
            "section":{"doors":{"on":true,"text":"\"#{view} #{width}\""}}}"##,
    );
    assert_eq!(said(&on_plan(&plan)), ["plan 2' 6\"", "plan 3' 0\""]);
    // The front elevation shows only the front door.
    assert_eq!(said(&seen_from(&plan, FRONT)), ["elevation 3' 0\""]);
    // The cut at y = 100 runs through the inside door, and looks away from
    // the front door.
    assert_eq!(said(&seen_from(&plan, CUT)), ["section 2' 6\""]);
    // Labels follow the object.
    plan.edit().field(c"openings").at(0).set_number(c"width", 32.);
    assert_eq!(said(&seen_from(&plan, FRONT)), ["elevation 2' 8\""]);
    assert!(!stored(plan.view()).contains("elevation 2"));
}

#[test]
fn usual_labels_describe_the_house() {
    let every = r##"{"on":true}"##;
    let view = |names: &[&str]| {
        let rows: Vec<_> = names.iter().map(|n| format!("\"{n}\":{every}")).collect();
        format!("{{{}}}", rows.join(","))
    };
    let plan = house(&format!(
        r##"{{"plan":{},"elevation":{},"section":{}}}"##,
        view(&["walls", "rooms", "roofs", "slabs"]),
        view(&["walls", "roofs", "floors", "windows"]),
        view(&["walls", "rooms", "roofs", "slabs", "floors"]),
    ));
    let labels = on_plan(&plan);
    all_clear(&labels);
    let text = said(&labels);
    assert_eq!(text.iter().filter(|t| t.starts_with("Exterior 2x6|")).count(), 4);
    assert_eq!(text.iter().filter(|t| t.starts_with("Ceiling 8'")).count(), 2);
    assert!(text.contains(&"4\" slab".to_owned()), "{text:?}");

    let labels = seen_from(&plan, FRONT);
    all_clear(&labels);
    // The window is on the back wall, and one wall label is enough.
    assert_eq!(
        said(&labels),
        ["Brick", "First Floor|0\"", "Roof 6:12", "Second Floor|9' 0\""]
    );

    let labels = seen_from(&plan, CUT);
    all_clear(&labels);
    let text = said(&labels);
    assert!(text.iter().any(|t| t.starts_with("Interior 2x4|3 1/2\"")), "{text:?}");
    assert!(text.iter().any(|t| t.starts_with("Office|Ceiling 8'")), "{text:?}");
    assert!(text.contains(&"4\" slab".to_owned()));
    assert_eq!(text.iter().filter(|t| t.starts_with("Exterior")).count(), 1);
}

#[test]
fn a_line_to_the_object_never_runs_through_other_text() {
    let plan = house(r##"{"plan":{"doors":{"on":true}}}"##);
    let door = v(180., 180.);
    let taken = |y: f64, half: V| FrameLabelBox {
        center: add(door, v(0., y)),
        axis: v(1., 0.),
        half_width: half.x,
        half_height: half.y,
        wall: false,
    };
    let find = |boxes: &[FrameLabelBox]| {
        let view = plan.view();
        plan_labels(view, view.field(c"levels").at(0), boxes)
            .into_iter()
            .min_by(|a, b| dist(a.center, door).total_cmp(&dist(b.center, door)))
            .unwrap()
    };
    assert!(find(&[]).lead.is_none());
    // Marks on both sides of the door push the label past them.
    let marks = [taken(16., v(60., 8.)), taken(-16., v(60., 8.))];
    let label = find(&marks);
    assert!(dist(label.center, door) > 24. && label.lead.is_none());
}

#[test]
fn elevation_text_keeps_off_doors_and_inside_the_sheet_view() {
    let plan = house(r##"{"elevation":{"walls":{"on":true},"floors":{"on":true}}}"##);
    let mut wide = plan;
    // A door in the middle of the front wall.
    wide.edit().field(c"openings").at(0).set_number(c"offset", 120.);
    let camera = json(FRONT);
    let frame = Bounds {
        lo: v(-24., -24.),
        hi: v(264., 240.),
        valid: true,
    };
    let find = |frame| sight_labels(wide.view(), camera.view(), front_right(), &[], frame);
    let labels = find(Some(frame));
    let named = |labels: &[ViewLabel], name: &CStr| {
        labels
            .iter()
            .find(|label| label.lines[0].as_c_str() == name)
            .cloned()
            .unwrap()
    };
    let half = |label: &ViewLabel| {
        paper_width(&label.lines[0], false, false) * label.size * 0.5
    };
    let wall = named(&labels, c"Brick");
    let clear = fabs(wall.center.x - 120.) - half(&wall) > 18. || wall.center.y > 80.;
    assert!(clear, "{:?}", (wall.center.x, wall.center.y));
    let floor = named(&labels, c"First Floor");
    assert!(floor.center.x - half(&floor) >= frame.lo.x && floor.center.y > 0.);
    // Without a frame the name stands clear of the building.
    let floor = named(&find(None), c"First Floor");
    assert!(floor.center.x + half(&floor) < 0.);
}

#[test]
fn labels_stand_where_the_object_is() {
    let plan = house(
        r##"{"plan":{"doors":{"on":true,"text":"\"D\""}},
            "elevation":{"doors":{"on":true,"text":"\"D\""},"floors":{"on":true,"text":"name"}}}"##,
    );
    // W3 runs from x = 240, so the door is centered at x = 180, y = 180.
    let front = on_plan(&plan);
    let door = front.iter().min_by(|a, b| b.center.y.total_cmp(&a.center.y)).unwrap();
    assert!(dist(door.center, v(180., 180.)) < 20.);
    let labels = seen_from(&plan, FRONT);
    let find = |text: &CStr| labels.iter().find(|l| l.lines[0].as_c_str() == text).unwrap();
    assert!(dist(find(c"D").center, v(180., 40.)) < 1.);
    let floor = find(c"Second Floor");
    // The name stands on the line of its floor.
    let [from, to] = floor.lead.unwrap();
    assert!(from.y == 108. && to.y == 108. && to.x <= 0.);
    assert!(floor.center.y > 108. && floor.center.y < 120. && floor.center.x < 0.);
}

#[test]
fn layers_and_manual_labels_are_respected() {
    let labels = r##"{"plan":{"walls":{"on":true,"text":"name"}},
        "elevation":{"walls":{"on":true,"text":"name"}}}"##;
    let mut plan = house(labels);
    assert_eq!(on_plan(&plan).len(), 5);
    plan.edit().replace(
        c"annotations",
        json(
            r##"[{"id":"A","kind":"label","levelId":"L1","text":"Mine","target":{"type":"wall","id":"W1"}},
                {"id":"B","kind":"label","levelId":"L2","text":"Mine","target":{"type":"wall","id":"W2"}}]"##,
        ),
    );
    assert_eq!(on_plan(&plan).len(), 4);
    // One wall moves to a hidden layer.
    plan.edit().replace(c"objectLayers", json(r##"{"walls:W5":"user:u"}"##));
    plan.edit().replace(
        c"userLayers",
        json(r##"[{"id":"u","name":"Hidden","visible":false,"visible3d":false}]"##),
    );
    assert_eq!(on_plan(&plan).len(), 3);
    plan.edit().replace(c"layers3d", json(r##"{"text":false}"##));
    assert!(seen_from(&plan, FRONT).is_empty());
    plan.edit().replace(c"layers3d", json(r##"{"walls":false}"##));
    assert!(seen_from(&plan, FRONT).is_empty());
}

#[test]
fn labels_keep_clear_of_captions() {
    let plan = house(r##"{"plan":{"rooms":{"on":true,"text":"\"Ceiling\""}}}"##);
    let free = on_plan(&plan);
    let office = free.iter().find(|l| l.center.x < 120.).unwrap().center;
    let view = plan.view();
    let caption = FrameLabelBox {
        center: office,
        axis: v(1., 0.),
        half_width: 40.,
        half_height: 9.,
        wall: false,
    };
    let moved = plan_labels(view, view.field(c"levels").at(0), &[caption]);
    assert_eq!(moved.len(), free.len());
    for label in &moved {
        assert!(!note_overlap(
            caption,
            FrameLabelBox {
                center: label.center,
                axis: v(1., 0.),
                half_width: 10.,
                half_height: 3.,
                wall: false,
            }
        ));
    }
}

#[test]
fn stored_choices_are_cleaned_and_kept_small() {
    let mut plan = house("");
    let before = stored(plan.view());
    normalize_view_labels(plan.edit());
    Config::read(plan.view().settings()).write(plan.edit().field(c"settings"));
    assert_eq!(stored(plan.view()), before);

    let long = "x".repeat(MAX_TEMPLATE + 1);
    let mut plan = house(&format!(
        r##"{{"plan":{{"size":1e9,"walls":{{"on":true,"text":"{long}"}},"junk":[1,2],
            "floors":{{"on":true}},"doors":{{"on":false,"text":"width"}},"rooms":"bad"}},
            "elevation":7,"other":{{"walls":{{"on":true}}}}}}"##
    ));
    normalize_view_labels(plan.edit());
    assert_eq!(
        stored(plan.view().settings().field(FIELD)),
        r##"{"plan":{"walls":{"on":true},"doors":{"text":"width"}}}"##
    );
    // A template that cannot be read leaves out its labels only.
    let plan = house(r##"{"plan":{"walls":{"on":true,"text":"system(1)"},"doors":{"on":true}}}"##);
    assert_eq!(on_plan(&plan).len(), 2);
}

#[test]
fn damaged_geometry_and_long_text_are_harmless() {
    let mut plan = house(
        r##"{"plan":{"walls":{"on":true},"doors":{"on":true},"roofs":{"on":true},"slabs":{"on":true}},
            "elevation":{"walls":{"on":true},"doors":{"on":true},"roofs":{"on":true}},
            "section":{"walls":{"on":true},"doors":{"on":true},"roofs":{"on":true},"slabs":{"on":true}}}"##,
    );
    plan.edit().field(c"walls").at(0).set_number(c"thickness", 1e300);
    plan.edit().field(c"walls").at(1).replace(c"b", json("null"));
    plan.edit().field(c"walls").at(4).replace(c"b", json(r##"{"x":120,"y":0}"##));
    plan.edit().field(c"openings").at(0).set_text(c"wallId", c"gone");
    plan.edit().field(c"roofPlanes").at(0).replace(c"outline", json("[1,2,3]"));
    on_plan(&plan);
    for camera in [FRONT, CUT, "{}", r##"{"section":{"a":{"x":1,"y":1},"b":{"x":1,"y":1}}}"##] {
        seen_from(&plan, camera);
    }
    let words = Words::new(&"long words here\n".repeat(500), 5.).unwrap();
    assert_eq!(words.lines.len(), MAX_LINES);
    let words = Words::new(&"x".repeat(5000), 5.).unwrap();
    assert_eq!(words.lines[0].as_bytes().len(), MAX_LINE + 3);
    assert!(Words::new(" \n\n ", 5.).is_none());
}

#[test]
fn macros_inside_a_template_find_the_object() {
    let mut plan = house(r##"{"plan":{"doors":{"on":true,"text":"%door_text%"}}}"##);
    plan.edit().field(c"settings").replace(
        c"textMacros",
        json(
            r##"[{"name":"door_text","value":"Door %wide%"},
                {"name":"wide","value":"view == \"plan\" ? width : 0","live":true}]"##,
        ),
    );
    assert_eq!(said(&on_plan(&plan)), ["Door 2' 6\"", "Door 3' 0\""]);
}

#[test]
fn a_big_plan_stays_quick() {
    let mut plan = house(r##"{"plan":{"walls":{"on":true},"windows":{"on":true}},
        "elevation":{"walls":{"on":true},"windows":{"on":true}}}"##);
    let mut walls = json::Owned::empty_array();
    let mut openings = json::Owned::empty_array();
    for i in 0..2000 {
        let (x, y) = (f64::from(i % 50) * 130., f64::from(i / 50) * 130.);
        walls.edit().append_owned(json(&format!(
            r##"{{"id":"w{i}","levelId":"L1","typeId":"T1","thickness":9.5,"height":96,
                "a":{{"x":{x},"y":{y}}},"b":{{"x":{},"y":{y}}}}}"##,
            x + 120.
        )));
        openings.edit().append_owned(json(&format!(
            r##"{{"id":"n{i}","kind":"window","wallId":"w{i}","offset":60,"width":36,"height":36,"sill":40}}"##
        )));
    }
    plan.edit().replace(c"walls", walls);
    plan.edit().replace(c"openings", openings);
    let start = std::time::Instant::now();
    assert_eq!(on_plan(&plan).len(), 4000);
    let flat = start.elapsed();
    let start = std::time::Instant::now();
    assert!(!seen_from(&plan, FRONT).is_empty());
    let sight = start.elapsed();
    // Panning an open plan paints again with the same text.
    let view: *const json::Owned = &plan;
    let again = with_test_editor(|| {
        opened(&mut plan, 1, || {
            // SAFETY: the plan is only read while it is open.
            let view = unsafe { &*view };
            on_plan(view);
            let start = std::time::Instant::now();
            assert_eq!(on_plan(view).len(), 4000);
            start.elapsed()
        })
    });
    eprintln!("4,000 plan labels in {flat:?}, then {again:?}, one elevation in {sight:?}");
    assert!(flat.as_secs() < 20 && sight.as_secs() < 20);
}

/// Make a plan the open one, at one step of its history.
fn opened<R>(plan: &mut json::Owned, step: u64, run: impl FnOnce() -> R) -> R {
    let editor = app();
    let mut doc = editor.doc.get();
    doc.plan = plan.as_mut_ptr();
    (doc.current, doc.last) = (0, 0);
    doc.history[0].revision = step;
    let _restore = TemporaryCell::new(&editor.doc, doc);
    run()
}

fn rename_type(plan: &mut json::Owned, name: &CStr) {
    plan.edit().field(c"wallTypes").at(1).set_text(c"name", name);
}

const INSIDE: &str = r##"{"plan":{"walls":{"on":true,"text":"type"}}}"##;

#[test]
fn kept_labels_follow_undo_even_at_the_same_address() {
    with_test_editor(|| {
        let mut plan = house(INSIDE);
        let read = |plan: &mut json::Owned, step| {
            let view: *const json::Owned = plan;
            // SAFETY: the plan is only read while it is open.
            opened(plan, step, || said(&on_plan(unsafe { &*view })))
        };
        assert!(read(&mut plan, 7).contains(&"Interior 2x4".to_owned()));
        // Undo loads another step, which can land where the plan was. It
        // does not count as a new revision of the document.
        rename_type(&mut plan, c"Interior 2x6");
        let text = read(&mut plan, 6);
        assert!(text.contains(&"Interior 2x6".to_owned()), "{text:?}");
    });
}

#[test]
fn kept_labels_do_not_leak_between_trial_drawings() {
    with_test_editor(|| {
        let mut plan = house(INSIDE);
        for name in [c"Interior 2x4", c"Interior 2x6"] {
            rename_type(&mut plan, name);
            // SAFETY: the model outlives its trial and is only read here.
            let text = unsafe {
                let _trial = TrialDrawing::install(plan.edit());
                let view = PlanRef::from_raw(app().doc.get().plan);
                said(&plan_labels(view, view.field(c"levels").at(0), &[]))
            };
            assert!(text.contains(&name.to_str().unwrap().to_owned()), "{text:?}");
        }
    });
}

#[test]
fn rooms_without_a_name_keep_the_facts_of_their_own_floor() {
    with_test_editor(|| {
        let mut plan = house(
            r##"{"plan":{"rooms":{"on":true,"text":"\"#{floor.name} #{ceiling_height}\""}}}"##,
        );
        plan.edit().replace(c"roomTags", json("[]"));
        plan.edit().field(c"levels").at(1).set_number(c"height", 120.);
        for i in 0..5 {
            let mut wall = plan.view().field(c"walls").at(i).duplicate().unwrap();
            wall.edit().set_text(c"id", &CString::new(format!("U{i}")).unwrap());
            wall.edit().set_text(c"levelId", c"L2");
            wall.edit().set_number(c"height", 120.);
            plan.edit().field(c"walls").append_owned(wall);
        }
        let view: *const json::Owned = &plan;
        opened(&mut plan, 1, || {
            // SAFETY: the plan is only read while it is open.
            let view = unsafe { &*view }.view();
            let floor = |i| said(&plan_labels(view, view.field(c"levels").at(i), &[]));
            let (first, second) = (floor(0), floor(1));
            assert!(first.len() == 2 && second.len() == 2);
            assert!(first.iter().all(|t| t.ends_with("8' 0\"")), "{first:?}");
            assert!(second.iter().all(|t| t.ends_with("10' 0\"")), "{second:?}");
        });
    });
}

#[test]
fn room_dividers_and_railings_do_not_hide_or_name_anything() {
    let mut plan = house(
        r##"{"plan":{"walls":{"on":true,"text":"\"wall\""}},
            "elevation":{"walls":{"on":true,"text":"name"},"doors":{"on":true,"text":"\"D\""}},
            "section":{"walls":{"on":true,"text":"\"wall\""}}}"##,
    );
    plan.edit().field(c"walls").at(4).set_text(c"kind", c"divider");
    assert_eq!(on_plan(&plan).len(), 4);
    // The cut meets both side walls and the line between the rooms.
    let cut = json(CUT);
    assert_eq!(camera_view(plan.view(), cut.view()), View::Section);
    // Something in front of the whole house, seen from the front.
    for (kind, blocks) in [(c"divider", false), (c"railing", false), (c"", true)] {
        let mut row = json(
            r##"{"id":"X","levelId":"L1","thickness":2,"height":96,"a":{"x":-50,"y":220},"b":{"x":290,"y":220}}"##,
        );
        row.edit().set_text(c"kind", kind);
        let mut plan = house(r##"{"elevation":{"doors":{"on":true,"text":"\"D\""}}}"##);
        plan.edit().field(c"walls").append_owned(row);
        assert_eq!(said(&seen_from(&plan, FRONT)).is_empty(), blocks, "{kind:?}");
    }
    // A line that only meets a divider does not cut the building.
    let mut plan = house("");
    plan.edit().field(c"walls").at(4).set_text(c"kind", c"divider");
    let short = json(
        r##"{"section":{"a":{"x":100,"y":90},"b":{"x":140,"y":90},"clipSides":true,"look":1}}"##,
    );
    assert_eq!(camera_view(plan.view(), short.view()), View::Elevation);
}
