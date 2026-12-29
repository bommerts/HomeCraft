use super::model::*;
use super::output::*;
use crate::*;
use std::ffi::CStr;

const PLAN: &str = r#"{
 "levels":[
  {"id":"B","name":"Basement","kind":"basement","elevation":-108,"height":96,"floorThickness":4},
  {"id":"L1","name":"Main","kind":"floor","elevation":0,"height":96,"floorThickness":12,"assemblyId":"a1_f_1"},
  {"id":"L2","name":"Upper","kind":"floor","elevation":108,"height":96,"floorThickness":12,"roofAssemblyId":"a1_r_1"}],
 "settings":{"exteriorWallType":"T","exteriorWallThickness":6},
 "walls":[{"id":"w1","levelId":"L1","typeId":"T","thickness":6,"height":96}],
 "roofPlanes":[
  {"id":"p1","levelId":"L2","pitch":0,"thickness":8,"rafterDepth":5.5,"framing":"rafters","material":"old"},
  {"id":"p2","levelId":"L2","pitch":0,"thickness":8,"dormerId":"d"}],
 "wallTypes":[{"id":"T","name":"Exterior","use":"exterior","main":1,"layers":[
   {"name":"Siding","material":"siding","thickness":0.5,"role":"cladding"},
   {"name":"2x6 studs","material":"lumber-spf","thickness":5.5,"role":"framing","stud":"2x6","spacing":16,"insulation":true,"r":20,"code":"X9","note":"Full depth batts"},
   {"name":"Vapor barrier","material":"plastic","thickness":0,"role":"standard"}]}],
 "annotations":[{"id":"n","kind":"text","text":"Wall %assembly.a1_w_1.mark%"}],
 "assemblies":[
  {"id":"a1_w_1","kind":"wall","mark":"W1","typeId":"T","description":"Typical wall"},
  {"id":"a1_f_1","kind":"floor","mark":"F1","name":"Joist floor","layers":[
    {"id":"la","name":"Oak","material":"floor-oak","thickness":0.75,"role":"cladding"},
    {"id":"lb","name":"Plywood deck","material":"plywood","thickness":0.75,"role":"standard"},
    {"id":"lc","name":"2x10 joists","material":"lumber-spf","thickness":9.25,"role":"framing","stud":"2x10","spacing":12,"insulation":true},
    {"id":"ld","name":"Drywall","material":"drywall","thickness":0.5,"role":"standard"}]},
  {"id":"a1_r_1","kind":"roof","mark":"R1","name":"Rafter roof","layers":[
    {"id":"le","name":"Shingles","material":"shingle-black","thickness":0.25,"role":"cladding"},
    {"id":"lf","name":"Foam","material":"insulation","thickness":2,"role":"standard","r":13,"unitCost":2.5},
    {"id":"lg","name":"2x8 rafters","material":"lumber-spf","thickness":7.25,"role":"framing","stud":"2x8","spacing":16}]}]
}"#;

fn sample() -> json::Owned {
    let mut plan = json::Owned::from_bytes(PLAN.as_bytes()).unwrap();
    clean(plan.edit());
    plan
}

fn token(plan: &json::Owned, name: &str) -> Option<String> {
    token_text(plan.view(), name.as_bytes())
}

#[test]
fn damaged_lists_are_repaired_and_plans_without_assemblies_stay_the_same() {
    let mut old = json::Owned::from_bytes(br#"{"wallTypes":[{"id":"T","layers":[{"name":"A"}]}]}"#).unwrap();
    let stamp = old.view().stamp(0);
    clean(old.edit());
    assert_eq!(old.view().stamp(0), stamp);

    for bad in ["4", "[]", "{}", r#"[1,{"kind":"wall"},{"id":"a%b","kind":"wall"},{"id":"x","kind":"tent"}]"#] {
        let mut plan = json::Owned::from_bytes(format!(r#"{{"assemblies":{bad}}}"#).as_bytes()).unwrap();
        clean(plan.edit());
        assert!(!plan.view().has(c"assemblies"), "{bad}");
    }

    let long = "m".repeat(300);
    let source = format!(
        r#"{{"assemblies":[
          {{"id":"r","kind":"roof","mark":"R1","layers":"none"}},
          {{"id":"f","kind":"floor","mark":"{long}","typeId":"T","layers":[0,{{"id":"l","thickness":-4,"role":"beam","stud":"2x4","r":-2,"unitCost":1e99,"costUnit":"ton"}},{{"id":"l","role":"framing"}}]}},
          {{"id":"f","kind":"floor"}},
          {{"id":"w","kind":"wall","typeId":"T","layers":[]}}]}}"#
    );
    let mut plan = json::Owned::from_bytes(source.as_bytes()).unwrap();
    clean(plan.edit());
    let rows = plan.view().field(c"assemblies");
    // Walls, floors, then roofs.
    let ids: Vec<_> = rows.children().map(|r| r.id()).collect();
    assert_eq!(ids, [c"w", c"f", c"r"]);
    assert!(!rows.at(0).has(c"layers") && !rows.at(1).has(c"typeId"));
    assert_eq!(rows.at(1).text(c"mark").to_bytes().len(), 24);
    let layers = rows.at(1).field(c"layers");
    assert_eq!(layers.count(), 2);
    assert_ne!(layers.at(0).id(), layers.at(1).id());
    assert_eq!(layers.at(0).num(c"thickness"), 0.5);
    for key in [c"r", c"unitCost", c"costUnit", c"stud"] {
        assert!(!layers.at(0).has(key));
    }
    assert_eq!(layers.at(1).num(c"spacing"), 16.);
    let stamp = plan.view().stamp(0);
    clean(plan.edit());
    assert_eq!(plan.view().stamp(0), stamp);
}

#[test]
fn renumbering_and_reordering_keep_every_reference() {
    let mut plan = sample();
    assert_eq!(token(&plan, "assembly.a1_w_1").as_deref(), Some("W1"));
    assert_eq!(token(&plan, "assembly.a1_f_1.mark").as_deref(), Some("F1"));
    let mut draft = Draft::read(plan.view());
    let mut second = draft.row(0).duplicate().unwrap();
    second.edit().set_text(c"id", c"a2_w_2");
    second.edit().set_text(c"mark", c"W2");
    draft.rows.edit().insert_owned(0, second);
    draft.renumber(AssemblyKind::Wall, "EW-", 5).unwrap();
    assert_eq!(draft.apply(plan.edit()), Ok(true));
    assert_eq!(token(&plan, "assembly.a2_w_2.mark").as_deref(), Some("EW-5"));
    assert_eq!(token(&plan, "assembly.a1_w_1.mark").as_deref(), Some("EW-6"));
    assert_eq!(plan.view().field(c"levels").at(1).text(c"assemblyId"), c"a1_f_1");
    // Another kind already has this mark, so nothing is renumbered.
    let stamp = draft.rows.view().stamp(0);
    assert!(draft.renumber(AssemblyKind::Wall, "f", 1).unwrap_err().contains("already used"));
    assert_eq!(draft.rows.view().stamp(0), stamp);
    assert_eq!(draft.next_mark(AssemblyKind::Floor), "F2");
}

#[test]
fn text_fields_follow_ids_and_reference_codes() {
    let plan = sample();
    let show = |name: &str| token(&plan, name);
    assert_eq!(show("assembly.a1_w_1.name").as_deref(), Some("Exterior"));
    assert_eq!(show("assembly.a1_w_1.thickness").as_deref(), Some("6\""));
    assert_eq!(show("assembly.a1_f_1.layers").unwrap().lines().count(), 4);
    assert_eq!(show("assembly.a1_r_1.lf").as_deref(), Some("Foam"));
    assert_eq!(show("assembly.a1_r_1.lf.r").as_deref(), Some("R-13"));
    assert_eq!(show("assembly.a1_r_1.gone").as_deref(), Some("[missing layer]"));
    assert_eq!(show("assembly.a9_9_9.mark").as_deref(), Some("[missing assembly]"));
    assert_eq!(show("schedule.x9").as_deref(), Some("Full depth batts"));
    // Anything else stays as it was typed.
    for name in ["assembly", "assembly.notes", "assembly.a1_r_1.lf.r.x", "schedule.S01", "schedule."] {
        assert_eq!(show(name), None, "{name}");
    }
    let note = expanded_text(plan.view(), c"L1", c"See %assembly.a1_w_1.mark%, %schedule.S01%");
    assert_eq!(note.to_str(), Ok("See W1, %schedule.S01%"));
}

#[test]
fn totals_say_when_a_layer_has_no_r_value() {
    let plan = sample();
    let layers = plan.view().field(c"wallTypes").at(0).field(c"layers");
    let (r, missing) = nominal_total(layers);
    assert!((r - 20.).abs() < 1e-9);
    assert_eq!(missing, 2);
    assert_eq!(missing_note(layers), "R total leaves out 2 layers without an R-value");
    assert_eq!(total_text(plan.view(), PlanRef::empty()), "");
}

#[test]
fn schedules_list_each_assembly_once_with_its_layers() {
    let plan = sample();
    let rows = |key: &CStr| schedule_rows(PlanRef::empty(), plan.view(), key).unwrap();
    assert!(schedule_rows(PlanRef::empty(), plan.view(), c"wall-schedule").is_none());
    let all = rows(c"assembly-schedule");
    assert_eq!(all.view().count(), 3 + 3 + 4 + 3);
    let marks: Vec<_> = all.view().children().map(|r| r.text(c"mark")).filter(|m| !m.is_empty()).collect();
    assert_eq!(marks, [c"W1", c"F1", c"R1"]);
    let walls = rows(c"wall-assembly-schedule");
    let list = walls.view();
    assert_eq!(list.count(), 4);
    assert_eq!(list.at(0).text(c"r"), c"R-20");
    assert_eq!(
        list.at(0).text(c"notes"),
        c"Typical wall. R total leaves out 2 layers without an R-value"
    );
    assert_eq!(list.at(2).text(c"name"), c"2. 2x6 studs");
    assert_eq!(list.at(2).text(c"spacing"), c"2x6 @ 1' 4\"");
    assert_eq!(list.at(2).text(c"code"), c"X9");
    assert_eq!(rows(c"floor-assembly-schedule").view().count(), 5);

    let mut catalog = json::Owned::from_bytes(br#"[{"id":"door-schedule"}]"#).unwrap();
    add_definitions(catalog.edit());
    add_definitions(catalog.edit());
    assert_eq!(catalog.view().count(), 5);
    assert_eq!(catalog.view().at(0).id(), c"door-schedule");
}

#[test]
fn an_edit_reaches_walls_floors_and_roofs_once() {
    let mut plan = sample();
    let mut draft = Draft::read(plan.view());
    assert_eq!(draft.apply(plan.edit()), Ok(false));

    // A thicker wall layer changes the type, its walls and the default.
    draft.types.edit().at(0).field(c"layers").at(0).set_number(c"thickness", 1.);
    assert_eq!(draft.apply(plan.edit()), Ok(true));
    let p = plan.view();
    assert_eq!(p.field(c"walls").at(0).num(c"thickness"), 6.5);
    assert_eq!(p.settings().num(c"exteriorWallThickness"), 6.5);
    // Linked floors and roofs did not change, so they are left alone.
    assert_eq!(p.field(c"levels").at(1).num(c"floorThickness"), 12.);
    assert_eq!(p.field(c"roofPlanes").at(0).num(c"thickness"), 8.);
    assert!(!floor_matches(p.field(c"levels").at(1), draft.row(1)));

    draft.refit = true;
    assert_eq!(draft.apply(plan.edit()), Ok(true));
    let p = plan.view();
    let level = p.field(c"levels").at(1);
    // The finish sits on top of the structure.
    assert_eq!(level.num(c"floorThickness"), 10.);
    assert_eq!(level.field(c"framing").text(c"floorSize"), c"2x10");
    assert_eq!(level.field(c"framing").num(c"floorSpacing"), 12.);
    assert!(floor_matches(level, draft.row(1)));
    let plane = p.field(c"roofPlanes").at(0);
    assert_eq!(plane.num(c"thickness"), 9.5);
    assert_eq!(plane.num(c"rafterDepth"), 7.25);
    assert_eq!(plane.text(c"material"), c"shingle-black");
    assert_eq!(p.field(c"roofPlanes").at(1).num(c"thickness"), 8.);
    assert_eq!(p.settings().num(c"roofThickness"), 9.5);
    assert_eq!(p.settings().num(c"rafterSpacing"), 16.);
    assert_eq!(draft.apply(plan.edit()), Ok(false));

    // Rebuilt planes take the assembly again.
    plan.edit().field(c"roofPlanes").at(0).set_number(c"thickness", 3.);
    assert!(!roof_matches(plan.view(), c"L2", draft.row(2)));
    fit_roofs(plan.edit());
    assert!(roof_matches(plan.view(), c"L2", draft.row(2)));

    // A new mark alone never rebuilds a floor that was changed by hand.
    plan.edit().field(c"levels").at(1).set_number(c"floorThickness", 14.);
    let mut draft = Draft::read(plan.view());
    draft.renumber(AssemblyKind::Floor, "FL", 1).unwrap();
    assert_eq!(draft.apply(plan.edit()), Ok(true));
    assert_eq!(plan.view().field(c"levels").at(1).num(c"floorThickness"), 14.);
}

#[test]
fn places_in_use_are_listed_and_deleting_clears_the_links() {
    let mut plan = sample();
    let texts = text_uses(plan.view());
    let mut draft = Draft::read(plan.view());
    let list = |draft: &Draft, i| uses(plan.view(), draft, &texts, draft.row(i));
    assert_eq!(
        list(&draft, 0),
        ["1 wall on Main", "Exterior wall default", "1 text with its fields"]
    );
    assert_eq!(list(&draft, 1), ["Floor of Main (Review: changed in the plan)"]);
    assert_eq!(list(&draft, 2).len(), 1);
    draft.remove(1);
    assert!(draft.links.iter().all(|l| l.floor.is_empty()));
    assert_eq!(draft.apply(plan.edit()), Ok(true));
    let level = plan.view().field(c"levels").at(1);
    assert!(!level.has(c"assemblyId") && level.num(c"floorThickness") == 12.);
    draft.remove(0);
    draft.remove(0);
    assert_eq!(draft.apply(plan.edit()), Ok(true));
    assert!(!plan.view().has(c"assemblies"));
    assert_eq!(plan.view().field(c"wallTypes").count(), 1);
}

#[test]
fn linked_floors_and_roofs_replace_only_what_they_define() {
    let plan = sample();
    let mut rows = json::Owned::empty_object();
    let area = |subfloor, sheathing| HouseFramePart0 { subfloor, sheathing };
    let areas = [area(0., 0.), area(144. * 320., 0.), area(0., 144. * 640.)];
    let replaced = add_structure(&mut rows.edit(), plan.view(), None, &areas);
    // This roof has no sheathing layer, so the usual row stays.
    assert_eq!(replaced, [[false, false], [true, false], [false, false]]);
    let list = rows.view();
    assert_eq!(list.count(), 3);
    let deck = list.field(c"assembly-a1_f_1-lb");
    assert_eq!((deck.num(c"qty"), deck.text(c"unit")), (11., c"ea"));
    assert_eq!(deck.text(c"category"), c"Subfloor");
    let batts = list.field(c"assembly-a1_f_1-lc");
    assert_eq!((batts.num(c"qty"), batts.text(c"category")), (320., c"Insulation"));
    assert!(!batts.has(c"unitCost") && !batts.has(c"_area"));
    let foam = list.field(c"assembly-a1_r_1-lf");
    assert_eq!((foam.num(c"qty"), foam.num(c"unitCost")), (640., 2.5));
    let one = add_structure(&mut json::Owned::empty_object().edit(), plan.view(), Some(c"L2"), &areas);
    assert_eq!(one[1], [false, false]);
}

#[test]
fn price_links_need_the_same_unit() {
    let row = json::Owned::from_bytes(br#"{"unit":"sf","priceCode":"foam"}"#).unwrap();
    let book = |s: &str| json::Owned::from_bytes(s.as_bytes()).unwrap();
    let find = |s: &str| !price_link(book(s).view(), row.view()).is_null();
    assert!(find(r#"{"foam":{"unitCost":2}}"#));
    assert!(find(r#"[{"code":"foam","unit":"sf","unitCost":2}]"#));
    assert!(!find(r#"[{"code":"foam","unit":"ea","unitCost":2}]"#));
    assert!(!find(r#"{"foam":{"unit":"ea","unitCost":2}}"#));
    assert!(!find(r#"{"foam":{"labor":2}}"#));
}

#[test]
fn placed_schedules_keep_every_layer_with_its_assembly() {
    let mut plan = sample();
    let mut rows = plan.edit();
    let mut list = rows.field(c"assemblies");
    // A second floor with the same layers as the first.
    let mut copy = list.view().at(1).duplicate().unwrap();
    copy.edit().set_text(c"id", c"a1_f_2");
    copy.edit().set_text(c"mark", c"A9");
    copy.edit().set_text(c"name", c"Other floor");
    list.insert_owned(2, copy);
    let mut library = json::Owned::from_bytes(br#"{"schedules":[]}"#).unwrap();
    add_definitions(library.edit().field(c"schedules"));
    let show = |spec: &str| -> Vec<[String; 2]> {
        let item = format!(r#"{{"scheduleId":"floor-assembly-schedule","sumSimilar":true,"spec":{spec}}}"#);
        let item = json::Owned::from_bytes(item.as_bytes()).unwrap();
        let table = schedules::placed_table_in(library.view(), plan.view(), item.view(), true);
        let rows = table.item().view().field(c"rows");
        rows.children().map(|r| [0, 1].map(|i| string(r.at(i).as_text()))).collect()
    };
    let columns = r#""columns":["mark","name"]"#;
    let plain = show(&format!("{{{columns}}}"));
    assert_eq!(plain.len(), 10, "{plain:?}");
    // Sorting moves whole assemblies.
    let sorted = show(&format!(r#"{{{columns},"sortBy":"mark"}}"#));
    assert_eq!(sorted.len(), 10);
    assert_eq!(sorted[0], ["A9", "Other floor"]);
    assert_eq!(sorted[1], ["", "1. Oak"]);
    assert_eq!(sorted[5], ["F1", "Joist floor"]);
    // Only assemblies are numbered.
    let numbered = show(&format!(r#"{{{columns},"prefix":"X"}}"#));
    let marks: Vec<_> = numbered.iter().map(|r| r[0].as_str()).filter(|m| !m.is_empty()).collect();
    assert_eq!(marks, ["X1", "X2"]);
    // Checks for missing numbers skip the layers.
    let records = schedules::schedule_records(library.view(), plan.view(), c"assembly-schedule", true);
    assert!(records.view().children().all(|r| !r.has(c"mark") || !r.text(c"mark").is_empty()));
}

#[test]
fn insulated_joists_never_replace_the_subfloor() {
    let mut plan = sample();
    let mut edit = plan.edit();
    let mut list = edit.field(c"assemblies");
    let mut floor = list.at(1);
    let mut layers = floor.field(c"layers");
    layers.remove(1);
    // I-joists have an OSB web.
    layers.at(1).set_text(c"material", c"osb");
    let areas = [(); 3].map(|_| HouseFramePart0 { subfloor: 144. * 320., sheathing: 0. });
    let mut rows = json::Owned::empty_object();
    let replaced = add_structure(&mut rows.edit(), plan.view(), None, &areas);
    assert_eq!(replaced[1], [false, false]);
    assert_eq!(rows.view().field(c"assembly-a1_f_1-lc").num(c"qty"), 320.);
}

#[test]
fn roof_settings_stay_when_the_linked_roof_is_gone() {
    let mut plan = sample();
    let mut edit = plan.edit();
    edit.field(c"roofPlanes").at(0).set_text(c"levelId", c"L1");
    edit.field(c"settings").set_number(c"roofThickness", 9.);
    let mut draft = Draft::read(plan.view());
    draft.refit = true;
    draft.apply(plan.edit()).unwrap();
    assert_eq!(plan.view().settings().num(c"roofThickness"), 9.);
}

#[test]
fn a_flat_ceiling_layer_is_not_measured_up_the_slope() {
    let mut plan = sample();
    let mut edit = plan.edit();
    let mut planes = edit.field(c"roofPlanes");
    planes.remove(1);
    planes.at(0).set_number(c"pitch", 12.);
    let outline = json::Owned::from_bytes(br#"[{"x":0,"y":0},{"x":240,"y":0},{"x":240,"y":384},{"x":0,"y":384}]"#);
    planes.at(0).replace(c"outline", outline.unwrap());
    let sloped = 144. * 640. * 2f64.sqrt();
    let areas = [(); 3].map(|_| HouseFramePart0 { subfloor: 0., sheathing: sloped });
    let count = |plan: &json::Owned| {
        let mut rows = json::Owned::empty_object();
        add_structure(&mut rows.edit(), plan.view(), None, &areas);
        let row = rows.view().field(c"assembly-a1_r_1-lf");
        (row.num(c"qty"), string(row.text(c"notes")))
    };
    assert_eq!(count(&plan), (905., "905 sf of roof surface".into()));
    let mut edit = plan.edit();
    let mut list = edit.field(c"assemblies");
    list.at(2).field(c"layers").at(1).set_text(ROOF_AREA, c"flat");
    list.at(1).field(c"layers").at(1).set_text(ROOF_AREA, c"flat");
    clean(plan.edit());
    assert_eq!(count(&plan), (640., "640 sf measured flat, with overhangs".into()));
    // Floors have no slope, so the choice is dropped there.
    let floor = plan.view().field(c"assemblies").at(1).field(c"layers").at(1);
    assert!(!floor.has(ROOF_AREA));
}
