use crate::*;
use std::alloc::{alloc_zeroed, Layout};
use std::sync::{Mutex, PoisonError};
use sun_shade::SunShade;
/* Pixel colors are kept in display RGB for the Windows bitmap and OpenGL
previews. The path tracer converts the sampled sky to light intensity. */

const WHITE: V3 = V3 {
    x: 1.0,
    y: 1.0,
    z: 1.0,
};
const ZERO: V3 = V3 {
    x: 0.0,
    y: 0.0,
    z: 0.0,
};
/// Depth stored for pixels that show the background.
const FAR_DEPTH: f32 = 9.99999995E+11;
/// Any stored depth above this is background.
const FAR_LIMIT: f64 = 10000000000.0;

/// Types that can be created from zero bytes.
///
/// # Safety
/// The type must not be zero sized, and all zero bytes must be a valid value.
pub(crate) unsafe trait ZeroBytes: Copy {}
// SAFETY: zero bytes are 0 and 0.0 for these four-byte types.
unsafe impl ZeroBytes for u32 {}
unsafe impl ZeroBytes for f32 {}

/// Allocate a cleared frame buffer, reporting low memory instead of aborting.
/// Windows hands out large blocks already cleared, so this does not touch them.
pub(crate) fn zero_buffer<T: ZeroBytes>(n: usize) -> Option<Vec<T>> {
    if n == 0 {
        return Some(Vec::new());
    }
    let layout = Layout::array::<T>(n).ok()?;
    // SAFETY: ZeroBytes rules out zero-sized types, so the layout is not empty.
    // The block comes from the global allocator with exactly the layout that a
    // Vec of capacity n uses, and all n zeroed elements are valid.
    unsafe {
        let data = alloc_zeroed(layout).cast::<T>();
        if data.is_null() {
            None
        } else {
            Some(Vec::from_raw_parts(data, n, n))
        }
    }
}

fn rgb(c: u32) -> V3 {
    V3 {
        x: (((c >> 16) & 255) as f64) / 255.0,
        y: (((c >> 8) & 255) as f64) / 255.0,
        z: ((c & 255) as f64) / 255.0,
    }
}

fn mix(a: V3, b: V3, t: f64) -> V3 {
    plus(times(a, 1.0 - t), times(b, t))
}

// Unlike clamp, this passes NaN through. pack then stores it as zero.
fn sat(x: f64) -> f64 {
    if x < 0.0 {
        0.0
    } else if x > 1.0 {
        1.0
    } else {
        x
    }
}

fn pack(c: V3) -> u32 {
    let channel = |x: f64| (sat(x) * 255.0 + 0.5) as u32;
    (channel(c.x) << 16) | (channel(c.y) << 8) | channel(c.z)
}

fn swap_rgb(x: u32) -> u32 {
    ((x >> 16) & 255) | (x & 0xff00) | ((x & 255) << 16) | 0xff000000
}

fn gray(c: V3) -> f64 {
    dot3(
        c,
        V3 {
            x: 0.2126,
            y: 0.7152,
            z: 0.0722,
        },
    )
}

fn smooth(t: f64) -> f64 {
    let t = sat(t);
    t * t * (3.0 - 2.0 * t)
}

fn random_cell(x: i32, y: i32) -> f64 {
    let mut n = (x as u32)
        .wrapping_mul(521288629)
        .wrapping_add((y as u32).wrapping_mul(88675123));
    n = (n ^ (n >> 16)).wrapping_mul(2146121005);
    n = (n ^ (n >> 15)).wrapping_mul(2221713035);
    ((n ^ (n >> 16)) as f64) / 4294967295.0
}

fn noise(x: f64, y: f64) -> f64 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let u = smooth(x - (ix as f64));
    let v0 = smooth(y - (iy as f64));
    let right = ix.wrapping_add(1);
    let below = iy.wrapping_add(1);
    (1.0 - v0) * ((1.0 - u) * random_cell(ix, iy) + u * random_cell(right, iy))
        + v0 * ((1.0 - u) * random_cell(ix, below) + u * random_cell(right, below))
}

/// Set the light and gradient colors from the sun position. The tint, sun and
/// moon directions are already filled in.
fn light_sky(sky: &mut Sky, elevation: f64, risen: bool, shadows: bool) {
    let e = fmax(-0.5, elevation);
    let air = 1.0
        / (((e * 3.141592653589793) / 180.0).sin() + 0.50572 * (e + 6.07995).powf(-1.6364))
        - 1.0;
    let red = (-0.055 * air).exp();
    let green = (-0.105 * air).exp();
    let blue = (-0.22 * air).exp();
    let sun = 2.6 * smooth((elevation + 1.5) / 6.5) * (0.45 + (0.55 * (red + green + blue)) / 3.0);
    let moon = 0.14 * (1.0 - smooth((elevation + 8.0) / 5.0));
    sky.night = moon > sun;
    sky.intensity = if sky.night { moon } else { sun };
    sky.key = if sky.night { sky.moon } else { sky.sun };
    sky.casts = shadows && sky.key.y > 0.01 && !sky.night;
    if sky.night {
        sky.tint = V3 {
            x: 0.72,
            y: 0.78,
            z: 0.92,
        };
    } else {
        let scale = fmax(red, fmax(green, blue));
        sky.tint = V3 {
            x: (sky.tint.x * red) / scale,
            y: (sky.tint.y * 0.96 * green) / scale,
            z: (sky.tint.z * 0.9 * blue) / scale,
        };
    }
    if !risen {
        sky.sun = V3 {
            x: 0.0,
            y: -1.0,
            z: 0.0,
        };
    }
    let dusk = smooth(1.0 - elevation / 10.0);
    let night = 1.0 - smooth((elevation + 10.0) / 8.0);
    sky.zenith = mix(
        mix(
            V3 {
                x: 0.53,
                y: 0.7,
                z: 0.88,
            },
            V3 {
                x: 0.29,
                y: 0.36,
                z: 0.55,
            },
            dusk,
        ),
        V3 {
            x: 0.03,
            y: 0.045,
            z: 0.09,
        },
        night,
    );
    sky.horizon = mix(
        mix(
            V3 {
                x: 0.78,
                y: 0.86,
                z: 0.93,
            },
            V3 {
                x: 0.93,
                y: 0.66,
                z: 0.45,
            },
            dusk * smooth((elevation + 7.0) / 6.0),
        ),
        V3 {
            x: 0.07,
            y: 0.09,
            z: 0.15,
        },
        night,
    );
}

/// # Safety
/// The JSON pointers must be null or live trees, and `s` must be writable.
#[no_mangle]
pub unsafe extern "C" fn sky_build(
    s: *mut Sky,
    p: *mut Json,
    o: *mut Json,
    cam: *mut Json,
    forward: V3,
    picture: bool,
) {
    let mut sky = Sky {
        rotation: num(o, c"backdropRotation".as_ptr().cast_mut()) / 360.0,
        clouds: num(o, c"clouds".as_ptr().cast_mut()),
        sphere: flag(o, c"backdropSpherical".as_ptr().cast_mut()),
        ..zeroed()
    };
    let risen = render_sun(o, p, forward, &raw mut sky.sun, &raw mut sky.tint) >= 0;
    let elevation = if risen {
        (clamp(sky.sun.y, -1.0, 1.0).asin() * 180.0) / 3.141592653589793
    } else {
        -90.0
    };
    let section = !get(cam, c"section".as_ptr().cast_mut()).is_null();
    sky.day = smooth((elevation + 6.0) / 14.0);
    if section && risen {
        sky.day = 1.0;
    }
    let location = get(o, c"_location".as_ptr().cast_mut());
    let north = num(
        if location.is_null() {
            settings(p)
        } else {
            location
        },
        c"northAngle".as_ptr().cast_mut(),
    );
    let mut az = number(o, c"moonAzimuth".as_ptr().cast_mut(), -1.0);
    if az < 0.0 {
        az = ((sky.sun.x.atan2(-sky.sun.z) * 180.0) / 3.141592653589793 - north) + 180.0;
    }
    sky.moon = sun_vector(
        v(az, number(o, c"moonElevation".as_ptr().cast_mut(), 38.0)),
        north,
    );
    light_sky(
        &mut sky,
        elevation,
        risen,
        flag(o, c"shadows".as_ptr().cast_mut()),
    );
    sky.background = color(
        text(o, c"backgroundColor".as_ptr().cast_mut()),
        pack(sky.horizon),
    );
    sky.sky = is(
        o,
        c"backdrop".as_ptr().cast_mut(),
        c"sky".as_ptr().cast_mut(),
    ) && !is(
        cam,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    );
    let custom = is(
        cam,
        c"backdrop".as_ptr().cast_mut(),
        c"custom".as_ptr().cast_mut(),
    );
    if custom
        || is(
            cam,
            c"backdrop".as_ptr().cast_mut(),
            c"plan".as_ptr().cast_mut(),
        )
        || section
    {
        sky.sky = false;
        sky.background = if custom {
            color(text(cam, c"backdropColor".as_ptr().cast_mut()), 0xffffff)
        } else {
            0xffffff
        };
        *s = sky;
        return;
    }
    *s = sky;
    if picture
        && is(
            o,
            c"backdrop".as_ptr().cast_mut(),
            c"image".as_ptr().cast_mut(),
        )
    {
        let asset = find_id(
            get(p, c"renderBackdrops".as_ptr().cast_mut()),
            text(o, c"backdropImage".as_ptr().cast_mut()),
        );
        if !asset.is_null() {
            backdrop_image(s, asset);
        }
    }
}

#[derive(Copy, Clone)]
struct SkyImage<'a> {
    pixels: &'a [u32],
    w: i32,
    h: i32,
    sphere: bool,
    hdr: bool,
    background: u32,
}

impl SkyImage<'_> {
    fn decode(&self, pixel: u32) -> V3 {
        if !self.hdr {
            return rgb(pixel);
        }
        // Shared-exponent HDR: scale by 2^(exponent - 136), always a normal double.
        let exponent = pixel >> 24;
        let k = if exponent != 0 {
            f64::from_bits(((exponent + 1023 - 136) as u64) << 52)
        } else {
            0.0
        };
        times(
            V3 {
                x: ((pixel >> 16) & 255) as f64,
                y: ((pixel >> 8) & 255) as f64,
                z: (pixel & 255) as f64,
            },
            k,
        )
    }

    fn at(&self, x: i32, y: i32) -> V3 {
        self.decode(self.pixels[y as usize * self.w as usize + x as usize])
    }

    fn sample(&self, mut u: f64, v0: f64) -> V3 {
        if !u.is_finite() || !v0.is_finite() {
            return rgb(self.background);
        }
        if self.sphere {
            u -= u.floor();
        }
        let mut x = if self.sphere {
            u * (self.w as f64) - 0.5
        } else {
            sat(u) * ((self.w - 1) as f64)
        };
        let y = sat(v0) * ((self.h - 1) as f64);
        if x < 0.0 {
            x += self.w as f64;
        }
        if x >= (self.w as f64) {
            x = 0.0;
        }
        let a = x as i32;
        let b = y as i32;
        let c = if a + 1 < self.w {
            a + 1
        } else if self.sphere {
            0
        } else {
            a
        };
        let d = if b + 1 < self.h { b + 1 } else { b };
        let across = x - (a as f64);
        let result = mix(
            mix(self.at(a, b), self.at(c, b), across),
            mix(self.at(a, d), self.at(c, d), across),
            y - (b as f64),
        );
        if self.hdr {
            V3 {
                x: result.x.sqrt(),
                y: result.y.sqrt(),
                z: result.z.sqrt(),
            }
        } else {
            result
        }
    }
}

/// The read-only part of a sky. It holds no raw pointers, so workers can share it.
#[derive(Copy, Clone)]
pub(crate) struct SkyShade<'a> {
    image: Option<SkyImage<'a>>,
    sun: V3,
    moon: V3,
    zenith: V3,
    horizon: V3,
    rotation: f64,
    clouds: f64,
    day: f64,
    background: u32,
    sky: bool,
    night: bool,
}

impl<'a> SkyShade<'a> {
    /// # Safety
    /// `s.pixels` must be null or hold `s.w * s.h` initialized pixels that stay
    /// allocated and unchanged for `'a`.
    pub(crate) unsafe fn new(s: &'a Sky) -> Self {
        let image = if s.pixels.is_null() || s.w <= 0 || s.h <= 0 {
            None
        } else {
            (s.w as usize).checked_mul(s.h as usize).map(|n| SkyImage {
                pixels: core::slice::from_raw_parts(s.pixels, n),
                w: s.w,
                h: s.h,
                sphere: s.sphere,
                hdr: s.hdr,
                background: s.background,
            })
        };
        SkyShade {
            image,
            sun: s.sun,
            moon: s.moon,
            zenith: s.zenith,
            horizon: s.horizon,
            rotation: s.rotation,
            clouds: s.clouds,
            day: s.day,
            background: s.background,
            sky: s.sky,
            night: s.night,
        }
    }

    pub(crate) fn color(&self, ray: V3, mut u: f64, mut v0: f64) -> V3 {
        if let Some(image) = &self.image {
            if image.sphere {
                u = 0.5 + ray.x.atan2(-ray.z) / (2.0 * 3.141592653589793) + self.rotation;
                v0 = 0.5 - clamp(ray.y, -1.0, 1.0).asin() / 3.141592653589793;
            }
            return image.sample(u, v0);
        }
        if !self.sky {
            return rgb(self.background);
        }
        let h = sat(ray.y).sqrt();
        let facing = sat(dot3(ray, self.sun));
        let moon = sat(dot3(ray, self.moon));
        let dusk = sat(1.0 - fabs(self.sun.y) * 5.0);
        let horizon = mix(
            self.horizon,
            V3 {
                x: 1.0,
                y: 0.52,
                z: 0.24,
            },
            dusk * (0.28 + 0.65 * facing),
        );
        let mut c = mix(horizon, self.zenith, h);
        if ray.y < 0.0 {
            c = mix(
                horizon,
                times(
                    V3 {
                        x: 0.47,
                        y: 0.52,
                        z: 0.4,
                    },
                    0.16 + 0.84 * self.day,
                ),
                sat((-ray.y) * 24.0),
            );
        } else if self.clouds > 0.01 {
            let k = 2.8 / (0.11 + ray.y);
            let x = ray.x * k;
            let z = ray.z * k;
            let cover = 0.57 * noise(x, z)
                + 0.28 * noise(x * 2.25, z * 2.25)
                + 0.15 * noise(x * 5.0, z * 5.0);
            let alpha = smooth(((cover + self.clouds * 0.6) - 0.77) * 6.0) * smooth(ray.y * 7.0);
            c = mix(
                c,
                times(WHITE, (0.64 + 0.36 * cover) * (0.14 + 0.86 * self.day)),
                alpha * 0.95,
            );
        }
        if facing > 0.88 && self.sun.y > -0.08 {
            let glow = facing.powf(90.0) * 0.24
                + facing.powf(1800.0) * 0.45
                + (if facing > 0.999985 { 0.9 } else { 0.0 });
            c = plus(
                c,
                times(
                    V3 {
                        x: 1.0,
                        y: 0.85,
                        z: 0.59,
                    },
                    glow,
                ),
            );
        }
        if self.night && moon > 0.96 {
            c = plus(
                c,
                times(
                    V3 {
                        x: 0.86,
                        y: 0.9,
                        z: 1.0,
                    },
                    0.17 * moon.powf(350.0) + (if moon > 0.99995 { 0.9 } else { 0.0 }),
                ),
            );
        }
        c
    }
}

/// # Safety
/// `s` must point to a live sky whose picture, if any, matches its size.
#[no_mangle]
pub unsafe extern "C" fn sky_color(s: *mut Sky, ray: V3, u: f64, v0: f64) -> V3 {
    SkyShade::new(&*s).color(ray, u, v0)
}

/// # Safety
/// `o` must be null or a live JSON tree.
#[no_mangle]
pub unsafe extern "C" fn film_type(o: *mut Json) -> i32 {
    let tone = |name: *mut i8| is(o, c"toneMapping".as_ptr().cast_mut(), name);
    if tone(c"hable".as_ptr().cast_mut()) {
        1
    } else if tone(c"agx".as_ptr().cast_mut()) {
        2
    } else if tone(c"neutral".as_ptr().cast_mut()) {
        3
    } else {
        0
    }
}

fn hable(x: f64) -> f64 {
    (x * (0.15 * x + 0.05) + 0.004) / (x * (0.15 * x + 0.5) + 0.06) - 0.02 / 0.3
}

pub(crate) fn film_response(x: f64, tone: i32) -> f64 {
    let x = clamp(x, 0.0, 100000.0);
    match tone {
        1 => sat(hable(x * 2.0) / hable(11.2)),
        2 => {
            let t = sat((fmax(x, 1e-10).log2() + 12.47393) / 16.5);
            let t2 = t * t;
            let t4 = t2 * t2;
            sat(
                (((15.5 * t4 * t2 - 40.14 * t4 * t) + 31.96 * t4) - 6.868 * t2 * t)
                    + 0.4298 * t2
                    + 0.1191 * t
                    - 0.00232,
            )
        }
        3 => {
            if x < 0.76 {
                x
            } else {
                1.0 - 0.0576 / (x - 0.52)
            }
        }
        _ => sat((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn film_curve(x: f64, tone: i32) -> f64 {
    film_response(x, tone)
}

const MIRROR_LIMIT: usize = 32;
const MIRROR_FACES: usize = 2048;

struct Mirror {
    normal: V3,
    k: f64,
    area: f64,
    faces: Vec<[V3; 3]>,
    texture: u32,
}
/// Mirror planes found while the OpenGL scene is built. The app holds it as an
/// opaque pointer that only this file creates and frees.
struct MirrorBook {
    items: Vec<Mirror>,
}

/// The plane through a triangle and the triangle's area. Both sides of a plane
/// give the same normal. Slivers have no reliable plane.
fn mirror_plane(a: V3, b: V3, c: V3) -> Option<(V3, f64, f64)> {
    let normal = normal3(plus(b, times(a, -1.0)), plus(c, times(a, -1.0)));
    let area = dot3(normal, normal).sqrt() * 0.5;
    if area < 0.01 {
        return None;
    }
    let mut normal = normalized(normal);
    if normal.x < -0.001
        || (fabs(normal.x) < 0.001
            && (normal.y < -0.001 || (fabs(normal.y) < 0.001 && normal.z < 0.0)))
    {
        normal = times(normal, -1.0);
    }
    Some((normal, -dot3(normal, a), area))
}

impl MirrorBook {
    fn add(&mut self, normal: V3, k: f64, area: f64, face: [V3; 3]) {
        let found = self
            .items
            .iter()
            .position(|m| dot3(normal, m.normal) > 0.99999 && fabs(k - m.k) < 0.01);
        let i = match found {
            Some(i) => i,
            None if self.items.len() >= MIRROR_LIMIT => return,
            None => {
                self.items.push(Mirror {
                    normal,
                    k,
                    area: 0.0,
                    faces: Vec::new(),
                    texture: 0,
                });
                self.items.len() - 1
            }
        };
        let m = &mut self.items[i];
        if m.faces.len() < MIRROR_FACES {
            m.faces.push(face);
            m.area += area;
        }
    }
}

/// # Safety
/// `map` must be null or point to a live material.
#[no_mangle]
pub unsafe extern "C" fn mirror_surface(map: *mut MaterialMap) -> bool {
    if map.is_null() {
        return false;
    }
    let map = &*map;
    (map.metal >= 0.9 && map.rough <= 0.05 && map.opacity > 0.95)
        || is(
            map.def,
            c"type".as_ptr().cast_mut(),
            c"mirror".as_ptr().cast_mut(),
        )
        || is(
            map.def,
            c"id".as_ptr().cast_mut(),
            c"mirror".as_ptr().cast_mut(),
        )
}

/// # Safety
/// Call on the interface thread, which owns `app.mirrors`.
#[no_mangle]
pub unsafe extern "C" fn mirrors_reset() {
    let book = app.mirrors.cast::<MirrorBook>();
    if !book.is_null() {
        app.mirrors = null_mut();
        // SAFETY: mirror_face made this with Box::into_raw, and the app's only
        // pointer to it was just cleared.
        core::mem::drop(Box::from_raw(book));
    }
}

/// # Safety
/// Call on the interface thread, which owns `app.mirrors`.
#[no_mangle]
pub unsafe extern "C" fn mirror_face(a: V3, b: V3, c: V3) {
    let Some((normal, k, area)) = mirror_plane(a, b, c) else {
        return;
    };
    if app.mirrors.is_null() {
        app.mirrors = Box::into_raw(Box::new(MirrorBook { items: Vec::new() })).cast();
    }
    (*app.mirrors.cast::<MirrorBook>()).add(normal, k, area, [a, b, c]);
}

/// Projective texture position (s, t, q) for a point on a mirror.
fn mirror_coords(
    p: V3,
    model: &[f64; 16],
    proj: &[f64; 16],
    w: i32,
    h: i32,
    size: i32,
) -> (f64, f64, f64) {
    let a = p.x * model[0] + p.y * model[4] + p.z * model[8] + model[12];
    let b = p.x * model[1] + p.y * model[5] + p.z * model[9] + model[13];
    let c = p.x * model[2] + p.y * model[6] + p.z * model[10] + model[14];
    let x = proj[0] * a + proj[8] * c + proj[12];
    let y = proj[5] * b + proj[9] * c + proj[13];
    let z = proj[11] * c + proj[15];
    (
        ((x + z) * 0.5 * (w as f64)) / (size as f64),
        ((y + z) * 0.5 * (h as f64)) / (size as f64),
        z,
    )
}

/// The clip plane facing the eye and the matrix that reflects across it.
fn reflection(normal: V3, k: f64, eye: V3) -> ([f64; 4], [f64; 16]) {
    let side = if dot3(normal, eye) + k < 0.0 {
        -1.0
    } else {
        1.0
    };
    let V3 { x: a, y: b, z: c } = times(normal, side);
    let k = k * side;
    (
        [a, b, c, k - 0.025],
        [
            1.0 - 2.0 * a * a,
            -2.0 * a * b,
            -2.0 * a * c,
            0.0,
            -2.0 * b * a,
            1.0 - 2.0 * b * b,
            -2.0 * b * c,
            0.0,
            -2.0 * c * a,
            -2.0 * c * b,
            1.0 - 2.0 * c * c,
            0.0,
            -2.0 * k * a,
            -2.0 * k * b,
            -2.0 * k * c,
            1.0,
        ],
    )
}

/// # Safety
/// Call on the interface thread with the preview's OpenGL context current.
#[no_mangle]
pub unsafe extern "C" fn draw_reflections(eye: V3) {
    if app.mirrors.is_null() || app.list == 0 {
        if app.list != 0 {
            glCallList(app.list);
        }
        return;
    }
    let book = &mut *app.mirrors.cast::<MirrorBook>();
    let mut model = [0.0; 16];
    let mut proj = [0.0; 16];
    let mut vp = [0; 4];
    let mut maximum = 0;
    glGetDoublev(2982, model.as_mut_ptr());
    glGetDoublev(2983, proj.as_mut_ptr());
    glGetIntegerv(2978, vp.as_mut_ptr());
    glGetIntegerv(3379, &raw mut maximum);
    let size = if maximum >= 1024 { 1024 } else { maximum };
    if size <= 0 {
        glCallList(app.list);
        return;
    }
    let scale = fmin(1.0, (size as f64) / fmax(vp[2] as f64, vp[3] as f64));
    let w = fmax(1.0, (vp[2] as f64) * scale) as i32;
    let h = fmax(1.0, (vp[3] as f64) * scale) as i32;
    glPushAttrib(1048575);
    glViewport(0, 0, w, h);
    let mut used = 0;
    for m in &mut book.items {
        if used >= 6 {
            break;
        }
        if m.area < 16.0 {
            continue;
        }
        let (mut plane, mut matrix) = reflection(m.normal, m.k, eye);
        glGenTextures(1, &raw mut m.texture);
        if m.texture == 0 {
            continue;
        }
        glBindTexture(3553, m.texture);
        glTexParameteri(3553, 10241, 9729);
        glTexParameteri(3553, 10240, 9729);
        glTexImage2D(3553, 0, 6407, size, size, 0, 6407, 5121, null_mut());
        glPushMatrix();
        glMultMatrixd(matrix.as_mut_ptr());
        glClipPlane(12288, plane.as_mut_ptr());
        glEnable(12288);
        glClear(16384 | 256);
        glCallList(app.list);
        glDisable(12288);
        glPopMatrix();
        glCopyTexSubImage2D(3553, 0, 0, 0, 0, 0, w, h);
        used += 1;
    }
    glPopAttrib();
    glClear(16384 | 256);
    glCallList(app.list);
    glPushAttrib(1048575);
    glEnable(3553);
    glDisable(2896);
    glDisable(3042);
    glColor3ub(232, 231, 228);
    glDepthFunc(515);
    glEnable(32823);
    glPolygonOffset(-1.0, -1.0);
    for m in &mut book.items {
        if m.texture == 0 {
            continue;
        }
        glBindTexture(3553, m.texture);
        glBegin(4);
        for &p in m.faces.iter().flatten() {
            let (s, t, q) = mirror_coords(p, &model, &proj, w, h, size);
            glTexCoord4d(s, t, 0.0, q);
            glVertex3d(p.x, p.y, p.z);
        }
        glEnd();
        glDeleteTextures(1, &raw mut m.texture);
        m.texture = 0;
    }
    glPopAttrib();
}

mod sun_shade {
    use crate::{sun_visibility, SunMap, V3};

    /// A finished shadow map that workers can share.
    #[derive(Copy, Clone)]
    pub struct SunShade<'a>(&'a SunMap);
    // SAFETY: SunShade::new requires the heights to stay allocated and unchanged
    // for 'a, so concurrent access through the raw pointer only reads.
    unsafe impl Sync for SunShade<'_> {}

    impl<'a> SunShade<'a> {
        /// # Safety
        /// `map.height_map` must be null or hold `width * height` initialized
        /// heights that stay allocated and unchanged for `'a`.
        pub unsafe fn new(map: &'a SunMap) -> Self {
            SunShade(map)
        }

        pub fn visibility(&self, point: V3) -> f64 {
            // SAFETY: new established the buffer size. The callee only reads, and
            // it checks the position against that size before every lookup.
            unsafe { sun_visibility(core::ptr::from_ref(self.0).cast_mut(), point) }
        }
    }
}

/// Settings for one frame. The pixel buffers are passed separately so that the
/// compiler can check which worker owns which rows.
#[derive(Copy, Clone)]
struct Effects {
    width: i32,
    height: i32,
    mode: i32,
    radius: i32,
    proj: [f64; 16],
    model: [f64; 16],
    key: V3,
    shadow: f64,
    ao: f64,
    bloom: f64,
    focus: f64,
    aperture: f64,
    cue: f64,
    start: f64,
    end: f64,
    edge: f64,
    paper: f64,
    bleed: f64,
    light_mix: f64,
    dark_mix: f64,
    tone_balance: f64,
    desat: f64,
    overrun: f64,
    amplitude: f64,
    frequency: f64,
    depth_color: V3,
    light: V3,
    dark: V3,
    ink: V3,
    ortho: bool,
    hand: bool,
    denoise: bool,
    depth_cue: bool,
    contrast: bool,
    cosine: f64,
    sine: f64,
    saturation: f64,
}
static mut sun_cache: SunMap = unsafe { zeroed::<SunMap>() };
static mut cached_sun: V3 = ZERO;
static mut cached_context: *mut c_void = null_mut();

/// # Safety
/// Call on the interface thread, which owns the cached shadow map.
#[no_mangle]
pub unsafe extern "C" fn effects_reset() {
    sun_map_drop(&raw mut sun_cache);
    cached_context = null_mut();
}

fn world_axis(m: &[f64; 16], x: f64, y: f64, z: f64) -> V3 {
    V3 {
        x: m[0] * x + m[1] * y + m[2] * z,
        y: m[4] * x + m[5] * y + m[6] * z,
        z: m[8] * x + m[9] * y + m[10] * z,
    }
}

/// Convert one row from OpenGL color and depth to packed color and distance.
fn pixel_world(
    f: &Effects,
    sky: &SkyShade,
    shade: Option<&SunShade>,
    y: i32,
    pixels: &mut [u32],
    depths: &mut [f32],
) {
    let p = &f.proj;
    let m = &f.model;
    let shade = shade.filter(|_| f.shadow > 0.0);
    let v0 = (((2 * y) as f64) + 1.0) / (f.height as f64) - 1.0;
    for (x, (pixel, stored)) in pixels.iter_mut().zip(depths).enumerate() {
        let depth = *stored as f64;
        let u = (((2 * x) as f64) + 1.0) / (f.width as f64) - 1.0;
        if depth >= 1.0 {
            let ray = normalized(world_axis(m, (u + p[8]) / p[0], (v0 + p[9]) / p[5], -1.0));
            *pixel = pack(match f.mode {
                LINE_MODE | R_HAND | R_TECH => WHITE,
                R_GLASS => rgb(15988474),
                _ => sky.color(ray, 0.5 + 0.5 * u, 0.5 - 0.5 * v0),
            });
            *stored = FAR_DEPTH;
            continue;
        }
        let d = depth * 2.0 - 1.0;
        let z = (p[14] - d * p[15]) / (d * p[11] - p[10]);
        let distance = -z;
        *stored = distance as f32;
        let packed = swap_rgb(*pixel);
        if !f.depth_cue && shade.is_none() {
            *pixel = packed;
            continue;
        }
        let mut c = rgb(packed);
        let mut visibility = 1.0;
        if let Some(shade) = shade {
            let w = p[11] * z + p[15];
            let a = (u * w - p[8] * z - p[12]) / p[0];
            let b = (v0 * w - p[9] * z - p[13]) / p[5];
            let surface = world_axis(m, a - m[12], b - m[13], z - m[14]);
            visibility = 1.0 - f.shadow * (1.0 - shade.visibility(surface));
            if f.mode != LINE_MODE && f.mode != R_TECH {
                c = times(c, visibility);
            }
        }
        if f.depth_cue {
            let t = sat((distance - f.start) / fmax(0.001, f.end - f.start));
            c = mix(c, f.depth_color, t * f.cue);
        }
        *pixel = pack(c) | (((sat(visibility) * 255.0 + 0.5) as u32) << 24);
    }
}

/// A finished color and distance frame that filters can sample at any pixel.
#[derive(Copy, Clone)]
struct FrameView<'a> {
    f: &'a Effects,
    pixels: &'a [u32],
    depth: &'a [f32],
}

impl<'a> FrameView<'a> {
    fn new(f: &'a Effects, pixels: &'a [u32], depth: &'a [f32]) -> Self {
        assert!(f.width > 0 && f.height > 0);
        let n = f.width as usize * f.height as usize;
        FrameView {
            f,
            pixels: &pixels[..n],
            depth: &depth[..n],
        }
    }

    /// Positions past an edge use the nearest pixel.
    fn offset_at(&self, x: i32, y: i32) -> usize {
        let x = x.max(0).min(self.f.width - 1);
        let y = y.max(0).min(self.f.height - 1);
        y as usize * self.f.width as usize + x as usize
    }

    fn border_weight(&self, x: i32, y: i32, r: i32) -> f64 {
        let i = self.offset_at(x, y);
        let d = self.depth[i] as f64;
        let value = gray(rgb(self.pixels[i]));
        let pairs = [
            (
                self.offset_at(x.wrapping_sub(r), y),
                self.offset_at(x.wrapping_add(r), y),
            ),
            (
                self.offset_at(x, y.wrapping_sub(r)),
                self.offset_at(x, y.wrapping_add(r)),
            ),
        ];
        let mut edge = 0.0;
        for (i, j) in pairs {
            let a = self.depth[i] as f64;
            let b = self.depth[j] as f64;
            let diff = fabs((a + b) - 2.0 * d);
            if diff > fmax(0.2, fabs(d) * 0.003) * (r as f64) {
                return 1.0;
            }
            let v0 = gray(rgb(self.pixels[i]));
            let v1 = gray(rgb(self.pixels[j]));
            edge = fmax(edge, sat((fabs((v0 + v1) - 2.0 * value) - 0.045) * 3.0));
        }
        edge
    }

    fn edge_ink(&self, x: i32, y: i32) -> f64 {
        let f = self.f;
        let r = f.radius;
        let t = self.border_weight(x, y, r);
        if !f.hand {
            return t;
        }
        let fx = (x as f64) * f.frequency * 0.048;
        let fy = (y as f64) * f.frequency * 0.048;
        let dx = (f.amplitude * (2.0 * noise(fx + 23.0, fy + 80.0) - 1.0)).round() as i32;
        let dy = (f.amplitude * (2.0 * noise(fx + 113.0, fy + 55.0) - 1.0)).round() as i32;
        let x1 = x.wrapping_add(dx);
        let y1 = y.wrapping_add(dy);
        let mut ink = self.border_weight(x1, y1, r);
        if f.overrun > 0.0 && ink < 1.0 {
            let len = (f.overrun * random_cell(x / 7, y / 7)).round() as i32;
            let h = self.border_weight(x1.wrapping_add(len), y1, r);
            let v0 = self.border_weight(x1, y1.wrapping_add(len), r);
            ink = fmax(ink, 0.5 * fmax(h, v0));
        }
        sat(ink + 0.22 * t) * (0.76 + 0.24 * random_cell(x, y))
    }

    fn occlusion(&self, x: i32, y: i32) -> f64 {
        const DELTA: [[i32; 2]; 8] = [
            [1, 0],
            [0, 1],
            [1, 1],
            [-1, 1],
            [3, 1],
            [-1, 3],
            [3, -2],
            [2, 3],
        ];
        let f = self.f;
        let z = self.depth[self.offset_at(x, y)] as f64;
        if z > FAR_LIMIT {
            return 0.0;
        }
        let unit0 = if f.ortho { 1.0 } else { fmax(0.001, z) };
        let scale = (4.0 * unit0) / ((f.height as f64) * f.proj[5]);
        let mut amount = 0.0;
        for [dx, dy] in DELTA {
            let u = dx * 2;
            let v0 = dy * 2;
            let a = z - (self.depth[self.offset_at(x + u, y + v0)] as f64);
            let b = z - (self.depth[self.offset_at(x - u, y - v0)] as f64);
            let r = scale * ((u * u + v0 * v0) as f64).sqrt();
            if a > r * 0.03 && a < 36.0 {
                amount += sat(a / r) * (1.0 - a / 36.0);
            }
            if b > r * 0.03 && b < 36.0 {
                amount += sat(b / r) * (1.0 - b / 36.0);
            }
        }
        sat((f.ao * amount) / (DELTA.len() as f64))
    }

    /* Reconstruct the visible face normal from the depth buffer. At a silhouette
    use the nearer depth difference to avoid tinting one object with another. */

    fn slope_at(&self, i: usize, lo: usize, hi: usize) -> f64 {
        let center = self.depth[i];
        let a = (center - self.depth[lo]) as f64;
        let b = (self.depth[hi] - center) as f64;
        let delta = if fabs(a) < fabs(b) { a } else { b };
        if fabs(delta) < fmax(0.5, fabs(center as f64) * 0.1) {
            delta
        } else {
            0.0
        }
    }

    fn illustrate(&self, base: V3, x: i32, y: i32) -> V3 {
        let f = self.f;
        let i = self.offset_at(x, y);
        let u = ((((2 * x) as f64) + 1.0) / (f.width as f64) - 1.0) / f.proj[0];
        let v0 = ((((2 * y) as f64) + 1.0) / (f.height as f64) - 1.0) / f.proj[5];
        let z = if f.ortho {
            1.0
        } else {
            fmax(0.001, self.depth[i] as f64)
        };
        let nx = (self.slope_at(i, self.offset_at(x - 1, y), self.offset_at(x + 1, y))
            * (f.width as f64)
            * f.proj[0])
            / (2.0 * z);
        let ny = (self.slope_at(i, self.offset_at(x, y - 1), self.offset_at(x, y + 1))
            * (f.height as f64)
            * f.proj[5])
            / (2.0 * z);
        let n = normalized(world_axis(
            &f.model,
            nx,
            ny,
            if f.ortho { 1.0 } else { 1.0 + u * nx + v0 * ny },
        ));
        let shadow = ((self.pixels[i] >> 24) as f64) / 255.0;
        let mut base = squared(base);
        if f.mode == LINE_MODE {
            let k = if f.contrast {
                let light = V3 {
                    x: -0.4203,
                    y: 0.7806,
                    z: 0.4604,
                };
                0.83 + 0.17 * dot3(n, light)
            } else {
                1.0
            };
            base = times(base, k * shadow);
        } else {
            let light = f.key;
            let cos0 = dot3(n, light);
            let t = sat(0.5 + 0.5 * cos0) * shadow;
            base = mix(base, WHITE, 0.3);
            let warm = mix(base, squared(f.light), f.light_mix);
            let cool = mix(times(base, 0.78), squared(f.dark), f.dark_mix);
            let r = plus(times(n, 2.0 * cos0), times(light, -1.0));
            let eye = normalized(if f.ortho {
                world_axis(&f.model, 0.0, 0.0, 1.0)
            } else {
                world_axis(&f.model, -u, -v0, 1.0)
            });
            let spec = 0.35 * sat(dot3(r, eye)).powf(28.0) * shadow;
            base = plus(
                times(mix(cool, warm, t), 0.84 + 0.2 * t),
                V3 {
                    x: spec,
                    y: spec,
                    z: spec,
                },
            );
        }
        V3 {
            x: sat(base.x).sqrt(),
            y: sat(base.y).sqrt(),
            z: sat(base.z).sqrt(),
        }
    }

    fn filter_pixel(&self, x: i32, y: i32) -> V3 {
        const SAMPLE: [[f64; 2]; 12] = [
            [0.35, 0.31],
            [-0.42, 0.32],
            [0.31, -0.4],
            [-0.27, -0.29],
            [0.79, 0.05],
            [0.34, 0.73],
            [-0.83, -0.14],
            [-0.12, -0.77],
            [-0.52, 0.73],
            [0.74, -0.53],
            [-0.75, -0.62],
            [0.15, 0.98],
        ];
        let f = self.f;
        let i = self.offset_at(x, y);
        let mut c = rgb(self.pixels[i]);
        let z = self.depth[i] as f64;
        let mut radius = f.bleed;
        if f.aperture > 0.0 && z > 0.01 {
            radius = fmax(radius, fmin(16.0, f.aperture * fabs(1.0 - f.focus / z)));
        }
        if radius > 0.1 || f.bloom > 0.001 || f.denoise {
            let mut total = 1.0;
            let mut merged = c;
            let mut bloom = ZERO;
            for [u, v0] in SAMPLE {
                if radius > 0.1 || f.denoise {
                    let extent = fmax(if f.denoise { 1.65 } else { 1.0 }, radius * 1.5);
                    let j = self.offset_at(
                        x.wrapping_add((u * extent).round() as i32),
                        y.wrapping_add((v0 * extent).round() as i32),
                    );
                    let other = rgb(self.pixels[j]);
                    let delta = fabs((self.depth[j] as f64) - z);
                    if f.denoise && delta > fmax(0.15, 0.01 * fabs(z)) {
                        continue;
                    }
                    let w = if f.denoise {
                        1.0 / (1.0 + 30.0 * fabs(gray(c) - gray(other)))
                    } else {
                        sat(radius)
                    };
                    merged = plus(merged, times(other, w));
                    total += w;
                }
                if f.bloom > 0.0 {
                    let j = self.offset_at(
                        x + ((u * 11.0).round() as i32),
                        y + ((v0 * 11.0).round() as i32),
                    );
                    let other = rgb(self.pixels[j]);
                    bloom = plus(bloom, times(other, sat((gray(other) - 0.73) * 3.7)));
                }
            }
            c = plus(
                times(merged, 1.0 / total),
                times(bloom, f.bloom / (SAMPLE.len() as f64)),
            );
        }
        if f.ao > 0.0 {
            c = times(c, 1.0 - 0.65 * self.occlusion(x, y));
        }
        if f.mode == R_HAND {
            c = rgb(if z < FAR_LIMIT { 16645110 } else { 16513265 });
        } else if (f.mode == R_TECH || f.mode == LINE_MODE) && z < FAR_LIMIT {
            c = self.illustrate(c, x, y);
        } else if f.mode == R_DUO {
            let t = sat(gray(c) + (0.5 - f.tone_balance) * 1.5);
            c = mix(c, mix(f.dark, f.light, t), f.desat);
        } else if f.mode == R_WATER {
            let wet = noise((x as f64) * 0.052, (y as f64) * 0.052) * 0.11 - 0.05;
            c = mix(
                c,
                V3 {
                    x: 1.0,
                    y: 0.99,
                    z: 0.97,
                },
                sat(0.18 + wet),
            );
            let grain = (random_cell(x, y) - 0.5) * 0.09 * f.paper;
            c = plus(
                c,
                V3 {
                    x: grain,
                    y: grain,
                    z: grain,
                },
            );
        }
        if f.edge > 0.0 {
            c = mix(c, f.ink, sat(self.edge_ink(x, y) * f.edge));
        }
        if f.saturation != 1.0 || f.sine != 0.0 || f.cosine != 1.0 {
            let value = gray(c);
            let u = (c.z - value) * 0.565;
            let v0 = (c.x - value) * 0.713;
            let u0 = (u * f.cosine - v0 * f.sine) * f.saturation;
            let v1 = (v0 * f.cosine + u * f.sine) * f.saturation;
            c = V3 {
                x: value + 1.403 * v1,
                y: value - 0.344 * u0 - 0.714 * v1,
                z: value + 1.77 * u0,
            };
        }
        c
    }
}

fn squared(c: V3) -> V3 {
    V3 {
        x: c.x * c.x,
        y: c.y * c.y,
        z: c.z * c.z,
    }
}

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

/// Logical processors across all processor groups.
pub(crate) fn active_processors() -> u32 {
    // SAFETY: a plain query. u16::MAX is ALL_PROCESSOR_GROUPS.
    unsafe { GetActiveProcessorCount(u16::MAX) }
}

struct PoolWork(*mut c_void);
impl Drop for PoolWork {
    fn drop(&mut self) {
        // SAFETY: run_shared only builds this from a live work handle. Waiting
        // here, even while unwinding, keeps the borrowed job alive for callbacks.
        unsafe {
            WaitForThreadpoolWorkCallbacks(self.0, 0);
            CloseThreadpoolWork(self.0);
        }
    }
}

/// Run `job` on this thread and on up to `workers` Windows pool threads. Every
/// call has returned when this returns.
fn run_shared<F: Fn() + Sync>(workers: u32, job: &F) {
    unsafe extern "system" fn call<F: Fn() + Sync>(
        _: *mut c_void,
        context: *mut c_void,
        _: *mut c_void,
    ) {
        // SAFETY: the context is the `&F` below. PoolWork outlives every callback,
        // and F is Sync. A panic aborts at this boundary instead of unwinding.
        (*context.cast_const().cast::<F>())()
    }
    let mut pool = None;
    if workers > 0 {
        // SAFETY: the callback has the required signature, and the pool only
        // passes the context back to it.
        let work = unsafe {
            CreateThreadpoolWork(
                call::<F>,
                core::ptr::from_ref(job).cast_mut().cast(),
                null_mut(),
            )
        };
        if !work.is_null() {
            let work = PoolWork(work);
            for _ in 0..workers {
                // SAFETY: the handle stays open until PoolWork is dropped.
                unsafe { SubmitThreadpoolWork(work.0) };
            }
            pool = Some(work);
        }
    }
    job();
    core::mem::drop(pool);
}

/// Hand each block to whichever worker is free. Taking a block from the queue
/// moves it to that worker, so no two workers can hold the same rows.
fn each_block<I: Iterator + Send>(workers: u32, blocks: I, work: impl Fn(I::Item) + Sync) {
    let queue = Mutex::new(blocks);
    run_shared(workers, &|| loop {
        let block = queue.lock().unwrap_or_else(PoisonError::into_inner).next();
        let Some(block) = block else {
            return;
        };
        work(block);
    });
}

/// Rows claimed at a time.
const BLOCK_ROWS: usize = 4;

fn effect_workers(f: &Effects) -> u32 {
    let n = f.width as usize * f.height as usize;
    (active_processors().clamp(1, 8) - 1).min((n.saturating_sub(1) / 90000) as u32)
}

/// Convert every pixel in place. All rows finish before this returns, so later
/// passes can read neighbors.
fn world_pass(
    f: &Effects,
    sky: &SkyShade,
    shade: Option<&SunShade>,
    workers: u32,
    pixels: &mut [u32],
    depth: &mut [f32],
) {
    let width = f.width as usize;
    let blocks = pixels
        .chunks_mut(width * BLOCK_ROWS)
        .zip(depth.chunks_mut(width * BLOCK_ROWS))
        .enumerate();
    each_block(workers, blocks, |(block, (pixels, depth))| {
        let rows = pixels.chunks_mut(width).zip(depth.chunks_mut(width));
        for (row, (pixels, depth)) in rows.enumerate() {
            let y = (block * BLOCK_ROWS + row) as i32;
            pixel_world(f, sky, shade, y, pixels, depth);
        }
    });
}

fn toned(value: u32, table: &[u8; 256]) -> u32 {
    let [b, g, r, _] = value.to_le_bytes();
    u32::from_le_bytes([table[r as usize], table[g as usize], table[b as usize], 255])
}

fn tone_pass(f: &Effects, table: &[u8; 256], workers: u32, pixels: &mut [u32]) {
    let blocks = pixels.chunks_mut(f.width as usize * BLOCK_ROWS);
    each_block(workers, blocks, |pixels| {
        for pixel in pixels {
            *pixel = toned(*pixel, table);
        }
    });
}

fn filter_pass(frame: FrameView, table: &[u8; 256], workers: u32, dest: &mut [u32]) {
    let width = frame.f.width as usize;
    let blocks = dest.chunks_mut(width * BLOCK_ROWS).enumerate();
    each_block(workers, blocks, |(block, dest)| {
        for (row, dest) in dest.chunks_mut(width).enumerate() {
            let y = (block * BLOCK_ROWS + row) as i32;
            for (x, pixel) in dest.iter_mut().enumerate() {
                *pixel = toned(pack(frame.filter_pixel(x as i32, y)), table);
            }
        }
    });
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

/// Scale exposure toward a middle gray, sampling every 31st pixel.
fn metered_gain(pixels: &[u32], depth: &[f32]) -> f64 {
    let mut sum = 0.0;
    let mut samples = 0;
    for (&pixel, &depth) in pixels.iter().zip(depth).step_by(31) {
        if (depth as f64) < FAR_LIMIT {
            sum += gray(rgb(pixel));
            samples += 1;
        }
    }
    if samples == 0 {
        return 1.0;
    }
    clamp(0.42 / fmax(0.05, sum / (samples as f64)), 0.78, 1.72)
}

fn tone_table(mode: i32, exposure: f64, tone: i32, brightness: f64) -> [u8; 256] {
    core::array::from_fn(|i| {
        let x = (i as f64) / 255.0;
        let mapped = if matches!(mode, LINE_MODE | R_HAND | R_TECH | R_GLASS) {
            x
        } else {
            film_response(x * x * exposure, tone).sqrt()
        };
        (sat(mapped * brightness) * 255.0 + 0.5) as u8
    })
}

/// # Safety
/// `pixels` must hold `width * height` pixels, and an OpenGL context must be
/// current. The pixels are only read.
#[no_mangle]
pub unsafe extern "C" fn show_pixels(pixels: *mut u32, width: i32, height: i32, sx: f64, sy: f64) {
    glPushAttrib(1048575);
    glDisable(2929);
    glDisable(2896);
    glDisable(3042);
    glDisable(3008);
    glDisable(3553);
    glMatrixMode(5889);
    glPushMatrix();
    glLoadIdentity();
    glMatrixMode(5888);
    glPushMatrix();
    glLoadIdentity();
    glRasterPos2d(-1.0, if sy < 0.0 { 1.0 } else { -1.0 });
    glPixelZoom(sx as f32, sy as f32);
    glDrawPixels(width, height, 6408, 5121, pixels as *mut c_void);
    glPopMatrix();
    glMatrixMode(5889);
    glPopMatrix();
    glMatrixMode(5888);
    glPopAttrib();
}

/// # Safety
/// Call on the interface thread with the preview's OpenGL context current. The
/// JSON pointers must be null or live trees, and `sky` must come from sky_build.
#[no_mangle]
pub unsafe extern "C" fn render_effects(
    o: *mut Json,
    camera: *mut Json,
    sky: *mut Sky,
    rebuilt: bool,
) {
    let width = app.width;
    let height = app.height;
    let mode = app.mode;
    let limit = if app.image_output {
        8192 * 8192
    } else {
        16777216
    };
    if width <= 0 || height <= 0 || (width as usize) * (height as usize) > limit {
        return;
    }
    let n = (width as usize) * (height as usize);
    let mut proj = [0.0; 16];
    let mut model = [0.0; 16];
    glGetDoublev(2983, proj.as_mut_ptr());
    glGetDoublev(2982, model.as_mut_ptr());
    if proj[0] == 0.0 || proj[5] == 0.0 {
        return;
    }
    let sky = &*sky;
    let mut shade = None;
    let mut shadow = 0.0;
    if sky.casts && mode != R_HAND && mode != R_GLASS && app.view != FRAME_VIEW {
        if rebuilt || app.rc != cached_context || dot3(cached_sun, sky.key) < 0.9999999 {
            effects_reset();
            cached_sun = sky.key;
            cached_context = app.rc;
            sun_map(plan(), camera, sky.key, false, &raw mut sun_cache);
        }
        // SAFETY: sun_map sized the heights. The cache is only replaced on this
        // thread, after both passes below have finished with it.
        shade = Some(SunShade::new(&*(&raw const sun_cache)));
        shadow = num(o, c"shadowIntensity".as_ptr().cast_mut());
    } else if rebuilt {
        effects_reset();
    }
    let ortho = orthographic_view();
    let lines: DrawingEdges = drawing_edges(mode, o);
    let (light, dark) = if mode == R_DUO {
        (c"duoLight", c"duoDark")
    } else {
        (c"warmColor", c"coolColor")
    };
    let hue = (num(o, c"hue".as_ptr().cast_mut()) * 3.141592653589793) / 180.0;
    let mut f = Effects {
        width,
        height,
        mode,
        radius: clamp((lines.width * 0.65).round(), 1.0, 4.0) as i32,
        proj,
        model,
        key: sky.key,
        shadow,
        ao: if flag(o, c"ao".as_ptr().cast_mut()) || mode == CLAY {
            num(o, c"aoIntensity".as_ptr().cast_mut())
        } else {
            0.0
        },
        bloom: if flag(o, c"bloom".as_ptr().cast_mut()) && mode != LINE_MODE && mode != R_TECH {
            num(o, c"bloomStrength".as_ptr().cast_mut())
        } else {
            0.0
        },
        focus: num(o, c"focusDistance".as_ptr().cast_mut()),
        aperture: if flag(o, c"dof".as_ptr().cast_mut()) && !ortho {
            24.0 / fmax(0.5, num(o, c"fStop".as_ptr().cast_mut()))
        } else {
            0.0
        },
        cue: num(o, c"depthOpacity".as_ptr().cast_mut()),
        start: num(o, c"depthStart".as_ptr().cast_mut()),
        end: num(o, c"depthEnd".as_ptr().cast_mut()),
        edge: if app.feature_list != 0 && !app.feature_limited {
            0.0
        } else {
            lines.alpha
        },
        paper: num(o, c"watercolorGrain".as_ptr().cast_mut()),
        bleed: if mode == R_WATER {
            num(o, c"watercolorBleed".as_ptr().cast_mut()) * 2.4
        } else {
            0.0
        },
        light_mix: num(o, c"warmBlend".as_ptr().cast_mut()),
        dark_mix: num(o, c"coolBlend".as_ptr().cast_mut()),
        tone_balance: num(o, c"duoTone".as_ptr().cast_mut()),
        desat: num(o, c"duoDesaturation".as_ptr().cast_mut()),
        overrun: num(o, c"hdExtend".as_ptr().cast_mut()),
        amplitude: num(o, c"hdAmplitude".as_ptr().cast_mut()),
        frequency: num(o, c"hdFrequency".as_ptr().cast_mut()),
        depth_color: rgb(color(text(o, c"depthColor".as_ptr().cast_mut()), 0xffffff)),
        light: rgb(color(text(o, light.as_ptr().cast_mut()), 16772567)),
        dark: rgb(color(text(o, dark.as_ptr().cast_mut()), 2503237)),
        ink: rgb(lines.ink),
        ortho,
        hand: lines.hand,
        denoise: flag(o, c"_denoise".as_ptr().cast_mut()),
        depth_cue: flag(o, c"depthCue".as_ptr().cast_mut()),
        contrast: flag(o, c"shadingContrast".as_ptr().cast_mut()),
        cosine: hue.cos(),
        sine: hue.sin(),
        saturation: num(o, c"saturation".as_ptr().cast_mut()),
    };
    let in_place = tone_curve_only(&f);
    let (Some(mut pixels), Some(mut depth), Some(mut dest)) = (
        zero_buffer::<u32>(n),
        zero_buffer::<f32>(n),
        zero_buffer::<u32>(if in_place { 0 } else { n }),
    ) else {
        if app.printing {
            effects_reset();
        }
        if app.image_output {
            app.image_failed = true;
        }
        return;
    };
    // SAFETY: both formats use four bytes per pixel, so rows need no padding and
    // each buffer holds exactly the width * height values OpenGL writes.
    glReadPixels(0, 0, width, height, 6408, 5121, pixels.as_mut_ptr().cast());
    glReadPixels(0, 0, width, height, 6402, 5126, depth.as_mut_ptr().cast());
    let workers = effect_workers(&f);
    // SAFETY: the caller keeps the sky and its picture alive during this call,
    // and nothing here changes them.
    let sky = SkyShade::new(sky);
    world_pass(&f, &sky, shade.as_ref(), workers, &mut pixels, &mut depth);
    if f.focus <= 0.0 {
        f.focus = depth[(height as usize / 2) * width as usize + width as usize / 2] as f64;
        if f.focus > FAR_LIMIT || f.focus < 1.0 {
            f.focus = if app.view == WALK_VIEW {
                120.0
            } else {
                app.distance
            };
        }
    }
    let mut exposure = number(o, c"exposure".as_ptr().cast_mut(), 1.05);
    if flag(o, c"autoExposure".as_ptr().cast_mut()) && mode != LINE_MODE && mode != R_HAND {
        exposure *= metered_gain(&pixels, &depth);
    }
    let table = tone_table(
        mode,
        exposure,
        film_type(o),
        number(o, c"brightness".as_ptr().cast_mut(), 1.0),
    );
    let shown = if in_place {
        tone_pass(&f, &table, workers, &mut pixels);
        &mut pixels
    } else {
        let frame = FrameView::new(&f, &pixels, &depth);
        filter_pass(frame, &table, workers, &mut dest);
        &mut dest
    };
    show_pixels(shown.as_mut_ptr(), width, height, 1.0, 1.0);
    if app.printing {
        effects_reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    const IDENTITY: [f64; 16] = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];

    fn effects(width: i32, height: i32) -> Effects {
        // OpenGL perspective with near 1 and far 100.
        let mut proj = [0.0; 16];
        proj[0] = 1.0;
        proj[5] = 1.0;
        proj[10] = -101.0 / 99.0;
        proj[11] = -1.0;
        proj[14] = -200.0 / 99.0;
        Effects {
            width,
            height,
            mode: CLAY,
            radius: 1,
            proj,
            model: IDENTITY,
            key: WHITE,
            shadow: 0.0,
            ao: 0.0,
            bloom: 0.0,
            focus: 10.0,
            aperture: 0.0,
            cue: 0.0,
            start: 0.0,
            end: 0.0,
            edge: 0.0,
            paper: 0.0,
            bleed: 0.0,
            light_mix: 0.5,
            dark_mix: 0.5,
            tone_balance: 0.5,
            desat: 0.5,
            overrun: 3.0,
            amplitude: 2.0,
            frequency: 1.0,
            depth_color: WHITE,
            light: WHITE,
            dark: ZERO,
            ink: ZERO,
            ortho: false,
            hand: false,
            denoise: false,
            depth_cue: false,
            contrast: true,
            cosine: 1.0,
            sine: 0.0,
            saturation: 1.0,
        }
    }

    fn plain_sky() -> SkyShade<'static> {
        SkyShade {
            image: None,
            sun: ZERO,
            moon: ZERO,
            zenith: ZERO,
            horizon: ZERO,
            rotation: 0.0,
            clouds: 0.0,
            day: 1.0,
            background: 0x123456,
            sky: false,
            night: false,
        }
    }

    fn frame(n: usize) -> (Vec<u32>, Vec<f32>) {
        (
            (0..n as u32)
                .map(|i| i.wrapping_mul(2654435761) | 0xff000000)
                .collect(),
            (0..n).map(|i| 5.0 + ((i * 7) % 23) as f32).collect(),
        )
    }

    #[test]
    fn colors_round_trip_and_bad_values_stay_in_range() {
        for c in [0, 0x010203, 0x7f80ff, 0xffffff] {
            assert_eq!(pack(rgb(c)), c);
        }
        assert_eq!(swap_rgb(0x00112233), 0xff332211);
        let c = V3 {
            x: f64::NAN,
            y: -4.0,
            z: f64::INFINITY,
        };
        assert_eq!(pack(c), 0x0000ff);
    }

    #[test]
    fn buffers_are_cleared_and_oversize_requests_fail() {
        assert_eq!(zero_buffer::<u32>(0), Some(Vec::new()));
        assert_eq!(zero_buffer::<f32>(5), Some(vec![0.0; 5]));
        assert!(zero_buffer::<u32>(usize::MAX).is_none());
    }

    #[test]
    fn every_block_runs_once() {
        for workers in [0, 1, 7] {
            let mut data = vec![0u32; 1003];
            let calls = AtomicU32::new(0);
            each_block(workers, data.chunks_mut(4).enumerate(), |(i, part)| {
                calls.fetch_add(1, Ordering::Relaxed);
                for x in part {
                    *x += i as u32 + 1;
                }
            });
            assert_eq!(calls.into_inner(), 251);
            assert!(data.iter().enumerate().all(|(i, &x)| x == i as u32 / 4 + 1));
        }
    }

    #[test]
    fn pictures_wrap_and_decode_hdr() {
        let mut image = SkyImage {
            pixels: &[0xff0000, 0x00ff00, 0x0000ff, 0xffffff],
            w: 4,
            h: 1,
            sphere: true,
            hdr: false,
            background: 0x808080,
        };
        assert_eq!(pack(image.sample(0.125, 0.5)), 0xff0000);
        assert_eq!(pack(image.sample(1.125, 2.0)), 0xff0000);
        // Halfway between the last pixel and the first.
        assert_eq!(pack(image.sample(0.0, 0.5)), 0xff8080);
        assert_eq!(pack(image.sample(f64::NAN, 0.5)), 0x808080);
        image.sphere = false;
        assert_eq!(pack(image.sample(9.0, 0.5)), 0xffffff);
        image.hdr = true;
        assert_eq!(image.decode(0x00ffffff).x, 0.0);
        for e in 1..=255u32 {
            let expected = 3.0 * 2.0f64.powi(e as i32 - 136);
            assert_eq!(image.decode((e << 24) | 3).z, expected);
        }
    }

    #[test]
    fn sky_rejects_sizes_without_pixels() {
        let mut pixel = 0x00ff00u32;
        // SAFETY: every Sky field accepts zero bytes.
        let mut sky: Sky = unsafe { zeroed() };
        sky.background = 0xff0000;
        sky.pixels = &raw mut pixel;
        // SAFETY: the picture is either rejected or exactly one live pixel.
        unsafe {
            assert_eq!(pack(sky_color(&raw mut sky, WHITE, 0.5, 0.5)), 0xff0000);
            sky.w = 1;
            sky.h = 1;
            assert_eq!(pack(sky_color(&raw mut sky, WHITE, 0.5, 0.5)), 0x00ff00);
        }
    }

    #[test]
    fn mirrors_merge_coplanar_faces_and_stay_bounded() {
        let p = |x: f64, y: f64, z: f64| V3 { x, y, z };
        let mut book = MirrorBook { items: Vec::new() };
        let mut add = |a, b, c| {
            let (normal, k, area) = mirror_plane(a, b, c).unwrap();
            book.add(normal, k, area, [a, b, c]);
        };
        // The same plane from both sides, then more planes than the book keeps.
        add(p(0.0, 1.0, 0.0), p(2.0, 1.0, 0.0), p(0.0, 1.0, 2.0));
        add(p(0.0, 1.0, 0.0), p(0.0, 1.0, 2.0), p(2.0, 1.0, 0.0));
        for i in 0..40 {
            let y = 10.0 + i as f64;
            add(p(0.0, y, 0.0), p(2.0, y, 0.0), p(0.0, y, 2.0));
        }
        assert_eq!(book.items.len(), MIRROR_LIMIT);
        assert_eq!(book.items[0].faces.len(), 2);
        assert_eq!(book.items[0].area, 4.0);
        assert!(mirror_plane(WHITE, WHITE, WHITE).is_none());
    }

    #[test]
    fn reflection_flips_a_point_across_the_plane() {
        let up = V3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        };
        let eye = V3 {
            x: 0.0,
            y: 9.0,
            z: 0.0,
        };
        // The plane y = 3.
        let (plane, m) = reflection(up, -3.0, eye);
        assert_eq!(plane, [0.0, 1.0, 0.0, -3.0 - 0.025]);
        assert_eq!(m[5] * eye.y + m[13], -3.0);
        let (below, _) = reflection(up, -3.0, ZERO);
        assert_eq!(below[1], -1.0);
    }

    #[test]
    fn depth_becomes_distance_and_background_becomes_sky() {
        let f = effects(2, 2);
        let mut pixels = vec![0xff112233; 4];
        // The far plane, and a surface ten units away.
        let near = ((101.0 / 99.0 - 200.0 / 99.0 / 10.0 + 1.0) / 2.0) as f32;
        let mut depth = vec![1.0, near, near, 1.0];
        world_pass(&f, &plain_sky(), None, 0, &mut pixels, &mut depth);
        assert_eq!(pixels, [0x123456, 0xff332211, 0xff332211, 0x123456]);
        assert_eq!(depth[0], FAR_DEPTH);
        assert!((depth[1] - 10.0).abs() < 1e-3);
    }

    #[test]
    fn workers_match_a_single_thread() {
        let (pixels, depth) = frame(67 * 43);
        for mode in [CLAY, LINE_MODE, R_TECH, R_HAND, R_WATER, R_DUO] {
            let mut f = effects(67, 43);
            f.mode = mode;
            f.ao = 0.5;
            f.bloom = 0.4;
            f.aperture = 6.0;
            f.edge = 0.8;
            f.hand = mode == R_HAND;
            f.saturation = 1.2;
            let table = tone_table(mode, 1.05, 2, 1.0);
            let view = FrameView::new(&f, &pixels, &depth);
            let mut one = vec![0; pixels.len()];
            let mut many = one.clone();
            filter_pass(view, &table, 0, &mut one);
            filter_pass(view, &table, 7, &mut many);
            assert!(one == many && one.iter().all(|p| p >> 24 == 255));
        }
    }

    #[test]
    fn tone_only_frames_match_the_filter_path() {
        let (mut pixels, depth) = frame(31 * 9);
        let f = effects(31, 9);
        assert!(tone_curve_only(&f));
        let table = tone_table(f.mode, 1.3, 1, 0.9);
        let mut dest = vec![0; pixels.len()];
        let view = FrameView::new(&f, &pixels, &depth);
        filter_pass(view, &table, 0, &mut dest);
        tone_pass(&f, &table, 3, &mut pixels);
        assert!(pixels == dest);
    }

    #[test]
    fn neighbors_past_the_edge_are_clamped() {
        let (pixels, depth) = frame(12);
        let f = effects(4, 3);
        let view = FrameView::new(&f, &pixels, &depth);
        assert_eq!(view.offset_at(-5, -1), 0);
        assert_eq!(view.offset_at(i32::MAX, i32::MAX), 11);
        assert_eq!(view.offset_at(2, 1), 6);
        // Extreme hand-drawn offsets must stay inside the frame.
        view.border_weight(i32::MAX, i32::MIN, 4);
    }

    #[test]
    fn metering_ignores_the_background() {
        assert_eq!(metered_gain(&[0xffffff], &[FAR_DEPTH]), 1.0);
        assert_eq!(metered_gain(&[0xffffff], &[5.0]), 0.78);
        assert_eq!(metered_gain(&[0], &[5.0]), 1.72);
    }
}
