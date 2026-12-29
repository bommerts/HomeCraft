//! Renovation Overlay: existing and proposed work, demolition and material
//! differences.
use crate::*;
use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, CString},
    rc::Rc,
    time::{Duration, Instant},
};

mod classify;
mod dialog;
mod overlay;
mod quantities;
mod store;

pub(crate) use dialog::show;

use classify::{classify, Drawings, Model};
use store::{existing, read_choices, Existing, View, FIELD};

/// Lists drawn with the existing condition although they are not compared.
const NOTES: [&CStr; 4] = [c"annotations", c"cadShapes", c"cadBlocks", c"cadBlockDefs"];
/// Settings of the open view, so the existing plan uses the same layers.
const LAYERS: [&CStr; 4] = [c"layerSets", c"activeLayerSet", c"userLayers", c"objectLayers"];

/// A committed state of the plan. Drags and tool previews are not in it.
#[derive(Clone, Copy, PartialEq)]
struct Key {
    plan: usize,
    instance: u32,
    revision: u64,
    overlay: u64,
}

struct Comparison {
    key: Key,
    existing: Rc<Existing>,
    model: Model,
}

/// The existing plan to draw in place of the open one.
struct FloorWork {
    key: Key,
    view: View,
    plan: json::Owned,
    level: i32,
    faces: DetectedFaces,
    /// Points into `faces`, and keeps the place found for the area label.
    header: Faces,
}

thread_local! {
    static COMPARED: RefCell<Option<Rc<Comparison>>> = const { RefCell::new(None) };
    static FLOOR: RefCell<Option<FloorWork>> = const { RefCell::new(None) };
    /// The item last reached with Go To, outlined for a short while.
    static FOCUS: RefCell<Option<(CString, Instant)>> = const { RefCell::new(None) };
    /// Whether a layout sheet is being drawn, and if so whether for output.
    static SHEET: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Draw a plan view of a layout sheet. A quick print of the plan itself is
/// not one, so it needs only the option for printing.
pub(crate) fn on_sheet<T>(output: bool, draw: impl FnOnce() -> T) -> T {
    scoped_value(&SHEET, Some(output), draw)
}

fn focused() -> Option<CString> {
    FOCUS.with_borrow(|focus| {
        let (id, since) = focus.as_ref()?;
        (since.elapsed() < Duration::from_secs(20)).then(|| id.clone())
    })
}

/// The view to draw now, which depends on where the plan is drawn.
fn active_view(overlay: PlanRef<'_>) -> View {
    let shown = !app().printing.get()
        || match SHEET.get() {
            Some(output) => overlay.flag(c"sheets") && (!output || overlay.flag(c"print")),
            None => overlay.flag(c"print"),
        };
    if shown { View::read(overlay) } else { View::Off }
}

/// Compare the open plan with its existing condition. The last result is
/// kept until the plan changes.
///
/// # Safety
/// Run on the editor thread while the open plan is stable.
unsafe fn compared() -> Option<Rc<Comparison>> {
    let doc = app().doc.get();
    // SAFETY: the caller keeps the plan alive and unchanged.
    let plan = unsafe { PlanRef::from_raw(doc.plan) };
    let key = Key {
        plan: doc.plan as usize,
        instance: doc.instance,
        revision: doc.current_step()?.revision,
        overlay: plan.field(FIELD).field(c"items").stamp(0),
    };
    // SAFETY: as above.
    let base = unsafe { existing(plan) }?;
    let known = COMPARED.with_borrow(Option::clone);
    if let Some(known) = known.filter(|c| c.key == key && Rc::ptr_eq(&c.existing, &base)) {
        return Some(known);
    }
    let from = Drawings {
        existing: base.plan.view(),
        saved: base.saved.view(),
        proposed: plan,
        // SAFETY: the catalog lives as long as the program.
        library: unsafe { PlanRef::from_raw(scene_library().data) },
    };
    let model = classify(from, &read_choices(plan.field(FIELD)));
    let result = Rc::new(Comparison { key, existing: base, model });
    COMPARED.set(Some(result.clone()));
    FLOOR.set(None);
    Some(result)
}

/// Free what is kept for a plan that has no existing condition any more.
fn forget() {
    COMPARED.set(None);
    FLOOR.set(None);
    store::forget();
}

/// # Safety
/// As `compared`, whose result this uses.
unsafe fn floor_work(plan: PlanRef<'_>, all: &Comparison, view: View) -> Option<FloorWork> {
    let floor = plan.field(c"levels").at(app().level.get()).id();
    let level = all.existing.plan.view().field(c"levels").id_index(floor)?;
    let known = FLOOR.take().filter(|w| w.key == all.key && w.view == view && w.level == level);
    let mut work = match known {
        Some(work) => work,
        None => {
            let source = all.existing.plan.view();
            let mut copy = if view == View::Demolition {
                quantities::before(source, plan, &all.model, true)
            } else {
                source.duplicate()?
            };
            for name in NOTES {
                copy.edit().copy_field(plan, name);
            }
            let mut faces = DetectedFaces::new(copy.view(), floor);
            // SAFETY: only the header is copied. Its arrays stay in `faces`.
            let header = unsafe { *faces.as_ptr_for_read() };
            FloorWork { key: all.key, view, plan: copy, level, faces, header }
        }
    };
    for name in LAYERS {
        work.plan.edit().copy_field(plan, name);
    }
    Some(work)
}

/// Draw the floor plan, from the existing condition if that view is chosen.
pub(crate) fn draw_floor(draw: impl FnOnce()) {
    if !on_editor_thread() {
        return draw();
    }
    // SAFETY: this thread owns the plan, which stays unchanged in a paint.
    let plan = unsafe { PlanRef::from_raw(plan()) };
    let view = active_view(plan.field(FIELD));
    if !view.uses_existing() {
        return draw();
    }
    // SAFETY: as above.
    let Some(all) = (unsafe { compared() }) else {
        return draw();
    };
    if all.model.limited {
        // The view cannot be explained or switched off in this state.
        return draw();
    }
    // SAFETY: as above.
    let Some(mut work) = (unsafe { floor_work(plan, &all, view) }) else {
        // This floor is not in the existing condition, so nothing is on it.
        return;
    };
    {
        let FloorWork { plan, level, header, .. } = &mut work;
        // SAFETY: the copy, its faces and the original plan all outlive the
        // trial, and painting runs no editor commands. The faces stay owned
        // here, so they are taken out of the editor before the trial ends.
        unsafe {
            let _trial = TrialDrawing::install(plan.edit());
            app().level.set(*level);
            app().faces.set(*header);
            draw();
            let drawn = app().faces.get();
            header.living_ready = drawn.living_ready;
            header.living_valid = drawn.living_valid;
            header.living_spot = drawn.living_spot;
            app().faces.set(Faces::default());
        }
    }
    FLOOR.set(Some(work));
}

/// Draw over the current floor, in the view being painted.
pub(crate) fn draw_on_plan(dc: *mut c_void) {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: this thread owns the plan, which stays unchanged in a paint.
    let plan = unsafe { PlanRef::from_raw(plan()) };
    if plan.field(FIELD).is_null() {
        return;
    }
    let view = active_view(plan.field(FIELD));
    let focus = if app().printing.get() { None } else { focused() };
    if view == View::Off && focus.is_none() {
        return;
    }
    // SAFETY: as above, and the caller lends the context for this paint.
    unsafe {
        if let Some(all) = compared().filter(|c| !c.model.limited) {
            overlay::draw(dc, plan, &all.model, view, focus.as_deref());
        }
    }
}

#[cfg(test)]
mod tests;
