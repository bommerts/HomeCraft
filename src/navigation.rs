use crate::gl::{self, fixed::*};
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

unsafe fn moved() {
    app().camera_moved.set(true);
    redraw();
}

unsafe fn nav_stop() {
    if !app().main.get().is_null() {
        KillTimer(app().main.get(), 2u64);
    }
    app().spin.set(0.0f64);
}

unsafe fn nav_spin(speed: f64) {
    nav_stop();
    if !get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null() {
        return;
    }
    app().spin.set(clamp(speed, -3i32 as f64, 3.0f64));
    app().nav_time.set(GetTickCount64());
    if !app().main.get().is_null() && SetTimer(app().main.get(), 2u64, 16u32, None) == 0 {
        app().spin.set(0.0f64);
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Walker {
    pub time: u64,
    pub keys: u32,
    pub shift: bool,
    pub locked: bool,
}
thread_local! {
    static WALKER:std::cell::Cell<Walker>=std::cell::Cell::default();
}

#[no_mangle]
pub extern "C" fn walker_locked() -> bool {
    WALKER.get().locked
}

#[no_mangle]
pub unsafe extern "C" fn walker_stop() {
    let walker = WALKER.take();
    if !app().main.get().is_null() && walker.keys != 0 {
        KillTimer(app().main.get(), 10);
    }
    let lock = walker.locked;
    if !lock {
        return;
    }
    let mut mouse: tagRAWINPUTDEVICE = tagRAWINPUTDEVICE {
        usUsagePage: 1u16,
        usUsage: 2u16,
        dwFlags: 1u32,
        hwndTarget: null_mut::<c_void>(),
    };
    RegisterRawInputDevices(
        &raw mut mouse,
        1u32,
        (size_of::<tagRAWINPUTDEVICE>() as u32),
    );
    if !app().gl.get().is_null() && GetCapture() == app().gl.get() {
        ReleaseCapture();
    }
    SetCursor(LoadCursorW(
        null_mut::<c_void>(),
        (32512u16 as u64) as *mut u16,
    ));
    status();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn walker_lock() -> bool {
    if !walker_view()
        || (walk_playing() as i32) != 0
        || app().gl.get().is_null()
        || IsWindowVisible(app().gl.get()) == 0
        || GetFocus() != app().gl.get()
    {
        return false;
    }
    if walker_locked() {
        return true;
    }
    let mut mouse: tagRAWINPUTDEVICE = tagRAWINPUTDEVICE {
        usUsagePage: 1u16,
        usUsage: 2u16,
        dwFlags: 0u32,
        hwndTarget: app().gl.get(),
    };
    if (RegisterRawInputDevices(
        &raw mut mouse,
        1u32,
        (size_of::<tagRAWINPUTDEVICE>() as u32),
    ) == 0)
    {
        return false;
    }
    SetCapture(app().gl.get());
    WALKER.set(Walker {
        locked: true,
        ..WALKER.get()
    });
    if GetCapture() != app().gl.get() {
        walker_stop();
        return false;
    }
    SetCursor(null_mut::<c_void>());
    status();
    redraw();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn walker_mouse(data: *mut tagRAWINPUT, size: u32) {
    let needed: u32 = ((offset_of!(tagRAWINPUT, data.mouse) + size_of::<tagRAWMOUSE>()) as u32);
    if (data.is_null()
        || size < needed
        || (*data).header.dwSize < needed
        || (*data).header.dwSize > size
        || (*data).header.dwType != 0u32
        || (((*data).data.mouse.usFlags as i32) & 1) != 0
        || !walker_view()
        || (walk_playing() as i32) != 0)
    {
        return;
    }
    let x: i32 = (*data).data.mouse.lLastX;
    let y: i32 = (*data).data.mouse.lLastY;
    if x != 0 || y != 0 {
        nav_orbit((x as f64) * (-0.002f64), (y as f64) * 0.002f64, true);
    }
}

struct WalkGeometry {
    source: *mut Json,
    revision: u64,
    site: *mut WalkSite,
    world: *mut WalkWorld,
}

impl Drop for WalkGeometry {
    fn drop(&mut self) {
        // SAFETY: the factory transfers both allocations. The world borrows
        // the site and must be released first.
        unsafe {
            free_walk_world(self.world);
            walk_site_free(self.site);
        }
    }
}

thread_local! {
    static MOTION:std::cell::RefCell<Option<std::rc::Rc<WalkGeometry>>>=const {std::cell::RefCell::new(None)};
}

#[no_mangle]
pub extern "C" fn clear_walk_world() {
    MOTION.take();
}

unsafe fn motion_world() -> std::rc::Rc<WalkGeometry> {
    let revision = app().current_snapshot().map_or(0, |s| s.revision);
    let source = plan();
    if let Some(hit) = MOTION.with_borrow(|cache| {
        cache
            .as_ref()
            .filter(|g| !g.world.is_null() && g.source == source && g.revision == revision)
            .cloned()
    }) {
        return hit;
    }
    clear_walk_world();
    let site = walk_site(source);
    let world = walk_world(source, site);
    let geometry = std::rc::Rc::new(WalkGeometry {
        source,
        revision,
        site,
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
    return dist(from, to) > 0.0001f64
        && (camera_bump(motion_world().world, from, to, after.y) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn nav_reset() {
    clear_walk_world();
    walker_stop();
    invalidate_walk_map();
    drop(app().render_preview.get());
    app().render_preview.set(null_mut::<Json>());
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
        let steps: i32 = clamp(ceil(length(delta) / 2.0f64), 0.0f64, 512.0f64) as i32;
        let d: V = if steps != 0 {
            mul(unit(delta), fmin(2.0f64, length(delta) / (steps as f64)))
        } else {
            v(0.0f64, 0.0f64)
        };
        let geometry = (steps != 0).then(|| motion_world());
        let world = geometry.as_ref().map_or(null_mut(), |g| g.world);
        let bump: bool = option(
            camera_defaults(plan()),
            c"bumpWalls".as_ptr().cast_mut(),
            true,
        );
        let old_level: i32 = app().level.get();
        {
            let mut i: i32 = 0;
            'cycle1: while i < steps {
                {
                    let mut advanced: bool = false;
                    {
                        let mut j: i32 = 0;
                        'cycle2: while j < 3 {
                            {
                                let change: V = if j == 0 {
                                    d
                                } else {
                                    (if j == 1 {
                                        v(d.x, 0.0f64)
                                    } else {
                                        v(0.0f64, d.y)
                                    })
                                };
                                if length(change) < 1e-05f64 {
                                    {
                                        j += 1;
                                        continue 'cycle2;
                                    }
                                }
                                let dest: V = add(app().target.get(), change);
                                let mut level: i32 = app().level.get();
                                let mut z: f64 = app().walk_base.get();
                                if !walking_step(
                                    world,
                                    &raw mut level,
                                    app().target.get(),
                                    dest,
                                    &raw mut z,
                                    app().eye.get() - app().walk_base.get(),
                                    bump,
                                ) {
                                    {
                                        j += 1;
                                        continue 'cycle2;
                                    }
                                }
                                app().eye.update(|old| old + (z - app().walk_base.get()));
                                app().walk_base.set(z);
                                app().target.set(dest);
                                app().level.set(level);
                                advanced = true;
                                break 'cycle2;
                            }
                            j += 1;
                        }
                    }
                    if !advanced {
                        break 'cycle1;
                    }
                }
                i += 1;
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

#[no_mangle]
pub unsafe extern "C" fn walker_tick(now: u64) {
    let mut walker = WALKER.get();
    if walker.keys == 0 {
        return;
    }
    if !walker_view()
        || (walk_playing() as i32) != 0
        || (!app().main.get().is_null() && IsWindowEnabled(app().main.get()) == 0)
    {
        walker_stop();
        return;
    }
    if now <= walker.time {
        return;
    }
    let dt: f64 = fmin(0.15f64, ((now - walker.time) as f64) * 0.001f64);
    walker.time = now;
    WALKER.set(walker);
    let mask: u32 = walker.keys | (walker.keys >> 4);
    let forward: i32 = (((mask & 1u32) != 0) as i32) - (((mask & 2u32) != 0) as i32);
    let right: i32 = (((mask & 4u32) != 0) as i32) - (((mask & 8u32) != 0) as i32);
    if forward == 0 && right == 0 {
        return;
    }
    let f: V = horizontal();
    let d: V = add(mul(f, forward as f64), mul(perp(f), right as f64));
    move_by(
        mul(
            unit(d),
            dt * ((if (walker.shift as i32) != 0 { 150 } else { 66 }) as f64),
        ),
        0.0f64,
    );
}

#[no_mangle]
pub unsafe extern "C" fn walker_key(key: i32, pressed: bool, now: u64) -> bool {
    if !walker_view() || (walk_playing() as i32) != 0 {
        return false;
    }
    if key == 16 {
        walker_tick(now);
        WALKER.set(Walker {
            shift: pressed,
            ..WALKER.get()
        });
        return true;
    }
    const DIRECTIONS: [i32; 8] = [87, 83, 68, 65, 38, 40, 39, 37];
    let Some(i) = DIRECTIONS.iter().position(|&k| k == key) else {
        return false;
    };
    let bit = 1u32 << i;
    if (WALKER.get().keys & bit != 0) == pressed {
        return true;
    }
    walker_tick(now);
    let window = app().main.get();
    if pressed && WALKER.get().keys == 0 {
        nav_stop();
        if !window.is_null() && SetTimer(window, 10, 16, None) == 0 {
            return false;
        }
        WALKER.set(Walker {
            time: now,
            ..WALKER.get()
        });
    }
    let mut walker = WALKER.get();
    if pressed {
        walker.keys |= bit;
    } else {
        walker.keys &= !bit;
    }
    WALKER.set(walker);
    if !pressed && walker.keys == 0 && !window.is_null() {
        KillTimer(window, 10);
    }
    true
}

/* Walking stores the eye. Orbit views store the focal point. Preserve the
other end of the sight line when changing the rotation center. */

#[no_mangle]
pub unsafe extern "C" fn nav_orbit(yaw: f64, pitch: f64, tilt: bool) {
    if !get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null()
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
    app().pitch.set(clamp(
        app().pitch.get() + pitch,
        (-3.141592653589793f64) / 2.0f64 + 0.015f64,
        3.141592653589793f64 / 2.0f64 - 0.015f64,
    ));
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
    if app().spin.get() == 0.0 {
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
    let f: *mut Focus = arg as *mut Focus;
    if (rgb & 1073741824u32) == 0 || ((rgb & 16777215u32) as i32) >= (*(*f).book).count {
        return;
    }
    let ref_: *mut FinishRef = (*(*f).book)
        .refs
        .offset(((rgb & 16777215u32) as i32) as isize);
    if !selected((*ref_).owner) {
        return;
    }
    let mut q: [V3; 3] = [a, b, c];
    {
        let mut i: i32 = 0;
        while i < 3 {
            {
                include(&raw mut (*f).bounds, v(q[i as usize].x, q[i as usize].z));
                (*f).lo = fmin((*f).lo, q[i as usize].y);
                (*f).hi = fmax((*f).hi, q[i as usize].y);
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn nav_focus() -> bool {
    if app().sel.get().is_null() {
        return false;
    }
    let mut book: MaterialBook = MaterialBook::default();
    let mut f: Focus = Focus {
        book: &raw mut book,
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
        book: &raw mut book,
        ..Default::default()
    };
    build_view(&raw mut scene, app().lens.get());
    free_material_book(&raw mut book);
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
    let mut hit: PaintHit = zeroed::<PaintHit>();
    if app().click_nav.get() == 0 {
        return false;
    }
    let mode: i32 = app().click_nav.get();
    app().click_nav.set(0);
    if view_surface(x, y, &raw mut hit) {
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

extern "C" fn ghost_face(user: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    user;
    rgb;
    glVertex3d(a.x, a.y, a.z);
    glVertex3d(b.x, b.y, b.z);
    glVertex3d(c.x, c.y, c.z);
}

fn place_marker(hit: PaintHit) {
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
    glDisable(2929u32);
    glLineWidth(2.0f32);
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                glBegin((if i != 0 { 6 } else { 2 }) as u32);
                if i != 0 {
                    glVertex3d(center.x, center.y, center.z);
                }
                {
                    let mut j: i32 = 0;
                    while j <= 32 {
                        {
                            let a: f64 = ((j as f64) * 3.141592653589793f64) / 16.0f64;
                            let p: V3 = plus(
                                center,
                                times(
                                    plus(times(u, cos(a)), times(v0, sin(a))),
                                    (if i != 0 { 1 } else { 4 }) as f64,
                                ),
                            );
                            glVertex3d(p.x, p.y, p.z);
                        }
                        j += 1;
                    }
                }
                glEnd();
            }
            i += 1;
        }
    }
}

unsafe fn draw_placement(hit: PaintHit, pos: V, index: i32) {
    let old: i32 = app().level.get();
    app().level.set(index);
    let mut fits: bool = true;
    let p: *mut Json = plan();
    let l: *mut Json = floor_data();
    let mut o: *mut Json = null_mut::<Json>();
    if app().tool.get() == PLACE
        && !app().item.get().is_null()
        && get(app().item.get(), c"electrical".as_ptr().cast_mut()).is_null()
        && !(app().variant.get() >= EL_OUTLET && app().variant.get() <= EL_ADD_LIGHT)
    {
        o = placement_preview(pos, &raw mut fits);
    }
    let color: u32 = (if (fits as i32) != 0 {
        drawing_colors(app().prefs.get()).line
    } else {
        ((((188u8 as i32) | (((45u8 as u16) as i32) << 8)) as u32) | ((31u8 as u32) << 16))
    });
    glPushAttrib(1048575u32);
    glDisable(2896u32);
    glDisable(3553u32);
    glDisable(2884u32);
    glEnable(3042u32);
    glBlendFunc(770u32, 771u32);
    glDepthMask(0u8);
    glColor4ub(
        ((color as u64) & 255u64) as u8,
        (((((color as u16) as i32) >> 8) as u64) & 255u64) as u8,
        (((color >> 16) as u64) & 255u64) as u8,
        (if !o.is_null() { 96 } else { 245 }) as u8,
    );
    if !o.is_null() {
        let mut f: Faces = if old == index {
            app().faces.get()
        } else {
            detect(p, id(l))
        };
        let mut s: Scene = Scene {
            lib: scene_library(),
            plan: p,
            triangle: Triangle::new(ghost_face),
            glass: Triangle::new(ghost_face),
            level: l,
            faces: &raw mut f,
            room: -1i32,
            ..Default::default()
        };
        if !get(app().item.get(), c"plant".as_ptr().cast_mut()).is_null() {
            s.ground = terrain_field(p);
        }
        let base: f64 = num(l, c"elevation".as_ptr().cast_mut())
            + room_offset(p, l, &raw mut f, xy(o))
            + num(o, c"elevation".as_ptr().cast_mut());
        glBegin(4u32);
        object_model(&raw mut s, o, base);
        glEnd();
        terrain_free(s.ground);
        if old != index {
            free_faces(&raw mut f);
        }
        drop(o);
    } else {
        place_marker(hit);
    }
    glPopAttrib();
    app().level.set(old);
}

#[no_mangle]
pub unsafe extern "C" fn model_place(pixel: V, preview: bool) -> bool {
    let mut hit: PaintHit = zeroed::<PaintHit>();
    if !camera_placement(app().tool.get())
        || ((preview as i32) != 0 && !gl::is_current())
        || !view_surface(pixel.x as i32, pixel.y as i32, &raw mut hit)
    {
        return false;
    }
    let p: *mut Json = plan();
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let group: *mut i8 = entity_group(p, hit.owner);
    let opening: bool = strcmp(group, c"openings".as_ptr().cast_mut()) == 0;
    let mut w: *mut Json = (if strcmp(group, c"walls".as_ptr().cast_mut()) == 0 {
        hit.owner
    } else {
        (if (opening as i32) != 0 || strcmp(group, c"wallRegions".as_ptr().cast_mut()) == 0 {
            host(p, hit.owner)
        } else {
            null_mut::<Json>()
        })
    });
    let mut pos: V = hit.at;
    let mut index: i32 = app().level.get();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            if (if !w.is_null() {
                (is(w, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) as i32)
            } else {
                ((hit.level == at(levels, i)) as i32)
            }) != 0
            {
                index = i;
                break 'cycle1;
            }
            i += 1;
        }
    }
    if !w.is_null() {
        pos = closest(
            pos,
            pt(w, c"a".as_ptr().cast_mut()),
            pt(w, c"b".as_ptr().cast_mut()),
        );
        if !opening {
            let mut n: V = perp(unit(vec(w)));
            if dot(n, v(hit.normal.x, hit.normal.z)) < 0.0f64 {
                n = mul(n, -1i32 as f64);
            }
            pos = add(
                pos,
                mul(
                    n,
                    num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 0.5f64,
                ),
            );
        }
    }
    if preview {
        draw_placement(hit, pos, index);
        return true;
    }
    if index != app().level.get() {
        change_floor(index);
    }
    if app().tool.get() == SELECT_TOOL {
        return custom_counter_draw(pos, pos);
    }
    if app().tool.get() == PLACE {
        if app().item.get().is_null() {
            return false;
        }
        place_at(pos);
        return true;
    }
    if w.is_null() {
        w = nearest_wall(pos, 8.0f64, null_mut::<Json>());
    }
    if w.is_null() || (item_locked(w) as i32) != 0 {
        return false;
    }
    if !place_candidate(opening_candidate(w, pos, null_mut::<V>())) {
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
        let angle: f64 = ((-diff.x) * 1.5f64 * 3.141592653589793f64) / h;
        nav_orbit(angle, (diff.y * 1.5f64 * 3.141592653589793f64) / h, false);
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
    if app().drag_nav.get() == NAV_ORBIT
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

#[no_mangle]
pub unsafe extern "C" fn capture_dib(w: i32, h: i32) -> *mut c_void {
    if (w < 1 || h < 1 || w > 8192 || h > 8192 || (w as usize) * (h as usize) > 16777216usize) {
        return null_mut::<c_void>();
    }
    let mut bitmap = if app().view.get() == PLAN_VIEW {
        let Some(surface) = MemorySurface::dib(w, h) else {
            return null_mut();
        };
        let _busy = EditorGuard::enter();
        let width = app().width.replace(w);
        let height = app().height.replace(h);
        render_plan(surface.dc());
        app().width.set(width);
        app().height.set(height);
        surface.finish()
    } else {
        let Some(bitmap) = camera_image(w, h, null_mut(), true) else {
            return null_mut();
        };
        bitmap
    };
    // SAFETY: the private bitmap is no longer selected into a DC.
    let Some(pixels) = (unsafe { bitmap.pixels_mut() }) else {
        return null_mut();
    };
    let bytes = std::mem::size_of_val(pixels);
    let header = tagBITMAPINFOHEADER {
        biSize: size_of::<tagBITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: h,
        biPlanes: 1,
        biBitCount: 32,
        biSizeImage: bytes as u32,
        ..Default::default()
    };
    let header_len = size_of::<tagBITMAPINFOHEADER>();
    let block = GlobalAlloc(2, header_len + bytes);
    if block.is_null() {
        return null_mut();
    }
    let data = GlobalLock(block).cast::<u8>();
    if data.is_null() {
        GlobalFree(block);
        return null_mut();
    }
    // SAFETY: the new clipboard allocation holds precisely one header and
    // this entire image. Neither source overlaps the new allocation.
    unsafe {
        data.cast::<tagBITMAPINFOHEADER>().write(header);
        data.add(header_len)
            .copy_from_nonoverlapping(pixels.as_ptr().cast(), bytes);
        GlobalUnlock(block);
    }
    block
}

unsafe fn capture_clipboard() -> bool {
    let dib: *mut c_void = capture_dib(app().width.get(), app().height.get());
    return !dib.is_null() && (native_clipboard(app().main.get(), 8u32, dib) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn nav_command(cmd: i32) -> bool {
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
            let opts: *mut Json = render_options(plan(), app().lens.get());
            let patch: *mut Json = node(OBJECT);
            let key: *mut i8 = if cmd == NAV_HIDE {
                c"hideFacingWalls".as_ptr().cast_mut()
            } else {
                c"shadows".as_ptr().cast_mut()
            };
            setbool(patch, key, !flag(opts, key));
            render_change(patch);
            drop(opts);
            drop(patch);
        } else {
            move_key(cmd, false);
        }
    }
    update_ui();
    redraw();
    return true;
}
