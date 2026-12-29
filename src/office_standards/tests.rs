use super::*;
use sync::{apply_to_plan, prepare, read_links, write_links, LINKS};
use std::os::windows::ffi::OsStrExt;

struct Folder(std::path::PathBuf);

impl Folder {
    fn new() -> Self {
        let id = crate::ifc::uuid_text(crate::ifc::new_guid().unwrap());
        let path = std::env::temp_dir().join(format!("HomeCraft-office-{id}"));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str) -> DrawingPath {
        let units: Vec<u16> = self.0.join(name).as_os_str().encode_wide().collect();
        DrawingPath::new(&units).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tree(source: &str) -> json::Owned {
    json::Owned::from_bytes(source.as_bytes()).unwrap()
}

fn catalog() -> json::Owned {
    tree(include_str!("../../native/library.json"))
}

fn macro_change(id: Option<&CStr>, name: &CStr, value: &str) -> Change {
    let mut content = json::Owned::empty_object();
    content.edit().set_text(c"value", &owned_text(value));
    Change {
        id: id.map(CStr::to_owned),
        action: Action::Publish {
            kind: Kind::Macro,
            name: name.to_owned(),
            note: c"why".to_owned(),
            content,
        },
    }
}

fn value<'a>(library: &'a Library, id: &CStr) -> &'a CStr {
    library.item(id).field(c"content").text(c"value")
}

#[test]
fn versions_are_kept_pruned_and_can_be_read_again() {
    let folder = Folder::new();
    let path = folder.file("Office.hcoffice");
    let mut library = Library::create(&path).unwrap();
    assert_eq!(Library::create(&path).err(), Some(Fault::Exists));
    let ids = library.commit(vec![macro_change(None, c"sill", "v1")]).unwrap();
    // The same content again is not a new version.
    library.commit(vec![macro_change(Some(&ids[0]), c"sill", "v1")]).unwrap();
    assert_eq!(library.item(&ids[0]).num(c"version"), 1.);
    for n in 2..=9 {
        library.commit(vec![macro_change(Some(&ids[0]), c"sill", &format!("v{n}"))]).unwrap();
    }
    let library = Library::load(&path).unwrap();
    let item = library.item(&ids[0]);
    assert_eq!(value(&library, &ids[0]), c"v9");
    assert_eq!((item.num(c"version"), item.text(c"note")), (9., c"why"));
    let older: Vec<f64> = Library::older(item).iter().map(|r| r.num(c"version")).collect();
    assert_eq!(older, [8., 7., 6., 5., 4.]);
    let names: Vec<_> = std::fs::read_dir(&folder.0)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), 2, "only the library and its copy stay: {names:?}");
}

#[test]
fn large_old_versions_are_dropped_before_the_file_is_full() {
    let folder = Folder::new();
    let mut library = Library::create(&folder.file("Office.hcoffice")).unwrap();
    let big = |n: usize| format!("{n}{}", "x".repeat(3 * 1024 * 1024));
    let id = library.commit(vec![macro_change(None, c"big", &big(0))]).unwrap().remove(0);
    for n in 1..5 {
        library.commit(vec![macro_change(Some(&id), c"big", &big(n))]).unwrap();
    }
    // Two of these fit in the space for old versions, and the newest stay.
    let older = Library::older(library.item(&id));
    assert_eq!(older.iter().map(|r| r.num(c"version")).collect::<Vec<_>>(), [4., 3.]);
    let huge = macro_change(None, c"huge", &"x".repeat(9 * 1024 * 1024));
    assert_eq!(library.commit(vec![huge]), Err(Fault::ItemSize.into()));
}

#[test]
fn two_people_never_overwrite_each_other() {
    let folder = Folder::new();
    let path = folder.file("Office.hcoffice");
    let mut first = Library::create(&path).unwrap();
    let id = first.commit(vec![macro_change(None, c"sill", "start")]).unwrap().remove(0);
    let mut second = Library::load(&path).unwrap();
    // Changes to different items are both kept.
    first.commit(vec![macro_change(None, c"head", "first")]).unwrap();
    second.commit(vec![macro_change(None, c"jamb", "second")]).unwrap();
    assert_eq!(second.items().count(), 3);
    // A change to the same item is refused, and the other one is shown.
    first.commit(vec![macro_change(Some(&id), c"sill", "first")]).unwrap();
    let refused = second.commit(vec![macro_change(Some(&id), c"sill", "second")]);
    assert_eq!(refused, Err(Refusal::Changed(vec![c"sill".to_owned()])));
    assert_eq!(value(&second, &id), c"first");
    second.commit(vec![macro_change(Some(&id), c"sill", "second")]).unwrap();
    let old = Library::older(second.item(&id));
    assert!(old.iter().any(|row| row.field(c"content").is(c"value", c"first")));
    // Two new items with one name, and an item that is gone.
    first = Library::load(&path).unwrap();
    first.commit(vec![macro_change(None, c"apron", "first")]).unwrap();
    let refused = second.commit(vec![macro_change(None, c"apron", "second")]);
    assert!(matches!(refused, Err(Refusal::Changed(_))));
    first.commit(vec![Change { id: Some(id.clone()), action: Action::Remove }]).unwrap();
    let refused = second.commit(vec![macro_change(Some(&id), c"sill", "third")]);
    assert!(matches!(refused, Err(Refusal::Changed(_))));
}

#[test]
fn many_writers_at_once_lose_nothing() {
    let folder = Folder::new();
    let path = folder.file("Office.hcoffice");
    Library::create(&path).unwrap();
    std::thread::scope(|scope| {
        for writer in 0..4 {
            let path = &path;
            scope.spawn(move || {
                let mut library = Library::load(path).unwrap();
                for n in 0..5 {
                    let name = owned_text(format!("m{writer}_{n}"));
                    let mut tries = 0;
                    while library.commit(vec![macro_change(None, &name, "text")]).is_err() {
                        tries += 1;
                        assert!(tries < 50);
                    }
                }
            });
        }
    });
    assert_eq!(Library::load(&path).unwrap().items().count(), 20);
}

#[test]
fn damaged_missing_and_locked_files_are_left_alone() {
    let folder = Folder::new();
    let path = folder.file("Office.hcoffice");
    let file = folder.0.join("Office.hcoffice");
    assert_eq!(Library::load(&path).err(), Some(Fault::Missing));
    let mut library = Library::create(&path).unwrap();
    let id = library.commit(vec![macro_change(None, c"sill", "kept")]).unwrap().remove(0);
    library.commit(vec![macro_change(None, c"head", "newer")]).unwrap();
    for (text, fault) in [
        ("", Fault::Damaged),
        ("{\"format\":\"HomeCraft office libr", Fault::Damaged),
        ("{\"format\":\"Other\",\"version\":1,\"items\":[]}", Fault::Damaged),
        ("{\"format\":\"HomeCraft office library\",\"version\":2,\"items\":[]}", Fault::Newer),
    ] {
        std::fs::write(&file, text).unwrap();
        assert_eq!(Library::load(&path).err(), Some(fault));
        assert!(library.commit(vec![macro_change(None, c"new", "x")]).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), text.as_bytes());
    }
    // The copy from before the last save comes back, and nothing is deleted.
    assert!(Library::has_copy(&path));
    assert_eq!(Library::recover(&path).err(), Some(Fault::Newer));
    std::fs::write(&file, "{").unwrap();
    let restored = Library::recover(&path).unwrap();
    assert_eq!(value(&restored, &id), c"kept");
    assert!(folder.0.join("Office.hcoffice.damaged1").exists());

    let lock = std::fs::File::create(folder.0.join("Office.hcoffice.lock")).unwrap();
    {
        use std::os::windows::fs::OpenOptionsExt;
        std::mem::drop(lock);
        let held = std::fs::OpenOptions::new()
            .write(true)
            .share_mode(0)
            .open(folder.0.join("Office.hcoffice.lock"))
            .unwrap();
        let mut library = Library::load(&path).unwrap();
        let refused = library.commit(vec![macro_change(None, c"new", "x")]);
        assert_eq!(refused, Err(Fault::Busy.into()));
        std::mem::drop(held);
    }
    let mut mode = std::fs::metadata(&file).unwrap().permissions();
    mode.set_readonly(true);
    std::fs::set_permissions(&file, mode.clone()).unwrap();
    let before = std::fs::read(&file).unwrap();
    let mut library = Library::load(&path).unwrap();
    assert!(library.commit(vec![macro_change(None, c"new", "x")]).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), before);
    #[allow(clippy::permissions_set_readonly_false)]
    mode.set_readonly(false);
    std::fs::set_permissions(&file, mode).unwrap();
}

#[test]
fn an_altered_entry_is_not_used_but_stays_in_the_file() {
    let folder = Folder::new();
    let path = folder.file("Office.hcoffice");
    let file = folder.0.join("Office.hcoffice");
    let mut library = Library::create(&path).unwrap();
    let changes = vec![macro_change(None, c"sill", "good"), macro_change(None, c"head", "other")];
    let ids = library.commit(changes).unwrap();
    let text = std::fs::read_to_string(&file).unwrap().replace("good", "evil");
    std::fs::write(&file, text).unwrap();
    let mut library = Library::load(&path).unwrap();
    assert!(library.item(&ids[0]).is_null() && !library.item(&ids[1]).is_null());
    library.commit(vec![macro_change(None, c"jamb", "new")]).unwrap();
    assert_eq!(library.items().count(), 3);
    let plan = tree(r#"{"settings":{}}"#);
    let from = Source {
        stock: PlanRef::empty(),
        catalog: PlanRef::empty(),
        plan: plan.view(),
        templates: PlanRef::empty(),
    };
    let rows = compare(from, &library, &[]);
    let damaged = rows.iter().find(|row| row.status == Status::Damaged).unwrap();
    assert_eq!(damaged.item.as_ref(), Some(&ids[0]));
    library.commit(vec![Change { id: Some(ids[0].clone()), action: Action::Remove }]).unwrap();
    assert_eq!(library.items().count(), 2);
}

/// A live drawing and catalog for code that edits the open plan.
fn with_plan<R>(plan: &mut json::Owned, run: impl FnOnce(PlanRef<'static>) -> R) -> R {
    let mut stock = catalog();
    with_test_editor(|| {
        let editor = app();
        let _library = TemporaryCell::new(
            &editor.lib,
            crate::Library {
                data: stock.as_mut_ptr(),
                ..editor.lib.get()
            },
        );
        let _plan = TemporaryCell::new(
            &editor.doc,
            Document {
                plan: plan.as_mut_ptr(),
                instance: 31,
                ..editor.doc.get()
            },
        );
        let result = run(unsafe { PlanRef::from_raw(scene_library().data) });
        app().clear_selection();
        result
    })
}

const PROJECT: &str = r##"{"version":2,"units":"imperial",
    "levels":[{"id":"L1","name":"Floor 1","height":109,"kind":"floor"}],
    "walls":[{"id":"w1","levelId":"L1","typeId":"t1","thickness":6,"a":{"x":0,"y":0},"b":{"x":90,"y":0}}],
    "userLayers":[{"id":"9","name":"Office Notes"}],
    "customMaterials":[{"id":"m1","name":"Office brick","color":"#aa3322"}],
    "wallTypes":[{"id":"t1","name":"Office wall","main":0,"use":"exterior",
        "layers":[{"name":"Core","thickness":6,"material":"m1","role":"framing"}]}],
    "layerSets":[{"id":"s1","name":"Office view","overrides":{"roof":false,"user:9":true}}],
    "activeLayerSet":"s1",
    "settings":{"exteriorWallType":"t1","exteriorWallThickness":6,
        "textStyles":[{"id":"x1","name":"Office text","size":5}],
        "dimStyle":{"textSize":7,"layer":"user:9"},
        "textDefaults":{"size":5,"style":"x1"},
        "textMacros":[{"name":"client_name","value":"Private Client"},
            {"name":"sill_note","value":"Flash the sill %sub%"},{"name":"sub","value":"twice"},
            {"name":"area","value":"1+1","live":true}]},
    "annotations":[{"id":"n1","levelId":"L1","kind":"text","text":"General note %sub%",
        "style":"x1","at":{"x":10,"y":20}}],
    "cadBlockDefs":[{"id":"d1","name":"Sill","detail":true,
        "shapes":[{"kind":"line","layer":"user:9","pts":[{"x":0,"y":0},{"x":12,"y":3}]}],
        "texts":[{"kind":"text","text":"%sill_note%","style":"x1","size":5,"at":{"x":1,"y":4}}]}],
    "layout":{"sheets":[],"defaults":{"paper":"letter","orientation":"landscape","strip":"right","margin":0.5},
        "master":[{"id":"i1","kind":"text","text":"Office page","x":1,"y":1,"w":2,"h":1}],
        "titleBlock":{"project":"Private House","client":"Private Client","useScaleBar":true}}}"##;

const EMPTY: &str = r#"{"version":2,"units":"imperial",
    "levels":[{"id":"L9","name":"Main","height":109,"kind":"floor"}],"walls":[],
    "userLayers":[{"id":"9","name":"Something else"}],"settings":{}}"#;

fn source<'a>(stock: PlanRef<'a>) -> Source<'a> {
    Source {
        stock,
        ..unsafe { live_source() }
    }
}

/// Publish everything the open plan can share.
fn publish_all(library: &mut Library, stock: PlanRef<'_>) {
    let from = source(stock);
    let rows = compare(from, library, &[c"n1".to_owned()]);
    let changes = rows
        .iter()
        .filter(|row| row.status.publishes())
        .map(|row| Change {
            id: row.item.clone(),
            action: Action::Publish {
                kind: row.kind,
                name: row.name.clone(),
                note: CString::default(),
                content: extract(from, row.kind, row.key.as_ref().unwrap()).unwrap(),
            },
        })
        .collect();
    library.commit(changes).unwrap();
}

fn use_all(library: &Library, stock: PlanRef<'_>, choice: impl Fn(&Row) -> Option<Choice>) {
    let picks: Vec<Pick> = compare(source(stock), library, &[])
        .iter()
        .filter_map(|row| {
            Some(Pick {
                kind: row.kind,
                key: row.key.clone(),
                item: row.item.clone()?,
                choice: choice(row)?,
                version: None,
            })
        })
        .collect();
    let (mut ready, _) = unsafe { prepare(source(stock), library, &picks) }.unwrap();
    let kept: Vec<&Pick> = picks.iter().filter(|p| p.choice == Choice::Project).collect();
    let place = Place {
        level: source(stock).plan.field(c"levels").at(0).id().to_owned(),
        at: v(3., 4.),
    };
    unsafe { apply_to_plan(library, &mut ready, &kept, &picks, &place) }.unwrap();
}

fn statuses(library: &Library, stock: PlanRef<'_>) -> Vec<(Kind, Status)> {
    let rows = compare(source(stock), library, &[]);
    rows.iter().map(|row| (row.kind, row.status)).collect()
}

fn status_of(library: &Library, stock: PlanRef<'_>, name: &str) -> Status {
    let rows = compare(source(stock), library, &[]);
    rows.iter().find(|row| string(&row.name) == name).unwrap().status
}

fn library_from_project(folder: &Folder) -> Library {
    let mut library = Library::create(&folder.file("Office.hcoffice")).unwrap();
    let mut project = tree(PROJECT);
    with_plan(&mut project, |stock| {
        let before = source(stock).plan.stamp(0);
        publish_all(&mut library, stock);
        assert_eq!(source(stock).plan.stamp(0), before, "publishing only reads the plan");
        for row in compare(source(stock), &library, &[c"n1".to_owned()]) {
            assert_eq!(row.status, Status::Match, "{:?}", row.kind);
        }
    });
    library
}

#[test]
fn every_kind_moves_to_another_project_and_stays_up_to_date() {
    let folder = Folder::new();
    let library = library_from_project(&folder);
    let text = std::fs::read_to_string(folder.0.join("Office.hcoffice")).unwrap();
    assert!(!text.contains("Private"), "client and project text must not be published");
    let kinds: HashSet<Kind> = library.items().children().filter_map(Kind::read).collect();
    assert_eq!(kinds.len(), 9, "all but note types and templates: {kinds:?}");

    let mut other = tree(EMPTY);
    with_plan(&mut other, |stock| {
        use_all(&library, stock, |_| Some(Choice::Office));
        let from = source(stock);
        for (kind, status) in statuses(&library, stock) {
            assert_eq!(status, Status::Current, "{kind:?}");
        }
        let plan = from.plan;
        // The layer is added under a new ID, because 9 is another layer here.
        let layers = plan.field(c"userLayers");
        let layer = layers.children().find(|l| l.is(c"name", c"Office Notes")).unwrap();
        assert_eq!(layers.children().filter(|l| l.is(c"name", c"Office Notes")).count(), 1);
        let own = owned_text([b"user:", layer.id().to_bytes()].concat());
        assert!(plan.settings().field(c"dimStyle").is(c"layer", &own));
        let sets = plan.field(c"layerSets");
        let set = sets.children().find(|s| s.is(c"name", c"Office view")).unwrap();
        assert!(set.field(c"overrides").flag(&own) && !set.field(c"overrides").has(c"user:9"));
        let note = plan.field(c"annotations").at(0);
        assert!(note.is(c"levelId", c"L9") && note.field(c"at").num(c"x") == 3.);
        assert!(find_macro(macro_list(plan), c"area").unwrap().flag(smart_macros::LIVE));
        assert!(plan.property(c"layout.titleBlock").flag(c"useScaleBar"));
        let links = read_links(from);
        assert_eq!(links.len() as i32, library.items().count());
        // Saved, opened again and compared, everything still matches.
        let saved = plan.encode_bounded(1 << 24).unwrap();
        let again = json::Owned::from_bytes(saved.as_bytes()).unwrap();
        let from = Source { plan: again.view(), ..from };
        for row in compare(from, &library, &[]) {
            assert_eq!(row.status, Status::Current, "{:?}", row.kind);
        }
    });
}

#[test]
fn status_follows_changes_on_either_side() {
    let folder = Folder::new();
    let mut library = library_from_project(&folder);
    let mut other = tree(EMPTY);
    with_plan(&mut other, |stock| {
        use_all(&library, stock, |_| Some(Choice::Office));
        let set_macro = |name: &CStr, value: &CStr| {
            let mut plan = unsafe { PlanEdit::from_raw(plan()) };
            let mut settings = plan.field(c"settings");
            let mut list = settings.field(c"textMacros");
            let at = list.view().children().position(|row| row.is(c"name", name)).unwrap();
            list.at(at as i32).set_text(c"value", value);
        };
        let id = |library: &Library, name| library.named(Kind::Macro, name).id().to_owned();
        let (sub, sill) = (id(&library, c"sub"), id(&library, c"sill_note"));
        library.commit(vec![macro_change(Some(&sub), c"sub", "three times")]).unwrap();
        assert_eq!(status_of(&library, stock, "sub"), Status::Behind);
        set_macro(c"sill_note", c"Local wording");
        assert_eq!(status_of(&library, stock, "sill_note"), Status::Changed);
        library.commit(vec![macro_change(Some(&sill), c"sill_note", "Office wording")]).unwrap();
        assert_eq!(status_of(&library, stock, "sill_note"), Status::Conflict);

        // Keeping the project's text settles this version, not the next one.
        use_all(&library, stock, |row| (row.status == Status::Conflict).then_some(Choice::Project));
        assert_eq!(status_of(&library, stock, "sill_note"), Status::Changed);
        assert_eq!(status_of(&library, stock, "sub"), Status::Behind);
        library.commit(vec![macro_change(Some(&sill), c"sill_note", "Office again")]).unwrap();
        assert_eq!(status_of(&library, stock, "sill_note"), Status::Conflict);

        // Keep both: the office one gets its own name and link.
        use_all(&library, stock, |row| (row.status == Status::Conflict).then_some(Choice::Both));
        let list = macro_list(source(stock).plan);
        assert!(find_macro(list, c"sill_note").unwrap().is(c"value", c"Local wording"));
        assert!(find_macro(list, c"sill_note_2").unwrap().is(c"value", c"Office again"));
        assert_eq!(status_of(&library, stock, "sill_note_2"), Status::Current);
        assert_eq!(status_of(&library, stock, "sill_note"), Status::ProjectOnly);
        use_all(&library, stock, |row| (row.status == Status::Behind).then_some(Choice::Office));
        assert!(find_macro(list, c"sub").unwrap().is(c"value", c"three times"));
    });
}

#[test]
fn keeping_both_renames_references_in_the_items_added_with_it() {
    let folder = Folder::new();
    let library = library_from_project(&folder);
    let mut other = tree(
        r#"{"version":2,"levels":[{"id":"L9","name":"Main"}],"walls":[],
        "settings":{"textMacros":[{"name":"sub","value":"my own"}]}}"#,
    );
    with_plan(&mut other, |stock| {
        assert_eq!(status_of(&library, stock, "sub"), Status::Conflict);
        use_all(&library, stock, |row| match (row.kind, row.status) {
            (_, Status::Conflict) => Some(Choice::Both),
            (Kind::Macro | Kind::Detail | Kind::Note, Status::OfficeOnly) => Some(Choice::Office),
            _ => None,
        });
        let plan = source(stock).plan;
        let list = macro_list(plan);
        assert!(find_macro(list, c"sub").unwrap().is(c"value", c"my own"));
        assert!(find_macro(list, c"sub_2").unwrap().is(c"value", c"twice"));
        let sill = find_macro(list, c"sill_note").unwrap();
        assert!(sill.is(c"value", c"Flash the sill %sub_2%"));
        assert!(plan.field(c"annotations").at(0).is(c"text", c"General note %sub_2%"));
        assert_eq!(list.count(), 4, "the detail reuses the macros that came with it");
        for (kind, status) in statuses(&library, stock) {
            if matches!(kind, Kind::Detail | Kind::Note) {
                assert_eq!(status, Status::Current, "{kind:?}");
            }
        }
    });
}

#[test]
fn updates_replace_in_place_and_walls_follow_their_type() {
    let folder = Folder::new();
    let mut library = library_from_project(&folder);
    let mut project = tree(PROJECT);
    let mut newer = tree(&PROJECT.replace("\"thickness\":6,\"material\"", "\"thickness\":8,\"material\"").replace("\"x\":12,\"y\":3", "\"x\":24,\"y\":3"));
    with_plan(&mut project, |stock| use_all(&library, stock, |_| Some(Choice::Office)));
    with_plan(&mut newer, |stock| publish_all(&mut library, stock));
    with_plan(&mut project, |stock| {
        let behind: Vec<_> = statuses(&library, stock)
            .into_iter()
            .filter(|(_, status)| *status == Status::Behind)
            .map(|(kind, _)| kind)
            .collect();
        assert_eq!(behind, [Kind::WallType, Kind::Detail]);
        use_all(&library, stock, |row| (row.status == Status::Behind).then_some(Choice::Office));
        let plan = source(stock).plan;
        assert_eq!(plan.field(c"wallTypes").count(), 1);
        assert!(plan.field(c"wallTypes").at(0).is(c"id", c"t1"));
        assert_eq!(plan.field(c"walls").at(0).num(c"thickness"), 8.);
        assert_eq!(plan.settings().num(c"exteriorWallThickness"), 8.);
        let defs = plan.field(c"cadBlockDefs");
        assert_eq!(defs.count(), 1);
        assert!(defs.at(0).is(c"id", c"d1") && defs.at(0).is(c"name", c"Sill"));
        let end = defs.at(0).field(c"shapes").at(0).field(c"pts").at(1);
        assert_eq!(end.num(c"x"), 24.);
        assert!(statuses(&library, stock).iter().all(|(_, status)| *status == Status::Current));
    });
}

#[test]
fn content_and_not_the_name_decides_what_is_the_same() {
    let folder = Folder::new();
    let library = library_from_project(&folder);
    let renamed = PROJECT.replace("\"Sill\"", "\"My sill\"").replace("\"id\":\"m1\"", "\"id\":\"zz\"").replace("\"material\":\"m1\"", "\"material\":\"zz\"");
    let mut other = tree(&renamed);
    with_plan(&mut other, |stock| {
        let rows = compare(source(stock), &library, &[]);
        let detail = rows.iter().find(|row| row.kind == Kind::Detail).unwrap();
        assert_eq!(detail.status, Status::Match);
        assert_eq!((string(&detail.name), string(&detail.office_name)), ("My sill".into(), "Sill".into()));
        let wall = rows.iter().find(|row| row.kind == Kind::WallType).unwrap();
        assert_eq!(wall.status, Status::Match, "a finish is compared by content, not ID");
    });
    let mut different = tree(&PROJECT.replace("#aa3322", "#aa3323"));
    with_plan(&mut different, |stock| {
        assert_eq!(status_of(&library, stock, "Office wall"), Status::Conflict);
    });
}

#[test]
fn links_are_small_checked_and_pruned() {
    let mut plan = tree(
        r#"{"settings":{"textMacros":[{"name":"a","value":"x"}]},"officeStandards":{"links":[
        {"kind":"macro","key":"a","item":"i1","version":2,"hash":"0123456789abcdef"},
        {"kind":"macro","key":"a","item":"i2","version":2,"hash":"0123456789abcdef"},
        {"kind":"macro","key":"gone","item":"i3","version":1,"hash":"0123456789abcdef"},
        {"kind":"detail","key":"d","item":"i4","version":-1,"hash":"0123456789abcdef"},
        {"kind":"wall-type","key":"w","item":"i5","version":1,"hash":"nonsense"},
        {"kind":"other","key":"a","item":"i6","version":1,"hash":"0123456789abcdef"}, 5]}}"#,
    );
    let from = Source {
        stock: PlanRef::empty(),
        catalog: PlanRef::empty(),
        plan: plan.view(),
        templates: PlanRef::empty(),
    };
    let links = read_links(from);
    assert_eq!(links.iter().map(|l| string(&l.item)).collect::<Vec<_>>(), ["i1", "i3"]);
    write_links(plan.edit(), &links);
    assert_eq!(plan.view().field(LINKS).field(c"links").count(), 1);
    write_links(plan.edit(), &[]);
    assert!(!plan.view().has(LINKS));
}

#[test]
fn templates_leave_out_the_job() {
    let mut project = tree(
        &PROJECT.replace("\"settings\":{", "\"redlines\":{\"files\":[]},\"revisionSets\":[1],\"settings\":{\"latitude\":51.5,"),
    );
    with_plan(&mut project, |stock| {
        for building in [false, true] {
            let content = drawing_template(source(stock), building).unwrap();
            let plan = content.view().field(c"plan");
            assert_eq!(plan.field(c"walls").count(), i32::from(building));
            assert!(!plan.has(c"redlines") && !plan.has(c"revisionSets") && !plan.has(LINKS));
            assert_eq!(plan.settings().num(c"latitude"), 39.1);
            let text = content.view().encode_bounded(1 << 24).unwrap();
            assert!(!String::from_utf8_lossy(text.as_bytes()).contains("Private"));
            assert!(unsafe { cleaned(stock, Kind::Template, c"T", content.view()) }.is_some());
        }
        let words = project_words(source(stock).plan);
        assert_eq!(words, ["private client", "private house"]);
        let note = tree(r#"{"a":[{"text":"For PRIVATE CLIENT only"}]}"#);
        assert!(mentions(note.view(), &words));
        assert!(!mentions(tree(r#"{"a":"client"}"#).view(), &words));
    });
}

fn export(rows: &[(&str, &str, bool)]) -> json::Owned {
    let mut file = json::Owned::empty_object();
    let mut edit = file.edit();
    let mut list = edit.ensure_array(c"Macros");
    for (name, value, eval) in rows {
        let mut row = list.append_object();
        row.set_text(c"Name", &owned_text(*name));
        row.set_text(c"Value", &owned_text(*value));
        row.set_flag(c"ShouldEval", *eval);
    }
    file
}

#[test]
fn macro_exports_are_merged_by_content() {
    let folder = Folder::new();
    let mut library = Library::create(&folder.file("Office.hcoffice")).unwrap();
    let first = export(&[
        ("same", "Text", false),
        ("differs", "One", false),
        ("size", "obj.width.round('in')", true),
        ("by_hand", "system('ignored')", true),
        ("client_name", "Somebody", false),
        ("client_phone", "555", false),
        ("bad name!", "x", false),
    ]);
    let second = export(&[
        ("same", "Text", false),
        ("differs", "Two", false),
        ("size", "obj.width.round('in')", true),
        ("extra", "More", false),
    ]);
    let mut import = Import::default();
    import.read(&library, first.view()).unwrap();
    import.read(&library, second.view()).unwrap();
    assert!(import.read(&library, tree("{}").view()).is_none());
    let counts = import.counts;
    assert_eq!((counts.read, counts.added, counts.same, counts.differ), (11, 6, 2, 1));
    assert_eq!((counts.manual, counts.left_out), (1, 2));
    assert_eq!(import.private_names(), ["client_phone"]);
    import.drop_names(&["client_phone".to_owned()]);
    let changes = import.changes(&[Choice::Both], c"");
    library.commit(changes).unwrap();
    assert_eq!(library.items().count(), 6);
    let text = |name| library.named(Kind::Macro, name).field(c"content");
    assert!(text(c"differs").is(c"value", c"One") && text(c"differs_2").is(c"value", c"Two"));
    assert!(text(c"size").flag(smart_macros::LIVE));
    assert!(unusable(Kind::Macro, c"by_hand", text(c"by_hand")).is_some());

    // The same files again add nothing, and a new wording is a conflict.
    let mut again = Import::default();
    again.read(&library, second.view()).unwrap();
    assert_eq!((again.counts.added, again.counts.same, again.counts.differ), (0, 3, 1));
    let id = library.named(Kind::Macro, c"differs").id().to_owned();
    assert_eq!(again.clashes[0].item.as_ref(), Some(&id));
    library.commit(again.changes(&[Choice::Office], c"")).unwrap();
    assert_eq!(value(&library, &id), c"Two");
    assert_eq!(Library::older(library.item(&id)).len(), 1);
}

#[test]
fn differences_read_as_plain_sentences() {
    let lines = |text: &[&str]| text.iter().map(|t| t.to_string()).collect::<Vec<_>>();
    let before = lines(&["Text size: 5", "Bold: No", "Gone"]);
    let after = lines(&["Text size: 6", "Bold: No", "New"]);
    assert_eq!(
        describe::differences(&before, &after),
        ["Text size: 5 becomes 6", "Removed: Gone", "Added: New"]
    );
    assert!(describe::differences(&before, &before).is_empty());
}

#[test]
fn hostile_content_is_refused() {
    let mut plan = tree(EMPTY);
    with_plan(&mut plan, |stock| {
        for (kind, content) in [
            (Kind::Macro, r#"{"value":5}"#),
            (Kind::Macro, r#"{"value":"(((","live":true}"#),
            (Kind::Detail, r#"{"cadBlockDefs":[{"id":"a"}]}"#),
            (Kind::Template, r#"{"plan":{"levels":{}}}"#),
            (Kind::WallType, r#"{"walls":[5]}"#),
            (Kind::TextStyle, r#"{"row":[]}"#),
            (Kind::LayerSet, r#"{"overrides":7}"#),
            (Kind::TitleBlock, r#"{"defaults":5,"master":7}"#),
            (Kind::Note, r#"{"annotations":{}}"#),
        ] {
            let content = tree(content);
            let safe = unsafe { cleaned(stock, kind, c"x", content.view()) };
            assert!(safe.is_none(), "{kind:?}");
            describe::describe(stock, kind, content.view());
            meaning(stock, kind, content.view());
        }
        // A finish that is based on itself must not loop.
        let circle = tree(
            r#"{"walls":[{"layers":[{"thickness":4,"material":"a"}]}],
            "customMaterials":[{"id":"a","basedOn":"b"},{"id":"b","basedOn":"a"}]}"#,
        );
        meaning(stock, Kind::WallType, circle.view());
    });
}

/// Opt-in: compares private macro exports and prints counts only.
#[test]
fn sample_macro_exports_dedupe() {
    let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
        return;
    };
    let mut files = vec![];
    let mut folders = vec![std::path::PathBuf::from(root)];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() && folders.len() < 1000 {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
                files.push(path);
            }
        }
    }
    let find = |part: &str| {
        files.iter().find(|f| f.to_string_lossy().to_uppercase().contains(part)).cloned()
    };
    let (Some(first), Some(second)) = (find("ALL DETAILS"), find("NEW TEMPLATE")) else {
        return;
    };
    let read = |path: &std::path::Path| {
        json::Owned::from_bytes(&std::fs::read(path).unwrap()).unwrap()
    };
    let folder = Folder::new();
    let mut library = Library::create(&folder.file("Office.hcoffice")).unwrap();
    let mut import = Import::default();
    import.read(&library, read(&first).view()).unwrap();
    println!("First export: {:?}", import.counts);
    let choices = vec![Choice::Office; import.clashes.len()];
    library.commit(import.changes(&choices, c"")).unwrap();
    let mut import = Import::default();
    import.read(&library, read(&second).view()).unwrap();
    println!("Second export: {:?}", import.counts);
    println!("Conflicts: {}", import.clashes.len());
    assert_eq!((import.counts.same, import.counts.differ), (207, 5));
}

/// Saves from other processes, started by the next test.
#[test]
fn office_writer_process() {
    let Some(file) = std::env::var_os("HOMECRAFT_OFFICE_WRITER") else {
        return;
    };
    let units: Vec<u16> = file.encode_wide().collect();
    save_many(&DrawingPath::new(&units).unwrap(), &format!("p{}", std::process::id()));
}

/// Add five items. Waiting is the only reason to try again.
fn save_many(path: &DrawingPath, writer: &str) {
    let mut library = Library::load(path).unwrap();
    for n in 0..5 {
        let name = owned_text(format!("{writer}_{n}"));
        let mut tries = 0;
        while let Err(refusal) = library.commit(vec![macro_change(None, &name, "text")]) {
            assert_eq!(refusal, Refusal::Fault(Fault::Busy));
            tries += 1;
            assert!(tries < 20);
        }
    }
}

#[test]
fn separate_processes_and_readers_share_one_file() {
    let folder = Folder::new();
    let path = folder.file("Office.hcoffice");
    Library::create(&path).unwrap();
    let start = || {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "office_standards::tests::office_writer_process"])
            .env("HOMECRAFT_OFFICE_WRITER", folder.0.join("Office.hcoffice"))
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap()
    };
    let mut writers = [start(), start(), start()];
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        let reader = scope.spawn(|| {
            let mut faults = vec![];
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                faults.extend(Library::load(&path).err());
            }
            faults
        });
        let own = scope.spawn(|| save_many(&path, "own"));
        let ended = writers.each_mut().map(|child| child.wait().unwrap().success());
        let own = own.join();
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(reader.join().unwrap(), []);
        assert!(own.is_ok() && ended == [true; 3], "{ended:?}");
    });
    assert_eq!(Library::load(&path).unwrap().items().count(), 20);
}

#[test]
fn files_left_by_a_crash_do_not_block_a_save() {
    let folder = Folder::new();
    let path = folder.file("Office.hcoffice");
    let mut library = Library::create(&path).unwrap();
    let id = std::process::id();
    let left = [
        format!("Office.hcoffice.{id}.tmp"),
        format!("Office.hcoffice.bak.{id}.tmp"),
        "Office.hcoffice.4.tmp".to_owned(),
        "Office.hcoffice.lock".to_owned(),
    ];
    let other = ["Other.hcoffice.4.tmp", "Office.hcoffice.notes.tmp"];
    for name in left.iter().map(String::as_str).chain(other) {
        std::fs::write(folder.0.join(name), "half").unwrap();
    }
    library.commit(vec![macro_change(None, c"sill", "text")]).unwrap();
    for name in &left {
        assert!(!folder.0.join(name).exists(), "{name}");
    }
    assert!(other.iter().all(|name| folder.0.join(name).exists()));
}

#[test]
fn recovery_never_replaces_a_library_that_somebody_repaired() {
    let folder = Folder::new();
    let path = folder.file("Office.hcoffice");
    let mut library = Library::create(&path).unwrap();
    library.commit(vec![macro_change(None, c"sill", "one")]).unwrap();
    library.commit(vec![macro_change(None, c"head", "two")]).unwrap();
    std::fs::write(folder.0.join("Office.hcoffice"), "{").unwrap();
    // Two people are asked. The first answers, and saves more work.
    let mut first = Library::recover(&path).unwrap();
    first.commit(vec![macro_change(None, c"jamb", "three")]).unwrap();
    let second = Library::recover(&path).unwrap();
    assert_eq!(second.items().count(), 2);
    assert_eq!(Library::load(&path).unwrap().items().count(), 2);
    assert!(!folder.0.join("Office.hcoffice.damaged2").exists());
}

#[test]
fn a_new_item_never_replaces_another_with_the_same_name() {
    let folder = Folder::new();
    let mut library = library_from_project(&folder);
    let sill = library.named(Kind::Macro, c"sill_note").id().to_owned();
    let mut project = tree(EMPTY);
    with_plan(&mut project, |stock| {
        use_all(&library, stock, |row| (row.kind == Kind::Macro).then_some(Choice::Office));
        let mut live = unsafe { PlanEdit::from_raw(plan()) };
        let mut settings = live.field(c"settings");
        let mut list = settings.field(c"textMacros");
        for i in 0..list.view().count() {
            if list.view().at(i).is(c"name", c"sill_note") {
                list.at(i).set_text(c"value", c"Local wording");
            }
        }
        // Keep both, and then share the project's own one as well.
        use_all(&library, stock, |row| {
            (row.status == Status::Changed).then_some(Choice::Both)
        });
        let rows = compare(source(stock), &library, &[]);
        let row = rows.iter().find(|row| string(&row.name) == "sill_note").unwrap();
        assert_eq!(row.status, Status::ProjectOnly);
        let form = publishing::Form::new(source(stock), &library, [(row, true)].into_iter(), &[]);
        let batch = form.collect(source(stock), &library, &[]).unwrap();
        library.commit(batch.changes(&library).unwrap()).unwrap();
        let office = library.item(&sill);
        assert!(office.field(c"content").is(c"value", c"Flash the sill %sub%"));
        assert_eq!(office.num(c"version"), 1.);
        assert!(!library.named(Kind::Macro, c"sill_note_2").is_null());
    });
}

const ASSEMBLY: &str = r##"{"version":2,"units":"imperial",
    "levels":[{"id":"B","name":"Basement","kind":"basement","elevation":-108,"height":96,"floorThickness":4},
        {"id":"L1","name":"Main","kind":"floor","elevation":0,"height":96,"floorThickness":12,"assemblyId":"a1_f_1"},
        {"id":"L2","name":"Upper","kind":"floor","elevation":108,"height":96,"floorThickness":12,"roofAssemblyId":"a1_r_1"}],
    "walls":[{"id":"w1","levelId":"L1","typeId":"T","thickness":6,"height":96,"a":{"x":0,"y":0},"b":{"x":90,"y":0}}],
    "roofPlanes":[{"id":"p1","levelId":"L2","pitch":0,"thickness":8,"rafterDepth":5.5,"framing":"rafters","material":"old"}],
    "wallTypes":[{"id":"T","name":"Studio wall","use":"exterior","main":1,"layers":[
        {"id":"l1","name":"Siding","material":"siding","thickness":0.5,"role":"cladding"},
        {"id":"l2","name":"2x6 studs","material":"lumber-spf","thickness":5.5,"role":"framing","stud":"2x6",
            "spacing":16,"insulation":true,"r":20,"code":"X9","note":"Full depth batts","unitCost":3}]}],
    "settings":{"exteriorWallType":"T","exteriorWallThickness":6},
    "assemblies":[{"id":"a1_w_1","kind":"wall","mark":"W1","typeId":"T","description":"Typical wall"},
        {"id":"a1_f_1","kind":"floor","mark":"F1","name":"Joist floor","layers":[
            {"id":"lb","name":"Deck","material":"plywood","thickness":0.75,"role":"standard"},
            {"id":"lc","name":"Joists","material":"lumber-spf","thickness":9.25,"role":"framing","stud":"2x10","spacing":12,"r":30}]},
        {"id":"a1_r_1","kind":"roof","mark":"R1","name":"Rafter roof","layers":[
            {"id":"lf","name":"Foam","material":"insulation","thickness":2,"role":"standard","r":13},
            {"id":"lg","name":"Rafters","material":"lumber-spf","thickness":7.25,"role":"framing","stud":"2x8","spacing":16}]}]}"##;

fn token(stock: PlanRef<'_>, name: &str) -> String {
    crate::construction::token_text(source(stock).plan, name.as_bytes()).unwrap_or_default()
}

#[test]
fn wall_types_keep_assembly_links_and_layer_values() {
    let folder = Folder::new();
    let mut library = Library::create(&folder.file("Office.hcoffice")).unwrap();
    let publish = |library: &mut Library, text: &str| {
        with_plan(&mut tree(text), |stock| {
            let from = source(stock);
            let id = library.named(Kind::WallType, c"Studio wall").id().to_owned();
            let change = Change {
                id: Some(id).filter(|id| !id.is_empty()),
                action: Action::Publish {
                    kind: Kind::WallType,
                    name: c"Studio wall".to_owned(),
                    note: CString::default(),
                    content: extract(from, Kind::WallType, c"T").unwrap(),
                },
            };
            library.commit(vec![change]).unwrap();
        });
    };
    publish(&mut library, ASSEMBLY);
    let mut project = tree(ASSEMBLY);
    with_plan(&mut project, |stock| use_all(&library, stock, |_| Some(Choice::Office)));
    // The office version comes from a project with other layer IDs.
    let newer = ASSEMBLY
        .replace("\"l1\"", "\"z1\"")
        .replace("\"l2\"", "\"z2\"")
        .replace("\"r\":20", "\"r\":23")
        .replace("\"thickness\":5.5,\"role\"", "\"thickness\":7.5,\"role\"");
    publish(&mut library, &newer);
    with_plan(&mut project, |stock| {
        assert_eq!(status_of(&library, stock, "Studio wall"), Status::Behind);
        use_all(&library, stock, |row| (row.status == Status::Behind).then_some(Choice::Office));
        crate::construction::clean(unsafe { PlanEdit::from_raw(plan()) });
        let plan = source(stock).plan;
        let layer = plan.field(c"wallTypes").at(0).field(c"layers").at(1);
        assert_eq!((layer.num(c"r"), layer.num(c"unitCost")), (23., 3.));
        assert!(layer.is(c"note", c"Full depth batts") && layer.is(c"code", c"X9"));
        assert_eq!(plan.field(c"walls").at(0).num(c"thickness"), 8.);
        assert_eq!(plan.settings().num(c"exteriorWallThickness"), 8.);
        assert_eq!(token(stock, "assembly.a1_w_1.mark"), "W1");
        assert_eq!(token(stock, "assembly.a1_w_1.l2.r"), "R-23");
        assert_eq!(status_of(&library, stock, "Studio wall"), Status::Current);
        let lines = |r: f64| {
            let mut side = extract(source(stock), Kind::WallType, c"T").unwrap();
            let mut edit = side.edit();
            let mut row = edit.field(c"walls").into_at(0);
            row.field(c"layers").at(1).set_number(c"r", r);
            describe::describe(stock, Kind::WallType, side.view())
        };
        assert_eq!(
            describe::differences(&lines(20.), &lines(23.)),
            ["Layer 2, R-value: 20 becomes 23"]
        );
    });
}

#[test]
fn assemblies_move_and_update_with_their_layers_and_links() {
    let folder = Folder::new();
    let mut library = Library::create(&folder.file("Office.hcoffice")).unwrap();
    with_plan(&mut tree(ASSEMBLY), |stock| publish_all(&mut library, stock));
    let mut other = tree(EMPTY);
    with_plan(&mut other, |stock| {
        // The wall assembly brings its wall type along.
        use_all(&library, stock, |row| (row.kind == Kind::Assembly).then_some(Choice::Office));
        let plan = source(stock).plan;
        let rows = plan.field(c"assemblies");
        assert_eq!(rows.children().map(|r| string(r.text(c"mark"))).collect::<Vec<_>>(), ["W1", "F1", "R1"]);
        let wall = plan.field(c"wallTypes").find_id(rows.at(0).text(c"typeId"));
        assert!(wall.is(c"name", c"Studio wall"));
        assert_eq!(wall.field(c"layers").at(1).num(c"r"), 20.);
        assert_eq!(rows.at(1).field(c"layers").at(1).num(c"r"), 30.);
        for (kind, status) in statuses(&library, stock) {
            let used = matches!(kind, Kind::Assembly | Kind::WallType);
            assert_eq!(status == Status::Current, used, "{kind:?} {status:?}");
        }
    });

    let mut project = tree(&ASSEMBLY.replace("\"mark\":\"F1\"", "\"mark\":\"F7\""));
    with_plan(&mut project, |stock| {
        // Another mark is not another assembly.
        assert_eq!(status_of(&library, stock, "Floor: Joist floor"), Status::Match);
        use_all(&library, stock, |row| (row.kind == Kind::Assembly).then_some(Choice::Office));
    });
    let newer = ASSEMBLY
        .replace("\"lc\"", "\"zc\"")
        .replace("\"thickness\":9.25", "\"thickness\":11.25")
        .replace("2x10", "2x12")
        .replace("\"thickness\":7.25", "\"thickness\":9.25");
    with_plan(&mut tree(&newer), |stock| publish_all(&mut library, stock));
    with_plan(&mut project, |stock| {
        assert_eq!(status_of(&library, stock, "Floor: Joist floor"), Status::Behind);
        assert_eq!(status_of(&library, stock, "Wall: Studio wall"), Status::Current);
        use_all(&library, stock, |row| (row.status == Status::Behind).then_some(Choice::Office));
        let plan = source(stock).plan;
        let level = plan.field(c"levels").at(1);
        assert!(level.is(c"assemblyId", c"a1_f_1"));
        assert_eq!(level.num(c"floorThickness"), 12.);
        assert!(level.field(c"framing").is(c"floorSize", c"2x12"));
        assert_eq!(plan.field(c"roofPlanes").at(0).num(c"thickness"), 11.25);
        assert_eq!(token(stock, "assembly.a1_f_1.mark"), "F7");
        assert_eq!(token(stock, "assembly.a1_f_1.lc.r"), "R-30");
        assert_eq!(status_of(&library, stock, "Floor: Joist floor"), Status::Current);
    });
}

#[test]
fn templates_leave_out_prices_and_job_lists() {
    let mut project = tree(&PROJECT.replace(
        "\"settings\":{",
        "\"costs\":{\"wall\":4},\"materialsLists\":[{\"id\":\"m\"}],\"materialsListRows\":[{\"id\":\"r\"}],\"renovationBase\":{\"path\":\"x\"},\"settings\":{",
    ));
    with_plan(&mut project, |stock| {
        let content = drawing_template(source(stock), true).unwrap();
        let plan = content.view().field(c"plan");
        for key in [c"costs", c"materialsLists", c"materialsListRows", c"renovationBase"] {
            assert!(!plan.has(key), "{key:?}");
        }
    });
}

#[test]
fn a_hostile_library_opens_quickly() {
    let mut finishes = vec![];
    for i in 0..9 {
        let next = format!("\"m{}\",", i + 1).repeat(24);
        finishes.push(format!(r#"{{"id":"m{i}","list":[{}0]}}"#, next));
    }
    finishes.push(r#"{"id":"m9","name":"last"}"#.into());
    let content = format!(
        r#"{{"walls":[{{"layers":[{{"thickness":4,"material":"m0"}}]}}],"customMaterials":[{}]}}"#,
        finishes.join(",")
    );
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        send.send(meaning(PlanRef::empty(), Kind::WallType, tree(&content).view()))
    });
    assert!(receive.recv_timeout(std::time::Duration::from_secs(5)).is_ok());

    let rows: Vec<String> =
        (0..200_000).map(|i| format!(r#"{{"Name":"m{i}","Value":"x","ShouldEval":false}}"#)).collect();
    let file = tree(&format!(r#"{{"Macros":[{}]}}"#, rows.join(",")));
    let folder = Folder::new();
    let library = Library::create(&folder.file("Office.hcoffice")).unwrap();
    assert!(Import::default().read(&library, file.view()).is_none());
}
