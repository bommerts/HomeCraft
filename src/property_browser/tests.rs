use super::*;
use crate::smart_macros::{browse::Shape, live_text, LIVE};

/// One room with something of every kind in it or around it.
const PLAN: &str = r#"{
 "levels":[{"id":"L1","name":"First Floor","elevation":0,"height":97.125,
   "framing":{"floorSize":"2x10","floorSpacing":16}}],
 "settings":{"textMacros":[]},
 "layout":{"titleBlock":{"project":"Test House","client":"\"A\" & 50% \u00c9lan"}},
 "wallTypes":[{"id":"T1","name":"Exterior 2x6","main":1,"layers":[
   {"name":"Siding","material":"siding","thickness":0.75},
   {"name":"2x6 studs","material":"stud","thickness":5.5,"role":"framing","stud":"2x6","spacing":16},
   {"name":"Drywall","material":"drywall","thickness":0.5}]}],
 "walls":[
  {"id":"W1","levelId":"L1","typeId":"T1","thickness":6.75,"height":97.125,"a":{"x":0,"y":0},"b":{"x":240,"y":0}},
  {"id":"W2","levelId":"L1","typeId":"T1","thickness":6.75,"height":97.125,"a":{"x":240,"y":0},"b":{"x":240,"y":180}},
  {"id":"W3","levelId":"L1","typeId":"T1","thickness":6.75,"height":97.125,"a":{"x":240,"y":180},"b":{"x":0,"y":180}},
  {"id":"W4","levelId":"L1","typeId":"T1","thickness":6.75,"height":97.125,"a":{"x":0,"y":180},"b":{"x":0,"y":0}}],
 "openings":[
  {"id":"D","kind":"door","wallId":"W1","offset":60,"width":36,"height":80,"sill":0},
  {"id":"N","kind":"window","wallId":"W1","offset":160,"width":48,"height":36,"sill":44}],
 "objects":[{"id":"O","levelId":"L1","label":"Desk","x":120,"y":90,"width":60,"depth":30,"height":29.5}],
 "roomTags":[{"id":"R","name":"Office","type":"study","levelId":"L1","at":{"x":120,"y":90}}],
 "roofPlanes":[{"id":"P","levelId":"L1","pitch":6,"thickness":9.25,"pts":[{"x":0,"y":0},{"x":120,"y":0},{"x":120,"y":120},{"x":0,"y":120}],"edge":0}],
 "beams":[{"id":"B","levelId":"L1","width":3.5,"depth":9.25,"a":{"x":0,"y":0},"b":{"x":120,"y":0}}],
 "annotations":[
  {"id":"A1","kind":"text","levelId":"L1","text":"See %m%","at":{"x":0,"y":-50}},
  {"id":"A2","kind":"note","levelId":"L1","text":"Seal the sill","at":{"x":50,"y":50}},
  {"id":"A3","kind":"callout","levelId":"L1","text":"A","at":{"x":0,"y":-90},"tip":{"x":160,"y":1}},
  {"id":"A4","kind":"label","levelId":"L1","text":"","at":{"x":0,"y":-90},"target":{"type":"opening","id":"D"}}]
}"#;

fn sample() -> json::Owned {
    json::Owned::from_bytes(PLAN.as_bytes()).unwrap()
}

fn target(kind: &CStr, id: &CStr) -> Target {
    (kind.to_owned(), id.to_owned())
}

fn object(kind: &CStr, id: &CStr) -> Place {
    Place::Object(target(kind, id))
}

fn view(plan: &json::Owned) -> View<'_> {
    let none = PlanRef::empty();
    let macros = plan.view().settings().field(c"textMacros");
    View::new(plan.view(), macros, c"L1", none, none, &Session::new())
}

fn entries(plan: &json::Owned, place: &Place) -> Vec<Entry> {
    view(plan).entries(place).unwrap()
}

fn value(plan: &json::Owned, place: &Place, name: &str) -> Option<String> {
    let entry = entries(plan, place).into_iter().find(|e| e.name == name);
    entry.unwrap_or_else(|| panic!("{name}")).value
}

/// Type text and insert properties the way the dialog does.
fn build(plan: &json::Owned, parts: &[(&str, Option<(&Place, &str)>)]) -> Label {
    let mut label = Label::default();
    for (text, property) in parts {
        label.text.push_str(text);
        if let Some((place, name)) = property {
            let found = entries(plan, place);
            let entry = found.iter().find(|e| e.name == *name).unwrap();
            let token = label.add((*place).clone(), entry, None).unwrap().to_owned();
            label.text.push_str(&token);
        }
    }
    label
}

fn shown(plan: &json::Owned, label: &Label) -> String {
    let source = label.source();
    assert_eq!(problem(&source), None, "{source}");
    let note = sample_text(label.main());
    let macros = plan.view().settings().field(c"textMacros");
    let bound = note.view().field(c"target");
    View::new(plan.view(), macros, c"L1", note.view(), bound, &Session::new())
        .preview(c"new", &source)
}

fn formatted(plan: &json::Owned, place: &Place, name: &str, edit: impl Fn(&mut Format)) -> String {
    let mut label = build(plan, &[("", Some((place, name)))]);
    edit(&mut label.pieces[0].format);
    shown(plan, &label)
}

#[test]
fn every_kind_of_object_lists_its_current_values() {
    let p = sample();
    for (place, title, name, expected) in [
        (object(c"opening", c"D"), "Door: 3068", "width", "3' 0\""),
        (object(c"opening", c"D"), "Door: 3068", "rough_width", "3' 2\""),
        (object(c"opening", c"N"), "Window: 4030", "sill", "3' 8\""),
        (object(c"wall", c"W1"), "Wall: Exterior 2x6", "framing_size", "2x6"),
        (object(c"wall", c"W1"), "Wall: Exterior 2x6", "layers", "Siding, 2x6 studs, Drywall"),
        (object(c"room", c"R"), "Room: Office", "floor", "First Floor"),
        (object(c"object", c"O"), "Object: Desk", "width", "5' 0\""),
        (object(c"object", c"O"), "Object: Desk", "room", "Office"),
        (object(c"roofPlane", c"P"), "Roof plane", "pitch", "6"),
        (object(c"beam", c"B"), "Beam: ", "length", "10' 0\""),
        (object(c"annotation", c"A2"), "Note: Seal the sill", "name", "Seal the sill"),
        (Place::Row("wall", "W01".into()), "Schedule row: W01 (Walls)", "type", "Exterior 2x6"),
        (Place::Project, "Project", "project", "Test House"),
    ] {
        assert!(view(&p).title(&place).starts_with(title), "{}", view(&p).title(&place));
        assert_eq!(value(&p, &place, name).as_deref(), Some(expected), "{place:?} {name}");
        // What the list shows is what a macro of that property gives.
        for entry in entries(&p, &place) {
            assert!(entry.topic < TOPICS.len() && !entry.label.is_empty());
            let Some(value) = &entry.value else { continue };
            let label = build(&p, &[("", Some((&place, &entry.name)))]);
            assert_eq!(&shown(&p, &label), value, "{place:?} {}", entry.name);
        }
    }
}

#[test]
fn units_and_missing_values_are_clear() {
    let p = sample();
    let door = entries(&p, &object(c"opening", c"D"));
    let find = |name: &str| door.iter().find(|e| e.name == name).unwrap();
    assert_eq!((find("width").unit, find("width").topic), ("ft, in", 1));
    assert_eq!(find("tempered").unit, "Yes or No");
    // Only a window has a U-factor.
    assert!(find("u_factor").value.is_none());
    let mut metric = sample();
    metric.edit().set_text(c"units", c"metric");
    let wall = entries(&metric, &object(c"wall", c"W1"));
    let unit = |name: &str| wall.iter().find(|e| e.name == name).unwrap().unit;
    assert_eq!((unit("length"), unit("area")), ("mm", "sq m"));
    assert!(find("rough_width").matches("ROUGH wid") && find("rough_width").matches("framing"));
    assert!(!find("rough_width").matches("sill"));
}

#[test]
fn linked_objects_come_with_the_chosen_one() {
    let p = sample();
    let door = target(c"opening", c"D");
    let links = view(&p).links(&door);
    let wall = Place::Through(door.clone(), "wall");
    assert!(links.contains(&wall) && links.contains(&object(c"room", c"R")));
    assert!(links.contains(&Place::Through(door.clone(), "floor")));
    assert!(links.contains(&Place::Row("door", "D1".into())));
    assert_eq!(value(&p, &wall, "thickness").as_deref(), Some("6 3/4\""));
    let label = build(&p, &[("", Some((&wall, "thickness"))), (" ", Some((&Place::Object(door.clone()), "width")))]);
    assert_eq!(label.source(), "\"#{wall.thickness} #{width}\"");
    assert_eq!(label.main(), Some(&door));
    // The arrow of a callout finds the window, a label uses its link.
    let none = PlanRef::empty();
    for (id, found) in [(c"A3", c"N"), (c"A4", c"D")] {
        let note = p.view().field(c"annotations").find_id(id);
        let view = View::new(p.view(), none, c"L1", note, none, &Session::new());
        assert_eq!(view.pointed(), Some(target(c"opening", found)));
    }
    assert!(view(&p).links(&target(c"opening", c"gone")).is_empty());
}

#[test]
fn a_wall_leads_to_its_construction_assembly() {
    let mut p = sample();
    let list = r#"[{"id":"a1_1_1","kind":"wall","mark":"W7","typeId":"T1","description":"Typical"}]"#;
    p.edit().replace(c"assemblies", json::Owned::from_bytes(list.as_bytes()).unwrap());
    let wall = target(c"wall", c"W1");
    let place = Place::Through(wall.clone(), "assembly");
    assert!(view(&p).links(&wall).contains(&place));
    assert_eq!(view(&p).title(&place), "Construction assembly: Exterior 2x6");
    assert_eq!(value(&p, &place, "mark").as_deref(), Some("W7"));
    let topic = |place: &Place, name: &str| {
        let entry = entries(&p, place).into_iter().find(|e| e.name == name).unwrap();
        TOPICS[entry.topic]
    };
    assert_eq!(topic(&place, "r_value"), "Construction");
    assert_eq!(topic(&Place::Object(wall.clone()), "assembly"), "Construction");
    let label = build(&p, &[("", Some((&place, "mark")))]);
    assert_eq!((label.source().as_str(), shown(&p, &label).as_str()), ("assembly.mark", "W7"));
    assert!(!view(&p).links(&target(c"opening", c"D")).contains(&Place::Through(target(c"opening", c"D"), "assembly")));
}

#[test]
fn chooser_lists_each_collection_once() {
    let p = sample();
    let counts: Vec<_> = (0..COLLECTIONS.len()).map(|i| view(&p).listed(i).len()).collect();
    assert_eq!(counts, [1, 1, 4, 1, 0, 1, 1, 0, 1, 0, 0, 4]);
    for i in 0..COLLECTIONS.len() {
        for place in view(&p).listed(i) {
            assert!(view(&p).entries(&place).is_ok(), "{place:?}");
        }
    }
    assert!(view(&p).listed(99).is_empty());
    let mut big = json::Owned::empty_object();
    let mut edit = big.edit();
    let mut beams = edit.ensure_array(c"beams");
    for i in 0..MAX_LISTED + 50 {
        beams.append_object().set_text(c"id", &c_text(&format!("b{i}")));
    }
    assert_eq!(view(&big).listed(8).len(), MAX_LISTED + 1);
}

#[test]
fn formats_become_expressions() {
    let p = sample();
    let door = object(c"opening", c"D");
    let window = object(c"opening", c"N");
    let wall = object(c"wall", c"W1");
    let shape = |shape| move |f: &mut Format| f.reshape(shape);
    let show = |name, edit: &dyn Fn(&mut Format)| formatted(&p, &door, name, edit);
    assert_eq!(show("rough_width", &shape(Shape::Inches)), "38\"");
    assert_eq!(show("rough_width", &shape(Shape::Decimal("ft"))), "3.17 ft");
    assert_eq!(show("rough_width", &shape(Shape::Decimal("mm"))), "965 mm");
    let bare = |f: &mut Format| {
        f.reshape(Shape::Decimal("in"));
        f.unit = false;
    };
    assert_eq!(show("rough_width", &bare), "38");
    let up = |shape, precision, rounding| {
        move |f: &mut Format| {
            f.reshape(shape);
            f.precision = precision;
            f.rounding = rounding;
        }
    };
    let thick = |edit: &dyn Fn(&mut Format)| formatted(&p, &wall, "thickness", edit);
    assert_eq!(thick(&up(Shape::Inches, 2, 1)), "7\"");
    assert_eq!(thick(&up(Shape::Inches, 2, 2)), "6 1/2\"");
    assert_eq!(thick(&up(Shape::FeetInches, 1, 2)), "6\"");
    assert_eq!(thick(&up(Shape::Decimal("ft"), 1, 1)), "0.6 ft");
    assert_eq!(thick(&up(Shape::Decimal("cm"), 1, 2)), "17.1 cm");
    assert_eq!(show("name", &|f| f.optional = true), show("name", &|_| ()));
    let capitals = |f: &mut Format| f.case = 1;
    assert_eq!(formatted(&p, &wall, "type", capitals), "EXTERIOR 2X6");
    assert_eq!(formatted(&p, &wall, "layers", shape(Shape::Lines)), "- Siding\n- 2x6 studs\n- Drywall");
    // Every choice in every list gives a valid expression and a value.
    let roof = object(c"roofPlane", c"P");
    let room = object(c"room", c"R");
    for (place, name) in [
        (&window, "width"), (&window, "kind"), (&wall, "area"), (&room, "volume"),
        (&roof, "pitch"), (&wall, "layers"), (&door, "egress"),
    ] {
        let sort = entries(&p, place).iter().find(|e| e.name == name).unwrap().sort;
        for &(_, shape) in Format::shapes(sort) {
            let mut start = Format::default();
            start.reshape(shape);
            let precisions = start.precisions().iter().map(|&(_, p)| p).chain([start.precision]);
            for precision in precisions {
                for bits in 0..48 {
                    let text = formatted(&p, place, name, |f| {
                        f.reshape(shape);
                        f.precision = precision;
                        f.rounding = if f.precisions().is_empty() { 0 } else { bits % 3 };
                        f.case = bits / 3 % 4;
                        f.unit = bits / 12 % 2 == 0;
                        f.optional = bits / 24 == 0;
                    });
                    assert!(!text.is_empty() && !text.contains('['), "{name} {text}");
                }
            }
        }
    }
}

#[test]
fn typed_text_is_never_read_as_code() {
    let p = sample();
    let door = object(c"opening", c"D");
    for text in [
        "\"quoted\" 'single'", "50% off %m% 100%", "#{width} \\#{x} #", "C:\\new\\t", "}{ ][ [Width",
        "\u{c9}lan \u{1f3e0} \u{2154}", "a\nb\tc", "it's } \" #{", "%", "\\", "3",
    ] {
        let mut label = build(&p, &[(text, Some((&door, "width"))), (text, None)]);
        let expected = format!("{text}3' 0\"{text}");
        assert_eq!(shown(&p, &label), expected, "{text}");
        // The same words kept with the value, plain and optional.
        label.text = label.pieces[0].token.clone();
        label.pieces[0].format.before = text.into();
        label.pieces[0].format.after = text.into();
        assert_eq!(shown(&p, &label), expected, "{text}");
        label.pieces[0].format.optional = true;
        assert_eq!(shown(&p, &label), expected, "{text}");
    }
    let client = build(&p, &[("For ", Some((&Place::Project, "client")))]);
    assert_eq!(shown(&p, &client), "For \"A\" & 50% \u{c9}lan");
    // An ID or a mark with quotes stays inside its quotes.
    let odd = Place::Row("door", "D\"1#{x}%m%".into());
    let entry = Entry { name: "width".into(), label: "W[]".into(), topic: 1, value: None, sort: Sort::Length, unit: "" };
    let mut label = Label::default();
    label.text = label.add(odd, &entry, Some("[D1]")).unwrap().to_owned();
    assert_eq!(label.used(), [0]);
    assert_eq!(shown(&p, &label), "[missing D\"1#{x}%m%]\nNo schedule row is marked D\"1#{x}%m%.");
}

#[test]
fn missing_values_and_objects_show_nothing_or_a_marker() {
    let mut p = sample();
    let door = object(c"opening", c"D");
    let mut label = build(&p, &[("Door ", Some((&door, "u_factor")))]);
    assert!(shown(&p, &label).starts_with("[u_factor not available]"));
    label.pieces[0].format.before = "U ".into();
    label.pieces[0].format.optional = true;
    assert_eq!(shown(&p, &label), "Door ");
    // A blank value also hides the words around it.
    let project = Place::Project;
    label = build(&p, &[("", Some((&project, "address")))]);
    label.pieces[0].format.after = " Street".into();
    assert_eq!(shown(&p, &label), " Street");
    label.pieces[0].format.optional = true;
    assert_eq!(shown(&p, &label), "");
    // A deleted object is never hidden.
    label = build(&p, &[("", Some((&door, "width")))]);
    label.pieces[0].format.optional = true;
    p.edit().field(c"openings").remove(0);
    assert!(shown(&p, &label).starts_with("[missing object]"));
    assert!(view(&p).entries(&door).is_err());
    assert_eq!(view(&p).title(&door), "Deleted object");
    assert!(!view(&p).can_label(&target(c"opening", c"D")));
}

#[test]
fn labels_keep_to_their_limits() {
    let p = sample();
    let door = object(c"opening", c"D");
    let found = entries(&p, &door);
    let width = found.iter().find(|e| e.name == "width").unwrap();
    let mut label = Label::default();
    for _ in 0..MAX_PIECES {
        let token = label.add(door.clone(), width, None).unwrap().to_owned();
        label.text.push_str(&token);
    }
    assert_eq!(label.used().len(), MAX_PIECES);
    assert!(label.add(door.clone(), width, None).is_none());
    assert_eq!(problem(&label.source()), None);
    // Deleting one from the text makes room again, in the right order.
    label.text = label.text.replacen("[Width]", "", 1);
    let token = label.add(door.clone(), width, None).unwrap().to_owned();
    assert_eq!(token, "[Width]");
    label.text.push_str(&token);
    assert_eq!(label.used().len(), MAX_PIECES);
    assert_eq!(shown(&p, &label), "3' 0\"".repeat(MAX_PIECES));
    label.text = "\"".repeat(MAX_LABEL) + &"\u{1f3e0}".repeat(1500);
    assert!(problem(&label.source()).is_some());
}

#[test]
fn a_note_can_be_described_but_not_by_itself() {
    let mut p = sample();
    let text = object(c"annotation", c"A1");
    assert_eq!(value(&p, &text, "kind").as_deref(), Some("Text"));
    assert_eq!(value(&p, &text, "name").as_deref(), Some("See %m%"));
    assert_eq!(value(&p, &object(c"annotation", c"A4"), "name"), None);
    let label = build(&p, &[("", Some((&text, "name")))]);
    let mut book = MacroBook::read(p.view()).unwrap();
    let draft = live_draft(&book, label.main()).unwrap();
    book.save(p.view(), &draft, c"m", &c_text(&label.source())).unwrap();
    assert!(book.commit(p.edit()));
    let note = p.view().field(c"annotations").at(0);
    let words = note_content(PlanRef::empty(), p.view(), note);
    assert!(words.to_string_lossy().contains("[circular macro]"));
}

#[test]
fn macros_follow_one_object_or_what_the_text_points_to() {
    let mut p = sample();
    let door = object(c"opening", c"D");
    let label = build(&p, &[("W ", Some((&door, "width")))]);
    let source = c_text(&label.source());
    let mut book = MacroBook::read(p.view()).unwrap();
    for (name, object) in [(c"fixed", label.main()), (c"any", None)] {
        let draft = live_draft(&book, object).unwrap();
        book.save(p.view(), &draft, name, &source).unwrap();
    }
    assert!(p.view().settings().field(c"textMacros").count() == 0);
    assert!(book.commit(p.edit()));
    let window = target(c"opening", c"N");
    assert!(add_to_text(p.edit(), c"A1", c"any", Some(&window)));
    let bytes = p.view().encode_bounded(1 << 20).unwrap();
    let p = json::Owned::from_bytes(bytes.as_bytes()).unwrap();
    let macros = p.view().settings().field(c"textMacros");
    assert!(macros.children().all(|row| row.flag(LIVE)));
    let note = p.view().field(c"annotations").at(0);
    assert!(note.field(c"target").is(c"id", c"N"));
    let text = |i| {
        let none = PlanRef::empty();
        live_text(p.view(), macros, c"L1", (note, none), macros.at(i), Session::new())
    };
    assert_eq!((text(0).as_str(), text(1).as_str()), ("W 3' 0\"", "W 4' 0\""));
}

#[test]
fn names_are_safe_to_suggest() {
    assert_eq!(slug("Door or window: Rough width"), "door_or_window_rough_width");
    assert_eq!(slug("  \u{c9}! "), "");
    assert_eq!(one_line("a\nb", 9), "a b");
    assert_eq!(one_line("abcdef", 3), "abc...");
}

/// Counts only. Set HOMECRAFT_TEST_PROJECTS to a folder of project backups.
#[test]
fn local_projects_can_be_browsed() {
    let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
        return;
    };
    let library = json::Owned::from_bytes(include_bytes!("../../native/library.json")).unwrap();
    let (mut plans, mut values, mut slowest) = (0, 0, 0);
    let mut objects = [0; COLLECTIONS.len()];
    for file in std::fs::read_dir(root).unwrap().flatten() {
        let file = file.path();
        if file.extension().is_none_or(|e| e != "caproj") {
            continue;
        }
        let mut archive = crate::project_import::archive::Archive::open(&file).unwrap();
        for i in 0..archive.entries.len() {
            if archive.entries[i].extension() != "plan" {
                continue;
            }
            let data = archive.read(i).unwrap();
            let Some(plan) = crate::binary_plan::sample_model(&data, library.view()) else {
                continue;
            };
            plans += 1;
            for (collection, count) in objects.iter_mut().enumerate() {
                let started = std::time::Instant::now();
                let places = view(&plan).listed(collection);
                *count += places.len();
                // The first of each kind, as the dialog opens it.
                for place in places.iter().take(3) {
                    let view = view(&plan);
                    assert!(!view.title(place).is_empty());
                    if let Some(target) = place.root() {
                        view.links(target);
                    }
                    let found = view.entries(place).unwrap();
                    values += found.iter().filter(|e| e.value.is_some()).count();
                }
                slowest = slowest.max(started.elapsed().as_millis());
            }
        }
    }
    let total: usize = objects.iter().sum();
    eprintln!("{plans} plans, {total} objects by kind {objects:?}, {values} values, slowest list {slowest} ms");
}
