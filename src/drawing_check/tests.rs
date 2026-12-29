use super::{specs::*, tables::coverage, words::*, *};

/// A small plan with one of everything the rules look at, and no faults.
const CLEAN: &str = r#"{
 "units":"imperial",
 "levels":[{"id":"L1","name":"First Floor","elevation":0,"height":96}],
 "layerSets":[{"id":"working","name":"Working Plan"}],
 "walls":[
  {"id":"w1","levelId":"L1","a":{"x":0,"y":0},"b":{"x":240,"y":0},"thickness":6,"typeId":"t1"},
  {"id":"w2","levelId":"L1","a":{"x":240,"y":0},"b":{"x":240,"y":180},"thickness":6,"typeId":"t1"},
  {"id":"w3","levelId":"L1","a":{"x":240,"y":180},"b":{"x":0,"y":180},"thickness":6,"typeId":"t1"},
  {"id":"w4","levelId":"L1","a":{"x":0,"y":180},"b":{"x":0,"y":0},"thickness":6,"typeId":"t1"}],
 "wallTypes":[{"id":"t1","name":"North Wall","use":"exterior","layers":[
  {"name":"OSB Sheathing","thickness":0.5,"material":"osb"},
  {"name":"R-21 Batt","thickness":5.5,"material":"batt","stud":"2x6"}]}],
 "openings":[
  {"id":"d1","kind":"door","wallId":"w1","t":0.25,"width":36,"height":80},
  {"id":"d2","kind":"door","wallId":"w3","t":0.5,"width":32,"height":80},
  {"id":"n1","kind":"window","wallId":"w2","t":0.5,"width":48,"height":48,"sill":36}],
 "roomTags":[{"id":"r1","levelId":"L1","name":"Studio","type":"living","x":120,"y":90}],
 "dimensions":[
  {"id":"m1","levelId":"L1","kind":"aligned","a":{"x":0,"y":0},"b":{"x":240,"y":0},"offset":24},
  {"id":"m2","levelId":"L1","kind":"aligned","a":{"x":240,"y":0},"b":{"x":240,"y":180},"offset":24}],
 "annotations":[
  {"id":"a1","levelId":"L1","kind":"text","at":{"x":10,"y":10},"text":"North Wall: R-21 batts in 2x6 studs. See sheet A2. 50% off, 5%to10% slope"},
  {"id":"a2","levelId":"L1","kind":"callout","at":{"x":10,"y":30},"linkFrame":"i4"},
  {"id":"a3","levelId":"L1","kind":"label","at":{"x":10,"y":50},"target":{"type":"wall","id":"w1"}}],
 "cadShapes":[{"id":"s1","levelId":"L1","kind":"image","imageId":"p1"}],
 "cadBlocks":[{"id":"b1","levelId":"L1","def":"c1","x":0,"y":0}],
 "cadBlockDefs":[{"id":"c1","name":"Eave","shapes":[],"texts":[{"id":"x1","kind":"text","text":"Vented soffit"}]}],
 "textures":[{"id":"p1","name":"Photo"}],
 "cameras":[{"id":"k1","name":"Section A","section":{"a":{"x":0,"y":0},"b":{"x":1,"y":1}},
   "notes":[{"id":"q1","kind":"text","text":"R-21 (RSI 3.70) in north walls"}]}],
 "layoutImages":{"g1":{"data":""}},
 "planSchedules":[{"id":"ps1","levelId":"L1","scheduleId":"window-schedule","at":{"x":0,"y":0}}],
 "redlines":{"files":[{"id":"f1","name":"Review.pdf","pages":[{}],"marks":[{"id":"z1","no":1,"page":0,"status":"done"},{"id":"z2","no":2,"page":0,"gone":true}]}]},
 "settings":{"textMacros":[{"name":"crew","value":"Blue"}]},
 "layout":{
  "defaults":{},
  "titleBlock":{"project":"Studio House","company":"Our Office","address":"1 Main St","revision":"1"},
  "master":[{"id":"h1","kind":"text","x":2,"y":2,"w":4,"h":0.5,"text":"%project% %page% of %numpages%"}],
  "sheets":[
   {"id":"S1","number":"A1","name":"Plan","paper":"arch-d","items":[
    {"id":"i1","kind":"plan","levelId":"L1","x":2,"y":4,"w":12,"h":10,"scale":"1/4"},
    {"id":"i2","kind":"text","x":2,"y":15,"w":4,"h":1,"text":"See 1/A2 for the eave"},
    {"id":"i3","kind":"schedule","scheduleId":"door-schedule","x":16,"y":4,"w":6,"h":3}]},
   {"id":"S2","number":"A2","name":"Details","paper":"arch-d","items":[
    {"id":"i4","kind":"plan","detailId":"c1","detailNumber":"1","x":2,"y":4,"w":6,"h":6},
    {"id":"i5","kind":"callout","linkFrame":"i4","x":9,"y":4,"w":1,"h":1},
    {"id":"i6","kind":"image","imageId":"g1","x":12,"y":4,"w":4,"h":4},
    {"id":"i7","kind":"elevation","cameraId":"k1","x":12,"y":9,"w":4,"h":4}]}]}
}"#;

thread_local! {
    static CATALOG: json::Owned =
        {
            let mut library =
                json::Owned::from_bytes(include_bytes!("../../native/library.json")).unwrap();
            crate::construction::add_definitions(library.edit().field(c"schedules"));
            library
        };
}

fn boxes(_: PlanRef<'_>, _: PlanRef<'_>, item: PlanRef<'_>) -> Bounds {
    Bounds {
        lo: item.xy(),
        hi: add(item.xy(), v(item.num(c"w"), item.num(c"h"))),
        valid: true,
    }
}

fn inspect(plan: PlanRef<'_>, unpriced: usize) -> Report {
    CATALOG.with(|library| {
        engine::run(&Facts {
            library: library.view(),
            plan,
            sum: true,
            today: "2026-01-02".into(),
            unpriced,
            size: &boxes,
            time: Duration::from_secs(60),
        })
    })
}

/// The findings after replacing parts of the clean plan.
fn after(changes: &[(&str, &str)]) -> Vec<Issue> {
    let mut text = CLEAN.to_owned();
    for (from, to) in changes {
        assert!(text.contains(from), "{from}");
        text = text.replacen(from, to, 1);
    }
    let plan = json::Owned::from_bytes(text.as_bytes()).expect("valid test plan");
    let report = inspect(plan.view(), 0);
    assert!(!report.limited);
    report.issues
}

fn titles(issues: &[Issue]) -> Vec<&str> {
    issues.iter().map(|i| i.title.as_str()).collect()
}

/// Exactly one finding, with this severity and category.
#[track_caller]
fn one(changes: &[(&str, &str)], severity: Severity, category: Category, title: &str) -> Issue {
    let issues = after(changes);
    assert_eq!(titles(&issues), [title]);
    assert_eq!(
        (issues[0].severity, issues[0].category),
        (severity, category)
    );
    issues.into_iter().next().unwrap()
}

use Category::*;
use Severity::{Problem, Review};

#[test]
fn a_clean_plan_and_an_empty_plan_have_no_issues() {
    assert_eq!(titles(&after(&[])), [""; 0]);
    let empty = json::Owned::empty_object();
    assert!(inspect(empty.view(), 0).issues.is_empty());
    assert!(inspect(PlanRef::empty(), 0).issues.is_empty());
}

#[test]
fn unresolved_macros_are_found_where_they_print() {
    let found = one(
        &[("Vented soffit", "Vented %soffit%")],
        Problem,
        Macros,
        "Macro %soffit% was not filled in",
    );
    assert_eq!(found.target, Target::Detail(c"c1".to_owned()));
    one(
        &[("See sheet A2.", "%nobody%")],
        Problem,
        Macros,
        "Macro %nobody% was not filled in",
    );
    // Text macros are filled in on plans, but not on sheets.
    assert!(after(&[("See sheet A2.", "%crew%")]).is_empty());
    let found = one(
        &[("See 1/A2 for", "%crew% for")],
        Problem,
        Macros,
        "Macro %crew% was not filled in",
    );
    assert!(found.detail.contains("only works on plans"));
    assert_eq!(
        found.target,
        Target::Sheet(c"S1".to_owned(), c"i2".to_owned())
    );
    let found = one(
        &[("%page% of", "%crew% of")],
        Problem,
        Macros,
        "Macro %crew% was not filled in",
    );
    assert_eq!(found.place, "Master sheet, Text");
    assert_eq!(
        found.target,
        Target::Sheet(c"".to_owned(), c"h1".to_owned())
    );
    one(
        &[("in north walls", "%nothing%")],
        Problem,
        Macros,
        "Macro %nothing% was not filled in",
    );
    one(
        &[("Our Office", "%firm%")],
        Problem,
        Macros,
        "Macro %firm% was not filled in",
    );
    assert_eq!(
        error_text("Area [missing object]", "Area %a%").as_deref(),
        Some("missing object")
    );
    assert_eq!(error_text("[missing object]", "[missing object]"), None);
    assert_eq!(error_text("[see note] [x", "%a%"), None);
    assert_eq!(tokens(b"5%to10% %a.b% 100%"), [b"a.b"]);
}

#[test]
fn title_block_fields_are_checked_when_used() {
    one(
        &[("Studio House", " ")],
        Problem,
        TitleBlock,
        "Title block has no project name",
    );
    one(
        &[("Our Office", "")],
        Problem,
        TitleBlock,
        "Title block has no designer",
    );
    one(
        &[("1 Main St", "")],
        Review,
        TitleBlock,
        "Title block has no project address",
    );
    one(
        &[("See 1/A2 for", "%client%")],
        Problem,
        TitleBlock,
        "Title block has no client name",
    );
    one(
        &[(r#""name":"Details""#, r#""name":"""#)],
        Problem,
        TitleBlock,
        "Sheet has no title",
    );
    // Without the strip or a field on a sheet, nothing needs them.
    let bare = after(&[
        (r#""defaults":{}"#, r#""defaults":{"strip":"none"}"#),
        ("Our Office", ""),
    ]);
    assert!(bare.len() <= 1, "{:?}", titles(&bare));
}

#[test]
fn broken_references_are_found() {
    let gone = one(
        &[(
            r#""linkFrame":"i4"},
  {"#,
            r#""linkFrame":"no"},
  {"#,
        )],
        Problem,
        References,
        "Callout points to something that was deleted",
    );
    assert_eq!(
        gone.target,
        Target::Objects(c"annotations", vec![c"a2".to_owned()])
    );
    one(
        &[(
            r#""kind":"callout","linkFrame":"i4""#,
            r#""kind":"callout","linkFrame":"i9""#,
        )],
        Problem,
        References,
        "Callout points to something that was deleted",
    );
    one(
        &[(r#""def":"c1""#, r#""def":"c9""#)],
        Problem,
        References,
        "CAD block has lost its drawing",
    );
    one(
        &[(r#""type":"wall","id":"w1""#, r#""type":"wall","id":"w9""#)],
        Review,
        References,
        "Label belongs to an object that was deleted",
    );
    one(
        &[(r#""cameraId":"k1""#, r#""cameraId":"k9""#)],
        Review,
        References,
        "Camera was deleted",
    );
    one(
        &[(r#""detailId":"c1""#, r#""detailId":"c9""#)],
        Problem,
        References,
        "CAD detail was deleted",
    );
    one(
        &[(
            r#""kind":"plan","levelId":"L1""#,
            r#""kind":"plan","levelId":"L9""#,
        )],
        Problem,
        References,
        "Floor was deleted",
    );
    one(
        &[(
            r#""kind":"plan","levelId":"L1""#,
            r#""kind":"plan","layerSetId":"old","levelId":"L1""#,
        )],
        Review,
        References,
        "Saved plan view was deleted",
    );
    one(
        &[
            (r#""number":"A2""#, r#""number":"A2 ""#),
            ("See 1/A2", "See 1/A7"),
        ],
        Review,
        References,
        "Text refers to 1/A7, but there is no such sheet",
    );
    let twice = after(&[(r#""number":"A2""#, r#""number":"a1""#)]);
    assert!(titles(&twice).contains(&"Sheet number a1 is used twice"));
    one(
        &[(
            r#""id":"i7","kind":"elevation","cameraId":"k1""#,
            r#""id":"i7","detailNumber":"1","kind":"plan","detailId":"c1""#,
        )],
        Problem,
        References,
        "Detail number 1 is used twice",
    );
    // Other views do not print a number, even if one was left on them.
    assert!(after(&[(r#""id":"i7","#, r#""id":"i7","detailNumber":"1","#)]).is_empty());
}

#[test]
fn typed_sheet_numbers_are_read_with_care() {
    let names = |s: &str| named_sheets(s).into_iter().map(|n| n.0).collect::<Vec<_>>();
    assert_eq!(names("SEE 3/A5.1 AND SHEET S-2."), ["A5.1", "S2"]);
    for text in [
        "1/2 x 4",
        "3/4 plywood",
        "w/A4",
        "sheet metal",
        "sheet 4",
        "2/12 pitch",
        "and/or",
        "1/A12345",
    ] {
        assert!(names(text).is_empty(), "{text}");
    }
}

#[test]
fn missing_pictures_and_items_off_the_paper_are_found() {
    one(
        &[(r#""imageId":"p1""#, r#""imageId":"p2""#)],
        Problem,
        Pictures,
        "Picture is missing",
    );
    one(
        &[(r#""imageId":"g1""#, r#""imageId":"g2""#)],
        Problem,
        Pictures,
        "Picture is missing",
    );
    let shape = r#""shapes":[{"id":"y","imageId":"p7"}]"#;
    let found = one(
        &[(r#""shapes":[]"#, shape)],
        Problem,
        Pictures,
        "Picture is missing",
    );
    assert_eq!(found.target, Target::Detail(c"c1".to_owned()));
    one(
        &[(r#""x":16,"y":4,"w":6"#, r#""x":16,"y":4,"w":60"#)],
        Problem,
        SheetLayout,
        "Runs off the paper",
    );
    one(
        &[(r#""x":16,"y":4,"w":6"#, r#""x":0.2,"y":4,"w":6"#)],
        Review,
        SheetLayout,
        "1 item past the print margin",
    );
    one(
        &[(r#""x":2,"y":15"#, r#""x":-5,"y":15"#)],
        Review,
        SheetLayout,
        "1 item outside the paper",
    );
}

#[test]
fn schedules_are_compared_with_their_rows() {
    let item = r#""scheduleId":"door-schedule""#;
    one(
        &[(item, r#""scheduleId":"old""#)],
        Problem,
        Schedules,
        "Schedule type is not available",
    );
    let part = after(&[(item, r#""scheduleId":"door-schedule","rowTo":1"#)]);
    assert_eq!(part.len(), 1);
    assert!(
        part[0].title.ends_with("is missing rows on the sheets")
            && part[0].detail.contains("row 2")
    );
    // One part alone can be meant that way. Several parts should add up.
    assert_eq!(part[0].severity, Review);
    let parts = r#""scheduleId":"door-schedule","rowTo":1,"x":16,"y":8,"w":6,"h":3},{"id":"i8","kind":"schedule","rowFrom":2,"scheduleId":"door-schedule""#;
    let third = r#""openings":[{"id":"d0","kind":"door","wallId":"w4","t":0.5,"width":24,"height":80},"#;
    let split = after(&[(item, parts), (r#""openings":["#, third)]);
    assert_eq!((split.len(), split[0].severity), (1, Problem), "{:?}", titles(&split));
    let filter = after(&[(
        item,
        r#""scheduleId":"door-schedule","spec":{"floors":["First Floor","Attic"]}"#,
    )]);
    assert_eq!(filter.len(), 1, "{:?}", titles(&filter));
    assert!(filter[0].detail.contains("Attic") && !filter[0].detail.contains("First"));
    let marks = after(&[(
        item,
        r#""scheduleId":"door-schedule","spec":{"prefix":"X"}"#,
    )]);
    assert!(
        marks.len() == 1
            && marks[0]
                .title
                .ends_with("numbered differently from the plan")
    );
    let empty = after(&[(r#""kind":"window""#, r#""kind":"door""#)]);
    assert!(empty.iter().any(|i| i.title.ends_with("has no rows")));
    let labels = r#""settings":{"scheduleLabels":{"door":{"prefix":""},"window":{"prefix":""}},"#;
    one(
        &[(r#""settings":{"#, labels)],
        Review,
        Schedules,
        "Doors and windows use the same numbers",
    );

    assert_eq!(coverage(&[(0, 5), (5, 9)], 9), (vec![], false));
    assert_eq!(
        coverage(&[(6, 8), (0, 4)], 9),
        (vec![(5, 6), (9, 9)], false)
    );
    assert_eq!(coverage(&[(0, 5), (3, 9)], 9), (vec![], true));
    assert_eq!(coverage(&[(-4, 90), (7, 2)], 3), (vec![], false));
}

#[test]
fn a_filter_by_a_joined_room_name_is_in_use() {
    let tree = |text: &str| json::Owned::from_bytes(text.as_bytes()).unwrap();
    let rows = tree(r#"[{"room":"Living/Dining"},{"room":"Hall, Den"}]"#);
    let wanted = tree(r#"["Living/Dining","dining","Den","Bath"]"#);
    let keys = [c"room", c"location"];
    assert_eq!(tables::unknown_names(rows.view(), keys, wanted.view()), ["Bath"]);
}

#[test]
fn construction_assemblies_are_checked() {
    let with = |list: &str, level: &str, note: &str| {
        let list = format!(r#""assemblies":[{list}],"openings":["#);
        let level = format!(r#""height":96,{level}"floorThickness":10}}"#);
        after(&[
            (r#""openings":["#, &list),
            (r#""height":96}"#, &level),
            ("North Wall: R-21 batts in 2x6 studs", note),
        ])
    };
    let wall = r#"{"id":"a1_1_1","kind":"wall","mark":"W1","typeId":"t1","description":"Batts, R-21"}"#;
    let floor = r#"{"id":"a1_1_2","kind":"floor","mark":"F1","name":"Joist floor","layers":[{"id":"l","name":"Batts","thickness":10,"material":"insulation","r":30}]}"#;
    let both = format!("{wall},{floor}");
    let link = r#""assemblyId":"a1_1_2","#;
    for fine in ["Wall W1: R-21", "North Wall: R-21", "Joist floor R-30", "Assembly F1, R-30", "W1 R-8"] {
        assert_eq!(titles(&with(&both, link, fine)), [""; 0], "{fine}");
    }
    let found = with(&both, link, "Wall type W1: R-13");
    assert_eq!(titles(&found), ["Different insulation values for North Wall"]);
    let found = with(&both, link, "Joist floor: R-19");
    assert_eq!(titles(&found), ["Different insulation values for F1 Joist floor"]);
    assert_eq!((found[0].severity, found[0].category), (Review, Insulation));
    let found = with(&wall.replace("R-21", "R-15"), "", "ok");
    assert_eq!(found[0].target, Target::Assemblies);

    let found = with(&wall.replace("t1", "t9"), "", "ok");
    assert_eq!(titles(&found), ["Construction assembly has lost its wall type"]);
    assert_eq!((found[0].severity, &found[0].target), (Problem, &Target::Assemblies));
    // Gone, or of another kind.
    let found = with(&wall.replace("wall", "roof"), r#""assemblyId":"a1_1_1","roofAssemblyId":"no","#, "ok");
    assert_eq!(titles(&found), ["Floor assembly was deleted", "Roof assembly was deleted"]);
    let thick = floor.replace(r#""thickness":10"#, r#""thickness":12"#);
    let found = with(&thick, link, "ok");
    assert_eq!(titles(&found), ["Floor no longer matches its construction assembly"]);
    assert_eq!(found[0].severity, Review);
}

#[test]
fn typed_r_values_of_layers_are_used() {
    let layers = (r#""name":"R-21 Batt","#, r#""name":"Batt","r":21,"#);
    assert!(after(&[layers]).is_empty());
    let found = after(&[layers, ("R-21 batts in", "R-13 batts in")]);
    assert_eq!(titles(&found)[0], "Different insulation values for North Wall");
}

#[test]
fn rows_know_their_floor() {
    let plan = json::Owned::from_bytes(CLEAN.as_bytes()).unwrap();
    let plan = plan.view();
    assert_eq!(floor_of(plan, plan.field(c"openings").at(0)), c"L1");
    assert_eq!(floor_of(plan, plan.field(c"annotations").at(0)), c"L1");
    assert_eq!(floor_of(plan, PlanRef::empty()), c"");
}

#[test]
fn layers_of_a_placed_assembly_schedule_need_no_number() {
    let rows = |mark: &str| {
        let list = format!(
            r#""assemblies":[{{"id":"a1_1_1","kind":"wall","mark":"{mark}","typeId":"t1"}}],"openings":["#
        );
        after(&[
            (r#""openings":["#, &list),
            (r#""scheduleId":"door-schedule""#, r#""scheduleId":"assembly-schedule""#),
        ])
    };
    assert_eq!(titles(&rows("W1")), [""; 0]);
    assert_eq!(titles(&rows("")), ["1 schedule row without a number"]);
}

#[test]
fn repeated_and_missing_schedule_numbers_are_found() {
    let notes = |a: &str, b: &str| {
        let rows = format!(
            r#""annotations":[
  {{"id":"e1","levelId":"L1","kind":"note","at":{{"x":0,"y":0}},"num":{a},"text":"Patch drywall"}},
  {{"id":"e2","levelId":"L1","kind":"note","at":{{"x":0,"y":0}},"num":{b},"text":"Paint trim"}},"#
        );
        after(&[
            (r#""annotations":["#, &rows),
            (
                r#""scheduleId":"door-schedule""#,
                r#""scheduleId":"note-schedule""#,
            ),
        ])
    };
    assert_eq!(titles(&notes("1", "2")), [""; 0]);
    let twice = notes("4", "4");
    assert_eq!(titles(&twice), ["Number 4 is used twice"]);
    assert_eq!((twice[0].severity, twice[0].category), (Problem, Schedules));
}

#[test]
fn typed_dimensions_must_match_the_drawing() {
    let typed = |text: &str| {
        let to = format!(r#""id":"m1","textOverride":"{text}","#);
        after(&[(r#""id":"m1","#, &to)])
    };
    let wrong = typed("18'-0\\\"");
    assert_eq!(
        titles(&wrong),
        ["Typed dimension does not match the drawing"]
    );
    assert_eq!(wrong[0].severity, Problem);
    for fine in [
        "20'-0\\\"",
        "20' 0 1/4\\\"",
        "<> VIF",
        "EQ",
        "18' +/-",
        "verify 18'",
        "7",
        "",
    ] {
        assert!(typed(fine).is_empty(), "{fine}");
    }
    assert_eq!(
        measure::typed_length("5400", MM).map(|x| x.round()),
        Some(213.)
    );
    // Metric drawings are often dimensioned in millimeters whatever the units.
    assert_eq!(measure::typed_length("5400", METERS), None);
    assert!(measure::typed_length("5.40", METERS).is_some());
    for text in ["16\" O.C.", "(2) 2x10", "5.4 cm typ", "3'-0\" door"] {
        assert_eq!(measure::typed_length(text, FEET), None, "{text}");
    }
    assert_eq!(measure::typed_length("12", MM), None);
    assert_eq!(measure::typed_length("12", FEET), None);
}

#[test]
fn undimensioned_floors_walls_and_rooms_are_listed_once() {
    let cut = CLEAN.find(r#""dimensions""#).unwrap()..CLEAN.find(r#""annotations""#).unwrap();
    let none = one(
        &[(&CLEAN[cut], "")],
        Review,
        Dimensions,
        "Floor has no dimensions",
    );
    assert_eq!(none.target, Target::Floor(c"L1".to_owned()));
    let short = (
        r#","b":{"x":240,"y":0},"offset""#,
        r#","b":{"x":90,"y":0},"offset""#,
    );
    // The room label prints its own size until that is turned off.
    assert_eq!(
        titles(&after(&[short])),
        ["2 of 4 exterior walls without dimensions"]
    );
    let plain = (
        r#""type":"living","#,
        r#""type":"living","labelOptions":{"dims":false},"#,
    );
    let half = after(&[short, plain]);
    assert_eq!(
        titles(&half),
        [
            "2 of 4 exterior walls without dimensions",
            "1 room without dimensions"
        ]
    );
    assert!(half[1].detail.contains("Studio"));
    assert!(
        matches!(&half[0].target, Target::Objects(group, ids) if *group == c"walls" && ids.len() == 2)
    );
    // A floor that is on no sheet is not part of the set.
    let unused = after(&[
        (
            r#""kind":"plan","levelId":"L1""#,
            r#""kind":"text","levelId":"L1""#,
        ),
        (
            r#","b":{"x":240,"y":0},"offset""#,
            r#","b":{"x":90,"y":0},"offset""#,
        ),
    ]);
    assert!(unused.is_empty());
}

#[test]
fn insulation_is_compared_for_the_same_assembly() {
    let note = |text: &str| after(&[("North Wall: R-21 batts in 2x6 studs", text)]);
    let found = note("NORTH WALLS: R-19 batts");
    assert_eq!(
        titles(&found),
        ["Different insulation values for North Wall"]
    );
    assert_eq!((found[0].severity, found[0].category), (Review, Insulation));
    assert!(
        found[0].detail.contains("R-21: Wall type North Wall")
            && found[0].detail.contains("R-19: ")
    );
    for fine in [
        "North Wall R-21 + R-5 rigid",
        "North Wall: RSI 3.7",
        "Existing north wall R-11",
        "North wall and attic: R-49",
        "North wall, R12' turnaround",
        "South Wall R-13",
        "North wall R-21a",
    ] {
        assert!(note(fine).is_empty(), "{fine}");
    }
    // Other places are compared with each other by the part they describe.
    let attic = [
        ("R-21 batts in 2x6 studs", "ok\\nAttic R-38 blown"),
        ("Vented soffit", "Attic: R-49"),
    ];
    let found = one(
        &attic,
        Review,
        Insulation,
        "Different insulation values for attic",
    );
    assert!(found.detail.contains("R-49: CAD detail Eave"));
    one(
        &[("RSI 3.70", "RSI 5.20")],
        Review,
        Insulation,
        "R-21 and RSI 5.2 are not the same",
    );
    assert_eq!(mismatched_pair("R-20 (RSI 3.52)"), None);
    assert_eq!(
        r_values("R-38, r 5, R1, OR 21, RSI 0.9")
            .iter()
            .map(|v| v.0.round())
            .collect::<Vec<_>>(),
        [38., 5., 5.]
    );
    let stale = r#""insulation":{"effective":3,"layerCheck":"old"},"name":"North Wall""#;
    one(
        &[(r#""name":"North Wall""#, stale)],
        Review,
        Insulation,
        "Insulation result is out of date",
    );
}

#[test]
fn materials_are_compared_for_the_same_assembly() {
    let note = |text: &str| after(&[("North Wall: R-21 batts in 2x6 studs", text)]);
    assert_eq!(
        titles(&note("North wall 2 x 4 studs")),
        ["Different stud sizes for North Wall"]
    );
    assert_eq!(
        titles(&note("North wall, plywood sheathing")),
        ["Different sheathing for North Wall"]
    );
    assert!(note("North wall, plywood or OSB sheathing").is_empty());
    let twin =
        r#""wallTypes":[{"id":"t0","name":"north wall","layers":[{"name":"CMU","thickness":8}]},"#;
    one(
        &[(r#""wallTypes":["#, twin)],
        Review,
        Materials,
        "Two wall types share a name but have different layers",
    );
    let finishes = r##""customMaterials":[{"id":"1","name":"Oak","color":"#111111"},{"id":"2","name":"oak","color":"#222222"}],"textures""##;
    one(
        &[(r#""textures""#, finishes)],
        Review,
        Materials,
        "Two materials share a name but look different",
    );
}

#[test]
fn open_redlines_and_missing_prices_are_summarized() {
    let found = one(
        &[(r#""status":"done""#, r#""status":"progress""#)],
        Review,
        Redlines,
        "1 redline not finished",
    );
    assert_eq!(found.target, Target::Redline(c"z1".to_owned()));
    let plan = json::Owned::from_bytes(CLEAN.as_bytes()).unwrap();
    let report = inspect(plan.view(), 7);
    assert_eq!(titles(&report.issues), ["7 materials without a price"]);
}

#[test]
fn keys_survive_edits_and_ignored_keys_are_bounded() {
    let first = one(
        &[("See 1/A2 for", "%crew% for")],
        Problem,
        Macros,
        "Macro %crew% was not filled in",
    );
    let moved = one(
        &[
            ("See 1/A2 for the eave", "Now %crew% builds this"),
            (r#""x":2,"y":15"#, r#""x":5,"y":12"#),
        ],
        Problem,
        Macros,
        "Macro %crew% was not filled in",
    );
    assert_eq!(first.key, moved.key);

    let mut plan = json::Owned::from_bytes(
        br#"{"ignoredChecks":["00000000000000ff","xyz",5,null,"+0000000000000ff",{"a":1}]}"#,
    )
    .unwrap();
    let keys = ignored_keys(plan.view());
    assert_eq!(keys, HashSet::from([255]));
    let more = with_key(keys, 9, true, |_| true).unwrap();
    store_keys(&mut plan.edit(), &more);
    assert_eq!(ignored_keys(plan.view()), HashSet::from([9, 255]));
    let mut less = with_key(more, 9, false, |_| true).unwrap();
    less.remove(&255);
    store_keys(&mut plan.edit(), &less);
    assert!(!plan.view().has(IGNORED));

    let full: HashSet<u64> = (0..IGNORED_LIMIT as u64).collect();
    assert_eq!(with_key(full.clone(), 5000, true, |_| true), None);
    let pruned = with_key(full, 5000, true, |k| k < 10).unwrap();
    assert_eq!(pruned.len(), 11);
}

#[test]
fn findings_are_capped() {
    let mut plan = json::Owned::from_bytes(br#"{"levels":[{"id":"L","name":"One"}]}"#).unwrap();
    let mut edit = plan.edit();
    let mut notes = edit.ensure_array(c"annotations");
    for i in 0..RULE_LIMIT + 50 {
        let mut note = notes.append_object();
        note.set_text(c"id", &cstring(&format!("n{i}")));
        note.set_text(c"kind", c"text");
        note.set_text(c"text", c"%nothing%");
    }
    let report = inspect(plan.view(), 0);
    assert!(report.limited && report.issues.len() == RULE_LIMIT);
}

/// Fixed parts of titles, which hold no words from the plan.
const STEMS: [&str; 28] = [
    "was not filled in",
    "Macro prints",
    "Title block has no",
    "Sheet has no",
    "Sheet number",
    "Detail number",
    "there is no such sheet",
    "Different insulation values",
    "are not the same",
    "Different stud sizes",
    "Different sheathing",
    "Different siding",
    "wall types share",
    "materials share",
    "past the print margin",
    "Runs off the paper",
    "outside the paper",
    "Picture is missing",
    "lost its picture",
    "Saved plan view",
    "Camera was deleted",
    "points to something",
    "belongs to an object",
    "has no rows",
    "Typed dimension",
    "exterior wall",
    "Floor has no dimensions",
    "without dimensions",
];

/// Print how many of each finding an imported plan gives, without any words
/// from the plan.
pub(crate) fn sample_counts(plan: PlanRef<'_>) {
    let start = std::time::Instant::now();
    let report = inspect(plan, 0);
    let mut counts = std::collections::BTreeMap::new();
    for issue in &report.issues {
        let stem = STEMS
            .iter()
            .find(|s| issue.title.contains(*s))
            .unwrap_or(&"other");
        *counts
            .entry((issue.severity, issue.category, *stem))
            .or_insert(0) += 1;
    }
    eprintln!(
        "  check: {counts:?}, limited {}, {} ms",
        report.limited,
        start.elapsed().as_millis()
    );
}

#[test]
fn macros_in_section_notes_are_filled_in_or_reported() {
    let note = "in north walls";
    // Section notes use the text macros of the plan, plain and live.
    assert!(after(&[(note, "%crew% %date%")]).is_empty());
    let live = r#""name":"kind","live":true,"value":"view == \"plan\" ? missing(1) : view"},{"name":"crew""#;
    let live = live.replace("missing(1)", "wall.type");
    assert!(after(&[(r#""name":"crew""#, &live), (note, "%kind%")]).is_empty());
    let found = one(
        &[(note, "%crew% and %nobody%")],
        Problem,
        Macros,
        "Macro %nobody% was not filled in",
    );
    assert!(found.detail.contains("no macro with this name"));
    // A live macro that needs an object has none to describe here.
    let object = r#""name":"wide","live":true,"value":"width"},{"name":"crew""#;
    let found = after(&[(r#""name":"crew""#, object), (note, "%wide%")]);
    assert_eq!(found.len(), 1);
    assert!(found[0].title.starts_with("Macro prints"), "{}", found[0].title);
}
