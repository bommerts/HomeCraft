//! Dimensioned diagrams for the existing inspector preview pane.
//! Geometry stays in drawing units until the final mapping to the pane.
use crate::*;
use std::ffi::CString;

pub(crate) fn caption(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub(crate) fn key(text: impl Into<String>) -> CString {
    CString::new(text.into()).unwrap_or_default()
}

pub(crate) fn warning() -> u32 {
    if ui_colors().dark {
        0x8585ff
    } else {
        0x2424b8
    }
}

pub(crate) fn panel(
    dc: &mut SavedDc,
    mut r: tagRECT,
    title: &str,
    message: &str,
    alert: bool,
) -> Option<tagRECT> {
    let colors = ui_colors();
    dc.fill(r, colors.field);
    dc.transparent();
    let margin = (dc.text_height() / 2).max(4);
    r.left += margin;
    r.right -= margin;
    r.top += margin;
    r.bottom -= margin;
    if !title.is_empty() {
        r.top = dc.wrapped_heading(r, colors.text, &caption(title))? + margin;
    }
    if !message.is_empty() {
        let ink = if alert { warning() } else { colors.text };
        r.bottom = dc.diagram_caption(r, ink, &caption(message), true)? - margin;
    }
    (r.bottom > r.top && r.right > r.left).then_some(r)
}

pub(crate) fn split(r: tagRECT, fraction: f64) -> (tagRECT, tagRECT) {
    let y = r.top + ((r.bottom - r.top) as f64 * fraction).round() as i32;
    (tagRECT { bottom: y - 2, ..r }, tagRECT { top: y + 2, ..r })
}

#[derive(Clone, Copy)]
pub(crate) struct Plot {
    center: V,
    origin: V,
    scale: f64,
}

impl Plot {
    pub(crate) fn fit(r: tagRECT, points: impl IntoIterator<Item = V>) -> Option<Self> {
        let mut bounds = Bounds::default();
        for point in points {
            if point.x.is_finite() && point.y.is_finite() {
                geometry::grow(&mut bounds, point);
            }
        }
        if !bounds.valid || r.bottom <= r.top || r.right <= r.left {
            return None;
        }
        let size = sub(bounds.hi, bounds.lo);
        let sx = f64::from(r.right - r.left) / size.x.max(0.1);
        let sy = f64::from(r.bottom - r.top) / size.y.max(0.1);
        Some(Self {
            center: mul(add(bounds.lo, bounds.hi), 0.5),
            origin: v(
                f64::from(r.left + r.right) / 2.,
                f64::from(r.top + r.bottom) / 2.,
            ),
            scale: sx.min(sy) * 0.92,
        })
    }

    pub(crate) fn at(self, q: V) -> tagPOINT {
        let p = add(self.origin, mul(sub(q, self.center), self.scale));
        tagPOINT {
            x: p.x.round().clamp(-1e6, 1e6) as i32,
            y: p.y.round().clamp(-1e6, 1e6) as i32,
        }
    }

    pub(crate) fn polygon(self, dc: &mut SavedDc, points: &[V], ink: u32, fill: u32) {
        dc.polygon(
            &points.iter().map(|&p| self.at(p)).collect::<Vec<_>>(),
            ink,
            fill,
        );
    }

    pub(crate) fn line(self, dc: &mut SavedDc, a: V, b: V, ink: u32, width: i32) {
        let from = self.at(a);
        let to = self.at(b);
        if width > 1 {
            if let Some(pen) = Pen::solid(width, ink) {
                if let Some(stroke) = dc.pen(&pen) {
                    stroke.segment(from, to);
                    return;
                }
            }
        }
        dc.line(from, to, ink);
    }

    pub(crate) fn dot(self, dc: &mut SavedDc, q: V, ink: u32, radius: i32) {
        let p = self.at(q);
        dc.ellipse(
            tagRECT {
                left: p.x - radius,
                top: p.y - radius,
                right: p.x + radius + 1,
                bottom: p.y + radius + 1,
            },
            ink,
            ink,
        );
    }

    pub(crate) fn label(self, dc: &mut SavedDc, q: V, ink: u32, text: &str) {
        let p = self.at(q);
        let h = dc.text_height();
        dc.centered(
            tagRECT {
                left: p.x - 70,
                top: p.y - h,
                right: p.x + 70,
                bottom: p.y + h,
            },
            ink,
            &caption(text),
        );
    }
}
