//! Complete Estimate: review missing prices, quantities, units and accounting codes.
//!
//! Every suggestion comes from a price the user already has. A line without
//! a source stays empty. Nothing is written until the user applies it.
use crate::estimate::{
    by_others, cents, estimate_list, is_allowance, planning_price, price_row, ALLOWANCE, NOT_PRICED,
};
use crate::materials_list::{
    all_floors, draft_prices, floor_list, master_key, price_code, save_prices, shown_text,
    MAX_COST_ROWS, PRICE_BOOK, PRICE_FILE_LIMIT,
};
use crate::price_import::{
    file_name, file_prices, money, native, plain, plural, shorten, unit_name, wide, Mark, Outcome,
    MAX_AMOUNT,
};
use crate::*;
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};

mod matching;
use matching::{Confidence, Hit, Index, Offer, Origin, Traits, Units, Wanted};

const TITLE: &[u16] = wide_str!("Complete Estimate");
const ROWS: &CStr = c"materialsListRows";
const LISTS: &CStr = c"materialsLists";
/// Prices kept in memory for one review, from all sources together.
const OFFER_LIMIT: usize = 40_000;

/// Imported files write these where a cell has no single value.
fn blank(text: &str) -> bool {
    matches!(
        text.trim().to_lowercase().as_str(),
        "" | "-" | "--" | "n/a" | "--n/a--" | "none" | "tbd" | "multiple values"
    )
}

fn rate(price: f64) -> String {
    if (cents(price) - price).abs() > 1e-9 {
        format!("${}", significant_text(price, 8))
    } else {
        money(price)
    }
}

fn per(price: f64, unit: &str) -> String {
    if unit.is_empty() {
        format!("{} (no unit given)", rate(price))
    } else {
        format!("{} per {unit}", rate(price))
    }
}

// ------------------------------------------------------------------- lines

/// Where a line keeps its own price.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Place {
    /// A manual or imported line, by position and ID.
    Row(i32, CString),
    /// A line of a saved list, by list ID and position.
    Saved(CString, i32),
    /// A calculated line, priced by its cost code.
    Code(CString),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Now {
    Missing,
    Allowance,
    Others,
    Priced,
}

/// What the user typed for a line. Blank fields were left alone.
#[derive(Clone, Debug, Default, PartialEq)]
struct Typed {
    price: Option<f64>,
    qty: Option<f64>,
    unit: Option<String>,
    code: Option<String>,
    category: Option<String>,
    supplier: Option<String>,
    accounting: Option<String>,
}

struct Line {
    place: Place,
    /// The row of the materials report, for its amounts.
    row: json::Owned,
    now: Now,
    /// Labor and equipment that do not come from the built-in list.
    own: [f64; 2],
    /// Changing the category would change what this import replaces.
    fixed_category: bool,
    text: LineText,
    traits: Traits,
    hits: Vec<Hit>,
    /// The match in use, as a position in hits.
    pick: Option<usize>,
    typed: Typed,
    others: bool,
    ticked: bool,
    /// The user decided about this line, so a new price file leaves it.
    touched: bool,
    accounting: Option<(String, &'static str)>,
}

#[derive(Clone, Default)]
struct LineText {
    description: String,
    size: String,
    category: String,
    floor: String,
    unit: String,
    code: String,
    supplier: String,
    manufacturer: String,
    accounting: String,
}

impl LineText {
    fn read(row: PlanRef<'_>) -> Self {
        let text = |key: &CStr| plain(shown_text(row, key)).replace(['\r', '\n'], " ").trim().to_owned();
        Self {
            description: text(c"description"),
            size: text(c"size"),
            category: text(c"category"),
            floor: text(c"floor"),
            unit: unit_name(&text(c"unit")),
            code: text(c"code"),
            supplier: text(c"supplier"),
            manufacturer: text(c"manufacturer"),
            accounting: text(c"accounting"),
        }
    }
}

impl Line {
    /// `list` is the ID of a saved list, or empty.
    fn read(drawing: PlanRef<'_>, list: &CStr, row: PlanRef<'_>) -> Option<Self> {
        let index = |key: &CStr| row.num(key).clamp(0., f64::from(MAX_COST_ROWS)) as i32;
        let (place, entry) = if row.has(c"manualIndex") {
            let at = index(c"manualIndex");
            (Place::Row(at, row.id().to_owned()), drawing.field(ROWS).at(at))
        } else if row.has(c"reportIndex") {
            let at = index(c"reportIndex");
            let saved = drawing.field(LISTS).find_id(list).field(c"rows").at(at);
            (Place::Saved(list.to_owned(), at), saved)
        } else {
            let code = row.text(c"code");
            if !price_code(code) {
                return None;
            }
            (Place::Code(code.to_owned()), drawing.field(c"costs").field(code))
        };
        let now = if by_others(entry) {
            Now::Others
        } else if row.flag(c"missing")
            || matches!(place, Place::Saved(..)) && entry.num(c"unitCost") == 0.
        {
            Now::Missing
        } else if planning_price(row) || is_allowance(entry) {
            Now::Allowance
        } else {
            Now::Priced
        };
        let text = LineText::read(row);
        Some(Self {
            fixed_category: matches!(place, Place::Code(_)) || entry.flag(c"replacesCategory"),
            own: [c"labor", c"equipment"].map(|key| entry.num(key)),
            place,
            row: row.duplicate()?,
            now,
            traits: Traits::read(&text.code, &text.description, &text.size),
            text,
            hits: Vec::new(),
            pick: None,
            typed: Typed::default(),
            others: now == Now::Others,
            ticked: false,
            touched: false,
            accounting: None,
        })
    }

    fn count(&self) -> f64 {
        self.row.view().num(c"qty")
    }
    fn unit(&self) -> &str {
        self.typed.unit.as_deref().unwrap_or(&self.text.unit)
    }
    fn wants_price(&self) -> bool {
        self.now != Now::Priced
    }

    /// Lines that a person still has to look at, supplier aside.
    fn needs(&self) -> Vec<&'static str> {
        let mut list = Vec::new();
        match self.now {
            Now::Missing => list.push("Price"),
            Now::Allowance => list.push("Quote (planning allowance)"),
            Now::Others | Now::Priced => (),
        }
        let count = self.count();
        if count == 0. {
            list.push("Count")
        } else if count < 0. || !count.is_finite() {
            list.push("Count (negative)")
        }
        if self.text.unit.is_empty() {
            list.push("Unit")
        }
        if blank(&self.text.category) {
            list.push("Category")
        }
        if blank(&self.text.accounting) {
            list.push("Accounting code")
        }
        list
    }

    fn relink(&mut self, index: &Index) {
        self.hits.clear();
        self.pick = None;
        if !self.wants_price() {
            return;
        }
        let wanted = Wanted {
            traits: &self.traits,
            unit: self.typed.unit.as_deref().unwrap_or(&self.text.unit),
            manufacturer: &self.text.manufacturer,
            own_code: !matches!(self.place, Place::Code(_)) || self.row.view().has(c"sku"),
        };
        self.hits = index.find(&wanted, self.now == Now::Missing);
        self.pick = (!self.hits.is_empty()).then_some(0);
        // Only an undisputed exact match starts out ticked.
        self.ticked = self.now != Now::Others
            && index.settled(&self.hits)
            && self.hits[0].confidence == Confidence::Exact;
    }

    fn hit(&self) -> Option<&Hit> {
        self.hits.get(self.pick?)
    }

    fn price(&self, index: &Index) -> Option<Priced> {
        if self.others {
            return None;
        }
        if let Some(price) = self.typed.price {
            return Some(Priced { price, allowance: false, offer: None });
        }
        let hit = self.hit()?;
        Some(Priced {
            price: index.price(hit)?,
            allowance: index.offers[hit.offer].origin == Origin::Allowance,
            offer: Some(hit.offer),
        })
    }

    /// Material, markup, labor, equipment and line total, with the ticked
    /// change. The one cost rule is in price_row.
    fn amounts(&self, index: &Index) -> [f64; 5] {
        const KEYS: [&CStr; 5] =
            [c"material", c"markupAmount", c"laborAmount", c"equipmentAmount", c"subtotal"];
        let now = self.row.view();
        if !self.ticked {
            return KEYS.map(|key| now.num(key));
        }
        let mut row = json::Owned::empty_object();
        let mut edit = row.edit();
        for key in [c"qty", c"extra", c"beforeQty", c"beforeExtra", c"unitCost", c"markup", c"labor", c"equipment"] {
            edit.set_number(key, now.num(key))
        }
        if let Some(qty) = self.typed.qty {
            edit.set_number(c"qty", qty)
        }
        if self.others {
            edit.set_number(c"unitCost", 0.);
            edit.set_number(c"labor", self.own[0]);
            edit.set_number(c"equipment", self.own[1]);
        } else if let Some(new) = self.price(index) {
            edit.set_number(c"unitCost", new.price)
        }
        price_row(&mut edit);
        KEYS.map(|key| row.view().num(key))
    }

    /// Whether a tick on this line would change something.
    fn can_apply(&self, index: &Index, fill: bool) -> bool {
        self.others != (self.now == Now::Others)
            || self.typed != Typed::default()
            || self.price(index).is_some()
            || (fill && (self.new_accounting(index).is_some() || self.new_supplier(index).is_some()))
    }

    fn new_accounting(&self, index: &Index) -> Option<(String, &'static str)> {
        if !blank(&self.text.accounting) || self.typed.accounting.is_some() {
            return None;
        }
        // A weak match may be another product, with another code.
        let matched = self
            .price(index)
            .and_then(|p| p.offer)
            .filter(|_| self.hit().is_some_and(|h| h.confidence > Confidence::Weak))
            .map(|i| index.offers[i].accounting.as_str())
            .filter(|code| !blank(code));
        matched
            .map(|code| (code.to_owned(), "from the matched item"))
            .or_else(|| self.accounting.clone())
    }

    fn new_supplier(&self, index: &Index) -> Option<String> {
        if !blank(&self.text.supplier) || self.typed.supplier.is_some() {
            return None;
        }
        let supplier = &index.offers[self.price(index)?.offer?].supplier;
        (!blank(supplier)).then(|| supplier.clone())
    }
}

struct Priced {
    price: f64,
    allowance: bool,
    offer: Option<usize>,
}

// ----------------------------------------------------------- known prices

/// Collect the prices that the plan and the Master List already hold.
fn known_prices(drawing: PlanRef<'_>, report: PlanRef<'_>, book: PlanRef<'_>, built_in: PlanRef<'_>) -> Vec<Offer> {
    let mut offers = Vec::new();
    let mut push = |origin: Origin, text: LineText, price: f64| {
        let useful = price > 0. && price <= MAX_AMOUNT && offers.len() < OFFER_LIMIT;
        if !useful || (text.code.is_empty() && text.description.is_empty()) {
            return;
        }
        offers.push(Offer {
            origin,
            traits: Traits::read(&text.code, &text.description, &text.size),
            code: text.code,
            description: text.description,
            size: text.size,
            unit: text.unit,
            price,
            supplier: text.supplier,
            manufacturer: text.manufacturer,
            accounting: text.accounting,
        });
    };
    for item in book.children() {
        let Some(key) = item.key().filter(|_| item.kind() == OBJECT) else {
            continue;
        };
        let mut text = LineText::read(item);
        let key = plain(key);
        // Entries without a code are kept under their description.
        match key.strip_prefix("desc:") {
            Some(name) if text.description.is_empty() => text.description = name.to_owned(),
            Some(_) => (),
            None => {
                // The entry can hold the supplier's own code as well.
                if !text.code.is_empty() && !text.code.eq_ignore_ascii_case(&key) {
                    push(Origin::Master, text.clone(), item.num(c"unitCost"))
                }
                text.code = key
            }
        }
        push(Origin::Master, text, item.num(c"unitCost"))
    }
    for row in report.field(c"rows").children() {
        let entry = if row.has(c"manualIndex") {
            drawing.field(ROWS).at(row.num(c"manualIndex") as i32)
        } else {
            drawing.field(c"costs").field(row.text(c"code"))
        };
        let source = plain(row.text(c"source"));
        let origin = match &*source {
            _ if row.flag(c"missing") => continue,
            _ if planning_price(row) || is_allowance(entry) => Origin::Allowance,
            "Plan" | "Manual" | "Item" => Origin::Project,
            "Imported" => Origin::Import(plain(row.text(c"importFile"))),
            // The Master List is read above.
            _ => continue,
        };
        push(origin, LineText::read(row), row.num(c"unitCost"))
    }
    for list in drawing.field(LISTS).children().filter(|l| l.is(c"kind", c"report")) {
        let name = plain(list.text(c"name"));
        for row in list.field(c"rows").children() {
            let origin = if is_allowance(row) {
                Origin::Allowance
            } else {
                Origin::Saved(name.clone())
            };
            let mut text = LineText::read(row);
            text.description = plain(row.text(c"item"));
            push(origin, text, row.num(c"unitCost"))
        }
    }
    for item in built_in.children() {
        let mut text = LineText::read(item);
        if text.description.is_empty() {
            text.description = text.code.replace(['/', '-'], " ")
        }
        push(Origin::Allowance, text, item.num(c"unitCost"))
    }
    offers
}

/// Accounting codes the user gives consistently, by item name and by
/// category. A second code for the same key leaves it without a suggestion.
#[derive(Default)]
struct Habits {
    names: HashMap<u64, Option<String>>,
    categories: HashMap<String, (Option<String>, usize)>,
}

impl Habits {
    /// Coded lines that make a category's code worth suggesting.
    const ENOUGH: usize = 3;

    fn learn(&mut self, traits: &Traits, category: &str, accounting: &str) {
        if blank(accounting) {
            return;
        }
        let agree = |known: &mut Option<String>| {
            if known.as_deref().is_some_and(|k| !k.eq_ignore_ascii_case(accounting)) {
                *known = None
            }
        };
        if let Some(name) = traits.name() {
            agree(self.names.entry(name).or_insert_with(|| Some(accounting.to_owned())))
        }
        if !blank(category) {
            let entry = self
                .categories
                .entry(category.to_lowercase())
                .or_insert_with(|| (Some(accounting.to_owned()), 0));
            agree(&mut entry.0);
            entry.1 += 1;
        }
    }

    fn suggest(&self, traits: &Traits, category: &str) -> Option<(String, &'static str)> {
        let name = traits.name().and_then(|n| self.names.get(&n)).cloned().flatten();
        name.map(|code| (code, "used for the same item")).or_else(|| {
            let (code, count) = self.categories.get(&category.to_lowercase())?;
            let code = code.clone().filter(|_| *count >= Self::ENOUGH)?;
            Some((code, "used for every coded line in this category"))
        })
    }

    fn collect(drawing: PlanRef<'_>, report: PlanRef<'_>, offers: &[Offer]) -> Self {
        let mut habits = Self::default();
        let mut learn = |row: PlanRef<'_>, title: &CStr| {
            let [title, size, category, accounting] =
                [title, c"size", c"category", c"accounting"].map(|key| plain(row.text(key)));
            habits.learn(&Traits::read("", &title, &size), &category, &accounting)
        };
        for row in report.field(c"rows").children() {
            learn(row, c"description")
        }
        for list in drawing.field(LISTS).children().filter(|l| l.is(c"kind", c"report")) {
            for row in list.field(c"rows").children() {
                learn(row, c"item")
            }
        }
        // Prices from the plan were read above, with their categories.
        for offer in offers.iter().filter(|o| matches!(o.origin, Origin::Master | Origin::File(_))) {
            habits.learn(&offer.traits, "", &offer.accounting)
        }
        habits
    }
}

// ------------------------------------------------------------------ review

/// A list that can be reviewed.
struct Scope {
    label: String,
    source: json::Owned,
    /// Only the lines of one imported list.
    section: Option<String>,
}

fn scopes(drawing: PlanRef<'_>) -> Vec<Scope> {
    let mut list = vec![Scope {
        label: "All floors".into(),
        source: all_floors(),
        section: None,
    }];
    for level in drawing.field(c"levels").children() {
        list.push(Scope {
            label: format!("Floor: {}", plain(level.text(c"name"))),
            source: floor_list(level),
            section: None,
        })
    }
    let mut names = HashSet::new();
    for row in drawing.field(ROWS).children() {
        let name = plain(row.text(c"importFile"));
        if !name.is_empty() && names.insert(name.clone()) {
            list.push(Scope {
                label: format!("Imported list: {name}"),
                source: all_floors(),
                section: Some(name),
            })
        }
    }
    for saved in drawing.field(LISTS).children().filter(|l| !l.id().is_empty()) {
        if let Some(source) = saved.duplicate() {
            list.push(Scope {
                label: format!("Saved list: {}", plain(saved.text(c"name"))),
                source,
                section: None,
            })
        }
    }
    list
}

#[derive(Debug, Default, PartialEq)]
struct Progress {
    lines: usize,
    priced: usize,
    priced_after: usize,
    missing: usize,
    allowances: usize,
    others: usize,
    ticked: usize,
    before: f64,
    after: f64,
}

struct Review {
    drawing: json::Owned,
    scopes: Vec<Scope>,
    scope: usize,
    /// The report of every floor, for prices and accounting codes.
    whole: json::Owned,
    limited: bool,
    tax: f64,
    lines: Vec<Line>,
    /// Prices without the ones from a picked file.
    known: usize,
    index: Index,
    habits: Habits,
    fill: bool,
    master: bool,
    shown: Vec<usize>,
    selected: Option<usize>,
    note: String,
}

const FILTERS: [&[u16]; 9] = [
    wide_str!("Lines with gaps"),
    wide_str!("All lines"),
    wide_str!("No price"),
    wide_str!("Exact matches"),
    wide_str!("Likely and weak matches"),
    wide_str!("Planning allowances"),
    wide_str!("Count, unit or category"),
    wide_str!("No accounting code"),
    wide_str!("Ticked"),
];

impl Review {
    fn new(drawing: json::Owned, whole: json::Owned, book: PlanRef<'_>, built_in: PlanRef<'_>) -> Self {
        let offers = known_prices(drawing.view(), whole.view(), book, built_in);
        let habits = Habits::collect(drawing.view(), whole.view(), &offers);
        let mut review = Self {
            scopes: scopes(drawing.view()),
            drawing,
            scope: 0,
            limited: false,
            tax: 0.,
            lines: Vec::new(),
            known: offers.len(),
            index: Index::new(offers),
            habits,
            fill: false,
            master: false,
            shown: Vec::new(),
            selected: None,
            note: String::new(),
            whole: json::Owned::empty_object(),
        };
        review.load(whole.view());
        review.whole = whole;
        review
    }

    fn read_lines(&self, drawing: PlanRef<'_>, report: PlanRef<'_>) -> Vec<Line> {
        let scope = &self.scopes[self.scope];
        report
            .field(c"rows")
            .children()
            .filter(|row| {
                scope
                    .section
                    .as_ref()
                    .is_none_or(|name| plain(row.text(c"importFile")) == *name)
            })
            .filter_map(|row| Line::read(drawing, scope.source.view().id(), row))
            .collect()
    }

    fn load(&mut self, report: PlanRef<'_>) {
        self.limited = report.flag(c"limited");
        self.tax = report.num(c"taxRate");
        self.lines = self.read_lines(self.drawing.view(), report);
        self.selected = None;
        for line in &mut self.lines {
            line.relink(&self.index)
        }
        self.suggest_codes()
    }

    fn suggest_codes(&mut self) {
        for line in &mut self.lines {
            line.accounting = self.habits.suggest(&line.traits, &line.text.category)
        }
    }

    /// Swap in the prices of another file. Lines the user decided keep
    /// their answer, unless it was a match in the earlier file.
    fn use_file(&mut self, name: &str, prices: Vec<price_import::FilePrice>) -> bool {
        let mut offers = std::mem::take(&mut self.index).offers;
        offers.truncate(self.known);
        let room = OFFER_LIMIT.saturating_sub(offers.len());
        let all = prices.len() <= room;
        offers.extend(prices.into_iter().take(room).map(|p| Offer {
            origin: Origin::File(name.to_owned()),
            traits: Traits::read(&p.code, &p.description, &p.size),
            code: p.code,
            description: p.description,
            size: p.size,
            unit: p.unit,
            price: p.price,
            supplier: p.supplier,
            manufacturer: p.manufacturer,
            accounting: p.accounting,
        }));
        self.index = Index::new(offers);
        self.habits = Habits::collect(self.drawing.view(), self.whole.view(), &self.index.offers);
        for line in &mut self.lines {
            let (ticked, old) = (line.ticked, line.hit().map(|h| h.offer));
            line.relink(&self.index);
            if !line.touched {
                continue;
            }
            let same = line.hits.iter().position(|h| Some(h.offer) == old);
            let kept = same.is_some() || line.typed.price.is_some() || line.others;
            // A line ticked without a match must not take one by itself.
            line.pick = same.or(line.pick.filter(|_| !ticked || old.is_some()));
            line.ticked = ticked && (kept || old.is_none());
        }
        self.suggest_codes();
        all
    }

    /// The total as the materials list has it, with tax on materials.
    fn total(&self, lines: &[Line], ticks: bool) -> f64 {
        let (mut material, mut total) = (0., 0.);
        for line in lines {
            let amounts = if ticks {
                line.amounts(&self.index)
            } else {
                let row = line.row.view();
                [row.num(c"material"), 0., 0., 0., row.num(c"subtotal")]
            };
            material += amounts[0];
            total += amounts[4];
        }
        cents(cents(total) + cents(cents(material) * self.tax / 100.))
    }

    fn progress(&self) -> Progress {
        let mut p = Progress {
            lines: self.lines.len(),
            before: self.total(&self.lines, false),
            after: self.total(&self.lines, true),
            ..Progress::default()
        };
        for line in &self.lines {
            p.ticked += usize::from(line.ticked);
            p.priced += usize::from(line.now == Now::Priced);
            let mut after = line.now;
            if line.ticked {
                after = match line.price(&self.index) {
                    _ if line.others => Now::Others,
                    Some(new) if new.allowance => Now::Allowance,
                    Some(_) => Now::Priced,
                    None if after == Now::Others => Now::Missing,
                    None => after,
                }
            }
            match after {
                Now::Priced => p.priced_after += 1,
                Now::Missing => p.missing += 1,
                Now::Allowance => p.allowances += 1,
                Now::Others => p.others += 1,
            }
        }
        p
    }

    fn status(&self, line: &Line) -> &'static str {
        if line.others {
            return "By others";
        }
        if line.typed.price.is_some() {
            return "Typed";
        }
        let Some(hit) = line.hit() else {
            return match (line.wants_price(), line.hits.is_empty()) {
                (false, _) => "",
                (_, true) => "None",
                _ => "Not used",
            };
        };
        if hit.units == Units::Differ {
            "Unit differs"
        } else if self.index.offers[hit.offer].origin == Origin::Allowance {
            "Allowance"
        } else {
            hit.confidence.label()
        }
    }

    /// Why this line looks the way it does, in one short paragraph.
    fn explain(&self, line: &Line) -> String {
        let mut text = String::new();
        let mut needs: Vec<_> = line.needs().iter().map(|n| n.to_lowercase()).collect();
        if blank(&line.text.supplier) {
            needs.push("supplier".into())
        }
        if !needs.is_empty() {
            text.push_str(&format!("Still needs: {}. ", needs.join(", ")))
        }
        if line.others {
            text.push_str("Marked as by others. The item price is left out of the total. ");
        } else if let Some(price) = line.typed.price {
            text.push_str(&format!("You entered {}. ", per(price, line.unit())));
        } else if let Some(hit) = line.hit() {
            let offer = &self.index.offers[hit.offer];
            let name = [offer.code.as_str(), &offer.description, &offer.size]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            text.push_str(&format!(
                "{} match. {}: \"{}\" at {}. {}. ",
                hit.confidence.label(),
                offer.origin.label(),
                shorten(&name, 160).0,
                per(offer.price, &offer.unit),
                hit.why,
            ));
            let converted = self.index.price(hit).map(|p| per(p, line.unit())).unwrap_or_default();
            text.push_str(&match hit.units {
                Units::Same => String::new(),
                Units::Factor(_) => format!("Converted to {converted}. "),
                Units::Coverage(_) => {
                    format!("The item states its coverage, which makes {converted}. ")
                }
                Units::Unknown => "Check the unit, because one of the two has none. ".into(),
                Units::Differ => format!(
                    "It cannot be used, because {} has no exact conversion to {}. Enter a price instead. ",
                    offer.unit, line.unit()
                ),
            });
            if matches!(offer.origin, Origin::Saved(_)) {
                text.push_str("Older saved lists can include planning allowances. ")
            }
            if !self.index.settled(&line.hits) && hit.confidence == Confidence::Exact {
                text.push_str("Other exact matches have a different price. Check Matches. ")
            }
        } else if !line.hits.is_empty() {
            text.push_str("No match is used for this line. Pick one with Matches, or enter a price. ")
        } else if line.wants_price() {
            text.push_str("None of your prices match this line. Enter a price, or pick a price file. ")
        }
        if let Some((code, why)) = line.new_accounting(&self.index) {
            text.push_str(&format!("Accounting code {code} is {why}. "))
        }
        text
    }

    fn passes(&self, line: &Line, filter: i32, words: &[String]) -> bool {
        let found = |test: &dyn Fn(Confidence) -> bool| {
            line.hit().is_some_and(|h| h.units != Units::Differ && test(h.confidence))
        };
        (match filter {
            0 => !line.needs().is_empty() || line.now == Now::Others || line.ticked,
            2 => line.now == Now::Missing,
            3 => found(&|c| c == Confidence::Exact),
            4 => found(&|c| c != Confidence::Exact),
            5 => line.now == Now::Allowance,
            6 => {
                line.count() <= 0. || line.text.unit.is_empty() || blank(&line.text.category)
            }
            7 => blank(&line.text.accounting),
            8 => line.ticked,
            _ => true,
        }) && words.iter().all(|word| {
            let t = &line.text;
            [&t.description, &t.size, &t.category, &t.floor, &t.code, &t.supplier, &t.accounting]
                .iter()
                .any(|text| text.to_lowercase().contains(word))
        })
    }
}

// ---------------------------------------------------------------- applying

fn put(edit: &mut PlanEdit<'_>, key: &CStr, value: &str) {
    if value.is_empty() {
        edit.unset(key)
    } else {
        edit.set_text(key, &native(value))
    }
}

#[derive(Debug, Default, PartialEq)]
struct Applied {
    priced: usize,
    others: usize,
    filled: usize,
    edited: usize,
}

impl Review {
    /// Write the ticked lines. Lines that moved since are left alone.
    fn apply(&self, mut drawing: PlanEdit<'_>) -> Applied {
        let mut done = Applied::default();
        for line in self.lines.iter().filter(|l| l.ticked) {
            let mut costs;
            let mut edit = match &line.place {
                Place::Row(at, id) => {
                    let row = drawing.field(ROWS).into_at(*at);
                    if row.view().id() != id.as_c_str() {
                        continue;
                    }
                    row
                }
                Place::Saved(list, at) => {
                    let Some(i) = drawing.view().field(LISTS).id_index(list) else {
                        continue;
                    };
                    drawing.field(LISTS).into_at(i).into_field(c"rows").into_at(*at)
                }
                Place::Code(code) => {
                    costs = drawing.ensure_object(c"costs");
                    costs.ensure_object(code)
                }
            };
            if edit.view().kind() != OBJECT {
                continue;
            }
            let was = line.now == Now::Others;
            if line.others && !was {
                edit.unset(c"unitCost");
                edit.unset(ALLOWANCE);
                edit.set_flag(NOT_PRICED, true);
                done.others += 1;
            } else if !line.others && was {
                edit.unset(NOT_PRICED);
                done.edited += 1;
            }
            if let Some(new) = line.price(&self.index) {
                edit.unset(NOT_PRICED);
                edit.set_number(c"unitCost", new.price);
                if new.allowance {
                    edit.set_number(ALLOWANCE, new.price)
                } else {
                    edit.unset(ALLOWANCE)
                }
                done.priced += 1;
            }
            // The matched unit fills in a missing one.
            let typed = &line.typed;
            let unit = typed.unit.clone().or_else(|| {
                let offer = &self.index.offers[line.price(&self.index)?.offer?];
                (line.text.unit.is_empty() && !offer.unit.is_empty()).then(|| offer.unit.clone())
            });
            let calculated = matches!(line.place, Place::Code(_));
            if !calculated {
                if let Some(unit) = unit {
                    put(&mut edit, c"unit", &unit)
                }
                if let Some(qty) = typed.qty {
                    edit.set_number(c"qty", qty)
                }
                if let Some(category) = typed.category.as_deref().filter(|_| !line.fixed_category) {
                    put(&mut edit, c"category", category)
                }
            }
            for (key, value) in [
                (if calculated { c"sku" } else { c"code" }, &typed.code),
                (c"supplier", &typed.supplier),
                (c"accounting", &typed.accounting),
            ] {
                if let Some(value) = value {
                    put(&mut edit, key, value)
                }
            }
            if self.fill {
                if let Some((code, _)) = line.new_accounting(&self.index) {
                    put(&mut edit, c"accounting", &code);
                    done.filled += 1;
                }
                if let Some(supplier) = line.new_supplier(&self.index) {
                    put(&mut edit, c"supplier", &supplier);
                    done.filled += 1;
                }
            }
            let others = Typed { price: None, ..typed.clone() };
            done.edited += usize::from(others != Typed::default());
        }
        done
    }

    /// New Master List prices, and how many lines were left out because
    /// the shared entry uses another unit or already got a price.
    fn master_prices(&self, book: PlanRef<'_>) -> (Vec<(CString, json::Owned)>, usize) {
        let mut found: Vec<(CString, json::Owned)> = Vec::new();
        let mut places: HashMap<CString, usize> = HashMap::new();
        let mut left = 0;
        for line in self.lines.iter().filter(|l| l.ticked) {
            // An allowance must not turn into a shared quote.
            let Some(new) = line.price(&self.index).filter(|p| !p.allowance) else {
                continue;
            };
            let offer = new.offer.map(|i| &self.index.offers[i]);
            if offer.is_some_and(|o| o.origin == Origin::Master) {
                continue;
            }
            let row = line.row.view();
            let mut probe = json::Owned::empty_object();
            let code = line.typed.code.as_deref().filter(|_| !matches!(line.place, Place::Code(_)));
            let code = code.map_or_else(|| row.text(c"code").to_owned(), native);
            probe.edit().set_text(c"code", &code);
            probe.edit().set_text(c"description", row.text(c"description"));
            probe.edit().set_text(c"size", row.text(c"size"));
            // Sized names keep a 2x4 apart from a 2x6 of the same species.
            probe.edit().set_text(c"importFile", c"x");
            let key = master_key(probe.view()).into_owned();
            let unit = match (line.unit(), offer) {
                ("", Some(offer)) => offer.unit.as_str(),
                (unit, _) => unit,
            };
            if !price_code(&key) {
                left += 1;
                continue;
            }
            let old = unit_name(&plain(book.field(&key).text(c"unit")));
            if !old.is_empty() && old != unit {
                left += 1;
                continue;
            }
            if let Some(&at) = places.get(&key) {
                left += usize::from(found[at].1.view().num(c"unitCost") != new.price);
                continue;
            }
            let mut entry = json::Owned::empty_object();
            let mut edit = entry.edit();
            edit.set_number(c"unitCost", new.price);
            let pick = |typed: &Option<String>, known: &str, offered: Option<&String>| {
                let known = if blank(known) { offered.map_or("", String::as_str) } else { known };
                let text = typed.as_deref().unwrap_or(known);
                if blank(text) { String::new() } else { text.to_owned() }
            };
            let t = &line.text;
            for (key, value) in [
                (c"description", t.description.clone()),
                (c"size", t.size.clone()),
                (c"unit", unit.to_owned()),
                (c"supplier", pick(&line.typed.supplier, &t.supplier, offer.map(|o| &o.supplier))),
                (c"accounting", pick(&line.typed.accounting, &t.accounting, None)),
            ] {
                if !value.is_empty() {
                    edit.set_text(key, &native(&value))
                }
            }
            places.insert(key.clone(), found.len());
            found.push((key, entry));
        }
        (found, left)
    }
}

// ------------------------------------------------------------------ dialog

impl Review {
    fn fill_list(&mut self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let filter = w.combo_index(11).unwrap_or(0);
        let mut buffer = [0; 256];
        let query = String::from_utf16_lossy(w.read_child(12, &mut buffer).unwrap_or_default());
        let words: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
        let picked: HashSet<_> = self.picked(list).into_iter().collect();
        self.shown = (0..self.lines.len())
            .filter(|&i| self.passes(&self.lines[i], filter, &words))
            .collect();
        let Some(redraw) = list.refill() else { return };
        for &i in &self.shown {
            let line = &self.lines[i];
            let t = &line.text;
            let offer = line
                .hit()
                .filter(|_| !line.others && line.typed.price.is_none())
                .map(|h| &self.index.offers[h.offer]);
            let unit = line.unit().to_owned();
            let now = match line.now {
                Now::Missing | Now::Others => String::new(),
                _ => rate(line.row.view().num(c"unitCost")),
            };
            let accounting = match (&line.typed.accounting, line.new_accounting(&self.index)) {
                (Some(code), _) => code.clone(),
                (None, Some((code, _))) if self.fill => format!("New: {code}"),
                (None, Some((code, _))) => format!("({code}?)"),
                _ => t.accounting.clone(),
            };
            let cells = [
                t.description.clone(),
                t.size.clone(),
                significant_text(line.typed.qty.unwrap_or_else(|| line.count()), 10),
                unit,
                now,
                line.needs().join(", "),
                self.status(line).to_owned(),
                line.price(&self.index).map(|p| rate(p.price)).unwrap_or_default(),
                offer.map(|o| o.origin.label()).unwrap_or_default(),
                offer.map(|o| format!("{} {}", o.description, o.size)).unwrap_or_default(),
                t.category.clone(),
                t.floor.clone(),
                line.typed.supplier.clone().unwrap_or_else(|| t.supplier.clone()),
                line.typed.code.clone().unwrap_or_else(|| t.code.clone()),
                accounting,
            ]
            .map(|s| wide(shorten(&s, 250).0));
            let row = list.insert(std::array::from_fn::<&[u16], 15, _>(|c| &cells[c]), i as i64);
            if let Some(row) = row {
                list.check_row(row, line.ticked);
                if picked.contains(&i) {
                    list.mark(row)
                }
            }
        }
        std::mem::drop(redraw);
        if !self.shown.is_empty() && !self.shown.iter().any(|i| picked.contains(i)) {
            list.select(0)
        }
        self.selected = self.picked(list).first().copied();
        self.details(w);
        self.report(w);
    }

    fn picked(&self, list: ReportList<'_>) -> Vec<usize> {
        list.selections()
            .take(self.shown.len())
            .filter_map(|row| self.shown.get(usize::try_from(row).ok()?).copied())
            .collect()
    }

    fn details(&self, w: DialogWindow<'_>) {
        let line = self.selected.and_then(|i| self.lines.get(i));
        let text = line.map_or_else(
            || {
                if self.lines.is_empty() {
                    "This estimate has no lines yet. Draw walls or add items to the materials list first."
                } else if self.shown.is_empty() {
                    "No lines match. Change Show or Search to see more."
                } else {
                    "Select a line to see its details."
                }
                .to_owned()
            },
            |line| self.explain(line),
        );
        w.child_text(15, &wide(shorten(&text, 900).0));
        w.enable_child(16, line.is_some_and(|l| !l.hits.is_empty() && !l.others));
        w.enable_child(17, line.is_some());
        w.enable_child(18, line.is_some_and(Line::wants_price));
        w.enable_child(20, line.is_some());
    }

    fn report(&self, w: DialogWindow<'_>) {
        let p = self.progress();
        let mut text = if self.note.is_empty() {
            String::new()
        } else {
            format!("{} ", self.note)
        };
        text.push_str(&format!(
            "{} ticked. Priced: {} of {} now, {} after. Still missing: {}. Planning allowances: {}. By others: {}.\nTotal {} now, {} after.",
            p.ticked, p.priced, p.lines, p.priced_after, p.missing, p.allowances, p.others,
            money(p.before), money(p.after),
        ));
        if self.limited {
            text.push_str(" The list is at its limit, so some lines are not here.")
        }
        w.child_text(23, &wide(&text));
        w.child_text(13, &wide(&format!("{} of {}", self.shown.len(), plural(p.lines, "line"))));
        w.enable_child(1, p.ticked > 0);
    }

    fn set_tick(&mut self, i: usize, on: bool) -> bool {
        let line = &mut self.lines[i];
        let able = !on || line.can_apply(&self.index, self.fill);
        if able {
            line.ticked = on;
            line.touched = true;
        }
        able
    }

    /// # Safety
    /// The live review dialog lends its window to this nested prompt.
    unsafe fn choose_match(&mut self, w: DialogWindow<'_>, i: usize) {
        let line = &self.lines[i];
        let rows = line
            .hits
            .iter()
            .enumerate()
            .map(|(at, hit)| {
                let offer = &self.index.offers[hit.offer];
                let price = self.index.price(hit);
                let title = format!(
                    "{}  {}",
                    price.map_or_else(|| per(offer.price, &offer.unit), |p| per(p, line.unit())),
                    [&*offer.description, &*offer.size, &*offer.code].join(" ").trim(),
                );
                let confidence = if price.is_none() {
                    "Unit differs"
                } else if offer.origin == Origin::Allowance {
                    "Allowance"
                } else {
                    hit.confidence.label()
                };
                let hint = format!("{confidence}. {}. {}. {}.", offer.origin.label(), hit.why, offer.supplier);
                ListChoice::new(
                    &native(shorten(&title, 250).0),
                    &native(shorten(hint.trim_end_matches(". ."), 400).0),
                    at as i32,
                    price.is_some(),
                )
            })
            .collect();
        let selected = line.pick.unwrap_or(0) as i32;
        let prompt = ChoicePrompt::new(wide_str!("Choose Price"), rows, selected, wide_str!("Use"));
        let answer = unsafe { prompt.show(w.handle) };
        if let Ok(at) = usize::try_from(answer) {
            let line = &mut self.lines[i];
            line.pick = Some(at);
            line.typed.price = None;
            line.ticked = true;
            line.touched = true;
        }
    }

    /// # Safety
    /// The live review dialog lends its window to this nested inspector.
    unsafe fn edit_line(&mut self, w: DialogWindow<'_>, i: usize) -> Outcome<()> {
        let line = &self.lines[i];
        let calculated = matches!(line.place, Place::Code(_));
        let t = &line.text;
        let or = |typed: &Option<String>, text: &str| typed.clone().unwrap_or_else(|| text.to_owned());
        let price_unit = line.unit().to_owned();
        let mut old = vec![(c"code", "Code", or(&line.typed.code, &t.code))];
        if !calculated {
            old.push((c"unit", "Count unit", price_unit.clone()));
            if !line.fixed_category {
                old.push((c"category", "Category", or(&line.typed.category, &t.category)))
            }
        }
        old.push((c"supplier", "Supplier", or(&line.typed.supplier, &t.supplier)));
        old.push((c"accounting", "Accounting code", or(&line.typed.accounting, &t.accounting)));
        let mut draft = json::Owned::empty_object();
        let mut fields = InspectorFields::default();
        let page = wide_str!("Line");
        if let Some(price) = line.typed.price {
            draft.edit().set_number(c"unitCost", price)
        }
        draft.edit().set_text(c"per", &native(&price_unit));
        fields
            .add(page, c"unitCost", wide_str!("Price"), REAL_VALUE)
            .range(0., 0., MAX_AMOUNT);
        fields.add(page, c"per", wide_str!("Price is per"), LABEL);
        let count = line.typed.qty.unwrap_or_else(|| line.count());
        if !calculated {
            draft.edit().set_number(c"qty", count);
            fields
                .add(page, c"qty", wide_str!("Count"), REAL_VALUE)
                .range(0., -MAX_AMOUNT, MAX_AMOUNT);
        }
        for (key, label, value) in &old {
            draft.edit().set_text(key, &native(value));
            fields.add(page, key, &wide(label), LABEL);
        }
        let dialog = Inspector {
            owner: w.handle,
            ..Default::default()
        };
        if !unsafe { fields.edit_using(wide_str!("Edit Estimate Line"), &mut draft, dialog) } {
            return Ok(());
        }
        let edited = draft.view();
        let read = |key: &CStr| shorten(plain(edited.text(key)).trim(), 160).0.to_owned();
        let mut typed = line.typed.clone();
        for (key, _, value) in &old {
            let mut new = read(key);
            if *key == c"unit" {
                new = shorten(&unit_name(&new), 24).0.to_owned()
            }
            if new == *value {
                continue;
            }
            let slot = match key.to_bytes() {
                b"code" => &mut typed.code,
                b"unit" => &mut typed.unit,
                b"category" => &mut typed.category,
                b"supplier" => &mut typed.supplier,
                _ => &mut typed.accounting,
            };
            *slot = Some(new)
        }
        let qty = edited.num(c"qty");
        if !calculated && qty.is_finite() && qty != count {
            typed.qty = Some(qty)
        }
        let had = typed.price.take();
        if edited.has(c"unitCost") {
            let price = edited.num(c"unitCost");
            let mut from = unit_name(&read(c"per"));
            let to = typed.unit.as_deref().unwrap_or(&line.text.unit);
            // A new count unit also applies to a price without its own.
            if from == price_unit && to != price_unit {
                from = to.to_owned()
            }
            if to.is_empty() && !calculated && !from.is_empty() {
                typed.unit = Some(from)
            } else {
                typed.price = Units::between(&from, to).factor().map(|n| price * n);
                if typed.price.is_none() {
                    return Err("The price unit has no exact conversion to the count unit. Enter the price in the count unit.");
                }
            }
            typed.price = typed.price.or(Some(price));
        }
        self.take_edit(i, typed, had)
    }

    /// Keep what was typed for a line. `had` is the price typed before.
    fn take_edit(&mut self, i: usize, typed: Typed, had: Option<f64>) -> Outcome<()> {
        let line = &mut self.lines[i];
        if typed == line.typed && typed.price == had {
            return Ok(());
        }
        let accepted = line.ticked;
        let relink = typed.unit != line.typed.unit || typed.code != line.typed.code;
        if typed.price.is_some() {
            line.others = false
        }
        line.typed = typed;
        if let Some(code) = &line.typed.code {
            line.traits = Traits::read(code, &line.text.description, &line.text.size)
        }
        if relink {
            line.relink(&self.index);
        }
        line.touched = true;
        // The user edited something else here, which does not accept a match.
        let offered = line.typed.price.is_none() && line.price(&self.index).is_some();
        let unused = offered && (relink || !accepted);
        if unused {
            line.pick = None
        }
        line.ticked = line.can_apply(&self.index, self.fill);
        if unused {
            return Err("Your changes are ticked, without a price. Pick one with Matches if it fits.");
        }
        Ok(())
    }

    fn toggle_others(&mut self, picked: &[usize]) {
        let on = picked.iter().any(|&i| self.lines[i].wants_price() && !self.lines[i].others);
        for &i in picked {
            let line = &mut self.lines[i];
            if !line.wants_price() {
                continue;
            }
            line.others = on;
            line.typed.price = None;
            line.touched = true;
            // Taking the mark away does not accept a match by itself.
            line.ticked = on != (line.now == Now::Others);
            if !on {
                line.pick = None
            }
        }
    }

    /// # Safety
    /// The live review dialog owns the file prompt.
    unsafe fn pick_file(&mut self) -> Outcome<()> {
        let path = unsafe {
            choose_file(&[], false, "csv", "Price lists (*.csv, *.txt, *.tsv)\0*.csv;*.txt;*.tsv\0")
        };
        let Some(path) = path else { return Ok(()) };
        let data = read_bounded_file(path.units(), PRICE_FILE_LIMIT)
            .ok_or("Could not read this file. Use a CSV file up to 4 MB.")?;
        let prices = file_prices(data)?;
        if !self.use_file(&file_name(&path), prices) {
            return Err("There are more than 40,000 prices, so the last ones in the file were left out.");
        }
        Ok(())
    }

    /// # Safety
    /// The live review dialog lends its window to this prompt.
    unsafe fn change_scope(&mut self, w: DialogWindow<'_>) {
        let next = w.combo_index(10).and_then(|i| usize::try_from(i).ok()).unwrap_or(0);
        if next == self.scope || next >= self.scopes.len() {
            return;
        }
        if self.lines.iter().any(|l| l.touched) {
            let answer = unsafe {
                native_prompt(
                    w.handle,
                    wide_ptr!("Another list starts over with its own lines. Your changes here are not applied yet. Continue?"),
                    TITLE.as_ptr().cast_mut(),
                    36,
                )
            };
            if answer != 6 {
                w.select_combo(10, self.scope as i32);
                return;
            }
        }
        self.scope = next;
        let source = self.scopes[next].source.view();
        // SAFETY: the private drawing and the catalog stay as they are.
        match unsafe { estimate_list(self.drawing.view(), source, true) } {
            Some(report) => self.load(report.view()),
            None => self.lines.clear(),
        }
    }

    unsafe fn dispatch(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        let Some(list) = (unsafe { ReportList::attach(w, 14) }) else {
            return 0;
        };
        if msg == 272 {
            let names: Vec<_> = self.scopes.iter().map(|s| wide(&s.label)).collect();
            w.combo(10, names.iter().map(Vec::as_slice), self.scope as i32);
            w.combo(11, FILTERS, 0);
            w.edit_limit(12, 200);
            w.check(21, self.fill);
            w.check(22, self.master);
            list.checked_columns(
                [
                    wide_str!("Apply / Description"),
                    wide_str!("Size"),
                    wide_str!("Count"),
                    wide_str!("Units"),
                    wide_str!("Price"),
                    wide_str!("Needs"),
                    wide_str!("Match"),
                    wide_str!("New Price"),
                    wide_str!("From"),
                    wide_str!("Matched Item"),
                    wide_str!("Category"),
                    wide_str!("Floor"),
                    wide_str!("Supplier"),
                    wide_str!("Code"),
                    wide_str!("Accounting Code"),
                ],
                [124, 60, 36, 28, 42, 92, 46, 46, 84, 120, 60, 52, 60, 56, 110],
                &[2, 4, 7],
            );
            self.fill_list(w, list);
            return 1;
        }
        let mut result = Ok(());
        let mut command = 0;
        if msg == 78 {
            match unsafe { list.event(wp, lp) } {
                Some(ReportEvent::Changed) => {
                    // SAFETY: event checked the sender and the code.
                    let Some((row, _, tick)) = (unsafe { list.state_change(lp) }) else {
                        return 0;
                    };
                    let target = usize::try_from(row).ok().and_then(|r| self.shown.get(r).copied());
                    if let (Some(i), Some(on)) = (target, tick) {
                        self.note.clear();
                        if !self.set_tick(i, on) {
                            list.check_row(row, false);
                            "Nothing to apply yet. Enter a price, choose a match, or fill blank codes below."
                                .clone_into(&mut self.note)
                        }
                        self.report(w);
                    }
                    // Select All sends one of these for each line.
                    let first = list.selected().and_then(|row| usize::try_from(row).ok());
                    self.selected = first.and_then(|row| self.shown.get(row).copied());
                    self.details(w);
                    return 1;
                }
                Some(ReportEvent::Click { twice: true, .. } | ReportEvent::Return) => command = 17,
                _ => return 0,
            }
        } else if msg != 273 {
            return 0;
        }
        let picked = self.picked(list);
        match (command.max((wp & 65535) as i32 * i32::from(msg == 273)), wp >> 16) {
            (id @ (1 | 2), _) => {
                w.end(id == 1);
                return 1;
            }
            (10, 1) => unsafe { self.change_scope(w) },
            (11, 1) | (12, 768) => (),
            (16, 0) => match picked.first() {
                Some(&i) => unsafe { self.choose_match(w, i) },
                None => return 1,
            },
            (17, _) => match picked.first() {
                Some(&i) => result = unsafe { self.edit_line(w, i) },
                None => return 1,
            },
            (18, 0) => self.toggle_others(&picked),
            (19, 0) => result = unsafe { self.pick_file() },
            (20, 0) => {
                let on = picked.iter().any(|&i| !self.lines[i].ticked);
                let able = picked.iter().filter(|&&i| self.set_tick(i, on)).count();
                if able < picked.len() {
                    result = Err("Lines without a price to apply stay unticked.")
                }
            }
            (21, 0) => {
                self.fill = w.checked(21);
                if !self.fill {
                    for line in &mut self.lines {
                        line.ticked &= line.can_apply(&self.index, false)
                    }
                }
            }
            (22, 0) => {
                self.master = w.checked(22);
                return 1;
            }
            _ => return 0,
        }
        if !w.is_live() {
            return 1;
        }
        self.note = result.err().unwrap_or_default().to_owned();
        self.fill_list(w, list);
        1
    }
}

/// Say what is about to change, with totals from a real calculation.
///
/// # Safety
/// Run on the editor thread with the catalog and preferences unchanged.
unsafe fn confirm(owner: *mut c_void, review: &Review) -> Outcome<bool> {
    let mut copy = review.drawing.view().duplicate().ok_or("Not enough memory.")?;
    let before = copy.view().stamp(0);
    let done = review.apply(copy.edit());
    let changed = copy.view().stamp(0) != before;
    let mut source = review.scopes[review.scope].source.view().duplicate().ok_or("Not enough memory.")?;
    let saved = copy.view().field(LISTS).find_id(source.view().id());
    if !source.view().id().is_empty() && !saved.is_null() {
        source = saved.duplicate().ok_or("Not enough memory.")?;
    }
    let report = unsafe { estimate_list(copy.view(), source.view(), true) }
        .ok_or("The estimate could not be calculated.")?;
    let after = review.read_lines(copy.view(), report.view());
    let mut parts = Vec::new();
    for (count, name) in [
        (done.priced, "price"),
        (done.others, "line marked by others"),
        (done.filled, "blank supplier or accounting code"),
        (done.edited, "other edit"),
    ] {
        if count > 0 {
            parts.push(match name {
                "price" => plural(count, name),
                "line marked by others" if count > 1 => format!("{count} lines marked by others"),
                "blank supplier or accounting code" if count > 1 => {
                    format!("{count} blank suppliers or accounting codes")
                }
                "other edit" => plural(count, name),
                _ => format!("{count} {name}"),
            })
        }
    }
    let mut text = if changed {
        format!(
            "Apply to this plan: {}.\nTotal {} now, {} after.\n",
            parts.join(", "),
            money(review.total(&review.lines, false)),
            money(review.total(&after, false)),
        )
    } else {
        "The plan already has these values.\n".to_owned()
    };
    if review.master {
        let book = unsafe { PlanRef::from_raw(app().prefs.get()) }.field(PRICE_BOOK);
        let (prices, left) = review.master_prices(book);
        text.push_str(&format!(
            "\nUpdate {} in the Master List. These apply to every plan, and Undo does not take them back.\n",
            plural(prices.len(), "price")
        ));
        if left > 0 {
            text.push_str(&format!(
                "{} left out of the Master List, because its entry has another unit or price.\n",
                plural(left, "line")
            ))
        }
    }
    text.push_str("\nContinue?");
    Ok(unsafe {
        native_prompt(owner, wide(&text).as_mut_ptr(), TITLE.as_ptr().cast_mut(), 36)
    } == 6)
}

/// # Safety
/// The plan and preferences were just checked and stay live.
unsafe fn store(owner: *mut c_void, review: &Review) -> Outcome<()> {
    if review.master {
        let mut book = unsafe { draft_prices() };
        let (prices, _) = review.master_prices(book.view());
        let new = prices.iter().filter(|(key, _)| !book.view().has(key)).count();
        if book.view().count() as usize + new > MAX_COST_ROWS as usize {
            return Err("The Master List has a limit of 4,096 prices. Nothing was changed.");
        }
        if !prices.is_empty() {
            let before = DrawingMark::capture();
            for (key, entry) in prices {
                book.edit().ensure_object(&key).merge(entry)
            }
            if !unsafe { save_prices(owner, book) } || before != DrawingMark::capture() {
                return Ok(());
            }
        }
    }
    let before = unsafe { PlanRef::from_raw(plan()) }.stamp(0);
    review.apply(unsafe { PlanEdit::from_raw(plan()) });
    if unsafe { PlanRef::from_raw(plan()) }.stamp(0) != before {
        app().action.set(fixed_text(c"Complete estimate"));
        unsafe { changed(true) }
    }
    Ok(())
}

/// # Safety
/// Run on the editor thread with no borrow of the drawing.
unsafe fn review(owner: *mut c_void) -> Outcome<()> {
    let Some(mark) = (unsafe { Mark::capture() }) else {
        return Ok(());
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) }
        .duplicate()
        .ok_or("Not enough memory.")?;
    let whole = unsafe { estimate_list(drawing.view(), all_floors().view(), true) }
        .ok_or("The estimate could not be calculated.")?;
    let mut state = {
        let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        Review::new(drawing, whole, prefs.field(PRICE_BOOK), library.field(c"prices"))
    };
    loop {
        let (answer, next) = unsafe { run_form(owner, 335, state, Review::dispatch) };
        state = next;
        if answer != 1 {
            return Ok(());
        }
        if !unsafe { mark.current() } {
            return Err("The drawing or the Master List changed while this was open. Nothing was applied.");
        }
        let agreed = unsafe { confirm(owner, &state) };
        if !unsafe { mark.current() } {
            return Err("The drawing or the Master List changed while this was open. Nothing was applied.");
        }
        match agreed {
            Ok(true) => return unsafe { store(owner, &state) },
            Ok(false) => state.note.clear(),
            Err(message) => message.clone_into(&mut state.note),
        }
    }
}

/// # Safety
/// Run on the editor thread with no borrow of the drawing.
pub(crate) unsafe fn show() {
    let owner = app().main.get();
    if let Err(message) = unsafe { review(owner) } {
        unsafe {
            native_prompt(owner, wide(message).as_mut_ptr(), TITLE.as_ptr().cast_mut(), 48)
        };
    }
}

#[cfg(test)]
#[path = "estimate_review/tests.rs"]
mod tests;
