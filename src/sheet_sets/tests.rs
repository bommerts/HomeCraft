use super::pack::*;
use super::*;

const SIZES: [&CStr; 3] = [c"arch-d", c"arch-c", c"tabloid"];

fn source(kind: Kind, id: &str, title: &str, w: f64, h: f64) -> Source {
    let mut item = json::Owned::empty_object();
    let mut row = item.edit();
    row.set_text(
        c"kind",
        match kind {
            Kind::Elevation | Kind::Section => c"elevation",
            Kind::Schedule => c"schedule",
            Kind::Notes => c"text",
            _ => c"plan",
        },
    );
    row.set_text(c"title", &native(title));
    row.set_flag(c"showTitle", true);
    match kind {
        Kind::Detail => row.set_text(c"detailId", &native(id)),
        Kind::Elevation => row.set_text(c"side", &native(id)),
        Kind::Schedule => row.set_text(c"scheduleId", &native(id)),
        Kind::Notes => row.set_text(c"text", c"Follow the drawings."),
        _ => row.set_text(c"levelId", &native(id)),
    }
    Source {
        order: 0,
        kind,
        id: id.to_owned(),
        title: native(title),
        item,
        drawn: box_at(v(-40., 25.), v(w, h)),
        table: None,
        height: 0.8,
        set: None,
        review: "",
    }
}

fn schedule(id: &str, rows: usize) -> Source {
    let mut table = json::Owned::empty_object();
    table.edit().set_text(c"title", c"Door Schedule");
    for label in [c"Mark", c"Width", c"Notes"] {
        table
            .edit()
            .ensure_array(c"columns")
            .append_object()
            .set_text(c"label", label);
    }
    for n in 0..rows {
        let mut row = json::Owned::empty_array();
        for cell in [
            format!("D{n}"),
            "3'-0\"".to_owned(),
            "Solid core".to_owned(),
        ] {
            row.edit().append_owned(json::Owned::text(&native(&cell)));
        }
        table.edit().ensure_array(c"rows").append_owned(row);
    }
    let mut out = source(Kind::Schedule, id, "Door Schedule", 1., 1.);
    out.table = Some(table);
    out
}

/// A house with two floors and most kinds of content.
fn house() -> Vec<Source> {
    let mut all = vec![
        source(Kind::Notes, "note-general", "note_general", 1., 1.),
        source(Kind::Site, "f1", "Site Plan", 1800., 1300.),
        source(Kind::Floor, "f1", "First Floor Plan", 620., 410.),
        source(Kind::Floor, "f2", "Second Floor Plan", 500., 380.),
        source(Kind::Foundation, "f0", "Foundation Plan", 600., 400.),
        source(Kind::Roof, "f2", "Roof Plan", 660., 450.),
    ];
    for (side, width) in [
        ("front", 640.),
        ("back", 640.),
        ("left", 430.),
        ("right", 430.),
    ] {
        all.push(source(Kind::Elevation, side, side, width, 330.));
    }
    all.push(source(
        Kind::Section,
        "auto-cross",
        "Building Section A",
        430.,
        340.,
    ));
    all.push(source(
        Kind::Section,
        "auto-long",
        "Building Section B",
        640.,
        340.,
    ));
    all.push(schedule("door-schedule", 24));
    all.push(schedule("window-schedule", 150));
    for n in 0..30 {
        let size = 20. + f64::from(n * 7 % 50);
        all.push(source(
            Kind::Detail,
            &format!("d{n}"),
            &format!("Detail {n}"),
            size,
            70. - size * 0.5,
        ));
    }
    all
}

fn facts_with(layout: &str, mut sources: Vec<Source>, metric: bool) -> Facts {
    let plan = format!(r#"{{"levels":[{{"id":"f1","name":"Floor 1"}}],"layout":{layout}}}"#);
    let plan = json::Owned::from_bytes(plan.as_bytes()).unwrap();
    for (i, source) in sources.iter_mut().enumerate() {
        source.order = i;
    }
    Facts {
        layout: draft_layout(PlanRef::empty(), plan.view()).unwrap(),
        metric,
        level: c"f1".to_owned(),
        layers: c"working".to_owned(),
        sources,
        boxes: HashMap::new(),
        template: Vec::new(),
        heading: Some(c"%project%".to_owned()),
        picture: None,
    }
}

const BLANK: &str = r#"{"titleBlock":{"project":"Test House"}}"#;

fn recipe(size: &CStr) -> Recipe {
    Recipe {
        paper: paper_position(size).unwrap(),
        ..Recipe::default()
    }
}

/// Install the finished set, save it, and read it back as facts.
fn applied(facts: &Facts, set: &Set, recipe: &Recipe, sources: Vec<Source>) -> Facts {
    let (layout, _) = finished(facts, set, recipe).unwrap();
    let mut plan =
        json::Owned::from_bytes(br#"{"levels":[{"id":"f1","name":"Floor 1"}]}"#).unwrap();
    assert!(install_layout(plan.edit(), PlanRef::empty(), layout));
    let text = saved(plan.view().field(c"layout"));
    facts_with(&text, sources, facts.metric)
}

fn saved(tree: PlanRef<'_>) -> String {
    let mut file = json::Owned::empty_object();
    file.edit().replace(c"x", tree.duplicate().unwrap());
    // SAFETY: the encoder returns one owned terminated string.
    let text = unsafe {
        let raw = json::encode(file.as_mut_ptr());
        let text = CStr::from_ptr(raw).to_str().unwrap().to_owned();
        free(raw.cast());
        text
    };
    text.trim()
        .strip_prefix(r#"{"x":"#)
        .unwrap()
        .strip_suffix('}')
        .unwrap()
        .to_owned()
}

fn generated(sources: Vec<Source>, again: Vec<Source>) -> Facts {
    let mut facts = facts_with(BLANK, sources, false);
    let recipe = Recipe::default();
    let set = compose(&mut facts, &recipe, &Tweaks::default());
    applied(&facts, &set, &recipe, again)
}

fn sheet<'a>(facts: &'a Facts, name: &CStr) -> PlanRef<'a> {
    facts
        .layout
        .view()
        .field(c"sheets")
        .children()
        .find(|s| s.is(c"name", name))
        .unwrap_or_else(|| panic!("no page {name:?}"))
}

fn row<'a>(set: &'a Set, key: &str) -> &'a Row {
    set.rows
        .iter()
        .find(|r| r.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
}

/// A mutable view of one page of the layout.
fn edit_page(facts: &mut Facts, name: &CStr, change: impl FnOnce(&mut PlanEdit<'_>)) {
    let sheets = facts.layout.view().field(c"sheets");
    let at = sheets.children().position(|s| s.is(c"name", name)).unwrap();
    let mut layout = facts.layout.edit();
    let mut sheets = layout.field(c"sheets");
    change(&mut sheets.at(at as i32));
}

fn check_pages(layout: PlanRef<'_>, covers: &[Bounds]) -> usize {
    let mut items = 0;
    for sheet in layout.field(c"sheets").children() {
        let area = area_of(layout, sheet);
        let boxes: Vec<Bounds> = sheet
            .field(c"items")
            .children()
            .map(|item| {
                let mut size = v(item.num(c"w"), item.num(c"h"));
                assert!(size.x > 0. && size.y > 0.);
                if matches!(
                    item.text(c"kind").to_bytes(),
                    b"plan" | b"elevation" | b"view3d"
                ) {
                    size.y += 0.4;
                }
                box_at(item.xy(), size)
            })
            .collect();
        items += boxes.len();
        for (i, b) in boxes.iter().enumerate() {
            let name = sheet.text(c"name");
            assert!(
                b.lo.x >= area.lo.x - 0.01
                    && b.lo.y >= area.lo.y - 0.01
                    && b.hi.x <= area.hi.x + 0.01
                    && b.hi.y <= area.hi.y + 0.01,
                "{name:?} item {i} leaves the page: {:?} {:?} in {:?} {:?}",
                (b.lo.x, b.lo.y),
                (b.hi.x, b.hi.y),
                (area.lo.x, area.lo.y),
                (area.hi.x, area.hi.y)
            );
            for other in boxes[..i].iter().chain(covers) {
                let inside = Bounds {
                    lo: add(other.lo, v(0.01, 0.01)),
                    hi: sub(other.hi, v(0.01, 0.01)),
                    valid: true,
                };
                assert!(!overlap(*b, inside), "{name:?} item {i} overlaps");
            }
        }
    }
    items
}

#[test]
fn every_size_fits_without_overlap() {
    for size in SIZES {
        for metric in [false, true] {
            for portrait in [false, true] {
                let mut recipe = recipe(size);
                recipe.portrait = portrait;
                let mut facts = facts_with(BLANK, house(), metric);
                let set = compose(&mut facts, &recipe, &Tweaks::default());
                assert!(set.pages() <= MAX_SHEETS as usize);
                let (layout, _) = finished(&facts, &set, &recipe).unwrap();
                let items = check_pages(layout.view(), &[]);
                assert!(items >= house().len(), "{size:?} has {items} items");
                for item in layout
                    .view()
                    .field(c"sheets")
                    .children()
                    .flat_map(|s| s.field(c"items").children())
                {
                    if item.has(c"scale") {
                        let at = scales
                            .iter()
                            .position(|s| s.name.text() == item.text(c"scale"))
                            .unwrap();
                        assert_ne!(imperial_scale(at), metric);
                    }
                }
            }
        }
    }
}

#[test]
fn a_small_house_uses_the_usual_scale() {
    let mut facts = facts_with(BLANK, house(), false);
    let set = compose(&mut facts, &Recipe::default(), &Tweaks::default());
    assert!(row(&set, "floor:f1").scale.starts_with("1/4"));
    assert_eq!(row(&set, "floor:f1").name, "First Floor Plan");
    // The cover comes first, and lists every page.
    assert_eq!(set.rows[0].key, "cover");
    assert!(set.rows.iter().all(|r| r.action == Action::Add && r.on));
    let numbers: Vec<_> = set.rows.iter().map(|r| r.number.clone()).collect();
    assert_eq!(numbers[..3], ["A-1", "A-2", "A-3"]);
    let (layout, first) = finished(&facts, &set, &Recipe::default()).unwrap();
    assert_eq!(
        layout.view().field(c"sheets").at(0).id(),
        first.unwrap().as_c_str()
    );
}

#[test]
fn a_page_template_and_strip_stay_clear() {
    let cover = box_at(v(0.5, 0.5), v(30., 1.5));
    let recipe = Recipe {
        strip: STRIP_NAMES.iter().position(|s| s.0 == c"bottom").unwrap(),
        ..Recipe::default()
    };
    let mut facts = facts_with(BLANK, house(), false);
    facts.template = vec![cover];
    let set = compose(&mut facts, &recipe, &Tweaks::default());
    let (layout, _) = finished(&facts, &set, &recipe).unwrap();
    check_pages(layout.view(), &[cover]);
    let page = layout.view().field(c"sheets").at(1);
    assert!(frame_of(layout.view(), page).bottom > 0.);
    // A border around the whole page is not in the way.
    let area = box_at(v(1., 1.), v(20., 15.));
    let border = box_at(v(0.5, 0.5), v(23., 17.));
    let (left, clear) = clear_area(area, &[border]);
    assert!(clear && left.lo.x == 1. && left.hi.y == 16.);
    // Something in the middle cannot be avoided, and is reported.
    let (_, clear) = clear_area(area, &[box_at(v(9., 7.), v(4., 3.))]);
    assert!(!clear);
}

#[test]
fn a_long_schedule_keeps_every_row_once() {
    let mut facts = facts_with(BLANK, vec![schedule("door-schedule", 900)], false);
    let recipe = recipe(c"tabloid");
    let set = compose(&mut facts, &recipe, &Tweaks::default());
    let (layout, _) = finished(&facts, &set, &recipe).unwrap();
    check_pages(layout.view(), &[]);
    let mut next = 0;
    let mut parts = 0;
    for item in layout
        .view()
        .field(c"sheets")
        .children()
        .flat_map(|s| s.field(c"items").children())
    {
        if item.is(c"kind", c"schedule") {
            assert_eq!(item.num(c"rowFrom") as i32, next);
            next = item.number(c"rowTo", 900.) as i32;
            parts += 1;
        }
    }
    assert_eq!(next, 900);
    assert!(parts > 2, "{parts} parts");
    // Every part is known, so nothing changes the next time.
    let mut facts = applied(&facts, &set, &recipe, vec![schedule("door-schedule", 900)]);
    assert!(!compose(&mut facts, &recipe, &Tweaks::default()).changes());
}

#[test]
fn a_second_run_changes_nothing() {
    for size in SIZES {
        let recipe = recipe(size);
        let mut facts = facts_with(BLANK, house(), false);
        let set = compose(&mut facts, &recipe, &Tweaks::default());
        let mut facts = applied(&facts, &set, &recipe, house());
        // Composing again from the same facts gives the same answer.
        for _ in 0..2 {
            let set = compose(&mut facts, &recipe, &Tweaks::default());
            for row in &set.rows {
                assert_eq!(row.action, Action::Keep, "{}: {:?}", row.key, row.detail);
            }
            assert!(!set.changes());
        }
        assert_eq!(
            Recipe::read(facts.layout.view().field(RECORD).field(c"recipe")),
            recipe
        );
    }
}

#[test]
fn a_changed_plan_updates_untouched_pages_in_place() {
    let mut next = house();
    next[2].drawn = box_at(v(0., 0.), v(1500., 900.));
    next.push(source(Kind::Floor, "f3", "Third Floor Plan", 400., 300.));
    let mut facts = generated(house(), next);
    let page = sheet(&facts, c"First Floor Plan");
    let (page_id, item_id) = (
        page.id().to_owned(),
        page.field(c"items").at(0).id().to_owned(),
    );
    let set = compose(&mut facts, &Recipe::default(), &Tweaks::default());
    let floor = row(&set, "floor:f1");
    assert_eq!((floor.action, floor.on), (Action::Update, true));
    assert!(floor.detail[0].contains("scale"), "{:?}", floor.detail);
    assert_eq!(row(&set, "floor:f2").action, Action::Keep);
    let at = |key: &str| set.rows.iter().position(|r| r.key == key).unwrap();
    assert_eq!(row(&set, "floor:f3").action, Action::Add);
    assert_eq!(at("floor:f3"), at("floor:f2") + 1);
    let (layout, _) = finished(&facts, &set, &Recipe::default()).unwrap();
    let page = layout.view().field(c"sheets").find_id(&page_id);
    assert_eq!(page.field(c"items").at(0).id(), item_id.as_c_str());
    check_pages(layout.view(), &[]);
}

#[test]
fn edited_pages_titles_and_numbers_are_preserved() {
    let mut next = house();
    for i in [2, 3] {
        next[i].drawn = box_at(v(0., 0.), v(1500., 900.));
    }
    let mut facts = generated(house(), next);
    // Move the drawing on one page, and add a note to the elevations.
    edit_page(&mut facts, c"First Floor Plan", |page| {
        page.field(c"items").at(0).set_number(c"x", 2.25);
    });
    edit_page(&mut facts, c"Exterior Elevations", |page| {
        let mut items = page.field(c"items");
        let mut note = items.append_object();
        note.set_text(c"id", c"mine");
        note.set_text(c"kind", c"text");
        note.set_text(c"text", c"My note");
    });
    edit_page(&mut facts, c"Second Floor Plan", |page| {
        page.set_text(c"name", c"Upstairs");
        page.set_text(c"number", c"X-9");
        page.set_flag(c"customNumber", true);
    });
    let before = saved(sheet(&facts, c"First Floor Plan"));
    let set = compose(&mut facts, &Recipe::default(), &Tweaks::default());
    assert_eq!(row(&set, "floor:f1").action, Action::Keep);
    // Only the title and number were changed, so the drawing can follow.
    let second = row(&set, "floor:f2");
    assert_eq!(
        (second.action, &*second.name, &*second.number),
        (Action::Update, "Upstairs", "X-9")
    );
    assert_eq!(row(&set, "elevation").action, Action::Keep);
    let (layout, _) = finished(&facts, &set, &Recipe::default()).unwrap();
    let sheets = layout.view().field(c"sheets");
    let kept = sheets
        .children()
        .find(|s| s.is(c"name", c"First Floor Plan"))
        .unwrap();
    assert_eq!(saved(kept), before);
    let upstairs = sheets
        .children()
        .find(|s| s.is(c"name", c"Upstairs"))
        .unwrap();
    assert!(upstairs.is(c"number", c"X-9") && upstairs.flag(c"customNumber"));
    let elevations = sheets
        .children()
        .find(|s| s.is(c"name", c"Exterior Elevations"))
        .unwrap();
    assert!(!elevations.field(c"items").find_id(c"mine").is_null());
    // Another run finds the same edits.
    let mut again = applied(&facts, &set, &Recipe::default(), house());
    let set = compose(&mut again, &Recipe::default(), &Tweaks::default());
    assert_eq!(row(&set, "floor:f1").action, Action::Keep);
    assert_eq!(row(&set, "floor:f2").name, "Upstairs");
}

#[test]
fn an_edited_page_takes_updates_only_where_there_is_room() {
    for blocked in [false, true] {
        let mut next = house();
        next[2].drawn = box_at(v(-40., 25.), v(800., 410.));
        let mut facts = generated(house(), next);
        edit_page(&mut facts, c"First Floor Plan", |page| {
            let mut items = page.field(c"items");
            let first = items.view().at(0);
            let (at, h) = (first.xy(), first.num(c"h"));
            let mut note = items.append_object();
            note.set_text(c"id", c"mine");
            note.set_text(c"kind", c"text");
            note.set_text(c"text", c"Mine");
            let x = if blocked { at.x - 0.6 } else { at.x };
            put_box(
                &mut note,
                v(x, if blocked { at.y } else { at.y + h + 1. }),
                v(0.5, 0.3),
            );
        });
        let set = compose(&mut facts, &Recipe::default(), &Tweaks::default());
        let floor = row(&set, "floor:f1");
        assert_eq!(
            floor.action,
            if blocked {
                Action::Keep
            } else {
                Action::Update
            }
        );
        assert_eq!(floor.review.is_empty(), !blocked);
        let (layout, _) = finished(&facts, &set, &Recipe::default()).unwrap();
        let page = layout
            .view()
            .field(c"sheets")
            .children()
            .find(|s| s.is(c"name", c"First Floor Plan"));
        assert!(!page.unwrap().field(c"items").find_id(c"mine").is_null());
    }
}

#[test]
fn removed_pages_and_items_do_not_come_back() {
    let mut facts = generated(house(), house());
    edit_page(&mut facts, c"Details", |page| {
        page.field(c"items").remove(0);
    });
    let at = facts
        .layout
        .view()
        .field(c"sheets")
        .children()
        .position(|s| s.is(c"name", c"Roof Plan"))
        .unwrap();
    facts.layout.edit().field(c"sheets").remove(at as i32);
    let before = facts.layout.view().field(c"sheets").count();
    let set = compose(&mut facts, &Recipe::default(), &Tweaks::default());
    let roof = row(&set, "roof:f2");
    assert_eq!((roof.action, roof.on), (Action::Add, false));
    assert!(!roof.review.is_empty());
    assert_eq!(row(&set, "detail").action, Action::Keep);
    assert_eq!(set.pages(), before as usize);
    // The user can still ask for it.
    let mut tweaks = Tweaks::default();
    tweaks.checked.insert("roof:f2".to_owned(), true);
    let set = compose(&mut facts, &Recipe::default(), &tweaks);
    assert!(row(&set, "roof:f2").on);
}

#[test]
fn own_pages_stay_and_unneeded_pages_are_only_removed_on_request() {
    let own = r#"{"titleBlock":{},"sheets":[{"id":"u1","name":"My page","number":"Z1","customNumber":true,"items":[{"id":"i1","kind":"text","text":"Hi","x":1,"y":1,"w":3,"h":1}]}]}"#;
    let mut facts = facts_with(own, house(), false);
    let mine = saved(facts.layout.view().field(c"sheets").at(0));
    let recipe = Recipe::default();
    let set = compose(&mut facts, &recipe, &Tweaks::default());
    assert_eq!(
        (set.rows[0].action, &*set.rows[0].number),
        (Action::Keep, "Z1")
    );
    let fewer: Vec<Source> = house()
        .into_iter()
        .filter(|s| s.kind != Kind::Roof)
        .collect();
    let mut facts = applied(&facts, &set, &recipe, fewer);
    assert_eq!(saved(sheet(&facts, c"My page")), mine);
    let set = compose(&mut facts, &recipe, &Tweaks::default());
    let roof = row(&set, "roof:f2");
    assert_eq!(
        (roof.action, roof.on, roof.act()),
        (Action::Remove, false, "Keep")
    );
    assert!(!set.changes());
    let mut tweaks = Tweaks::default();
    tweaks.checked.insert("roof:f2".to_owned(), true);
    let set = compose(&mut facts, &recipe, &tweaks);
    let (layout, _) = finished(&facts, &set, &recipe).unwrap();
    assert!(!layout
        .view()
        .field(c"sheets")
        .children()
        .any(|s| s.is(c"name", c"Roof Plan")));
}

#[test]
fn a_schedule_too_wide_for_the_paper_is_left_out() {
    let mut wide = schedule("door-schedule", 3);
    let table = wide.table.as_mut().unwrap();
    for _ in 0..60 {
        let mut table = table.edit();
        let mut columns = table.field(c"columns");
        columns
            .append_object()
            .set_text(c"label", c"Another long heading");
    }
    let mut facts = facts_with("{}", vec![wide], false);
    let mut tweaks = Tweaks::default();
    tweaks.checked.insert("schedule".to_owned(), true);
    let set = compose(&mut facts, &recipe(c"letter"), &tweaks);
    let page = row(&set, "schedule");
    assert!(
        !page.on && page.review[0].contains("does not fit"),
        "{:?}",
        page.review
    );
}

#[test]
fn an_empty_plan_offers_nothing() {
    let mut facts = facts_with("{}", Vec::new(), false);
    let set = compose(&mut facts, &Recipe::default(), &Tweaks::default());
    assert!(!set.changes());
    assert!(set.rows.iter().all(|r| r.action == Action::Keep));
}

#[test]
fn numbering_styles_avoid_numbers_in_use() {
    let own = r#"{"sheets":[{"id":"u1","name":"Mine","number":"A2","customNumber":true,"items":[]},{"id":"u2","name":"Other","number":"A-102","customNumber":true,"items":[]}]}"#;
    let sources = || {
        vec![
            source(Kind::Floor, "f1", "First Floor Plan", 500., 400.),
            source(Kind::Floor, "f2", "Second Floor Plan", 500., 400.),
            source(Kind::Foundation, "f0", "Foundation Plan", 500., 400.),
        ]
    };
    for (numbering, wanted) in [(1, ["A4", "A5", "A6"]), (2, ["A-101", "A-103", "S-101"])] {
        let mut facts = facts_with(own, sources(), false);
        let recipe = Recipe {
            numbering,
            ..Recipe::default()
        };
        let set = compose(&mut facts, &recipe, &Tweaks::default());
        let numbers =
            ["floor:f1", "floor:f2", "foundation:f0"].map(|k| row(&set, k).number.clone());
        assert_eq!(numbers, wanted);
        // The numbers belong to the set, so they are not seen as edits.
        let mut facts = applied(&facts, &set, &recipe, sources());
        assert!(!compose(&mut facts, &recipe, &Tweaks::default()).changes());
        // Another style renumbers only the generated pages.
        let set = compose(&mut facts, &Recipe::default(), &Tweaks::default());
        assert_eq!(set.rows[0].number, "A2");
        assert!(row(&set, "floor:f1").on);
        let mut facts = applied(&facts, &set, &Recipe::default(), sources());
        assert!(!compose(&mut facts, &Recipe::default(), &Tweaks::default()).changes());
    }
}

#[test]
fn list_choices_are_carried_out() {
    let mut facts = facts_with(BLANK, house(), false);
    let mut tweaks = Tweaks::default();
    tweaks
        .names
        .insert("floor:f1".to_owned(), "Main Level".to_owned());
    tweaks
        .numbers
        .insert("floor:f1".to_owned(), "A-900".to_owned());
    tweaks.checked.insert("roof:f2".to_owned(), false);
    let set = compose(&mut facts, &Recipe::default(), &tweaks);
    let mut order: Vec<String> = set.rows.iter().map(|r| r.key.clone()).collect();
    order.reverse();
    tweaks.order = order.clone();
    let set = compose(&mut facts, &Recipe::default(), &tweaks);
    assert_eq!(
        set.rows.iter().map(|r| r.key.clone()).collect::<Vec<_>>(),
        order
    );
    let mut facts = applied(&facts, &set, &Recipe::default(), house());
    let page = sheet(&facts, c"Main Level");
    assert!(page.is(c"number", c"A-900"));
    let set = compose(&mut facts, &Recipe::default(), &Tweaks::default());
    for row in &set.rows {
        assert!(!row.on, "{}: {:?}", row.key, row.detail);
    }
    assert!(!set.changes());
    assert_eq!(row(&set, "floor:f1").name, "Main Level");
    assert!(!row(&set, "roof:f2").on);
    // Leaving an update out keeps the page exactly as it was.
    let mut tweaks = Tweaks::default();
    tweaks.names.insert("floor:f2".to_owned(), "Top".to_owned());
    tweaks.checked.insert("floor:f2".to_owned(), false);
    let set = compose(&mut facts, &Recipe::default(), &tweaks);
    assert_eq!(
        (&*row(&set, "floor:f2").name, set.changes()),
        ("Second Floor Plan", false)
    );
}

#[test]
fn details_keep_their_numbers() {
    let details = |n: usize| -> Vec<Source> {
        (0..n)
            .map(|i| {
                source(
                    Kind::Detail,
                    &format!("d{i}"),
                    &format!("Detail {i}"),
                    40.,
                    40.,
                )
            })
            .collect()
    };
    let mut facts = generated(details(3), details(5));
    let set = compose(&mut facts, &Recipe::default(), &Tweaks::default());
    assert_eq!(row(&set, "detail").action, Action::Update);
    let facts = applied(&facts, &set, &Recipe::default(), details(5));
    let numbers: Vec<_> = sheet(&facts, c"Details")
        .field(c"items")
        .children()
        .map(|i| i.text(c"detailNumber").to_str().unwrap().to_owned())
        .collect();
    assert_eq!(numbers, ["1", "2", "3", "4", "5"]);
}

#[test]
fn marks_from_a_file_are_checked() {
    let layout = r#"{"sheets":[
        {"id":"a","name":"A","set":{"role":"nothing","print":"0123456789abcdef"},"items":[{"id":"i","kind":"text","set":{"role":"x","print":"0123456789abcdef"}}]},
        {"id":"b","name":"B","set":{"role":"cover","print":"short"},"items":[]},
        {"id":"c","name":"C","set":7,"items":[]}],
        "sheetSet":{"seen":["one",5,"",{"a":1}],"recipe":{"paper":"none","order":["roof","roof",3,"cover"]},"more":"text"}}"#;
    let facts = facts_with(layout, Vec::new(), false);
    let view = facts.layout.view();
    for sheet in view.field(c"sheets").children() {
        assert!(!sheet.has(MARK));
        assert!(sheet.field(c"items").children().all(|i| !i.has(MARK)));
    }
    let record = view.field(RECORD);
    assert_eq!(record.field(c"seen").count(), 1);
    assert!(!record.has(c"more"));
    assert_eq!(Recipe::read(record.field(c"recipe")).order[0], Kind::Roof);
    let facts = facts_with(r#"{"sheetSet":[1,2]}"#, Vec::new(), false);
    assert!(!facts.layout.view().has(RECORD));
}

#[test]
fn recipes_round_trip_and_reject_bad_values() {
    let mut recipe = recipe(c"tabloid");
    recipe.portrait = true;
    recipe.numbering = 2;
    recipe.strip = 3;
    recipe.template = false;
    recipe.revisions = false;
    recipe.kinds[Kind::Roof as usize] = false;
    recipe.schedules = [false, true, true, true, false, true, true, false];
    recipe.order.reverse();
    recipe.set_title(Kind::Detail, "Details");
    assert_eq!(Recipe::read(recipe.write().view()), recipe);
    // Every schedule can be switched on, although two are off by default.
    recipe.schedules = [true; SCHEDULES.len()];
    assert_eq!(Recipe::read(recipe.write().view()), recipe);
    let bad = json::Owned::from_bytes(
        br#"{"paper":4,"numbering":"x","strip":[],"skip":"cover","titles":{"cover":"a\nb"}}"#,
    )
    .unwrap();
    let mut expected = Recipe::default();
    expected.set_title(Kind::Cover, "a b");
    assert_eq!(Recipe::read(bad.view()), expected);
}

#[test]
fn templates_are_limited_and_saved() {
    let folder = std::env::temp_dir().join(format!("homecraft-sheet-sets-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("sets.json");
    let units: Vec<u16> = file.to_str().unwrap().encode_utf16().collect();
    let path = DrawingPath::new(&units).unwrap();
    let mut all = Templates::load_at(&path).unwrap();
    assert!(all.rows.is_empty());
    for n in 0..MAX_TEMPLATES {
        all.put(&format!("Set {n}"), recipe(c"arch-c")).unwrap();
    }
    assert!(all.put("One more", Recipe::default()).is_err());
    assert_eq!(all.put("SET 3", Recipe::default()), Ok(3));
    all.save_at(&path).unwrap();
    let back = Templates::load_at(&path).unwrap();
    assert_eq!(back.rows, all.rows);
    // A damaged file is reported, and never replaced.
    std::fs::write(&file, "{").unwrap();
    assert!(Templates::load_at(&path).is_err());
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Opt in with HOMECRAFT_TEST_PROJECTS. Prints counts only.
#[test]
fn sample_plans_make_complete_sets() {
    let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
        return;
    };
    let library = json::Owned::from_bytes(include_bytes!("../../native/library.json")).unwrap();
    let mut plans = Vec::new();
    for entry in std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .take(200)
    {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "caproj") {
            continue;
        }
        let mut archive = crate::project_import::archive::Archive::open(&path).unwrap();
        for i in 0..archive.entries.len() {
            if archive.entries[i].extension() == "plan" {
                let data = archive.read(i).unwrap();
                plans.extend(crate::binary_plan::sample_model(&data, library.view()));
            }
        }
    }
    with_test_editor(|| {
        let (old_library, old_doc) = (app().lib.get(), app().doc.get());
        app().lib.set(Library {
            data: library.view().as_ptr().cast_mut(),
            ..old_library
        });
        for (n, drawing) in plans.iter().enumerate() {
            let mut doc = old_doc;
            doc.plan = drawing.view().as_ptr().cast_mut();
            app().doc.set(doc);
            let started = std::time::Instant::now();
            // SAFETY: this thread's editor shows the sample, which is not
            // changed until the document is put back.
            let mut facts = unsafe { sources::gather() }.unwrap();
            let read = started.elapsed().as_millis();
            for size in SIZES {
                let recipe = recipe(size);
                let started = std::time::Instant::now();
                let set = compose(&mut facts, &recipe, &Tweaks::default());
                let planned = started.elapsed().as_millis();
                let (layout, _) = finished(&facts, &set, &recipe).unwrap();
                let own = facts.layout.view().field(c"sheets").count();
                let mut added = layout.view().duplicate().unwrap();
                added.edit().field(c"sheets").retain_rows(|s| s.has(MARK));
                let items = check_pages(added.view(), &[]);
                let review = set.rows.iter().filter(|r| !r.review.is_empty()).count();
                println!(
                    "sheet set sample {n} {size:?}: {} sources, {own} own pages, {} pages, {items} items, {review} to review, read {read} ms, planned {planned} ms",
                    facts.sources.len(),
                    set.pages()
                );
            }
        }
        app().doc.set(old_doc);
        app().lib.set(old_library);
    });
}

#[test]
fn a_detail_that_moves_to_another_page_keeps_its_number_and_id() {
    let detail = |i: usize| source(Kind::Detail, &format!("d{i}"), &format!("Detail {i}"), 250., 250.);
    let before = || (1..30).map(detail).collect::<Vec<_>>();
    let after = || (0..30).map(detail).collect::<Vec<_>>();
    let mut facts = generated(before(), after());
    let shown = |layout: PlanRef<'_>| -> HashMap<CString, [CString; 2]> {
        layout
            .field(c"sheets")
            .children()
            .flat_map(|s| s.field(c"items").children())
            .filter(|item| is_detail(*item))
            .map(|item| {
                let pair = [item.id(), item.text(c"detailNumber")].map(CStr::to_owned);
                (item.text(c"detailId").to_owned(), pair)
            })
            .collect()
    };
    let old = shown(facts.layout.view());
    let pages = facts.layout.view().field(c"sheets").count();
    assert!(pages > 3, "{pages}");
    let set = compose(&mut facts, &Recipe::default(), &Tweaks::default());
    let (layout, _) = finished(&facts, &set, &Recipe::default()).unwrap();
    let new = shown(layout.view());
    assert_eq!(new.len(), 30);
    for (id, was) in &old {
        assert_eq!(&new[id], was, "{id:?}");
    }
    let numbers: HashSet<_> = new.values().map(|v| &v[1]).collect();
    assert_eq!(numbers.len(), 30);
}

/// Two assemblies that share a layer, in the editor's plan.
#[test]
fn assemblies_fill_one_complete_schedule() {
    let mut library = json::Owned::from_bytes(br#"{"schedules":[]}"#).unwrap();
    construction::add_definitions(library.edit().field(c"schedules"));
    let layers = r#"[{"id":"x","name":"1/2 Drywall","material":"drywall","thickness":0.5,"role":"standard"}]"#;
    let source = format!(
        r#"{{"levels":[{{"id":"f1","name":"Floor 1","kind":"floor"}}],"assemblies":[
        {{"id":"a1","kind":"floor","mark":"F1","name":"One","layers":{layers}}},
        {{"id":"a2","kind":"floor","mark":"F2","name":"Two","layers":{layers}}}]}}"#
    );
    let mut drawing = json::Owned::from_bytes(source.as_bytes()).unwrap();
    with_test_editor(|| {
        let (old_library, old_doc) = (app().lib.get(), app().doc.get());
        app().lib.set(Library {
            data: library.as_mut_ptr(),
            ..old_library
        });
        let mut doc = old_doc;
        doc.plan = drawing.as_mut_ptr();
        app().doc.set(doc);
        // SAFETY: this thread's editor shows the test plan, which is only read.
        let facts = unsafe { sources::gather() }.unwrap();
        let mut layout = draft_layout(library.view(), drawing.view()).unwrap();
        // SAFETY: as above, with a separate draft layout.
        let made = unsafe { populate_sheets(layout.edit(), true) };
        app().doc.set(old_doc);
        app().lib.set(old_library);
        let found: Vec<_> = facts
            .sources
            .iter()
            .filter(|s| s.kind == Kind::Schedule)
            .collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "assembly-schedule");
        let rows = found[0].table.as_ref().unwrap().view().field(c"rows").count();
        assert_eq!(rows, 4, "each assembly keeps its own layers");
        let mut off = Recipe::default();
        assert!(off.wants_schedule(c"assembly-schedule"));
        off.schedules[6] = false;
        assert!(!off.wants_schedule(c"assembly-schedule"));
        assert!(made);
        let placed: Vec<_> = layout
            .view()
            .field(c"sheets")
            .children()
            .flat_map(|s| s.field(c"items").children())
            .filter(|item| item.is(c"kind", c"schedule"))
            .map(|item| item.text(c"scheduleId").to_owned())
            .collect();
        assert_eq!(placed, [c"assembly-schedule".to_owned()]);
    });
}
