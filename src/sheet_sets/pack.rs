//! Places drawings, schedules and notes on blank pages. Nothing here reads
//! the open plan: every size was measured before the dialog was shown.
use super::*;

/// Space between drawings, and for the caption below one.
const GAP: f64 = 0.4;
const CAPTION: f64 = 0.45;
/// Below 1/8 inch per foot or 1:100, use fewer elevations on a page.
const EASY_TO_READ: f64 = 100.;
const NARROWEST_DETAIL: f64 = 2.6;
const SMALLEST_TABLE: f64 = 5.;
/// Pages one group may use. The layout itself holds 128.
const GROUP_PAGES: usize = 64;

/// One thing to draw, measured from the plan.
pub(super) struct Source {
    /// Position in the order of the plan.
    pub(super) order: usize,
    pub(super) kind: Kind,
    /// Stable name within its kind, such as a floor or detail ID.
    pub(super) id: String,
    pub(super) title: CString,
    /// A sheet item without a place or scale.
    pub(super) item: json::Owned,
    pub(super) drawn: Bounds,
    /// Rows of a schedule.
    pub(super) table: Option<json::Owned>,
    /// Height of a note at `NOTE_WIDTH`.
    pub(super) height: f64,
    /// Stock layer set that the plan may not have yet.
    pub(super) set: Option<CString>,
    /// Something the user should check.
    pub(super) review: &'static str,
}

impl Source {
    /// The drawings sharing pages with this one.
    pub(super) fn group(&self) -> String {
        let key = self.kind.info().key.to_string_lossy();
        match self.kind {
            Kind::Site
            | Kind::Floor
            | Kind::Foundation
            | Kind::Framing
            | Kind::Roof
            | Kind::Electrical
            | Kind::Plumbing
            | Kind::Hvac => format!("{key}:{}", self.id),
            _ => key.into_owned(),
        }
    }

    pub(super) fn known_as(&self) -> String {
        format!("{}:{}", self.kind.info().key.to_string_lossy(), self.id)
    }
}

#[derive(Default)]
pub(super) struct Page {
    pub(super) items: Vec<(String, json::Owned)>,
    pub(super) review: Vec<String>,
}

/// The paper and scales for one set.
pub(super) struct Paper {
    pub(super) area: Bounds,
    pub(super) font: f64,
    pub(super) metric: bool,
}

pub(super) fn size_of(b: Bounds) -> V {
    sub(b.hi, b.lo)
}

pub(super) fn box_at(at: V, size: V) -> Bounds {
    Bounds {
        lo: at,
        hi: add(at, size),
        valid: true,
    }
}

pub(super) fn overlap(a: Bounds, b: Bounds) -> bool {
    a.lo.x < b.hi.x - 1e-6
        && b.lo.x < a.hi.x - 1e-6
        && a.lo.y < b.hi.y - 1e-6
        && b.lo.y < a.hi.y - 1e-6
}

/// Plain numbers survive a save and reload exactly as they were compared.
fn tidy(value: f64) -> f64 {
    (value * 1000.).round() / 1000.
}

pub(super) fn put_box(item: &mut PlanEdit<'_>, at: V, size: V) {
    for (key, value) in [(c"x", at.x), (c"y", at.y), (c"w", size.x), (c"h", size.y)] {
        item.set_number(key, tidy(value));
    }
}

/// Leave out the parts of a page that its template covers. A border around
/// the page is not in the way, and at least half of the area always stays.
pub(super) fn clear_area(area: Bounds, covers: &[Bounds]) -> (Bounds, bool) {
    let mut left = area;
    let least = mul(size_of(area), 0.5);
    let mut clear = true;
    for &cover in covers {
        if !cover.valid || !overlap(left, cover) {
            continue;
        }
        let around = cover.lo.x <= left.lo.x
            && cover.lo.y <= left.lo.y
            && cover.hi.x >= left.hi.x
            && cover.hi.y >= left.hi.y;
        if around {
            continue;
        }
        let gap = 0.1;
        let choices = [
            Bounds {
                lo: v(cover.hi.x + gap, left.lo.y),
                ..left
            },
            Bounds {
                hi: v(cover.lo.x - gap, left.hi.y),
                ..left
            },
            Bounds {
                lo: v(left.lo.x, cover.hi.y + gap),
                ..left
            },
            Bounds {
                hi: v(left.hi.x, cover.lo.y - gap),
                ..left
            },
        ];
        let best = choices
            .into_iter()
            .filter(|b| {
                let size = size_of(*b);
                size.x >= least.x && size.y >= least.y
            })
            .max_by(|a, b| {
                let space = |b: &Bounds| (b.hi.x - b.lo.x) * (b.hi.y - b.lo.y);
                space(a).total_cmp(&space(b))
            });
        match best {
            Some(next) => left = next,
            None => clear = false,
        }
    }
    (left, clear)
}

/// The largest usual scale for a whole drawing, and whether it fits.
fn drawing_scale(drawn: Bounds, room: V, metric: bool) -> (usize, bool) {
    let fits = |divisor: f64| {
        let need = plan_paper(drawn, divisor);
        need.x <= room.x + 1e-9 && need.y <= room.y + 1e-9
    };
    let range = if metric { 9..=11 } else { 0..=4 };
    let best = last_fit(range, fits);
    (best, fits(scales[best].divisor))
}

fn middle(b: Bounds) -> V {
    mul(add(b.lo, b.hi), 0.5)
}

/// Fill in the scale, frame and center of a drawing.
fn frame(item: &mut PlanEdit<'_>, drawn: Bounds, scale: usize, room: V) -> V {
    item.set_text(c"scale", scales[scale].name.text());
    let center = middle(drawn);
    item.set_number(c"cx", tidy(center.x));
    item.set_number(c"cy", tidy(center.y));
    let need = plan_paper(drawn, scales[scale].divisor);
    v(fmin(need.x, room.x), fmin(need.y, room.y))
}

fn too_large(source: &Source) -> String {
    format!(
        "{} is cropped at the smallest scale. Use larger paper.",
        source.title.to_string_lossy()
    )
}

fn note_review(page: &mut Page, source: &Source) {
    if !source.review.is_empty() && !page.review.iter().any(|r| r == source.review) {
        page.review.push(source.review.to_owned());
    }
}

/// Lay out one group. The result is empty when there is nothing to show.
/// Sources that no page can hold are named in the last page's review.
pub(super) fn pack(sources: &mut [&mut Source], stock: &Paper) -> Vec<Page> {
    let Some(kind) = sources.first().map(|s| s.kind) else {
        return Vec::new();
    };
    match kind {
        Kind::Elevation | Kind::Section => pack_cells(sources, stock),
        Kind::Schedule | Kind::Notes => pack_tables(sources, stock),
        Kind::Detail => pack_details(sources, stock),
        Kind::View => pack_views(sources, stock),
        Kind::Cover => Vec::new(),
        _ => sources.iter().map(|s| whole_page(s, stock)).collect(),
    }
}

fn whole_page(source: &Source, stock: &Paper) -> Page {
    let mut room = size_of(stock.area);
    room.y -= CAPTION;
    let (scale, fits) = drawing_scale(source.drawn, room, stock.metric);
    let mut page = Page::default();
    if let Some(mut item) = source.item.view().duplicate() {
        let size = frame(&mut item.edit(), source.drawn, scale, room);
        let at = add(stock.area.lo, mul(sub(room, size), 0.5));
        put_box(&mut item.edit(), at, size);
        page.items.push((source.id.clone(), item));
    }
    note_review(&mut page, source);
    if !fits {
        page.review.push(too_large(source));
    }
    page
}

/// Elevations and sections share one scale. Wide drawings are stacked when
/// four on a page would be too small to read.
fn pack_cells(sources: &[&mut Source], stock: &Paper) -> Vec<Page> {
    let room = size_of(stock.area);
    let grid = |columns: usize, rows: usize| {
        let (c, r) = (columns as f64, rows as f64);
        v(
            (room.x - GAP * (c - 1.)) / c,
            (room.y - GAP * (r - 1.)) / r - CAPTION,
        )
    };
    let shared = |cell: V| {
        sources.iter().fold((usize::MAX, true), |(scale, all), s| {
            let (next, fits) = drawing_scale(s.drawn, cell, stock.metric);
            (scale.min(next), all && fits)
        })
    };
    let layouts = [(2, 2), (1, 2), (2, 1), (1, 1)];
    let tried = layouts.map(|(columns, rows)| {
        let cell = grid(columns, rows);
        let (scale, fits) = shared(cell);
        (columns, rows, cell, scale, fits)
    });
    let readable = tried
        .iter()
        .find(|t| t.4 && scales[t.3].divisor <= EASY_TO_READ);
    // A larger scale wins, and then more drawings on a page.
    let mut largest = tried[0];
    for t in &tried[1..] {
        if (t.4, t.3) > (largest.4, largest.3) {
            largest = *t;
        }
    }
    let (columns, rows, cell, scale, _) = *readable.unwrap_or(&largest);
    let mut pages = Vec::new();
    for chunk in sources.chunks(columns * rows).take(GROUP_PAGES) {
        let mut page = Page::default();
        for (i, source) in chunk.iter().enumerate() {
            let Some(mut item) = source.item.view().duplicate() else {
                continue;
            };
            let size = frame(&mut item.edit(), source.drawn, scale, cell);
            let corner = v(
                (i % columns) as f64 * (cell.x + GAP),
                (i / columns) as f64 * (cell.y + CAPTION + GAP),
            );
            // Drawings in a row stand on the same line.
            let rest = v((cell.x - size.x) * 0.5, cell.y - size.y);
            put_box(
                &mut item.edit(),
                add(add(stock.area.lo, corner), rest),
                size,
            );
            page.items.push((source.id.clone(), item));
            note_review(&mut page, source);
            let need = plan_paper(source.drawn, scales[scale].divisor);
            if need.x > cell.x + 1e-9 || need.y > cell.y + 1e-9 {
                page.review.push(too_large(source));
            }
        }
        pages.push(page);
    }
    pages
}

struct Open {
    page: Page,
    space: PageSpace,
}

impl Open {
    fn new() -> Self {
        Self {
            page: Page::default(),
            space: PageSpace::default(),
        }
    }
}

fn finish(open: Vec<Open>) -> Vec<Page> {
    open.into_iter()
        .map(|o| o.page)
        .filter(|p| !p.items.is_empty())
        .collect()
}

/// The first page with room for this size, or a new one.
fn find_room(open: &mut Vec<Open>, area: Bounds, size: V) -> Option<(usize, V)> {
    let found = open
        .iter()
        .enumerate()
        .find_map(|(i, o)| Some((i, o.space.position(area, size, GAP)?)));
    if found.is_some() {
        return found;
    }
    if open.len() >= GROUP_PAGES {
        return None;
    }
    let next = Open::new();
    let at = next.space.position(area, size, GAP)?;
    open.push(next);
    Some((open.len() - 1, at))
}

fn left_out(open: &mut [Open], names: &[String]) {
    let Some(last) = open.last_mut().filter(|_| !names.is_empty()) else {
        return;
    };
    let more = names.len().saturating_sub(3);
    let mut text = format!(
        "Left out for lack of room: {}",
        names[..names.len().min(3)].join(", ")
    );
    if more > 0 {
        text += &format!(" and {more} more");
    }
    last.page.review.push(text + ".");
}

fn pack_details(sources: &[&mut Source], stock: &Paper) -> Vec<Page> {
    let mut room = size_of(stock.area);
    room.y -= CAPTION;
    let mut open = Vec::new();
    let mut lost = Vec::new();
    for source in sources {
        let Some(mut item) = source.item.view().duplicate() else {
            continue;
        };
        let scale = detail_fit(source.drawn, room, stock.metric);
        let mut size = frame(&mut item.edit(), source.drawn, scale, room);
        // A narrow drawing still needs a readable title.
        size.x = fmax(size.x, fmin(NARROWEST_DETAIL, room.x));
        let Some((i, at)) = find_room(&mut open, stock.area, add(size, v(0., CAPTION))) else {
            lost.push(source.title.to_string_lossy().into_owned());
            continue;
        };
        put_box(&mut item.edit(), at, size);
        open[i].space.occupy(box_at(at, add(size, v(0., CAPTION))));
        open[i].page.items.push((source.id.clone(), item));
        note_review(&mut open[i].page, source);
        let need = plan_paper(source.drawn, scales[scale].divisor);
        if need.x > room.x + 1e-9 || need.y > room.y + 1e-9 {
            open[i].page.review.push(too_large(source));
        }
    }
    left_out(&mut open, &lost);
    finish(open)
}

/// Schedules flow over columns and pages by complete rows. Notes are laid
/// out in the same way, one paragraph at a time.
fn pack_tables(sources: &mut [&mut Source], stock: &Paper) -> Vec<Page> {
    let mut open: Vec<Open> = Vec::new();
    let mut lost = Vec::new();
    for source in sources.iter_mut() {
        if source.table.is_none() {
            let width = fmin(NOTE_WIDTH, size_of(stock.area).x);
            let size = v(width, source.height);
            match (
                source.item.view().duplicate(),
                find_room(&mut open, stock.area, size),
            ) {
                (Some(mut item), Some((i, at))) => {
                    put_box(&mut item.edit(), at, size);
                    open[i].space.occupy(box_at(at, size));
                    open[i].page.items.push((source.id.clone(), item));
                }
                _ => lost.push(source.title.to_string_lossy().into_owned()),
            }
            continue;
        }
        if !place_rows(source, stock, &mut open) {
            lost.push(source.title.to_string_lossy().into_owned());
        }
    }
    left_out(&mut open, &lost);
    if open.is_empty() && !lost.is_empty() {
        let mut only = Open::new();
        only.page
            .review
            .push(format!("{} does not fit this paper.", lost.join(", ")));
        return vec![only.page];
    }
    finish(open)
}

/// All rows of one schedule, or nothing.
fn place_rows(source: &mut Source, stock: &Paper, open: &mut Vec<Open>) -> bool {
    let Some(table) = source.table.as_mut() else {
        return false;
    };
    let mut table = table.edit();
    let metrics = ScheduleMetrics::new(&mut table);
    let mut font = stock.font;
    while font >= SMALLEST_TABLE {
        if let Some(parts) = table_parts(&source.item, &metrics, stock, font, open) {
            let split = parts.len() > 1;
            for (n, (i, item, bounds)) in parts.into_iter().enumerate() {
                while open.len() <= i {
                    open.push(Open::new());
                }
                let role = if split {
                    format!("{}/{}", source.id, n + 1)
                } else {
                    source.id.clone()
                };
                open[i].space.occupy(bounds);
                open[i].page.items.push((role, item));
            }
            return true;
        }
        font -= 1.;
    }
    false
}

/// Work out every part before any page is changed. None if the columns are
/// too wide at this text size.
fn table_parts(
    source: &json::Owned,
    metrics: &ScheduleMetrics<'_>,
    stock: &Paper,
    font: f64,
    open: &[Open],
) -> Option<Vec<(usize, json::Owned, Bounds)>> {
    let mut parts = Vec::new();
    let mut from = 0;
    // A whole schedule may go on any page. A long one starts on the last.
    let whole = open.iter().enumerate().find_map(|(i, o)| {
        let mut item = source.view().duplicate()?;
        let to = place_table_in(stock.area, font, &o.space, item.edit(), metrics, 0)?;
        (to >= metrics.rows() || i + 1 == open.len()).then_some((i, item, to))
    });
    let mut next = open.len();
    if let Some((i, item, to)) = whole {
        let bounds = settle_table(item, metrics);
        parts.push((i, bounds.0, bounds.1));
        from = to;
    }
    let blank = PageSpace::default();
    while from < metrics.rows() {
        if next >= GROUP_PAGES {
            return None;
        }
        let mut item = source.view().duplicate()?;
        from = place_table_in(stock.area, font, &blank, item.edit(), metrics, from)?;
        let (item, bounds) = settle_table(item, metrics);
        parts.push((next, item, bounds));
        next += 1;
    }
    Some(parts)
}

fn settle_table(mut item: json::Owned, metrics: &ScheduleMetrics<'_>) -> (json::Owned, Bounds) {
    let size = metrics.size(item.view());
    let at = item.view().xy();
    // Round the width up, so the text does not shrink to fit.
    let width = (item.view().num(c"w") * 1000.).ceil() / 1000.;
    put_box(&mut item.edit(), at, size);
    item.edit().set_number(c"w", width);
    (item, box_at(at, size))
}

fn pack_views(sources: &[&mut Source], stock: &Paper) -> Vec<Page> {
    let mut pages = Vec::new();
    for chunk in sources.chunks(4).take(GROUP_PAGES) {
        let (corners, cell) = picture_cells(stock.area, chunk.len());
        let mut page = Page::default();
        for (source, at) in chunk.iter().zip(corners) {
            let Some(mut item) = source.item.view().duplicate() else {
                continue;
            };
            put_box(&mut item.edit(), at, cell);
            page.items.push((source.id.clone(), item));
        }
        pages.push(page);
    }
    pages
}

/// What the cover shows besides the list of pages.
pub(super) struct Cover<'a> {
    pub(super) heading: Option<&'a CStr>,
    pub(super) address: bool,
    pub(super) picture: Option<&'a json::Owned>,
    pub(super) revisions: bool,
}

fn text_item(text: &CStr, size: f64, bold: bool) -> json::Owned {
    let mut item = json::Owned::empty_object();
    let mut row = item.edit();
    row.set_text(c"kind", c"text");
    row.set_text(c"text", text);
    row.set_number(c"fontSize", size);
    if bold {
        row.set_flag(c"bold", true);
    }
    item
}

/// Fit a table in this space with smaller text, then with more columns.
fn cover_table(
    pages: PlanRef<'_>,
    kind: &CStr,
    room: V,
    font: f64,
) -> Option<(json::Owned, V, bool)> {
    let mut item = json::Owned::empty_object();
    item.edit().set_text(c"kind", c"table");
    item.edit().set_text(c"table", kind);
    item.edit().set_flag(c"showTitle", true);
    let mut table = index_table(pages, PlanRef::empty(), item.view());
    let mut table = table.edit();
    let metrics = ScheduleMetrics::new(&mut table);
    let mut size = font + 2.;
    while size >= SMALLEST_TABLE {
        item.edit().set_number(c"fontSize", size);
        item.edit().unset(c"w");
        let mut need = metrics.size(item.view());
        // Leave the columns some air on a large page.
        need.x = fmin(room.x, fmax(need.x, fmin(room.x, 5.)));
        item.edit().set_number(c"w", need.x);
        let need = metrics.size(item.view());
        if need.x <= room.x + 1e-6 && need.y <= room.y + 1e-6 {
            return Some((item, need, true));
        }
        size -= 1.;
    }
    item.edit().set_number(c"fontSize", SMALLEST_TABLE);
    item.edit().unset(c"w");
    let need = metrics.size(item.view()).x;
    item.edit().set_number(c"w", need);
    let to = metrics.split(&mut item.edit(), room)?;
    let size = metrics.size(item.view());
    Some((item, size, to >= metrics.rows()))
}

/// Heading at the top, tables on one side and a picture in what is left.
/// `pages` lists the finished set, which gives the index its size.
pub(super) fn cover_page(cover: &Cover<'_>, pages: PlanRef<'_>, stock: &Paper) -> Page {
    let mut page = Page::default();
    let mut left = stock.area;
    let width = size_of(left).x;
    let large = width >= 18.;
    let mut lines = Vec::new();
    match cover.heading {
        Some(text) => lines.push((
            "heading",
            text_item(text, if large { 36. } else { 24. }, true),
        )),
        None => page
            .review
            .push("Add a project name in the title block to show it here.".to_owned()),
    }
    if cover.address {
        lines.push((
            "address",
            text_item(c"%address%", if large { 16. } else { 12. }, false),
        ));
    }
    for (role, mut item) in lines {
        item.edit().set_number(c"w", tidy(width));
        let height = sheet_note_height(pages, PlanRef::empty(), item.view());
        put_box(&mut item.edit(), left.lo, v(width, height));
        left.lo.y += height + 0.1;
        page.items.push((role.to_owned(), item));
    }
    left.lo.y += 0.2;
    let room = size_of(left);
    let beside = room.x >= 11. && cover.picture.is_some();
    let column = v(if beside { room.x * 0.45 } else { room.x }, room.y);
    let mut tables = Vec::new();
    let mut top = left.lo.y;
    let mut wide: f64 = 0.;
    let mut kinds = vec![(c"pages", "index")];
    if cover.revisions {
        kinds.push((c"revisions", "revisions"));
    }
    for (kind, role) in kinds {
        let space = v(column.x, left.hi.y - top);
        if space.y < 0.5 {
            page.review
                .push("The cover has no room for the revision table.".to_owned());
            continue;
        }
        let Some((item, size, all)) = cover_table(pages, kind, space, stock.font) else {
            page.review
                .push("The sheet index does not fit on this cover.".to_owned());
            continue;
        };
        if !all {
            page.review
                .push("Some pages do not fit in the sheet index.".to_owned());
        }
        wide = fmax(wide, size.x);
        tables.push((role, item, top, size));
        // Space for a few more pages, so the list can grow a little.
        top += size.y + if role == "index" { 1. } else { 0.4 };
    }
    for (role, mut item, y, size) in tables {
        let x = if beside { left.hi.x - wide } else { left.lo.x };
        put_box(&mut item.edit(), v(x, y), size);
        page.items.push((role.to_owned(), item));
    }
    if let Some(picture) = cover.picture {
        let area = if beside {
            Bounds {
                hi: v(left.hi.x - wide - GAP, left.hi.y),
                ..left
            }
        } else {
            Bounds {
                lo: v(left.lo.x, top),
                ..left
            }
        };
        let mut size = size_of(area);
        size.y -= CAPTION;
        size = v(fmin(size.x, size.y * 1.5), fmin(size.y, size.x / 1.5));
        if size.x >= 3. && size.y >= 2. {
            if let Some(mut item) = picture.view().duplicate() {
                let spare = v(size_of(area).x - size.x, 0.);
                put_box(&mut item.edit(), add(area.lo, mul(spare, 0.5)), size);
                page.items.push(("picture".to_owned(), item));
            }
        }
    }
    page
}
