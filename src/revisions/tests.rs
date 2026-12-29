use super::{
    changes::{compare, Change, Place, Report, KINDS},
    words::{self, Version},
};
use crate::compare::Mark;
use crate::*;
use std::fmt::Write;

fn plan(text: &str) -> json::Owned {
    json::Owned::from_bytes(text.as_bytes()).unwrap()
}

fn report(a: PlanRef<'_>, b: PlanRef<'_>) -> Report {
    let library = json::Owned::empty_object();
    let versions = [a, b].map(|p| Version::new(library.view(), p, false));
    compare(&versions[0], &versions[1], LengthFormat::of(b), false)
}

fn lines(r: &Report) -> Vec<String> {
    let place = |c: &Change| match c.place {
        Place::Project => String::new(),
        Place::Floor(i) => format!(" on {}", r.floors[i].name),
        Place::Sheet(i) => format!(" on {}", r.sheets[i].name),
    };
    r.changes
        .iter()
        .map(|c| format!("{:?} {}: {}{}", c.mark, c.name, c.words, place(c)))
        .collect()
}

fn changed(a: &str, b: &str) -> Vec<String> {
    lines(&report(plan(a).view(), plan(b).view()))
}

#[test]
fn a_definition_is_only_listed_when_it_changes() {
    let house = |types: &str| edit(HOUSE, "{", &format!(r#"{{"wallTypes":[{types}],"#));
    let (a, b) = (
        r#"{"id":"t","name":"Stud","thickness":4}"#,
        r#"{"id":"t","name":"Stud","thickness":6}"#,
    );
    assert_eq!(changed(HOUSE, &house(a)), [""; 0]);
    assert_eq!(
        changed(&house(a), &house(b)),
        ["Changed Wall type Stud: thickness 4\" to 6\""]
    );
}

const HOUSE: &str = r#"{"levels":[{"id":"L","name":"First","kind":"floor","elevation":0}],
"walls":[{"id":"w1","levelId":"L","a":{"x":0,"y":0},"b":{"x":240,"y":0},"height":96,"thickness":6},
{"id":"w2","levelId":"L","a":{"x":240,"y":0},"b":{"x":240,"y":120},"height":96,"thickness":6},
{"id":"w3","levelId":"L","a":{"x":240,"y":120},"b":{"x":0,"y":120},"height":96,"thickness":6},
{"id":"w4","levelId":"L","a":{"x":0,"y":120},"b":{"x":0,"y":0},"height":96,"thickness":6}],
"openings":[{"id":"o1","wallId":"w1","kind":"window","offset":100,"width":36,"height":48,"sill":36}],
"objects":[{"id":"b","levelId":"L","name":"Table","x":100,"y":60,"rotation":0,"width":48,"depth":30}],
"annotations":[{"id":"n","levelId":"L","kind":"text","at":{"x":20,"y":20},"text":"Slope to drain"}],
"settings":{"grade":-12}}"#;

fn edit(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1)
}

#[test]
fn changes_are_said_in_plain_words() {
    assert!(changed(HOUSE, HOUSE).is_empty());
    let b = edit(
        HOUSE,
        r#""width":36,"height":48"#,
        r#""width":48,"height":48"#,
    );
    let b = edit(
        &b,
        r#""x":100,"y":60,"rotation":0"#,
        r#""x":124,"y":60,"rotation":1.5707963"#,
    );
    let b = edit(&b, "Slope to drain", "Slope to floor drain");
    let b = edit(&b, r#""grade":-12"#, r#""grade":-18"#);
    let found = changed(HOUSE, &b);
    assert_eq!(
        found,
        [
            "Changed Window W1: width 3' 0\" to 4' 0\" on First",
            "Changed Table: moved 2' 0\"; turned 90 degrees on First",
            "Changed Note \"Slope to floor drain\": text \"Slope to drain\" to \"Slope to floor drain\" on First",
            "Changed Grade: -1' 0\" to -1' 6\"",
        ]
    );
}

#[test]
fn rounding_order_view_state_and_defaults_are_not_changes() {
    let b = edit(
        HOUSE,
        r#""x":240,"y":0},"height":96"#,
        r#""x":240.01,"y":0},"height":96.004"#,
    );
    let b = edit(
        &b,
        r#""settings":{"#,
        r#""activeLayerSet":"x","redlines":{"hide":true},"settings":{"textMacros":[],"recent":[1],"#,
    );
    let b = edit(
        &b,
        r#""thickness":6"#,
        r#""thickness":6,"name":"","locked":true,"_x":1,"castsShadows":true"#,
    );
    let b = edit(&b, r#""elevation":0"#, r#""elevation":12"#);
    assert_eq!(changed(HOUSE, &b), [""; 0]);
    // The same walls in another order, one drawn from its other end.
    let w3 = r#"{"id":"w3","levelId":"L","a":{"x":240,"y":120},"b":{"x":0,"y":120},"height":96,"thickness":6},"#;
    let c = edit(HOUSE, w3, "");
    let c = edit(
        &c,
        r#""walls":["#,
        r#""walls":[{"id":"w3","levelId":"L","b":{"x":240,"y":120},"a":{"x":0,"y":120},"height":96,"thickness":6},"#,
    );
    assert_eq!(changed(HOUSE, &c), [""; 0]);
}

#[test]
fn an_opening_follows_its_wall() {
    // The wall grows at its start, so the offset changes but the window stays.
    let b = edit(
        HOUSE,
        r#""a":{"x":0,"y":0},"b":{"x":240,"y":0}"#,
        r#""a":{"x":-24,"y":0},"b":{"x":240,"y":0}"#,
    );
    let b = edit(&b, r#""offset":100"#, r#""offset":124"#);
    assert_eq!(
        changed(HOUSE, &b),
        ["Changed Wall: length 20' 0\" to 22' 0\" on First"]
    );
    // The whole wall moves with its window.
    let b = edit(
        HOUSE,
        r#""a":{"x":0,"y":0},"b":{"x":240,"y":0}"#,
        r#""a":{"x":0,"y":-12},"b":{"x":240,"y":-12}"#,
    );
    assert_eq!(changed(HOUSE, &b), ["Changed Wall: moved 1' 0\" on First"]);
    let b = edit(HOUSE, r#""offset":100"#, r#""offset":112"#);
    assert_eq!(
        changed(HOUSE, &b),
        ["Changed Window W1: moved 1' 0\" along the wall on First"]
    );
}

fn renamed(text: &str) -> String {
    ["w1", "w2", "w3", "w4", "o1", "b", "n", "L"]
        .iter()
        .fold(text.to_owned(), |t, id| {
            t.replace(&format!("\"{id}\":{{"), "\u{1}")
                .replace(&format!(":\"{id}\""), &format!(":\"new-{id}\""))
                .replace('\u{1}', &format!("\"{id}\":{{"))
        })
}

#[test]
fn items_with_new_ids_pair_by_shape() {
    let b = renamed(HOUSE);
    assert!(b.contains("new-w1") && b.contains("new-L"));
    let r = report(plan(HOUSE).view(), plan(&b).view());
    assert_eq!(lines(&r), [""; 0]);
    assert!(!r.unrelated);
    // A longer wall, a wider window and a moved note still pair.
    let b = edit(
        &b,
        r#""b":{"x":240,"y":120},"height""#,
        r#""b":{"x":240,"y":168},"height""#,
    );
    let b = edit(&b, r#""width":36"#, r#""width":40"#);
    let b = edit(&b, r#""at":{"x":20,"y":20}"#, r#""at":{"x":150,"y":90}"#);
    let r = report(plan(HOUSE).view(), plan(&b).view());
    let found = lines(&r);
    assert!(
        found.contains(&"Changed Wall: length 10' 0\" to 14' 0\" on First".to_owned()),
        "{found:?}"
    );
    assert!(
        found.contains(&"Changed Window W1: width 3' 0\" to 3' 4\" on First".to_owned()),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|l| l.starts_with("Changed Note") && l.contains("moved 12'")),
        "{found:?}"
    );
    assert_eq!(r.by_shape, r.changes.len());
}

#[test]
fn unclear_matches_become_a_deletion_and_an_addition() {
    let chair = |id: &str, x: f64| {
        format!(
            r#"{{"id":"{id}","levelId":"L","name":"Chair","x":{x},"y":0,"width":20,"depth":20}}"#
        )
    };
    let house = |rows: &[String]| {
        format!(
            r#"{{"levels":[{{"id":"L","name":"First"}}],"objects":[{}]}}"#,
            rows.join(",")
        )
    };
    // Two chairs are equally near to where the old one stood.
    let a = house(&[chair("a", 100.)]);
    let b = house(&[chair("b", 96.), chair("c", 104.)]);
    let r = report(plan(&a).view(), plan(&b).view());
    let marks: Vec<_> = r.changes.iter().map(|c| c.mark).collect();
    assert_eq!(marks, [Mark::Added, Mark::Added, Mark::Removed]);
    // One chair nearby is the same chair.
    let r = report(plan(&a).view(), plan(&house(&[chair("b", 104.)])).view());
    assert_eq!(lines(&r), ["Changed Chair: moved 4\" on First"]);
}

#[test]
fn shared_ids_in_unrelated_drawings_do_not_pair() {
    let house = |at: f64| {
        let mut rows = String::new();
        for i in 0..8 {
            let x = at + f64::from(i) * 300.;
            let _ = write!(
                rows,
                r#"{}{{"id":"w{i}","levelId":"L","a":{{"x":{x},"y":{at}}},"b":{{"x":{},"y":{at}}},"thickness":6}}"#,
                if i > 0 { "," } else { "" },
                x + 100. + at / 50.
            );
        }
        format!(r#"{{"levels":[{{"id":"L","name":"First"}}],"walls":[{rows}]}}"#)
    };
    let r = report(plan(&house(0.)).view(), plan(&house(5000.)).view());
    assert!(r.unrelated);
    assert_eq!(r.changes.len(), 16);
    // The project ID settles it: this plan was moved as a whole.
    let tag = |text: String| edit(&text, "{", r#"{"ifcProjectId":"p","#);
    let r = report(
        plan(&tag(house(0.))).view(),
        plan(&tag(house(5000.))).view(),
    );
    assert!(!r.unrelated && r.changes.iter().all(|c| c.mark == Mark::Changed));
}

#[test]
fn sheets_and_title_blocks_are_compared() {
    let a = r#"{"levels":[{"id":"L","name":"First"}],"layout":{"titleBlock":{"client":"One"},"sheets":[
{"id":"s","number":"A1","name":"Plans","items":[{"id":"i","kind":"text","text":"Verify","x":1,"y":1,"w":2,"h":1},{"id":"v","kind":"plan","levelId":"L","scale":"1/4","x":5,"y":5,"w":8,"h":8}]},
{"id":"t","number":"A2","name":"Details","items":[{"id":"j","kind":"text","text":"Old"}]}]}}"#;
    let b = edit(a, r#""x":1,"y":1"#, r#""x":2,"y":1"#);
    let b = edit(&b, "One", "Two");
    let b = edit(&b, r#""scale":"1/4""#, r#""scale":"1/8""#);
    let b = edit(
        &b,
        r#""id":"t","number":"A2","name":"Details""#,
        r#""id":"q","number":"A9","name":"Sections""#,
    );
    let r = report(plan(a).view(), plan(&b).view());
    let found = lines(&r);
    assert_eq!(found.len(), 5, "{found:?}");
    for line in [
        "Changed Text \"Verify\": moved 1\" on A1 Plans",
        "Added A9 Sections: added with 1 item on A9 Sections",
        "Removed A2 Details: removed with 1 item on A2 Details",
        "Changed Title block: client \"One\" to \"Two\"",
    ] {
        assert!(found.contains(&line.to_owned()), "{line} {found:?}");
    }
    assert!(
        found
            .iter()
            .any(|l| l.contains("Plan View") && l.contains("scale")),
        "{found:?}"
    );
}

#[test]
fn a_new_page_counts_its_items_and_page_lists_are_bounded() {
    let sheet = |n: usize| {
        let items: Vec<_> = (0..n).map(|i| format!(r#"{{"id":"i{i}"}}"#)).collect();
        format!(r#"{{"id":"s","name":"New","items":[{}]}}"#, items.join(","))
    };
    let a = r#"{"levels":[{"id":"L","name":"First"}],"layout":{"sheets":[]}}"#;
    let b = edit(a, r#""sheets":["#, &format!(r#""sheets":[{}"#, sheet(11)));
    assert_eq!(changed(a, &b), ["Added New: added with 11 items on New"]);
    let many: Vec<_> = (0..5000).map(|i| format!(r#"{{"id":"s{i}"}}"#)).collect();
    let b = edit(a, r#""sheets":["#, &format!(r#""sheets":[{}"#, many.join(",")));
    let r = report(plan(a).view(), plan(&b).view());
    assert_eq!(r.sheets.len(), 2048);
}

#[test]
fn a_new_floor_and_generated_framing_are_single_rows() {
    let b = edit(
        HOUSE,
        r#""levels":["#,
        r#""levels":[{"id":"M","name":"Second"},"#,
    );
    let b = edit(
        &b,
        r#""objects":["#,
        r#""objects":[{"id":"x","levelId":"M","x":0,"y":0,"width":10,"depth":10},"#,
    );
    let studs: Vec<_> = (0..40)
        .map(|i| {
            format!(r#"{{"id":"s{i}","levelId":"L","role":"stud","g":[{i},0,0,{i},0,96,1.5,5.5]}}"#)
        })
        .collect();
    let b = edit(
        &b,
        r#""settings""#,
        &format!(r#""framingMembers":[{}],"settings""#, studs.join(",")),
    );
    let found = changed(HOUSE, &b);
    assert_eq!(
        found,
        [
            "Added Second: added with 1 item on Second",
            "Added Framing: 40 framing members added on First"
        ]
    );
}

#[test]
fn finishes_and_layers_are_listed_under_their_item() {
    let extra = |finish: &str, layer: &str| {
        edit(
            HOUSE,
            r#""settings""#,
            &format!(
                r#""customMaterials":[{{"id":"m1","name":"Brick"}},{{"id":"m2","name":"Stone"}}],"userLayers":[{{"id":"u1","name":"Existing"}},{{"id":"u2","name":"New work"}}],
"materials":{{"w1:exterior":"{finish}"}},"objectLayers":{{"wall:w1":"user:{layer}"}},"settings""#
            ),
        )
    };
    let found = changed(&extra("m1", "u1"), &extra("m2", "u2"));
    assert_eq!(
        found,
        ["Changed Wall: exterior material Brick to Stone; layer Existing to New work on First"]
    );
}

#[test]
fn damaged_and_huge_input_stays_bounded() {
    let odd = r#"{"levels":[{"id":"L"},{"id":"L"},{}],"walls":[{"id":"w"},{"id":"w"},5,null],"openings":[{"id":"o","wallId":"none"}],"stairs":[{"id":"s"}],"roofPlanes":[{"id":"r","up":3}],"cadShapes":[{"id":"c","pts":[]}],"cameras":[{"id":"k"}],"layout":{"sheets":[{"id":"p"},3]},"settings":[],"terrain":7,"foundation":[]}"#;
    let _ = changed(odd, HOUSE);
    let _ = changed(HOUSE, odd);
    assert_eq!(changed(odd, odd), [""; 0]);
    let mut many = String::new();
    for i in 0..7000 {
        let _ = write!(
            many,
            r#"{}{{"id":"t{i}","name":"Type {i}"}}"#,
            if i > 0 { "," } else { "" }
        );
    }
    let r = report(
        plan("{}").view(),
        plan(&format!(r#"{{"planSchedules":[{many}]}}"#)).view(),
    );
    assert_eq!(r.changes.len(), 1);
    assert!(KINDS.iter().all(|k| !k.is_empty()));
    assert_eq!(words::clip("a  b\nc", 10), "a b c");
    assert_eq!(words::clip("abcdefgh", 6), "abc...");
}

#[test]
fn units_choose_how_lengths_read() {
    let b = edit(HOUSE, r#""width":36"#, r#""width":48"#);
    let metric = |t: &str| edit(t, "{", r#"{"units":"metric","#);
    let found = changed(&metric(HOUSE), &metric(&b));
    assert_eq!(found.len(), 1);
    assert!(
        found[0].contains("914") && found[0].contains("1219"),
        "{found:?}"
    );
}

/// A house with one more list in front of its settings.
fn with(list: &str) -> String {
    edit(HOUSE, r#""settings""#, &format!(r#"{list},"settings""#))
}

#[test]
fn roof_planes_are_found_where_they_are() {
    let roof = |x: f64, up: f64| {
        with(&format!(
            r#""roofPlanes":[{{"id":"r","levelId":"L","baseA":{{"x":{x},"y":0}},"baseB":{{"x":240,"y":0}},"up":{{"x":0,"y":{up}}},"pitch":6,"outline":[{{"x":{x},"y":0}},{{"x":240,"y":0}},{{"x":240,"y":60}},{{"x":{x},"y":60}}]}}]"#
        ))
    };
    let r = report(plan(&roof(0., 1.)).view(), plan(&roof(-24., 1.)).view());
    assert_eq!(lines(&r).len(), 1, "{:?}", lines(&r));
    let (lo, hi) = r.changes[0].boxes[1].unwrap();
    assert_eq!([lo.x, lo.y, hi.x, hi.y], [-24., 0., 240., 60.]);
    // The same outline with its slope the other way.
    let found = changed(&roof(0., 1.), &roof(0., -1.));
    assert_eq!(found, ["Changed Roof plane: slope turned 180 degrees on First"]);
}

#[test]
fn turned_items_with_the_same_outline_are_changes() {
    let stairs = |turn: f64| {
        with(&format!(
            r#""stairs":[{{"id":"s","levelId":"L","type":"landing","x":60,"y":60,"rotation":{turn},"width":48,"length":48,"depth":48,"rise":7}}]"#
        ))
    };
    let half = std::f64::consts::PI;
    let found = changed(&stairs(0.), &stairs(half));
    assert_eq!(found, ["Changed Stairs: turned 180 degrees on First"]);
    let picture = |turn: f64| {
        with(&format!(
            r#""cadImports":[{{"id":"c","levelId":"L","name":"Survey","x":5,"y":5,"rotation":{turn}}}]"#
        ))
    };
    let found = changed(&picture(0.), &picture(half / 2.));
    assert_eq!(
        found,
        ["Changed Imported drawing Survey: turned 90 degrees on First"]
    );
}

#[test]
fn cameras_and_sections_keep_their_direction() {
    let camera = |a: i32, b: i32| {
        with(&format!(
            r#""cameras":[{{"id":"k","levelId":"L","name":"Hall","position":{{"x":{a},"y":60,"z":5}},"target":{{"x":{b},"y":60,"z":5}}}}]"#
        ))
    };
    assert_eq!(
        changed(&camera(0, 100), &camera(100, 0)),
        ["Changed Camera Hall: view direction reversed on First"]
    );
    let moved = changed(&camera(0, 100), &camera(24, 100));
    assert_eq!(moved, ["Changed Camera Hall: camera moved 2' 0\" on First"]);
    let section = |look: i32, back: i32, height: i32| {
        with(&format!(
            r#""cameras":[{{"id":"k","levelId":"L","name":"A","section":{{"a":{{"x":0,"y":0}},"b":{{"x":90,"y":0}},"look":{look},"backClip":{back}}},"fov":{height},"clip":{{"constant":{height}}},"position":{{"x":0,"y":{height},"z":0}},"target":{{"x":0,"y":{height},"z":9}}}}]"#
        ))
    };
    let base = section(1, 48, 100);
    // A fitted section follows the height of the house by itself.
    assert_eq!(changed(&base, &section(1, 48, 120)), [""; 0]);
    assert_eq!(
        changed(&base, &section(-1, 48, 100)),
        ["Changed Camera A: view direction reversed on First"]
    );
    assert_eq!(
        changed(&base, &section(1, 60, 100)),
        ["Changed Camera A: view depth 4' 0\" to 5' 0\" on First"]
    );
}

#[test]
fn points_inside_a_dimension_are_compared() {
    let line = |mid: &str| {
        with(&format!(
            r#""dimensions":[{{"id":"d","levelId":"L","a":{{"x":0,"y":0}},"b":{{"x":240,"y":0}},"offset":24,"mid":[{mid}]}}]"#
        ))
    };
    let one = line(r#"{"x":90,"y":0}"#);
    assert_eq!(
        changed(&one, &line(r#"{"x":90,"y":0},{"x":120,"y":0}"#)),
        ["Changed Dimension: middle points 1 to 2 on First"]
    );
    assert_eq!(
        changed(&one, &line(r#"{"x":96,"y":0}"#)),
        ["Changed Dimension: middle points moved on First"]
    );
}

#[test]
fn wires_follow_their_devices() {
    let wire = |id: &str, to: &str| {
        with(&format!(
            r#""wires":[{{"id":"{id}","levelId":"L","from":"b","to":"{to}"}}]"#
        ))
    };
    let lamp = r#""objects":[{"id":"lamp","levelId":"L","name":"Lamp","x":10,"y":10,"width":6,"depth":6},"#;
    let house = |text: String| edit(&text, r#""objects":["#, lamp);
    let a = house(wire("x", "lamp"));
    // The same wire from another import.
    assert_eq!(changed(&a, &house(wire("y", "lamp"))), [""; 0]);
    let moved = edit(&a, r#""x":10,"y":10"#, r#""x":22,"y":10"#);
    assert_eq!(
        changed(&a, &moved),
        ["Changed Lamp: moved 1' 0\" on First"]
    );
}

#[test]
fn assemblies_read_plainly_and_internal_fields_stay_out() {
    let types = |r: i32| {
        format!(
            r#""wallTypes":[{{"id":"t","name":"Stud wall","layers":[{{"id":"l","name":"Batt","r":{r}}}]}}],"assemblies":[{{"id":"w","kind":"wall","typeId":"t","mark":"W1"}},{{"id":"f","kind":"floor","name":"Joists","layers":[{{"id":"m","thickness":{r}}}]}}]"#
        )
    };
    let a = with(&types(13));
    let b = with(&types(19));
    let b = edit(&b, r#""mark":"W1""#, r#""mark":"W2""#);
    let b = edit(&b, r#""elevation":0"#, r#""elevation":0,"assemblyId":"f""#);
    assert_eq!(
        changed(&a, &b),
        [
            "Changed First: floor assembly set to Joists on First",
            "Changed Wall type Stud wall: layers changed",
            "Changed Wall assembly Stud wall: mark W1 to W2",
            "Changed Floor assembly Joists: layers changed",
        ]
    );
    let page = r#""layout":{"sheets":[{"id":"s","number":"A1","name":"Plans","items":[{"id":"i","kind":"text","text":"Verify"}]}]}"#;
    let a = with(page);
    let mark = r#""set":{"role":"plan:L","print":"0123456789abcdef"},"#;
    let b = edit(&a, r#""number":"A1""#, &format!(r#"{mark}"number":"A1""#));
    let b = edit(&b, r#""kind":"text","text":"Verify""#, &format!(r#"{mark}"kind":"text","text":"Verify""#));
    let b = edit(&b, r#""layout":{"#, r#""layout":{"sheetSet":{"seen":["x"]},"#);
    let b = edit(
        &b,
        "{",
        r#"{"renovation":{"view":"combined"},"renovationBase":{"data":"zzz"},"ignoredChecks":["0123456789abcdef"],"officeStandards":{"links":[{"key":"t"}]},"redlines":{"files":[]},"#,
    );
    assert_eq!(changed(&a, &b), [""; 0]);
    let b = edit(
        &a,
        r#""grade":-12"#,
        r#""grade":-12,"viewLabels":{"plan":{"walls":{"on":true,"text":"x"}}}"#,
    );
    assert_eq!(changed(&a, &b), ["Changed Object labels by view: changed"]);
}

#[test]
fn a_different_house_is_flagged_even_if_some_walls_are_near() {
    // Every wall of the second house is close enough to pair, none is equal.
    let house = |id: &str, off: f64| {
        let rows: Vec<_> = (0..12)
            .map(|i| {
                let y = f64::from(i) * 60. + off * f64::from(i % 3);
                format!(
                    r#"{{"id":"{id}{i}","levelId":"L","a":{{"x":{off},"y":{y}}},"b":{{"x":{},"y":{y}}},"thickness":6}}"#,
                    200. - off
                )
            })
            .collect();
        format!(
            r#"{{"levels":[{{"id":"L","name":"First"}}],"walls":[{}]}}"#,
            rows.join(",")
        )
    };
    let a = plan(&house("a", 0.));
    assert!(report(a.view(), plan(&house("b", 5.)).view()).unrelated);
    assert!(!report(a.view(), plan(&house("b", 0.)).view()).unrelated);
    assert!(!report(a.view(), plan(&house("a", 5.)).view()).unrelated);
}

#[test]
fn counts_include_changes_that_are_not_listed() {
    let rows: Vec<_> = (0..6000)
        .map(|i| format!(r#"{{"id":"m{i}","name":"Plan {i}","kind":"floor"}}"#))
        .collect();
    let a = plan(&format!(r#"{{"assemblies":[{}]}}"#, rows.join(",")));
    let b = plan(&format!(
        r#"{{"assemblies":[{}]}}"#,
        rows.join(",").replace("\"Plan ", "\"New ")
    ));
    let line = super::summary(&report(a.view(), b.view()));
    assert_eq!(
        line,
        "6000 differences: 0 added, 6000 changed, 0 removed. The list shows the first 5000."
    );
}

/// Give every placed item a new ID, as a second import of a plan does.
fn imported_again(text: PlanRef<'_>) -> json::Owned {
    let mut out = text.duplicate().unwrap();
    let mut root = out.edit();
    for group in [
        c"levels",
        c"walls",
        c"openings",
        c"objects",
        c"roomTags",
        c"cadShapes",
        c"annotations",
        c"dimensions",
        c"roofPlanes",
        c"stairs",
        c"beams",
        c"slabs",
        c"framingMembers",
    ] {
        let mut rows = root.field(group);
        for (i, id) in rows
            .view()
            .children()
            .map(|r| r.id().to_owned())
            .collect::<Vec<_>>()
            .iter()
            .enumerate()
        {
            let new = |id: &std::ffi::CStr| {
                super::changes::cstring(&format!("again-{}", words::string(id)))
            };
            let mut row = rows.at(i as i32);
            row.set_text(c"id", &new(id));
            for key in [c"levelId", c"wallId", c"planeId"] {
                let old = row.view().text(key).to_owned();
                if !old.is_empty() {
                    row.set_text(key, &new(&old));
                }
            }
        }
    }
    out
}

/// Opt-in check on real drawings. It prints counts and times only.
#[test]
fn revision_samples() {
    let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
        return;
    };
    let library = json::Owned::from_bytes(include_bytes!("../../native/library.json")).unwrap();
    let mut models: Vec<json::Owned> = vec![];
    let start = std::time::Instant::now();
    for file in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let file = file.path();
        if file.extension().is_none_or(|e| e != "caproj") || start.elapsed().as_secs() > 40 {
            continue;
        }
        let Ok(mut archive) = crate::project_import::archive::Archive::open(&file) else {
            continue;
        };
        for i in 0..archive.entries.len() {
            if archive.entries[i].extension() == "plan" && models.len() < 8 {
                let model = archive
                    .read(i)
                    .ok()
                    .and_then(|d| sample_model(&d, library.view()));
                models.extend(model);
            }
        }
    }
    let run = |a: PlanRef<'_>, b: PlanRef<'_>| {
        let start = std::time::Instant::now();
        let versions = [a, b].map(|p| Version::new(library.view(), p, false));
        let r = compare(&versions[0], &versions[1], LengthFormat::of(b), false);
        (r, start.elapsed().as_millis())
    };
    let items = |p: PlanRef<'_>| -> i32 {
        p.children()
            .filter(|l| l.kind() == ARRAY)
            .map(PlanRef::count)
            .sum()
    };
    for (i, model) in models.iter().enumerate() {
        let (same, ms) = run(model.view(), model.view());
        assert!(same.changes.is_empty());
        let again = imported_again(model.view());
        let (r, ms2) = run(model.view(), again.view());
        let single = r.changes.iter().filter(|c| c.mark != Mark::Changed).count() + r.hidden;
        eprintln!(
            "Sample {i}: {} items, self {ms} ms, new IDs {ms2} ms: {} differences, {single} unpaired",
            items(model.view()),
            r.changes.len() + r.hidden
        );
        assert!(!r.unrelated);
        if let Some(other) = models.get(i + 1) {
            let (r, ms) = run(model.view(), other.view());
            eprintln!(
                "  to the next: {ms} ms, {} differences, unrelated {}",
                r.changes.len() + r.hidden,
                r.unrelated
            );
        }
    }
}
