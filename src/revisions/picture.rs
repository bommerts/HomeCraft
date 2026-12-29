//! Draws a floor or sheet of both versions with the program's own renderer,
//! side by side or laid over each other, and outlines the changes.
use super::changes::{Page, Place};
use crate::compare::Mark;
use crate::redlines::{pixel, Camera};
use crate::*;

pub(super) const GREEN: u32 = 0x529702;
pub(super) const ORANGE: u32 = 0x0079e3;
pub(super) const RED: u32 = 0x2040ef;
const BLUE: u32 = 0xea5014;
const PAPER: u32 = 0xffffff;
const SHARED: u32 = 0xb4b4b4;
/// Numbers are left off once they would cover the drawing.
const BADGES: usize = 80;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Mode {
    #[default]
    Overlay,
    Older,
    Newer,
    Both,
}

impl Mode {
    pub(super) const ALL: [Self; 4] = [Self::Overlay, Self::Older, Self::Newer, Self::Both];
}

pub(super) fn ink(mark: Mark) -> u32 {
    match mark {
        Mark::Added => GREEN,
        Mark::Changed => ORANGE,
        Mark::Removed => RED,
    }
}

/// Signs and line patterns tell the marks apart without their colors.
pub(super) fn sign(mark: Mark) -> char {
    match mark {
        Mark::Added => '+',
        Mark::Changed => '~',
        Mark::Removed => '-',
    }
}

fn pen(mark: Mark, width: i32) -> Option<gdi::Pen> {
    let w = width as u32;
    match mark {
        Mark::Added => gdi::Pen::solid(width, ink(mark)),
        Mark::Changed => gdi::Pen::pattern(width, ink(mark), &[w * 5, w * 2]),
        Mark::Removed => gdi::Pen::pattern(width, ink(mark), &[w, w * 2]),
    }
}

/// One outlined change: its number, and its place in each version.
pub(super) struct Spot {
    pub(super) number: usize,
    pub(super) mark: Mark,
    pub(super) boxes: [Option<(V, V)>; 2],
    pub(super) selected: bool,
}

impl Spot {
    fn shown(&self, side: Option<usize>) -> Option<(V, V)> {
        match side {
            Some(side) => self.boxes[side],
            None => self.boxes[1].or(self.boxes[0]),
        }
    }
}

struct Image {
    k: f64,
    center: V,
    w: i32,
    h: i32,
    pixels: Vec<u32>,
}

/// The place on show. Its corner and size cover both versions.
struct Scene {
    place: Place,
    rows: [Option<i32>; 2],
    corner: V,
    size: V,
}

pub(super) struct Pictures {
    /// The older and the newer drawing, both detached copies.
    pub(super) drawings: [json::Owned; 2],
    /// The pages to draw instead of the real ones.
    pages: [Option<json::Owned>; 2],
    scene: Option<Scene>,
    images: [Option<Image>; 2],
    pub(super) camera: Camera,
    pub(super) mode: Mode,
    /// Stretch the last picture while the wheel is still turning.
    pub(super) hurried: bool,
}

/// Camera and elevation views take long to draw and depend on this
/// computer's settings. Show their saved picture, or a box in their place.
fn drawn_pages(drawing: PlanRef<'_>) -> Option<json::Owned> {
    let mut layout = drawing.field(c"layout").duplicate()?;
    let views = |mut rows: PlanEdit<'_>| {
        for i in 0..rows.view().count() {
            let mut item = rows.at(i);
            let kind = item.view().text(c"kind").to_owned();
            if kind.as_c_str() == c"view3d" && !item.view().text(c"imageId").is_empty() {
                item.set_text(c"kind", c"image");
            } else if matches!(kind.to_bytes(), b"view3d" | b"elevation") {
                item.set_text(c"kind", c"rect");
            }
        }
    };
    let mut edit = layout.edit();
    views(edit.field(c"master"));
    let mut sheets = edit.field(c"sheets");
    for i in 0..sheets.view().count() {
        views(sheets.at(i).into_field(c"items"));
    }
    Some(layout)
}

/// Show a detached drawing while `work` runs.
///
/// # Safety
/// Run on the editor thread with no plan edit in progress. The work must not
/// dispatch messages or keep anything it borrowed.
unsafe fn with_drawing<T>(
    drawing: &mut json::Owned,
    pages: &mut Option<json::Owned>,
    side: usize,
    work: impl FnOnce() -> T,
) -> T {
    let mut swap = |drawing: &mut json::Owned| {
        if let Some(pages) = pages {
            drawing.edit().field(c"layout").swap_contents(pages);
        }
    };
    swap(drawing);
    let trial = unsafe { TrialDrawing::install(drawing.edit()) };
    app().doc.update(|mut doc| {
        // Caches of the open drawing must not answer for this one.
        doc.instance = !doc.instance ^ side as u32;
        doc
    });
    let out = work();
    std::mem::drop(trial);
    swap(drawing);
    out
}

impl Pictures {
    pub(super) fn new(mut drawings: [json::Owned; 2], mode: Mode) -> Self {
        for drawing in &mut drawings {
            // Reviewer markups are not part of either version, and the
            // renovation overlay draws other work over the plan.
            for key in [c"redlines", c"renovation", c"renovationBase"] {
                drawing.edit().unset(key);
            }
        }
        Self {
            pages: drawings.each_ref().map(|d| drawn_pages(d.view())),
            drawings,
            scene: None,
            images: [None, None],
            camera: Camera::fit(v(1., 1.)),
            mode,
            hurried: false,
        }
    }

    pub(super) fn swap(&mut self) {
        self.drawings.swap(0, 1);
        self.pages.swap(0, 1);
    }

    pub(super) fn place(&self) -> Option<Place> {
        self.scene.as_ref().map(|s| s.place)
    }

    pub(super) fn size(&self) -> Option<V> {
        self.scene.as_ref().map(|s| s.size)
    }

    /// # Safety
    /// As for `with_drawing`.
    pub(super) unsafe fn show(&mut self, place: Option<Place>, page: Option<&Page>) {
        if place == self.place() {
            return;
        }
        self.images = [None, None];
        self.scene = None;
        let (Some(place), Some(page)) = (place, page) else {
            return;
        };
        let mut rows = [None, None];
        let mut all = Bounds::default();
        for side in 0..2 {
            let Some(id) = page.ids[side].as_deref() else {
                continue;
            };
            let view = self.drawings[side].view();
            let layout = view.field(c"layout");
            if matches!(place, Place::Sheet(_)) {
                rows[side] = layout.field(c"sheets").id_index(id);
                let sheet = layout.field(c"sheets").find_id(id);
                let frame = frame_of(layout, sheet);
                grow(&mut all, v(0., 0.));
                grow(&mut all, v(frame.w, frame.h));
                continue;
            }
            rows[side] = view.field(c"levels").id_index(id);
            let Some(level) = rows[side] else { continue };
            // SAFETY: measuring only reads the installed drawing.
            let b = unsafe {
                with_drawing(
                    &mut self.drawings[side],
                    &mut self.pages[side],
                    side,
                    || {
                        let options = PlanOutputOptions::read(PlanRef::empty());
                        let _view = PlanOutput::begin(level, options, v(0., 0.), 2., 4000, 4000);
                        measure_output()
                    },
                )
            };
            if b.valid {
                grow(&mut all, b.lo);
                grow(&mut all, b.hi);
            }
        }
        let pad = if matches!(place, Place::Sheet(_)) {
            0.
        } else {
            24.
        };
        let size = add(sub(all.hi, all.lo), v(pad * 2., pad * 2.));
        let fine = |n: f64| (1. ..1e7).contains(&n);
        if all.valid && fine(size.x) && fine(size.y) {
            self.scene = Some(Scene {
                place,
                rows,
                corner: sub(all.lo, v(pad, pad)),
                size,
            });
            self.camera = Camera::fit(size);
        }
    }

    /// The part of the control one version is drawn in.
    fn panes(&self, r: tagRECT) -> Vec<(tagRECT, Option<usize>)> {
        match self.mode {
            Mode::Overlay => vec![(r, None)],
            Mode::Older => vec![(r, Some(0))],
            Mode::Newer => vec![(r, Some(1))],
            Mode::Both => {
                let half = r.right / 2;
                let left = tagRECT { right: half, ..r };
                let right = tagRECT {
                    left: half + 1,
                    ..r
                };
                vec![(left, Some(0)), (right, Some(1))]
            }
        }
    }

    /// The pane under a point, as a rectangle from zero and a point in it.
    pub(super) fn pane_at(&self, at: V, r: tagRECT) -> Option<(V, tagRECT, Option<usize>)> {
        self.panes(r).into_iter().find_map(|(p, side)| {
            let inside = at.x >= f64::from(p.left) && at.x < f64::from(p.right);
            let local = tagRECT {
                left: 0,
                top: 0,
                right: p.right - p.left,
                bottom: p.bottom,
            };
            inside.then(|| (v(at.x - f64::from(p.left), at.y), local, side))
        })
    }

    /// Drawing coordinates of a point of one pane.
    pub(super) fn point_at(&self, at: V, pane: tagRECT) -> Option<V> {
        let scene = self.scene.as_ref()?;
        let k = self.camera.density(scene.size, pane);
        Some(add(scene.corner, self.camera.from_view(at, k, pane)))
    }

    /// Pixels for each drawing unit in one pane.
    pub(super) fn scale(&self, pane: tagRECT) -> f64 {
        self.scene
            .as_ref()
            .map_or(1., |s| self.camera.density(s.size, pane))
    }

    /// Bring one change into view, with enough around it to recognize it.
    pub(super) fn focus(&mut self, (lo, hi): (V, V), r: tagRECT) {
        let Some(scene) = &self.scene else { return };
        let room = if matches!(scene.place, Place::Sheet(_)) {
            3.
        } else {
            144.
        };
        let span = v((hi.x - lo.x).max(room) * 1.6, (hi.y - lo.y).max(room) * 1.6);
        let whole = Camera::fit(scene.size).density(scene.size, r);
        let wanted = (f64::from(r.right) / span.x).min(f64::from(r.bottom) / span.y);
        self.camera = Camera {
            center: sub(mul(add(lo, hi), 0.5), scene.corner),
            zoom: (wanted / whole.max(1e-9)).clamp(1., 40.),
        };
        if self.camera.zoom <= 1. {
            self.camera = Camera::fit(scene.size);
        }
    }

    pub(super) fn whole(&mut self) {
        if let Some(scene) = &self.scene {
            self.camera = Camera::fit(scene.size);
        }
    }

    /// Whether the last picture of a side is still right for this view.
    fn fresh(image: &Image, k: f64, center: V, r: tagRECT) -> bool {
        image.w == r.right
            && image.h == r.bottom
            && (image.k - k).abs() <= k * 1e-9
            && dist(image.center, center) * k < 0.01
    }

    /// # Safety
    /// As for `with_drawing`.
    unsafe fn draw(&mut self, side: usize, r: tagRECT) {
        let Some(scene) = &self.scene else { return };
        let k = self.camera.density(scene.size, r);
        let center = add(scene.corner, self.camera.center);
        let have = self.images[side].as_ref();
        if have.is_some_and(|i| self.hurried || Self::fresh(i, k, center, r)) {
            return;
        }
        let (Some(row), place) = (scene.rows[side], scene.place) else {
            return;
        };
        if !(1..=4096).contains(&r.right) || !(1..=4096).contains(&r.bottom) {
            return;
        }
        let Some(surface) = gdi::MemorySurface::dib(r.right, -r.bottom) else {
            return;
        };
        let middle = v(f64::from(r.right) / 2., f64::from(r.bottom) / 2.);
        // SAFETY: drawing reads the installed copy and runs no callbacks.
        unsafe {
            if let Some(mut dc) = SavedDc::save(surface.dc()) {
                dc.fill(r, PAPER);
            }
            with_drawing(
                &mut self.drawings[side],
                &mut self.pages[side],
                side,
                || {
                    if matches!(place, Place::Sheet(_)) {
                        let layout = PlanRef::from_raw(plan()).field(c"layout");
                        let page = layout.field(c"sheets").at(row);
                        let sheet = frame_of(layout, page);
                        let at = |p: V| pixel(add(mul(sub(p, center), k), middle));
                        let (a, b) = (at(v(0., 0.)), at(v(sheet.w, sheet.h)));
                        let area = tagRECT {
                            left: a.x,
                            top: a.y,
                            right: b.x,
                            bottom: b.y,
                        };
                        // One missing picture must not hide the rest of a page.
                        compose_page(surface.dc(), layout, page, area, PlanRef::empty(), false);
                    } else {
                        let options = PlanOutputOptions::read(PlanRef::empty());
                        let _view = PlanOutput::begin(row, options, center, k, r.right, r.bottom);
                        render_plan(surface.dc());
                    }
                },
            );
        }
        let mut bitmap = surface.finish();
        // SAFETY: the finished bitmap has no other user.
        let pixels = unsafe { bitmap.pixels_mut() };
        self.images[side] = pixels.map(|pixels| Image {
            k,
            center,
            w: r.right,
            h: r.bottom,
            pixels: pixels.to_vec(),
        });
    }

    /// Paint the pictures and the outlines. The clip keeps each pane apart.
    ///
    /// # Safety
    /// As for `with_drawing`.
    pub(super) unsafe fn paint(
        &mut self,
        dc: &mut SavedDc,
        r: tagRECT,
        spots: &[Spot],
        names: [&str; 2],
        empty: &str,
    ) {
        dc.fill(r, PAPER);
        if self.scene.is_none() {
            let gray = dc.gray_text();
            let words: Vec<u16> = empty.encode_utf16().collect();
            dc.centered(r, gray, &words);
            return;
        }
        for (pane, side) in self.panes(r) {
            let local = tagRECT {
                left: 0,
                top: 0,
                right: pane.right - pane.left,
                bottom: pane.bottom,
            };
            for i in 0..2 {
                if side.is_none_or(|side| side == i) {
                    unsafe { self.draw(i, local) };
                }
            }
            let Some(scene) = &self.scene else { return };
            let k = self.camera.density(scene.size, local);
            let center = add(scene.corner, self.camera.center);
            let image = match side {
                Some(side) => self.images[side]
                    .as_ref()
                    .map(|i| (i.k, i.center, i.w, i.h, i.pixels.clone())),
                None => overlay(&self.images),
            };
            // SAFETY: the memory device context lives until this paint ends.
            let Some(mut inner) = (unsafe { SavedDc::save(dc.dc()) }) else {
                return;
            };
            inner.clip(pane);
            let left = f64::from(pane.left);
            let middle = v(
                left + f64::from(local.right) / 2.,
                f64::from(local.bottom) / 2.,
            );
            let at = |p: V| pixel(add(mul(sub(p, center), k), middle));
            if let Some((was, from, w, h, pixels)) = &image {
                let half = v(f64::from(*w) / 2. / was, f64::from(*h) / 2. / was);
                let (a, b) = (at(sub(*from, half)), at(add(*from, half)));
                let place = tagRECT {
                    left: a.x,
                    top: a.y,
                    right: b.x.max(a.x + 1),
                    bottom: b.y.max(a.y + 1),
                };
                if let Some(image) = gdi::Dib32::top_down(*w, *h, pixels) {
                    inner.stretch(place, image);
                }
            }
            outline(&mut inner, spots, side, &at);
            if let Some(side) = side {
                let words: Vec<u16> = names[side].encode_utf16().collect();
                let row = scene.rows[side];
                let words = if row.is_some() {
                    words
                } else {
                    "Not in this version".encode_utf16().collect()
                };
                inner.transparent();
                use_dialog_font(&mut inner);
                inner.text_at(
                    tagPOINT {
                        x: pane.left + 6,
                        y: 4,
                    },
                    0x505050,
                    &words,
                );
            }
            std::mem::drop(inner);
            if side == Some(1) && self.mode == Mode::Both {
                let line = tagRECT {
                    left: pane.left - 1,
                    right: pane.left,
                    ..r
                };
                dc.fill(line, 0x808080);
            }
        }
    }
}

fn outline(dc: &mut SavedDc, spots: &[Spot], side: Option<usize>, at: &impl Fn(V) -> tagPOINT) {
    let Some(font) = gdi::UiFont::new(-11, 0, 600, false, false, 5) else {
        return;
    };
    let shown = |spot: &Spot| spot.shown(side);
    let badges = spots.iter().filter(|s| shown(s).is_some()).count() <= BADGES;
    // The selected change goes on top of the others.
    for front in [false, true] {
        for spot in spots.iter().filter(|s| s.selected == front) {
            let Some((lo, hi)) = shown(spot) else {
                continue;
            };
            let (a, b) = (at(lo), at(hi));
            let pad = if front { 6 } else { 4 };
            let box_ = tagRECT {
                left: a.x.min(b.x) - pad,
                top: a.y.min(b.y) - pad,
                right: a.x.max(b.x) + pad,
                bottom: a.y.max(b.y) + pad,
            };
            let corners = [
                (box_.left, box_.top),
                (box_.right, box_.top),
                (box_.right, box_.bottom),
                (box_.left, box_.bottom),
                (box_.left, box_.top),
            ]
            .map(|(x, y)| tagPOINT { x, y });
            if let Some(pen) = pen(spot.mark, if front { 3 } else { 2 }) {
                if let Some(mut stroke) = dc.pen(&pen) {
                    stroke.transparent();
                    stroke.line(&corners);
                }
            }
            if front {
                let outer = tagRECT {
                    left: box_.left - 3,
                    top: box_.top - 3,
                    right: box_.right + 3,
                    bottom: box_.bottom + 3,
                };
                dc.frame(outer, BLUE);
            }
            if badges || front {
                let words: Vec<u16> = format!("{}{}", sign(spot.mark), spot.number)
                    .encode_utf16()
                    .collect();
                let wide = 7 * words.len() as i32 + 6;
                let tag = tagRECT {
                    left: box_.left,
                    top: box_.top - 14,
                    right: box_.left + wide,
                    bottom: box_.top,
                };
                dc.fill(tag, ink(spot.mark));
                dc.transparent();
                if let Some(mut run) = dc.font(&font) {
                    run.style(PAPER, 6, None);
                    run.draw(
                        tagPOINT {
                            x: (tag.left + tag.right) / 2,
                            y: tag.top,
                        },
                        &words,
                    );
                }
            }
        }
    }
}

/// Lay two pictures of the same view over each other. Lines of both are
/// gray. Lines of one are in its color, and dotted if only the older has them.
fn overlay(images: &[Option<Image>; 2]) -> Option<(f64, V, i32, i32, Vec<u32>)> {
    let view = |i: &Image| (i.k, i.center, i.w, i.h);
    let (one, side) = match images {
        [Some(a), Some(b)] if a.w == b.w && a.h == b.h && a.pixels.len() == b.pixels.len() => {
            let (k, center, w, h) = view(b);
            let pixels = blend(Some(&a.pixels), Some(&b.pixels), w);
            return Some((k, center, w, h, pixels));
        }
        [_, Some(b)] => (b, 1),
        [Some(a), None] => (a, 0),
        [None, None] => return None,
    };
    let (k, center, w, h) = view(one);
    let pixels = if side == 0 {
        blend(Some(&one.pixels), None, w)
    } else {
        blend(None, Some(&one.pixels), w)
    };
    Some((k, center, w, h, pixels))
}

/// A bitmap pixel holds red in the high byte. A drawing color holds blue.
const fn pixel_color(ink: u32) -> u32 {
    (ink & 0xff) << 16 | ink & 0xff00 | ink >> 16 & 0xff
}

fn blend(old: Option<&[u32]>, new: Option<&[u32]>, width: i32) -> Vec<u32> {
    let dark = |p: u32| {
        let (r, g, b) = (p >> 16 & 0xff, p >> 8 & 0xff, p & 0xff);
        r * 3 + g * 6 + b < 2100
    };
    let count = old.or(new).map_or(0, <[u32]>::len);
    let width = width.max(1) as usize;
    let at =
        |list: Option<&[u32]>, i: usize| list.is_some_and(|l| l.get(i).is_some_and(|&p| dark(p)));
    (0..count)
        .map(|i| match (at(old, i), at(new, i)) {
            (true, true) => SHARED,
            (false, true) => pixel_color(GREEN),
            (true, false) => {
                let (x, y) = (i % width, i / width);
                if (x + y) % 4 < 2 {
                    pixel_color(RED)
                } else {
                    0xf6c8c0
                }
            }
            _ => PAPER,
        })
        .collect()
}

fn use_dialog_font(dc: &mut SavedDc) {
    // SAFETY: the editor keeps its font until it exits, and the saved state
    // puts the previous font back.
    unsafe { SelectObject(dc.dc(), app().font.get()) };
}

/// The meaning of the signs and lines, for people who cannot rely on color.
pub(super) fn legend(dc: &mut SavedDc, r: tagRECT, font: i64) {
    let colors = ui_colors();
    dc.fill(r, colors.chrome);
    dc.transparent();
    // SAFETY: the dialog keeps its font until it closes, and the saved state
    // puts the previous font back.
    unsafe { SelectObject(dc.dc(), font as *mut c_void) };
    let y = (r.top + r.bottom) / 2;
    let mut x = r.left + 2;
    for (mark, name) in [
        (Mark::Added, "Added"),
        (Mark::Removed, "Removed"),
        (Mark::Changed, "Changed"),
    ] {
        if let Some(pen) = pen(mark, 2) {
            if let Some(mut stroke) = dc.pen(&pen) {
                stroke.transparent();
                stroke.line(&[tagPOINT { x, y }, tagPOINT { x: x + 24, y }]);
            }
        }
        let words: Vec<u16> = format!("{} {name}", sign(mark)).encode_utf16().collect();
        let size = dc.measure_label(&words).unwrap_or_default();
        dc.text_at(
            tagPOINT {
                x: x + 29,
                y: y - size.cy / 2,
            },
            colors.text,
            &words,
        );
        x += 29 + size.cx + 14;
    }
}

/// The page a place shows, from the lists of the report.
pub(super) fn page_of<'a>(
    place: Place,
    floors: &'a [Page],
    sheets: &'a [Page],
) -> Option<&'a Page> {
    match place {
        Place::Floor(i) => floors.get(i),
        Place::Sheet(i) => sheets.get(i),
        Place::Project => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_leave_out_redlines_and_the_renovation_overlay() {
        let text = br#"{"levels":[{"id":"L"}],"redlines":{},"renovation":{"print":true},"renovationBase":{"data":"x"}}"#;
        let drawings = [(), ()].map(|()| json::Owned::from_bytes(text).unwrap());
        let made = Pictures::new(drawings, Mode::Overlay);
        assert!(made.drawings.iter().all(|d| d.view().count() == 1));
    }

    #[test]
    fn overlay_tells_older_newer_and_shared_lines_apart() {
        let (w, k) = (0x00ff_ffff, 0);
        let old = [w, k, k, w, k, k, k, k];
        let new = [w, w, k, k, w, w, w, w];
        let out = blend(Some(&old), Some(&new), 8);
        assert_eq!((out[0], out[2], out[3]), (PAPER, SHARED, 0x0002_9752));
        // Older lines are dotted, so they differ in more than color.
        assert_eq!(out[4], 0x00ef_4020);
        assert_ne!(out[4], out[6]);
        assert_eq!(blend(None, None, 0).len(), 0);
        let signs = [Mark::Added, Mark::Changed, Mark::Removed].map(sign);
        assert_eq!(signs, ['+', '~', '-']);
    }
}
