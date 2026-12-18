use crate::*;
/* Pixel colors are kept in display RGB for the Windows bitmap and OpenGL
previews. The path tracer converts the sampled sky to light intensity. */

unsafe fn rgb(c: u32) -> V3 {
    return V3 {
        x: (((c >> 16) & 255u32) as f64) / 255.0f64,
        y: (((c >> 8) & 255u32) as f64) / 255.0f64,
        z: ((c & 255u32) as f64) / 255.0f64,
    };
}

unsafe fn mix(a: V3, b: V3, t: f64) -> V3 {
    return plus(times(a, 1.0f64 - t), times(b, t));
}

unsafe fn sat(x: f64) -> f64 {
    return if x < 0.0f64 {
        0.0f64
    } else {
        (if x > 1.0f64 { 1.0f64 } else { x })
    };
}

unsafe fn pack(c: V3) -> u32 {
    return (((((sat(c.x) * 255.0f64 + 0.5f64) as u32) << 16)
        | (((sat(c.y) * 255.0f64 + 0.5f64) as u32) << 8))
        | ((sat(c.z) * 255.0f64 + 0.5f64) as u32));
}

unsafe fn swap_rgb(x: u32) -> u32 {
    return ((((x >> 16) & 255u32) | (x & 65280u32)) | ((x & 255u32) << 16)) | 4278190080u32;
}

unsafe fn gray(c: V3) -> f64 {
    return dot3(
        c,
        V3 {
            x: 0.2126f64,
            y: 0.7152f64,
            z: 0.0722f64,
        },
    );
}

unsafe fn smooth(mut t: f64) -> f64 {
    t = sat(t);
    return t * t * (3.0f64 - 2.0f64 * t);
}

unsafe fn random_cell(x: i32, y: i32) -> f64 {
    let mut n: u32 = (x as u32) * 521288629u32 + (y as u32) * 88675123u32;
    n = (n ^ (n >> 16)) * 2146121005u32;
    n = (n ^ (n >> 15)) * 2221713035u32;
    return ((n ^ (n >> 16)) as f64) / 4294967295.0f64;
}

unsafe fn noise(x: f64, y: f64) -> f64 {
    let ix: i32 = floor(x) as i32;
    let iy: i32 = floor(y) as i32;
    let u: f64 = smooth(x - (ix as f64));
    let v0: f64 = smooth(y - (iy as f64));
    return (1.0f64 - v0) * ((1.0f64 - u) * random_cell(ix, iy) + u * random_cell(ix + 1, iy))
        + v0 * ((1.0f64 - u) * random_cell(ix, iy + 1) + u * random_cell(ix + 1, iy + 1));
}

#[no_mangle]
pub unsafe extern "C" fn sky_build(
    s: *mut Sky,
    p: *mut Json,
    o: *mut Json,
    cam: *mut Json,
    forward: V3,
    picture: bool,
) {
    (*s) = Sky {
        rotation: num(o, c"backdropRotation".as_ptr().cast_mut()) / 360.0f64,
        clouds: num(o, c"clouds".as_ptr().cast_mut()),
        sphere: flag(o, c"backdropSpherical".as_ptr().cast_mut()),
        ..zeroed()
    };
    let solar: i32 = render_sun(o, p, forward, &raw mut (*s).sun, &raw mut (*s).tint);
    let elevation: f64 = (if solar < 0 {
        (-90i32 as f64)
    } else {
        ((asin(clamp((*s).sun.y, -1i32 as f64, 1.0f64)) * 180.0f64) / 3.141592653589793f64)
    });
    (*s).day = smooth((elevation + 6.0f64) / 14.0f64);
    if !get(cam, c"section".as_ptr().cast_mut()).is_null() && solar >= 0 {
        (*s).day = 1.0f64;
    }
    let north: f64 = num(
        if !get(o, c"_location".as_ptr().cast_mut()).is_null() {
            get(o, c"_location".as_ptr().cast_mut())
        } else {
            settings(p)
        },
        c"northAngle".as_ptr().cast_mut(),
    );
    let mut az: f64 = number(o, c"moonAzimuth".as_ptr().cast_mut(), -1i32 as f64);
    if az < 0.0f64 {
        az =
            ((atan2((*s).sun.x, -(*s).sun.z) * 180.0f64) / 3.141592653589793f64 - north) + 180.0f64;
    }
    (*s).moon = sun_vector(
        v(az, number(o, c"moonElevation".as_ptr().cast_mut(), 38.0f64)),
        north,
    );
    let e: f64 = fmax(-0.5f64, elevation);
    let air: f64 = 1.0f64
        / (sin((e * 3.141592653589793f64) / 180.0f64)
            + 0.50572f64 * pow(e + 6.07995f64, -1.6364f64))
        - 1.0f64;
    let red: f64 = exp((-0.055f64) * air);
    let green: f64 = exp((-0.105f64) * air);
    let blue: f64 = exp((-0.22f64) * air);
    let sun: f64 = 2.6f64
        * smooth((elevation + 1.5f64) / 6.5f64)
        * (0.45f64 + (0.55f64 * (red + green + blue)) / 3.0f64);
    let moon: f64 = 0.14f64 * (1.0f64 - smooth((elevation + 8.0f64) / 5.0f64));
    (*s).night = moon > sun;
    (*s).intensity = if ((*s).night as i32) != 0 { moon } else { sun };
    (*s).key = if ((*s).night as i32) != 0 {
        (*s).moon
    } else {
        (*s).sun
    };
    (*s).casts = (flag(o, c"shadows".as_ptr().cast_mut()) as i32) != 0
        && (*s).key.y > 0.01f64
        && !(*s).night;
    if (*s).night {
        (*s).tint = V3 {
            x: 0.72f64,
            y: 0.78f64,
            z: 0.92f64,
        };
    } else {
        let scale: f64 = fmax(red, fmax(green, blue));
        (*s).tint = V3 {
            x: ((*s).tint.x * red) / scale,
            y: ((*s).tint.y * 0.96f64 * green) / scale,
            z: ((*s).tint.z * 0.9f64 * blue) / scale,
        };
    }
    if solar < 0 {
        (*s).sun = V3 {
            x: 0.0f64,
            y: -1i32 as f64,
            z: 0.0f64,
        };
    }
    let dusk: f64 = smooth(1.0f64 - elevation / 10.0f64);
    let night: f64 = 1.0f64 - smooth((elevation + 10.0f64) / 8.0f64);
    (*s).zenith = mix(
        mix(
            V3 {
                x: 0.53f64,
                y: 0.7f64,
                z: 0.88f64,
            },
            V3 {
                x: 0.29f64,
                y: 0.36f64,
                z: 0.55f64,
            },
            dusk,
        ),
        V3 {
            x: 0.03f64,
            y: 0.045f64,
            z: 0.09f64,
        },
        night,
    );
    (*s).horizon = mix(
        mix(
            V3 {
                x: 0.78f64,
                y: 0.86f64,
                z: 0.93f64,
            },
            V3 {
                x: 0.93f64,
                y: 0.66f64,
                z: 0.45f64,
            },
            dusk * smooth((elevation + 7.0f64) / 6.0f64),
        ),
        V3 {
            x: 0.07f64,
            y: 0.09f64,
            z: 0.15f64,
        },
        night,
    );
    (*s).background = color(
        text(o, c"backgroundColor".as_ptr().cast_mut()),
        pack((*s).horizon),
    );
    (*s).sky = (is(
        o,
        c"backdrop".as_ptr().cast_mut(),
        c"sky".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !is(
            cam,
            c"kind".as_ptr().cast_mut(),
            c"orthographic".as_ptr().cast_mut(),
        );
    if (is(
        cam,
        c"backdrop".as_ptr().cast_mut(),
        c"custom".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            cam,
            c"backdrop".as_ptr().cast_mut(),
            c"plan".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || !get(cam, c"section".as_ptr().cast_mut()).is_null()
    {
        (*s).sky = false;
        (*s).background = if (is(
            cam,
            c"backdrop".as_ptr().cast_mut(),
            c"custom".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            color(text(cam, c"backdropColor".as_ptr().cast_mut()), 16777215u32)
        } else {
            16777215u32
        };
        return;
    }
    if (picture as i32) != 0
        && (is(
            o,
            c"backdrop".as_ptr().cast_mut(),
            c"image".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let asset: *mut Json = find_id(
            get(p, c"renderBackdrops".as_ptr().cast_mut()),
            text(o, c"backdropImage".as_ptr().cast_mut()),
        );
        if !asset.is_null() {
            backdrop_image(s, asset);
        }
    }
}

unsafe fn sky_sample(s: *mut Sky, pixel: u32) -> V3 {
    if !(*s).hdr {
        return rgb(pixel);
    }
    let exponent: i32 = (pixel >> 24) as i32;
    let k: f64 = if exponent != 0 {
        ldexp(1.0f64, exponent - 136)
    } else {
        0.0f64
    };
    return times(
        V3 {
            x: ((pixel >> 16) & 255u32) as f64,
            y: ((pixel >> 8) & 255u32) as f64,
            z: (pixel & 255u32) as f64,
        },
        k,
    );
}

unsafe fn sample_image(s: *mut Sky, mut u: f64, v0: f64) -> V3 {
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, u as f64) <= 0)
        || !(fpclassify(2, 1, -1i32, -2i32, 0, v0 as f64) <= 0))
    {
        return rgb((*s).background);
    }
    if (*s).sphere {
        u -= floor(u);
    }
    let mut x: f64 = if ((*s).sphere as i32) != 0 {
        (u * ((*s).w as f64) - 0.5f64)
    } else {
        (sat(u) * (((*s).w - 1) as f64))
    };
    let y: f64 = sat(v0) * (((*s).h - 1) as f64);
    if x < 0.0f64 {
        x += (*s).w as f64;
    }
    if x >= ((*s).w as f64) {
        x = 0.0f64;
    }
    let a: i32 = x as i32;
    let b: i32 = y as i32;
    let c: i32 = (if a + 1 < (*s).w {
        (a + 1)
    } else {
        (if ((*s).sphere as i32) != 0 { 0 } else { a })
    });
    let d: i32 = if b + 1 < (*s).h { (b + 1) } else { b };
    let p: *mut u32 = (*s).pixels;
    let result: V3 = mix(
        mix(
            sky_sample(s, *p.offset((b * (*s).w + a) as isize)),
            sky_sample(s, *p.offset((b * (*s).w + c) as isize)),
            x - (a as f64),
        ),
        mix(
            sky_sample(s, *p.offset((d * (*s).w + a) as isize)),
            sky_sample(s, *p.offset((d * (*s).w + c) as isize)),
            x - (a as f64),
        ),
        y - (b as f64),
    );
    return if ((*s).hdr as i32) != 0 {
        V3 {
            x: sqrt(result.x),
            y: sqrt(result.y),
            z: sqrt(result.z),
        }
    } else {
        result
    };
}

#[no_mangle]
pub unsafe extern "C" fn sky_color(s: *mut Sky, ray: V3, mut u: f64, mut v0: f64) -> V3 {
    if !(*s).pixels.is_null() {
        if (*s).sphere {
            u = 0.5f64 + atan2(ray.x, -ray.z) / (2.0f64 * 3.141592653589793f64) + (*s).rotation;
            v0 = 0.5f64 - asin(clamp(ray.y, -1i32 as f64, 1.0f64)) / 3.141592653589793f64;
        }
        return sample_image(s, u, v0);
    }
    if !(*s).sky {
        return rgb((*s).background);
    }
    let h: f64 = sqrt(sat(ray.y));
    let facing: f64 = sat(dot3(ray, (*s).sun));
    let moon: f64 = sat(dot3(ray, (*s).moon));
    let mut horizon: V3 = (*s).horizon;
    let top: V3 = (*s).zenith;
    let dusk: f64 = sat(1.0f64 - fabs((*s).sun.y) * 5.0f64);
    horizon = mix(
        horizon,
        V3 {
            x: 1.0f64,
            y: 0.52f64,
            z: 0.24f64,
        },
        dusk * (0.28f64 + 0.65f64 * facing),
    );
    let mut c: V3 = mix(horizon, top, h);
    if ray.y < 0.0f64 {
        c = mix(
            horizon,
            times(
                V3 {
                    x: 0.47f64,
                    y: 0.52f64,
                    z: 0.4f64,
                },
                0.16f64 + 0.84f64 * (*s).day,
            ),
            sat((-ray.y) * 24.0f64),
        );
    } else if (*s).clouds > 0.01f64 {
        let k: f64 = 2.8f64 / (0.11f64 + ray.y);
        let x: f64 = ray.x * k;
        let z: f64 = ray.z * k;
        let cover: f64 = 0.57f64 * noise(x, z)
            + 0.28f64 * noise(x * 2.25f64, z * 2.25f64)
            + 0.15f64 * noise(x * 5.0f64, z * 5.0f64);
        let alpha: f64 =
            smooth(((cover + (*s).clouds * 0.6f64) - 0.77f64) * 6.0f64) * smooth(ray.y * 7.0f64);
        c = mix(
            c,
            times(
                V3 {
                    x: 1.0f64,
                    y: 1.0f64,
                    z: 1.0f64,
                },
                (0.64f64 + 0.36f64 * cover) * (0.14f64 + 0.86f64 * (*s).day),
            ),
            alpha * 0.95f64,
        );
    }
    if facing > 0.88f64 && (*s).sun.y > (-0.08f64) {
        let glow: f64 = pow(facing, 90.0f64) * 0.24f64
            + pow(facing, 1800.0f64) * 0.45f64
            + (if facing > 0.999985f64 { 0.9f64 } else { 0.0f64 });
        c = plus(
            c,
            times(
                V3 {
                    x: 1.0f64,
                    y: 0.85f64,
                    z: 0.59f64,
                },
                glow,
            ),
        );
    }
    if ((*s).night as i32) != 0 && moon > 0.96f64 {
        c = plus(
            c,
            times(
                V3 {
                    x: 0.86f64,
                    y: 0.9f64,
                    z: 1.0f64,
                },
                0.17f64 * pow(moon, 350.0f64) + (if moon > 0.99995f64 { 0.9f64 } else { 0.0f64 }),
            ),
        );
    }
    return c;
}

#[no_mangle]
pub unsafe extern "C" fn film_type(o: *mut Json) -> i32 {
    return if (is(
        o,
        c"toneMapping".as_ptr().cast_mut(),
        c"hable".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        1
    } else {
        (if (is(
            o,
            c"toneMapping".as_ptr().cast_mut(),
            c"agx".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            2
        } else {
            (if (is(
                o,
                c"toneMapping".as_ptr().cast_mut(),
                c"neutral".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                3
            } else {
                0
            })
        })
    };
}

unsafe fn hable(x: f64) -> f64 {
    return (x * (0.15f64 * x + 0.05f64) + 0.004f64) / (x * (0.15f64 * x + 0.5f64) + 0.06f64)
        - 0.02f64 / 0.3f64;
}

#[no_mangle]
pub unsafe extern "C" fn film_curve(mut x: f64, tone: i32) -> f64 {
    x = clamp(x, 0.0f64, 100000.0f64);
    if tone == 1 {
        return sat(hable(x * 2.0f64) / hable(11.2f64));
    }
    if tone == 2 {
        let t: f64 = sat((log2(fmax(x, 1e-10f64)) + 12.47393f64) / 16.5f64);
        let t2: f64 = t * t;
        let t4: f64 = t2 * t2;
        return sat(((((15.5f64 * t4 * t2 - 40.14f64 * t4 * t) + 31.96f64 * t4)
            - 6.868f64 * t2 * t)
            + 0.4298f64 * t2
            + 0.1191f64 * t)
            - 0.00232f64);
    }
    if tone == 3 {
        return if x < 0.76f64 {
            x
        } else {
            (1.0f64 - 0.0576f64 / (x - 0.52f64))
        };
    }
    return sat((x * (2.51f64 * x + 0.03f64)) / (x * (2.43f64 * x + 0.59f64) + 0.14f64));
}

#[repr(C)]
#[derive(Copy, Clone)]
struct MirrorFace {
    pub p: [V3; 3],
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Mirror {
    pub normal: V3,
    pub k: f64,
    pub area: f64,
    pub faces: *mut MirrorFace,
    pub n: i32,
    pub cap: i32,
    pub texture: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct MirrorBook {
    items: [Mirror; 32],
    pub n: i32,
}
#[no_mangle]
pub unsafe extern "C" fn mirror_surface(map: *mut MaterialMap) -> bool {
    return (!map.is_null()
        && (((*map).metal >= 0.9f64 && (*map).rough <= 0.05f64 && (*map).opacity > 0.95f64)
            || (is(
                (*map).def,
                c"type".as_ptr().cast_mut(),
                c"mirror".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                (*map).def,
                c"id".as_ptr().cast_mut(),
                c"mirror".as_ptr().cast_mut(),
            ) as i32)
                != 0));
}

#[no_mangle]
pub unsafe extern "C" fn mirrors_reset() {
    let book: *mut MirrorBook = app.mirrors;
    if book.is_null() {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < (*book).n {
            free(
                (*(&raw mut (*book).items as *mut Mirror).offset(i as isize)).faces as *mut c_void,
            );
            i += 1;
        }
    }
    free(book as *mut c_void);
    app.mirrors = null_mut::<MirrorBook>();
}

#[no_mangle]
pub unsafe extern "C" fn mirror_face(a: V3, b: V3, c: V3) {
    let mut normal: V3 = normal3(
        plus(b, times(a, -1i32 as f64)),
        plus(c, times(a, -1i32 as f64)),
    );
    let area: f64 = sqrt(dot3(normal, normal)) * 0.5f64;
    if area < 0.01f64 {
        return;
    }
    normal = normalized(normal);
    if normal.x < (-0.001f64)
        || (fabs(normal.x) < 0.001f64
            && (normal.y < (-0.001f64) || (fabs(normal.y) < 0.001f64 && normal.z < 0.0f64)))
    {
        normal = times(normal, -1i32 as f64);
    }
    let k: f64 = -dot3(normal, a);
    if app.mirrors.is_null() {
        app.mirrors = (calloc(1usize, size_of::<MirrorBook>()) as *mut MirrorBook);
    }
    let book: *mut MirrorBook = app.mirrors;
    if book.is_null() {
        return;
    }
    let mut m: *mut Mirror = null_mut::<Mirror>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*book).n {
            {
                let candidate: *mut Mirror =
                    (&raw mut (*book).items as *mut Mirror).offset(i as isize);
                if dot3(normal, (*candidate).normal) > 0.99999f64
                    && fabs(k - (*candidate).k) < 0.01f64
                {
                    m = candidate;
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    if m.is_null() {
        if ((*book).n >= ((size_of::<[Mirror; 32]>() / size_of::<Mirror>()) as i32)) {
            return;
        }
        m = (&raw mut (*book).items as *mut Mirror).offset({
            let place = &raw mut (*book).n;
            let old = *place;
            *place += 1;
            old
        } as isize);
        (*m).normal = normal;
        (*m).k = k;
    }
    if (*m).n >= 2048 {
        return;
    }
    if (*m).n == (*m).cap {
        (*m).cap = if (*m).cap != 0 { (2 * (*m).cap) } else { 8 };
        (*m).faces = (resize(
            (*m).faces as *mut c_void,
            (((*m).cap as usize) * size_of::<MirrorFace>()),
        ) as *mut MirrorFace);
    }
    (*(*m).faces.offset({
        let place = &raw mut (*m).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = MirrorFace { p: [a, b, c] };
    (*m).area += area;
}

unsafe fn mirror_coords(p: V3, model: *mut f64, proj: *mut f64, w: i32, h: i32, size: i32) {
    let a: f64 = p.x * (*model.offset(0isize))
        + p.y * (*model.offset(4isize))
        + p.z * (*model.offset(8isize))
        + (*model.offset(12isize));
    let b: f64 = p.x * (*model.offset(1isize))
        + p.y * (*model.offset(5isize))
        + p.z * (*model.offset(9isize))
        + (*model.offset(13isize));
    let c: f64 = p.x * (*model.offset(2isize))
        + p.y * (*model.offset(6isize))
        + p.z * (*model.offset(10isize))
        + (*model.offset(14isize));
    let x: f64 = (*proj.offset(0isize)) * a + (*proj.offset(8isize)) * c + (*proj.offset(12isize));
    let y: f64 = (*proj.offset(5isize)) * b + (*proj.offset(9isize)) * c + (*proj.offset(13isize));
    let z: f64 = (*proj.offset(11isize)) * c + (*proj.offset(15isize));
    glTexCoord4d(
        ((x + z) * 0.5f64 * (w as f64)) / (size as f64),
        ((y + z) * 0.5f64 * (h as f64)) / (size as f64),
        0.0f64,
        z,
    );
    glVertex3d(p.x, p.y, p.z);
}

#[no_mangle]
pub unsafe extern "C" fn draw_reflections(eye: V3) {
    let book: *mut MirrorBook = app.mirrors;
    if book.is_null() || app.list == 0 {
        if app.list != 0 {
            glCallList(app.list);
        }
        return;
    }
    let mut model: [f64; 16] = [0.0; 16];
    let mut proj: [f64; 16] = [0.0; 16];
    glGetDoublev(2982u32, &raw mut model as *mut f64);
    glGetDoublev(2983u32, &raw mut proj as *mut f64);
    let mut vp: [i32; 4] = [0; 4];
    let mut maximum: i32 = 0;
    glGetIntegerv(2978u32, &raw mut vp as *mut i32);
    glGetIntegerv(3379u32, &raw mut maximum);
    let size: i32 = if maximum >= 1024 { 1024 } else { maximum };
    if size <= 0 {
        glCallList(app.list);
        return;
    }
    let scale: f64 = fmin(
        1.0f64,
        (size as f64)
            / fmax(
                *(&raw mut vp as *mut i32).offset(2isize) as f64,
                *(&raw mut vp as *mut i32).offset(3isize) as f64,
            ),
    );
    let w: i32 = fmax(
        1.0f64,
        (*(&raw mut vp as *mut i32).offset(2isize) as f64) * scale,
    ) as i32;
    let h: i32 = fmax(
        1.0f64,
        (*(&raw mut vp as *mut i32).offset(3isize) as f64) * scale,
    ) as i32;
    let mut used: i32 = 0;
    glPushAttrib(1048575u32);
    glViewport(0, 0, w, h);
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*book).n && used < 6 {
            {
                let m: *mut Mirror = (&raw mut (*book).items as *mut Mirror).offset(i as isize);
                if (*m).area < 16.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let side: f64 = dot3((*m).normal, eye) + (*m).k;
                let n: V3 = times(
                    (*m).normal,
                    ((if side < 0.0f64 { (-1i32) } else { 1 }) as f64),
                );
                let a: f64 = n.x;
                let b: f64 = n.y;
                let c: f64 = n.z;
                let k: f64 = ((*m).k * ((if side < 0.0f64 { (-1i32) } else { 1 }) as f64));
                let mut plane: [f64; 4] = [a, b, c, k - 0.025f64];
                let mut matrix: [f64; 16] = [
                    1.0f64 - 2.0f64 * a * a,
                    (-2i32 as f64) * a * b,
                    (-2i32 as f64) * a * c,
                    0.0f64,
                    (-2i32 as f64) * b * a,
                    1.0f64 - 2.0f64 * b * b,
                    (-2i32 as f64) * b * c,
                    0.0f64,
                    (-2i32 as f64) * c * a,
                    (-2i32 as f64) * c * b,
                    1.0f64 - 2.0f64 * c * c,
                    0.0f64,
                    (-2i32 as f64) * k * a,
                    (-2i32 as f64) * k * b,
                    (-2i32 as f64) * k * c,
                    1.0f64,
                ];
                glGenTextures(1, &raw mut (*m).texture);
                if (*m).texture == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                glBindTexture(3553u32, (*m).texture);
                glTexParameteri(3553u32, 10241u32, 9729);
                glTexParameteri(3553u32, 10240u32, 9729);
                glTexImage2D(
                    3553u32,
                    0,
                    6407,
                    size,
                    size,
                    0,
                    6407u32,
                    5121u32,
                    null_mut::<c_void>(),
                );
                glPushMatrix();
                glMultMatrixd(&raw mut matrix as *mut f64);
                glClipPlane(12288u32, &raw mut plane as *mut f64);
                glEnable(12288u32);
                glClear((16384 | 256) as u32);
                glCallList(app.list);
                glDisable(12288u32);
                glPopMatrix();
                glCopyTexSubImage2D(3553u32, 0, 0, 0, 0, 0, w, h);
                used += 1;
            }
            i += 1;
        }
    }
    glPopAttrib();
    glClear((16384 | 256) as u32);
    glCallList(app.list);
    glPushAttrib(1048575u32);
    glEnable(3553u32);
    glDisable(2896u32);
    glDisable(3042u32);
    glColor3ub(232u8, 231u8, 228u8);
    glDepthFunc(515u32);
    glEnable(32823u32);
    glPolygonOffset(-1i32 as f32, -1i32 as f32);
    {
        let mut i: i32 = 0;
        'cycle2: while i < (*book).n {
            {
                let m: *mut Mirror = (&raw mut (*book).items as *mut Mirror).offset(i as isize);
                if (*m).texture == 0 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                glBindTexture(3553u32, (*m).texture);
                glBegin(4u32);
                {
                    let mut j: i32 = 0;
                    while j < (*m).n {
                        {
                            let mut k: i32 = 0;
                            while k < 3 {
                                mirror_coords(
                                    *(&raw mut (*(*m).faces.offset(j as isize)).p as *mut V3)
                                        .offset(k as isize),
                                    &raw mut model as *mut f64,
                                    &raw mut proj as *mut f64,
                                    w,
                                    h,
                                    size,
                                );
                                k += 1;
                            }
                        }
                        j += 1;
                    }
                }
                glEnd();
                glDeleteTextures(1, &raw mut (*m).texture);
                (*m).texture = 0u32;
            }
            i += 1;
        }
    }
    glPopAttrib();
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Effects {
    pub width: i32,
    pub height: i32,
    pub mode: i32,
    pub pass: i32,
    pub radius: i32,
    pub tone: i32,
    pub proj: [f64; 16],
    pub model: [f64; 16],
    pub pixels: *mut u32,
    pub dest: *mut u32,
    pub depth: *mut f32,
    pub sky: *mut Sky,
    pub shade: *mut SunMap,
    pub shadow: f64,
    pub ao: f64,
    pub bloom: f64,
    pub focus: f64,
    pub aperture: f64,
    pub cue: f64,
    pub start: f64,
    pub end: f64,
    pub edge: f64,
    pub paper: f64,
    pub bleed: f64,
    pub light_mix: f64,
    pub dark_mix: f64,
    pub tone_balance: f64,
    pub desat: f64,
    pub overrun: f64,
    pub amplitude: f64,
    pub frequency: f64,
    pub depth_color: V3,
    pub light: V3,
    pub dark: V3,
    pub ink: V3,
    pub ortho: bool,
    pub hand: bool,
    pub denoise: bool,
    pub depth_cue: bool,
    pub contrast: bool,
    pub brightness: f64,
    pub cosine: f64,
    pub sine: f64,
    pub saturation: f64,
    pub exposure: f64,
    pub next: i32,
    pub table: [u8; 256],
}
static mut sun_cache: SunMap = unsafe { zeroed::<SunMap>() };
static mut cached_sun: V3 = unsafe { zeroed::<V3>() };
static mut cached_context: *mut c_void = unsafe { null_mut::<c_void>() };
#[no_mangle]
pub unsafe extern "C" fn effects_reset() {
    sun_map_drop(&raw mut sun_cache);
    cached_context = null_mut::<c_void>();
}

unsafe fn world_axis(m: *mut f64, x: f64, y: f64, z: f64) -> V3 {
    return V3 {
        x: (*m.offset(0isize)) * x + (*m.offset(1isize)) * y + (*m.offset(2isize)) * z,
        y: (*m.offset(4isize)) * x + (*m.offset(5isize)) * y + (*m.offset(6isize)) * z,
        z: (*m.offset(8isize)) * x + (*m.offset(9isize)) * y + (*m.offset(10isize)) * z,
    };
}

unsafe fn pixel_world(f: *mut Effects, y: i32) {
    let p: *mut f64 = &raw mut (*f).proj as *mut f64;
    let m: *mut f64 = &raw mut (*f).model as *mut f64;
    let v0: f64 = (((2 * y) as f64) + 1.0f64) / ((*f).height as f64) - 1.0f64;
    {
        let mut x: i32 = 0;
        'cycle1: while x < (*f).width {
            {
                let i: i32 = y * (*f).width + x;
                let depth: f64 = *(*f).depth.offset(i as isize) as f64;
                let u: f64 = (((2 * x) as f64) + 1.0f64) / ((*f).width as f64) - 1.0f64;
                if depth >= 1.0f64 {
                    let ray: V3 = normalized(world_axis(
                        m,
                        (u + (*p.offset(8isize))) / (*p.offset(0isize)),
                        (v0 + (*p.offset(9isize))) / (*p.offset(5isize)),
                        -1i32 as f64,
                    ));
                    let mut color0: V3 =
                        if (*f).mode == LINE_MODE || (*f).mode == R_HAND || (*f).mode == R_TECH {
                            V3 {
                                x: 1.0f64,
                                y: 1.0f64,
                                z: 1.0f64,
                            }
                        } else {
                            sky_color((*f).sky, ray, 0.5f64 + 0.5f64 * u, 0.5f64 - 0.5f64 * v0)
                        };
                    if (*f).mode == R_GLASS {
                        color0 = rgb(15988474u32);
                    }
                    (*(*f).pixels.offset(i as isize)) = pack(color0);
                    (*(*f).depth.offset(i as isize)) = 9.99999995E+11f32;
                    {
                        x += 1;
                        continue 'cycle1;
                    }
                }
                let d: f64 = depth * 2.0f64 - 1.0f64;
                let z: f64 = ((*p.offset(14isize)) - d * (*p.offset(15isize)))
                    / (d * (*p.offset(11isize)) - (*p.offset(10isize)));
                let w: f64 = (*p.offset(11isize)) * z + (*p.offset(15isize));
                let a: f64 =
                    (u * w - (*p.offset(8isize)) * z - (*p.offset(12isize))) / (*p.offset(0isize));
                let b: f64 =
                    (v0 * w - (*p.offset(9isize)) * z - (*p.offset(13isize))) / (*p.offset(5isize));
                let surface: V3 = world_axis(
                    m,
                    a - (*m.offset(12isize)),
                    b - (*m.offset(13isize)),
                    z - (*m.offset(14isize)),
                );
                let distance: f64 = -z;
                (*(*f).depth.offset(i as isize)) = distance as f32;
                let packed = swap_rgb(*(*f).pixels.add(i as usize));
                if !(*f).depth_cue && ((*f).shade.is_null() || (*f).shadow <= 0.0) {
                    *(*f).pixels.add(i as usize) = packed;
                    x += 1;
                    continue;
                }
                let mut c: V3 = rgb(packed);
                let mut visibility: f64 = 1.0f64;
                if !(*f).shade.is_null() && (*f).shadow > 0.0f64 {
                    visibility =
                        1.0f64 - (*f).shadow * (1.0f64 - sun_visibility((*f).shade, surface));
                    if (*f).mode != LINE_MODE && (*f).mode != R_TECH {
                        c = times(c, visibility);
                    }
                }
                if (*f).depth_cue {
                    let t: f64 =
                        sat((distance - (*f).start) / fmax(0.001f64, (*f).end - (*f).start));
                    c = mix(c, (*f).depth_color, t * (*f).cue);
                }
                (*(*f).pixels.offset(i as isize)) =
                    (pack(c) | (((sat(visibility) * 255.0f64 + 0.5f64) as u32) << 24));
            }
            x += 1;
        }
    }
}

unsafe fn offset_at(f: *mut Effects, mut x: i32, mut y: i32) -> i32 {
    if x < 0 {
        x = 0;
    }
    if y < 0 {
        y = 0;
    }
    if x >= (*f).width {
        x = (*f).width - 1;
    }
    if y >= (*f).height {
        y = (*f).height - 1;
    }
    return y * (*f).width + x;
}

unsafe fn border_weight(f: *mut Effects, x: i32, y: i32, r: i32) -> f64 {
    let i: i32 = offset_at(f, x, y);
    let d: f64 = *(*f).depth.offset(i as isize) as f64;
    let value: f64 = gray(rgb(*(*f).pixels.offset(i as isize)));
    let mut j: [i32; 4] = [
        offset_at(f, x - r, y),
        offset_at(f, x + r, y),
        offset_at(f, x, y - r),
        offset_at(f, x, y + r),
    ];
    let mut edge: f64 = 0.0f64;
    {
        let mut k: i32 = 0;
        while (k + 1 < ((size_of::<[i32; 4]>() / size_of::<i32>()) as i32)) {
            {
                let a: f64 = *(*f)
                    .depth
                    .offset(*(&raw mut j as *mut i32).offset(k as isize) as isize)
                    as f64;
                let b: f64 = *(*f)
                    .depth
                    .offset(*(&raw mut j as *mut i32).offset((k + 1) as isize) as isize)
                    as f64;
                let diff: f64 = fabs((a + b) - 2.0f64 * d);
                if diff > fmax(0.2f64, fabs(d) * 0.003f64) * (r as f64) {
                    return 1.0f64;
                }
                let v0: f64 = gray(rgb(*(*f)
                    .pixels
                    .offset(*(&raw mut j as *mut i32).offset(k as isize) as isize)));
                let v1: f64 = gray(rgb(*(*f)
                    .pixels
                    .offset(*(&raw mut j as *mut i32).offset((k + 1) as isize) as isize)));
                edge = fmax(
                    edge,
                    sat((fabs((v0 + v1) - 2.0f64 * value) - 0.045f64) * 3.0f64),
                );
            }
            k += 2;
        }
    }
    return edge;
}

unsafe fn edge_ink(f: *mut Effects, x: i32, y: i32) -> f64 {
    let r: i32 = (*f).radius;
    let t: f64 = border_weight(f, x, y, r);
    if !(*f).hand {
        return t;
    }
    let fx: f64 = (x as f64) * (*f).frequency * 0.048f64;
    let fy: f64 = (y as f64) * (*f).frequency * 0.048f64;
    let dx: i32 =
        round((*f).amplitude * (2.0f64 * noise(fx + 23.0f64, fy + 80.0f64) - 1.0f64)) as i32;
    let dy: i32 =
        round((*f).amplitude * (2.0f64 * noise(fx + 113.0f64, fy + 55.0f64) - 1.0f64)) as i32;
    let mut ink: f64 = border_weight(f, x + dx, y + dy, r);
    if (*f).overrun > 0.0f64 && ink < 1.0f64 {
        let len: i32 = round((*f).overrun * random_cell(x / 7, y / 7)) as i32;
        let h: f64 = border_weight(f, x + dx + len, y + dy, r);
        let v0: f64 = border_weight(f, x + dx, y + dy + len, r);
        ink = fmax(ink, 0.5f64 * fmax(h, v0));
    }
    return sat(ink + 0.22f64 * t) * (0.76f64 + 0.24f64 * random_cell(x, y));
}

unsafe fn occlusion(f: *mut Effects, x: i32, y: i32) -> f64 {
    let i: i32 = y * (*f).width + x;
    let z: f64 = *(*f).depth.offset(i as isize) as f64;
    let mut amount: f64 = 0.0f64;
    if z > 10000000000.0f64 {
        return 0.0f64;
    }
    let unit0: f64 = if ((*f).ortho as i32) != 0 {
        1.0f64
    } else {
        fmax(0.001f64, z)
    };
    let scale: f64 = (4.0f64 * unit0)
        / (((*f).height as f64) * (*(&raw mut (*f).proj as *mut f64).offset(5isize)));
    static mut delta: [[i32; 2]; 8] = unsafe {
        [
            [1, 0],
            [0, 1],
            [1, 1],
            [-1i32, 1],
            [3, 1],
            [-1i32, 3],
            [3, -2i32],
            [2, 3],
        ]
    };
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[[i32; 2]; 8]>() / size_of::<[i32; 2]>()) as i32)) {
            {
                let u: i32 = (*((&raw mut delta as *mut [i32; 2]).offset(j as isize) as *mut i32)
                    .offset(0isize))
                    * 2;
                let v0: i32 = (*((&raw mut delta as *mut [i32; 2]).offset(j as isize) as *mut i32)
                    .offset(1isize))
                    * 2;
                let a: f64 = z - (*(*f).depth.offset(offset_at(f, x + u, y + v0) as isize) as f64);
                let b: f64 = z - (*(*f).depth.offset(offset_at(f, x - u, y - v0) as isize) as f64);
                let r: f64 = scale * sqrt((u * u + v0 * v0) as f64);
                if a > r * 0.03f64 && a < 36.0f64 {
                    amount += sat(a / r) * (1.0f64 - a / 36.0f64);
                }
                if b > r * 0.03f64 && b < 36.0f64 {
                    amount += sat(b / r) * (1.0f64 - b / 36.0f64);
                }
            }
            j += 1;
        }
    }
    return sat((((*f).ao * amount)
        / (((size_of::<[[i32; 2]; 8]>() / size_of::<[i32; 2]>()) as i32) as f64)));
}

unsafe fn squared(c: V3) -> V3 {
    return V3 {
        x: c.x * c.x,
        y: c.y * c.y,
        z: c.z * c.z,
    };
}

/* Reconstruct the visible face normal from the depth buffer. At a silhouette
use the nearer depth difference to avoid tinting one object with another. */

unsafe fn slope_at(f: *mut Effects, i: i32, lo: i32, hi: i32) -> f64 {
    let a: f64 = ((*(*f).depth.offset(i as isize)) - (*(*f).depth.offset(lo as isize))) as f64;
    let b: f64 = ((*(*f).depth.offset(hi as isize)) - (*(*f).depth.offset(i as isize))) as f64;
    let delta: f64 = if fabs(a) < fabs(b) { a } else { b };
    return (if (fabs(delta) < fmax(0.5f64, fabs(*(*f).depth.offset(i as isize) as f64) * 0.1f64)) {
        delta
    } else {
        0.0f64
    });
}

unsafe fn illustrate(f: *mut Effects, mut base: V3, x: i32, y: i32) -> V3 {
    let i: i32 = y * (*f).width + x;
    let u: f64 = ((((2 * x) as f64) + 1.0f64) / ((*f).width as f64) - 1.0f64)
        / (*(&raw mut (*f).proj as *mut f64).offset(0isize));
    let v0: f64 = ((((2 * y) as f64) + 1.0f64) / ((*f).height as f64) - 1.0f64)
        / (*(&raw mut (*f).proj as *mut f64).offset(5isize));
    let z: f64 = if ((*f).ortho as i32) != 0 {
        1.0f64
    } else {
        fmax(0.001f64, *(*f).depth.offset(i as isize) as f64)
    };
    let nx: f64 = (slope_at(f, i, offset_at(f, x - 1, y), offset_at(f, x + 1, y))
        * ((*f).width as f64)
        * (*(&raw mut (*f).proj as *mut f64).offset(0isize)))
        / (2.0f64 * z);
    let ny: f64 = (slope_at(f, i, offset_at(f, x, y - 1), offset_at(f, x, y + 1))
        * ((*f).height as f64)
        * (*(&raw mut (*f).proj as *mut f64).offset(5isize)))
        / (2.0f64 * z);
    let n: V3 = normalized(world_axis(
        &raw mut (*f).model as *mut f64,
        nx,
        ny,
        if ((*f).ortho as i32) != 0 {
            1.0f64
        } else {
            (1.0f64 + u * nx + v0 * ny)
        },
    ));
    let shadow: f64 = (((*(*f).pixels.offset(i as isize)) >> 24) as f64) / 255.0f64;
    base = squared(base);
    if (*f).mode == LINE_MODE {
        let k: f64 = if ((*f).contrast as i32) != 0 {
            (0.83f64
                + 0.17f64
                    * dot3(
                        n,
                        V3 {
                            x: -0.4203f64,
                            y: 0.7806f64,
                            z: 0.4604f64,
                        },
                    ))
        } else {
            1.0f64
        };
        base = times(base, k * shadow);
    } else {
        let light: V3 = (*(*f).sky).key;
        let cos0: f64 = dot3(n, light);
        let t: f64 = sat(0.5f64 + 0.5f64 * cos0) * shadow;
        base = mix(
            base,
            V3 {
                x: 1.0f64,
                y: 1.0f64,
                z: 1.0f64,
            },
            0.3f64,
        );
        let warm: V3 = mix(base, squared((*f).light), (*f).light_mix);
        let cool: V3 = mix(times(base, 0.78f64), squared((*f).dark), (*f).dark_mix);
        let r: V3 = plus(times(n, 2.0f64 * cos0), times(light, -1i32 as f64));
        let eye: V3 = normalized(world_axis(
            &raw mut (*f).model as *mut f64,
            if ((*f).ortho as i32) != 0 {
                0.0f64
            } else {
                (-u)
            },
            if ((*f).ortho as i32) != 0 {
                0.0f64
            } else {
                (-v0)
            },
            1.0f64,
        ));
        let spec: f64 = 0.35f64 * pow(sat(dot3(r, eye)), 28.0f64) * shadow;
        base = plus(
            times(mix(cool, warm, t), 0.84f64 + 0.2f64 * t),
            V3 {
                x: spec,
                y: spec,
                z: spec,
            },
        );
    }
    return V3 {
        x: sqrt(sat(base.x)),
        y: sqrt(sat(base.y)),
        z: sqrt(sat(base.z)),
    };
}

unsafe fn filter_pixel(f: *mut Effects, x: i32, y: i32) -> V3 {
    let i: i32 = y * (*f).width + x;
    let mut c: V3 = rgb(*(*f).pixels.offset(i as isize));
    let z: f64 = *(*f).depth.offset(i as isize) as f64;
    let mut radius: f64 = (*f).bleed;
    if (*f).aperture > 0.0f64 && z > 0.01f64 {
        radius = fmax(
            radius,
            fmin(16.0f64, (*f).aperture * fabs(1.0f64 - (*f).focus / z)),
        );
    }
    if radius > 0.1f64 || (*f).bloom > 0.001f64 || ((*f).denoise as i32) != 0 {
        static mut sample: [[f64; 2]; 12] = unsafe {
            [
                [0.35f64, 0.31f64],
                [-0.42f64, 0.32f64],
                [0.31f64, -0.4f64],
                [-0.27f64, -0.29f64],
                [0.79f64, 0.05f64],
                [0.34f64, 0.73f64],
                [-0.83f64, -0.14f64],
                [-0.12f64, -0.77f64],
                [-0.52f64, 0.73f64],
                [0.74f64, -0.53f64],
                [-0.75f64, -0.62f64],
                [0.15f64, 0.98f64],
            ]
        };
        let mut total: f64 = 1.0f64;
        let mut merged: V3 = c;
        let mut bloom: V3 = zeroed::<V3>();
        {
            let mut k: i32 = 0;
            'cycle1: while (k < ((size_of::<[[f64; 2]; 12]>() / size_of::<[f64; 2]>()) as i32)) {
                {
                    let u: f64 = *((&raw mut sample as *mut [f64; 2]).offset(k as isize)
                        as *mut f64)
                        .offset(0isize);
                    let v0: f64 = *((&raw mut sample as *mut [f64; 2]).offset(k as isize)
                        as *mut f64)
                        .offset(1isize);
                    if radius > 0.1f64 || ((*f).denoise as i32) != 0 {
                        let extent: f64 = fmax(
                            if ((*f).denoise as i32) != 0 {
                                1.65f64
                            } else {
                                1.0f64
                            },
                            radius * 1.5f64,
                        );
                        let j: i32 = offset_at(
                            f,
                            x + (round(u * extent) as i32),
                            y + (round(v0 * extent) as i32),
                        );
                        let other: V3 = rgb(*(*f).pixels.offset(j as isize));
                        let delta: f64 = fabs((*(*f).depth.offset(j as isize) as f64) - z);
                        if ((*f).denoise as i32) != 0 && delta > fmax(0.15f64, 0.01f64 * fabs(z)) {
                            {
                                k += 1;
                                continue 'cycle1;
                            }
                        }
                        let w: f64 = if ((*f).denoise as i32) != 0 {
                            (1.0f64 / (1.0f64 + 30.0f64 * fabs(gray(c) - gray(other))))
                        } else {
                            sat(radius)
                        };
                        merged = plus(merged, times(other, w));
                        total += w;
                    }
                    if (*f).bloom > 0.0f64 {
                        let j: i32 = offset_at(
                            f,
                            x + (round(u * 11.0f64) as i32),
                            y + (round(v0 * 11.0f64) as i32),
                        );
                        let other: V3 = rgb(*(*f).pixels.offset(j as isize));
                        bloom = plus(bloom, times(other, sat((gray(other) - 0.73f64) * 3.7f64)));
                    }
                }
                k += 1;
            }
        }
        c = plus(
            times(merged, 1.0f64 / total),
            times(
                bloom,
                ((*f).bloom
                    / (((size_of::<[[f64; 2]; 12]>() / size_of::<[f64; 2]>()) as i32) as f64)),
            ),
        );
    }
    if (*f).ao > 0.0f64 {
        c = times(c, 1.0f64 - 0.65f64 * occlusion(f, x, y));
    }
    let mut value: f64 = gray(c);
    if (*f).mode == R_HAND {
        c = if z < 10000000000.0f64 {
            rgb(16645110u32)
        } else {
            rgb(16513265u32)
        };
    } else if ((*f).mode == R_TECH || (*f).mode == LINE_MODE) && z < 10000000000.0f64 {
        c = illustrate(f, c, x, y);
    } else if (*f).mode == R_DUO {
        let t: f64 = sat(value + (0.5f64 - (*f).tone_balance) * 1.5f64);
        c = mix(c, mix((*f).dark, (*f).light, t), (*f).desat);
    } else if (*f).mode == R_WATER {
        let wet: f64 = noise((x as f64) * 0.052f64, (y as f64) * 0.052f64) * 0.11f64 - 0.05f64;
        c = mix(
            c,
            V3 {
                x: 1.0f64,
                y: 0.99f64,
                z: 0.97f64,
            },
            sat(0.18f64 + wet),
        );
        let grain: f64 = (random_cell(x, y) - 0.5f64) * 0.09f64 * (*f).paper;
        c = plus(
            c,
            V3 {
                x: grain,
                y: grain,
                z: grain,
            },
        );
    }
    if (*f).edge > 0.0f64 {
        c = mix(c, (*f).ink, sat(edge_ink(f, x, y) * (*f).edge));
    }
    if (*f).saturation != 1.0f64 || (*f).sine != 0.0f64 || (*f).cosine != 1.0f64 {
        value = gray(c);
        let u: f64 = (c.z - value) * 0.565f64;
        let v0: f64 = (c.x - value) * 0.713f64;
        let u0: f64 = (u * (*f).cosine - v0 * (*f).sine) * (*f).saturation;
        let v1: f64 = (v0 * (*f).cosine + u * (*f).sine) * (*f).saturation;
        c = V3 {
            x: value + 1.403f64 * v1,
            y: value - 0.344f64 * u0 - 0.714f64 * v1,
            z: value + 1.77f64 * u0,
        };
    }
    return c;
}

// Each job owns a disjoint set of rows. All workers finish a pass before
// the next pass reads adjacent pixels or releases the frame's buffers.
extern "system" {
    fn CreateThreadpoolWork(
        callback: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void),
        context: *mut c_void,
        environment: *mut c_void,
    ) -> *mut c_void;
    fn SubmitThreadpoolWork(work: *mut c_void);
    fn WaitForThreadpoolWorkCallbacks(work: *mut c_void, cancel_pending: i32);
    fn CloseThreadpoolWork(work: *mut c_void);
}

unsafe extern "system" fn thread_rows(_: *mut c_void, context: *mut c_void, _: *mut c_void) {
    apply_rows(context.cast());
}

unsafe fn apply_rows(f: *mut Effects) {
    use core::sync::atomic::{AtomicI32, Ordering};
    let next = AtomicI32::from_ptr(&raw mut (*f).next);
    let width = (*f).width;
    let height = (*f).height;
    let table = &(*f).table;
    loop {
        let first = next.fetch_add(4, Ordering::Relaxed);
        if first >= height {
            return;
        }
        for y in first..(first + 4).min(height) {
            if (*f).pass == 0 {
                pixel_world(f, y);
                continue;
            }
            let row = (y * width) as usize;
            for x in 0..width {
                let i = row + x as usize;
                let value = if (*f).dest == (*f).pixels {
                    *(*f).pixels.add(i)
                } else {
                    pack(filter_pixel(f, x, y))
                };
                let [b, g, r, _] = value.to_le_bytes();
                *(*f).dest.add(i) = u32::from_le_bytes([
                    table[r as usize],
                    table[g as usize],
                    table[b as usize],
                    255,
                ]);
            }
        }
    }
}

unsafe fn effect_pass(f: *mut Effects, pass: i32) {
    (*f).pass = pass;
    (*f).next = 0;
    let cores = GetActiveProcessorCount(u16::MAX).clamp(1, 8);
    let workers = (cores - 1).min((((*f).height * (*f).width - 1) as u32) / 90000);
    let work = if workers == 0 {
        null_mut()
    } else {
        CreateThreadpoolWork(thread_rows, f.cast(), null_mut())
    };
    if !work.is_null() {
        for _ in 0..workers {
            SubmitThreadpoolWork(work);
        }
    }
    apply_rows(f);
    if !work.is_null() {
        WaitForThreadpoolWorkCallbacks(work, 0);
        CloseThreadpoolWork(work);
    }
}

// The ordinary shaded pass only applies a per-channel tone curve. Reuse the
// color buffer in that case. Spatial and artistic filters need the original.
fn tone_curve_only(f: &Effects) -> bool {
    !matches!(f.mode, R_HAND | R_TECH | LINE_MODE | R_DUO | R_WATER)
        && f.aperture == 0.0
        && f.bleed == 0.0
        && f.bloom == 0.0
        && !f.denoise
        && f.ao == 0.0
        && f.edge == 0.0
        && f.saturation == 1.0
        && f.sine == 0.0
        && f.cosine == 1.0
}

#[no_mangle]
pub unsafe extern "C" fn show_pixels(pixels: *mut u32, width: i32, height: i32, sx: f64, sy: f64) {
    glPushAttrib(1048575u32);
    glDisable(2929u32);
    glDisable(2896u32);
    glDisable(3042u32);
    glDisable(3008u32);
    glDisable(3553u32);
    glMatrixMode(5889u32);
    glPushMatrix();
    glLoadIdentity();
    glMatrixMode(5888u32);
    glPushMatrix();
    glLoadIdentity();
    glRasterPos2d(
        -1i32 as f64,
        ((if sy < 0.0f64 { 1 } else { (-1i32) }) as f64),
    );
    glPixelZoom(sx as f32, sy as f32);
    glDrawPixels(width, height, 6408u32, 5121u32, pixels as *mut c_void);
    glPopMatrix();
    glMatrixMode(5889u32);
    glPopMatrix();
    glMatrixMode(5888u32);
    glPopAttrib();
}

#[no_mangle]
pub unsafe extern "C" fn render_effects(
    o: *mut Json,
    camera: *mut Json,
    sky: *mut Sky,
    rebuilt: bool,
) {
    let mut f: Effects = Effects {
        width: app.width,
        height: app.height,
        mode: app.mode,
        sky: sky,
        ortho: orthographic_view(),
        ..zeroed()
    };
    if (f.width <= 0
        || f.height <= 0
        || (f.width as usize) * (f.height as usize)
            > ((if (app.image_output as i32) != 0 {
                (8192u32 * 8192u32)
            } else {
                16777216u32
            }) as usize))
    {
        return;
    }
    let n: i32 = f.width * f.height;
    glGetDoublev(2983u32, &raw mut f.proj as *mut f64);
    glGetDoublev(2982u32, &raw mut f.model as *mut f64);
    if (*(&raw mut f.proj as *mut f64).offset(0isize)) == 0.0
        || (*(&raw mut f.proj as *mut f64).offset(5isize)) == 0.0
    {
        return;
    }
    if ((*sky).casts as i32) != 0
        && app.mode != R_HAND
        && app.mode != R_GLASS
        && app.view != FRAME_VIEW
    {
        if ((rebuilt as i32) != 0
            || app.rc != cached_context
            || dot3(cached_sun, (*sky).key) < 0.9999999f64)
        {
            effects_reset();
            cached_sun = (*sky).key;
            cached_context = app.rc;
            sun_map(plan(), camera, (*sky).key, false, &raw mut sun_cache);
        }
        f.shade = &raw mut sun_cache;
        f.shadow = num(o, c"shadowIntensity".as_ptr().cast_mut());
    } else if rebuilt {
        effects_reset();
    }
    f.contrast = flag(o, c"shadingContrast".as_ptr().cast_mut());
    f.ao = if (flag(o, c"ao".as_ptr().cast_mut()) as i32) != 0 || app.mode == CLAY {
        num(o, c"aoIntensity".as_ptr().cast_mut())
    } else {
        0.0f64
    };
    f.bloom = if (flag(o, c"bloom".as_ptr().cast_mut()) as i32) != 0
        && app.mode != LINE_MODE
        && app.mode != R_TECH
    {
        num(o, c"bloomStrength".as_ptr().cast_mut())
    } else {
        0.0f64
    };
    if (flag(o, c"dof".as_ptr().cast_mut()) as i32) != 0 && !f.ortho {
        f.aperture = 24.0f64 / fmax(0.5f64, num(o, c"fStop".as_ptr().cast_mut()));
    }
    f.depth_cue = flag(o, c"depthCue".as_ptr().cast_mut());
    f.start = num(o, c"depthStart".as_ptr().cast_mut());
    f.end = num(o, c"depthEnd".as_ptr().cast_mut());
    f.cue = num(o, c"depthOpacity".as_ptr().cast_mut());
    f.depth_color = rgb(color(
        text(o, c"depthColor".as_ptr().cast_mut()),
        16777215u32,
    ));
    f.focus = num(o, c"focusDistance".as_ptr().cast_mut());
    let lines: DrawingEdges = drawing_edges(app.mode, o);
    f.hand = lines.hand;
    f.edge = if app.feature_list != 0 && !app.feature_limited {
        0.0f64
    } else {
        lines.alpha
    };
    f.ink = rgb(lines.ink);
    f.radius = clamp(round(lines.width * 0.65f64), 1.0f64, 4.0f64) as i32;
    f.overrun = num(o, c"hdExtend".as_ptr().cast_mut());
    f.amplitude = num(o, c"hdAmplitude".as_ptr().cast_mut());
    f.frequency = num(o, c"hdFrequency".as_ptr().cast_mut());
    f.paper = num(o, c"watercolorGrain".as_ptr().cast_mut());
    f.bleed = if app.mode == R_WATER {
        (num(o, c"watercolorBleed".as_ptr().cast_mut()) * 2.4f64)
    } else {
        0.0f64
    };
    f.light = rgb(color(
        text(
            o,
            if app.mode == R_DUO {
                c"duoLight".as_ptr().cast_mut()
            } else {
                c"warmColor".as_ptr().cast_mut()
            },
        ),
        16772567u32,
    ));
    f.dark = rgb(color(
        text(
            o,
            if app.mode == R_DUO {
                c"duoDark".as_ptr().cast_mut()
            } else {
                c"coolColor".as_ptr().cast_mut()
            },
        ),
        2503237u32,
    ));
    f.light_mix = num(o, c"warmBlend".as_ptr().cast_mut());
    f.dark_mix = num(o, c"coolBlend".as_ptr().cast_mut());
    f.desat = num(o, c"duoDesaturation".as_ptr().cast_mut());
    f.tone_balance = num(o, c"duoTone".as_ptr().cast_mut());
    f.saturation = num(o, c"saturation".as_ptr().cast_mut());
    f.cosine = cos((num(o, c"hue".as_ptr().cast_mut()) * 3.141592653589793f64) / 180.0f64);
    f.sine = sin((num(o, c"hue".as_ptr().cast_mut()) * 3.141592653589793f64) / 180.0f64);
    f.denoise = flag(o, c"_denoise".as_ptr().cast_mut());
    f.pixels = malloc((n as usize) * 4usize) as *mut u32;
    f.depth = (malloc(((n as usize) * size_of::<f32>())) as *mut f32);
    f.dest = if tone_curve_only(&f) {
        f.pixels
    } else {
        malloc(n as usize * 4).cast()
    };
    if f.pixels.is_null() || f.depth.is_null() || f.dest.is_null() {
        free(f.pixels as *mut c_void);
        free(f.depth as *mut c_void);
        if f.dest != f.pixels {
            free(f.dest.cast());
        }
        if app.printing {
            effects_reset();
        }
        if app.image_output {
            app.image_failed = true;
        }
        return;
    }
    glReadPixels(
        0,
        0,
        f.width,
        f.height,
        6408u32,
        5121u32,
        f.pixels as *mut c_void,
    );
    glReadPixels(
        0,
        0,
        f.width,
        f.height,
        6402u32,
        5126u32,
        f.depth as *mut c_void,
    );
    effect_pass(&raw mut f, 0);
    if f.focus <= 0.0f64 {
        f.focus = *f
            .depth
            .offset(((f.height / 2) * f.width + f.width / 2) as isize) as f64;
        if f.focus > 10000000000.0f64 || f.focus < 1.0f64 {
            f.focus = if app.view == WALK_VIEW {
                120.0f64
            } else {
                app.distance
            };
        }
    }
    f.exposure = number(o, c"exposure".as_ptr().cast_mut(), 1.05f64);
    if (flag(o, c"autoExposure".as_ptr().cast_mut()) as i32) != 0
        && f.mode != LINE_MODE
        && f.mode != R_HAND
    {
        let mut sum: f64 = 0.0f64;
        let mut samples: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < n {
                if ((*f.depth.offset(i as isize) as f64) < 10000000000.0f64) {
                    sum += gray(rgb(*f.pixels.offset(i as isize)));
                    samples += 1;
                }
                i += 31;
            }
        }
        if samples > 0 {
            f.exposure *= clamp(
                0.42f64 / fmax(0.05f64, sum / (samples as f64)),
                0.78f64,
                1.72f64,
            );
        }
    }
    f.tone = film_type(o);
    f.brightness = number(o, c"brightness".as_ptr().cast_mut(), 1.0f64);
    {
        let mut i: i32 = 0;
        while i < 256 {
            {
                let x: f64 = (i as f64) / 255.0f64;
                let v0: f64 = film_curve(x * x * f.exposure, f.tone);
                let mapped: f64 = if f.mode == LINE_MODE
                    || f.mode == R_HAND
                    || f.mode == R_TECH
                    || f.mode == R_GLASS
                {
                    x
                } else {
                    sqrt(v0)
                };
                (*(&raw mut f.table as *mut u8).offset(i as isize)) =
                    (sat(mapped * f.brightness) * 255.0f64 + 0.5f64) as u8;
            }
            i += 1;
        }
    }
    effect_pass(&raw mut f, 1);
    show_pixels(f.dest, f.width, f.height, 1.0f64, 1.0f64);
    if f.dest != f.pixels {
        free(f.dest.cast());
    }
    free(f.pixels as *mut c_void);
    free(f.depth as *mut c_void);
    if app.printing {
        effects_reset();
    }
}
