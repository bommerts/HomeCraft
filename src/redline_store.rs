//! Markups kept in the plan. The PDF itself is never stored, only its name,
//! size and a hash that recognizes the original. Everything read back from
//! a plan file is checked again, since those files can come from anywhere.
use super::*;
use crate::pdf_read::{clean, Document, Kind, Markup, Page, Point, Reply, MARK_POINTS};
use std::collections::HashMap;

pub(super) const FILE_COUNT: i32 = 32;
pub(super) const TOTAL_MARKS: usize = 4000;
const TOTAL_POINTS: usize = 120_000;
const TOTAL_TEXT: usize = 2 * 1024 * 1024;
/// Stored coordinates are whole multiples of 1/20 point.
const GRID: f64 = 20.;

pub(super) fn cstring(value: &str) -> CString {
    CString::new(value.replace('\0', "")).unwrap_or_default()
}
pub(super) fn string(value: &CStr) -> String {
    value.to_string_lossy().into_owned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    Open,
    Progress,
    Done,
    WontFix,
}

impl Status {
    pub(super) const ALL: [Status; 4] = [Self::Open, Self::Progress, Self::Done, Self::WontFix];
    pub(super) fn key(self) -> &'static CStr {
        [c"open", c"progress", c"done", c"wontfix"][self as usize]
    }
    pub(super) fn label(self) -> &'static str {
        ["Open", "In progress", "Done", "Won't fix"][self as usize]
    }
    pub(super) fn read(row: PlanRef<'_>) -> Self {
        let key = row.text(c"status");
        Self::ALL
            .into_iter()
            .find(|s| s.key() == key)
            .unwrap_or(Self::Open)
    }
    pub(super) fn closed(self) -> bool {
        matches!(self, Self::Done | Self::WontFix)
    }
}

// Packing

fn pack_strokes(strokes: &[Vec<Point>]) -> String {
    let mut out = String::new();
    for (i, stroke) in strokes.iter().enumerate() {
        for (k, p) in stroke.iter().enumerate() {
            if k > 0 {
                out.push(' ');
            } else if i > 0 {
                out.push(';');
            }
            let [x, y] = p.map(|n| (n * GRID).round() as i64);
            out += &format!("{x},{y}");
        }
    }
    out
}

fn unpack_strokes(text: &str) -> Vec<Vec<Point>> {
    let mut left = MARK_POINTS + 1000;
    let mut strokes = vec![];
    for part in text.split(';') {
        let mut stroke = vec![];
        for pair in part.split_ascii_whitespace() {
            let read = |s: &str| {
                let n = s.parse::<i32>().ok()?;
                Some(f64::from(n) / GRID)
            };
            let point = pair.split_once(',').and_then(|(x, y)| Some([read(x)?, read(y)?]));
            if let Some(point) = point {
                if left == 0 {
                    return strokes;
                }
                left -= 1;
                stroke.push(point);
            }
        }
        if !stroke.is_empty() {
            strokes.push(stroke);
        }
    }
    strokes
}

/// Identify an unnamed markup by its type, page and rounded position.
fn shape_hash(mark: &Markup) -> String {
    let points = mark.strokes.iter().flatten().chain(mark.area.iter().flatten());
    let start = crate::fnv64(14695981039346656037, mark.kind.key().bytes());
    let start = crate::fnv64(start, [mark.page as u64, mark.strokes.len() as u64]);
    let hash = points.fold(start, |h, p| {
        crate::fnv64(h, p.map(|n| n.round() as i64 as u64))
    });
    format!("{hash:016x}")
}

pub(super) fn file_hash(bytes: &[u8]) -> String {
    format!(
        "{:016x}",
        crate::fnv64(14695981039346656037, bytes.iter().copied())
    )
}

/// Replace what comes from the PDF. The tracking fields stay.
fn write_mark(mut row: PlanEdit<'_>, mark: &Markup) {
    for key in [
        c"nm", c"author", c"text", c"date", c"opacity", c"dashed", c"font", c"ends", c"area",
        c"path", c"replies", c"gone",
    ] {
        row.unset(key);
    }
    row.set_text(c"kind", &cstring(mark.kind.key()));
    row.set_number(c"page", mark.page as f64);
    row.set_text(c"shape", &cstring(&shape_hash(mark)));
    row.set_text(c"color", &cstring(&format!("#{:06x}", mark.color & 0xffffff)));
    row.set_number(c"width", mark.width);
    for (key, value) in [
        (c"nm", &mark.name),
        (c"author", &mark.author),
        (c"text", &mark.text),
        (c"date", &mark.date),
    ] {
        if !value.is_empty() {
            row.set_text(key, &cstring(value));
        }
    }
    if mark.opacity < 1. {
        row.set_number(c"opacity", mark.opacity);
    }
    if mark.dashed {
        row.set_flag(c"dashed", true);
    }
    if mark.kind == Kind::Callout {
        row.set_number(c"font", mark.font);
    }
    if mark.ends != [0; 2] {
        let ends = u32::from(mark.ends[0]) * 10 + u32::from(mark.ends[1]);
        row.set_number(c"ends", f64::from(ends));
    }
    if let Some([a, b]) = mark.area {
        let round = |n: f64| (n * GRID).round() / GRID;
        row.set_numbers(c"area", &[a[0], a[1], b[0], b[1]].map(round));
    }
    if !mark.strokes.is_empty() {
        row.set_text(c"path", &cstring(&pack_strokes(&mark.strokes)));
    }
    if !mark.replies.is_empty() {
        row.default_array(c"replies");
        let mut replies = row.field(c"replies");
        for reply in &mark.replies {
            let mut item = replies.append_object();
            item.set_text(c"author", &cstring(&reply.author));
            item.set_text(c"date", &cstring(&reply.date));
            item.set_text(c"text", &cstring(&reply.text));
        }
    }
}

/// None if a plan file holds something that cannot be drawn.
pub(super) fn read_mark(row: PlanRef<'_>) -> Option<Markup> {
    let limited = |key: &CStr, fallback: f64, lo: f64, hi: f64| {
        let n = row.number(key, fallback);
        if n.is_finite() {
            n.clamp(lo, hi)
        } else {
            fallback
        }
    };
    let area = row.field(c"area");
    let area = if area.kind() == ARRAY && area.count() == 4 {
        let n = [0, 1, 2, 3].map(|i| area.at(i).as_number(f64::NAN));
        if !n.iter().all(|n| n.abs() <= 1e7) {
            return None;
        }
        Some([[n[0], n[1]], [n[2], n[3]]])
    } else {
        None
    };
    let color = string(row.text(c"color"));
    let color = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0xe02020);
    let ends = limited(c"ends", 0., 0., 22.) as u8;
    let mark = Markup {
        page: limited(c"page", 0., 0., 1e6) as usize,
        kind: Kind::parse(row.text(c"kind").to_str().ok()?)?,
        name: string(row.text(c"nm")),
        author: string(row.text(c"author")),
        text: string(row.text(c"text")),
        date: string(row.text(c"date")),
        color: color & 0xffffff,
        width: limited(c"width", 1., 0., 10_000.),
        opacity: limited(c"opacity", 1., 0., 1.),
        dashed: row.flag(c"dashed"),
        font: limited(c"font", 10., 1., 40_000.),
        ends: [ends / 10, ends % 10],
        area,
        strokes: unpack_strokes(row.text(c"path").to_str().ok()?),
        replies: row
            .field(c"replies")
            .children()
            .take(50)
            .map(|r| Reply {
                author: string(r.text(c"author")),
                date: string(r.text(c"date")),
                text: string(r.text(c"text")),
            })
            .collect(),
    };
    (mark.area.is_some() || !mark.strokes.is_empty()).then_some(mark)
}

pub(super) fn page_size(page: PlanRef<'_>) -> Option<Point> {
    let size = [page.num(c"w"), page.num(c"h")];
    size.iter()
        .all(|n| (1. ..=1e7).contains(n))
        .then_some(size)
}

/// The corners of the box around a markup, in page points.
pub(super) fn mark_box(mark: &Markup) -> [Point; 2] {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in mark.strokes.iter().flatten().chain(mark.area.iter().flatten()) {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    [lo, hi]
}

// Import

#[derive(Default, Debug, Clone, PartialEq)]
pub(super) struct Imported {
    pub(super) file: CString,
    pub(super) added: usize,
    pub(super) updated: usize,
    pub(super) same: usize,
    pub(super) removed: usize,
    pub(super) new_file: bool,
}

pub(super) struct Source<'a> {
    pub(super) name: &'a str,
    pub(super) size: usize,
    pub(super) hash: String,
    pub(super) doc: &'a Document,
}

#[derive(Debug, PartialEq)]
pub(super) enum Match {
    New,
    /// The same bytes, or a newer save of the same markups.
    Update(i32),
    /// Only the file name agrees. Ask before replacing.
    SameName(i32),
}

/// Decide whether a PDF is already listed, perhaps as an older version.
pub(super) fn find_file(store: PlanRef<'_>, source: &Source<'_>) -> Match {
    let files = store.field(c"files");
    let hash = cstring(&source.hash);
    if let Some(i) = files.children().position(|f| f.is(c"hash", &hash)) {
        return Match::Update(i as i32);
    }
    let names: HashSet<&str> = source
        .doc
        .marks
        .iter()
        .map(|m| m.name.as_str())
        .filter(|n| !n.is_empty())
        .collect();
    let shapes: HashSet<String> = source.doc.marks.iter().map(shape_hash).collect();
    let mut best = (0, None);
    for (i, file) in files.children().enumerate() {
        let marks = file.field(c"marks");
        let shared = marks
            .children()
            .filter(|m| {
                let name = m.text(c"nm");
                if name.is_empty() {
                    shapes.contains(&string(m.text(c"shape")))
                } else {
                    names.contains(&*name.to_string_lossy())
                }
            })
            .count();
        let least = (marks.count() as usize).min(source.doc.marks.len());
        if shared * 2 >= least.max(1) && shared > best.0 {
            best = (shared, Some(i as i32));
        }
    }
    if let (_, Some(i)) = best {
        return Match::Update(i);
    }
    let same = files
        .children()
        .position(|f| string(f.text(c"name")).eq_ignore_ascii_case(source.name));
    same.map_or(Match::New, |i| Match::SameName(i as i32))
}

pub(super) fn tracked(row: PlanRef<'_>) -> bool {
    Status::read(row) != Status::Open
        || !row.text(c"note").is_empty()
        || !row.text(c"assignee").is_empty()
}

pub(super) fn within_limits(store: PlanRef<'_>) -> Result<(), &'static str> {
    let (mut marks, mut points, mut words) = (0, 0, 0);
    for row in store
        .field(c"files")
        .children()
        .flat_map(|f| f.field(c"marks").children())
    {
        marks += 1;
        points += row.text(c"path").to_bytes().iter().filter(|b| **b == b',').count();
        words += row.text(c"text").to_bytes().len();
        for reply in row.field(c"replies").children() {
            words += reply.text(c"text").to_bytes().len();
        }
    }
    for task in store
        .field(c"files")
        .children()
        .flat_map(|f| f.field(c"tasks").children())
    {
        words += task.text(c"title").to_bytes().len() + task.text(c"note").to_bytes().len();
    }
    if marks > TOTAL_MARKS || points > TOTAL_POINTS || words > TOTAL_TEXT {
        return Err("This plan can hold up to 4,000 markups with 120,000 points and 2 MB of comments. Remove a finished PDF from the list first.");
    }
    Ok(())
}

/// Add a file, or update one while keeping the status of each markup.
pub(super) fn import(
    mut store: PlanEdit<'_>,
    source: &Source<'_>,
    at: Option<i32>,
    today: &str,
) -> Result<Imported, &'static str> {
    store.default_array(c"files");
    let mut files = store.field(c"files");
    let mut result = Imported {
        new_file: at.is_none(),
        ..Imported::default()
    };
    let index = match at {
        Some(i) => i,
        None if files.view().count() >= FILE_COUNT => {
            return Err("This plan already lists 32 PDFs. Remove a finished PDF first.")
        }
        None => {
            let mut row = files.append_object();
            row.set_text(c"id", &entity_name(b'r'));
            files.view().count() - 1
        }
    };
    let mut file = files.at(index);
    result.file = file.view().id().to_owned();
    let groups = tasks::before_update(&mut file);
    let described = tasks::described(file.view());
    file.set_text(c"name", &cstring(&clean(source.name, 200)));
    file.set_number(c"size", source.size as f64);
    file.set_text(c"hash", &cstring(&source.hash));
    file.set_text(c"imported", &cstring(today));

    // A link stays only while the page keeps its size.
    file.default_array(c"pages");
    let mut old: Vec<_> = file.field(c"pages").take_rows();
    for (i, page) in source.doc.pages.iter().enumerate() {
        let mut row = json::Owned::empty_object();
        row.edit().set_number(c"w", page.w);
        row.edit().set_number(c"h", page.h);
        if !page.name.is_empty() {
            row.edit().set_text(c"name", &cstring(&page.name));
        }
        if let Some(before) = old.get_mut(i) {
            let size = page_size(before.view()).unwrap_or_default();
            if (size[0] - page.w).abs() < 1. && (size[1] - page.h).abs() < 1. {
                if let Some(link) = before.view().field(c"link").duplicate() {
                    row.edit().replace(c"link", link);
                }
            }
        }
        file.field(c"pages").append_owned(row);
    }

    file.default_array(c"marks");
    let mut next = 1. + file
        .view()
        .field(c"marks")
        .children()
        .map(|m| m.num(c"no"))
        .filter(|n| n.is_finite())
        .fold(0., f64::max);
    let mut marks: Vec<Option<json::Owned>> =
        file.field(c"marks").take_rows().into_iter().map(Some).collect();
    let mut names: HashMap<String, Vec<usize>> = HashMap::new();
    let mut shapes: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, mark) in marks.iter().enumerate().rev() {
        let row = mark.as_ref().unwrap().view();
        let name = string(row.text(c"nm"));
        if !name.is_empty() {
            names.entry(name).or_default().push(i);
        }
        shapes.entry(string(row.text(c"shape"))).or_default().push(i);
    }
    let take = |list: Option<&mut Vec<usize>>, marks: &[Option<json::Owned>]| {
        let list = list?;
        while let Some(i) = list.pop() {
            if marks[i].is_some() {
                return Some(i);
            }
        }
        None
    };
    // Settle exact names before unnamed shapes, so that a shape cannot
    // take a markup that is still in the file under its own name.
    let mut found: Vec<Option<json::Owned>> = source
        .doc
        .marks
        .iter()
        .map(|m| take(names.get_mut(&m.name), &marks).and_then(|i| marks[i].take()))
        .collect();
    for (slot, mark) in found.iter_mut().zip(&source.doc.marks) {
        if slot.is_none() {
            *slot = take(shapes.get_mut(&shape_hash(mark)), &marks).and_then(|i| marks[i].take());
        }
    }
    let mut rows = vec![];
    for (slot, mark) in found.into_iter().zip(&source.doc.marks) {
        let mut row = match slot {
            Some(mut row) => {
                let before = row.view().duplicate();
                write_mark(row.edit(), mark);
                let same = before.is_some_and(|b| {
                    [c"text", c"shape", c"page", c"path", c"area", c"replies"]
                        .iter()
                        .all(|k| b.view().field(k).same_value(row.view().field(k)))
                });
                if same {
                    result.same += 1;
                } else {
                    result.updated += 1;
                    // Somebody changed a comment that was already dealt with.
                    if Status::read(row.view()).closed() {
                        row.edit().set_flag(c"changed", true);
                    }
                }
                row
            }
            None => {
                let mut row = json::Owned::empty_object();
                row.edit().set_text(c"id", &entity_name(b'k'));
                row.edit().set_number(c"no", next);
                next += 1.;
                write_mark(row.edit(), mark);
                result.added += 1;
                row
            }
        };
        row.edit().unset(c"gone");
        rows.push(row);
    }
    // Keep the record of finished work even if the reviewer removed it.
    for mut row in marks.into_iter().flatten() {
        if !row.view().flag(c"gone") {
            result.removed += 1;
        }
        if tracked(row.view()) || tasks::in_described(row.view(), &described) {
            row.edit().set_flag(c"gone", true);
            rows.push(row);
        }
    }
    let mut list = file.field(c"marks");
    for row in rows {
        list.append_owned(row);
    }
    tasks::after_update(&mut file, groups);
    within_limits(store.view())?;
    Ok(result)
}

// Links

#[derive(Clone, Copy)]
pub(super) struct Place {
    pub(super) scale: f64,
    pub(super) turn: f64,
    pub(super) at: V,
}

impl Place {
    pub(super) fn apply(&self, p: Point) -> V {
        let (sin, cos) = self.turn.to_radians().sin_cos();
        let q = v(p[0] * self.scale, p[1] * self.scale);
        add(self.at, v(q.x * cos - q.y * sin, q.x * sin + q.y * cos))
    }

    /// The page fits the paper, centered if the shapes differ.
    pub(super) fn on_paper(size: Point, frame: &PaperFrame) -> Self {
        let scale = (frame.w / size[0]).min(frame.h / size[1]);
        Self {
            scale,
            turn: 0.,
            at: v(
                (frame.w - size[0] * scale) / 2.,
                (frame.h - size[1] * scale) / 2.,
            ),
        }
    }

    /// Two points on the page and the same two points on the plan.
    pub(super) fn from_points(page: [Point; 2], plan: [V; 2]) -> Result<Self, &'static str> {
        let e = [page[1][0] - page[0][0], page[1][1] - page[0][1]];
        let d = sub(plan[1], plan[0]);
        let (from, to) = (e[0].hypot(e[1]), length(d));
        if !(from >= 9.) || !(to >= 6.) {
            return Err("Pick two points that are farther apart.");
        }
        let scale = to / from;
        if !(0.002..=200.).contains(&scale) {
            return Err("These points give an unusual scale. Check that both pairs match.");
        }
        let mut turn = (d.y.atan2(d.x) - e[1].atan2(e[0])).to_degrees();
        turn = (turn + 540.).rem_euclid(360.) - 180.;
        // A small error in the clicks should not tilt the page.
        let square = (turn / 90.).round() * 90.;
        if (turn - square).abs() < 2. {
            turn = square;
        }
        let mut place = Self {
            scale,
            turn,
            at: v(0., 0.),
        };
        let middle = place.apply([
            (page[0][0] + page[1][0]) / 2.,
            (page[0][1] + page[1][1]) / 2.,
        ]);
        place.at = sub(mul(add(plan[0], plan[1]), 0.5), middle);
        Ok(place)
    }

    fn read(link: PlanRef<'_>) -> Option<Self> {
        let place = Self {
            scale: link.num(c"scale"),
            turn: link.num(c"turn"),
            at: v(link.num(c"x"), link.num(c"y")),
        };
        let fine = (0.0001..=10_000.).contains(&place.scale)
            && place.turn.abs() <= 360.
            && place.at.x.abs() <= 1e7
            && place.at.y.abs() <= 1e7;
        fine.then_some(place)
    }

    pub(super) fn write(&self, floor: &CStr) -> json::Owned {
        let mut link = json::Owned::empty_object();
        let mut edit = link.edit();
        edit.set_text(c"floor", floor);
        edit.set_number(c"scale", self.scale);
        edit.set_number(c"turn", self.turn);
        edit.set_number(c"x", self.at.x);
        edit.set_number(c"y", self.at.y);
        link
    }
}

#[derive(Clone)]
pub(super) enum Target {
    Sheet(CString),
    Floor(CString, Place),
}

/// A link to a sheet or floor that was deleted counts as no link.
pub(super) fn target(drawing: PlanRef<'_>, page: PlanRef<'_>) -> Option<Target> {
    let link = page.field(c"link");
    let (sheet, floor) = (link.text(c"sheet"), link.text(c"floor"));
    if !sheet.is_empty() {
        let sheets = drawing.property(c"layout.sheets");
        return (!sheets.find_id(sheet).is_null()).then(|| Target::Sheet(sheet.to_owned()));
    }
    if floor.is_empty() || drawing.field(c"levels").find_id(floor).is_null() {
        return None;
    }
    Some(Target::Floor(floor.to_owned(), Place::read(link)?))
}

pub(super) struct SheetInfo {
    pub(super) id: CString,
    pub(super) number: String,
    pub(super) name: String,
    pub(super) size: Point,
}

impl SheetInfo {
    pub(super) fn all(drawing: PlanRef<'_>) -> Vec<Self> {
        let layout = drawing.field(c"layout");
        layout
            .field(c"sheets")
            .children()
            .map(|sheet| {
                let frame = crate::layout::frame_of(layout, sheet);
                Self {
                    id: sheet.id().to_owned(),
                    number: string(sheet.text(c"number")),
                    name: string(sheet.text(c"name")),
                    size: [frame.w * 72., frame.h * 72.],
                }
            })
            .collect()
    }
    pub(super) fn label(&self) -> String {
        format!("{}  {}", self.number, self.name).trim().to_string()
    }
}

/// How well a page matches the paper: 2 for the same size, 1 for the same
/// shape at another size, otherwise 0.
fn fit(page: Point, sheet: Point) -> u8 {
    let ratio = |a: f64, b: f64| (a / b - 1.).abs();
    if ratio(page[0], sheet[0]) < 0.02 && ratio(page[1], sheet[1]) < 0.02 {
        2
    } else if ratio(page[0] / page[1], sheet[0] / sheet[1]) < 0.03 {
        1
    } else {
        0
    }
}

/// Lowercase words, without punctuation. "A-101" and "A 101" agree.
fn words(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        }
    }
    out
}

/// Suggest a sheet for each page. A sheet number or name in the page label
/// or bookmark comes first. Otherwise a complete set of the same length and
/// shape is taken in order.
pub(super) fn suggest(pages: &[(Point, String)], sheets: &[SheetInfo]) -> Vec<Option<usize>> {
    let mut result = vec![None; pages.len()];
    let mut used = vec![false; sheets.len()];
    for (slot, (size, name)) in result.iter_mut().zip(pages) {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let full = words(name);
        let first = words(name.split_whitespace().next().unwrap_or(""));
        let matches: Vec<_> = sheets
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                let (number, title) = (words(&s.number), words(&s.name));
                let named = !number.is_empty()
                    && number.bytes().any(|b| b.is_ascii_digit())
                    && (number == full || number == first && number.len() > 1)
                    || title.len() >= 4 && full.contains(&title);
                named && !used[*i] && fit(*size, s.size) > 0
            })
            .map(|(i, _)| i)
            .collect();
        if let [only] = matches[..] {
            used[only] = true;
            *slot = Some(only);
        }
    }
    if result.iter().all(Option::is_none)
        && !pages.is_empty()
        && pages.len() == sheets.len()
        && pages.iter().zip(sheets).all(|(p, s)| fit(p.0, s.size) > 0)
    {
        for (i, slot) in result.iter_mut().enumerate() {
            *slot = Some(i);
        }
    }
    result
}

pub(super) fn file_pages(file: PlanRef<'_>) -> Vec<(Point, String)> {
    file.field(c"pages")
        .children()
        .map(|p| {
            (
                page_size(p).unwrap_or([612., 792.]),
                string(p.text(c"name")),
            )
        })
        .collect()
}

// Drawing

/// GDI keeps the channels in the opposite order. Thin or finished marks
/// are mixed with white, since pens cannot be translucent.
fn ink(mark: &Markup, muted: bool) -> u32 {
    let strength = mark.opacity.clamp(0.25, 1.) * if muted { 0.4 } else { 1. };
    let part = |shift: u32| {
        let n = f64::from(mark.color >> shift & 255);
        (n * strength + 255. * (1. - strength)).round() as u32
    };
    part(16) | part(8) << 8 | part(0) << 16
}

pub(super) struct Style {
    pub(super) muted: bool,
    pub(super) focused: bool,
    pub(super) output: bool,
}

fn arrow(pen: &gdi::Stroke<'_>, tip: V, from: V, size: f64, open: bool, color: u32) {
    let d = sub(tip, from);
    if length(d) < 0.5 {
        return;
    }
    let back = mul(unit(d), -size);
    let side = mul(perp(back), 0.38);
    let (a, b) = (add(add(tip, back), side), sub(add(tip, back), side));
    if open {
        pen.polygon(&[dot(tip), dot(a), dot(b)], Some(color));
    } else {
        // Circles, squares and other line ends become one small mark.
        let h = v(size * 0.35, size * 0.35);
        pen.ellipse(dot(sub(tip, h)), dot(add(tip, h)), Some(color));
    }
}

fn dot(p: V) -> tagPOINT {
    let whole = |n: f64| {
        if n.is_finite() {
            n.round().clamp(-8e6, 8e6) as i32
        } else {
            0
        }
    };
    tagPOINT {
        x: whole(p.x),
        y: whole(p.y),
    }
}

/// Draw one markup. The map gives device positions, and density is the
/// number of device units in one page point.
pub(super) fn draw_mark(
    dc: &mut SavedDc,
    mark: &Markup,
    number: i32,
    map: &dyn Fn(Point) -> V,
    density: f64,
    style: &Style,
) {
    let color = ink(mark, style.muted);
    let width = (mark.width * density).round().clamp(1., 400.) as i32;
    let strokes: Vec<Vec<tagPOINT>> = mark
        .strokes
        .iter()
        .map(|s| s.iter().map(|p| dot(map(*p))).collect())
        .collect();
    let outline: Option<Vec<V>> = mark.area.map(|[a, b]| {
        if mark.kind == Kind::Circle {
            let middle = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
            let half = [(b[0] - a[0]) / 2., (b[1] - a[1]) / 2.];
            (0..=48)
                .map(|i| {
                    let t = f64::from(i) * std::f64::consts::TAU / 48.;
                    map([middle[0] + half[0] * t.cos(), middle[1] + half[1] * t.sin()])
                })
                .collect()
        } else {
            [a, [b[0], a[1]], b, [a[0], b[1]], a].map(map).to_vec()
        }
    });
    if mark.kind == Kind::Highlight && !style.output {
        let area = outline.iter().map(|o| o.iter().map(|p| dot(*p)).collect());
        for quad in strokes.iter().cloned().chain(area) {
            // Blending narrows the clip, so each area gets its own state.
            // SAFETY: the caller's device context stays live for this call.
            if let Some(mut layer) = unsafe { SavedDc::save(dc.dc()) } {
                layer.blend_polygon(&quad, color, 90);
            }
        }
    }
    let solid = if mark.dashed {
        gdi::Pen::dashed(false, color)
    } else {
        gdi::Pen::solid(width, color)
    };
    if let Some(pen) = solid {
        if let Some(mut pen) = dc.pen(&pen) {
            pen.transparent();
            for stroke in &strokes {
                if let [only] = stroke[..] {
                    pen.line(&[only, tagPOINT { x: only.x + 1, ..only }]);
                } else {
                    pen.line(stroke);
                }
            }
            if let Some(outline) = &outline {
                let outline: Vec<_> = outline.iter().map(|p| dot(*p)).collect();
                pen.line(&outline);
            }
        }
    }
    if mark.ends != [0; 2] {
        if let (Some(stroke), Some(pen)) = (mark.strokes.first(), gdi::Pen::solid(1, color)) {
            if let (Some(pen), true) = (dc.pen(&pen), stroke.len() > 1) {
                let size = ((mark.width * 4.).max(8.) * density).max(5.);
                let last = stroke.len() - 1;
                for (end, tip, from) in [(mark.ends[0], 0, 1), (mark.ends[1], last, last - 1)] {
                    if end > 0 {
                        let (tip, from) = (map(stroke[tip]), map(stroke[from]));
                        arrow(&pen, tip, from, size, end == 1, color);
                    }
                }
            }
        }
    }
    let corners = mark_box(mark);
    let corners = [
        corners[0],
        [corners[1][0], corners[0][1]],
        corners[1],
        [corners[0][0], corners[1][1]],
    ]
    .map(map);
    let edge = |pick: fn(f64, f64) -> f64, start: f64| {
        corners.iter().fold(v(start, start), |m, p| {
            v(pick(m.x, p.x), pick(m.y, p.y))
        })
    };
    let (lo, hi) = (edge(f64::min, f64::INFINITY), edge(f64::max, f64::NEG_INFINITY));
    if matches!(mark.kind, Kind::Callout | Kind::Stamp) {
        if let Some(outline) = &outline {
            let a = outline.iter().fold(outline[0], |m, p| v(m.x.min(p.x), m.y.min(p.y)));
            let b = outline.iter().fold(outline[0], |m, p| v(m.x.max(p.x), m.y.max(p.y)));
            let height = (mark.font * density).round();
            if (4. ..=2000.).contains(&height) {
                words_in(dc, a, b, height as i32, color, &mark.text);
            }
        }
    }
    // Number the markup, to find it again in the printed list.
    let height = if style.output {
        (9. * density).round() as i32
    } else {
        ui_px(12)
    };
    if number > 0 && height >= 4 {
        if let Some(font) = gdi::UiFont::new(-height, 0, 700, false, false, 0) {
            if let Some(mut run) = dc.font(&font) {
                run.style(color, 0, None);
                let label: Vec<u16> = number.to_string().encode_utf16().collect();
                run.draw(dot(v(lo.x, lo.y - f64::from(height) * 1.4)), &label);
            }
        }
    }
    if style.focused {
        highlight(dc, lo, hi);
    }
}

/// Draw the marker for what is selected around two corners.
pub(super) fn highlight(dc: &mut SavedDc, lo: V, hi: V) {
    let pad = v(f64::from(ui_px(7)), f64::from(ui_px(7)));
    let Some(pen) = gdi::Pen::solid(ui_px(3), 0x0a8cff) else {
        return;
    };
    let selected = dc.pen(&pen);
    if let Some(mut pen) = selected {
        pen.transparent();
        let (a, b) = (dot(sub(lo, pad)), dot(add(hi, pad)));
        pen.rectangle(
            tagRECT {
                left: a.x,
                top: a.y,
                right: b.x,
                bottom: b.y,
            },
            None,
        );
    }
}

fn words_in(dc: &SavedDc, a: V, b: V, height: i32, color: u32, words: &str) {
    let (a, b) = (dot(a), dot(b));
    let rect = tagRECT {
        left: a.x + height / 5,
        top: a.y,
        right: b.x,
        // Text programs measure lines differently. Leave room for one more.
        bottom: b.y + height * 2,
    };
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }
    let Some(font) = DrawingObject::ui_font(-height, 400, false, false, 0) else {
        return;
    };
    // SAFETY: the font outlives the saved state that selects it, and the
    // caller's device context stays live for this call.
    unsafe {
        if let Some(mut layer) = SavedDc::save(dc.dc()) {
            layer.transparent_font(font.raw());
            let words: Vec<u16> = words.encode_utf16().collect();
            layer.paragraph(rect, color, &words);
        }
    }
}
