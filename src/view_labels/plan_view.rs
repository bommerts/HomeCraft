//! Labels on a floor plan.
use super::*;

/// Whether the open floor plan has any automatic labels to draw.
pub(crate) fn shows_plan_labels(plan: PlanRef<'_>) -> bool {
    plan.settings().has(config::FIELD) && Style::read(plan.settings(), View::Plan).any()
}

/// Text height of the labels on a plan.
pub(crate) fn plan_label_size(plan: PlanRef<'_>) -> f64 {
    Style::read(plan.settings(), View::Plan).size
}

/// Objects that a label placed by hand already describes.
fn labeled_by_hand<'a>(plan: PlanRef<'a>, level: &CStr) -> HashSet<&'a CStr> {
    plan.field(c"annotations")
        .children()
        .filter(|note| note.is(c"levelId", level))
        .filter(|note| {
            matches!(
                note.text(c"kind").to_bytes(),
                b"label" | b"callout" | b"note" | b"text"
            )
        })
        .map(|note| note.field(c"target").id())
        .filter(|id| !id.is_empty())
        .collect()
}

/// Places beside a straight object: along it first, then farther away.
fn beside(a: V, b: V, half: f64, extent: V, slide: &[f64], spots: &mut Vec<Spot>) {
    let u = unit(sub(b, a));
    let axis = upright(u);
    let n = perp(u);
    let center = mul(add(a, b), 0.5);
    for ring in 0..5 {
        let away = half + 2.5 + extent.y * 0.5 + f64::from(ring) * (extent.y + 3.);
        for (i, &shift) in slide.iter().enumerate() {
            for (side, bias) in [(1., 0.), (-1., 0.5)] {
                spots.push(Spot {
                    at: add(center, add(mul(u, shift), mul(n, side * away))),
                    axis,
                    cost: f64::from(ring) * 12. + i as f64 * 2. + bias,
                });
            }
        }
    }
}

/// Places inside an outline, nearest to its middle first.
fn within(ring: &[V], extent: V, spots: &mut Vec<Spot>) {
    let center = middle(ring);
    let b = ring_bounds(ring);
    let half = mul(sub(b.hi, b.lo), 0.5);
    let mid = mul(add(b.lo, b.hi), 0.5);
    let reach = fmax(1., length(half));
    let points = (-5..=5)
        .flat_map(|i| (-4..=4).map(move |j| v(f64::from(j) / 5., f64::from(i) / 6.)))
        .map(|p| add(mid, v(p.x * half.x, p.y * half.y)));
    // Below the middle comes first, since room names use the middle.
    let near = (0..4).map(|k| add(center, v(0., f64::from(k) * (extent.y + 2.))));
    for at in near.chain(points) {
        let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
            .map(|(x, y)| add(at, v(x * extent.x, y * extent.y)));
        let outside = corners.iter().filter(|&&p| !contains(ring, p)).count();
        spots.push(Spot::level(
            at,
            dist(at, center) / reach * 20. + outside as f64 * 15.,
        ));
    }
}

/// Places on and around a single point.
pub(super) fn around(at: V, half: V, extent: V, spots: &mut Vec<Spot>) {
    spots.push(Spot::level(at, 0.));
    for ring in 0..4 {
        let more = f64::from(ring);
        let y = half.y + extent.y * 0.5 + 2.5 + more * (extent.y + 3.);
        let x = half.x + extent.x * 0.5 + 2.5 + more * (extent.y + 3.);
        for (k, shift) in [v(0., y), v(0., -y), v(x, 0.), v(-x, 0.)]
            .into_iter()
            .enumerate()
        {
            spots.push(Spot::level(
                add(at, shift),
                4. + more * 12. + k as f64 * 0.5,
            ));
        }
    }
}

/// Labels for one floor. The obstacles are the captions already drawn.
pub(crate) fn plan_labels(
    plan: PlanRef<'_>,
    level: PlanRef<'_>,
    obstacles: &[FrameLabelBox],
) -> Vec<ViewLabel> {
    let Some(book) = Book::open(plan, View::Plan) else {
        return Vec::new();
    };
    // Take the floor from this plan so its name lives as long as the labels.
    let Some(level) = book.level(level.id()) else {
        return Vec::new();
    };
    let floor = level.id();
    let by_hand = labeled_by_hand(plan, floor);
    let mut board = Board::default();
    for &b in obstacles {
        board.add(b);
    }
    for wall in plan.field(c"walls").children() {
        if wall.is(c"levelId", floor) {
            board.add(FrameLabelBox {
                center: mul(add(wall.point(c"a"), wall.point(c"b")), 0.5),
                axis: unit(wall.direction()),
                half_width: length(wall.direction()) * 0.5,
                half_height: wall.num(c"thickness") * 0.5,
                wall: true,
            });
        }
    }
    let mut out = Vec::new();
    let mut spots = Vec::new();
    for (info, template) in &book.templates {
        let subjects = book.subjects(info, Some(level));
        let free = subjects.iter().filter(|subject| {
            let id = subject.row().id();
            id.is_empty() || !by_hand.contains(id)
        });
        for subject in free.take(MAX_LABELS) {
            let Some(words) = book.words(template, subject, floor) else {
                continue;
            };
            let row = subject.row();
            let extent = words.extent;
            spots.clear();
            let target = match info.class {
                Class::Walls | Class::Beams => {
                    let (a, b) = (row.point(c"a"), row.point(c"b"));
                    let span = dist(a, b);
                    let wide = if info.class == Class::Walls {
                        row.num(c"thickness")
                    } else {
                        row.num(c"width")
                    };
                    let slide = [0., 0.2, -0.2, 0.35, -0.35].map(|t| t * span);
                    beside(a, b, wide * 0.5, extent, &slide, &mut spots);
                    Some(Target::point(mul(add(a, b), 0.5)))
                }
                Class::Doors | Class::Windows | Class::Openings => {
                    let Some(wall) = book.wall(row) else {
                        continue;
                    };
                    let u = unit(wall.direction());
                    let at = wall.along(row.num(c"offset"));
                    let half = mul(u, fmax(row.num(c"width"), 1.) * 0.5);
                    let slide = [0., extent.x * 0.5, extent.x * -0.5];
                    beside(
                        sub(at, half),
                        add(at, half),
                        wall.num(c"thickness") * 0.5,
                        extent,
                        &slide,
                        &mut spots,
                    );
                    Some(Target::point(at))
                }
                Class::Rooms if subject.ring().len() >= 3 => {
                    within(subject.ring(), extent, &mut spots);
                    None
                }
                Class::Roofs | Class::Slabs => {
                    let points = row.field(if info.class == Class::Roofs {
                        c"outline"
                    } else {
                        c"pts"
                    });
                    let ring = outline(points);
                    if ring.len() < 3 {
                        continue;
                    }
                    within(&ring, extent, &mut spots);
                    None
                }
                Class::Cabinets | Class::Objects => {
                    let turned = unit(rotate(v(1., 0.), row.num(c"rotation")));
                    let (w, d) = (row.num(c"width"), row.num(c"depth"));
                    let half = v(
                        fabs(turned.x) * w + fabs(turned.y) * d,
                        fabs(turned.y) * w + fabs(turned.x) * d,
                    );
                    let half = mul(half, 0.5);
                    around(row.xy(), half, extent, &mut spots);
                    Some(Target { at: row.xy(), half })
                }
                Class::Stairs => {
                    around(row.xy(), V::default(), extent, &mut spots);
                    Some(Target::point(row.xy()))
                }
                Class::Rooms | Class::Floors => continue,
            };
            out.extend(board.label(words, book.size, &spots, target));
        }
    }
    out
}
