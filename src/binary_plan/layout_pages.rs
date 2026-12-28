//! Reads the sheets of a layout file: paper, pages, view boxes and CAD.
//! Only fields with a known meaning are used. Anything else is counted, so
//! the import can say what was left out.
use super::*;
use std::collections::{BTreeMap, HashSet};

const MAX_PAGES: u32 = 1000;
const MAX_BOXES: usize = 2048;
const MAX_SHAPES: usize = 20_000;
const MAX_NOTES: usize = 8192;
const MAX_LINKS: usize = 256;

/// Names a CAD detail view in its own plan and in every box that shows it.
pub(crate) type ViewKey = [u8; 20];

#[derive(Clone, Copy)]
pub(crate) struct Frame {
    /// The top left corner on the page.
    pub(crate) at: V,
    pub(crate) size: V,
}

/// The model point in the middle of a frame, in the plan's own directions.
#[derive(Clone, Copy)]
pub(crate) struct PlanWindow {
    pub(crate) center: V,
    /// Model inches for each inch of paper.
    pub(crate) divisor: f64,
}

#[derive(Clone, Copy)]
pub(crate) enum ViewLink {
    Floor(i32, PlanWindow),
    Detail(ViewKey, PlanWindow),
    /// A straight view. Distances run along `forward` from the origin.
    Section {
        right: V,
        forward: V,
        /// Across the view and up in the model.
        center: V,
        divisor: f64,
        near: f64,
        depth: Option<f64>,
    },
    Camera {
        eye: V3,
        forward: V3,
        /// Vertical, in degrees.
        fov: f64,
        /// How far the middle of the view is from the middle of its frame.
        offset: f64,
    },
    Unknown,
}

pub(crate) struct ViewBox {
    pub(crate) page: usize,
    pub(crate) frame: Option<Frame>,
    /// A position in `LayoutFile::plans`.
    pub(crate) plan: Option<usize>,
    pub(crate) view: ViewLink,
    pub(crate) labeled: bool,
}

pub(crate) struct Outline {
    pub(crate) page: usize,
    pub(crate) points: Vec<V>,
}

pub(crate) struct Note {
    pub(crate) page: usize,
    pub(crate) text: String,
    pub(crate) frame: Frame,
    /// In points.
    pub(crate) font: f64,
}

#[derive(Default)]
pub(crate) struct Page {
    pub(crate) label: String,
    pub(crate) title: String,
    pub(crate) note: String,
}

#[derive(Default)]
pub(crate) struct Omitted {
    pub(crate) pictures: usize,
    pub(crate) shapes: usize,
    pub(crate) notes: usize,
    pub(crate) other: usize,
}

pub(crate) struct LayoutFile {
    pub(crate) paper: V,
    /// False when the paper size was not found and a default is used.
    pub(crate) paper_known: bool,
    /// The first page is the template that is repeated on the others.
    pub(crate) pages: Vec<Page>,
    pub(crate) plans: Vec<String>,
    pub(crate) boxes: Vec<ViewBox>,
    pub(crate) outlines: Vec<Outline>,
    pub(crate) notes: Vec<Note>,
    pub(crate) omitted: BTreeMap<usize, Omitted>,
}

/// Counted, terminated text in UTF-8 or the Windows code page. The second
/// value is the position after it.
fn text_at(data: Bytes<'_>, pos: i32, limit: u32) -> Option<(String, i32)> {
    let n = data.array(pos).map(u32::from_le_bytes)?;
    if n == 0 {
        return Some((String::new(), pos + 4));
    }
    if n > limit {
        return None;
    }
    let (&end, body) = data.slice(pos.checked_add(4)?, n as usize + 1)?.split_last()?;
    if end != 0 || body.iter().any(|&b| b < 32 && !matches!(b, 9..=13) || b == 127) {
        return None;
    }
    let text = match std::str::from_utf8(body) {
        Ok(text) => text.to_owned(),
        Err(_) => body.iter().map(|&b| char::from(b)).collect(),
    };
    Some((text.replace("\r\n", "\n"), pos + 5 + n as i32))
}

fn find(data: &[u8], part: &[u8]) -> Option<usize> {
    data.windows(part.len()).position(|w| w == part)
}

/// The paper size is stored just before the name of the paper, and two unit
/// scales and the unit's name follow it.
fn paper_size(head: Bytes<'_>) -> Option<V> {
    (17..head.len() - 24).find_map(|pos| {
        let name = head.string(pos, 128)?;
        let end = pos + 5 + name.to_bytes().len() as i32;
        head.string(end + 19, 2)?;
        let size = v(head.real(pos - 17), head.real(pos - 9));
        let sheet = |n: f64| between(n, 4., 120.);
        (sheet(size.x) && sheet(size.y)).then_some(size)
    })
}

/// The number, name and description of each page follow the last record.
fn page_names(tail: Bytes<'_>) -> Vec<Page> {
    let count = tail.long(12);
    if tail.slice(0, 12).is_none_or(|zeros| zeros.iter().any(|&b| b != 0))
        || !(1..=MAX_PAGES).contains(&count)
    {
        return Vec::new();
    }
    let entry = |pos: i32, index: u32| {
        if tail.word(pos) != index as i32 {
            return None;
        }
        let (label, pos) = text_at(tail, pos + 2, 64)?;
        let (title, pos) = text_at(tail, pos, 512)?;
        let (note, pos) = text_at(tail, pos, 2048)?;
        Some((Page { label, title, note }, pos))
    };
    let mut pages = Vec::new();
    let mut pos = 16;
    for index in 0..count {
        // A few settings and an identifier separate the entries. Their
        // length depends on the page's own settings.
        let gaps = if index == 0 { 0..1 } else { 27..48 };
        let Some((page, end)) = gaps.into_iter().find_map(|gap| entry(pos + gap, index)) else {
            break;
        };
        pages.push(page);
        pos = end;
    }
    pages
}

/// Each linked plan has an identifier shortly before its path.
fn linked_plans(tail: Bytes<'_>) -> Vec<([u8; 16], String)> {
    let mut plans: Vec<([u8; 16], String)> = Vec::new();
    let mut pos = 41;
    while pos + 9 < tail.len() && plans.len() < MAX_LINKS {
        let found = text_at(tail, pos, 1024)
            .filter(|(path, _)| path.to_lowercase().ends_with(".plan"))
            .and_then(|(path, end)| Some((tail.array(pos - 41)?, path, end)));
        let Some((id, path, end)) = found else {
            pos += 1;
            continue;
        };
        if id != [0; 16] && !plans.iter().any(|(old, _)| *old == id) {
            plans.push((id, path));
        }
        pos = end;
    }
    plans
}

/// Denormal and absurd values stand for no offset.
fn small(n: f64) -> f64 {
    if (1e-6..1e4).contains(&n.abs()) {
        n
    } else {
        0.
    }
}

/// The first closed chain of straight runs is the box's outline. The page
/// origin is its center here.
fn box_frame(r: Record<'_>, from: i32) -> Option<Frame> {
    let straight = |pos: i32| {
        (r.word(pos) == 31)
            .then(|| r.run(pos + 44))
            .flatten()
            .filter(|run| run.len > 1e-4 && run.len < 500. && within(run.start, 500.))
    };
    let mut pos = from;
    while pos + 84 <= r.len() {
        let Some(first) = straight(pos) else {
            pos += 1;
            continue;
        };
        let mut bounds = Bounds::default();
        let (mut at, mut run) = (pos, first);
        for _ in 0..256 {
            grow(&mut bounds, run.start);
            grow(&mut bounds, run.end());
            if dist(run.end(), first.start) < 0.01 {
                let size = sub(bounds.hi, bounds.lo);
                if size.x > 0.05 && size.y > 0.05 {
                    return Some(Frame {
                        at: bounds.lo,
                        size,
                    });
                }
                break;
            }
            let next = [90, 142].into_iter().find_map(|step| {
                straight(at + step)
                    .filter(|n| dist(n.start, run.end()) < 0.01)
                    .map(|n| (at + step, n))
            });
            let Some(next) = next else { break };
            (at, run) = next;
        }
        pos += 1;
    }
    None
}

/// A floor or detail box stores one scale and an offset for the drawing.
fn plan_window(r: Record<'_>, view: Record<'_>, link: i32, size: V) -> Option<PlanWindow> {
    let scale = view.real(66);
    let offset = v(view.real(82), view.real(106));
    if !between(scale, 1e-5, 100.)
        || (view.real(98) + scale).abs() > scale * 1e-6
        || !within(offset, 1e6)
    {
        return None;
    }
    let crop = v(small(r.real(link - 64)), small(r.real(link - 56)));
    let across = (size.x / 2. - crop.x - offset.x) / scale;
    let up = (size.y / 2. - crop.y - offset.y) / scale;
    Some(PlanWindow {
        center: v(across, -up),
        divisor: 1. / scale,
    })
}

/// A camera box stores the matrix that takes the model to paper. A straight
/// view has a constant last row. A perspective matrix gives the eye, since
/// that is the one point that projects nowhere.
fn camera_link(r: Record<'_>, view: Record<'_>, link: i32, size: V) -> Option<ViewLink> {
    let row = |i: i32| {
        let n = |j: i32| view.real(8 + 32 * i + 8 * j);
        (
            V3 {
                x: n(0),
                y: n(1),
                z: n(2),
            },
            n(3),
        )
    };
    let [(x, tx), (y, ty), (depth, near), (w, tw)] = [row(0), row(1), row(2), row(3)];
    let sane = |a: V3, t: f64| dot3(a, a).is_finite() && dot3(a, a) < 1e12 && t.abs() < 1e9;
    if ![(x, tx), (y, ty), (depth, near), (w, tw)]
        .into_iter()
        .all(|(a, t)| sane(a, t))
    {
        return None;
    }
    let crop = v(small(r.real(link - 64)), small(r.real(link - 56)));
    if dot3(w, w) < 1e-18 && (tw - 1.).abs() < 1e-9 {
        let scale = dot3(x, x).sqrt();
        let k = dot3(depth, depth).sqrt();
        // Only upright views with equal scales have a match here.
        if !between(scale, 1e-5, 100.)
            || x.z.abs() > scale * 1e-6
            || (y.z + scale).abs() > scale * 1e-6
            || (y.x.abs() + y.y.abs()) > scale * 1e-6
            || !between(k, 1e-6, 1e4)
        {
            return None;
        }
        let right = v(x.x / scale, -x.y / scale);
        let forward = v(right.y, -right.x);
        // The stored depth falls along the direction of view.
        if depth.x * forward.x - depth.y * forward.y >= 0. {
            return None;
        }
        let range = 2. / k;
        return Some(ViewLink::Section {
            right,
            forward,
            center: v(
                (size.x / 2. - crop.x - tx) / scale,
                (ty + crop.y - size.y / 2.) / scale,
            ),
            divisor: 1. / scale,
            near: (near - 1.) / k,
            // A camera without a back limit stores a range of one inch.
            depth: (range > 1.001).then_some(range),
        });
    }
    let length = dot3(w, w).sqrt();
    if (length - 1.).abs() > 1e-6 {
        return None;
    }
    // Solve the three rows for the point where all of them are zero.
    let a = normal3(y, w);
    let b = normal3(w, x);
    let c = normal3(x, y);
    let det = dot3(x, a);
    if det.abs() < 1e-9 {
        return None;
    }
    let solve = |p: f64, q: f64, s: f64| -(tx * p + ty * q + tw * s) / det;
    let eye = V3 {
        x: solve(a.x, b.x, c.x),
        y: solve(a.y, b.y, c.y),
        z: solve(a.z, b.z, c.z),
    };
    let axis = v(dot3(x, w), dot3(y, w));
    let lens = plus(y, times(w, -axis.y));
    let focal = dot3(lens, lens).sqrt();
    let middle = v(axis.x + crop.x, axis.y + crop.y);
    if !between(focal, 0.01, 1e5) || eye.x.abs() + eye.y.abs() + eye.z.abs() > 1e6 {
        return None;
    }
    // The file's Y is the plan's -Y, and its Z is up.
    let turn = |p: V3| V3 {
        x: p.x,
        y: p.z,
        z: -p.y,
    };
    Some(ViewLink::Camera {
        eye: turn(eye),
        forward: turn(w),
        fov: 2. * (size.y / 2. / focal).atan().to_degrees(),
        offset: dist(middle, mul(size, 0.5)),
    })
}

fn read_box(r: Record<'_>, page: usize, plans: &[([u8; 16], String)]) -> ViewBox {
    let from = r
        .children()
        .last()
        .map_or(8, |child| r.offset(Some(child)) + child.len());
    let mut found = ViewBox {
        page,
        frame: None,
        plan: None,
        view: ViewLink::Unknown,
        labeled: r.child(27).is_some(),
    };
    let data = r.slice(from, (r.len() - from).max(0) as usize).unwrap_or(&[]);
    let link = plans
        .iter()
        .enumerate()
        .filter_map(|(i, (id, _))| Some((find(data, id)?, i)))
        .min();
    let start = link.map_or(from, |(at, _)| from + at as i32 + 16);
    found.frame = box_frame(r, start);
    let (Some((at, plan)), Some(frame)) = (link, found.frame) else {
        return found;
    };
    let link = from + at as i32;
    found.plan = Some(plan);
    if let Some(view) = r.child(84) {
        let Some(window) = plan_window(r, view, link, frame.size) else {
            return found;
        };
        let key: ViewKey = r.array(link - 21).unwrap_or([0; 20]);
        found.view = if key[..16] == [0; 16] {
            let floor = r.word(link - 23) as i16;
            ViewLink::Floor(floor.into(), window)
        } else {
            ViewLink::Detail(key, window)
        };
    } else if let Some(view) = r.child(82) {
        if let Some(camera) = camera_link(r, view, link, frame.size) {
            found.view = camera;
        }
    }
    found
}

/// The largest text that fits a box when long lines wrap.
fn fitted_font(text: &str, size: V) -> f64 {
    let lines = |height: f64| {
        let room = (size.x / (height * 0.52)).max(1.);
        text.split('\n')
            .map(|line| (line.chars().count() as f64 / room).ceil().max(1.))
            .sum::<f64>()
    };
    let mut height = size.y / 1.25;
    for _ in 0..200 {
        if lines(height) * height * 1.25 <= size.y * 1.001 {
            break;
        }
        height *= 0.96;
    }
    clamp(height * 72., 2., 144.)
}

/// Text hangs from the middle of its top edge.
fn text_frame(run: Run, width: f64) -> Option<Frame> {
    let upright = run.dir.y > 0.999;
    (upright && within(run.start, 500.) && between(run.len, 0.01, 200.)).then(|| Frame {
        at: sub(run.start, v(width / 2., 0.)),
        size: v(width, run.len),
    })
}

fn plain_note(r: Record<'_>, page: usize) -> Option<Note> {
    // The font's name comes first, then an optional style, then the text.
    let font = [347, 351]
        .into_iter()
        .find(|&pos| r.string(pos, 64).is_some())?;
    let (_, end) = text_at(*r, font, 64)?;
    let content = match r.string(end, 64) {
        Some(style) => end + 5 + style.to_bytes().len() as i32 + 41,
        None => end + 46,
    };
    let (text, _) = text_at(*r, content, 16_384)?;
    let text = text.trim_end().to_owned();
    if text.trim().is_empty() {
        return None;
    }
    let run = Run {
        start: r.pair(246),
        dir: r.pair(262),
        len: r.real(278),
    };
    let letters = r.real(font - 8);
    let longest = text.split('\n').map(|l| l.chars().count()).max()? as f64;
    let known = between(letters, 0.02, 10.);
    // One line of letters takes about 1.55 times their height here.
    let height = if known { letters * 1.24 } else { 0. };
    let width = Some(r.real(327))
        .filter(|w| between(*w, 0.03, 200.))
        .unwrap_or(longest * fmax(height, 0.08) * 0.6);
    let frame = text_frame(run, width)?;
    Some(Note {
        page,
        font: if known {
            clamp(height * 72., 2., 144.)
        } else {
            fitted_font(&text, frame.size)
        },
        text,
        frame,
    })
}

fn rich_note(r: Record<'_>, page: usize) -> Option<Note> {
    let text = paragraphs(r).trim_end().to_owned();
    if text.trim().is_empty() {
        return None;
    }
    let width = r.real(341);
    if !between(width, 0.01, 200.) {
        return None;
    }
    let frame = text_frame(r.run(301)?, width)?;
    Some(Note {
        page,
        font: fitted_font(&text, frame.size),
        text,
        frame,
    })
}

/// Rounded so that repeated copies of one object compare equal.
fn rounded(p: V) -> [i64; 2] {
    [p.x, p.y].map(|n| (n * 1000.).round() as i64)
}

pub(crate) fn read_layout(bytes: &[u8]) -> Result<LayoutFile, Failure> {
    let file = Bytes(bytes);
    let unreadable: Failure = wide_str!("This layout could not be read.");
    if bytes.len() < 16 || !bytes.starts_with(&[1, 0xca]) || bytes.len() > MAX_BYTES {
        return Err(unreadable);
    }
    let version = file.long(2);
    let thumbnail = file.long(6) as usize;
    if thumbnail > bytes.len() - 10 {
        return Err(unreadable);
    }
    let start = 10 + thumbnail as i32;
    let start = metadata(file, start).map_or(start, |header| header.end);
    let items = index_records(bytes, start as usize, version)?;
    let root = Record {
        items: &items,
        index: 0,
    };
    let sheets: Vec<_> = root.children().filter(|r| r.kind() == 30).collect();
    if sheets.is_empty() {
        return Err(unreadable);
    }
    let first = root.offset(root.first()) as usize;
    let last = root
        .children()
        .last()
        .map_or(0, |r| root.offset(Some(r)) + r.len()) as usize;
    let tail = Bytes(&bytes[last..]);
    let size = paper_size(Bytes(&bytes[start as usize..first]));
    let plans = linked_plans(tail);
    let mut layout = LayoutFile {
        paper: size.unwrap_or(v(36., 24.)),
        paper_known: size.is_some(),
        pages: page_names(tail),
        plans: Vec::new(),
        boxes: Vec::new(),
        outlines: Vec::new(),
        notes: Vec::new(),
        omitted: BTreeMap::new(),
    };
    let mut seen_lines = HashSet::new();
    let mut seen_notes = HashSet::new();
    let mut vertices = 0;
    for r in sheets.iter().flat_map(|sheet| sheet.children()) {
        // Page numbers fit one byte here. The next one holds other flags.
        let page = usize::from(r.byte(46));
        match r.kind() {
            39 => {
                if layout.boxes.len() >= MAX_BOXES {
                    return Err(too_large());
                }
                layout.boxes.push(read_box(r, page, &plans));
            }
            31 | 33 | 48 | 52 => {
                let points = cad_points(r, matches!(r.kind(), 33 | 52), V::default())
                    .filter(|points| points.iter().all(|&p| within(p, 1000.)));
                let Some(mut points) = points else {
                    layout.omitted.entry(page).or_default().shapes += 1;
                    continue;
                };
                if matches!(r.kind(), 33 | 52) {
                    points.push(points[0]);
                }
                let key: Vec<_> = points.iter().map(|&p| rounded(p)).collect();
                if !seen_lines.insert((page, key)) {
                    continue;
                }
                vertices += points.len();
                if layout.outlines.len() >= MAX_SHAPES || vertices > MAX_VERTICES {
                    return Err(too_large());
                }
                layout.outlines.push(Outline { page, points });
            }
            kind @ (25 | 320) => {
                let note = if kind == 25 {
                    plain_note(r, page)
                } else {
                    rich_note(r, page)
                };
                let Some(note) = note else {
                    layout.omitted.entry(page).or_default().notes += 1;
                    continue;
                };
                if !seen_notes.insert((page, note.text.clone(), rounded(note.frame.at))) {
                    continue;
                }
                if layout.notes.len() >= MAX_NOTES {
                    return Err(too_large());
                }
                layout.notes.push(note);
            }
            75 | 252 => layout.omitted.entry(page).or_default().pictures += 1,
            79 => {}
            _ => layout.omitted.entry(page).or_default().other += 1,
        }
    }
    layout.plans = plans.into_iter().map(|(_, path)| path).collect();
    layout.turn_paper();
    layout.move_origin();
    Ok(layout)
}

impl LayoutFile {
    /// The file gives the short side first. Use the direction in which more
    /// of the boxes and CAD fit on the page. A tie keeps the wide page.
    fn turn_paper(&mut self) {
        let (short, long) = (
            fmin(self.paper.x, self.paper.y),
            fmax(self.paper.x, self.paper.y),
        );
        let fits = |sheet: V| {
            let inside = |p: V| p.x.abs() <= sheet.x / 2. + 0.01 && p.y.abs() <= sheet.y / 2. + 0.01;
            let frames = self.boxes.iter().filter_map(|b| b.frame);
            frames
                .filter(|f| inside(f.at) && inside(add(f.at, f.size)))
                .count()
                * 4
                + self
                    .outlines
                    .iter()
                    .filter(|o| o.points.iter().all(|&p| inside(p)))
                    .count()
        };
        let (wide, tall) = (v(long, short), v(short, long));
        self.paper = if fits(tall) > fits(wide) { tall } else { wide };
    }

    /// Measure from the top left corner of the page, as sheets do here.
    fn move_origin(&mut self) {
        let half = mul(self.paper, 0.5);
        for frame in self.boxes.iter_mut().filter_map(|b| b.frame.as_mut()) {
            frame.at = add(frame.at, half);
        }
        for note in &mut self.notes {
            note.frame.at = add(note.frame.at, half);
        }
        for point in self.outlines.iter_mut().flat_map(|o| &mut o.points) {
            *point = add(*point, half);
        }
    }

    pub(crate) fn page_count(&self) -> usize {
        let used = self.boxes.iter().map(|b| b.page);
        let used = used
            .chain(self.outlines.iter().map(|o| o.page))
            .chain(self.notes.iter().map(|n| n.page));
        used.max().map_or(0, |n| n + 1).max(self.pages.len())
    }
}

/// The key of a CAD detail view, which follows its units in the header.
pub(super) fn view_key(r: Record<'_>) -> Option<ViewKey> {
    let end = r.offset(r.first()).min(1800);
    let head = r.slice(0, end as usize)?;
    let at = find(head, b"\x02\0\0\0mm\0")?;
    r.array(at as i32 + 7).filter(|key| key[..16] != [0; 16])
}

/// Floors are numbered from the first one, which always has this identifier.
const FIRST_FLOOR: [u8; 16] = [
    0x39, 0xbb, 0xcf, 0x49, 0x05, 0x67, 0xf0, 0x4c, 0x91, 0x67, 0x97, 0xa5, 0xff, 0x26, 0xca, 0x52,
];

/// The number that a layout uses for each floor record of a plan.
pub(super) fn floor_numbers(file: Record<'_>) -> Vec<(usize, i32)> {
    let floors: Vec<_> = file.children().filter(|r| r.kind() == 30).collect();
    let Some(first) = floors
        .iter()
        .position(|r| r.array(12) == Some(FIRST_FLOOR))
    else {
        return Vec::new();
    };
    floors
        .iter()
        .enumerate()
        .map(|(i, r)| (r.index, i as i32 - first as i32 + 1))
        .collect()
}

/// A CAD detail that was converted to a reusable one.
#[derive(Clone)]
pub(crate) struct DetailView {
    pub(crate) key: Option<ViewKey>,
    pub(crate) id: CString,
    pub(crate) name: CString,
    /// Where the detail's own origin was in its view.
    pub(crate) origin: V,
}

/// One plan of a project, with what is needed to link sheets to it.
pub(crate) struct ProjectPlan {
    pub(crate) drawing: json::Owned,
    pub(crate) report: String,
    /// False when the file has details or notes but no building.
    pub(crate) building: bool,
    pub(crate) details: Vec<DetailView>,
    /// Detail views that exist but could not be converted.
    pub(crate) lost: usize,
    pub(crate) floors: Vec<(i32, CString)>,
    pub(crate) shift: V,
}

/// # Safety
/// The editor thread must own the active catalog and roof services.
pub(crate) unsafe fn read_project_plan(data: &[u8]) -> Result<ProjectPlan, Failure> {
    let mut loaded = unsafe { PlanImport::decode(Ok(data)) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let building = loaded.result.is_ok();
    let (details, lost) = attach_views(data, library, &mut loaded.result);
    let mut text = [0; SUMMARY_CHARS];
    loaded.describe(&mut text);
    let report = String::from_utf16_lossy(wide_content(&text));
    Ok(ProjectPlan {
        drawing: loaded.result?,
        report: if building { report } else { String::new() },
        building,
        details,
        lost,
        floors: loaded.floors,
        shift: loaded.shift,
    })
}

/// The CAD details that are stored in a layout instead of a plan. The count
/// is for the ones that could not be converted.
///
/// # Safety
/// The editor thread must own the active catalog.
pub(crate) unsafe fn read_layout_details(data: &[u8]) -> (Vec<json::Owned>, usize) {
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut model = Err(nothing_found());
    let (_, lost) = attach_views(data, library, &mut model);
    let details = model.map_or_else(
        |_| Vec::new(),
        |plan| {
            let defs = plan.view().field(c"cadBlockDefs").children();
            defs.filter_map(PlanRef::duplicate).collect()
        },
    );
    (details, lost)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::tests::{counted, put, put_run, record, seal};
    use super::*;

    pub(crate) const PLAN_ID: [u8; 16] = [9; 16];

    fn floats(r: &mut [u8], at: usize, values: &[f64]) {
        for (i, n) in values.iter().enumerate() {
            put(r, at + 8 * i, n.to_le_bytes());
        }
    }

    /// A chain of four runs around a rectangle, with Y up.
    fn outline(at: V, size: V) -> Vec<u8> {
        let mut out = vec![0; 90 * 4];
        let [a, b, c, d] = [
            at,
            add(at, v(size.x, 0.)),
            add(at, size),
            add(at, v(0., size.y)),
        ];
        for (i, (p, q)) in [(a, b), (b, c), (c, d), (d, a)].into_iter().enumerate() {
            out[i * 90] = 31;
            let len = dist(p, q);
            floats(
                &mut out,
                i * 90 + 44,
                &[p.x, p.y, (q.x - p.x) / len, (q.y - p.y) / len, len],
            );
        }
        out
    }

    /// A view box whose lower left corner is `at` from the page's middle.
    pub(crate) fn view_box(
        page: u8,
        plan: [u8; 16],
        view: Vec<u8>,
        floor: i16,
        key: ViewKey,
        at: V,
        size: V,
    ) -> Vec<u8> {
        let mut r = record(39, 60);
        r[46] = page;
        r.extend(view);
        let link = r.len() + 80;
        r.resize(link, 0);
        put(&mut r, link - 23, floor.to_le_bytes());
        put(&mut r, link - 21, key);
        r.extend(plan);
        r.extend([0; 40]);
        r.extend(outline(at, size));
        r.extend([0; 20]);
        seal(&mut r);
        r
    }

    /// The scale is paper inches for each model inch.
    pub(crate) fn plan_view(scale: f64, offset: V) -> Vec<u8> {
        let mut r = record(84, 140);
        floats(&mut r, 66, &[scale]);
        floats(&mut r, 82, &[offset.x]);
        floats(&mut r, 98, &[-scale, offset.y]);
        r
    }

    pub(crate) fn camera_view(rows: [f64; 16]) -> Vec<u8> {
        let mut r = record(82, 160);
        floats(&mut r, 8, &rows);
        r
    }

    pub(crate) fn page_line(page: u8, a: V, dir: V, len: f64) -> Vec<u8> {
        let mut r = record(31, 96);
        r[46] = page;
        put_run(&mut r, 50, a, dir, len);
        r
    }

    pub(crate) fn page_text(page: u8, top: V, size: V, text: &str) -> Vec<u8> {
        let mut r = record(25, 347);
        r[46] = page;
        floats(&mut r, 246, &[top.x, top.y, 0., -1., size.y]);
        floats(&mut r, 327, &[size.x]);
        floats(&mut r, 339, &[0.125]);
        r.extend(counted("Arial"));
        r.extend([0; 46]);
        r.extend(counted(text));
        seal(&mut r);
        r
    }

    pub(crate) fn layout_bytes(
        sheet: V,
        objects: &[Vec<u8>],
        pages: &[(&str, &str, &str)],
        plans: &[([u8; 16], &str)],
    ) -> Vec<u8> {
        let mut file = vec![1, 0xca];
        file.extend(4122u32.to_le_bytes());
        file.extend([0; 4]);
        file.extend([0; 30]);
        file.extend(sheet.x.to_le_bytes());
        file.extend(sheet.y.to_le_bytes());
        file.push(0);
        file.extend(counted("SHEET"));
        file.extend([1, 0, 1]);
        file.extend([0; 16]);
        file.extend(counted("in"));
        file.extend([0; 30]);
        let mut floor = record(30, 60);
        for object in objects {
            floor.extend(object);
        }
        seal(&mut floor);
        file.extend(floor);
        file.extend([0; 12]);
        file.extend((pages.len() as u32).to_le_bytes());
        for (i, (label, title, note)) in pages.iter().enumerate() {
            file.extend((i as u16).to_le_bytes());
            for text in [label, title, note] {
                if text.is_empty() {
                    file.extend([0; 4]);
                } else {
                    file.extend(counted(text));
                }
            }
            file.extend([0; 13]);
            file.extend([7; 16]);
        }
        for (id, path) in plans {
            file.extend(id);
            file.extend([0; 25]);
            file.extend(counted(path));
        }
        file.extend([0; 16]);
        file
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} {b}");
    }

    #[test]
    fn pages_paper_and_linked_floor() {
        // A 10 x 8 frame at quarter scale whose middle shows (120, 72 up).
        let scale = 1. / 48.;
        let offset = v(5. - 120. * scale, 4. - 72. * scale);
        let bytes = layout_bytes(
            v(18., 24.),
            &[
                view_box(1, PLAN_ID, plan_view(scale, offset), 1, [0; 20], v(-6., -5.), v(10., 8.)),
                page_line(0, v(-12., -9.), v(1., 0.), 24.),
                page_line(0, v(-12., -9.), v(1., 0.), 24.),
                page_text(1, v(2., 5.), v(3., 0.2), "FIRST FLOOR"),
                record(252, 100),
            ],
            &[("00", "TEMPLATE", ""), ("A-1", "FLOOR PLAN", "As noted"), ("", "", "")],
            &[(PLAN_ID, "C:\\work\\House.plan")],
        );
        let layout = read_layout(&bytes).unwrap();
        assert!(layout.paper_known);
        assert_eq!((layout.paper.x, layout.paper.y), (24., 18.));
        assert_eq!(layout.pages.len(), 3);
        assert_eq!(layout.pages[1].label, "A-1");
        assert_eq!(layout.pages[1].title, "FLOOR PLAN");
        assert_eq!(layout.pages[1].note, "As noted");
        assert_eq!(layout.plans, ["C:\\work\\House.plan"]);
        let b = &layout.boxes[0];
        assert_eq!((b.page, b.plan), (1, Some(0)));
        let frame = b.frame.unwrap();
        // Twelve inches left of the middle and nine above it is the corner.
        near(frame.at.x, 6.);
        near(frame.at.y, 6.);
        near(frame.size.x, 10.);
        let ViewLink::Floor(1, window) = b.view else {
            panic!()
        };
        near(window.divisor, 48.);
        near(window.center.x, 120.);
        near(window.center.y, -72.);
        // The repeated line is kept once.
        assert_eq!(layout.outlines.len(), 1);
        near(layout.outlines[0].points[0].y, 0.);
        let note = &layout.notes[0];
        assert_eq!(note.text, "FIRST FLOOR");
        near(note.frame.at.x, 12. + 2. - 1.5);
        near(note.frame.at.y, 4.);
        assert_eq!(layout.omitted[&0].pictures, 1);
        assert_eq!(layout.page_count(), 3);
    }

    #[test]
    fn straight_and_perspective_cameras() {
        let s = 1. / 48.;
        // The view from the left looks along +X. Down the page is -Z.
        let left = camera_view([
            0., -s, 0., 4., 0., 0., -s, 5., -2., 0., 0., -1301., 0., 0., 0., 1.,
        ]);
        let cut = camera_view([
            s, 0., 0., 4., 0., 0., -s, 5., 0., -2. / 96., 0., 0., 0., 0., 0., 1.,
        ]);
        // At (10, -200, 60) looking along +Y with an 8 inch focal length.
        let lens = camera_view([
            8., 4., 0., 720., 0., 3., -8., 1080., 0., 0., 0., 0., 0., 1., 0., 200.,
        ]);
        let boxes: Vec<_> = [left, cut, lens]
            .into_iter()
            .map(|view| view_box(1, PLAN_ID, view, -1, [0; 20], v(0., 0.), v(8., 6.)))
            .collect();
        let bytes = layout_bytes(v(18., 24.), &boxes, &[("", "", "")], &[(PLAN_ID, "a.plan")]);
        let layout = read_layout(&bytes).unwrap();
        let ViewLink::Section {
            right,
            forward,
            center,
            near: cut,
            depth,
            ..
        } = layout.boxes[0].view
        else {
            panic!()
        };
        near(right.y, 1.);
        near(forward.x, 1.);
        near(center.x, 0.);
        near(center.y, 96.);
        near(cut, -651.);
        assert_eq!(depth, None);
        let ViewLink::Section {
            forward,
            near: cut,
            depth,
            ..
        } = layout.boxes[1].view
        else {
            panic!()
        };
        near(forward.y, -1.);
        near(cut, -48.);
        near(depth.unwrap(), 96.);
        let ViewLink::Camera {
            eye,
            forward,
            fov,
            offset,
        } = layout.boxes[2].view
        else {
            panic!()
        };
        near(eye.x, 10.);
        near(eye.y, 60.);
        near(eye.z, 200.);
        near(forward.z, -1.);
        near(offset, 0.);
        near(fov, 2. * (3f64 / 8.).atan().to_degrees());
    }

    #[test]
    fn details_missing_links_and_damage() {
        let mut key = [3; 20];
        key[16..].copy_from_slice(&[1, 0, 0, 0]);
        let good = view_box(1, PLAN_ID, plan_view(1. / 12., v(2., 2.)), 0, key, v(0., 0.), v(4., 4.));
        let lost = view_box(1, [5; 16], plan_view(1. / 12., v(2., 2.)), 0, key, v(0., 0.), v(4., 4.));
        let bytes = layout_bytes(v(24., 36.), &[good, lost], &[], &[(PLAN_ID, "a.plan")]);
        let layout = read_layout(&bytes).unwrap();
        let ViewLink::Detail(found, window) = layout.boxes[0].view else {
            panic!()
        };
        assert_eq!(found, key);
        near(window.center.x, 0.);
        assert_eq!(layout.boxes[1].plan, None);
        assert!(layout.boxes[1].frame.is_some());
        assert!(matches!(layout.boxes[1].view, ViewLink::Unknown));
        assert!(layout.pages.is_empty());
        for cut in (0..bytes.len()).step_by(7) {
            let _ = read_layout(&bytes[..cut]);
        }
        for i in (0..bytes.len()).step_by(3) {
            let mut bad = bytes.clone();
            bad[i] ^= 0xff;
            let _ = read_layout(&bad);
        }
        assert!(read_layout(b"").is_err());
    }
}
