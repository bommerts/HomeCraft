use crate::gl::{self, fixed::*};
use crate::*;

const SOLID_LOOK: i32 = 0;
const GHOST_LOOK: i32 = 1;
const FIXTURE_LOOK: i32 = 2;
const GROUND_LOOK: i32 = 3;
const PIPE_LOOK: i32 = 4;
const BORDER_LOOK: i32 = 5;
#[repr(C)]
#[derive(Copy, Clone)]
struct Pane {
    pub a: V3,
    pub b: V3,
    pub c: V3,
    pub rgba: u32,
}
#[derive(Default)]
struct Display {
    pub ghost: *mut Display,
    pub last_owner: *mut Json,
    pub last_look: i32,
    pub book: MaterialBook,
    pub active: i32,
    pub begun: bool,
    pub opaque: bool,
    pub tinted: bool,
    pub clay: u32,
    pub glass: u32,
    pub glass_opacity: f64,
    pub outline: bool,
    pub auto_member: bool,
    pub member: *mut Timber,
    pub proxy: Timber,
    pub bounds: Bounds,
    pub low: f64,
    pub high: f64,
    pub edges: FeatureMesh,
    pub features: FeatureMesh,
    panes: Vec<Pane>,
    pub lines: bool,
    pub shell: bool,
    pub skip: bool,
    pub cached: bool,
    pub transparent: bool,
    pub edge_owner: *mut Json,
    pub edge_level: *mut Json,
    pub special: *mut i8,
    pub group: u32,
}
/* Upload once after compiling the list. Windows' OpenGL 1.1 implementation
otherwise replays image conversion and mip generation for every orbit. */

pub(crate) fn swap_red_blue(c: u32) -> u32 {
    (c & 0xff00ff00) | ((c >> 16) & 0xff) | ((c & 0xff) << 16)
}

fn upload_pixels(name: u32, width: i32, height: i32, pixels: &mut [u32]) -> bool {
    if name == 0 || gl::pixel_count(width, height) != Some(pixels.len()) {
        return false;
    }
    for pixel in pixels.iter_mut() {
        *pixel = swap_red_blue(*pixel);
    }
    glBindTexture(3553, name);
    glTexParameteri(3553, 10241, 9987);
    glTexParameteri(3553, 10240, 9729);
    glTexParameteri(3553, 10242, 10497);
    glTexParameteri(3553, 10243, 10497);
    gl::mipmaps(width, height, pixels)
}

/// The material book owns the unique decoded pixel allocation until upload.
unsafe fn upload_texture(map: &MaterialMap) {
    let Some(count) = gl::pixel_count(map.width, map.height) else {
        return;
    };
    if map.texture == 0 || map.pixels.is_null() || !map.pixels.is_aligned() {
        return;
    }
    // SAFETY: the decoded image owns width * height initialized BGRA pixels.
    let pixels = unsafe { std::slice::from_raw_parts_mut(map.pixels, count) };
    upload_pixels(map.texture, map.width, map.height, pixels);
}

unsafe fn bind_surface(d: *mut Display, index: i32, map: *mut MaterialMap) {
    if (*d).begun {
        glEnd();
    }
    if !map.is_null()
        && !(*map).prepared
        && app().list.get() != 0
        && (prepare_map(&raw mut (*d).book, index, plan(), 256, false) as i32) != 0
    {
        (*map).texture = gl::new_texture();
    }
    if !map.is_null() && (*map).texture != 0 {
        glEnable(3553u32);
        glBindTexture(3553u32, (*map).texture);
    } else {
        glDisable(3553u32);
    }
    let gloss: f64 = if !map.is_null() {
        ((1.0f64 - (*map).rough) * (0.18f64 + 0.82f64 * (*map).metal))
    } else {
        0.0f64
    };
    let mut spec: [f32; 4] = [gloss as f32, gloss as f32, gloss as f32, 1.0f32];
    let mut emission: [f32; 4] = [0.0f32, 0.0f32, 0.0f32, 1.0f32];
    if !map.is_null() {
        {
            let mut i: i32 = 0;
            while i < 3 {
                emission[i as usize] = (((*map).glow
                    * ((((*map).light >> (16 - 8 * i)) & 255u32) as f64))
                    / 255.0f64) as f32;
                i += 1;
            }
        }
    }
    gl::material(&emission, &spec);
    glMaterialf(
        1032u32,
        5633u32,
        if !map.is_null() {
            ((1.0f64 + 120.0f64 * (1.0f64 - (*map).rough)) as f32)
        } else {
            0.0f32
        },
    );
    glDepthMask((if ((*d).transparent as i32) != 0 { 0 } else { 1 }) as u8);
    if (((*d).transparent as i32) != 0
        || (!map.is_null()
            && !(*d).opaque
            && ((*map).opacity < 1.0f64 || (*map).transmission > 0.0f64 || (*map).texture != 0)))
    {
        glEnable(3042u32);
        glBlendFunc(770u32, 771u32);
        glEnable(3008u32);
        glAlphaFunc(516u32, 0.00999999977f32);
    } else {
        glDisable(3042u32);
        glDisable(3008u32);
    }
    (*d).active = index;
    (*d).begun = true;
    glBegin(4u32);
}

fn draw_vertex(map: Option<&MaterialMap>, pos: V3, normal: V3, triangle: &[V3; 3]) {
    if let Some(map) = map.filter(|map| map.texture != 0) {
        let uv = if map.flame {
            let [a, b, c] = *triangle;
            card_uv(pos, normal, a, b, c)
        } else {
            textures::map_uv(map, pos, normal)
        };
        glTexCoord2d(uv.x, uv.y);
    }
    glVertex3d(pos.x, pos.y, pos.z);
}

unsafe fn selected_key() -> u64 {
    let mut key: u64 = 0u64;
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            key = (key ^ selected_at(i) as u64).wrapping_mul(1099511628211);
            i += 1;
        }
    }
    return key;
}

unsafe fn member_selected(d: *mut Display) -> bool {
    let m: *mut Timber = (*d).member;
    if m.is_null() {
        return false;
    }
    if !(*m).source.is_null() {
        return selected((*m).source);
    }
    if !(*d).auto_member
        || (*d).proxy.parent != (*m).parent
        || !(strcmp((*d).proxy.role, (*m).role) == 0)
    {
        return false;
    }
    let a: V3 = plus((*m).a, times((*d).proxy.a, -1i32 as f64));
    let b: V3 = plus((*m).b, times((*d).proxy.b, -1i32 as f64));
    return dot3(a, a) + dot3(b, b) < 1e-05f64;
}

unsafe fn collect_edges(d: *mut Display, a: V3, b: V3, c: V3) {
    let mut q: [V3; 3] = [a, b, c];
    {
        let mut i: i32 = 0;
        while i < 3 {
            {
                let x: V3 = q[i as usize];
                if !(*d).bounds.valid {
                    (*d).low = {
                        let value = x.y;
                        (*d).high = value;
                        value
                    };
                }
                include(&raw mut (*d).bounds, v(x.x, x.z));
                (*d).low = fmin((*d).low, x.y);
                (*d).high = fmax((*d).high, x.y);
            }
            i += 1;
        }
    }
    if (*d).edges.n < 43690 {
        edge_triangle(&raw mut (*d).edges, a, b, c, 0u32);
    }
}

unsafe extern "C" fn draw_edge(arg: *mut c_void, a: V3, b: V3) {
    if !arg.is_null() {
        let n: *mut i32 = arg as *mut i32;
        if (*n) >= 1000000 {
            app().feature_limited.set(true);
            return;
        }
        *n += 1;
    }
    glVertex3d(a.x, a.y, a.z);
    glVertex3d(b.x, b.y, b.z);
}

// Share the line treatment with the depth-buffer fallback for very large plans.

#[no_mangle]
pub unsafe extern "C" fn drawing_edges(mode: i32, o: *mut Json) -> DrawingEdges {
    let overlay: bool = mode == SHADED || mode == CLAY || mode == R_DUO || mode == R_WATER;
    let hand: bool = mode == R_HAND
        || ((overlay as i32) != 0 && (flag(o, c"handDrawnOnTop".as_ptr().cast_mut()) as i32) != 0);
    let ink: u32 = if (hand as i32) != 0 {
        color(text(o, c"hdColor".as_ptr().cast_mut()), 2829099u32)
    } else {
        (if mode == R_GLASS {
            ((color(text(o, c"glassColor".as_ptr().cast_mut()), 8365775u32) & 16711422u32) >> 1)
        } else {
            ((if mode == R_WATER {
                4866873
            } else {
                (if mode == CLAY {
                    10722706
                } else {
                    (if mode == LINE_MODE { 1710618 } else { 2105376 })
                })
            }) as u32)
        })
    };
    let alpha: f64 = if (hand as i32) != 0 {
        (if mode == R_HAND { 0.92f64 } else { 0.8f64 })
    } else {
        (if mode == R_WATER {
            (0.72f64
                * clamp(
                    num(o, c"watercolorEdges".as_ptr().cast_mut()),
                    0.0f64,
                    1.0f64,
                ))
        } else {
            ((if mode == R_TECH || mode == CLAY || mode == R_GLASS || mode == LINE_MODE {
                1
            } else {
                0
            }) as f64)
        })
    };
    return DrawingEdges {
        hand: hand,
        ink: ink,
        alpha: alpha,
        width: clamp(
            num(
                o,
                if (hand as i32) != 0 {
                    c"hdThickness".as_ptr().cast_mut()
                } else {
                    c"lineWidth".as_ptr().cast_mut()
                },
            ),
            0.5f64,
            8.0f64,
        ),
    };
}

unsafe fn shell_layer(layer: *mut i8) -> bool {
    const NAMES: [*mut i8; 33] = [
        c"walls".as_ptr().cast_mut(),
        c"floors".as_ptr().cast_mut(),
        c"ceilings".as_ptr().cast_mut(),
        c"roof".as_ptr().cast_mut(),
        c"roofs".as_ptr().cast_mut(),
        c"foundation".as_ptr().cast_mut(),
        c"foundations".as_ptr().cast_mut(),
        c"framing".as_ptr().cast_mut(),
        c"doors".as_ptr().cast_mut(),
        c"windows".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
        c"railings".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"porches".as_ptr().cast_mut(),
        c"columns".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"structure".as_ptr().cast_mut(),
        c"soffits".as_ptr().cast_mut(),
        c"moldings".as_ptr().cast_mut(),
        c"trim".as_ptr().cast_mut(),
        c"gutters".as_ptr().cast_mut(),
        c"fascia".as_ptr().cast_mut(),
        c"skylights".as_ptr().cast_mut(),
        c"dormers".as_ptr().cast_mut(),
        c"chimneys".as_ptr().cast_mut(),
        c"ceiling-framing".as_ptr().cast_mut(),
        c"roof-framing".as_ptr().cast_mut(),
        c"wall-framing".as_ptr().cast_mut(),
        c"floor-framing".as_ptr().cast_mut(),
        c"corner-trim".as_ptr().cast_mut(),
        c"ceiling-planes".as_ptr().cast_mut(),
        c"slabs".as_ptr().cast_mut(),
        c"wall-regions".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 33]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(layer, NAMES[i as usize]) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn hash_text(h: u32, s: *mut i8) -> u32 {
    let bytes = unsafe { std::ffi::CStr::from_ptr(s) }.to_bytes();
    bytes
        .iter()
        .fold(h, |h, &byte| (h ^ u32::from(byte)).wrapping_mul(16777619))
}

unsafe fn edge_layer(d: *mut Display, ref_: *mut FinishRef) {
    let owner: *mut Json = if !ref_.is_null() {
        (*ref_).owner
    } else {
        null_mut::<Json>()
    };
    let level: *mut Json = if !ref_.is_null() {
        (*ref_).level
    } else {
        null_mut::<Json>()
    };
    let mut special: *mut i8 = null_mut::<i8>();
    if !ref_.is_null() {
        if strcmp(
            &raw mut (*ref_).slot as *mut i8,
            c"ceiling".as_ptr().cast_mut(),
        ) == 0
        {
            special = c"ceilings".as_ptr().cast_mut();
        } else if strcmp(
            &raw mut (*ref_).slot as *mut i8,
            c"floor".as_ptr().cast_mut(),
        ) == 0
            || strcmp(
                &raw mut (*ref_).slot as *mut i8,
                c"structure".as_ptr().cast_mut(),
            ) == 0
        {
            special = c"floors".as_ptr().cast_mut();
        } else if strcmp(
            &raw mut (*ref_).slot as *mut i8,
            c"ground".as_ptr().cast_mut(),
        ) == 0
        {
            special = c"ground".as_ptr().cast_mut();
        }
    }
    if ((*d).cached as i32) != 0
        && owner == (*d).edge_owner
        && level == (*d).edge_level
        && special == (*d).special
    {
        return;
    }
    (*d).cached = true;
    (*d).edge_owner = owner;
    (*d).edge_level = level;
    (*d).special = special;
    let layer: *mut i8 = if !special.is_null() {
        special
    } else {
        (if !owner.is_null() {
            object_layer(plan(), owner, default_layer(owner))
        } else {
            c"".as_ptr().cast_mut()
        })
    };
    (*d).shell = shell_layer(layer);
    (*d).skip = strcmp(layer, c"terrain".as_ptr().cast_mut()) == 0
        || strcmp(layer, c"ground".as_ptr().cast_mut()) == 0
        || strcmp(layer, c"site-ground".as_ptr().cast_mut()) == 0
        || strcmp(layer, c"water".as_ptr().cast_mut()) == 0;
    (*d).group = hash_text(
        hash_text(2166136261u32, layer).wrapping_mul(16777619),
        if !level.is_null() {
            id(level)
        } else {
            text(owner, c"levelId".as_ptr().cast_mut())
        },
    );
}

unsafe fn record_features(d: *mut Display, o: *mut Json) {
    let mesh: *mut FeatureMesh = &raw mut (*d).features;
    if (*mesh).n == 0 {
        return;
    }
    let style: DrawingEdges = drawing_edges(app().mode.get(), o);
    let hand: bool = style.hand;
    let mut n: i32 = 0;
    let mut pen: EdgeSketch = EdgeSketch {
        extend: num(o, c"hdExtend".as_ptr().cast_mut()),
        amplitude: num(o, c"hdAmplitude".as_ptr().cast_mut()),
        frequency: num(o, c"hdFrequency".as_ptr().cast_mut()),
        seed: (*mesh).hash,
        draw: Some(draw_edge),
        context: &raw mut n as *mut c_void,
    };
    app().feature_list.set(glGenLists(1));
    if app().feature_list.get() == 0 {
        feature_edges(mesh, None, null_mut::<c_void>());
        return;
    }
    glNewList(app().feature_list.get(), 4864u32);
    glPushAttrib(1048575u32);
    glDisable(2896u32);
    glDisable(3553u32);
    glDisable(3008u32);
    glEnable(3042u32);
    glBlendFunc(770u32, 771u32);
    glDepthFunc(515u32);
    glDepthMask(0u8);
    glDepthRange(
        0.0f64,
        1.0f64
            - (if (hand as i32) != 0 {
                8e-05f64
            } else {
                2.5e-05f64
            }),
    );
    let ink: u32 = style.ink;
    glColor4ub(
        (ink >> 16) as u8,
        (ink >> 8) as u8,
        ink as u8,
        (255.0f64 * style.alpha) as u8,
    );
    glLineWidth(style.width as f32);
    glBegin(1u32);
    if hand {
        feature_edges(mesh, Some(sketch_edge), &raw mut pen as *mut c_void);
    } else {
        feature_edges(mesh, Some(draw_edge), &raw mut n as *mut c_void);
    }
    glEnd();
    glPopAttrib();
    glEndList();
    {
        let place = app().feature_limited.as_ptr();
        *place = ((*place as i32) | ((*mesh).limited as i32)) != 0;
        *place
    };
}

unsafe fn ghost_edges(d: *mut Display) {
    if (*d).edges.n == 0 {
        return;
    }
    glDisable(2896u32);
    glDisable(3553u32);
    glDisable(3008u32);
    glDepthMask(0u8);
    glEnable(3042u32);
    glBlendFunc(770u32, 771u32);
    glLineWidth(1.0f32);
    glColor4ub(111u8, 122u8, 135u8, 102u8);
    glBegin(1u32);
    feature_edges(&raw mut (*d).edges, Some(draw_edge), null_mut::<c_void>());
    glEnd();
}

unsafe fn record_outline(d: *mut Display) {
    if (*d).edges.n == 0 {
        return;
    }
    app().outline_list.set(glGenLists(1));
    if app().outline_list.get() != 0 {
        glNewList(app().outline_list.get(), 4864u32);
        glPushAttrib(1048575u32);
        glDisable(2896u32);
        glDisable(2929u32);
        glDisable(3553u32);
        glEnable(3042u32);
        glBlendFunc(770u32, 771u32);
        glLineWidth(1.5f32);
        let ink: u32 = drawing_colors(app().prefs.get()).line;
        glColor4ub(
            ((ink as u64) & 255u64) as u8,
            (((((ink as u16) as i32) >> 8) as u64) & 255u64) as u8,
            (((ink >> 16) as u64) & 255u64) as u8,
            235u8,
        );
        glBegin(1u32);
        feature_edges(&raw mut (*d).edges, Some(draw_edge), null_mut::<c_void>());
        glColor4ub(
            ((ink as u64) & 255u64) as u8,
            (((((ink as u16) as i32) >> 8) as u64) & 255u64) as u8,
            (((ink >> 16) as u64) & 255u64) as u8,
            140u8,
        );
        let mut box_: [V3; 8] = [V3::default(); 8];
        {
            let mut i: i32 = 0;
            while i < 8 {
                {
                    box_[i as usize] = V3 {
                        x: if (i & 1) != 0 {
                            ((*d).bounds.hi.x + 0.5f64)
                        } else {
                            ((*d).bounds.lo.x - 0.5f64)
                        },
                        y: if (i & 2) != 0 {
                            ((*d).high + 0.5f64)
                        } else {
                            ((*d).low - 0.5f64)
                        },
                        z: if (i & 4) != 0 {
                            ((*d).bounds.hi.y + 0.5f64)
                        } else {
                            ((*d).bounds.lo.y - 0.5f64)
                        },
                    };
                    {
                        let mut bit: i32 = 1;
                        while bit <= 4 {
                            if (i & bit) != 0 {
                                let j: V3 = box_[(i ^ bit) as usize];
                                glVertex3d(
                                    box_[i as usize].x,
                                    box_[i as usize].y,
                                    box_[i as usize].z,
                                );
                                glVertex3d(j.x, j.y, j.z);
                            }
                            bit *= 2;
                        }
                    }
                }
                i += 1;
            }
        }
        glEnd();
        glPopAttrib();
        glEndList();
    } else {
        feature_edges(&raw mut (*d).edges, None, null_mut::<c_void>());
    }
}

unsafe fn xray_look(d: *mut Display, ref_: *mut FinishRef, code: u32) -> i32 {
    if (code & 134217728u32) != 0 {
        return BORDER_LOOK;
    }
    if (code & 268435456u32) != 0 {
        return PIPE_LOOK;
    }
    if !ref_.is_null()
        && strcmp(
            &raw mut (*ref_).slot as *mut i8,
            c"ground".as_ptr().cast_mut(),
        ) == 0
    {
        return GROUND_LOOK;
    }
    let owner: *mut Json = if !ref_.is_null() {
        (*ref_).owner
    } else {
        null_mut::<Json>()
    };
    if owner.is_null() {
        return GHOST_LOOK;
    }
    if owner != (*d).last_owner {
        (*d).last_owner = owner;
        (*d).last_look = GHOST_LOOK;
        if !get(owner, c"catalogId".as_ptr().cast_mut()).is_null() {
            let it: *mut Json = definition(scene_library(), owner);
            if !get(it, c"mep".as_ptr().cast_mut()).is_null() {
                (*d).last_look = SOLID_LOOK;
            } else if !get(it, c"fixtureProfile".as_ptr().cast_mut()).is_null()
                || !get(it, c"gasProfile".as_ptr().cast_mut()).is_null()
                || !cabinet_type(owner).is_null()
            {
                let ports: *mut Json = mep_ports(plan(), owner);
                if count(ports) != 0 {
                    (*d).last_look = FIXTURE_LOOK;
                }
                drop(ports);
            }
        }
    }
    return (*d).last_look;
}

unsafe fn bind_xray(d: *mut Display, look: i32) {
    if (*d).begun {
        glEnd();
    }
    glDisable(2896u32);
    glDisable(3553u32);
    glDisable(3008u32);
    if look == BORDER_LOOK {
        glEnable(2884u32);
        glCullFace(1028u32);
    } else {
        glDisable(2884u32);
    }
    if look == GHOST_LOOK || look == FIXTURE_LOOK {
        glDepthMask(0u8);
        glEnable(3042u32);
        glBlendFunc(770u32, 771u32);
    } else {
        glDepthMask(1u8);
        glDisable(3042u32);
    }
    (*d).active = (-1i32) - look;
    (*d).begun = true;
    glBegin(4u32);
}

/* Translucent panes must be composited after the opaque surfaces and sky.
Keeping them separate also lets hidden-line depth tests see through them. */

fn save_pane(
    panes: &mut Vec<Pane>,
    [a, b, c]: [V3; 3],
    rgb: u32,
    map: Option<&MaterialMap>,
    glass: u32,
    glass_opacity: f64,
) -> bool {
    if panes.len() >= 262_144 || panes.try_reserve(1).is_err() {
        return false;
    }
    let (color, alpha) = match app().mode.get() {
        R_GLASS => (glass, glass_opacity),
        R_HAND => (15660024, 0.25),
        LINE_MODE | R_TECH => (14543090, 0.3),
        CLAY => (15134451, 0.3),
        _ => (
            rgb,
            map.map_or(0.3, |m| m.opacity * (1.0 - m.transmission * 0.7)),
        ),
    };
    panes.push(Pane {
        a,
        b,
        c,
        rgba: (color & 0xffffff) | ((clamp(round(alpha * 255.0), 0.0, 255.0) as u32) << 24),
    });
    true
}

fn record_panes(panes: &[Pane]) {
    if panes.is_empty() {
        return;
    }
    let list = glGenLists(1);
    app().pane_list.set(list);
    if list == 0 {
        return;
    }
    glNewList(list, 4864);
    glPushAttrib(1048575);
    glDisable(2896);
    glDisable(3553);
    glDisable(3008);
    glEnable(3042);
    glBlendFunc(770, 771);
    glDepthMask(0);
    glBegin(4);
    for pane in panes {
        let [b, g, r, alpha] = pane.rgba.to_le_bytes();
        glColor4ub(r, g, b, alpha);
        for vertex in [pane.a, pane.b, pane.c] {
            glVertex3d(vertex.x, vertex.y, vertex.z);
        }
    }
    glEnd();
    glPopAttrib();
    glEndList();
}

unsafe extern "C" fn triangle(arg: *mut c_void, a: V3, b: V3, c: V3, mut rgb: u32) {
    let d: *mut Display = arg as *mut Display;
    let code: u32 = rgb;
    let mut ref_: *mut FinishRef = null_mut::<FinishRef>();
    let mut index: i32 = -1i32;
    let mut active: bool = ((*d).outline as i32) != 0 && (member_selected(d) as i32) != 0;
    if (rgb & 536870912u32) != 0 {
        section_vertex(a);
        section_vertex(b);
        section_vertex(c);
        rgb = 3749427u32;
    }
    if ((rgb & 1073741824u32) != 0 && ((rgb & 16777215u32) as i32) < (*d).book.count) {
        ref_ = (*d).book.refs.offset(((rgb & 16777215u32) as i32) as isize);
        if ((*d).outline as i32) != 0 && (selected((*ref_).owner) as i32) != 0 {
            active = true;
        }
        rgb = (*ref_).rgb;
        if app().mode.get() != CLAY
            && app().mode.get() != LINE_MODE
            && app().mode.get() != R_GLASS
            && app().mode.get() != R_TECH
            && app().mode.get() != R_HAND
        {
            index = (*ref_).map;
        }
    }
    let look: i32 = if !(*d).ghost.is_null() {
        xray_look(d, ref_, code)
    } else {
        SOLID_LOOK
    };
    if look != 0 {
        index = (-1i32) - look;
    }
    let map: *mut MaterialMap = (if index >= 0 {
        (*d).book.maps.offset(index as isize)
    } else {
        null_mut::<MaterialMap>()
    });
    if mirror_surface(map) {
        mirror_face(a, b, c);
    }
    let original: *mut MaterialMap = (if !ref_.is_null() && (*ref_).map >= 0 {
        (*d).book.maps.offset((*ref_).map as isize)
    } else {
        null_mut::<MaterialMap>()
    });
    let glass: bool = ((!ref_.is_null()
        && strcmp(
            &raw mut (*ref_).slot as *mut i8,
            c"glass".as_ptr().cast_mut(),
        ) == 0)
        || (!original.is_null()
            && ((*original).transmission > 0.3f64 || (*original).opacity < 0.65f64)));
    if (*d).lines {
        edge_layer(d, ref_);
        if !(*d).skip && !glass {
            edge_triangle(&raw mut (*d).features, a, b, c, (*d).group);
        }
    }
    let transparent: bool = (if app().mode.get() == R_GLASS {
        ((((*d).shell as i32) != 0 || (glass as i32) != 0) as i32)
    } else {
        ((look == 0 && !(*d).opaque && (glass as i32) != 0) as i32)
    }) != 0;
    if (active as i32) != 0 && look != BORDER_LOOK {
        collect_edges(d, a, b, c);
    }
    if (transparent as i32) != 0
        && (*d).ghost.is_null()
        && save_pane(
            &mut (*d).panes,
            [a, b, c],
            rgb,
            original.as_ref(),
            (*d).glass,
            (*d).glass_opacity,
        )
    {
        return;
    }
    if !(*d).begun || index != (*d).active || ((*d).transparent as i32) != (transparent as i32) {
        (*d).transparent = transparent;
        if look != 0 {
            bind_xray(d, look);
        } else {
            if !(*d).ghost.is_null() {
                if (*d).begun {
                    glEnd();
                }
                (*d).begun = false;
                glEnable(2896u32);
                glDisable(2884u32);
                glDepthMask(1u8);
            }
            bind_surface(d, index, map);
        }
    }
    let normal: V3 = normalized(normal3(
        plus(b, times(a, -1i32 as f64)),
        plus(c, times(a, -1i32 as f64)),
    ));
    if look == GHOST_LOOK
        && (*(*d).ghost).edges.n < 43690
        && (ref_.is_null() || get((*ref_).owner, c"catalogId".as_ptr().cast_mut()).is_null())
    {
        collect_edges((*d).ghost, a, b, c);
    }
    glNormal3d(normal.x, normal.y, normal.z);
    if look == GHOST_LOOK {
        rgb = 12896978u32;
    } else if look == FIXTURE_LOOK {
        rgb = 16053751u32;
    } else if look == GROUND_LOOK {
        rgb = 14935777u32;
    } else if look == PIPE_LOOK || look == BORDER_LOOK {
        if !ref_.is_null() {
            rgb = color(
                text(run_info((*ref_).owner), c"color".as_ptr().cast_mut()),
                rgb,
            );
        }
        if look == BORDER_LOOK {
            rgb = (rgb & 16711422u32) >> 1;
        }
    } else if (transparent as i32) != 0 && app().mode.get() == CLAY {
        rgb = 15134451u32;
    } else if (transparent as i32) != 0 && app().mode.get() == R_TECH {
        rgb = 14543090u32;
    } else if app().mode.get() == CLAY {
        rgb = if ((*d).tinted as i32) != 0 {
            rgb
        } else {
            (*d).clay
        };
    } else if app().mode.get() == R_HAND {
        rgb = 16645110u32;
    } else if app().mode.get() == LINE_MODE || app().mode.get() == R_TECH {
        if glass {
            rgb = 10467017u32;
        } else if !original.is_null() && (*original).glow > 0.0f64 {
            rgb = 16774876u32;
        } else if !ref_.is_null()
            && strcmp(
                &raw mut (*ref_).slot as *mut i8,
                c"ground".as_ptr().cast_mut(),
            ) == 0
        {
            rgb = 15987437u32;
        }
    } else if app().mode.get() == R_GLASS {
        rgb = if (transparent as i32) != 0 {
            (*d).glass
        } else {
            ((((*d).glass & 16579836u32) >> 2) + 12566463u32)
        };
    } else if !map.is_null() && (*map).texture != 0 {
        rgb = 16777215u32;
    }
    let opacity: f64 = if look == GHOST_LOOK {
        0.13f64
    } else {
        (if look == FIXTURE_LOOK {
            0.42f64
        } else {
            (if look != 0 {
                1.0f64
            } else {
                (if app().mode.get() == R_GLASS {
                    (if (transparent as i32) != 0 {
                        (*d).glass_opacity
                    } else {
                        1.0f64
                    })
                } else {
                    (if (transparent as i32) != 0 && map.is_null() {
                        0.3f64
                    } else {
                        (if !map.is_null() && !(*d).opaque {
                            ((*map).opacity * (1.0f64 - (*map).transmission * 0.7f64))
                        } else {
                            1.0f64
                        })
                    })
                })
            })
        })
    };
    glColor4ub(
        (rgb >> 16) as u8,
        (rgb >> 8) as u8,
        rgb as u8,
        clamp(round(255.0f64 * opacity), 0.0f64, 255.0f64) as u8,
    );
    let vertices = [a, b, c];
    // SAFETY: a non-null map belongs to the scene's live material book.
    let material = unsafe { map.as_ref() };
    for vertex in vertices {
        draw_vertex(material, vertex, normal, &vertices);
    }
}

#[no_mangle]
pub unsafe extern "C" fn clear_camera() {
    drop(app().lens.take());
    app().camera_moved.set(false);
    app().focus_length.set(0.0f64);
    app().fit_aspect.set(0.0f64);
    app().fit_box.set(ViewBox::default());
}

#[no_mangle]
pub unsafe extern "C" fn orthographic_view() -> bool {
    return app().view.get() == ISO_VIEW
        || app().view.get() == FRONT_VIEW
        || app().view.get() == SIDE_VIEW
        || ((app().view.get() == FRAME_VIEW || app().view.get() == FLOOR_VIEW)
            && (is(
                app().lens.get(),
                c"kind".as_ptr().cast_mut(),
                c"orthographic".as_ptr().cast_mut(),
            ) as i32)
                != 0);
}

#[no_mangle]
pub unsafe extern "C" fn current_camera() -> *mut Json {
    return (if (*id(app().lens.get()) as i32) != 0 {
        find_id(
            get(plan(), c"cameras".as_ptr().cast_mut()),
            id(app().lens.get()),
        )
    } else {
        null_mut::<Json>()
    });
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct MeasureView {
    pub house: ViewBox,
    pub contents: ViewBox,
    pub current: *mut ViewBox,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Overview {
    pub target: V3,
    pub distance: f64,
    pub yaw: f64,
    pub pitch: f64,
}
unsafe fn view_vertex(box_: *mut ViewBox, a: V3) {
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, a.x as f64) <= 0)
        || !(fpclassify(2, 1, -1i32, -2i32, 0, a.y as f64) <= 0)
        || !(fpclassify(2, 1, -1i32, -2i32, 0, a.z as f64) <= 0))
    {
        return;
    }
    if !(*box_).valid {
        (*box_).lo = {
            let value = a;
            (*box_).hi = value;
            value
        };
        (*box_).valid = true;
    } else {
        (*box_).lo = V3 {
            x: fmin((*box_).lo.x, a.x),
            y: fmin((*box_).lo.y, a.y),
            z: fmin((*box_).lo.z, a.z),
        };
        (*box_).hi = V3 {
            x: fmax((*box_).hi.x, a.x),
            y: fmax((*box_).hi.y, a.y),
            z: fmax((*box_).hi.z, a.z),
        };
    }
}

unsafe extern "C" fn measure_part(
    ctx: *mut c_void,
    level: *mut Json,
    owner: *mut Json,
    layer: *mut i8,
) {
    level;
    let m: *mut MeasureView = ctx as *mut MeasureView;
    if strcmp(layer, c"framing".as_ptr().cast_mut()) == 0
        || strcmp(layer, c"roof-framing".as_ptr().cast_mut()) == 0
    {
        (*m).house.has_frame = true;
    }
    if strcmp(layer, c"site".as_ptr().cast_mut()) == 0
        || strcmp(layer, c"terrain".as_ptr().cast_mut()) == 0
        || strcmp(layer, c"ground".as_ptr().cast_mut()) == 0
    {
        (*m).current = null_mut::<ViewBox>();
    } else if !get(owner, c"catalogId".as_ptr().cast_mut()).is_null()
        || strcmp(layer, c"windows".as_ptr().cast_mut()) == 0
        || strcmp(layer, c"doors".as_ptr().cast_mut()) == 0
    {
        (*m).current = &raw mut (*m).contents;
    } else {
        (*m).current = &raw mut (*m).house;
    }
}

unsafe extern "C" fn measure_vertex_range(ctx: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    rgb;
    let m: *mut MeasureView = ctx as *mut MeasureView;
    if (*m).current.is_null()
        || ((*m).current == (&raw mut (*m).contents) && ((*m).house.valid as i32) != 0)
    {
        return;
    }
    view_vertex((*m).current, a);
    view_vertex((*m).current, b);
    view_vertex((*m).current, c);
}

unsafe fn overview_box(view: i32) -> ViewBox {
    let mut m: MeasureView = MeasureView::default();
    m.current = &raw mut m.house;
    let floor0: bool = view == FLOOR_VIEW;
    let mut s: Scene = Scene {
        lib: scene_library(),
        plan: plan(),
        triangle: Triangle::new(measure_vertex_range),
        user: &raw mut m as *mut c_void,
        framing: view == FRAME_VIEW,
        only_level: (if (floor0 as i32) != 0 {
            level_id()
        } else {
            null_mut::<i8>()
        }),
        omit_roofs: floor0,
        glass: Triangle::new(measure_vertex_range),
        skip_terrain: true,
        part: Some(measure_part),
        ..Default::default()
    };
    scene_build(&raw mut s);
    if m.house.valid {
        return m.house;
    }
    if m.contents.valid {
        return m.contents;
    }
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                let l: *mut Json = find_id(levels, text(w, c"levelId".as_ptr().cast_mut()));
                let y: f64 = num(l, c"elevation".as_ptr().cast_mut());
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let b: V = pt(w, c"b".as_ptr().cast_mut());
                view_vertex(
                    &raw mut m.house,
                    V3 {
                        x: a.x,
                        y: y,
                        z: a.y,
                    },
                );
                view_vertex(
                    &raw mut m.house,
                    V3 {
                        x: b.x,
                        y: y + number(
                            w,
                            c"height".as_ptr().cast_mut(),
                            number(l, c"height".as_ptr().cast_mut(), 96.0f64),
                        ),
                        z: b.y,
                    },
                );
            }
            i += 1;
        }
    }
    return m.house;
}

unsafe fn frame_box_view(
    mut box_: ViewBox,
    direction: V3,
    fov: f64,
    mut aspect: f64,
    ortho: bool,
    floor0: bool,
) -> Overview {
    if !box_.valid {
        if !ortho && !floor0 {
            let home: V3 = V3 {
                x: -300i32 as f64,
                y: 700.0f64,
                z: 1100.0f64,
            };
            return Overview {
                target: V3::default(),
                distance: sqrt(dot3(home, home)),
                yaw: atan2(home.x, home.z),
                pitch: atan2(home.y, hypot(home.x, home.z)),
            };
        }
        box_ = ViewBox {
            lo: V3 {
                x: -120i32 as f64,
                y: 0.0f64,
                z: -120i32 as f64,
            },
            hi: V3 {
                x: 120.0f64,
                y: 96.0f64,
                z: 120.0f64,
            },
            valid: true,
            ..Default::default()
        };
    }
    let back: V3 = normalized(direction);
    let right: V3 = normalized(V3 {
        x: back.z,
        y: 0.0f64,
        z: -back.x,
    });
    let up: V3 = normal3(back, right);
    let mut pose: Overview = Overview {
        target: times(plus(box_.lo, box_.hi), 0.5f64),
        distance: 1.0f64,
        yaw: atan2(back.x, back.z),
        pitch: atan2(back.y, hypot(back.x, back.z)),
    };
    aspect = fmax(0.001f64, aspect);
    let half: f64 = (clamp(fov, 5.0f64, 150.0f64) * 3.141592653589793f64) / 360.0f64;
    if (floor0 as i32) != 0 && !ortho {
        let diff: V3 = plus(box_.hi, times(box_.lo, -1i32 as f64));
        let r: f64 = fmax(120.0f64, sqrt(dot3(diff, diff)) * 0.5f64);
        pose.distance = (0.98f64 * r) / sin(fmin(half, atan(tan(half) * aspect)));
        return pose;
    }
    let mut points: [V3; 8] = [V3::default(); 8];
    {
        let mut i: i32 = 0;
        while i < 8 {
            points[i as usize] = V3 {
                x: if (i & 1) != 0 { box_.hi.x } else { box_.lo.x },
                y: if (i & 2) != 0 { box_.hi.y } else { box_.lo.y },
                z: if (i & 4) != 0 { box_.hi.z } else { box_.lo.z },
            };
            i += 1;
        }
    }
    let span: f64 = tan(half) * 0.92f64;
    {
        let mut pass: i32 = 0;
        'cycle2: while pass < 4 {
            {
                let mut p: [V3; 8] = [V3::default(); 8];
                pose.distance = 1.0f64;
                {
                    let mut i: i32 = 0;
                    while i < 8 {
                        {
                            let d: V3 = plus(points[i as usize], times(pose.target, -1i32 as f64));
                            p[i as usize] = V3 {
                                x: dot3(d, right),
                                y: dot3(d, up),
                                z: dot3(d, back),
                            };
                            let extent: f64 =
                                fmax(fabs(p[i as usize].x) / aspect, fabs(p[i as usize].y));
                            let range: f64 = if (ortho as i32) != 0 {
                                ((extent * 1.08f64) / 0.52f64)
                            } else {
                                fmax(
                                    extent / span + p[i as usize].z,
                                    fmax(1.0f64 + p[i as usize].z, p[i as usize].z / 0.92f64),
                                )
                            };
                            pose.distance = fmax(pose.distance, range);
                        }
                        i += 1;
                    }
                }
                if (ortho as i32) != 0 || pass == 3 {
                    break 'cycle2;
                }
                let mut projected: Bounds = Bounds::default();
                {
                    let mut i: i32 = 0;
                    while i < 8 {
                        {
                            let depth: f64 = pose.distance - p[i as usize].z;
                            if depth > 1e-06f64 {
                                include(
                                    &raw mut projected,
                                    v(p[i as usize].x / depth, p[i as usize].y / depth),
                                );
                            }
                        }
                        i += 1;
                    }
                }
                if !projected.valid {
                    break 'cycle2;
                }
                let shift: V = mul(add(projected.lo, projected.hi), 0.5f64 * pose.distance);
                if fabs(shift.x) + fabs(shift.y) < 0.5f64 {
                    break 'cycle2;
                }
                pose.target = plus(pose.target, plus(times(right, shift.x), times(up, shift.y)));
            }
            pass += 1;
        }
    }
    return pose;
}

unsafe fn canvas_aspect() -> f64 {
    return if app().width.get() > 0 && app().height.get() > 0 {
        ((app().width.get() as f64) / (app().height.get() as f64))
    } else {
        1.6f64
    };
}

unsafe fn overview_pose(view: i32, lens: *mut Json, fov: f64, box_: ViewBox) -> Overview {
    let floor0: bool = view == FLOOR_VIEW;
    let ortho: bool = view == FRONT_VIEW
        || view == SIDE_VIEW
        || view == ISO_VIEW
        || (((floor0 as i32) != 0 || view == FRAME_VIEW)
            && (is(
                lens,
                c"kind".as_ptr().cast_mut(),
                c"orthographic".as_ptr().cast_mut(),
            ) as i32)
                != 0);
    const CORNERS: [V3; 4] = [
        V3 {
            x: -1i32 as f64,
            y: 1.0f64,
            z: 1.0f64,
        },
        V3 {
            x: 1.0f64,
            y: 1.0f64,
            z: 1.0f64,
        },
        V3 {
            x: 1.0f64,
            y: 1.0f64,
            z: -1i32 as f64,
        },
        V3 {
            x: -1i32 as f64,
            y: 1.0f64,
            z: -1i32 as f64,
        },
    ];
    let direction: V3 = if (floor0 as i32) != 0 {
        V3 {
            x: -0.45f64,
            y: 1.15f64,
            z: 0.85f64,
        }
    } else {
        (if view == FRONT_VIEW {
            V3 {
                x: 0.0f64,
                y: 0.0f64,
                z: 1.0f64,
            }
        } else {
            (if view == SIDE_VIEW {
                V3 {
                    x: 1.0f64,
                    y: 0.0f64,
                    z: 0.0f64,
                }
            } else {
                (if view == ISO_VIEW
                    && !is(
                        lens,
                        c"view".as_ptr().cast_mut(),
                        c"ortho-overview".as_ptr().cast_mut(),
                    )
                {
                    CORNERS[isometric_corner(lens) as usize]
                } else {
                    (if (ortho as i32) != 0 {
                        V3 {
                            x: -0.55f64,
                            y: 0.75f64,
                            z: 1.05f64,
                        }
                    } else {
                        V3 {
                            x: -0.62f64,
                            y: 0.43f64,
                            z: 1.0f64,
                        }
                    })
                })
            })
        })
    };
    return frame_box_view(box_, direction, fov, canvas_aspect(), ortho, floor0);
}

unsafe fn set_overview() {
    app().fit_aspect.set(canvas_aspect());
    let pose: Overview = overview_pose(
        app().view.get(),
        app().lens.get(),
        app().fov.get(),
        app().fit_box.get(),
    );
    app().target.set(v(pose.target.x, pose.target.z));
    app().eye.set(pose.target.y);
    app().distance.set(pose.distance);
    app().yaw.set(pose.yaw);
    app().pitch.set(pose.pitch);
    app().camera_moved.set(false);
}

#[no_mangle]
pub unsafe extern "C" fn fit_overview() {
    app().fit_box.set(overview_box(app().view.get()));
    app().fit_revision.set(app().doc.get().revision);
    set_overview();
}

unsafe fn refit_overview() {
    if !app().fit_box.get().valid
        || app().fit_aspect.get() <= 0.0f64
        || app().doc.get().revision != app().fit_revision.get()
    {
        fit_overview();
    } else {
        set_overview();
    }
}

#[no_mangle]
pub unsafe extern "C" fn open_overview(kind: i32, ortho: bool) -> bool {
    if view_count() != 0 {
        if !view_open(kind, null_mut::<Json>(), true) {
            return false;
        }
    } else {
        show_view(kind);
        frame_view();
    }
    if ortho {
        setstr(
            app().lens.get(),
            c"view".as_ptr().cast_mut(),
            if kind == FRAME_VIEW {
                c"framing".as_ptr().cast_mut()
            } else {
                (if kind == ISO_VIEW {
                    c"ortho-overview".as_ptr().cast_mut()
                } else {
                    c"floor-overview".as_ptr().cast_mut()
                })
            },
        );
        setstr(
            app().lens.get(),
            c"kind".as_ptr().cast_mut(),
            c"orthographic".as_ptr().cast_mut(),
        );
        unset(app().lens.get(), c"iso".as_ptr().cast_mut());
        camera_look(plan(), app().lens.get());
        refit_overview();
        nav_reset();
        app().rebuild.set(true);
        arrange_windows();
        update_ui();
        redraw();
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn resize_overview() {
    if (app().lens.get().is_null()
        || (app().camera_moved.get() as i32) != 0
        || (app().printing.get() as i32) != 0
        || app().view.get() == PLAN_VIEW
        || app().view.get() == WALK_VIEW
        || fabs(canvas_aspect() - app().fit_aspect.get()) < 0.01f64)
    {
        return;
    }
    if !get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null() {
        if option(app().lens.get(), c"fit".as_ptr().cast_mut(), true) {
            apply_camera(app().lens.get());
        }
    } else if (*id(app().lens.get())) == 0 {
        refit_overview();
    }
}

#[no_mangle]
pub unsafe extern "C" fn frame_view() {
    clear_camera();
    let d: *mut Json = camera_defaults(plan());
    app().lens.set(node(OBJECT));
    setstr(
        app().lens.get(),
        c"kind".as_ptr().cast_mut(),
        if (orthographic_view() as i32) != 0 {
            c"orthographic".as_ptr().cast_mut()
        } else {
            c"perspective".as_ptr().cast_mut()
        },
    );
    let view: *mut i8 = if app().view.get() == WALK_VIEW {
        c"camera".as_ptr().cast_mut()
    } else {
        (if app().view.get() == FLOOR_VIEW {
            c"floor-overview".as_ptr().cast_mut()
        } else {
            (if app().view.get() == ISO_VIEW {
                c"isometric".as_ptr().cast_mut()
            } else {
                (if (orthographic_view() as i32) != 0 {
                    c"ortho-overview".as_ptr().cast_mut()
                } else {
                    (if app().view.get() == FRAME_VIEW {
                        c"framing".as_ptr().cast_mut()
                    } else {
                        c"overview".as_ptr().cast_mut()
                    })
                })
            })
        })
    };
    setstr(app().lens.get(), c"view".as_ptr().cast_mut(), view);
    if app().view.get() == ISO_VIEW {
        setnum(app().lens.get(), c"iso".as_ptr().cast_mut(), 0.0f64);
    }
    if app().view.get() == FLOOR_VIEW || app().view.get() == WALK_VIEW {
        setstr(app().lens.get(), c"levelId".as_ptr().cast_mut(), level_id());
    }
    camera_look(plan(), app().lens.get());
    app().fov.set(clamp(
        if app().view.get() == WALK_VIEW {
            number(d, c"fov".as_ptr().cast_mut(), 55.0f64)
        } else {
            (if app().view.get() == FLOOR_VIEW {
                number(d, c"floorFov".as_ptr().cast_mut(), 50.0f64)
            } else {
                49.0f64
            })
        },
        5.0f64,
        150.0f64,
    ));
    if app().view.get() != WALK_VIEW {
        fit_overview();
    } else {
        let b: Bounds = model_box(plan(), null_mut::<f64>(), null_mut::<f64>());
        app().target.set(mul(add(b.lo, b.hi), 0.5f64));
        app()
            .distance
            .set(fmax(200.0f64, dist(b.lo, b.hi) * 1.22f64));
        app().pitch.set(clamp(
            ((-num(d, c"pitch".as_ptr().cast_mut())) * 3.141592653589793f64) / 180.0f64,
            -1.5f64,
            1.5f64,
        ));
        app().focus_length.set(100.0f64);
        app().yaw.set(0.0f64);
        if app().faces.get().n != 0 {
            app()
                .target
                .set((*app().faces.get().room.offset(0isize)).label);
        }
        app()
            .walk_base
            .set(walk_base_at(plan(), floor_data(), app().target.get()));
        app()
            .eye
            .set(app().walk_base.get() + number(d, c"eyeHeight".as_ptr().cast_mut(), 60.0f64));
    }
    if !app().printing.get() {
        nav_reset();
    }
}

const MAP_WIDTH: i32 = 300;
const MAP_HEIGHT: i32 = 220;
const MAP_INSET: i32 = 14;
struct WalkMap {
    width: i32,
    height: i32,
    level: i32,
    dpi: i32,
    center: V,
    pixels: Vec<u32>,
}

thread_local! {
    // A draw keeps its snapshot across invalidation, never a borrowed TLS slot.
    static FLOOR_MAP: std::cell::RefCell<Option<std::rc::Rc<WalkMap>>> = const { std::cell::RefCell::new(None) };
}

#[no_mangle]
pub extern "C" fn invalidate_walk_map() {
    FLOOR_MAP.set(None);
}

unsafe fn map_image(w: i32, h: i32) -> Option<WalkMap> {
    let surface = MemorySurface::dib(w, h)?;
    let dc = surface.dc();
    let state = PlanOutput::begin(
        app().level.get(),
        null_mut::<Json>(),
        app().target.get(),
        (ui_dpi() as f64) / 192.0f64,
        w,
        h,
    );
    render_plan(dc);
    std::mem::drop(state);
    let mut frame: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    SetDCBrushColor(dc, ui_colors().border);
    FrameRect(dc, &raw mut frame, GetStockObject(18));
    let mut label: tagRECT = tagRECT {
        left: 1,
        top: 1,
        right: ui_px(74),
        bottom: ui_px(19),
    };
    SetDCBrushColor(dc, ui_colors().chrome);
    FillRect(dc, &raw mut label, GetStockObject(18));
    SetTextColor(dc, ui_colors().muted);
    if !app().font.get().is_null() {
        SelectObject(dc, app().font.get());
    }
    DrawTextW(
        dc,
        wide_ptr!("Floor Plan"),
        -1i32,
        &raw mut label,
        (((32 | 1) | 4) | 2048) as u32,
    );
    let mut bitmap = surface.finish();
    // SAFETY: the drawing DC has been released, and GDI has no other user.
    let image = unsafe { bitmap.pixels_mut()? };
    let pixels = image
        .iter()
        .map(|&c| swap_red_blue(c) | 0xff000000)
        .collect();
    Some(WalkMap {
        level: app().level.get(),
        dpi: ui_dpi(),
        width: w,
        height: h,
        center: app().target.get(),
        pixels,
    })
}

unsafe fn minimap() {
    let inset: i32 = ui_px(MAP_INSET);
    let factor: f64 = (ui_dpi() as f64) / 96.0f64;
    let w: i32 = fmin(
        ui_px(MAP_WIDTH) as f64,
        (app().width.get() / 2 - inset - ui_px(6)) as f64,
    ) as i32;
    let h: i32 = fmin(
        ui_px(MAP_HEIGHT) as f64,
        (app().height.get() / 2 - inset - ui_px(6)) as f64,
    ) as i32;
    let mut map = None;
    let mut delta = V::default();
    if !app().tiled.get() && w >= ui_px(110) && h >= ui_px(80) {
        map = FLOOR_MAP.with_borrow(Clone::clone);
        if let Some(old) = &map {
            delta = mul(sub(app().target.get(), old.center), 0.5 * factor);
        }
        if map.as_ref().is_none_or(|old| {
            old.dpi != ui_dpi()
                || old.level != app().level.get()
                || old.width != w
                || old.height != h
                || delta.x.abs() > f64::from(w) * 0.3
                || delta.y.abs() > f64::from(h) * 0.3
        }) {
            map = map_image(w, h).map(std::rc::Rc::new);
            FLOOR_MAP.set(map.clone());
            delta = V::default();
        }
    }
    if map.is_none() && !walker_locked() {
        return;
    }
    glPushAttrib(((((((8192 | 1) | 16384) | 8) | 4096) | 4) | 524288) as u32);
    glDisable(2896u32);
    glDisable(2929u32);
    glDisable(2884u32);
    glDisable(3553u32);
    glDisable(3042u32);
    glDisable(2912u32);
    glPolygonMode(1032u32, 6914u32);
    glMatrixMode(5889u32);
    glPushMatrix();
    glLoadIdentity();
    glOrtho(
        0.0f64,
        app().width.get() as f64,
        app().height.get() as f64,
        0.0f64,
        -1i32 as f64,
        1.0f64,
    );
    glMatrixMode(5888u32);
    glPushMatrix();
    glLoadIdentity();
    if let Some(map) = map {
        glEnable(3089u32);
        glScissor(inset, inset, w, h);
        glRasterPos2i(inset, app().height.get() - inset);
        gl::draw_pixels(w, h, &map.pixels);
        glTranslated(
            (inset as f64) + (w as f64) * 0.5f64 + delta.x,
            (((app().height.get() - inset) as f64) - (h as f64) * 0.5f64) + delta.y,
            0.0f64,
        );
        glScaled(factor, factor, 1.0f64);
        glRotated(
            ((-app().yaw.get()) * 180.0f64) / 3.141592653589793f64,
            0.0f64,
            0.0f64,
            1.0f64,
        );
        glEnable(3042u32);
        glBlendFunc(770u32, 771u32);
        glColor4ub(224u8, 85u8, 47u8, 46u8);
        glBegin(6u32);
        glVertex2i(0, 0);
        {
            let mut i: i32 = -12i32;
            while i <= 12 {
                glVertex2d(
                    60.0f64 * sin((i as f64) / 24.0f64),
                    (-60i32 as f64) * cos((i as f64) / 24.0f64),
                );
                i += 1;
            }
        }
        glEnd();
        glDisable(3042u32);
        glColor3ub(224u8, 85u8, 47u8);
        glBegin(4u32);
        glVertex2i(0, -10i32);
        glVertex2i(-6i32, 6);
        glVertex2i(6, 6);
        glEnd();
        glDisable(3089u32);
    }
    if walker_locked() {
        glLoadIdentity();
        glTranslated(
            (app().width.get() as f64) * 0.5f64,
            (app().height.get() as f64) * 0.5f64,
            0.0f64,
        );
        glScaled(factor, factor, 1.0f64);
        glColor3ub(35u8, 35u8, 35u8);
        glRecti(-6i32, -2i32, 6, 2);
        glRecti(-2i32, -6i32, 2, 6);
        glColor3ub(255u8, 255u8, 255u8);
        glRecti(-5i32, -1i32, 5, 1);
        glRecti(-1i32, -5i32, 1, 5);
    }
    glPopMatrix();
    glMatrixMode(5889u32);
    glPopMatrix();
    glPopAttrib();
}

#[no_mangle]
pub unsafe extern "C" fn paint_gl() {
    if app().width.get() < 1 || app().height.get() < 1 {
        return;
    }
    if !gl::bind_window() {
        release_gl();
        let dc: *mut c_void = GetDC(app().gl.get());
        let mut r: tagRECT = tagRECT::default();
        GetClientRect(app().gl.get(), &raw mut r);
        DrawTextW(
            dc,
            wide_ptr!("OpenGL could not initialize."),
            -1i32,
            &raw mut r,
            ((1 | 4) | 32) as u32,
        );
        ReleaseDC(app().gl.get(), dc);
        return;
    }
    render_gl();
    gl::present();
}

#[no_mangle]
pub unsafe extern "C" fn render_gl() {
    render_head(null_mut::<HeadView>());
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct RoomCard {
    pub center: V3,
    pub half: V,
    pub texture: u32,
    pub tag: *mut Json,
    pub floor: i32,
    pub screen: Bounds,
    pub depth: f64,
    pub through: bool,
}
/* Rasterize at a fixed resolution in plan units. Store textures with the
active GL display list so switching documents and previews frees them. */

unsafe fn room_texture(
    dc: *mut c_void,
    title: *mut c_void,
    subfont: *mut c_void,
    lines: &RoomCaption,
    budget: &mut i32,
    half: &mut V,
) -> u32 {
    let Some(labels) = lines
        .lines
        .get(..lines.n as usize)
        .filter(|lines| !lines.is_empty())
    else {
        return 0;
    };
    let mut text0: [u16; 1024] = [0; 1024];
    let oldfont: *mut c_void = SelectObject(dc, title);
    let mut w: i32 = 0;
    let h: i32 = 101 + (lines.n - 1) * 48;
    {
        for (index, &label) in labels.iter().enumerate() {
            let i = index as i32;
            if i == 1 {
                SelectObject(dc, subfont);
            }
            wide(
                &raw mut text0 as *mut u16,
                ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                label,
            );
            let mut size: tagSIZE = tagSIZE::default();
            GetTextExtentPoint32W(
                dc,
                &raw mut text0 as *mut u16,
                wcslen(&raw mut text0 as *mut u16) as i32,
                &raw mut size,
            );
            if size.cx > w {
                w = size.cx;
            }
        }
    }
    SelectObject(dc, oldfont);
    w = clamp((w + 44) as f64, 64.0f64, 1024.0f64) as i32;
    let cost = ((w as u32).next_power_of_two() * (h as u32).next_power_of_two() * 4) as i32;
    if cost > *budget {
        return 0;
    }
    let Some(surface) = MemorySurface::dib(w, -h) else {
        return 0;
    };
    let dc = surface.dc();
    let pen: *mut c_void = CreatePen(
        0,
        2,
        ((((183u8 as i32) | (((180u8 as u16) as i32) << 8)) as u32) | ((175u8 as u32) << 16)),
    );
    let oldpen: *mut c_void = SelectObject(dc, pen);
    let oldbrush: *mut c_void = SelectObject(dc, GetStockObject(0));
    RoundRect(dc, 1, 1, w - 1, h - 1, 28, 28);
    SetBkMode(dc, 1);
    {
        for (index, &label) in labels.iter().enumerate() {
            let i = index as i32;
            SelectObject(dc, if i != 0 { subfont } else { title });
            SetTextColor(
                dc,
                (if i != 0 {
                    ((((91u8 as i32) | (((84u8 as u16) as i32) << 8)) as u32)
                        | ((70u8 as u32) << 16))
                } else {
                    ((((43u8 as i32) | (((41u8 as u16) as i32) << 8)) as u32)
                        | ((36u8 as u32) << 16))
                }),
            );
            wide(
                &raw mut text0 as *mut u16,
                ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                label,
            );
            let top: i32 = if i != 0 { (83 + (i - 1) * 48) } else { 17 };
            let mut bounds: tagRECT = tagRECT {
                left: 17,
                top: top,
                right: w - 17,
                bottom: top + (if i != 0 { 48 } else { 66 }),
            };
            DrawTextW(
                dc,
                &raw mut text0 as *mut u16,
                -1i32,
                &raw mut bounds,
                ((((2048 | 32768) | 1) | 32) | 4) as u32,
            );
        }
    }
    // Drop the private drawing DC before accessing any of its pixels.
    SelectObject(dc, oldbrush);
    SelectObject(dc, oldpen);
    DeleteObject(pen);
    let mut bitmap = surface.finish();
    // SAFETY: no native user can still be drawing to the DIB.
    let Some(pixels) = (unsafe { bitmap.pixels_mut() }) else {
        return 0;
    };
    for pixel in pixels.iter_mut() {
        let color = *pixel & 0xffffff;
        *pixel = match color {
            0 => 0x00ffffff,
            0xffffff => 0xdbffffff,
            _ => color | 0xff000000,
        };
    }
    let texture = gl::new_texture();
    if !upload_pixels(texture, w, h, pixels) {
        return 0;
    }
    *budget -= cost;
    *half = v(f64::from(w) / 11.0, f64::from(h) / 11.0);
    texture
}

unsafe fn build_room_cards(lens: *mut Json, headset: bool) {
    if !app().preview_hosts.get().is_null()
        || (!headset && app().view.get() == FRAME_VIEW)
        || !visible(plan(), c"room-labels-3d".as_ptr().cast_mut(), true)
    {
        return;
    }
    let mut cards = Vec::new();
    let dc: *mut c_void = CreateCompatibleDC(null_mut::<c_void>());
    if dc.is_null() {
        return;
    }
    let heading: *mut c_void = CreateFontW(
        -60i32,
        0,
        0,
        0,
        600,
        0u32,
        0u32,
        0u32,
        1u32,
        0u32,
        0u32,
        4u32,
        0u32,
        wide_ptr!("Segoe UI"),
    );
    let subfont: *mut c_void = CreateFontW(
        -38i32,
        0,
        0,
        0,
        400,
        0u32,
        0u32,
        0u32,
        1u32,
        0u32,
        0u32,
        4u32,
        0u32,
        wide_ptr!("Segoe UI"),
    );
    let mut budget: i32 = 24 * 1024 * 1024;
    let mut planes: [CutPlane; 9] = [CutPlane::default(); 9];
    let n: i32 = camera_cuts(plan(), lens, &raw mut planes as *mut CutPlane);
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        'cycle1: while k < count(levels) {
            {
                let i: i32 = (app().level.get() + k) % count(levels);
                let level: *mut Json = at(levels, i);
                if !get(lens, c"_topLevel".as_ptr().cast_mut()).is_null() && i > app().level.get() {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                if !headset
                    && app().view.get() == FLOOR_VIEW
                    && i != app().level.get()
                    && (i > app().level.get()
                        || !option(lens, c"showLowerFloors".as_ptr().cast_mut(), true))
                {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let mut f: Faces = detect(plan(), id(level));
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < f.n && budget > 0 && cards.len() < 512 {
                        {
                            let r: *mut Room = f.room.offset(j as isize);
                            let mut lines: RoomCaption = RoomCaption::default();
                            room_caption_lines(r, true, &raw mut lines);
                            if lines.names == 0 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let pos: V3 = V3 {
                                x: lines.anchor.x,
                                y: num(level, c"elevation".as_ptr().cast_mut())
                                    + room_floor_offset((*r).tag)
                                    + 60.0f64,
                                z: lines.anchor.y,
                            };
                            let mut cut: bool = false;
                            {
                                let mut m: i32 = 0;
                                while m < n {
                                    if (dot3(planes[m as usize].n, pos) + planes[m as usize].k
                                        < 0.0f64)
                                    {
                                        cut = true;
                                    }
                                    m += 1;
                                }
                            }
                            if cut {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut card: RoomCard = RoomCard {
                                center: pos,
                                tag: (*r).tag,
                                floor: i,
                                ..Default::default()
                            };
                            card.texture = room_texture(
                                dc,
                                heading,
                                subfont,
                                &lines,
                                &mut budget,
                                &mut card.half,
                            );
                            if card.texture == 0 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            cards.push(card);
                        }
                        j += 1;
                    }
                }
                free_faces(&raw mut f);
                if budget <= 0 || cards.len() >= 512 {
                    break 'cycle1;
                }
            }
            k += 1;
        }
    }
    DeleteObject(heading);
    DeleteObject(subfont);
    DeleteDC(dc);
    gl::set_cards(cards);
}

fn draw_room_cards(walk: bool) {
    let count = gl::card_count();
    if count == 0 {
        return;
    }
    let m = gl::modelview();
    let p = gl::projection();
    let viewport = gl::viewport();
    let u: V3 = V3 {
        x: m[0],
        y: m[4],
        z: m[8],
    };
    let v0: V3 = V3 {
        x: m[1],
        y: m[5],
        z: m[9],
    };
    glPushAttrib(1048575u32);
    glDisable(2896u32);
    glDisable(2884u32);
    glDepthMask(0u8);
    glEnable(3553u32);
    glEnable(3042u32);
    glBlendFunc(770u32, 771u32);
    glColor4ub(255u8, 255u8, 255u8, 255u8);
    for index in (0..count).rev() {
        let Some(mut card) = gl::card(index) else {
            continue;
        };
        card.screen = Bounds::default();
        card.through = !walk && app().level.get() == card.floor;
        if card.through {
            glDisable(2929);
        } else {
            glEnable(2929);
        }
        glBindTexture(3553, card.texture);
        let a = times(u, card.half.x);
        let b = times(v0, card.half.y);
        let left = plus(card.center, times(a, -1.0));
        let right = plus(card.center, a);
        let q = [
            plus(left, b),
            plus(right, b),
            plus(right, times(b, -1.0)),
            plus(left, times(b, -1.0)),
        ];
        glBegin(7);
        for (i, point) in q.iter().enumerate() {
            glTexCoord2i(i32::from(i == 1 || i == 2), i32::from(i >= 2));
            glVertex3d(point.x, point.y, point.z);
        }
        glEnd();
        for point in [q[0], q[2]] {
            if let Some(screen) = gl::project(point, &m, &p, &viewport) {
                if (0.0..=1.0).contains(&screen.z) {
                    card.depth = screen.z;
                    geometry::grow(
                        &mut card.screen,
                        v(screen.x, f64::from(viewport[3]) - screen.y),
                    );
                }
            }
        }
        gl::update_card(index, card);
    }
    glPopAttrib();
}

#[no_mangle]
pub unsafe extern "C" fn room_card_hit(x: i32, y: i32) -> *mut Json {
    if !on_editor_thread()
        || app().rebuild.get()
        || !visible(plan(), c"room-labels-3d".as_ptr().cast_mut(), true)
    {
        return null_mut();
    }
    for index in 0..gl::card_count() {
        let Some(card) = gl::card(index) else {
            continue;
        };
        let b = card.screen;
        if !b.valid
            || !(b.lo.x..=b.hi.x).contains(&f64::from(x))
            || !(b.lo.y..=b.hi.y).contains(&f64::from(y))
        {
            continue;
        }
        if !card.through && gl::is_current() {
            let mut depth = [1.0f32];
            let row = app().height.get().saturating_sub(1).saturating_sub(y);
            if !gl::read_depth(x, row, 1, 1, &mut depth)
                || f64::from(depth[0]) + 0.0001 < card.depth
            {
                continue;
            }
        }
        if !card.tag.is_null()
            && strcmp(
                entity_group(plan(), card.tag),
                c"roomTags".as_ptr().cast_mut(),
            ) == 0
            && !item_locked(card.tag)
        {
            return card.tag;
        }
    }
    null_mut()
}

/// # Safety
/// Provide a writable bottom-up GDI image containing w * h pixels. The
/// pointer must be unique and no GDI operation may write during the upload.
#[no_mangle]
pub unsafe extern "C" fn overlay_pixels(pixels: *mut u32, w: i32, h: i32, left: i32, bottom: i32) {
    let Some(n) = gl::pixel_count(w, h) else {
        return;
    };
    if pixels.is_null() || !pixels.is_aligned() || GdiFlush() == 0 {
        return;
    }
    // SAFETY: the host owns the image and guarantees the checked dimensions.
    overlay_image(
        unsafe { std::slice::from_raw_parts_mut(pixels, n) },
        w,
        h,
        left,
        bottom,
    );
}

pub(crate) fn overlay_image(pixels: &mut [u32], w: i32, h: i32, left: i32, bottom: i32) {
    if gl::pixel_count(w, h) != Some(pixels.len()) || !gl::is_current() {
        return;
    }
    for pixel in pixels.iter_mut().filter(|c| **c != 0) {
        *pixel = swap_red_blue(*pixel) | 0xff000000;
    }
    glPushAttrib((((8192 | 16384) | 1) | 4096) as u32);
    glDisable(2929u32);
    glDisable(2896u32);
    glDisable(3553u32);
    glEnable(3008u32);
    glAlphaFunc(516u32, 0.5f32);
    glMatrixMode(5889u32);
    glPushMatrix();
    glLoadIdentity();
    glMatrixMode(5888u32);
    glPushMatrix();
    glLoadIdentity();
    glRasterPos2d(
        (2.0f64 * (left as f64)) / (app().width.get() as f64) - 1.0f64,
        (2.0f64 * (bottom as f64)) / (app().height.get() as f64) - 1.0f64,
    );
    gl::draw_pixels(w, h, pixels);
    glPopMatrix();
    glMatrixMode(5889u32);
    glPopMatrix();
    glPopAttrib();
}

unsafe fn compass_heading(degrees: f64) -> *mut u16 {
    const NAMES: [*mut u16; 16] = [
        wide_ptr!("N"),
        wide_ptr!("NNE"),
        wide_ptr!("NE"),
        wide_ptr!("ENE"),
        wide_ptr!("E"),
        wide_ptr!("ESE"),
        wide_ptr!("SE"),
        wide_ptr!("SSE"),
        wide_ptr!("S"),
        wide_ptr!("SSW"),
        wide_ptr!("SW"),
        wide_ptr!("WSW"),
        wide_ptr!("W"),
        wide_ptr!("WNW"),
        wide_ptr!("NW"),
        wide_ptr!("NNW"),
    ];
    return NAMES[((round(degrees360(degrees) / 22.5f64) as i32)
        % ((size_of::<[*mut u16; 16]>() / size_of::<*mut u16>()) as i32))
        as usize];
}

unsafe fn sky_indicator(options: *mut Json) {
    let moon: bool = app().mouse_nav.get() == MOON_MOVE;
    if ((!moon && app().mouse_nav.get() != SUN_MOVE)
        || (app().printing.get() as i32) != 0
        || (recording_active() as i32) != 0
        || app().width.get() < ui_px(160)
        || app().height.get() < ui_px(156))
    {
        return;
    }
    let W: i32 = ui_px(124);
    let H: i32 = ui_px(116);
    if let Some(surface) = MemorySurface::dib(W, H) {
        let dc = surface.dc();
        let angle: V = sky_angles(options, app().mouse_nav.get());
        let north: f64 = num(settings(plan()), c"northAngle".as_ptr().cast_mut());
        let az: f64 = (angle.x * 3.141592653589793f64) / 180.0f64;
        let radius: f64 = (ui_px(4) as f64)
            + (ui_px(34) as f64) * (1.0f64 - clamp(angle.y, 0.0f64, 90.0f64) / 90.0f64);
        let x: i32 = W / 2 + (round(sin(az) * radius) as i32);
        let y: i32 = ui_px(44) - (round(cos(az) * radius) as i32);
        SelectObject(dc, GetStockObject(18));
        SelectObject(dc, GetStockObject(19));
        SetDCPenColor(dc, ui_colors().border);
        SetDCBrushColor(dc, ui_colors().raised);
        Ellipse(
            dc,
            W / 2 - ui_px(39),
            ui_px(5),
            W / 2 + ui_px(40),
            ui_px(84),
        );
        SetDCPenColor(dc, ui_colors().muted);
        SetDCBrushColor(dc, ui_colors().field);
        Ellipse(
            dc,
            W / 2 - ui_px(19),
            ui_px(25),
            W / 2 + ui_px(20),
            ui_px(64),
        );
        SetDCPenColor(dc, ui_colors().text);
        Rectangle(dc, W / 2 - ui_px(8), ui_px(38), W / 2 + ui_px(9), ui_px(51));
        SetDCPenColor(dc, ui_colors().accent);
        MoveToEx(dc, W / 2 - ui_px(5), ui_px(49), null_mut::<tagPOINT>());
        LineTo(dc, W / 2 + ui_px(6), ui_px(49));
        if !app().font.get().is_null() {
            SelectObject(dc, app().font.get());
        }
        SetTextColor(dc, ui_colors().text);
        SetBkMode(dc, 1);
        let mut top: tagRECT = tagRECT {
            left: 0,
            top: ui_px(7),
            right: W,
            bottom: ui_px(25),
        };
        let mut label: tagRECT = tagRECT {
            left: 0,
            top: H - ui_px(24),
            right: W,
            bottom: H,
        };
        DrawTextW(
            dc,
            compass_heading(-north),
            -1i32,
            &raw mut top,
            ((32 | 1) | 4) as u32,
        );
        SetDCPenColor(
            dc,
            (if (moon as i32) != 0 {
                ((((56u8 as i32) | (((88u8 as u16) as i32) << 8)) as u32) | ((156u8 as u32) << 16))
            } else {
                ((((180u8 as i32) | (((91u8 as u16) as i32) << 8)) as u32) | ((15u8 as u32) << 16))
            }),
        );
        SetDCBrushColor(
            dc,
            (if (moon as i32) != 0 {
                ((((189u8 as i32) | (((211u8 as u16) as i32) << 8)) as u32)
                    | ((250u8 as u32) << 16))
            } else {
                ((((250u8 as i32) | (((194u8 as u16) as i32) << 8)) as u32) | ((57u8 as u32) << 16))
            }),
        );
        Ellipse(dc, x - ui_px(6), y - ui_px(6), x + ui_px(7), y + ui_px(7));
        if moon {
            SetDCPenColor(dc, ui_colors().raised);
            SetDCBrushColor(dc, ui_colors().raised);
            Ellipse(dc, x - ui_px(1), y - ui_px(7), x + ui_px(9), y + ui_px(3));
        }
        let mut title: [u16; 64] = [0; 64];
        swprintf(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 64]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls %.0f° %ls"),
            if (moon as i32) != 0 {
                wide_ptr!("Moon")
            } else {
                wide_ptr!("Sun")
            },
            angle.y,
            compass_heading(angle.x - north),
        );
        theme_fill(dc, &raw mut label, ui_colors().raised);
        SetDCBrushColor(dc, ui_colors().border);
        FrameRect(dc, &raw mut label, GetStockObject(18));
        DrawTextW(
            dc,
            &raw mut title as *mut u16,
            -1i32,
            &raw mut label,
            ((32 | 1) | 4) as u32,
        );
        let mut bitmap = surface.finish();
        // SAFETY: all GDI drawing is complete and the DC has been released.
        if let Some(pixels) = unsafe { bitmap.pixels_mut() } {
            overlay_image(
                pixels,
                W,
                H,
                app().width.get() - W - ui_px(12),
                app().height.get() - H - ui_px(12),
            );
        }
    }
}

unsafe fn coordinate_axes() {
    if ((app().printing.get() as i32) != 0
        || app().width.get() < ui_px(152)
        || app().height.get() < ui_px(152)
        || !option(app().prefs.get(), c"axesFloating".as_ptr().cast_mut(), true))
    {
        return;
    }
    let m = gl::modelview();
    glPushAttrib(1048575u32);
    glDisable(2896u32);
    glDisable(3553u32);
    glDisable(2929u32);
    glMatrixMode(5889u32);
    glPushMatrix();
    glLoadIdentity();
    glOrtho(
        0.0f64,
        app().width.get() as f64,
        0.0f64,
        app().height.get() as f64,
        -1i32 as f64,
        1.0f64,
    );
    glMatrixMode(5888u32);
    glPushMatrix();
    glLoadIdentity();
    let mut axes: [V; 3] = [
        V { x: m[0], y: m[1] },
        V { x: -m[8], y: -m[9] },
        V { x: m[4], y: m[5] },
    ];
    const COLORS: [[u8; 3]; 3] = [
        [224u8, 60u8, 49u8],
        [46u8, 157u8, 58u8],
        [47u8, 111u8, 224u8],
    ];
    const glyphs: &[[V; 6]; 3] = &[
        {
            let mut values = [V { x: 0., y: 0. }; 6];
            values[0] = V {
                x: -3i32 as f64,
                y: 4.0f64,
            };
            values[1] = V {
                x: 3.0f64,
                y: -4i32 as f64,
            };
            values[2] = V {
                x: 3.0f64,
                y: 4.0f64,
            };
            values[3] = V {
                x: -3i32 as f64,
                y: -4i32 as f64,
            };
            values
        },
        [
            V {
                x: -3i32 as f64,
                y: 4.0f64,
            },
            V { x: 0., y: 0. },
            V {
                x: 3.0f64,
                y: 4.0f64,
            },
            V { x: 0., y: 0. },
            V { x: 0., y: 0. },
            V {
                x: 0.0f64,
                y: -4i32 as f64,
            },
        ],
        [
            V {
                x: -3i32 as f64,
                y: 4.0f64,
            },
            V {
                x: 3.0f64,
                y: 4.0f64,
            },
            V {
                x: 3.0f64,
                y: 4.0f64,
            },
            V {
                x: -3i32 as f64,
                y: -4i32 as f64,
            },
            V {
                x: -3i32 as f64,
                y: -4i32 as f64,
            },
            V {
                x: 3.0f64,
                y: -4i32 as f64,
            },
        ],
    ];
    {
        let mut k: i32 = 0;
        while k < 3 {
            {
                let u: V = axes[k as usize];
                let tip: V = mul(u, 27.0f64);
                let wing: V = mul(perp(unit(u)), 2.5f64);
                let a: V = add(mul(u, 21.0f64), wing);
                let b: V = sub(mul(u, 21.0f64), wing);
                glLoadIdentity();
                let factor: f32 = (ui_dpi() as f32) / 96.0f32;
                glScalef(factor, factor, 1.0f32);
                glTranslated(44.0f64, 44.0f64, 0.0f64);
                let [red, green, blue] = COLORS[k as usize];
                glColor3ub(red, green, blue);
                glLineWidth(2.0f32 * factor);
                glBegin(1u32);
                glVertex2i(0, 0);
                glVertex2d(21.0f64 * u.x, 21.0f64 * u.y);
                glEnd();
                glBegin(4u32);
                glVertex2d(tip.x, tip.y);
                glVertex2d(a.x, a.y);
                glVertex2d(b.x, b.y);
                glEnd();
                glTranslated(round(33.0f64 * u.x), round(33.0f64 * u.y), 0.0f64);
                {
                    let mut pass: i32 = 0;
                    while pass < 2 {
                        {
                            glLineWidth(factor * (if pass != 0 { 1.5f32 } else { 3.5f32 }));
                            if pass != 0 {
                                let [red, green, blue] = COLORS[k as usize];
                                glColor3ub(red, green, blue);
                            } else {
                                glColor3ub(255u8, 255u8, 255u8);
                            }
                            glBegin(1u32);
                            let end = if k == 0 { 4 } else { 6 };
                            for point in &glyphs[k as usize][..end] {
                                glVertex2d(point.x, point.y);
                            }
                            glEnd();
                        }
                        pass += 1;
                    }
                }
            }
            k += 1;
        }
    }
    glPopMatrix();
    glMatrixMode(5889u32);
    glPopMatrix();
    glMatrixMode(5888u32);
    glPopAttrib();
}

#[no_mangle]
pub unsafe extern "C" fn render_head(head: *mut HeadView) {
    if !gl::is_current() {
        return;
    }
    let _busy = EditorGuard::enter();
    let walk: bool = !head.is_null() || app().view.get() == WALK_VIEW;
    let ortho: bool = head.is_null() && (orthographic_view() as i32) != 0;
    let width: i32 = if !head.is_null() {
        (*head).width
    } else {
        app().width.get()
    };
    let height: i32 = if !head.is_null() {
        (*head).height
    } else {
        app().height.get()
    };
    if width < 1 || height < 1 {
        return;
    }
    if gl::headset_changed(!head.is_null()) {
        app().rebuild.set(true);
    }
    let lens: *mut Json = node(OBJECT);
    if head.is_null() {
        capture_camera(lens);
    }
    let options: *mut Json = render_options(
        plan(),
        if !head.is_null() {
            null_mut::<Json>()
        } else {
            app().lens.get()
        },
    );
    if head.is_null() {
        display_slices(options, lens);
    }
    let xray: bool = (app().mep_xray.get() as i32) != 0
        && (!head.is_null() || app().view.get() != FRAME_VIEW)
        && app().preview_hosts.get().is_null();
    let mode: i32 = if !head.is_null() || (xray as i32) != 0 {
        SHADED
    } else {
        render_mode(options)
    };
    if mode != app().mode.get() {
        app().rebuild.set(true);
        app().mode.set(mode);
    }
    let mut sky: Sky = Sky::default();
    let forward: V3 = if !head.is_null() {
        (*head).forward
    } else {
        V3 {
            x: (-sin(app().yaw.get())) * cos(app().pitch.get()),
            y: -sin(app().pitch.get()),
            z: (-cos(app().yaw.get())) * cos(app().pitch.get()),
        }
    };
    sky_build(&raw mut sky, plan(), options, lens, forward, head.is_null());
    let aspect: f64 = (width as f64) / (height as f64);
    let far_clip: f64 = fmax(1600.0f64, app().distance.get() * 4.0f64);
    glViewport(0, 0, width, height);
    let bg: u32 = sky.background;
    glClearColor(
        (((bg >> 16) & 255u32) as f32) / 255.0f32,
        (((bg >> 8) & 255u32) as f32) / 255.0f32,
        ((bg & 255u32) as f32) / 255.0f32,
        1.0f32,
    );
    glClear((16384 | 256) as u32);
    glMatrixMode(5889u32);
    glLoadIdentity();
    if !head.is_null() {
        glFrustum(
            (*head).left,
            (*head).right,
            (*head).down,
            (*head).top,
            1.0f64,
            fmax(12000.0f64, far_clip),
        );
    } else if ortho {
        let half: f64 = app().distance.get() * 0.52f64;
        glOrtho(
            (-half) * aspect,
            half * aspect,
            -half,
            half,
            -far_clip,
            far_clip,
        );
    } else {
        gluPerspective(
            if app().fov.get() > 0.0f64 {
                app().fov.get()
            } else {
                ((if (walk as i32) != 0 { 67 } else { 49 }) as f64)
            },
            aspect,
            near_plane(walk, app().distance.get(), lens),
            far_clip,
        );
    }
    glMatrixMode(5888u32);
    glLoadIdentity();
    let dx: f64 = sin(app().yaw.get()) * cos(app().pitch.get());
    let dy: f64 = sin(app().pitch.get());
    let dz: f64 = cos(app().yaw.get()) * cos(app().pitch.get());
    let mut x: f64 = app().target.get().x;
    let mut y: f64 = app().eye.get();
    let mut z: f64 = app().target.get().y;
    let r: f64 = app().distance.get();
    if !head.is_null() {
        x = (*head).eye.x;
        y = (*head).eye.y;
        z = (*head).eye.z;
        let look: V3 = plus((*head).eye, (*head).forward);
        gluLookAt(
            x,
            y,
            z,
            look.x,
            look.y,
            look.z,
            (*head).up.x,
            (*head).up.y,
            (*head).up.z,
        );
    } else if walk {
        gluLookAt(x, y, z, x - dx, y - dy, z - dz, 0.0f64, 1.0f64, 0.0f64);
    } else {
        gluLookAt(
            x + dx * r,
            y + dy * r,
            z + dz * r,
            x,
            y,
            z,
            0.0f64,
            1.0f64,
            0.0f64,
        );
    }
    let mut light: [f32; 4] = [sky.key.x as f32, sky.key.y as f32, sky.key.z as f32, 0.0f32];
    let mut gain: f64 = if (flag(options, c"shadingContrast".as_ptr().cast_mut()) as i32) != 0 {
        0.72f64
    } else {
        0.46f64
    };
    gain *= sky.intensity / 2.6f64;
    let mut power: [f32; 4] = [
        (gain * sky.tint.x) as f32,
        (gain * sky.tint.y * 0.97f64) as f32,
        (gain * sky.tint.z * 0.95f64) as f32,
        1.0f32,
    ];
    let mut ambient: f64 = if (walk as i32) != 0 {
        (num(options, c"interiorAmbient".as_ptr().cast_mut()) * (0.2f64 + 0.31f64 * sky.day))
    } else {
        (0.18f64 * (1.0f64 - sky.day) * num(options, c"nighttimeAmbient".as_ptr().cast_mut())
            + 0.52f64 * sky.day * num(options, c"daytimeAmbient".as_ptr().cast_mut()))
    };
    if !flag(options, c"shadingContrast".as_ptr().cast_mut()) {
        ambient += 0.15f64;
    }
    if mode == LINE_MODE || mode == R_HAND {
        ambient = 0.77f64;
    }
    let mut fill: [f32; 4] = [
        ambient as f32,
        ambient as f32,
        (ambient + 0.015f64) as f32,
        1.0f32,
    ];
    gl::ambient(&fill);
    gl::light(16384u32, gl::Light::Diffuse, &power);
    gl::light(16384u32, gl::Light::Specular, &power);
    gl::light(16384u32, gl::Light::Position, &light);
    let eye: V3 = if (walk as i32) != 0 {
        V3 { x: x, y: y, z: z }
    } else {
        V3 {
            x: x + dx * r,
            y: y + dy * r,
            z: z + dz * r,
        }
    };
    light_gl(eye);
    glPolygonMode(1032u32, 6914u32);
    let mut rebuilt: bool = false;
    let camera_xz: V = v(
        x + (if (walk as i32) != 0 { 0.0f64 } else { (dx * r) }),
        z + (if (walk as i32) != 0 { 0.0f64 } else { (dz * r) }),
    );
    let selection: u64 = if head.is_null() && !app().printing.get() && !walker_view() {
        selected_key()
    } else {
        0u64
    };
    if (app().rebuild.get() as i32) != 0
        || app().list.get() == 0
        || selection != app().outline_selection.get()
        || (((app().turning_plants.get() as i32) != 0
            || (flag(lens, c"hideFacing".as_ptr().cast_mut()) as i32) != 0)
            && dist(camera_xz, app().image_eye.get())
                > (if !head.is_null() { 18.0f64 } else { 0.01f64 }))
    {
        release_texture_names();
        mirrors_reset();
        rebuilt = true;
        let mut ghost = Display::default();
        let mut display: Display = Display {
            ghost: (if (xray as i32) != 0 {
                (&raw mut ghost)
            } else {
                null_mut::<Display>()
            }),
            opaque: flag(options, c"opaqueGlass".as_ptr().cast_mut()),
            tinted: flag(options, c"clayUseMaterial".as_ptr().cast_mut()),
            clay: color(text(options, c"clayColor".as_ptr().cast_mut()), 15460578u32),
            glass: color(text(options, c"glassColor".as_ptr().cast_mut()), 8365775u32),
            glass_opacity: num(options, c"glassOpacity".as_ptr().cast_mut()),
            ..Display::default()
        };
        if head.is_null() && !app().printing.get() {
            section_mark_reset();
        }
        if app().list.get() != 0 {
            glNewList(app().list.get(), 4864u32);
        }
        glPushAttrib((((((((8192 | 64) | 262144) | 16384) | 1) | 256) | 8) | 4) as u32);
        if mode == R_GLASS || mode == LINE_MODE || mode == R_TECH || mode == R_HAND {
            glDisable(2896u32);
        }
        let mut s: Scene = Scene {
            lib: scene_library(),
            plan: plan(),
            triangle: Triangle::new(triangle),
            user: &raw mut display as *mut c_void,
            framing: head.is_null() && app().view.get() == FRAME_VIEW,
            ceilings: walk,
            only_level: if head.is_null() && app().view.get() == FLOOR_VIEW {
                level_id()
            } else {
                null_mut::<i8>()
            },
            omit_roofs: head.is_null() && app().view.get() == FLOOR_VIEW,
            glass: Triangle::new(triangle),
            book: &raw mut display.book,
            ..Default::default()
        };
        s.xray = xray;
        s.camera = camera_xz;
        display.outline = selection != 0u64;
        display.lines = head.is_null() && !xray && drawing_edges(mode, options).alpha > 0.0f64;
        if display.outline {
            s.drawing_member = &raw mut display.member;
            display.auto_member = (selected(app().preview_member.get()) as i32) != 0
                && (read_timber(plan(), app().preview_member.get(), &raw mut display.proxy) as i32)
                    != 0;
        }
        s.opening_hosts = app().preview_hosts.get();
        s.camera_known = true;
        if (!app().printing.get() || (app().image_output.get() as i32) != 0)
            && app().preview_hosts.get().is_null()
        {
            draw_ground(
                &raw mut s,
                lens,
                app().level.get(),
                ((walk as i32) != 0 || head != (null_mut::<c_void>() as *mut HeadView)),
            );
        }
        build_view(&raw mut s, lens);
        app().image_eye.set(camera_xz);
        app().turning_plants.set(s.turning_plants);
        if display.begun {
            glEnd();
        }
        if xray {
            ghost_edges(&raw mut ghost);
        }
        glPopAttrib();
        if app().list.get() != 0 {
            glEndList();
        }
        record_panes(&display.panes);
        record_outline(&raw mut display);
        record_features(&raw mut display, options);
        app().outline_selection.set(selection);
        if display.book.n > 0 && display.book.n <= display.book.cap && !display.book.maps.is_null()
        {
            // SAFETY: the finished book owns n initialized maps up to cap.
            let maps =
                unsafe { std::slice::from_raw_parts(display.book.maps, display.book.n as usize) };
            for material in maps {
                upload_texture(material);
            }
        }
        build_room_cards(lens, (head != (null_mut::<c_void>() as *mut HeadView)));
        glBindTexture(3553u32, 0u32);
        free_material_book(&raw mut display.book);
        app().rebuild.set(false);
    }
    if head.is_null()
        && !ortho
        && (flag(options, c"reflections".as_ptr().cast_mut()) as i32) != 0
        && !app().mirrors.get().is_null()
    {
        draw_reflections(eye);
    } else if app().list.get() != 0 {
        glCallList(app().list.get());
    }
    let trace: bool = head.is_null()
        && app().mode.get() == R_PBR
        && !ortho
        && !study_running()
        && !walk_playing()
        && !recording_active();
    if head.is_null() && !trace && !app().printing.get() {
        preview_stop();
    }
    let traced: bool =
        (trace as i32) != 0 && (preview_trace(options, lens, GetTickCount64()) as i32) != 0;
    if head.is_null() && !xray && !traced {
        render_effects(options, lens, &raw mut sky, rebuilt);
    }
    if app().pane_list.get() != 0 && !traced {
        glCallList(app().pane_list.get());
    }
    if app().feature_list.get() != 0 && head.is_null() && !xray {
        glCallList(app().feature_list.get());
    }
    draw_room_cards(walk);
    if head.is_null()
        && !app().printing.get()
        && !recording_active()
        && app().view.get() != FRAME_VIEW
    {
        draw_light_positions();
    }
    if selection != 0 && app().outline_list.get() != 0 {
        glCallList(app().outline_list.get());
    }
    if head.is_null() {
        sky_indicator(options);
    }
    sky_free(&raw mut sky);
    drop(lens);
    drop(options);
    if !head.is_null() {
        return;
    }
    coordinate_axes();
    if !app().printing.get()
        && (app().model_hover.get() as i32) != 0
        && app().drag.get() == 0
        && (camera_placement(app().tool.get()) as i32) != 0
    {
        model_place(app().model_pixel.get(), true);
    }
    if !app().printing.get() && app().drag.get() == 5 {
        region_preview();
    }
    section_overlay();
    if !app().printing.get() && (recording_active() as i32) != 0 {
        recording_draw();
    }
    if (walker_view() as i32) != 0 && !app().printing.get() {
        minimap();
    }
}

#[no_mangle]
pub unsafe extern "C" fn capture_camera(camera: *mut Json) {
    let walk: bool = app().view.get() == WALK_VIEW;
    let orthographic: bool = orthographic_view();
    let mut target: V = app().target.get();
    let mut eye: f64 = app().eye.get();
    let mut yaw: f64 = app().yaw.get();
    let mut pitch: f64 = app().pitch.get();
    let mut distance: f64 = app().distance.get();
    if app().view.get() <= PLAN_VIEW {
        let pose: Overview = overview_pose(
            ORBIT_VIEW,
            null_mut::<Json>(),
            49.0f64,
            overview_box(ORBIT_VIEW),
        );
        target = v(pose.target.x, pose.target.z);
        distance = pose.distance;
        eye = pose.target.y;
        yaw = pose.yaw;
        pitch = pose.pitch;
    }
    if app().view.get() > PLAN_VIEW && !app().lens.get().is_null() && camera != app().lens.get() {
        {
            let mut i: i32 = 0;
            while i < count(app().lens.get()) {
                {
                    let v0: *mut Json = at(app().lens.get(), i);
                    if (*(*v0).key as i32) != 95
                        && !(strcmp((*v0).key, c"notes".as_ptr().cast_mut()) == 0)
                        && !(strcmp((*v0).key, c"id".as_ptr().cast_mut()) == 0)
                        && !(strcmp((*v0).key, c"name".as_ptr().cast_mut()) == 0)
                        && !(strcmp((*v0).key, c"auto".as_ptr().cast_mut()) == 0)
                    {
                        put(camera, (*v0).key, copy(v0));
                    }
                }
                i += 1;
            }
        }
        let stored: *mut Json = current_camera();
        let notes: *mut Json = get(
            if !stored.is_null() {
                stored
            } else {
                app().lens.get()
            },
            c"notes".as_ptr().cast_mut(),
        );
        if !notes.is_null() && camera != stored {
            put(camera, c"notes".as_ptr().cast_mut(), copy(notes));
        }
    }
    if get(camera, c"view".as_ptr().cast_mut()).is_null() {
        setstr(
            camera,
            c"view".as_ptr().cast_mut(),
            if (walk as i32) != 0 {
                c"camera".as_ptr().cast_mut()
            } else {
                (if (orthographic as i32) != 0 {
                    c"ortho-overview".as_ptr().cast_mut()
                } else {
                    c"overview".as_ptr().cast_mut()
                })
            },
        );
    }
    if (walk as i32) != 0 || app().view.get() == FLOOR_VIEW {
        setstr(camera, c"levelId".as_ptr().cast_mut(), level_id());
    }
    if walk {
        setnum(
            camera,
            c"eyeHeight".as_ptr().cast_mut(),
            eye - num(floor_data(), c"elevation".as_ptr().cast_mut()),
        );
    }
    if !get(camera, c"section".as_ptr().cast_mut()).is_null()
        && (app().camera_moved.get() as i32) != 0
    {
        setbool(camera, c"fit".as_ptr().cast_mut(), false);
    }
    setstr(
        camera,
        c"kind".as_ptr().cast_mut(),
        if (orthographic as i32) != 0 {
            c"orthographic".as_ptr().cast_mut()
        } else {
            c"perspective".as_ptr().cast_mut()
        },
    );
    setnum(
        camera,
        c"fov".as_ptr().cast_mut(),
        (if (orthographic as i32) != 0 {
            (distance * 1.04f64)
        } else {
            (if app().view.get() <= PLAN_VIEW {
                49.0f64
            } else {
                (if app().fov.get() > 0.0f64 {
                    app().fov.get()
                } else {
                    ((if (walk as i32) != 0 { 67 } else { 49 }) as f64)
                })
            })
        }),
    );
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let point0: *mut Json = put(
                    camera,
                    if i != 0 {
                        c"target".as_ptr().cast_mut()
                    } else {
                        c"position".as_ptr().cast_mut()
                    },
                    node(OBJECT),
                );
                let k: f64 = if (walk as i32) != 0 {
                    ((-i as f64) * fmax(1.0f64, app().focus_length.get()))
                } else {
                    (if i != 0 { 0.0f64 } else { distance })
                };
                setnum(
                    point0,
                    c"x".as_ptr().cast_mut(),
                    target.x + k * sin(yaw) * cos(pitch),
                );
                setnum(point0, c"y".as_ptr().cast_mut(), eye + k * sin(pitch));
                setnum(
                    point0,
                    c"z".as_ptr().cast_mut(),
                    target.y + k * cos(yaw) * cos(pitch),
                );
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn camera_view_kind(cam: *mut Json) -> i32 {
    if is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"floor-overview".as_ptr().cast_mut(),
    ) {
        return FLOOR_VIEW;
    }
    if is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"framing".as_ptr().cast_mut(),
    ) {
        return FRAME_VIEW;
    }
    if is(
        cam,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    ) {
        if (is(
            cam,
            c"auto".as_ptr().cast_mut(),
            c"front".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                cam,
                c"auto".as_ptr().cast_mut(),
                c"back".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            return FRONT_VIEW;
        }
        if (is(
            cam,
            c"auto".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                cam,
                c"auto".as_ptr().cast_mut(),
                c"left".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            return SIDE_VIEW;
        }
        return ISO_VIEW;
    }
    if is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"camera".as_ptr().cast_mut(),
    ) {
        return WALK_VIEW;
    }
    if (*text(cam, c"view".as_ptr().cast_mut())) != 0 {
        return ORBIT_VIEW;
    }
    let dy: f64 = num(
        get(cam, c"position".as_ptr().cast_mut()),
        c"y".as_ptr().cast_mut(),
    ) - num(
        get(cam, c"target".as_ptr().cast_mut()),
        c"y".as_ptr().cast_mut(),
    );
    return if hypot(
        dist(
            camera_xz(cam, c"position".as_ptr().cast_mut()),
            camera_xz(cam, c"target".as_ptr().cast_mut()),
        ),
        dy,
    ) <= 1.01f64
    {
        WALK_VIEW
    } else {
        ORBIT_VIEW
    };
}

#[no_mangle]
pub unsafe extern "C" fn camera_usable(cam: *mut Json) -> bool {
    let a: *mut Json = get(cam, c"position".as_ptr().cast_mut());
    let b: *mut Json = get(cam, c"target".as_ptr().cast_mut());
    if a.is_null() || b.is_null() || (*a).kind != OBJECT || (*b).kind != OBJECT {
        return false;
    }
    let range: f64 = hypot(
        dist(
            camera_xz(cam, c"position".as_ptr().cast_mut()),
            camera_xz(cam, c"target".as_ptr().cast_mut()),
        ),
        num(a, c"y".as_ptr().cast_mut()) - num(b, c"y".as_ptr().cast_mut()),
    );
    return (fpclassify(2, 1, -1i32, -2i32, 0, range as f64) <= 0
        && range >= 1e-05f64
        && range <= 100000000.0f64);
}

#[no_mangle]
pub unsafe extern "C" fn apply_camera(camera: *mut Json) -> bool {
    if get(camera, c"position".as_ptr().cast_mut()).is_null()
        || get(camera, c"target".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    let lens: *mut Json = copy(camera);
    if !get(lens, c"section".as_ptr().cast_mut()).is_null()
        && (option(lens, c"fit".as_ptr().cast_mut(), true) as i32) != 0
    {
        fit_section(
            plan(),
            lens,
            if app().height.get() > 0 {
                ((app().width.get() as f64) / (app().height.get() as f64))
            } else {
                1.5f64
            },
        );
    }
    let a: *mut Json = get(lens, c"position".as_ptr().cast_mut());
    let b: *mut Json = get(lens, c"target".as_ptr().cast_mut());
    let q: V = camera_xz(lens, c"position".as_ptr().cast_mut());
    let target: V = camera_xz(lens, c"target".as_ptr().cast_mut());
    let d: V = sub(q, target);
    let h: f64 = num(a, c"y".as_ptr().cast_mut()) - num(b, c"y".as_ptr().cast_mut());
    let r: f64 = hypot(length(d), h);
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, r as f64) <= 0) || r < 1e-05f64 || r > 100000000.0f64) {
        drop(lens);
        return false;
    }
    let ortho: bool = is(
        lens,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    );
    app().view.set(camera_view_kind(lens));
    let walk: bool = app().view.get() == WALK_VIEW;
    clear_camera();
    app().lens.set(lens);
    if !get(lens, c"section".as_ptr().cast_mut()).is_null() {
        app().fit_aspect.set(canvas_aspect());
    }
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            if is(lens, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) {
                app().level.set(i);
                break 'cycle1;
            }
            i += 1;
        }
    }
    app().walk_base.set(if (walk as i32) != 0 {
        walk_base_at(plan(), floor_data(), q)
    } else {
        num(floor_data(), c"elevation".as_ptr().cast_mut())
    });
    app().eye.set(num(
        if (walk as i32) != 0 { a } else { b },
        c"y".as_ptr().cast_mut(),
    ));
    app()
        .target
        .set(if (walk as i32) != 0 { q } else { target });
    app().yaw.set(atan2(d.x, d.y));
    app().pitch.set(clamp(
        atan2(h, length(d)),
        (-3.141592653589793f64) / 2.0f64 + 1e-05f64,
        3.141592653589793f64 / 2.0f64 - 1e-05f64,
    ));
    app().fov.set(clamp(
        number(
            lens,
            c"fov".as_ptr().cast_mut(),
            (if (walk as i32) != 0 { 55 } else { 49 }) as f64,
        ),
        5.0f64,
        150.0f64,
    ));
    app().distance.set(if (ortho as i32) != 0 {
        clamp(
            number(lens, c"fov".as_ptr().cast_mut(), r * 1.04f64) / 1.04f64,
            1.0f64,
            100000000.0f64,
        )
    } else {
        fmax(1.0f64, r)
    });
    app().focus_length.set(r);
    if !app().printing.get() {
        nav_reset();
    }
    app().rebuild.set(true);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn open_camera(cam: *mut Json) -> bool {
    if !camera_usable(cam) {
        return false;
    }
    let snapshot: *mut Json = copy(cam);
    let old_level: i32 = app().level.get();
    set_tool(SELECT_TOOL);
    if view_count() != 0 {
        let accepted: bool = view_open(camera_view_kind(snapshot), snapshot, true);
        drop(snapshot);
        return accepted;
    }
    show_view(camera_view_kind(snapshot));
    let ok: bool = apply_camera(snapshot);
    drop(snapshot);
    if old_level != app().level.get() {
        select_one(null_mut::<Json>());
        refresh();
    }
    update_ui();
    redraw();
    return ok;
}

// OpenGL returns RGBA bytes. GDI uses BGRA. The original monochrome
// conversion weights blue, green and red by 11, 59 and 30 respectively.
fn camera_color(color: u32, monochrome: bool) -> u32 {
    if !monochrome {
        return swap_red_blue(color);
    }
    let [red, green, blue, alpha] = color.to_le_bytes();
    let level = ((u32::from(red) * 30 + u32::from(green) * 59 + u32::from(blue) * 11) / 100) as u8;
    u32::from_le_bytes([level, level, level, alpha])
}

#[test]
fn camera_channels_and_gray_values_match_windows_bitmaps() {
    assert_eq!(camera_color(0xab123456, false), 0xab563412);
    assert_eq!(camera_color(0x7f0000ff, true), 0x7f4c4c4c);
    assert_eq!(camera_color(0x80ff0000, true), 0x801c1c1c);
    assert_eq!(camera_color(0xff00ff00, true), 0xff969696);
    assert_eq!(camera_color(0xffffffff, true), 0xffffffff);
}

/// # Safety
/// The optional camera must be a live tree. The caller provides writable
/// storage for bits and takes ownership of the returned HBITMAP, if any.
/// Its pixels are borrowed until the bitmap is deleted.
#[no_mangle]
pub unsafe extern "C" fn camera_bitmap(
    w: i32,
    h: i32,
    camera: *mut Json,
    bits: *mut *mut u8,
    output: bool,
) -> *mut c_void {
    if bits.is_null() {
        return null_mut();
    }
    bits.write(null_mut());
    let Some(bitmap) = camera_image(w, h, camera, output) else {
        return null_mut();
    };
    let (handle, pixels) = bitmap.into_raw();
    bits.write(pixels);
    handle
}

struct CameraLens;

impl Drop for CameraLens {
    fn drop(&mut self) {
        // SAFETY: the preview owns a private copy of the lens. This runs
        // before the saved editor fields and original lens are restored.
        unsafe {
            clear_camera();
        }
    }
}

/// # Safety
/// camera is null or remains readable for the duration of this render.
pub(crate) unsafe fn camera_image(
    w: i32,
    h: i32,
    camera: *mut Json,
    output: bool,
) -> Option<OwnedBitmap> {
    if !on_editor_thread() || !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
        return None;
    }
    let mut surface = MemorySurface::dib(w, h)?;
    let saved = EditorSnapshot::save();
    let suspended = gl::Suspended::take()?;
    app().gl.set(null_mut());
    app().lens.set(copy(saved.original().lens.get()));
    let _lens = CameraLens;
    app().width.set(w);
    app().height.set(h);
    app().printing.set(true);
    app().image_output.set(output);
    app().image_failed.set(false);
    app().rebuild.set(true);
    if !camera.is_null() {
        if !apply_camera(camera) {
            return None;
        }
        app().mode.set(SHADED);
        app().render_preview.set(null_mut::<Json>());
        let slot: i32 = view_slot(camera);
        if slot > 0 && (*id(camera)) == 0 {
            let mut key: [i8; 20] = [0; 20];
            snprintf(
                &raw mut key as *mut i8,
                size_of::<[i8; 20]>(),
                c"tab%d".as_ptr().cast_mut(),
                slot,
            );
            app()
                .render_preview
                .set(get(app().render_tabs.get(), &raw mut key as *mut i8));
        }
        app().render_tabs.set(null_mut::<Json>());
    }
    if !init_gl(surface.dc(), true) {
        return None;
    }
    let [max_width, max_height] = gl::max_viewport();
    if w > max_width || h > max_height {
        return None;
    }
    render_gl();
    glFinish();
    if app().image_failed.get() || glGetError() != 0 {
        return None;
    }

    // A bitmap DC can be its own GL framebuffer. Never lend that storage
    // to glReadPixels as both source and destination. A band uses at most
    // 2 MiB even for an 8192-wide export.
    let band_height = h.min(64);
    let mut band = zero_buffer::<u32>(gl::pixel_count(w, band_height)?)?;
    let monochrome = app().monochrome.get();
    for y in (0..h).step_by(band_height as usize) {
        let rows = (h - y).min(band_height);
        let count = gl::pixel_count(w, rows)?;
        if !gl::read_color(0, y, w, rows, &mut band[..count]) || glGetError() != 0 {
            return None;
        }
        let start = y as usize * w as usize;
        // SAFETY: glFinish completed drawing. The slice ends before any
        // subsequent GL call. Only this function owns the DIB and its DC.
        let dest = unsafe { surface.pixels_mut()? }.get_mut(start..start + count)?;
        for (pixel, &source) in dest.iter_mut().zip(&band) {
            *pixel = camera_color(source, monochrome);
        }
    }
    if !suspended.finish() {
        return None;
    }
    Some(surface.finish())
}

#[no_mangle]
pub unsafe extern "C" fn draw_camera(dest: *mut c_void, r: tagRECT, camera: *mut Json) -> bool {
    let mut corners: [tagPOINT; 2] = [
        tagPOINT {
            x: r.left,
            y: r.top,
        },
        tagPOINT {
            x: r.right,
            y: r.bottom,
        },
    ];
    if LPtoDP(dest, &raw mut corners as *mut tagPOINT, 2) == 0 {
        return false;
    }
    let width: i32 = corners[1].x - corners[0].x;
    let height: i32 = corners[1].y - corners[0].y;
    if width < 1 || height < 1 {
        return false;
    }
    let ratio: f64 = if !camera.is_null() || (app().printing.get() as i32) != 0 {
        fmin(1.0f64, 2048.0f64 / fmax(width as f64, height as f64))
    } else {
        1.0f64
    };
    if camera.is_null()
        && !app().printing.get()
        && (width > 8192 || height > 8192 || (width as usize) * (height as usize) > 16777216usize)
    {
        return false;
    }
    let w: i32 = fmax(1.0f64, round((width as f64) * ratio)) as i32;
    let h: i32 = fmax(1.0f64, round((height as f64) * ratio)) as i32;
    let Some(mut bitmap) = camera_image(w, h, camera, false) else {
        return false;
    };
    // SAFETY: the camera context and memory DC have both been released.
    let Some(pixels) = (unsafe { bitmap.pixels_mut() }) else {
        return false;
    };
    let mut bi: tagBITMAPINFO = tagBITMAPINFO {
        bmiHeader: tagBITMAPINFOHEADER {
            biSize: (size_of::<tagBITMAPINFOHEADER>() as u32),
            biWidth: w,
            biHeight: h,
            biPlanes: 1u16,
            biBitCount: 32u16,
            ..Default::default()
        },
        ..Default::default()
    };
    let mode: i32 = SetStretchBltMode(dest, 4);
    let result: i32 = StretchDIBits(
        dest,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        0,
        0,
        w,
        h,
        pixels.as_mut_ptr().cast(),
        &raw mut bi,
        0u32,
        13369376u32,
    );
    SetStretchBltMode(dest, mode);
    result > 0
}
