//! Labels in elevations and sections. An object gets a label where the view
//! shows it: on the cut, or facing the view with nothing in front of it.
use super::*;
use std::cell::RefCell;

/// Objects one view may test for something in front of them.
const MAX_TESTS: usize = 200_000;

/// A straight look at the building, level with the ground.
struct Sight<'a> {
    /// Directions on the plan: to the right of the view, and away from it.
    right: V,
    forward: V,
    view: View,
    cuts: Cuts,
    /// The line of a section, with whether it stops at its ends.
    line: Option<(V, V, bool)>,
    walls: Vec<Blocker<'a>>,
    roofs: Vec<(PlanRef<'a>, Vec<V>)>,
    tests: std::cell::Cell<usize>,
}

struct Blocker<'a> {
    row: PlanRef<'a>,
    a: V,
    u: V,
    length: f64,
    base: f64,
}

/// Where a view cuts or shows an object, and where its label could go.
struct Seen {
    spots: Vec<Spot>,
    /// Where a line from the label leads, if it may have one.
    lead: Option<Target>,
}

/// Which kind of view a camera gives. A section line that runs outside every
/// wall shows the face of the building, which is an elevation.
pub(crate) fn camera_view(plan: PlanRef<'_>, camera: PlanRef<'_>) -> View {
    let section = camera.field(c"section");
    if matches!(
        camera.text(c"view").to_bytes(),
        b"elevation" | b"wall-elevation"
    ) || section.is_null()
    {
        return View::Elevation;
    }
    let (a, b) = (section.point(c"a"), section.point(c"b"));
    let cuts = plan
        .field(c"walls")
        .children()
        .filter(|&w| !is_mark(w))
        .any(|w| crossing(a, b, section.flag(c"clipSides"), w.point(c"a"), w.point(c"b")).is_some());
    if cuts {
        View::Section
    } else {
        View::Elevation
    }
}

/// People see through a railing.
fn is_railing(wall: PlanRef<'_>) -> bool {
    wall.is(c"kind", c"railing") || wall.is(c"kind", c"deck-railing")
}

/// Where the line from `a` to `b` meets the segment from `p` to `q`, as a
/// distance along the line and a share of the segment.
fn crossing(a: V, b: V, ends: bool, p: V, q: V) -> Option<(f64, f64)> {
    let (d, e) = (sub(b, a), sub(q, p));
    let span = length(d);
    let det = cross(d, e);
    if span < 1e-6 || fabs(det) < 1e-6 * span * fmax(length(e), 1e-6) {
        return None;
    }
    let t = cross(sub(p, a), e) / det;
    let s = cross(sub(p, a), d) / det;
    let along = !ends || (0. ..=1.).contains(&t);
    ((0. ..=1.).contains(&s) && along).then_some((t * span, s))
}

/// The longest part of a line inside an outline.
fn inside_run(ring: &[V], a: V, b: V, ends: bool) -> Option<[V; 2]> {
    let u = unit(sub(b, a));
    let mut at: Vec<f64> = (0..ring.len())
        .filter_map(|i| crossing(a, b, false, ring[i], ring[(i + 1) % ring.len()]))
        .map(|(t, _)| t)
        .collect();
    if ends {
        at.extend([0., dist(a, b)]);
    }
    at.sort_unstable_by(f64::total_cmp);
    let run = at
        .windows(2)
        .filter(|run| !ends || (run[0] >= -1e-6 && run[1] <= dist(a, b) + 1e-6))
        .filter(|run| contains(ring, add(a, mul(u, (run[0] + run[1]) * 0.5))))
        .max_by(|x, y| (x[1] - x[0]).total_cmp(&(y[1] - y[0])))?;
    (run[1] - run[0] > 1.).then(|| [run[0], run[1]].map(|t| add(a, mul(u, t))))
}

/// Places at a point of the view, then beside it.
fn near(at: V, half: f64, extent: V) -> Vec<Spot> {
    let mut spots = Vec::new();
    for ring in 0..5 {
        for (k, rise) in [0., 1., -1., 2., -2.].into_iter().enumerate() {
            for (side, bias) in [(1., 0.), (-1., 0.5)] {
                let x = half + extent.x * 0.5 + 3. + f64::from(ring) * extent.y * 2.;
                spots.push(Spot::level(
                    add(at, v(side * x, rise * (extent.y + 2.))),
                    f64::from(ring) * 8. + k as f64 * 3. + bias,
                ));
            }
        }
    }
    spots
}

/// Places on a surface that is larger than its label.
fn spread(at: V, room: V, extent: V) -> Vec<Spot> {
    let free = v(
        fmax(0., room.x - extent.x) * 0.5,
        fmax(0., room.y - extent.y) * 0.5,
    );
    let mut spots = Vec::new();
    for (i, y) in [0., -0.4, 0.4, -0.8, 0.8].into_iter().enumerate() {
        for (j, x) in [0., 0.35, -0.35, 0.7, -0.7].into_iter().enumerate() {
            spots.push(Spot::level(
                add(at, v(x * free.x, y * free.y)),
                (i + j) as f64 * 2.,
            ));
        }
    }
    spots
}

impl<'a> Sight<'a> {
    fn new(book: &Book<'a>, camera: PlanRef<'_>, right: V, view: View) -> Self {
        let plan = book.plan;
        let section = camera.field(c"section");
        let walls = plan
            .field(c"walls")
            .children()
            .filter(|&row| book.shown(c"walls", row))
            .filter(|&row| !is_mark(row) && !is_railing(row))
            .filter_map(|row| {
                let base = book.level(row.text(c"levelId"))?.num(c"elevation");
                Some(Blocker {
                    row,
                    a: row.point(c"a"),
                    u: unit(row.direction()),
                    length: length(row.direction()),
                    base,
                })
            })
            .collect();
        let roofs = plan
            .field(c"roofPlanes")
            .children()
            .filter(|&row| book.shown(c"roofPlanes", row))
            .map(|row| (row, outline(row.field(c"outline"))))
            .filter(|(_, ring)| ring.len() >= 3)
            .collect();
        Self {
            right,
            forward: v(right.y, -right.x),
            view,
            cuts: read_camera_cuts(book.labels.library(), plan, camera),
            line: (view == View::Section).then(|| {
                (
                    section.point(c"a"),
                    section.point(c"b"),
                    section.flag(c"clipSides"),
                )
            }),
            walls,
            roofs,
            tests: std::cell::Cell::new(MAX_TESTS),
        }
    }

    /// A place in the building as a place in the view.
    fn flat(&self, p: V, height: f64) -> V {
        v(dot(p, self.right), height)
    }

    fn kept(&self, p: V, height: f64) -> bool {
        self.cuts.as_slice().iter().all(|plane| {
            let n = plane.n;
            n.x * p.x + n.y * height + n.z * p.y + plane.k >= -0.75
        })
    }

    /// Whether a point is in the view with no wall or roof in front of it.
    fn open(&self, p: V, height: f64, own: PlanRef<'_>) -> bool {
        if !self.kept(p, height) || self.tests.get() == 0 {
            return false;
        }
        self.tests.set(self.tests.get() - 1);
        let toward = mul(self.forward, -1.);
        for wall in &self.walls {
            let det = cross(toward, wall.u);
            if fabs(det) < 1e-6 || wall.row.same_node(own) {
                continue;
            }
            let from = sub(wall.a, p);
            let away = cross(from, wall.u) / det;
            let along = cross(from, toward) / det;
            if away <= 1. || along < 0. || along > wall.length {
                continue;
            }
            let hit = add(p, mul(toward, away));
            if height > wall.base
                && height < wall.base + wall_height_at(wall.row, along)
                && self.kept(hit, height)
            {
                return false;
            }
        }
        !self.roofs.iter().any(|(roof, ring)| {
            if roof.same_node(own) {
                return false;
            }
            let here = roof_elevation(*roof, p) - height;
            let change = roof_elevation(*roof, add(p, toward)) - height - here;
            if fabs(change) < 1e-6 {
                return false;
            }
            let away = -here / change;
            let hit = add(p, mul(toward, away));
            away > 1. && contains(ring, hit) && self.kept(hit, height)
        })
    }

    fn wall(&self, row: PlanRef<'a>, base: f64, extent: V) -> Option<Seen> {
        let (a, b) = (row.point(c"a"), row.point(c"b"));
        let half = row.num(c"thickness") * 0.5;
        if let Some((from, to, ends)) = self.line {
            let (_, share) = crossing(from, to, ends, a, b)?;
            let at = add(a, mul(sub(b, a), share));
            let height = base + wall_height_at(row, share * dist(a, b)) * 0.55;
            if !self.kept(at, height) {
                return None;
            }
            let target = self.flat(at, height);
            // A wall that runs almost along the cut looks wider.
            let slope = fmax(0.2, fabs(cross(unit(sub(b, a)), self.right)));
            return Some(Seen {
                spots: near(target, fmin(half / slope, 24.), extent),
                lead: Some(Target::point(target)),
            });
        }
        let u = unit(sub(b, a));
        let n = perp(u);
        let facing = dot(n, self.forward);
        if fabs(facing) < 0.5 {
            return None;
        }
        let front = mul(n, -facing.signum() * (half + 0.5));
        [0.5, 0.3, 0.7, 0.12, 0.88].into_iter().find_map(|share| {
            let at = add(add(a, mul(sub(b, a), share)), front);
            let tall = wall_height_at(row, share * dist(a, b));
            let height = base + tall * 0.55;
            self.open(at, height, row).then(|| {
                let target = self.flat(at, height);
                let reach = fmin(share, 1. - share) * 2. * dist(a, b) * fabs(facing);
                Seen {
                    spots: spread(target, v(reach, tall * 0.8), extent),
                    lead: None,
                }
            })
        })
    }

    fn opening(&self, row: PlanRef<'a>, wall: PlanRef<'a>, base: f64, extent: V) -> Option<Seen> {
        let u = unit(wall.direction());
        let center = wall.along(row.num(c"offset"));
        let (width, tall) = (row.num(c"width"), row.num(c"height"));
        let height = base + row.num(c"sill") + tall * 0.5;
        let half = mul(u, width * 0.5);
        if let Some((from, to, ends)) = self.line {
            if let Some((t, _)) = crossing(from, to, ends, sub(center, half), add(center, half)) {
                let at = add(from, mul(unit(sub(to, from)), t));
                let target = self.flat(at, height);
                return self.kept(at, height).then(|| Seen {
                    spots: near(target, wall.num(c"thickness") * 0.5, extent),
                    lead: Some(Target::point(target)),
                });
            }
        }
        let n = perp(u);
        let facing = dot(n, self.forward);
        if fabs(facing) < 0.5 {
            return None;
        }
        let at = sub(
            center,
            mul(n, facing.signum() * (wall.num(c"thickness") * 0.5 + 0.5)),
        );
        if !self.open(at, height, wall) {
            return None;
        }
        let target = self.flat(at, height);
        let half = v(width * 0.5 * fabs(facing), tall * 0.5);
        Some(self.item(target, half, extent))
    }

    /// The part of an elevation that a door or a window fills.
    fn opening_box(&self, book: &Book<'a>, row: PlanRef<'a>) -> Option<FrameLabelBox> {
        let wall = book.wall(row)?;
        let base = book.level(wall.text(c"levelId"))?.num(c"elevation");
        let lead = self.opening(row, wall, base, V::default())?.lead?;
        Some(FrameLabelBox {
            center: lead.at,
            axis: v(1., 0.),
            half_width: lead.half.x,
            half_height: lead.half.y,
            wall: true,
        })
    }

    /// Places on an object if the label fits there, or else around it.
    fn item(&self, target: V, half: V, extent: V) -> Seen {
        let mut spots = Vec::new();
        super::plan_view::around(target, half, extent, &mut spots);
        if extent.x > half.x * 2. || extent.y > half.y * 2. {
            spots.remove(0);
        }
        Seen {
            spots,
            lead: Some(Target { at: target, half }),
        }
    }

    fn object(&self, row: PlanRef<'a>, base: f64, extent: V) -> Option<Seen> {
        let (w, d, tall) = (row.num(c"width"), row.num(c"depth"), row.num(c"height"));
        let turned = rotate(self.right, -row.num(c"rotation"));
        let half = v(
            (fabs(turned.x) * w + fabs(turned.y) * d) * 0.5,
            fmax(tall, 0.) * 0.5,
        );
        let height = base + row.num(c"elevation") + half.y;
        // Look from its front, so a wall behind it does not matter.
        let deep = (fabs(turned.y) * w + fabs(turned.x) * d) * 0.5;
        let cut = !self.kept(sub(row.xy(), mul(self.forward, deep)), height);
        let at = if cut {
            row.xy()
        } else {
            sub(row.xy(), mul(self.forward, deep + 0.5))
        };
        self.open(at, height, row)
            .then(|| self.item(self.flat(row.xy(), height), half, extent))
    }

    fn roof(&self, row: PlanRef<'a>, extent: V) -> Option<Seen> {
        let ring = outline(row.field(c"outline"));
        if ring.len() < 3 {
            return None;
        }
        if let Some((from, to, ends)) = self.line {
            let run = inside_run(&ring, from, to, ends)?;
            let at = mul(add(run[0], run[1]), 0.5);
            let height = roof_elevation(row, at);
            let target = self.flat(at, height);
            // Above the roof, clear of its slope.
            let ends = run.map(|p| roof_elevation(row, p));
            let rise = fabs(ends[1] - ends[0]) / fmax(1., dist(run[0], run[1]));
            let mut spots = Vec::new();
            for ring in 0..5 {
                let up = extent.y * 0.5 + 4. + rise * extent.x * 0.5
                    + f64::from(ring) * (extent.y + 3.);
                for (k, shift) in [0., 0.5, -0.5].into_iter().enumerate() {
                    spots.push(Spot::level(
                        add(target, v(shift * extent.x, up + fabs(shift) * rise * extent.x)),
                        f64::from(ring) * 8. + k as f64 * 2.,
                    ));
                }
            }
            return self.kept(at, height).then_some(Seen {
                spots,
                lead: Some(Target::point(target)),
            });
        }
        // Only slopes that rise away from the view show their surface.
        if dot(unit(row.point(c"up")), self.forward) < 0.3 || row.num(c"pitch") <= 0. {
            return None;
        }
        let at = middle(&ring);
        let height = roof_elevation(row, at);
        let b = ring_bounds(&ring.iter().map(|&p| self.flat(p, roof_elevation(row, p))).collect::<Vec<_>>());
        self.open(at, height + 0.5, row).then(|| {
            let target = self.flat(at, height);
            Seen {
                spots: spread(target, mul(sub(b.hi, b.lo), 0.7), extent),
                lead: None,
            }
        })
    }

    /// Where the cut runs through a room, a slab or another flat outline.
    fn slice(&self, ring: &[V]) -> Option<([V; 2], V)> {
        let (from, to, ends) = self.line?;
        let run = inside_run(ring, from, to, ends)?;
        Some((run, mul(add(run[0], run[1]), 0.5)))
    }

    fn seen(&self, book: &Book<'a>, info: &ClassInfo, subject: &Subject<'a>, extent: V) -> Option<Seen> {
        let row = subject.row();
        let level = |id: &CStr| book.level(id).map(|level| level.num(c"elevation"));
        match info.class {
            Class::Walls => self.wall(row, level(row.text(c"levelId"))?, extent),
            Class::Doors | Class::Windows | Class::Openings => {
                let wall = book.wall(row)?;
                if !book.shown(c"walls", wall) {
                    return None;
                }
                self.opening(row, wall, level(wall.text(c"levelId"))?, extent)
            }
            Class::Roofs => self.roof(row, extent),
            Class::Cabinets | Class::Objects => {
                self.object(row, level(row.text(c"levelId"))?, extent)
            }
            Class::Slabs => {
                let (_, at) = self.slice(&outline(row.field(c"pts")))?;
                let thick = row.number(c"thickness", 4.);
                let height = level(row.text(c"levelId"))? + row.num(c"top") - thick * 0.5;
                let target = self.flat(at, height);
                self.kept(at, height).then(|| self.item(target, v(0., thick * 0.5), extent))
            }
            Class::Beams => {
                let (from, to, ends) = self.line?;
                let (a, b) = (row.point(c"a"), row.point(c"b"));
                let (t, _) = crossing(from, to, ends, a, b)?;
                let at = add(from, mul(unit(sub(to, from)), t));
                let floor = book.level(row.text(c"levelId"))?;
                // Without a height of its own, a beam sits at the ceiling.
                let top = row.number(c"top", floor.num(c"height"));
                let height = floor.num(c"elevation") + top - row.num(c"depth") * 0.5;
                let target = self.flat(at, height);
                self.kept(at, height).then(|| Seen {
                    spots: near(target, row.num(c"width") * 0.5, extent),
                    lead: Some(Target::point(target)),
                })
            }
            Class::Stairs => {
                let height = level(row.text(c"levelId"))? + 36.;
                self.open(row.xy(), height, row)
                    .then(|| self.item(self.flat(row.xy(), height), V::default(), extent))
            }
            Class::Rooms | Class::Floors => None,
        }
    }

    fn room(&self, room: &Subject<'a>, level: PlanRef<'a>, extent: V) -> Option<Seen> {
        let (run, at) = self.slice(room.ring())?;
        let base = level.num(c"elevation") + floor_adjustment(room.row());
        let tall = if room.ceiling() > 0. {
            room.ceiling()
        } else {
            level.num(c"height")
        };
        let height = base + tall * 0.5;
        let target = self.flat(at, height);
        self.kept(at, height).then(|| Seen {
            spots: spread(target, v(dist(run[0], run[1]), tall), extent),
            lead: None,
        })
    }

    /// The left and right ends of what the view shows of the building.
    fn sides(&self) -> Option<[f64; 2]> {
        let mut span: Option<[f64; 2]> = None;
        for wall in &self.walls {
            for p in [wall.a, add(wall.a, mul(wall.u, wall.length))] {
                let mut x = dot(p, self.right);
                if let Some((a, b, true)) = self.line {
                    let ends = [dot(a, self.right), dot(b, self.right)];
                    x = clamp(x, fmin(ends[0], ends[1]), fmax(ends[0], ends[1]));
                }
                span = Some(span.map_or([x, x], |[lo, hi]| [fmin(lo, x), fmax(hi, x)]));
            }
        }
        span
    }
}

/// Whether any elevation or section has automatic labels.
pub(crate) fn shows_sight_labels(plan: PlanRef<'_>) -> bool {
    plan.settings().has(config::FIELD)
        && [View::Elevation, View::Section]
            .iter()
            .any(|&view| Style::read(plan.settings(), view).any())
}

/// Labels for a level view with `right` pointing to its right on the plan.
/// `notes` are boxes the drawing already has, in the same places. `frame` is
/// the part of the view that a sheet shows.
pub(crate) fn sight_labels(
    plan: PlanRef<'_>,
    camera: PlanRef<'_>,
    right: V,
    notes: &[FrameLabelBox],
    frame: Option<Bounds>,
) -> Vec<ViewLabel> {
    if !plan.settings().has(config::FIELD) {
        return Vec::new();
    }
    let view = camera_view(plan, camera);
    let Some(book) = Book::open(plan, view) else {
        return Vec::new();
    };
    let sight = Sight::new(&book, camera, right, view);
    let mut board = Board::default();
    for &note in notes {
        board.add(note);
    }
    let mut out = Vec::new();
    for (info, template) in &book.templates {
        // One label is enough where many walls or roofs say the same.
        let mut said = HashSet::new();
        if info.class == Class::Walls && sight.line.is_none() {
            // Text about a wall stays off its doors and windows.
            for row in plan.field(c"openings").children().take(MAX_LABELS) {
                if let Some(b) = sight.opening_box(&book, row) {
                    board.add(b);
                }
            }
        }
        let once = matches!(info.class, Class::Walls | Class::Roofs | Class::Slabs);
        let mut count = 0;
        if info.class == Class::Floors {
            let Some([left, _]) = sight.sides() else {
                continue;
            };
            for subject in book.subjects(info, None).iter().take(MAX_LABELS) {
                let level = subject.row();
                let Some(words) = book.words(template, subject, level.id()) else {
                    continue;
                };
                let target = v(left - book.size, level.num(c"elevation"));
                let mut x = target.x - book.size * 2. - words.extent.x * 0.5;
                if let Some(frame) = frame {
                    x = fmax(x, frame.lo.x + words.extent.x * 0.5 + 1.);
                }
                // The name stands on the line of its floor.
                let spots: Vec<_> = (0..6)
                    .map(|k| {
                        let y = target.y + (f64::from(k) + 0.5) * (words.extent.y + 2.);
                        Spot::level(v(x, y), f64::from(k) * 5.)
                    })
                    .collect();
                let start = v(x - words.extent.x * 0.5, target.y);
                out.extend(board.label(words, book.size, &spots, None).map(|label| {
                    let lead = (start.x < target.x).then_some([start, target]);
                    ViewLabel { lead, ..label }
                }));
            }
            continue;
        }
        let mut put = |words: Words, seen: Seen, board: &mut Board| {
            out.extend(board.label(words, book.size, &seen.spots, seen.lead));
        };
        if info.class == Class::Rooms {
            for level in plan.field(c"levels").children() {
                for room in &book.subjects(info, Some(level)) {
                    // Ask for the place first: few rooms are on the cut.
                    if count == MAX_LABELS || sight.slice(room.ring()).is_none() {
                        continue;
                    }
                    let words = book.words(template, room, level.id());
                    let place = words
                        .as_ref()
                        .and_then(|words| sight.room(room, level, words.extent));
                    if let (Some(words), Some(seen)) = (words, place) {
                        count += 1;
                        put(words, seen, &mut board);
                    }
                }
            }
            continue;
        }
        for subject in &book.subjects(info, None) {
            if count == MAX_LABELS {
                break;
            }
            // Most objects are out of sight. Leave their text alone.
            if sight.seen(&book, info, subject, V::default()).is_none() {
                continue;
            }
            let Some(level) = book.level_of(info, subject.row()) else {
                continue;
            };
            let Some(words) = book.words(template, subject, level.id()) else {
                continue;
            };
            if once && said.contains(&words.lines) {
                continue;
            }
            if let Some(seen) = sight.seen(&book, info, subject, words.extent) {
                count += 1;
                if once {
                    said.insert(words.lines.clone());
                }
                put(words, seen, &mut board);
            }
        }
    }
    out
}

/// What the kept labels of the open view were made from.
#[derive(PartialEq)]
struct Moment {
    facts: FactsMark,
    stamp: u64,
}

thread_local! {
    static KEPT: RefCell<Option<(Moment, Rc<Vec<ViewLabel>>)>> = const { RefCell::new(None) };
}

/// Labels of the view on the screen. They are kept until the plan or the
/// camera changes, so moving around in a view stays quick.
///
/// # Safety
/// The plan is the open one, on the editor thread.
pub(crate) unsafe fn live_labels(
    plan: PlanRef<'_>,
    camera: PlanRef<'_>,
    right: V,
    notes: &[FrameLabelBox],
) -> Rc<Vec<ViewLabel>> {
    let parts = [
        plan.settings().field(config::FIELD),
        plan.field(c"layers3d"),
        plan.field(c"userLayers"),
        plan.field(c"objectLayers"),
        camera.field(c"section"),
        camera.field(c"_slices"),
        camera.field(c"clip"),
        camera.field(c"view"),
        camera.field(c"levelId"),
        camera.field(c"showLowerFloors"),
    ];
    let shift = [right.x, right.y]
        .into_iter()
        .chain(notes.iter().flat_map(|b| {
            [b.center.x, b.center.y, b.half_width, b.half_height]
        }))
        .fold(0u64, |hash, n| {
            hash.rotate_left(5)
                .wrapping_mul(0x517c_c1b7_2722_0a95)
                ^ n.to_bits()
        });
    let moment = Moment {
        facts: Labels::new(plan, View::Plan).moment(),
        stamp: parts.into_iter().fold(shift, |hash, part| part.stamp(hash)),
    };
    let kept = KEPT.with_borrow(|kept| {
        kept.as_ref()
            .filter(|(at, _)| *at == moment)
            .map(|(_, labels)| labels.clone())
    });
    kept.unwrap_or_else(|| {
        let labels = Rc::new(sight_labels(plan, camera, right, notes, None));
        KEPT.set(Some((moment, labels.clone())));
        labels
    })
}
