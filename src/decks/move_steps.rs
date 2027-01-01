//! Pick the real opening wall for every generated tread and the pad. The
//! moving outline never writes to the house. Releasing it opens the same
//! edge inspector as a numeric edit.
use super::*;
use std::cell::RefCell;

#[derive(Clone, Copy)]
pub(crate) struct StairAssembly {
    pub(crate) wall: i32,
    at: V,
    axis: V,
    out: V,
    width: f64,
    top: f64,
    grade: f64,
    risers: i32,
}

fn point(q: V, h: f64) -> V3 {
    V3 {
        x: q.x,
        y: h,
        z: q.y,
    }
}

impl StairAssembly {
    fn depth(self) -> f64 {
        11. * f64::from(self.risers - 1)
    }
    fn pos(self, x: f64, y: f64) -> V {
        add(self.at, add(mul(self.axis, x), mul(self.out, y)))
    }
    fn contains(self, pos: V) -> bool {
        let delta = sub(pos, self.at);
        let x = dot(delta, self.axis).abs();
        let y = dot(delta, self.out);
        (y >= -2. && y <= self.depth() + 0.6 && x <= self.width * 0.5 + 0.5)
            || (y >= self.depth() - 0.5 && y <= self.depth() + 36.5 && x <= self.width * 0.5 + 6.5)
    }
    pub(crate) fn grip(self) -> V {
        self.pos(0., self.depth() + 18.)
    }
    fn handle(self) -> V3 {
        point(self.grip(), self.grade + 0.5)
    }
    pub(crate) fn lines(self, mut line: impl FnMut(V3, V3)) {
        let w = self.width * 0.5;
        let run = self.depth();
        let at = |x, y, z| point(self.pos(x, y), z);
        let h = self.grade + 0.5;
        for x in [-w, w] {
            line(at(x, 0., self.top), at(x, run, h));
            line(
                at(x.signum() * (w + 6.), run, h),
                at(x.signum() * (w + 6.), run + 36., h),
            );
        }
        for y in [run, run + 36.] {
            line(at(-w - 6., y, h), at(w + 6., y, h));
        }
        for j in 0..self.risers {
            let y = 11. * f64::from(j);
            let z = self.top - (self.top - self.grade) * f64::from(j) / f64::from(self.risers);
            line(at(-w, y, z), at(w, y, z));
        }
        let (a, b) = (-w - 2.25, w + 2.25);
        line(at(a, 0., self.top), at(b, 0., self.top));
        for x in [a, b] {
            line(at(x, -6., self.top), at(x, 4., self.top));
        }
    }
}

fn lookup(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    graph: FaceView<'_>,
    selected: Option<i32>,
    owner: *mut Json,
    hit: Option<V>,
) -> Option<StairAssembly> {
    let rows = drawing.field(c"walls");
    for (room, r) in graph.rooms().iter().enumerate() {
        if !owner.is_null() && owner != r.tag {
            continue;
        }
        let tag = drawing.field(c"roomTags").resolve_child(r.tag);
        let Some(kind) = room_platform_kind(lib, drawing, tag) else {
            continue;
        };
        let floor = drawing.field(c"levels").find_id(tag.text(c"levelId"));
        let top = floor.num(c"elevation") + deck_elevation(tag, kind);
        let grade = finished_grade(drawing);
        if top - grade <= 3. {
            continue;
        }
        for &k in graph.boundary_edges(room as i32) {
            let Some((s, a, b)) = graph.directed(k) else {
                continue;
            };
            let Some(index) = rows.child_index(s.wall) else {
                continue;
            };
            if selected.is_some_and(|id| index != id) {
                continue;
            }
            let w = rows.at(index);
            if !w.is(c"kind", c"deck-railing")
                || !w.field(c"deckRail").is(c"edge", c"steps")
                || dist(a, b) < 22.5
                || group_locked(lib, drawing, c"walls", w)
            {
                continue;
            }
            let axis = unit(sub(b, a));
            let out = mul(perp(axis), -1.);
            let stairs = StairAssembly {
                wall: index,
                at: add(mul(add(a, b), 0.5), mul(out, w.num(c"thickness") * 0.5)),
                axis,
                out,
                width: dist(a, b) - 4.5,
                top,
                grade,
                risers: ((top - grade) / 7.75 - 1e-9).ceil().clamp(1., 512.) as i32,
            };
            if hit.is_none_or(|p| stairs.contains(p)) {
                return Some(stairs);
            }
        }
    }
    None
}

// Called only on the editor thread, with live plan and face graph. The
// picked address can be an unrelated item and is never dereferenced.
pub(crate) unsafe fn pick_porch_steps(owner: *mut Json, at: V) -> *mut Json {
    if owner.is_null() {
        return owner;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if drawing.field(c"roomTags").child_index(owner).is_none() {
        return owner;
    }
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let graph = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
    lookup(lib, drawing, graph, None, owner, Some(at)).map_or(owner, |s| {
        drawing.field(c"walls").at(s.wall).as_ptr().cast_mut()
    })
}

pub(crate) unsafe fn current_steps() -> Option<StairAssembly> {
    if !editor_available()
        || selection_count() != 1
        || app().printing.get()
        || app().tool.get() != SELECT_TOOL
        || app().edit_mode.get() != 0
    {
        return None;
    }
    if app().drag.get() == DRAG_PORCH {
        if let Some(shape) = MOVING.with(|s| s.borrow().as_ref().map(|d| d.preview)) {
            return Some(shape);
        }
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let rows = drawing.field(c"walls");
    let id = rows.child_index(app().sel.get())?;
    if !rows.at(id).field(c"deckRail").is(c"edge", c"steps") {
        return None;
    }
    let graph = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    lookup(lib, drawing, graph, Some(id), null_mut(), None)
}

struct Moving {
    mark: PropertyMark,
    original: StairAssembly,
    preview: StairAssembly,
    start: f64,
    offset: f64,
    room: f64,
    current: f64,
}

thread_local! {
    static MOVING:RefCell<Option<Moving>>=const{RefCell::new(None)};
}

/// Project onto the edge in plan or use the closest point between the
/// viewing ray and the line through the handle in perspective.
unsafe fn position(steps: StairAssembly, pixel: V) -> Option<f64> {
    if app().view.get() == PLAN_VIEW {
        return Some(dot(sub(world(pixel), steps.grip()), steps.axis));
    }
    let (origin, ray) = unsafe { camera_ray(pixel) }?;
    let u = point(steps.axis, 0.);
    let gap = plus(origin, times(steps.handle(), -1.));
    let cos = dot3(u, ray);
    let den = 1. - cos * cos;
    (den > 1e-4).then(|| (dot3(gap, u) - dot3(gap, ray) * cos) / den)
}

pub(crate) unsafe fn begin_porch_drag(pixel: V, body: bool) -> bool {
    let Some(shape) = (unsafe { current_steps() }) else {
        return false;
    };
    if !body {
        let center = if app().view.get() == PLAN_VIEW {
            screen(shape.grip())
        } else {
            let Some((p, _, _)) = (unsafe { project_grip(shape.handle()) }) else {
                return false;
            };
            p
        };
        if dist(center, pixel) > f64::from(unsafe { handle_radius() } + 5) {
            return false;
        }
    }
    let Some((offset, room)) = (unsafe { edge::travel(shape.wall) }) else {
        return false;
    };
    let Some(start) = (unsafe { position(shape, pixel) }) else {
        return false;
    };
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return false;
    };
    MOVING.with(|s| {
        s.replace(Some(Moving {
            mark,
            original: shape,
            preview: shape,
            start,
            offset,
            room,
            current: offset,
        }))
    });
    app().drag.set(DRAG_PORCH);
    true
}

pub(crate) unsafe fn move_porch_drag(pixel: V) {
    let Some(shape) = MOVING.with(|s| s.borrow().as_ref().map(|d| d.original)) else {
        return;
    };
    let Some(p) = (unsafe { position(shape, pixel) }) else {
        return;
    };
    MOVING.with(|s| {
        let mut slot = s.borrow_mut();
        let Some(drag) = slot.as_mut() else { return };
        let next = (drag.offset + p - drag.start).clamp(0., drag.room);
        drag.current = if next < 1. {
            0.
        } else if drag.room - next < 1. {
            drag.room
        } else {
            next
        };
        drag.preview.at = add(shape.at, mul(shape.axis, drag.current - drag.offset));
    });
}

pub(crate) fn clear_porch_drag() {
    MOVING.with(|s| s.take());
}

pub(crate) unsafe fn finish_porch_drag(pixel: V, dragged: bool) {
    unsafe { move_porch_drag(pixel) };
    let Some(drag) = MOVING.with(|s| s.take()) else {
        return;
    };
    if dragged && (drag.current - drag.offset).abs() > 0.01 && unsafe { drag.mark.current() } {
        unsafe { edge::edit_selected(Some(drag.current)) };
    }
    unsafe { redraw() };
}

pub(crate) unsafe fn draw_porch_handle() {
    let Some(shape) = (unsafe { current_steps() }) else {
        return;
    };
    let center = shape.handle();
    let Some((_, u, w)) = (unsafe { project_grip(center) }) else {
        return;
    };
    let palette = plan_palette(unsafe { PlanRef::from_raw(app().prefs.get()) });
    let size = f64::from(unsafe { handle_radius() }).max(4.);
    let at = |x, y| plus(center, plus(times(u, x * size), times(w, y * size)));
    let q = [at(-1., -1.), at(1., -1.), at(1., 1.), at(-1., 1.)];
    gl::draw_layer(gl::Layer::Scene, |pass| {
        pass.placement(palette.selected_edge, false);
        pass.place_marker();
        pass.vertices(gl::Primitive::Lines, |v| shape.lines(|a, b| v.line(a, b)));
        pass.vertices(gl::Primitive::Quads, |v| {
            for p in q {
                v.point(p);
            }
        });
        pass.placement(palette.line, false);
        pass.vertices(gl::Primitive::Lines, |v| {
            for i in 0..4 {
                v.line(q[i], q[(i + 1) % 4]);
            }
            v.line(at(-0.8, 0.), at(0.8, 0.));
            v.line(at(0., -0.8), at(0., 0.8));
        });
    });
}
