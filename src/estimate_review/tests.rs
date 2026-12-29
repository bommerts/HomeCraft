use super::*;

fn tree(text: &str) -> json::Owned {
    json::Owned::from_bytes(text.as_bytes()).unwrap()
}

/// A stand-in for the estimate: rows with the marks the calculation adds.
fn report(rows: &str) -> json::Owned {
    let mut report = tree(&format!(r#"{{"taxRate":10,"rows":{rows}}}"#));
    for i in 0..report.view().field(c"rows").count() {
        let mut edit = report.edit();
        price_row(&mut edit.field(c"rows").at(i));
    }
    report
}

const PLAN: &str = r##"{"levels":[{"id":"L","name":"Main"}],"materialsListRows":[
 {"id":"a","importFile":"bid","description":"#2SPF","size":"2\" x 4\"","unit":"lf","qty":100,"category":"Framing","accounting":"--N/A--"},
 {"id":"b","importFile":"bid","description":"ridge vent","unit":"lf","qty":10,"category":"Roofing"},
 {"id":"c","importFile":"bid","description":"unknown thing","qty":0,"category":"Roofing","accounting":"400 - Roof"},
 {"id":"d","importFile":"bid","description":"soffit","unit":"sf","qty":10,"unitCost":1.5,"category":"Roofing","accounting":"400 - Roof","supplier":"Yard"},
 {"id":"e","importFile":"bid","description":"fascia","unit":"lf","qty":10,"unitCost":2,"category":"Roofing","accounting":"400 - Roof"}]}"##;
const REPORT: &str = r##"[
 {"manualIndex":0,"id":"a","source":"Imported","missing":true,"importFile":"bid","description":"#2SPF","size":"2\" x 4\"","unit":"lf","qty":100,"category":"Framing","accounting":"--N/A--"},
 {"manualIndex":1,"id":"b","source":"Imported","missing":true,"importFile":"bid","description":"ridge vent","unit":"lf","qty":10,"category":"Roofing"},
 {"manualIndex":2,"id":"c","source":"Imported","missing":true,"importFile":"bid","description":"unknown thing","qty":0,"category":"Roofing","accounting":"400 - Roof"},
 {"manualIndex":3,"id":"d","source":"Imported","importFile":"bid","description":"soffit","unit":"sf","qty":10,"unitCost":1.5,"category":"Roofing","accounting":"400 - Roof","supplier":"Yard"},
 {"manualIndex":4,"id":"e","source":"Imported","importFile":"bid","description":"fascia","unit":"lf","qty":10,"unitCost":2,"category":"Roofing","accounting":"400 - Roof"},
 {"code":"batt-r20","source":"Built-in","description":"Batt insulation","unit":"sf","qty":50,"unitCost":0.5,"labor":0.3,"category":"Insulation"}]"##;
const BOOK: &str = r#"{"desc:2x4 #2 spf":{"unit":"yd","unitCost":2.4,"supplier":"Mill","accounting":"100 - Wood"},
 "desc:ridge vents":{"unit":"ea","unitCost":9}}"#;

fn review(plan: &str, rows: &str, book: &str) -> Review {
    let (book, built_in) = (tree(book), tree(r#"[{"code":"ridge-vent","unit":"lf","unitCost":3}]"#));
    Review::new(tree(plan), report(rows), book.view(), built_in.view())
}
fn sample() -> Review {
    review(PLAN, REPORT, BOOK)
}

#[test]
fn only_exact_quotes_start_ticked() {
    let review = sample();
    let ticks: Vec<_> = review.lines.iter().map(|l| l.ticked).collect();
    assert_eq!(ticks, [true, false, false, false, false, false]);
    let price = review.lines[0].price(&review.index).unwrap();
    assert!((price.price - 0.8).abs() < 1e-12 && !price.allowance);
    // The quote per piece cannot price a length. The allowance can, by hand.
    let vent = &review.lines[1];
    assert_eq!(review.status(vent), "Allowance");
    assert!(vent.price(&review.index).unwrap().allowance);
    assert!(review.explain(vent).contains("not a quote"));
    assert_eq!(vent.hits.len(), 2);
    // Without a source there is no suggestion.
    assert!(review.lines[2].hits.is_empty() && review.lines[2].price(&review.index).is_none());
    assert_eq!(review.lines[2].needs(), ["Price", "Count", "Unit"]);
    assert_eq!(review.lines[5].needs(), ["Quote (planning allowance)", "Accounting code"]);
    assert!(review.lines[3].needs().is_empty());
}

#[test]
fn progress_counts_and_totals_follow_the_ticks() {
    let mut review = sample();
    // 15 + 20 + 25 + 15 labor, and 10 percent tax on the 60 of materials.
    let p = review.progress();
    assert_eq!(p.before, 81.);
    assert_eq!(p.after, 81. + 88.);
    assert_eq!((p.lines, p.priced, p.priced_after, p.missing, p.allowances, p.others, p.ticked), (6, 2, 3, 2, 1, 0, 1));
    assert!(review.set_tick(0, false) && !review.set_tick(2, true));
    assert_eq!(review.progress().after, 81.);
    review.toggle_others(&[2, 3, 5]);
    let p = review.progress();
    // A priced line keeps its price. The allowance and its labor go away.
    assert_eq!((p.others, p.missing, p.after), (2, 2, 38.5));
    review.toggle_others(&[2, 5]);
    assert_eq!((review.progress().others, review.progress().ticked), (0, 0));
}

#[test]
fn ticked_lines_are_written_and_the_rest_stays() {
    let mut review = sample();
    let mut plan = tree(PLAN);
    review.set_tick(1, true);
    review.toggle_others(&[2]);
    review.lines[5].typed.price = Some(0.75);
    assert!(review.set_tick(5, true));
    let done = review.apply(plan.edit());
    assert_eq!(done, Applied { priced: 3, others: 1, filled: 0, edited: 0 });
    let rows = plan.view().field(ROWS);
    assert!((rows.at(0).num(c"unitCost") - 0.8).abs() < 1e-12);
    assert!(rows.at(0).is(c"accounting", c"--N/A--") && !rows.at(0).has(c"supplier"));
    assert!(rows.at(0).is(c"importFile", c"bid") && !rows.at(0).has(ALLOWANCE));
    // An accepted allowance is still known as one.
    assert!(is_allowance(rows.at(1)) && by_others(rows.at(2)));
    assert!(!rows.at(2).has(c"unitCost"));
    let before = tree(PLAN);
    for i in [3, 4] {
        assert!(rows.at(i).same_value(before.view().field(ROWS).at(i)));
    }
    assert_eq!(plan.view().field(c"costs").field(c"batt-r20").num(c"unitCost"), 0.75);
    // A line that moved in the meantime is left alone.
    let mut other = tree(r#"{"materialsListRows":[{"id":"x"}]}"#);
    review.lines.truncate(1);
    assert_eq!(review.apply(other.edit()), Applied::default());
    assert!(!other.view().field(ROWS).at(0).has(c"unitCost"));
}

#[test]
fn accounting_codes_come_only_from_consistent_data() {
    let mut review = sample();
    // Three coded roofing lines agree. Framing takes the matched item's.
    assert_eq!(review.lines[1].new_accounting(&review.index).unwrap().0, "400 - Roof");
    assert_eq!(review.lines[0].new_accounting(&review.index).unwrap().0, "100 - Wood");
    assert!(review.lines[5].new_accounting(&review.index).is_none());
    review.fill = true;
    let mut plan = tree(PLAN);
    assert_eq!(review.apply(plan.edit()).filled, 2);
    let row = plan.view().field(ROWS).at(0);
    assert!(row.is(c"accounting", c"100 - Wood") && row.is(c"supplier", c"Mill"));
    let mixed = REPORT.replace(r#""unitCost":2,"category":"Roofing","accounting":"400 - Roof""#, r#""unitCost":2,"category":"Roofing","accounting":"500 - Other""#);
    let review = super::tests::review(PLAN, &mixed, "{}");
    assert!(review.lines[1].new_accounting(&review.index).is_none());
}

#[test]
fn master_prices_leave_out_allowances_and_other_units() {
    let mut review = sample();
    review.set_tick(1, true);
    // The first line came from the Master List, the second is an allowance.
    assert!(review.master_prices(tree(BOOK).view()).0.is_empty());
    review.lines[0].typed.price = Some(0.9);
    review.lines[1].typed.price = Some(4.);
    let book = tree(r#"{"desc:ridge vent":{"unit":"ea","unitCost":9}}"#);
    let (prices, left) = review.master_prices(book.view());
    assert_eq!((prices.len(), left), (1, 1));
    assert_eq!(prices[0].0.as_c_str(), c"desc:#2spf 2\" x 4\"");
    assert!(prices[0].1.view().is(c"unit", c"lf") && prices[0].1.view().num(c"unitCost") == 0.9);
    assert!(!prices[0].1.view().has(c"accounting"));
}

#[test]
fn a_price_file_adds_matches_and_keeps_answers() {
    let mut review = sample();
    review.lines[2].typed.price = Some(12.);
    review.set_tick(2, true);
    let file = "Item code,Description,UOM,Price,Vendor\r\nRV-1,Ridge vent,ft,$2.75,Depot\r\n,Free,ea,0,\r\n,Bad,ea,x,\r\nU-1,unknown thing,,\"$1,234.50/pc\",\r\n";
    let prices = file_prices(file.as_bytes().to_vec()).unwrap();
    assert_eq!(prices.len(), 2);
    assert_eq!((prices[1].price, prices[1].unit.as_str()), (1234.5, "ea"));
    assert!(review.use_file("quote", prices));
    assert_eq!(review.status(&review.lines[1]), "Exact");
    assert!(review.lines[1].ticked && review.explain(&review.lines[1]).contains("Price file: quote"));
    assert_eq!(review.lines[2].price(&review.index).unwrap().price, 12.);
    let known = review.known;
    assert!(review.use_file("again", Vec::new()));
    assert_eq!(review.index.offers.len(), known);
    assert_eq!(review.status(&review.lines[1]), "Allowance");
    assert!(!review.lines[1].ticked && review.lines[2].ticked);
    for bad in ["", "Description,Count\nx,1\n", "Description,Price,Unit cost\nx,1,2\n", "Description,Price\nx,\n"] {
        assert!(file_prices(bad.as_bytes().to_vec()).is_err(), "{bad:?}");
    }
}

#[test]
fn an_edit_does_not_accept_a_match() {
    let supplier = |name: &str| Typed { supplier: Some(name.into()), ..Typed::default() };
    let mut review = sample();
    // The vent has only an allowance, which nobody ticked.
    assert!(review.take_edit(1, supplier("Yard"), None).is_err());
    assert_eq!(review.status(&review.lines[1]), "Not used");
    let mut plan = tree(PLAN);
    review.apply(plan.edit());
    let row = plan.view().field(ROWS).at(1);
    assert!(row.is(c"supplier", c"Yard") && !row.has(c"unitCost"));
    // A match that was ticked before stays in use.
    review.take_edit(0, supplier("Mill 2"), None).unwrap();
    assert!(review.lines[0].ticked && review.lines[0].price(&review.index).is_some());
    // Neither does a price file that is picked later.
    let file = b"Description,UOM,Price\r\nRidge vent,ft,2.75\r\n".to_vec();
    review.use_file("quote", file_prices(file).unwrap());
    let vent = &review.lines[1];
    assert!(vent.ticked && vent.price(&review.index).is_none() && !vent.hits.is_empty());
    let unit = Typed { unit: Some("yd".into()), ..Typed::default() };
    assert!(review.take_edit(0, unit, None).is_err());
    assert!(review.lines[0].ticked && review.lines[0].price(&review.index).is_none());
}

#[test]
fn exported_allowances_do_not_come_back_as_quotes() {
    let mut out = Vec::new();
    let rows = report(r#"[{"code":"batt-r20","source":"Built-in","description":"Batt insulation","unit":"sf","qty":5,"unitCost":0.5},
      {"code":"foam","source":"Plan","description":"Foam","unit":"sf","qty":5,"unitCost":2,"allowance":2},
      {"code":"assembly-a1-l1","source":"Item","description":"Board","unit":"sf","qty":5,"unitCost":3}]"#);
    crate::price_import::write_full(&mut out, rows.view()).unwrap();
    let prices: Vec<_> = file_prices(out).unwrap().iter().map(|p| p.price).collect();
    assert_eq!(prices, [3.]);
}

#[test]
fn a_price_typed_for_an_assembly_layer_is_not_an_allowance() {
    let rows = r#"[{"code":"assembly-a1-l1","source":"Item","description":"Board","unit":"sf","qty":5,"unitCost":3}]"#;
    let review = review(r#"{"levels":[]}"#, rows, "{}");
    assert_eq!(review.lines[0].now, Now::Priced);
}

#[test]
fn saved_lists_are_reviewed_on_their_own_rows() {
    let plan = r#"{"levels":[],"materialsLists":[{"id":"s","name":"Old","kind":"report","rows":[
      {"item":"ridge vent","unit":"lf","qty":3,"unitCost":0},
      {"item":"joist","unit":"lf","qty":3,"unitCost":2,"allowance":2},
      {"item":"beam","unit":"lf","qty":3,"notPriced":true}]}]}"#;
    let mut review = review(plan, "[]", r#"{"RV-1":{"description":"ridge vent","unit":"lf","unitCost":2}}"#);
    assert_eq!(review.scopes.len(), 2);
    review.scope = 1;
    let rows = report(r#"[{"reportIndex":0,"description":"ridge vent","unit":"lf","qty":3,"unitCost":0},
      {"reportIndex":1,"description":"joist","unit":"lf","qty":3,"unitCost":2},
      {"reportIndex":2,"description":"beam","unit":"lf","qty":3}]"#);
    review.load(rows.view());
    let now: Vec<_> = review.lines.iter().map(|l| l.now).collect();
    assert_eq!(now, [Now::Missing, Now::Allowance, Now::Others]);
    assert!(review.lines[0].ticked);
    let mut plan = tree(plan);
    review.toggle_others(&[2]);
    review.apply(plan.edit());
    let saved = plan.view().field(LISTS).at(0).field(c"rows");
    assert_eq!(saved.at(0).num(c"unitCost"), 2.);
    assert!(!saved.at(2).has(NOT_PRICED));
}

#[test]
fn ten_thousand_lines_load_and_tick_quickly() {
    let rows: Vec<_> = (0..10_000)
        .map(|i| format!(r#"{{"manualIndex":{},"source":"Imported","missing":true,"description":"part {i} white","unit":"ea","qty":1}}"#, i % 4000))
        .collect();
    let book: Vec<_> = (0..4000)
        .map(|i| format!(r#""P-{i}":{{"description":"part {i} white","unit":"ea","unitCost":2}}"#))
        .collect();
    let start = std::time::Instant::now();
    let mut review = review(r#"{"levels":[]}"#, &format!("[{}]", rows.join(",")), &format!("{{{}}}", book.join(",")));
    assert_eq!(review.progress().ticked, 4000);
    println!("10,000 lines loaded in {:?}", start.elapsed());
    let start = std::time::Instant::now();
    for i in 0..20 {
        review.set_tick(i, false);
        review.progress();
    }
    println!("one tick takes {:?}", start.elapsed() / 20);
}

/// Opt in with HOMECRAFT_TEST_PROJECTS. Prints counts only.
#[test]
fn sample_estimate_gaps() {
    let Some(folder) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
        return;
    };
    let Ok(data) = std::fs::read(std::path::Path::new(&folder).join("material list.csv")) else {
        return;
    };
    let lines = crate::price_import::sample_rows(data);
    let mut plan = tree(r#"{"levels":[],"materialsListRows":[]}"#);
    let mut rows = json::Owned::empty_array();
    for (i, line) in lines.into_iter().enumerate() {
        let mut row = line.view().duplicate().unwrap();
        row.edit().set_number(c"manualIndex", i as f64);
        row.edit().set_text(c"source", c"Imported");
        if !row.view().has(c"unitCost") {
            row.edit().set_flag(c"missing", true)
        }
        price_row(&mut row.edit());
        rows.edit().append_owned(row);
        plan.edit().field(ROWS).append_owned(line);
    }
    let mut report = json::Owned::empty_object();
    report.edit().replace(c"rows", rows);
    let (book, built_in) = (json::Owned::empty_object(), json::Owned::empty_array());
    let review = Review::new(plan, report, book.view(), built_in.view());
    let count = |test: &dyn Fn(&Line) -> bool| review.lines.iter().filter(|l| test(l)).count();
    let level = |c| count(&|l: &Line| l.hit().is_some_and(|h| h.confidence == c && h.units.factor().is_some()));
    let p = review.progress();
    println!(
        "sample: {} lines, {} missing a price, {} without an accounting code, {} known prices; matches {} exact, {} likely, {} weak, {} other unit; {} ticked, {} accounting suggestions",
        p.lines, count(&|l| l.now == Now::Missing), count(&|l| blank(&l.text.accounting)), review.known,
        level(Confidence::Exact), level(Confidence::Likely), level(Confidence::Weak),
        count(&|l| l.hit().is_some_and(|h| h.units == Units::Differ)), p.ticked,
        count(&|l| l.new_accounting(&review.index).is_some())
    );
    assert_eq!((p.lines, count(&|l| l.now == Now::Missing)), (185, 172));
    // Every ticked line takes its price from an equal item of the same size.
    assert!(count(&|l| l.ticked && l.hit().is_none()) == 0);
}
