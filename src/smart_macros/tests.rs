use super::*;

/// One room of 20 by 15 feet with a door, a window and typed walls.
const PLAN: &str = r#"{
 "levels":[{"id":"L1","name":"First Floor","elevation":0,"height":97.125,
   "framing":{"floorSize":"2x10","floorSpacing":16}}],
 "settings":{"textMacros":[]},
 "layout":{"titleBlock":{"project":"Test House","client":"A. Client"}},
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
 "roomTags":[{"id":"R","name":"Office","type":"study","levelId":"L1","at":{"x":120,"y":90}}],
 "annotations":[
  {"id":"A1","kind":"label","levelId":"L1","text":"%m%","at":{"x":0,"y":-50},"target":{"type":"opening","id":"D"}},
  {"id":"A2","kind":"text","levelId":"L1","text":"%m%","at":{"x":0,"y":-90}},
  {"id":"A3","kind":"callout","levelId":"L1","text":"%m%","at":{"x":0,"y":-90},"tip":{"x":160,"y":1}},
  {"id":"A4","kind":"label","levelId":"L1","text":"%m%","at":{"x":0,"y":-90},"target":{"type":"room","id":"R"}},
  {"id":"A5","kind":"label","levelId":"L1","text":"%m%","at":{"x":0,"y":-90},"target":{"type":"wall","id":"W1"}}]
}"#;

/// The schedules of the built-in catalog that list whole floors.
const LIBRARY: &str = r#"{"schedules":[{"id":"wall-schedule"},{"id":"room-schedule"},{"id":"note-schedule"}]}"#;

thread_local! {
    static CATALOG: &'static json::Owned =
        Box::leak(Box::new(json::Owned::from_bytes(LIBRARY.as_bytes()).unwrap()));
}

/// Stands in for the catalog, which unit tests do not load.
pub(super) fn catalog() -> PlanRef<'static> {
    CATALOG.with(|library| library.view())
}

fn sample() -> json::Owned {
    json::Owned::from_bytes(PLAN.as_bytes()).unwrap()
}

fn add(plan: &mut json::Owned, name: &CStr, value: &str, live: bool) {
    let mut edit = plan.edit();
    let mut settings = edit.field(c"settings");
    let mut list = settings.field(c"textMacros");
    let old = list.view().children().position(|m| m.is(c"name", name));
    let mut row = match old {
        Some(i) => list.at(i as i32),
        None => list.append_object(),
    };
    row.set_text(c"name", name);
    row.set_text(c"value", &c_text(value));
    if live {
        assert_eq!(problem(value), None, "{value}");
        row.set_flag(LIVE, true);
    }
}

fn text(plan: &json::Owned, note: &CStr) -> String {
    let plan = plan.view();
    let row = plan.field(c"annotations").find_id(note);
    let text = note_content(PlanRef::empty(), plan, row);
    text.into_string().unwrap()
}

/// The value of one expression for the object a note points to.
fn value(plan: &mut json::Owned, note: &CStr, source: &str) -> String {
    add(plan, c"m", source, true);
    text(plan, note)
}

fn live(source: &str) -> String {
    match translate(source, true) {
        Ok(Translated::Live(out)) => out,
        other => panic!("{source}: {other:?}"),
    }
}

fn opening<'a>(plan: &'a mut json::Owned, id: &CStr) -> PlanEdit<'a> {
    let edit = plan.edit();
    let list = edit.into_field(c"openings");
    let index = list.view().id_index(id).unwrap();
    list.into_at(index)
}

#[test]
fn door_text_follows_the_door_and_its_rough_opening() {
    let mut p = sample();
    assert_eq!(value(&mut p, c"A1", "width"), "3' 0\"");
    assert_eq!(value(&mut p, c"A1", "size"), "3068");
    assert_eq!(value(&mut p, c"A1", "\"DOOR #{width.plain} x #{height.plain}\""), "DOOR 36 x 80");
    assert_eq!(value(&mut p, c"A1", "rough_opening"), "3' 2\" x 6' 9\"");
    assert_eq!(value(&mut p, c"A1", "head"), "6' 8\"");
    assert_eq!(value(&mut p, c"A1", "floor.name + \", \" + floor_framing"), "First Floor, 2x10 @ 1' 4\" O.C.");
    assert_eq!(value(&mut p, c"A1", "wall.framing_size"), "2x6");
    // The header has as many boards as fit in the studs of its wall.
    assert_eq!(value(&mut p, c"A1", "\"(#{header_count}) #{header}\""), "(2) 2x6");
    // The same rough size as the framing itself.
    let rough = rough_opening(p.view(), p.view().field(c"openings").at(0));
    assert_eq!((rough.width, rough.height), (38., 81.));
    opening(&mut p, c"D").set_number(c"width", 32.);
    assert_eq!(value(&mut p, c"A1", "width"), "2' 8\"");
    assert_eq!(value(&mut p, c"A1", "rough_width.round(\"in\")"), "34");
    // The callout has no stored link, so its arrow finds the window.
    assert_eq!(value(&mut p, c"A3", "\"#{kind} #{sill}\""), "Window 3' 8\"");
}

#[test]
fn wall_text_follows_the_assembly() {
    let mut p = sample();
    let layers = "join(layers, \"\\n\", \"- \")";
    assert_eq!(value(&mut p, c"A5", layers), "- Siding\n- 2x6 studs\n- Drywall");
    assert_eq!(value(&mut p, c"A5", "layer(1).name"), "Siding");
    assert_eq!(value(&mut p, c"A5", "layers[1].thickness"), "5 1/2\"");
    assert_eq!(value(&mut p, c"A5", "layers.length"), "3");
    assert_eq!(value(&mut p, c"A5", "\"#{type}, #{framing_size} at #{inches(framing_spacing)}\""), "Exterior 2x6, 2x6 at 16\"");
    assert_eq!(value(&mut p, c"A5", "length"), "20' 0\"");
    let mut edit = p.edit();
    let mut types = edit.field(c"wallTypes");
    let mut wall = types.at(0);
    let mut list = wall.field(c"layers");
    list.at(1).set_text(c"stud", c"2x4");
    list.at(1).set_text(c"name", c"2x4 studs");
    list.at(1).set_number(c"spacing", 24.);
    list.remove(2);
    assert_eq!(value(&mut p, c"A5", layers), "- Siding\n- 2x4 studs");
    let mut edit = p.edit();
    let mut types = edit.field(c"wallTypes");
    types.at(0).field(c"layers").at(0).set_text(c"material", c"default");
    assert_eq!(value(&mut p, c"A5", "layer(1).material"), "Siding");
    assert_eq!(value(&mut p, c"A5", "framing"), "2x4 @ 2' 0\" O.C.");
}

#[test]
fn room_and_project_values_match_the_plan() {
    let mut p = sample();
    let faces = DetectedFaces::new(p.view(), c"L1");
    let area = faces.rooms()[0].area;
    assert_eq!(value(&mut p, c"A4", "area"), area_text(area, false));
    let square_feet = (area / 144.).round();
    assert_eq!(value(&mut p, c"A4", "round(area)"), square_feet.to_string());
    assert_eq!(value(&mut p, c"A4", "\"#{name} #{ceiling_height}\""), "Office 8' 1 1/8\"");
    assert_eq!(value(&mut p, c"A4", "(area * ceiling_height).to_cu_ft.round(1) == volume.round(1)"), "Yes");
    assert_eq!(value(&mut p, c"A4", "dimensions.contains(\" x \")"), "Yes");
    assert_eq!(value(&mut p, c"A2", "project.client"), "A. Client");
    p.edit()
        .field(c"layout")
        .field(c"titleBlock")
        .set_text(c"client", c"B. Client");
    assert_eq!(value(&mut p, c"A2", "project.client"), "B. Client");
}

#[test]
fn schedule_values_follow_marks_counts_and_new_numbering() {
    let mut p = sample();
    let door = "schedule(\"door\", \"D1\").width";
    assert_eq!(value(&mut p, c"A2", door), "3' 0\"");
    assert_eq!(value(&mut p, c"A2", "row(\"w1\").sill"), "3' 8\"");
    assert_eq!(value(&mut p, c"A2", "schedule(\"door\", \"D1\").rough_height"), "6' 9\"");
    assert_eq!(value(&mut p, c"A2", "count(\"door\") + count(\"window\")"), "2");
    assert_eq!(value(&mut p, c"A2", "schedule(\"wall\", \"W01\").type"), "Exterior 2x6");
    assert_eq!(value(&mut p, c"A1", "mark"), "D1");
    assert_eq!(value(&mut p, c"A2", "total(\"wall\", \"length\")"), "70' 0\"");
    opening(&mut p, c"D").set_number(c"width", 30.);
    assert_eq!(value(&mut p, c"A2", door), "2' 6\"");
    // The drawing's own schedule can number its rows another way.
    let mut edit = p.edit();
    let mut specs = edit.ensure_object(c"scheduleSpecs");
    let mut spec = specs.ensure_object(c"door-schedule");
    spec.set_text(c"prefix", c"A-");
    spec.set_number(c"start", 7.);
    assert_eq!(value(&mut p, c"A1", "mark"), "A-7");
    assert_eq!(value(&mut p, c"A2", door), "[missing D1]");
    assert_eq!(value(&mut p, c"A2", "try(schedule(\"door\", \"D1\").width, \"\")"), "[missing D1]");
    assert_eq!(value(&mut p, c"A2", "schedule(\"door\", \"A-7\").width"), "2' 6\"");
}

#[test]
fn deleted_objects_show_a_marker_even_with_a_fallback() {
    let mut p = sample();
    assert_eq!(value(&mut p, c"A2", "width"), "[no object]");
    assert_eq!(value(&mut p, c"A2", "try(width, \"-\")"), "-");
    assert_eq!(value(&mut p, c"A5", "sill"), "[sill not available]");
    p.edit().field(c"openings").remove(0);
    assert_eq!(value(&mut p, c"A1", "width"), "[missing object]");
    assert_eq!(value(&mut p, c"A1", "try(width, \"-\")"), "[missing object]");
    // A macro can keep its own object, whatever the text points to.
    let mut edit = p.edit();
    let mut settings = edit.field(c"settings");
    let mut list = settings.field(c"textMacros");
    let mut row = list.at(0);
    row.replace_object(OBJECT);
    write_target(row.field(OBJECT), c"opening", c"N");
    assert_eq!(value(&mut p, c"A1", "width"), "4' 0\"");
    p.edit().field(c"openings").remove(0);
    assert_eq!(value(&mut p, c"A2", "width"), "[missing object]");
}

#[test]
fn macros_use_each_other_and_stop_at_cycles() {
    let mut p = sample();
    add(&mut p, c"gap", "2.5", false);
    add(&mut p, c"wide", "width + %gap%.in", true);
    assert_eq!(value(&mut p, c"A1", "\"#{%wide%} wide\""), "3' 2 1/2\" wide");
    // Ordinary text can hold a live macro, and the other way around.
    add(&mut p, c"outer", "Door %wide%", false);
    assert_eq!(value(&mut p, c"A1", "upper(%outer%)"), "DOOR 3' 2 1/2\"");
    assert_eq!(value(&mut p, c"A1", "\"Tag %unknown%\""), "Tag %unknown%");
    add(&mut p, c"a", "%b% + 1", true);
    add(&mut p, c"b", "%a% + 1", true);
    assert_eq!(value(&mut p, c"A1", "%a%"), "[circular macro]");
    assert_eq!(value(&mut p, c"A1", "try(%m%, \"x\")"), "[circular macro]");
    add(&mut p, c"loop", "%m%", false);
    assert!(value(&mut p, c"A1", "%loop%").contains("[circular macro]"));
    // Notes are listed in their own schedule, which cannot need itself.
    assert_eq!(value(&mut p, c"A3", "rows(\"note\") > 0"), "Yes");
}

#[test]
fn hostile_expressions_are_refused_or_stopped() {
    for source in [
        "system(\"x\")", "width =", "a = 1", "`dir`", "$x", "width; height", "\"open", "((1)",
        "1 < 2 < 3", "unknown_name", "File.read(\"x\")", "\"#{width\"", "[1, 2",
    ] {
        assert!(problem(source).is_some(), "{source}");
    }
    assert!(problem(&"(".repeat(5000)).is_some());
    assert!(problem(&format!("{}1{}", "(".repeat(40), ")".repeat(40))).is_some());
    assert!(problem(&"-".repeat(5000)).is_some());
    assert!(problem(&"not ".repeat(1500)).is_some());
    assert!(problem(&vec!["1"; 3000].join("+")).is_some());
    assert!(problem(&format!("width{}", ".wall".repeat(500))).is_some());
    assert!(problem(&"x".repeat(MAX_SOURCE + 1)).is_some());
    assert!(problem(&format!("{}1{}", "\"#{".repeat(60), "}\"".repeat(60))).is_some());
    let mut p = sample();
    for (source, shown) in [
        ("1 / 0", "[macro error]"),
        ("mod(5, 0)", "[macro error]"),
        ("area * area", "[area not available]"),
        ("width * width * width * width", "[macro error]"),
        ("999999999999999 * 999999999999999 * 999999999999999", "[macro error]"),
        ("round(1.5, 400)", "[macro error]"),
        ("fraction(width, 7)", "[macro error]"),
        ("layers[99]", "[layers not available]"),
        ("left(\"\u{e9}\u{e9}\u{e9}\", 2)", "\u{e9}\u{e9}"),
        ("mid(\"abcdef\", 2, 3)", "bcd"),
    ] {
        assert_eq!(value(&mut p, c"A1", source), shown, "{source}");
    }
    // Text that doubles again and again runs out of room, not memory.
    add(&mut p, c"g0", &"x".repeat(200), false);
    for i in 1..30 {
        let name = c_text(&format!("g{i}"));
        let last = format!("%g{}%", i - 1);
        add(&mut p, &name, &format!("\"#{{{last}}}#{{{last}}}\""), true);
    }
    let start = std::time::Instant::now();
    assert_eq!(value(&mut p, c"A1", "%g29%"), "[macro too complex]");
    assert!(start.elapsed().as_secs() < 5);
}

#[test]
fn old_text_macros_keep_their_meaning() {
    let mut p = sample();
    add(&mut p, c"width", "35.75", false);
    add(&mut p, c"m", "%hc.inch.width% %width% 5 + 5 %floor_name%", false);
    assert_eq!(text(&p, c"A1"), "36 35.75 5 + 5 First Floor");
    // Floor text still replaces a macro of either kind.
    assert_eq!(value(&mut p, c"A1", "width"), "3' 0\"");
    let mut edit = p.edit();
    let mut settings = edit.field(c"settings");
    let mut list = settings.field(c"textMacros");
    list.at(1).ensure_object(FLOOR_TEXT).set_text(c"L1", c"On site");
    assert_eq!(text(&p, c"A1"), "On site");
}

#[test]
fn saved_plans_and_transfers_keep_live_macros() {
    let mut p = sample();
    value(&mut p, c"A1", "width");
    let bytes = p.view().encode_bounded(1 << 20).unwrap();
    let again = json::Owned::from_bytes(bytes.as_bytes()).unwrap();
    assert_eq!(text(&again, c"A1"), "3' 0\"");
    let mut q = sample();
    let pairs = [
        (c"live".to_owned(), c"\x01width * 2".to_owned()),
        (c"plain".to_owned(), c"Oak".to_owned()),
        (c"bad".to_owned(), c"\x01width *".to_owned()),
    ];
    assert!(standards::set_macros(q.edit(), &pairs));
    let list = q.view().settings().field(c"textMacros");
    assert!(list.at(0).flag(LIVE) && list.at(0).is(c"value", c"width * 2"));
    assert!(!list.at(1).flag(LIVE));
    assert!(!list.at(2).flag(LIVE) && list.at(2).is(c"value", c"width *"));
}

#[test]
fn insertion_links_text_to_the_chosen_object() {
    let mut p = sample();
    value(&mut p, c"A2", "width");
    let object = (c"opening".to_owned(), c"N".to_owned());
    assert!(insert_reference(p.edit(), c"A2", c"m", Some(&object)));
    assert_eq!(text(&p, c"A2"), "4' 0\" 4' 0\"");
    assert!(!insert_reference(p.edit(), c"none", c"m", None));
}

#[test]
fn expressions_print_the_way_they_are_read() {
    for source in [
        "width + height * 2",
        "(width + height) * 2",
        "width - (height - 2)",
        "not (width > 3 and height < 4)",
        "width > 3 ? \"wide\" : height > 2 ? \"tall\" : \"small\"",
        "\"A \\\"quoted\\\" \\%name% \\#{text}\\n#{width}\"",
        "(-width).abs + -2",
        "schedule(\"door\", \"D1\").width.round(\"in\")",
        "[1, 2, \"x\"].contains(2)",
        "(width ? 1 : 2) + 3",
        "layers[0].material",
    ] {
        let once = language::read(source).unwrap().source();
        assert_eq!(once, source);
        assert_eq!(language::read(&once).unwrap().source(), once);
    }
}

#[test]
fn chief_macros_become_live_expressions() {
    for (source, expected) in [
        ("obj = owner\nobj = referenced unless referenced.nil?\nobj.width.round('in')", "width.round(\"in\")"),
        ("begin\nowner.top_elevation\nrescue => e\n  \"\"\nend", "try(head, \"\")"),
        ("arr = width.to_in.round.divmod(12)\n\"#{arr[0]}-#{arr[1]}\"", "\"#{floor(width.to_in.round / 12)}-#{mod(width.to_in.round, 12)}\""),
        ("is_fire_door ? \"FD\" : \"\"", "fire_door ? \"FD\" : \"\""),
        ("if owner.width.to_f > 36\n  \"WIDE\"\nelsif width == 36\n  \"STD\"\nelse\n  \"NARROW\"\nend", "width.to_f > 36 ? \"WIDE\" : width == 36 ? \"STD\" : \"NARROW\""),
        ("nf = NumberFormatter.new\nnf.unit = \"'-\\\"\"\nnf.use_fractions = true\nnf.denominator = 16\nnf.apply(height)", "feet_inches(height, 16)"),
        ("nf = NumberFormatter.new\nnf.unit = 'mm'\nnf.decimal_places = 0\nnf.apply width", ""),
        ("layers.map do |layer|\n  \"- #{layer.material_data.description}\"\nend.join(\"\\n\")", "join(layers, \"\\n\", \"- \")"),
        ("schedule_number.sub(/^0/, \"\")", "mark.trim_start(\"0\")"),
        ("\"#{type_name} #{width}\"", "\"#{type} #{width.plain}\""),
        ("[\"D1\", \"D2\"].include?(schedule_number)", "one_of(mark, \"D1\", \"D2\")"),
        ("text = \"A\"\ntext += \" #{height.round(2)}\"\ntext", "\"A #{height.round(2)}\""),
        ("(internal_area * (ceiling_elevation - floor_elevation) ).to_cu_ft", "(area * (ceiling_elevation - floor_elevation)).to_cu_ft"),
        ("sprintf(\"%.2f\", height.to_f)", "\"#{fixed(height.to_f, 2)}\""),
    ] {
        if expected.is_empty() {
            assert!(translate(source, true).is_err(), "{source}");
        } else {
            let out = live(source);
            assert_eq!(out, expected);
            assert_eq!(problem(&out), None);
        }
    }
    assert_eq!(translate("macros.stud", true), Ok(Translated::Text("%stud%".into())));
    assert_eq!(translate("TYP. WALL:\n- %w.1% at 50%", false), Ok(Translated::Text("TYP. WALL:\n- %w.1% at 50%".into())));
    assert_eq!(translate("%width% x %height.round(1)%", false), Ok(Translated::Live("\"#{width.plain} x #{height.round(1)}\"".into())));
    assert!(matches!(
        translate("begin\nc = \"S01\"\n$mados_schedule_values[c]\nrescue\n\"\"\nend", true),
        Ok(Translated::Manual(text, _)) if text == "%schedule.S01%"
    ));
    for source in [
        "system('x')", "`x`", "File.read('x')", "eval(\"1\")", "$x = 1", "def a\n1\nend\na",
        "f = lambda { |x| x }\nf.call(1)", "while true\nend", "require 'x'", "names.sort.join(\"\\n\")",
        "[1,2].each { |x| x }", "obj.instance_eval(\"x\")", "obj.send(name)", "unknown_property",
    ] {
        assert!(translate(source, true).is_err(), "{source}");
    }
    // A name that doubles on every line cannot grow without end.
    let mut source = String::from("a = width + height\n");
    source.push_str(&"a = a + a\n".repeat(60));
    source.push('a');
    assert!(translate(&source, true).is_err());
}

#[test]
fn renaming_a_macro_updates_expressions_that_use_it() {
    let mut p = sample();
    add(&mut p, c"gap", "2", false);
    add(&mut p, c"m", "width + %gap%.in", true);
    let mut book = MacroBook::read(p.view()).unwrap();
    let draft = book.draft(16, Some(0)).unwrap();
    book.save(p.view(), &draft, c"clearance", c"3").unwrap();
    assert!(book.commit(p.edit()));
    let row = p.view().settings().field(c"textMacros").at(1);
    assert!(row.is(c"value", c"width + %clearance%.in") && row.flag(LIVE));
    assert_eq!(text(&p, c"A1"), "3' 3\"");
}

#[test]
fn sheets_show_live_macros_only() {
    let mut p = sample();
    add(&mut p, c"doors", "\"#{count(\"door\")} door for #{project.client}\"", true);
    add(&mut p, c"plain", "Oak", false);
    assert_eq!(sheet_value(p.view(), b"doors").as_deref(), Some("1 door for A. Client"));
    assert_eq!(sheet_value(p.view(), b"plain"), None);
    p.edit().field(c"openings").remove(0);
    assert_eq!(sheet_value(p.view(), b"doors").as_deref(), Some("0 door for A. Client"));
}

/// Counts only. Set HOMECRAFT_TEST_PROJECTS to a folder of macro exports.
#[test]
fn local_macro_exports() {
    let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
        return;
    };
    let mut plan = sample();
    for (n, entry) in std::fs::read_dir(root).unwrap().flatten().enumerate() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with("MACROS.json") {
            continue;
        }
        let bytes = std::fs::read(entry.path()).unwrap();
        let data = json::Owned::from_bytes(&bytes).unwrap();
        let mut counts = [0; 4];
        let rows = data.view().field(c"Macros");
        for row in rows.children() {
            let raw = row.text(c"Value").to_string_lossy();
            let index = match translate(&raw, row.flag(c"ShouldEval")) {
                Ok(Translated::Live(source)) => {
                    assert_eq!(problem(&source), None);
                    for note in [c"A1", c"A2", c"A3", c"A4", c"A5"] {
                        value(&mut plan, note, &source);
                    }
                    0
                }
                Ok(Translated::Text(_)) => 1,
                Ok(Translated::Manual(..)) => 2,
                Err(reason) => {
                    assert!(!reason.is_empty() && !reason.contains('\n'));
                    3
                }
            };
            counts[index] += 1;
        }
        let [live, text, manual, skipped] = counts;
        eprintln!(
            "Macro export {n}: {} macros, {live} live, {text} static text, {manual} manual, {skipped} skipped",
            rows.count()
        );
    }
}

#[test]
fn walls_and_floors_lead_to_their_construction_assembly() {
    let mut plan = sample();
    let mut edit = plan.edit();
    let list = json::Owned::from_bytes(
        br#"[{"id":"a1_1_1","kind":"wall","mark":"W7","typeId":"T1","description":"Typical"},
             {"id":"a1_1_2","kind":"floor","mark":"F3","name":"Joists","layers":[
               {"name":"R-19 batts","thickness":6,"material":"insulation","role":"standard"}]}]"#,
    );
    edit.replace(c"assemblies", list.unwrap());
    edit.field(c"levels").at(0).set_text(c"assemblyId", c"a1_1_2");
    assert_eq!(value(&mut plan, c"A5", "assembly.mark"), "W7");
    assert_eq!(value(&mut plan, c"A5", "assembly.name + \": \" + assembly.notes"), "Exterior 2x6: Typical");
    assert_eq!(value(&mut plan, c"A5", "length(assembly.layers)"), "3");
    assert_eq!(value(&mut plan, c"A5", "floor.assembly.r_value"), "19");
    assert_eq!(value(&mut plan, c"A2", "object(\"a1_1_2\").mark"), "F3");
    // Each layer says what it belongs to.
    assert_eq!(value(&mut plan, c"A5", "layers[0].kind"), "Wall layer");
    assert_eq!(value(&mut plan, c"A5", "floor.assembly.layers[0].kind"), "Floor layer");
    // Text on a sheet shows assembly fields too.
    assert_eq!(sheet_value(plan.view(), b"assembly.a1_1_2.mark").as_deref(), Some("F3"));
    assert_eq!(sheet_value(plan.view(), b"assembly"), None);
    plan.edit().field(c"assemblies").at(0).set_text(c"mark", c"W1");
    assert_eq!(value(&mut plan, c"A5", "assembly.mark"), "W1");
    assert_eq!(value(&mut plan, c"A2", "\"%assembly.a1_1_1.mark%\""), "W1");
}

/// A macro in the style of the automatic labels people share: it finds its
/// object, reads values through small helpers and skips the ones not there.
const AUTOMATIC: &str = r##"begin
  obj = nil
  begin
    obj = referenced if defined?(referenced) && referenced
  rescue StandardError
    obj = nil
  end
  if obj.nil?
    'NOTHING HERE'
  else
    found = []
    begin
      found = Array(obj.names).map { |n| n.to_s.downcase } if obj.respond_to?(:names)
    rescue StandardError
      found = []
    end
    read = lambda do |k|
      v = nil
      begin
        ks = k.to_s
        if found.include?(ks.downcase) && obj.respond_to?(k.to_sym)
          res = obj.public_send(k.to_sym)
          v = res unless res.nil? || res.to_s.strip.empty?
        end
      rescue StandardError
        v = nil
      end
      v
    end
    tidy = lambda do |v|
      s = v.to_s.strip
      s.gsub(/\Adefault:\s*/i, '').gsub(/\s+/, ' ').strip
    end
    type = (read.call('object_type') || '').to_s.downcase
    if type.include?('room') || found.include?('standard_area')
      lines = [tidy.call(read.call('room_name') || 'SPACE').upcase]
      lines << "HIGH: #{read.call('ceiling_height')}" if read.call('ceiling_height')
      lines.join("\n")
    elsif type.include?('door') || found.include?('is_exterior_door')
      maker = read.call('door_maker_code')
      lines = []
      lines << "BY #{tidy.call(maker)}" if maker
      lines << "DOOR #{tidy.call(read.call('width'))}"
      lines << "HEADER #{tidy.call(read.call('header_type'))}" if read.call('header_type')
      lines.join("\n")
    elsif found.include?('wall_type')
      "WALL #{tidy.call(read.call('wall_type')).upcase}"
    else
      "OTHER #{tidy.call(type).upcase}"
    end
  end
rescue StandardError => e
  'PROBLEM: ' + e.class.to_s
end"##;

#[test]
fn automatic_label_macros_become_one_live_expression() {
    let source = match translate(AUTOMATIC, true) {
        Ok(Translated::Live(source)) => source,
        other => panic!("{other:?}"),
    };
    let mut plan = sample();
    assert_eq!(value(&mut plan, c"A4", &source), "OFFICE\nHIGH: 8' 1 1/8\"");
    assert!(value(&mut plan, c"A1", &source).starts_with("DOOR 3' 0\"\nHEADER "));
    assert_eq!(value(&mut plan, c"A5", &source), "WALL EXTERIOR 2X6");
    assert_eq!(value(&mut plan, c"A3", &source), "OTHER WINDOW");
    // What a helper cannot do safely is still refused.
    for source in [
        "f = lambda do |k|\nf.call(k)\nend\nf.call('a')",
        "f = lambda do |k|\nsystem(k)\nend\nf.call('a')",
        "f = lambda do |k|\nk\nf.call('a')",
        "f = lambda do |k|\nobj.public_send(k)\nend\nf.call('secret_code')",
        "f = lambda do |k|\nk\nend\nf",
        "obj.names.join(', ')",
        "$shared[:masters].call(obj)",
    ] {
        assert!(translate(source, true).is_err(), "{source}");
    }
    // Helpers that double their work at every step stop early.
    let started = std::time::Instant::now();
    let mut calls = "f0 = lambda do |k|\nk\nend\n".to_owned();
    let mut values = "v = width.to_s\ntwice = lambda do |k|\nk + k\nend\n".to_owned();
    for i in 1..200 {
        let before = i - 1;
        calls += &format!("f{i} = lambda do |k|\nf{before}.call(k) + f{before}.call(k)\nend\n");
        values += "v = twice.call(v)\n";
    }
    assert!(translate(&format!("{calls}f199.call(width)"), true).is_err());
    assert!(translate(&format!("{values}v"), true).is_err());
    assert!(started.elapsed().as_secs() < 5);
}

#[test]
fn a_macro_can_depend_on_the_view() {
    let mut plan = sample();
    add(&mut plan, c"m", "view == \"plan\" ? width : height", true);
    assert_eq!(text(&plan, c"A1"), "3' 0\"");
    {
        let _view = View::Section.enter();
        assert_eq!(text(&plan, c"A1"), "6' 8\"");
        let _inner = View::Plan.enter();
        assert_eq!(text(&plan, c"A1"), "3' 0\"");
    }
    assert_eq!(value(&mut plan, c"A1", "view"), "plan");
}

#[test]
fn imported_sizes_with_a_fallback_have_no_second_unit() {
    for source in [
        "begin\n a = area\nrescue\n a = \"\"\nend\n\"#{a} SQ FT\"",
        "a = area ? area : \"\"\n\"#{a} SQ FT\"",
    ] {
        let mut p = sample();
        let shown = value(&mut p, c"A4", &live(source));
        assert!(shown.ends_with(" SQ FT") && !shown.contains("sq ft"), "{shown}");
        assert!(shown[..shown.len() - 6].trim().parse::<f64>().is_ok(), "{shown}");
    }
    // Without a unit in the text, the area keeps its own.
    let mut p = sample();
    let source = live("a = area ? area : \"\"\n\"#{a} SFX\"");
    let shown = value(&mut p, c"A4", &source);
    assert!(shown.ends_with("sq ft SFX"), "{shown}");
}
