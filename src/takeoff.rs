use crate::*;
use std::ffi::CStr;
/// # Safety
/// All graph nodes and the active plan must be live and readable. A
/// non-null output buffer must have room for two room indices.
#[no_mangle]
pub unsafe extern "C" fn opening_rooms(
    f: *mut Faces,
    w: *mut Json,
    o: *mut Json,
    sides: *mut i32,
) -> bool {
    let position = read_opening_sides(scene_library(), plan(), f, w, o);
    let exterior = position.exterior_for(PlanRef::from_raw(o));
    if !sides.is_null() {
        sides.cast::<[i32; 2]>().write(position.rooms)
    }
    exterior
}

unsafe fn priced(
    rows: *mut Json,
    category: *mut i8,
    code: *mut i8,
    item: *mut i8,
    unit: *mut i8,
    n: f64,
    price: f64,
) -> *mut Json {
    let r: *mut Json = quantity(rows, category, code, item, unit, n);
    if !r.is_null() {
        setnum(r, c"unitCost".as_ptr().cast_mut(), price);
    }
    return r;
}

fn casing_length(o: PlanRef<'_>, r: PlanRef<'_>, trim: f64, bottom: bool) -> f64 {
    let width: f64 = o.num(c"width") + trim * 2.0f64;
    let h: f64 = o.num(c"height");
    let rise: f64 = r.num(c"rise");
    let base: f64 = if (bottom as i32) != 0 { width } else { 0.0f64 };
    if rise <= 0.0f64 || width <= 0.0f64 {
        return base + 2.0f64 * (h + trim) + width;
    }
    let half: f64 = width * 0.5f64;
    let z: f64 = rise + trim;
    let mut total: f64 = 0.0f64;
    let circular: bool =
        (r.is(c"arch", c"round") as i32) != 0 || (r.is(c"arch", c"segment") as i32) != 0;
    let gothic: bool = (r.is(c"arch", c"gothic") as i32) != 0 && z > half;
    let mut last: V = v(0.0f64, 0.0f64);
    {
        let mut i: i32 = 0;
        while i <= 16 {
            {
                let t: f64 = (i as f64) / 16.0f64;
                let mut a: V = V::default();
                if circular {
                    let radius: f64 = (half * half + z * z) / (2.0f64 * z);
                    let cy: f64 = z - radius;
                    let angle: f64 =
                        3.141592653589793f64 / 2.0f64 + (1.0f64 - t) * atan2(half, -cy);
                    a = v(radius * cos(angle), cy + radius * sin(angle));
                } else if gothic {
                    let cx: f64 = (z * z - half * half) / width;
                    let angle: f64 =
                        3.141592653589793f64 + (atan2(z, -cx) - 3.141592653589793f64) * t;
                    a = v(cx + (cx + half) * cos(angle), (cx + half) * sin(angle));
                } else if (r.is(c"arch", c"tudor") as i32) != 0
                    || (r.is(c"arch", c"gothic") as i32) != 0
                {
                    a = v((-half) * (1.0f64 - t * t), z * t);
                } else {
                    a = v(
                        (-half) * cos(3.141592653589793f64 * t * 0.5f64),
                        z * sin(3.141592653589793f64 * t * 0.5f64),
                    );
                }
                if i != 0 {
                    total += dist(a, last);
                }
                last = a;
            }
            i += 1;
        }
    }
    return base + 2.0f64 * ((h - rise) + total);
}

unsafe fn opening_part(rows: *mut Json, w: *mut Json, o: *mut Json, f: *mut Faces) {
    let position = read_opening_sides(scene_library(), plan(), f, w, o);
    let ext = position.exterior_for(PlanRef::from_raw(o));
    let graph = FaceView::from_raw(f);
    let privacy = position
        .rooms
        .into_iter()
        .filter_map(|i| graph.room(i))
        .any(|r| {
            matches!(
                PlanRef::from_raw(r.tag).text(c"type").to_bytes(),
                b"bath" | b"bedroom"
            )
        });
    let spec: *mut Json = definition(scene_library(), o);
    let details = resolved_opening(
        PlanRef::from_raw(plan()).settings(),
        PlanRef::from_raw(spec),
        PlanRef::from_raw(o),
    );
    let r = details.view().as_ptr().cast_mut();
    let def: *mut Json = get(spec, c"defaults".as_ptr().cast_mut());
    let family: *mut i8 = text(r, c"family".as_ptr().cast_mut());
    let arch: *mut i8 = if num(r, c"rise".as_ptr().cast_mut()) > 0.0f64 {
        text(r, c"arch".as_ptr().cast_mut())
    } else {
        c"".as_ptr().cast_mut()
    };
    let win: bool = (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"window".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !(strcmp(family, c"niche".as_ptr().cast_mut()) == 0);
    let door: bool = is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut());
    let pair: bool = flag(r, c"pair".as_ptr().cast_mut());
    let jamb: bool = strcmp(family, c"cased".as_ptr().cast_mut()) == 0
        || strcmp(family, c"wrapped".as_ptr().cast_mut()) == 0
        || strcmp(family, c"pass-through".as_ptr().cast_mut()) == 0;
    let width: f64 = num(o, c"width".as_ptr().cast_mut());
    let height: f64 = num(o, c"height".as_ptr().cast_mut());
    let factor: f64 = clamp(
        (width * height)
            / fmax(
                1.0f64,
                num(def, c"width".as_ptr().cast_mut()) * num(def, c"height".as_ptr().cast_mut()),
            ),
        0.6f64,
        2.5f64,
    );
    let cost: f64 = num(spec, c"cost".as_ptr().cast_mut())
        * (if (jamb as i32) != 0 {
            1.0f64
        } else {
            ((0.55f64 + 0.45f64 * factor)
                * (if (pair as i32) != 0 && strcmp(family, c"hinged".as_ptr().cast_mut()) == 0 {
                    1.9f64
                } else {
                    1.0f64
                }))
        });
    let mut code: [i8; 256] = [0; 256];
    let mut item: [i8; 384] = [0; 384];
    let mut legacy: [i8; 256] = [0; 256];
    if jamb {
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 256]>(),
            c"dwl-jamb-%s-%.0fx%.0f".as_ptr().cast_mut(),
            family,
            round(width),
            round(height),
        );
    } else {
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 256]>(),
            c"dwl-%s-%.0fx%.0f%s%s".as_ptr().cast_mut(),
            id(spec),
            round(width),
            round(height),
            if (*arch as i32) != 0 {
                c"-".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
            arch,
        );
    }
    snprintf(
        &raw mut item as *mut i8,
        size_of::<[i8; 384]>(),
        c"%s%s %.4g x %.4g in".as_ptr().cast_mut(),
        text(spec, c"label".as_ptr().cast_mut()),
        if (jamb as i32) != 0 {
            c" jamb set".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        width,
        height,
    );
    let line: *mut Json = priced(
        rows,
        if (win as i32) != 0 {
            c"Windows".as_ptr().cast_mut()
        } else {
            (if (door as i32) != 0 {
                c"Doors".as_ptr().cast_mut()
            } else {
                c"Interior Trim".as_ptr().cast_mut()
            })
        },
        &raw mut code as *mut i8,
        &raw mut item as *mut i8,
        c"ea".as_ptr().cast_mut(),
        1.0f64,
        round(cost),
    );
    snprintf(
        &raw mut legacy as *mut i8,
        size_of::<[i8; 256]>(),
        c"%s/%s/%.4gx%.4g".as_ptr().cast_mut(),
        if (win as i32) != 0 {
            c"window".as_ptr().cast_mut()
        } else {
            (if (ext as i32) != 0 {
                c"door-exterior".as_ptr().cast_mut()
            } else {
                c"door-interior".as_ptr().cast_mut()
            })
        },
        if (*text(o, c"style".as_ptr().cast_mut()) as i32) != 0 {
            text(o, c"style".as_ptr().cast_mut())
        } else {
            c"standard".as_ptr().cast_mut()
        },
        width,
        height,
    );
    cost_ref(line, o);
    if !line.is_null() {
        setstr(
            line,
            c"legacyCode".as_ptr().cast_mut(),
            &raw mut legacy as *mut i8,
        );
    }
    if strcmp(family, c"double".as_ptr().cast_mut()) == 0
        || strcmp(family, c"hinged".as_ptr().cast_mut()) == 0
        || strcmp(family, c"entry".as_ptr().cast_mut()) == 0
    {
        if ext {
            priced(
                rows,
                c"Doors".as_ptr().cast_mut(),
                c"dwl-hw-entry".as_ptr().cast_mut(),
                c"Entry handleset with deadbolt".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                1.0f64,
                185.0f64,
            );
        } else if privacy {
            priced(
                rows,
                c"Doors".as_ptr().cast_mut(),
                c"dwl-hw-privacy".as_ptr().cast_mut(),
                c"Privacy lever set".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                1.0f64,
                38.0f64,
            );
        } else {
            priced(
                rows,
                c"Doors".as_ptr().cast_mut(),
                c"dwl-hw-passage".as_ptr().cast_mut(),
                c"Passage lever set".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                1.0f64,
                32.0f64,
            );
        }
        if pair {
            priced(
                rows,
                c"Doors".as_ptr().cast_mut(),
                c"dwl-hw-dummy".as_ptr().cast_mut(),
                c"Dummy lever and flush bolts".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                1.0f64,
                45.0f64,
            );
        }
        priced(
            rows,
            c"Doors".as_ptr().cast_mut(),
            c"dwl-hw-hinge".as_ptr().cast_mut(),
            c"3-1/2 in butt hinge".as_ptr().cast_mut(),
            c"ea".as_ptr().cast_mut(),
            (if (pair as i32) != 0 { 6 } else { 3 }) as f64,
            6.0f64,
        );
    } else {
        #[repr(C)]
        #[derive(Copy, Clone)]
        struct TakeoffRecord93 {
            pub family: *mut i8,
            pub suffix: *mut i8,
            pub name: *mut i8,
            pub cost: i32,
        }
        const KITS: [TakeoffRecord93; 7] = [
            TakeoffRecord93 {
                family: c"pocket".as_ptr().cast_mut(),
                suffix: c"pocket".as_ptr().cast_mut(),
                name: c"Pocket door frame kit and pulls".as_ptr().cast_mut(),
                cost: 120,
            },
            TakeoffRecord93 {
                family: c"bifold".as_ptr().cast_mut(),
                suffix: c"bifold".as_ptr().cast_mut(),
                name: c"Bifold track and pivot hardware".as_ptr().cast_mut(),
                cost: 28,
            },
            TakeoffRecord93 {
                family: c"barn".as_ptr().cast_mut(),
                suffix: c"barn".as_ptr().cast_mut(),
                name: c"Barn door track kit".as_ptr().cast_mut(),
                cost: 165,
            },
            TakeoffRecord93 {
                family: c"bypass".as_ptr().cast_mut(),
                suffix: c"bypass".as_ptr().cast_mut(),
                name: c"Bypass track and pulls".as_ptr().cast_mut(),
                cost: 45,
            },
            TakeoffRecord93 {
                family: c"sliding".as_ptr().cast_mut(),
                suffix: c"patio".as_ptr().cast_mut(),
                name: c"Patio door handle set".as_ptr().cast_mut(),
                cost: 60,
            },
            TakeoffRecord93 {
                family: c"garage".as_ptr().cast_mut(),
                suffix: c"opener".as_ptr().cast_mut(),
                name: c"Garage door opener".as_ptr().cast_mut(),
                cost: 320,
            },
            TakeoffRecord93 {
                family: c"shower".as_ptr().cast_mut(),
                suffix: c"shower".as_ptr().cast_mut(),
                name: c"Shower door hinges and pull".as_ptr().cast_mut(),
                cost: 95,
            },
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[TakeoffRecord93; 7]>() / size_of::<TakeoffRecord93>()) as i32))
            {
                if strcmp(family, KITS[i as usize].family) == 0 {
                    snprintf(
                        &raw mut code as *mut i8,
                        size_of::<[i8; 256]>(),
                        c"dwl-hw-%s".as_ptr().cast_mut(),
                        KITS[i as usize].suffix,
                    );
                    let count0: i32 = if (strcmp(family, c"pocket".as_ptr().cast_mut()) == 0
                        && (pair as i32) != 0)
                        || num(r, c"bifoldPanels".as_ptr().cast_mut()) == 4.0f64
                    {
                        2
                    } else {
                        1
                    };
                    priced(
                        rows,
                        c"Doors".as_ptr().cast_mut(),
                        &raw mut code as *mut i8,
                        KITS[i as usize].name,
                        c"ea".as_ptr().cast_mut(),
                        count0 as f64,
                        KITS[i as usize].cost as f64,
                    );
                }
                i += 1;
            }
        }
    }
    let cs: *mut Json = get(r, c"casing".as_ptr().cast_mut());
    let auto0: bool = is(
        r,
        c"sillTrim".as_ptr().cast_mut(),
        c"auto".as_ptr().cast_mut(),
    );
    let stool: bool = (win as i32) != 0
        && ((auto0 as i32) != 0
            || (is(
                r,
                c"sillTrim".as_ptr().cast_mut(),
                c"stool-apron".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                r,
                c"sillTrim".as_ptr().cast_mut(),
                c"both".as_ptr().cast_mut(),
            ) as i32)
                != 0);
    let outside: bool = (ext as i32) != 0
        && ((auto0 as i32) != 0
            || (is(
                r,
                c"sillTrim".as_ptr().cast_mut(),
                c"exterior".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                r,
                c"sillTrim".as_ptr().cast_mut(),
                c"both".as_ptr().cast_mut(),
            ) as i32)
                != 0);
    let mut inner: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle3: while i < 2 {
            {
                let style: *mut i8 = text(
                    cs,
                    if i != 0 {
                        c"extStyle".as_ptr().cast_mut()
                    } else {
                        c"style".as_ptr().cast_mut()
                    },
                );
                if !option(
                    cs,
                    if i != 0 {
                        c"exterior".as_ptr().cast_mut()
                    } else {
                        c"interior".as_ptr().cast_mut()
                    },
                    true,
                ) || strcmp(style, c"none".as_ptr().cast_mut()) == 0
                    || (if i != 0 {
                        (!ext as i32)
                    } else {
                        ((strcmp(family, c"shower".as_ptr().cast_mut()) == 0) as i32)
                    }) != 0
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let size: f64 = number(
                    cs,
                    if i != 0 {
                        c"extWidth".as_ptr().cast_mut()
                    } else {
                        c"width".as_ptr().cast_mut()
                    },
                    if strcmp(style, c"brickmould".as_ptr().cast_mut()) == 0 {
                        2.0f64
                    } else {
                        3.5f64
                    },
                );
                if i == 0 {
                    inner = size;
                }
                let lf: f64 = (casing_length(
                    PlanRef::from_raw(o),
                    PlanRef::from_raw(r),
                    size,
                    (win as i32) != 0 && !stool,
                ) * ((if i != 0 || (ext as i32) != 0 { 1 } else { 2 }) as f64))
                    / 12.0f64;
                snprintf(
                    &raw mut code as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"dwl-casing-%s-%s-%.6g".as_ptr().cast_mut(),
                    if i != 0 {
                        c"ext".as_ptr().cast_mut()
                    } else {
                        c"int".as_ptr().cast_mut()
                    },
                    style,
                    size,
                );
                snprintf(
                    &raw mut item as *mut i8,
                    size_of::<[i8; 384]>(),
                    c"%s casing, %s %.6g in".as_ptr().cast_mut(),
                    if i != 0 {
                        c"Exterior".as_ptr().cast_mut()
                    } else {
                        c"Interior".as_ptr().cast_mut()
                    },
                    style,
                    size,
                );
                priced(
                    rows,
                    if i != 0 {
                        c"Exterior Trim".as_ptr().cast_mut()
                    } else {
                        c"Interior Trim".as_ptr().cast_mut()
                    },
                    &raw mut code as *mut i8,
                    &raw mut item as *mut i8,
                    c"lf".as_ptr().cast_mut(),
                    round(lf * 10.0f64) / 10.0f64,
                    if i != 0 {
                        (if strcmp(style, c"brickmould".as_ptr().cast_mut()) == 0 {
                            2.4f64
                        } else {
                            3.1f64
                        })
                    } else {
                        (if strcmp(style, c"craftsman".as_ptr().cast_mut()) == 0 {
                            4.2f64
                        } else {
                            (if strcmp(style, c"colonial".as_ptr().cast_mut()) == 0 {
                                2.6f64
                            } else {
                                2.1f64
                            })
                        })
                    },
                );
            }
            i += 1;
        }
    }
    if stool {
        priced(
            rows,
            c"Interior Trim".as_ptr().cast_mut(),
            c"dwl-stool".as_ptr().cast_mut(),
            c"Window stool".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            round((width + 2.0f64 * inner + 1.5f64) / 1.2f64) / 10.0f64,
            4.5f64,
        );
        priced(
            rows,
            c"Interior Trim".as_ptr().cast_mut(),
            c"dwl-apron".as_ptr().cast_mut(),
            c"Window apron".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            round((width + 2.0f64 * inner) / 1.2f64) / 10.0f64,
            2.2f64,
        );
    }
    if (win as i32) != 0 && (outside as i32) != 0 {
        priced(
            rows,
            c"Exterior Trim".as_ptr().cast_mut(),
            c"dwl-ext-sill".as_ptr().cast_mut(),
            c"Exterior window sill".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            round((width + 2.0f64 * num(cs, c"extWidth".as_ptr().cast_mut()) + 2.0f64) / 1.2f64)
                / 10.0f64,
            6.5f64,
        );
    }
    if (door as i32) != 0
        && (outside as i32) != 0
        && !(strcmp(family, c"garage".as_ptr().cast_mut()) == 0)
    {
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 256]>(),
            c"dwl-threshold-%.0f".as_ptr().cast_mut(),
            round(width),
        );
        priced(
            rows,
            c"Exterior Trim".as_ptr().cast_mut(),
            &raw mut code as *mut i8,
            c"Threshold".as_ptr().cast_mut(),
            c"ea".as_ptr().cast_mut(),
            1.0f64,
            38.0f64,
        );
    }
    if strcmp(family, c"pass-through".as_ptr().cast_mut()) == 0 {
        priced(
            rows,
            c"Interior Trim".as_ptr().cast_mut(),
            c"dwl-shelf".as_ptr().cast_mut(),
            c"Pass-through shelf".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            round((width + 2.0f64 * num(cs, c"width".as_ptr().cast_mut()) + 3.0f64) / 1.2f64)
                / 10.0f64,
            9.0f64,
        );
    }
    if strcmp(family, c"bay".as_ptr().cast_mut()) == 0
        || strcmp(family, c"box".as_ptr().cast_mut()) == 0
        || strcmp(family, c"bow".as_ptr().cast_mut()) == 0
    {
        priced(
            rows,
            c"Interior Trim".as_ptr().cast_mut(),
            c"dwl-seat".as_ptr().cast_mut(),
            c"Window seat board".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            round((width + 3.0f64) / 1.2f64) / 10.0f64,
            14.0f64,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn opening_costs(rows: *mut Json, w: *mut Json, o: *mut Json, f: *mut Faces) {
    let parts: *mut Json = opening_parts(o);
    if !parts.is_null() {
        {
            let mut i: i32 = 0;
            while i < count(parts) {
                opening_part(rows, w, at(parts, i), f);
                i += 1;
            }
        }
        drop(parts);
    } else {
        opening_part(rows, w, o, f);
    }
}

#[derive(Clone, Copy)]
struct Outlet {
    pos: V3,
    level: Option<i32>,
    group: usize,
    placed: bool,
}

fn terminal(lib: PlanRef<'_>, level: PlanRef<'_>, item: PlanRef<'_>) -> V3 {
    let point = connection_anchor(lib, item);
    V3 {
        x: point.x,
        y: point.y,
        z: level.num(c"elevation") + item.num(c"elevation") + item.num(c"height") * 0.5,
    }
}

fn panel_point(lib: PlanRef<'_>, plan: PlanRef<'_>) -> V3 {
    for item in plan.field(c"objects").children() {
        if item.is(c"catalogId", c"el-panel") {
            let floor = plan.field(c"levels").find_id(item.text(c"levelId"));
            return terminal(lib, floor, item);
        }
    }
    let floor = first_site_floor(plan);
    let mut bounds = Bounds::default();
    for wall in plan
        .field(c"walls")
        .children()
        .filter(|w| w.is(c"levelId", floor.id()))
    {
        for key in [c"a", c"b"] {
            crate::geometry::grow(&mut bounds, wall.point(key));
        }
    }
    if bounds.valid {
        V3 {
            x: bounds.lo.x,
            y: bounds.lo.y,
            z: floor.num(c"elevation") + 48.,
        }
    } else {
        V3::default()
    }
}

fn cable_run(a: V3, b: V3) -> f64 {
    (a.x - b.x).abs() + (a.y - b.y).abs() + (a.z - b.z).abs() + 24.
}

/// Connect the nearest remaining outlets on the same floor and circuit.
/// The home run to the first outlet is counted separately.
fn cable_chain(panel: V3, points: &mut [Outlet]) -> f64 {
    let mut sum = 0.;
    for i in 0..points.len() {
        if points[i].placed {
            continue;
        }
        let reference = points[i];
        let mut last = panel;
        let mut first = true;
        loop {
            let mut best = f64::INFINITY;
            let mut next = None;
            for outlet in &mut points[i..] {
                if outlet.placed
                    || outlet.level != reference.level
                    || outlet.group != reference.group
                {
                    continue;
                }
                let distance = hypot(outlet.pos.x - last.x, outlet.pos.y - last.y);
                if distance < best {
                    best = distance;
                    next = Some(outlet);
                }
            }
            let Some(next) = next else { break };
            next.placed = true;
            if !first {
                sum += cable_run(last, next.pos);
            }
            last = next.pos;
            first = false;
        }
    }
    sum * 1.2
}

fn connection_cable(lib: PlanRef<'_>, plan: PlanRef<'_>, level: Option<&CStr>, total: &mut f64) {
    let wires = plan.field(c"wires");
    if wires.count() == 0 {
        return;
    }
    for floor in plan
        .field(c"levels")
        .children()
        .filter(|l| level.is_none_or(|id| l.id() == id))
    {
        let mut rooms = None;
        for wire in wires
            .children()
            .filter(|wire| wire.is(c"levelId", floor.id()))
        {
            let pair = wire_endpoints(plan, wire);
            let Some(shape) = WireShape::between(lib, plan, wire, pair) else {
                continue;
            };
            let faces = rooms.get_or_insert_with(|| DetectedFaces::new(plan, floor.id()));
            let mut length = shape.length();
            for item in pair {
                let height = floor.num(c"height");
                let h = faces
                    .room_at(item.xy())
                    .map_or(height, |i| detected_ceiling(plan, faces, i as i32, height));
                length += fmax(0., h - item.num(c"elevation") - item.num(c"height") * 0.5);
            }
            *total += length * 1.2;
        }
    }
}

fn electrical_cost_rows(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: Option<&CStr>,
    mut report: PlanEdit<'_>,
    brick: f64,
    pipe: f64,
) {
    let mut rows = report.field(c"rows");
    for (code, name, length, rate) in [
        (
            c"chimney-masonry",
            c"Masonry chimney with crown and flue liner",
            brick,
            260.,
        ),
        (c"chimney-pipe", c"Stovepipe / class-A chimney", pipe, 85.),
    ] {
        if let Some(mut row) = add_quantity(
            &mut rows,
            c"Fireplaces",
            code,
            name,
            c"lf",
            round(length * 10.) / 10.,
        ) {
            row.set_number(c"unitCost", rate);
        }
    }

    const LIGHT: usize = 0;
    const GENERAL: usize = 1;
    const COUNTER: usize = 2;
    const RANGE: usize = 3;
    const DRYER: usize = 4;
    let mut group = [0usize; 5];
    let mut boxes = [0usize; 4];
    let mut additional = 0usize;
    let mut center = [V3::default(); 3];
    let panel = panel_point(lib, plan);
    let mut cable = [0.; 4];
    let mut points = Vec::new();
    let mut limited = false;
    let labels = labels_for_switches(lib, plan, level);
    let levels = plan.field(c"levels");
    for item in plan.field(c"objects").children() {
        if level.is_some_and(|id| !item.is(c"levelId", id)) || !connectable(lib, item) {
            continue;
        }
        let floor = levels.find_id(item.text(c"levelId"));
        let spec = catalog_definition(lib, item);
        let meta = spec.field(c"electrical");
        if meta.is_null() {
            additional += 1;
            boxes[1] += usize::from(spec.is(c"mount", c"ceiling"));
            continue;
        }
        let pos = terminal(lib, floor, item);
        let code;
        let (key, name, cost) = if meta.is(c"kind", c"switch")
            && meta.text(c"mod").is_empty()
            && meta.id() != c"el-switch-wp"
        {
            match labels.view().text(item.id()).to_bytes() {
                b"S3" => (c"elec-switch-s3", c"3-way switch, 15 A", 6.),
                b"S4" => (c"elec-switch-s4", c"4-way switch, 15 A", 14.),
                _ => (c"elec-switch-s", c"Single-pole switch, 15 A", 3.),
            }
        } else {
            code = bounded_label(&[c"elec-", meta.id()], 191);
            (
                code.as_c_str(),
                meta.text(c"description"),
                meta.num(c"cost"),
            )
        };
        if let Some(mut row) = add_quantity(&mut rows, c"Electrical", key, name, c"ea", 1.) {
            row.set_number(c"unitCost", cost);
            reference_item(&mut row, item);
        }
        for (i, key) in [c"wall", c"ceiling", c"fan"].into_iter().enumerate() {
            boxes[i] += usize::from(meta.is(c"box", key));
        }
        boxes[3] += usize::from(meta.flag(c"plate"));
        let g = if matches!(meta.text(c"kind").to_bytes(), b"light" | b"fan") {
            LIGHT
        } else if meta.is(c"circuit", c"range") {
            RANGE
        } else if meta.is(c"circuit", c"dryer") {
            DRYER
        } else if meta.is(c"kind", c"outlet") && meta.text(c"circuit").is_empty() {
            if meta.id() == c"el-outlet-gfci" && pos.z - floor.num(c"elevation") >= 36. {
                COUNTER
            } else {
                GENERAL
            }
        } else {
            continue;
        };
        group[g] += 1;
        if g == RANGE || g == DRYER {
            cable[if g == RANGE { 2 } else { 3 }] += cable_run(panel, pos) * 1.1;
        } else {
            center[g] = plus(center[g], pos);
            if g != LIGHT {
                if points.len() < 4096 {
                    points.push(Outlet {
                        pos,
                        level: levels.child_index(floor.as_ptr().cast_mut()),
                        group: g,
                        placed: false,
                    });
                } else {
                    limited = true;
                }
            }
        }
    }
    let breakers = [
        (group[LIGHT] + additional).div_ceil(12),
        group[GENERAL].div_ceil(8),
        if group[COUNTER] != 0 {
            2.max(group[COUNTER].div_ceil(6))
        } else {
            0
        },
        group[RANGE],
        group[DRYER],
    ];
    for i in 0..3 {
        if group[i] != 0 {
            cable[usize::from(i != LIGHT)] +=
                breakers[i] as f64 * cable_run(panel, times(center[i], 1. / group[i] as f64));
        }
    }
    cable[1] += cable_chain(panel, &mut points);
    connection_cable(lib, plan, level, &mut cable[0]);
    let circuits = [
        breakers[LIGHT],
        breakers[GENERAL] + breakers[COUNTER],
        breakers[RANGE],
        breakers[DRYER],
    ];
    const STOCK: [(&CStr, &CStr, f64); 12] = [
        (c"elec-box-1g", c"Device box, 1-gang (new work)", 1.2),
        (c"elec-box-ceiling", c"Ceiling box, round", 3.0),
        (c"elec-box-fan", c"Fan-rated ceiling box", 12.0),
        (c"elec-plate-1g", c"Cover plate, 1-gang", 1.5),
        (
            c"elec-nm-14-2",
            c"NM-B cable 14/2 with ground (lighting)",
            0.65,
        ),
        (
            c"elec-nm-12-2",
            c"NM-B cable 12/2 with ground (receptacles)",
            0.95,
        ),
        (c"elec-nm-6-3", c"NM-B cable 6/3 with ground (range)", 4.6),
        (c"elec-nm-10-3", c"NM-B cable 10/3 with ground (dryer)", 1.9),
        (
            c"elec-brk-15",
            c"Breaker 15 A single-pole AFCI (lighting)",
            45.0,
        ),
        (
            c"elec-brk-20",
            c"Breaker 20 A single-pole AFCI/GFCI (receptacles)",
            48.0,
        ),
        (c"elec-brk-50-2p", c"Breaker 50 A 2-pole (range)", 22.0),
        (c"elec-brk-30-2p", c"Breaker 30 A 2-pole (dryer)", 18.0),
    ];
    for (i, (code, label, rate)) in STOCK.into_iter().enumerate() {
        let (unit, quantity) = match i {
            0..=3 => (c"ea", boxes[i] as f64),
            4..=7 => (c"lf", ceil(cable[i - 4] / 12.)),
            _ => (c"ea", circuits[i - 8] as f64),
        };
        if let Some(mut row) = add_quantity(&mut rows, c"Electrical", code, label, unit, quantity) {
            row.set_number(c"unitCost", rate);
            if unit == c"lf" {
                row.set_text(
                    c"notes",
                    c"Drawn connections x 1.2 plus home runs to the panel",
                );
            }
        }
    }
    if limited {
        report.set_flag(c"limited", true);
    }
}

/// # Safety
/// The input plan and catalog are readable. Level is null or terminated.
/// The report is an editable, independent tree.
#[no_mangle]
pub unsafe extern "C" fn electrical_costs(p: *mut Json, level: *mut i8, report: *mut Json) {
    if report.is_null() {
        return;
    }
    let (lib, plan, level) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            (!level.is_null()).then(|| CStr::from_ptr(level)),
        )
    };
    if plan.field(c"objects").count() == 0 {
        return;
    }
    let stacks = drawing_chimneys(lib, lib, plan);
    let (mut brick, mut pipe) = (0., 0.);
    for c in stacks {
        if level.is_some_and(|name| {
            !plan
                .field(c"objects")
                .resolve_child(c.owner)
                .is(c"levelId", name)
        }) {
            continue;
        }
        let amount = (c.top - c.base) / 12.;
        if c.pipe {
            pipe += amount;
        } else {
            brick += amount;
        }
    }
    // SAFETY: only the separate report is written.
    electrical_cost_rows(
        lib,
        plan,
        level,
        unsafe { PlanEdit::from_raw(report) },
        brick,
        pipe,
    );
}

#[test]
fn outlet_traversal_never_connects_distinct_floors_or_circuits() {
    let outlet = |x, level, group| Outlet {
        pos: V3 { x, y: 0., z: 0. },
        level: Some(level),
        group,
        placed: false,
    };
    let mut points = [
        outlet(20., 0, 1),
        outlet(10., 0, 1),
        outlet(35., 1, 1),
        outlet(70., 0, 2),
        outlet(30., 1, 1),
    ];
    let length = cable_chain(V3::default(), &mut points);
    assert_eq!(length, 1.2 * (10. + 24. + 5. + 24.));
    assert!(points.iter().all(|outlet| outlet.placed));
    assert_eq!(cable_chain(V3::default(), &mut []), 0.);
}
