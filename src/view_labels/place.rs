//! Finds a clear place for each label among everything already drawn.
use super::*;
use std::{cell::Cell, collections::HashMap};

/// Size of one search cell, in inches.
const CELL: f64 = 48.;
/// Boxes covering more cells than this are checked for every label.
const WIDE: i64 = 256;
/// Overlap tests one view may spend on finding places.
const WORK: usize = 3_000_000;

const TEXT_PENALTY: f64 = 100.;
const WALL_PENALTY: f64 = 8.;

/// Boxes that labels should not cover, in the units of the view.
#[derive(Default)]
pub(super) struct Board {
    boxes: Vec<FrameLabelBox>,
    cells: HashMap<(i64, i64), Vec<u32>>,
    wide: Vec<u32>,
    work: Cell<usize>,
}

/// One place a label could go. Lower costs are tried in preference.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    pub(super) at: V,
    pub(super) axis: V,
    pub(super) cost: f64,
}

/// What a line from a label points to: the closest part of an object.
#[derive(Clone, Copy)]
pub(super) struct Target {
    pub(super) at: V,
    /// Half of the width and height of the object.
    pub(super) half: V,
}

impl Target {
    pub(super) fn point(at: V) -> Self {
        Self {
            at,
            half: V::default(),
        }
    }

    pub(super) fn nearest(self, p: V) -> V {
        let Self { at, half } = self;
        v(
            clamp(p.x, at.x - half.x, at.x + half.x),
            clamp(p.y, at.y - half.y, at.y + half.y),
        )
    }
}

impl Spot {
    pub(super) fn level(at: V, cost: f64) -> Self {
        Self {
            at,
            axis: v(1., 0.),
            cost,
        }
    }
}

fn cells(b: &FrameLabelBox) -> Option<[i64; 4]> {
    let x = fabs(b.axis.x) * b.half_width + fabs(b.axis.y) * b.half_height;
    let y = fabs(b.axis.y) * b.half_width + fabs(b.axis.x) * b.half_height;
    let ends = [b.center.x - x, b.center.y - y, b.center.x + x, b.center.y + y];
    ends.iter()
        .all(|n| n.is_finite() && n.abs() < 1e9)
        .then(|| ends.map(|n| (n / CELL).floor() as i64))
}

impl Board {
    pub(super) fn add(&mut self, b: FrameLabelBox) {
        let Some([x0, y0, x1, y1]) = cells(&b) else {
            return;
        };
        let index = self.boxes.len() as u32;
        self.boxes.push(b);
        if (x1 - x0 + 1) * (y1 - y0 + 1) > WIDE {
            self.wide.push(index);
            return;
        }
        for x in x0..=x1 {
            for y in y0..=y1 {
                self.cells.entry((x, y)).or_default().push(index);
            }
        }
    }

    fn penalty(&self, b: &FrameLabelBox, limit: f64) -> f64 {
        let Some([x0, y0, x1, y1]) = cells(b) else {
            return f64::INFINITY;
        };
        let mut total = 0.;
        let mut seen: Vec<u32> = Vec::new();
        let inside = (x0..=x1)
            .flat_map(|x| (y0..=y1).map(move |y| (x, y)))
            .take(WIDE as usize)
            .filter_map(|cell| self.cells.get(&cell))
            .flatten();
        for &i in inside.chain(&self.wide) {
            self.work.set(self.work.get() + 1);
            let other = &self.boxes[i as usize];
            if !note_overlap(*b, *other) || seen.contains(&i) {
                continue;
            }
            seen.push(i);
            total += if other.wall { WALL_PENALTY } else { TEXT_PENALTY };
            if total >= limit {
                break;
            }
        }
        total
    }

    /// The best of the possible places, which then counts as taken.
    pub(super) fn place(&mut self, size: V, spots: &[Spot]) -> Option<Spot> {
        let mut best: Option<(f64, Spot)> = None;
        for spot in spots {
            let limit = best.map_or(f64::INFINITY, |(score, _)| score);
            if spot.cost >= limit {
                continue;
            }
            let b = Self::label_box(spot, size);
            // Keep big views responsive: later labels take their first place.
            let penalty = if self.work.get() > WORK {
                0.
            } else {
                self.penalty(&b, limit - spot.cost)
            };
            let score = spot.cost + penalty;
            if score < limit {
                best = Some((score, *spot));
            }
        }
        let (_, spot) = best?;
        self.add(Self::label_box(&spot, size));
        Some(spot)
    }

    /// A label at the best of the possible places. A line back to its object
    /// is left out where it would run through other text.
    pub(super) fn label(
        &mut self,
        words: Words,
        size: f64,
        spots: &[Spot],
        target: Option<Target>,
    ) -> Option<ViewLabel> {
        let spot = self.place(words.extent, spots)?;
        let mut label = words.label(spot, size, target);
        label.lead = label.lead.filter(|&ends| self.clear(ends));
        Some(label)
    }

    /// Whether a line from the edge of a label crosses no other text.
    fn clear(&self, [from, to]: [V; 2]) -> bool {
        let u = unit(sub(to, from));
        // Step out of the margin of the label itself.
        let from = add(from, mul(u, 2.));
        let line = FrameLabelBox {
            center: mul(add(from, to), 0.5),
            axis: u,
            half_width: dist(from, to) * 0.5,
            half_height: 0.1,
            wall: false,
        };
        self.boxes
            .iter()
            .all(|other| other.wall || !note_overlap(line, *other))
    }

    fn label_box(spot: &Spot, size: V) -> FrameLabelBox {
        FrameLabelBox {
            center: spot.at,
            axis: spot.axis,
            half_width: size.x * 0.5 + 1.,
            half_height: size.y * 0.5 + 1.,
            wall: false,
        }
    }
}
