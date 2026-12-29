//! The editor has one owner, the thread that creates the desktop. A native
//! host also sees the fields, in the order and layout in desktop.h. A window
//! message can synchronously call back into Rust before its sender returns.
//! Read values by copy. Never borrow the entire editor mutably, or keep a
//! reference into its document, buffers or selections across a callback.

use crate::*;
use std::cell::Cell;
use std::sync::OnceLock;
use std::thread::{self, ThreadId};

struct EditorThread(OnceLock<ThreadId>);

impl EditorThread {
    const fn new() -> Self {
        Self(OnceLock::new())
    }

    fn attach(&self) -> bool {
        let id = thread::current().id();
        *self.0.get_or_init(|| id) == id
    }
}

static OWNER: EditorThread = EditorThread::new();

thread_local! {
    static ATTACHED: Cell<bool> = const { Cell::new(false) };
    static BUSY_DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// Called before the host uses any editor functions. Repeated initialization
/// on this thread is fine. A second thread cannot take over, even on shutdown.
///
/// # Safety
/// The host must supply zero-initialized storage for the entire process and
/// confine its own accesses to the registered thread.
#[no_mangle]
pub unsafe extern "C" fn bind_editor_thread() -> bool {
    if !OWNER.attach() {
        return false;
    }
    ATTACHED.set(true);
    true
}

/// Painting, preview rendering and XR driver calls may synchronously pump
/// messages. Defer editing while native code depends on the current resources.
pub fn editor_busy() -> bool {
    BUSY_DEPTH.get() != 0
}

#[must_use]
pub struct EditorGuard(std::marker::PhantomData<std::rc::Rc<()>>);

impl EditorGuard {
    pub fn enter() -> Self {
        BUSY_DEPTH.set(BUSY_DEPTH.get() + 1);
        Self(std::marker::PhantomData)
    }
}

impl Drop for EditorGuard {
    fn drop(&mut self) {
        BUSY_DEPTH.set(BUSY_DEPTH.get() - 1);
    }
}

pub fn on_editor_thread() -> bool {
    ATTACHED.get()
}

#[cfg(test)]
pub(crate) fn with_test_editor<R>(run: impl FnOnce() -> R) -> R {
    // Only libtest has a separate editor per thread. Never attach it to
    // the shared native desktop or change the process owner.
    scoped_value(&ATTACHED, true, run)
}

/// Read-only queries return an empty result off the UI thread. Unit tests
/// use an independent editor on each test thread.
#[inline]
pub(crate) fn editor_available() -> bool {
    cfg!(test) || on_editor_thread()
}

#[cfg(not(test))]
extern "C" {
    #[link_name = "app"]
    static mut NATIVE_APP: App;
}

#[cfg(not(test))]
#[inline]
#[track_caller]
pub(crate) fn app() -> &'static App {
    assert!(on_editor_thread(), "editor access outside its owner thread");
    // SAFETY: the host supplies this storage for the entire process. Only
    // the registered thread reaches it. Every field uses interior mutability,
    // and App is !Sync, so the reference cannot be passed to a worker.
    unsafe { &*(&raw const NATIVE_APP) }
}

/// The desktop host is a separate crate. Keep access to its raw document
/// and registered callback fields out of the public safe interface.
///
/// # Safety
/// Observe the ownership rules for the fields, including during reentry.
#[cfg(not(test))]
#[inline]
pub unsafe fn native_editor() -> &'static App {
    app()
}

// libtest runs independent editors concurrently. Give each test thread
// its own storage, reclaimed when the last local handle goes away.
#[cfg(test)]
pub(crate) fn app() -> std::rc::Rc<App> {
    thread_local! {
        static LOCAL: std::rc::Rc<App> = std::rc::Rc::from(App::empty());
    }
    LOCAL.with(std::rc::Rc::clone)
}

// A Cell has the ABI of its contents. Keep the field list and snapshot
// operation together so new fields cannot be omitted from a restore.
macro_rules! editor_fields {
    ($($(#[$meta:meta])* $name:ident: $ty:ty,)*) => {
        #[repr(C)]
        pub struct App {
            $($(#[$meta])* pub $name: Cell<$ty>,)*
        }

        impl App {
            fn copy_fields_from(&self, other: &Self) {
                $(self.$name.set(other.$name.get());)*
            }
        }
    };
}

editor_fields! {
    main: *mut c_void,
    canvas: *mut c_void,
    gl: *mut c_void,
    tab: *mut c_void,
    view_list: *mut c_void,
    status: *mut c_void,
    instance: *mut c_void,
    font: *mut c_void,
    dpi: i32,
    rc: *mut c_void,
    dc: *mut c_void,
    list: u32,
    outline_list: u32,
    feature_list: u32,
    pane_list: u32,
    feature_limited: bool,
    outline_selection: u64,
    /// Opaque mirror collection, owned and released by effects.
    mirrors: *mut c_void,
    image_eye: V,
    turning_plants: bool,
    lens: *mut Json,
    focus_length: f64,
    camera_moved: bool,
    alternate_camera: bool,
    fit_box: ViewBox,
    fit_aspect: f64,
    fit_revision: u64,
    mouse_nav: i32,
    key_nav: i32,
    click_nav: i32,
    drag_nav: i32,
    spin: f64,
    drag_speed: f64,
    nav_time: u64,
    drag_time: u64,
    camera_bar: *mut c_void,
    camera_title: *mut c_void,
    texture_names: *mut u32,
    texture_count: i32,
    room_cards: *mut RoomCard,
    card_count: i32,
    doc: Document,
    lib: Library,
    faces: Faces,
    room_refs: *mut Json,
    preview_member: *mut Json,
    preview_hosts: *mut Json,
    thin_lines: bool,
    spec_edit: bool,
    sel: *mut Json,
    item: *mut Json,
    clipboard: *mut Json,
    style: *mut Json,
    wire: *mut Json,
    draft_path: *mut Json,
    structure_items: [*mut Json; 2],
    structure_angles: [f64; 2],
    paste: PasteOutline,
    last_walk_click: V,
    walk_click_valid: bool,
    picked_frame: i32,
    wire_first: *mut Json,
    wire_press: *mut Json,
    wire_chained: bool,
    wire_star: bool,
    prefs: *mut Json,
    templates: *mut Json,
    catalog: *mut Json,
    catalog_path: [u16; 1024],
    roaming: [u16; 640],
    preferences_path: [u16; 1024],
    templates_path: [u16; 1024],
    action: [i8; 128],
    tiled: bool,
    above: bool,
    hide_above: bool,
    crosshairs: bool,
    snap_active: bool,
    reference_level: [i8; 512],
    snap_kind: i32,
    snapped: V,
    edit_mode: i32,
    edit_step: i32,
    marquee: i32,
    copy_mode: i32,
    resume_tool: bool,
    drag_copy: bool,
    drag_ctrl: bool,
    drag_shift: bool,
    context_selection: bool,
    chorded: bool,
    press_moved: bool,
    deselected: bool,
    have_click: bool,
    double_wall: bool,
    dim_extensions: bool,
    chain_press: bool,
    chain_next: bool,
    chain_placed: bool,
    press_alt: bool,
    suppress_double: bool,
    press_button: u32,
    press_keys: u64,
    press_pixel: V,
    last_click: V,
    chain_start: V,
    variant: i32,
    lights_mode: i32,
    wall_preset: [WallPreset; 12],
    beam_preset: BeamPreset,
    deck_preset: [DeckPreset; 3],
    stair_preset: StairPreset,
    site_preset: AppPart0,
    roof_preset: AppPart1,
    render_tabs: *mut Json,
    render_preview: *mut Json,
    render_bar: *mut c_void,
    stair_down: bool,
    stair_lock_top: bool,
    tool_options: *mut Json,
    sketch: *mut Json,
    cad_points: *mut Json,
    arc_track: *mut Json,
    sketch_closed: bool,
    sketch_done: Option<SketchDone>,
    bending: bool,
    bend_a: V,
    bend_b: V,
    picked_layer: [i8; 512],
    edit_start: V,
    zoom_history: [AppPart2; 50],
    zoom_count: i32,
    wheel_tick: u64,
    others: [*mut Json; 4095],
    others_count: i32,
    stair_kind: i32,
    level: i32,
    tool: i32,
    view: i32,
    mode: i32,
    width: i32,
    height: i32,
    drag: i32,
    handle: i32,
    tiled_view: i32,
    recovery_revision: u64,
    recovery_time: u64,
    zoom: f64,
    yaw: f64,
    pitch: f64,
    distance: f64,
    eye: f64,
    fov: f64,
    placement_angle: f64,
    walk_base: f64,
    center: V,
    start: V,
    end: V,
    mouse: V,
    last: V,
    target: V,
    model_pixel: V,
    picked_normal: V,
    picked_owner: *mut Json,
    model_hover: bool,
    corner_hover: bool,
    region_drag: AppPart3,
    mep_xray: bool,
    grid: bool,
    ghost: bool,
    side: bool,
    rebuild: bool,
    chain: bool,
    sync: bool,
    printing: bool,
    monochrome: bool,
    image_output: bool,
    image_failed: bool,
    typed: [i8; 96],
    path: [u16; 32768],
    recovery: [u16; 1024],
}

impl App {
    fn empty() -> Box<Self> {
        // SAFETY: all fields are numbers, booleans, nullable pointers,
        // optional callbacks or aggregates of these. All accept zero.
        unsafe { Box::<Self>::new_zeroed().assume_init() }
    }

    pub(crate) fn current_revision(&self) -> Option<u64> {
        self.doc.get().current_step().map(|step| step.revision)
    }

    pub fn selection_len(&self) -> usize {
        if self.sel.get().is_null() {
            return 0;
        }
        1 + self.secondary_count()
    }

    pub fn secondary_count(&self) -> usize {
        usize::try_from(self.others_count.get())
            .unwrap_or(0)
            .min(self.others.as_array_of_cells().len())
    }

    pub fn selection_at(&self, index: i32) -> *mut Json {
        let Ok(index) = usize::try_from(index) else {
            return null_mut();
        };
        if index >= self.selection_len() {
            null_mut()
        } else if index == 0 {
            self.sel.get()
        } else {
            self.others.as_array_of_cells()[index - 1].get()
        }
    }

    pub fn clear_typed(&self) {
        self.typed.set([0; 96]);
    }

    pub fn pop_typed(&self) {
        let mut text = self.typed.get();
        let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        if let Some(last) = end.checked_sub(1) {
            text[last] = 0;
            self.typed.set(text);
        }
    }

    pub fn push_typed(&self, ch: i8) -> bool {
        let mut text = self.typed.get();
        let Some(i) = text.iter().position(|&c| c == 0) else {
            return false;
        };
        if i + 1 >= text.len() || ch == 0 {
            return false;
        }
        text[i] = ch;
        text[i + 1] = 0;
        self.typed.set(text);
        true
    }
}

/// A preview borrows the original resources while temporarily substituting
/// its own fields. It must free only its own resources before restoration.
/// The stack of saved fields follows the stack of synchronous calls.
#[must_use]
pub(crate) struct EditorSnapshot(Box<App>, EditorGuard, RenderBackup);

impl EditorSnapshot {
    /// # Safety
    /// Keep the original resources alive and restore snapshots in reverse
    /// order. Do not allow document editing during the temporary operation.
    pub(crate) unsafe fn save() -> Self {
        let saved = App::empty();
        saved.copy_fields_from(&app());
        // SAFETY: the saved fields hold the original roots until Drop.
        Self(saved, EditorGuard::enter(), unsafe {
            RenderBackup::suspend()
        })
    }

    pub(crate) fn original(&self) -> &App {
        &self.0
    }
}

impl Drop for EditorSnapshot {
    fn drop(&mut self) {
        // SAFETY: discard only the temporary drawing's settings, then
        // immediately restore the suspended editor and ownership.
        unsafe {
            self.2.discard();
        }
        app().copy_fields_from(&self.0);
    }
}

/// Bind a detached model while keeping the original document, caches and
/// room graph suspended. The edit keeps the model borrowed until restoration.
#[must_use]
pub(crate) struct TrialDrawing<'a> {
    saved: EditorSnapshot,
    model: PlanEdit<'a>,
}

impl<'a> TrialDrawing<'a> {
    /// # Safety
    /// Run on the editor thread with a detached model and keep the original
    /// drawing and its resources alive. Nested bindings must unwind in order.
    /// Leave only trial-owned caches, temporary room and member roots, and
    /// an owned detect result. Remove borrowed graphs before the guard drops.
    pub(crate) unsafe fn install(mut model: PlanEdit<'a>) -> Self {
        let saved = unsafe { EditorSnapshot::save() };
        let editor = app();
        editor.doc.update(|mut doc| {
            doc.plan = model.as_mut_ptr();
            doc.schedule_cache = null_mut();
            doc.terrain_cache = null_mut();
            doc
        });
        editor.faces.set(Faces::default());
        // The saved editor remains the owner of both temporary stores.
        // A trial may clear or replace its own without touching either one.
        editor.room_refs.set(null_mut());
        editor.preview_member.set(null_mut());
        editor.picked_owner.set(null_mut());
        unsafe { select_one(null_mut()) };
        Self { saved, model }
    }

    /// # Safety
    /// This must be the active, innermost trial. No editor callbacks or
    /// other model access may overlap this short, exclusive edit.
    pub(crate) unsafe fn edit(&mut self) -> PlanEdit<'_> {
        self.model.reborrow()
    }

    pub(crate) fn original(&self) -> &App {
        self.saved.original()
    }
}

impl Drop for TrialDrawing<'_> {
    fn drop(&mut self) {
        let editor = app();
        smart_macros::forget_facts(self.model.view().as_ptr());
        let cache = editor.doc.get().schedule_cache;
        editor.doc.update(|mut doc| {
            doc.schedule_cache = null_mut();
            doc
        });
        // SAFETY: the binding started empty and owns only trial resources.
        // The saved editor is restored immediately after this cleanup.
        unsafe {
            replace_editor_faces(&editor, None);
            drop(editor.room_refs.take());
            drop(editor.preview_member.take());
            terrain_forget(editor.doc.as_ptr());
            drop(cache);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_thread_can_own_the_desktop() {
        let owner = EditorThread::new();
        assert!(owner.attach());
        thread::scope(|scope| assert!(!scope.spawn(|| owner.attach()).join().unwrap()));
        assert!(owner.attach());
    }

    #[test]
    fn nested_preview_restores_each_callers_state_on_early_exit() {
        fn nested() -> Option<()> {
            // SAFETY: these snapshots only contain local test values.
            let _saved = unsafe { EditorSnapshot::save() };
            assert_eq!(BUSY_DEPTH.get(), 2);
            app().width.set(27);
            app().typed.set([1; 96]);
            None
        }
        app().width.set(93);
        {
            // SAFETY: nested() returns before this snapshot is restored.
            let saved = unsafe { EditorSnapshot::save() };
            app().width.set(15);
            assert_eq!(nested(), None);
            assert_eq!(app().width.get(), 15);
            assert_eq!(saved.original().width.get(), 93);
        }
        assert_eq!(app().width.get(), 93);
        assert!(!editor_busy());
        assert_eq!(app().typed.get(), [0; 96]);
    }

    #[test]
    fn nested_trial_caches_are_detached_and_the_callers_cache_survives() {
        let original = app().doc.get();
        let mut outer = json::Owned::empty_object();
        let mut inner = json::Owned::empty_object();
        let outer_ptr = outer.as_mut_ptr();
        let inner_ptr = inner.as_mut_ptr();
        // SAFETY: exclusive test editor, independent models and caches.
        // The second binding unwinds into the first before either model drops.
        unsafe {
            let trial = TrialDrawing::install(outer.edit());
            assert_eq!(trial.original().doc.get().plan, original.plan);
            assert_eq!(plan(), outer_ptr);
            let cache = json::Owned::empty_object().into_raw();
            app().doc.update(|mut d| {
                d.schedule_cache = cache;
                d
            });
            terrain_reset(app().doc.as_ptr());
            let terrain = app().doc.get().terrain_cache;
            assert!(!terrain.is_null());
            let exit = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _inner = TrialDrawing::install(inner.edit());
                assert_eq!(plan(), inner_ptr);
                assert!(
                    app().doc.get().schedule_cache.is_null()
                        && app().doc.get().terrain_cache.is_null()
                );
                terrain_reset(app().doc.as_ptr());
                app().doc.update(|mut d| {
                    d.schedule_cache = json::Owned::empty_object().into_raw();
                    d
                });
                panic!("stopped preview");
            }));
            assert_eq!(
                exit.unwrap_err().downcast_ref::<&str>(),
                Some(&"stopped preview")
            );
            assert_eq!(plan(), outer_ptr);
            assert_eq!(app().doc.get().terrain_cache, terrain);
            assert_eq!(app().doc.get().schedule_cache, cache);
            assert!(!PlanRef::from_raw(cache).is_null());
        }
        assert_eq!(plan(), original.plan);
        assert_eq!(app().doc.get().terrain_cache, original.terrain_cache);
        assert_eq!(app().doc.get().schedule_cache, original.schedule_cache);
        assert!(!editor_busy());
    }

    #[test]
    fn failed_nested_preview_restores_every_temporary_selection_owner() {
        let editor = app();
        let mut model = json::Owned::empty_object();
        let mut rooms = json::Owned::empty_object();
        let mut frame = json::Owned::empty_object();
        // SAFETY: only this test uses its thread's editor. The outer stores
        // outlive all snapshots, and each trial receives separate roots.
        unsafe {
            let _reset = EditorSnapshot::save();
            editor.room_refs.set(rooms.as_mut_ptr());
            editor.preview_member.set(frame.as_mut_ptr());
            editor.picked_owner.set(frame.as_mut_ptr());
            select_one(frame.as_mut_ptr());
            {
                let _first = TrialDrawing::install(model.edit());
                assert!(editor.room_refs.get().is_null() && editor.preview_member.get().is_null());
                assert!(editor.picked_owner.get().is_null() && selected_at(0).is_null());
                let temp = json::Owned::empty_object().into_raw();
                editor.room_refs.set(temp);
                let old = json::Owned::text(c"frame").into_raw();
                editor.preview_member.set(old);
                select_one(old);
                let stopped = std::panic::catch_unwind(|| {
                    let mut inner = json::Owned::empty_object();
                    let _second = TrialDrawing::install(inner.edit());
                    assert!(app().preview_member.get().is_null());
                    app()
                        .preview_member
                        .set(json::Owned::text(c"different").into_raw());
                    app().room_refs.set(json::Owned::empty_object().into_raw());
                    panic!("stop");
                });
                assert_eq!(stopped.unwrap_err().downcast_ref::<&str>(), Some(&"stop"));
                assert_eq!(editor.room_refs.get(), temp);
                assert_eq!(editor.preview_member.get(), old);
                assert_eq!(PlanRef::from_raw(selected_at(0)).as_text(), c"frame");
            }
            assert_eq!(editor.room_refs.get(), rooms.as_mut_ptr());
            assert_eq!(editor.preview_member.get(), frame.as_mut_ptr());
            assert_eq!(editor.picked_owner.get(), frame.as_mut_ptr());
            assert_eq!(selected_at(0), frame.as_mut_ptr());
        }
    }

    #[test]
    fn typed_input_is_bounded_and_terminated() {
        let editor = app();
        editor.pop_typed();
        for _ in 0..95 {
            assert!(editor.push_typed(49));
        }
        assert!(!editor.push_typed(50));
        assert_eq!(editor.typed.get()[95], 0);
        editor.pop_typed();
        assert!(editor.push_typed(50));
        assert_eq!(editor.typed.get()[94], 50);
        editor.clear_typed();
        assert_eq!(editor.typed.get(), [0; 96]);
    }

    #[test]
    fn out_of_range_history_does_not_address_another_field() {
        let editor = app();
        for current in [-1, 101, i32::MAX] {
            editor.doc.update(|mut d| {
                d.current = current;
                d
            });
            assert!(editor.current_revision().is_none());
        }
    }
}

impl App {
    pub(crate) fn clear_selection(&self) {
        self.context_selection.set(false);
        self.dim_extensions.set(false);
        self.picked_frame.set(-1);
        self.copy_mode.set(0);
        self.sel.set(null_mut());
        self.others_count.set(0);
    }

    pub fn contains_item(&self, item: *mut Json) -> bool {
        !item.is_null()
            && !self.sel.get().is_null()
            && (item == self.sel.get()
                || self.others.as_array_of_cells()[..self.secondary_count()]
                    .iter()
                    .any(|slot| slot.get() == item))
    }

    pub fn add_secondary(&self, item: *mut Json) -> bool {
        if item.is_null() || self.sel.get().is_null() {
            return false;
        }
        let Ok(count) = usize::try_from(self.others_count.get()) else {
            return false;
        };
        let Some(slot) = self.others.as_array_of_cells().get(count) else {
            return false;
        };
        slot.set(item);
        self.others_count.set(count as i32 + 1);
        true
    }

    pub fn remove_secondary(&self, index: usize) {
        let count = self.secondary_count();
        if index < count {
            let slots = self.others.as_array_of_cells();
            slots[index].swap(&slots[count - 1]);
            slots[count - 1].set(null_mut());
            self.others_count.set(count as i32 - 1);
        }
    }

    pub fn toggle_item(&self, item: *mut Json) -> bool {
        let count = self.secondary_count();
        if item.is_null() || self.others_count.get() != count as i32 {
            return false;
        }
        let slots = &self.others.as_array_of_cells()[..count];
        if self.sel.get() == item {
            self.sel.set(slots.last().map_or(null_mut(), Cell::take));
            self.others_count.set(count.saturating_sub(1) as i32);
        } else if let Some(index) = slots.iter().position(|slot| slot.get() == item) {
            self.remove_secondary(index);
        } else {
            return self.add_secondary(item);
        }
        true
    }

    pub fn zoom_entries(&self) -> &[Cell<AppPart2>] {
        let entries = self.zoom_history.as_array_of_cells();
        let count = usize::try_from(self.zoom_count.get()).unwrap_or(0);
        &entries[..count.min(entries.len())]
    }

    fn same_zoom(&self, entry: AppPart2) -> bool {
        self.zoom.get() == entry.scale && dist(self.center.get(), entry.center) == 0.0
    }

    pub fn remember_zoom(&self) -> bool {
        self.wheel_tick.set(0);
        let entries = self.zoom_entries();
        if !(self.zoom.get() > 0.0) || entries.last().is_some_and(|e| self.same_zoom(e.get())) {
            return false;
        }
        let history = self.zoom_history.as_array_of_cells();
        let mut count = entries.len();
        if count == history.len() {
            for pair in entries.windows(2) {
                pair[0].set(pair[1].get());
            }
            count -= 1;
        }
        history[count].set(AppPart2 {
            center: self.center.get(),
            scale: self.zoom.get(),
        });
        self.zoom_count.set(count as i32 + 1);
        count == 0
    }

    pub fn previous_zoom(&self) -> bool {
        self.wheel_tick.set(0);
        for (i, entry) in self.zoom_entries().iter().enumerate().rev() {
            self.zoom_count.set(i as i32);
            let entry = entry.get();
            if !self.same_zoom(entry) {
                self.zoom.set(entry.scale);
                self.center.set(entry.center);
                return true;
            }
        }
        self.zoom_count.set(0);
        false
    }
}

#[test]
fn zoom_history_drops_only_the_oldest_and_skips_duplicates() {
    let editor = app();
    for i in 1..=54 {
        editor.zoom.set(i as f64);
        assert_eq!(editor.remember_zoom(), i == 1);
        assert!(!editor.remember_zoom());
    }
    assert_eq!(editor.zoom_entries().len(), 50);
    for i in (5..54).rev() {
        assert!(editor.previous_zoom());
        assert_eq!(editor.zoom.get(), i as f64);
    }
    assert!(!editor.previous_zoom());
}

/// Restore the old value on every exit. A Cell lets nested callbacks observe
/// the temporary state without holding an exclusive Rust borrow.
#[must_use]
pub struct TemporaryCell<'a, T: Copy>(&'a Cell<T>, T);

impl<'a, T: Copy> TemporaryCell<'a, T> {
    pub fn new(cell: &'a Cell<T>, value: T) -> Self {
        Self(cell, cell.replace(value))
    }
}

impl<T: Copy> Drop for TemporaryCell<'_, T> {
    fn drop(&mut self) {
        self.0.set(self.1);
    }
}

/// Set a small thread-local value for the duration of a synchronous operation.
/// No RefCell borrow or lock survives a call into Windows or a driver.
pub(crate) fn scoped_value<T: Copy + 'static, R>(
    key: &'static std::thread::LocalKey<Cell<T>>,
    value: T,
    run: impl FnOnce() -> R,
) -> R {
    key.with(|slot| {
        let _reset = TemporaryCell::new(slot, value);
        run()
    })
}

#[test]
fn reentrant_settings_restore_outer_value_even_on_unwind() {
    thread_local! { static SETTING: Cell<i32> = const { Cell::new(1) }; }
    scoped_value(&SETTING, 2, || {
        let failed = std::panic::catch_unwind(|| {
            scoped_value(&SETTING, 3, || {
                assert_eq!(SETTING.get(), 3);
                panic!("leave inner setting");
            })
        });
        assert!(failed.is_err());
        assert_eq!(SETTING.get(), 2);
    });
    assert_eq!(SETTING.get(), 1);
}
