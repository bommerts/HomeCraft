//! Tasks: markups that belong together. Groups are worked out from the
//! markups each time, so nothing is stored for a suggested group. A markup
//! holds a task number once its group was edited, and the file lists only
//! the titles and notes that somebody wrote.
use super::*;
use crate::pdf_read::Kind;
use std::collections::{BTreeMap, HashMap};

pub(super) const TITLE_LIMIT: usize = 120;
/// Pages with more markups than this use a simpler comparison.
const DETAILED: usize = 400;
/// Lines compared for one markup.
const PIECES: usize = 16;
/// Links kept for one markup on a crowded page.
const NEAREST: usize = 8;

// All distances are parts of the page size: the side of a square page
// with the same area.
const REACH: f64 = 0.022;
const ARROW_REACH: f64 = 0.05;
const TOUCHING: f64 = 0.001;
/// A chain of nearby markups stops growing at this length.
const SPREAD: f64 = 0.35;
/// A larger shape does not claim everything inside it.
const ROOM: f64 = 0.15;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Task {
    /// The stored task number, or the lowest markup number.
    pub(super) no: i64,
    pub(super) page: usize,
    /// Rows in the file's list of markups, in order of their numbers.
    pub(super) marks: Vec<i32>,
    /// Edited by hand, so new markups cannot change the group.
    pub(super) kept: bool,
}

// Grouping

struct Shape {
    lo: Point,
    hi: Point,
    pieces: Vec<[Point; 2]>,
    /// The inside counts as part of the shape.
    filled: bool,
    /// From each arrow head to a point ahead of it.
    aims: Vec<[Point; 2]>,
    /// The other end of each arrow, where its label is.
    tails: Vec<Point>,
    label: bool,
    color: u32,
    author: String,
    minute: Option<i64>,
}

/// Minutes on a scale that is only good for comparing two dates.
fn minute(date: &str) -> Option<i64> {
    let part = |r: std::ops::Range<usize>| date.get(r)?.parse::<i64>().ok();
    let day = (part(0..4)? * 12 + part(5..7)?) * 31 + part(8..10)?;
    let time = part(11..13).zip(part(14..16)).map_or(0, |(h, m)| h * 60 + m);
    Some(day * 1440 + time)
}

fn minus(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn from_piece(p: Point, [a, b]: [Point; 2]) -> f64 {
    let (d, e) = (minus(b, a), minus(p, a));
    let long = d[0] * d[0] + d[1] * d[1];
    let t = if long > 0. {
        ((e[0] * d[0] + e[1] * d[1]) / long).clamp(0., 1.)
    } else {
        0.
    };
    (e[0] - d[0] * t).hypot(e[1] - d[1] * t)
}

fn between(a: [Point; 2], b: [Point; 2]) -> f64 {
    let side = |[p, q]: [Point; 2], at: Point| {
        let (d, e) = (minus(q, p), minus(at, p));
        d[0] * e[1] - d[1] * e[0]
    };
    let crosses = |a: [Point; 2], b: [Point; 2]| side(a, b[0]) * side(a, b[1]) < 0.;
    if crosses(a, b) && crosses(b, a) {
        return 0.;
    }
    from_piece(a[0], b)
        .min(from_piece(a[1], b))
        .min(from_piece(b[0], a))
        .min(from_piece(b[1], a))
}

impl Shape {
    fn new(mark: &Markup, page: f64) -> Self {
        let [lo, hi] = mark_box(mark);
        let count: usize = mark.strokes.iter().map(Vec::len).sum();
        let step = count.div_ceil(PIECES).max(1);
        let mut pieces = vec![];
        for stroke in &mark.strokes {
            let Some(&last) = stroke.last() else { continue };
            let mut from = stroke[0];
            for &to in stroke.iter().step_by(step).skip(1).chain([&last]) {
                pieces.push([from, to]);
                from = to;
            }
        }
        if let Some([a, b]) = mark.area {
            let (c, d) = ([b[0], a[1]], [a[0], b[1]]);
            pieces.extend([[a, c], [c, b], [b, d], [d, a]]);
        }
        let step = pieces.len().div_ceil(PIECES * 2).max(1);
        let pieces: Vec<_> = pieces.into_iter().step_by(step).collect();
        let size = minus(hi, lo);
        let loops = |s: &Vec<Point>| {
            let ends = s.first().zip(s.last());
            let open = ends.map_or([1e9; 2], |(a, b)| minus(*a, *b));
            s.len() > 3 && open[0].hypot(open[1]) < 0.2 * size[0].hypot(size[1])
        };
        let closed = match mark.kind {
            Kind::Ink => mark.strokes.iter().any(loops),
            Kind::Line | Kind::PolyLine => false,
            _ => true,
        };
        let (mut aims, mut tails) = (vec![], vec![]);
        if let Some(stroke) = mark.strokes.first().filter(|s| s.len() > 1) {
            let last = stroke.len() - 1;
            let ends = [(mark.ends[0], 0, 1, last), (mark.ends[1], last, last - 1, 0)];
            for (_, tip, from, tail) in ends.into_iter().filter(|e| e.0 == 1) {
                let (tip, from) = (stroke[tip], stroke[from]);
                let d = minus(tip, from);
                let k = page * ARROW_REACH / d[0].hypot(d[1]).max(0.01);
                aims.push([tip, [tip[0] + d[0] * k, tip[1] + d[1] * k]]);
                tails.push(stroke[tail]);
            }
        }
        Self {
            lo,
            hi,
            pieces,
            filled: closed && size[0] * size[1] <= ROOM * page * page,
            aims,
            tails,
            label: !mark.text.is_empty(),
            color: mark.color,
            author: mark.author.clone(),
            minute: minute(&mark.date),
        }
    }

    fn holds(&self, p: Point) -> bool {
        self.filled && (0..2).all(|i| p[i] >= self.lo[i] && p[i] <= self.hi[i])
    }

    fn apart(&self, other: &Self) -> f64 {
        let gap = |i: usize| (self.lo[i] - other.hi[i]).max(other.lo[i] - self.hi[i]).max(0.);
        f64::hypot(gap(0), gap(1))
    }

    fn gap(&self, other: &Self, detailed: bool) -> f64 {
        if !detailed {
            return self.apart(other);
        }
        let inside = |a: &Self, b: &Self| b.pieces.iter().flatten().any(|p| a.holds(*p));
        if inside(self, other) || inside(other, self) {
            return 0.;
        }
        let mut best = f64::INFINITY;
        for a in &self.pieces {
            for b in &other.pieces {
                best = best.min(between(*a, *b));
                if best <= 0. {
                    return 0.;
                }
            }
        }
        best
    }

    /// How far this arrow is from what it points at, or from its label.
    fn aim(&self, other: &Self) -> f64 {
        let to = |line: [Point; 2]| {
            if line.iter().any(|p| other.holds(*p)) {
                // Straight ahead: up to the full length of the line.
                return from_piece(line[0], other.nearest_edge(line[0])) * REACH / ARROW_REACH;
            }
            let all = other.pieces.iter().map(|p| between(line, *p));
            all.fold(f64::INFINITY, f64::min)
        };
        let ahead = self.aims.iter().map(|a| to(*a));
        let labels = self.tails.iter().filter(|_| other.label).map(|t| to([*t; 2]));
        ahead.chain(labels).fold(f64::INFINITY, f64::min)
    }

    /// The point of the box nearest to `p`, as a line without length.
    fn nearest_edge(&self, p: Point) -> [Point; 2] {
        [[0, 1].map(|i| p[i].clamp(self.lo[i], self.hi[i])); 2]
    }

    /// The cost of putting two markups in one task, and whether they touch
    /// or are joined by an arrow. None if they are too far apart.
    fn link(&self, other: &Self, page: f64, detailed: bool) -> Option<(f64, bool)> {
        if self.apart(other) > page * ARROW_REACH * 2. {
            return None;
        }
        let gap = self.gap(other, detailed) / page;
        let mut cost = gap + TOUCHING;
        let mut joined = gap <= TOUCHING;
        if detailed {
            let aim = self.aim(other).min(other.aim(self)) / page;
            if aim <= REACH {
                cost = cost.min(aim * 0.5);
                joined = true;
            }
        }
        if self.color != other.color {
            cost *= 1.5;
        }
        if self.author != other.author {
            cost *= 2.;
        }
        if let (Some(a), Some(b)) = (self.minute, other.minute) {
            cost *= match (a - b).abs() {
                0..=2 => 0.7,
                3..=1440 => 1.,
                _ => 1.5,
            };
        }
        (cost <= REACH).then_some((cost, joined))
    }
}

/// The group of each shape: the lowest index in the same group.
fn group(shapes: &[Shape], page: f64, detailed: bool) -> Vec<usize> {
    let mut links: Vec<(i64, usize, usize, bool)> = vec![];
    for (i, shape) in shapes.iter().enumerate() {
        let start = links.len();
        for (j, other) in shapes.iter().enumerate().skip(i + 1) {
            if let Some((cost, joined)) = shape.link(other, page, detailed) {
                // Whole steps, so that rounding cannot change the order.
                links.push(((cost * 1e6) as i64, i, j, joined));
            }
        }
        if !detailed && links.len() - start > NEAREST {
            links[start..].sort_unstable();
            links.truncate(start + NEAREST);
        }
    }
    links.sort_unstable();
    let mut root: Vec<usize> = (0..shapes.len()).collect();
    let mut boxes: Vec<_> = shapes.iter().map(|s| (s.lo, s.hi)).collect();
    let long = |(lo, hi): (Point, Point)| (hi[0] - lo[0]).max(hi[1] - lo[1]);
    // One long markup may be in a task, but a chain cannot grow as long.
    let mut longest: Vec<f64> = boxes.iter().map(|b| long(*b)).collect();
    for (_, i, j, joined) in links {
        let find = |mut i: usize| {
            while root[i] != i {
                i = root[i];
            }
            i
        };
        let (a, b) = (find(i).min(find(j)), find(i).max(find(j)));
        if a == b {
            continue;
        }
        let ((p, q), (r, s)) = (boxes[a], boxes[b]);
        let both = (
            [p[0].min(r[0]), p[1].min(r[1])],
            [q[0].max(s[0]), q[1].max(s[1])],
        );
        let limit = (SPREAD * page).max(1.15 * longest[a].max(longest[b]));
        if joined || long(both) <= limit {
            root[b] = a;
            // Shorten the paths, to keep long chains fast.
            root[i] = a;
            root[j] = a;
            boxes[a] = both;
            longest[a] = longest[a].max(longest[b]);
        }
    }
    for i in 0..root.len() {
        root[i] = root[root[i]];
    }
    root
}

fn stored_number(row: PlanRef<'_>) -> Option<i64> {
    let n = row.num(c"task");
    (1. ..=1e9).contains(&n).then_some(n as i64)
}

/// All tasks of a PDF, by page and number. Every markup is in one task.
pub(super) fn tasks(file: PlanRef<'_>) -> Vec<Task> {
    struct Item {
        no: i64,
        index: i32,
    }
    let rows: Vec<_> = file.field(c"marks").children().collect();
    let mut kept: HashMap<(usize, i64), Vec<Item>> = HashMap::new();
    let mut loose: HashMap<usize, Vec<Item>> = HashMap::new();
    let mut counts: HashMap<usize, usize> = HashMap::new();
    for (i, row) in rows.iter().enumerate() {
        let page = page_index(*row);
        let item = Item {
            no: row.num(c"no").clamp(0., 1e9) as i64,
            index: i as i32,
        };
        *counts.entry(page).or_default() += 1;
        match stored_number(*row) {
            Some(no) => kept.entry((page, no)).or_default().push(item),
            None => loose.entry(page).or_default().push(item),
        }
    }
    let mut out = vec![];
    let mut add = |no: Option<i64>, page: usize, mut items: Vec<Item>| {
        items.sort_by_key(|item| (item.no, item.index));
        out.push(Task {
            no: no.unwrap_or(items[0].no),
            page,
            marks: items.iter().map(|item| item.index).collect(),
            kept: no.is_some(),
        });
    };
    for ((page, no), items) in kept {
        add(Some(no), page, items);
    }
    // More than a plan can hold means a damaged file. Do not group those.
    let fits = rows.len() <= TOTAL_MARKS;
    let sizes: Vec<_> = file.field(c"pages").children().map(page_size).collect();
    for (page, mut items) in loose {
        items.sort_by_key(|item| (item.no, item.index));
        let size = sizes.get(page).copied().flatten().unwrap_or([612., 792.]);
        let side = (size[0] * size[1]).sqrt();
        let (mut shapes, mut placed) = (vec![], vec![]);
        for item in items {
            match read_mark(rows[item.index as usize]).filter(|_| fits) {
                Some(mark) => {
                    shapes.push(Shape::new(&mark, side));
                    placed.push(item);
                }
                None => add(None, page, vec![item]),
            }
        }
        let roots = group(&shapes, side, counts[&page] <= DETAILED);
        let mut groups: BTreeMap<usize, Vec<Item>> = BTreeMap::new();
        for (root, item) in roots.into_iter().zip(placed) {
            groups.entry(root).or_default().push(item);
        }
        for items in groups.into_values() {
            add(None, page, items);
        }
    }
    out.sort_by_key(|task| (task.page, task.no, task.marks[0]));
    out
}

// Reading a task

fn list_words(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [only] => only.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn place_words(middle: Point, size: Point) -> &'static str {
    let third = |i: usize| ((middle[i] / size[i] * 3.).floor().clamp(0., 2.)) as usize;
    [
        ["near the upper left", "near the top", "near the upper right"],
        ["near the left side", "near the middle", "near the right side"],
        ["near the lower left", "near the bottom", "near the lower right"],
    ][third(1)][third(0)]
}

/// Say what was drawn and where. What it means is for the reader to see.
fn describe(marks: &[Markup], size: Point) -> String {
    const NAMES: [(&str, &str); 12] = [
        ("an ink stroke", "ink strokes"),
        ("an arrow", "arrows"),
        ("a line", "lines"),
        ("a rectangle", "rectangles"),
        ("a circle", "circles"),
        ("a polygon", "polygons"),
        ("a polyline", "polylines"),
        ("a highlight", "highlights"),
        ("a stamp", "stamps"),
        ("an empty note", "empty notes"),
        ("an empty text box", "empty text boxes"),
        ("a markup", "markups"),
    ];
    let mut counts = [0; NAMES.len()];
    for mark in marks {
        let arrow = mark.ends.contains(&1);
        let (name, count) = match mark.kind {
            Kind::Ink => (0, mark.strokes.len().max(1)),
            Kind::Line | Kind::PolyLine if arrow => (1, 1),
            Kind::Line => (2, 1),
            Kind::Square => (3, 1),
            Kind::Circle => (4, 1),
            Kind::Polygon => (5, 1),
            Kind::PolyLine => (6, 1),
            Kind::Highlight => (7, 1),
            Kind::Stamp => (8, 1),
            Kind::Note => (9, 1),
            Kind::Callout => (10, 1),
        };
        counts[name] += count;
    }
    if marks.is_empty() {
        return "A markup that cannot be drawn".into();
    }
    let parts: Vec<String> = counts
        .iter()
        .zip(NAMES)
        .filter(|(count, _)| **count > 0)
        .map(|(count, (one, many))| match count {
            1 => one.to_owned(),
            _ => format!("{count} {many}"),
        })
        .collect();
    let [lo, hi] = marks_box(marks.iter());
    let middle = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
    let mut words = format!("{} {}", list_words(&parts), place_words(middle, size));
    if let Some(first) = words.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    words
}

pub(super) fn marks_box<'a>(marks: impl Iterator<Item = &'a Markup>) -> [Point; 2] {
    let start = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
    marks.map(mark_box).fold(start, |[lo, hi], [a, b]| {
        [
            [lo[0].min(a[0]), lo[1].min(a[1])],
            [hi[0].max(b[0]), hi[1].max(b[1])],
        ]
    })
}

pub(super) fn shorten(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let cut: String = text.chars().take(limit.saturating_sub(3)).collect();
    format!("{}...", cut.trim_end())
}

impl Task {
    pub(super) fn rows<'a>(&self, file: PlanRef<'a>) -> Vec<PlanRef<'a>> {
        let marks = file.field(c"marks");
        self.marks.iter().map(|&m| marks.at(m)).collect()
    }

    fn record<'a>(&self, file: PlanRef<'a>) -> PlanRef<'a> {
        let list = file.field(c"tasks").children();
        let mut list = list.filter(|r| self.kept && r.num(c"no") == self.no as f64);
        list.next().unwrap_or(PlanRef::empty())
    }

    /// The reviewer's own words, or a description of what was drawn.
    pub(super) fn suggested_title(&self, file: PlanRef<'_>) -> String {
        let rows = self.rows(file);
        let texts: Vec<_> = rows
            .iter()
            .map(|r| string(r.text(c"text")))
            .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|t| !t.is_empty())
            .collect();
        if !texts.is_empty() {
            return shorten(&texts.join(" / "), TITLE_LIMIT);
        }
        let marks: Vec<_> = rows.iter().filter_map(|r| read_mark(*r)).collect();
        let size = page_size(file.field(c"pages").at(self.page as i32));
        describe(&marks, size.unwrap_or([612., 792.]))
    }

    pub(super) fn title(&self, file: PlanRef<'_>) -> String {
        let own = pdf_read::clean(&string(self.record(file).text(c"title")), TITLE_LIMIT);
        if own.is_empty() {
            self.suggested_title(file)
        } else {
            own
        }
    }

    /// The note for the whole task, stored apart from those of its markups.
    pub(super) fn shared_note(&self, file: PlanRef<'_>) -> String {
        pdf_read::clean(&string(self.record(file).text(c"note")), NOTE_LIMIT)
    }

    /// The shared note and the notes of all markups, each on its own line.
    pub(super) fn all_notes(&self, file: PlanRef<'_>) -> String {
        let mut notes = self.values(file, c"note");
        let shared = self.shared_note(file);
        if !shared.is_empty() && !notes.contains(&shared) {
            notes.insert(0, shared);
        }
        notes.join("\n")
    }

    /// A task with one markup shares the note of that markup. After a split
    /// it can have both.
    pub(super) fn note(&self, file: PlanRef<'_>) -> String {
        if self.marks.len() == 1 {
            self.all_notes(file)
        } else {
            self.shared_note(file)
        }
    }

    /// The status they all have, or None if they differ.
    pub(super) fn common_status(&self, file: PlanRef<'_>) -> Option<Status> {
        let rows = self.rows(file);
        let first = Status::read(*rows.first()?);
        rows.iter().all(|r| Status::read(*r) == first).then_some(first)
    }

    /// A task is finished once all of its markups are.
    pub(super) fn status(&self, file: PlanRef<'_>) -> Status {
        self.common_status(file).unwrap_or_else(|| {
            if self.rows(file).iter().all(|r| Status::read(*r).closed()) {
                Status::Done
            } else {
                Status::Progress
            }
        })
    }

    pub(super) fn gone(&self, file: PlanRef<'_>) -> bool {
        self.rows(file).iter().all(|r| r.flag(c"gone"))
    }

    /// The different values that the markups have for one field.
    pub(super) fn values(&self, file: PlanRef<'_>, key: &CStr) -> Vec<String> {
        let mut found: Vec<String> = vec![];
        for row in self.rows(file) {
            let value = string(row.text(key));
            if !value.is_empty() && !found.contains(&value) {
                found.push(value);
            }
        }
        found
    }

    pub(super) fn status_text(&self, file: PlanRef<'_>) -> String {
        let rows = self.rows(file);
        if let [only] = rows[..] {
            return super::status_text(only);
        }
        let mut line = self.status(file).label().to_owned();
        if self.common_status(file).is_none() {
            let done = rows.iter().filter(|r| Status::read(**r).closed()).count();
            line += &format!(" ({done} of {} finished)", rows.len());
        }
        if self.gone(file) {
            line += " (not in latest PDF)";
        } else if rows.iter().any(|r| r.flag(c"changed") || r.flag(c"gone")) {
            line += " (changed in latest PDF)";
        }
        line
    }
}

// Changing tasks

/// Hold these markups together under one number.
fn keep(file: &mut PlanEdit<'_>, marks: &[i32], no: i64) {
    for &mark in marks {
        file.field(c"marks").at(mark).set_number(c"task", no as f64);
    }
}

fn lowest_number(file: PlanRef<'_>, marks: &[i32]) -> i64 {
    let marks_list = file.field(c"marks");
    let numbers = marks.iter().map(|&m| marks_list.at(m).num(c"no").clamp(1., 1e9) as i64);
    numbers.min().unwrap_or(1)
}

/// Store a title and a note. Empty words store nothing.
fn write_record(file: &mut PlanEdit<'_>, no: i64, title: &str, note: &str) {
    let empty = title.is_empty() && note.is_empty();
    if empty && file.view().field(c"tasks").is_null() {
        return;
    }
    file.default_array(c"tasks");
    let mut list = file.field(c"tasks");
    list.retain_rows(|r| r.num(c"no") != no as f64);
    if !empty {
        let mut row = list.append_object();
        row.set_number(c"no", no as f64);
        for (key, value) in [(c"title", title), (c"note", note)] {
            if !value.is_empty() {
                row.set_text(key, &cstring(value));
            }
        }
    } else if list.view().count() == 0 {
        file.unset(c"tasks");
    }
}

/// Remove the words of tasks that have no markups left.
fn prune(file: &mut PlanEdit<'_>) {
    if file.view().field(c"tasks").is_null() {
        return;
    }
    let marks = file.view().field(c"marks");
    let used: HashSet<i64> = marks.children().filter_map(stored_number).collect();
    let mut list = file.field(c"tasks");
    list.retain_rows(|r| used.contains(&(r.num(c"no") as i64)));
    if list.view().count() == 0 {
        file.unset(c"tasks");
    }
}

/// Store what the user wrote for a task. None leaves it as it is.
pub(super) fn describe_task(
    file: &mut PlanEdit<'_>,
    task: &Task,
    title: Option<&str>,
    note: Option<&str>,
) {
    keep(file, &task.marks, task.no);
    let record = task.record(file.view());
    let mut words = [c"title", c"note"].map(|key| string(record.text(key)));
    if let Some(title) = title {
        words[0] = pdf_read::clean(title, TITLE_LIMIT);
        if words[0] == task.suggested_title(file.view()) {
            words[0].clear();
        }
    }
    if let Some(note) = note {
        words[1] = pdf_read::clean(note, NOTE_LIMIT);
        if let [only] = task.marks[..] {
            let note = std::mem::take(&mut words[1]);
            let mut mark = file.field(c"marks").into_at(only);
            // A text without a value cannot be saved.
            if note.is_empty() {
                mark.unset(c"note");
            } else {
                mark.set_text(c"note", &cstring(&note));
            }
        }
    }
    write_record(file, task.no, &words[0], &words[1]);
}

/// Join two tasks on one page. The first one keeps its title.
pub(super) fn merge(file: &mut PlanEdit<'_>, first: &Task, second: &Task) {
    let view = file.view();
    let records = [first, second].map(|t| t.record(view));
    let [titles, notes] = [c"title", c"note"].map(|key| records.map(|r| string(r.text(key))));
    let title = titles.into_iter().find(|t| !t.is_empty()).unwrap_or_default();
    let mut notes: Vec<_> = notes.into_iter().filter(|n| !n.is_empty()).collect();
    notes.dedup();
    let note = pdf_read::clean(&notes.join("\n"), NOTE_LIMIT);
    let no = first.no.min(second.no);
    keep(file, &first.marks, no);
    keep(file, &second.marks, no);
    write_record(file, no, &title, &note);
    prune(file);
}

/// Move some markups into a task of their own. The title and note stay
/// with the rest.
pub(super) fn split(file: &mut PlanEdit<'_>, task: &Task, leaving: &[i32]) {
    let (away, rest): (Vec<i32>, Vec<i32>) =
        task.marks.iter().partition(|m| leaving.contains(m));
    if away.is_empty() || rest.is_empty() {
        return;
    }
    let record = task.record(file.view());
    let [title, note] = [c"title", c"note"].map(|key| string(record.text(key)));
    for marks in [&away, &rest] {
        let no = lowest_number(file.view(), marks);
        keep(file, marks, no);
    }
    let no = lowest_number(file.view(), &rest);
    // The old number may now belong to the markups that left.
    write_record(file, task.no, "", "");
    write_record(file, no, &title, &note);
}

/// Forget the manual groups, titles and notes on one page.
pub(super) fn suggest_again(file: &mut PlanEdit<'_>, page: usize) {
    let mut marks = file.field(c"marks");
    for i in 0..marks.view().count() {
        let mut mark = marks.at(i);
        if page_index(mark.view()) == page {
            mark.unset(c"task");
        }
    }
    prune(file);
}

// Reading a newer PDF

/// The suggested groups before a newer PDF replaces the markups.
pub(super) struct Before(Vec<(i64, Vec<CString>)>);

/// Remember the groups. Those with a status, note or name are held.
pub(super) fn before_update(file: &mut PlanEdit<'_>) -> Before {
    let mut loose = vec![];
    for task in tasks(file.view()).into_iter().filter(|t| !t.kept) {
        let rows = task.rows(file.view());
        if rows.iter().any(|r| tracked(*r)) {
            keep(file, &task.marks, task.no);
        } else {
            loose.push((task.no, rows.iter().map(|r| r.id().to_owned()).collect()));
        }
    }
    Before(loose)
}

/// Markups in a task with a title or note stay on record when the reviewer
/// removes them, so that the words are not lost.
pub(super) fn described(file: PlanRef<'_>) -> HashSet<i64> {
    let records = file.field(c"tasks").children();
    records.map(|r| r.num(c"no") as i64).collect()
}

pub(super) fn in_described(row: PlanRef<'_>, described: &HashSet<i64>) -> bool {
    stored_number(row).is_some_and(|no| described.contains(&no))
}

/// New markups may join a group, but they must not break or join groups
/// that were there before. Hold only the groups where that would happen.
pub(super) fn after_update(file: &mut PlanEdit<'_>, before: Before) {
    let ids = file.view().field(c"marks").children();
    let rows: HashMap<CString, i32> =
        ids.enumerate().map(|(i, row)| (row.id().to_owned(), i as i32)).collect();
    let left = before.0.into_iter().map(|(no, ids)| {
        let marks: Vec<i32> = ids.iter().filter_map(|id| rows.get(id).copied()).collect();
        (no, marks)
    });
    let mut left: Vec<_> = left.filter(|(_, marks)| !marks.is_empty()).collect();
    // Holding a group can change what is suggested for the others. After a
    // few rounds, hold all that are left.
    for round in 0..4 {
        if left.is_empty() {
            break;
        }
        let mut place = HashMap::new();
        for (i, task) in tasks(file.view()).iter().enumerate() {
            place.extend(task.marks.iter().map(|&m| (m, i)));
        }
        let homes: Vec<HashSet<usize>> = left
            .iter()
            .map(|(_, marks)| marks.iter().filter_map(|m| place.get(m).copied()).collect())
            .collect();
        let mut guests: HashMap<usize, usize> = HashMap::new();
        for home in homes.iter().flatten() {
            *guests.entry(*home).or_default() += 1;
        }
        let same = |home: &HashSet<usize>| home.len() == 1 && home.iter().all(|h| guests[h] == 1);
        let mut homes = homes.iter();
        let count = left.len();
        left.retain(|(no, marks)| {
            let fine = homes.next().is_some_and(same) && round < 3;
            if !fine {
                keep(file, marks, *no);
            }
            fine
        });
        if left.len() == count {
            break;
        }
    }
    separate_pages(file);
    prune(file);
}

/// A task is on one page. If its markups moved apart, each part goes on
/// under its own number with the same title and note.
fn separate_pages(file: &mut PlanEdit<'_>) {
    let mut kept = tasks(file.view());
    kept.retain(|t| t.kept);
    let mut parts: HashMap<i64, usize> = HashMap::new();
    for task in &kept {
        *parts.entry(task.no).or_default() += 1;
    }
    kept.retain(|t| parts[&t.no] > 1);
    let words: Vec<_> = kept
        .iter()
        .map(|t| [c"title", c"note"].map(|key| string(t.record(file.view()).text(key))))
        .collect();
    for (task, [title, note]) in kept.iter().zip(words) {
        let no = lowest_number(file.view(), &task.marks);
        keep(file, &task.marks, no);
        write_record(file, no, &title, &note);
    }
}
