//! Turns a decoded layout into sheets of the plans that it shows. A box is
//! placed as a live view only when its link and position were decoded. Every
//! other box becomes a labeled frame that says why it is empty.
use super::*;
use crate::binary_plan::layout_pages::{
    DetailView, Frame, LayoutFile, Outline, Page, ViewBox, ViewKey, ViewLink,
};
use crate::layout::{scales, side_title};

const MAX_SHEETS: usize = 128;
const MAX_ITEMS: usize = 2048;

/// A plan of the project while its sheets and pictures are being added.
pub(super) struct PlanDoc {
    /// Its position in the review list.
    pub(super) asset: usize,
    pub(super) path: String,
    pub(super) plan: ProjectPlan,
    pub(super) sheets: usize,
    pub(super) numbered: u32,
    template: bool,
    /// Details copied from other plans, by their plan and id there.
    copies: HashMap<(usize, CString), CString>,
}

impl PlanDoc {
    pub(super) fn new(asset: usize, path: String, plan: ProjectPlan) -> Self {
        Self {
            asset,
            path,
            plan,
            sheets: 0,
            numbered: 0,
            template: false,
            copies: HashMap::new(),
        }
    }
}

#[derive(Default)]
pub(super) struct SheetReport {
    pub(super) sheets: usize,
    pub(super) boxes: usize,
    pub(super) linked: usize,
    pub(super) lines: usize,
    pub(super) texts: usize,
    /// Reasons and how often each one applied.
    pub(super) notes: BTreeMap<String, usize>,
    pub(super) plans: BTreeSet<usize>,
}

impl SheetReport {
    fn note(&mut self, text: &str) {
        self.note_many(text, 1);
    }

    fn note_many(&mut self, text: &str, n: usize) {
        if n > 0 {
            *self.notes.entry(text.to_owned()).or_default() += n;
        }
    }
}

/// How many trailing folders and names two paths share.
fn shared_tail(a: &str, b: &str) -> usize {
    let parts = |path: &str| -> Vec<String> {
        path.split(['/', '\\'])
            .rev()
            .map(str::to_lowercase)
            .collect()
    };
    parts(a)
        .iter()
        .zip(&parts(b))
        .take_while(|(a, b)| a == b)
        .count()
}

/// The text fields that mean the same in a HomeCraft sheet.
fn sheet_fields(text: &str) -> (String, bool) {
    const FIELDS: [(&str, &str); 14] = [
        ("%layout.title%", "%sheet_name%"),
        ("%layout.label%", "%sheet_number%"),
        ("%layout.number%", "%sheet_number%"),
        ("%layout.page_label%", "%sheet_number%"),
        ("%sheet.number%", "%sheet_number%"),
        ("%page.label%", "%sheet_number%"),
        ("%client.name%", "%client%"),
        ("%designer.name%", "%designer%"),
        ("%project.name%", "%project%"),
        ("%project.address%", "%address%"),
        ("%date.short%", "%date%"),
        ("%date.long%", "%date%"),
        ("%date.medium%", "%date%"),
        ("%drawing.scale%", "%scale%"),
    ];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut unknown = false;
    'text: while let Some(at) = rest.find('%') {
        out += &rest[..at];
        rest = &rest[at..];
        for (from, to) in FIELDS {
            if rest
                .get(..from.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(from))
            {
                out += to;
                rest = &rest[from.len()..];
                continue 'text;
            }
        }
        if let Some(end) = rest[1..].find('%').map(|n| n + 2) {
            let name = &rest[1..end - 1];
            if !name.is_empty() && !name.contains(char::is_whitespace) {
                unknown = true;
                out += &rest[..end];
                rest = &rest[end..];
                continue;
            }
        }
        out.push('%');
        rest = &rest[1..];
    }
    (out + rest, unknown)
}

/// A `#` in a page label stands for a number that counts the pages with the
/// same label.
fn page_numbers(pages: &[Page]) -> Vec<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    pages
        .iter()
        .map(|page| {
            let n = counts.entry(&page.label).or_default();
            *n += 1;
            page.label.replacen('#', &n.to_string(), 1)
        })
        .collect()
}

fn item(kind: &CStr, at: V, size: V) -> json::Owned {
    let mut item = json::Owned::empty_object();
    let mut edit = item.edit();
    edit.set_text(c"kind", kind);
    edit.set_xy(at);
    edit.set_number(c"w", size.x);
    edit.set_number(c"h", size.y);
    item
}

fn text_item(text: &str, frame: Frame, font: f64, align: &CStr) -> json::Owned {
    let mut item = item(c"text", frame.at, frame.size);
    let mut edit = item.edit();
    edit.set_text(c"text", &c_text(text));
    edit.set_number(c"fontSize", font);
    edit.set_text(c"align", align);
    item
}

fn outline_items(outline: &Outline, out: &mut Vec<json::Owned>) {
    let points = &outline.points;
    let styled = |mut row: json::Owned| {
        row.edit().set_number(c"weight", 0.25);
        row.edit().set_text(c"color", c"#000000");
        row
    };
    if let [a, b, c, d, e] = points[..] {
        let level = |p: V, q: V| (p.x - q.x).abs() < 1e-6 || (p.y - q.y).abs() < 1e-6;
        let square = level(a, b) && level(b, c) && level(c, d) && level(d, a);
        if square && dist(a, e) < 1e-6 && (a.x - c.x).abs() > 0.05 && (a.y - c.y).abs() > 0.05 {
            let corner = v(fmin(a.x, c.x), fmin(a.y, c.y));
            let size = v((a.x - c.x).abs(), (a.y - c.y).abs());
            out.push(styled(item(c"rect", corner, size)));
            return;
        }
    }
    for pair in points.windows(2) {
        out.push(styled(item(c"line", pair[0], sub(pair[1], pair[0]))));
    }
}

/// The nearest printed scale, and whether it is the original one.
fn sheet_scale(divisor: f64) -> (CString, bool) {
    let best = scales
        .iter()
        .min_by(|a, b| {
            let off = |s: f64| (s / divisor).ln().abs();
            off(a.divisor).total_cmp(&off(b.divisor))
        })
        .expect("the list of scales is fixed");
    (
        best.name.text().to_owned(),
        (best.divisor / divisor - 1.).abs() < 0.002,
    )
}

/// The least position of any wall along a direction.
fn first_wall(drawing: PlanRef<'_>, dir: V) -> Option<f64> {
    drawing
        .field(c"walls")
        .children()
        .flat_map(|wall| [wall.point(c"a"), wall.point(c"b")])
        .map(|p| dot(p, dir))
        .min_by(f64::total_cmp)
}

struct Builder<'a> {
    layout: &'a LayoutFile,
    /// The document for each linked plan, or why there is none.
    links: Vec<Result<usize, String>>,
    docs: &'a mut [PlanDoc],
    report: SheetReport,
}

impl Builder<'_> {
    fn plan_of(&self, b: &ViewBox) -> Option<usize> {
        self.links.get(b.plan?)?.as_ref().ok().copied()
    }

    /// Views of a building must be in the file of that building. Details
    /// can be copied, so they follow the other views.
    fn home(&self, page: usize, main: usize) -> usize {
        let mut votes = vec![0; self.docs.len()];
        for b in self.layout.boxes.iter().filter(|b| b.page == page) {
            let building = !matches!(b.view, ViewLink::Detail(..) | ViewLink::Unknown);
            if let Some(doc) = self.plan_of(b).filter(|_| building) {
                votes[doc] += 1;
            }
        }
        let most = votes.iter().max().copied().unwrap_or(0);
        if most == 0 {
            main
        } else {
            votes.iter().position(|&n| n == most).unwrap_or(main)
        }
    }

    /// The id of a detail in the target document, copied there if needed.
    fn detail(&mut self, home: usize, source: usize, key: &ViewKey) -> Option<(CString, DetailView)> {
        let detail = self.docs[source]
            .plan
            .details
            .iter()
            .find(|d| d.key.as_ref() == Some(key))?
            .clone();
        if source == home {
            return Some((detail.id.clone(), detail));
        }
        let place = (source, detail.id.clone());
        if let Some(id) = self.docs[home].copies.get(&place) {
            return Some((id.clone(), detail));
        }
        let mut copy = self.docs[source]
            .plan
            .drawing
            .view()
            .field(c"cadBlockDefs")
            .find_id(&detail.id)
            .duplicate()?;
        copy.edit().unset(c"id");
        let mut drawing = self.docs[home].plan.drawing.edit();
        if drawing.view().field(c"cadBlockDefs").count() >= 4096 {
            return None;
        }
        let mut def = drawing.append_entity(c"cadBlockDefs", None);
        let id = def.view().id().to_owned();
        def.merge(copy);
        self.docs[home].copies.insert(place, id.clone());
        Some((id, detail))
    }

    /// A live view, or the reason that the box cannot have one.
    fn view(&mut self, b: &ViewBox, home: usize) -> Result<json::Owned, String> {
        let frame = b
            .frame
            .ok_or("The position of this view could not be read")?;
        let link = b
            .plan
            .ok_or("This view is not linked to a plan in the layout")?;
        let source = self.links[link].clone()?;
        let mut row = item(c"plan", frame.at, frame.size);
        let mut edit = row.edit();
        edit.set_flag(c"showTitle", b.labeled);
        if source != home && !matches!(b.view, ViewLink::Detail(..) | ViewLink::Unknown) {
            return Err(format!(
                "This view shows another plan: {}",
                leaf(&self.docs[source].path)
            ));
        }
        if !self.docs[source].plan.building
            && !matches!(b.view, ViewLink::Detail(..) | ViewLink::Unknown)
        {
            return Err("The linked plan has no building that could be converted".into());
        }
        let shift = self.docs[source].plan.shift;
        match b.view {
            ViewLink::Floor(floor, window) => {
                let plan = &self.docs[source].plan;
                let level = plan
                    .floors
                    .iter()
                    .find(|(n, _)| *n == floor)
                    .map(|(_, id)| id.clone())
                    .ok_or("The floor of this view could not be matched")?;
                let drawing = plan.drawing.view();
                let name = drawing.field(c"levels").find_id(&level).text(c"name");
                let (scale, exact) = sheet_scale(window.divisor);
                edit.set_text(c"title", &crate::layout::floor_title(name));
                edit.set_text(c"levelId", &level);
                edit.set_text(c"scale", &scale);
                edit.set_number(c"cx", window.center.x - shift.x);
                edit.set_number(c"cy", window.center.y - shift.y);
                self.check_scale(exact);
            }
            ViewLink::Detail(key, window) => {
                let (id, detail) = self
                    .detail(home, source, &key)
                    .ok_or("The linked CAD detail is missing or could not be converted")?;
                let (scale, exact) = sheet_scale(window.divisor);
                self.docs[home].numbered += 1;
                let number = self.docs[home].numbered.to_string();
                edit.set_text(c"detailId", &id);
                edit.set_text(c"detailNumber", &c_text(&number));
                edit.set_text(c"title", &detail.name);
                edit.set_text(c"scale", &scale);
                edit.set_number(c"cx", window.center.x - detail.origin.x);
                edit.set_number(c"cy", window.center.y - detail.origin.y);
                self.check_scale(exact);
            }
            ViewLink::Section {
                right,
                forward,
                center,
                divisor,
                near,
                depth,
            } => {
                let center = v(center.x - dot(shift, right), center.y);
                let near = near - dot(shift, forward);
                let (scale, exact) = sheet_scale(divisor);
                edit.set_text(c"kind", c"elevation");
                edit.set_text(c"scale", &scale);
                edit.set_number(c"cx", center.x);
                edit.set_number(c"cy", center.y);
                self.check_scale(exact);
                let sides = [
                    (c"front", v(0., -1.)),
                    (c"back", v(0., 1.)),
                    (c"left", v(1., 0.)),
                    (c"right", v(-1., 0.)),
                ];
                let side = sides.iter().find(|(_, dir)| dist(*dir, forward) < 1e-6);
                let drawing = self.docs[home].plan.drawing.view();
                let outside = depth.is_none()
                    && first_wall(drawing, forward).is_none_or(|wall| near < wall - 12.);
                if let (Some((side, _)), true) = (side, outside) {
                    edit.set_text(c"side", side);
                    edit.set_text(c"title", side_title(side));
                    return Ok(row);
                }
                let base = add(mul(forward, near), mul(right, center.x));
                let half = mul(right, frame.size.x * divisor / 2.);
                let drawing = &mut self.docs[home].plan.drawing;
                let index = drawing.view().field(c"cameras").count();
                let name = c_text(&format!("Layout Section {}", index + 1));
                let mut camera = drawing.edit().into_new_entity(c"cameras", None);
                camera.set_text(c"name", &name);
                camera.set_text(c"kind", c"orthographic");
                camera.set_text(c"view", c"section");
                camera.set_number(c"fov", frame.size.y * divisor);
                camera.set_flag(c"fit", false);
                camera.set_flag(c"poche", true);
                set_camera_point(&mut camera, c"position", sub(base, mul(forward, 24.)), center.y);
                set_camera_point(&mut camera, c"target", add(base, mul(forward, 100.)), center.y);
                let mut section = json::Owned::empty_object();
                let mut line = section.edit();
                line.set_point(c"a", add(base, half));
                line.set_point(c"b", sub(base, half));
                line.set_number(c"look", 1.);
                if let Some(depth) = depth {
                    line.set_number(c"backClip", depth);
                }
                camera.replace(c"section", section);
                crate::layout::link_sheet_source(edit.reborrow(), camera.view());
                edit.set_text(c"title", &name);
            }
            ViewLink::Camera {
                eye,
                forward,
                fov,
                offset,
            } => {
                let eye = V3 {
                    x: eye.x - shift.x,
                    z: eye.z - shift.y,
                    ..eye
                };
                let target = plus(eye, times(forward, 240.));
                let drawing = &mut self.docs[home].plan.drawing;
                let index = drawing.view().field(c"cameras").count();
                let name = c_text(&format!("Layout Camera {}", index + 1));
                let mut camera = drawing.edit().into_new_entity(c"cameras", None);
                camera.set_text(c"name", &name);
                camera.set_text(c"kind", c"perspective");
                camera.set_text(c"view", c"overview");
                camera.set_number(c"fov", clamp(fov, 1., 170.));
                set_camera_point(&mut camera, c"position", v(eye.x, eye.z), eye.y);
                set_camera_point(&mut camera, c"target", v(target.x, target.z), target.y);
                edit.set_text(c"kind", c"view3d");
                edit.set_text(c"style", c"image");
                crate::layout::link_sheet_source(edit.reborrow(), camera.view());
                edit.set_text(c"title", &name);
                self.report
                    .note("3D view uses HomeCraft's own colors and light");
                if offset > 0.1 * fmin(frame.size.x, frame.size.y) {
                    self.report
                        .note("cropped 3D view is centered in its frame");
                }
            }
            ViewLink::Unknown => {
                return Err("This kind of view could not be read".into());
            }
        }
        Ok(row)
    }

    fn check_scale(&mut self, exact: bool) {
        if !exact {
            self.report
                .note("view uses the nearest HomeCraft scale, so it shows a little more or less");
        }
    }

    fn page_items(&mut self, page: usize, home: usize) -> Vec<json::Owned> {
        let layout = self.layout;
        let mut items = Vec::new();
        for b in layout.boxes.iter().filter(|b| b.page == page) {
            self.report.boxes += 1;
            match self.view(b, home) {
                Ok(item) => {
                    self.report.linked += 1;
                    items.push(item);
                }
                Err(reason) => {
                    self.report.note(&reason);
                    if let Some(frame) = b.frame {
                        let mut empty = item(c"rect", frame.at, frame.size);
                        empty.edit().set_flag(c"dash", true);
                        items.push(empty);
                        let label = Frame {
                            at: add(frame.at, v(0.1, fmax(0., frame.size.y / 2. - 0.2))),
                            size: v(fmax(0.3, frame.size.x - 0.2), 0.5),
                        };
                        let text = format!("View not imported. {reason}.");
                        items.push(text_item(&text, label, 8., c"center"));
                    }
                }
            }
        }
        for note in layout.notes.iter().filter(|n| n.page == page) {
            let (text, unknown) = sheet_fields(&note.text);
            if unknown {
                self.report
                    .note("text keeps a field that HomeCraft does not fill in");
            }
            // Fonts differ in width, so leave a single line some room.
            let single = !text.contains('\n') && note.frame.size.y < note.font / 72. * 2.;
            let mut frame = note.frame;
            if single {
                let extra = frame.size.x * 0.25;
                frame.size.x += extra;
                frame.at.x -= extra / 2.;
            }
            let align = if single { c"center" } else { c"left" };
            items.push(text_item(&text, frame, note.font, align));
            self.report.texts += 1;
        }
        for outline in layout.outlines.iter().filter(|o| o.page == page) {
            let area = |p: &V| {
                (-0.01..=layout.paper.x + 0.01).contains(&p.x)
                    && (-0.01..=layout.paper.y + 0.01).contains(&p.y)
            };
            if !outline.points.iter().any(area) {
                self.report.note("line outside the paper was left out");
                continue;
            }
            outline_items(outline, &mut items);
            self.report.lines += 1;
        }
        if let Some(omitted) = layout.omitted.get(&page) {
            let report = &mut self.report;
            report.note_many("picture or PDF placed on a sheet was left out", omitted.pictures);
            report.note_many("CAD shape could not be read", omitted.shapes);
            report.note_many("text block could not be read", omitted.notes);
            report.note_many("other layout object was left out", omitted.other);
        }
        if items.len() > MAX_ITEMS {
            self.report
                .note_many("item over the limit for one sheet was left out", items.len() - MAX_ITEMS);
            items.truncate(MAX_ITEMS);
        }
        items
    }

    fn array(items: Vec<json::Owned>) -> json::Owned {
        let mut list = json::Owned::empty_array();
        for item in items {
            list.edit().append_owned(item);
        }
        list
    }

    fn build(&mut self, main: usize, project: &str) {
        let layout = self.layout;
        let numbers = page_numbers(&layout.pages);
        let (paper_name, exact) = nearest_paper(layout.paper);
        if !layout.paper_known {
            self.report
                .note("The paper size could not be read, so 24 x 36 is used");
        } else if !exact {
            self.report
                .note("The nearest HomeCraft paper size is used");
        }
        let orientation = if layout.paper.y > layout.paper.x {
            c"portrait"
        } else {
            c"landscape"
        };
        let mut templates: HashMap<usize, bool> = HashMap::new();
        for page in 1..layout.page_count() {
            let info = layout.pages.get(page);
            let used = layout.boxes.iter().any(|b| b.page == page)
                || layout.outlines.iter().any(|o| o.page == page)
                || layout.notes.iter().any(|n| n.page == page)
                || layout.omitted.contains_key(&page)
                || info.is_some_and(|p| !p.label.is_empty() || !p.title.is_empty());
            if !used {
                continue;
            }
            let home = self.home(page, main);
            if self.docs[home].sheets >= MAX_SHEETS {
                self.report.note("sheet over the limit of 128 was left out");
                continue;
            }
            // The template goes in once for each file. A second layout can
            // have a different one, so its items go on its own sheets.
            let own_template = *templates.entry(home).or_insert_with(|| {
                let first = !self.docs[home].template;
                self.docs[home].template = true;
                first
            });
            if own_template && self.docs[home].plan.drawing.view().field(c"layout").is_null() {
                let master = Self::array(self.page_items(0, home));
                let mut setup = json::Owned::empty_object();
                let mut edit = setup.edit();
                edit.replace(c"master", master);
                edit.default_array(c"sheets");
                let mut defaults = edit.ensure_object(c"defaults");
                defaults.set_text(c"paper", paper_name);
                defaults.set_text(c"orientation", orientation);
                defaults.set_text(c"strip", c"none");
                defaults.set_number(c"margin", 0.25);
                edit.ensure_object(c"titleBlock")
                    .set_text(c"project", &c_text(project));
                self.docs[home].plan.drawing.edit().replace(c"layout", setup);
            }
            let mut items = if own_template {
                Vec::new()
            } else {
                self.page_items(0, home)
            };
            items.extend(self.page_items(page, home));
            items.truncate(MAX_ITEMS);
            let mut sheet = json::Owned::empty_object();
            let mut edit = sheet.edit();
            let number = numbers
                .get(page)
                .filter(|n| !n.is_empty())
                .cloned()
                .unwrap_or_else(|| page.to_string());
            edit.set_text(c"number", &c_text(&number));
            edit.set_flag(c"customNumber", true);
            let title = info.map_or("", |p| p.title.trim());
            let title = if title.is_empty() {
                format!("Page {page}")
            } else {
                title.to_owned()
            };
            edit.set_text(c"name", &c_text(&title));
            if let Some(note) = info.map(|p| p.note.trim()).filter(|n| !n.is_empty()) {
                edit.set_text(c"description", &c_text(note));
            }
            edit.set_text(c"paper", paper_name);
            edit.set_text(c"orientation", orientation);
            edit.replace(c"items", Self::array(items));
            let doc = &mut self.docs[home];
            doc.plan
                .drawing
                .edit()
                .into_field(c"layout")
                .into_field(c"sheets")
                .append_owned(sheet);
            doc.sheets += 1;
            self.report.sheets += 1;
            self.report.plans.insert(home);
        }
    }
}

/// The paper with the closest sides, and whether they are the same.
fn nearest_paper(size: V) -> (&'static CStr, bool) {
    let (short, long) = (fmin(size.x, size.y), fmax(size.x, size.y));
    let off = |p: &PaperSize| (p.w - short).abs() + (p.h - long).abs();
    let best = crate::layout::paper
        .iter()
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .expect("the list of paper sizes is fixed");
    (best.id.text(), off(best) < 0.05)
}

/// Add the sheets of one layout to the plans. `missing` gives the reason
/// for a linked plan that is not among them.
pub(super) fn add_sheets(
    layout: &LayoutFile,
    docs: &mut [PlanDoc],
    main: usize,
    project: &str,
    missing: impl Fn(&str) -> String,
) -> SheetReport {
    let links = layout
        .plans
        .iter()
        .map(|path| {
            docs.iter()
                .enumerate()
                .map(|(i, doc)| (shared_tail(path, &doc.path), std::cmp::Reverse(i)))
                .max()
                .filter(|(shared, _)| *shared > 0)
                .map(|(_, i)| i.0)
                .ok_or_else(|| missing(path))
        })
        .collect();
    let mut builder = Builder {
        layout,
        links,
        docs,
        report: SheetReport::default(),
    };
    builder.build(main, project);
    builder.report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_labels_count_their_own_group() {
        let page = |label: &str| Page {
            label: label.into(),
            ..Page::default()
        };
        let pages = ["00", "A-10#", "A-10#", "S-1", "A-20#", "A-10#", ""].map(page);
        assert_eq!(
            page_numbers(&pages),
            ["00", "A-101", "A-102", "S-1", "A-201", "A-103", ""]
        );
    }

    #[test]
    fn known_fields_are_renamed_and_others_stay() {
        assert_eq!(
            sheet_fields("%LAYOUT.TITLE% 50% %client.fax% %"),
            ("%sheet_name% 50% %client.fax% %".into(), true)
        );
        assert_eq!(sheet_fields("100%"), ("100%".into(), false));
    }

    #[test]
    fn scales_and_paper_say_when_they_differ() {
        assert_eq!(sheet_scale(48.), (c"1/4".to_owned(), true));
        assert_eq!(sheet_scale(51.2), (c"1:50".to_owned(), false));
        assert_eq!(nearest_paper(v(24., 18.)), (c"arch-c", true));
        assert_eq!(nearest_paper(v(35., 24.)), (c"arch-d", false));
    }

    #[test]
    fn plans_match_by_the_longest_shared_path() {
        assert_eq!(shared_tail("C:\\Jobs\\A\\House.plan", "Projects/A/house.plan"), 2);
        assert_eq!(shared_tail("a/One.plan", "a/Two.plan"), 0);
    }

    #[test]
    fn outlines_become_boxes_or_lines() {
        let square = [v(1., 1.), v(3., 1.), v(3., 2.), v(1., 2.), v(1., 1.)];
        let mut out = Vec::new();
        outline_items(&Outline { page: 0, points: square.to_vec() }, &mut out);
        assert_eq!(out.len(), 1);
        assert!(out[0].view().is(c"kind", c"rect") && out[0].view().num(c"w") == 2.);
        outline_items(&Outline { page: 0, points: square[..3].to_vec() }, &mut out);
        assert_eq!(out.len(), 3);
        assert!(out[2].view().is(c"kind", c"line") && out[2].view().num(c"h") == 1.);
    }
}
