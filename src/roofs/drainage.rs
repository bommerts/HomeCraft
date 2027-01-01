//! The editor, roof trim and estimate all use the same eave and pipe paths.
use super::*;
use crate::design_preview::{caption, key, panel, split, warning, Plot};

const AUTO: &CStr = c"auto";
const OMIT: &CStr = c"omit";
const WALL: &CStr = c"wall";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Status {
    #[default]
    Omitted,
    Attached,
    Unsupported,
    SideReturn,
    Obstructed,
    Outside,
    Overlap,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Outlet {
    pub(crate) inlet: V,
    pub(crate) foot: V,
    pub(crate) out: V,
    pub(crate) bend: f64,
    wall: i32,
    status: Status,
    explicit: bool,
}

impl Outlet {
    fn attached(self) -> bool {
        self.status == Status::Attached
    }
    fn problem(self) -> bool {
        !self.attached() && self.status != Status::Omitted
    }
    fn label(self) -> String {
        let reason = match self.status {
            Status::Attached => return format!("Wall {}", self.wall + 1),
            Status::Omitted => return "Omitted".into(),
            Status::Unsupported => "No supporting wall",
            Status::SideReturn => "Side return. Choose a wall",
            Status::Obstructed => "Wall, opening or stair in path",
            Status::Outside => "Outside gutter",
            Status::Overlap => "Pipes overlap",
        };
        if self.explicit {
            reason.to_owned()
        } else {
            format!("{reason}. Omitted")
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Run {
    pub(crate) start: f64,
    pub(crate) end: f64,
    pub(crate) pipes: [Outlet; 2],
    invalid: bool,
}

impl Run {
    fn blocked(self) -> bool {
        self.invalid || self.pipes.iter().any(|p| p.explicit && p.problem())
    }
}

fn edge_key(edge: i32) -> CString {
    key(format!("edge{edge}"))
}

pub(super) const MOVED: &[u16] = wide_str!("This change would move custom drainage to a different edge. Use Reset eave in Gutters and Downspouts on the affected plane first.");

// Drainage is addressed by the outline edge. A new valley can shift the
// edge numbers even if the length and inclination of the plane are unchanged.
pub(super) fn would_move(before: PlanRef<'_>, after: PlanRef<'_>) -> bool {
    let options = before.field(c"drainage");
    if options.count() == 0 {
        return false;
    }
    let old = before.field(c"outline");
    let new = after.field(c"outline");
    if new.count() < 3 || dist(before.point(c"up"), after.point(c"up")) > 0.001 {
        return true;
    }
    (0..old.count()).any(|i| {
        options.has(&edge_key(i))
            && (i >= new.count()
                || [i, i + 1].into_iter().any(|j| {
                    dist(old.at(j % old.count()).xy(), new.at(j % new.count()).xy()) > 0.01
                }))
    })
}

fn default_inset(e: &RoofSegment<'_>, end: bool) -> f64 {
    let corner = if end { e.b } else { e.a };
    let reach = dist(e.a, e.b) * 0.4;
    if e.wall.is_null() {
        return reach.min(12.);
    }
    let run = e.wall.direction();
    let x = dot(sub(corner, e.wall.point(c"a")), unit(run));
    reach.min(4. + (-x).max(x - length(run)).max(0.))
}

pub(crate) fn legacy_pipe(e: &RoofSegment<'_>, end: bool) -> Outlet {
    let index = if end {
        dist(e.a, e.b) - default_inset(e, true)
    } else {
        default_inset(e, false)
    };
    let p = add(e.a, mul(perp(e.out), index));
    Outlet {
        inlet: add(p, mul(e.out, 3.5)),
        foot: add(p, mul(e.out, 2. - e.overhang)),
        out: e.out,
        bend: (e.ha + e.hb) * 0.5 - 4. - (0.4 * e.overhang).max(8.),
        status: Status::Attached,
        ..Outlet::default()
    }
}

fn support_wall(wall: PlanRef<'_>, level: &CStr) -> bool {
    wall.is(c"levelId", level)
        && !matches!(
            wall.text(c"kind").to_bytes(),
            b"deck-railing" | b"railing" | b"divider" | b"invisible"
        )
        && !wall.flag(c"invisible")
        && length(wall.direction()) >= 8.
        && wall.num(c"thickness") > 0.
}

fn obstructed(
    plan: PlanRef<'_>,
    level: &CStr,
    wall: PlanRef<'_>,
    at: f64,
    foot: V,
    out: V,
    inlet: V,
) -> bool {
    if plan.field(c"openings").children().any(|o| {
        o.is(c"wallId", wall.id()) && (o.num(c"offset") - at).abs() <= o.num(c"width") * 0.5 + 3.5
    }) {
        return true;
    }
    // A wall behind the facade may be closer to the inlet than a return
    // wall. Neither the bend nor its vertical outlet can pass through it.
    if plan.field(c"walls").children().any(|other| {
        if other.same_node(wall) || !support_wall(other, level) {
            return false;
        }
        let a = other.point(c"a");
        let axis = unit(other.direction());
        let across = perp(axis);
        let d1 = dot(sub(inlet, a), across);
        let d2 = dot(sub(foot, a), across);
        let t = if (d2 - d1).abs() > 1e-8 {
            (-d1 / (d2 - d1)).clamp(0., 1.)
        } else {
            1.
        };
        let near = add(inlet, mul(sub(foot, inlet), t));
        let radius = other.num(c"thickness") * 0.5 + 1.25;
        [near, foot]
            .into_iter()
            .any(|q| dist(q, closest(q, a, other.point(c"b"))) < radius)
    }) {
        return true;
    }
    for pos in [foot, add(foot, mul(out, 8.))] {
        if plan.field(c"stairs").children().any(|stair| {
            stair.is(c"levelId", level) && step_height(plan, stair, pos, f64::INFINITY).is_finite()
        }) {
            return true;
        }
        if plan.field(c"walls").children().any(|other| {
            if !other.is(c"levelId", level) || other.id() == wall.id() {
                return false;
            }
            let a = other.point(c"a");
            let along = unit(other.direction());
            let x = dot(sub(pos, a), along);
            let distance = dot(sub(pos, a), perp(along)).abs();
            if other.field(c"deckRail").is(c"edge", c"steps") {
                return distance < 48. && x > -3. && x < length(other.direction()) + 3.;
            }
            if distance > other.num(c"thickness") * 0.5 + 4. {
                return false;
            }
            plan.field(c"openings").children().any(|o| {
                o.is(c"wallId", other.id())
                    && (x - o.num(c"offset")).abs() < o.num(c"width") * 0.5 + 3.5
            })
        }) {
            return true;
        }
    }
    false
}

// A second-story wall can project beyond the one below. Check every
// intervening floor before drawing the vertical run down to grade.
fn lower_support(plan: PlanRef<'_>, floor: f64, foot: V, normal: V) -> Status {
    let grade = finished_grade(plan);
    for level in plan.field(c"levels").children() {
        if !level.is(c"kind", c"floor")
            || level.num(c"elevation") >= floor - 0.01
            || level.num(c"elevation") < grade - 0.01
        {
            continue;
        }
        let mut supported = false;
        for wall in plan
            .field(c"walls")
            .children()
            .filter(|w| support_wall(*w, level.id()))
        {
            let axis = unit(wall.direction());
            if dot(axis, normal).abs() > 0.05 {
                continue;
            }
            let along = dot(sub(foot, wall.point(c"a")), axis);
            let reach = dot(sub(foot, wall.point(c"a")), normal) - wall.num(c"thickness") * 0.5;
            if !(2.0..=length(wall.direction()) - 2.).contains(&along)
                || !(1.25..=3.5).contains(&reach)
                || wall_height_at(wall, along) < level.num(c"height") - 1.
            {
                continue;
            }
            if obstructed(plan, level.id(), wall, along, foot, normal, foot) {
                return Status::Obstructed;
            }
            supported = true;
            break;
        }
        if !supported {
            return Status::Unsupported;
        }
    }
    Status::Attached
}

fn outlet(
    plan: PlanRef<'_>,
    e: &RoofSegment<'_>,
    mode: &CStr,
    x: f64,
    range: Range1,
    automatic: bool,
) -> Outlet {
    if mode == OMIT || (mode == AUTO && !automatic) {
        return Outlet::default();
    }
    let axis = unit(sub(e.b, e.a));
    let inlet = add(
        add(e.a, mul(axis, x.clamp(0., dist(e.a, e.b)))),
        mul(e.out, 3.5),
    );
    let mut result = Outlet {
        inlet,
        foot: inlet,
        out: e.out,
        explicit: mode != AUTO,
        status: Status::Unsupported,
        ..Outlet::default()
    };
    if x < range.lo || x > range.hi {
        result.status = Status::Outside;
        return result;
    }
    let level = e.plane.text(c"levelId");
    let floor = plan.field(c"levels").find_id(level).num(c"elevation");
    let grade = finished_grade(plan);
    let z = (e.ha + e.hb) * 0.5 - 4.;
    let mut best = 48.01;
    for (i, wall) in plan.field(c"walls").children().enumerate() {
        if !support_wall(wall, level) || (mode != AUTO && mode != WALL && mode != wall.id()) {
            continue;
        }
        let a = wall.point(c"a");
        let d = wall.direction();
        let u = unit(d);
        let along = dot(sub(inlet, a), u).clamp(4., length(d) - 4.);
        let mut normal = perp(u);
        let p = add(a, mul(u, along));
        if dot(sub(inlet, p), normal) < 0. {
            normal = mul(normal, -1.);
        }
        let foot = add(p, mul(normal, wall.num(c"thickness") * 0.5 + 2.));
        let reach = dist(inlet, foot);
        let bend = z - (0.4 * reach).max(8.);
        if reach >= best
            || bend <= grade + 9.
            || floor + wall_height_at(wall, along) < bend - 1.
            || dot(sub(foot, inlet), e.out) > 1.
            || dot(sub(inlet, foot), normal) < -2.5
        {
            continue;
        }
        // Never swing around an entry corner automatically. A deliberate
        // wall selection can use the return if the full pipe path is clear.
        if mode == AUTO && dot(normal, e.out) < 0.7 {
            if result.status == Status::Unsupported {
                result.status = Status::SideReturn;
            }
            continue;
        }
        let blocked = obstructed(plan, level, wall, along, foot, normal, inlet);
        best = reach;
        result.wall = i as i32;
        result.foot = foot;
        result.out = normal;
        result.bend = bend;
        result.status = if blocked {
            Status::Obstructed
        } else {
            lower_support(plan, floor, foot, normal)
        };
    }
    result
}

fn compute(plan: PlanRef<'_>, e: &RoofSegment<'_>, options: PlanRef<'_>) -> Run {
    let len = dist(e.a, e.b);
    let start = options.num(c"start");
    let end = options.num(c"end");
    let invalid = start < 0. || end < 0. || start + end > len - 1.;
    if invalid {
        return Run {
            invalid,
            ..Run::default()
        };
    }
    let mut pipes = [Outlet::default(); 2];
    let range = Range1 {
        lo: start,
        hi: len - end,
    };
    for (i, (mode, offset, auto)) in [(c"a", c"insetA", e.down_a), (c"b", c"insetB", e.down_b)]
        .into_iter()
        .enumerate()
    {
        let mode = options.text(mode);
        let inset = options.number(offset, default_inset(e, i == 1));
        let x = if i == 0 {
            range.lo + inset
        } else {
            range.hi - inset
        };
        pipes[i] = outlet(
            plan,
            e,
            if mode.is_empty() { AUTO } else { mode },
            x,
            range,
            auto,
        );
    }
    if pipes.iter().all(|p| p.attached())
        && (dist(pipes[0].foot, pipes[1].foot) < 4. || dist(pipes[0].inlet, pipes[1].inlet) < 4.)
    {
        let omit = usize::from(!pipes[1].explicit || pipes[0].explicit);
        pipes[omit].status = Status::Overlap;
    }
    Run {
        start,
        end,
        pipes,
        invalid,
    }
}

pub(super) fn before_join(e: &mut RoofSegment<'_>) {
    if e.kind != RoofBoundary::Eave {
        return;
    }
    let opts = e.plane.field(c"drainage").field(&edge_key(e.source_edge));
    // An omitted eave still belongs to the original chain for automatic
    // outlet spacing. Breaking the chain here would silently add a new
    // downspout on the neighboring wall. Cap the physical ends instead.
    let omitted = opts.is(c"gutter", OMIT);
    e.cap_a = omitted || opts.num(c"start") > 0.;
    e.cap_b = omitted || opts.num(c"end") > 0.;
    if opts.is(c"gutter", c"fascia") {
        e.gutter = e.span >= 1.;
        e.force_gutter = true;
    }
}

pub(super) fn after_join(plan: PlanRef<'_>, e: &mut RoofSegment<'_>) {
    if !e.gutter || (e.plane.flag(c"auto") && !e.plane.has(c"drainage")) {
        return;
    }
    let options = e.plane.field(c"drainage").field(&edge_key(e.source_edge));
    if options.is(c"gutter", OMIT) {
        e.gutter = false;
        e.down_a = false;
        e.down_b = false;
        return;
    }
    let run = compute(plan, e, options);
    e.down_a = run.pipes[0].attached();
    e.down_b = run.pipes[1].attached();
    e.gutter = !run.invalid;
    e.run = Some(run);
}

struct Eave {
    number: i32,
    page: Vec<u16>,
    insets: [f64; 2],
}

impl Eave {
    fn reset(&self, mut options: PlanEdit<'_>) {
        for name in [c"gutter", c"a", c"b"] {
            options.set_text(name, AUTO);
        }
        options.set_number(c"start", 0.);
        options.set_number(c"end", 0.);
        options.set_number(c"insetA", self.insets[0]);
        options.set_number(c"insetB", self.insets[1]);
    }

    fn is_default(&self, row: PlanRef<'_>) -> bool {
        [c"gutter", c"a", c"b"]
            .into_iter()
            .all(|name| row.is(name, AUTO))
            && row.num(c"start") == 0.
            && row.num(c"end") == 0.
            && (row.num(c"insetA") - self.insets[0]).abs() < 0.001
            && (row.num(c"insetB") - self.insets[1]).abs() < 0.001
    }
}

struct Drainage {
    source: json::Owned,
    initial: json::Owned,
    level: i32,
    plane: i32,
    eaves: Vec<Eave>,
    active: std::cell::Cell<usize>,
}

impl Drainage {
    fn prepare(drawing: PlanRef<'_>, plane: PlanRef<'_>, new: bool) -> Option<Self> {
        let mut source = json::Owned::empty_object();
        for k in [
            c"settings",
            c"foundation",
            c"levels",
            c"walls",
            c"openings",
            c"roofPlanes",
            c"stairs",
        ] {
            source.edit().copy_field(drawing, k);
        }
        let level = source
            .view()
            .field(c"levels")
            .id_index(plane.text(c"levelId"))?;
        let index = if new {
            let index = source.view().field(c"roofPlanes").count();
            let mut proposed = plane.duplicate()?;
            proposed.edit().set_text(c"id", c"_newRoofPreview");
            if !source
                .edit()
                .ensure_array(c"roofPlanes")
                .append_owned(proposed)
            {
                return None;
            }
            index
        } else {
            source.view().field(c"roofPlanes").id_index(plane.id())?
        };
        let mut initial = plane
            .field(c"drainage")
            .duplicate()
            .unwrap_or_else(json::Owned::empty_object);
        let mut eaves = Vec::new();
        let plan = source.view();
        let current = plan.field(c"roofPlanes").at(index);
        let rows = roof_segments(plan, plan.field(c"levels").at(level));
        for e in rows
            .iter()
            .filter(|e| e.plane.same_node(current) && e.kind == RoofBoundary::Eave && e.span >= 1.)
        {
            let number = e.source_edge;
            let mut defaults = initial.edit();
            let mut edge = defaults.ensure_object(&edge_key(number));
            for (k, value) in [(c"gutter", AUTO), (c"a", AUTO), (c"b", AUTO)] {
                if !edge.view().has(k) {
                    edge.set_text(k, value);
                }
            }
            edge.default_number(c"start", 0.);
            edge.default_number(c"end", 0.);
            edge.default_number(c"insetA", default_inset(e, false));
            edge.default_number(c"insetB", default_inset(e, true));
            eaves.push(Eave {
                number,
                insets: [default_inset(e, false), default_inset(e, true)],
                page: caption(&format!("Eave {}", eaves.len() + 1)),
            });
        }
        Some(Self {
            source,
            initial,
            level,
            plane: index,
            eaves,
            active: std::cell::Cell::new(0),
        })
    }

    fn fields(&self) -> InspectorFields {
        let plan = self.source.view();
        let level = plan.field(c"levels").at(self.level).id();
        let mut options = json::Owned::empty_array();
        for (mode, label) in [
            (AUTO, c"Automatic if supported"),
            (OMIT, c"Omit"),
            (WALL, c"Attach to nearest wall"),
        ] {
            options.edit().append_owned(named_choice(mode, label));
        }
        let plane = plan.field(c"roofPlanes").at(self.plane);
        let outline = ring_vec(plane.field(c"outline"));
        for (i, wall) in plan.field(c"walls").children().enumerate() {
            if !support_wall(wall, level) {
                continue;
            }
            let a = wall.point(c"a");
            let b = wall.point(c"b");
            if !outline.iter().any(|&p| dist(p, closest(p, a, b)) < 65.)
                && !outline
                    .iter()
                    .zip(outline.iter().cycle().skip(1))
                    .any(|(&p, &q)| [a, b].iter().any(|&t| dist(t, closest(t, p, q)) < 65.))
            {
                continue;
            }
            options.edit().append_owned(named_choice(
                wall.id(),
                &key(format!("Wall {} ({})", i + 1, wall.id().to_string_lossy())),
            ));
        }
        let choices = InspectorChoices::new(options);
        let mut fields = InspectorFields::default();
        for edge in &self.eaves {
            let field = |name: &str| key(format!("edge{}.{name}", edge.number));
            let page = &edge.page;
            fields
                .add(page, &field("gutter"), wide_str!("Gutter"), CHOICE)
                .options(c"auto=Use roof settings|fascia=Attach to fascia|omit=Omit");
            for (k, label) in [("start", "Trim from A"), ("end", "Trim from B")] {
                fields
                    .add(page, &field(k), &caption(label), DISTANCE)
                    .range(0., 0., 100000.);
            }
            for (mode, idx) in [("a", "A"), ("b", "B")] {
                fields
                    .add(
                        page,
                        &field(mode),
                        &caption(&format!("Downspout {idx}")),
                        CHOICE,
                    )
                    .shared_items(&choices);
                fields
                    .add(
                        page,
                        &field(&format!("inset{idx}")),
                        &caption(&format!("From gutter end {idx}")),
                        DISTANCE,
                    )
                    .range(0., 0., 100000.);
            }
            fields
                .add(
                    page,
                    &field("reset"),
                    wide_str!("Roof defaults"),
                    ACTION_FIELD,
                )
                .options(c"Reset eave");
        }
        fields
    }

    fn model(&self, opts: PlanRef<'_>) -> Option<json::Owned> {
        let mut model = self.source.view().duplicate()?;
        model
            .edit()
            .field(c"roofPlanes")
            .at(self.plane)
            .replace(c"drainage", opts.duplicate()?);
        Some(model)
    }

    fn segments<'a>(&self, plan: PlanRef<'a>) -> Vec<RoofSegment<'a>> {
        let row = plan.field(c"roofPlanes").at(self.plane);
        roof_segments(plan, plan.field(c"levels").at(self.level))
            .into_iter()
            .filter(|e| e.plane.same_node(row) && e.kind == RoofBoundary::Eave)
            .collect()
    }

    fn issue(&self, opts: PlanRef<'_>) -> Option<&'static [u16]> {
        let Some(model) = self.model(opts) else {
            return Some(wide_str!("The roof preview could not be prepared."));
        };
        for e in self.segments(model.view()) {
            if let Some(run) = e.run {
                if run.invalid {
                    return Some(wide_str!(
                        "The gutter trims must leave at least one inch of gutter."
                    ));
                }
                if run.blocked() {
                    return Some(wide_str!("Move the highlighted pipe, choose a supporting wall or omit it. Check each eave."));
                }
            }
        }
        None
    }

    fn paint(&self, dc: &mut SavedDc, r: tagRECT, opts: PlanRef<'_>) {
        let Some(model) = self.model(opts) else {
            return;
        };
        let plan = model.view();
        let Some(active) = self.eaves.get(self.active.get()) else {
            return;
        };
        let Some(e) = self
            .segments(plan)
            .into_iter()
            .find(|e| e.source_edge == active.number)
        else {
            return;
        };
        let run = e.run.unwrap_or_default();
        let [left, right] = run.pipes;
        let report = if run.invalid {
            "The trims leave no gutter.".into()
        } else if !e.gutter {
            "Gutter omitted. Choose Attach to fascia to place one.".into()
        } else {
            format!("A   {}\nB   {}", left.label(), right.label())
        };
        let units = LengthFormat::of(plan);
        let title = format!(
            "Eave {}   /   {}",
            self.active.get() + 1,
            units.text(e.span)
        );
        let Some(r) = panel(
            dc,
            r,
            &title,
            &report,
            run.invalid || left.problem() || right.problem(),
        ) else {
            return;
        };
        let colors = ui_colors();
        let (above, below) = split(r, 0.54);
        let axis = unit(sub(e.b, e.a));
        let start = add(e.a, mul(axis, run.start));
        let end = sub(e.b, mul(axis, run.end));
        let cap = dist(e.a, e.b);
        let uv = |q: V| v(dot(sub(q, e.a), axis), dot(sub(q, e.a), e.out));
        let padding = (cap * 0.1).clamp(8., 36.);
        let range = [v(-padding, -60.), v(cap + padding, 25.)];
        let Some(plot) = Plot::fit(above, range) else {
            return;
        };
        if let Some(mut top) = unsafe { SavedDc::save(dc.dc()) } {
            top.clip(above);
            let roof: Vec<_> = e
                .plane
                .field(c"outline")
                .children()
                .map(|v| uv(v.xy()))
                .collect();
            plot.polygon(&mut top, &roof, colors.border, colors.chrome);
            for wall in plan
                .field(c"walls")
                .children()
                .filter(|w| support_wall(*w, e.plane.text(c"levelId")))
            {
                let a = uv(wall.point(c"a"));
                let b = uv(wall.point(c"b"));
                plot.line(&mut top, a, b, colors.muted, 4);
                for opening in plan
                    .field(c"openings")
                    .children()
                    .filter(|o| o.is(c"wallId", wall.id()))
                {
                    let x = opening.num(c"offset");
                    let half = opening.num(c"width") * 0.5;
                    plot.line(
                        &mut top,
                        uv(wall.along(x - half)),
                        uv(wall.along(x + half)),
                        colors.field,
                        5,
                    );
                }
            }
            if e.gutter {
                plot.line(&mut top, uv(start), uv(end), colors.accent, 4);
                for p in run.pipes {
                    if p.status == Status::Omitted {
                        continue;
                    }
                    let ink = if p.problem() {
                        warning()
                    } else {
                        colors.accent
                    };
                    plot.line(&mut top, uv(p.inlet), uv(p.foot), ink, 2);
                    plot.dot(&mut top, uv(p.inlet), ink, 4);
                    plot.dot(&mut top, uv(p.foot), ink, 3);
                }
            }
            plot.label(&mut top, v(0., 18.), colors.text, "A");
            plot.label(&mut top, v(cap, 18.), colors.text, "B");
        }
        let grade = finished_grade(plan);
        let z = (e.ha + e.hb) * 0.5 - 4.;
        let Some(plot) = Plot::fit(below, [v(-padding, -z - 5.), v(cap + padding, -grade)]) else {
            return;
        };
        plot.line(dc, v(0., -grade), v(cap, -grade), colors.border, 1);
        plot.line(dc, v(0., -z - 5.), v(cap, -z - 5.), colors.text, 2);
        if !e.gutter {
            return;
        }
        plot.line(dc, v(run.start, -z), v(cap - run.end, -z), colors.accent, 3);
        for p in run.pipes {
            if p.status == Status::Omitted {
                continue;
            }
            let inlet = v(uv(p.inlet).x, -z);
            if p.problem() {
                plot.dot(dc, inlet, warning(), 5);
                continue;
            }
            let elbow = v(uv(p.foot).x, -p.bend);
            let end = v(elbow.x, -grade - 6.);
            plot.line(dc, inlet, elbow, colors.accent, 2);
            plot.line(dc, elbow, end, colors.accent, 2);
            plot.line(
                dc,
                end,
                add(end, v(uv(add(p.foot, mul(p.out, 8.))).x - elbow.x, 2.)),
                colors.accent,
                2,
            );
        }
    }
}

unsafe extern "C" fn diagram(dc: *mut c_void, r: tagRECT, draft: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<Drainage>::lookup(token) else {
        return;
    };
    if let Some(mut canvas) = unsafe { SavedDc::save(dc) } {
        state.paint(&mut canvas, r, unsafe { PlanRef::from_raw(draft) });
    }
}

unsafe extern "C" fn changed_fields(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<Drainage>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, token) else {
        return;
    };
    let Some(mut draft) = ui.draft(state.initial.view()) else {
        return;
    };
    for (i, e) in state.eaves.iter().enumerate() {
        if ui.on_page(&e.page) {
            state.active.set(i);
            let name = edge_key(e.number);
            if draft.view().field(&name).flag(c"reset") {
                e.reset(draft.edit().field(&name));
                for k in ["gutter", "start", "end", "a", "b", "insetA", "insetB"] {
                    ui.sync(
                        state.initial.view(),
                        draft.view(),
                        &key(format!("edge{}.{k}", e.number)),
                    );
                }
            }
            let row = draft.view().field(&name);
            let on = !row.is(c"gutter", OMIT);
            for field in ["a", "b", "start", "end", "insetA", "insetB"] {
                let available = match field {
                    "insetA" => !row.is(c"a", OMIT),
                    "insetB" => !row.is(c"b", OMIT),
                    _ => true,
                };
                ui.enable(&key(format!("edge{}.{field}", e.number)), on && available);
            }
        }
    }
    let issue = state.issue(draft.view());
    ui.allow_accept(issue.is_none());
    ui.hint(issue.unwrap_or(wide_str!(
        "Plan above, elevation below. Red outlets are omitted. Check each eave."
    )));
}

unsafe fn review(state: Drainage) -> Option<json::Owned> {
    let mut fields = state.fields();
    let mut draft = state.initial.view().duplicate()?;
    let state = Rc::new(state);
    let callback = InspectorContext::register(state.clone())?;
    let options=Inspector{context:callback.token(),diagram:Some(diagram),on_edit:Some(changed_fields),
        help:wide_ptr!("Trim the gutter from either end of the eave. Pipe offsets start at the trimmed ends. Automatic outlets without clear wall support are omitted. Choose a wall within 48 inches to attach a pipe, or Omit to leave it off."),..Default::default()};
    if !unsafe { fields.edit_using(wide_str!("Gutters and Downspouts"), &mut draft, options) }
        || state.issue(draft.view()).is_some()
    {
        return None;
    }
    // Keep only explicit changes. Automatic insets follow the eave and wall
    // after the user changes the roof shape.
    for e in &state.eaves {
        let name = edge_key(e.number);
        if e.is_default(draft.view().field(&name)) {
            draft.edit().unset(&name);
        } else {
            draft.edit().field(&name).unset(c"reset");
        }
    }
    Some(draft)
}

pub(super) unsafe fn review_new(mut plane: json::Owned) -> Option<json::Owned> {
    if app().main.get().is_null() {
        return Some(plane);
    }
    let mark = unsafe { PropertyMark::capture() }?;
    let tool = tool_generation();
    let state = Drainage::prepare(unsafe { PlanRef::from_raw(plan()) }, plane.view(), true)?;
    if state.eaves.is_empty() {
        return Some(plane);
    }
    let result = unsafe { review(state) }?;
    if tool != tool_generation() || !unsafe { mark.current() } {
        return None;
    }
    if result.view().count() > 0 {
        plane.edit().replace(c"drainage", result);
    }
    Some(plane)
}

pub(super) unsafe fn edit_selected() {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let row = drawing.field(c"roofPlanes").resolve_child(app().sel.get());
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    if row.is_null() || row.has(c"dormerId") || group_locked(lib, drawing, c"roofPlanes", row) {
        unsafe { notice(wide_ptr!("Select an unlocked roof plane first.")) };
        return;
    }
    let Some(target) = (unsafe { RoofTarget::capture(drawing, c"roofPlanes", row) }) else {
        return;
    };
    let Some(state) = Drainage::prepare(drawing, row, false).filter(|s| !s.eaves.is_empty()) else {
        unsafe {
            notice(wide_ptr!(
                "This plane has no exposed eave. Check the pitch, adjoining planes and walls."
            ))
        };
        return;
    };
    let Some(result) = (unsafe { review(state) }) else {
        return;
    };
    let Some(index) = (unsafe { target.locate() }) else {
        return;
    };
    let mut row = unsafe { PlanEdit::from_raw(plan()) }
        .into_field(c"roofPlanes")
        .into_at(index);
    if result.view().count() == 0 && !row.view().flag(c"auto") {
        row.unset(c"drainage");
    } else {
        row.replace(c"drainage", result);
    }
    unsafe { changed(true) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(json_text: &str) -> json::Owned {
        json::Owned::from_bytes(json_text.as_bytes()).unwrap()
    }

    #[test]
    fn automatic_outlets_stay_off_open_ground_and_side_returns() {
        let plane = row(r#"{"levelId":"L"}"#);
        let mut edge = RoofSegment {
            a: v(0., -20.),
            b: v(120., -20.),
            ha: 99.,
            hb: 99.,
            out: v(0., -1.),
            plane: plane.view(),
            down_a: true,
            down_b: true,
            gutter: true,
            ..Default::default()
        };
        let mut plan = row(
            r#"{"walls":[{"id":"w","levelId":"L","a":{"x":0,"y":0},"b":{"x":120,"y":0},"thickness":6,"height":100}],"openings":[{"wallId":"w","offset":12,"width":16}]}"#,
        );
        let automatic = compute(plan.view(), &edge, PlanRef::empty());
        assert_eq!(automatic.pipes[0].status, Status::Obstructed);
        assert_eq!(automatic.pipes[1].status, Status::Attached);
        assert!(!automatic.blocked());
        assert!((automatic.pipes[1].foot.y + 5.).abs() < 1e-6);
        let select = row(r#"{"a":"w","b":"omit"}"#);
        assert!(compute(plan.view(), &edge, select.view()).blocked());
        let moved = row(r#"{"a":"w","start":10,"insetA":40,"b":"omit"}"#);
        let placed = compute(plan.view(), &edge, moved.view());
        assert!(!placed.blocked());
        assert_eq!(placed.pipes[1].status, Status::Omitted);
        assert_eq!(placed.pipes[0].foot.x, 50.);
        let duplicates = row(r#"{"a":"wall","insetA":50,"b":"wall","insetB":70}"#);
        assert!(compute(plan.view(), &edge, duplicates.view()).blocked());
        edge.a = v(80., -30.);
        edge.b = v(80., -18.);
        edge.out = v(1., 0.);
        assert_eq!(
            compute(plan.view(), &edge, PlanRef::empty()).pipes[0].status,
            Status::SideReturn
        );
        assert!(compute(plan.view(), &edge, select.view()).pipes[0].attached());
        plan.edit().unset(c"walls");
        after_join(plan.view(), &mut edge);
        assert!(edge.gutter && !edge.down_a && !edge.down_b);
        assert_eq!(edge.run.unwrap().pipes[0].status, Status::Unsupported);
    }

    #[test]
    fn omitting_an_entry_gutter_caps_the_joint_without_adding_a_neighboring_pipe() {
        let auto = row(r#"{"auto":true}"#);
        let entry = row(r#"{"drainage":{"edge0":{"gutter":"omit"}}}"#);
        let mut edges = [
            RoofSegment {
                plane: auto.view(),
                kind: RoofBoundary::Eave,
                gutter: true,
                a: v(80., 118.),
                b: v(80., 46.),
                out: v(-1., 0.),
                span: 72.,
                ha: 108.,
                hb: 108.,
                ..Default::default()
            },
            RoofSegment {
                plane: entry.view(),
                kind: RoofBoundary::Eave,
                gutter: true,
                a: v(79.875, 46.),
                b: v(79.875, 58.),
                out: v(1., 0.),
                span: 12.,
                ha: 108.,
                hb: 108.,
                ..Default::default()
            },
        ];
        edges.iter_mut().for_each(before_join);
        connect_gutters(&mut edges, 120.);
        for e in &mut edges {
            after_join(PlanRef::empty(), e);
        }
        assert!(edges[0].gutter && edges[0].down_a && !edges[0].down_b);
        assert!(edges[0].cap_b && !edges[0].cap_a);
        assert!(!edges[1].gutter && !edges[1].down_a && !edges[1].down_b);
    }

    #[test]
    fn an_upper_outlet_needs_clear_support_on_the_floor_below() {
        let mut drawing = row(
            r#"{"levels":[{"id":"ground","kind":"floor","elevation":0,"height":96},
            {"id":"upper","kind":"floor","elevation":108}],"walls":[],"openings":[]}"#,
        );
        fn clear(plan: PlanRef<'_>) -> Status {
            lower_support(plan, 108., v(60., -5.), v(0., -1.))
        }
        assert_eq!(clear(drawing.view()), Status::Unsupported);
        let wall = row(
            r#"{"id":"w","levelId":"ground","a":{"x":0},"b":{"x":120},"thickness":6,"height":96}"#,
        );
        drawing.edit().field(c"walls").append_owned(wall);
        assert_eq!(clear(drawing.view()), Status::Attached);
        drawing
            .edit()
            .field(c"openings")
            .append_owned(row(r#"{"wallId":"w","offset":60,"width":36}"#));
        assert_eq!(clear(drawing.view()), Status::Obstructed);
    }
}
