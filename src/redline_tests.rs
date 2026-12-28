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
