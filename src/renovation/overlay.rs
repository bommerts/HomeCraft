//! Draw the comparison over a floor plan. Demolition is dashed, new work is
//! hatched or heavy, and altered work is dash-dotted, so a black and white
//! print reads the same as the colors on screen.
use super::classify::{Model, Row, Shape, State};
use super::store::View;
use crate::*;
use std::{collections::HashMap, ffi::CStr};

const RED: u32 = 0x2040ef;
const GREEN: u32 = 0x529702;
const ORANGE: u32 = 0x0079e3;
const BLUE: u32 = 0xea5014;
/// Strokes in one paint. A plan that needs more is too small to read.
const STROKES: usize = 120_000;

const DASH: &[f64] = &[8., 5.];
const DASH_DOT: &[f64] = &[12., 4., 2., 4.];
const HATCH: f64 = 6.;

type Line = [tagPOINT; 2];

fn pixel(p: V) -> tagPOINT {
    tagPOINT {
        x: p.x.round().clamp(-1e6, 1e6) as i32,
        y: p.y.round().clamp(-1e6, 1e6) as i32,
    }
}

/// The part of a line inside the view, as fractions of its length.
fn clip(a: V, b: V, size: V) -> Option<(f64, f64)> {
    let (d, margin) = (sub(b, a), 4.);
    let (mut from, mut to) = (0f64, 1f64);
    for (start, step, end) in [(a.x, d.x, size.x), (a.y, d.y, size.y)] {
        if step.abs() < 1e-9 {
            if start < -margin || start > end + margin {
                return None;
            }
            continue;
        }
        let (p, q) = ((-margin - start) / step, (end + margin - start) / step);
        from = from.max(p.min(q));
        to = to.min(p.max(q));
    }
    (from < to).then_some((from, to))
}

struct Pencil<'a> {
    dc: &'a mut SavedDc,
    size: V,
    left: usize,
    scale: f64,
}

impl Pencil<'_> {
    fn stroke(&mut self, lines: &[Line], width: i32, ink: u32) {
        let count = lines.len().min(self.left);
        self.left -= count;
        let width = (f64::from(width) * self.scale).round().max(1.) as i32;
        let Some(pen) = gdi::Pen::solid(width, ink) else { return };
        let Some(stroke) = self.dc.pen(&pen) else { return };
        if app().printing.get() {
            // The PDF writer reads single lines from the printed page.
            for line in &lines[..count] {
                stroke.line(line);
            }
        } else {
            stroke.segments(&lines[..count]);
        }
    }

    fn edges(shape: &[V], closed: bool) -> impl Iterator<Item = (V, V)> + '_ {
        let ends = shape.iter().skip(1).chain(shape.first().filter(|_| closed));
        shape.iter().copied().zip(ends.copied())
    }

    fn outline(&mut self, shape: &[V], closed: bool, width: i32, ink: u32) {
        let lines: Vec<Line> = Self::edges(shape, closed)
            .filter_map(|(a, b)| {
                let (from, to) = clip(a, b, self.size)?;
                let at = |t| pixel(add(a, mul(sub(b, a), t)));
                Some([at(from), at(to)])
            })
            .collect();
        self.stroke(&lines, width, ink);
    }

    /// Dashes are drawn one by one, so every printer and zoom shows them.
    fn dashes(&mut self, shape: &[V], closed: bool, pattern: &[f64], width: i32, ink: u32) {
        let pattern: Vec<f64> = pattern.iter().map(|n| n * self.scale).collect();
        let period: f64 = pattern.iter().sum();
        let mut lines: Vec<Line> = vec![];
        for (a, b) in Self::edges(shape, closed) {
            let length = dist(a, b);
            let Some((from, to)) = clip(a, b, self.size).filter(|_| length > 0.) else {
                continue;
            };
            let (stop, at) = (to * length, |t: f64| pixel(add(a, mul(sub(b, a), t / length))));
            let mut start = (from * length / period).floor() * period;
            while start < stop && lines.len() < self.left {
                let mut t = start;
                for (i, &step) in pattern.iter().enumerate() {
                    if i % 2 == 0 && t < stop {
                        lines.push([at(t.max(0.)), at((t + step).min(stop))]);
                    }
                    t += step;
                }
                start += period;
            }
        }
        self.stroke(&lines, width, ink);
    }

    /// Fill a shape with diagonal lines.
    fn hatch(&mut self, shape: &[V], ink: u32) {
        let step = HATCH * self.scale;
        let key = |p: V| p.x + p.y;
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for &p in shape {
            lo = lo.min(key(p));
            hi = hi.max(key(p));
        }
        let (lo, hi) = (lo.max(0.), hi.min(self.size.x + self.size.y));
        let mut lines: Vec<Line> = vec![];
        let mut c = (lo / step).ceil() * step;
        while c < hi && lines.len() < self.left {
            let mut hits: Vec<V> = Self::edges(shape, true)
                .filter(|&(a, b)| (key(a) <= c) != (key(b) <= c))
                .map(|(a, b)| add(a, mul(sub(b, a), (c - key(a)) / (key(b) - key(a)))))
                .collect();
            hits.sort_by(|a, b| a.x.total_cmp(&b.x));
            for pair in hits.chunks_exact(2) {
                if let Some((from, to)) = clip(pair[0], pair[1], self.size) {
                    let at = |t| pixel(add(pair[0], mul(sub(pair[1], pair[0]), t)));
                    lines.push([at(from), at(to)]);
                }
            }
            c += step;
        }
        self.stroke(&lines, 1, ink);
    }

    fn sample(&mut self, kind: State, shape: &[V], closed: bool, solid: bool, inks: &Inks) {
        match kind {
            State::Demolish => self.dashes(shape, closed, DASH, 2, inks.old),
            State::New => {
                if closed && solid {
                    self.hatch(shape, inks.new);
                }
                self.outline(shape, closed, 2, inks.new);
            }
            State::Altered => self.dashes(shape, closed, DASH_DOT, 2, inks.altered),
            State::Remain => self.outline(shape, closed, 1, inks.text),
        }
    }
}

struct Inks {
    old: u32,
    new: u32,
    altered: u32,
    text: u32,
    paper: u32,
}

impl Inks {
    fn current() -> Self {
        let editor = app();
        let dark = !editor.printing.get()
            // SAFETY: only colors are read from the live preferences.
            && plan_palette(unsafe { PlanRef::from_raw(editor.prefs.get()) }).dark;
        let (text, back) = if dark { (0xe0e0e0, 0x302c2b) } else { (0x202020, 0xffffff) };
        if editor.monochrome.get() {
            return Self { old: text, new: text, altered: text, text, paper: back };
        }
        Self { old: RED, new: GREEN, altered: ORANGE, text, paper: back }
    }
}

/// # Safety
/// Lend a live drawing context for the current floor view.
pub(super) unsafe fn draw(
    dc: *mut c_void,
    plan: PlanRef<'_>,
    model: &Model,
    view: View,
    focus: Option<&CStr>,
) {
    let editor = app();
    let floor = plan.field(c"levels").at(editor.level.get()).id();
    // SAFETY: the caller lends the context for this paint.
    let Some(mut dc) = (unsafe { SavedDc::save(dc) }) else { return };
    dc.transparent();
    let size = v(f64::from(editor.width.get()), f64::from(editor.height.get()));
    let scale = if editor.printing.get() { 1. } else { f64::from(editor.dpi.get().max(96)) / 96. };
    let inks = Inks::current();
    let mut pencil = Pencil { dc: &mut dc, size, left: STROKES, scale };
    let mut layers: HashMap<&CStr, bool> = HashMap::new();
    let mut paint = |pencil: &mut Pencil<'_>, row: &Row, shapes: &[Shape], kind| {
        for shape in shapes {
            let points: Vec<V> = shape.points.iter().map(|&p| screen(p)).collect();
            pencil.sample(kind, &points, shape.closed, row.group == 0, &inks);
        }
    };
    if view != View::Off {
        for row in model.rows.iter().filter(|r| r.floor.as_c_str() == floor) {
            let shown = *layers
                .entry(&row.layer)
                .or_insert_with(|| layer_visible(plan, &row.layer, false));
            if !shown {
                continue;
            }
            if view.shows_old() {
                paint(&mut pencil, row, &row.old, State::Demolish);
            }
            if view.shows_work() {
                let kind = if row.state == State::New { State::New } else { State::Altered };
                paint(&mut pencil, row, &row.work, kind);
            }
        }
    }
    if let Some(row) = focus.and_then(|id| model.rows.iter().find(|r| r.id.as_c_str() == id)) {
        if row.floor.as_c_str() == floor {
            for shape in row.old.iter().chain(&row.work) {
                let points: Vec<V> = shape.points.iter().map(|&p| screen(p)).collect();
                pencil.outline(&points, shape.closed, 4, BLUE);
            }
        }
    }
    if view != View::Off {
        legend(&mut pencil, view, &inks);
    }
}

fn legend(pencil: &mut Pencil<'_>, view: View, inks: &Inks) {
    let mut rows: Vec<(State, &str)> = vec![];
    if view.shows_old() {
        rows.push((State::Demolish, "To be demolished"));
    }
    if view.shows_work() {
        rows.push((State::New, "New"));
        rows.push((State::Altered, "Altered"));
    }
    let title = match view {
        View::Existing => "Existing condition",
        View::Demolition => "Demolition",
        View::Proposed => "Proposed work",
        _ => "Existing and proposed",
    };
    let k = pencil.scale;
    let height = |n: f64| (n * k).round();
    let Some(font) = gdi::UiFont::new(-height(11.) as i32, 0, 400, false, false, 5) else {
        return;
    };
    let on_screen = !app().printing.get();
    let mut words = vec![title];
    words.extend(rows.iter().map(|r| r.1));
    if view.uses_existing() && on_screen {
        words.push("New work is hidden. Edits still change the proposed drawing.");
    }
    let texts: Vec<Vec<u16>> = words.iter().map(|w| w.encode_utf16().collect()).collect();
    let Some(run) = pencil.dc.font(&font) else { return };
    let widths: Vec<f64> =
        texts.iter().map(|t| run.measure(t).map_or(0., |s| f64::from(s.cx))).collect();
    std::mem::drop(run);
    let (line, pad, swatch) = (height(16.), height(6.), height(26.));
    let indent = |i: usize| if (1..=rows.len()).contains(&i) { swatch + pad } else { 0. };
    let wide = widths.iter().enumerate().map(|(i, w)| w + indent(i)).fold(0., f64::max);
    let size = v(wide + 2. * pad, line * words.len() as f64 + 2. * pad);
    // Leave a view alone that is too small to hold the legend.
    if size.x + 20. * k > pencil.size.x || size.y + 20. * k > pencil.size.y {
        return;
    }
    // The axis marker stands in the lower left corner.
    let corner = sub(sub(pencil.size, size), v(10. * k, 10. * k));
    let (lo, hi) = (pixel(corner), pixel(add(corner, size)));
    let frame = tagRECT { left: lo.x, top: lo.y, right: hi.x, bottom: hi.y };
    pencil.dc.rectangle(frame, inks.text, inks.paper);
    pencil.dc.transparent();
    for (i, text) in texts.iter().enumerate() {
        let top = corner.y + pad + line * i as f64;
        if let Some((kind, _)) = i.checked_sub(1).and_then(|i| rows.get(i)) {
            let a = v(corner.x + pad, top + 3. * k);
            let b = add(a, v(swatch, 9. * k));
            pencil.sample(*kind, &[a, v(b.x, a.y), b, v(a.x, b.y)], true, true, inks);
        }
        if let Some(mut run) = pencil.dc.font(&font) {
            run.style(inks.text, 0, None);
            run.draw(pixel(v(corner.x + pad + indent(i), top)), text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_cut_to_the_view_before_they_are_dashed() {
        let size = v(100., 50.);
        assert_eq!(clip(v(10., 10.), v(20., 10.), size), Some((0., 1.)));
        assert_eq!(clip(v(0., 200.), v(20., 200.), size), None);
        let (from, to) = clip(v(-1e7, 10.), v(1e7, 10.), size).unwrap();
        assert!((to - from) * 2e7 < 110.);
        let surface = gdi::MemorySurface::dib(100, -50).unwrap();
        // SAFETY: the surface outlives the saved state.
        let mut dc = unsafe { SavedDc::save(surface.dc()) }.unwrap();
        let mut pencil = Pencil { dc: &mut dc, size, left: 1000, scale: 1. };
        pencil.dashes(&[v(-1e7, 10.), v(1e7, 10.)], false, DASH, 1, 0xffffff);
        // Only about nine dashes fit the view, however long the line is.
        assert!((985..=995).contains(&pencil.left));
        pencil.hatch(&[v(0., 0.), v(1e6, 0.), v(1e6, 1e6), v(0., 1e6)], 0xffffff);
        assert!(pencil.left > 900);
    }
}
