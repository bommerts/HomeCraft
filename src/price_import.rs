//! Import Priced Materials List. Reads a complete estimate from CSV,
//! reviews it line by line and keeps it in the plan as its own section.
//!
//! Every total follows one rule, shared with the materials list:
//! (count + extra) x (price x (1 + markup) + labor + equipment).
use crate::estimate::{cents, cost_amounts, cost_categories, planning_price, BY_OTHERS};
use crate::materials_list::{
    all_floors, cost_category_order, draft_prices, master_key, price_code, price_unit, save_prices,
    shown_text, MAX_COST_ROWS, PRICE_BOOK, PRICE_FILE_LIMIT,
};
use crate::*;
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::io::Write;

const MAX_COLUMNS: usize = 64;
const MAX_FILE_ROWS: usize = 20_000;
const MAX_CELL: usize = 32 * 1024;
/// Imported and manual lines kept in one plan. The materials list itself
/// stops at 4,096 rows, including the lines calculated from the drawing.
const MAX_LINES: usize = 3000;
pub(crate) const MAX_AMOUNT: f64 = 10_000_000.;
const MAX_SECTIONS: i32 = 64;
const ROWS: &CStr = c"materialsListRows";
const SECTIONS: &CStr = c"estimateImports";
const TITLE: &[u16] = wide_str!("Import Priced Materials List");

pub(crate) type Outcome<T> = Result<T, &'static str>;

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
pub(crate) fn plain(text: &CStr) -> String {
    text.to_string_lossy().into_owned()
}
pub(crate) fn native(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}
pub(crate) fn plural(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}
pub(crate) fn money(amount: f64) -> String {
    let digits = format!("{:.2}", amount.abs());
    let (whole, part) = digits.split_once('.').unwrap_or((&digits, "00"));
    let mut text = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            text.push(',')
        }
        text.push(c)
    }
    let sign = if amount < 0. { "-" } else { "" };
    format!("{sign}${text}.{part}")
}

// ---------------------------------------------------------------- CSV text

/// UTF-8 or UTF-16 bytes as UTF-8. Bytes in neither form pass through.
pub(crate) fn plain_text(data: Vec<u8>) -> Option<Vec<u8>> {
    let little = match data.get(..2)? {
        [0xff, 0xfe] => Some((true, 2)),
        [0xfe, 0xff] => Some((false, 2)),
        [a, 0] if *a != 0 => Some((true, 0)),
        [0, a] if *a != 0 => Some((false, 0)),
        _ => None,
    };
    let Some((little, skip)) = little else {
        return Some(data);
    };
    let body = &data[skip..];
    if body.len() % 2 != 0 {
        return None;
    }
    let units = body.chunks_exact(2).map(|pair| {
        let pair = [pair[0], pair[1]];
        if little {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }
    });
    let text: String = char::decode_utf16(units).collect::<Result<_, _>>().ok()?;
    Some(text.into_bytes())
}

/// Older spreadsheets save plain CSV in the Windows code page.
fn decode(data: Vec<u8>) -> Outcome<String> {
    const UPPER: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '\u{2013}', '\u{2014}', '˜', '™', 'š', '›',
        'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    let data = plain_text(data).ok_or("This file is not readable text.")?;
    let text = String::from_utf8(data).unwrap_or_else(|error| {
        error
            .as_bytes()
            .iter()
            .map(|&b| match b {
                0x80..=0x9f => UPPER[usize::from(b - 0x80)],
                _ => char::from(b),
            })
            .collect()
    });
    if text.contains('\0') {
        return Err("This file is not a text CSV file.");
    }
    Ok(text)
}

#[derive(Clone, Default, Debug, PartialEq)]
struct Cell {
    text: String,
    quoted: bool,
}
type Row = Vec<Cell>;

/// Remove the single apostrophe that hides a formula from spreadsheets.
fn unguarded(text: &str) -> &str {
    let text = text.trim();
    let rest = text.trim_start_matches('\'');
    if rest.len() < text.len() && rest.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        &text[1..]
    } else {
        text
    }
}

fn separator(text: &str) -> char {
    let mut counts = [0usize; 4];
    let marks = [',', '\t', ';', '|'];
    let mut quoted = false;
    for c in text.chars().take(16 * 1024) {
        if c == '"' {
            quoted = !quoted
        } else if !quoted {
            if let Some(i) = marks.iter().position(|&m| m == c) {
                counts[i] += 1
            }
        }
    }
    let most = counts.iter().copied().max().unwrap_or(0);
    marks[counts.iter().position(|&n| n == most).unwrap_or(0)]
}

/// Quoted cells keep their line breaks. A quote only closes a cell before
/// a separator or a line end, so a stray inch mark stays in the text.
fn read_rows(text: &str) -> Outcome<Vec<Row>> {
    let mut text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut mark = separator(text);
    if let Some(rest) = text.strip_prefix("sep=") {
        if let Some(c) = rest.chars().next().filter(|c| ",;|\t".contains(*c)) {
            mark = c;
            text = rest[1..].trim_start_matches(['\r', '\n'])
        }
    }
    let mut rows = Vec::new();
    let mut row = Row::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut cell = Cell::default();
        let lead = rest.trim_start_matches(' ');
        if let Some(inner) = lead.strip_prefix('"') {
            cell.quoted = true;
            let mut from = 0;
            loop {
                let at = inner[from..]
                    .find('"')
                    .ok_or("A quoted cell in this file never ends.")?
                    + from;
                let after = &inner[at + 1..];
                if after.starts_with('"') {
                    from = at + 2;
                } else if after.trim_start_matches(' ').chars().next().is_none_or(|c| {
                    c == mark || c == '\r' || c == '\n'
                }) {
                    cell.text = inner[..at].replace("\"\"", "\"");
                    rest = after.trim_start_matches(' ');
                    break;
                } else {
                    from = at + 1;
                }
            }
        } else {
            let end = rest
                .find(|c| c == mark || c == '\r' || c == '\n')
                .unwrap_or(rest.len());
            cell.text = rest[..end].to_owned();
            rest = &rest[end..];
        }
        if cell.text.len() > MAX_CELL {
            return Err("A cell in this file is over 32 KB.");
        }
        let clean: String = unguarded(&cell.text)
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
            .collect();
        cell.text = clean;
        row.push(cell);
        if row.len() > MAX_COLUMNS {
            return Err("This file has more than 64 columns.");
        }
        if let Some(next) = rest.strip_prefix(mark) {
            rest = next;
            if !rest.is_empty() {
                continue;
            }
            row.push(Cell::default());
        }
        rest = rest
            .strip_prefix("\r\n")
            .or_else(|| rest.strip_prefix(['\r', '\n']))
            .unwrap_or(rest);
        rows.push(std::mem::take(&mut row));
        if rows.len() > MAX_FILE_ROWS {
            return Err("This file has more than 20,000 rows.");
        }
    }
    Ok(rows)
}

// ----------------------------------------------------------------- numbers

/// Plain digits with optional grouping, a decimal mark and an exponent.
/// A lone comma followed by three digits groups thousands.
fn digits(text: &str) -> Option<f64> {
    let (body, exponent) = match text.find(['e', 'E']) {
        Some(at) => (&text[..at], Some(text[at + 1..].parse::<i32>().ok()?)),
        None => (text, None),
    };
    if body.is_empty()
        || body.len() > 40
        || !body.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',')
        || !body.contains(|c: char| c.is_ascii_digit())
    {
        return None;
    }
    let (dots, commas) = (body.matches('.').count(), body.matches(',').count());
    let decimal = match (body.rfind('.'), body.rfind(',')) {
        (Some(dot), Some(comma)) => Some(if dot > comma { '.' } else { ',' }),
        (Some(_), None) if dots == 1 => Some('.'),
        (None, Some(at)) if commas == 1 && body.len() - at != 4 => Some(','),
        _ => None,
    };
    let (whole, part) = match decimal {
        Some(mark) => {
            if body.matches(mark).count() != 1 {
                return None;
            }
            body.split_once(mark)?
        }
        None => (body, ""),
    };
    if part.contains(['.', ',']) {
        return None;
    }
    let groups: Vec<_> = whole.split(['.', ',']).collect();
    if groups.len() > 1
        && (!(1..=3).contains(&groups[0].len()) || groups[1..].iter().any(|g| g.len() != 3))
    {
        return None;
    }
    let mut number = format!("{}.{part}0", groups.concat());
    if number.starts_with('.') {
        number.insert(0, '0')
    }
    if let Some(e) = exponent {
        number.push_str(&format!("e{e}"))
    }
    number.parse::<f64>().ok().filter(|n| n.is_finite())
}

/// A signed amount with currency, percent and accounting parentheses.
fn amount(text: &str) -> Option<f64> {
    let mut body: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && !"$€£¥%".contains(*c))
        .collect();
    for name in ["USD", "CAD", "EUR", "GBP", "AUD", "US", "CA"] {
        if let Some(rest) = body.strip_prefix(name).or_else(|| body.strip_suffix(name)) {
            body = rest.to_owned();
            break;
        }
    }
    let mut sign = 1.;
    if let Some(inner) = body.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        sign = -1.;
        body = inner.to_owned();
    }
    if let Some(rest) = body.strip_prefix(['-', '\u{2212}']) {
        sign = -sign;
        body = rest.to_owned();
    } else if let Some(rest) = body.strip_prefix('+') {
        body = rest.to_owned();
    }
    digits(&body).map(|n| sign * n + 0.)
}

fn blank_word(text: &str) -> bool {
    matches!(
        text.trim().to_ascii_lowercase().as_str(),
        "" | "-" | "--" | "n/a" | "--n/a--" | "none" | "tbd"
    )
}

/// The canonical name of a pricing unit, or the file's own short name.
pub(crate) fn unit_name(text: &str) -> String {
    let name = text.trim().trim_end_matches('.').trim().to_lowercase();
    if name.is_empty() {
        return name;
    }
    let known = match name.as_str() {
        "l ft" | "lin. ft" | "lineal ft" | "linear ft" | "linear feet" | "feet" | "foot" => "lf",
        "square feet" | "square foot" | "sq. ft" | "ft²" => "sf",
        "cubic yard" | "cubic yards" | "cu. yd" | "yd3" | "yd³" => "cy",
        "square yard" | "square yards" | "sq. yd" | "yd2" => "sy",
        "board ft" | "board feet" | "bd ft" => "bf",
        "pieces" | "count" | "unit" | "units" => "ea",
        "pound" | "pounds" | "lbs" => "lb",
        "hrs" => "hr",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_owned();
    }
    price_unit(name.as_bytes()).map_or_else(|| shorten(&name, 24).0.to_owned(), plain)
}

/// "$2.25/ft" and "$149.99 each" carry their own unit.
fn price(text: &str) -> Option<(f64, String)> {
    if let Some(n) = amount(text) {
        return Some((n, String::new()));
    }
    let lower = text.to_lowercase();
    let at = lower
        .find('/')
        .or_else(|| lower.find(" per "))
        .or_else(|| {
            let end = text.rfind(|c: char| c.is_ascii_digit() || c == ')')? + 1;
            Some(end)
        })?;
    let (number, rest) = (text.get(..at)?, lower.get(at..)?);
    let unit = rest.trim_start_matches('/').trim();
    let unit = unit.strip_prefix("per ").unwrap_or(unit).trim();
    if unit.is_empty() || !unit.starts_with(|c: char| c.is_alphabetic()) {
        return None;
    }
    Some((amount(number)?, unit_name(unit)))
}

/// "3 1/2", "3-1/2" or "1/2".
fn fraction(text: &str) -> Option<f64> {
    let Some((left, below)) = text.split_once('/') else {
        return digits(text);
    };
    let left = left.trim();
    let (whole, above) = left.rsplit_once([' ', '-']).unwrap_or(("0", left));
    let whole = if whole.trim().is_empty() { "0" } else { whole };
    let (whole, above, below) = (
        digits(whole.trim())?,
        digits(above.trim())?,
        digits(below.trim())?,
    );
    let value = whole + above / below;
    (below > 0. && value.is_finite()).then_some(value)
}

struct Quantity {
    value: f64,
    /// The text was a length, so the value is in feet.
    length: bool,
    unit: String,
}

fn quantity(text: &str) -> Option<Quantity> {
    let found = |value, length, unit| Some(Quantity { value, length, unit });
    if let Some(n) = amount(text) {
        return found(n, false, String::new());
    }
    let text: String = text
        .trim()
        .chars()
        .map(|c| match c {
            '\u{2019}' | '\u{2032}' => '\'',
            '\u{201d}' | '\u{2033}' => '"',
            '\u{2044}' => '/',
            _ => c,
        })
        .collect();
    let (sign, body) = match text.strip_prefix('-') {
        Some(rest) => (-1., rest.trim()),
        None => (1., text.as_str()),
    };
    if let Some((feet, inches)) = body.split_once('\'') {
        let feet = fraction(feet.trim())?;
        let inches = inches.trim().trim_start_matches('-').trim();
        let inches = match inches.strip_suffix('"').unwrap_or(inches).trim() {
            "" => 0.,
            part => fraction(part)?,
        };
        return found(sign * (feet + inches / 12.), true, String::new());
    }
    if let Some(inches) = body.strip_suffix('"') {
        return found(sign * fraction(inches.trim())? / 12., true, String::new());
    }
    if let Some(n) = fraction(body) {
        return found(sign * n, false, String::new());
    }
    let at = body.find(|c: char| c.is_alphabetic())?;
    if body[at..].contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let n = fraction(body[..at].trim())?;
    found(sign * n, false, unit_name(&body[at..]))
}

// ----------------------------------------------------------------- columns

const ID: usize = 0;
const CATEGORY: usize = 1;
const SUBCATEGORY: usize = 2;
const FLOOR: usize = 3;
const SUPPLIER: usize = 4;
const MANUFACTURER: usize = 5;
const CODE: usize = 6;
const SIZE: usize = 7;
const DESCRIPTION: usize = 8;
const LABEL_TEXT: usize = 9;
const NOTES: usize = 10;
const ACCOUNTING: usize = 11;
const UNIT: usize = 12;
const COUNT: usize = 13;
const EXTRA: usize = 14;
const PRICE: usize = 15;
const MARKUP: usize = 16;
const LABOR: usize = 17;
const EQUIPMENT: usize = 18;
const TOTAL: usize = 19;
const LINE: usize = 20;
const FIELDS: usize = 21;
/// Fields before this index are kept as text in a line.
const TEXTS: usize = 13;

struct Field {
    key: &'static CStr,
    name: &'static str,
    limit: usize,
    aliases: &'static [&'static str],
}
const fn field(
    key: &'static CStr,
    name: &'static str,
    limit: usize,
    aliases: &'static [&'static str],
) -> Field {
    Field { key, name, limit, aliases }
}
/// Aliases are lower case without spaces and punctuation.
const FIELD: [Field; FIELDS] = [
    field(c"importId", "ID", 64, &["id", "itemid", "lineid", "tag", "key"]),
    field(c"category", "Category", 96, &["category", "cat", "group", "division", "trade"]),
    field(c"subcategory", "Subcategory", 96, &["subcategory", "subcat", "subgroup"]),
    field(c"floor", "Floor", 96, &["floor", "level", "storey", "story", "floorname"]),
    field(c"supplier", "Supplier", 160, &["supplier", "vendor"]),
    field(c"manufacturer", "Manufacturer", 160, &["manufacturer", "mfr", "mfg", "brand", "make"]),
    field(c"code", "Code", 160, &["code", "itemcode", "sku", "partnumber", "partno", "part", "model", "modelnumber", "productcode"]),
    field(c"size", "Size", 160, &["size", "dimensions", "dimension"]),
    field(c"description", "Description", 512, &["description", "desc", "item", "itemdescription", "name", "itemname", "material", "materials"]),
    field(c"label", "Plan label", 160, &["label", "planlabel"]),
    field(c"notes", "Comment", 2048, &["comment", "comments", "note", "notes", "remarks"]),
    field(c"accounting", "Accounting code", 160, &["accountingcode", "accounting", "accountcode", "account", "glcode", "costcode"]),
    field(c"unit", "Unit", 24, &["unit", "units", "uom", "unitofmeasure", "pricingunit"]),
    field(c"qty", "Count", 0, &["count", "qty", "quantity"]),
    field(c"extra", "Extra", 0, &["extra", "extraqty", "extracount", "extraquantity"]),
    field(c"unitCost", "Price", 0, &["price", "unitprice", "unitcost", "cost", "priceunit", "costunit", "materialcost", "priceperunit"]),
    field(c"markup", "Markup %", 0, &["markup", "markuppercent", "percentmarkup"]),
    field(c"labor", "Labor", 0, &["labor", "labour", "laborcost", "labourcost", "laborunit"]),
    field(c"equipment", "Equipment", 0, &["equipment", "equipmentcost", "equip"]),
    field(c"total", "Total cost", 0, &["totalcost", "total", "linetotal", "extendedcost", "extended", "totalprice", "extendedprice"]),
    field(c"line", "HomeCraft line", 0, &["homecraftline"]),
];

#[derive(Clone, Debug, PartialEq)]
struct Columns {
    at: [Option<usize>; FIELDS],
    /// The first row below the header.
    first: usize,
    width: usize,
    /// False when the file needs a person to match its columns.
    clear: bool,
}

fn header_name(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

impl Columns {
    fn read_header(row: &[Cell], index: usize) -> (Self, usize) {
        let mut at = [None; FIELDS];
        let mut clear = true;
        let mut score = 0;
        for (column, cell) in row.iter().enumerate() {
            let name = header_name(&cell.text);
            let Some(field) = FIELD.iter().position(|f| f.aliases.contains(&&*name)) else {
                continue;
            };
            if at[field].is_some() {
                clear &= !matches!(field, COUNT | PRICE | TOTAL | DESCRIPTION);
            } else {
                at[field] = Some(column);
                score += 1;
            }
        }
        let columns = Self { at, first: index + 1, width: row.len(), clear };
        (columns, score)
    }

    fn usable(&self) -> bool {
        self.at[COUNT].is_some() && (self.at[DESCRIPTION].is_some() || self.at[CODE].is_some())
    }

    /// The header can follow a title block. The row that names the most
    /// columns wins, and the first of equal rows.
    fn detect(rows: &[Row]) -> Self {
        let mut best = None;
        let mut most = 2;
        for (index, row) in rows.iter().take(40).enumerate() {
            let (columns, score) = Self::read_header(row, index);
            if score > most {
                most = score;
                best = Some(columns);
            }
        }
        let mut columns = best.unwrap_or_else(|| Self {
            at: [None; FIELDS],
            first: 0,
            width: rows.iter().take(200).map(Vec::len).max().unwrap_or(0),
            clear: false,
        });
        columns.clear &= columns.usable();
        columns
    }

    fn text<'a>(&self, row: &'a [Cell], field: usize) -> &'a str {
        self.at[field]
            .and_then(|i| row.get(i))
            .map_or("", |cell| cell.text.as_str())
    }

    /// Some programs write $1,234.50 without quotes, which splits the cell.
    /// Join such pairs in number columns while the row is too wide.
    fn mend(&self, row: &mut Row) -> bool {
        let numeric = |i: usize| (COUNT..=TOTAL).any(|f| self.at[f] == Some(i));
        let mut mended = false;
        for strict in [true, false] {
            let mut i = 0;
            while row.len() > self.width && i + 1 < row.len() {
                let (a, b) = (&row[i], &row[i + 1]);
                let money = a.text.contains(['$', '€', '£']);
                let start = a.text.trim_start_matches(['-', '(', '$', '€', '£', ' ']);
                let mut parts = start.split(',');
                let starts = parts.next().is_some_and(|p| {
                    (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit())
                }) && parts.all(|p| p.len() == 3 && p.bytes().all(|b| b.is_ascii_digit()));
                let tail = b.text.as_bytes();
                let ends = tail.len() >= 3
                    && tail[..3].iter().all(u8::is_ascii_digit)
                    && tail.get(3).is_none_or(|c| !c.is_ascii_digit());
                if numeric(i) && !a.quoted && !b.quoted && starts && ends && (money || !strict) {
                    let tail = row.remove(i + 1).text;
                    row[i].text.push(',');
                    row[i].text.push_str(&tail);
                    mended = true;
                } else {
                    i += 1;
                }
            }
        }
        mended
    }
}

/// Whether a file for the Master List is really a list with counts.
pub(crate) fn full_list(data: &[u8]) -> bool {
    std::str::from_utf8(data)
        .ok()
        .and_then(|text| read_rows(text).ok())
        .is_some_and(|rows| Columns::detect(&rows).clear)
}

/// One priced item of a file, whether or not it has a count.
pub(crate) struct FilePrice {
    pub(crate) code: String,
    pub(crate) description: String,
    pub(crate) size: String,
    pub(crate) unit: String,
    pub(crate) price: f64,
    pub(crate) category: String,
    pub(crate) supplier: String,
    pub(crate) manufacturer: String,
    pub(crate) accounting: String,
}

/// The priced items of a price list or a full estimate. The unit written
/// with a price wins, since the price is per that unit.
pub(crate) fn file_prices(data: Vec<u8>) -> Outcome<Vec<FilePrice>> {
    const COLUMNS: &str =
        "No price column was found. The first row needs a Price and a Code or Description heading.";
    let rows = read_rows(&decode(data)?)?;
    let columns = rows
        .iter()
        .take(40)
        .enumerate()
        .map(|(i, row)| Columns::read_header(row, i))
        .filter(|(c, _)| {
            c.at[PRICE].is_some() && (c.at[DESCRIPTION].is_some() || c.at[CODE].is_some())
        })
        .reduce(|best, next| if next.1 > best.1 { next } else { best })
        .ok_or(COLUMNS)?
        .0;
    if !columns.clear {
        return Err("This file has more than one price or description column. Remove the extra one.");
    }
    // A HomeCraft export says which prices are only planning numbers.
    let status = columns
        .first
        .checked_sub(1)
        .and_then(|i| rows[i].iter().position(|cell| header_name(&cell.text) == "status"));
    let mut prices = Vec::new();
    for source in rows.iter().skip(columns.first) {
        if status.and_then(|i| source.get(i)).is_some_and(|cell| cell.text.trim() == PLANNING) {
            continue;
        }
        let mut row = source.clone();
        columns.mend(&mut row);
        let text = |field: usize| {
            let text = columns.text(&row, field).trim();
            shorten(text, FIELD[field].limit).0.to_owned()
        };
        let Some((price, unit)) = price(columns.text(&row, PRICE))
            .filter(|(n, _)| *n > 0. && *n <= MAX_AMOUNT)
        else {
            continue;
        };
        if text(CODE).is_empty() && text(DESCRIPTION).is_empty() {
            continue;
        }
        prices.push(FilePrice {
            code: text(CODE),
            description: text(DESCRIPTION),
            size: text(SIZE),
            unit: if unit.is_empty() { unit_name(&text(UNIT)) } else { unit },
            price,
            category: text(CATEGORY),
            supplier: text(SUPPLIER),
            manufacturer: text(MANUFACTURER),
            accounting: text(ACCOUNTING),
        });
    }
    if prices.is_empty() {
        return Err("This file has no items with a price.");
    }
    Ok(prices)
}

// ------------------------------------------------------------------- lines

/// How an imported line relates to the quantities in the drawing.
#[derive(Clone, Debug, PartialEq)]
enum Use {
    Add,
    /// Stands in for one calculated line.
    Replace(CString),
    /// Stands in for all calculated lines of its category.
    ReplaceCategory,
    /// Prices a calculated line, which keeps its quantity.
    PriceOnly(CString),
    Skip,
}

#[derive(Clone, Debug)]
struct Line {
    text: [String; TEXTS],
    qty: Option<f64>,
    extra: Option<f64>,
    price: Option<f64>,
    markup: Option<f64>,
    labor: Option<f64>,
    equipment: Option<f64>,
    total: Option<f64>,
    /// Identifies the line in the file, before anyone edits it here.
    key: String,
    row_id: String,
    calc_code: String,
    problems: Vec<String>,
    action: Use,
    /// Repeats an earlier line of this file.
    repeated: bool,
    /// The user accepted this line next to calculated ones.
    settled: bool,
    /// The saved row this line updates.
    old: Option<usize>,
}

pub(crate) fn shorten(text: &str, limit: usize) -> (&str, bool) {
    if text.len() <= limit {
        return (text, false);
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1
    }
    (&text[..end], true)
}

fn hash(parts: &[&str]) -> String {
    let mut n = 0xcbf2_9ce4_8422_2325u64;
    for part in parts {
        for b in part.to_lowercase().bytes().chain([0x1f]) {
            n = (n ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        }
    }
    format!("{n:016x}")
}

fn canonical_category(name: &str) -> String {
    let compact = header_name(name);
    cost_categories()
        .iter()
        .map(|known| plain(known))
        .find(|known| header_name(known) == compact)
        .unwrap_or_else(|| name.to_owned())
}

impl Line {
    fn read(columns: &Columns, row: &[Cell], category: &str) -> Self {
        let mut problems = Vec::new();
        let mut text: [String; TEXTS] = Default::default();
        for (field, slot) in text.iter_mut().enumerate() {
            let source = columns.text(row, field);
            if source.eq_ignore_ascii_case("Evaluation Error") {
                problems.push(format!("{} was an error in the file", FIELD[field].name));
                continue;
            }
            let (kept, cut) = shorten(source, FIELD[field].limit);
            if cut {
                problems.push(format!("{} was shortened", FIELD[field].name));
            }
            *slot = kept.to_owned();
        }
        if text[ACCOUNTING] == "--N/A--" {
            text[ACCOUNTING].clear()
        }
        if text[CATEGORY].is_empty() {
            text[CATEGORY] = if category.is_empty() {
                "General".into()
            } else {
                shorten(category, FIELD[CATEGORY].limit).0.to_owned()
            }
        }
        text[CATEGORY] = canonical_category(&text[CATEGORY]);
        text[UNIT] = unit_name(&text[UNIT]);
        let mut read = |field: usize| {
            let source = columns.text(row, field);
            if blank_word(source) {
                return None;
            }
            let value = amount(source).filter(|n| n.abs() <= MAX_AMOUNT * 100.);
            if value.is_none() {
                problems.push(format!("Could not read {} \"{}\"", FIELD[field].name, shorten(source, 40).0));
            }
            value
        };
        let [extra, markup, labor, equipment, total] =
            [EXTRA, MARKUP, LABOR, EQUIPMENT, TOTAL].map(&mut read);
        let mut line = Self {
            text,
            qty: None,
            extra: extra.filter(|n| n.abs() <= MAX_AMOUNT),
            price: None,
            markup: markup.filter(|n| (-100. ..=1000.).contains(n)),
            labor: labor.filter(|n| n.abs() <= MAX_AMOUNT),
            equipment: equipment.filter(|n| n.abs() <= MAX_AMOUNT),
            total,
            key: String::new(),
            row_id: String::new(),
            calc_code: String::new(),
            problems,
            action: Use::Add,
            repeated: false,
            settled: false,
            old: None,
        };
        for (before, after, name) in [
            (extra, line.extra, "Extra"),
            (markup, line.markup, "Markup"),
            (labor, line.labor, "Labor"),
            (equipment, line.equipment, "Equipment"),
        ] {
            if before != after {
                line.problems.push(format!("{name} is out of range"))
            }
        }
        line.read_price(columns.text(row, PRICE));
        line.read_count(columns.text(row, COUNT));
        if line.text[UNIT].is_empty() {
            line.text[UNIT] = "ea".into()
        }
        let source = columns.text(row, LINE);
        if let Some(id) = source.strip_prefix("row:") {
            line.row_id = shorten(id, 128).0.to_owned()
        } else if let Some(code) = source.strip_prefix("calc:") {
            line.calc_code = shorten(code, 512).0.to_owned()
        }
        line.key = line.identity();
        line
    }

    fn read_price(&mut self, source: &str) {
        if blank_word(source) {
            return;
        }
        match price(source).filter(|(n, _)| n.abs() <= MAX_AMOUNT) {
            Some((value, unit)) => {
                self.price = Some(value);
                if self.text[UNIT].is_empty() {
                    self.text[UNIT] = unit;
                } else if !unit.is_empty() && unit != self.text[UNIT] {
                    self.problems.push(format!(
                        "The price is per {unit} but the count is in {}",
                        self.text[UNIT]
                    ));
                }
            }
            None => self
                .problems
                .push(format!("Could not read Price \"{}\"", shorten(source, 40).0)),
        }
    }

    fn read_count(&mut self, source: &str) {
        if blank_word(source) {
            self.problems.push("No count".into());
            return;
        }
        match quantity(source).filter(|q| q.value.abs() <= MAX_AMOUNT) {
            Some(q) => {
                self.qty = Some(q.value);
                let unit = if q.length { "lf".to_owned() } else { q.unit };
                if self.text[UNIT].is_empty() {
                    self.text[UNIT] = unit;
                } else if !unit.is_empty() && unit != self.text[UNIT] {
                    self.problems.push(format!(
                        "The count \"{}\" does not look like {}",
                        shorten(source, 40).0,
                        self.text[UNIT]
                    ));
                }
                if q.value < 0. {
                    self.problems.push("The count is negative".into())
                }
            }
            None => self
                .problems
                .push(format!("Could not read Count \"{}\"", shorten(source, 40).0)),
        }
    }

    fn identity(&self) -> String {
        hash(
            &[CATEGORY, CODE, DESCRIPTION, SIZE, UNIT, FLOOR, LABEL_TEXT]
                .map(|f| self.text[f].as_str()),
        )
    }

    /// Material, markup, labor, equipment and line total.
    fn amounts(&self, leave_out: bool) -> [f64; 5] {
        let qty = self.qty.unwrap_or(0.);
        let (extra, markup) = if leave_out {
            (0., 0.)
        } else {
            (self.extra.unwrap_or(0.), self.markup.unwrap_or(0.))
        };
        cost_amounts(
            qty + extra,
            self.price.unwrap_or(0.),
            markup,
            self.labor.unwrap_or(0.),
            self.equipment.unwrap_or(0.),
        )
    }

    /// Files round their counts to two places before showing them.
    fn total_problem(&self, leave_out: bool) -> Option<String> {
        let file = self.total?;
        let rate = self.price.unwrap_or(0.) + self.labor.unwrap_or(0.) + self.equipment.unwrap_or(0.);
        if rate == 0. {
            return (file != 0.).then(|| format!("The file total is {} without a price", money(file)));
        }
        let ours = self.amounts(leave_out)[4];
        ((ours - file).abs() > 0.011 + 0.005 * rate.abs())
            .then(|| format!("File total {}, HomeCraft total {}", money(file), money(ours)))
    }

    fn kept(&self) -> bool {
        self.action != Use::Skip
    }
    fn adds(&self) -> bool {
        matches!(self.action, Use::Add | Use::Replace(_) | Use::ReplaceCategory)
    }
    fn unpriced(&self) -> bool {
        self.price.is_none()
    }
}

#[derive(Default, Debug)]
struct Parsed {
    lines: Vec<Line>,
    headings: usize,
    subtotals: usize,
    totals: usize,
    blanks: usize,
    /// Subtotals that differ from the lines above them.
    uneven: usize,
    mended: usize,
    file_total: Option<f64>,
}

/// Captions of a total row that also counts its lines.
fn plain_total(text: &str) -> bool {
    let name = text.trim().trim_end_matches(':').trim().to_lowercase();
    matches!(&*name, "total" | "totals" | "grand total" | "subtotal" | "sub total" | "sub-total")
}

/// Captions that only label an amount.
fn total_caption(text: &str) -> bool {
    let name = text.trim().trim_end_matches(':').trim().to_lowercase();
    ["total", "subtotal", "sub total", "sub-total"]
        .iter()
        .any(|word| name.starts_with(word) || name.ends_with(word))
        || name.starts_with("sales tax")
        || name.starts_with("tax on")
        || matches!(&*name, "totals" | "tax")
}
/// The summary rows of HomeCraft's own export.
fn summary_caption(text: &str) -> bool {
    matches!(text, "Materials" | "Markup" | "Labor" | "Equipment")
}

fn sort_rows(rows: &[Row], columns: &Columns) -> Outcome<Parsed> {
    let mut result = Parsed::default();
    let mut category = String::new();
    let mut open_total = 0.;
    let mut subtotal_sum = 0.;
    let mut keys: HashMap<String, usize> = HashMap::new();
    for source in rows.iter().skip(columns.first) {
        let mut row = source.clone();
        let mended = columns.mend(&mut row);
        let filled: Vec<_> = (0..row.len()).filter(|&i| !row[i].text.is_empty()).collect();
        if filled.is_empty() {
            result.blanks += 1;
            continue;
        }
        let known = |field: usize| !columns.text(&row, field).is_empty();
        // A repeated page header is not a line.
        let count_name = header_name(columns.text(&row, COUNT));
        if FIELD[COUNT].aliases.contains(&&*count_name) && Columns::read_header(&row, 0).1 >= 4 {
            result.blanks += 1;
            continue;
        }
        let caption = filled
            .iter()
            .map(|&i| row[i].text.as_str())
            .find(|text| amount(text).is_none());
        // A line can have "total" in its name, but then it has an ID too.
        let own_id = known(ID) && caption != Some(columns.text(&row, ID));
        let bare = !known(PRICE) && !known(CODE) && !own_id;
        let amount_only = bare && !known(COUNT);
        let captioned = caption.is_some_and(total_caption);
        let labelled = match caption {
            None => amount_only,
            Some(text) if known(COUNT) => plain_total(text),
            Some(text) => captioned || summary_caption(text),
        };
        if bare && (known(TOTAL) && labelled || caption.is_some_and(plain_total)) {
            let value = amount(columns.text(&row, TOTAL));
            if caption.is_none() || caption.is_some_and(|c| c.to_lowercase().contains("sub")) {
                result.subtotals += 1;
                subtotal_sum += value.unwrap_or(0.);
                if columns.at[TOTAL].is_some() && value.is_none_or(|v| (v - open_total).abs() > 0.011) {
                    result.uneven += 1
                }
                open_total = 0.;
            } else {
                result.totals += 1;
                result.file_total = value.or(result.file_total);
            }
            continue;
        }
        if captioned && amount_only {
            result.totals += 1;
            continue;
        }
        if let [only] = filled[..] {
            let field = (0..FIELDS).find(|&f| columns.at[f] == Some(only));
            if matches!(field, None | Some(ID | CATEGORY | CODE | DESCRIPTION))
                && amount(&row[only].text).is_none()
            {
                category = row[only].text.clone();
                result.headings += 1;
                open_total = 0.;
                continue;
            }
        }
        if result.lines.len() >= MAX_LINES {
            return Err("This file has more than 3,000 lines. Split it into smaller files.");
        }
        let mut line = Line::read(columns, &row, &category);
        if row.len() > columns.width && row[columns.width..].iter().any(|c| !c.text.is_empty()) {
            line.problems.push("The row has more cells than the header".into())
        }
        if line.qty.is_none() {
            line.action = Use::Skip
        }
        if line.row_id.is_empty() && line.calc_code.is_empty() {
            let qty = line.qty.map(|n| n.to_string()).unwrap_or_default();
            let exact = hash(&[&line.key, &qty, &line.text[ID]]);
            let place = result.lines.len() + 1;
            if let Some(first) = keys.get(&exact) {
                line.problems.push(format!("Repeats line {first}"));
                line.repeated = true;
                line.action = Use::Skip;
            } else {
                keys.insert(exact, place);
            }
        }
        open_total += line.total.unwrap_or(0.);
        result.mended += usize::from(mended);
        result.lines.push(line);
    }
    if result.lines.is_empty() {
        return Err("No material lines were found. Check that the file has a count column.");
    }
    if result.file_total.is_none() {
        if result.subtotals > 0 {
            result.file_total = Some(cents(subtotal_sum))
        } else if columns.at[TOTAL].is_some() {
            result.file_total =
                Some(cents(result.lines.iter().filter_map(|l| l.total).sum()))
        }
    }
    Ok(result)
}

// ---------------------------------------------------------------- the plan

/// One line that HomeCraft calculates from the drawing.
struct Calculated {
    code: CString,
    shown: String,
    description: String,
    category: String,
    unit: String,
    qty: f64,
    rates: [f64; 4],
}

/// The drawing's own quantities, without imported or manual lines.
///
/// # Safety
/// The editor lends its live plan and catalog on its own thread.
unsafe fn calculated_lines() -> Vec<Calculated> {
    let Some(mut drawing) = unsafe { PlanRef::from_raw(plan()) }.duplicate() else {
        return Vec::new();
    };
    drawing.edit().unset(ROWS);
    let source = all_floors();
    let report = unsafe { crate::estimate::estimate_list(drawing.view(), source.view(), true) }
        .unwrap_or_else(json::Owned::empty_object);
    let rows = report.view().field(c"rows");
    rows.children()
        .filter(|row| !row.has(c"manualIndex") && price_code(row.text(c"code")))
        .map(|row| Calculated {
            code: row.text(c"code").to_owned(),
            shown: plain(shown_text(row, c"code")),
            description: plain(row.text(c"description")),
            category: plain(row.text(c"category")),
            unit: plain(row.text(c"unit")),
            qty: row.num(c"qty"),
            rates: [c"unitCost", c"markup", c"labor", c"equipment"].map(|k| row.num(k)),
        })
        .collect()
}

/// A floor by name, or by number with 1 as the main floor and 0 below it.
fn floor_id<'a>(levels: PlanRef<'a>, text: &str) -> Option<&'a CStr> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(level) = levels
        .children()
        .find(|level| plain(level.text(c"name")).eq_ignore_ascii_case(text))
    {
        return Some(level.id());
    }
    let number: i32 = text.parse().ok()?;
    let main = levels
        .children()
        .position(|level| !level.is(c"kind", c"basement"))? as i32;
    let index = main.checked_add(number)?.checked_sub(1)?;
    (0..levels.count())
        .contains(&index)
        .then(|| levels.at(index).id())
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Destination {
    Plan,
    Master,
    Both,
}

/// The saved lines of one earlier import.
struct Section {
    name: String,
    rows: Vec<usize>,
}

fn sections(drawing: PlanRef<'_>) -> Vec<Section> {
    let mut found: Vec<Section> = Vec::new();
    for (i, row) in drawing.field(ROWS).children().enumerate() {
        let name = plain(row.text(c"importFile"));
        if name.is_empty() {
            continue;
        }
        match found.iter_mut().find(|s| s.name == name) {
            Some(section) => section.rows.push(i),
            None => found.push(Section { name, rows: vec![i] }),
        }
    }
    found
}

fn put_text(edit: &mut PlanEdit<'_>, key: &CStr, value: Option<&CStr>) {
    match value {
        Some(text) => edit.set_text(key, text),
        None => edit.unset(key),
    }
}

struct Import {
    parsed: Parsed,
    calculated: Vec<Calculated>,
    /// Categories with calculated lines, in lower case.
    drawn: HashSet<String>,
    /// Counts by calculated line in HomeCraft's own export.
    own_counts: HashMap<String, f64>,
    sections: Vec<Section>,
    /// The section to bring up to date, or a new one.
    target: Option<usize>,
    file: String,
    /// The file came from the full estimate export, so lines that are not
    /// in it stay in the plan.
    own_file: bool,
    destination: Destination,
    /// Leave Extra and Markup out, as some files do in their totals.
    leave_out: bool,
}

impl Import {
    fn new(
        file: String,
        parsed: Parsed,
        drawing: PlanRef<'_>,
        calculated: Vec<Calculated>,
        destination: Destination,
    ) -> Self {
        let own_file = parsed
            .lines
            .iter()
            .any(|l| !l.row_id.is_empty() || !l.calc_code.is_empty());
        let mut own_counts = HashMap::new();
        for line in parsed.lines.iter().filter(|l| !l.calc_code.is_empty()) {
            *own_counts.entry(line.calc_code.clone()).or_insert(0.) += line.qty.unwrap_or(0.)
        }
        let mut import = Self {
            parsed,
            drawn: calculated
                .iter()
                .map(|c| c.category.to_lowercase())
                .collect(),
            own_counts,
            calculated,
            sections: sections(drawing),
            target: None,
            file,
            own_file,
            destination,
            leave_out: false,
        };
        import.target = import.likely_section(drawing);
        import.link(drawing);
        import
    }

    /// The section with this file's name, or one with mostly the same lines.
    fn likely_section(&self, drawing: PlanRef<'_>) -> Option<usize> {
        if let Some(i) = self
            .sections
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(&self.file))
        {
            return Some(i);
        }
        let keys: HashSet<_> = self.parsed.lines.iter().map(|l| l.key.as_str()).collect();
        let rows = drawing.field(ROWS);
        self.sections
            .iter()
            .enumerate()
            .map(|(i, section)| {
                let shared: HashSet<_> = section
                    .rows
                    .iter()
                    .map(|&r| plain(rows.at(r as i32).text(c"importKey")))
                    .filter(|key| keys.contains(key.as_str()))
                    .collect();
                (shared.len(), i)
            })
            .filter(|(shared, _)| shared * 2 >= keys.len().max(1))
            .max()
            .map(|(_, i)| i)
    }

    fn section_name(&self) -> String {
        if let Some(section) = self.target.and_then(|i| self.sections.get(i)) {
            return section.name.clone();
        }
        let mut name = self.file.clone();
        let mut number = 2;
        while self
            .sections
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(&name))
        {
            name = format!("{} {number}", self.file);
            number += 1;
        }
        name
    }

    /// Pair the lines with saved rows and with the drawing's own lines.
    fn link(&mut self, drawing: PlanRef<'_>) {
        let rows = drawing.field(ROWS);
        let section = self.section_name();
        let saved = drawing
            .field(SECTIONS)
            .children()
            .find(|s| plain(s.text(c"name")) == section)
            .map_or_else(PlanRef::empty, |s| s.field(c"choices"));
        let owned: Vec<usize> = self
            .target
            .and_then(|i| self.sections.get(i))
            .map(|s| s.rows.clone())
            .unwrap_or_default();
        let mut free: HashMap<(String, String), Vec<usize>> = HashMap::new();
        let mut loose: HashMap<String, Vec<usize>> = HashMap::new();
        for &i in owned.iter().rev() {
            let row = rows.at(i as i32);
            let key = plain(row.text(c"importKey"));
            free.entry((plain(row.text(c"importId")), key.clone()))
                .or_default()
                .push(i);
            loose.entry(key).or_default().push(i);
        }
        let ids: HashMap<_, _> = rows
            .children()
            .enumerate()
            .filter(|(_, row)| !row.id().is_empty())
            .map(|(i, row)| (plain(row.id()), i))
            .collect();
        let mut used = HashSet::new();
        for line in &mut self.parsed.lines {
            line.old = ids
                .get(&line.row_id)
                .copied()
                .filter(|i| used.insert(*i));
        }
        for line in &mut self.parsed.lines {
            if line.old.is_some() || !line.row_id.is_empty() {
                continue;
            }
            let exact = (line.text[ID].clone(), line.key.clone());
            line.old = free
                .get_mut(&exact)
                .and_then(|list| std::iter::from_fn(|| list.pop()).find(|i| used.insert(*i)));
        }
        let mut described: HashMap<(String, String), Vec<usize>> = HashMap::new();
        for (i, item) in self.calculated.iter().enumerate() {
            described
                .entry((item.description.to_lowercase(), item.unit.clone()))
                .or_default()
                .push(i);
        }
        for line in &mut self.parsed.lines {
            if line.old.is_none() && line.row_id.is_empty() {
                line.old = loose
                    .get_mut(&line.key)
                    .and_then(|list| std::iter::from_fn(|| list.pop()).find(|i| used.insert(*i)));
            }
            line.settled = false;
            if line.qty.is_none() || line.repeated {
                continue;
            }
            if let Some(i) = line.old {
                let row = rows.at(i as i32);
                let code = row.text(c"replacesCode");
                line.settled = true;
                line.action = if !code.is_empty() {
                    Use::Replace(code.to_owned())
                } else if row.flag(c"replacesCategory") {
                    Use::ReplaceCategory
                } else {
                    Use::Add
                };
                continue;
            }
            let choice = plain(saved.text(&native(&line.key)));
            if choice == "skip" {
                line.action = Use::Skip;
                continue;
            }
            if let Some(code) = choice.strip_prefix("price:") {
                if self.calculated.iter().any(|c| plain(&c.code) == code) {
                    line.action = Use::PriceOnly(native(code));
                    continue;
                }
            }
            line.action = Use::Add;
            let by_code = |code: &str| {
                self.calculated.iter().find(|c| {
                    !code.is_empty()
                        && (plain(&c.code).eq_ignore_ascii_case(code)
                            || c.shown.eq_ignore_ascii_case(code))
                })
            };
            if let Some(item) = by_code(&line.calc_code) {
                line.action = Use::PriceOnly(item.code.clone());
                continue;
            }
            let title = (line.text[DESCRIPTION].to_lowercase(), line.text[UNIT].clone());
            let same = described
                .get(&title)
                .filter(|list| list.len() == 1 && !title.0.is_empty())
                .map(|list| &self.calculated[list[0]]);
            if let Some(item) = by_code(&line.text[CODE]).or(same) {
                line.action = Use::Replace(item.code.clone());
            }
        }
    }

    /// The drawing already has quantities in this line's category, and no
    /// one has said yet how the two relate.
    fn overlaps(&self, line: &Line) -> bool {
        self.destination != Destination::Master
            && line.action == Use::Add
            && !line.settled
            && self.drawn.contains(&line.text[CATEGORY].to_lowercase())
    }

    fn matched(&self, code: &CStr) -> Option<&Calculated> {
        self.calculated.iter().find(|c| c.code.as_c_str() == code)
    }

    fn problems(&self, line: &Line) -> Vec<String> {
        let mut list = line.problems.clone();
        list.extend(line.total_problem(self.leave_out));
        if let Use::PriceOnly(code) = &line.action {
            if self
                .matched(code)
                .is_some_and(|c| c.unit != line.text[UNIT])
            {
                list.push("The units differ, so the price will not be used".into())
            }
            let count = self.own_counts.get(&line.calc_code);
            if let (Some(count), Some(item)) = (count, self.matched(code)) {
                if (count - item.qty).abs() > 0.01 {
                    list.push(format!(
                        "The drawing has {}, and that count is kept",
                        significant_text(item.qty, 8)
                    ))
                }
            }
        }
        list
    }

    fn status(&self, line: &Line) -> &'static str {
        if line.repeated {
            "Duplicate"
        } else if !line.kept() {
            "Skipped"
        } else if self.overlaps(line) {
            "In drawing"
        } else if !self.problems(line).is_empty() {
            "Warning"
        } else if line.unpriced() {
            "Needs price"
        } else {
            "Ready"
        }
    }

    fn relation(&self, line: &Line) -> String {
        match &line.action {
            Use::Add => "Own line".into(),
            Use::ReplaceCategory => format!("Replaces calculated {}", line.text[CATEGORY]),
            Use::Skip => "Skip".into(),
            Use::Replace(code) | Use::PriceOnly(code) => {
                let name = self
                    .matched(code)
                    .map_or_else(|| plain(code), |c| c.description.clone());
                if matches!(line.action, Use::Replace(_)) {
                    format!("Replaces: {name}")
                } else {
                    format!("Price for: {name}")
                }
            }
        }
    }

    /// Totals of the lines that become part of the estimate.
    fn total(&self) -> f64 {
        cents(
            self.parsed
                .lines
                .iter()
                .filter(|l| l.kept())
                .map(|l| l.amounts(self.leave_out)[4])
                .sum(),
        )
    }

    /// The saved row for a line. A blank cell keeps what the row had.
    fn saved(&self, line: &Line, old: PlanRef<'_>, levels: PlanRef<'_>, section: &str) -> json::Owned {
        let mut row = old.duplicate().unwrap_or_else(json::Owned::empty_object);
        let mut edit = row.edit();
        for field in 0..TEXTS {
            if field != FLOOR && field != ID && !line.text[field].is_empty() {
                edit.set_text(FIELD[field].key, &native(&line.text[field]))
            }
        }
        let floor = &line.text[FLOOR];
        if !floor.is_empty() {
            let id = floor_id(levels, floor);
            let text = native(floor);
            let text = (id.is_none() && !floor.eq_ignore_ascii_case("All floors")).then_some(&*text);
            put_text(&mut edit, c"levelId", id);
            put_text(&mut edit, c"floorText", text);
        }
        for (key, value) in [
            (c"qty", line.qty),
            (c"extra", line.extra),
            (c"unitCost", line.price),
            (c"markup", line.markup),
            (c"labor", line.labor),
            (c"equipment", line.equipment),
        ] {
            if let Some(value) = value {
                edit.set_number(key, value)
            }
        }
        if self.leave_out {
            edit.unset(c"extra");
            edit.unset(c"markup");
        }
        // The program's own export can also bring back a manual line.
        if old.is_null() || old.has(c"importFile") {
            if !old.has(c"importFile") || line.row_id.is_empty() {
                edit.set_text(c"importFile", &native(section));
                edit.set_text(c"importKey", &native(&line.key));
                edit.set_text(c"importId", &native(&line.text[ID]));
            }
        }
        let code = match &line.action {
            Use::Replace(code) => Some(code.as_c_str()),
            _ => None,
        };
        put_text(&mut edit, c"replacesCode", code);
        if line.action == Use::ReplaceCategory {
            edit.set_flag(c"replacesCategory", true)
        } else {
            edit.unset(c"replacesCategory")
        }
        row
    }

    fn prices_calculated(&self, line: &Line) -> Option<&Calculated> {
        let Use::PriceOnly(code) = &line.action else {
            return None;
        };
        self.matched(code)
            .filter(|c| line.price.is_some() && c.unit == line.text[UNIT])
    }

    /// The new manual rows, prices and import record, on a private copy.
    fn plan_changes(&self, drawing: PlanRef<'_>) -> Outcome<Changes> {
        let rows = drawing.field(ROWS);
        if !rows.is_null() && rows.kind() != ARRAY {
            return Err("The manual lines in this plan are damaged.");
        }
        let levels = drawing.field(c"levels");
        let section = self.section_name();
        let mut keep = vec![true; rows.count() as usize];
        if let (Some(target), false) = (self.target, self.own_file) {
            for &i in &self.sections[target].rows {
                keep[i] = false
            }
        }
        let mut changes = Changes::default();
        let mut new_codes = HashSet::new();
        let mut choices = json::Owned::empty_object();
        for line in &self.parsed.lines {
            let was = line.old.map_or_else(PlanRef::empty, |i| rows.at(i as i32));
            if line.adds() {
                let row = self.saved(line, was, levels, &section);
                match line.old {
                    Some(i) => {
                        keep[i] = true;
                        if row.view().stamp(0) != was.stamp(0) {
                            changes.update.push((i, row));
                        }
                    }
                    None => changes.add.push(row),
                }
                if let Use::Replace(code) = &line.action {
                    changes.unmatch.push(code.clone())
                }
                continue;
            }
            if let (Some(i), Use::PriceOnly(_)) = (line.old, &line.action) {
                keep[i] = false
            }
            if !line.calc_code.is_empty() || !line.row_id.is_empty() {
                // The program's own file names its lines. Nothing to recall.
            } else if let Use::PriceOnly(code) = &line.action {
                let text = native(&format!("price:{}", plain(code)));
                choices.edit().set_text(&native(&line.key), &text)
            } else if !line.repeated && line.qty.is_some() {
                choices.edit().set_text(&native(&line.key), c"skip")
            }
            if let Some(item) = self.prices_calculated(line) {
                if new_codes.insert(item.code.clone()) {
                    changes.prices.push((item.code.clone(), self.price_entry(line, item)));
                }
            }
        }
        changes.prices.retain(|(_, entry)| entry.view().count() > 0);
        let count = keep.iter().filter(|&&k| k).count() + changes.add.len();
        if count > MAX_LINES {
            return Err("A plan can hold 3,000 imported and manual lines. Skip some lines or remove an older import.");
        }
        changes.removed = keep.iter().filter(|&&k| !k).count();
        changes.keep = keep;
        let imported = self.parsed.lines.iter().any(|l| l.row_id.is_empty() && l.calc_code.is_empty());
        if imported {
            let mut record = json::Owned::empty_object();
            record.edit().set_text(c"name", &native(&section));
            record.edit().replace(c"choices", choices);
            changes.record = Some(record);
        }
        Ok(changes)
    }

    /// Only the fields that differ from what the line costs already.
    fn price_entry(&self, line: &Line, item: &Calculated) -> json::Owned {
        let mut entry = json::Owned::empty_object();
        let markup = if self.leave_out { None } else { line.markup };
        for ((key, value), now) in [
            (c"unitCost", line.price),
            (c"markup", markup),
            (c"labor", line.labor),
            (c"equipment", line.equipment),
        ]
        .into_iter()
        .zip(item.rates)
        {
            if let Some(value) = value.filter(|v| (v - now).abs() > 1e-9) {
                entry.edit().set_number(key, value)
            }
        }
        if line.calc_code.is_empty() {
            for (key, field) in [
                (c"supplier", SUPPLIER),
                (c"manufacturer", MANUFACTURER),
                (c"accounting", ACCOUNTING),
            ] {
                if !line.text[field].is_empty() {
                    entry.edit().set_text(key, &native(&line.text[field]))
                }
            }
            entry.edit().set_flag(c"priceMatch", true);
        }
        entry
    }

    /// Shared prices by code. The first of several prices for one code
    /// wins, and the count of the others is returned.
    fn master_prices(&self) -> (Vec<(CString, json::Owned)>, usize) {
        let mut found: Vec<(CString, json::Owned)> = Vec::new();
        let mut places = HashMap::new();
        let mut clashes = 0;
        for line in self.parsed.lines.iter().filter(|l| l.kept()) {
            let Some(price) = line.price else { continue };
            let mut probe = json::Owned::empty_object();
            probe.edit().set_text(c"importFile", c"x");
            for field in [CODE, DESCRIPTION, SIZE] {
                probe
                    .edit()
                    .set_text(FIELD[field].key, &native(&line.text[field]))
            }
            let key = match (&line.action, self.prices_calculated(line)) {
                (_, Some(item)) => item.code.clone(),
                (Use::PriceOnly(_), None) => continue,
                _ => master_key(probe.view()).into_owned(),
            };
            if !price_code(&key) {
                continue;
            }
            if let Some(&at) = places.get(&key) {
                let first: &(CString, json::Owned) = &found[at];
                if first.1.view().num(c"unitCost") != price {
                    clashes += 1
                }
                continue;
            }
            let mut entry = json::Owned::empty_object();
            for field in [DESCRIPTION, UNIT, SUPPLIER, MANUFACTURER, SIZE, NOTES, ACCOUNTING] {
                if !line.text[field].is_empty() {
                    entry
                        .edit()
                        .set_text(FIELD[field].key, &native(&line.text[field]))
                }
            }
            entry.edit().set_number(c"unitCost", price);
            for (key, value) in [
                (c"labor", line.labor),
                (c"equipment", line.equipment),
                (c"markup", line.markup.filter(|_| !self.leave_out)),
            ] {
                if let Some(value) = value {
                    entry.edit().set_number(key, value)
                }
            }
            places.insert(key.clone(), found.len());
            found.push((key, entry));
        }
        (found, clashes)
    }
}

#[derive(Default)]
struct Changes {
    keep: Vec<bool>,
    removed: usize,
    add: Vec<json::Owned>,
    update: Vec<(usize, json::Owned)>,
    prices: Vec<(CString, json::Owned)>,
    /// Codes that stop being priced by an earlier import.
    unmatch: Vec<CString>,
    record: Option<json::Owned>,
}

impl Changes {
    fn apply(self, mut drawing: PlanEdit<'_>) {
        for (i, row) in self.update {
            drawing.field(ROWS).at(i as i32).replace_fields(row);
        }
        if self.keep.contains(&false) {
            drawing.field(ROWS).retain_slots(&self.keep)
        }
        for row in self.add {
            drawing.append_entity(ROWS, None).merge(row)
        }
        for code in self.unmatch {
            if drawing.view().field(c"costs").field(&code).has(c"priceMatch") {
                drawing.field(c"costs").field(&code).unset(c"priceMatch")
            }
        }
        for (code, entry) in self.prices {
            let mut costs = drawing.ensure_object(c"costs");
            costs.ensure_object(&code).merge(entry)
        }
        let Some(record) = self.record else { return };
        let name = record.view().text(c"name").to_owned();
        let mut list = drawing.ensure_array(SECTIONS);
        let old = list
            .view()
            .children()
            .position(|r| r.text(c"name") == name.as_c_str());
        if let Some(i) = old {
            list.at(i as i32)
                .replace(c"choices", record.view().field(c"choices").duplicate().unwrap_or_else(json::Owned::empty_object));
        } else {
            if list.view().count() >= MAX_SECTIONS {
                list.remove(0);
            }
            list.append_owned(record);
        }
    }
}

trait ReplaceFields {
    fn replace_fields(&mut self, source: json::Owned);
}
impl ReplaceFields for PlanEdit<'_> {
    /// Make this object equal to the source, field by field.
    fn replace_fields(&mut self, source: json::Owned) {
        let wanted: HashSet<CString> = source
            .view()
            .children()
            .filter_map(|v| v.key().map(CStr::to_owned))
            .collect();
        self.retain_fields(|key| wanted.contains(key));
        for value in source.view().children() {
            if let (Some(key), Some(copy)) = (value.key(), value.duplicate()) {
                self.replace(key, copy)
            }
        }
    }
}

// ----------------------------------------------------------- review dialog

struct Review {
    import: Import,
    shown: Vec<usize>,
    selected: Option<usize>,
    note: String,
    remap: bool,
    plan: json::Owned,
}

const FILTERS: [&[u16]; 7] = [
    wide_str!("All lines"),
    wide_str!("Ready"),
    wide_str!("Needs price"),
    wide_str!("Duplicates"),
    wide_str!("Already in drawing"),
    wide_str!("Warnings"),
    wide_str!("Skipped"),
];

impl Review {
    fn line(&self) -> Option<&Line> {
        self.import.parsed.lines.get(self.selected?)
    }

    fn passes(&self, line: &Line, filter: i32, category: Option<&str>, words: &[String]) -> bool {
        let import = &self.import;
        (match filter {
            1 => import.status(line) == "Ready",
            2 => line.unpriced(),
            3 => line.repeated,
            4 => import.overlaps(line),
            5 => !import.problems(line).is_empty(),
            6 => !line.kept(),
            _ => true,
        }) && category.is_none_or(|name| line.text[CATEGORY] == name)
            && words.iter().all(|word| {
                line.text
                    .iter()
                    .any(|text| text.to_lowercase().contains(word))
            })
    }

    fn categories(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for line in &self.import.parsed.lines {
            if !names.contains(&line.text[CATEGORY]) {
                names.push(line.text[CATEGORY].clone())
            }
        }
        names
    }

    fn combos(&self, w: DialogWindow<'_>) {
        let mut names = vec![wide("All categories")];
        names.extend(self.categories().iter().map(|name| wide(name)));
        w.combo(11, names.iter().map(Vec::as_slice), 0);
        let mut choices = vec![wide("Add as a new section")];
        for section in &self.import.sections {
            choices.push(wide(&format!(
                "Update '{}' ({} now in the plan)",
                section.name,
                plural(section.rows.len(), "line")
            )));
        }
        let index = self.import.target.map_or(0, |i| i as i32 + 1);
        w.combo(22, choices.iter().map(Vec::as_slice), index);
    }

    fn fill(&mut self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let filter = w.combo_index(10).unwrap_or(0);
        let names = self.categories();
        let category = w
            .combo_index(11)
            .and_then(|i| names.get(usize::try_from(i - 1).ok()?));
        let mut buffer = [0; 256];
        let query = String::from_utf16_lossy(w.read_child(12, &mut buffer).unwrap_or_default());
        let words: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
        let picked: HashSet<_> = self.picked(list).into_iter().collect();
        self.shown = (0..self.import.parsed.lines.len())
            .filter(|&i| {
                self.passes(
                    &self.import.parsed.lines[i],
                    filter,
                    category.map(String::as_str),
                    &words,
                )
            })
            .collect();
        let Some(redraw) = list.refill() else { return };
        for &i in &self.shown {
            let line = &self.import.parsed.lines[i];
            let number = |n: Option<f64>| n.map(|n| significant_text(n, 10)).unwrap_or_default();
            let rate = |n: Option<f64>| match n {
                Some(n) if (cents(n) - n).abs() > 1e-9 => format!("${}", significant_text(n, 8)),
                Some(n) => money(n),
                None => String::new(),
            };
            let total = if line.unpriced() && line.labor.is_none() && line.equipment.is_none() {
                String::new()
            } else {
                money(line.amounts(self.import.leave_out)[4])
            };
            let text = |f: usize| line.text[f].replace(['\r', '\n'], " ");
            let cells = [
                self.import.status(line).to_owned(),
                self.import.relation(line),
                text(CATEGORY),
                text(FLOOR),
                text(DESCRIPTION),
                text(SIZE),
                number(line.qty),
                number(line.extra),
                text(UNIT),
                rate(line.price),
                number(line.markup),
                rate(line.labor),
                rate(line.equipment),
                total,
                text(SUPPLIER),
                text(MANUFACTURER),
                text(CODE),
                text(ACCOUNTING),
                shorten(&text(NOTES), 250).0.to_owned(),
            ]
            .map(|s| wide(&s));
            let row = list.insert(std::array::from_fn::<&[u16], 19, _>(|c| &cells[c]), i as i64);
            if let Some(row) = row.filter(|_| picked.contains(&i)) {
                list.mark(row)
            }
        }
        std::mem::drop(redraw);
        if picked.is_empty() || !self.shown.iter().any(|i| picked.contains(i)) {
            if !self.shown.is_empty() {
                list.select(0)
            }
        }
        self.selected = self.picked(list).first().copied();
        self.details(w);
    }

    fn picked(&self, list: ReportList<'_>) -> Vec<usize> {
        list.selections()
            .take(self.shown.len())
            .filter_map(|row| self.shown.get(usize::try_from(row).ok()?).copied())
            .collect()
    }

    fn details(&self, w: DialogWindow<'_>) {
        let import = &self.import;
        let parsed = &import.parsed;
        let text = match self.line() {
            None => "Select a line to see its details.".to_owned(),
            Some(line) => {
                let problems = import.problems(line);
                let state = if import.overlaps(line) {
                    "HomeCraft already calculates this category from the drawing. Choose Use as, or decide for all lines when you import. ".to_owned()
                } else {
                    format!("{}. ", import.relation(line))
                };
                let state = if line.unpriced() && line.kept() {
                    format!("{state}No price in the file. ")
                } else {
                    state
                };
                if problems.is_empty() {
                    state
                } else {
                    format!("{state}{}.", problems.join(". "))
                }
            }
        };
        w.child_text(15, &wide(shorten(&text, 900).0));
        let any = self.line().is_some();
        for id in [16, 17, 18] {
            w.enable_child(id, any)
        }
        w.enable_child(22, import.destination != Destination::Master);
        w.enable_child(1, parsed.lines.iter().any(Line::kept));
        w.child_text(
            13,
            &wide(&format!(
                "{} of {}",
                self.shown.len(),
                plural(parsed.lines.len(), "line")
            )),
        );
        let count = |test: &dyn Fn(&Line) -> bool| parsed.lines.iter().filter(|l| test(l)).count();
        let mut summary = if self.note.is_empty() {
            format!(
                "HomeCraft total {}. {} without a price, {} already in the drawing, {} skipped.",
                money(import.total()),
                count(&|l| l.kept() && l.unpriced()),
                count(&|l| import.overlaps(l)),
                count(&|l| !l.kept()),
            )
        } else {
            self.note.clone()
        };
        summary.push_str(&format!(
            "\n{} headings, {} subtotals and {} total rows were left out.",
            parsed.headings, parsed.subtotals, parsed.totals
        ));
        if let Some(total) = parsed.file_total {
            summary.push_str(&format!(" File total {}.", money(total)))
        }
        if parsed.uneven > 0 {
            summary.push_str(&format!(
                " {} do not match their lines.",
                plural(parsed.uneven, "file subtotal")
            ))
        }
        w.child_text(23, &wide(&summary));
    }

    /// # Safety
    /// The live review dialog lends its window to this nested prompt.
    unsafe fn choose_use(&mut self, w: DialogWindow<'_>, picked: &[usize]) -> Outcome<()> {
        let rows = vec![
            ListChoice::new(
                c"Add as its own line",
                c"For items that are not in the drawing. The count is added to the estimate.",
                0,
                true,
            ),
            ListChoice::new(
                c"Replace a calculated line",
                c"Use the imported count and price instead of one line from the drawing.",
                1,
                !self.import.calculated.is_empty(),
            ),
            ListChoice::new(
                c"Replace all calculated lines in its category",
                c"Use the imported lines instead of HomeCraft's lines in this category.",
                2,
                true,
            ),
            ListChoice::new(
                c"Only update a calculated line's price",
                c"Keep the count from the drawing.",
                3,
                !self.import.calculated.is_empty() && picked.len() == 1,
            ),
            ListChoice::new(c"Skip", c"Leave it out of this import.", 4, true),
        ];
        let prompt = ChoicePrompt::new(
            wide_str!("Use Imported Lines"),
            rows,
            0,
            wide_str!("Choose"),
        );
        let kind = unsafe { prompt.show(w.handle) };
        let action = match kind {
            0 => Use::Add,
            2 => Use::ReplaceCategory,
            4 => Use::Skip,
            1 | 3 => {
                let line = &self.import.parsed.lines[picked[0]];
                let mut order: Vec<usize> = (0..self.import.calculated.len()).collect();
                order.sort_by_key(|&i| {
                    let item = &self.import.calculated[i];
                    let words = item.description.to_lowercase();
                    let shared = line.text[DESCRIPTION]
                        .to_lowercase()
                        .split_whitespace()
                        .filter(|word| words.contains(word))
                        .count();
                    (
                        !item.category.eq_ignore_ascii_case(&line.text[CATEGORY]),
                        item.unit != line.text[UNIT],
                        std::cmp::Reverse(shared),
                    )
                });
                let rows = order
                    .iter()
                    .map(|&i| {
                        let item = &self.import.calculated[i];
                        let hint = format!(
                            "{}: {} {} at {}",
                            item.category,
                            significant_text(item.qty, 8),
                            item.unit,
                            money(item.rates[0])
                        );
                        ListChoice::new(
                            &native(&item.description),
                            &native(&hint),
                            i as i32,
                            kind == 1 || item.unit == line.text[UNIT],
                        )
                    })
                    .collect();
                let prompt = ChoicePrompt::new(
                    wide_str!("Choose Calculated Line"),
                    rows,
                    0,
                    wide_str!("Choose"),
                );
                let index = unsafe { prompt.show(w.handle) };
                let Some(item) = usize::try_from(index)
                    .ok()
                    .and_then(|i| self.import.calculated.get(i))
                else {
                    return Ok(());
                };
                if kind == 1 {
                    Use::Replace(item.code.clone())
                } else if line.price.is_none() {
                    return Err("This line has no price. Edit it to add one first.");
                } else {
                    Use::PriceOnly(item.code.clone())
                }
            }
            _ => return Ok(()),
        };
        self.set_action(picked, action)
    }

    fn set_action(&mut self, picked: &[usize], action: Use) -> Outcome<()> {
        let mut missing = false;
        for &i in picked {
            let line = &mut self.import.parsed.lines[i];
            if action != Use::Skip && line.qty.is_none() {
                missing = true;
                continue;
            }
            line.action = action.clone();
            line.settled = true;
        }
        if missing {
            return Err("Lines without a count stay skipped. Edit the line to enter one.");
        }
        Ok(())
    }

    /// # Safety
    /// The live review dialog lends its window to this nested inspector.
    unsafe fn edit_line(&mut self, w: DialogWindow<'_>, index: usize) -> Outcome<()> {
        let line = &self.import.parsed.lines[index];
        let mut draft = json::Owned::empty_object();
        let mut fields = InspectorFields::default();
        let (item, costs, vendor) = (
            wide_str!("Item"),
            wide_str!("Costs"),
            wide_str!("Supplier"),
        );
        for (page, list) in [
            (&item[..], &[DESCRIPTION, CODE, SIZE, CATEGORY, SUBCATEGORY, FLOOR, LABEL_TEXT][..]),
            (&vendor[..], &[SUPPLIER, MANUFACTURER, ACCOUNTING, NOTES][..]),
        ] {
            for &f in list {
                if !line.text[f].is_empty() {
                    draft
                        .edit()
                        .set_text(FIELD[f].key, &native(&line.text[f]))
                }
                fields.add(page, FIELD[f].key, &wide(FIELD[f].name), LABEL);
            }
        }
        draft.edit().set_text(c"unit", &native(&line.text[UNIT]));
        fields.add(costs, c"unit", wide_str!("Pricing unit"), LABEL);
        for (key, label, value) in [
            (c"qty", &wide_str!("Count")[..], line.qty),
            (c"extra", &wide_str!("Extra")[..], line.extra),
            (c"unitCost", &wide_str!("Price per pricing unit")[..], line.price),
            (c"markup", &wide_str!("Markup (%)")[..], line.markup),
            (c"labor", &wide_str!("Labor per pricing unit")[..], line.labor),
            (c"equipment", &wide_str!("Equipment per pricing unit")[..], line.equipment),
        ] {
            if let Some(value) = value {
                draft.edit().set_number(key, value)
            }
            let (low, high) = if key == c"markup" {
                (-100., 1000.)
            } else {
                (-MAX_AMOUNT, MAX_AMOUNT)
            };
            fields.add(costs, key, label, REAL_VALUE).range(0., low, high);
        }
        let dialog = Inspector {
            owner: w.handle,
            ..Default::default()
        };
        if !unsafe { fields.edit_using(wide_str!("Edit Imported Line"), &mut draft, dialog) } {
            return Ok(());
        }
        let edited = draft.view();
        let line = &mut self.import.parsed.lines[index];
        for f in 0..TEXTS {
            if f != ID {
                line.text[f] = shorten(plain(edited.text(FIELD[f].key)).trim(), FIELD[f].limit)
                    .0
                    .to_owned()
            }
        }
        if line.text[CATEGORY].is_empty() {
            line.text[CATEGORY] = "General".into()
        }
        line.text[CATEGORY] = canonical_category(&line.text[CATEGORY]);
        line.text[UNIT] = match unit_name(&line.text[UNIT]) {
            unit if unit.is_empty() => "ea".into(),
            unit => unit,
        };
        let number = |key: &CStr| edited.has(key).then(|| edited.num(key)).filter(|n| n.is_finite());
        let had_count = line.qty.is_some();
        line.qty = number(c"qty");
        line.extra = number(c"extra");
        line.price = number(c"unitCost");
        line.markup = number(c"markup");
        line.labor = number(c"labor");
        line.equipment = number(c"equipment");
        line.total = None;
        if !line.repeated {
            line.problems.clear()
        }
        if !had_count && line.qty.is_some() {
            line.action = Use::Add
        }
        Ok(())
    }

    /// Settle every line that overlaps the drawing before importing.
    ///
    /// # Safety
    /// The live review dialog lends its window to this nested prompt.
    unsafe fn settle(&mut self, w: DialogWindow<'_>) -> bool {
        let open: Vec<usize> = (0..self.import.parsed.lines.len())
            .filter(|&i| self.import.overlaps(&self.import.parsed.lines[i]))
            .collect();
        if open.is_empty() {
            return true;
        }
        let mut names: Vec<&str> = Vec::new();
        for &i in &open {
            let name = self.import.parsed.lines[i].text[CATEGORY].as_str();
            if !names.contains(&name) {
                names.push(name)
            }
        }
        let names = names.join(", ");
        let choices = vec![
            ListChoice::new(
                c"Use the imported lines",
                &native(&format!("Leave out HomeCraft's own lines for {names}.")),
                0,
                true,
            ),
            ListChoice::new(
                c"Use the lines from the drawing",
                &native(&format!("Skip {} from the file.", plural(open.len(), "line"))),
                1,
                true,
            ),
            ListChoice::new(
                c"Keep both",
                c"Add the imported counts on top. Only for items that are not in the drawing.",
                2,
                true,
            ),
        ];
        let prompt = ChoicePrompt::new(
            wide_str!("Lines Already in the Drawing"),
            choices,
            0,
            wide_str!("Continue"),
        );
        let action = match unsafe { prompt.show(w.handle) } {
            0 => Use::ReplaceCategory,
            1 => Use::Skip,
            2 => Use::Add,
            _ => return false,
        };
        self.set_action(&open, action).is_ok()
    }

    unsafe fn dispatch(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        let Some(list) = (unsafe { ReportList::attach(w, 14) }) else {
            return 0;
        };
        if msg == 272 {
            w.combo(10, FILTERS, 0);
            w.combo(
                20,
                [
                    wide_str!("This plan's estimate") as &[u16],
                    wide_str!("Master List prices"),
                    wide_str!("Both"),
                ],
                match self.import.destination {
                    Destination::Plan => 0,
                    Destination::Master => 1,
                    Destination::Both => 2,
                },
            );
            w.combo(
                21,
                [
                    wide_str!("Add them to the totals") as &[u16],
                    wide_str!("Leave them out (count x price)"),
                ],
                i32::from(self.import.leave_out),
            );
            w.edit_limit(12, 200);
            self.combos(w);
            list.configure();
            list.fixed_columns(
                [
                    wide_str!("Status"),
                    wide_str!("Use"),
                    wide_str!("Category"),
                    wide_str!("Floor"),
                    wide_str!("Description"),
                    wide_str!("Size"),
                    wide_str!("Count"),
                    wide_str!("Extra"),
                    wide_str!("Units"),
                    wide_str!("Price"),
                    wide_str!("Markup %"),
                    wide_str!("Labor"),
                    wide_str!("Equipment"),
                    wide_str!("Total"),
                    wide_str!("Supplier"),
                    wide_str!("Manufacturer"),
                    wide_str!("Code"),
                    wide_str!("Accounting Code"),
                    wide_str!("Comment"),
                ],
                [
                    48, 84, 56, 52, 118, 66, 38, 32, 28, 42, 42, 36, 46, 46, 60, 64, 56, 96, 120,
                ],
                &[6, 7, 9, 10, 11, 12, 13],
            );
            self.fill(w, list);
            return 1;
        }
        let mut result = Ok(());
        let mut command = 0;
        if msg == 78 {
            match unsafe { list.event(wp, lp) } {
                Some(ReportEvent::Changed) => {
                    self.selected = list
                        .selected()
                        .and_then(|row| self.shown.get(row as usize).copied());
                    self.details(w);
                    return 1;
                }
                Some(ReportEvent::Click { twice: true, .. } | ReportEvent::Return) => command = 16,
                _ => return 0,
            }
        } else if msg != 273 {
            return 0;
        }
        let picked = self.picked(list);
        let choose = |id: i32| w.combo_index(id).unwrap_or(0);
        match (command.max((wp & 65535) as i32 * i32::from(msg == 273)), wp >> 16) {
            (1, _) => {
                if self.import.destination == Destination::Master || unsafe { self.settle(w) } {
                    w.end(true);
                    return 1;
                }
            }
            (2, _) => {
                w.end(false);
                return 1;
            }
            (10 | 11, 1) | (12, 768) => (),
            (16, _) => {
                let Some(&index) = picked.first() else { return 1 };
                let before = self.categories();
                result = unsafe { self.edit_line(w, index) };
                if before != self.categories() {
                    self.combos(w)
                }
            }
            (17, 0) if !picked.is_empty() => result = unsafe { self.choose_use(w, &picked) },
            (18, 0) if !picked.is_empty() => {
                let skipped: Vec<_> = picked
                    .iter()
                    .copied()
                    .filter(|&i| !self.import.parsed.lines[i].kept())
                    .collect();
                if skipped.is_empty() {
                    result = self.set_action(&picked, Use::Skip)
                } else {
                    result = self.set_action(&skipped, Use::Add);
                    for i in skipped {
                        // Bringing a line back asks again how it relates.
                        let line = &mut self.import.parsed.lines[i];
                        line.repeated = false;
                        line.settled = false;
                    }
                }
            }
            (19, 0) => {
                self.remap = true;
                w.end(true);
                return 1;
            }
            (20, 1) => {
                self.import.destination = match choose(20) {
                    1 => Destination::Master,
                    2 => Destination::Both,
                    _ => Destination::Plan,
                }
            }
            (21, 1) => self.import.leave_out = choose(21) == 1,
            (22, 1) => {
                self.import.target = usize::try_from(choose(22) - 1).ok();
                self.import.link(self.plan.view());
            }
            _ => return 0,
        }
        if !w.is_live() {
            return 1;
        }
        self.note = result.err().unwrap_or_default().to_owned();
        self.fill(w, list);
        1
    }
}

/// # Safety
/// Run on the editor thread. The fields and draft belong to this call.
unsafe fn match_columns(
    owner: *mut c_void,
    rows: &[Row],
    mut columns: Columns,
) -> Option<Columns> {
    let sample = |i: usize| {
        let head = columns
            .first
            .checked_sub(1)
            .and_then(|r| rows.get(r)?.get(i))
            .map_or("", |c| c.text.as_str());
        let value = rows
            .iter()
            .skip(columns.first)
            .filter_map(|r| r.get(i))
            .map(|c| c.text.as_str())
            .find(|t| !t.is_empty())
            .unwrap_or("");
        let head = shorten(head, 40).0;
        let value = shorten(value, 40).0;
        match (head.is_empty(), value.is_empty()) {
            (false, false) => format!("{}: {head} ({value})", i + 1),
            (true, true) => format!("Column {}", i + 1),
            _ => format!("{}: {head}{value}", i + 1),
        }
    };
    let mut choices = json::Owned::empty_array();
    choices
        .edit()
        .append_owned(named_choice(c"", c"Not in this file"));
    let width = rows.iter().take(200).map(Vec::len).max().unwrap_or(0);
    for i in 0..width.min(MAX_COLUMNS) {
        choices.edit().append_owned(named_choice(
            &native(&(i + 1).to_string()),
            &native(&sample(i).replace(['\r', '\n'], " ")),
        ));
    }
    let choices = InspectorChoices::new(choices);
    let mut draft = json::Owned::empty_object();
    let mut fields = InspectorFields::default();
    for (page, list) in [
        (
            &wide_str!("Item")[..],
            &[DESCRIPTION, COUNT, UNIT, PRICE, CODE, SIZE, ID, CATEGORY][..],
        ),
        (
            &wide_str!("Costs")[..],
            &[EXTRA, MARKUP, LABOR, EQUIPMENT, TOTAL][..],
        ),
        (
            &wide_str!("Details")[..],
            &[SUBCATEGORY, FLOOR, SUPPLIER, MANUFACTURER, ACCOUNTING, LABEL_TEXT, NOTES][..],
        ),
    ] {
        for &f in list {
            let value = columns.at[f].map(|i| (i + 1).to_string()).unwrap_or_default();
            draft.edit().set_text(FIELD[f].key, &native(&value));
            fields
                .add(page, FIELD[f].key, &wide(FIELD[f].name), CHOICE)
                .shared_items(&choices);
        }
    }
    draft.edit().set_number(c"first", columns.first as f64 + 1.);
    fields
        .add(
            wide_str!("Details"),
            c"first",
            wide_str!("First row with materials"),
            INTEGER,
        )
        .range(1., 1., rows.len().max(1) as f64);
    loop {
        let dialog = Inspector {
            owner,
            ..Default::default()
        };
        if !unsafe { fields.edit_using(wide_str!("Match Columns"), &mut draft, dialog) } {
            return None;
        }
        for (f, field) in FIELD.iter().enumerate().take(LINE) {
            columns.at[f] = plain(draft.view().text(field.key))
                .parse::<usize>()
                .ok()
                .and_then(|i| i.checked_sub(1))
                .filter(|&i| i < width);
        }
        columns.first = (draft.view().num(c"first") as usize).saturating_sub(1);
        let mut seen = HashSet::new();
        let shared = columns.at.iter().flatten().any(|i| !seen.insert(*i));
        if columns.usable() && !shared {
            columns.width = columns.width.max(1);
            columns.clear = true;
            return Some(columns);
        }
        let message = if shared {
            wide_ptr!("Each column can only be used once.")
        } else {
            wide_ptr!("Choose the count column and the description or code column.")
        };
        unsafe { native_prompt(owner, message, TITLE.as_ptr().cast_mut(), 48) };
    }
}

/// The plan, the workspace and the shared prices behind one dialog.
pub(crate) struct Mark {
    drawing: PropertyMark,
    prices: u64,
}
impl Mark {
    /// # Safety
    /// Run on the editor thread with a live plan and preferences.
    pub(crate) unsafe fn capture() -> Option<Self> {
        Some(Self {
            drawing: unsafe { PropertyMark::capture() }?,
            prices: unsafe { Self::price_stamp() },
        })
    }
    unsafe fn price_stamp() -> u64 {
        unsafe { PlanRef::from_raw(app().prefs.get()) }
            .field(PRICE_BOOK)
            .stamp(0)
    }
    /// # Safety
    /// As for capture, after any dialog or message.
    pub(crate) unsafe fn current(&self) -> bool {
        unsafe { self.drawing.current() && Self::price_stamp() == self.prices }
    }
}

pub(crate) fn file_name(path: &DrawingPath) -> String {
    let name = String::from_utf16_lossy(path_leaf(path.units()));
    let name = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
    let name = shorten(name.trim(), 96).0;
    if name.is_empty() {
        "Materials".into()
    } else {
        name.to_owned()
    }
}

/// # Safety
/// Run on the editor thread. The owner is the main window or a live tab.
unsafe fn review(
    owner: *mut c_void,
    path: &DrawingPath,
    data: Vec<u8>,
    master: bool,
) -> Outcome<()> {
    let Some(mark) = (unsafe { Mark::capture() }) else {
        return Ok(());
    };
    let rows = read_rows(&decode(data)?)?;
    if rows.is_empty() {
        return Err("This file is empty.");
    }
    let mut columns = Columns::detect(&rows);
    let mut remap = !columns.clear;
    let mut destination = if master {
        Destination::Master
    } else {
        Destination::Plan
    };
    let calculated = unsafe { calculated_lines() };
    let mut calculated = Some(calculated);
    let mut leave_out = false;
    let import = loop {
        if remap {
            let Some(next) = (unsafe { match_columns(owner, &rows, columns.clone()) }) else {
                return Ok(());
            };
            columns = next;
        }
        if !unsafe { mark.current() } {
            return Ok(());
        }
        let parsed = sort_rows(&rows, &columns)?;
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let mut import = Import::new(
            file_name(path),
            parsed,
            drawing,
            calculated.take().unwrap_or_default(),
            destination,
        );
        import.leave_out = leave_out;
        let mut state = Review {
            import,
            shown: Vec::new(),
            selected: None,
            note: String::new(),
            remap: false,
            plan: drawing.duplicate().ok_or("Not enough memory.")?,
        };
        loop {
            let (answer, next) = unsafe { run_form(owner, 249, state, Review::dispatch) };
            state = next;
            if answer != 1 || !unsafe { mark.current() } {
                return Ok(());
            }
            if state.remap {
                break;
            }
            match unsafe { confirm(owner, &state.import) } {
                Ok(true) => break,
                Ok(false) => (),
                Err(message) => state.note = message.to_owned(),
            }
            if !unsafe { mark.current() } {
                return Ok(());
            }
        }
        if !state.remap {
            break state.import;
        }
        // Keep the calculated lines and settings for the new columns.
        destination = state.import.destination;
        leave_out = state.import.leave_out;
        calculated = Some(state.import.calculated);
        remap = true;
    };
    if !unsafe { mark.current() } {
        return Ok(());
    }
    unsafe { store(owner, &import) }
}

/// Say exactly what is about to change.
///
/// # Safety
/// The plan is live on the editor thread.
unsafe fn confirm(owner: *mut c_void, import: &Import) -> Outcome<bool> {
    let mut text = String::new();
    if import.destination != Destination::Master {
        let changes = import.plan_changes(unsafe { PlanRef::from_raw(plan()) })?;
        text.push_str(&format!(
            "Section '{}': add {}, update {}, remove {}.\n",
            import.section_name(),
            plural(changes.add.len(), "line"),
            changes.update.len(),
            changes.removed
        ));
        if !changes.prices.is_empty() {
            text.push_str(&format!(
                "Update {} in this plan.\n",
                plural(changes.prices.len(), "calculated price")
            ));
        }
    }
    if import.destination != Destination::Plan {
        let (prices, clashes) = import.master_prices();
        text.push_str(&format!(
            "Update {} in the Master List. These apply to every plan.\n",
            plural(prices.len(), "price")
        ));
        if clashes > 0 {
            text.push_str(&format!(
                "{} with a second price for the same item will not change it.\n",
                plural(clashes, "line")
            ));
        }
    }
    text.push_str("\nContinue?");
    Ok(unsafe {
        native_prompt(owner, wide(&text).as_mut_ptr(), TITLE.as_ptr().cast_mut(), 36)
    } == 6)
}

/// # Safety
/// The plan and preferences were just checked and stay live.
unsafe fn store(owner: *mut c_void, import: &Import) -> Outcome<()> {
    let changes = if import.destination == Destination::Master {
        None
    } else {
        Some(import.plan_changes(unsafe { PlanRef::from_raw(plan()) })?)
    };
    if import.destination != Destination::Plan {
        let (prices, _) = import.master_prices();
        if prices.is_empty() && changes.is_none() {
            return Err("None of these lines has a price for the Master List.");
        }
        let before = DrawingMark::capture();
        let mut book = unsafe { draft_prices() };
        let new = prices.iter().filter(|(k, _)| !book.view().has(k)).count();
        if book.view().count() as usize + new > MAX_COST_ROWS as usize {
            return Err("The Master List has a limit of 4,096 prices.");
        }
        for (key, entry) in prices {
            book.edit().ensure_object(&key).merge(entry)
        }
        if !unsafe { save_prices(owner, book) } || before != DrawingMark::capture() {
            return Ok(());
        }
    }
    let Some(changes) = changes else {
        return Ok(());
    };
    let before = unsafe { PlanRef::from_raw(plan()) }.stamp(0);
    changes.apply(unsafe { PlanEdit::from_raw(plan()) });
    if unsafe { PlanRef::from_raw(plan()) }.stamp(0) != before {
        app().action.set(fixed_text(c"Import priced materials"));
        unsafe { changed(true) }
    }
    unsafe { costs_command(ESTIMATE) };
    Ok(())
}

/// # Safety
/// Run on the editor thread with a live owner window.
pub(crate) unsafe fn review_file(owner: *mut c_void, path: &DrawingPath, data: &[u8], master: bool) {
    if let Err(message) = unsafe { review(owner, path, data.to_vec(), master) } {
        unsafe {
            native_prompt(
                owner,
                wide(message).as_mut_ptr(),
                TITLE.as_ptr().cast_mut(),
                48,
            )
        };
    }
}

/// # Safety
/// The plan was just checked and stays live.
unsafe fn remove_section(name: &str) {
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let keep: Vec<_> = drawing
        .view()
        .field(ROWS)
        .children()
        .map(|row| plain(row.text(c"importFile")) != name)
        .collect();
    drawing.field(ROWS).retain_slots(&keep);
    let keep: Vec<_> = drawing
        .view()
        .field(SECTIONS)
        .children()
        .map(|row| plain(row.text(c"name")) != name)
        .collect();
    drawing.field(SECTIONS).retain_slots(&keep);
    app().action.set(fixed_text(c"Remove imported materials"));
    unsafe { changed(true) }
}

pub(crate) unsafe fn show() {
    let owner = app().main.get();
    let Some(mark) = (unsafe { Mark::capture() }) else {
        return;
    };
    let earlier = sections(unsafe { PlanRef::from_raw(plan()) });
    if !earlier.is_empty() {
        let mut rows = vec![ListChoice::new(
            c"Choose a CSV file",
            c"Import a new list, or the same file again to update its lines.",
            0,
            true,
        )];
        for (i, section) in earlier.iter().enumerate() {
            rows.push(ListChoice::new(
                &native(&format!("Remove '{}'", section.name)),
                &native(&format!(
                    "Take its {} out of this plan. Calculated lines it replaced come back.",
                    plural(section.rows.len(), "line")
                )),
                i as i32 + 1,
                true,
            ));
        }
        let prompt = ChoicePrompt::new(TITLE, rows, 0, wide_str!("Continue"));
        let choice = unsafe { prompt.show(owner) };
        if choice < 0 || !unsafe { mark.current() } {
            return;
        }
        if let Some(section) = usize::try_from(choice - 1).ok().and_then(|i| earlier.get(i)) {
            unsafe {
                remove_section(&section.name);
                costs_command(ESTIMATE);
            }
            return;
        }
    }
    let Some(path) = (unsafe {
        choose_file(
            &[],
            false,
            "csv",
            "Materials lists (*.csv, *.txt, *.tsv)\0*.csv;*.txt;*.tsv\0",
        )
    }) else {
        return;
    };
    if !unsafe { mark.current() } {
        return;
    }
    match read_bounded_file(path.units(), PRICE_FILE_LIMIT) {
        Some(data) => unsafe { review_file(owner, &path, &data, false) },
        None => unsafe {
            notice(wide_ptr!("Could not read this file. Use a CSV file up to 4 MB."))
        },
    }
}

// ------------------------------------------------------------- full export

const FULL_HEADER: &str = "\u{feff}\"ID\",\"Category\",\"Sub Category\",\"Floor\",\"Supplier\",\"Manufacturer\",\"Code\",\"Size\",\"Description\",\"Count\",\"Extra\",\"Unit\",\"Price\",\"% Markup\",\"Labor\",\"Equipment\",\"Material Total\",\"Markup Total\",\"Labor Total\",\"Equipment Total\",\"Total Cost\",\"Comment\",\"Label\",\"Accounting Code\",\"Status\",\"HomeCraft Line\"\r\n";

/// The status of a line with a built-in price, which is not a quote.
const PLANNING: &str = "Planning allowance";

/// Every line with every column, in pricing units. The last column names
/// the line, so importing the file updates lines instead of adding them.
pub(crate) fn write_full(out: &mut impl Write, report: PlanRef<'_>) -> std::io::Result<()> {
    out.write_all(FULL_HEADER.as_bytes())?;
    let number = |out: &mut dyn Write, value: f64| {
        if !value.is_finite() {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        out.write_all(significant_text(value, 15).as_bytes())
    };
    for row in report.field(c"rows").children() {
        for key in [
            c"importId",
            c"category",
            c"subcategory",
            c"floor",
            c"supplier",
            c"manufacturer",
            c"code",
            c"size",
            c"description",
        ] {
            csv_text(out, shown_text(row, key))?;
            out.write_all(b",")?;
        }
        number(out, row.num(c"qty"))?;
        out.write_all(b",")?;
        number(out, row.num(c"extra"))?;
        out.write_all(b",")?;
        csv_text(out, row.text(c"unit"))?;
        out.write_all(b",")?;
        let missing = row.flag(c"missing");
        let others = row.is(c"source", BY_OTHERS);
        if !missing && !others {
            number(out, row.num(c"unitCost"))?;
        }
        for key in [c"markup", c"labor", c"equipment"] {
            out.write_all(b",")?;
            number(out, row.num(key))?;
        }
        for key in [
            c"material",
            c"markupAmount",
            c"laborAmount",
            c"equipmentAmount",
            c"subtotal",
        ] {
            if !row.num(key).is_finite() {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            write!(out, ",{:.2}", row.num(key))?;
        }
        for key in [c"notes", c"label", c"accounting"] {
            out.write_all(b",")?;
            csv_text(out, row.text(key))?;
        }
        let status = match (missing, others) {
            (true, _) => "Needs price",
            (_, true) => "By others",
            _ if planning_price(row) => PLANNING,
            _ => "",
        };
        write!(out, ",\"{status}\",")?;
        let line = if row.has(c"manualIndex") {
            bounded_label(&[c"row:", row.id()], 200)
        } else if row.has(c"reportIndex") {
            CString::default()
        } else {
            bounded_label(&[c"calc:", row.text(c"code")], 600)
        };
        csv_text(out, &line)?;
        out.write_all(b"\r\n")?;
    }
    for (caption, key) in [
        ("Materials", c"material"),
        ("Markup", c"markupAmount"),
        ("Labor", c"laborAmount"),
        ("Equipment", c"equipmentAmount"),
        ("Sales tax", c"tax"),
        ("Grand total", c"total"),
    ] {
        if !report.num(key).is_finite() {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        write!(
            out,
            ",,,,,,,,\"{caption}\",,,,,,,,,,,,{:.2},,,,,\r\n",
            report.num(key)
        )?;
    }
    Ok(())
}

// --------------------------------------------------------------- subtotals

struct Group {
    name: String,
    lines: usize,
    missing: usize,
    amounts: [f64; 5],
}

const GROUPINGS: [(&str, &CStr, &str); 4] = [
    ("Category", c"category", "No category"),
    ("Floor", c"floor", "No single floor"),
    ("Supplier", c"supplier", "No supplier"),
    ("Accounting code", c"accounting", "No accounting code"),
];

fn grouped(rows: PlanRef<'_>, by: usize) -> Vec<Group> {
    let (_, key, empty) = GROUPINGS[by];
    let mut groups: Vec<Group> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    for row in rows.children() {
        let name = plain(row.text(key));
        let name = if name.trim().is_empty() { empty.to_owned() } else { name };
        let at = *places.entry(name.to_lowercase()).or_insert_with(|| {
            groups.push(Group {
                name,
                lines: 0,
                missing: 0,
                amounts: [0.; 5],
            });
            groups.len() - 1
        });
        let group = &mut groups[at];
        group.lines += 1;
        group.missing += usize::from(row.flag(c"missing"));
        for (sum, key) in group.amounts.iter_mut().zip([
            c"material",
            c"markupAmount",
            c"laborAmount",
            c"equipmentAmount",
            c"subtotal",
        ]) {
            *sum = cents(*sum + row.num(key));
        }
    }
    groups.sort_by(|a, b| {
        let order = (a.name == empty).cmp(&(b.name == empty));
        order.then_with(|| {
            if by == 0 {
                cost_category_order(&native(&a.name), &native(&b.name))
            } else {
                a.name.to_lowercase().cmp(&b.name.to_lowercase())
            }
        })
    });
    groups
}

fn write_subtotals(out: &mut impl Write, report: PlanRef<'_>) -> std::io::Result<()> {
    out.write_all(b"\xef\xbb\xbfGroup by,Group,Lines,Missing prices,Material,Markup,Labor,Equipment,Subtotal\r\n")?;
    for (by, (title, ..)) in GROUPINGS.iter().enumerate() {
        for group in grouped(report.field(c"rows"), by) {
            csv_text(out, &native(title))?;
            out.write_all(b",")?;
            csv_text(out, &native(&group.name))?;
            write!(out, ",{},{}", group.lines, group.missing)?;
            for amount in group.amounts {
                if !amount.is_finite() {
                    return Err(std::io::ErrorKind::InvalidData.into());
                }
                write!(out, ",{amount:.2}")?
            }
            out.write_all(b"\r\n")?;
        }
    }
    for (caption, key) in [
        ("Subtotal", c"subtotal"),
        ("Tax on materials", c"tax"),
        ("Total", c"total"),
    ] {
        write!(out, "{caption},,,,,,,,{:.2}\r\n", report.num(key))?;
    }
    Ok(())
}

struct Subtotals {
    report: json::Owned,
    by: usize,
}

impl Subtotals {
    fn cells(group: &Group) -> [String; 7] {
        let [material, markup, labor, equipment, total] = group.amounts.map(money);
        [
            group.name.clone(),
            group.lines.to_string(),
            material,
            markup,
            labor,
            equipment,
            total,
        ]
    }

    fn fill(&self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let Some(redraw) = list.refill() else { return };
        for (i, group) in grouped(self.report.view().field(c"rows"), self.by)
            .iter()
            .enumerate()
        {
            let cells = Self::cells(group).map(|s| wide(&s));
            list.insert(std::array::from_fn::<&[u16], 7, _>(|c| &cells[c]), i as i64);
        }
        std::mem::drop(redraw);
        w.child_text(12, &wide(&self.summary()));
    }

    fn summary(&self) -> String {
        let data = self.report.view();
        let part = |key: &CStr| money(data.num(key));
        let missing = data.num(c"missing");
        let note = if missing > 0. {
            format!(" {missing:.0} lines have no price.")
        } else {
            String::new()
        };
        let hidden = if data.flag(c"costsHidden") {
            " Hidden cost columns are not in the totals."
        } else {
            ""
        };
        format!(
            "Materials {}  Markup {}  Labor {}  Equipment {}\nSubtotal {}  Tax on materials ({}%) {}  Total {}.{note}{hidden}",
            part(c"material"),
            part(c"markupAmount"),
            part(c"laborAmount"),
            part(c"equipmentAmount"),
            part(c"subtotal"),
            significant_text(data.num(c"taxRate"), 6),
            part(c"tax"),
            part(c"total"),
        )
    }

    unsafe fn dispatch(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, _lp: i64) -> i64 {
        if !w.is_live() || !matches!(msg, 272 | 273) {
            return 0;
        }
        let Some(list) = (unsafe { ReportList::attach(w, 11) }) else {
            return 0;
        };
        if msg == 272 {
            let names = GROUPINGS.map(|(name, ..)| wide(name));
            w.combo(10, names.iter().map(Vec::as_slice), 0);
            list.configure();
            list.fixed_columns(
                [
                    wide_str!("Group"),
                    wide_str!("Lines"),
                    wide_str!("Material"),
                    wide_str!("Markup"),
                    wide_str!("Labor"),
                    wide_str!("Equipment"),
                    wide_str!("Subtotal"),
                ],
                [138, 34, 56, 50, 50, 54, 58],
                &[1, 2, 3, 4, 5, 6],
            );
            self.fill(w, list);
            return 1;
        }
        match (wp & 65535, wp >> 16) {
            (1 | 2, _) => w.end(false),
            (10, 1) => {
                self.by = w.combo_index(10).unwrap_or(0).clamp(0, 3) as usize;
                self.fill(w, list)
            }
            (13, 0) => unsafe { self.export(w) },
            (14, 0) => unsafe { self.print(w) },
            _ => return 0,
        }
        1
    }

    /// # Safety
    /// The live dialog owns the file prompt.
    unsafe fn export(&self, w: DialogWindow<'_>) {
        let Some(path) =
            (unsafe { choose_file(&[], true, "csv", "CSV files (*.csv)\0*.csv\0") })
        else {
            return;
        };
        let saved = StagedFile::create(&path).is_some_and(|file| {
            file.write_with(|mut out| write_subtotals(&mut out, self.report.view()).is_ok())
        });
        if !saved && w.is_live() {
            unsafe {
                native_prompt(
                    w.handle,
                    wide_ptr!("Could not write the subtotals."),
                    wide_ptr!("Estimate Subtotals"),
                    48,
                )
            };
        }
    }

    /// # Safety
    /// The live dialog owns the print prompt.
    unsafe fn print(&self, w: DialogWindow<'_>) {
        let headers = [
            c"Group",
            c"Lines",
            c"Material",
            c"Markup",
            c"Labor",
            c"Equipment",
            c"Subtotal",
        ];
        let mut lines = json::Owned::empty_array();
        let mut push = |cells: [String; 7]| {
            let mut row = json::Owned::empty_array();
            for cell in cells {
                row.edit().append_owned(json::Owned::text(&native(&cell)));
            }
            lines.edit().append_owned(row);
        };
        for group in grouped(self.report.view().field(c"rows"), self.by) {
            push(Self::cells(&group))
        }
        for (name, key) in [
            ("Tax on materials", c"tax"),
            ("Total", c"total"),
        ] {
            let mut cells: [String; 7] = Default::default();
            cells[0] = name.into();
            cells[6] = money(self.report.view().num(key));
            push(cells)
        }
        let title = wide(&format!("Estimate Subtotals by {}", GROUPINGS[self.by].0));
        unsafe {
            print_rows(
                w.handle,
                wide_content(&title),
                &headers,
                lines.view(),
                PlanRef::empty(),
            )
        };
    }
}

/// The subtotals of the lines that the list shows now.
///
/// # Safety
/// The live materials tab owns the dialog. The report is copied first.
pub(crate) unsafe fn show_subtotals(owner: *mut c_void, report: PlanRef<'_>) {
    let Some(report) = report.duplicate() else {
        return;
    };
    unsafe { run_form(owner, 250, Subtotals { report, by: 0 }, Subtotals::dispatch) };
}

/// The saved rows that an import of this file would add to an empty plan.
#[cfg(test)]
pub(crate) fn sample_rows(data: Vec<u8>) -> Vec<json::Owned> {
    let rows = read_rows(&decode(data).unwrap()).unwrap();
    let parsed = sort_rows(&rows, &Columns::detect(&rows)).unwrap();
    let plan = json::Owned::empty_object();
    let import = Import::new("sample".into(), parsed, plan.view(), Vec::new(), Destination::Plan);
    import.plan_changes(plan.view()).unwrap_or_else(|e| panic!("{e}")).add
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up estimate in the common layout: headings in the ID column,
    /// unquoted thousands in the total, rates with units and a grand total.
    const SAMPLE: &str = "\u{feff}\"ID\",\"Sub Category\",\"Floor\",\"Supplier\",\"Manufacturer\",\"Code\",\"Size\",\"Description\",\"Count\",\"Extra\",\"Unit\",\"Price\",\"% Markup\",\"Labor\",\"Equipment\",\"Total Cost\",\"Comment\",\"Label\",\"Accounting Code\"\r\n\
\"Framing\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",,\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\"\r\n\
\"F1\",\"\",1,\"Yard\",\"\",\"\",\"2\"\" x 4\"\"\",\"#1 stud, \"\"dry\"\"\",1000,\"\",\"ft\",$1.25/ft,,,,$1,250.00,\"line one\nline two\",\"\",\"100 - Lumber\"\r\n\
\"F2\",\"\",\"Multiple Values\",\"\",\"Evaluation Error\",\"\",\"2\"\" x 6\"\"\",\"#1 stud, \"\"dry\"\"\",10,2,\"ft\",$2.00/ft,10.00%,0.50,0.25,$35.40,\"\",\"\",\"--N/A--\"\r\n\
\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",,\"\",\"\",\"\",\"\",$1,285.40,\"\",\"\",\"\"\r\n\
\"Doors\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",,\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\"\r\n\
\"D1\",\"\",0,\"\",\"\",\"DR-9\",\"\",\"=SUM door\",3,\"\",\"\",$199.99 each,15.00%,,,$599.97,\"\",\"\",\"200 - Doors\"\r\n\
\"D2\",\"\",2,\"\",\"\",\"\",\"\",\"Gate\",1,\"\",\"\",,,,,$0.00,\"\",\"\",\"200 - Doors\"\r\n\
\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",,\"\",\"\",\"\",\"\",$599.97,\"\",\"\",\"\"\r\n\
\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",,\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\"\r\n\
\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",,\"\",\"Total: \",\"\",\"\",$1,885.37,\"\",\"\",\"\"\r\n";

    fn parse(text: &str) -> Parsed {
        let rows = read_rows(text).unwrap();
        let columns = Columns::detect(&rows);
        assert!(columns.clear, "{columns:?}");
        sort_rows(&rows, &columns).unwrap()
    }
    fn tree(text: &str) -> json::Owned {
        json::Owned::from_bytes(text.as_bytes()).unwrap()
    }
    fn calc(code: &CStr, description: &str, category: &str, unit: &str, price: f64) -> Calculated {
        Calculated {
            code: code.to_owned(),
            shown: plain(code),
            description: description.into(),
            category: category.into(),
            unit: unit.into(),
            qty: 40.,
            rates: [price, 0., 0., 0.],
        }
    }
    fn import(text: &str, file: &str, plan: &json::Owned, calculated: Vec<Calculated>) -> Import {
        Import::new(file.into(), parse(text), plan.view(), calculated, Destination::Plan)
    }
    fn apply(import: &Import, plan: &mut json::Owned) {
        let changes = import.plan_changes(plan.view()).unwrap();
        changes.apply(plan.edit());
    }
    const PLAN: &str = r#"{"levels":[{"id":"B","name":"Cellar","kind":"basement"},{"id":"A","name":"Main","kind":"floor"},{"id":"C","name":"Upper","kind":"floor"}]}"#;

    #[test]
    fn a_full_list_separates_lines_from_headings_and_totals() {
        let parsed = parse(SAMPLE);
        assert_eq!(
            (parsed.lines.len(), parsed.headings, parsed.subtotals, parsed.totals, parsed.blanks),
            (4, 2, 2, 1, 1)
        );
        assert_eq!((parsed.uneven, parsed.mended), (0, 1));
        assert_eq!(parsed.file_total, Some(1885.37));
        let [f1, f2, d1, d2] = &parsed.lines[..] else { panic!() };
        assert_eq!((f1.qty, f1.price, f1.total), (Some(1000.), Some(1.25), Some(1250.)));
        assert_eq!(f1.text[SIZE], "2\" x 4\"");
        assert_eq!(f1.text[DESCRIPTION], "#1 stud, \"dry\"");
        assert_eq!(f1.text[NOTES], "line one\nline two");
        assert_eq!((&*f1.text[CATEGORY], &*f1.text[UNIT]), ("Framing", "lf"));
        assert_eq!((f2.extra, f2.markup, f2.labor), (Some(2.), Some(10.), Some(0.5)));
        assert!(f2.text[MANUFACTURER].is_empty() && f2.text[ACCOUNTING].is_empty());
        assert_eq!((&*d1.text[CATEGORY], &*d1.text[UNIT]), ("Doors", "ea"));
        assert!(d2.unpriced() && !d1.unpriced());
    }

    #[test]
    fn totals_follow_one_rule_and_name_files_that_differ() {
        let parsed = parse(SAMPLE);
        // 12 x 2.00 = 24.00, 10% = 2.40, 12 x 0.50 = 6.00, 12 x 0.25 = 3.00
        assert_eq!(parsed.lines[1].amounts(false), [24., 2.4, 6., 3., 35.4]);
        assert!(parsed.lines[1].total_problem(false).is_none());
        // 3 x 199.99 = 599.97 and 15% = 89.9955, so 90.00
        assert_eq!(parsed.lines[2].amounts(false), [599.97, 90., 0., 0., 689.97]);
        assert!(parsed.lines[2].total_problem(false).unwrap().contains("$599.97"));
        assert!(parsed.lines[2].total_problem(true).is_none());
        assert_eq!(cents(1.005), 1.01);
        assert_eq!(cents(-1.005), -1.01);
        assert_eq!(cents(0.1 + 0.2), 0.3);
        // A thousand cent-sized parts add up without drift.
        let mut report = tree(r#"{"rows":[]}"#);
        for _ in 0..1000 {
            let mut row = tree(r#"{"qty":1,"unitCost":0.1}"#);
            crate::estimate::price_row(&mut row.edit());
            report.edit().field(c"rows").append_owned(row);
        }
        crate::estimate::summarize(&mut report.edit(), 7.25);
        assert_eq!(report.view().num(c"subtotal"), 100.);
        assert_eq!(report.view().num(c"tax"), 7.25);
        assert_eq!(report.view().num(c"total"), 107.25);
    }

    #[test]
    fn numbers_read_currency_groups_signs_and_lengths() {
        for (text, value) in [
            ("$1,234.50", 1234.5), ("1.234,50 €", 1234.5), ("2,5", 2.5), ("1,234", 1234.),
            ("(12.25)", -12.25), ("-$3", -3.), ("$-3", -3.), ("15.00%", 15.), ("USD 1 000", 1000.),
            (".5", 0.5), ("1.5E+03", 1500.), ("1,234,567.00", 1234567.), ("+4", 4.),
        ] {
            assert_eq!(amount(text), Some(value), "{text}");
        }
        for text in ["", "abc", "1,23,4", "1.2.3", "nan", "inf", "1e999", "0x10", "--5", "$", "12-4", "=1+1"] {
            assert_eq!(amount(text), None, "{text}");
        }
        for (text, value, length, unit) in [
            ("11'-2 5/8\"", 11. + 2.625 / 12., true, ""), ("5'", 5., true, ""), ("-6'6\"", -6.5, true, ""),
            ("18\"", 1.5, true, ""), ("3 1/2", 3.5, false, ""), ("3-1/2", 3.5, false, ""), ("1/4", 0.25, false, ""),
            ("12 pcs", 12., false, "ea"), ("7\u{2032} 6\u{2033}", 7.5, true, ""),
        ] {
            let found = quantity(text).unwrap();
            assert!((found.value - value).abs() < 1e-12, "{text}");
            assert_eq!((found.length, &*found.unit), (length, unit), "{text}");
        }
        for text in ["1/0", "2x4", "'", "\"", "ft", "1'2'3"] {
            assert!(quantity(text).is_none(), "{text}");
        }
        assert_eq!(price("$1.58/sq ft"), Some((1.58, "sf".into())));
        assert_eq!(price("$149.99 each"), Some((149.99, "ea".into())));
        assert_eq!(price("4 per roll"), Some((4., "roll".into())));
        assert!(price("call us").is_none() && price("1/2").is_none());
    }

    #[test]
    fn other_encodings_separators_and_column_orders_give_the_same_lines() {
        let text = "Report for a client\n\nQty;Item;UOM;Unit Cost;Vendor;Amount\n2;\"Beam; long\";each;1.250,50;Café;\n";
        let check = |data: Vec<u8>| {
            let text = decode(data).unwrap();
            let parsed = parse(&text);
            assert_eq!(parsed.lines.len(), 1);
            let line = &parsed.lines[0];
            assert_eq!((line.qty, line.price), (Some(2.), Some(1250.5)));
            assert_eq!((&*line.text[DESCRIPTION], &*line.text[SUPPLIER]), ("Beam; long", "Café"));
            assert_eq!(line.text[CATEGORY], "General");
        };
        check(text.as_bytes().to_vec());
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut little = vec![0xff, 0xfe];
        little.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        check(little.clone());
        check(little[2..].to_vec());
        let mut big = vec![0xfe, 0xff];
        big.extend(units.iter().flat_map(|u| u.to_be_bytes()));
        check(big);
        check(text.chars().map(|c| c as u32 as u8).collect());
        let tabs = parse("Code\tCount\tPrice\nA\t1\t2\n");
        assert_eq!(tabs.lines[0].price, Some(2.));
    }

    #[test]
    fn unclear_headers_ask_for_a_match_and_hostile_files_fail_safely() {
        for text in ["1,2,3\n4,5,6\n", "Description,Price\nA,2\n", "Count,Count,Description\n1,2,A\n", "a"] {
            assert!(!Columns::detect(&read_rows(text).unwrap()).clear, "{text}");
        }
        assert!(read_rows("a,\"never ends").is_err());
        assert!(read_rows(&"x,".repeat(MAX_COLUMNS + 1)).is_err());
        assert!(read_rows(&"x\n".repeat(MAX_FILE_ROWS + 1)).is_err());
        assert!(read_rows(&"x".repeat(MAX_CELL + 1)).is_err());
        assert!(decode(vec![0xff, 0xfe, 0x41]).is_err());
        assert!(decode(b"a,b,c\0d".to_vec()).is_err());
        assert_eq!(read_rows("\"3\" x 4\",2\n").unwrap()[0][0].text, "3\" x 4");
        let rows = read_rows("Description,Count,Price\nTotal,5,\n").unwrap();
        assert!(sort_rows(&rows, &Columns::detect(&rows)).is_err());
        let many = format!("Description,Count\n{}", "A,1\n".repeat(MAX_LINES + 1));
        let rows = read_rows(&many).unwrap();
        let columns = Columns { at: { let mut at = [None; FIELDS]; at[DESCRIPTION] = Some(0); at[COUNT] = Some(1); at }, first: 1, width: 2, clear: true };
        assert!(sort_rows(&rows, &columns).is_err());
        let long = format!("Description,Count,Price\n{},nan,1e999\nB,-4,-2\n", "é".repeat(400));
        let parsed = parse(&long);
        assert!(parsed.lines[0].text[DESCRIPTION].len() <= 512);
        assert!(parsed.lines[0].qty.is_none() && parsed.lines[0].action == Use::Skip);
        assert!(parsed.lines[0].problems.len() >= 3);
        assert_eq!(parsed.lines[1].amounts(false)[4], 8.);
        assert!(!parsed.lines[1].problems.is_empty());
        // Names that contain "total" are still lines when they have a count.
        let parsed = parse("ID,Description,Count,Price,Total\nA1,Total Wrap,2,3,6\nTotal,,2,,6\nX,Total Tape,,,\n");
        assert_eq!((parsed.lines.len(), parsed.totals), (2, 1));
    }

    #[test]
    fn repeated_lines_are_skipped_once_and_can_be_kept() {
        let parsed = parse("Description,Count,Price\nNail,5,1\nNail,5,1\nNail,6,1\n");
        let state: Vec<_> = parsed.lines.iter().map(|l| (l.repeated, l.kept())).collect();
        assert_eq!(state, [(false, true), (true, false), (false, true)]);
    }

    #[test]
    fn imports_add_update_and_remove_without_counting_twice() {
        let mut plan = tree(PLAN);
        let mut first = import(SAMPLE, "Bid", &plan, Vec::new());
        assert_eq!(first.section_name(), "Bid");
        assert!(!first.parsed.lines.iter().any(|l| first.overlaps(l)));
        first.parsed.lines[3].action = Use::Skip;
        apply(&first, &mut plan);
        let rows = |plan: &json::Owned| plan.view().field(ROWS).count();
        assert_eq!(rows(&plan), 3);
        let line = plan.view().field(ROWS).at(0);
        assert!(line.is(c"levelId", c"A") && line.is(c"importFile", c"Bid") && line.is(c"importId", c"F1"));
        assert!(plan.view().field(ROWS).at(1).is(c"floorText", c"Multiple Values"));
        assert!(plan.view().field(ROWS).at(2).is(c"levelId", c"B"));
        let id = line.id().to_owned();
        // The same file changes nothing and remembers the skipped line.
        let stamp = plan.view().stamp(0);
        let again = import(SAMPLE, "bid", &plan, Vec::new());
        assert_eq!(again.parsed.lines[3].action, Use::Skip);
        apply(&again, &mut plan);
        assert_eq!(plan.view().stamp(0), stamp);
        // A blank price keeps the one typed in HomeCraft. New counts win.
        plan.edit().field(ROWS).at(0).set_number(c"unitCost", 9.);
        let next = SAMPLE
            .replace(",1000,\"\",\"ft\",$1.25/ft,,,,$1,250.00", ",1100,\"\",\"ft\",,,,,$0.00")
            .replace("\"F2\"", "\"F7\"");
        let next = import(&next, "Renamed", &plan, Vec::new());
        assert_eq!(next.section_name(), "Bid");
        apply(&next, &mut plan);
        assert_eq!(rows(&plan), 3);
        let line = plan.view().field(ROWS).at(0);
        assert!(line.id() == id.as_c_str() && line.num(c"qty") == 1100. && line.num(c"unitCost") == 9.);
        // A line that is gone from the file leaves the plan.
        let cut: String = SAMPLE.lines().filter(|l| !l.starts_with("\"D1\"")).map(|l| format!("{l}\n")).collect();
        apply(&import(&cut, "Bid", &plan, Vec::new()), &mut plan);
        assert_eq!(rows(&plan), 2);
        // A new section leaves the old one alone.
        let mut other = import(SAMPLE, "Bid", &plan, Vec::new());
        other.target = None;
        other.link(plan.view());
        assert_eq!(other.section_name(), "Bid 2");
        apply(&other, &mut plan);
        assert_eq!(rows(&plan), 6);
    }

    #[test]
    fn calculated_lines_need_an_explicit_relation() {
        let mut plan = tree(PLAN);
        let calculated = || {
            vec![
                calc(c"stud", "Stud wall", "Framing", "lf", 1.),
                calc(c"DR-9", "Door", "Doors", "ea", 100.),
                calc(c"gate", "gate", "Doors", "ea", 20.),
            ]
        };
        let mut import = import(SAMPLE, "Bid", &plan, calculated());
        let lines = &import.parsed.lines;
        assert!(import.overlaps(&lines[0]) && import.status(&lines[0]) == "In drawing");
        // The same code or name and unit stands in for that one line.
        assert_eq!(lines[2].action, Use::Replace(c"DR-9".into()));
        assert_eq!(lines[3].action, Use::Replace(c"gate".into()));
        import.parsed.lines[0].action = Use::PriceOnly(c"stud".into());
        import.parsed.lines[1].action = Use::ReplaceCategory;
        assert!(!import.parsed.lines.iter().any(|l| import.overlaps(l)));
        apply(&import, &mut plan);
        assert_eq!(plan.view().field(ROWS).count(), 3);
        let cost = plan.view().field(c"costs").field(c"stud");
        assert!(cost.num(c"unitCost") == 1.25 && cost.flag(c"priceMatch"));
        // Choices survive the next import, for lines with and without a row.
        let stamp = plan.view().stamp(0);
        let mut current = calculated();
        current[0].rates[0] = 1.25;
        let again = super::tests::import(SAMPLE, "Bid", &plan, current);
        let actions: Vec<_> = again.parsed.lines.iter().map(|l| l.action.clone()).collect();
        assert_eq!(actions[0], Use::PriceOnly(c"stud".into()));
        assert_eq!(actions[1], Use::ReplaceCategory);
        assert_eq!(actions[2], Use::Replace(c"DR-9".into()));
        apply(&again, &mut plan);
        assert_eq!(plan.view().stamp(0), stamp);
        // A different unit never sets a price.
        let mut wrong = super::tests::import(SAMPLE, "Bid", &tree(PLAN), calculated());
        wrong.parsed.lines[0].action = Use::PriceOnly(c"gate".into());
        assert!(wrong.prices_calculated(&wrong.parsed.lines[0]).is_none());
        assert_eq!(wrong.status(&wrong.parsed.lines[0]), "Warning");
    }

    #[test]
    fn master_prices_use_codes_or_sized_names() {
        let mut import = import(SAMPLE, "Bid", &tree(PLAN), Vec::new());
        let (prices, clashes) = import.master_prices();
        let keys: Vec<_> = prices.iter().map(|(k, _)| plain(k)).collect();
        assert_eq!(keys, ["desc:#1 stud, \"dry\" 2\" x 4\"", "desc:#1 stud, \"dry\" 2\" x 6\"", "DR-9"]);
        assert_eq!(clashes, 0);
        assert_eq!(prices[2].1.view().num(c"markup"), 15.);
        import.leave_out = true;
        assert!(!import.master_prices().0[2].1.view().has(c"markup"));
        import.parsed.lines[3].text[CODE] = "DR-9".into();
        import.parsed.lines[3].price = Some(1.);
        assert_eq!(import.master_prices().1, 1);
    }

    fn report(plan: &json::Owned) -> json::Owned {
        let mut data = tree(r#"{"rows":[]}"#);
        for (i, row) in plan.view().field(ROWS).children().enumerate() {
            let mut row = row.duplicate().unwrap();
            let mut edit = row.edit();
            edit.set_number(c"manualIndex", i as f64);
            let level = plan.view().field(c"levels").find_id(edit.view().text(c"levelId"));
            let name = if level.is_null() { edit.view().text(c"floorText") } else { level.text(c"name") }.to_owned();
            edit.set_text(c"floor", &name);
            if !edit.view().has(c"unitCost") {
                edit.set_flag(c"missing", true)
            }
            crate::estimate::price_row(&mut edit);
            data.edit().field(c"rows").append_owned(row);
        }
        crate::estimate::summarize(&mut data.edit(), 5.);
        data
    }

    #[test]
    fn the_full_export_hides_formulas_and_imports_as_an_update() {
        let mut plan = tree(PLAN);
        apply(&import(SAMPLE, "Bid", &plan, Vec::new()), &mut plan);
        plan.edit().field(ROWS).at(0).set_text(c"notes", c"'=already quoted");
        plan.edit().field(ROWS).at(1).set_text(c"supplier", c"@home, \"Ltd\"");
        plan.edit().field(ROWS).at(1).set_text(c"code", c"-12+3");
        let mut out = Vec::new();
        write_full(&mut out, report(&plan).view()).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("\"'=SUM door\"") && text.contains("\"'@home, \"\"Ltd\"\"\""));
        assert!(text.contains("\"''=already quoted\"") && text.contains("\"'-12+3\""));
        for row in read_rows_raw(&text) {
            assert!(!row.starts_with(['=', '+', '@']), "{row}");
        }
        let stamp = plan.view().stamp(0);
        let back = import(&text, "estimate", &plan, Vec::new());
        assert_eq!((back.parsed.lines.len(), back.parsed.totals), (4, 6));
        assert!(back.parsed.lines.iter().all(|l| l.total_problem(false).is_none()));
        apply(&back, &mut plan);
        // Zero amounts are written for blank cells, so compare the text.
        assert_eq!(plan.view().field(ROWS).count(), 4);
        for (line, row) in back.parsed.lines.iter().zip(plan.view().field(ROWS).children()) {
            assert_eq!(plain(row.id()), line.row_id);
        }
        assert!(plan.view().field(ROWS).at(0).is(c"notes", c"'=already quoted"));
        assert!(plan.view().field(ROWS).at(1).is(c"code", c"-12+3"));
        assert!(plan.view().field(ROWS).at(2).is(c"description", c"=SUM door"));
        assert!(!plan.view().field(ROWS).at(3).has(c"unitCost"));
        assert_ne!(stamp, 0);
        let mut second = Vec::new();
        write_full(&mut second, report(&plan).view()).unwrap();
        assert_eq!(String::from_utf8(second).unwrap(), text);
    }
    #[test]
    fn lines_by_others_leave_the_export_without_a_price() {
        let report = tree(r#"{"rows":[{"manualIndex":0,"id":"m","source":"By others","description":"Lamp","unit":"ea","qty":2,"unitCost":0}]}"#);
        let mut out = Vec::new();
        write_full(&mut out, report.view()).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("\"By others\""));
        let parsed = parse(&text);
        assert_eq!((parsed.lines.len(), parsed.lines[0].price), (1, None));
    }

    fn read_rows_raw(text: &str) -> Vec<String> {
        text.split(',').map(|s| s.trim_matches(['"', '\r', '\n']).to_owned()).collect()
    }

    #[test]
    fn calculated_lines_in_the_export_only_carry_prices_back() {
        let data = tree(r#"{"rows":[{"code":"stud","description":"Stud","category":"Framing","unit":"lf","qty":40,"unitCost":1}]}"#);
        let mut out = Vec::new();
        write_full(&mut out, data.view()).unwrap();
        let text = String::from_utf8(out).unwrap();
        let mut plan = tree(PLAN);
        let calculated = || vec![calc(c"stud", "Stud", "Framing", "lf", 1.)];
        apply(&import(&text, "x", &plan, calculated()), &mut plan);
        assert!(plan.view().field(ROWS).count() == 0 && plan.view().field(c"costs").count() == 0);
        let edited = text.replace(",40,0,\"lf\",1,", ",44,0,\"lf\",1.75,");
        assert_ne!(edited, text);
        let import = import(&edited, "x", &plan, calculated());
        assert!(import.problems(&import.parsed.lines[0]).iter().any(|p| p.contains("drawing has 40")));
        apply(&import, &mut plan);
        assert_eq!(plan.view().field(ROWS).count(), 0);
        assert_eq!(plan.view().field(c"costs").field(c"stud").num(c"unitCost"), 1.75);
    }

    #[test]
    fn subtotals_add_up_the_same_for_every_grouping() {
        let mut plan = tree(PLAN);
        apply(&import(SAMPLE, "Bid", &plan, Vec::new()), &mut plan);
        let data = report(&plan);
        // 1250.00 + 35.40 + 689.97, and 5% tax on 1250 + 24 + 599.97
        assert_eq!(data.view().num(c"subtotal"), 1975.37);
        assert_eq!(data.view().num(c"tax"), 93.7);
        assert_eq!(data.view().num(c"total"), 2069.07);
        for by in 0..GROUPINGS.len() {
            let groups = grouped(data.view().field(c"rows"), by);
            assert_eq!(groups.iter().map(|g| g.lines).sum::<usize>(), 4);
            assert_eq!(cents(groups.iter().map(|g| g.amounts[4]).sum()), 1975.37);
        }
        let account = grouped(data.view().field(c"rows"), 3);
        let names: Vec<_> = account.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["100 - Lumber", "200 - Doors", "No accounting code"]);
        assert_eq!(account[1].amounts, [599.97, 90., 0., 0., 689.97]);
        let mut out = Vec::new();
        write_subtotals(&mut out, data.view()).unwrap();
        assert!(String::from_utf8(out).unwrap().contains("\"Accounting code\",\"200 - Doors\",2,1,599.97,90.00,0.00,0.00,689.97"));
    }

    #[test]
    fn split_lines_add_up_to_the_whole_line_to_the_cent() {
        // 10 x 0.333 = 3.33 for the whole line.
        let mut sum = 0.;
        for (qty, before, amount) in [(3.335, 0., 1.11), (3.335, 3.335, 1.11), (3.33, 6.67, 1.11)] {
            let mut row = tree(&format!(r#"{{"qty":{qty},"beforeQty":{before},"unitCost":0.333}}"#));
            crate::estimate::price_row(&mut row.edit());
            assert_eq!(row.view().num(c"subtotal"), amount);
            sum += amount;
        }
        assert_eq!(cents(sum), 3.33);
        let parts = [1.5, 1.5, 1.5];
        let mut total = 0.;
        for (i, qty) in parts.iter().enumerate() {
            let before = 1.5 * i as f64;
            let mut row = tree(&format!(r#"{{"qty":{qty},"beforeQty":{before},"unitCost":0.01}}"#));
            crate::estimate::price_row(&mut row.edit());
            total += row.view().num(c"subtotal");
        }
        // Rounded alone the parts give 0.06. The whole line is 0.045, so 0.05.
        assert_eq!(cents(total), 0.05);
    }

    /// Opt in with HOMECRAFT_TEST_PROJECTS. Prints counts only.
    #[test]
    fn sample_material_list() {
        let Some(folder) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
            return;
        };
        let Ok(data) = std::fs::read(std::path::Path::new(&folder).join("material list.csv")) else {
            return;
        };
        let parsed = parse(&decode(data).unwrap());
        let count = |test: &dyn Fn(&Line) -> bool| parsed.lines.iter().filter(|l| test(l)).count();
        let differ = |leave_out: bool| count(&|l| l.total_problem(leave_out).is_some());
        println!(
            "sample: {} lines, {} headings, {} subtotals, {} totals, {} blank, {} priced, {} repeated, {} no count, {} joined, {} uneven, {} differ, {} differ without extra and markup",
            parsed.lines.len(), parsed.headings, parsed.subtotals, parsed.totals, parsed.blanks,
            count(&|l| !l.unpriced()), count(&|l| l.repeated), count(&|l| l.qty.is_none()),
            parsed.mended, parsed.uneven, differ(false), differ(true)
        );
        assert_eq!(parsed.lines.len(), 185);
        assert_eq!((parsed.headings, parsed.subtotals, parsed.totals), (19, 19, 1));
        assert_eq!((parsed.uneven, differ(true)), (0, 0));
        assert_eq!(count(&|l| l.qty.is_none()), 0);
        let ours: f64 = parsed.lines.iter().map(|l| l.amounts(true)[4]).sum();
        assert!((ours - parsed.file_total.unwrap()).abs() < 0.05);
    }
}
