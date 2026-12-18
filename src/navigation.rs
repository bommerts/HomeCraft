use crate::*;
unsafe fn horizontal() -> V {
    return v(-sin(app.yaw), -cos(app.yaw));
}

unsafe fn sight() -> f64 {
    return fmax(
        0.01f64,
        if app.view == WALK_VIEW {
            app.focus_length
        } else {
            app.distance
        },
    );
}

unsafe fn step_size() -> f64 {
    let d: f64 = num(app.lens, c"moveStep".as_ptr().cast_mut());
    return if d > 0.0f64 {
        clamp(d, 0.01f64, 5000.0f64)
    } else {
        (if app.view == WALK_VIEW {
            12.0f64
        } else {
            fmax(12.0f64, sight() / 20.0f64)
        })
    };
}

unsafe fn moved() {
    app.camera_moved = true;
    redraw();
}

unsafe fn nav_stop() {
    if !app.main.is_null() {
        KillTimer(app.main, 2u64);
    }
    app.spin = 0.0f64;
}

unsafe fn nav_spin(speed: f64) {
    nav_stop();
    if !get(app.lens, c"section".as_ptr().cast_mut()).is_null() {
        return;
    }
    app.spin = clamp(speed, -3i32 as f64, 3.0f64);
    app.nav_time = GetTickCount64();
    if !app.main.is_null() && SetTimer(app.main, 2u64, 16u32, null_mut::<c_void>()) == 0 {
        app.spin = 0.0f64;
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Walker {
    pub time: u64,
    pub keys: u32,
    pub shift: bool,
    pub locked: bool,
}
static mut walker: Walker = unsafe { zeroed::<Walker>() };
#[no_mangle]
pub unsafe extern "C" fn walker_locked() -> bool {
    return walker.locked;
}

#[no_mangle]
pub unsafe extern "C" fn walker_stop() {
    if !app.main.is_null() && walker.keys != 0 {
        KillTimer(app.main, 10u64);
    }
    let lock: bool = walker.locked;
    walker = zeroed::<Walker>();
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
    if !app.gl.is_null() && GetCapture() == app.gl {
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
        || app.gl.is_null()
        || IsWindowVisible(app.gl) == 0
        || GetFocus() != app.gl
    {
        return false;
    }
    if walker.locked {
        return true;
    }
    let mut mouse: tagRAWINPUTDEVICE = tagRAWINPUTDEVICE {
        usUsagePage: 1u16,
        usUsage: 2u16,
        dwFlags: 0u32,
        hwndTarget: app.gl,
    };
    if (RegisterRawInputDevices(
        &raw mut mouse,
        1u32,
        (size_of::<tagRAWINPUTDEVICE>() as u32),
    ) == 0)
    {
        return false;
    }
    SetCapture(app.gl);
    walker.locked = true;
    if GetCapture() != app.gl {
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

#[repr(C)]
#[derive(Copy, Clone)]
struct NavigationRecord88 {
    pub source: *mut Json,
    pub revision: u64,
    pub site: *mut WalkSite,
    pub world: *mut WalkWorld,
}
static mut motion: NavigationRecord88 = unsafe { zeroed::<NavigationRecord88>() };
#[no_mangle]
pub unsafe extern "C" fn clear_walk_world() {
    free_walk_world(motion.world);
    walk_site_free(motion.site);
    memset(
        &raw mut motion as *mut c_void,
        0,
        size_of::<NavigationRecord88>(),
    );
}

unsafe fn motion_world() -> *mut WalkWorld {
    let revision: u64 =
        (*(&raw mut app.doc.history as *mut Snapshot).offset(app.doc.current as isize)).revision;
    if motion.world.is_null() || motion.source != plan() || motion.revision != revision {
        clear_walk_world();
        motion.source = plan();
        motion.revision = revision;
        motion.site = walk_site(plan());
        motion.world = walk_world(plan(), motion.site);
    }
    return motion.world;
}

unsafe fn camera_eye() -> V3 {
    if app.view == WALK_VIEW {
        return V3 {
            x: app.target.x,
            y: app.eye,
            z: app.target.y,
        };
    }
    let q: V = sub(app.target, mul(horizontal(), app.distance * cos(app.pitch)));
    return V3 {
        x: q.x,
        y: app.eye + app.distance * sin(app.pitch),
        z: q.y,
    };
}

unsafe fn would_bump(before: V3) -> bool {
    if (app.view <= PLAN_VIEW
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
        && (camera_bump(motion_world(), from, to, after.y) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn nav_reset() {
    clear_walk_world();
    walker_stop();
    invalidate_walk_map();
    drop(app.render_preview);
    app.render_preview = null_mut::<Json>();
    nav_stop();
    app.mouse_nav = if !get(app.lens, c"section".as_ptr().cast_mut()).is_null() {
        NAV_PAN
    } else {
        (if (walker_view() as i32) != 0 {
            NAV_TILT
        } else {
            NAV_ORBIT
        })
    };
    app.key_nav = if (orthographic_view() as i32) != 0 {
        KEY_PAN
    } else {
        (if (walker_view() as i32) != 0 {
            KEY_DOLLY
        } else {
            KEY_ORBIT
        })
    };
    app.click_nav = 0;
    app.drag_nav = 0;
    app.drag_speed = 0.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn nav_escape() -> bool {
    if solar_drag(app.mouse_nav) {
        nav_reset();
        update_ui();
        redraw();
        return true;
    }
    if app.spin != 0.0 {
        nav_stop();
        return true;
    }
    if app.click_nav != 0 {
        app.click_nav = 0;
        update_ui();
        return true;
    }
    return false;
}

unsafe fn move_by(delta: V, rise: f64) {
    if !walker_view() {
        let before: V3 = camera_eye();
        let old: V = app.target;
        app.target = add(app.target, delta);
        app.eye += rise;
        if would_bump(before) {
            app.target = old;
            app.eye -= rise;
            return;
        }
    } else {
        let steps: i32 = clamp(ceil(length(delta) / 2.0f64), 0.0f64, 512.0f64) as i32;
        let d: V = if steps != 0 {
            mul(unit(delta), fmin(2.0f64, length(delta) / (steps as f64)))
        } else {
            v(0.0f64, 0.0f64)
        };
        let world: *mut WalkWorld = if steps != 0 {
            motion_world()
        } else {
            null_mut::<WalkWorld>()
        };
        let bump: bool = option(
            camera_defaults(plan()),
            c"bumpWalls".as_ptr().cast_mut(),
            true,
        );
        let old_level: i32 = app.level;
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
                                let dest: V = add(app.target, change);
                                let mut level: i32 = app.level;
                                let mut z: f64 = app.walk_base;
                                if !walking_step(
                                    world,
                                    &raw mut level,
                                    app.target,
                                    dest,
                                    &raw mut z,
                                    app.eye - app.walk_base,
                                    bump,
                                ) {
                                    {
                                        j += 1;
                                        continue 'cycle2;
                                    }
                                }
                                app.eye += z - app.walk_base;
                                app.walk_base = z;
                                app.target = dest;
                                app.level = level;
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
        if old_level != app.level {
            setstr(app.lens, c"levelId".as_ptr().cast_mut(), level_id());
            select_one(null_mut::<Json>());
            refresh();
        }
        app.eye += rise;
    }
    moved();
}

#[no_mangle]
pub unsafe extern "C" fn walker_tick(now: u64) {
    if walker.keys == 0 {
        return;
    }
    if !walker_view()
        || (walk_playing() as i32) != 0
        || (!app.main.is_null() && IsWindowEnabled(app.main) == 0)
    {
        walker_stop();
        return;
    }
    if now <= walker.time {
        return;
    }
    let dt: f64 = fmin(0.15f64, ((now - walker.time) as f64) * 0.001f64);
    walker.time = now;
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
        walker.shift = pressed;
        return true;
    }
    static mut directions: [i32; 8] = unsafe { [87, 83, 68, 65, 38, 40, 39, 37] };
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[i32; 8]>() / size_of::<i32>()) as i32)) {
            {
                if (*(&raw mut directions as *mut i32).offset(i as isize)) != key {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let bit: u32 = 1u32 << i;
                if (((walker.keys & bit) != 0) as i32) == (pressed as i32) {
                    return true;
                }
                walker_tick(now);
                if pressed {
                    if walker.keys == 0 {
                        nav_stop();
                        walker.time = now;
                        if !app.main.is_null()
                            && SetTimer(app.main, 10u64, 16u32, null_mut::<c_void>()) == 0
                        {
                            return false;
                        }
                    }
                    walker.keys |= bit;
                } else {
                    walker.keys &= !bit;
                    if walker.keys == 0 && !app.main.is_null() {
                        KillTimer(app.main, 10u64);
                    }
                }
                return true;
            }
            i += 1;
        }
    }
    return false;
}

/* Walking stores the eye. Orbit views store the focal point. Preserve the
other end of the sight line when changing the rotation center. */

#[no_mangle]
pub unsafe extern "C" fn nav_orbit(yaw: f64, pitch: f64, tilt: bool) {
    if !get(app.lens, c"section".as_ptr().cast_mut()).is_null()
        || ((tilt as i32) != 0 && (orthographic_view() as i32) != 0)
    {
        return;
    }
    let before: V3 = camera_eye();
    let start: V = app.target;
    let old_yaw: f64 = app.yaw;
    let old_pitch: f64 = app.pitch;
    let old_eye: f64 = app.eye;
    let walking: bool = app.view == WALK_VIEW;
    let r: f64 = sight();
    let offset: V = mul(horizontal(), r * cos(app.pitch));
    let rise: f64 = (-r) * sin(app.pitch);
    app.yaw = remainder(app.yaw + yaw, 3.141592653589793f64 * 2.0f64);
    app.pitch = clamp(
        app.pitch + pitch,
        (-3.141592653589793f64) / 2.0f64 + 0.015f64,
        3.141592653589793f64 / 2.0f64 - 0.015f64,
    );
    if (tilt as i32) != (walking as i32) {
        let k: f64 = (if (walking as i32) != 0 { 1 } else { (-1i32) }) as f64;
        app.target = add(
            app.target,
            mul(sub(offset, mul(horizontal(), r * cos(app.pitch))), k),
        );
        app.eye += k * (rise + r * sin(app.pitch));
    }
    if would_bump(before) {
        app.yaw = old_yaw;
        app.pitch = old_pitch;
        app.target = start;
        app.eye = old_eye;
        return;
    }
    moved();
}

#[no_mangle]
pub unsafe extern "C" fn nav_tick(now: u64) {
    if app.spin == 0.0 {
        return;
    }
    if app.view == PLAN_VIEW || !get(app.lens, c"section".as_ptr().cast_mut()).is_null() {
        nav_stop();
        return;
    }
    let dt: f64 = clamp(((now - app.nav_time) as f64) * 0.001f64, 0.0f64, 0.2f64);
    app.nav_time = now;
    nav_orbit(app.spin * dt, 0.0f64, false);
}

unsafe fn zoom_step(by: f64) {
    if orthographic_view() {
        app.distance = clamp(
            app.distance
                * (if by > 0.0f64 {
                    (1.0f64 / 1.15f64)
                } else {
                    1.15f64
                }),
            1.0f64,
            10000000.0f64,
        );
    } else if app.view == WALK_VIEW {
        let d: f64 = fmin(sight() - 6.0f64, by);
        if d <= 0.0f64 && by > 0.0f64 {
            return;
        }
        let old_y: f64 = app.eye;
        let q: V = app.target;
        move_by(mul(horizontal(), d * cos(app.pitch)), (-d) * sin(app.pitch));
        let change: f64 = dot(sub(app.target, q), horizontal()) * cos(app.pitch)
            - (app.eye - old_y) * sin(app.pitch);
        app.focus_length = clamp(app.focus_length - change, 0.1f64, 10000000.0f64);
    } else {
        let before: V3 = camera_eye();
        let old: f64 = app.distance;
        app.distance = clamp(app.distance - by, 6.0f64, 10000000.0f64);
        if would_bump(before) {
            app.distance = old;
            return;
        }
    }
    moved();
}

unsafe fn pan_view(x: f64, y: f64) {
    let shift: V = add(
        mul(perp(horizontal()), x),
        mul(horizontal(), y * sin(app.pitch)),
    );
    move_by(shift, y * cos(app.pitch));
}

#[no_mangle]
pub unsafe extern "C" fn nav_to(q: V, y: f64) {
    if orthographic_view() {
        let shift: V = sub(q, app.target);
        let up: f64 = dot(shift, horizontal()) * sin(app.pitch) + (y - app.eye) * cos(app.pitch);
        pan_view(dot(shift, perp(horizontal())), up);
        return;
    }
    let walk: bool = app.view == WALK_VIEW;
    let eye: V = if (walk as i32) != 0 {
        app.target
    } else {
        sub(app.target, mul(horizontal(), app.distance * cos(app.pitch)))
    };
    let z: f64 = if (walk as i32) != 0 {
        app.eye
    } else {
        (app.eye + app.distance * sin(app.pitch))
    };
    let v0: V = sub(eye, q);
    let d: f64 = hypot(length(v0), z - y);
    if d < 0.1f64 {
        return;
    }
    app.pitch = clamp(atan2(z - y, length(v0)), -1.5707f64, 1.5707f64);
    app.yaw = atan2(v0.x, v0.y);
    if walk {
        app.focus_length = d;
    } else {
        app.target = q;
        app.eye = y;
        app.distance = d;
    }
    moved();
}

#[repr(C)]
#[derive(Copy, Clone)]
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
                include(
                    &raw mut (*f).bounds,
                    v(
                        (*(&raw mut q as *mut V3).offset(i as isize)).x,
                        (*(&raw mut q as *mut V3).offset(i as isize)).z,
                    ),
                );
                (*f).lo = fmin((*f).lo, (*(&raw mut q as *mut V3).offset(i as isize)).y);
                (*f).hi = fmax((*f).hi, (*(&raw mut q as *mut V3).offset(i as isize)).y);
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn nav_focus() -> bool {
    if app.sel.is_null() {
        return false;
    }
    let mut book: MaterialBook = zeroed::<MaterialBook>();
    let mut f: Focus = Focus {
        book: &raw mut book,
        lo: 10000000000.0f64,
        hi: -10000000000.0f64,
        ..zeroed()
    };
    let mut scene: Scene = Scene {
        lib: app.lib,
        plan: plan(),
        triangle: focus_face as *mut c_void,
        user: &raw mut f as *mut c_void,
        ceilings: true,
        glass: focus_face as *mut c_void,
        book: &raw mut book,
        ..zeroed()
    };
    build_view(&raw mut scene, app.lens);
    free_material_book(&raw mut book);
    if !f.bounds.valid {
        f.bounds = selection_bounds();
        if !f.bounds.valid {
            return false;
        }
        f.lo = num(floor_data(), c"elevation".as_ptr().cast_mut())
            + num(app.sel, c"elevation".as_ptr().cast_mut());
        f.hi = f.lo + number(app.sel, c"height".as_ptr().cast_mut(), 36.0f64);
    }
    let center: V = mul(add(f.bounds.lo, f.bounds.hi), 0.5f64);
    let height: f64 = (f.lo + f.hi) / 2.0f64;
    let diameter: f64 = hypot(dist(f.bounds.lo, f.bounds.hi), f.hi - f.lo);
    let ratio: f64 = if app.height != 0 {
        fmin(1.0f64, (app.width as f64) / (app.height as f64))
    } else {
        1.0f64
    };
    let half: f64 = atan(
        tan((clamp(app.fov, 5.0f64, 150.0f64) * 3.141592653589793f64) / 360.0f64)
            * fmax(0.1f64, ratio),
    );
    let d: f64 = (fmax(6.0f64, diameter / 2.0f64) * 1.1f64) / sin(half);
    if app.view == WALK_VIEW {
        app.target = sub(center, mul(horizontal(), d * cos(app.pitch)));
        app.eye = height + d * sin(app.pitch);
        app.focus_length = d;
    } else {
        app.target = center;
        app.eye = height;
        app.distance = if (orthographic_view() as i32) != 0 {
            fmax(6.0f64, (diameter * 1.12f64) / fmax(0.1f64, ratio))
        } else {
            d
        };
    }
    moved();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn nav_click(x: i32, y: i32) -> bool {
    let mut hit: PaintHit = zeroed::<PaintHit>();
    if app.click_nav == 0 {
        return false;
    }
    let mode: i32 = app.click_nav;
    app.click_nav = 0;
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
pub unsafe extern "C" fn camera_placement(tool: i32) -> bool {
    if app.view == PLAN_VIEW
        || app.view == FRAME_VIEW
        || (walker_view() as i32) != 0
        || !workspace_active().is_null()
    {
        return false;
    }
    return tool == PLACE
        || tool == DOOR
        || tool == WINDOW_TOOL
        || tool == OPENING
        || (tool == SELECT_TOOL && app.variant >= COUNTER_DRAW && app.variant <= SPLASH_DRAW);
}

unsafe extern "C" fn ghost_face(user: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    user;
    rgb;
    glVertex3d(a.x, a.y, a.z);
    glVertex3d(b.x, b.y, b.z);
    glVertex3d(c.x, c.y, c.z);
}

unsafe fn place_marker(hit: PaintHit) {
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
    let old: i32 = app.level;
    app.level = index;
    let mut fits: bool = true;
    let p: *mut Json = plan();
    let l: *mut Json = floor_data();
    let mut o: *mut Json = null_mut::<Json>();
    if app.tool == PLACE
        && !app.item.is_null()
        && get(app.item, c"electrical".as_ptr().cast_mut()).is_null()
        && !(app.variant >= EL_OUTLET && app.variant <= EL_ADD_LIGHT)
    {
        o = placement_preview(pos, &raw mut fits);
    }
    let color: u32 = (if (fits as i32) != 0 {
        drawing_colors(app.prefs).line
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
            app.faces
        } else {
            detect(p, id(l))
        };
        let mut s: Scene = Scene {
            lib: app.lib,
            plan: p,
            triangle: ghost_face as *mut c_void,
            glass: ghost_face as *mut c_void,
            level: l,
            faces: &raw mut f,
            room: -1i32,
            ..zeroed()
        };
        if !get(app.item, c"plant".as_ptr().cast_mut()).is_null() {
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
    app.level = old;
}

#[no_mangle]
pub unsafe extern "C" fn model_place(pixel: V, preview: bool) -> bool {
    let mut hit: PaintHit = zeroed::<PaintHit>();
    if !camera_placement(app.tool)
        || ((preview as i32) != 0 && wglGetCurrentContext().is_null())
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
    let mut index: i32 = app.level;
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
    if index != app.level {
        change_floor(index);
    }
    if app.tool == SELECT_TOOL {
        return custom_counter_draw(pos, pos);
    }
    if app.tool == PLACE {
        if app.item.is_null() {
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
                app.prefs,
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
    let n: V = if (selected(app.picked_owner) as i32) != 0 && length(app.picked_normal) > 0.3f64 {
        unit(app.picked_normal)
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
    let mut walls: bool = (app.sel != (null_mut::<c_void>() as *mut Json));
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
        let perpendicular: V = perp(unit(vec(app.sel)));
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
    app.drag_time = GetTickCount64();
    app.drag_speed = 0.0f64;
    app.drag_nav = if app.mouse_nav != 0 {
        app.mouse_nav
    } else {
        (if app.view == WALK_VIEW {
            NAV_TILT
        } else {
            NAV_ORBIT
        })
    };
    if msg == 519u32
        || (!get(app.lens, c"section".as_ptr().cast_mut()).is_null() && !solar_drag(app.drag_nav))
    {
        app.drag_nav = NAV_PAN;
    } else if msg == 516u32 {
        app.drag_nav = if app.drag_nav == NAV_PAN || app.drag_nav == NAV_TILT {
            NAV_ORBIT
        } else {
            NAV_TILT
        };
    }
    if (orthographic_view() as i32) != 0 && app.drag_nav != NAV_ORBIT && !solar_drag(app.drag_nav) {
        app.drag_nav = NAV_PAN;
    }
}

#[no_mangle]
pub unsafe extern "C" fn nav_drag(drag: i32, diff: V) {
    let h: f64 = fmax(1.0f64, app.height as f64);
    let fov: f64 = (clamp(app.fov, 5.0f64, 150.0f64) * 3.141592653589793f64) / 180.0f64;
    let mode: i32 = if drag == 2 { NAV_PAN } else { app.drag_nav };
    if sun_interact(mode, diff, false) {
        return;
    }
    let now: u64 = GetTickCount64();
    if mode == NAV_PAN {
        let scale: f64 = if (orthographic_view() as i32) != 0 {
            ((app.distance * 1.04f64) / h)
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
        let dt: f64 = fmax(8.0f64, (now - app.drag_time) as f64) * 0.001f64;
        app.drag_speed = 0.5f64 * (app.drag_speed + angle / dt);
    }
    app.drag_time = now;
}

#[no_mangle]
pub unsafe extern "C" fn nav_release() {
    sun_interact(app.drag_nav, v(0.0f64, 0.0f64), true);
    if app.drag_nav == NAV_ORBIT
        && GetTickCount64() - app.drag_time < 60u64
        && fabs(app.drag_speed) > 0.6f64
    {
        nav_spin(app.drag_speed);
    }
    app.drag_nav = 0;
    app.drag_speed = 0.0f64;
}

unsafe fn move_key(cmd: i32, fast: bool) {
    nav_stop();
    let step: f64 = step_size() * ((if (fast as i32) != 0 { 3 } else { 1 }) as f64);
    let angle: f64 = (clamp(
        number(app.lens, c"rotateStep".as_ptr().cast_mut(), 5.0f64),
        0.01f64,
        180.0f64,
    ) * 3.141592653589793f64)
        / 180.0f64;
    if cmd >= NAV_FORWARD && cmd <= NAV_DOWN {
        let f: i32 = ((cmd == NAV_FORWARD) as i32) - ((cmd == NAV_BACK) as i32);
        let r: i32 = ((cmd == NAV_RIGHT) as i32) - ((cmd == NAV_LEFT) as i32);
        let u: i32 = ((cmd == NAV_UP) as i32) - ((cmd == NAV_DOWN) as i32);
        if orthographic_view() {
            let per: f64 = app.distance * 0.104f64;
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
        let mut mode: i32 = app.key_nav;
        if !get(app.lens, c"section".as_ptr().cast_mut()).is_null()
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
                    cmd = if app.view == WALK_VIEW {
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
    let plan_view: bool = app.view == PLAN_VIEW;
    let dc: *mut c_void = (if (plan_view as i32) != 0 {
        CreateCompatibleDC(null_mut::<c_void>())
    } else {
        null_mut::<c_void>()
    });
    if (plan_view as i32) != 0 && dc.is_null() {
        return null_mut::<c_void>();
    }
    let mut bi: tagBITMAPINFO = zeroed::<tagBITMAPINFO>();
    bi.bmiHeader.biSize = (size_of::<tagBITMAPINFOHEADER>() as u32);
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = h;
    bi.bmiHeader.biPlanes = 1u16;
    bi.bmiHeader.biBitCount = 32u16;
    let bytes: usize = (w as usize) * (h as usize) * 4usize;
    bi.bmiHeader.biSizeImage = bytes as u32;
    let mut bits: *mut c_void = null_mut::<c_void>();
    let mut pixels: *mut u8 = null_mut::<u8>();
    let mut bmp: *mut c_void = null_mut::<c_void>();
    if plan_view {
        bmp = CreateDIBSection(
            dc,
            &raw mut bi,
            0u32,
            &raw mut bits,
            null_mut::<c_void>(),
            0u32,
        );
        pixels = bits as *mut u8;
    } else {
        bmp = camera_bitmap(w, h, null_mut::<Json>(), &raw mut pixels, true);
    }
    let mut result: *mut c_void = null_mut::<c_void>();
    if !bmp.is_null() {
        let old: *mut c_void = if !dc.is_null() {
            SelectObject(dc, bmp)
        } else {
            null_mut::<c_void>()
        };
        let ok: bool = dc.is_null() || old != null_mut::<c_void>();
        if (ok as i32) != 0 && (plan_view as i32) != 0 {
            let width: i32 = app.width;
            let height: i32 = app.height;
            app.width = w;
            app.height = h;
            render_plan(dc);
            app.width = width;
            app.height = height;
        }
        if (ok as i32) != 0 && GdiFlush() != 0 {
            result = GlobalAlloc(2u32, size_of::<tagBITMAPINFOHEADER>() + bytes);
            let data: *mut u8 = ((if !result.is_null() {
                GlobalLock(result)
            } else {
                null_mut::<c_void>()
            }) as *mut u8);
            if !data.is_null() {
                memcpy(
                    data as *mut c_void,
                    &raw mut bi.bmiHeader as *mut c_void,
                    size_of::<tagBITMAPINFOHEADER>(),
                );
                memcpy(
                    (data.offset((size_of::<tagBITMAPINFOHEADER>() as isize)) as *mut c_void),
                    pixels as *mut c_void,
                    bytes,
                );
                GlobalUnlock(result);
            } else if !result.is_null() {
                GlobalFree(result);
                result = null_mut::<c_void>();
            }
        }
        if !old.is_null() {
            SelectObject(dc, old);
        }
        DeleteObject(bmp);
    }
    if !dc.is_null() {
        DeleteDC(dc);
    }
    return result;
}

unsafe fn capture_clipboard() -> bool {
    let dib: *mut c_void = capture_dib(app.width, app.height);
    return !dib.is_null() && (native_clipboard(app.main, 8u32, dib) as i32) != 0;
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
        setbool(app.prefs, key, !option(app.prefs, key, cmd == AXES_FLOAT));
        preferences_save();
        update_ui();
        redraw();
        return true;
    }
    // Moving an existing camera needs a new frame, not a rebuild of all
    // toolbars and docked panels. Mode changes still synchronize the full UI.
    if (NAV_FORWARD..=NAV_TURN_RIGHT).contains(&cmd)
        && app.view != PLAN_VIEW
        && !app.lens.is_null()
        && app.spin == 0.0
    {
        move_key(cmd, false);
        status();
        redraw();
        return true;
    }
    if app.view == PLAN_VIEW {
        show_view(ORBIT_VIEW);
    }
    if app.lens.is_null() {
        frame_view();
    }
    if cmd == NAV_SPIN {
        if app.spin != 0.0 {
            nav_stop();
        } else {
            nav_spin(-0.5f64);
        }
    } else {
        nav_stop();
        if (solar_drag(app.mouse_nav) as i32) != 0 && (cmd == NAV_CENTER || cmd == NAV_FOCUS) {
            nav_reset();
        }
        if cmd <= NAV_TILT {
            app.click_nav = 0;
            app.mouse_nav = cmd;
        } else if cmd == NAV_FOCUS || cmd == NAV_CENTER {
            app.click_nav = if app.click_nav == cmd { 0 } else { cmd };
        } else if cmd == NAV_SELECTION {
            if !nav_focus() {
                notice(wide_ptr!("Select a model object first."));
            }
        } else if cmd >= KEY_ORBIT && cmd <= KEY_TILT {
            app.key_nav = cmd;
        } else if cmd == NAV_HIDE || cmd == NAV_SHADOW {
            let opts: *mut Json = render_options(plan(), app.lens);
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
