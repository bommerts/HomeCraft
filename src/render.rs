use crate::*;
unsafe fn diff(a: V3, b: V3) -> V3 {
    return V3 {
        x: a.x - b.x,
        y: a.y - b.y,
        z: a.z - b.z,
    };
}

unsafe fn tint(a: V3, b: V3) -> V3 {
    return V3 {
        x: a.x * b.x,
        y: a.y * b.y,
        z: a.z * b.z,
    };
}

unsafe fn vector3(j: *mut Json) -> V3 {
    return V3 {
        x: num(j, c"x".as_ptr().cast_mut()),
        y: num(j, c"y".as_ptr().cast_mut()),
        z: num(j, c"z".as_ptr().cast_mut()),
    };
}

unsafe fn component(a: V3, k: i32) -> f64 {
    return if k == 0 {
        a.x
    } else {
        (if k == 1 { a.y } else { a.z })
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Facet {
    pub p: V3,
    pub ab: V3,
    pub ac: V3,
    pub color: u32,
    pub map: i32,
    pub image: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Branch {
    pub lo: V3,
    pub hi: V3,
    pub first: i32,
    pub count: i32,
    pub second: i32,
    pub axis: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Lens {
    pub eye: V3,
    pub forward: V3,
    pub right: V3,
    pub up: V3,
    pub scale: f64,
    pub ortho: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Job {
    pub cancel: i32,
    pub completed: i32,
    pub next: i32,
    pub frames: i32,
    pub worker: *mut c_void,
    pub command: i32,
    pub width: i32,
    pub height: i32,
    pub samples: i32,
    pub bounces: i32,
    pub fps: i32,
    pub first_row: i32,
    pub rows: i32,
    pub capacity_rows: i32,
    pub output_first: i32,
    pub output_end: i32,
    pub strips: bool,
    pub path: *mut u16,
    pub options: *mut Json,
    pub walk: *mut Json,
    pub model: *mut Json,
    pub camera: *mut Json,
    pub render: *mut Json,
    pub ground: *mut TerrainField,
    pub sky: Sky,
    pub tone: i32,
    pub transmission: i32,
    pub sample: i32,
    pub limit: i32,
    pub environment: f64,
    pub lighting: f64,
    pub shadow: f64,
    pub aperture: f64,
    pub focus: f64,
    pub near_clip: f64,
    pub peak: f64,
    pub lamp_shadows: bool,
    pub hue_sin: f64,
    pub hue_cos: f64,
    pub saturation: f64,
    pub brightness: f64,
    pub reflect: bool,
    pub opaque: bool,
    pub only_backdrop: bool,
    pub denoising: bool,
    pub animated: bool,
    pub radiance: *mut f32,
    pub front: *mut u32,
    pub lock: _RTL_SRWLOCK,
    pub published: i32,
    pub view: i32,
    pub level: i32,
    pub exposure: f64,
    pub day: f64,
    pub sun: V3,
    pub lights: Lamps,
    pub lens: Lens,
    pub book: MaterialBook,
    pub faces: *mut Facet,
    tree: *mut Branch,
    pub count: i32,
    pub branches: i32,
    pub pixels: *mut u32,
    pub surfaces: *mut u32,
    pub filtered: *mut u32,
    pub failed: bool,
    pub success: bool,
}
const TRI_LIMIT: i32 = 1000000;
const GLASS_BIT: i32 = 16777216;
unsafe extern "C" fn collect(data: *mut c_void, a: V3, b: V3, c: V3, mut color0: u32) {
    let j: *mut Job = data as *mut Job;
    if ((*j).failed as i32) != 0 || load_shared(&raw mut (*j).cancel) != 0 {
        return;
    }
    let ab: V3 = diff(b, a);
    let ac: V3 = diff(c, a);
    let n: V3 = normal3(ab, ac);
    if dot3(n, n) < 1e-17f64 {
        return;
    }
    if ((*j).count >= TRI_LIMIT
        || !(fpclassify(2, 1, -1i32, -2i32, 0, (dot3(n, n) + dot3(a, a)) as f64) <= 0))
    {
        (*j).failed = true;
        return;
    }
    if ((*j).count % 8192) == 0 {
        (*j).faces = (resize(
            (*j).faces as *mut c_void,
            ((((*j).count as usize) + 8192usize) * size_of::<Facet>()),
        ) as *mut Facet);
    }
    let mut map: i32 = -1i32;
    let mut image: i32 = 0;
    if (color0 & 536870912u32) != 0 {
        color0 = 3749427u32;
    }
    if ((color0 & 1073741824u32) != 0 && ((color0 & 16777215u32) as i32) < (*j).book.count) {
        let ref_: *mut FinishRef = (*j)
            .book
            .refs
            .offset(((color0 & 16777215u32) as i32) as isize);
        let props: *mut Json = get((*ref_).owner, c"props".as_ptr().cast_mut());
        if (is(
            props,
            c"render".as_ptr().cast_mut(),
            c"image".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && (option(props, c"facesCamera".as_ptr().cast_mut(), true) as i32) != 0
            && strncmp(
                text((*ref_).owner, c"catalogId".as_ptr().cast_mut()),
                c"plant-".as_ptr().cast_mut(),
                6usize,
            ) == 0
        {
            image = ((color0 & 16777215u32) as i32) + 1;
        }
        map = (*ref_).map;
        color0 = (*ref_).rgb | (color0 & (GLASS_BIT as u32));
        if map >= 0 {
            let m: *mut MaterialMap = (*j).book.maps.offset(map as isize);
            if !(*m).prepared {
                prepare_map(
                    &raw mut (*j).book,
                    map,
                    (*j).model,
                    if strncmp(
                        text((*m).def, c"texture".as_ptr().cast_mut()),
                        c"asset:".as_ptr().cast_mut(),
                        6usize,
                    ) == 0
                    {
                        512
                    } else {
                        256
                    },
                    false,
                );
            }
            if (*m).opacity < 0.5f64 || (*m).transmission > 0.5f64 {
                color0 |= GLASS_BIT as u32;
            } else if (*surface_override(
                (*j).model,
                (*ref_).owner,
                &raw mut (*ref_).slot as *mut i8,
            )) != 0
            {
                color0 &= !(GLASS_BIT as u32);
            }
        }
    }
    if (*j).opaque {
        color0 &= !(GLASS_BIT as u32);
    }
    (*(*j).faces.offset({
        let place = &raw mut (*j).count;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Facet {
        p: a,
        ab: ab,
        ac: ac,
        color: color0,
        map: map,
        image: image,
    };
}

unsafe extern "C" fn glass(data: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    collect(data, a, b, c, rgb | (GLASS_BIT as u32));
}

unsafe fn enclose(branch: *mut Branch, q: V3) {
    if q.x < (*branch).lo.x {
        (*branch).lo.x = q.x;
    }
    if q.y < (*branch).lo.y {
        (*branch).lo.y = q.y;
    }
    if q.z < (*branch).lo.z {
        (*branch).lo.z = q.z;
    }
    if q.x > (*branch).hi.x {
        (*branch).hi.x = q.x;
    }
    if q.y > (*branch).hi.y {
        (*branch).hi.y = q.y;
    }
    if q.z > (*branch).hi.z {
        (*branch).hi.z = q.z;
    }
}

/* Split the longest centroid range, falling back to an even split for coincident triangles. */

unsafe fn build_tree(j: *mut Job, start: i32, n: i32, depth: i32) -> i32 {
    let ref_: i32 = {
        let place = &raw mut (*j).branches;
        let old = *place;
        *place += 1;
        old
    };
    let b: *mut Branch = (*j).tree.offset(ref_ as isize);
    let base: *mut Facet = (*j).faces.offset(start as isize);
    (*b) = Branch {
        lo: (*base).p,
        hi: (*base).p,
        first: start,
        count: n,
        ..zeroed()
    };
    let mut centers: Branch = Branch {
        lo: V3 {
            x: 1e+30f64,
            y: 1e+30f64,
            z: 1e+30f64,
        },
        hi: V3 {
            x: -1e+30f64,
            y: -1e+30f64,
            z: -1e+30f64,
        },
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let t: *mut Facet = base.offset(i as isize);
                enclose(b, (*t).p);
                enclose(b, plus((*t).p, (*t).ab));
                enclose(b, plus((*t).p, (*t).ac));
                enclose(
                    &raw mut centers,
                    plus(times((*t).p, 3.0f64), plus((*t).ab, (*t).ac)),
                );
            }
            i += 1;
        }
    }
    if n <= 8 || depth >= 36 || load_shared(&raw mut (*j).cancel) != 0 {
        return ref_;
    }
    let size: V3 = diff(centers.hi, centers.lo);
    let k: i32 = {
        let value = if size.x > size.y {
            (if size.x > size.z { 0 } else { 2 })
        } else {
            (if size.y > size.z { 1 } else { 2 })
        };
        (*b).axis = value;
        value
    };
    let mid: f64 = component(plus(centers.lo, centers.hi), k) / 2.0f64;
    let mut left: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let t: Facet = *base.offset(i as isize);
                let at0: f64 = component(t.p, k) * 3.0f64 + component(t.ab, k) + component(t.ac, k);
                if at0 < mid {
                    (*base.offset(i as isize)) = *base.offset(left as isize);
                    (*base.offset({
                        let place = &raw mut left;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = t;
                }
            }
            i += 1;
        }
    }
    if left < n / 16 + 1 || left >= n - n / 16 {
        left = n / 2;
    }
    (*b).count = 0;
    (*b).first = build_tree(j, start, left, depth + 1);
    (*b).second = build_tree(j, start + left, n - left, depth + 1);
    return ref_;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Ray {
    pub origin: V3,
    pub dir: V3,
}
unsafe fn slab_hit(a: f64, b: f64, inv: f64, lo: *mut f64, hi: *mut f64) -> bool {
    let mut x: f64 = a * inv;
    let mut y: f64 = b * inv;
    if x > y {
        let t: f64 = x;
        x = y;
        y = t;
    }
    if x > (*lo) {
        (*lo) = x;
    }
    if y < (*hi) {
        (*hi) = y;
    }
    return (*hi) >= (*lo);
}

unsafe fn inverse(x: f64) -> f64 {
    return if fabs(x) < 1e-18f64 {
        copysign(1e+18f64, x)
    } else {
        (1.0f64 / x)
    };
}

unsafe fn hit(j: *mut Job, ray: Ray, range: *mut f64, shadow: bool) -> *mut Facet {
    let mut stack: [i32; 40] = [0; 40];
    let mut top: i32 = 1;
    let dir: V3 = ray.dir;
    let o: V3 = ray.origin;
    let inv: V3 = V3 {
        x: inverse(dir.x),
        y: inverse(dir.y),
        z: inverse(dir.z),
    };
    let mut best: *mut Facet = null_mut::<Facet>();
    'cycle1: while top != 0 {
        let b: *mut Branch = (*j).tree.offset(*(&raw mut stack as *mut i32).offset({
            let place = &raw mut top;
            *place -= 1;
            *place
        }
            as isize) as isize);
        let mut lo: f64 = 5e-05f64;
        let mut hi: f64 = *range;
        if !slab_hit(
            (*b).lo.x - o.x,
            (*b).hi.x - o.x,
            inv.x,
            &raw mut lo,
            &raw mut hi,
        ) || !slab_hit(
            (*b).lo.y - o.y,
            (*b).hi.y - o.y,
            inv.y,
            &raw mut lo,
            &raw mut hi,
        ) || !slab_hit(
            (*b).lo.z - o.z,
            (*b).hi.z - o.z,
            inv.z,
            &raw mut lo,
            &raw mut hi,
        ) {
            {
                continue 'cycle1;
            }
        }
        if (*b).count == 0 {
            let back: bool = component(dir, (*b).axis) < 0.0f64;
            (*(&raw mut stack as *mut i32).offset({
                let place = &raw mut top;
                let old = *place;
                *place += 1;
                old
            } as isize)) = if (back as i32) != 0 {
                (*b).first
            } else {
                (*b).second
            };
            (*(&raw mut stack as *mut i32).offset({
                let place = &raw mut top;
                let old = *place;
                *place += 1;
                old
            } as isize)) = if (back as i32) != 0 {
                (*b).second
            } else {
                (*b).first
            };
            {
                continue 'cycle1;
            }
        }
        {
            let mut k: i32 = 0;
            'cycle2: while k < (*b).count {
                {
                    let t: *mut Facet = (*j).faces.offset(((*b).first + k) as isize);
                    if (shadow as i32) != 0 && ((*t).color & (GLASS_BIT as u32)) != 0 {
                        {
                            k += 1;
                            continue 'cycle2;
                        }
                    }
                    let p: V3 = normal3(dir, (*t).ac);
                    let det: f64 = dot3((*t).ab, p);
                    if fabs(det) < 1e-11f64 {
                        {
                            k += 1;
                            continue 'cycle2;
                        }
                    }
                    let r: V3 = diff(o, (*t).p);
                    let u: f64 = dot3(r, p) / det;
                    if u < 0.0f64 || u > 1.0f64 {
                        {
                            k += 1;
                            continue 'cycle2;
                        }
                    }
                    let q: V3 = normal3(r, (*t).ab);
                    let v0: f64 = dot3(dir, q) / det;
                    if v0 < 0.0f64 || u + v0 > 1.0f64 {
                        {
                            k += 1;
                            continue 'cycle2;
                        }
                    }
                    let d: f64 = dot3((*t).ac, q) / det;
                    if d <= 5e-05f64 || d >= (*range) {
                        {
                            k += 1;
                            continue 'cycle2;
                        }
                    }
                    if shadow {
                        return t;
                    }
                    best = t;
                    (*range) = d;
                }
                k += 1;
            }
        }
    }
    return best;
}

unsafe fn random01(state: *mut u32) -> f64 {
    let mut x: u32 = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    (*state) = x;
    return (x as f64) * (1.0f64 / 4294967296.0f64);
}

unsafe fn random_direction(state: *mut u32) -> V3 {
    let a: f64 = random01(state) * 2.0f64 * 3.141592653589793f64;
    let y: f64 = random01(state) * 2.0f64 - 1.0f64;
    let r: f64 = sqrt(1.0f64 - y * y);
    return V3 {
        x: r * cos(a),
        y: y,
        z: r * sin(a),
    };
}

unsafe fn sky(j: *mut Job, ray: V3) -> V3 {
    let z: f64 = fmax(1e-08f64, dot3((*j).lens.forward, ray));
    let k: f64 = 0.5f64 / (z * fmax(0.001f64, (*j).lens.scale));
    let u: f64 =
        0.5f64 + (k * dot3(ray, (*j).lens.right) * ((*j).height as f64)) / ((*j).width as f64);
    let v0: f64 = 0.5f64 - k * dot3(ray, (*j).lens.up);
    let c: V3 = sky_color(&raw mut (*j).sky, ray, u, v0);
    return times(tint(c, c), (*j).environment);
}

unsafe fn rgb_vector(c: u32) -> V3 {
    return V3 {
        x: (((c >> 16) & 255u32) as f64) / 255.0f64,
        y: (((c >> 8) & 255u32) as f64) / 255.0f64,
        z: ((c & 255u32) as f64) / 255.0f64,
    };
}

unsafe fn raised_normal(m: *mut MaterialMap, n: V3, uv: V) -> V3 {
    let du: f64 = 1.0f64 / ((*m).width as f64);
    let dv: f64 = 1.0f64 / ((*m).height as f64);
    let u: f64 =
        texture_height(m, add(uv, v(du, 0.0f64))) - texture_height(m, sub(uv, v(du, 0.0f64)));
    let t: f64 =
        texture_height(m, add(uv, v(0.0f64, dv))) - texture_height(m, sub(uv, v(0.0f64, dv)));
    let tx: V3 = if fabs(n.y) > 0.9999f64 {
        V3 {
            x: 1.0f64,
            y: 0.0f64,
            z: 0.0f64,
        }
    } else {
        normalized(V3 {
            x: n.z,
            y: 0.0f64,
            z: -n.x,
        })
    };
    let ty: V3 = if fabs(n.y) > 0.9999f64 {
        V3 {
            x: 0.0f64,
            y: 0.0f64,
            z: -1i32 as f64,
        }
    } else {
        normal3(n, tx)
    };
    let gradient: V = rotate(v(-u, t), (*m).angle);
    return normalized(plus(
        n,
        times(
            plus(times(tx, gradient.x), times(ty, gradient.y)),
            (*m).bump * 1.8f64,
        ),
    ));
}

unsafe fn radiance(j: *mut Job, mut ray: Ray, seed: *mut u32, surface_id: *mut u32) -> V3 {
    let mut flux: V3 = V3 {
        x: 1.0f64,
        y: 1.0f64,
        z: 1.0f64,
    };
    let mut sum: V3 = zeroed::<V3>();
    let mut panes: i32 = 0;
    {
        let mut bounce: i32 = 0;
        'cycle1: while bounce <= (*j).bounces {
            let mut d: f64 = 1000000000000.0f64;
            let facet: *mut Facet = hit(j, ray, &raw mut d, false);
            let mut n: V3 = zeroed::<V3>();
            let mut albedo: V3 = zeroed::<V3>();
            let map: *mut MaterialMap = (if !facet.is_null() && (*facet).map >= 0 {
                (*j).book.maps.offset((*facet).map as isize)
            } else {
                null_mut::<MaterialMap>()
            });
            if facet.is_null() {
                return plus(sum, tint(flux, sky(j, ray.dir)));
            }
            {
                n = normalized(normal3((*facet).ab, (*facet).ac));
                let surface: V3 = plus(ray.origin, times(ray.dir, d));
                let mut rgb: u32 = (*facet).color & 16777215u32;
                let mut opacity: f64 = if !map.is_null() {
                    (*map).opacity
                } else {
                    1.0f64
                };
                if !map.is_null() && !(*map).pixels.is_null() {
                    let uv: V = if ((*map).flame as i32) != 0 {
                        card_uv(
                            surface,
                            n,
                            (*facet).p,
                            plus((*facet).p, (*facet).ab),
                            plus((*facet).p, (*facet).ac),
                        )
                    } else {
                        texture_uv(map, surface, n)
                    };
                    let pixel: u32 = texture_color(map, uv);
                    rgb = pixel & 16777215u32;
                    opacity *= ((pixel >> 24) as f64) / 255.0f64;
                    if (*map).bump > 0.0f64 {
                        n = raised_normal(map, n, uv);
                    }
                }
                if dot3(n, ray.dir) > 0.0f64 {
                    n = times(n, -1i32 as f64);
                }
                let mut pass: f64 = 1.0f64
                    - opacity
                        * (1.0f64
                            - (if !map.is_null() {
                                (*map).transmission
                            } else {
                                0.0f64
                            }));
                if (((*facet).color & (GLASS_BIT as u32)) != 0 && pass < 0.01f64) {
                    pass = 1.0f64;
                }
                if ((*j).opaque as i32) != 0 && !map.is_null() && (*map).transmission > 0.0f64 {
                    pass = 0.0f64;
                }
                if pass > 0.0f64
                    && panes < (*j).transmission
                    && (pass >= 1.0f64 || random01(seed) < pass)
                {
                    panes += 1;
                    let reflect: f64 = 0.04f64 + 0.9f64 * pow(1.0f64 + dot3(ray.dir, n), 5.0f64);
                    if (((*j).reflect as i32) != 0
                        && opacity > 0.01f64
                        && ((*j).samples > 1 || !(*j).radiance.is_null())
                        && random01(seed) < reflect)
                    {
                        ray.dir = diff(ray.dir, times(n, 2.0f64 * dot3(n, ray.dir)));
                    } else if opacity > 0.01f64 {
                        flux = tint(
                            flux,
                            plus(
                                V3 {
                                    x: 0.8f64,
                                    y: 0.8f64,
                                    z: 0.8f64,
                                },
                                times(rgb_vector(rgb), 0.2f64),
                            ),
                        );
                    }
                    ray.origin = plus(surface, times(ray.dir, 0.0003f64));
                    {
                        continue 'cycle1;
                    }
                }
                if !map.is_null() && (*map).glow > 0.0f64 {
                    sum = plus(
                        sum,
                        times(tint(flux, rgb_vector((*map).light)), (*map).glow),
                    );
                }
                if !surface_id.is_null() && bounce == 0 {
                    let normal: u32 = (((round((n.x + 1.0f64) * 31.0f64) as u32)
                        | ((round((n.y + 1.0f64) * 31.0f64) as u32) << 6))
                        | ((round((n.z + 1.0f64) * 31.0f64) as u32) << 12));
                    (*surface_id) = 2u32 + ((rgb * 2654435761u32) ^ normal);
                }
                albedo = rgb_vector(rgb);
                albedo = tint(albedo, albedo);
            }
            let p: V3 = plus(plus(ray.origin, times(ray.dir, d)), times(n, 0.0003f64));
            if (((*j).reflect as i32) != 0 && !map.is_null() && (*map).rough < 0.95f64) {
                let gloss: f64 = clamp(
                    (1.0f64 - (*map).rough) * (0.055f64 + (*map).metal * 0.945f64),
                    0.0f64,
                    1.0f64,
                );
                let direction: V3 = diff(ray.dir, times(n, 2.0f64 * dot3(n, ray.dir)));
                if bounce < (*j).bounces && random01(seed) < gloss {
                    flux = tint(
                        flux,
                        plus(
                            times(
                                V3 {
                                    x: 1.0f64,
                                    y: 1.0f64,
                                    z: 1.0f64,
                                },
                                1.0f64 - (*map).metal,
                            ),
                            times(albedo, (*map).metal),
                        ),
                    );
                    ray = Ray {
                        origin: p,
                        dir: normalized(plus(
                            direction,
                            times(random_direction(seed), (*map).rough * (*map).rough),
                        )),
                    };
                    if dot3(ray.dir, n) <= 0.0f64 {
                        ray.dir = direction;
                    }
                    bounce += 1;
                    {
                        continue 'cycle1;
                    }
                }
                if bounce == (*j).bounces && gloss > 0.01f64 {
                    let mut environment: V3 = sky(j, direction);
                    let specular: f64 = pow(
                        fmax(0.0f64, dot3((*j).sun, direction)),
                        4.0f64 + 124.0f64 * (1.0f64 - (*map).rough),
                    );
                    environment = plus(
                        environment,
                        times(
                            V3 {
                                x: 1.0f64,
                                y: 0.93f64,
                                z: 0.81f64,
                            },
                            specular * (*j).day,
                        ),
                    );
                    sum = plus(sum, times(tint(flux, environment), gloss));
                    albedo = times(albedo, 1.0f64 - gloss);
                }
            }
            flux = tint(flux, albedo);
            {
                let mut i: i32 = 0;
                'cycle2: while i < (*j).lights.count {
                    {
                        let l: Lamp = *(&raw mut (*j).lights.lamps as *mut Lamp).offset(i as isize);
                        let delta: V3 = diff(l.point, p);
                        let d2: f64 = dot3(delta, delta);
                        if d2 < 1e-05f64 || d2 >= l.range * l.range {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        let distance: f64 = sqrt(d2);
                        let dir: V3 = times(delta, 1.0f64 / distance);
                        let mut facing: f64 = dot3(n, dir);
                        if facing <= 0.0f64 {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        if l.spot {
                            let dot: f64 = -dot3(dir, l.dir);
                            if dot <= l.cosine {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let edge: f64 = clamp(
                                (dot - l.cosine) / fmax(1e-05f64, l.dropoff * (1.0f64 - l.cosine)),
                                0.0f64,
                                1.0f64,
                            );
                            facing *= edge * edge * (3.0f64 - 2.0f64 * edge);
                        }
                        let mut far_lamp: f64 = distance - 0.001f64;
                        if (l.shadows as i32) != 0
                            && ((*j).lamp_shadows as i32) != 0
                            && !hit(
                                j,
                                Ray {
                                    origin: p,
                                    dir: dir,
                                },
                                &raw mut far_lamp,
                                true,
                            )
                            .is_null()
                        {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        let a: f64 = d2 / (l.range * l.range);
                        let t: f64 = 1.0f64 - a * a;
                        let gain: f64 = (facing * t * t * l.gain) / fmax(9.0f64, d2);
                        sum = plus(sum, times(tint(flux, l.rgb), gain));
                    }
                    i += 1;
                }
            }
            let mut sun: V3 = (*j).sun;
            if (*j).samples > 1 || !(*j).radiance.is_null() {
                sun = normalized(plus(sun, times(random_direction(seed), 0.00465f64)));
            }
            let mut light: f64 = dot3(sun, n);
            let mut far0: f64 = 1000000000000.0f64;
            if light > 0.0f64 && sun.y > 0.0f64 && !(*j).only_backdrop {
                if (*j).shadow > 0.0f64
                    && !hit(
                        j,
                        Ray {
                            origin: p,
                            dir: sun,
                        },
                        &raw mut far0,
                        true,
                    )
                    .is_null()
                {
                    light *= 1.0f64 - (*j).shadow;
                }
                let gain: f64 = (light * 1.85f64 * (*j).sky.intensity) / 2.6f64;
                sum = plus(
                    sum,
                    times(
                        tint(
                            flux,
                            tint(
                                (*j).sky.tint,
                                V3 {
                                    x: 1.0f64,
                                    y: 0.93f64,
                                    z: 0.81f64,
                                },
                            ),
                        ),
                        gain,
                    ),
                );
            }
            if {
                let place = &raw mut bounce;
                let old = *place;
                *place += 1;
                old
            } == (*j).bounces
            {
                let fill: f64 =
                    (0.06f64 + 0.51f64 * (*j).day) * (0.8f64 + 0.2f64 * n.y) * (*j).lighting;
                sum = plus(sum, times(flux, fill));
                break 'cycle1;
            }
            sum = plus(sum, times(flux, 0.065f64 * (*j).lighting));
            ray = Ray {
                origin: p,
                dir: normalized(plus(n, random_direction(seed))),
            };
        }
    }
    return sum;
}

unsafe fn channel(x: f64, tone: i32) -> i32 {
    return (255.0f64 * sqrt(film_curve(x, tone)) + 0.5f64) as i32;
}

unsafe fn display_color(j: *mut Job, mut rgb: V3) -> u32 {
    if (*j).saturation != 1.0f64 || (*j).hue_sin != 0.0f64 || (*j).hue_cos != 1.0f64 {
        let val: f64 = dot3(
            rgb,
            V3 {
                x: 0.299f64,
                y: 0.587f64,
                z: 0.114f64,
            },
        );
        let a: f64 = (rgb.z - val) * 0.565f64;
        let b: f64 = (rgb.x - val) * 0.713f64;
        let u: f64 = (*j).saturation * (a * (*j).hue_cos - b * (*j).hue_sin);
        let v0: f64 = (*j).saturation * (b * (*j).hue_cos + a * (*j).hue_sin);
        rgb = V3 {
            x: val + 1.403f64 * v0,
            y: val - 0.344f64 * u - 0.714f64 * v0,
            z: val + 1.77f64 * u,
        };
    }
    rgb = times(rgb, (*j).brightness);
    return ((((channel(rgb.x, (*j).tone) << 16) | (channel(rgb.y, (*j).tone) << 8))
        | channel(rgb.z, (*j).tone)) as u32);
}

unsafe fn primary(j: *mut Job, x: f64, y: f64) -> Ray {
    let l: Lens = (*j).lens;
    if (*j).command == PANORAMA_FILE {
        let a: f64 = ((2.0f64 * x) / ((*j).width as f64) - 1.0f64) * 3.141592653589793f64;
        let p: f64 = (0.5f64 - y / ((*j).height as f64)) * 3.141592653589793f64;
        let mut d: V3 = plus(
            times(l.forward, cos(a) * cos(p)),
            times(l.right, sin(a) * cos(p)),
        );
        d.y = sin(p);
        return Ray {
            origin: l.eye,
            dir: d,
        };
    }
    let offset: V3 = plus(
        times(
            l.right,
            ((2.0f64 * x - ((*j).width as f64)) * l.scale) / ((*j).height as f64),
        ),
        times(
            l.up,
            ((((*j).height as f64) - 2.0f64 * y) * l.scale) / ((*j).height as f64),
        ),
    );
    if l.ortho {
        return Ray {
            origin: plus(l.eye, offset),
            dir: l.forward,
        };
    }
    return Ray {
        origin: l.eye,
        dir: normalized(plus(l.forward, offset)),
    };
}

unsafe extern "C" fn compare_lum(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = *(a as *mut f64);
    let y: f64 = *(b as *mut f64);
    return (((x > y) as i32) - ((x < y) as i32));
}

// Take the geometric mean below the brightest two percent. The light
// meter and the sample clamp use the same scene brightness.

#[no_mangle]
pub unsafe extern "C" fn trace_exposure(values: *mut f64, count0: i32, limit: *mut f64) -> f64 {
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count0 {
            if (fpclassify(2, 1, -1i32, -2i32, 0, *values.offset(i as isize) as f64) <= 0) {
                (*values.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = fmax(*values.offset(i as isize), 1e-05f64);
            }
            i += 1;
        }
    }
    if n == 0 {
        (*limit) = 8.0f64;
        return 1.0f64;
    }
    qsort(
        values as *mut c_void,
        n as usize,
        size_of::<f64>(),
        compare_lum as *mut c_void,
    );
    n = fmax(1.0f64, floor((n as f64) * 0.98f64)) as i32;
    let mut sum: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            sum += log(*values.offset(i as isize));
            i += 1;
        }
    }
    let avg: f64 = exp(sum / (n as f64));
    (*limit) = clamp(avg * 12.0f64, 0.6f64, 16.0f64);
    return clamp(
        (0.2f64
            * (if avg < 0.02f64 {
                pow(avg / 0.02f64, 0.25f64)
            } else {
                1.0f64
            }))
            / avg,
        0.05f64,
        24.0f64,
    );
}

unsafe fn luminance(v0: V3) -> f64 {
    return dot3(
        v0,
        V3 {
            x: 0.2126f64,
            y: 0.7152f64,
            z: 0.0722f64,
        },
    );
}

unsafe fn meter_scene(j: *mut Job) {
    let mut values: [f64; 1024] = [0.0; 1024];
    let mut seed: u32 = 7879u32;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[f64; 1024]>() / size_of::<f64>()) as i32)) {
            {
                if load_shared(&raw mut (*j).cancel) != 0 {
                    return;
                }
                let mut ray: Ray = primary(
                    j,
                    ((((i % 32) as f64) + 0.5f64) * ((*j).width as f64)) / 32.0f64,
                    ((((i / 32) as f64) + 0.5f64) * ((*j).height as f64)) / 32.0f64,
                );
                if (*j).near_clip > 0.0f64 && (*j).command != PANORAMA_FILE {
                    ray.origin = plus(
                        ray.origin,
                        times(
                            ray.dir,
                            (*j).near_clip / fmax(0.001f64, dot3(ray.dir, (*j).lens.forward)),
                        ),
                    );
                }
                (*(&raw mut values as *mut f64).offset(i as isize)) =
                    luminance(radiance(j, ray, &raw mut seed, null_mut::<u32>()));
            }
            i += 1;
        }
    }
    let gain: f64 = trace_exposure(
        &raw mut values as *mut f64,
        ((size_of::<[f64; 1024]>() / size_of::<f64>()) as i32),
        &raw mut (*j).peak,
    );
    if flag((*j).render, c"autoExposure".as_ptr().cast_mut()) {
        (*j).exposure *= gain;
    }
}

unsafe extern "C" fn scanlines(data: *mut c_void) -> u32 {
    let j: *mut Job = data as *mut Job;
    'cycle1: loop {
        let row: i32 = _InterlockedIncrement(&raw mut (*j).next) - 1;
        if row >= (*j).rows || load_shared(&raw mut (*j).cancel) != 0 {
            break 'cycle1;
        }
        let y: i32 = row + (*j).first_row;
        {
            let mut x: i32 = 0;
            while x < (*j).width {
                {
                    let index: i32 = row * (*j).width + x;
                    let mut seed: u32 = (((y * (*j).width + x) as u32) + 1u32) * 2654435761u32
                        + ((*j).sample as u32) * 2246822519u32;
                    let mut rgb: V3 = zeroed::<V3>();
                    {
                        let mut s: i32 = 0;
                        while s < (*j).samples {
                            {
                                if (s & 15) == 0 && load_shared(&raw mut (*j).cancel) != 0 {
                                    return 0u32;
                                }
                                let vary: bool = ((*j).samples > 1
                                    || (*j).radiance != (null_mut::<c_void>() as *mut f32));
                                let a: f64 = if (vary as i32) != 0 {
                                    random01(&raw mut seed)
                                } else {
                                    0.5f64
                                };
                                let b: f64 = if (vary as i32) != 0 {
                                    random01(&raw mut seed)
                                } else {
                                    0.5f64
                                };
                                let mut ray: Ray = primary(j, (x as f64) + a, (y as f64) + b);
                                let mut front: f64 =
                                    fmax(0.001f64, dot3(ray.dir, (*j).lens.forward));
                                if (*j).aperture > 0.0f64
                                    && (vary as i32) != 0
                                    && !(*j).lens.ortho
                                    && (*j).command != PANORAMA_FILE
                                {
                                    let focus: V3 =
                                        plus(ray.origin, times(ray.dir, (*j).focus / front));
                                    let angle: f64 =
                                        random01(&raw mut seed) * 2.0f64 * 3.141592653589793f64;
                                    let r: f64 = sqrt(random01(&raw mut seed)) * (*j).aperture;
                                    ray.origin = plus(
                                        ray.origin,
                                        plus(
                                            times((*j).lens.right, r * cos(angle)),
                                            times((*j).lens.up, r * sin(angle)),
                                        ),
                                    );
                                    ray.dir = normalized(diff(focus, ray.origin));
                                    front = fmax(0.001f64, dot3(ray.dir, (*j).lens.forward));
                                }
                                if (*j).near_clip > 0.0f64 && (*j).command != PANORAMA_FILE {
                                    ray.origin =
                                        plus(ray.origin, times(ray.dir, (*j).near_clip / front));
                                }
                                let mut c: V3 = radiance(
                                    j,
                                    ray,
                                    &raw mut seed,
                                    (if !(*j).surfaces.is_null() && s == 0 {
                                        (*j).surfaces.offset(index as isize)
                                    } else {
                                        null_mut::<u32>()
                                    }),
                                );
                                let energy: f64 = luminance(c);
                                if (*j).peak > 0.0f64 && energy > (*j).peak {
                                    c = times(c, (*j).peak / energy);
                                }
                                rgb = plus(rgb, c);
                            }
                            s += 1;
                        }
                    }
                    if !(*j).radiance.is_null() {
                        let acc: *mut f32 =
                            (*j).radiance.offset(((index as usize) * 3usize) as isize);
                        *acc.offset(0isize) += rgb.x as f32;
                        *acc.offset(1isize) += rgb.y as f32;
                        *acc.offset(2isize) += rgb.z as f32;
                        rgb = times(
                            V3 {
                                x: *acc.offset(0isize) as f64,
                                y: *acc.offset(1isize) as f64,
                                z: *acc.offset(2isize) as f64,
                            },
                            (*j).exposure / (((*j).sample + 1) as f64),
                        );
                    } else {
                        rgb = times(rgb, (*j).exposure / ((*j).samples as f64));
                    }
                    (*(*j).pixels.offset(index as isize)) = display_color(j, rgb);
                    if (x & 31) == 31 && load_shared(&raw mut (*j).cancel) != 0 {
                        return 0u32;
                    }
                }
                x += 1;
            }
        }
        if y >= (*j).output_first && y < (*j).output_end {
            _InterlockedIncrement(&raw mut (*j).completed);
        }
    }
    return 0u32;
}

unsafe fn render_frame(j: *mut Job) {
    let mut pool: [*mut c_void; 15] = [null_mut::<c_void>(); 15];
    let mut n: u32 = 0u32;
    let processors: u32 = GetActiveProcessorCount(65535u16);
    (*j).next = 0;
    if !(*j).surfaces.is_null() {
        memset(
            (*j).surfaces as *mut c_void,
            0,
            (((*j).width as usize) * ((*j).rows as usize) * size_of::<u32>()),
        );
    }
    'cycle1: while (n + 1u32 < processors
        && n < (((size_of::<[*mut c_void; 15]>() / size_of::<*mut c_void>()) as i32) as u32))
    {
        (*(&raw mut pool as *mut *mut c_void).offset(n as isize)) = (_beginthreadex(
            null_mut::<c_void>(),
            0u32,
            scanlines as *mut c_void,
            j as *mut c_void,
            0u32,
            null_mut::<u32>(),
        ) as *mut c_void);
        if (*(&raw mut pool as *mut *mut c_void).offset(n as isize)).is_null() {
            break 'cycle1;
        }
        n += 1;
    }
    scanlines(j as *mut c_void);
    if n != 0 {
        WaitForMultipleObjects(n, &raw mut pool as *mut *mut c_void, 1, 4294967295u32);
    }
    {
        let mut i: u32 = 0u32;
        while i < n {
            CloseHandle(*(&raw mut pool as *mut *mut c_void).offset(i as isize));
            i += 1;
        }
    }
}

/* Smooth low-sample indirect light across coplanar surfaces. The material,
normal and local color difference keep silhouettes and shadow edges sharp. */

unsafe fn denoise(j: *mut Job) {
    if (*j).surfaces.is_null() || load_shared(&raw mut (*j).cancel) != 0 {
        return;
    }
    let w: i32 = (*j).width;
    let h: i32 = (*j).rows;
    if (*j).filtered.is_null() {
        (*j).filtered = (resize(
            null_mut::<c_void>(),
            ((w as usize) * ((*j).capacity_rows as usize) * size_of::<u32>()),
        ) as *mut u32);
    }
    let out: *mut u32 = (*j).filtered;
    {
        let mut y: i32 = 0;
        while y < h && load_shared(&raw mut (*j).cancel) == 0 {
            {
                {
                    let mut x: i32 = 0;
                    'cycle2: while x < w {
                        {
                            let i: i32 = y * w + x;
                            let key: u32 = *(*j).surfaces.offset(i as isize);
                            let p: u32 = *(*j).pixels.offset(i as isize);
                            if key == 0 {
                                (*out.offset(i as isize)) = p;
                                {
                                    x += 1;
                                    continue 'cycle2;
                                }
                            }
                            let r: i32 = ((p >> 16) & 255u32) as i32;
                            let g: i32 = ((p >> 8) & 255u32) as i32;
                            let b: i32 = (p & 255u32) as i32;
                            let mut red: i32 = 0;
                            let mut green: i32 = 0;
                            let mut blue: i32 = 0;
                            let mut total: i32 = 0;
                            {
                                let mut dy: i32 = -2i32;
                                'cycle3: while dy <= 2 {
                                    {
                                        if y + dy < 0 || y + dy >= h {
                                            {
                                                dy += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        {
                                            let mut dx: i32 = -2i32;
                                            'cycle4: while dx <= 2 {
                                                {
                                                    let mut col: i32 = x + dx;
                                                    if (*j).command == PANORAMA_FILE {
                                                        col = (col + w) % w;
                                                    } else if col < 0 || col >= w {
                                                        {
                                                            dx += 1;
                                                            continue 'cycle4;
                                                        }
                                                    }
                                                    let q: i32 = (y + dy) * w + col;
                                                    if (*(*j).surfaces.offset(q as isize)) != key {
                                                        {
                                                            dx += 1;
                                                            continue 'cycle4;
                                                        }
                                                    }
                                                    let other: u32 =
                                                        *(*j).pixels.offset(q as isize);
                                                    let a: i32 = ((other >> 16) & 255u32) as i32;
                                                    let c: i32 = ((other >> 8) & 255u32) as i32;
                                                    let d: i32 = (other & 255u32) as i32;
                                                    let delta: i32 =
                                                        abs(a - r) + abs(c - g) + abs(d - b);
                                                    if delta > 140 {
                                                        {
                                                            dx += 1;
                                                            continue 'cycle4;
                                                        }
                                                    }
                                                    let weight: i32 = (4 - abs(dx))
                                                        * (4 - abs(dy))
                                                        * (141 - delta);
                                                    red += weight * a;
                                                    green += weight * c;
                                                    blue += weight * d;
                                                    total += weight;
                                                }
                                                dx += 1;
                                            }
                                        }
                                    }
                                    dy += 1;
                                }
                            }
                            (*out.offset(i as isize)) = (((((red / total) << 16)
                                | ((green / total) << 8))
                                | (blue / total))
                                as u32);
                        }
                        x += 1;
                    }
                }
            }
            y += 1;
        }
    }
    (*j).filtered = (*j).pixels;
    (*j).pixels = out;
}

// Two rows on each side let the denoiser use the same neighborhood at a
// strip boundary. Ray directions and noise seeds stay in image coordinates.

unsafe extern "C" fn trace_rows(source: *mut c_void, y: i32, lines: i32) -> *mut u8 {
    let j: *mut Job = source as *mut Job;
    if load_shared(&raw mut (*j).cancel) != 0 {
        return null_mut::<u8>();
    }
    let pad: i32 = if !(*j).surfaces.is_null() { 2 } else { 0 };
    (*j).output_first = y;
    (*j).output_end = y + lines;
    (*j).first_row = if y > pad { (y - pad) } else { 0 };
    let end: i32 = y + lines + pad;
    (*j).rows = (if end > (*j).height { (*j).height } else { end }) - (*j).first_row;
    if (*j).rows > (*j).capacity_rows {
        return null_mut::<u8>();
    }
    render_frame(j);
    denoise(j);
    return (if load_shared(&raw mut (*j).cancel) != 0 {
        null_mut::<u8>()
    } else {
        ((*j)
            .pixels
            .offset((((y - (*j).first_row) as usize) * ((*j).width as usize)) as isize)
            as *mut u8)
    });
}

/* Interpolate by distance along a centripetal Catmull-Rom curve. */

unsafe fn aim(j: *mut Job, pos: V3, target: V3, fov: f64, ortho: bool) {
    let mut forward: V3 = diff(target, pos);
    if (*j).command == PANORAMA_FILE {
        forward.y = 0.0f64;
    }
    forward = normalized(forward);
    if dot3(forward, forward) < 0.5f64 {
        forward = V3 {
            x: 0.0f64,
            y: 0.0f64,
            z: -1i32 as f64,
        };
    }
    let mut right: V3 = normalized(normal3(
        forward,
        V3 {
            x: 0.0f64,
            y: 1.0f64,
            z: 0.0f64,
        },
    ));
    if dot3(right, right) < 0.5f64 {
        right = V3 {
            x: 1.0f64,
            y: 0.0f64,
            z: 0.0f64,
        };
    }
    (*j).lens = Lens {
        eye: pos,
        forward: forward,
        right: right,
        up: normal3(right, forward),
        scale: if (ortho as i32) != 0 {
            (fov / 2.0f64)
        } else {
            tan((clamp(fov, 10.0f64, 130.0f64) * (3.141592653589793f64 / 180.0f64)) / 2.0f64)
        },
        ortho: ortho,
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PointerRay {
    pub ray: Ray,
    pub distance: f64,
    pub clip: f64,
    pub surface: u32,
    pub normal: V3,
    pub member: *mut Timber,
    pub nearest: Timber,
    pub wood: bool,
    pub far_clip: f64,
}
unsafe extern "C" fn closest_model(data: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    let mouse: *mut PointerRay = data as *mut PointerRay;
    if (rgb & 134217728u32) != 0
        || (((*mouse).surface & 268435456u32) != 0 && (rgb & 268435456u32) == 0)
    {
        return;
    }
    let ab: V3 = diff(b, a);
    let ac: V3 = diff(c, a);
    let p: V3 = normal3((*mouse).ray.dir, ac);
    let det: f64 = dot3(ab, p);
    if fabs(det) < 1e-12f64 {
        return;
    }
    let r: V3 = diff((*mouse).ray.origin, a);
    let q: V3 = normal3(r, ab);
    let u: f64 = dot3(r, p) / det;
    let v0: f64 = dot3((*mouse).ray.dir, q) / det;
    if u < 0.0f64 || v0 < 0.0f64 || u + v0 > 1.0f64 {
        return;
    }
    let d: f64 = dot3(ac, q) / det;
    let bound: f64 = if (rgb & 268435456u32) != 0 && ((*mouse).surface & 268435456u32) == 0 {
        (*mouse).far_clip
    } else {
        (*mouse).distance
    };
    if d > (*mouse).clip && d < bound {
        (*mouse).distance = d;
        (*mouse).surface = rgb;
        (*mouse).wood = ((*mouse).member != (null_mut::<c_void>() as *mut Timber));
        if !(*mouse).member.is_null() {
            (*mouse).nearest = *(*mouse).member;
        }
        let normal: V3 = normalized(normal3(ab, ac));
        (*mouse).normal = if dot3((*mouse).ray.dir, normal) > 0.0f64 {
            times(normal, -1i32 as f64)
        } else {
            normal
        };
    }
}

#[no_mangle]
pub unsafe extern "C" fn walk_surface(start: V3, direction: V3, hit: *mut V3) -> bool {
    if hit.is_null() || dot3(direction, direction) < 1e-10f64 {
        return false;
    }
    let mut pick0: PointerRay = PointerRay {
        ray: Ray {
            origin: start,
            dir: normalized(direction),
        },
        distance: 1200.0f64,
        clip: 0.01f64,
        surface: 0u32,
        ..zeroed()
    };
    let mut book: MaterialBook = zeroed::<MaterialBook>();
    let mut scene: Scene = Scene {
        lib: app.lib,
        plan: plan(),
        triangle: closest_model as *mut c_void,
        user: &raw mut pick0 as *mut c_void,
        framing: false,
        ceilings: true,
        only_level: null_mut::<i8>(),
        omit_roofs: false,
        glass: closest_model as *mut c_void,
        book: &raw mut book,
        ..zeroed()
    };
    scene.camera = v(start.x, start.z);
    scene.camera_known = true;
    build_view(&raw mut scene, null_mut::<Json>());
    let mut ok: bool = pick0.distance < 1200.0f64 && pick0.normal.y >= 0.7f64;
    if ((ok as i32) != 0
        && (pick0.surface & 1073741824u32) != 0
        && ((pick0.surface & 16777215u32) as i32) < book.count)
    {
        let ref_: *mut FinishRef = book
            .refs
            .offset(((pick0.surface & 16777215u32) as i32) as isize);
        if strcmp(
            &raw mut (*ref_).slot as *mut i8,
            c"ceiling".as_ptr().cast_mut(),
        ) == 0
        {
            ok = false;
        }
    }
    if ok {
        (*hit) = plus(start, times(pick0.ray.dir, pick0.distance));
    }
    free_material_book(&raw mut book);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn view_ray(pixel: V, position: *mut V3, direction: *mut V3) -> bool {
    if app.width <= 0 || app.height <= 0 || app.view == PLAN_VIEW {
        return false;
    }
    let cam: *mut Json = node(OBJECT);
    capture_camera(cam);
    let mut job: Job = Job {
        width: app.width,
        height: app.height,
        ..zeroed()
    };
    aim(
        &raw mut job,
        vector3(get(cam, c"position".as_ptr().cast_mut())),
        vector3(get(cam, c"target".as_ptr().cast_mut())),
        num(cam, c"fov".as_ptr().cast_mut()),
        is(
            cam,
            c"kind".as_ptr().cast_mut(),
            c"orthographic".as_ptr().cast_mut(),
        ),
    );
    let r: Ray = primary(&raw mut job, pixel.x + 0.5f64, pixel.y + 0.5f64);
    (*position) = r.origin;
    (*direction) = r.dir;
    drop(cam);
    return true;
}

unsafe fn model_pick(x: i32, y: i32, picked: *mut PaintHit, select_member: bool) -> bool {
    if app.width <= 0
        || app.height <= 0
        || app.view == PLAN_VIEW
        || (app.view == FRAME_VIEW && !select_member)
    {
        return false;
    }
    let camera: *mut Json = node(OBJECT);
    capture_camera(camera);
    let options: *mut Json = render_options(plan(), app.lens);
    display_slices(options, camera);
    drop(options);
    let mut job: Job = Job {
        width: app.width,
        height: app.height,
        ..zeroed()
    };
    let ortho: bool = is(
        camera,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    );
    let walk: bool = app.view == WALK_VIEW;
    let overview: bool = app.view == FLOOR_VIEW;
    aim(
        &raw mut job,
        vector3(get(camera, c"position".as_ptr().cast_mut())),
        vector3(get(camera, c"target".as_ptr().cast_mut())),
        num(camera, c"fov".as_ptr().cast_mut()),
        ortho,
    );
    let ray: Ray = primary(&raw mut job, (x as f64) + 0.5f64, (y as f64) + 0.5f64);
    let factor: f64 = fmax(0.001f64, dot3(job.lens.forward, ray.dir));
    let far0: f64 = fmax(1600.0f64, 4.0f64 * app.distance);
    let mut pick0: PointerRay = PointerRay {
        ray: ray,
        distance: far0 / factor,
        clip: (if (ortho as i32) != 0 {
            (-far0)
        } else {
            near_plane(walk, app.distance, camera)
        }) / factor,
        surface: 0u32,
        ..zeroed()
    };
    let mut book: MaterialBook = zeroed::<MaterialBook>();
    let mut scene: Scene = Scene {
        lib: app.lib,
        plan: plan(),
        triangle: closest_model as *mut c_void,
        user: &raw mut pick0 as *mut c_void,
        framing: false,
        ceilings: walk,
        only_level: (if (overview as i32) != 0 {
            level_id()
        } else {
            null_mut::<i8>()
        }),
        omit_roofs: overview,
        glass: closest_model as *mut c_void,
        book: &raw mut book,
        ..zeroed()
    };
    scene.framing = app.view == FRAME_VIEW;
    scene.xray = (app.mep_xray as i32) != 0 && !scene.framing;
    pick0.far_clip = pick0.distance;
    if select_member {
        scene.drawing_member = &raw mut pick0.member;
    }
    scene.camera = v(job.lens.eye.x, job.lens.eye.z);
    scene.camera_known = true;
    draw_ground(&raw mut scene, camera, app.level, walk);
    build_view(&raw mut scene, camera);
    drop(camera);
    let mut success: bool = ((pick0.surface & 1073741824u32) != 0u32
        && ((pick0.surface & 16777215u32) as i32) < book.count);
    if (pick0.wood as i32) != 0 && (select_member as i32) != 0 {
        let pos: V3 = plus(ray.origin, times(ray.dir, pick0.distance));
        (*picked) = PaintHit {
            owner: timber_pick(&raw mut pick0.nearest),
            level: pick0.nearest.level,
            at: V { x: pos.x, y: pos.z },
            room: -1i32,
            normal: pick0.normal,
            elevation: pos.y,
            distance: pick0.distance,
            ..zeroed()
        };
        success = ((*picked).owner != (null_mut::<c_void>() as *mut Json));
    } else if success {
        let r: *mut FinishRef = book
            .refs
            .offset(((pick0.surface & 16777215u32) as i32) as isize);
        let position: V3 = plus(ray.origin, times(ray.dir, pick0.distance));
        (*picked) = PaintHit {
            owner: (*r).owner,
            level: (*r).level,
            at: V {
                x: position.x,
                y: position.z,
            },
            room: (*r).room,
            ..zeroed()
        };
        (*picked).elevation = position.y;
        (*picked).molding = (*r).molding;
        (*picked).source = (if (*r).map >= 0 {
            (*book.maps.offset((*r).map as isize)).def
        } else {
            null_mut::<Json>()
        });
        (*picked).distance = pick0.distance;
        (*picked).normal = pick0.normal;
        strcpy(
            &raw mut (*picked).slot as *mut i8,
            &raw mut (*r).slot as *mut i8,
        );
        let is_ground: bool = (*r).owner.is_null()
            && strcmp(&raw mut (*r).slot as *mut i8, c"ground".as_ptr().cast_mut()) == 0;
        if !is_ground && (*r).room < 0 && !(*r).level.is_null() {
            let mut f: Faces = detect(plan(), id((*r).level));
            if strcmp(&raw mut (*r).slot as *mut i8, c"left".as_ptr().cast_mut()) == 0
                || strcmp(&raw mut (*r).slot as *mut i8, c"right".as_ptr().cast_mut()) == 0
            {
                (*picked).room = side_room(
                    &raw mut f,
                    (*r).owner,
                    strcmp(&raw mut (*r).slot as *mut i8, c"left".as_ptr().cast_mut()) == 0,
                    (*picked).at,
                );
            } else {
                (*picked).room = room_at(
                    &raw mut f,
                    if !get((*r).owner, c"x".as_ptr().cast_mut()).is_null() {
                        xy((*r).owner)
                    } else {
                        (*picked).at
                    },
                );
            }
            free_faces(&raw mut f);
        }
        success = !(*picked).level.is_null()
            && (!(*r).owner.is_null() || (*picked).room >= 0 || (is_ground as i32) != 0);
    }
    free_material_book(&raw mut book);
    return success;
}

#[no_mangle]
pub unsafe extern "C" fn view_surface(x: i32, y: i32, picked: *mut PaintHit) -> bool {
    return model_pick(x, y, picked, false);
}

#[no_mangle]
pub unsafe extern "C" fn model_selection(x: i32, y: i32, extend: bool) -> bool {
    let mut o: *mut Json = room_card_hit(x, y);
    let mut hit: PaintHit = zeroed::<PaintHit>();
    if o.is_null() && (model_pick(x, y, &raw mut hit, true) as i32) != 0 {
        o = hit.owner;
    }
    if !o.is_null()
        && o != app.preview_member
        && ((*entity_group(plan(), o)) == 0 || (item_locked(o) as i32) != 0)
    {
        o = null_mut::<Json>();
    }
    if !o.is_null() && (extend as i32) != 0 {
        toggle_selection(o);
    } else if !extend {
        select_one(o);
    }
    app.picked_owner = o;
    app.picked_normal = v(hit.normal.x, hit.normal.z);
    update_ui();
    redraw();
    return (o != (null_mut::<c_void>() as *mut Json));
}

#[no_mangle]
pub unsafe extern "C" fn paint_model_hit(x: i32, y: i32) -> bool {
    let mut target: PaintHit = zeroed::<PaintHit>();
    return (view_surface(x, y, &raw mut target) as i32) != 0 && (paint_hit(target) as i32) != 0;
}

unsafe fn walk_pose(j: *mut Job, r: *mut Route, fraction: f64) {
    let mut pos: V3 = zeroed::<V3>();
    let mut target: V3 = zeroed::<V3>();
    route_pose(
        (*j).model,
        (*j).walk,
        r,
        fraction * (*r).duration,
        1.0f64 / ((*j).fps as f64),
        &raw mut pos,
        &raw mut target,
    );
    aim(
        j,
        pos,
        target,
        clamp(
            number(
                (*j).walk,
                c"fov".as_ptr().cast_mut(),
                number(
                    camera_defaults((*j).model),
                    c"fov".as_ptr().cast_mut(),
                    55.0f64,
                ),
            ),
            10.0f64,
            120.0f64,
        ),
        false,
    );
}

unsafe fn trace_settings(j: *mut Job, options: *mut Json) {
    (*j).render = copy(options);
    display_slices((*j).render, (*j).camera);
    let eye: V3 = vector3(get((*j).camera, c"position".as_ptr().cast_mut()));
    let target: V3 = vector3(get((*j).camera, c"target".as_ptr().cast_mut()));
    let forward: V3 = normalized(diff(target, eye));
    sky_build(
        &raw mut (*j).sky,
        plan(),
        (*j).render,
        (*j).camera,
        forward,
        true,
    );
    (*j).sun = (*j).sky.key;
    (*j).day = (*j).sky.day;
    (*j).transmission = clamp(
        number(options, c"ptTransBounces".as_ptr().cast_mut(), 8.0f64),
        1.0f64,
        30.0f64,
    ) as i32;
    (*j).reflect = option(options, c"reflections".as_ptr().cast_mut(), true);
    (*j).lamp_shadows = option(options, c"shadows".as_ptr().cast_mut(), true);
    (*j).opaque = flag(options, c"opaqueGlass".as_ptr().cast_mut());
    (*j).shadow = if ((*j).sky.casts as i32) != 0 {
        clamp(
            num(options, c"shadowIntensity".as_ptr().cast_mut()) * 1.8f64,
            0.0f64,
            1.0f64,
        )
    } else {
        0.0f64
    };
    (*j).only_backdrop = flag(options, c"ptOnlyBackdrop".as_ptr().cast_mut());
    (*j).environment = number(
        options,
        if ((*j).sky.night as i32) != 0 {
            c"ptNightEnvironment".as_ptr().cast_mut()
        } else {
            c"ptEnvironment".as_ptr().cast_mut()
        },
        1.0f64,
    ) * 1.6f64;
    (*j).lighting = number(
        options,
        if (*j).view == WALK_VIEW {
            c"interiorAmbient".as_ptr().cast_mut()
        } else {
            (if ((*j).sky.night as i32) != 0 {
                c"nighttimeAmbient".as_ptr().cast_mut()
            } else {
                c"daytimeAmbient".as_ptr().cast_mut()
            })
        },
        1.0f64,
    );
    (*j).tone = film_type(options);
    (*j).exposure *= number(options, c"exposure".as_ptr().cast_mut(), 1.0f64);
    (*j).hue_sin =
        sin(num(options, c"hue".as_ptr().cast_mut()) * (3.141592653589793f64 / 180.0f64));
    (*j).hue_cos =
        cos(num(options, c"hue".as_ptr().cast_mut()) * (3.141592653589793f64 / 180.0f64));
    (*j).saturation = number(options, c"saturation".as_ptr().cast_mut(), 1.0f64);
    (*j).brightness = number(options, c"brightness".as_ptr().cast_mut(), 1.0f64);
    (*j).denoising = option(options, c"ptDenoise".as_ptr().cast_mut(), true);
    if flag(options, c"dof".as_ptr().cast_mut()) {
        (*j).aperture = 0.23622f64
            / (tan(clamp(
                num((*j).camera, c"fov".as_ptr().cast_mut()),
                5.0f64,
                150.0f64,
            ) * 0.5f64
                * (3.141592653589793f64 / 180.0f64))
                * fmax(0.5f64, num(options, c"fStop".as_ptr().cast_mut())));
    }
    (*j).focus = num(options, c"focusDistance".as_ptr().cast_mut());
    if !is(
        (*j).camera,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    ) {
        (*j).near_clip = near_plane((*j).view == WALK_VIEW, app.distance, (*j).camera);
    }
}

unsafe fn trace_scene(j: *mut Job, out: *mut Scene, eye: V3, walk: bool, movie: bool) -> bool {
    let camera: *mut Json = (*j).camera;
    let overview: bool = (*j).view == FLOOR_VIEW && !movie;
    let mut scene: Scene = Scene {
        lib: app.lib,
        plan: (*j).model,
        triangle: collect as *mut c_void,
        user: j as *mut c_void,
        framing: (*j).view == FRAME_VIEW && !walk,
        ceilings: (walk as i32) != 0 || (*j).view == WALK_VIEW,
        only_level: (if (overview as i32) != 0 {
            id(at(
                get((*j).model, c"levels".as_ptr().cast_mut()),
                (*j).level,
            ))
        } else {
            null_mut::<i8>()
        }),
        omit_roofs: overview,
        glass: glass as *mut c_void,
        book: &raw mut (*j).book,
        ..zeroed()
    };
    scene.ground = (*j).ground;
    scene.camera = v(eye.x, eye.z);
    scene.camera_known = true;
    if !(*j).only_backdrop {
        draw_ground(
            &raw mut scene,
            (if (movie as i32) != 0 {
                null_mut::<Json>()
            } else {
                camera
            }),
            (*j).level,
            scene.ceilings,
        );
    }
    build_view(
        &raw mut scene,
        (if (movie as i32) != 0 {
            null_mut::<Json>()
        } else {
            camera
        }),
    );
    if (*j).count == 0 || load_shared(&raw mut (*j).cancel) != 0 || ((*j).failed as i32) != 0 {
        return false;
    }
    (*j).tree = (resize(
        null_mut::<c_void>(),
        (2usize * ((*j).count as usize) * size_of::<Branch>()),
    ) as *mut Branch);
    build_tree(j, 0, (*j).count, 0);
    if load_shared(&raw mut (*j).cancel) != 0 {
        return false;
    }
    (*j).strips = !movie
        && (*j).command != R_PBR
        && !is(
            (*j).options,
            c"format".as_ptr().cast_mut(),
            c"webp".as_ptr().cast_mut(),
        )
        && !flag((*j).options, c"alpha".as_ptr().cast_mut());
    (*j).output_end = {
        let value = (*j).height;
        (*j).rows = value;
        value
    };
    (*j).capacity_rows = if ((*j).strips as i32) != 0 {
        (image_strip((*j).width, (*j).height) + 4)
    } else {
        (*j).height
    };
    if (*j).capacity_rows > (*j).height {
        (*j).capacity_rows = (*j).height;
    }
    let capacity: usize = ((*j).width as usize) * ((*j).capacity_rows as usize);
    (*j).pixels = (resize(null_mut::<c_void>(), capacity * size_of::<u32>()) as *mut u32);
    if !movie
        && ((*j).samples > 1 || (*j).command == R_PBR)
        && (*j).bounces != 0
        && ((*j).denoising as i32) != 0
    {
        (*j).surfaces = (calloc(capacity, size_of::<u32>()) as *mut u32);
    }
    (*out) = scene;
    return true;
}

unsafe fn auto_focus(j: *mut Job) {
    if (*j).focus > 0.0f64 || (*j).aperture <= 0.0f64 {
        return;
    }
    let mut distance: f64 = 100000000.0f64;
    let mid: Ray = primary(
        j,
        ((*j).width as f64) * 0.5f64,
        ((*j).height as f64) * 0.5f64,
    );
    (*j).focus = if !hit(j, mid, &raw mut distance, false).is_null() {
        distance
    } else {
        180.0f64
    };
}

unsafe fn trace_free(j: *mut Job) {
    free((*j).pixels as *mut c_void);
    free((*j).filtered as *mut c_void);
    free((*j).surfaces as *mut c_void);
    free((*j).faces as *mut c_void);
    free((*j).tree as *mut c_void);
    free((*j).radiance as *mut c_void);
    free((*j).front as *mut c_void);
    free_material_book(&raw mut (*j).book);
    sky_free(&raw mut (*j).sky);
    drop((*j).render);
}

unsafe fn draw_sequence(j: *mut Job, route: *mut Route) -> bool {
    let movie: bool = (*j).command == WALK_FILE || (*j).command == ORBIT_FILE;
    let walk: bool = (*j).command == WALK_FILE;
    if (walk as i32) != 0 && !path_curve((*j).walk, route) {
        return false;
    }
    if walk {
        route_heights((*j).model, (*j).walk, route);
    }
    let opt: *mut Json = (*j).options;
    let duration: f64 = if (walk as i32) != 0 {
        (*route).duration
    } else {
        number(opt, c"duration".as_ptr().cast_mut(), 10.0f64)
    };
    if (movie as i32) != 0
        && (!(duration > 0.0f64)
            || duration > 300.0f64
            || duration * ((*j).fps as f64) > 18000.0f64)
    {
        return false;
    }
    let mut frames: i32 = if (movie as i32) != 0 {
        (fmax(
            2.0f64,
            round(duration * ((*j).fps as f64))
                + ((if (walk as i32) != 0 && !(*route).closed {
                    1
                } else {
                    0
                }) as f64),
        ) as i32)
    } else {
        1
    };
    if frames > 18000 {
        frames = 18000;
    }
    _InterlockedExchange(&raw mut (*j).frames, frames);
    let camera: *mut Json = (*j).camera;
    let mut eye: V3 = vector3(get(camera, c"position".as_ptr().cast_mut()));
    let mut target: V3 = vector3(get(camera, c"target".as_ptr().cast_mut()));
    let ortho: bool = is(
        camera,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    );
    let fov: f64 = num(camera, c"fov".as_ptr().cast_mut());
    if (*j).command == ORBIT_FILE && (*j).view == WALK_VIEW {
        let b: Bounds = bounds((*j).model, null_mut::<i8>());
        let center: V = mul(add(b.lo, b.hi), 0.5f64);
        let size: f64 = fmax(180.0f64, dist(b.lo, b.hi));
        target = V3 {
            x: center.x,
            y: 45.0f64,
            z: center.y,
        };
        eye = plus(
            target,
            V3 {
                x: 0.0f64,
                y: size * 0.5f64,
                z: size * 1.2f64,
            },
        );
    }
    let mut scene: Scene = zeroed::<Scene>();
    if !trace_scene(j, &raw mut scene, eye, walk, movie) {
        return false;
    }
    let stream: *mut Movie = (if (movie as i32) != 0 {
        movie_begin(
            (*j).path,
            (*j).width,
            (*j).height,
            (*j).fps,
            text(opt, c"quality".as_ptr().cast_mut()),
        )
    } else {
        null_mut::<Movie>()
    });
    if (movie as i32) != 0 && stream.is_null() {
        return false;
    }
    let mut ok: bool = true;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < frames && load_shared(&raw mut (*j).cancel) == 0 && (ok as i32) != 0) {
            {
                if walk {
                    walk_pose(
                        j,
                        route,
                        (i as f64)
                            / ((if ((*route).closed as i32) != 0 {
                                frames
                            } else {
                                (if frames > 1 { (frames - 1) } else { 1 })
                            }) as f64),
                    );
                } else {
                    let mut pos: V3 = eye;
                    if movie {
                        let d: V = rotate(
                            v(eye.x - target.x, eye.z - target.z),
                            (2.0f64 * 3.141592653589793f64 * (i as f64)) / (frames as f64),
                        );
                        pos.x = target.x + d.x;
                        pos.z = target.z + d.y;
                    }
                    aim(j, pos, target, fov, ortho);
                }
                if (movie as i32) != 0
                    && (flag((*j).render, c"sunFollowsCamera".as_ptr().cast_mut()) as i32) != 0
                {
                    render_sun(
                        (*j).render,
                        (*j).model,
                        (*j).lens.forward,
                        &raw mut (*j).sun,
                        &raw mut (*j).sky.tint,
                    );
                    (*j).sky.sun = (*j).sun;
                }
                auto_focus(j);
                if (scene.turning_plants as i32) != 0 && (movie as i32) != 0 {
                    let target_eye: V = v((*j).lens.eye.x, (*j).lens.eye.z);
                    if dist(scene.camera, target_eye) > 0.001f64 {
                        {
                            let mut k: i32 = 0;
                            'cycle2: while k < (*j).count {
                                {
                                    let f: *mut Facet = (*j).faces.offset(k as isize);
                                    if (*f).image == 0 {
                                        {
                                            k += 1;
                                            continue 'cycle2;
                                        }
                                    }
                                    let center: V =
                                        xy((*(*j).book.refs.offset(((*f).image - 1) as isize))
                                            .owner);
                                    let next_dir: V = sub(target_eye, center);
                                    if length(next_dir) < 1e-05f64 {
                                        {
                                            k += 1;
                                            continue 'cycle2;
                                        }
                                    }
                                    let old_dir: V = sub(scene.camera, center);
                                    let prior: f64 = if length(old_dir) > 1e-05f64 {
                                        atan2(-old_dir.x, old_dir.y)
                                    } else {
                                        num(
                                            (*(*j).book.refs.offset(((*f).image - 1) as isize))
                                                .owner,
                                            c"rotation".as_ptr().cast_mut(),
                                        )
                                    };
                                    let turn: f64 = atan2(-next_dir.x, next_dir.y) - prior;
                                    let mut parts: [*mut V3; 3] =
                                        [&raw mut (*f).p, &raw mut (*f).ab, &raw mut (*f).ac];
                                    {
                                        let mut u: i32 = 0;
                                        while u < 3 {
                                            {
                                                let pivot: V =
                                                    if u == 0 { center } else { v(0.0f64, 0.0f64) };
                                                let point0: V = add(
                                                    pivot,
                                                    rotate(
                                                        sub(
                                                            v(
                                                                (*(*(&raw mut parts
                                                                    as *mut *mut V3)
                                                                    .offset(u as isize)))
                                                                .x,
                                                                (*(*(&raw mut parts
                                                                    as *mut *mut V3)
                                                                    .offset(u as isize)))
                                                                .z,
                                                            ),
                                                            pivot,
                                                        ),
                                                        turn,
                                                    ),
                                                );
                                                (*(*(&raw mut parts as *mut *mut V3)
                                                    .offset(u as isize)))
                                                .x = point0.x;
                                                (*(*(&raw mut parts as *mut *mut V3)
                                                    .offset(u as isize)))
                                                .z = point0.y;
                                            }
                                            u += 1;
                                        }
                                    }
                                }
                                k += 1;
                            }
                        }
                        scene.camera = target_eye;
                        (*j).branches = 0;
                        build_tree(j, 0, (*j).count, 0);
                        if load_shared(&raw mut (*j).cancel) != 0 {
                            break 'cycle1;
                        }
                    }
                }
                if !scene.framing
                    && (interior_lights(
                        (*j).model,
                        if (walk as i32) != 0 {
                            WALK_VIEW
                        } else {
                            (*j).view
                        },
                    ) as i32)
                        != 0
                {
                    collect_lamps(
                        (*j).model,
                        (*j).lens.eye,
                        &raw mut (*j).lights,
                        light_limit((*j).model),
                    );
                }
                if !movie {
                    meter_scene(j);
                }
                if (*j).strips {
                    return load_shared(&raw mut (*j).cancel) == 0
                        && (save_image_rows(
                            (*j).path,
                            (*j).width,
                            (*j).height,
                            (*j).options,
                            trace_rows as *mut c_void,
                            j as *mut c_void,
                            &raw mut (*j).cancel,
                        ) as i32)
                            != 0;
                }
                render_frame(j);
                if (movie as i32) != 0 && load_shared(&raw mut (*j).cancel) == 0 {
                    ok = movie_frame(stream, (*j).pixels);
                }
            }
            i += 1;
        }
    }
    if !stream.is_null() {
        return movie_end(
            stream,
            (ok as i32) != 0 && load_shared(&raw mut (*j).cancel) == 0,
        );
    }
    denoise(j);
    if load_shared(&raw mut (*j).cancel) != 0 {
        return false;
    }
    let mut out: FileOutput = zeroed::<FileOutput>();
    let f: *mut c_void = begin_output(&raw mut out, (*j).path);
    return !f.is_null()
        && (end_output(
            &raw mut out,
            (encode_pixels(
                f,
                (*j).pixels as *mut u8,
                (*j).width,
                (*j).height,
                (*j).options,
            ) as i32)
                != 0
                && load_shared(&raw mut (*j).cancel) == 0,
        ) as i32)
            != 0;
}

static mut live: *mut Job = unsafe { null_mut::<Job>() };
static mut last_signature: u64 = unsafe { 0 };
static mut last_move: u64 = unsafe { 0 };
static mut last_sample: i32 = unsafe { 0 };
unsafe extern "C" fn progressive(arg: *mut c_void) -> u32 {
    let j: *mut Job = arg as *mut Job;
    let n: i32 = (*j).width * (*j).height;
    meter_scene(j);
    {
        (*j).sample = 0;
        'cycle1: while (*j).sample < (*j).limit && load_shared(&raw mut (*j).cancel) == 0 {
            {
                _InterlockedExchange(&raw mut (*j).completed, 0);
                render_frame(j);
                if load_shared(&raw mut (*j).cancel) != 0 {
                    break 'cycle1;
                }
                if !(*j).surfaces.is_null() {
                    denoise(j);
                }
                if load_shared(&raw mut (*j).cancel) != 0 {
                    break 'cycle1;
                }
                AcquireSRWLockExclusive(&raw mut (*j).lock);
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let pixel: u32 = *(*j).pixels.offset(i as isize);
                            (*(*j).front.offset(i as isize)) =
                                ((4278190080u32 | (pixel & 65280u32)) | ((pixel >> 16) & 255u32))
                                    | ((pixel & 255u32) << 16);
                        }
                        i += 1;
                    }
                }
                _InterlockedExchange(&raw mut (*j).published, (*j).sample + 1);
                ReleaseSRWLockExclusive(&raw mut (*j).lock);
            }
            (*j).sample += 1;
        }
    }
    return 0u32;
}

unsafe fn end_preview(j: *mut Job) {
    if j.is_null() {
        return;
    }
    if !(*j).worker.is_null() {
        _InterlockedExchange(&raw mut (*j).cancel, 1);
        WaitForSingleObject((*j).worker, 4294967295u32);
        CloseHandle((*j).worker);
    }
    trace_free(j);
    drop((*j).camera);
    terrain_free((*j).ground);
    drop((*j).model);
    free(j as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn preview_stop() {
    if last_signature == 0 && live.is_null() {
        return;
    }
    if !app.main.is_null() {
        KillTimer(app.main, 7u64);
    }
    end_preview(live);
    live = null_mut::<Job>();
    last_sample = 0;
    last_move = 0u64;
    last_signature = 0u64;
}

unsafe fn begin_preview(o: *mut Json, camera: *mut Json, single: bool) -> *mut Job {
    let j: *mut Job = (calloc(1usize, size_of::<Job>()) as *mut Job);
    if j.is_null() {
        return null_mut::<Job>();
    }
    let scale: f64 = fmin(
        1.0f64,
        sqrt(
            (if (single as i32) != 0 {
                4194304.0f64
            } else {
                1600000.0f64
            }) / ((app.width as f64) * (app.height as f64)),
        ),
    );
    (*j).width = fmax(1.0f64, round((app.width as f64) * scale)) as i32;
    (*j).height = fmax(1.0f64, round((app.height as f64) * scale)) as i32;
    (*j).command = R_PBR;
    (*j).view = app.view;
    (*j).level = app.level;
    (*j).samples = 1;
    (*j).bounces = clamp(num(o, c"ptBounces".as_ptr().cast_mut()), 1.0f64, 20.0f64) as i32;
    (*j).limit = clamp(
        num(o, c"ptMaxSamples".as_ptr().cast_mut()),
        1.0f64,
        (if (single as i32) != 0 { 4 } else { 100000 }) as f64,
    ) as i32;
    (*j).model = copy(plan());
    (*j).ground = terrain_field(plan());
    (*j).camera = copy(camera);
    (*j).exposure = 1.0f64;
    let eye: V3 = vector3(get(camera, c"position".as_ptr().cast_mut()));
    let target: V3 = vector3(get(camera, c"target".as_ptr().cast_mut()));
    trace_settings(j, o);
    let mut scene: Scene = zeroed::<Scene>();
    if !trace_scene(j, &raw mut scene, eye, false, false) {
        end_preview(j);
        return null_mut::<Job>();
    }
    aim(
        j,
        eye,
        target,
        num(camera, c"fov".as_ptr().cast_mut()),
        false,
    );
    auto_focus(j);
    if !scene.framing && (interior_lights(plan(), app.view) as i32) != 0 {
        collect_lamps(
            (*j).model,
            eye,
            &raw mut (*j).lights,
            light_limit((*j).model),
        );
    }
    let n: usize = ((*j).width as usize) * ((*j).height as usize);
    (*j).front = (resize(null_mut::<c_void>(), n * size_of::<u32>()) as *mut u32);
    (*j).radiance = (calloc(n * 3usize, size_of::<f32>()) as *mut f32);
    if (*j).radiance.is_null() {
        end_preview(j);
        return null_mut::<Job>();
    }
    InitializeSRWLock(&raw mut (*j).lock);
    (*j).worker = (_beginthreadex(
        null_mut::<c_void>(),
        0u32,
        progressive as *mut c_void,
        j as *mut c_void,
        0u32,
        null_mut::<u32>(),
    ) as *mut c_void);
    if (*j).worker.is_null() {
        end_preview(j);
        return null_mut::<Job>();
    }
    return j;
}

#[no_mangle]
pub unsafe extern "C" fn preview_timer() {
    if (app.printing as i32) != 0 || last_signature == 0 {
        return;
    }
    if app.view == PLAN_VIEW && !app.tiled {
        preview_stop();
        return;
    }
    if live.is_null() || load_shared(&raw mut (*live).published) != last_sample {
        if !live.is_null() {
            last_sample = load_shared(&raw mut (*live).published);
        }
        if !app.gl.is_null() {
            InvalidateRect(app.gl, null_mut::<tagRECT>(), 0);
        }
        if !live.is_null() && app.view != PLAN_VIEW {
            status();
        }
    }
    if !live.is_null() && last_sample >= (*live).limit && !app.main.is_null() {
        KillTimer(app.main, 7u64);
    }
}

unsafe fn show_preview(j: *mut Job) -> bool {
    if j.is_null() || load_shared(&raw mut (*j).published) == 0 {
        return false;
    }
    AcquireSRWLockShared(&raw mut (*j).lock);
    show_pixels(
        (*j).front,
        (*j).width,
        (*j).height,
        (app.width as f64) / ((*j).width as f64),
        (-(app.height as f64)) / ((*j).height as f64),
    );
    ReleaseSRWLockShared(&raw mut (*j).lock);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn tracing_view() -> bool {
    return (live != (null_mut::<c_void>() as *mut Job));
}

unsafe fn preview_key(o: *mut Json, camera: *mut Json) -> u64 {
    let mut key: u64 = json_stamp(json_stamp(drawing_revision(&raw mut app.doc), camera), o);
    key = json_stamp(key, get(app.prefs, c"lighting".as_ptr().cast_mut()));
    let mut fields: [i32; 5] = [app.width, app.height, app.view, app.level, app.lights_mode];
    key = (key ^ (app.doc.instance as u64)) * 1099511628211u64;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 5]>() / size_of::<i32>()) as i32)) {
            key = (key ^ ((*(&raw mut fields as *mut i32).offset(i as isize) as u32) as u64))
                * 1099511628211u64;
            i += 1;
        }
    }
    return if key != 0 { key } else { 1u64 };
}

#[no_mangle]
pub unsafe extern "C" fn trace_progress() -> i32 {
    return if !live.is_null() && app.view == (*live).view && app.level == (*live).level {
        load_shared(&raw mut (*live).published)
    } else {
        0
    };
}

#[no_mangle]
pub unsafe extern "C" fn trace_samples() -> i32 {
    if live.is_null()
        || load_shared(&raw mut (*live).published) == 0
        || app.view != (*live).view
        || app.level != (*live).level
    {
        return 0;
    }
    let camera: *mut Json = node(OBJECT);
    let o: *mut Json = render_options(plan(), app.lens);
    capture_camera(camera);
    display_slices(o, camera);
    let mut sun: V3 = zeroed::<V3>();
    let mut tint0: V3 = zeroed::<V3>();
    render_sun(
        o,
        plan(),
        (*live).lens.forward,
        &raw mut sun,
        &raw mut tint0,
    );
    let current: bool = preview_key(o, camera) == last_signature;
    drop(camera);
    drop(o);
    return if (current as i32) != 0 {
        load_shared(&raw mut (*live).published)
    } else {
        0
    };
}

#[no_mangle]
pub unsafe extern "C" fn save_live_preview(path: *mut u16, options: *mut Json) -> bool {
    let w: i32 = app.width;
    let h: i32 = app.height;
    if (trace_samples() == 0
        || w < 1
        || w > 8192
        || h < 1
        || h > 8192
        || (w as usize) * (h as usize) > 16777216usize)
    {
        return false;
    }
    let pixels: *mut u32 = (malloc(((w as usize) * (h as usize) * size_of::<u32>())) as *mut u32);
    if pixels.is_null() {
        return false;
    }
    AcquireSRWLockShared(&raw mut (*live).lock);
    {
        let mut y: i32 = 0;
        while y < h {
            {
                let row: *mut u32 = (*live)
                    .front
                    .offset(((((2 * y + 1) * (*live).height) / (2 * h)) * (*live).width) as isize);
                {
                    let mut x: i32 = 0;
                    while x < w {
                        {
                            let v0: u32 =
                                *row.offset((((2 * x + 1) * (*live).width) / (2 * w)) as isize);
                            (*pixels.offset((y * w + x) as isize)) =
                                ((v0 & 65280u32) | ((v0 >> 16) & 255u32)) | ((v0 & 255u32) << 16);
                        }
                        x += 1;
                    }
                }
            }
            y += 1;
        }
    }
    ReleaseSRWLockShared(&raw mut (*live).lock);
    let ok: bool = save_picture(path, pixels as *mut u8, w, h, options);
    free(pixels as *mut c_void);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn preview_trace(o: *mut Json, camera: *mut Json, now: u64) -> bool {
    if app.width <= 0 || app.height <= 0 || camera.is_null() || o.is_null() {
        return false;
    }
    if (app.printing as i32) != 0 || app.main.is_null() {
        let single: *mut Job = begin_preview(o, camera, true);
        if single.is_null() {
            return false;
        }
        WaitForSingleObject((*single).worker, 4294967295u32);
        let displayed: bool = show_preview(single);
        end_preview(single);
        return displayed;
    }
    let signature: u64 = preview_key(o, camera);
    if signature != last_signature {
        preview_stop();
        last_signature = signature;
        last_move = now;
        if SetTimer(app.main, 7u64, 90u32, null_mut::<c_void>()) == 0 {
            preview_stop();
        }
        return false;
    }
    if live.is_null() && now - last_move >= 160u64 && app.drag == 0 && app.spin == 0.0 {
        live = begin_preview(o, camera, false);
        if live.is_null() {
            KillTimer(app.main, 7u64);
        }
    }
    return show_preview(live);
}

unsafe extern "C" fn run_job(data: *mut c_void) -> u32 {
    let j: *mut Job = data as *mut Job;
    let mut r: Route = zeroed::<Route>();
    (*j).success = draw_sequence(j, &raw mut r);
    release_route(&raw mut r);
    trace_free(j);
    return 0u32;
}

unsafe extern "C" fn progress(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut j: *mut Job = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut Job);
    if msg == 272u32 {
        j = lp as *mut Job;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        if SetTimer(h, 1u64, 100u32, null_mut::<c_void>()) != 0 {
            (*j).worker = (_beginthreadex(
                null_mut::<c_void>(),
                0u32,
                run_job as *mut c_void,
                j as *mut c_void,
                0u32,
                null_mut::<u32>(),
            ) as *mut c_void);
        }
        if (*j).worker.is_null() {
            EndDialog(h, 0i64);
        }
        return 1i64;
    }
    if j.is_null() {
        return 0i64;
    }
    if msg == 275u32 {
        if WaitForSingleObject((*j).worker, 0u32) == 0u32 + 0u32 {
            KillTimer(h, 1u64);
            EndDialog(h, 1i64);
        } else {
            let completed = load_shared(&raw mut (*j).completed);
            if completed == 0 || load_shared(&raw mut (*j).cancel) != 0 {
                return 1;
            }
            let mut caption: [u16; 128] = [0; 128];
            let total: i32 = load_shared(&raw mut (*j).frames) * (*j).height;
            let percent: i32 = (((completed as i64) * 100i64) / (total as i64)) as i32;
            swprintf(
                &raw mut caption as *mut u16,
                (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!("%d x %d pixels, %d%% complete"),
                (*j).width,
                (*j).height,
                percent,
            );
            SetDlgItemTextW(h, 10, &raw mut caption as *mut u16);
            SendDlgItemMessageW(h, 11, (1024 + 2) as u32, percent as u64, 0i64);
        }
        return 1i64;
    }
    if msg == 16u32 || (msg == 273u32 && (((wp & 65535u64) as u16) as i32) == 2) {
        _InterlockedExchange(&raw mut (*j).cancel, 1);
        EnableWindow(GetDlgItem(h, 2), 0);
        SetDlgItemTextW(h, 10, wide_ptr!("Stopping..."));
        return 1i64;
    }
    return 0i64;
}

unsafe fn whole(n: f64, lo: i32, hi: i32) -> bool {
    return (n >= (lo as f64) && n <= (hi as f64) && n == floor(n));
}

#[no_mangle]
pub unsafe extern "C" fn render_media(
    path: *mut u16,
    command: i32,
    opt: *mut Json,
    walk: *mut Json,
) -> bool {
    let movie: bool = command == ORBIT_FILE || command == WALK_FILE;
    let pan: bool = command == PANORAMA_FILE;
    let w: f64 = num(opt, c"width".as_ptr().cast_mut());
    let h: f64 = if (pan as i32) != 0 {
        (w / 2.0f64)
    } else {
        num(opt, c"height".as_ptr().cast_mut())
    };
    let samples: f64 = number(opt, c"samples".as_ptr().cast_mut(), 1.0f64);
    let bounces: f64 = number(opt, c"bounces".as_ptr().cast_mut(), 0.0f64);
    let fps: f64 = number(opt, c"fps".as_ptr().cast_mut(), 24.0f64);
    let ev: f64 = num(opt, c"exposure".as_ptr().cast_mut());
    let minimum: i32 = if command == R_EXPORT { 16 } else { 64 };
    if !whole(w, minimum, if (movie as i32) != 0 { 4096 } else { 8192 })
        || !whole(h, minimum, if (movie as i32) != 0 { 4096 } else { 8192 })
        || w * h
            > ((if (movie as i32) != 0 {
                (4096 * 2304)
            } else {
                (if (pan as i32) != 0 {
                    (8192 * 4096)
                } else {
                    16777216
                })
            }) as f64)
        || !whole(samples, 1, if command == R_EXPORT { 100000 } else { 256 })
        || !whole(bounces, 0, 20)
        || !whole(fps, 1, 60)
        || fabs(ev) > 10.0f64
        || ((movie as i32) != 0 && (((w as i32) | (h as i32)) & 1) != 0)
    {
        return false;
    }
    let mut job: Job = Job {
        command: command,
        width: w as i32,
        height: h as i32,
        samples: samples as i32,
        bounces: bounces as i32,
        fps: fps as i32,
        path: path,
        options: opt,
        walk: walk,
        model: copy(plan()),
        camera: node(OBJECT),
        view: app.view,
        level: app.level,
        exposure: exp2(ev),
        ..zeroed()
    };
    let recent: *mut Json = (if (pan as i32) != 0 && app.view == PLAN_VIEW {
        recent_camera_pose()
    } else {
        null_mut::<Json>()
    });
    if !recent.is_null()
        && (camera_usable(recent) as i32) != 0
        && !is(
            recent,
            c"kind".as_ptr().cast_mut(),
            c"orthographic".as_ptr().cast_mut(),
        )
    {
        merge_fields(job.camera, recent);
        job.view = camera_view_kind(recent);
        let levels: *mut Json = get(job.model, c"levels".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(levels) {
                if is(recent, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) {
                    job.level = i;
                }
                i += 1;
            }
        }
    } else {
        capture_camera(job.camera);
    }
    job.ground = terrain_field(plan());
    let options: *mut Json = render_options(
        plan(),
        if !recent.is_null() {
            job.camera
        } else {
            app.lens
        },
    );
    trace_settings(&raw mut job, options);
    drop(options);
    if app.main.is_null() {
        run_job(&raw mut job as *mut c_void);
    } else {
        native_dialog(
            app.instance,
            (204u16 as u64) as *mut u16,
            app.main,
            progress as *mut c_void,
            &raw mut job as i64,
        );
        if !job.worker.is_null() {
            WaitForSingleObject(job.worker, 4294967295u32);
            CloseHandle(job.worker);
        } else {
            trace_free(&raw mut job);
        }
    }
    drop(job.camera);
    terrain_free(job.ground);
    drop(job.model);
    return (job.success as i32) != 0 || job.cancel != 0;
}

unsafe fn new_route() -> *mut Json {
    let walk: *mut Json = node(OBJECT);
    put(walk, c"points".as_ptr().cast_mut(), node(ARRAY));
    let mut name: [i8; 64] = [0; 64];
    let paths: *mut Json = get(plan(), c"walkPaths".as_ptr().cast_mut());
    let n: i32 = count(paths);
    let used: *mut bool = (calloc((n as usize) + 1usize, size_of::<bool>()) as *mut bool);
    let mut next: i32 = 1;
    if !used.is_null() {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(paths) {
                {
                    let s: *mut i8 = text(at(paths, i), c"name".as_ptr().cast_mut());
                    if (strncmp(s, c"Path ".as_ptr().cast_mut(), 5usize) != 0
                        || (*s.offset(5isize) as i32) < 49
                        || (*s.offset(5isize) as i32) > 57)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let mut end: *mut i8 = null_mut::<i8>();
                    let v0: i32 = strtol(s.offset(5isize), &raw mut end, 10);
                    if (*end) == 0 && v0 > 0 && v0 <= n {
                        (*used.offset(v0 as isize)) = true;
                    }
                }
                i += 1;
            }
        }
        while (next <= n && (*used.offset(next as isize) as i32) != 0) {
            next += 1;
        }
        free(used as *mut c_void);
    } else {
        next = n + 1;
    }
    snprintf(
        &raw mut name as *mut i8,
        size_of::<[i8; 64]>(),
        c"Path %d".as_ptr().cast_mut(),
        next,
    );
    setstr(walk, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
    setstr(walk, c"levelId".as_ptr().cast_mut(), level_id());
    let defaults: *mut Json = camera_defaults(plan());
    setnum(
        walk,
        c"eyeHeight".as_ptr().cast_mut(),
        number(defaults, c"pathEyeHeight".as_ptr().cast_mut(), 60.0f64),
    );
    setnum(
        walk,
        c"speed".as_ptr().cast_mut(),
        number(defaults, c"pathSpeed".as_ptr().cast_mut(), 36.0f64),
    );
    setnum(
        walk,
        c"fov".as_ptr().cast_mut(),
        number(defaults, c"fov".as_ptr().cast_mut(), 55.0f64),
    );
    setnum(walk, c"pitch".as_ptr().cast_mut(), 0.0f64);
    return walk;
}

#[no_mangle]
pub unsafe extern "C" fn walk_click(q: V) {
    if app.draft_path.is_null() {
        app.draft_path = new_route();
    }
    let a: *mut Json = get(app.draft_path, c"points".as_ptr().cast_mut());
    let n: i32 = count(a);
    if n >= 4096 {
        notice(wide_ptr!("A walkthrough can have up to 4,096 points."));
        return;
    }
    if n >= 3 && dist(q, xy(at(a, 0))) * tool_zoom() < 8.0f64 {
        setbool(app.draft_path, c"closed".as_ptr().cast_mut(), true);
        media_command(WALK_PATH);
        return;
    }
    if n == 0 || dist(q, xy(at(a, n - 1))) > 1.0f64 {
        push(a, point(q));
    }
    app.end = q;
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn walk_draft_key(key: i32) -> bool {
    if app.view != PLAN_VIEW || app.tool != WALK_PATH || app.draft_path.is_null() {
        return false;
    }
    if key == 13 {
        media_command(WALK_PATH);
    } else if key == 27 || key == 8 {
        let a: *mut Json = get(app.draft_path, c"points".as_ptr().cast_mut());
        if key == 8 {
            remove_at(a, count(a) - 1);
        }
        app.walk_click_valid = false;
        if key == 27 || count(a) == 0 {
            cancel_drag();
        } else {
            pointer_motion(app.mouse, 0u64);
        }
        redraw();
        status();
    } else {
        return false;
    }
    return true;
}

/* Keep the CAD drawing intact. Join matching endpoints in either direction. */

#[no_mangle]
pub unsafe extern "C" fn selected_path() -> *mut Json {
    let n: i32 = selection_count();
    if n == 0 || n > 4095 {
        return null_mut::<Json>();
    }
    let chain: *mut V = (resize(null_mut::<c_void>(), 8192usize * size_of::<V>()) as *mut V);
    let mut used: [bool; 4096] = [false; 4096];
    let mut a: i32 = 4096;
    let mut b: i32 = a;
    let mut closed: bool = false;
    'to_invalid: {
        {
            let mut k: i32 = 0;
            while k < n {
                {
                    let mut found: bool = false;
                    {
                        let mut i: i32 = 0;
                        'cycle2: while i < n {
                            {
                                if *(&raw mut used as *mut bool).offset(i as isize) {
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                                let o: *mut Json = selected_at(i);
                                let list: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                                let len: i32 = count(list);
                                if (!here(o)
                                    || (!is(
                                        o,
                                        c"kind".as_ptr().cast_mut(),
                                        c"line".as_ptr().cast_mut(),
                                    ) && !is(
                                        o,
                                        c"kind".as_ptr().cast_mut(),
                                        c"polyline".as_ptr().cast_mut(),
                                    ))
                                    || len < 2
                                    || (len + b) - a - (if k != 0 { 1 } else { 0 }) > 4096
                                    || ((flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0
                                        && n != 1))
                                {
                                    break 'to_invalid;
                                }
                                let start: V = xy(at(list, 0));
                                let end: V = xy(at(list, len - 1));
                                let mut prepend: bool = false;
                                let mut reverse: bool = false;
                                if k != 0 {
                                    if (dist(*chain.offset((b - 1) as isize), start) <= 0.5f64) {
                                        reverse = false;
                                    } else if (dist(*chain.offset((b - 1) as isize), end) <= 0.5f64)
                                    {
                                        reverse = true;
                                    } else if (dist(*chain.offset(a as isize), end) <= 0.5f64) {
                                        prepend = true;
                                    } else if (dist(*chain.offset(a as isize), start) <= 0.5f64) {
                                        prepend = {
                                            let value = true;
                                            reverse = value;
                                            value
                                        };
                                    } else {
                                        {
                                            i += 1;
                                            continue 'cycle2;
                                        }
                                    }
                                }
                                {
                                    let mut z: i32 = if k != 0 { 1 } else { 0 };
                                    while z < len {
                                        {
                                            let pt0: V = xy(at(
                                                list,
                                                if (reverse as i32) != (prepend as i32) {
                                                    (len - z - 1)
                                                } else {
                                                    z
                                                },
                                            ));
                                            if prepend {
                                                (*chain.offset({
                                                    let place = &raw mut a;
                                                    *place -= 1;
                                                    *place
                                                }
                                                    as isize)) = pt0;
                                            } else {
                                                (*chain.offset({
                                                    let place = &raw mut b;
                                                    let old = *place;
                                                    *place += 1;
                                                    old
                                                }
                                                    as isize)) = pt0;
                                            }
                                        }
                                        z += 1;
                                    }
                                }
                                closed = flag(o, c"closed".as_ptr().cast_mut());
                                (*(&raw mut used as *mut bool).offset(i as isize)) = {
                                    let value = true;
                                    found = value;
                                    value
                                };
                                break 'cycle2;
                            }
                            i += 1;
                        }
                    }
                    if !found {
                        break 'to_invalid;
                    }
                }
                k += 1;
            }
        }
        if (b - a > 2 && dist(*chain.offset(a as isize), *chain.offset((b - 1) as isize)) <= 0.5f64)
        {
            closed = true;
            b -= 1;
        }
        let walk: *mut Json = new_route();
        let points: *mut Json = get(walk, c"points".as_ptr().cast_mut());
        {
            let mut i: i32 = a;
            while i < b {
                push(points, point(*chain.offset(i as isize)));
                i += 1;
            }
        }
        free(chain as *mut c_void);
        setbool(walk, c"closed".as_ptr().cast_mut(), closed);
        return walk;
    }
    free(chain as *mut c_void);
    return null_mut::<Json>();
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Preview {
    pub layout: DialogLayout,
    pub paths: *mut Json,
    pub route: Route,
    pub index: i32,
    pub command: i32,
    pub ticks: i32,
    pub changed: bool,
    pub playing: bool,
    pub duration: f64,
    pub elapsed: f64,
    pub offset: f64,
    pub start: u64,
}
unsafe fn pause_path(h: *mut c_void, p: *mut Preview) {
    KillTimer(h, 1u64);
    SetDlgItemTextW(h, 17, wide_ptr!("Preview"));
    (*p).playing = false;
}

unsafe fn seek_path(h: *mut c_void, p: *mut Preview, seconds: f64) {
    (*p).elapsed = clamp(seconds, 0.0f64, (*p).duration);
    let mut value: [u16; 128] = [
        0u16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if (*p).duration > 0.0f64 {
        let frame: i32 = nearest_walk_key(&raw mut (*p).route, (*p).elapsed);
        swprintf(
            &raw mut value as *mut u16,
            (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Point %d    %.2f s"),
            frame + 1,
            (*p).elapsed,
        );
        SendDlgItemMessageW(
            h,
            15,
            (1024 + 5) as u32,
            1u64,
            round(((*p).elapsed * ((*p).ticks as f64)) / (*p).duration) as i64,
        );
    } else {
        SendDlgItemMessageW(h, 15, (1024 + 5) as u32, 1u64, 0i64);
    }
    SetDlgItemTextW(h, 23, &raw mut value as *mut u16);
    InvalidateRect(GetDlgItem(h, 14), null_mut::<tagRECT>(), 0);
}

unsafe fn preview_path(h: *mut c_void, p: *mut Preview, index: i32) {
    pause_path(h, p);
    (*p).index = index;
    release_route(&raw mut (*p).route);
    let walk: *mut Json = at((*p).paths, index);
    let ready: bool = !walk.is_null() && (path_curve(walk, &raw mut (*p).route) as i32) != 0;
    if ready {
        route_heights(plan(), walk, &raw mut (*p).route);
    }
    (*p).duration = if (ready as i32) != 0 {
        (*p).route.duration
    } else {
        0.0f64
    };
    let mut value: [u16; 256] = [
        78u16, 111, 32, 117, 115, 97, 98, 108, 101, 32, 112, 97, 116, 104, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if ready {
        let mut len: [i8; 64] = [0; 64];
        plan_length(&raw mut len as *mut i8, (*p).route.length, plan());
        let mut width: [u16; 96] = [0; 96];
        wide(
            &raw mut width as *mut u16,
            ((size_of::<[u16; 96]>() / size_of::<u16>()) as i32),
            &raw mut len as *mut i8,
        );
        swprintf(
            &raw mut value as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%.2f seconds, %ls%ls"),
            (*p).duration,
            &raw mut width as *mut u16,
            if (*p).duration > 300.0f64 {
                wide_ptr!("\nVideo limit is 5 minutes.")
            } else {
                wide_ptr!("")
            },
        );
    }
    SetDlgItemTextW(h, 16, &raw mut value as *mut u16);
    let source: *mut Json = if !walk.is_null() {
        find_id(get(plan(), c"walkPaths".as_ptr().cast_mut()), id(walk))
    } else {
        null_mut::<Json>()
    };
    let editable: bool = !source.is_null() && !item_locked(source);
    {
        let mut i: i32 = 12;
        while i <= 22 {
            if i != 14 && i != 16 {
                EnableWindow(
                    GetDlgItem(h, i),
                    (if i <= 13 {
                        (editable as i32)
                    } else {
                        (((ready as i32) != 0
                            && (i != 18 || (*p).duration <= 300.0f64)
                            && (i != 19 || (editable as i32) != 0)) as i32)
                    }),
                );
            }
            i += 1;
        }
    }
    (*p).ticks = fmax(1000.0f64, ceil((*p).duration * 100.0f64)) as i32;
    SendDlgItemMessageW(h, 15, (1024 + 8) as u32, 0u64, (*p).ticks as i64);
    SendDlgItemMessageW(h, 15, (1024 + 9) as u32, 0u64, 0i64);
    if ready {
        {
            let mut i: i32 = 1;
            while i + 1 < (*p).route.controls {
                {
                    let k: Key = *(*p).route.keys.offset(i as isize);
                    if count(get(k.point, c"key".as_ptr().cast_mut())) != 0 {
                        SendDlgItemMessageW(
                            h,
                            15,
                            (1024 + 4) as u32,
                            0u64,
                            round((k.arrival * ((*p).ticks as f64)) / (*p).duration) as i64,
                        );
                    }
                }
                i += 1;
            }
        }
    }
    let mut preferred: i32 = if (*p).command != WALK_PLAY
        || (flag(app.prefs, c"recordPath".as_ptr().cast_mut()) as i32) != 0
    {
        18
    } else {
        20
    };
    if IsWindowEnabled(GetDlgItem(h, preferred)) == 0 {
        preferred = 1;
    }
    SendMessageW(h, (1024 + 1) as u32, preferred as u64, 0i64);
    seek_path(h, p, 0.0f64);
}

unsafe fn path_list(h: *mut c_void, p: *mut Preview, mut index: i32) {
    SendDlgItemMessageW(h, 10, 388u32, 0u64, 0i64);
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count((*p).paths) {
            {
                let walk: *mut Json = at((*p).paths, i);
                let mut name: [u16; 512] = [0; 512];
                let mut floor0: [u16; 256] = [0; 256];
                let mut label: [u16; 800] = [0; 800];
                wide(
                    &raw mut name as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    text(walk, c"name".as_ptr().cast_mut()),
                );
                wide(
                    &raw mut floor0 as *mut u16,
                    ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                    text(
                        find_id(levels, text(walk, c"levelId".as_ptr().cast_mut())),
                        c"name".as_ptr().cast_mut(),
                    ),
                );
                swprintf(
                    &raw mut label as *mut u16,
                    (((size_of::<[u16; 800]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%ls%ls%ls"),
                    &raw mut name as *mut u16,
                    if (*(&raw mut floor0 as *mut u16) as i32) != 0 {
                        wide_ptr!("   /   ")
                    } else {
                        wide_ptr!("")
                    },
                    &raw mut floor0 as *mut u16,
                );
                SendDlgItemMessageW(h, 10, 384u32, 0u64, (&raw mut label as *mut u16) as i64);
            }
            i += 1;
        }
    }
    if index >= count((*p).paths) {
        index = count((*p).paths) - 1;
    }
    SendDlgItemMessageW(h, 10, 390u32, index as u64, 0i64);
    preview_path(h, p, index);
}

unsafe fn edit_key(h: *mut c_void, p: *mut Preview, walk: *mut Json) {
    if walk.is_null() || (*p).duration == 0.0 {
        return;
    }
    pause_path(h, p);
    let closest0: i32 = nearest_walk_key(&raw mut (*p).route, (*p).elapsed);
    if walk_frame_editor(h, walk, &raw mut (*p).route, closest0) {
        (*p).changed = true;
        preview_path(h, p, (*p).index);
        if (*p).duration > 0.0f64 && closest0 < (*p).route.controls {
            seek_path(h, p, (*(*p).route.keys.offset(closest0 as isize)).arrival);
        }
    }
}

unsafe extern "C" fn paths_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut p: *mut Preview = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut Preview);
    if msg == 272u32 {
        static mut anchors: [DialogAnchor; 15] = unsafe {
            [
                DialogAnchor {
                    id: 10,
                    flags: GROW_Y,
                },
                DialogAnchor {
                    id: 12,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 13,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 14,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 15,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 16,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 17,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 18,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 19,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 20,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 21,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 22,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 23,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 1,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 2,
                    flags: MOVE_X | MOVE_Y,
                },
            ]
        };
        p = lp as *mut Preview;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        init_dialog_layout(
            h,
            &raw mut (*p).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 15]>() / size_of::<DialogAnchor>()) as i32),
        );
        let selection: *mut Json =
            find_id(get(plan(), c"walkPaths".as_ptr().cast_mut()), id(app.sel));
        let mut active: *mut Json = if (*p).command == WALK_FILE {
            walk_panel_path()
        } else {
            selection
        };
        if active.is_null() {
            active = if !selection.is_null() {
                selection
            } else {
                walk_panel_path()
            };
        }
        let mut index: i32 = -1i32;
        {
            let mut i: i32 = 0;
            'cycle1: while i < count((*p).paths) {
                {
                    let walk: *mut Json = at((*p).paths, i);
                    if !active.is_null()
                        && (is(walk, c"id".as_ptr().cast_mut(), id(active)) as i32) != 0
                    {
                        index = i;
                        break 'cycle1;
                    }
                    if (index < 0
                        && (is(walk, c"levelId".as_ptr().cast_mut(), level_id()) as i32) != 0)
                    {
                        index = i;
                    }
                }
                i += 1;
            }
        }
        path_list(h, p, if index >= 0 { index } else { 0 });
        return 1i64;
    }
    if p.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*p).layout, msg, wp, lp) {
        return 1i64;
    }
    let walk: *mut Json = at((*p).paths, (*p).index);
    if msg == 43u32 && wp == 14u64 {
        let draw: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        theme_fill((*draw).hDC, &raw mut (*draw).rcItem, ui_palette.field);
        if (*p).duration > 0.0f64 {
            let camera: *mut Json = walk_camera(walk, &raw mut (*p).route, (*p).elapsed);
            draw_camera((*draw).hDC, (*draw).rcItem, camera);
            drop(camera);
        }
        return 1i64;
    }
    if msg == 275u32 && wp == 1u64 && ((*p).playing as i32) != 0 {
        let t: f64 = (*p).offset + ((GetTickCount64() - (*p).start) as f64) * 0.001f64;
        seek_path(h, p, t);
        if t >= (*p).duration {
            pause_path(h, p);
        }
        return 1i64;
    }
    if msg == 276u32 {
        pause_path(h, p);
        seek_path(
            h,
            p,
            ((SendDlgItemMessageW(h, 15, 1024u32, 0u64, 0i64) as f64) * (*p).duration)
                / ((*p).ticks as f64),
        );
        return 1i64;
    }
    if msg == 16u32 {
        EndDialog(h, 2i64);
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    if ((((wp & 65535u64) as u16) as i32) == 12
        || (((wp & 65535u64) as u16) as i32) == 13
        || (((wp & 65535u64) as u16) as i32) == 19)
        && IsWindowEnabled(GetDlgItem(h, ((wp & 65535u64) as u16) as i32)) == 0
    {
        return 1i64;
    }
    'cases2: {
        match ((wp & 65535u64) as u16) as i32 {
            10 => {
                if ((((wp >> 16) & 65535u64) as u16) as i32) == 1 {
                    preview_path(
                        h,
                        p,
                        (SendMessageW(GetDlgItem(h, 10), 392u32, 0u64, 0i64) as u32) as i32,
                    );
                } else if ((((wp >> 16) & 65535u64) as u16) as i32) == 2 {
                    SendMessageW(h, 273u32, 12u64, 0i64);
                }
            }
            12 => {
                if !walk.is_null() {
                    pause_path(h, p);
                    let edit: *mut Json = copy(walk);
                    if path_spec(h, edit) {
                        drop(walk);
                        (*(*(*p).paths).child.offset((*p).index as isize)) = edit;
                        (*p).changed = true;
                        path_list(h, p, (*p).index);
                    } else {
                        drop(edit);
                    }
                }
            }
            13 => {
                if !walk.is_null() {
                    pause_path(h, p);
                    remove_at((*p).paths, (*p).index);
                    (*p).changed = true;
                    path_list(h, p, (*p).index);
                }
            }
            17 => {
                if (*p).playing {
                    pause_path(h, p);
                } else if (*p).duration > 0.0f64
                    && SetTimer(h, 1u64, 33u32, null_mut::<c_void>()) != 0
                {
                    if (*p).elapsed >= (*p).duration {
                        seek_path(h, p, 0.0f64);
                    }
                    (*p).offset = (*p).elapsed;
                    (*p).start = GetTickCount64();
                    (*p).playing = true;
                    SetDlgItemTextW(h, 17, wide_ptr!("Pause"));
                }
            }
            19 => {
                edit_key(h, p, walk);
            }
            21 | 22 => {
                pause_path(h, p);
                if (*p).duration > 0.0f64 {
                    seek_path(
                        h,
                        p,
                        adjacent_walk_key(
                            &raw mut (*p).route,
                            (*p).elapsed,
                            (((wp & 65535u64) as u16) as i32) == 21,
                        ),
                    );
                }
            }
            18 | 20 => {
                if IsWindowEnabled(GetDlgItem(h, ((wp & 65535u64) as u16) as i32)) == 0 {
                    return 1i64;
                }
                EndDialog(h, ((wp & 65535u64) as u16) as i64);
            }
            1 | 2 => {
                EndDialog(h, ((wp & 65535u64) as u16) as i64);
            }
            _ => {
                return 0i64;
            }
        }
    }
    return 1i64;
}

unsafe fn choose_path(cmd: i32) -> *mut Json {
    let paths: *mut Json = get(plan(), c"walkPaths".as_ptr().cast_mut());
    if count(paths) == 0 {
        if native_prompt(
            app.main,
            wide_ptr!("There are no walkthrough paths. Draw a path on the floor plan now?"),
            wide_ptr!("Walkthrough Paths"),
            (4 | 32) as u32,
        ) == 6
        {
            show_view(PLAN_VIEW);
            set_tool(WALK_PATH);
        }
        return null_mut::<Json>();
    }
    let mut p: Preview = Preview {
        paths: copy(paths),
        command: cmd,
        ..zeroed()
    };
    let result: i64 = native_dialog(
        app.instance,
        (205u16 as u64) as *mut u16,
        app.main,
        paths_dialog as *mut c_void,
        &raw mut p as i64,
    );
    release_route(&raw mut p.route);
    let walk: *mut Json = if result == 18i64 || result == 20i64 {
        copy(at(p.paths, p.index))
    } else {
        null_mut::<Json>()
    };
    if (result == 1i64 || !walk.is_null())
        && (p.changed as i32) != 0
        && json_stamp(0u64, paths) != json_stamp(0u64, p.paths)
    {
        select_one(null_mut::<Json>());
        put(plan(), c"walkPaths".as_ptr().cast_mut(), p.paths);
        changed(true);
    } else {
        drop(p.paths);
    }
    if cmd == WALK_PLAY && !walk.is_null() && !app.prefs.is_null() {
        setbool(
            app.prefs,
            c"recordPath".as_ptr().cast_mut(),
            result == 18i64,
        );
        preferences_save();
    }
    if !walk.is_null() && result == 20i64 {
        let opts: *mut Json = node(OBJECT);
        let mut f: [Setting; 2] = [
            Setting {
                page: wide_ptr!("Playback"),
                path: c"loop".as_ptr().cast_mut(),
                label: wide_ptr!("Repeat"),
                type_: CHECK_BOX,
                initial: flag(walk, c"closed".as_ptr().cast_mut()) as i32 as f64,
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Playback"),
                path: c"speed".as_ptr().cast_mut(),
                label: wide_ptr!("Playback speed"),
                type_: REAL_VALUE,
                initial: 1.0f64,
                min: 0.1f64,
                max: 16.0f64,
                ..zeroed()
            },
        ];
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Play Walkthrough"),
            target: opts,
            fields: &raw mut f as *mut Setting,
            count: ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32),
            ..zeroed()
        };
        if (inspect_settings(&raw mut ui) as i32) != 0
            && !walk_play(
                walk,
                option(
                    opts,
                    c"loop".as_ptr().cast_mut(),
                    flag(walk, c"closed".as_ptr().cast_mut()),
                ),
                number(opts, c"speed".as_ptr().cast_mut(), 1.0f64),
            )
        {
            notice(wide_ptr!(
                "The route could not be played. Check the path length and speed."
            ));
        }
        drop(opts);
        drop(walk);
        return null_mut::<Json>();
    }
    return walk;
}

unsafe extern "C" fn panorama_width(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let initial: *mut Json = context as *mut Json;
    let custom: bool = is(
        if !get(edits, c"size".as_ptr().cast_mut()).is_null() {
            edits
        } else {
            initial
        },
        c"size".as_ptr().cast_mut(),
        c"custom".as_ptr().cast_mut(),
    );
    enable_inspector_field(h, c"width".as_ptr().cast_mut(), custom);
}

unsafe fn still_options(opt: *mut Json, panorama: bool) -> bool {
    let pose: *mut Json = if (panorama as i32) != 0 && app.view == PLAN_VIEW {
        recent_camera_pose()
    } else {
        app.lens
    };
    if (panorama as i32) != 0
        && ((orthographic_view() as i32) != 0
            || (is(
                pose,
                c"kind".as_ptr().cast_mut(),
                c"orthographic".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        notice(wide_ptr!(
            "Use a perspective camera or Walkthrough view to export a 360 degree panorama."
        ));
        return false;
    }
    let mut width: f64 = number(app.prefs, c"panoSize".as_ptr().cast_mut(), 4096.0f64);
    if !whole(width, 128, 8192) || ((width as i32) & 1) != 0 {
        width = 4096.0f64;
    }
    let defaults: *mut Json = render_options(plan(), pose);
    setnum(
        opt,
        c"samples".as_ptr().cast_mut(),
        if (panorama as i32) != 0 {
            1.0f64
        } else {
            clamp(
                num(defaults, c"ptMaxSamples".as_ptr().cast_mut()),
                1.0f64,
                8.0f64,
            )
        },
    );
    setnum(
        opt,
        c"bounces".as_ptr().cast_mut(),
        if (panorama as i32) != 0 {
            0.0f64
        } else {
            clamp(
                number(defaults, c"ptBounces".as_ptr().cast_mut(), 2.0f64),
                0.0f64,
                20.0f64,
            )
        },
    );
    drop(defaults);
    setstr(
        opt,
        c"format".as_ptr().cast_mut(),
        c"png".as_ptr().cast_mut(),
    );
    let mut fields: [Setting; 7] = [zeroed::<Setting>(); 7];
    let mut n: i32 = 0;
    if panorama {
        setstr(
            opt,
            c"size".as_ptr().cast_mut(),
            if width == 2048.0f64 {
                c"2048".as_ptr().cast_mut()
            } else {
                (if width == 4096.0f64 {
                    c"4096".as_ptr().cast_mut()
                } else {
                    (if width == 8192.0f64 {
                        c"8192".as_ptr().cast_mut()
                    } else {
                        c"custom".as_ptr().cast_mut()
                    })
                })
            },
        );
        setnum(opt, c"width".as_ptr().cast_mut(), width);
        (*(( &raw mut fields  as *mut Setting)).offset({ let place =  &raw mut n ; let old = *place; *place += 1; old } as isize)) = Setting { page: wide_ptr!("Image"), path: c"size".as_ptr().cast_mut(), label: wide_ptr!("Panorama size"), type_: CHOICE, initial: 1.0f64, min: 0.0f64, max: 0.0f64, options: c"2048=2048 x 1024 (preview)|4096=4096 x 2048 (recommended)|8192=8192 x 4096 (maximum)|custom=Custom size".as_ptr().cast_mut(), ..zeroed() };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Image"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Custom width (even)"),
            type_: INTEGER,
            initial: 4096.0f64,
            min: 128.0f64,
            max: 8192.0f64,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Image"),
            path: c"_format".as_ptr().cast_mut(),
            label: wide_ptr!("Output"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Spherical PNG, 2:1 for 360 degree viewers"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        };
    } else {
        setnum(opt, c"width".as_ptr().cast_mut(), 1280.0f64);
        setnum(opt, c"height".as_ptr().cast_mut(), 720.0f64);
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Image"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width in pixels"),
            type_: INTEGER,
            initial: 1280.0f64,
            min: 64.0f64,
            max: 8192.0f64,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Image"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height in pixels"),
            type_: INTEGER,
            initial: 720.0f64,
            min: 64.0f64,
            max: 8192.0f64,
            ..zeroed()
        };
    }
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Image"),
        path: c"samples".as_ptr().cast_mut(),
        label: wide_ptr!("Samples per pixel"),
        type_: INTEGER,
        initial: 1.0f64,
        min: 1.0f64,
        max: 256.0f64,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Image"),
        path: c"bounces".as_ptr().cast_mut(),
        label: wide_ptr!("Light bounces"),
        type_: INTEGER,
        initial: 0.0f64,
        min: 0.0f64,
        max: 20.0f64,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Image"),
        path: c"exposure".as_ptr().cast_mut(),
        label: wide_ptr!("Exposure"),
        type_: REAL_VALUE,
        initial: 0.0f64,
        min: -10i32 as f64,
        max: 10.0f64,
        ..zeroed()
    };
    let mut ui: Inspector = Inspector {
        title: if (panorama as i32) != 0 {
            wide_ptr!("Export 360 Panorama")
        } else {
            wide_ptr!("Path Traced Image")
        },
        target: opt,
        fields: &raw mut fields as *mut Setting,
        count: n,
        context: opt as *mut c_void,
        on_edit: (if (panorama as i32) != 0 {
            (panorama_width as *mut c_void)
        } else {
            null_mut::<c_void>()
        }),
        ..zeroed()
    };
    'cycle1: while inspect_settings(&raw mut ui) {
        if panorama {
            if !is(
                opt,
                c"size".as_ptr().cast_mut(),
                c"custom".as_ptr().cast_mut(),
            ) {
                setnum(
                    opt,
                    c"width".as_ptr().cast_mut(),
                    atoi(text(opt, c"size".as_ptr().cast_mut())) as f64,
                );
            }
            if ((num(opt, c"width".as_ptr().cast_mut()) as i32) & 1) != 0 {
                notice(wide_ptr!(
                    "Enter an even panorama width so the height is exactly half the width."
                ));
                {
                    continue 'cycle1;
                }
            }
            if !app.prefs.is_null() {
                setnum(
                    app.prefs,
                    c"panoSize".as_ptr().cast_mut(),
                    num(opt, c"width".as_ptr().cast_mut()),
                );
                preferences_save();
            }
        } else if num(opt, c"width".as_ptr().cast_mut()) * num(opt, c"height".as_ptr().cast_mut())
            > 16777216.0f64
        {
            notice(wide_ptr!("Choose a size up to 16 megapixels."));
            {
                continue 'cycle1;
            }
        }
        return true;
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn media_command(mut cmd: i32) {
    if cmd == PATH_FROM_CAD || cmd == WALK_PATH {
        let walk: *mut Json = if cmd == WALK_PATH {
            app.draft_path
        } else {
            selected_path()
        };
        if cmd == WALK_PATH {
            app.draft_path = null_mut::<Json>();
            app.walk_click_valid = false;
            let pts: *mut Json = get(walk, c"points".as_ptr().cast_mut());
            let mut prev: i32 = 0;
            {
                let mut k: i32 = 1;
                while k < count(pts) {
                    if dist(xy(at(pts, prev)), xy(at(pts, k))) <= 2.0f64 {
                        remove_at(pts, k);
                    } else {
                        prev = {
                            let place = &raw mut k;
                            let old = *place;
                            *place += 1;
                            old
                        };
                    }
                }
            }
            if count(pts) < 2 {
                drop(walk);
                redraw();
                return;
            }
        }
        if walk.is_null() {
            notice(wide_ptr!(
                "Select one CAD polyline or a connected chain of CAD lines on this floor."
            ));
            return;
        }
        if walk_curve(walk, null_mut::<*mut V>(), null_mut::<i32>()) == 0.0 {
            notice(wide_ptr!(
                "The path is too short or too long. Choose another route."
            ));
        } else if cmd == WALK_PATH || (path_spec(app.main, walk) as i32) != 0 {
            let entry: *mut Json = create(plan(), c"walkPaths".as_ptr().cast_mut(), level_id());
            {
                let mut i: i32 = 0;
                while i < count(walk) {
                    put(entry, (*at(walk, i)).key, copy(at(walk, i)));
                    i += 1;
                }
            }
            select_one(entry);
            changed(true);
        }
        drop(walk);
        if cmd == WALK_PATH {
            set_tool(SELECT_TOOL);
        }
        return;
    }
    let mut walk: *mut Json = null_mut::<Json>();
    if cmd == WALK_FILE || cmd == WALK_SELECTED_FILE || cmd == WALK_PLAY {
        walk = choose_path(cmd);
        if walk.is_null() {
            return;
        }
        cmd = WALK_FILE;
    }
    let video: bool = cmd == WALK_FILE || cmd == ORBIT_FILE;
    let pan: bool = cmd == PANORAMA_FILE;
    let opt: *mut Json = node(OBJECT);
    let path: *mut u16 = file_buffer();
    if video {
        let mut name: [i8; 1024] = [0; 1024];
        video_title(
            &raw mut name as *mut i8,
            ((size_of::<[i8; 1024]>() / size_of::<i8>()) as i32),
            cmd == ORBIT_FILE,
        );
        if (video_options(opt, cmd) as i32) != 0
            && (video_path(
                path,
                opt,
                if (*text(walk, c"name".as_ptr().cast_mut()) as i32) != 0 {
                    text(walk, c"name".as_ptr().cast_mut())
                } else {
                    (&raw mut name as *mut i8)
                },
            ) as i32)
                != 0
            && !render_media(path, cmd, opt, walk)
        {
            notice(wide_ptr!("Could not save the video. Check the Windows encoder, file location and path. Videos are limited to 5 minutes or 512 MB."));
        }
    } else {
        if ((still_options(opt, pan) as i32) != 0
            && (choose_picture_path(
                path,
                opt,
                null_mut::<i8>(),
                if (pan as i32) != 0 {
                    c"Panorama".as_ptr().cast_mut()
                } else {
                    c"Path Traced Image".as_ptr().cast_mut()
                },
            ) as i32)
                != 0
            && !render_media(path, cmd, opt, null_mut::<Json>()))
        {
            notice(wide_ptr!(
                "Could not save the image. Check the file location, model size and settings."
            ));
        }
    }
    free(path as *mut c_void);
    drop(opt);
    drop(walk);
}
