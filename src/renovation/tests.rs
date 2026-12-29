use super::classify::{Choices, Row, Side, State};
use super::quantities::{calculate, compare, drawings, Quantity};
use super::store::{match_floors, pack, set_choice, BASE};
use super::*;

const PLAN: &str = r#"{"version":1,
"levels":[{"id":"f1","name":"First Floor","elevation":0,"height":108},
          {"id":"f2","name":"Second Floor","elevation":120,"height":96}],
"walls":[
 {"id":"w1","levelId":"f1","a":{"x":0,"y":0},"b":{"x":240,"y":0},"thickness":6,"height":108},
 {"id":"w2","levelId":"f1","a":{"x":240,"y":0},"b":{"x":240,"y":180},"thickness":6,"height":108},
 {"id":"w3","levelId":"f1","a":{"x":240,"y":180},"b":{"x":0,"y":180},"thickness":6,"height":108},
 {"id":"w4","levelId":"f1","a":{"x":0,"y":180},"b":{"x":0,"y":0},"thickness":6,"height":108}],
"openings":[{"id":"o1","wallId":"w1","kind":"window","offset":60,"width":36,"height":48,"sill":36}],
"objects":[{"id":"c1","levelId":"f1","name":"Base","x":100,"y":100,"width":24,"depth":24,"height":34}]}"#;

fn with_library<R>(work: impl FnOnce(PlanRef<'_>) -> R) -> R {
    with_test_editor(|| {
        let data = json::Owned::from_bytes(include_bytes!("../../native/library.json")).unwrap();
        let old = app().lib.get();
        app().lib.set(Library { data: data.view().as_ptr().cast_mut(), ..old });
        let result = work(data.view());
        app().lib.set(old);
        result
    })
}

fn sample() -> json::Owned {
    json::Owned::from_bytes(PLAN.as_bytes()).unwrap()
}

fn compare_plans(old: &json::Owned, new: &json::Owned, choices: &Choices) -> Model {
    let from = Drawings {
        existing: old.view(),
        saved: old.view(),
        proposed: new.view(),
        library: PlanRef::empty(),
    };
    classify(from, choices)
}

/// The work found after an edit, leaving out what stays.
fn after(edit: impl FnOnce(&mut json::Owned)) -> Vec<Row> {
    let (old, mut new) = (sample(), sample());
    edit(&mut new);
    let mut model = compare_plans(&old, &new, &Choices::new());
    model.rows.retain(|r| r.state != State::Remain);
    model.rows
}

fn wall(plan: &mut json::Owned, id: &CStr, a: V, b: V) {
    let mut root = plan.edit();
    let mut list = root.ensure_array(c"walls");
    let mut row = list.append_object();
    row.set_text(c"id", id);
    row.set_text(c"levelId", c"f1");
    row.set_point(c"a", a);
    row.set_point(c"b", b);
    row.set_number(c"thickness", 6.);
    row.set_number(c"height", 108.);
}

fn drop_row(plan: &mut json::Owned, list: &CStr, id: &CStr) {
    plan.edit().field(list).retain_rows(|r| r.id() != id);
}

fn length_of(shape: &classify::Shape) -> f64 {
    dist(shape.points[0], shape.points[1])
}

#[test]
fn the_same_drawing_has_no_work() {
    with_test_editor(|| {
        assert!(after(|_| {}).is_empty());
        let same = compare_plans(&sample(), &sample(), &Choices::new());
        assert_eq!(same.rows.len(), 6);
        assert!(same.rows.iter().all(|r| r.side == Side::Both && !r.by_hand));
    });
}

#[test]
fn a_split_wall_is_still_the_same_wall() {
    with_test_editor(|| {
        let rows = after(|p| {
            drop_row(p, c"walls", c"w1");
            wall(p, c"n1", v(0., 0.), v(130., 0.));
            wall(p, c"n2", v(240., 0.), v(130., 0.));
            p.edit().field(c"openings").at(0).set_text(c"wallId", c"n1");
        });
        assert!(rows.is_empty(), "{} rows", rows.len());
    });
}

#[test]
fn only_the_removed_part_of_a_wall_is_demolished() {
    with_test_editor(|| {
        // An opening cut out of the middle leaves two walls with other IDs.
        let rows = after(|p| {
            drop_row(p, c"walls", c"w3");
            wall(p, c"n1", v(240., 180.), v(160., 180.));
            wall(p, c"n2", v(100., 180.), v(0., 180.));
        });
        assert_eq!(rows.len(), 1);
        assert!(rows[0].state == State::Demolish && rows[0].id.as_c_str() == c"w3");
        assert_eq!(rows[0].old.len(), 1);
        assert!((length_of(&rows[0].old[0]) - 60.).abs() < 0.01);
        assert!(rows[0].work.is_empty());
    });
}

#[test]
fn only_the_added_part_of_a_wall_is_new() {
    with_test_editor(|| {
        let rows = after(|p| {
            p.edit().field(c"walls").at(0).set_point(c"b", v(300., 0.));
        });
        assert_eq!(rows.len(), 1);
        assert!(rows[0].state == State::New && rows[0].old.is_empty());
        assert!((length_of(&rows[0].work[0]) - 60.).abs() < 0.01);
    });
}

#[test]
fn moved_and_resized_items_are_altered() {
    with_test_editor(|| {
        let rows = after(|p| {
            let mut root = p.edit();
            root.field(c"openings").at(0).set_number(c"width", 48.);
            root.field(c"objects").at(0).set_number(c"x", 150.);
            root.field(c"walls").at(1).set_point(c"a", v(200., 0.));
            root.field(c"walls").at(1).set_point(c"b", v(200., 180.));
        });
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.state == State::Altered));
        let find = |id: &CStr| rows.iter().find(|r| r.id.as_c_str() == id).unwrap();
        assert!(find(c"o1").detail.contains("Size changed") && find(c"o1").old.is_empty());
        assert!(find(c"c1").detail.starts_with("Moved") && find(c"c1").old.len() == 1);
        assert!(find(c"w2").old.len() == 1 && find(c"w2").work.len() == 1);
    });
}

#[test]
fn labels_and_layers_are_not_work() {
    with_test_editor(|| {
        let rows = after(|p| {
            let mut root = p.edit();
            root.field(c"objects").at(0).set_text(c"name", c"Sink base");
            root.field(c"objects").at(0).set_text(c"note", c"Check");
            root.field(c"objects").at(0).set_text(c"finish", c"");
        });
        assert!(rows.is_empty());
    });
}

#[test]
fn items_with_other_ids_match_by_place() {
    with_test_editor(|| {
        let rows = after(|p| {
            let mut root = p.edit();
            root.field(c"objects").at(0).set_text(c"id", c"other");
            root.field(c"openings").at(0).set_text(c"id", c"other-window");
        });
        assert!(rows.is_empty());
        // The same place with another kind of opening is other work.
        let rows = after(|p| {
            let mut root = p.edit();
            let mut openings = root.field(c"openings");
            openings.at(0).set_text(c"id", c"door");
            openings.at(0).set_text(c"kind", c"door");
        });
        let states: Vec<_> = rows.iter().map(|r| r.state).collect();
        assert_eq!(states, [State::Demolish, State::New]);
    });
}

#[test]
fn choices_made_by_hand_win() {
    with_test_editor(|| {
        let (old, mut new) = (sample(), sample());
        drop_row(&mut new, c"objects", c"c1");
        wall(&mut new, c"n1", v(120., 0.), v(120., 180.));
        let choose = |id: &CStr, state| Choices::from([(id.to_owned(), state)]);
        let state = |choices: &Choices, id: &CStr| {
            let model = compare_plans(&old, &new, choices);
            let row = model.rows.into_iter().find(|r| r.id.as_c_str() == id).unwrap();
            (row.state, row.by_hand)
        };
        assert_eq!(state(&Choices::new(), c"c1"), (State::Demolish, false));
        assert_eq!(state(&choose(c"c1", State::Remain), c"c1"), (State::Remain, true));
        assert_eq!(state(&choose(c"n1", State::Remain), c"n1"), (State::Remain, true));
        assert_eq!(state(&choose(c"o1", State::New), c"o1"), (State::New, true));
        // A wall marked to go is listed once.
        let model = compare_plans(&old, &new, &choose(c"w2", State::Demolish));
        let rows: Vec<_> = model.rows.iter().filter(|r| r.id.as_c_str() == c"w2").collect();
        assert!(rows.len() == 1 && rows[0].state == State::Demolish && rows[0].by_hand);
        // An item that is only in the old drawing cannot be new.
        assert_eq!(state(&choose(c"c1", State::New), c"c1"), (State::Demolish, false));
    });
}

#[test]
fn choices_are_stored_once_and_removed_again() {
    let mut overlay = json::Owned::empty_object();
    assert!(set_choice(&mut overlay, c"w1", Some(State::New)));
    assert!(set_choice(&mut overlay, c"w1", Some(State::Remain)));
    let choices = read_choices(overlay.view());
    assert!(choices.len() == 1 && choices[c"w1"] == State::Remain);
    assert!(set_choice(&mut overlay, c"w1", None));
    assert!(overlay.view().field(c"items").is_null());
    for i in 0..4000 {
        assert!(set_choice(&mut overlay, &CString::new(format!("i{i}")).unwrap(), Some(State::New)));
    }
    assert!(!set_choice(&mut overlay, c"more", Some(State::New)));
    assert!(set_choice(&mut overlay, c"i5", None));
    assert!(set_choice(&mut overlay, c"more", Some(State::New)));
}

#[test]
fn the_existing_condition_survives_saving() {
    with_library(|_| {
        let mut plan = sample();
        plan.edit().set_text(c"notes", c"not part of it");
        let base = pack(plan.view()).unwrap();
        plan.edit().replace(BASE, base);
        let text = plan.view().encode_bounded(1 << 20).unwrap();
        let opened = json::Owned::from_bytes(text.as_bytes()).unwrap();
        store::forget();
        // SAFETY: the test library is active on this thread.
        let read = unsafe { existing(opened.view()) }.unwrap();
        assert_eq!(read.saved.view().field(c"walls").count(), 4);
        assert!(read.saved.view().field(c"notes").is_null());
        assert!(changed(read.saved.view(), plan.view()).is_empty());
        // The updated copy does not differ from the plan it was made from.
        let from = Drawings {
            existing: read.plan.view(),
            saved: read.saved.view(),
            proposed: plan.view(),
            library: PlanRef::empty(),
        };
        let model = classify(from, &Choices::new());
        assert!(model.rows.iter().all(|r| r.state == State::Remain));
        store::forget();
    });

    fn changed(a: PlanRef<'_>, b: PlanRef<'_>) -> Vec<CString> {
        crate::compare::changed_fields(a.field(c"walls"), b.field(c"walls"))
    }
}

#[test]
fn a_damaged_existing_condition_is_refused() {
    with_library(|_| {
        let base = pack(sample().view()).unwrap();
        let (size, data) = (base.view().num(c"size"), base.view().text(c"data").to_owned());
        let read = |size: f64, data: &CStr| {
            let mut plan = json::Owned::empty_object();
            let mut base = json::Owned::empty_object();
            base.edit().set_number(c"size", size);
            base.edit().set_text(c"data", data);
            plan.edit().replace(BASE, base);
            store::forget();
            // SAFETY: the test library is active on this thread.
            unsafe { existing(plan.view()) }.is_some()
        };
        assert!(read(size, &data));
        for size in [0., -1., 1., size - 1., size + 1., 1e12, f64::NAN] {
            assert!(!read(size, &data), "{size}");
        }
        for text in [c"!!!!", c"AAAA", c"====", c"e30"] {
            assert!(!read(size, text));
        }
        let half = CString::new(&data.to_bytes()[..data.count_bytes() / 2]).unwrap();
        assert!(!read(size, &half));
        store::forget();
    });
}

#[test]
fn floors_of_an_import_match_by_name_or_height() {
    let open = sample();
    let mut other = sample();
    {
        let mut root = other.edit();
        let mut levels = root.field(c"levels");
        levels.at(0).set_text(c"id", c"f2");
        levels.at(1).set_text(c"id", c"x9");
        levels.at(1).set_text(c"name", c"Upstairs");
        for i in 0..4 {
            root.field(c"walls").at(i).set_text(c"levelId", c"f2");
        }
    }
    // The name decides over a height, and an ID over a name.
    levels(&mut other, 0, c"y1");
    assert_eq!(match_floors(&mut other, open.view()), 0);
    let ids: Vec<_> = other.view().field(c"levels").children().map(|l| l.id().to_owned()).collect();
    assert_eq!(ids, [c"f1".to_owned(), c"f2".to_owned()]);
    assert_eq!(other.view().field(c"walls").at(0).text(c"levelId"), c"f1");

    levels(&mut other, 1, c"attic");
    other.edit().field(c"levels").at(1).set_text(c"name", c"Attic");
    other.edit().field(c"levels").at(1).set_number(c"elevation", 230.);
    assert_eq!(match_floors(&mut other, open.view()), 1);
    assert_eq!(other.view().field(c"levels").at(0).id(), c"f1");

    fn levels(plan: &mut json::Owned, index: i32, id: &CStr) {
        let old = plan.view().field(c"levels").at(index).id().to_owned();
        plan.edit().field(c"levels").at(index).set_text(c"id", id);
        for i in 0..plan.view().field(c"walls").count() {
            if plan.view().field(c"walls").at(i).text(c"levelId") == old.as_c_str() {
                plan.edit().field(c"walls").at(i).set_text(c"levelId", id);
            }
        }
    }
}

fn report(rows: &[(&CStr, f64)]) -> json::Owned {
    let mut out = json::Owned::empty_object();
    {
        let mut root = out.edit();
        let mut list = root.ensure_array(c"rows");
        for (name, qty) in rows {
            let mut row = list.append_object();
            row.set_text(c"category", c"Framing");
            row.set_text(c"description", name);
            row.set_text(c"unit", c"ea");
            row.set_number(c"qty", *qty);
            row.set_number(c"price", 99.);
        }
    }
    out
}

#[test]
fn demolition_and_purchase_stay_separate() {
    let existing = report(&[(c"Stud", 20.), (c"Drywall", 10.), (c"Same", 5.)]);
    let stays = report(&[(c"Stud", 12.), (c"Drywall", 11.), (c"Same", 5.)]);
    let proposed = report(&[(c"Stud", 18.), (c"Drywall", 11.), (c"Same", 5.), (c"Door", 1.)]);
    let rows = compare([existing.view(), stays.view(), proposed.view()], false);
    let row = |name: &str| rows.iter().find(|r| r.item == name).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!((row("Stud").removed, row("Stud").added, row("Stud").net), (8., 6., -2.));
    // Closing a hole needs more drywall, which is bought and not removed.
    assert_eq!((row("Drywall").removed, row("Drywall").added), (0., 1.));
    assert_eq!((row("Door").removed, row("Door").added), (0., 1.));
    // Less of something without any alteration is only a net change.
    let less = report(&[(c"Stud", 4.)]);
    for (altered, removed) in [(false, 0.), (true, 8.)] {
        let rows = compare([stays.view(), stays.view(), less.view()], altered);
        let stud = rows.iter().find(|r| r.item == "Stud").unwrap();
        assert_eq!((stud.removed, stud.added, stud.net), (removed, 0., -8.));
    }
}

#[test]
fn what_stays_is_cut_from_the_existing_drawing() {
    with_test_editor(|| {
        let (old, mut new) = (sample(), sample());
        new.edit().field(c"walls").at(0).set_point(c"a", v(100., 0.));
        drop_row(&mut new, c"openings", c"o1");
        let model = compare_plans(&old, &new, &Choices::new());
        let [before, stays, after] = drawings(old.view(), new.view(), &model);
        let first = |plan: &json::Owned| length(plan.view().field(c"walls").at(0).direction());
        assert_eq!((first(&before), first(&stays), first(&after)), (240., 140., 140.));
        assert_eq!(before.view().field(c"openings").count(), 1);
        assert_eq!(stays.view().field(c"openings").count(), 0);
        // A window in the part that stays keeps its place.
        let (old, mut new) = (sample(), sample());
        new.edit().field(c"walls").at(0).set_point(c"a", v(20., 0.));
        new.edit().field(c"openings").at(0).set_number(c"offset", 40.);
        let model = compare_plans(&old, &new, &Choices::new());
        let [_, stays, _] = drawings(old.view(), new.view(), &model);
        assert_eq!(stays.view().field(c"openings").at(0).num(c"offset"), 40.);
        assert_eq!(model.rows.iter().filter(|r| r.state != State::Remain).count(), 1);
    });
}

fn total(rows: &[Quantity]) -> (f64, f64) {
    rows.iter().fold((0., 0.), |t, r| (t.0 + r.removed, t.1 + r.added))
}

#[test]
fn the_estimate_shows_only_the_difference() {
    with_library(|_| {
        // SAFETY: the test library is active on this thread.
        let run = |old: &json::Owned, new: &json::Owned, choices: &Choices| unsafe {
            calculate(old.view(), new.view(), &compare_plans(old, new, choices))
        };
        let (rows, limited) = run(&sample(), &sample(), &Choices::new());
        assert!(rows.is_empty() && !limited);
        let mut new = sample();
        wall(&mut new, c"n1", v(120., 0.), v(120., 180.));
        let (rows, _) = run(&sample(), &new, &Choices::new());
        let (removed, added) = total(&rows);
        assert!(removed < 0.01 && added > 1., "{removed} {added}");
        let (rows, _) = run(&new, &sample(), &Choices::new());
        assert!(total(&rows).0 > 1.);
        // Marked as already there, the wall is neither bought nor removed.
        let there = Choices::from([(c"n1".to_owned(), State::Remain)]);
        assert!(run(&sample(), &new, &there).0.is_empty());
        assert!(run(&new, &sample(), &there).0.is_empty());
    });
}

/// Counts and times only. The projects are private.
#[test]
fn renovation_samples() {
    let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
        return;
    };
    with_library(|library| {
        let mut sample = 0;
        for file in std::fs::read_dir(root).unwrap().flatten() {
            let file = file.path();
            if file.extension().is_none_or(|e| e != "caproj") {
                continue;
            }
            let mut archive = crate::project_import::archive::Archive::open(&file).unwrap();
            for i in 0..archive.entries.len() {
                if archive.entries[i].extension() != "plan" {
                    continue;
                }
                let data = archive.read(i).unwrap();
                let Some(plan) = crate::binary_plan::sample_model(&data, library) else {
                    continue;
                };
                // SAFETY: the plan is detached and the test library is active.
                let Some(doc) = (unsafe { PreviewDocument::load(plan) }) else {
                    continue;
                };
                sample += 1;
                let old = doc.drawing().duplicate().unwrap();
                let mut new = old.view().duplicate().unwrap();
                let full = old.view().encode_bounded(1 << 28).unwrap().as_bytes().len();
                let start = Instant::now();
                let packed = pack(old.view()).map(|b| b.view().text(c"data").count_bytes());
                let packing = start.elapsed();
                let start = Instant::now();
                let same = compare_plans(&old, &new, &Choices::new());
                let comparing = start.elapsed();
                assert!(!same.limited);
                let changed = same.rows.iter().filter(|r| r.state != State::Remain).count();
                assert_eq!(changed, 0);
                // Take out every tenth wall and add one.
                let mut n = 0;
                new.edit().field(c"walls").retain_rows(|_| {
                    n += 1;
                    n % 10 != 0
                });
                let edited = compare_plans(&old, &new, &Choices::new());
                // Openings of the walls that went are demolished with them.
                let lost = |group| {
                    let lost = |r: &&Row| r.state == State::Demolish && r.group == group;
                    edited.rows.iter().filter(lost).count()
                };
                let hosted = |plan: &json::Owned| {
                    let walls = classify::by_id(plan.view().field(c"walls"));
                    let list = plan.view().field(c"openings").children();
                    list.filter(|o| walls.contains_key(o.text(c"wallId"))).count()
                };
                eprintln!(
                    "Renovation sample {sample}: rows for {} walls and {} openings, {} openings were in those walls",
                    lost(0),
                    lost(1),
                    hosted(&old) - hosted(&new),
                );
                let start = Instant::now();
                // SAFETY: the test library is active on this thread.
                let (rows, limited) = unsafe { calculate(old.view(), new.view(), &edited) };
                let count = |state| edited.rows.iter().filter(|r| r.state == state).count();
                eprintln!(
                    "Renovation sample {sample}: {} items, {full} bytes, packed {packed:?} in {packing:?}, compared in {comparing:?}; {} walls out: {} demolish, {} new, {} altered; {} material rows in {:?}, limited {limited}",
                    same.rows.len(),
                    n / 10,
                    count(State::Demolish),
                    count(State::New),
                    count(State::Altered),
                    rows.len(),
                    start.elapsed(),
                );
            }
        }
    });
}

#[test]
fn a_window_goes_with_its_wall_and_has_its_own_row() {
    with_test_editor(|| {
        // Four walls out, one of which holds a window: five things to remove.
        let rows = after(|p| p.edit().field(c"walls").retain_rows(|_| false));
        let groups: Vec<_> = rows.iter().map(|r| r.group).collect();
        assert_eq!(groups, [0, 0, 0, 0, 1]);
        assert!(rows.iter().all(|r| r.state == State::Demolish));
    });
}

#[test]
fn part_of_a_wall_cannot_be_marked_as_what_it_already_is() {
    with_test_editor(|| {
        let shown = |b: V| {
            let mut rows = after(|p| p.edit().field(c"walls").at(0).set_point(c"b", b));
            assert_eq!(rows.len(), 1);
            rows.remove(0)
        };
        // A choice covers the whole wall, so this would take out the rest.
        let shorter = shown(v(150., 0.));
        assert_eq!(shorter.choices(), [State::Remain]);
        let longer = shown(v(300., 0.));
        assert!(!longer.choices().contains(&State::New));
        // The part keeps its choice in the list after it is marked.
        let (old, mut new) = (sample(), sample());
        new.edit().field(c"walls").at(0).set_point(c"b", v(150., 0.));
        let there = Choices::from([(c"w1".to_owned(), State::Remain)]);
        let model = compare_plans(&old, &new, &there);
        let row = model.rows.iter().find(|r| r.side == Side::Existing).unwrap();
        assert!(row.by_hand && row.choices() == [State::Remain]);
    });
}

#[test]
fn packed_data_survives_many_blocks() {
    let mut seed = 7u32;
    let data: Vec<u8> = (0..300_000usize)
        .map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            if i % 90_000 < 30_000 { (seed >> 24) as u8 } else { b"wall,240,"[i % 9] }
        })
        .collect();
    for size in [1, 32_767, 32_768, 32_769, data.len()] {
        let packed = crate::pdf::deflate(&data[..size]);
        let read = crate::project_import::archive::inflate(&packed, size).unwrap();
        assert!(read == data[..size], "{size}");
    }
}

/// Open a drawing in the test editor with an existing condition.
fn with_open<R>(old: &json::Owned, new: &json::Owned, view: View, work: impl FnOnce() -> R) -> R {
    let mut plan = new.view().duplicate().unwrap();
    let mut overlay = json::Owned::empty_object();
    overlay.edit().set_text(c"view", view.key());
    overlay.edit().set_text(c"date", c"2026-01-02");
    plan.edit().replace(FIELD, overlay);
    plan.edit().replace(BASE, pack(old.view()).unwrap());
    let editor = app();
    forget();
    // SAFETY: the test editor has no other document, and this one is
    // released before the next one opens.
    unsafe { assert!(load_drawing(editor.doc.as_ptr(), plan)) };
    editor.level.set(0);
    editor.view.set(PLAN_VIEW);
    editor.width.set(1200);
    editor.height.set(900);
    editor.zoom.set(3.);
    editor.center.set(v(120., 90.));
    editor.printing.set(false);
    let result = work();
    forget();
    // SAFETY: as above.
    unsafe { release_doc(editor.doc.as_ptr()) };
    result
}

fn overlay_edit(edit: impl FnOnce(PlanEdit<'_>)) {
    // SAFETY: the test owns the open plan, with no other borrow of it.
    edit(unsafe { PlanEdit::from_raw(plan()) }.into_field(FIELD));
}

fn set_flags(sheets: bool, print: bool) {
    overlay_edit(|mut overlay| {
        overlay.set_flag(c"sheets", sheets);
        overlay.set_flag(c"print", print);
    });
}

/// The page contents of an exported PDF.
fn exported(layout: Option<PlanRef<'_>>) -> String {
    let path = std::env::temp_dir().join(format!(
        "homecraft-renovation-{}-{:?}.pdf",
        std::process::id(),
        std::thread::current().id()
    ));
    let units: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(path.as_os_str()).collect();
    let target = DrawingPath::new(&units).unwrap();
    let file = crate::files::StagedFile::create(&target).unwrap();
    // SAFETY: the open plan does not change during the export.
    let saved = file.write_with(|out| unsafe {
        match layout {
            Some(layout) => crate::pdf::pdf_pages(out, layout, &[0], SheetStyle::default()),
            None => crate::sheets::drawing_pdf(out),
        }
    });
    assert!(saved);
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let find = |from: usize, word: &[u8]| {
        bytes[from..].windows(word.len()).position(|w| w == word).map(|i| i + from)
    };
    let (mut text, mut at) = (String::new(), 0);
    while let Some(start) = find(at, b"\nstream\n") {
        let end = find(start, b"\nendstream").unwrap();
        let body = &bytes[start + 8..end];
        if bytes[start.saturating_sub(60)..start].windows(11).any(|w| w == b"FlateDecode") {
            let plain = crate::pdf_read::inflate(body, 1 << 26).unwrap();
            text += &String::from_utf8_lossy(&plain);
        } else {
            text += &String::from_utf8_lossy(body);
        }
        at = end;
    }
    text
}

const PDF_RED: &str = "0.9373 0.2510 0.1255 RG";
const PDF_GREEN: &str = "0.0078 0.5922 0.3216 RG";

#[test]
fn the_overlay_reaches_a_pdf() {
    with_library(|_| {
        let (old, mut new) = (sample(), sample());
        new.edit().field(c"walls").at(0).set_point(c"b", v(150., 0.));
        wall(&mut new, c"n1", v(60., 0.), v(60., 180.));
        with_open(&old, &new, View::Combined, || {
            let layout = json::Owned::from_bytes(
                br#"{"defaults":{"paper":"letter","orientation":"landscape"},"sheets":[{"id":"s","items":[
                {"id":"i","kind":"plan","levelId":"f1","x":1,"y":1,"w":8,"h":6,"cx":120,"cy":90}]}]}"#,
            )
            .unwrap();
            let page = |sheets, print| {
                set_flags(sheets, print);
                exported(Some(layout.view()))
            };
            let shown = page(true, true);
            let count = |ink: &str| shown.matches(ink).count();
            eprintln!("PDF: {} bytes, {} red, {} green", shown.len(), count(PDF_RED), count(PDF_GREEN));
            assert!(count(PDF_RED) > 0 && count(PDF_GREEN) > 0);
            assert!(shown.contains("To be demolished"));
            for (sheets, print) in [(true, false), (false, true), (false, false)] {
                assert!(!page(sheets, print).contains(PDF_RED), "{sheets} {print}");
            }
        });
    });
}

#[test]
fn printing_the_plan_itself_needs_only_the_print_option() {
    with_library(|_| {
        let (old, mut new) = (sample(), sample());
        drop_row(&mut new, c"walls", c"w3");
        with_open(&old, &new, View::Combined, || {
            // No layout pages, so this is the plan view itself.
            set_flags(true, false);
            assert!(!exported(None).contains(PDF_RED));
            set_flags(false, true);
            assert!(exported(None).contains(PDF_RED));
        });
    });
}

#[test]
fn drawings_too_large_to_compare_show_the_plan() {
    with_library(|_| {
        with_open(&sample(), &sample(), View::Existing, || {
            let drawn = || {
                let seen = Cell::new(std::ptr::null_mut());
                // SAFETY: the open plan is only looked up.
                draw_floor(|| seen.set(unsafe { plan() }));
                seen.get()
            };
            // SAFETY: as above.
            let open = unsafe { plan() };
            assert!(!drawn().is_null() && drawn() != open);
            // The place of the area label is kept for the next paint.
            draw_floor(|| {
                let mut faces = app().faces.get();
                assert!(!faces.living_ready);
                (faces.living_ready, faces.living_spot) = (true, v(5., 6.));
                app().faces.set(faces);
            });
            draw_floor(|| {
                let faces = app().faces.get();
                assert!(faces.living_ready && faces.living_spot.x == 5.);
            });
            // SAFETY: as above.
            let known = unsafe { compared() }.unwrap();
            let model = Model { limited: true, ..Model::default() };
            let existing = known.existing.clone();
            COMPARED.set(Some(Rc::new(Comparison { key: known.key, existing, model })));
            assert_eq!(drawn(), open);
        });
    });
}

#[test]
fn a_large_plan_repaints_quickly() {
    with_library(|_| {
        let big = |extra: f64| {
            let mut plan = sample();
            for i in 0..2500 {
                let (x, y) = (f64::from(i % 50) * 150., f64::from(i / 50) * 150. + 400.);
                let id = CString::new(format!("b{i}")).unwrap();
                wall(&mut plan, &id, v(x, y), v(x + 100. + extra * f64::from(i % 3), y));
            }
            plan
        };
        let start = Instant::now();
        with_open(&big(0.), &big(12.), View::Combined, || {
            eprintln!("Large plan opened in {:?}", start.elapsed());
            let surface = gdi::MemorySurface::dib(1200, -900).unwrap();
            app().zoom.set(0.12);
            app().center.set(v(3700., 3900.));
            let paint = || {
                let start = Instant::now();
                // SAFETY: the surface and the open plan outlive the paint.
                unsafe { render_plan(surface.dc()) };
                start.elapsed()
            };
            for view in View::ALL {
                overlay_edit(|mut overlay| overlay.set_text(c"view", view.key()));
                let (first, second) = (paint(), paint());
                eprintln!("Large plan, {}: first {first:?}, again {second:?}", view.label());
                assert!(second < Duration::from_secs(5));
            }
        });
    });
}
