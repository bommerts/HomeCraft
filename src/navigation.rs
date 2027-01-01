use crate::gl;
use crate::*;
fn horizontal() -> V {
    return v(-sin(app().yaw.get()), -cos(app().yaw.get()));
}

fn sight() -> f64 {
    return fmax(
        0.01f64,
        if app().view.get() == WALK_VIEW {
            app().focus_length.get()
        } else {
            app().distance.get()
        },
    );
}

unsafe fn step_size() -> f64 {
    let d: f64 = num(app().lens.get(), c"moveStep".as_ptr().cast_mut());
    return if d > 0.0f64 {
        clamp(d, 0.01f64, 5000.0f64)
    } else {
        (if app().view.get() == WALK_VIEW {
            12.0f64
        } else {
            fmax(12.0f64, sight() / 20.0f64)
        })
    };
}

fn orbit_overview() -> bool {
    matches!(
        app().view.get(),
        ORBIT_VIEW | ISO_VIEW | FRAME_VIEW | FLOOR_VIEW
    ) && !unsafe { PlanRef::from_raw(app().lens.get()) }.has(c"section")
}

pub(crate) fn above_ground_enabled() -> bool {
    unsafe { PlanRef::from_raw(app().prefs.get()) }.option(c"orbitAboveGround", true)
}

const MAX_PITCH: f64 = std::f64::consts::FRAC_PI_2 - 0.015;

// The vertical coordinate stored for an overview is the target, not the
// camera. Raise the pitch about that fixed point, even on sloping sites.
fn clear_ground(
    y: f64,
    mut radius: f64,
    mut pitch: f64,
    height: impl Fn(f64) -> f64,
    high: f64,
) -> (f64, f64) {
    for step in 0..6 {
        let ground = if step == 5 {
            high
        } else {
            height(radius * pitch.cos())
        };
        let rise = ground + 2. - y;
        if radius * pitch.sin() >= rise - 1e-7 {
            break;
        }
        radius = radius.max(rise / MAX_PITCH.sin());
        pitch = (rise / radius).clamp(-1., 1.).asin().min(MAX_PITCH);
    }
    (radius, pitch)
}

/// # Safety
/// The current view, drawing and terrain cache belong to the editor thread.
pub(crate) unsafe fn constrain_overview() {
    if !orbit_overview() || !above_ground_enabled() || app().printing.get() {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let grade = finished_grade(drawing);
    let terrain = drawing
        .has(c"terrain")
        .then(|| unsafe { acquire_terrain(drawing) })
        .flatten();
    let ground = terrain.as_ref().map(TerrainOwner::view);
    let target = app().target.get();
    let back = mul(horizontal(), -1.);
    let (radius, pitch) = clear_ground(
        app().eye.get(),
        app().distance.get(),
        app().pitch.get(),
        |r| ground.map_or(grade, |t| t.landscape(add(target, mul(back, r)))),
        ground.map_or(grade, |t| t.high + t.grade - t.datum),
    );
    app().pitch.set(pitch);
    app().distance.set(radius);
}

unsafe fn moved() {
    constrain_overview();
    app().camera_moved.set(true);
    redraw();
}

/// Timers are tied to the window that created them, even if the editor
/// replaces its main window before ending this movement.
pub(crate) struct NavigationTimer {
    window: std::ptr::NonNull<c_void>,
    id: u64,
}

impl NavigationTimer {
    pub(crate) fn start(id: u64) -> Option<Self> {
        let window = std::ptr::NonNull::new(app().main.get())?;
        // SAFETY: the editor window owns the timer. Without a function
        // pointer Windows posts WM_TIMER back to its own message loop.
        (unsafe { SetTimer(window.as_ptr(), id, 16, None) } != 0).then(|| Self { window, id })
    }
}

impl Drop for NavigationTimer {
    fn drop(&mut self) {
        // SAFETY: this is the window and timer registered by start.
        unsafe { KillTimer(self.window.as_ptr(), self.id) };
    }
}

fn nav_stop() {
    SPIN_TIMER.take();
    app().spin.set(0.);
}

unsafe fn nav_spin(speed: f64) {
    nav_stop();
    if !unsafe { PlanRef::from_raw(app().lens.get()) }
        .field(c"section")
        .is_null()
    {
        return;
    }
    app().nav_time.set(GetTickCount64());
    if !app().main.get().is_null() {
        let Some(timer) = NavigationTimer::start(2) else {
            return;
        };
        SPIN_TIMER.set(Some(timer));
    }
    app().spin.set(clamp(speed, -3., 3.));
}

#[derive(Copy, Clone, Default)]
struct Walker {
    time: u64,
    keys: u32,
    shift: bool,
}

impl Walker {
    fn advance(&mut self, now: u64, facing: V) -> Option<V> {
        if self.keys == 0 || now <= self.time {
            return None;
        }
        let dt = fmin(0.15, (now - self.time) as f64 * 0.001);
        self.time = now;
        let mask = self.keys | (self.keys >> 4);
        let axis =
            |plus: u32, minus: u32| f64::from(mask & plus != 0) - f64::from(mask & minus != 0);
        let (forward, right) = (axis(1, 2), axis(4, 8));
        if forward == 0. && right == 0. {
            return None;
        }
        let dir = add(mul(facing, forward), mul(perp(facing), right));
        Some(mul(unit(dir), dt * if self.shift { 150. } else { 66. }))
    }
}

thread_local! {
    static WALKER:std::cell::Cell<Walker>=std::cell::Cell::default();
    static WALK_TIMER:std::cell::Cell<Option<NavigationTimer>>=const{std::cell::Cell::new(None)};
    static SPIN_TIMER:std::cell::Cell<Option<NavigationTimer>>=const{std::cell::Cell::new(None)};
    static POINTER:std::cell::RefCell<Option<WalkPointer>>=const{std::cell::RefCell::new(None)};
    static CAPTURE_CHANGE:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
    static WALK_CANCEL:std::cell::Cell<u64>=const{std::cell::Cell::new(0)};
}

struct WalkPointer {
    window: std::ptr::NonNull<c_void>,
    hidden: bool,
}

impl WalkPointer {
    fn register(target: *mut c_void) -> bool {
        let mut device = tagRAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            // RIDEV_REMOVE requires a null target.
            dwFlags: u32::from(target.is_null()),
            hwndTarget: target,
        };
        // SAFETY: a single stack record is read synchronously.
        unsafe {
            RegisterRawInputDevices(&mut device, 1, size_of::<tagRAWINPUTDEVICE>() as u32) != 0
        }
    }

    fn focused(window: *mut c_void) -> bool {
        walker_view()&&!walk_playing()&&!window.is_null()&&app().gl.get()==window
            // SAFETY: Windows checks this editor window handle. No references
            // to editor state are held across focus or visibility queries.
            &&unsafe{IsWindowVisible(window)!=0&&GetFocus()==window}
    }

    fn acquire(window: std::ptr::NonNull<c_void>, epoch: u64) -> Option<Self> {
        let target = window.as_ptr();
        if !Self::register(target) {
            return None;
        }
        let mut lease = Self {
            window,
            hidden: false,
        };
        // SetCapture can run a previous owner's WM_CAPTURECHANGED handler,
        // which in turn may stop navigation or replace the active view.
        unsafe { SetCapture(target) };
        if WALK_CANCEL.get() != epoch || !Self::focused(target) || unsafe { GetCapture() } != target
        {
            return None;
        }
        SystemCursor::hide();
        lease.hidden = true;
        (WALK_CANCEL.get() == epoch).then_some(lease)
    }
}

impl Drop for WalkPointer {
    fn drop(&mut self) {
        Self::register(null_mut());
        // SAFETY: release only our own capture. Cleanup runs after the
        // owner has been removed from the thread-local slot.
        unsafe {
            if GetCapture() == self.window.as_ptr() {
                ReleaseCapture();
            }
            if self.hidden {
                SystemCursor::Arrow.show();
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn walker_locked() -> bool {
    on_editor_thread() && POINTER.with_borrow(Option::is_some)
}

/// # Safety
/// Stop movement on the UI thread with live editor controls. Off-thread
/// callers cannot release the editor's input registration.
#[no_mangle]
pub unsafe extern "C" fn walker_stop() {
    if !on_editor_thread() {
        return;
    }
    if cancel_walk() {
        unsafe {
            status();
            redraw();
        }
    }
}

/// # Safety
/// Run on the UI thread before destroying the canvas. No other code
/// may start navigation while the desktop is being disposed.
pub unsafe fn stop_navigation_input() {
    if on_editor_thread() {
        nav_stop();
        cancel_walk();
    }
}

fn cancel_walk() -> bool {
    WALK_CANCEL.set(WALK_CANCEL.get().wrapping_add(1));
    WALKER.take();
    WALK_TIMER.take();
    let Some(lease) = POINTER.take() else {
        return false;
    };
    scoped_value(&CAPTURE_CHANGE, true, || std::mem::drop(lease));
    true
}

/// # Safety
/// The active editor owns the GL window and may refresh its UI. No
/// pointer or timer can be acquired on another thread.
#[no_mangle]
pub unsafe extern "C" fn walker_lock() -> bool {
    if !on_editor_thread() || CAPTURE_CHANGE.get() {
        return false;
    }
    let Some(window) = std::ptr::NonNull::new(app().gl.get()) else {
        return false;
    };
    if !WalkPointer::focused(window.as_ptr()) {
        return false;
    }
    if walker_locked() {
        return true;
    }
    let epoch = WALK_CANCEL.get();
    let Some(lease) = scoped_value(&CAPTURE_CHANGE, true, || {
        WalkPointer::acquire(window, epoch)
    }) else {
        return false;
    };
    POINTER.set(Some(lease));
    unsafe {
        status();
        redraw();
    }
    WALK_CANCEL.get() == epoch && walker_locked()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MouseMotion {
    x: i32,
    y: i32,
}

impl MouseMotion {
    const SIZE: usize = offset_of!(tagRAWINPUT, data.mouse) + size_of::<tagRAWMOUSE>();

    /// # Safety
    /// A non-null packet contains at least size bytes. For a relative
    /// mouse packet its header, flags and deltas are initialized.
    unsafe fn read(packet: *const tagRAWINPUT, size: usize) -> Option<Self> {
        if packet.is_null() || size < Self::SIZE {
            return None;
        }
        // SAFETY: the size check covers the header and mouse payload.
        // Read just the selected fields, without creating a reference to
        // an unaligned buffer or reading a different member of the union.
        let (kind, bytes) = unsafe {
            (
                (&raw const (*packet).header.dwType).read_unaligned(),
                (&raw const (*packet).header.dwSize).read_unaligned() as usize,
            )
        };
        if kind != 0 || !(Self::SIZE..=size).contains(&bytes) {
            return None;
        }
        let mouse = unsafe { &raw const (*packet).data.mouse };
        if unsafe { (&raw const (*mouse).usFlags).read_unaligned() } & 1 != 0 {
            return None;
        }
        let (x, y) = unsafe {
            (
                (&raw const (*mouse).lLastX).read_unaligned(),
                (&raw const (*mouse).lLastY).read_unaligned(),
            )
        };
        (x != 0 || y != 0).then_some(Self { x, y })
    }

    /// # Safety
    /// Navigation is active on the UI thread. The view and current
    /// drawing can be read while the camera moves.
    unsafe fn apply(self) {
        if walker_view() && !walk_playing() {
            unsafe { nav_orbit(f64::from(self.x) * -0.002, f64::from(self.y) * 0.002, true) };
        }
    }
}

/// # Safety
/// The packet satisfies MouseMotion::read. The camera is editable on
/// the editor thread. No packet borrow crosses the camera update.
#[no_mangle]
pub unsafe extern "C" fn walker_mouse(data: *mut tagRAWINPUT, size: u32) {
    if !on_editor_thread() {
        return;
    }
    if let Some(motion) = unsafe { MouseMotion::read(data, size as usize) } {
        unsafe { motion.apply() };
    }
}

/// # Safety
/// Dispatch a WM_INPUT for the active canvas. Its raw input handle is
/// valid until the window procedure calls DefWindowProcW.
pub unsafe fn walk_input(window: *mut c_void, input: i64) {
    if !walker_locked() || window != app().gl.get() {
        return;
    }
    if !WalkPointer::focused(window) || unsafe { GetCapture() } != window {
        unsafe { walker_stop() };
        return;
    }
    let mut data = std::mem::MaybeUninit::<tagRAWINPUT>::uninit();
    let mut size = size_of::<tagRAWINPUT>() as u32;
    // SAFETY: GetRawInputData is given the capacity of the aligned record.
    // The failure sentinel and oversized packets fail the check below.
    let bytes = unsafe {
        GetRawInputData(
            input as *mut c_void,
            0x10000003,
            data.as_mut_ptr().cast(),
            &mut size,
            size_of::<tagRAWINPUTHEADER>() as u32,
        )
    } as usize;
    if bytes <= size_of::<tagRAWINPUT>() {
        if let Some(motion) = unsafe { MouseMotion::read(data.as_ptr(), bytes) } {
            unsafe { motion.apply() };
        }
    }
}

struct WalkGeometry {
    source: *mut Json,
    instance: u32,
    revision: u64,
    world: WalkWorld,
}

thread_local! {
    static MOTION:std::cell::RefCell<Option<std::rc::Rc<WalkGeometry>>>=const {std::cell::RefCell::new(None)};
}

#[no_mangle]
pub extern "C" fn clear_walk_world() {
    MOTION.take();
}

/// # Safety
/// Called on the editor thread while the drawing and catalog can be
/// read. Only compare the cached source pointer, never follow it.
unsafe fn motion_world() -> std::rc::Rc<WalkGeometry> {
    let doc = app().doc.get();
    let source = doc.plan;
    let instance = doc.instance;
    let revision = app().current_revision().unwrap_or(0);
    if let Some(hit) = MOTION.with_borrow(|cache| {
        cache
            .as_ref()
            .filter(|g| g.instance == instance && g.source == source && g.revision == revision)
            .cloned()
    }) {
        return hit;
    }
    clear_walk_world();
    let plan = unsafe { PlanRef::from_raw(source) };
    let site = unsafe { WalkSite::capture(plan) };
    let world = unsafe { WalkWorld::build(plan, site) };
    let geometry = std::rc::Rc::new(WalkGeometry {
        source,
        instance,
        revision,
        world,
    });
    MOTION.set(Some(std::rc::Rc::clone(&geometry)));
    geometry
}

fn camera_eye() -> V3 {
    if app().view.get() == WALK_VIEW {
        return V3 {
            x: app().target.get().x,
            y: app().eye.get(),
            z: app().target.get().y,
        };
    }
    let q: V = sub(
        app().target.get(),
        mul(horizontal(), app().distance.get() * cos(app().pitch.get())),
    );
    return V3 {
        x: q.x,
        y: app().eye.get() + app().distance.get() * sin(app().pitch.get()),
        z: q.y,
    };
}

unsafe fn would_bump(before: V3) -> bool {
    if (app().view.get() <= PLAN_VIEW
        || (orthographic_view() as i32) != 0
        || (walker_view() as i32) != 0
        || !option(
            camera_defaults(plan()),
            c"bumpWalls".as_ptr().cast_mut(),
            true,
        ))
    {
        return false;
    }
    let after: V3 = camera_eye();
    let from: V = v(before.x, before.z);
    let to: V = v(after.x, after.z);
    return dist(from, to) > 0.0001f64 && motion_world().world.bump(from, to, after.y);
}

#[no_mangle]
pub unsafe extern "C" fn nav_reset() {
    clear_walk_world();
    walker_stop();
    invalidate_walk_map();
    cancel_render_preview();
    nav_stop();
    app().mouse_nav.set(
        if !get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null() {
            NAV_PAN
        } else {
            (if (walker_view() as i32) != 0 {
                NAV_TILT
            } else {
                NAV_ORBIT
            })
        },
    );
    app().key_nav.set(if (orthographic_view() as i32) != 0 {
        KEY_PAN
    } else {
        (if (walker_view() as i32) != 0 {
            KEY_DOLLY
        } else {
            KEY_ORBIT
        })
    });
    app().click_nav.set(0);
    app().drag_nav.set(0);
    app().drag_speed.set(0.0f64);
}

#[no_mangle]
pub unsafe extern "C" fn nav_escape() -> bool {
    if solar_drag(app().mouse_nav.get()) {
        nav_reset();
        update_ui();
        redraw();
        return true;
    }
    if app().spin.get() != 0.0 {
        nav_stop();
        return true;
    }
    if app().click_nav.get() != 0 {
        app().click_nav.set(0);
        update_ui();
        return true;
    }
    return false;
}

unsafe fn move_by(delta: V, rise: f64) {
    if !walker_view() {
        let before: V3 = camera_eye();
        let old: V = app().target.get();
        app().target.set(add(app().target.get(), delta));
        app().eye.update(|old| old + (rise));
        if would_bump(before) {
            app().target.set(old);
            app().eye.update(|old| old - (rise));
            return;
        }
    } else {
        let steps = clamp(ceil(length(delta) / 2.), 0., 512.) as i32;
        let old_level = app().level.get();
        if steps > 0 {
            let d = mul(unit(delta), fmin(2., length(delta) / f64::from(steps)));
            let geometry = unsafe { motion_world() };
            let bump = unsafe { PlanRef::from_raw(plan()) }
                .settings()
                .field(c"cameraDefaults")
                .option(c"bumpWalls", true);
            for _ in 0..steps {
                let from = app().target.get();
                let base = app().walk_base.get();
                let eye = app().eye.get() - base;
                let current = app().level.get();
                // Try the full step first, then slide along either axis.
                let next = [d, v(d.x, 0.), v(0., d.y)].into_iter().find_map(|change| {
                    if length(change) < 1e-5 {
                        return None;
                    }
                    let dest = add(from, change);
                    let (level, z) = geometry.world.step(current, from, dest, base, eye, bump)?;
                    Some((dest, level, z))
                });
                let Some((dest, level, z)) = next else {
                    break;
                };
                app().eye.update(|old| old + (z - base));
                app().walk_base.set(z);
                app().target.set(dest);
                app().level.set(level);
            }
        }
        if old_level != app().level.get() {
            setstr(app().lens.get(), c"levelId".as_ptr().cast_mut(), level_id());
            select_one(null_mut::<Json>());
            refresh();
        }
        app().eye.update(|old| old + (rise));
    }
    moved();
}

/// # Safety
/// The editor may move its camera and refresh the active view on its
/// owning thread. Reentrant stops cancel any pending key change.
#[no_mangle]
pub unsafe extern "C" fn walker_tick(now: u64) {
    if !on_editor_thread() {
        return;
    }
    let mut walker = WALKER.get();
    if walker.keys == 0 {
        return;
    }
    let main = app().main.get();
    if !walker_view()
        || walk_playing()
        || (!main.is_null() && unsafe { IsWindowEnabled(main) } == 0)
    {
        unsafe { walker_stop() };
        return;
    }
    let movement = walker.advance(now, horizontal());
    WALKER.set(walker);
    if let Some(delta) = movement {
        unsafe { move_by(delta, 0.) };
    }
}

/// # Safety
/// Call during editor input dispatch. The camera and scene are available
/// on the UI thread until the next call that can send a window message.
#[no_mangle]
pub unsafe extern "C" fn walker_key(key: i32, pressed: bool, now: u64) -> bool {
    if !on_editor_thread() || !walker_view() || walk_playing() {
        return false;
    }
    const DIRECTIONS: [i32; 8] = [87, 83, 68, 65, 38, 40, 39, 37];
    let bit = if key == 16 {
        0
    } else {
        let Some(i) = DIRECTIONS.iter().position(|&code| code == key) else {
            return false;
        };
        let bit = 1u32 << i;
        if (WALKER.get().keys & bit != 0) == pressed {
            return true;
        }
        bit
    };
    let epoch = WALK_CANCEL.get();
    unsafe { walker_tick(now) };
    // A movement or level switch can send focus and view change messages.
    // A key from that earlier view must not restart a stopped timer.
    if WALK_CANCEL.get() != epoch || !walker_view() || walk_playing() {
        return true;
    }
    let mut walker = WALKER.get();
    if bit == 0 {
        walker.shift = pressed;
    } else if pressed {
        if walker.keys == 0 {
            nav_stop();
            if !app().main.get().is_null() {
                let Some(timer) = NavigationTimer::start(10) else {
                    return false;
                };
                WALK_TIMER.set(Some(timer));
            }
            walker.time = now;
        }
        walker.keys |= bit;
    } else {
        walker.keys &= !bit;
        if walker.keys == 0 {
            WALK_TIMER.take();
        }
    }
    WALKER.set(walker);
    true
}

/* Walking stores the eye. Orbit views store the focal point. Preserve the
other end of the sight line when changing the rotation center. */

#[no_mangle]
pub unsafe extern "C" fn nav_orbit(yaw: f64, pitch: f64, tilt: bool) {
    if !yaw.is_finite()
        || !pitch.is_finite()
        || !get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null()
        || ((tilt as i32) != 0 && (orthographic_view() as i32) != 0)
    {
        return;
    }
    let before: V3 = camera_eye();
    let start: V = app().target.get();
    let old_yaw: f64 = app().yaw.get();
    let old_pitch: f64 = app().pitch.get();
    let old_eye: f64 = app().eye.get();
    let walking: bool = app().view.get() == WALK_VIEW;
    let r: f64 = sight();
    let offset: V = mul(horizontal(), r * cos(app().pitch.get()));
    let rise: f64 = (-r) * sin(app().pitch.get());
    app().yaw.set(remainder(
        app().yaw.get() + yaw,
        3.141592653589793f64 * 2.0f64,
    ));
    app()
        .pitch
        .set(clamp(app().pitch.get() + pitch, -MAX_PITCH, MAX_PITCH));
    if (tilt as i32) != (walking as i32) {
        let k: f64 = (if (walking as i32) != 0 { 1 } else { (-1i32) }) as f64;
        app().target.set(add(
            app().target.get(),
            mul(
                sub(offset, mul(horizontal(), r * cos(app().pitch.get()))),
                k,
            ),
        ));
        app()
            .eye
            .update(|old| old + (k * (rise + r * sin(app().pitch.get()))));
    }
    if would_bump(before) {
        app().yaw.set(old_yaw);
        app().pitch.set(old_pitch);
        app().target.set(start);
        app().eye.set(old_eye);
        return;
    }
    moved();
}

#[no_mangle]
pub unsafe extern "C" fn nav_tick(now: u64) {
    if !on_editor_thread() || app().spin.get() == 0.0 || now < app().nav_time.get() {
        return;
    }
    if app().view.get() == PLAN_VIEW
        || !get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null()
    {
        nav_stop();
        return;
    }
    let dt: f64 = clamp(
        ((now - app().nav_time.get()) as f64) * 0.001f64,
        0.0f64,
        0.2f64,
    );
    app().nav_time.set(now);
    nav_orbit(app().spin.get() * dt, 0.0f64, false);
}

unsafe fn zoom_step(by: f64) {
    if orthographic_view() {
        app().distance.set(clamp(
            app().distance.get()
                * (if by > 0.0f64 {
                    (1.0f64 / 1.15f64)
                } else {
                    1.15f64
                }),
            1.0f64,
            10000000.0f64,
        ));
    } else if app().view.get() == WALK_VIEW {
        let d: f64 = fmin(sight() - 6.0f64, by);
        if d <= 0.0f64 && by > 0.0f64 {
            return;
        }
        let old_y: f64 = app().eye.get();
        let q: V = app().target.get();
        move_by(
            mul(horizontal(), d * cos(app().pitch.get())),
            (-d) * sin(app().pitch.get()),
        );
        let change: f64 = dot(sub(app().target.get(), q), horizontal()) * cos(app().pitch.get())
            - (app().eye.get() - old_y) * sin(app().pitch.get());
        app().focus_length.set(clamp(
            app().focus_length.get() - change,
            0.1f64,
            10000000.0f64,
        ));
    } else {
        let before: V3 = camera_eye();
        let old: f64 = app().distance.get();
        app()
            .distance
            .set(clamp(app().distance.get() - by, 6.0f64, 10000000.0f64));
        if would_bump(before) {
            app().distance.set(old);
            return;
        }
    }
    moved();
}

unsafe fn pan_view(x: f64, y: f64) {
    let shift: V = add(
        mul(perp(horizontal()), x),
        mul(horizontal(), y * sin(app().pitch.get())),
    );
    move_by(shift, y * cos(app().pitch.get()));
}

#[no_mangle]
pub unsafe extern "C" fn nav_to(q: V, y: f64) {
    if orthographic_view() {
        let shift: V = sub(q, app().target.get());
        let up: f64 = dot(shift, horizontal()) * sin(app().pitch.get())
            + (y - app().eye.get()) * cos(app().pitch.get());
        pan_view(dot(shift, perp(horizontal())), up);
        return;
    }
    let walk: bool = app().view.get() == WALK_VIEW;
    let eye: V = if (walk as i32) != 0 {
        app().target.get()
    } else {
        sub(
            app().target.get(),
            mul(horizontal(), app().distance.get() * cos(app().pitch.get())),
        )
    };
    let z: f64 = if (walk as i32) != 0 {
        app().eye.get()
    } else {
        (app().eye.get() + app().distance.get() * sin(app().pitch.get()))
    };
    let v0: V = sub(eye, q);
    let d: f64 = hypot(length(v0), z - y);
    if d < 0.1f64 {
        return;
    }
    app()
        .pitch
        .set(clamp(atan2(z - y, length(v0)), -1.5707f64, 1.5707f64));
    app().yaw.set(atan2(v0.x, v0.y));
    if walk {
        app().focus_length.set(d);
    } else {
        app().target.set(q);
        app().eye.set(y);
        app().distance.set(d);
    }
    moved();
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Focus {
    pub book: *mut MaterialBook,
    pub bounds: Bounds,
    pub lo: f64,
    pub hi: f64,
}
unsafe extern "C" fn focus_face(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    // SAFETY: build_view lends us the focus accumulator and a stable
    // prefix of the material table for this one triangle.
    let focus = unsafe { &mut *arg.cast::<Focus>() };
    let table = unsafe { MaterialTable::read(focus.book) };
    if !table.finish(rgb).is_some_and(|r| selected(r.owner)) {
        return;
    }
    for p in [a, b, c] {
        geometry::grow(&mut focus.bounds, v(p.x, p.z));
        focus.lo = fmin(focus.lo, p.y);
        focus.hi = fmax(focus.hi, p.y);
    }
}

#[no_mangle]
pub unsafe extern "C" fn nav_focus() -> bool {
    if app().sel.get().is_null() {
        return false;
    }
    let mut book = SceneBook::default();
    let raw = book.as_mut_ptr();
    let mut f: Focus = Focus {
        book: raw,
        lo: 10000000000.0f64,
        hi: -10000000000.0f64,
        ..Default::default()
    };
    let mut scene: Scene = Scene {
        lib: scene_library(),
        plan: plan(),
        triangle: Triangle::new(focus_face),
        user: &raw mut f as *mut c_void,
        ceilings: true,
        glass: Triangle::new(focus_face),
        book: raw,
        ..Default::default()
    };
    build_view(&raw mut scene, app().lens.get());
    if !f.bounds.valid {
        f.bounds = selection_bounds();
        if !f.bounds.valid {
            return false;
        }
        f.lo = num(floor_data(), c"elevation".as_ptr().cast_mut())
            + num(app().sel.get(), c"elevation".as_ptr().cast_mut());
        f.hi = f.lo + number(app().sel.get(), c"height".as_ptr().cast_mut(), 36.0f64);
    }
    let center: V = mul(add(f.bounds.lo, f.bounds.hi), 0.5f64);
    let height: f64 = (f.lo + f.hi) / 2.0f64;
    let diameter: f64 = hypot(dist(f.bounds.lo, f.bounds.hi), f.hi - f.lo);
    let ratio: f64 = if app().height.get() != 0 {
        fmin(
            1.0f64,
            (app().width.get() as f64) / (app().height.get() as f64),
        )
    } else {
        1.0f64
    };
    let half: f64 = atan(
        tan((clamp(app().fov.get(), 5.0f64, 150.0f64) * 3.141592653589793f64) / 360.0f64)
            * fmax(0.1f64, ratio),
    );
    let d: f64 = (fmax(6.0f64, diameter / 2.0f64) * 1.1f64) / sin(half);
    if app().view.get() == WALK_VIEW {
        app()
            .target
            .set(sub(center, mul(horizontal(), d * cos(app().pitch.get()))));
        app().eye.set(height + d * sin(app().pitch.get()));
        app().focus_length.set(d);
    } else {
        app().target.set(center);
        app().eye.set(height);
        app().distance.set(if (orthographic_view() as i32) != 0 {
            fmax(6.0f64, (diameter * 1.12f64) / fmax(0.1f64, ratio))
        } else {
            d
        });
    }
    moved();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn nav_click(x: i32, y: i32) -> bool {
    if app().click_nav.get() == 0 {
        return false;
    }
    let mode: i32 = app().click_nav.get();
    app().click_nav.set(0);
    if let Some(hit) = surface_pick(x, y) {
        if mode == NAV_FOCUS && !hit.owner.is_null() && !item_locked(hit.owner) {
            select_one(hit.owner);
            if !nav_focus() {
                nav_to(hit.at, hit.elevation);
            }
        } else {
            nav_to(hit.at, hit.elevation);
        }
    }
    update_ui();
    redraw();
    return true;
}

#[no_mangle]
pub extern "C" fn camera_placement(tool: i32) -> bool {
    if !editor_available() {
        return false;
    }
    if app().view.get() == PLAN_VIEW
        || app().view.get() == FRAME_VIEW
        || (walker_view() as i32) != 0
        || !workspace_active().is_null()
    {
        return false;
    }
    return tool == PLACE
        || tool == DOOR
        || tool == WINDOW_TOOL
        || tool == OPENING
        || (tool == SELECT_TOOL
            && app().variant.get() >= COUNTER_DRAW
            && app().variant.get() <= SPLASH_DRAW);
}

fn place_marker(pass: &gl::LayerPass, hit: PaintHit) {
    let n: V3 = hit.normal;
    let up: V3 = if fabs(n.y) > 0.9f64 {
        V3 {
            x: 1.0f64,
            y: 0.0f64,
            z: 0.0f64,
        }
    } else {
        V3 {
            x: 0.0f64,
            y: 1.0f64,
            z: 0.0f64,
        }
    };
    let u: V3 = normalized(normal3(up, n));
    let v0: V3 = normal3(n, u);
    let center: V3 = plus(
        V3 {
            x: hit.at.x,
            y: hit.elevation,
            z: hit.at.y,
        },
        times(n, 0.2f64),
    );
    pass.place_marker();
    for (primitive, radius) in [
        (gl::Primitive::LineLoop, 4.),
        (gl::Primitive::TriangleFan, 1.),
    ] {
        pass.vertices(primitive, |vertices| {
            if matches!(primitive, gl::Primitive::TriangleFan) {
                vertices.point(center);
            }
            for j in 0..=32 {
                let angle = j as f64 * std::f64::consts::PI / 16.;
                let direction = plus(times(u, cos(angle)), times(v0, sin(angle)));
                vertices.point(plus(center, times(direction, radius)));
            }
        });
    }
}

/// The editor thread lends its current catalog, active floor and tool
/// selection through this synchronous placement preview.
unsafe fn draw_placement(hit: PaintHit, pos: V, index: i32) {
    gl::draw_layer(gl::Layer::Scene, |pass| {
        let editor = app();
        let old = editor.level.get();
        let _level = TemporaryCell::new(&editor.level, index);
        let p = plan();
        // SAFETY: the preview has exclusive use of the editor for this pass.
        let drawing = unsafe { PlanRef::from_raw(p) };
        let level = drawing.field(c"levels").at(index);
        if level.is_null() {
            return;
        }
        let item = unsafe { PlanRef::from_raw(editor.item.get()) };
        let draft = if editor.tool.get() == PLACE
            && !item.is_null()
            && !item.has(c"electrical")
            && !(EL_OUTLET..=EL_ADD_LIGHT).contains(&editor.variant.get())
        {
            // SAFETY: the editor keeps all inputs alive until this independent draft is ready.
            unsafe { placement_draft(pos) }
        } else {
            None
        };
        let fits = draft.as_ref().is_none_or(|preview| preview.fits);
        let preview = draft.map(|preview| preview.row);
        let color = if fits {
            plan_palette(unsafe { PlanRef::from_raw(editor.prefs.get()) }).line
        } else {
            188 | 45 << 8 | 31 << 16
        };
        pass.placement(color, preview.is_some());
        let Some(mut preview) = preview else {
            place_marker(pass, hit);
            return;
        };
        let lib = scene_library();
        let mut detected = (old != index).then(|| DetectedFaces::new(drawing, level.id()));
        let mut current = editor.faces.get();
        let faces = detected
            .as_mut()
            .map_or(&raw mut current, DetectedFaces::as_ptr_for_read);
        // SAFETY: both face owners outlive the scene. The cached floor is
        // unchanged until drawing finishes and no pointer escapes.
        let view = unsafe { FaceView::from_raw(faces) };
        let terrain = if item.has(c"plant") {
            unsafe { acquire_terrain(drawing) }
        } else {
            None
        };
        let mut scene = Scene {
            lib,
            plan: p,
            level: level.as_ptr().cast_mut(),
            faces,
            room: -1,
            ground: terrain.as_ref().map_or(null_mut(), TerrainOwner::as_ptr),
            ..Default::default()
        };
        let adjustment = view
            .room(view.room_at(preview.view().xy()))
            .map_or(0., |room| {
                let tag = drawing.field(c"roomTags").resolve_child(room.tag);
                room_base_offset(unsafe { PlanRef::from_raw(lib.data) }, drawing, level, tag)
            });
        let base = level.num(c"elevation") + adjustment + preview.view().num(c"elevation");
        pass.vertices(gl::Primitive::Triangles, |vertices| {
            scene.triangle = vertices.preview_sink();
            scene.glass = scene.triangle;
            // SAFETY: the local scene, draft, level and graph all outlive
            // this synchronous call. The sink borrows no callback data.
            unsafe {
                object_model(&mut scene, preview.as_mut_ptr(), base);
            }
        });
    });
}

#[derive(Clone, Copy)]
pub(crate) enum WallFace<'a> {
    Surface,
    Opening,
    Region(PlanRef<'a>),
}

/// Resolve a picked face by identity. The hit contains no borrow that
/// could keep a removed wall, opening or finish alive.
pub(crate) fn picked_wall(
    drawing: PlanRef<'_>,
    owner: *mut Json,
) -> Option<(PlanRef<'_>, WallFace<'_>)> {
    let walls = drawing.field(c"walls");
    let wall = walls.resolve_child(owner);
    if !wall.is_null() {
        return Some((wall, WallFace::Surface));
    }
    let opening = drawing.field(c"openings").resolve_child(owner);
    let (item, kind) = if !opening.is_null() {
        (opening, WallFace::Opening)
    } else {
        let region = drawing.field(c"wallRegions").resolve_child(owner);
        if region.is_null() {
            return None;
        }
        (region, WallFace::Region(region))
    };
    let wall = walls.find_id(item.text(c"wallId"));
    (!wall.is_null()).then_some((wall, kind))
}

fn placement_point(drawing: PlanRef<'_>, hit: PaintHit, active: i32) -> (V, i32, PlanRef<'_>) {
    let levels = drawing.field(c"levels");
    let Some((wall, face)) = picked_wall(drawing, hit.owner) else {
        return (
            hit.at,
            levels.child_index(hit.level).unwrap_or(active),
            PlanRef::empty(),
        );
    };
    let floor = (0..levels.count())
        .find(|&i| wall.is(c"levelId", levels.at(i).id()))
        .unwrap_or(active);
    let mut pos = closest(hit.at, wall.point(c"a"), wall.point(c"b"));
    if !matches!(face, WallFace::Opening) {
        let mut normal = perp(unit(wall.direction()));
        if dot(normal, v(hit.normal.x, hit.normal.z)) < 0. {
            normal = mul(normal, -1.);
        }
        pos = add(pos, mul(normal, wall.num(c"thickness") * 0.5 + 0.5));
    }
    (pos, floor, wall)
}

#[test]
fn placement_recovers_the_opening_or_region_host_on_its_own_floor() {
    let mut plan=json::Owned::from_bytes(br#"{
        "levels":[{"id":"one"},{"id":"two"}],"walls":[{"id":"w","levelId":"two","a":{},"b":{"x":200},"thickness":6}],
        "wallRegions":[{"wallId":"w"}],"openings":[{"wallId":"w"}]
    }"#).unwrap();
    let mut hit = PaintHit {
        normal: V3 {
            x: 0.,
            y: 0.,
            z: -1.,
        },
        at: v(20., 5.),
        ..Default::default()
    };
    for (group, y) in [(c"walls", -3.5), (c"wallRegions", -3.5), (c"openings", 0.)] {
        hit.owner = plan.view().field(group).at(0).as_ptr().cast_mut();
        let (p, index, wall) = placement_point(plan.view(), hit, 0);
        assert_eq!((p.x, p.y, index, wall.id()), (20., y, 1, c"w"));
    }
    plan.edit().field(c"openings").remove(0);
    let (p, index, wall) = placement_point(plan.view(), hit, 0);
    assert!(wall.is_null());
    assert_eq!((p.x, p.y, index), (20., 5., 0));
}

#[no_mangle]
pub unsafe extern "C" fn model_place(pixel: V, preview: bool) -> bool {
    let tool = app().tool.get();
    if !camera_placement(tool) || preview && !gl::is_current() {
        return false;
    }
    let Some(hit) = surface_pick(pixel.x as i32, pixel.y as i32) else {
        return false;
    };
    let drawing = PlanRef::from_raw(plan());
    let (pos, index, wall) = placement_point(drawing, hit, app().level.get());
    let mut wall_index = drawing
        .field(c"walls")
        .child_index(wall.as_ptr().cast_mut());
    if preview {
        draw_placement(hit, pos, index);
        return true;
    }
    if index != app().level.get() {
        let level = drawing.field(c"levels").at(index);
        let Some(floor) = DrawingRow::capture(drawing, c"levels", level.as_ptr().cast_mut()) else {
            return false;
        };
        let host = DrawingRow::capture(drawing, c"walls", wall.as_ptr().cast_mut());
        let placement_options = || {
            (
                app().variant.get(),
                app().item.get(),
                app().style.get(),
                app().tool_options.get(),
            )
        };
        let selected = placement_options();
        change_floor(index);
        // Refresh and focus messages can replace the drawing or tool.
        let current = PlanRef::from_raw(plan());
        if floor.on_floor(index).locate(current) != Some(index)
            || tool != app().tool.get()
            || selected != placement_options()
        {
            return false;
        }
        if let Some(host) = host {
            let Some(i) = host.on_floor(index).locate(current) else {
                return false;
            };
            wall_index = Some(i);
        } else if wall_index.is_some() {
            return false;
        }
    }
    if app().tool.get() == SELECT_TOOL {
        return draw_counter(pos, pos);
    }
    if app().tool.get() == PLACE {
        if app().item.get().is_null() {
            return false;
        }
        place_at(pos);
        return true;
    }
    let Some(candidate) = OpeningTool::active().camera_candidate(wall_index, pos) else {
        return false;
    };
    if !PendingOpening::place(candidate.pending()) {
        notice(wide_ptr!(
            "This opening does not fit here. Choose a longer clear section of wall."
        ));
        return false;
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn model_nudge(key: i32, further: bool) -> V {
    let step: f64 = if (further as i32) != 0 {
        12.0f64
    } else {
        clamp(
            number(
                app().prefs.get(),
                c"grid".as_ptr().cast_mut(),
                if units(plan()) >= MM {
                    (10.0f64 / 25.4f64)
                } else {
                    1.0f64
                },
            ),
            0.001f64,
            12000.0f64,
        )
    };
    let n: V = if (selected(app().picked_owner.get()) as i32) != 0
        && length(app().picked_normal.get()) > 0.3f64
    {
        unit(app().picked_normal.get())
    } else {
        mul(horizontal(), -1i32 as f64)
    };
    let right: V = v(n.y, -n.x);
    let mut d: V = if key == 37 {
        mul(right, -step)
    } else {
        (if key == 39 {
            mul(right, step)
        } else {
            (if key == 38 {
                mul(n, -step)
            } else {
                (if key == 40 {
                    mul(n, step)
                } else {
                    v(0.0f64, 0.0f64)
                })
            })
        })
    };
    let mut walls: bool = (app().sel.get() != (null_mut::<c_void>() as *mut Json));
    {
        let mut i: i32 = 0;
        while (i < selection_count() && (walls as i32) != 0) {
            walls = strcmp(
                entity_group(plan(), selected_at(i)),
                c"walls".as_ptr().cast_mut(),
            ) == 0;
            i += 1;
        }
    }
    if walls {
        let perpendicular: V = perp(unit(vec(app().sel.get())));
        d = mul(perpendicular, dot(d, perpendicular));
    }
    return v(
        if fabs(d.x) < step * 0.05f64 {
            0.0f64
        } else {
            (round(d.x * 1000.0f64) / 1000.0f64)
        },
        if fabs(d.y) < step * 0.05f64 {
            0.0f64
        } else {
            (round(d.y * 1000.0f64) / 1000.0f64)
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn nav_press(msg: u32) {
    nav_stop();
    app().drag_time.set(GetTickCount64());
    app().drag_speed.set(0.0f64);
    app().drag_nav.set(if app().mouse_nav.get() != 0 {
        app().mouse_nav.get()
    } else {
        (if app().view.get() == WALK_VIEW {
            NAV_TILT
        } else {
            NAV_ORBIT
        })
    });
    if msg == 519u32
        || (!get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null()
            && !solar_drag(app().drag_nav.get()))
    {
        app().drag_nav.set(NAV_PAN);
    } else if msg == 516u32 {
        app().drag_nav.set(
            if app().drag_nav.get() == NAV_PAN || app().drag_nav.get() == NAV_TILT {
                NAV_ORBIT
            } else {
                NAV_TILT
            },
        );
    }
    if (orthographic_view() as i32) != 0
        && app().drag_nav.get() != NAV_ORBIT
        && !solar_drag(app().drag_nav.get())
    {
        app().drag_nav.set(NAV_PAN);
    }
}

#[no_mangle]
pub unsafe extern "C" fn nav_drag(drag: i32, diff: V) {
    let h: f64 = fmax(1.0f64, app().height.get() as f64);
    let fov: f64 = (clamp(app().fov.get(), 5.0f64, 150.0f64) * 3.141592653589793f64) / 180.0f64;
    let mode: i32 = if drag == 2 {
        NAV_PAN
    } else {
        app().drag_nav.get()
    };
    if sun_interact(mode, diff, false) {
        return;
    }
    let now: u64 = GetTickCount64();
    if mode == NAV_PAN {
        let scale: f64 = if (orthographic_view() as i32) != 0 {
            ((app().distance.get() * 1.04f64) / h)
        } else {
            ((2.0f64 * sight() * tan(fov / 2.0f64)) / h)
        };
        pan_view((-diff.x) * scale, diff.y * scale);
    } else if mode == NAV_DOLLY {
        move_by(
            mul(
                horizontal(),
                (-diff.y)
                    * clamp(0.01f64 * sight(), 1.0f64, 40.0f64)
                    * ((if (keydown(16) as i32) != 0 { 3 } else { 1 }) as f64),
            ),
            0.0f64,
        );
        nav_orbit(((-diff.x) * fov * 1.2f64) / h, 0.0f64, true);
    } else if mode == NAV_TILT {
        nav_orbit(
            ((-diff.x) * fov * 1.2f64) / h,
            (diff.y * fov * 1.2f64) / h,
            true,
        );
    } else {
        let (angle, elevation) = if orbit_overview() {
            let width = f64::from(app().width.get()).max(320.);
            (
                -diff.x * std::f64::consts::TAU / width,
                diff.y * std::f64::consts::PI / h.max(240.),
            )
        } else {
            let step = 1.5 * std::f64::consts::PI / h;
            (-diff.x * step, diff.y * step)
        };
        nav_orbit(angle, elevation, false);
        let dt: f64 = fmax(8.0f64, (now - app().drag_time.get()) as f64) * 0.001f64;
        app()
            .drag_speed
            .set(0.5f64 * (app().drag_speed.get() + angle / dt));
    }
    app().drag_time.set(now);
}

#[no_mangle]
pub unsafe extern "C" fn nav_release() {
    sun_interact(app().drag_nav.get(), v(0.0f64, 0.0f64), true);
    // An overview stops at release. Continuous rotation is the Spin command.
    if app().drag_nav.get() == NAV_ORBIT
        && !orbit_overview()
        && GetTickCount64() - app().drag_time.get() < 60u64
        && fabs(app().drag_speed.get()) > 0.6f64
    {
        nav_spin(app().drag_speed.get());
    }
    app().drag_nav.set(0);
    app().drag_speed.set(0.0f64);
}

unsafe fn move_key(cmd: i32, fast: bool) {
    nav_stop();
    let step: f64 = step_size() * ((if (fast as i32) != 0 { 3 } else { 1 }) as f64);
    let angle: f64 = (clamp(
        number(app().lens.get(), c"rotateStep".as_ptr().cast_mut(), 5.0f64),
        0.01f64,
        180.0f64,
    ) * 3.141592653589793f64)
        / 180.0f64;
    if cmd >= NAV_FORWARD && cmd <= NAV_DOWN {
        let f: i32 = ((cmd == NAV_FORWARD) as i32) - ((cmd == NAV_BACK) as i32);
        let r: i32 = ((cmd == NAV_RIGHT) as i32) - ((cmd == NAV_LEFT) as i32);
        let u: i32 = ((cmd == NAV_UP) as i32) - ((cmd == NAV_DOWN) as i32);
        if orthographic_view() {
            let per: f64 = app().distance.get() * 0.104f64;
            if f != 0 {
                zoom_step((f as f64) * step);
            } else {
                pan_view((r as f64) * per, (u as f64) * per);
            }
        } else {
            move_by(
                add(
                    mul(horizontal(), step * (f as f64)),
                    mul(perp(horizontal()), step * (r as f64)),
                ),
                step * (u as f64),
            );
        }
    } else if cmd == NAV_IN || cmd == NAV_OUT {
        zoom_step(if cmd == NAV_IN { step } else { (-step) });
    } else if cmd >= NAV_ORBIT_UP && cmd <= NAV_ORBIT_RIGHT {
        nav_orbit(
            angle * ((((cmd == NAV_ORBIT_RIGHT) as i32) - ((cmd == NAV_ORBIT_LEFT) as i32)) as f64),
            angle * ((((cmd == NAV_ORBIT_UP) as i32) - ((cmd == NAV_ORBIT_DOWN) as i32)) as f64),
            false,
        );
    } else if cmd >= NAV_TILT_UP && cmd <= NAV_TURN_RIGHT {
        nav_orbit(
            angle * ((((cmd == NAV_TURN_LEFT) as i32) - ((cmd == NAV_TURN_RIGHT) as i32)) as f64),
            angle * ((((cmd == NAV_TILT_DOWN) as i32) - ((cmd == NAV_TILT_UP) as i32)) as f64),
            true,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn move_camera(key: i32) {
    let fast: bool = keydown(16);
    let mut cmd: i32 = 0;
    if key >= 37 && key <= 40 {
        let mut mode: i32 = app().key_nav.get();
        if !get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null()
            || ((orthographic_view() as i32) != 0 && mode != KEY_ORBIT)
        {
            mode = KEY_PAN;
        }
        let up: bool = key == 38;
        let left: bool = key == 37;
        let vertical: bool = (up as i32) != 0 || key == 40;
        if mode == KEY_PAN {
            cmd = if (vertical as i32) != 0 {
                (if (up as i32) != 0 { NAV_UP } else { NAV_DOWN })
            } else {
                (if (left as i32) != 0 {
                    NAV_LEFT
                } else {
                    NAV_RIGHT
                })
            };
        } else if mode == KEY_ORBIT {
            cmd = if (vertical as i32) != 0 {
                (if (up as i32) != 0 {
                    NAV_ORBIT_UP
                } else {
                    NAV_ORBIT_DOWN
                })
            } else {
                (if (left as i32) != 0 {
                    NAV_ORBIT_LEFT
                } else {
                    NAV_ORBIT_RIGHT
                })
            };
        } else if mode == KEY_TILT {
            cmd = if (vertical as i32) != 0 {
                (if (up as i32) != 0 {
                    NAV_TILT_UP
                } else {
                    NAV_TILT_DOWN
                })
            } else {
                (if (left as i32) != 0 {
                    NAV_TURN_LEFT
                } else {
                    NAV_TURN_RIGHT
                })
            };
        } else {
            cmd = if (vertical as i32) != 0 {
                (if (up as i32) != 0 {
                    NAV_FORWARD
                } else {
                    NAV_BACK
                })
            } else {
                (if (left as i32) != 0 {
                    NAV_TURN_LEFT
                } else {
                    NAV_TURN_RIGHT
                })
            };
        }
    } else {
        'cases1: {
            match key {
                87 | 70 => {
                    cmd = NAV_FORWARD;
                }
                83 | 66 => {
                    cmd = NAV_BACK;
                }
                65 | 76 => {
                    cmd = NAV_LEFT;
                }
                68 => {
                    cmd = if app().view.get() == WALK_VIEW {
                        NAV_RIGHT
                    } else {
                        NAV_DOWN
                    };
                }
                82 => {
                    cmd = NAV_RIGHT;
                }
                85 => {
                    cmd = NAV_UP;
                }
                73 | 79 => {
                    zoom_step((if key == 73 { 0.13f64 } else { (-0.15f64) }) * sight());
                    return;
                }
                _ => {}
            }
        }
    }
    if cmd != 0 {
        move_key(cmd, fast);
    }
}

/* Render before opening the clipboard. A failed view leaves the existing
clipboard contents alone. CF_DIB is supported by native Windows editors. */

/// Capture only on the editor thread while the drawing and camera are live.
unsafe fn capture_block(w: i32, h: i32) -> Option<ClipboardBlock> {
    if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) || w * h > 16_777_216 {
        return None;
    }
    let _busy = EditorGuard::enter();
    if app().view.get() != PLAN_VIEW {
        let mut image = unsafe { CameraRequest::default().render(w, h, true) }?;
        return ClipboardBlock::dib(w, h, image.pixels()?);
    }
    let mut bitmap = {
        let surface = MemorySurface::dib(w, h)?;
        let editor = app();
        let _width = TemporaryCell::new(&editor.width, w);
        let _height = TemporaryCell::new(&editor.height, h);
        render_plan(surface.dc());
        surface.finish()
    };
    // SAFETY: the private bitmap is no longer selected into a DC.
    ClipboardBlock::dib(w, h, unsafe { bitmap.pixels_mut()? })
}

/// # Safety
/// Called on the editor thread. The recipient must free the returned
/// HGLOBAL or transfer it to Windows.
#[no_mangle]
pub unsafe extern "C" fn capture_dib(w: i32, h: i32) -> *mut c_void {
    capture_block(w, h).map_or(null_mut(), ClipboardBlock::into_raw)
}

unsafe fn capture_clipboard() -> bool {
    capture_block(app().width.get(), app().height.get())
        .is_some_and(|block| block.give_to(app().main.get()))
}

#[no_mangle]
pub unsafe extern "C" fn nav_command(cmd: i32) -> bool {
    if matches!(cmd, RESET_HOUSE | ORBIT_ABOVE_GROUND) {
        if orbit_overview() && !walk_playing() && !vr_active() {
            if cmd == RESET_HOUSE {
                nav_reset();
                fit_overview();
                app().rebuild.set(true);
            } else {
                let keep = !above_ground_enabled();
                PlanEdit::from_raw(app().prefs.get()).set_flag(c"orbitAboveGround", keep);
                constrain_overview();
                preferences_save();
            }
            update_ui();
            redraw();
        }
        return true;
    }
    if cmd < NAV_ORBIT || cmd > AXES_ORIGIN {
        return false;
    }
    if cmd == NAV_CAPTURE {
        if !capture_clipboard() {
            notice(wide_ptr!(
                "Could not copy this view. Make sure the clipboard is available."
            ));
        }
        return true;
    }
    if cmd >= AXES_FLOAT {
        let key: *mut i8 = if cmd == AXES_FLOAT {
            c"axesFloating".as_ptr().cast_mut()
        } else {
            (if cmd == AXES_FIXED {
                c"axesFixed".as_ptr().cast_mut()
            } else {
                c"axesOrigin".as_ptr().cast_mut()
            })
        };
        setbool(
            app().prefs.get(),
            key,
            !option(app().prefs.get(), key, cmd == AXES_FLOAT),
        );
        preferences_save();
        update_ui();
        redraw();
        return true;
    }
    // Moving an existing camera needs a new frame, not a rebuild of all
    // toolbars and docked panels. Mode changes still synchronize the full UI.
    if (NAV_FORWARD..=NAV_TURN_RIGHT).contains(&cmd)
        && app().view.get() != PLAN_VIEW
        && !app().lens.get().is_null()
        && app().spin.get() == 0.0
    {
        move_key(cmd, false);
        status();
        redraw();
        return true;
    }
    if app().view.get() == PLAN_VIEW {
        show_view(ORBIT_VIEW);
    }
    if app().lens.get().is_null() {
        frame_view();
    }
    if cmd == NAV_SPIN {
        if app().spin.get() != 0.0 {
            nav_stop();
        } else {
            nav_spin(-0.5f64);
        }
    } else {
        nav_stop();
        if (solar_drag(app().mouse_nav.get()) as i32) != 0
            && (cmd == NAV_CENTER || cmd == NAV_FOCUS)
        {
            nav_reset();
        }
        if cmd <= NAV_TILT {
            app().click_nav.set(0);
            app().mouse_nav.set(cmd);
        } else if cmd == NAV_FOCUS || cmd == NAV_CENTER {
            app()
                .click_nav
                .set(if app().click_nav.get() == cmd { 0 } else { cmd });
        } else if cmd == NAV_SELECTION {
            if !nav_focus() {
                notice(wide_ptr!("Select a model object first."));
            }
        } else if cmd >= KEY_ORBIT && cmd <= KEY_TILT {
            app().key_nav.set(cmd);
        } else if cmd == NAV_HIDE || cmd == NAV_SHADOW {
            let opts = active_render_settings();
            let mut patch = json::Owned::empty_object();
            let key = if cmd == NAV_HIDE {
                c"hideFacingWalls"
            } else {
                c"shadows"
            };
            patch.edit().set_flag(key, !opts.view().flag(key));
            change_render_settings(patch);
        } else {
            move_key(cmd, false);
        }
    }
    update_ui();
    redraw();
    return true;
}

#[cfg(test)]
mod input_tests {
    use super::*;
    #[test]
    fn ground_limit_rechecks_the_eye_on_a_hillside_without_moving_the_target() {
        let terrain = |r: f64| 90. - 0.3 * r;
        for pitch in [-1.54, -0.89, -0.1, 0., 0.21, 1.5] {
            for radius in [6., 50., 160., 1000.] {
                let (r, p) = clear_ground(20., radius, pitch, terrain, 90.);
                assert!(20. + r * p.sin() >= terrain(r * p.cos()) + 1.999);
                assert!(p <= MAX_PITCH && r >= radius);
            }
        }
        let (r, p) = clear_ground(65., 200., -1.4, |_| -12., -12.);
        assert_eq!(r, 200.);
        assert!((65. + r * p.sin() + 10.).abs() < 1e-8);
    }

    #[test]
    fn unaligned_mouse_packets_must_fit_both_sizes() {
        const CAP: usize = size_of::<tagRAWINPUT>();
        let mut mem = [0u8; CAP + 1];
        let ptr = mem[1..].as_mut_ptr().cast::<tagRAWINPUT>();
        // SAFETY: every record field accepts zero, and the CAP initialized
        // bytes after the first byte are sufficient for an unaligned record.
        unsafe {
            (&raw mut (*ptr).header.dwSize).write_unaligned(CAP as u32);
            (&raw mut (*ptr).data.mouse.lLastX).write_unaligned(i32::MIN);
            (&raw mut (*ptr).data.mouse.lLastY).write_unaligned(25);
            for length in 0..CAP {
                assert!(MouseMotion::read(ptr, length).is_none());
            }
            assert_eq!(
                MouseMotion::read(ptr, CAP),
                Some(MouseMotion { x: i32::MIN, y: 25 })
            );
            (&raw mut (*ptr).header.dwSize).write_unaligned((MouseMotion::SIZE - 1) as u32);
            assert!(MouseMotion::read(ptr, CAP).is_none());
            (&raw mut (*ptr).header.dwSize).write_unaligned(CAP as u32);
            (&raw mut (*ptr).data.mouse.usFlags).write_unaligned(1);
            assert!(MouseMotion::read(ptr, CAP).is_none());
        }
    }

    #[test]
    fn held_keys_share_directions_and_bound_late_timer_steps() {
        let mut walker = Walker {
            keys: 1 | 16,
            time: 1000,
            ..Walker::default()
        };
        let dir = v(1., 0.);
        assert!(walker.advance(500, dir).is_none());
        assert_eq!(walker.time, 1000);
        let delta = walker.advance(1100, dir).unwrap();
        assert!((delta.x - 6.6).abs() < 1e-8);
        walker.keys |= 2;
        assert!(walker.advance(2100, dir).is_none());
        walker.keys = 1 | 4;
        walker.shift = true;
        let delta = walker.advance(5100, dir).unwrap();
        assert!((length(delta) - 22.5).abs() < 1e-8);
    }

    #[test]
    fn focus_loss_cancels_even_an_incomplete_capture() {
        with_test_editor(|| {
            let epoch = WALK_CANCEL.get();
            WALKER.set(Walker {
                keys: 16,
                ..Walker::default()
            });
            scoped_value(&CAPTURE_CHANGE, true, || {
                // SAFETY: this thread has a test editor and no real window.
                assert!(!unsafe { walker_lock() });
                unsafe { walker_stop() };
                assert!(CAPTURE_CHANGE.get());
            });
            assert_ne!(WALK_CANCEL.get(), epoch);
            assert_eq!(WALKER.get().keys, 0);
            assert!(!CAPTURE_CHANGE.get());
        });
    }

    #[test]
    fn input_dispatch_ignores_other_threads() {
        std::thread::spawn(|| {
            assert!(!on_editor_thread());
            // SAFETY: no UI handles are supplied or opened on this worker.
            unsafe {
                assert!(!walker_key(87, true, 100));
                walker_tick(110);
                walker_mouse(null_mut(), 0);
                assert!(!walker_lock());
                walker_stop();
                stop_navigation_input();
            }
            assert!(!walker_locked());
            assert_eq!(WALKER.get().keys, 0);
        })
        .join()
        .unwrap();
    }
}
