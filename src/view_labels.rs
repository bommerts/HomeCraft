//! Object Labels by View: automatic labels whose text depends on whether the
//! object is seen in a plan, an elevation or a section. Only the choices are
//! stored. The text and its place are worked out whenever a view is drawn.
use crate::smart_macros::{FactsMark, Labels, Subject, Template, View};
use crate::*;
use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, CString},
    rc::Rc,
};

mod config;
mod dialog;
mod place;
mod plan_view;
mod sight;

pub(crate) use config::{
    label_templates, normalize_view_labels, set_label_templates, MAX_TEMPLATE,
};
pub(crate) use dialog::show;
pub(crate) use plan_view::{plan_label_size, plan_labels, shows_plan_labels};
pub(crate) use sight::{camera_view, live_labels, shows_sight_labels, sight_labels};

use config::{is_mark, Choice, Class, ClassInfo, Config, Style, CLASSES};
use place::{Board, Spot, Target};

/// Most labels of one kind of object in one view.
const MAX_LABELS: usize = 4_096;
const MAX_LINES: usize = 12;
const MAX_LINE: usize = 100;
/// Height of a line of text, in text heights.
const LINE: f64 = 1.25;
/// Labels smaller than this on the screen cannot be read.
pub(crate) const LEAST_PIXELS: f64 = 4.;

/// One label with its place. In a plan, y points down the sheet. In an
/// elevation or a section, x runs to the right and y is the height.
#[derive(Clone)]
pub(crate) struct ViewLabel {
    /// Lines from top to bottom.
    pub(crate) lines: Vec<CString>,
    pub(crate) center: V,
    pub(crate) angle: f64,
    /// Text height.
    pub(crate) size: f64,
    /// A thin line from the object to a label that had to move away.
    pub(crate) lead: Option<[V; 2]>,
}

impl ViewLabel {
    /// The center of each line, from the top. `down` is the direction in
    /// which lines follow each other: 1 if y grows downward, or else -1.
    pub(crate) fn rows(&self, down: f64) -> impl Iterator<Item = (V, &CStr)> {
        let first = (self.lines.len() as f64 - 1.) * -0.5;
        self.lines.iter().enumerate().map(move |(i, line)| {
            let y = (first + i as f64) * LINE * self.size * down;
            (add(self.center, rotate(v(0., y), self.angle)), line.as_c_str())
        })
    }
}

/// Text that is ready to be placed.
struct Words {
    lines: Vec<CString>,
    /// Width and height.
    extent: V,
}

impl Words {
    fn new(text: &str, size: f64) -> Option<Self> {
        let mut lines: Vec<CString> = Vec::new();
        for line in text.lines() {
            if lines.len() == MAX_LINES {
                break;
            }
            let mut kept: String = line
                .trim_end()
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_LINE)
                .collect();
            if line.trim_end().chars().nth(MAX_LINE).is_some() {
                kept.push_str("...");
            }
            lines.push(CString::new(kept).unwrap_or_default());
        }
        while lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
        if lines.is_empty() {
            return None;
        }
        let width = lines
            .iter()
            .map(|line| paper_width(line, false, false))
            .fold(0., f64::max);
        Some(Self {
            extent: v(width * size, lines.len() as f64 * LINE * size),
            lines,
        })
    }

    /// A label at the chosen place, with a line back to its object if the
    /// label had to move well away.
    fn label(self, spot: Spot, size: f64, target: Option<Target>) -> ViewLabel {
        let lead = target.and_then(|target| {
            let target = target.nearest(spot.at);
            let local = rotated(sub(target, spot.at), spot.axis);
            let half = mul(self.extent, 0.5);
            let edge = v(
                clamp(local.x, -half.x, half.x),
                clamp(local.y, -half.y, half.y),
            );
            let start = add(
                spot.at,
                add(mul(spot.axis, edge.x), mul(perp(spot.axis), edge.y)),
            );
            (dist(start, target) > size * 2.5).then_some([start, target])
        });
        ViewLabel {
            lines: self.lines,
            center: spot.at,
            angle: atan2(spot.axis.y, spot.axis.x),
            size,
            lead,
        }
    }
}

/// A vector along an axis and across it.
fn rotated(p: V, axis: V) -> V {
    v(dot(p, axis), dot(p, perp(axis)))
}

/// Read along a line without turning the text upside down.
fn upright(u: V) -> V {
    if u.x < -1e-6 || (u.x <= 1e-6 && u.y > 0.) {
        mul(u, -1.)
    } else {
        u
    }
}

/// Kinds with little room to move are placed first.
const ORDER: [Class; 12] = [
    Class::Floors,
    Class::Doors,
    Class::Windows,
    Class::Openings,
    Class::Beams,
    Class::Stairs,
    Class::Cabinets,
    Class::Objects,
    Class::Walls,
    Class::Roofs,
    Class::Slabs,
    Class::Rooms,
];

/// The enabled labels of one view, with rows that are looked up once.
struct Book<'a> {
    plan: PlanRef<'a>,
    labels: Labels<'a>,
    size: f64,
    /// Templates that can be read. A mistake in one leaves out its labels.
    templates: Vec<(&'static ClassInfo, Template)>,
    walls: HashMap<&'a CStr, PlanRef<'a>>,
    levels: HashMap<&'a CStr, PlanRef<'a>>,
    three: bool,
}

impl<'a> Book<'a> {
    fn open(plan: PlanRef<'a>, view: View) -> Option<Self> {
        let stored = plan.settings().field(config::FIELD);
        if stored.field(config::name_of(view)).is_null() {
            return None;
        }
        let three = view != View::Plan;
        if !layer_visible(plan, c"text", three) {
            return None;
        }
        let style = Style::read(plan.settings(), view);
        let mut templates: Vec<_> = CLASSES
            .iter()
            .zip(&style.rows)
            .filter(|(_, choice)| choice.on)
            .filter_map(|(info, choice)| Some((info, Template::read(&choice.text).ok()?)))
            .collect();
        templates.sort_by_key(|(info, _)| ORDER.iter().position(|&c| c == info.class));
        if templates.is_empty() {
            return None;
        }
        let by_id = |group: &CStr| {
            let mut rows = HashMap::new();
            for row in plan.field(group).children() {
                rows.entry(row.id()).or_insert(row);
            }
            rows
        };
        Some(Self {
            plan,
            labels: Labels::new(plan, view),
            size: style.size,
            templates,
            walls: by_id(c"walls"),
            levels: by_id(c"levels"),
            three,
        })
    }

    fn wall(&self, opening: PlanRef<'_>) -> Option<PlanRef<'a>> {
        self.walls.get(opening.text(c"wallId")).copied()
    }

    fn level(&self, id: &CStr) -> Option<PlanRef<'a>> {
        self.levels.get(id).copied()
    }

    /// The floor an object belongs to.
    fn level_of(&self, info: &ClassInfo, row: PlanRef<'a>) -> Option<PlanRef<'a>> {
        match info.class {
            Class::Floors => Some(row),
            Class::Doors | Class::Windows | Class::Openings => {
                self.level(self.wall(row)?.text(c"levelId"))
            }
            _ => self.level(row.text(c"levelId")),
        }
    }

    /// Whether the view shows the object at all.
    fn shown(&self, group: &CStr, row: PlanRef<'a>) -> bool {
        let layer = match group.to_bytes() {
            // A room shows if either its floor or its name does.
            b"roomTags" if !self.three => {
                return [c"rooms", c"room-labels"]
                    .iter()
                    .any(|layer| item_visible(self.plan, group, row, layer, false))
            }
            b"roomTags" => c"rooms",
            // A floor has no layer of its own.
            b"levels" => return true,
            _ => group_layer_name(self.labels.library(), self.plan, group, row),
        };
        item_visible(self.plan, group, row, layer, self.three)
    }

    /// Objects of one kind that the view shows, on one floor or on all.
    fn subjects(&self, info: &'static ClassInfo, floor: Option<PlanRef<'a>>) -> Vec<Subject<'a>> {
        let mut found: Vec<_> = if info.class == Class::Rooms {
            let levels = self.plan.field(c"levels").children();
            levels
                .filter(|level| floor.is_none_or(|floor| floor.same_node(*level)))
                .flat_map(|level| self.labels.rooms(level.id()))
                .collect()
        } else {
            let group = info.group();
            self.plan
                .field(group)
                .children()
                .filter(|&row| {
                    floor.is_none_or(|floor| {
                        self.level_of(info, row)
                            .is_some_and(|own| own.same_node(floor))
                    })
                })
                .filter(|&row| info.holds(self.labels.library(), row))
                .map(|row| self.labels.subject(group, row))
                .collect()
        };
        found.retain(|subject| {
            // The planes of a dormer follow the layer of the dormer.
            let owner = subject.row().text(c"dormerId");
            if subject.group() == c"roofPlanes" && !owner.is_empty() {
                let dormer = self.plan.field(c"dormers").find_id(owner);
                return self.shown(c"dormers", dormer);
            }
            self.shown(subject.group(), subject.row())
        });
        found
    }

    fn words(&self, template: &Template, subject: &Subject<'a>, level: &'a CStr) -> Option<Words> {
        Words::new(&self.labels.text(template, subject, level), self.size)
    }
}

/// The corners of a closed outline.
fn outline(points: PlanRef<'_>) -> Vec<V> {
    points.children().take(4096).map(PlanRef::xy).collect()
}

/// A point well inside a closed outline.
fn middle(ring: &[V]) -> V {
    let area = (0..ring.len())
        .map(|i| cross(ring[i], ring[(i + 1) % ring.len()]))
        .sum::<f64>()
        * 0.5;
    label_point(ring, area)
}

#[cfg(test)]
mod tests;
