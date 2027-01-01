//! Local roof and ceiling review. Geometry, locks and the proposed outlines
//! are copied before opening the dialog. The accepted outlines are also the
//! ones used by the section and the axonometric preview.
use super::entry::one_ring;
use super::*;
use crate::design_preview::{caption, key, panel, split, warning, Plot};

type Problem = &'static [u16];
const COMPLEX:Problem=wide_str!("Cannot resolve the porch boundary or roofing cuts. Check overlapping walls and roof outlines. Nothing changed.");
const PROTECTED:Problem=wide_str!("The update would cut a locked plane, a roof opening or a detailed gable. Resolve it in the roof editor first.");
const CHOICE_REQUIRED: Problem =
    wide_str!("Choose whether to leave the roof unchanged or update it to fit.");
const CONFIRM: Problem = wide_str!(
    "Roof conflicts remain. Adjust the ceiling, update the roof or explicitly keep the conflicts."
);
const LIMIT:Problem=wide_str!("Set a high edge at or above the low edge, with a pitch from 0 to 24 per 12 and heights from 24 to 600 inches.");
const FIT: &CStr = c"fit";
const LEAVE: &CStr = c"leave";
const CLEARANCE: f64 = 0.125;

#[derive(Clone, Copy)]
struct Surface {
    gradient: V,
    height: f64,
    depth: f64,
}

impl Surface {
    fn read(row: PlanRef<'_>) -> Self {
        Self {
            gradient: mul(row.point(c"up"), row.num(c"pitch") / 12.),
            height: roof_elevation(row, v(0., 0.)),
            depth: row.num(c"thickness"),
        }
    }
    fn top(self, p: V) -> f64 {
        self.height + dot(self.gradient, p)
    }
    fn bottom(self, p: V) -> f64 {
        self.top(p) - self.depth
    }
    fn conflict(self, ceiling: Self, p: V) -> f64 {
        ceiling.top(p) - self.bottom(p)
    }
}

struct Contact {
    index: i32,
    id: CString,
    face: Surface,
    parts: Vec<Vec<V>>,
    action: Option<&'static str>,
}

impl Contact {
    fn intrusion(&self, ceiling: Surface) -> f64 {
        self.parts
            .iter()
            .flatten()
            .map(|&p| self.face.conflict(ceiling, p))
            .fold(f64::NEG_INFINITY, f64::max)
    }
}

// A miter at a short return can go past a parallel neighbor and back.
// Remove the zero-area spur for polygon operations only, leaving the
// measured room and its wall junctions intact.
fn clean(mut pts: Vec<V>) -> Option<Vec<V>> {
    if pts.len() > 2048 {
        return None;
    }
    loop {
        let n = pts.len();
        if n < 3 {
            return None;
        }
        let Some(i) = (0..n).find(|&i| {
            let a = pts[(i + n - 1) % n];
            let b = pts[i];
            let c = pts[(i + 1) % n];
            dist(a, b) < 0.001 || cross(unit(sub(c, a)), sub(b, a)).abs() < 0.0001
        }) else {
            break;
        };
        pts.remove(i);
    }
    if outline_area(&pts) < 0. {
        pts.reverse();
    }
    simple_outline(&pts).then_some(pts)
}

fn pieces(result: PlanRef<'_>) -> Vec<Vec<V>> {
    result
        .children()
        .map(ring_vec)
        .filter(|q| outline_area(q).abs() > 0.001)
        .collect()
}

fn intersection_with(a: &[V], b: &[V]) -> Option<Vec<Vec<V>>> {
    let a = one_ring(a);
    let b = one_ring(b);
    let result = combine_shapes(a.view(), b.view(), SHAPE_INTERSECTION)?;
    Some(pieces(result.view()))
}

fn clear_openings_from(parts: &mut Vec<Vec<V>>, plane: PlanRef<'_>) -> Option<()> {
    let holes = plane_openings(plane);
    if parts.is_empty() || holes.count() == 0 {
        return Some(());
    }
    let mut coverage = json::Owned::empty_array();
    for ring in parts.drain(..) {
        coverage.edit().append_owned(owned_ring(ring));
    }
    *parts = pieces(combine_shapes(coverage.view(), holes, SHAPE_DIFFERENCE)?.view());
    Some(())
}

fn rings_area(parts: &[Vec<V>]) -> f64 {
    parts.iter().map(|q| outline_area(q)).sum::<f64>().abs()
}

fn near(a: Bounds, b: Bounds) -> bool {
    a.lo.x < b.hi.x && b.lo.x < a.hi.x && a.lo.y < b.hi.y && b.lo.y < a.hi.y
}

fn room_cover(
    drawing: PlanRef<'_>,
    graph: FaceView<'_>,
    room: i32,
    inside: &[V],
) -> Option<Vec<V>> {
    let walls = drawing.field(c"walls");
    let over = drawing
        .settings()
        .number(c"eaveOverhang", 12.)
        .clamp(0., 48.);
    let mut points = Vec::new();
    let mut shifts = Vec::new();
    for &k in graph.boundary_edges(room) {
        let (e, p, q) = graph.directed(k)?;
        let wall = walls.resolve_child(e.wall);
        // Short returns join the frame to the wall. Overhanging them would
        // cut across the house instead of stopping at the wall.
        let rail = (wall.is(c"kind", c"deck-railing") || wall.is(c"kind", c"railing"))
            && dist(p, q) > wall.num(c"thickness") * 1.5;
        points.push(p);
        shifts.push(if rail {
            -(over + wall.num(c"thickness") * 0.5)
        } else {
            0.
        });
    }
    let first = one_ring(inside);
    for outline in [offset_ring(&points, &shifts), points] {
        if let Some(cleaned) = clean(outline) {
            let second = one_ring(&cleaned);
            if let Some(diff) = combine_shapes(first.view(), second.view(), SHAPE_DIFFERENCE) {
                if rings_area(&pieces(diff.view())) < 0.05 {
                    return Some(cleaned);
                }
            }
        }
    }
    // An outline with a narrow return may not accept a uniform eave.
    Some(inside.to_vec())
}

struct Fit {
    ring: Vec<V>,
    // The renderer measures slope from all wall corners, including short returns.
    corners: Vec<V>,
    cover: Vec<V>,
    contacts: Vec<Contact>,
    gaps: Vec<Vec<V>>,
    room_id: CString,
    level_id: CString,
    base: f64,
    finish: f64,
    axis: V,
    units: LengthFormat,
    settings: json::Owned,
    proposed: Result<json::Owned, Problem>,
    prior: Option<i32>,
    initial: json::Owned,
    last: RefCell<json::Owned>,
    affected: usize,
    replacements: usize,
}

fn cut_face(row: PlanRef<'_>, cover: PlanRef<'_>) -> Result<json::Owned, Problem> {
    let outline = one_ring(&ring_vec(row.field(c"outline")));
    let result = combine_shapes(outline.view(), cover, SHAPE_DIFFERENCE).ok_or(COMPLEX)?;
    let mut parts = pieces(result.view());
    // A local edit must not delete an entire existing plane or leave an
    // untracked island with its own openings or manually positioned trim.
    if parts.iter().filter(|q| outline_area(q) > 0.).count() != 1 || row.has(c"entryGable") {
        return Err(wide_str!("This fit would remove a manual plane or split a plane. Adjust that roof plane separately first."));
    }
    let mut next = row.duplicate().ok_or(COMPLEX)?;
    let mut edit = next.edit();
    if row.has(c"holes") && !row.has(c"cutouts") {
        edit.replace(c"cutouts", row.field(c"holes").duplicate().ok_or(COMPLEX)?);
    }
    for ring in parts.drain(..) {
        let outer = outline_area(&ring) > 0.;
        let ring = owned_ring(clean(ring).ok_or(COMPLEX)?);
        if outer {
            edit.replace(c"outline", ring);
        } else {
            edit.ensure_array(c"cutouts").append_owned(ring);
        }
    }
    if let Some(holes) = edit.view().field(c"cutouts").duplicate() {
        edit.replace(c"holes", holes);
    }
    if drainage::would_move(row, edit.view()) {
        return Err(drainage::MOVED);
    }
    mark_edited_plane(edit);
    Ok(next)
}

impl Fit {
    fn prepare(
        lib: PlanRef<'_>,
        drawing: PlanRef<'_>,
        graph: FaceView<'_>,
        room: i32,
        spec: PlanRef<'_>,
        height: f64,
    ) -> Result<Self, Problem> {
        let found = graph.room(room).ok_or(COMPLEX)?;
        let tag = drawing.field(c"roomTags").resolve_child(found.tag);
        let level = drawing.field(c"levels").find_id(tag.text(c"levelId"));
        if tag.is_null() || level.is_null() {
            return Err(COMPLEX);
        }
        let corners = graph.corners(room).to_vec();
        let ring = clean(corners.clone()).ok_or(COMPLEX)?;
        let cover = room_cover(drawing, graph, room, &ring).ok_or(COMPLEX)?;
        let bounds = ring_bounds(&cover);
        let mask = one_ring(&cover);
        let mut contacts = Vec::new();
        let mut blocked = None;
        let planes = drawing.field(c"roofPlanes");
        let mut proposed = planes.duplicate().ok_or(COMPLEX)?;
        let mut prior = None;
        let mut covered = json::Owned::empty_array();
        let mut affected = 0;
        let mut replace = Vec::new();
        let room_id = tag.id().to_owned();
        let level_id = level.id().to_owned();
        let base = level.num(c"elevation");
        let finish = spec.number(c"finish", 0.5).max(0.01);
        if drawing.field(c"layerLocks").flag(c"roof") {
            blocked = Some(PROTECTED);
        }
        for (k, row) in planes.children().enumerate() {
            if !row.is(c"levelId", level.id()) || row.has(c"returnOf") || row.has(c"dormerId") {
                continue;
            }
            let index = k as i32;
            let own = row.is(c"porchRoom", &room_id);
            let q = ring_vec(row.field(c"outline"));
            if !own && !near(bounds, ring_bounds(&q)) {
                continue;
            }
            let mut parts = intersection_with(&ring, &q).ok_or(COMPLEX)?;
            clear_openings_from(&mut parts, row).ok_or(COMPLEX)?;
            let overlaps = intersection_with(&cover, &q).ok_or(COMPLEX)?;
            if !own && overlaps.is_empty() && parts.is_empty() {
                continue;
            }
            for poly in &parts {
                if outline_area(poly) > 0. {
                    covered
                        .edit()
                        .append_owned(owned_ring(poly.iter().copied()));
                }
            }
            // A detached porch can have its own automatic hip roof. Replace
            // only complete generated faces inside the reviewed footprint.
            // A manual face, a linked detail or a lock must survive the edit.
            let area = outline_area(&q).abs();
            let complete = !own
                && row.flag(c"auto")
                && !row.flag(c"edited")
                && row.field(c"drainage").count() == 0
                && !row.has(c"entryGable")
                && area > 0.1
                && (rings_area(&overlaps) - area).abs() < 0.01;
            let action = if own {
                if prior.replace(index).is_some() {
                    blocked = Some(COMPLEX);
                }
                Some("Refit")
            } else if complete {
                Some("Replace auto")
            } else if !overlaps.is_empty() {
                Some("Trim")
            } else {
                None
            };
            if action.is_some() {
                affected += 1;
                if group_locked(lib, drawing, c"roofPlanes", row)
                    || row.has(c"entryGable")
                    || [c"dormers", c"skylights", c"gableLines"]
                        .iter()
                        .any(|&key| {
                            drawing
                                .field(key)
                                .children()
                                .any(|o| o.is(c"planeId", row.id()) || o.is(c"entryHost", row.id()))
                        })
                    || plane_openings(row).children().any(|r| {
                        intersection_with(&cover, &ring_vec(r)).is_none_or(|p| !p.is_empty())
                    })
                {
                    blocked = Some(PROTECTED);
                }
                if complete && blocked.is_none() {
                    replace.push(index);
                } else if !own && blocked.is_none() {
                    match cut_face(row, mask.view()) {
                        Ok(next) => {
                            proposed.edit().at(index).replace_contents(next);
                        }
                        Err(problem) => blocked = Some(problem),
                    }
                }
            }
            contacts.push(Contact {
                index,
                id: row.id().to_owned(),
                face: Surface::read(row),
                parts,
                action,
            });
        }
        let inset = one_ring(&ring);
        let mut gaps = pieces(
            combine_shapes(inset.view(), covered.view(), SHAPE_DIFFERENCE)
                .ok_or(COMPLEX)?
                .view(),
        );
        // A closed cutout is not part of an outer polygon's coverage.
        for contact in &contacts {
            for part in &contact.parts {
                if outline_area(part) < 0. {
                    let mut hole = part.clone();
                    hole.reverse();
                    gaps.push(hole);
                }
            }
        }
        if prior.is_none() && planes.count() - replace.len() as i32 >= 4096 {
            blocked = Some(COMPLEX);
        }
        for &index in replace.iter().rev() {
            proposed.edit().remove(index);
            if let Some(ref mut i) = prior {
                if *i > index {
                    *i -= 1;
                }
            }
        }
        let mut direction = spec.duplicate().unwrap_or_else(json::Owned::empty_object);
        direction.edit().unset(c"lowEdge");
        let axis = room_slope_axis(drawing, graph, room, direction.view(), true);
        let units = LengthFormat::of(drawing);
        let settings = drawing.settings().duplicate().ok_or(COMPLEX)?;
        let mut initial = json::Owned::empty_object();
        let mut f = initial.edit();
        f.set_text(c"action", c"choose");
        f.set_text(
            c"edge",
            if spec.has(c"lowEdge") {
                spec.text(c"lowEdge")
            } else {
                c"auto"
            },
        );
        f.set_text(c"control", c"pitch");
        f.set_number(c"low", height);
        let pitch = spec.number(c"pitch", 6.);
        f.set_number(c"pitch", pitch);
        let (lo, hi) = axis_span(&corners, shed_axis(spec.text(c"lowEdge"), axis));
        f.set_number(c"high", height + (hi - lo) * pitch / 12.);
        f.set_flag(c"follow", spec.flag(c"followRoof"));
        f.set_flag(c"adjust", spec.option(c"adjustWalls", true));
        f.set_text(c"view", c"both");
        f.set_text(c"from", c"rear");
        f.set_text(c"cut", c"worst");
        let last = RefCell::new(initial.view().duplicate().ok_or(COMPLEX)?);
        Ok(Self {
            ring,
            corners,
            cover,
            contacts,
            gaps,
            room_id,
            level_id,
            base,
            finish,
            axis,
            units,
            settings,
            proposed: blocked.map_or(Ok(proposed), Err),
            prior,
            initial,
            last,
            affected,
            replacements: replace.len(),
        })
    }
}

impl Fit {
    fn rise(&self, d: PlanRef<'_>) -> V {
        shed_axis(d.text(c"edge"), self.axis)
    }
    fn span(&self, d: PlanRef<'_>) -> f64 {
        let (lo, hi) = axis_span(&self.corners, self.rise(d));
        (hi - lo).max(0.01)
    }
    fn ceiling(&self, d: PlanRef<'_>) -> Surface {
        let gradient = mul(self.rise(d), d.num(c"pitch") / 12.);
        let height = self.base + d.num(c"low") + self.finish - axis_span(&self.corners, gradient).0;
        Surface {
            gradient,
            height,
            depth: self.finish,
        }
    }
    fn fitted(&self, d: PlanRef<'_>) -> Surface {
        let c = self.ceiling(d);
        let depth = square_depth(self.settings.view(), d.num(c"pitch"));
        Surface {
            gradient: c.gradient,
            height: c.height + depth + CLEARANCE,
            depth,
        }
    }
    fn dimension_issue(&self, d: PlanRef<'_>) -> bool {
        !(0.0..=24.).contains(&d.num(c"pitch"))
            || !(24.0..=600.).contains(&d.num(c"low"))
            || !(d.num(c"low")..=600.).contains(&d.num(c"high"))
    }
    fn conflict(&self, ceiling: Surface) -> bool {
        rings_area(&self.gaps) > 0.05 || self.contacts.iter().any(|p| p.intrusion(ceiling) > 0.001)
    }
    fn problem(&self, d: PlanRef<'_>) -> Option<Problem> {
        if self.dimension_issue(d) {
            return Some(LIMIT);
        }
        if d.is(c"action", FIT) {
            if let (Some(i), Ok(planes)) = (self.prior, &self.proposed) {
                let old = planes.view().at(i);
                if old.field(c"drainage").count() > 0
                    && drainage::would_move(old, self.new_plane(d).view())
                {
                    return Some(drainage::MOVED);
                }
            }
            return self.proposed.as_ref().err().copied();
        }
        if !d.is(c"action", LEAVE) {
            return Some(CHOICE_REQUIRED);
        }
        if self.conflict(self.ceiling(d)) && !d.flag(c"confirm") {
            return Some(CONFIRM);
        }
        None
    }
    fn new_plane(&self, d: PlanRef<'_>) -> json::Owned {
        let normal = self.rise(d);
        let axis = mul(perp(normal), -1.);
        let (lo, hi) = axis_span(&self.cover, axis);
        let start = axis_span(&self.corners, normal).0;
        let a = add(mul(axis, lo), mul(normal, start));
        let b = add(mul(axis, hi), mul(normal, start));
        let plane = RoofSurface {
            a,
            b,
            normal,
            base: self.fitted(d).top(a),
            pitch: d.num(c"pitch"),
        };
        let mut row = plane.plane(
            self.settings.view(),
            &self.level_id,
            owned_ring(self.cover.iter().copied()),
        );
        row.edit().set_text(c"porchRoom", &self.room_id);
        row.edit().set_flag(c"auto", false);
        row
    }

    fn decision(self, d: PlanRef<'_>) -> Option<ShedDecision> {
        if self.problem(d).is_some() {
            return None;
        }
        let planes = if d.is(c"action", FIT) {
            let mut plane = self.new_plane(d);
            let mut result = self.proposed.ok()?;
            if let Some(index) = self.prior {
                let mut current = result.edit();
                let mut row = current.at(index);
                // Preserve the original identity, finish and trim choices.
                plane.edit().unset(c"material");
                row.merge(plane);
            } else {
                plane.edit().set_text(c"id", &entity_name(b'r'));
                if !result.edit().append_owned(plane) {
                    return None;
                }
            }
            Some(result)
        } else {
            None
        };
        let mut spec = json::Owned::empty_object();
        let mut data = spec.edit();
        data.set_text(c"type", c"vaulted");
        data.set_text(c"lowEdge", d.text(c"edge"));
        data.set_number(c"pitch", d.num(c"pitch"));
        data.set_number(c"height", d.num(c"low"));
        data.set_flag(c"adjustWalls", d.flag(c"adjust"));
        data.set_flag(c"followRoof", d.flag(c"follow"));
        Some(ShedDecision { planes, spec })
    }

    fn fields(&self) -> InspectorFields {
        let mut fields = InspectorFields::default();
        let page = wide_str!("Shed ceiling");
        fields
            .add(page, c"action", wide_str!("Roof on OK"), CHOICE)
            .options(
                c"choose=Choose before applying|leave=Leave roof unchanged|fit=Update roof to fit",
            );
        fields.add(page,c"edge",wide_str!("Low edge"),CHOICE)
            .options(c"auto=Use room direction and reverse|top=Top of plan|bottom=Bottom of plan|left=Left of plan|right=Right of plan");
        fields
            .add(page, c"control", wide_str!("Set slope by"), CHOICE)
            .options(c"pitch=Pitch|height=High edge height");
        fields
            .add(page, c"low", wide_str!("Low height above level"), POSITIVE)
            .range(96., 24., 600.);
        fields
            .add(page, c"pitch", wide_str!("Pitch"), ROOF_PITCH)
            .range(2., 0., 24.);
        fields
            .add(
                page,
                c"high",
                wide_str!("High height above level"),
                POSITIVE,
            )
            .range(108., 24., 600.);
        fields.add(page, c"follow", wide_str!("Follow roof above"), CHECK_BOX);
        fields.add(
            page,
            c"adjust",
            wide_str!("Move walls with ceiling"),
            CHECK_BOX,
        );
        fields.add(
            page,
            c"confirm",
            wide_str!("Keep unresolved conflicts"),
            CHECK_BOX,
        );
        let page = wide_str!("Preview");
        fields
            .add(page, c"view", wide_str!("Show"), CHOICE)
            .options(c"both=Section and 3D|section=Section only|space=3D only");
        fields
            .add(page, c"from", wide_str!("3D view from"), CHOICE)
            .options(c"rear=Rear|right=Right|front=Front|left=Left");
        fields
            .add(page, c"cut", wide_str!("Section through"), CHOICE)
            .options(c"worst=Largest conflict|middle=Center|one=First quarter|three=Third quarter");
        fields.add(
            page,
            c"coverage",
            wide_str!("Uncovered before fit"),
            READ_FIELD,
        );
        fields.add(page, c"clear", wide_str!("Overlap before fit"), READ_FIELD);
        fields.add(page, c"effect", wide_str!("On OK"), READ_FIELD);
        fields.add(
            page,
            c"automatic",
            wide_str!("Auto Rebuild Roofs"),
            READ_FIELD,
        );
        let page = wide_str!("Roof planes");
        fields.add(page, c"replace", wide_str!("Porch roof"), READ_FIELD);
        for c in &self.contacts {
            fields.add(
                page,
                &key(format!("contact{}", c.index)),
                &caption(&format!(
                    "Plane {}   {}",
                    c.index + 1,
                    c.id.to_string_lossy()
                )),
                READ_FIELD,
            );
        }
        fields
    }

    fn describe(&self, mut draft: PlanEdit<'_>) {
        let c = self.ceiling(draft.view());
        let fit = draft.view().is(c"action", FIT);
        let mut worst = 0_f64;
        for plane in &self.contacts {
            let amount = plane.intrusion(c);
            let fit_note = if fit {
                plane.action.unwrap_or("Keep")
            } else {
                "Keep"
            };
            let status = if amount > 0.001 {
                worst = worst.max(amount);
                format!("{} overlap", self.units.difference(amount))
            } else if plane.parts.is_empty() {
                "At eave".into()
            } else {
                format!("{} clear", self.units.difference((-amount).max(0.)))
            };
            draft.set_text(
                &key(format!("contact{}", plane.index)),
                &key(format!("{fit_note}. {status}")),
            );
        }
        let uncovered = (100. * rings_area(&self.gaps) / outline_area(&self.ring).abs().max(1.))
            .clamp(0., 100.);
        draft.set_text(c"coverage", &key(format!("{uncovered:.1}% of ceiling")));
        draft.set_text(c"clear", &key(self.units.difference(worst).into_owned()));
        draft.set_text(
            c"replace",
            if !fit {
                c"Keep existing roof"
            } else if self.prior.is_some() {
                c"Refit existing shed plane"
            } else {
                c"Add one shed plane"
            },
        );
        draft.set_text(
            c"automatic",
            if fit && self.settings.view().flag(c"autoRoof") {
                c"Turns off for manual roof"
            } else {
                c"Unchanged"
            },
        );
        let effect = if fit {
            format!("Fit shed. {} existing planes affected", self.affected)
        } else if draft.view().is(c"action", LEAVE) {
            "Edit ceiling only. Keep roof planes".into()
        } else {
            "Select Roof on OK first".into()
        };
        draft.set_text(c"effect", &key(effect));
    }

    fn update(&self, ui: &InspectorUpdate, mut draft: json::Owned) {
        let last = self.last.borrow();
        let d = draft.view();
        let by_height = d.is(c"control", c"height");
        let span = self.span(d);
        let low = d.num(c"low");
        let high = d.num(c"high");
        let pitch = d.num(c"pitch");
        let moved = [c"edge", c"action", c"low", c"high", c"pitch", c"follow"]
            .iter()
            .any(|&k| !last.view().field(k).same_value(d.field(k)));
        std::mem::drop(last);
        if by_height {
            draft.edit().set_number(c"pitch", 12. * (high - low) / span);
        } else {
            draft.edit().set_number(c"high", low + span * pitch / 12.);
        }
        if moved && draft.view().flag(c"confirm") {
            draft.edit().set_flag(c"confirm", false);
        }
        self.describe(draft.edit());
        let d = draft.view();
        for k in [
            c"high",
            c"pitch",
            c"confirm",
            c"coverage",
            c"clear",
            c"effect",
            c"automatic",
            c"replace",
        ] {
            ui.sync(self.initial.view(), d, k);
        }
        for p in &self.contacts {
            ui.sync(self.initial.view(), d, &key(format!("contact{}", p.index)));
        }
        ui.enable_input(c"high", by_height);
        ui.enable_input(c"pitch", !by_height);
        ui.enable_input(
            c"confirm",
            d.is(c"action", LEAVE) && self.conflict(self.ceiling(d)),
        );
        let issue = self.problem(d);
        ui.allow_accept(issue.is_none());
        ui.hint(issue.unwrap_or(wide_str!("Blue is the ceiling. Red shows interference. Gold shows missing roof cover. Review the Roof planes page.")));
        self.last.replace(draft);
    }
}

pub(crate) struct ShedDecision {
    planes: Option<json::Owned>,
    spec: json::Owned,
}

impl ShedDecision {
    pub(crate) fn set_ceiling(&self, mut draft: PlanEdit<'_>) {
        for k in [c"_finished", c"_rough", c"_ceilingElevation", c"_flat"] {
            draft.unset(k);
        }
        draft.set_flag(c"followHeight", false);
        draft.ensure_object(c"ceiling").merge_from(self.spec.view());
    }
    pub(crate) fn updates_roof(&self) -> bool {
        self.planes.is_some()
    }
    pub(crate) fn apply(self, lib: PlanRef<'_>, drawing: &mut PlanEdit<'_>) {
        if let Some(planes) = self.planes {
            apply_reviewed_rows(lib, drawing, c"roofPlanes", planes);
            drawing
                .ensure_object(c"settings")
                .set_flag(c"autoRoof", false);
        }
    }
}

fn gold() -> u32 {
    if ui_colors().dark {
        0x54c9f9
    } else {
        0x007cb3
    }
}

struct Slice {
    roof: Surface,
    label: String,
    interval: Range1,
}

impl Fit {
    fn cut(&self, d: PlanRef<'_>) -> f64 {
        let side = perp(self.rise(d));
        let (lo, hi) = axis_span(&self.ring, side);
        let center = (lo + hi) * 0.5;
        match d.text(c"cut").to_bytes() {
            b"one" => (3. * lo + hi) * 0.25,
            b"three" => (lo + 3. * hi) * 0.25,
            b"middle" => center,
            _ => {
                let c = self.ceiling(d);
                let mut worst = 0.;
                let mut best = center;
                for contact in &self.contacts {
                    for &p in contact.parts.iter().flatten() {
                        let depth = contact.face.conflict(c, p);
                        if depth > worst {
                            worst = depth;
                            best = dot(p, side);
                        }
                    }
                }
                best * 0.99 + center * 0.01
            }
        }
    }

    fn section(&self, dc: &mut SavedDc, r: tagRECT, d: PlanRef<'_>, fit: bool) {
        let colors = ui_colors();
        let c = self.ceiling(d);
        let u = self.rise(d);
        let side = perp(u);
        let cross = self.cut(d);
        let at = |x: f64| add(mul(u, x), mul(side, cross));
        let mut cuts = Vec::new();
        let mut take = |ring: &[V], roof: Surface, label: String| {
            scan_intervals(ring, u, side, cross, |interval| {
                cuts.push(Slice {
                    roof,
                    label: label.clone(),
                    interval,
                })
            });
        };
        if fit {
            take(&self.cover, self.fitted(d), "Shed".into());
        } else {
            for face in &self.contacts {
                for q in &face.parts {
                    take(q, face.face, format!("#{}", face.index + 1));
                }
            }
        }
        let mut segments = Vec::new();
        scan_intervals(&self.ring, u, side, cross, |range| segments.push(range));
        let mut extents = Vec::new();
        for part in &segments {
            for x in [part.lo, part.hi] {
                extents.push(v(x, -c.bottom(at(x))));
            }
        }
        for part in &cuts {
            for x in [part.interval.lo, part.interval.hi] {
                extents.extend([v(x, -part.roof.top(at(x))), v(x, -part.roof.bottom(at(x)))]);
            }
        }
        let Some(plot) = Plot::fit(r, extents) else {
            return;
        };
        for part in &cuts {
            let (a, b) = (part.interval.lo, part.interval.hi);
            let roof = part.roof;
            let pa = at(a);
            let pb = at(b);
            let qa = v(a, -roof.bottom(pa));
            let qb = v(b, -roof.bottom(pb));
            let upper = [v(a, -roof.top(pa)), v(b, -roof.top(pb))];
            plot.polygon(
                dc,
                &[qa, qb, upper[1], upper[0]],
                colors.muted,
                colors.chrome,
            );
            let label_at = mul(add(add(qa, qb), add(upper[0], upper[1])), 0.25);
            if plot.at(qb).x - plot.at(qa).x > dc.text_height() * 2 {
                plot.label(dc, label_at, colors.text, &part.label);
            }
        }
        for part in segments {
            let mut stops = vec![part.lo, part.hi];
            for cut in &cuts {
                let (a, b) = (cut.interval.lo, cut.interval.hi);
                stops.extend([a, b]);
                // Split the cut exactly where the underside crosses the board.
                let ca = cut.roof.conflict(c, at(a));
                let cb = cut.roof.conflict(c, at(b));
                if ca * cb < 0. {
                    stops.push(a + (b - a) * ca / (ca - cb));
                }
            }
            stops.retain(|&x| x >= part.lo && x <= part.hi);
            stops.sort_by(f64::total_cmp);
            for pair in stops.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if b - a < 0.001 {
                    continue;
                }
                let x = (a + b) * 0.5;
                let roof = cuts
                    .iter()
                    .filter(|p| p.interval.lo < x && p.interval.hi > x)
                    .map(|p| p.roof)
                    .min_by(|a, b| a.bottom(at(x)).total_cmp(&b.bottom(at(x))));
                let pos = |t: f64| v(t, -c.bottom(at(t)));
                let conflict = roof.is_some_and(|r| r.conflict(c, at(x)) > 0.001);
                let ink = if roof.is_none() {
                    gold()
                } else if conflict {
                    warning()
                } else {
                    colors.accent
                };
                plot.line(dc, pos(a), pos(b), ink, 3);
                if let Some(roof) = roof {
                    if conflict {
                        let end = if roof.conflict(c, at(a)) > roof.conflict(c, at(b)) {
                            a
                        } else {
                            b
                        };
                        plot.line(dc, pos(end), v(end, -roof.bottom(at(end))), warning(), 2);
                    }
                    if d.flag(c"follow") {
                        let follow = |t: f64| v(t, self.finish + CLEARANCE - roof.bottom(at(t)));
                        plot.line(dc, follow(a), follow(b), colors.accent, 3);
                    }
                }
            }
        }
    }

    fn space(&self, dc: &mut SavedDc, r: tagRECT, d: PlanRef<'_>, fit: bool) {
        let colors = ui_colors();
        let c = self.ceiling(d);
        let angle: f64 = match d.text(c"from").to_bytes() {
            b"front" => -30.,
            b"left" => -120.,
            b"right" => 60.,
            _ => 150.,
        };
        let project = |p: V, z: f64| {
            let q = rotate(p, angle.to_radians());
            v(q.x, 0.48 * q.y - 0.88 * (z - self.base))
        };
        let shape = |ring: &[V], f: Surface| {
            ring.iter()
                .map(|&p| project(p, f.bottom(p)))
                .collect::<Vec<_>>()
        };
        let board = shape(&self.ring, c);
        let mut points = board.clone();
        let mut panels = Vec::new();
        if fit {
            panels.push((&self.cover, self.fitted(d), "Shed".to_owned()));
        } else {
            for face in &self.contacts {
                for q in &face.parts {
                    if outline_area(q) > 0. {
                        panels.push((q, face.face, format!("#{}", face.index + 1)));
                    }
                }
            }
        }
        for &(ring, roof, _) in &panels {
            points.extend(ring.iter().map(|&p| project(p, roof.top(p))));
            points.extend(shape(ring, roof));
        }
        let Some(plot) = Plot::fit(r, points) else {
            return;
        };
        plot.polygon(
            dc,
            &board,
            colors.accent,
            blend_color(colors.field, colors.accent, 0.12),
        );
        if !fit {
            for q in &self.gaps {
                plot.polygon(
                    dc,
                    &shape(q, c),
                    gold(),
                    blend_color(colors.field, gold(), 0.24),
                );
            }
        }
        for (q, roof, label) in panels {
            let underside = shape(q, roof);
            let top: Vec<_> = q.iter().map(|&p| project(p, roof.top(p))).collect();
            for i in 0..q.len() {
                let j = (i + 1) % q.len();
                plot.line(dc, top[i], top[j], colors.muted, 1);
                plot.line(dc, top[i], underside[i], colors.muted, 1);
            }
            plot.polygon(
                dc,
                &underside,
                colors.muted,
                blend_color(colors.field, colors.muted, 0.25),
            );
            if !fit {
                let mut clipped = vec![V::default(); q.len() * 2 + 4];
                let n = geometry::clip_into(
                    q,
                    sub(c.gradient, roof.gradient),
                    roof.height - roof.depth - c.height + 0.001,
                    &mut clipped,
                );
                if n >= 3 {
                    plot.polygon(
                        dc,
                        &shape(&clipped[..n], roof),
                        warning(),
                        blend_color(colors.field, warning(), 0.34),
                    );
                }
            }
            if d.flag(c"follow") && !fit {
                let panel: Vec<_> = q
                    .iter()
                    .map(|&p| project(p, roof.bottom(p) - self.finish - CLEARANCE))
                    .collect();
                for (&a, &b) in panel.iter().zip(panel.iter().cycle().skip(1)) {
                    plot.line(dc, a, b, colors.accent, 2);
                }
            }
            let bbox = ring_bounds(&underside);
            let mid = mul(add(bbox.lo, bbox.hi), 0.5);
            if plot.at(bbox.hi).x - plot.at(bbox.lo).x > dc.text_height() * 2 {
                let radius = dc.text_height();
                plot.dot(dc, mid, colors.field, radius);
                plot.label(dc, mid, colors.text, &label);
            }
        }
        if fit || !d.flag(c"follow") {
            for (&a, &b) in board.iter().zip(board.iter().cycle().skip(1)) {
                plot.line(dc, a, b, colors.accent, 2);
            }
        }
        let u = self.rise(d);
        let side = perp(u);
        let cross = self.cut(d);
        let section = |x: f64| {
            let p = add(mul(u, x), mul(side, cross));
            project(p, c.bottom(p))
        };
        scan_intervals(&self.ring, u, side, cross, |interval| {
            let a = section(interval.lo);
            let b = section(interval.hi);
            plot.line(dc, a, b, colors.text, 1);
            plot.dot(dc, a, colors.accent, 4);
            plot.dot(dc, b, colors.accent, 2);
        });
    }

    fn paint(&self, dc: &mut SavedDc, r: tagRECT, d: PlanRef<'_>) {
        let fit = d.is(c"action", FIT) && self.proposed.is_ok();
        let c = self.ceiling(d);
        let intrusions = self
            .contacts
            .iter()
            .filter(|p| p.intrusion(c) > 0.001)
            .map(|p| format!("#{}", p.index + 1))
            .collect::<Vec<_>>();
        let mut notes = Vec::new();
        if fit {
            if self.replacements > 0 {
                notes.push(format!(
                    "Replace {} automatic planes. Review all {} changes under Roof planes.",
                    self.replacements, self.affected
                ));
            } else {
                notes.push(format!(
                    "Full cover. {} existing planes affected. See Roof planes.",
                    self.affected
                ));
            }
            if self.settings.view().flag(c"autoRoof") {
                notes.push("Automatic roof rebuild turns off.".into());
            }
        } else {
            if !intrusions.is_empty() {
                notes.push(format!("Red overlap on {}.", intrusions.join(", ")));
            }
            if rings_area(&self.gaps) > 0.05 {
                notes.push(format!(
                    "Gold has no roof ({}).",
                    d.text(c"coverage").to_string_lossy()
                ));
            }
            if d.flag(c"follow") {
                notes.push("Blue follows the roof. Uncovered areas use the set pitch.".into());
            } else if notes.is_empty() {
                notes.push("The ceiling clears the roof.".into());
            }
        }
        let title = format!(
            "{}   {:.2} in 12",
            if fit {
                "Proposed roof"
            } else {
                "Existing roof"
            },
            d.num(c"pitch")
        );
        let Some(area) = panel(dc, r, &title, &notes.join(" "), !fit && self.conflict(c)) else {
            return;
        };
        if d.is(c"view", c"space") {
            self.space(dc, area, d, fit);
        } else if d.is(c"view", c"section") {
            self.section(dc, area, d, fit);
        } else {
            let (upper, lower) = split(area, 0.43);
            self.section(dc, upper, d, fit);
            self.space(dc, lower, d, fit);
        }
    }
}

unsafe extern "C" fn diagram(dc: *mut c_void, r: tagRECT, draft: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<Fit>::lookup(token) else {
        return;
    };
    if let Some(mut canvas) = unsafe { SavedDc::save(dc) } {
        state.paint(&mut canvas, r, unsafe { PlanRef::from_raw(draft) });
    }
}

unsafe extern "C" fn fields_changed(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<Fit>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, token) else {
        return;
    };
    if let Some(draft) = ui.draft(state.initial.view()) {
        state.update(&ui, draft);
    }
}

/// # Safety
/// The editor owns this room and the graph for the active level. Only the
/// caller applies the result, after checking the drawing and room again.
pub(crate) unsafe fn review_shed(
    index: i32,
    spec: PlanRef<'_>,
    default_height: f64,
) -> Option<ShedDecision> {
    let result = {
        let lib = unsafe { PlanRef::from_raw(scene_library().data) };
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let graph = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
        Fit::prepare(
            lib,
            drawing,
            graph,
            index,
            spec,
            spec.number(c"height", default_height),
        )
    };
    let mut fit = match result {
        Ok(state) => state,
        Err(issue) => {
            unsafe { notice(issue.as_ptr().cast_mut()) };
            return None;
        }
    };
    let mut draft = fit.initial.view().duplicate()?;
    fit.describe(draft.edit());
    fit.initial = draft.view().duplicate()?;
    let mut fields = fit.fields();
    let state = Rc::new(fit);
    let callback = InspectorContext::register(state.clone())?;
    let options=Inspector{context:callback.token(),diagram:Some(diagram),on_edit:Some(fields_changed),
        initial_page:wide_ptr!("Shed ceiling"),
        help:wide_ptr!("Set the low edge and choose a pitch or a high height. Follow roof above fits the board under existing cover and uses the chosen slope elsewhere. Keep the roof to edit the ceiling only, or fit a manual shed roof and trim the listed planes. The dot marks the low end of the section."),
        ..Default::default()};
    if !unsafe { fields.edit_using(wide_str!("Porch Ceiling and Roof Fit"), &mut draft, options) } {
        return None;
    }
    std::mem::drop(callback);
    Rc::try_unwrap(state).ok()?.decision(draft.view())
}
