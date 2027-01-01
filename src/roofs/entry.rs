//! Build and review an opening gable before changing the live drawing.
use super::*;
use crate::design_preview::{caption, key, panel, Plot};

type Problem = &'static [u16];

const NO_ROOF: Problem = wide_str!("The gable could not be built. Close the exterior walls and check which floors are included in Build Roof. Nothing changed.");
const NO_PAIR: Problem = wide_str!("The proposed roof has no visible pair of gable slopes over this opening. Check the eave width, nearby roof planes, pitch and overhang. Nothing changed.");
const LOCKED: Problem = wide_str!("The gable would change a locked roof plane or gable line. Unlock it before building. Nothing changed.");

pub(super) fn one_ring(points: &[V]) -> json::Owned {
    let mut set = json::Owned::empty_array();
    set.edit().append_owned(owned_ring(points.iter().copied()));
    set
}

fn notch(ring: PlanRef<'_>, cut: &[V], remove: bool) -> Option<json::Owned> {
    let left = one_ring(&ring_vec(ring));
    let right = one_ring(cut);
    let op = if remove {
        SHAPE_DIFFERENCE
    } else {
        SHAPE_UNION
    };
    let mut result = combine_shapes(left.view(), right.view(), op)?;
    if result.view().count() != 1 {
        return None;
    }
    let mut outline = result.edit().take_slot(0)?;
    let area = ring_signed_area(ring).abs();
    let expected = outline_area(cut).abs();
    if !normalize_ring(outline.edit())
        || ((area - ring_signed_area(outline.view()).abs()).abs() - expected).abs() > 0.1
    {
        return None;
    }
    Some(outline)
}

// With automatic roofs off, tie into just the eave over the opening.
// The two valleys and the notch in the host use exactly the same vertices.
fn local_gable(mut work: PlanEdit<'_>, line_index: i32) -> Option<()> {
    let plan = work.view();
    let line = plan.field(c"gableLines").at(line_index);
    let door = plan.field(c"openings").find_id(line.text(c"openingId"));
    let wall = plan.field(c"walls").find_id(door.text(c"wallId"));
    let level = plan.field(c"levels").find_id(line.text(c"levelId"));
    let center = center_of(line.point(c"a"), line.point(c"b"));
    let wall_point = wall.along(dot(sub(center, wall.point(c"a")), unit(wall.direction())));
    let out = unit(sub(center, wall_point));
    let width = length(line.direction());
    let host = roof_above(plan, level.id(), wall_point, None);
    if host.is_null()
        || host.has(c"entryGable")
        || host.num(c"pitch") < 1.
        || dot(host.point(c"up"), out) > -0.999
        || plan.field(c"roofPlanes").count() > 4094
    {
        return None;
    }
    let edge = roof_segments(plan, level)
        .into_iter()
        .filter(|e| {
            e.plane.same_node(host)
                && e.kind == RoofBoundary::Eave
                && dot(e.out, out) > 0.999
                && (e.ha - e.hb).abs() < 0.01
                && e.span > (width - 24.).max(12.) + 0.2
        })
        .min_by(|a, b| {
            dist(center, closest(center, a.a, a.b))
                .total_cmp(&dist(center, closest(center, b.a, b.b)))
        })?;
    let u = unit(sub(edge.b, edge.a));
    let half = 0.5 * width.min(edge.span - 0.25);
    let ideal = dot(sub(center, edge.a), u);
    let along = ideal.clamp(half + 0.125, edge.span - half - 0.125);
    if (ideal - along).abs() > half * 0.5 || dist(center, closest(center, edge.a, edge.b)) > 120. {
        return None;
    }
    let foot = add(edge.a, mul(u, along));
    let pitch = plan.settings().number(c"roofPitch", 6.).clamp(1., 120.);
    let tip = add(foot, mul(edge.out, -half * pitch / host.num(c"pitch")));
    let front = mul(
        edge.out,
        plan.settings().number(c"gableOverhang", 12.).max(6.),
    );
    let ridge = add(foot, front);
    let a = sub(foot, mul(u, half));
    let b = add(foot, mul(u, half));
    let valley = [a, tip, b];
    let footprint = [a, tip, b, add(b, front), add(a, front)];
    if [c"holes", c"cutouts"].into_iter().any(|k| {
        host.field(k)
            .children()
            .any(|hole| rings_overlap(foot, &footprint, &ring_vec(hole)))
    }) {
        return None;
    }
    let outline = notch(host.field(c"outline"), &valley, true)?;
    let id = line.id().to_owned();
    let host_id = host.id().to_owned();
    let was_auto = host.flag(c"auto");
    let index = plan.field(c"roofPlanes").id_index(&host_id)?;
    let mut slopes = Vec::new();
    for (side, endpoint) in [a, b].into_iter().enumerate() {
        let beyond = add(endpoint, front);
        let mut points = owned_ring([endpoint, beyond, ridge, tip]);
        if !normalize_ring(points.edit()) {
            return None;
        }
        let mut slope = RoofSurface {
            a: endpoint,
            b: beyond,
            normal: unit(sub(foot, endpoint)),
            base: roof_elevation(host, endpoint),
            pitch,
        }
        .plane(plan.settings(), level.id(), points);
        let mut row = slope.edit();
        row.set_text(
            c"id",
            &key(format!("rf_{}_{}", id.to_string_lossy(), side + 1)),
        );
        row.set_text(c"entryGable", &id);
        row.set_flag(c"auto", false);
        if !host.text(c"material").is_empty() {
            row.set_text(c"material", host.text(c"material"));
        }
        slopes.push(slope);
    }
    let mut target = work.field(c"roofPlanes").into_at(index);
    target.replace(c"outline", outline);
    mark_edited_plane(target);
    let mut record = work.field(c"gableLines").into_at(line_index);
    record.set_text(c"entryHost", &host_id);
    record.set_flag(c"entryAuto", was_auto);
    record.replace(c"entryValley", owned_ring(valley));
    record.set_point(c"a", add(a, front));
    record.set_point(c"b", add(b, front));
    for slope in slopes {
        if !work.field(c"roofPlanes").append_owned(slope) {
            return None;
        }
    }
    Some(())
}

// Rejoin just the triangular cut. Other edits and other gables on this
// plane survive. If the owner was reshaped, leave its new outline intact.
pub(crate) fn remove_entry_slopes(lib: PlanRef<'_>, work: &mut PlanEdit<'_>, index: i32) {
    let line = work.view().field(c"gableLines").at(index);
    let host = line.text(c"entryHost");
    if host.is_empty() {
        return;
    }
    let id = line.id().to_owned();
    let planes = work.view().field(c"roofPlanes");
    if let Some(i) = planes.id_index(host) {
        let valley = ring_vec(line.field(c"entryValley"));
        if valley.len() == 3 {
            if let Some(outline) = notch(planes.at(i).field(c"outline"), &valley, false) {
                let auto = line.flag(c"entryAuto")
                    && !work
                        .view()
                        .field(c"gableLines")
                        .children()
                        .any(|other| other.id() != line.id() && other.is(c"entryHost", host));
                let mut target = work.field(c"roofPlanes").into_at(i);
                target.replace(c"outline", outline);
                if auto {
                    target.set_flag(c"auto", true);
                    target.unset(c"edited");
                }
            }
        }
    }
    for i in (0..work.view().field(c"roofPlanes").count()).rev() {
        if work
            .view()
            .field(c"roofPlanes")
            .at(i)
            .is(c"entryGable", &id)
        {
            erase_row(lib, work, c"roofPlanes", i);
        }
    }
}

struct Picture {
    wall: i32,
    door: i32,
    slopes: Vec<i32>,
    line: i32,
    hidden: bool,
    covered: Option<usize>,
}

struct Proposal {
    work: json::Owned,
    pictures: Vec<Picture>,
    changes: Vec<(String, String)>,
    local: bool,
    auto: bool,
    floor_view: bool,
}

fn impact(
    library: PlanRef<'_>,
    before: PlanRef<'_>,
    after: PlanRef<'_>,
) -> Result<Vec<(String, String)>, Problem> {
    let old = before.field(c"roofPlanes");
    let new = after.field(c"roofPlanes");
    let mut changes = Vec::new();
    for (i, plane) in old.children().enumerate() {
        let next = new.find_id(plane.id());
        if plane.same_value(next) {
            continue;
        }
        if group_locked(library, before, c"roofPlanes", plane) {
            return Err(LOCKED);
        }
        if drainage::would_move(plane, next) {
            return Err(drainage::MOVED);
        }
        if !plane.flag(c"auto") && !plane.has(c"entryGable") && next.is_null() {
            return Err(wide_str!("This rebuild would delete a manual or edited roof. Turn on Retain manual and edited planes in Build Roof first."));
        }
        let action = if next.is_null() { "Remove" } else { "Change" };
        changes.push((
            format!("{action} plane {}", i + 1),
            plane.id().to_string_lossy().into_owned(),
        ));
    }
    for (i, plane) in new.children().enumerate() {
        if old.find_id(plane.id()).is_null() {
            if group_locked(library, before, c"roofPlanes", plane) {
                return Err(LOCKED);
            }
            changes.push((
                format!("Add plane {}", i + 1),
                plane.id().to_string_lossy().into_owned(),
            ));
        }
    }
    Ok(changes)
}

// Check the proposed slopes themselves, including roofs on an upper story.
// Sample just inside each edge so coincident valleys never count as cover.
fn covered_by(plan: PlanRef<'_>, slopes: &[i32]) -> Option<usize> {
    let planes = plan.field(c"roofPlanes");
    let mut cover = None;
    for &i in slopes {
        let face = planes.at(i);
        let pts = ring_vec(face.field(c"outline"));
        if pts.len() < 3 {
            return None;
        }
        let mid = mul(
            pts.iter().copied().fold(v(0., 0.), add),
            1. / pts.len() as f64,
        );
        for &corner in &pts {
            let q = add(mul(mid, 0.2), mul(corner, 0.8));
            if !inside_ring(face.field(c"outline"), q) {
                continue;
            }
            let z = roof_elevation(face, q) + 0.5;
            let (j, _) = planes.children().enumerate().find(|(j, other)| {
                !slopes.contains(&(*j as i32))
                    && roof_elevation(*other, q) > z
                    && inside_ring(other.field(c"outline"), q)
                    && !other
                        .field(c"cutouts")
                        .children()
                        .any(|r| inside_ring(r, q))
            })?;
            cover = Some(j + 1);
        }
    }
    cover
}

impl Proposal {
    fn prepare(
        library: PlanRef<'_>,
        drawing: PlanRef<'_>,
        changes: GableChanges,
        floor_view: bool,
    ) -> Result<Self, Problem> {
        if changes.create.is_empty() {
            return Err(wide_str!("Select a door or window on an exterior wall. Check for a full gable wall or locked opening or gable line."));
        }
        let count = changes.create.len() as i32;
        let mut source = BuildRoof::capture(drawing, 0).ok_or(NO_ROOF)?.source;
        source.edit().replace(
            c"openings",
            drawing.field(c"openings").duplicate().ok_or(NO_ROOF)?,
        );
        if !changes.apply(library, source.edit()) {
            return Err(NO_ROOF);
        }
        let end = source.view().field(c"gableLines").count();
        let start = end - count;
        if start < 0 {
            return Err(NO_ROOF);
        }
        let auto = drawing.settings().flag(c"autoRoof");
        let mut work = source.view().duplicate().ok_or(NO_ROOF)?;
        let local = !auto && (start..end).all(|i| local_gable(work.edit(), i).is_some());
        if !local {
            work = source;
            let result = rebuild_planes(library, work.edit(), c"keep");
            if !result.built {
                return Err(NO_ROOF);
            }
        }
        if !refresh_roof_openings(work.edit()) {
            return Err(NO_ROOF);
        }
        let changes = impact(library, drawing, work.view())?;
        let plan = work.view();
        let mut pictures = Vec::new();
        for i in start..end {
            let line = plan.field(c"gableLines").at(i);
            let door = plan
                .field(c"openings")
                .id_index(line.text(c"openingId"))
                .ok_or(NO_PAIR)?;
            let opening = plan.field(c"openings").at(door);
            let wall = plan
                .field(c"walls")
                .id_index(opening.text(c"wallId"))
                .ok_or(NO_PAIR)?;
            let name = format!("rf_{}", line.id().to_string_lossy());
            let mut hidden = false;
            let mut slopes = Vec::new();
            let mut directions = [false; 2];
            for (j, plane) in plan.field(c"roofPlanes").children().enumerate() {
                let id = plane.id().to_string_lossy();
                if !plane.is(c"entryGable", line.id())
                    && !(id == name || id.strip_prefix(&name).is_some_and(|s| s.starts_with('_')))
                {
                    continue;
                }
                let d = dot(plane.point(c"up"), unit(line.direction()));
                if d.abs() < 0.95 || plane.num(c"pitch") <= 0. || roof_surface_area(plane) < 1. {
                    continue;
                }
                directions[usize::from(d > 0.)] = true;
                hidden |= !item_visible(drawing, c"roofPlanes", plane, c"roof", true);
                slopes.push(j as i32);
            }
            if !directions.into_iter().all(|ok| ok) {
                return Err(NO_PAIR);
            }
            pictures.push(Picture {
                wall,
                door,
                covered: covered_by(plan, &slopes),
                slopes,
                line: i,
                hidden,
            });
        }
        Ok(Self {
            work,
            pictures,
            changes,
            local,
            auto,
            floor_view,
        })
    }

    fn fields(&self, mut draft: PlanEdit<'_>) -> InspectorFields {
        let mut fields = InspectorFields::default();
        let page = wide_str!("Gable");
        let mut choices = json::Owned::empty_array();
        let walls = self.work.view().field(c"walls");
        for (i, p) in self.pictures.iter().enumerate() {
            let name = format!("Gable {} on wall {}", i + 1, p.wall + 1);
            choices
                .edit()
                .append_owned(named_choice(&key(i.to_string()), &key(name)));
        }
        fields
            .add(page, c"which", wide_str!("Preview"), CHOICE)
            .items(choices);
        draft.set_text(c"which", c"0");
        fields
            .add(page, c"projection", wide_str!("Show"), CHOICE)
            .options(c"front=Front elevation|plan=Plan looking down|angled=Angled view");
        draft.set_text(c"projection", c"front");
        let mut read = |page: &[u16], name: &str, label: &str, value: &str| {
            let id = key(name);
            draft.set_text(&id, &key(value));
            fields.add(page, &id, &caption(label), READ_FIELD);
        };
        read(
            page,
            "build",
            "On OK",
            if self.local {
                "Join to existing eave"
            } else {
                "Rebuild roof now"
            },
        );
        read(page, "walls", "Wall changes", "None");
        read(
            page,
            "mode",
            "Automatic rebuild",
            if self.auto { "Stays on" } else { "Stays off" },
        );
        for (i, view) in self.pictures.iter().enumerate() {
            let status = if view.hidden {
                "Hidden. Turn on Roof in 3D Display Options".to_owned()
            } else if self.floor_view {
                "Hidden in Floor Overview. Use a full camera".to_owned()
            } else if let Some(n) = view.covered {
                format!("Hidden beneath plane {n}. Review its footprint")
            } else {
                continue;
            };
            read(
                page,
                &format!("status{i}"),
                &format!("Gable {}", i + 1),
                &status,
            );
        }
        let mut hosts = std::collections::BTreeSet::new();
        for p in &self.pictures {
            if hosts.insert(p.wall) {
                read(
                    page,
                    &format!("w{}", p.wall),
                    &format!("Host wall {}", p.wall + 1),
                    &walls.at(p.wall).id().to_string_lossy(),
                );
            }
        }
        for (i, (label, name)) in self.changes.iter().enumerate() {
            read(wide_str!("Roof changes"), &format!("r{i}"), label, name);
        }
        fields
    }

    fn paint(&self, dc: &mut SavedDc, r: tagRECT, index: usize, projection: &CStr) {
        let Some(p) = self.pictures.get(index) else {
            return;
        };
        let plan = self.work.view();
        let line = plan.field(c"gableLines").at(p.line);
        let opening = plan.field(c"openings").at(p.door);
        let wall = plan.field(c"walls").at(p.wall);
        let level = plan.field(c"levels").find_id(line.text(c"levelId"));
        let origin = wall.along(opening.num(c"offset"));
        let center = center_of(line.point(c"a"), line.point(c"b"));
        let normal = perp(unit(wall.direction()));
        let out = mul(
            normal,
            if dot(sub(center, origin), normal) > 0. {
                1.
            } else {
                -1.
            },
        );
        let right = perp(mul(out, -1.));
        let plan_view = projection == c"plan";
        let angled = projection == c"angled";
        let front = |q: V, z: f64| {
            let rel = sub(q, origin);
            let depth = dot(rel, out);
            let x = dot(rel, right);
            if plan_view {
                v(x, depth)
            } else {
                let height = level.num(c"elevation") - z;
                if angled {
                    v(x - 0.14 * depth, height + 0.23 * depth)
                } else {
                    v(x, height)
                }
            }
        };
        let door_x = opening.num(c"width") * 0.5;
        let sill = if plan_view {
            -wall.num(c"thickness") * 0.5
        } else {
            opening.num(c"sill")
        };
        let top = if plan_view {
            -sill
        } else {
            sill + opening.num(c"height")
        };
        let door = [
            v(-door_x, -sill),
            v(door_x, -sill),
            v(door_x, -top),
            v(-door_x, -top),
        ];
        let slopes = p
            .slopes
            .iter()
            .map(|&i| {
                let plane = plan.field(c"roofPlanes").at(i);
                let outline = plane.field(c"outline");
                let mut shape = outline
                    .children()
                    .map(|node| front(node.xy(), roof_elevation(plane, node.xy())))
                    .collect::<Vec<_>>();
                // In a straight elevation the top of a pitched plane
                // projects to a line. Show the edge of the actual board.
                if !plan_view && !angled && !shape.is_empty() {
                    shape.sort_by(|a, b| a.x.total_cmp(&b.x));
                    let (a, b) = (shape[0], shape[shape.len() - 1]);
                    let depth = v(0., plane.num(c"thickness").max(0.5));
                    shape = vec![a, b, add(b, depth), add(a, depth)];
                }
                shape
            })
            .collect::<Vec<_>>();
        let units = LengthFormat::of(plan);
        let title = format!(
            "Gable {} of {}   /   {} wide",
            index + 1,
            self.pictures.len(),
            units.text(length(line.direction()))
        );
        let mut note = if p.hidden {
            "Hidden in 3D. Turn on the Roof layer in Display Options.".to_string()
        } else if self.floor_view {
            "Floor Overview hides roofs. Open a full overview or exterior camera.".to_string()
        } else if let Some(n) = p.covered {
            format!("Hidden beneath roof plane {n}. Check that plane before building.")
        } else if self.local {
            let shift = dot(sub(center, origin), right);
            if shift.abs() > 0.1 {
                format!(
                    "Fits the eave. Ridge {} {} of center.",
                    units.text(shift.abs()),
                    if shift < 0. { "left" } else { "right" }
                )
            } else {
                "Only the entry eave changes.".to_owned()
            }
        } else {
            "Requires a roof rebuild. OK rebuilds it now.".to_owned()
        };
        note.push_str(&format!(
            " Review {} plane changes under Roof changes.",
            self.changes.len()
        ));
        let Some(r) = panel(
            dc,
            r,
            &title,
            &note,
            p.hidden || self.floor_view || p.covered.is_some(),
        ) else {
            return;
        };
        let Some(plot) = Plot::fit(r, door.into_iter().chain(slopes.iter().flatten().copied()))
        else {
            return;
        };
        let colors = ui_colors();
        let span = length(line.direction()) * 0.52;
        if plan_view {
            plot.line(dc, v(-span, 0.), v(span, 0.), colors.muted, 5);
        } else {
            plot.line(
                dc,
                v(-span, -wall.num(c"height")),
                v(span, -wall.num(c"height")),
                colors.muted,
                1,
            );
        }
        plot.polygon(dc, &door, colors.text, colors.raised);
        if opening
            .text(c"style")
            .to_bytes()
            .windows(6)
            .any(|k| k == b"double")
        {
            plot.line(dc, v(0., -sill), v(0., -top), colors.muted, 1);
        }
        for (i, shape) in slopes.iter().enumerate() {
            plot.polygon(
                dc,
                shape,
                colors.accent,
                blend_color(
                    colors.field,
                    colors.accent,
                    if i % 2 == 0 { 0.30 } else { 0.16 },
                ),
            );
            for (a, b) in shape.iter().zip(shape.iter().cycle().skip(1)) {
                plot.line(dc, *a, *b, colors.accent, 2);
            }
        }
        if plan_view {
            plot.line(
                dc,
                front(line.point(c"a"), 0.),
                front(line.point(c"b"), 0.),
                colors.accent,
                3,
            );
        }
    }
}

unsafe extern "C" fn diagram(dc: *mut c_void, r: tagRECT, draft: *mut Json, token: *mut c_void) {
    let Some(proposal) = InspectorContext::<Proposal>::lookup(token) else {
        return;
    };
    let index = unsafe { PlanRef::from_raw(draft) }
        .text(c"which")
        .to_string_lossy()
        .parse()
        .unwrap_or(0);
    if let Some(mut canvas) = unsafe { SavedDc::save(dc) } {
        proposal.paint(
            &mut canvas,
            r,
            index,
            unsafe { PlanRef::from_raw(draft) }.text(c"projection"),
        );
    }
}

pub(super) unsafe fn review() {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let result = {
        let editor = app();
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let graph = unsafe { FaceView::from_raw(editor.faces.as_ptr()) };
        let temporary = unsafe { PlanRef::from_raw(editor.room_refs.get()) };
        let sides = RoofSides::new(library, drawing, temporary, graph, editor.level.get());
        let selection = unsafe { selection_slots(drawing, &editor) };
        let changes = GableChanges::collect(library, drawing, &sides, &selection, false);
        Proposal::prepare(library, drawing, changes, editor.view.get() == FLOOR_VIEW)
    };
    let proposal = match result {
        Ok(proposal) => Rc::new(proposal),
        Err(problem) => {
            unsafe { notice(problem.as_ptr().cast_mut()) };
            return;
        }
    };
    let mut draft = json::Owned::empty_object();
    let mut fields = proposal.fields(draft.edit());
    let Some(callback) = InspectorContext::register(proposal.clone()) else {
        return;
    };
    let options=Inspector {
        context:callback.token(), diagram:Some(diagram), initial_page:wide_ptr!("Gable"),
        help:wide_ptr!("The blue slopes show the proposed roof above the opening. Review the host wall and the Roof changes page. OK builds the shown planes. Cancel leaves the house untouched."),
        ..Default::default()
    };
    if !unsafe { fields.edit_using(wide_str!("Gable Over Door or Window"), &mut draft, options) }
        || !unsafe { mark.current() }
    {
        return;
    }
    std::mem::drop(callback);
    let Ok(mut result) = Rc::try_unwrap(proposal) else {
        return;
    };
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    for group in [c"gableLines", c"roofPlanes"] {
        let mut rows = json::Owned::empty_array();
        if result.work.edit().field(group).swap_contents(&mut rows) {
            apply_reviewed_rows(lib, &mut drawing, group, rows);
        }
    }
    unsafe { changed(true) };
}
