use super::archive::fixture::Builder;
use super::*;
use crate::binary_plan::layout_pages::tests::{
    camera_view, layout_bytes, page_line, page_text, plan_view, view_box, PLAN_ID,
};
use crate::binary_plan::tests::{counted, put, record, seal};

const FLOOR_ID: [u8; 16] = [
    0x39, 0xbb, 0xcf, 0x49, 0x05, 0x67, 0xf0, 0x4c, 0x91, 0x67, 0x97, 0xa5, 0xff, 0x26, 0xca, 0x52,
];

fn put_line(r: &mut [u8], at: usize, a: V, b: V) {
    let len = dist(a, b);
    let row = [a.x, a.y, (b.x - a.x) / len, (b.y - a.y) / len, len];
    for (i, n) in row.into_iter().enumerate() {
        put(r, at + 8 * i, n.to_le_bytes());
    }
}

fn detail(name: &str, key: [u8; 20]) -> Vec<u8> {
    let mut line = record(31, 360);
    put_line(&mut line, 320, v(2., 5.), v(18., 5.));
    let mut view = record(79, 60);
    view.extend(u32::MAX.to_le_bytes());
    view.extend(counted(name));
    view.extend([0; 9]);
    view.extend(b"\x02\0\0\0mm\0");
    view.extend(key);
    view.extend([0; 40]);
    view.extend(line);
    seal(&mut view);
    view
}

/// A one-floor building, or only its CAD details.
fn plan_bytes(building: bool, details: &[Vec<u8>]) -> Vec<u8> {
    let mut floor = record(30, 40);
    put(&mut floor, 12, FLOOR_ID);
    let corners = [v(0., 0.), v(200., 0.), v(200., 140.), v(0., 140.)];
    for i in 0..if building { 4 } else { 0 } {
        let mut wall = record(6, 8);
        let mut line = record(31, 97);
        put_line(&mut line, 50, corners[i], corners[(i + 1) % 4]);
        wall.extend(line);
        seal(&mut wall);
        floor.extend(wall);
    }
    for detail in details {
        floor.extend(detail);
    }
    seal(&mut floor);
    let mut file = vec![1, 0xca];
    file.resize(14, 0);
    put(&mut file, 2, 3810u32.to_le_bytes());
    file.extend(floor);
    file
}

/// A 24-bit picture of one color, large enough for the photo reader.
fn picture(color: [u8; 3]) -> Vec<u8> {
    let side = 32u32;
    let size = side * side * 3;
    let mut out = b"BM".to_vec();
    out.extend((54 + size).to_le_bytes());
    out.extend([0; 4]);
    out.extend(54u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend(side.to_le_bytes());
    out.extend(side.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.extend([0; 4]);
    out.extend(size.to_le_bytes());
    out.extend([0; 16]);
    for _ in 0..side * side {
        out.extend(color);
    }
    out
}

const DXF: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n1\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n24\n21\n12\n0\nENDSEC\n0\nEOF\n";

const KEY: [u8; 20] = [3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 1, 0, 0, 0];

fn layout() -> Vec<u8> {
    let scale = 1. / 48.;
    let offset = v(5. - 100. * scale, 4. - 70. * scale);
    let front = camera_view([
        scale, 0., 0., 5., 0., 0., -scale, 5., 0., -2., 0., -1301., 0., 0., 0., 1.,
    ]);
    let size = v(10., 8.);
    layout_bytes(
        v(24., 36.),
        &[
            view_box(1, PLAN_ID, plan_view(scale, offset), 1, [0; 20], v(-16., -4.), size),
            view_box(1, PLAN_ID, front, -1, [0; 20], v(2., -4.), size),
            view_box(2, [8; 16], plan_view(1. / 12., v(2., 2.)), 0, KEY, v(0., 0.), v(4., 4.)),
            view_box(2, [7; 16], plan_view(scale, offset), 1, [0; 20], v(-16., -4.), size),
            page_line(0, v(-17., -11.), v(1., 0.), 34.),
            page_text(1, v(2., 11.), v(3., 0.2), "FLOOR PLAN"),
            record(252, 100),
        ],
        &[("T", "TEMPLATE", ""), ("A-#", "PLANS", ""), ("D-1", "DETAILS", "Typical")],
        &[
            (PLAN_ID, "C:\\work\\plans\\House.plan"),
            ([8; 16], "C:\\work\\plans\\Details.plan"),
            ([7; 16], "C:\\work\\plans\\Barn.plan"),
        ],
    )
}

fn resource(id: &str, name: &str, ext: &str, marker: &str, missing: bool) -> String {
    format!(
        r#"{{"resource":{{"id":"{id}","name":"{name}","extension":"{ext}"}},"missing":{missing},"markers":[{{"key":"{marker}","value":""}}]}}"#
    )
}

fn project() -> Vec<u8> {
    let resources = [
        resource("p1", "House", ".plan", "", false),
        resource("p2", "Details", ".plan", "", false),
        resource("l1", "House", ".layout", "", false),
        resource("t1", "Brick", ".bmp", "texture", false),
        resource("t2", "Brick copy", ".bmp", "texture", false),
        resource("n1", "Brick bumps", ".bmp", "normal_map", false),
        resource("b1", "Hills", ".bmp", "backdrop", false),
        resource("x1", "Lost stone", ".jpg", "texture", true),
        resource("f1", "Library folder", ".cavirtualfolder", "", false),
    ];
    let files = [
        ("plans/House.plan", "p1"),
        ("plans/Details.plan", "p2"),
        ("House.layout", "l1"),
        ("textures/brick.bmp", "t1"),
        ("textures/brick2.bmp", "t2"),
        ("textures/bumps.bmp", "n1"),
        ("images/hills.bmp", "b1"),
        ("textures/stone.jpg", "x1"),
        ("Library folder.cavirtualfolder", "f1"),
    ];
    let files = files.map(|(path, id)| {
        format!(r#"{{"file":"C:\\work\\{}","resource_id":"{id}"}}"#, path.replace('/', "\\\\"))
    });
    let manifest = format!(
        r#"{{"resources":[{}],"exported_files":[{}],"missing_resource_parents":[],"parent_child_metadata_connections":[
        {{"id":"p1","name":"House","children":[{{"id":"m1","name":""}},{{"id":"b1","name":"Hills"}},{{"id":"l1","name":"House"}},{{"id":"x1","name":"Lost stone"}}]}},
        {{"id":"m1","name":"Brick wall","children":[{{"id":"t1","name":"Brick"}},{{"id":"t2","name":"Brick copy"}},{{"id":"m1","name":"loop"}}]}},
        {{"id":"p2","name":"Details","children":[{{"id":"t1","name":"Brick"}}]}},
        {{"id":"l1","name":"House","children":[{{"id":"p2","name":"Details"}}]}}]}}"#,
        resources.join(","),
        files.join(",")
    );
    let wrong = crc32(b"other");
    let mut zip = Builder::default();
    zip.stored("manifest.json", manifest.as_bytes())
        .stored("plans/House.plan", &plan_bytes(true, &[detail("Sill", [4; 20])]))
        .stored("plans/Details.plan", &plan_bytes(false, &[detail("Jamb", KEY)]))
        .stored("plans/Cut short.plan", &plan_bytes(true, &[])[..300])
        .stored("House.layout", &layout())
        .stored("textures/brick.bmp", &picture([40, 60, 150]))
        .stored("textures/brick2.bmp", &picture([40, 60, 150]))
        .stored("textures/bumps.bmp", &picture([255, 128, 128]))
        .stored("images/hills.bmp", &picture([200, 120, 60]))
        .stored("linked/Bracket.dxf", DXF.as_bytes())
        .stored("a/Notes.pdf", b"%PDF-1.4 first")
        .stored("b/Notes.pdf", b"%PDF-1.4 second")
        .stored("b/notes.PDF", b"%PDF-1.4 same name")
        .stored("../outside.pdf", b"%PDF-1.4 escape")
        .stored("C:/Windows/absolute.pdf", b"%PDF-1.4 escape")
        .stored("tool.sbsar", b"unknown")
        .raw("textures/broken.bmp", 0, &picture([1, 2, 3]), 3126, wrong);
    zip.finish()
}

/// A private folder that goes away with the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("hc-project-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn save(&self, bytes: &[u8]) -> PathBuf {
        let path = self.0.join("Sample Home.caproj");
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn with_library<R>(work: impl FnOnce() -> R) -> R {
    with_test_editor(|| {
        let data = json::Owned::from_bytes(include_bytes!("../../native/library.json")).unwrap();
        let old = app().lib.get();
        app().lib.set(Library {
            data: data.view().as_ptr().cast_mut(),
            ..old
        });
        let result = work();
        app().lib.set(old);
        result
    })
}

fn load(path: &Path) -> PreviewDocument {
    let drawing = crate::files::read_json_file(drawing_path(path).unwrap().units()).unwrap();
    // SAFETY: the test library is active.
    unsafe { PreviewDocument::load(drawing) }.unwrap()
}

fn import(project: &mut Project, dest: &Path, keep: bool, open: Option<PathBuf>) -> Finished {
    // SAFETY: the test library is active on this thread.
    match unsafe { run(project, dest, "Summary", keep, open) } {
        Ok(done) => done,
        Err(Stop::Failed(reason)) => panic!("{reason}"),
        Err(Stop::Canceled) => panic!("canceled"),
    }
}

fn files(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .flatten()
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn asset<'a>(project: &'a mut Project, kind: Kind, name: &str) -> &'a mut Asset {
    project
        .assets
        .iter_mut()
        .find(|a| a.kind == kind && a.name.starts_with(name))
        .unwrap()
}

#[test]
fn inventory_follows_the_links_and_gives_reasons() {
    let folder = Folder::new("inventory");
    let mut project = Project::open(&folder.save(&project())).unwrap();
    assert_eq!(project.name, "Sample Home");
    let place = |project: &Project, name: &str| {
        project.assets.iter().position(|a| a.name == name).unwrap()
    };
    let (house, details) = (place(&project, "House.plan"), place(&project, "Details.plan"));
    let brick = asset(&mut project, Kind::Picture, "Brick.bmp");
    assert_eq!(brick.used_by, BTreeSet::from([house, details]));
    assert!(brick.include);
    // A link through the layout does not make the files of one plan part of
    // another.
    assert_eq!(
        asset(&mut project, Kind::Picture, "Brick copy").used_by,
        BTreeSet::from([house])
    );
    assert!(!asset(&mut project, Kind::SurfaceMap, "Brick bumps").include);
    assert_eq!(asset(&mut project, Kind::Backdrop, "Hills").expect, Outcome::Imported);
    let lost = asset(&mut project, Kind::Picture, "Lost stone");
    assert_eq!((lost.expect, lost.entry), (Outcome::Missing, None));
    assert_eq!(lost.used_by, BTreeSet::from([house]));
    for name in ["outside", "absolute"] {
        let bad = asset(&mut project, Kind::Document, name);
        assert_eq!((bad.expect, bad.include), (Outcome::Unsupported, false));
    }
    assert!(!asset(&mut project, Kind::Other, "tool").include);
    let rows = review_rows(&project, Path::new("C:\\Out"));
    assert_eq!(rows.len(), project.assets.len() + 1);
}

#[test]
fn whole_project_becomes_linked_plans() {
    let folder = Folder::new("whole");
    let bytes = project();
    let source = folder.save(&bytes);
    let dest = folder.0.join("Out");
    with_library(|| {
        let mut project = Project::open(&source).unwrap();
        let done = import(&mut project, &dest, true, None);
        assert_eq!(
            files(&dest),
            ["Details.house", "House.house", "Project Files", "Summary.txt"]
        );
        assert_eq!(
            files(&dest.join(EXTRA_FOLDER)),
            ["Bracket.dxf", "Notes (2).pdf", "Notes.pdf"]
        );
        // Nothing left the destination, and the project is as it was.
        assert_eq!(files(&folder.0), ["Out", "Sample Home.caproj"]);
        assert!(std::fs::read(&source).unwrap() == bytes);

        let house = load(&dest.join("House.house"));
        let plan = house.drawing();
        assert_eq!(plan.field(c"walls").count(), 4);
        let names: Vec<_> = plan
            .field(c"cadBlockDefs")
            .children()
            .map(|d| d.text(c"name").to_str().unwrap().to_owned())
            .collect();
        assert!(names.iter().any(|n| n == "Sill"), "{names:?}");
        assert!(names.iter().any(|n| n == "Bracket"), "{names:?}");
        assert_eq!(plan.field(c"textures").count(), 1);
        assert_eq!(plan.field(c"customMaterials").count(), 2);
        let sheets = plan.field(c"layout").field(c"sheets");
        assert_eq!(sheets.count(), 2);
        let sheet = sheets.at(0);
        assert!(sheet.is(c"number", c"A-1") && sheet.is(c"name", c"PLANS"));
        let items = sheet.field(c"items");
        let floor = items.children().find(|i| i.is(c"kind", c"plan")).unwrap();
        assert_eq!((floor.num(c"x"), floor.num(c"y")), (2., 8.));
        assert!((floor.num(c"cx") - 100.).abs() < 1e-6);
        let level = plan.field(c"levels").at(0);
        assert!(floor.is(c"levelId", level.id()));
        let view = items.children().find(|i| i.is(c"kind", c"elevation")).unwrap();
        assert!(view.is(c"side", c"front"), "{:?}", view.text(c"title"));
        assert!(items.children().any(|i| i.is(c"text", c"FLOOR PLAN")));

        // A plan without a building still keeps its details.
        let other = load(&dest.join("Details.house"));
        let defs = other.drawing().field(c"cadBlockDefs");
        assert!(defs.children().any(|d| d.is(c"name", c"Jamb")));

        let count = |outcome| done.lines.iter().filter(|l| l.outcome == outcome).count();
        assert_eq!(count(Outcome::Missing), 1);
        assert_eq!(count(Outcome::Skipped), 0);
        let text = std::fs::read_to_string(&done.summary).unwrap();
        for part in [
            "Lost stone",
            "Used by: House.plan",
            "Cut short.plan",
            "not in the project: Barn.plan",
            "tool.sbsar",
            "sharing an identical picture",
        ] {
            assert!(text.contains(part), "{part}\n{text}");
        }
    });
}

#[test]
fn details_pages_stay_live_across_plans() {
    let folder = Folder::new("details");
    let source = folder.save(&project());
    let dest = folder.0.join("Out");
    with_library(|| {
        let mut project = Project::open(&source).unwrap();
        import(&mut project, &dest, true, None);
        let house = load(&dest.join("House.house"));
        let plan = house.drawing();
        let sheets = plan.field(c"layout").field(c"sheets");
        let page = sheets.children().find(|s| s.is(c"name", c"DETAILS")).unwrap();
        let items = page.field(c"items");
        let live = items
            .children()
            .find(|i| !i.text(c"detailId").is_empty())
            .unwrap();
        let def = plan.field(c"cadBlockDefs").find_id(live.text(c"detailId"));
        assert!(def.is(c"name", c"Jamb"));
        assert!(items
            .children()
            .any(|i| i.text(c"text").to_bytes().starts_with(b"View not imported.")));
    });
}

#[test]
fn existing_files_are_kept_or_replaced_as_asked() {
    let folder = Folder::new("existing");
    let source = folder.save(&project());
    let dest = folder.0.join("Out");
    std::fs::create_dir(&dest).unwrap();
    let old = dest.join("House.house");
    std::fs::write(&old, "mine").unwrap();
    std::fs::write(dest.join("Unrelated.txt"), "mine").unwrap();
    with_library(|| {
        let mut project = Project::open(&source).unwrap();
        assert_eq!(existing(&project, &dest, "Summary", None), [old.clone()]);
        import(&mut project, &dest, true, None);
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "mine");
        assert!(dest.join("House (2).house").is_file());
        // The open plan is safe even when the others are replaced.
        import(&mut project, &dest, false, Some(old.clone()));
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "mine");
        import(&mut project, &dest, false, None);
        assert_eq!(load(&old).drawing().field(c"walls").count(), 4);
        assert_eq!(std::fs::read_to_string(dest.join("Unrelated.txt")).unwrap(), "mine");
        assert!(!files(&dest).iter().any(|f| f.starts_with(".homecraft")));
    });
}

#[test]
fn a_failed_move_restores_everything() {
    let folder = Folder::new("rollback");
    let dest = folder.0.join("Out");
    std::fs::create_dir(&dest).unwrap();
    let (first, second) = (dest.join("One.house"), dest.join("Two.house"));
    std::fs::write(&first, "old one").unwrap();
    std::fs::write(&second, "old two").unwrap();
    let mut stage = Stage::create(&dest).unwrap();
    stage.add(first.clone(), b"new one").unwrap();
    stage.add(dest.join("New").join("File.pdf"), b"new").unwrap();
    // This one appeared later, so nobody agreed to replace it.
    stage.add(second.clone(), b"new two").unwrap();
    assert!(!stage.commit(&HashSet::from([first.clone()])));
    std::mem::drop(stage);
    assert_eq!(files(&dest), ["One.house", "Two.house"]);
    assert_eq!(std::fs::read_to_string(&first).unwrap(), "old one");
    assert_eq!(std::fs::read_to_string(&second).unwrap(), "old two");
    // A new destination goes away again too.
    let fresh = folder.0.join("Fresh");
    let mut stage = Stage::create(&fresh).unwrap();
    stage.add(fresh.join("a.txt"), b"a").unwrap();
    std::mem::drop(stage);
    assert!(!fresh.exists());
}

#[test]
fn unusable_projects_leave_nothing_behind() {
    let folder = Folder::new("unusable");
    let mut zip = Builder::default();
    zip.stored("readme.txt", b"no plans");
    assert!(Project::open(&folder.save(&zip.finish())).is_err());
    let mut zip = Builder::default();
    zip.stored("manifest.json", b"{broken")
        .stored("Bad.plan", b"not a plan");
    let mut project = Project::open(&folder.save(&zip.finish())).unwrap();
    assert!(project.assets.iter().any(|a| a.why.contains("resource list is damaged")));
    let dest = folder.0.join("Out");
    with_library(|| {
        // SAFETY: the test library is active on this thread.
        let result = unsafe { run(&mut project, &dest, "Summary", true, None) };
        assert!(matches!(result, Err(Stop::Failed(_))));
    });
    assert!(!dest.exists());
}

#[test]
fn file_names_are_safe() {
    for (name, safe) in [("Plan A", "Plan A"), ("..", "Plan"), ("  ", "Plan")] {
        assert_eq!(file_title(name, "Plan"), safe);
    }
    for name in ["a/b\\c:d", "CON", "x\0y", "end. "] {
        let title = file_title(name, "Plan");
        assert!(!title.is_empty() && !title.contains(['/', '\\', ':', '\0']), "{title}");
        assert!(!title.eq_ignore_ascii_case("CON"));
    }
}

/// Imports the private samples into a temporary folder. It prints counts
/// only, and runs only when the folder is given.
#[test]
fn sample_projects_import_completely() {
    let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
        return;
    };
    let folder = Folder::new("samples");
    let mut n = 0;
    with_library(|| {
        for file in std::fs::read_dir(root).unwrap().flatten() {
            let file = file.path();
            if file.extension().is_none_or(|e| e != "caproj") {
                continue;
            }
            let started = std::time::Instant::now();
            let mut project = Project::open(&file).unwrap();
            let dest = folder.0.join(n.to_string());
            let done = import(&mut project, &dest, true, None);
            let mut counts: BTreeMap<(Kind, Outcome), usize> = BTreeMap::new();
            for line in &done.lines {
                *counts.entry((line.kind, line.outcome)).or_default() += 1;
            }
            eprintln!("Project {n}: {counts:?} in {} ms", started.elapsed().as_millis());
            for line in done.lines.iter().filter(|l| l.kind == Kind::Layout) {
                // The counts, without the names of files.
                for row in line.note.lines() {
                    let row = row.split_once(".plan. ").map_or(row, |(_, rest)| rest);
                    let row = row.split(": ").next().unwrap_or(row);
                    if row.starts_with(|c: char| c.is_ascii_digit()) && !row.contains(".plan") {
                        eprintln!("  {row}");
                    }
                }
            }
            let (mut plans, mut details, mut sheets, mut live) = (0, 0, 0, 0);
            for line in &done.lines {
                let Some(path) = &line.file else { continue };
                let doc = load(path);
                let plan = doc.drawing();
                crate::drawing_check::tests::sample_counts(plan);
                let pages = plan.field(c"layout").field(c"sheets");
                let count = |key: &CStr| plan.field(key).count();
                let views = pages
                    .children()
                    .flat_map(|s| s.field(c"items").children())
                    .filter(|i| {
                        [c"plan", c"elevation", c"view3d"].iter().any(|k| i.is(c"kind", k))
                    })
                    .count();
                eprintln!(
                    "  plan: {} walls, {} details, {} sheets, {views} views, {} textures, {} materials, {} backdrops, {} KB",
                    count(c"walls"),
                    count(c"cadBlockDefs"),
                    pages.count(),
                    count(c"textures"),
                    count(c"customMaterials"),
                    count(c"renderBackdrops"),
                    std::fs::metadata(path).unwrap().len() / 1024
                );
                plans += 1;
                details += count(c"cadBlockDefs");
                sheets += pages.count();
                live += views;
            }
            // One of the sample plans is blank in the archive.
            let blank = done
                .lines
                .iter()
                .filter(|l| l.kind == Kind::Plan && l.outcome == Outcome::Unsupported);
            assert_eq!(plans + blank.count(), 4);
            assert!(plans >= 3);
            assert!(details >= 20 && sheets > 0 && live > 0);
            n += 1;
        }
    });
    assert!(n > 0);
}
