use super::*;
use crate::pdf_read::{one_page, read, sample_pdf, Document, Kind, Page};

fn source<'a>(name: &'a str, bytes: &[u8], doc: &'a Document) -> Source<'a> {
    Source {
        name,
        size: bytes.len(),
        hash: file_hash(bytes),
        doc,
    }
}

fn add(list: &mut json::Owned, name: &str, bytes: &[u8]) -> Imported {
    let doc = read(bytes).unwrap();
    let source = source(name, bytes, &doc);
    let at = match find_file(list.view(), &source) {
        Match::Update(i) => Some(i),
        _ => None,
    };
    import(list.edit(), &source, at, "2026-01-02").unwrap()
}

fn marks(list: &json::Owned) -> Vec<PlanRef<'_>> {
    list.view().field(c"files").at(0).field(c"marks").children().collect()
}

fn mark_named<'a>(list: &'a json::Owned, name: &CStr) -> PlanRef<'a> {
    marks(list).into_iter().find(|m| m.is(c"nm", name)).unwrap()
}

fn close(a: V, b: V) -> bool {
    dist(a, b) < 1e-6
}

#[test]
fn stored_markups_read_back_as_they_were() {
    let bytes = sample_pdf(2, [612., 792.], 0., "Fix");
    let doc = read(&bytes).unwrap();
    let mut list = json::Owned::empty_object();
    let result = add(&mut list, "set.pdf", &bytes);
    assert_eq!((result.added, result.updated, result.same), (4, 0, 0));
    assert!(result.new_file);
    for (row, mark) in marks(&list).into_iter().zip(&doc.marks) {
        let back = read_mark(row).unwrap();
        assert_eq!(back.kind, mark.kind);
        assert_eq!((&back.text, &back.author), (&mark.text, &mark.author));
        assert_eq!((back.color, back.ends, back.dashed), (mark.color, mark.ends, mark.dashed));
        for (a, b) in mark_box(&back).iter().zip(mark_box(mark)) {
            assert!((a[0] - b[0]).abs() < 0.03 && (a[1] - b[1]).abs() < 0.03);
        }
    }
    let numbers: Vec<_> = marks(&list).iter().map(|m| m.num(c"no")).collect();
    assert_eq!(numbers, [1., 2., 3., 4.]);
}

#[test]
fn a_newer_pdf_updates_markups_and_keeps_their_status() {
    let mut list = json::Owned::empty_object();
    let size = [612., 792.];
    add(&mut list, "set.pdf", &sample_pdf(2, size, 0., "Fix"));
    let find = |list: &json::Owned, name: &CStr| {
        marks(list).iter().position(|m| m.is(c"nm", name)).unwrap() as i32
    };
    for name in [c"line-0", c"text-0", c"text-1"] {
        let at = find(&list, name);
        let files = list.edit().into_field(c"files");
        let mut row = files.into_at(0).into_field(c"marks").into_at(at);
        set_status(row.reborrow(), Status::Done, "2026-02-03");
        row.set_text(c"note", c"See revision");
    }
    list.edit()
        .into_field(c"files")
        .into_at(0)
        .into_field(c"pages")
        .into_at(0)
        .replace(c"link", sheet_link(c"s1"));

    // The same file again changes nothing.
    let again = add(&mut list, "copy.pdf", &sample_pdf(2, size, 0., "Fix"));
    assert_eq!((again.added, again.updated, again.same, again.removed), (0, 0, 4, 0));
    assert_eq!(list.view().field(c"files").count(), 1);

    // One page fewer, new wording, the same names.
    let next = add(&mut list, "set v2.pdf", &sample_pdf(1, size, 0., "Move"));
    assert!(!next.new_file);
    assert_eq!((next.added, next.updated, next.same, next.removed), (0, 1, 1, 2));
    let text = mark_named(&list, c"text-0");
    assert!(text.is(c"text", c"Move 0") && text.is(c"note", c"See revision"));
    assert!(Status::read(text) == Status::Done && text.flag(c"changed"));
    assert!(text.is(c"done", c"2026-02-03"));
    assert!(!mark_named(&list, c"line-0").flag(c"changed"));
    // Work that was recorded stays. An untouched markup goes with the PDF.
    assert!(mark_named(&list, c"text-1").flag(c"gone"));
    assert!(!marks(&list).iter().any(|m| m.is(c"nm", c"line-1")));
    let page = list.view().field(c"files").at(0).field(c"pages").at(0);
    assert!(page.field(c"link").is(c"sheet", c"s1"));

    // The page comes back, and numbers are never used twice.
    let back = add(&mut list, "set v3.pdf", &sample_pdf(2, size, 0., "Move"));
    assert_eq!(back.added, 1);
    assert!(!mark_named(&list, c"text-1").flag(c"gone"));
    assert_eq!(mark_named(&list, c"line-1").num(c"no"), 5.);

    // A page of another size cannot keep its place on a sheet.
    add(&mut list, "set v4.pdf", &sample_pdf(2, [792., 612.], 0., "Move"));
    let page = list.view().field(c"files").at(0).field(c"pages").at(0);
    assert!(page.field(c"link").is_null());
}

#[test]
fn unnamed_markups_match_by_shape() {
    let note = |x: i32| format!("/Subtype/Square/C[1 0 0]/Rect[{x} 10 {} 30]", x + 20);
    let build = |spots: &[i32]| {
        let notes: Vec<_> = spots.iter().map(|&x| note(x)).collect();
        one_page("", &notes.iter().map(String::as_str).collect::<Vec<_>>()).table()
    };
    let mut list = json::Owned::empty_object();
    add(&mut list, "a.pdf", &build(&[10, 10, 60, 100]));
    let files = list.edit().into_field(c"files");
    let mut row = files.into_at(0).into_field(c"marks").into_at(3);
    set_status(row.reborrow(), Status::Progress, "");
    // Order changes, one is new and one of the twins is gone.
    let result = add(&mut list, "b.pdf", &build(&[100, 10, 60, 140]));
    assert_eq!((result.added, result.same, result.removed), (1, 3, 1));
    let kept = marks(&list);
    assert!(Status::read(kept[0]) == Status::Progress && kept[0].num(c"no") == 4.);
    assert_eq!(kept.len(), 4);
}

#[test]
fn unrelated_files_and_equal_names_are_told_apart() {
    let mut list = json::Owned::empty_object();
    add(&mut list, "set.pdf", &sample_pdf(1, [612., 792.], 0., "Fix"));
    let other = one_page("", &["/Subtype/Square/Rect[1 2 30 40]"]).table();
    let doc = read(&other).unwrap();
    assert!(find_file(list.view(), &source("plan.pdf", &other, &doc)) == Match::New);
    assert!(find_file(list.view(), &source("SET.pdf", &other, &doc)) == Match::SameName(0));
}

#[test]
fn the_plan_holds_a_bounded_number_of_markups() {
    let mark = Markup {
        page: 0,
        kind: Kind::Ink,
        name: String::new(),
        author: String::new(),
        text: String::new(),
        date: String::new(),
        color: 0xff0000,
        width: 1.,
        opacity: 1.,
        dashed: false,
        font: 10.,
        ends: [0; 2],
        area: None,
        strokes: vec![(0..1500).map(|i| [f64::from(i), 5.]).collect()],
        replies: vec![],
    };
    let doc = |count| Document {
        pages: vec![Page {
            w: 612.,
            h: 792.,
            name: String::new(),
        }],
        marks: vec![mark.clone(); count],
        ..Document::default()
    };
    let mut list = json::Owned::empty_object();
    let (few, many) = (doc(3), doc(81));
    assert!(import(list.edit(), &source("a.pdf", b"a", &few), None, "").is_ok());
    assert!(import(list.edit(), &source("b.pdf", b"b", &many), None, "").is_err());
    let mut list = json::Owned::empty_object();
    for i in 0..FILE_COUNT {
        let name = format!("{i}.pdf");
        let bytes = [i as u8];
        assert!(import(list.edit(), &source(&name, &bytes, &doc(0)), None, "").is_ok());
    }
    assert!(import(list.edit(), &source("x.pdf", b"x", &doc(0)), None, "").is_err());
}

#[test]
fn damaged_plan_data_is_ignored() {
    let list = json::Owned::from_bytes(
        br#"{"files":[{"id":"r1","name":"..\\x.pdf","pages":[{"w":-5,"h":1e99},{"w":100,"h":50,"link":{"floor":"f","scale":0,"x":0,"y":0}},{"w":100,"h":50,"link":{"sheet":"missing"}}],
        "marks":[{"kind":"nope","path":"0,0"},{"kind":"line"},{"kind":"line","path":";;,, x,y 5"},
        {"kind":"square","area":[0,1e300,2,3]},{"kind":"square","area":[0,1]},
        {"kind":"ink","page":-9,"path":"20,20 40,99999999999 60,60","color":"zz","width":-4,"opacity":7}]}]}"#,
    )
    .unwrap();
    let rows = marks(&list);
    assert!(rows[..5].iter().all(|r| read_mark(*r).is_none()));
    let mark = read_mark(rows[5]).unwrap();
    assert_eq!(mark.strokes, [vec![[1., 1.], [3., 3.]]]);
    assert_eq!((mark.page, mark.width, mark.opacity), (0, 0., 1.));
    let file = list.view().field(c"files").at(0);
    let pages = file.field(c"pages");
    assert!(page_size(pages.at(0)).is_none() && page_size(pages.at(1)).is_some());
    let drawing = json::Owned::from_bytes(
        br#"{"levels":[{"id":"f"}],"layout":{"sheets":[{"id":"s"}]}}"#,
    )
    .unwrap();
    assert!((0..3).all(|i| target(drawing.view(), pages.at(i)).is_none()));
    assert!(find_pdf(file).is_none());
}

#[test]
fn pages_fit_paper_and_floors_by_two_points() {
    let frame = PaperFrame {
        w: 36.,
        h: 24.,
        m: 0.5,
        right: 0.,
        bottom: 0.,
        pad: 0.3,
    };
    let place = Place::on_paper([36. * 72., 24. * 72.], &frame);
    assert!(close(place.apply([72., 144.]), v(1., 2.)));
    // Half size prints of the same sheet land in the same spot.
    let place = Place::on_paper([18. * 72., 12. * 72.], &frame);
    assert!(close(place.apply([36., 72.]), v(1., 2.)));
    let place = Place::on_paper([24. * 72., 24. * 72.], &frame);
    assert!(close(place.apply([0., 0.]), v(6., 0.)));

    // 1/4 inch to the foot, moved, and turned a quarter turn.
    let truth = Place {
        scale: 48. / 72.,
        turn: 90.,
        at: v(300., -40.),
    };
    let pair = [[100., 100.], [500., 340.]];
    let place = Place::from_points(pair, pair.map(|p| truth.apply(p))).unwrap();
    assert!(close(place.apply([222., 333.]), truth.apply([222., 333.])));
    assert!((place.scale * 72. - 48.).abs() < 1e-6);
    // A slightly careless click does not tilt the page.
    let mut spots = pair.map(|p| truth.apply(p));
    spots[1].x += 2.;
    assert_eq!(Place::from_points(pair, spots).unwrap().turn, 90.);
    assert!(Place::from_points([[1., 1.], [2., 2.]], spots).is_err());
    assert!(Place::from_points(pair, [spots[0]; 2]).is_err());
    assert!(Place::from_points(pair, [v(0., 0.), v(1e9, 0.)]).is_err());
}

#[test]
fn pages_suggest_sheets_by_name_or_full_set() {
    let sheet = |id: &str, number: &str, name: &str| SheetInfo {
        id: cstring(id),
        number: number.into(),
        name: name.into(),
        size: [2592., 1728.],
    };
    let sheets = [
        sheet("a", "A-101", "Main floor"),
        sheet("b", "A-102", "Upper floor"),
        sheet("c", "S-1", "Foundation"),
    ];
    let page = |name: &str| ([2592., 1728.], name.to_owned());
    let pages = [page("S1 Foundation plan"), page("A 101"), page("Notes")];
    assert_eq!(suggest(&pages, &sheets), [Some(2), Some(0), None]);
    let unnamed = [page(""), page(""), page("")];
    assert_eq!(suggest(&unnamed, &sheets), [Some(0), Some(1), Some(2)]);
    assert_eq!(suggest(&unnamed[..2], &sheets), [None, None]);
    let half: Vec<_> = (0..3).map(|_| ([1296., 864.], String::new())).collect();
    assert_eq!(suggest(&half, &sheets), [Some(0), Some(1), Some(2)]);
    let tall: Vec<_> = (0..3).map(|_| ([1728., 2592.], String::new())).collect();
    assert_eq!(suggest(&tall, &sheets), [None, None, None]);
    assert!(suggest(&[], &[]).is_empty());
}

#[test]
fn forms_change_only_what_was_edited() {
    let form = |status: &str, note: &str, done: &str| {
        let mut form = json::Owned::empty_object();
        form.edit().set_text(c"status", &cstring(status));
        form.edit().set_text(c"note", &cstring(note));
        form.edit().set_text(c"assignee", c"");
        form.edit().set_text(c"done", &cstring(done));
        form
    };
    let mut row = json::Owned::from_bytes(br#"{"note":"Own note","changed":true}"#).unwrap();
    let (before, after) = (form("open", "", ""), form("done", "", ""));
    apply_form(row.edit(), before.view(), after.view(), true, "2026-05-06");
    let view = row.view();
    assert!(view.is(c"note", c"Own note") && view.is(c"done", c"2026-05-06"));
    assert!(Status::read(view) == Status::Done && !view.flag(c"changed"));
    let after = form("wontfix", "Agreed", "2026-04-01");
    apply_form(row.edit(), before.view(), after.view(), false, "2026-05-06");
    assert!(row.view().is(c"done", c"2026-04-01") && row.view().is(c"note", c"Agreed"));
    set_status(row.edit(), Status::Open, "");
    assert!(row.view().text(c"done").is_empty() && row.view().field(c"status").is_null());
    assert!(valid_date("2026-02-28") && !valid_date("2026-13-01") && !valid_date("5/6/2026"));
}

#[test]
fn lists_filter_count_and_export_safely() {
    let mut list = json::Owned::empty_object();
    let first = add(&mut list, "set.pdf", &sample_pdf(2, [612., 792.], 0., "=Fix"));
    let files = list.edit().into_field(c"files");
    let row = files.into_at(0).into_field(c"marks").into_at(1);
    set_status(row, Status::Done, "2026-02-03");
    let mut memory = Memory {
        page: -1,
        ..Memory::default()
    };
    assert_eq!(list_rows(list.view(), &memory).len(), 4);
    memory.filter = 1;
    assert_eq!(list_rows(list.view(), &memory).len(), 3);
    memory.filter = 4;
    assert_eq!(list_rows(list.view(), &memory), [(0, 1)]);
    memory.filter = 0;
    memory.search = "FIX 1".into();
    assert_eq!(list_rows(list.view(), &memory).len(), 1);
    memory.search.clear();
    memory.file = first.file;
    memory.page = 1;
    let rows = list_rows(list.view(), &memory);
    assert_eq!(rows.len(), 2);
    let drawing = json::Owned::empty_object();
    let bytes = csv(drawing.view(), list.view(), &rows).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(text.lines().count(), 3);
    assert!(text.contains("'=Fix 1") && !text.contains(",\"=Fix"), "{text}");
    let printed = printed_rows(list.view(), &rows);
    assert!(printed.view().children().all(|r| r.count() == HEADINGS.len() as i32));
    let line = progress([(Status::Done, false), (Status::Open, false)].into_iter());
    assert!(line.starts_with("1 finished of 2 (50%)"));
}

#[test]
fn overlay_colors_and_boxes_land_on_the_page() {
    let bytes = one_page("", &["/Subtype/Square/C[1 0 0]/BS<</W 4>>/Rect[50 20 150 80]"]).table();
    let doc = read(&bytes).unwrap();
    let surface = gdi::MemorySurface::dib(200, -100).unwrap();
    let r = tagRECT {
        left: 0,
        top: 0,
        right: 200,
        bottom: 100,
    };
    // SAFETY: the private surface outlives the saved state.
    let mut dc = unsafe { SavedDc::save(surface.dc()) }.unwrap();
    dc.fill(r, 0xffffff);
    let map = |p: Point| v(p[0], p[1]);
    let style = Style {
        muted: false,
        focused: false,
        output: true,
    };
    draw_mark(&mut dc, &doc.marks[0], 0, &map, 1., &style);
    std::mem::drop(dc);
    let mut image = surface.finish();
    let pixels = unsafe { image.pixels_mut() }.unwrap();
    let red = |x: usize, y: usize| pixels[y * 200 + x] & 0xffffff == 0xff0000;
    assert!(red(50, 50) && red(150, 50) && red(100, 20) && red(100, 80));
    assert!(!red(100, 50) && !red(20, 50));
}

/// Windows draws the page, and this reader places the markup. Both must
/// agree for turned and cropped pages. Needs PowerShell, so it is optional.
#[test]
fn page_pictures_line_up_with_markups() {
    if std::env::var_os("HOMECRAFT_TEST_PROJECTS").is_none() {
        return;
    }
    let folder = std::env::temp_dir().join(format!("homecraft-redlines-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let run = |(i, page): (usize, &str)| {
        let mut maker = one_page(
            &format!("{page}/Contents 90 0 R"),
            &["/Subtype/Square/C[1 1 1]/BS<</W 0>>/Rect[60 30 100 50]"],
        );
        let draw = "0 g 60 30 40 20 re f";
        maker.add(90, format!("<</Length {}>>stream\n{draw}\nendstream", draw.len()));
        let bytes = maker.table();
        let path = folder.join(format!("{i}.pdf"));
        std::fs::write(&path, &bytes).unwrap();
        let doc = read(&bytes).unwrap();
        let size = &doc.pages[0];
        let raster = page_picture(&path, &file_hash(&bytes), 0).expect("page picture");
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for (n, pixel) in raster.pixels.iter().enumerate() {
            if pixel & 255 < 128 {
                let at = [n % raster.w as usize, n / raster.w as usize].map(|n| n as f64);
                for k in 0..2 {
                    lo[k] = lo[k].min(at[k]);
                    hi[k] = hi[k].max(at[k] + 1.);
                }
            }
        }
        let [a, b] = mark_box(&doc.marks[0]);
        let k = [f64::from(raster.w) / size.w, f64::from(raster.h) / size.h];
        for n in 0..2 {
            assert!((lo[n] - a[n] * k[n]).abs() < 4., "case {i}: {lo:?} {a:?} {k:?}");
            assert!((hi[n] - b[n] * k[n]).abs() < 4., "case {i}: {hi:?} {b:?} {k:?}");
        }
    };
    std::thread::scope(|scope| {
        let run = &run;
        for case in [
            "",
            "/Rotate 90",
            "/Rotate 180/CropBox[40 10 190 90]",
            "/Rotate 270/CropBox[20 0 150 70]",
        ]
        .into_iter()
        .enumerate()
        {
            scope.spawn(move || run(case));
        }
    });
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn matching_clicks_place_a_page_and_snap_to_walls() {
    let page = json::Owned::empty_object();
    let mut align = Align {
        file: page,
        page: 0,
        size: [720., 360.],
        marks: vec![],
        pictures: Pictures::default(),
        floor: FloorPicture {
            level: 0,
            size: v(480., 240.),
            corner: v(1000., 500.),
            corners: vec![v(1048., 548.), v(1384., 692.)],
            cache: RefCell::default(),
        },
        cameras: [Camera::fit(v(720., 360.)), Camera::fit(v(480., 240.))],
        paper: vec![],
        plan: vec![],
        active: 0,
    };
    // Both pictures are fitted to 480 by 240 pixels inside the margin.
    let r = tagRECT {
        left: 0,
        top: 0,
        right: 492,
        bottom: 252,
    };
    align.click(0, v(2., 2.), r);
    assert!(align.paper.is_empty());
    for (page, floor) in [((54., 54.), (57., 52.)), ((390., 198.), (388., 200.))] {
        assert!(align.result().is_none());
        align.click(0, v(page.0, page.1), r);
        align.click(1, v(floor.0, floor.1), r);
    }
    assert!(close(align.plan[0], v(1048., 548.)) && close(align.plan[1], v(1384., 692.)));
    let place = align.result().unwrap().unwrap();
    assert!(close(place.apply([0., 0.]), v(1000., 500.)));
    assert!(close(place.apply([720., 360.]), v(1480., 740.)));
    // Zooming keeps the place under the pointer.
    let mut camera = align.cameras[1];
    let spot = v(300., 60.);
    let size = align.floor.size;
    let before = camera.from_view(spot, camera.density(size, r), r);
    camera.zoom_at(spot, size, r, 3.);
    assert!(close(camera.from_view(spot, camera.density(size, r), r), before));
    // A third click starts over.
    align.click(0, v(54., 54.), r);
    assert_eq!(align.paper.len(), 1);
}

#[test]
fn wall_ends_come_from_the_chosen_floor() {
    let drawing = json::Owned::from_bytes(
        br#"{"walls":[{"levelId":"f","a":{"x":1,"y":2},"b":{"x":3,"y":4}},{"levelId":"g","a":{"x":5,"y":6},"b":{"x":7,"y":8}}]}"#,
    )
    .unwrap();
    let ends = wall_ends(drawing.view(), c"f");
    assert_eq!(ends.len(), 2);
    assert!(close(ends[0], v(1., 2.)) && close(ends[1], v(3., 4.)));
}

// Tasks

/// Build a PDF from annotations and list it.
fn listed(notes: &[&str]) -> json::Owned {
    let mut list = json::Owned::empty_object();
    add(&mut list, "a.pdf", &page_of(notes));
    list
}

fn page_of(notes: &[&str]) -> Vec<u8> {
    one_page("/MediaBox[0 0 1000 1000]", notes).table()
}

fn first_file(list: &json::Owned) -> PlanRef<'_> {
    list.view().field(c"files").at(0)
}

/// The numbers of the markups in each task.
fn groups(list: &json::Owned) -> Vec<Vec<i32>> {
    let file = first_file(list);
    let number = |r: &PlanRef<'_>| r.num(c"no") as i32;
    tasks::tasks(file)
        .iter()
        .map(|t| t.rows(file).iter().map(number).collect())
        .collect()
}

fn edit_file(list: &mut json::Owned, edit: impl FnOnce(&mut PlanEdit<'_>, Vec<Task>)) {
    let tasks = tasks::tasks(first_file(list));
    edit(&mut list.edit().into_field(c"files").into_at(0), tasks);
}

fn ink(name: &str, x: i32, y: i32, more: &str) -> String {
    format!(
        "/Subtype/Ink/NM({name})/C[1 0 0]/InkList[[{x} {y} {} {}]]/Rect[0 0 9 9]{more}",
        x + 20,
        y + 10
    )
}

#[test]
fn nearby_markups_and_arrow_targets_become_tasks() {
    let notes = [
        ink("a", 100, 800, "/M(D:20260203101000)"),
        ink("b", 125, 800, "/M(D:20260203101100)"),
        ink("far", 700, 200, "/M(D:20260203101200)"),
        // Points at a box 40 units past its head, and starts at the ink.
        "/Subtype/Line/NM(arrow)/C[1 0 0]/L[150 805 300 805]/LE[/None/OpenArrow]/Rect[0 0 9 9]".into(),
        "/Subtype/Square/NM(box)/C[1 0 0]/Rect[340 780 400 830]".into(),
        // Another color and another reviewer, a little away from the first.
        ink("c", 100, 770, "/T(Other)/C[0 0 1]"),
    ];
    let notes: Vec<_> = notes.iter().map(String::as_str).collect();
    let list = listed(&notes);
    assert_eq!(groups(&list), [vec![1, 2, 4, 5], vec![3], vec![6]]);
    let file = first_file(&list);
    let tasks = tasks::tasks(file);
    assert_eq!(
        tasks[0].title(file),
        "2 ink strokes, an arrow and a rectangle near the upper left"
    );
    assert_eq!(tasks[1].title(file), "An ink stroke near the lower right");
    // Nothing is stored for suggestions, and the order in the file and of
    // the stored rows does not matter.
    assert!(marks(&list).iter().all(|m| m.field(c"task").is_null()));
    let mut turned = list.view().duplicate().unwrap();
    turned.edit().into_field(c"files").into_at(0).into_field(c"marks").reverse_rows();
    assert_eq!(groups(&turned), groups(&list));
}

#[test]
fn groups_follow_the_page_size_and_do_not_chain_across_it() {
    let row: Vec<_> = (0..24).map(|i| ink(&i.to_string(), i * 35, 500, "")).collect();
    let row: Vec<_> = row.iter().map(String::as_str).collect();
    let list = listed(&row);
    let found = groups(&list);
    assert!(found.len() >= 3 && found.iter().all(|g| g.len() > 1), "{found:?}");
    // The same gap is large on a small page.
    let mut list = json::Owned::empty_object();
    let small = one_page("/MediaBox[0 0 300 300]", &row[..4]).table();
    add(&mut list, "a.pdf", &small);
    assert_eq!(groups(&list).len(), 4);
    // Large frames do not claim what is inside, but touching lines join.
    let list = listed(&[
        "/Subtype/Square/NM(frame)/Rect[10 10 990 990]",
        &ink("in", 500, 500, ""),
        "/Subtype/Circle/NM(ring)/Rect[480 480 560 560]",
    ]);
    assert_eq!(groups(&list), [vec![1], vec![2, 3]]);
}

#[test]
fn titles_use_the_written_comment() {
    let long = "word ".repeat(60);
    let text = |name: &str, y: i32, words: &str| {
        format!("/Subtype/FreeText/NM({name})/DA(1 0 0 rg /Helv 12 Tf)/Contents({words})/Rect[100 {y} 200 {}]", y + 30)
    };
    let list = listed(&[
        &text("a", 500, "Move  this\\nwall"),
        &text("b", 470, "See note"),
        &text("c", 100, &long),
    ]);
    let file = first_file(&list);
    let tasks = tasks::tasks(file);
    assert_eq!(tasks[0].title(file), "Move this wall / See note");
    let title = tasks[1].title(file);
    assert!(title.ends_with("...") && title.chars().count() <= tasks::TITLE_LIMIT);
}

#[test]
fn tasks_merge_split_rename_and_return_to_suggestions() {
    let mut list = listed(&[
        &ink("a", 100, 800, ""),
        &ink("b", 110, 805, ""),
        &ink("c", 700, 200, ""),
        &ink("d", 400, 400, ""),
    ]);
    assert_eq!(groups(&list), [vec![1, 2], vec![3], vec![4]]);
    edit_file(&mut list, |file, t| {
        tasks::describe_task(file, &t[1], Some("Stairs"), Some("Own note"));
    });
    assert!(mark_named(&list, c"c").is(c"note", c"Own note"));
    edit_file(&mut list, |file, t| tasks::merge(file, &t[0], &t[1]));
    assert_eq!(groups(&list), [vec![1, 2, 3], vec![4]]);
    let file = first_file(&list);
    assert_eq!(tasks::tasks(file)[0].title(file), "Stairs");
    assert_eq!(file.field(c"tasks").count(), 1);
    edit_file(&mut list, |file, t| {
        tasks::describe_task(file, &t[0], None, Some("For all"));
    });
    // The words stay with the markups that stay.
    edit_file(&mut list, |file, t| tasks::split(file, &t[0], &[0]));
    assert_eq!(groups(&list), [vec![1], vec![2, 3], vec![4]]);
    let file = first_file(&list);
    let found = tasks::tasks(file);
    assert_eq!((found[1].title(file), found[1].note(file)), ("Stairs".into(), "For all".into()));
    assert_ne!(found[0].title(file), "Stairs");
    // All or none is not a split.
    let before = groups(&list);
    edit_file(&mut list, |file, t| {
        tasks::split(file, &t[1], &[]);
        tasks::split(file, &t[1], &[1, 2]);
    });
    assert_eq!(groups(&list), before);
    // A title that says the same as the suggestion is not stored.
    edit_file(&mut list, |file, t| {
        let same = t[1].suggested_title(file.view());
        tasks::describe_task(file, &t[1], Some(&same), Some(""));
    });
    assert!(first_file(&list).field(c"tasks").is_null());
    edit_file(&mut list, |file, _| tasks::suggest_again(file, 0));
    assert_eq!(groups(&list), [vec![1, 2], vec![3], vec![4]]);
    assert!(marks(&list).iter().all(|m| m.field(c"task").is_null()));
}

#[test]
fn task_status_sums_up_its_markups() {
    let mut list = listed(&[&ink("a", 100, 800, ""), &ink("b", 110, 805, "")]);
    let mut set = |at: i32, status: Status| {
        let files = list.edit().into_field(c"files");
        set_status(files.into_at(0).into_field(c"marks").into_at(at), status, "2026-01-02");
        let file = first_file(&list);
        let task = &tasks::tasks(file)[0];
        (task.status(file), task.common_status(file), task.status_text(file))
    };
    let (status, common, text) = set(0, Status::Done);
    assert!(status == Status::Progress && common.is_none());
    assert_eq!(text, "In progress (1 of 2 finished)");
    assert_eq!(set(1, Status::WontFix).0, Status::Done);
    assert_eq!(set(1, Status::Done).1, Some(Status::Done));
}

#[test]
fn a_newer_pdf_keeps_groups_and_their_words() {
    let first = [
        ink("a", 100, 800, ""),
        ink("b", 145, 800, ""),
        ink("c", 700, 200, ""),
        ink("d", 600, 600, ""),
        ink("e", 300, 300, ""),
        ink("f", 305, 305, ""),
        ink("g", 850, 850, ""),
    ];
    let refs = |notes: &[String]| page_of(&notes.iter().map(String::as_str).collect::<Vec<_>>());
    let mut list = json::Owned::empty_object();
    add(&mut list, "a.pdf", &refs(&first));
    assert_eq!(groups(&list), [vec![1], vec![2], vec![3], vec![4], vec![5, 6], vec![7]]);
    edit_file(&mut list, |file, t| {
        tasks::merge(file, &t[2], &t[3]);
    });
    edit_file(&mut list, |file, t| {
        let joined = t.iter().find(|t| t.no == 3).unwrap();
        tasks::describe_task(file, joined, Some("Beam"), Some("Ask first"));
    });
    // One finished markup of a suggested group.
    let files = list.edit().into_field(c"files");
    set_status(files.into_at(0).into_field(c"marks").into_at(4), Status::Done, "2026-01-02");

    // The same file: recognized, with nothing regrouped.
    let before = groups(&list);
    let again = add(&mut list, "b.pdf", &refs(&first));
    assert_eq!((again.new_file, again.same, again.added), (false, 7, 0));
    assert_eq!(groups(&list), before);

    // New ink between "a" and "b" would join them, more is beside the
    // finished task, and a third belongs with "g". "c" is gone.
    let mut second = first.to_vec();
    second.remove(2);
    second.extend([
        ink("between", 122, 800, ""),
        ink("beside", 310, 310, ""),
        ink("more", 855, 855, ""),
    ]);
    let next = add(&mut list, "a2.pdf", &refs(&second));
    assert_eq!((next.added, next.removed), (3, 1));
    let found = groups(&list);
    assert_eq!(
        found,
        [vec![1], vec![2], vec![3, 4], vec![5, 6], vec![7, 10], vec![8], vec![9]]
    );
    assert!(mark_named(&list, c"c").flag(c"gone"));
    let file = first_file(&list);
    let task = &tasks::tasks(file)[2];
    assert_eq!((task.title(file), task.note(file)), ("Beam".into(), "Ask first".into()));
    // Reading it again settles on the same groups.
    add(&mut list, "a2.pdf", &refs(&second));
    assert_eq!(groups(&list), found);
}

#[test]
fn a_task_that_moves_to_two_pages_becomes_two_tasks() {
    let size = [612., 792.];
    let mut list = json::Owned::empty_object();
    add(&mut list, "set.pdf", &sample_pdf(2, size, 0., "Fix"));
    for i in 0..4 {
        let files = list.edit().into_field(c"files");
        files.into_at(0).into_field(c"marks").into_at(i).set_number(c"task", 1.);
    }
    edit_file(&mut list, |file, t| {
        tasks::describe_task(file, &t[0], Some("Both"), None);
    });
    add(&mut list, "set.pdf", &sample_pdf(2, size, 0., "Fix"));
    let file = first_file(&list);
    let found = tasks::tasks(file);
    assert_eq!(found.iter().map(|t| t.no).collect::<Vec<_>>(), [1, 3]);
    assert!(found.iter().all(|t| t.title(file) == "Both"));
}

#[test]
fn damaged_task_data_is_safe() {
    let list = json::Owned::from_bytes(
        br#"{"files":[{"id":"r","pages":[{"w":0,"h":-3}],"tasks":[{"no":"x","title":5},{"no":7,"title":"Real\u0007"},{"no":1e99}],
        "marks":[{"id":"a","kind":"line","path":"0,0 20,20","task":-4},{"id":"b","kind":"nope","task":7},
        {"id":"c","kind":"nope","no":-1e300},{"kind":"line","path":"5,5","task":1e300,"page":1e300},{"id":"d","kind":"ink","path":"5,5 5,5"}]}]}"#,
    )
    .unwrap();
    let file = first_file(&list);
    let found = tasks::tasks(file);
    assert_eq!(found.iter().map(|t| t.marks.len()).sum::<usize>(), 5);
    let titles: Vec<_> = found.iter().map(|t| t.title(file)).collect();
    assert!(titles.contains(&"Real".to_owned()) && titles.iter().all(|t| !t.is_empty()));
}

#[test]
fn crowded_pages_group_in_a_bounded_time() {
    let mut list = listed(&["/Subtype/Square/NM(z)/Rect[1 1 9 9]"]);
    let mut marks = list.edit().into_field(c"files").into_at(0).into_field(c"marks");
    for i in 0..TOTAL_MARKS as i32 - 1 {
        let mut row = marks.append_object();
        row.set_text(c"id", &cstring(&format!("m{i}")));
        row.set_text(c"kind", c"ink");
        row.set_number(c"no", f64::from(i + 2));
        let (x, y) = (i % 60 * 300, i / 60 * 300);
        row.set_text(c"path", &cstring(&format!("{x},{y} {},{}", x + 900, y + 900)));
    }
    let start = Instant::now();
    let found = groups(&list);
    assert_eq!(found.iter().map(Vec::len).sum::<usize>(), TOTAL_MARKS);
    assert!(start.elapsed() < Duration::from_secs(20));
}

#[test]
fn task_lists_filter_by_author_status_page_and_words() {
    let mut list = listed(&[
        &ink("a", 100, 800, "/T(Ann)"),
        &ink("b", 110, 805, "/T(Ann)"),
        &ink("c", 700, 200, "/T(Bob)"),
    ]);
    edit_file(&mut list, |file, t| {
        tasks::describe_task(file, &t[0], Some("Porch"), Some("Call office"));
    });
    let groups = all_tasks(list.view());
    let count = |memory: &Memory| task_rows(list.view(), &groups, memory).len();
    let memory = |author: &str, search: &str, filter| Memory {
        author: author.into(),
        search: search.into(),
        filter,
        page: -1,
        ..Memory::default()
    };
    assert_eq!(count(&memory("", "", 0)), 2);
    assert_eq!(count(&memory("Bob", "", 0)), 1);
    assert_eq!(count(&memory("", "PORCH office", 0)), 1);
    assert_eq!(count(&memory("Bob", "porch", 0)), 0);
    assert_eq!((count(&memory("", "", 1)), count(&memory("", "", 4))), (2, 0));
    let mut other = memory("", "", 0);
    other.file = first_file(&list).id().to_owned();
    other.page = 1;
    assert_eq!(count(&other), 0);
    let rows = task_rows(list.view(), &groups, &memory("Ann", "", 0));
    let printed = printed_tasks(list.view(), &groups, &rows);
    assert_eq!(printed.view().at(0).count(), HEADINGS.len() as i32);
    let slots: Vec<_> = rows.iter().flat_map(Row::slots).collect();
    let text = csv(list.view(), list.view(), &slots).unwrap();
    let text = String::from_utf8(text).unwrap();
    assert_eq!(text.lines().count(), 3);
    assert!(text.contains("Porch") && text.contains("Call office"));
}

#[test]
fn a_crop_shows_the_task_with_some_of_its_surroundings() {
    let r = tagRECT {
        left: 0,
        top: 0,
        right: 412,
        bottom: 412,
    };
    let size = v(1000., 1000.);
    let camera = Camera::around([[100., 100.], [200., 150.]], size, r);
    let k = camera.density(size, r);
    let (a, b) = (
        camera.to_view(v(100., 100.), k, r),
        camera.to_view(v(200., 150.), k, r),
    );
    assert!(camera.zoom > 2. && a.x > 50. && b.x < 362.);
    let all = Camera::around([[0., 0.], [1000., 1000.]], size, r);
    assert_eq!(all.zoom, 1.);
}

/// Set HOMECRAFT_TEST_PROJECTS to a folder of private sample files.
#[test]
fn private_samples_group_into_tasks() {
    let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
        return;
    };
    let folder = Path::new(&root).join("redline markups");
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")))
        .collect();
    files.sort();
    let mut list = json::Owned::empty_object();
    let mut repeats = vec![];
    for (i, path) in files.iter().enumerate() {
        let result = add(&mut list, &format!("{}.pdf", i + 1), &std::fs::read(path).unwrap());
        if !result.new_file {
            assert_eq!((result.added, result.updated, result.removed), (0, 0, 0));
            repeats.push(i + 1);
        }
    }
    let start = Instant::now();
    let all = all_tasks(list.view());
    let took = start.elapsed();
    let mut total = 0;
    for (file, tasks) in list.view().field(c"files").children().zip(&all) {
        let marks = file.field(c"marks").count() as usize;
        assert_eq!(tasks.iter().map(|t| t.marks.len()).sum::<usize>(), marks);
        let described = |t: &&Task| t.values(file, c"text").is_empty();
        eprintln!(
            "Redline sample {}: {marks} markups, {} tasks, {} with several markups, largest {}, {} without words",
            string(file.text(c"name")).trim_end_matches(".pdf"),
            tasks.len(),
            tasks.iter().filter(|t| t.marks.len() > 1).count(),
            tasks.iter().map(|t| t.marks.len()).max().unwrap_or(0),
            tasks.iter().filter(described).count()
        );
        total += marks;
    }
    eprintln!("Redline samples: {} files, {total} markups, repeated file {repeats:?}, {took:?}", files.len());
    assert_eq!((list.view().field(c"files").count(), repeats.len(), total), (10, 1, 216));
}

#[test]
fn a_cleared_note_can_still_be_saved() {
    let read = |text: &str| json::Owned::from_bytes(text.as_bytes()).unwrap();
    let mut row = read(r#"{"id":"m","note":"Old","assignee":"Sam"}"#);
    let (before, after) = (read(r#"{"note":"Old","assignee":"Sam"}"#), read(r#"{"assignee":"Sam"}"#));
    apply_form(row.edit(), before.view(), after.view(), true, "2026-01-02");
    assert!(row.view().field(c"note").is_null());
    assert_eq!(row.view().text(c"assignee"), c"Sam");
    assert!(row.view().encode_bounded(1000).is_some());

    // The same holds for a task of one markup.
    let mut list = listed(&[&ink("a", 100, 800, "")]);
    for note in ["Old", ""] {
        edit_file(&mut list, |file, t| {
            tasks::describe_task(file, &t[0], None, Some(note));
        });
        assert_eq!(string(mark_named(&list, c"a").text(c"note")), note);
        assert!(list.view().encode_bounded(100_000).is_some());
    }
}

#[test]
fn no_note_is_hidden_when_a_task_shrinks_or_grows() {
    let mut list = listed(&[
        &ink("a", 100, 800, ""),
        &ink("b", 110, 805, ""),
        &ink("c", 700, 200, ""),
    ]);
    let files = list.edit().into_field(c"files");
    files.into_at(0).into_field(c"marks").into_at(1).set_text(c"note", c"Own");
    edit_file(&mut list, |file, t| {
        tasks::describe_task(file, &t[0], None, Some("Shared"));
    });
    edit_file(&mut list, |file, t| tasks::split(file, &t[0], &[0]));
    // The one that stays has its own note and that of the task.
    let file = first_file(&list);
    let left = tasks::tasks(file).into_iter().find(|t| t.no == 2).unwrap();
    let split_note = left.note(file);
    // The printed list has the notes of all markups in a task.
    edit_file(&mut list, |file, t| tasks::merge(file, &t[0], &t[1]));
    let groups = all_tasks(list.view());
    let memory = Memory { page: -1, ..Memory::default() };
    let rows = task_rows(list.view(), &groups, &memory);
    let printed = printed_tasks(list.view(), &groups, &rows);
    let words = string(printed.view().at(0).at(HEADINGS.len() as i32 - 1).as_text());
    assert_eq!((split_note.as_str(), words.as_str()), ("Shared\nOwn", "Shared\nOwn"));
}
