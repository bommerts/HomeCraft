use super::server::{rpc, serve};
use super::*;

const PLAN: &str = r##"{"version":2,"projectInfo":{"client":"SECRET-CLIENT"},
"settings":{"interiorWallType":"int","ceilingHeight":108},
"levels":[{"id":"f1","name":"Main Floor","elevation":0,"height":108},{"id":"f2","name":"Upper","elevation":120,"height":96}],
"wallTypes":[{"id":"int","name":"Interior 4","main":1,"layers":[{"thickness":0.5},{"thickness":3.5},{"thickness":0.5}]},{"id":"ext","name":"Exterior 6","main":1,"layers":[{"thickness":0.5},{"thickness":5.5},{"thickness":0.5}]}],
"walls":[
{"id":"w1","levelId":"f1","kind":"wall","typeId":"int","a":{"x":0,"y":0},"b":{"x":240,"y":0},"thickness":4.5,"height":108},
{"id":"w2","levelId":"f1","kind":"wall","typeId":"int","a":{"x":240,"y":0},"b":{"x":240,"y":144},"thickness":4.5,"height":108},
{"id":"w3","levelId":"f1","kind":"wall","typeId":"int","a":{"x":240,"y":144},"b":{"x":0,"y":144},"thickness":4.5,"height":108},
{"id":"w4","levelId":"f1","kind":"wall","typeId":"int","a":{"x":0,"y":144},"b":{"x":0,"y":0},"thickness":4.5,"height":108},
{"id":"u1","levelId":"f2","kind":"wall","typeId":"int","a":{"x":0,"y":0},"b":{"x":100,"y":0},"thickness":4.5,"height":96}],
"openings":[
{"id":"d1","wallId":"w1","kind":"door","style":"hinged","offset":60,"width":32,"height":80,"sill":0},
{"id":"n1","wallId":"w3","kind":"window","style":"double-hung","offset":120,"width":36,"height":48,"sill":32}],
"roomTags":[{"id":"r1","levelId":"f1","at":{"x":120,"y":72},"name":"Den","type":"den"}],
"objects":[{"id":"o1","levelId":"f1","catalogId":"furn-sofa","label":"Sofa","x":60,"y":100,"rotation":0,"width":84,"depth":36,"height":34,"elevation":0,"notes":"SECRET-NOTE"}],
"annotations":[{"id":"t1","levelId":"f1","kind":"text","text":"Check beam","at":{"x":200,"y":20},"size":6}],
"materials":{"w1:left":"brick-red"},
"customMaterials":[{"id":"mine","name":"My Green","color":"#00ff00","category":"Paint","image":"data:SECRET-IMAGE"}]}"##;

fn parse(s: &str) -> json::Owned {
    json::Owned::from_bytes(s.as_bytes()).unwrap_or_else(|| panic!("bad test data: {s}"))
}
thread_local! {
    static LIBRARY: json::Owned = json::Owned::from_bytes(include_bytes!("../native/library.json")).unwrap();
}
/// A private staging folder that is removed with the test.
struct Desk {
    folder: Folder,
    library: json::Owned,
    plan: json::Owned,
}
impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder.0);
    }
}
impl Desk {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("homecraft-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        Self {
            folder: Folder(root),
            library: LIBRARY.with(|l| l.view().duplicate().unwrap()),
            plan: parse(PLAN),
        }
    }
    fn doc(&self) -> Doc {
        Doc::capture(self.plan.view(), self.library.view(), None).unwrap()
    }
    fn share(&self) -> String {
        let doc = self.doc();
        assert!(save_private(
            &self.folder.shared(),
            doc.write("file-a").view(),
            SHARE_LIMIT
        ));
        doc.fingerprint
    }
    fn send(&self, line: &str) -> json::Owned {
        parse(&rpc(line.as_bytes(), Some(&self.folder), self.library.view()).expect("no reply"))
    }
    fn call(&self, tool: &str, args: &str) -> json::Owned {
        self.send(&format!(r#"{{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{{"name":"{tool}","arguments":{args}}}}}"#))
            .into_field(c"result")
            .expect("no result")
    }
    /// A successful JSON reply.
    fn ok(&self, tool: &str, args: &str) -> json::Owned {
        let reply = self.call(tool, args);
        let text = said(&reply);
        assert!(!reply.view().flag(c"isError"), "{tool} {args}: {text}");
        parse(&text)
    }
    fn error(&self, tool: &str, args: &str) -> String {
        let reply = self.call(tool, args);
        assert!(reply.view().flag(c"isError"), "{tool} {args}: {}", said(&reply));
        said(&reply)
    }
    fn staged(&self) -> ChangeSet {
        let file = self.folder.dated(&self.folder.changes(), SET_LIMIT).unwrap();
        ChangeSet::parse(file.view(), true).unwrap()
    }
    fn trial(&self, changes: &str) -> Trial {
        let set = ChangeSet::parse(parse(&format!(r#"{{"changes":{changes}}}"#)).view(), false).unwrap();
        let doc = self.doc();
        let none = json::Owned::empty_object();
        let engine = Engine {
            library: self.library.view(),
            catalog: none.view(),
            locked: &doc.locked,
        };
        Trial::run(&doc, &engine, &set.changes, None, None).unwrap()
    }
    fn good(&self, changes: &str) -> json::Owned {
        let trial = self.trial(changes);
        for row in &trial.rows {
            if let Err(e) = row {
                panic!("{changes}: {e}")
            }
        }
        trial.plan
    }
    fn bad(&self, change: &str) -> String {
        match self.trial(&format!("[{change}]")).rows.remove(0) {
            Ok(done) => panic!("{change} was accepted: {}", done.text),
            Err(e) => e,
        }
    }
}
fn said(reply: &json::Owned) -> String {
    text(reply.view().field(c"content").at(0).text(c"text"))
}
fn ids(list: &json::Owned) -> Vec<String> {
    list.view()
        .field(c"items")
        .children()
        .map(|r| text(r.id()))
        .collect()
}
fn row<'a>(plan: &'a json::Owned, group: &CStr, id: &CStr) -> PlanRef<'a> {
    plan.view().field(group).find_id(id)
}

#[test]
fn a_full_session_reads_checks_and_proposes_without_touching_the_drawing() {
    let desk = Desk::new("session");
    let before = desk.plan.view().encode_bounded(1 << 20).unwrap().as_bytes().to_vec();
    let start = desk.send(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#);
    let start = start.view().field(c"result");
    assert_eq!(start.text(c"protocolVersion"), c"2025-03-26");
    assert!(!start.text(c"instructions").is_empty());
    let list = desk.send(r#"{"jsonrpc":"2.0","id":"list","method":"tools/list"}"#);
    let tools = list.view().field(c"result").field(c"tools");
    assert_eq!(tools.count(), 13);
    for tool in tools.children() {
        let schema = tool.field(c"inputSchema");
        assert!(schema.is(c"type", c"object") && !tool.text(c"description").is_empty());
        assert!(schema.field(c"properties").kind() == OBJECT);
        for name in schema.field(c"required").children() {
            assert!(schema.field(c"properties").has(name.as_text()));
        }
    }
    // Nothing can be read before it is shared.
    for (tool, args) in [
        ("list_items", r#"{"kind":"walls"}"#),
        ("get_item", r#"{"id":"w1"}"#),
        ("preview_drawing", r#"{"floor":"f1"}"#),
        ("validate_changes", r#"{"changes":[{"action":"delete","id":"o1"}]}"#),
    ] {
        assert!(desk.error(tool, args).contains("No drawing is shared"));
    }
    assert!(!desk.ok("drawing_status", "{}").view().has(c"shared"));

    let print = desk.share();
    let status = desk.ok("drawing_status", "{}");
    assert_eq!(text(status.view().field(c"shared").text(c"fingerprint")), print);
    assert_eq!(status.view().field(c"shared").num(c"walls"), 5.);
    let list = |kind: &str| desk.ok("list_items", &format!(r#"{{"kind":"{kind}"}}"#));
    assert_eq!(ids(&list("floors")), ["f1", "f2"]);
    assert_eq!(ids(&list("rooms")), ["r1"]);
    assert_eq!(ids(&list("openings")), ["d1", "n1"]);
    assert_eq!(ids(&list("objects")), ["o1"]);
    assert_eq!(ids(&list("notes")), ["t1"]);
    assert_eq!(ids(&list("wall_types")), ["int", "ext"]);
    assert_eq!(ids(&list("materials")), ["brick-red"]);
    let filtered = |args: &str| ids(&desk.ok("list_items", args));
    assert_eq!(filtered(r#"{"kind":"walls","floor":"f2"}"#), ["u1"]);
    assert_eq!(filtered(r#"{"kind":"openings","type":"window"}"#), ["n1"]);
    assert_eq!(filtered(r#"{"kind":"walls","room":"r1"}"#).len(), 4);
    assert_eq!(filtered(r#"{"kind":"openings","room":"r1"}"#).len(), 2);
    assert_eq!(filtered(r#"{"kind":"objects","room":"r1","query":"SOFA"}"#), ["o1"]);
    let page = desk.ok("list_items", r#"{"kind":"walls","offset":1,"limit":2}"#);
    assert_eq!(ids(&page), ["w2", "w3"]);
    assert_eq!(page.view().num(c"nextOffset"), 3.);
    let door = desk.ok("get_item", r#"{"id":"d1"}"#);
    let editable = door.view().field(c"editable");
    let width = editable.children().find(|p| p.is(c"property", c"width")).unwrap();
    assert_eq!((width.num(c"value"), width.num(c"minimum"), width.num(c"maximum")), (32., 6., 360.));
    assert!(door.view().field(c"surfaces").count() > 0);
    let gap = desk.ok("measure", r#"{"from_id":"w1","to_id":"w3"}"#);
    assert_eq!(gap.view().num(c"centerDistance"), 144.);
    assert_eq!(gap.view().num(c"clearDistance"), 139.5);
    let points = desk.ok("measure", r#"{"from":{"x":0,"y":0},"to":{"x":30,"y":40}}"#);
    assert_eq!(points.view().num(c"clearDistance"), 50.);
    let found = desk.ok("search_materials", r#"{"query":"my green"}"#);
    assert_eq!(ids(&found), ["mine"]);
    let found = desk.ok("search_library", r#"{"query":"sofa"}"#);
    assert!(found.view().field(c"items").children().any(|i| i.is(c"item", c"furn-sofa")));
    let picture = desk.call("preview_drawing", r#"{"floor":"f1"}"#);
    assert!(picture.view().field(c"content").at(2).text(c"data").to_bytes().starts_with(b"iVBOR"));

    let set = format!(r#"{{"fingerprint":"{print}","title":"Wider door","changes":[{{"action":"update","id":"d1","set":{{"width":36}},"reason":"Access"}}]}}"#);
    let checked = desk.ok("validate_changes", &set);
    assert!(checked.view().flag(c"valid"));
    let shown = desk.call("preview_changes", &set);
    let images = shown.view().field(c"content").children().filter(|c| c.is(c"type", c"image")).count();
    assert_eq!(images, 2);
    assert!(!desk.folder.changes().exists());
    assert!(desk.ok("propose_changes", &set).view().has(c"proposal"));
    let staged = desk.staged();
    assert_eq!((staged.changes.len(), &*staged.source), (1, "file-a"));
    assert_eq!(staged.changes[0].base.len(), 1);
    assert!(desk.ok("drawing_status", "{}").view().has(c"waitingForReview"));
    assert_eq!(desk.plan.view().encode_bounded(1 << 20).unwrap().as_bytes(), before);
}

#[test]
fn the_shared_copy_leaves_out_private_data_and_expires() {
    let desk = Desk::new("private");
    desk.share();
    let saved = std::fs::read_to_string(desk.folder.shared()).unwrap();
    assert!(!saved.contains("SECRET"));
    assert!(saved.contains("My Green"));
    let one = Doc::capture(desk.plan.view(), desk.library.view(), Some(c"f2")).unwrap();
    assert_eq!(one.plan.view().field(c"walls").count(), 1);
    assert_eq!(one.plan.view().field(c"objects").count(), 0);
    // An expired, damaged or future file is removed when it is next seen.
    for (created, expires) in [(now() - 90000., now() - 10.), (now() + 7200., now() + 9000.)] {
        let mut file = desk.doc().write("");
        file.edit().set_number(c"created", created);
        file.edit().set_number(c"expires", expires);
        assert!(save_private(&desk.folder.shared(), file.view(), SHARE_LIMIT));
        assert!(desk.error("get_item", r#"{"id":"w1"}"#).contains("No drawing is shared"));
        assert!(!desk.folder.shared().exists());
    }
    // A file that is only busy is kept.
    desk.share();
    {
        use std::os::windows::fs::OpenOptionsExt;
        let _busy = std::fs::OpenOptions::new().read(true).share_mode(0).open(desk.folder.shared()).unwrap();
        assert!(desk.folder.dated(&desk.folder.shared(), SHARE_LIMIT).is_none());
        assert!(desk.folder.shared().exists());
    }
    assert!(desk.folder.dated(&desk.folder.shared(), SHARE_LIMIT).is_some());
    std::fs::write(desk.folder.shared(), b"{oops").unwrap();
    std::fs::write(desk.folder.changes(), b"[]").unwrap();
    // Only old leftovers of our own files are removed.
    let make = |name: &str, hours: u64| {
        let path = desk.folder.shared().with_file_name(name);
        let file = std::fs::File::create(&path).unwrap();
        let age = std::time::Duration::from_secs(hours * 3600);
        file.set_modified(std::time::SystemTime::now() - age).unwrap();
        path
    };
    let (left, fresh, other) = (make("shared.json.1-2.tmp", 2), make("shared.json.1-3.tmp", 0), make("mine.tmp", 99));
    desk.folder.clean();
    assert!(!left.exists() && fresh.exists() && other.exists());
    assert!(!desk.folder.shared().exists() && !desk.folder.changes().exists());
}

#[test]
fn protocol_errors_are_reported_and_the_session_continues() {
    let desk = Desk::new("protocol");
    let mut input = Vec::new();
    for line in [
        "{bad json",
        r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"no/such"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"run_command","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"drawing_status","arguments":[1]}}"#,
        r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "",
        r#"{"jsonrpc":"2.0","id":9,"result":{}}"#,
        r#"[{"jsonrpc":"2.0","id":5,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/x"}]"#,
        "[]",
    ] {
        input.extend(line.as_bytes());
        input.push(b'\n');
    }
    input.extend(std::iter::repeat_n(b'x', crate::floor_import::MAX_BYTES * 2));
    input.extend(b"\n{\"jsonrpc\":\"2.0\",\"id\":\"end\",\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"1999-01-01\"}}\n");
    let mut out = vec![];
    serve(input.as_slice(), &mut out, Some(&desk.folder), desk.library.view()).unwrap();
    let replies: Vec<_> = std::str::from_utf8(&out).unwrap().lines().map(parse).collect();
    let codes: Vec<_> = replies
        .iter()
        .map(|r| r.view().field(c"error").num(c"code") as i32)
        .collect();
    assert_eq!(
        codes,
        [-32700, -32600, -32601, -32602, -32602, -32600, 0, -32600, -32600, 0]
    );
    assert_eq!(replies[6].view().count(), 1);
    let last = replies[9].view();
    assert_eq!(last.text(c"id"), c"end");
    assert_eq!(last.field(c"result").text(c"protocolVersion"), c"2025-06-18");
}

#[test]
fn sample_agent_preview() {
    let desk = Desk::new("sample");
    let reply = desk.call("preview_floor_plan", r#"{"walls":[{"x1":0,"y1":0,"x2":120,"y2":0},{"x1":120,"y1":0,"x2":120,"y2":120},{"x1":120,"y1":120,"x2":0,"y2":120},{"x1":0,"y1":120,"x2":0,"y2":0}]}"#);
    let content = reply.view().field(c"content");
    assert!(said(&reply).contains("Closed rooms 1"));
    assert!(content.at(1).text(c"data").to_bytes().starts_with(b"iVBOR"));
}

#[test]
fn local_stdio_only_stages_the_floor_plan() {
    let desk = Desk::new("stdio");
    desk.ok_plan(r#"{"walls":[{"x1":0,"y1":0,"x2":72,"y2":0}]}"#);
    assert!(!desk.error("propose_floor_plan", r#"{"walls":[]}"#).is_empty());
    let saved = read_bounded_json(&units_of(&desk.folder.latest()), 1 << 20).unwrap();
    assert_eq!(saved.view().field(c"walls").count(), 1);
}
impl Desk {
    fn ok_plan(&self, args: &str) {
        let reply = self.call("propose_floor_plan", args);
        assert!(!reply.view().flag(c"isError"), "{}", said(&reply));
    }
}

#[test]
fn updates_use_the_editor_rules() {
    let desk = Desk::new("updates");
    let plan = desk.good(r#"[
        {"action":"update","id":"d1","set":{"width":36,"offset":100}},
        {"action":"update","id":"n1","set":{"sill":40,"height":40}},
        {"action":"update","id":"w2","set":{"x1":300,"x2":300}},
        {"action":"update","id":"w4","set":{"thickness":6.5}},
        {"action":"update","id":"o1","set":{"x":80,"rotation":90,"width":90}},
        {"action":"update","id":"r1","set":{"name":"Study","type":"office"}},
        {"action":"update","id":"t1","set":{"text":"Beam ok","size":8,"x":180}}]"#);
    let door = row(&plan, c"openings", c"d1");
    assert_eq!((door.num(c"width"), door.num(c"offset")), (36., 100.));
    assert_eq!(row(&plan, c"openings", c"n1").num(c"sill"), 40.);
    // Joined walls follow the moved one.
    assert_eq!(row(&plan, c"walls", c"w1").point(c"b").x, 300.);
    assert_eq!(row(&plan, c"walls", c"w3").point(c"a").x, 300.);
    assert_eq!(row(&plan, c"walls", c"w4").num(c"thickness"), 6.5);
    let sofa = row(&plan, c"objects", c"o1");
    assert!((sofa.num(c"rotation") - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    assert_eq!((sofa.num(c"x"), sofa.num(c"y"), sofa.num(c"width")), (80., 100., 90.));
    let room = row(&plan, c"roomTags", c"r1");
    assert_eq!((room.text(c"name"), room.text(c"type")), (c"Study", c"office"));
    assert_eq!(row(&plan, c"annotations", c"t1").text(c"text"), c"Beam ok");
    // Changing a wall type changes its thickness.
    let plan = desk.good(r#"[{"action":"update","id":"w1","set":{"type":"ext","height":120}}]"#);
    let wall = row(&plan, c"walls", c"w1");
    assert_eq!((wall.num(c"thickness"), wall.num(c"height")), (6.5, 120.));
}

#[test]
fn additions_deletions_and_materials_work_together() {
    let desk = Desk::new("adds");
    let trial = desk.trial(r#"[
        {"action":"add","ref":"split","kind":"wall","floor":"f1","set":{"x1":160,"y1":0,"x2":160,"y2":144}},
        {"action":"add","ref":"door","kind":"door","wall":"split","set":{"offset":72,"width":30}},
        {"action":"add","kind":"window","wall":"w2","set":{"offset":72}},
        {"action":"add","ref":"box","kind":"object","item":"shape-box","floor":"f1","set":{"x":200,"y":100,"width":30}},
        {"action":"add","kind":"note","floor":"f1","set":{"x":20,"y":20,"text":"Hello"}},
        {"action":"set_material","id":"split","surface":"all","material":"My Green"},
        {"action":"set_material","id":"box","surface":"body","material":"brick-red"},
        {"action":"set_material","id":"f1@200,40","surface":"floor","material":"brick-red"},
        {"action":"set_material","id":"w1","surface":"left","material":"default"},
        {"action":"delete","id":"o1"},
        {"action":"delete","id":"w3"}]"#);
    for (i, row) in trial.rows.iter().enumerate() {
        assert!(row.is_ok(), "{} {:?}", i + 1, row.as_ref().err());
    }
    let plan = trial.plan.view();
    let made = |i: usize| key(&trial.rows[i].as_ref().unwrap().created);
    assert_eq!(plan.field(c"walls").count(), 5);
    assert_eq!(plan.field(c"openings").count(), 3);
    assert!(plan.field(c"openings").find_id(c"n1").is_null());
    let door = plan.field(c"openings").find_id(&made(1));
    assert_eq!(door.text(c"wallId"), made(0).as_c_str());
    assert_eq!((door.text(c"kind"), door.num(c"width")), (c"door", 30.));
    let object = plan.field(c"objects").find_id(&made(3));
    assert_eq!((object.num(c"x"), object.num(c"width")), (200., 30.));
    let finish = |id: &CStr, slot: &str| plan.field(c"materials").text(&key(&format!("{}:{slot}", text(id)))).to_owned();
    assert_eq!(finish(&made(0), "left"), c"mine".to_owned());
    assert_eq!(finish(&made(0), "right"), c"mine".to_owned());
    assert_eq!(finish(&made(3), "body"), c"brick-red".to_owned());
    assert!(finish(c"w1", "left").is_empty());
    assert_eq!(trial.needs[1], [0]);
    assert_eq!(trial.needs[7], [0]);
    assert!(trial.rows[10].as_ref().unwrap().warnings[0].contains("deleted too (1)"));
    assert_eq!(trial.warnings.len(), 1);
    let marks = trial.marks();
    assert_eq!(marks[&text(&made(0))], Mark::Added);
    assert_eq!(marks["w3"], Mark::Removed);
}

#[test]
fn room_materials_reach_the_floor_and_the_facing_wall_sides() {
    let desk = Desk::new("finishes");
    let plan = desk.good(r#"[{"action":"set_material","id":"r1","surface":"walls","material":"mine"},{"action":"set_material","id":"r1","surface":"floor","material":"mine"}]"#);
    let materials = plan.view().field(c"materials");
    assert_eq!(materials.text(c"r1:floor"), c"mine");
    let walls = materials
        .children()
        .filter(|m| m.key().unwrap().to_bytes().starts_with(b"w") && m.as_text() == c"mine")
        .count();
    assert_eq!(walls, 4);
}

#[test]
fn bad_changes_get_useful_errors() {
    let desk = Desk::new("errors");
    for (change, expected) in [
        (r#"{"action":"update","id":"nope","set":{"x":1}}"#, "no item"),
        (r#"{"action":"update","id":"d1","set":{"wallId":"w2"}}"#, "not editable"),
        (r#"{"action":"update","id":"d1","set":{"width":4000}}"#, "6 to 360"),
        (r#"{"action":"update","id":"d1","set":{"width":"36"}}"#, "6 to 360"),
        (r#"{"action":"update","id":"d1","set":{"width":300}}"#, "does not fit"),
        (r#"{"action":"update","id":"d1","set":{"sill":10}}"#, "no sill"),
        (r#"{"action":"update","id":"d1","set":{"style":"double-hung"}}"#, "unknown door style"),
        (r#"{"action":"update","id":"w1","set":{"height":60}}"#, "taller"),
        (r#"{"action":"update","id":"w1","set":{"type":"none"}}"#, "int, ext"),
        (r#"{"action":"update","id":"w1","set":{"x1":239,"y1":0}}"#, "6 in long"),
        (r#"{"action":"update","id":"r1","set":{"type":"spaceship"}}"#, "unknown room type"),
        (r#"{"action":"update","id":"t1","set":{"text":"  "}}"#, "empty"),
        (r#"{"action":"delete","id":"r1"}"#, "cannot be deleted"),
        (r#"{"action":"add","kind":"wall","floor":"f1","set":{"x1":0,"y1":0,"x2":9}}"#, "set.y2 is required"),
        (r#"{"action":"add","kind":"wall","floor":"f9","set":{"x1":0,"y1":0,"x2":90,"y2":0}}"#, "floor must be"),
        (r#"{"action":"add","kind":"wall","floor":"f1","set":{"x1":20,"y1":0,"x2":90,"y2":0}}"#, "wall"),
        (r#"{"action":"add","kind":"door","wall":"zz","set":{"offset":20}}"#, "wall must be"),
        (r#"{"action":"add","kind":"door","wall":"w1","set":{"offset":62}}"#, "does not fit"),
        (r#"{"action":"add","kind":"object","floor":"f1","item":"zz","set":{"x":1,"y":1}}"#, "search_library"),
        (r#"{"action":"set_material","id":"w1","surface":"top","material":"mine"}"#, "left, right"),
        (r#"{"action":"set_material","id":"w1","surface":"left","material":"My Gre"}"#, "mine"),
        (r#"{"action":"set_material","id":"t1","surface":"all","material":"mine"}"#, "no surfaces"),
    ] {
        let error = desk.bad(change);
        assert!(error.contains(expected), "{change}: {error}");
    }
    desk.share();
    for (args, expected) in [
        (r#"{"changes":[]}"#.to_string(), "1 to 100"),
        (r#"{"changes":[{"action":"run"}]}"#.into(), "action must be"),
        (r#"{"changes":[{"action":"delete","id":"o1","path":"x"}]}"#.into(), "unknown field"),
        (r#"{"changes":[{"action":"delete","id":"o1","material":"x"}]}"#.into(), "not used"),
        (r#"{"changes":[{"action":"delete"}]}"#.into(), "id is required"),
        (r#"{"file":"x","changes":[{"action":"delete","id":"o1"}]}"#.into(), "Use only"),
        (r#"{"fingerprint":"old","changes":[{"action":"delete","id":"o1"}]}"#.into(), "fingerprint"),
        (format!(r#"{{"title":"{}","changes":[{{"action":"delete","id":"o1"}}]}}"#, "x".repeat(200)), "over 120"),
        (format!(r#"{{"changes":[{}]}}"#, vec![r#"{"action":"delete","id":"o1"}"#; 101].join(",")), "1 to 100"),
    ] {
        let error = desk.error("validate_changes", &args);
        assert!(error.contains(expected), "{args}: {error}");
        assert!(!error.contains('\u{2014}'));
    }
    // A proposal needs a fingerprint and no errors.
    let one = r#""changes":[{"action":"delete","id":"zz"}]"#;
    assert!(desk.error("propose_changes", &format!("{{{one}}}")).contains("fingerprint"));
    let print = desk.doc().fingerprint;
    let error = desk.error("propose_changes", &format!(r#"{{"fingerprint":"{print}",{one}}}"#));
    assert!(error.contains("Nothing was proposed"));
    assert!(!desk.folder.changes().exists());
}

#[test]
fn locked_layers_and_joined_units_are_left_alone() {
    let mut desk = Desk::new("locks");
    let layer = {
        let item = desk.plan.view().field(c"objects").at(0);
        let mut found = None;
        for l in desk.library.view().field(c"layers").children() {
            let mut plan = desk.plan.view().duplicate().unwrap();
            plan.edit().ensure_object(c"layerLocks").set_flag(l.id(), true);
            if group_locked(desk.library.view(), plan.view(), c"objects", item) {
                found = Some(l.id().to_owned());
                break;
            }
        }
        found.expect("no layer locks this item")
    };
    desk.plan.edit().ensure_object(c"layerLocks").set_flag(&layer, true);
    desk.plan.edit().field(c"openings").at(1).replace_object(c"mulled");
    for change in [
        r#"{"action":"update","id":"o1","set":{"x":9}}"#,
        r#"{"action":"delete","id":"o1"}"#,
        r#"{"action":"set_material","id":"o1","surface":"all","material":"mine"}"#,
    ] {
        assert!(desk.bad(change).contains("locked layer"));
    }
    assert!(desk.bad(r#"{"action":"update","id":"n1","set":{"width":40}}"#).contains("joined units"));
}

fn review<'a>(desk: &'a Desk, doc: &'a Doc, set: &'a ChangeSet, none: &'a json::Owned) -> Review<'a> {
    Review::new(desk.library.view(), none.view(), doc, set, "file-a").unwrap()
}
#[test]
fn skipping_a_wall_skips_what_depends_on_it() {
    let desk = Desk::new("skips");
    let print = desk.share();
    desk.ok("propose_changes", &format!(r#"{{"fingerprint":"{print}","changes":[
        {{"action":"add","ref":"split","kind":"wall","floor":"f1","set":{{"x1":160,"y1":0,"x2":160,"y2":144}}}},
        {{"action":"add","ref":"door","kind":"door","wall":"split","set":{{"offset":72}}}},
        {{"action":"set_material","id":"door","surface":"all","material":"mine"}},
        {{"action":"set_material","id":"f1@200,40","surface":"floor","material":"mine"}},
        {{"action":"delete","id":"o1"}}]}}"#));
    let (doc, set, none) = (desk.doc(), desk.staged(), json::Owned::empty_object());
    let mut form = review(&desk, &doc, &set, &none);
    assert_eq!(form.included(), 5);
    assert!(form.notes.is_empty());
    form.tick[0] = false;
    form.update();
    assert_eq!(form.included(), 1);
    assert!(form.problem(1).unwrap().contains("Needs change 1"));
    // Without the new wall this position is the whole den.
    assert!(form.problem(3).unwrap().contains("Needs change 1"));
    assert!(form.trial.plan.view().field(c"materials").children().all(|m| m.as_text() != c"mine"));
    let report = form.report(true);
    let results: Vec<_> = report.view().field(c"changes").children().map(|c| text(c.text(c"result"))).collect();
    assert_eq!(results, ["skipped", "failed", "failed", "failed", "accepted"]);
    form.tick[0] = true;
    form.update();
    assert_eq!(form.included(), 5);
}

#[test]
fn changed_items_are_conflicts_and_others_still_apply() {
    let mut desk = Desk::new("conflicts");
    let print = desk.share();
    desk.ok("propose_changes", &format!(r#"{{"fingerprint":"{print}","changes":[
        {{"action":"update","id":"d1","set":{{"width":36}}}},
        {{"action":"update","id":"o1","set":{{"x":90}}}},
        {{"action":"delete","id":"t1"}},
        {{"action":"set_material","id":"w1","surface":"left","material":"mine"}},
        {{"action":"set_material","id":"r1","surface":"floor","material":"mine"}}]}}"#));
    let set = desk.staged();
    let mut plan = desk.plan.edit();
    plan.field(c"objects").at(0).set_number(c"x", 70.);
    plan.field(c"annotations").remove(0);
    plan.field(c"materials").set_text(c"w1:left", c"paint-white");
    // A private detail counts as a change even though it is never shared.
    plan.field(c"openings").at(0).set_text(c"notes", c"hold");
    let (doc, none) = (desk.doc(), json::Owned::empty_object());
    let mut form = review(&desk, &doc, &set, &none);
    assert_eq!(form.tick, [false, false, false, false, true]);
    assert!(form.conflicts[2].contains("no longer"));
    assert_eq!(form.notes.len(), 1);
    assert_eq!(form.included(), 1);
    // The user can still choose a conflicting change that fits.
    form.tick[1] = true;
    form.tick[2] = true;
    form.update();
    assert_eq!(form.included(), 2);
    assert!(form.problem(2).is_some());
    let report = form.report(false);
    assert_eq!(report.view().text(c"outcome"), c"declined");
}

#[test]
fn history_stays_small_and_readable() {
    let desk = Desk::new("history");
    for i in 0..30 {
        let mut entry = json::Owned::empty_object();
        entry.edit().set_number(c"n", f64::from(i));
        entry.edit().set_text(c"title", &key(&"x".repeat(200)));
        desk.folder.record(entry);
    }
    let status = desk.ok("drawing_status", "{}");
    let results = status.view().field(c"recentResults");
    assert_eq!(results.count(), HISTORY_ROWS);
    assert_eq!(results.at(HISTORY_ROWS - 1).num(c"n"), 29.);
    for _ in 0..4 {
        let mut entry = json::Owned::empty_object();
        entry.edit().set_text(c"title", &key(&"x".repeat(100_000)));
        desk.folder.record(entry);
    }
    let size = std::fs::metadata(desk.folder.history()).unwrap().len();
    assert!(size as usize <= HISTORY_LIMIT);
}

#[test]
fn proposal_text_is_kept_as_literal_data() {
    let desk = Desk::new("literal");
    let plan = desk.good(r#"[{"action":"update","id":"t1","set":{"text":"%s \"quoted\" \\ line\nnext"}}]"#);
    assert_eq!(row(&plan, c"annotations", c"t1").text(c"text"), c"%s \"quoted\" \\ line\nnext");
    assert_eq!(clip("a\nb\u{7}c", 10), "a b c");
    assert_eq!(clip("abcdef", 3), "abc...");
    assert_eq!(key("a\0b").as_c_str(), c"ab");
}

/// Opt-in check with local sample drawings. Prints counts only.
#[test]
fn local_samples_can_be_shared() {
    let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
        return;
    };
    let library = LIBRARY.with(|l| l.view().duplicate().unwrap());
    let (mut files, mut shared, mut items, mut rooms) = (0, 0, 0, 0);
    let (mut tried, mut fit, mut slowest) = (0, 0, 0);
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten().take(200) {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "caproj") {
            continue;
        }
        let mut archive = crate::project_import::archive::Archive::open(&path).unwrap();
        for i in 0..archive.entries.len() {
            if archive.entries[i].extension() != "plan" {
                continue;
            }
            files += 1;
            let data = archive.read(i).unwrap();
            let Some(plan) = crate::binary_plan::sample_model(&data, library.view()) else {
                continue;
            };
            if let Ok(doc) = Doc::capture(plan.view(), library.view(), None) {
                shared += 1;
                items += doc.stamps.len();
                for level in doc.plan.view().field(c"levels").children() {
                    rooms += DetectedFaces::new(doc.plan.view(), level.id()).rooms().len();
                }
                let file = doc.write("");
                let again = Doc::read(file.view()).unwrap();
                assert_eq!(again.stamps, doc.stamps);
                // Move 100 items at once, as the largest proposal could.
                let moves: Vec<_> = KINDS[..4]
                    .iter()
                    .filter(|k| **k == Kind::Object || **k == Kind::Wall)
                    .flat_map(|k| doc.plan.view().field(k.group()).children().take(50).map(|r| (*k, text(r.id()))))
                    .map(|(k, id)| {
                        let set = if k == Kind::Wall { r#"{"height":130}"# } else { r#"{"x":60,"y":60}"# };
                        format!(r#"{{"action":"update","id":"{id}","set":{set}}}"#)
                    })
                    .collect();
                if moves.is_empty() {
                    continue;
                }
                let set = parse(&format!(r#"{{"changes":[{}]}}"#, moves.join(",")));
                let set = ChangeSet::parse(set.view(), false).unwrap();
                let none = json::Owned::empty_object();
                let engine = Engine { library: library.view(), catalog: none.view(), locked: &doc.locked };
                let clock = std::time::Instant::now();
                let trial = Trial::run(&doc, &engine, &set.changes, None, None).unwrap();
                slowest = slowest.max(clock.elapsed().as_millis());
                tried += trial.rows.len();
                fit += trial.rows.iter().flatten().count();
            }
        }
    }
    println!("assistant samples: {files} files, {shared} shared, {items} items, {rooms} rooms, {fit} of {tried} test changes fit, slowest review {slowest} ms");
}
