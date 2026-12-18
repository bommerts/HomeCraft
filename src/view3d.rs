use crate::*;
#[no_mangle]
pub unsafe extern "C" fn init_gl(dc: *mut c_void, bitmap: bool) -> bool {
    app.dc = dc;
    let mut desc: tagPIXELFORMATDESCRIPTOR = zeroed::<tagPIXELFORMATDESCRIPTOR>();
    desc.nSize = (size_of::<tagPIXELFORMATDESCRIPTOR>() as u16);
    desc.nVersion = 1u16;
    desc.dwFlags = (32 | (if (bitmap as i32) != 0 { 8 } else { (4 | 1) })) as u32;
    desc.iPixelType = 0u8;
    desc.cColorBits = 32u8;
    desc.cDepthBits = (if (bitmap as i32) != 0 { 16 } else { 24 }) as u8;
    desc.iLayerType = 0u8;
    if dc.is_null() {
        return false;
    }
    if GetPixelFormat(dc) == 0 {
        let format: i32 = ChoosePixelFormat(dc, &raw mut desc);
        if format == 0 || SetPixelFormat(dc, format, &raw mut desc) == 0 {
            return false;
        }
    }
    app.rc = wglCreateContext(app.dc);
    if app.rc.is_null() || wglMakeCurrent(app.dc, app.rc) == 0 {
        return false;
    }
    app.room_cards = null_mut::<RoomCard>();
    app.card_count = 0;
    app.texture_names = null_mut::<u32>();
    app.texture_count = 0;
    app.list = glGenLists(1);
    app.outline_list = 0u32;
    app.feature_list = 0u32;
    app.pane_list = 0u32;
    app.feature_limited = false;
    app.outline_selection = 0u64;
    glEnable(2929u32);
    glEnable(2977u32);
    glEnable(2903u32);
    glColorMaterial(1032u32, 5634u32);
    glEnable(2896u32);
    glEnable(16384u32);
    glLightModeli(2898u32, 1);
    let mut diffuse: [f32; 4] = [0.720000029f32, 0.699999988f32, 0.680000007f32, 1.0f32];
    let mut ambient: [f32; 4] = [0.569999993f32, 0.569999993f32, 0.589999974f32, 1.0f32];
    glLightfv(16384u32, 4609u32, &raw mut diffuse as *mut f32);
    glLightModelfv(2899u32, &raw mut ambient as *mut f32);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn release_texture_names() {
    if app.pane_list != 0 {
        glDeleteLists(app.pane_list, 1);
    }
    if app.feature_list != 0 {
        glDeleteLists(app.feature_list, 1);
    }
    if app.outline_list != 0 {
        glDeleteLists(app.outline_list, 1);
    }
    app.outline_list = 0u32;
    app.feature_list = 0u32;
    app.pane_list = 0u32;
    app.feature_limited = false;
    app.outline_selection = 0u64;
    free(app.room_cards as *mut c_void);
    app.room_cards = null_mut::<RoomCard>();
    app.card_count = 0;
    if app.texture_count > 0 {
        glDeleteTextures(app.texture_count, app.texture_names);
    }
    free(app.texture_names as *mut c_void);
    app.texture_names = null_mut::<u32>();
    app.texture_count = 0;
}

#[no_mangle]
pub unsafe extern "C" fn release_gl() {
    invalidate_walk_map();
    mirrors_reset();
    if !app.rc.is_null() {
        release_texture_names();
        if app.list != 0 {
            glDeleteLists(app.list, 1);
        }
        wglMakeCurrent(null_mut::<c_void>(), null_mut::<c_void>());
        wglDeleteContext(app.rc);
        app.rc = null_mut::<c_void>();
    }
    if !app.dc.is_null() {
        if !app.gl.is_null() {
            ReleaseDC(app.gl, app.dc);
        }
        app.dc = null_mut::<c_void>();
    }
}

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
#[repr(C)]
#[derive(Copy, Clone)]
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
    pub panes: *mut Pane,
    pub n_panes: i32,
    pub pane_cap: i32,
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

unsafe fn upload_texture(map: *mut MaterialMap) {
    if (*map).texture == 0 || (*map).pixels.is_null() {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < (*map).width * (*map).height {
            {
                let c: u32 = *(*map).pixels.offset(i as isize);
                (*(*map).pixels.offset(i as isize)) =
                    ((c & 4278255360u32) | ((c >> 16) & 255u32)) | ((c & 255u32) << 16);
            }
            i += 1;
        }
    }
    glBindTexture(3553u32, (*map).texture);
    glTexParameteri(3553u32, 10241u32, 9987);
    glTexParameteri(3553u32, 10240u32, 9729);
    glTexParameteri(3553u32, 10242u32, 10497);
    glTexParameteri(3553u32, 10243u32, 10497);
    gluBuild2DMipmaps(
        3553u32,
        6408,
        (*map).width,
        (*map).height,
        6408u32,
        5121u32,
        (*map).pixels as *mut c_void,
    );
}

unsafe fn new_texture() -> u32 {
    let mut name: u32 = 0u32;
    glGenTextures(1, &raw mut name);
    if name != 0 {
        app.texture_names = (resize(
            app.texture_names as *mut c_void,
            (((app.texture_count as usize) + 1usize) * size_of::<u32>()),
        ) as *mut u32);
        (*app.texture_names.offset({
            let place = &raw mut app.texture_count;
            let old = *place;
            *place += 1;
            old
        } as isize)) = name;
    }
    return name;
}

unsafe fn bind_surface(d: *mut Display, index: i32, map: *mut MaterialMap) {
    if (*d).begun {
        glEnd();
    }
    if !map.is_null()
        && !(*map).prepared
        && app.list != 0
        && (prepare_map(&raw mut (*d).book, index, plan(), 256, false) as i32) != 0
    {
        (*map).texture = new_texture();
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
                (*(&raw mut emission as *mut f32).offset(i as isize)) =
                    (((*map).glow * ((((*map).light >> (16 - 8 * i)) & 255u32) as f64)) / 255.0f64)
                        as f32;
                i += 1;
            }
        }
    }
    glMaterialfv(1032u32, 5632u32, &raw mut emission as *mut f32);
    glMaterialfv(1032u32, 4610u32, &raw mut spec as *mut f32);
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

unsafe fn draw_vertex(map: *mut MaterialMap, pos: V3, normal: V3, q: *mut V3) {
    if !map.is_null() && (*map).texture != 0 {
        let uv: V = if !q.is_null() {
            card_uv(
                pos,
                normal,
                *q.offset(0isize),
                *q.offset(1isize),
                *q.offset(2isize),
            )
        } else {
            texture_uv(map, pos, normal)
        };
        glTexCoord2d(uv.x, uv.y);
    }
    glVertex3d(pos.x, pos.y, pos.z);
}

/* Retain only visible creases and boundaries, suppressing diagonals shared
by nearly coplanar triangles. Limit temporary storage on dense imports. */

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
                let x: V3 = *(&raw mut q as *mut V3).offset(i as isize);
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
            app.feature_limited = true;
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
    static mut names: [*mut i8; 33] = unsafe {
        [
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
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 33]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(layer, *(&raw mut names as *mut *mut i8).offset(i as isize)) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn hash_text(mut h: u32, mut s: *mut i8) -> u32 {
    while (*s) != 0 {
        h = (h
            ^ ((*{
                let place = &raw mut s;
                let old = *place;
                *place = (*place).add(1);
                old
            } as u8) as u32))
            * 16777619u32;
    }
    return h;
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
        hash_text(2166136261u32, layer) * 16777619u32,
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
    let style: DrawingEdges = drawing_edges(app.mode, o);
    let hand: bool = style.hand;
    let mut n: i32 = 0;
    let mut pen: EdgeSketch = EdgeSketch {
        extend: num(o, c"hdExtend".as_ptr().cast_mut()),
        amplitude: num(o, c"hdAmplitude".as_ptr().cast_mut()),
        frequency: num(o, c"hdFrequency".as_ptr().cast_mut()),
        seed: (*mesh).hash,
        draw: draw_edge as *mut c_void,
        context: &raw mut n as *mut c_void,
    };
    app.feature_list = glGenLists(1);
    if app.feature_list == 0 {
        feature_edges(mesh, null_mut::<c_void>(), null_mut::<c_void>());
        return;
    }
    glNewList(app.feature_list, 4864u32);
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
        feature_edges(
            mesh,
            sketch_edge as *mut c_void,
            &raw mut pen as *mut c_void,
        );
    } else {
        feature_edges(mesh, draw_edge as *mut c_void, &raw mut n as *mut c_void);
    }
    glEnd();
    glPopAttrib();
    glEndList();
    {
        let place = &raw mut app.feature_limited;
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
    feature_edges(
        &raw mut (*d).edges,
        draw_edge as *mut c_void,
        null_mut::<c_void>(),
    );
    glEnd();
}

unsafe fn record_outline(d: *mut Display) {
    if (*d).edges.n == 0 {
        return;
    }
    app.outline_list = glGenLists(1);
    if app.outline_list != 0 {
        glNewList(app.outline_list, 4864u32);
        glPushAttrib(1048575u32);
        glDisable(2896u32);
        glDisable(2929u32);
        glDisable(3553u32);
        glEnable(3042u32);
        glBlendFunc(770u32, 771u32);
        glLineWidth(1.5f32);
        let ink: u32 = drawing_colors(app.prefs).line;
        glColor4ub(
            ((ink as u64) & 255u64) as u8,
            (((((ink as u16) as i32) >> 8) as u64) & 255u64) as u8,
            (((ink >> 16) as u64) & 255u64) as u8,
            235u8,
        );
        glBegin(1u32);
        feature_edges(
            &raw mut (*d).edges,
            draw_edge as *mut c_void,
            null_mut::<c_void>(),
        );
        glColor4ub(
            ((ink as u64) & 255u64) as u8,
            (((((ink as u16) as i32) >> 8) as u64) & 255u64) as u8,
            (((ink >> 16) as u64) & 255u64) as u8,
            140u8,
        );
        let mut box_: [V3; 8] = [zeroed::<V3>(); 8];
        {
            let mut i: i32 = 0;
            while i < 8 {
                {
                    (*(&raw mut box_ as *mut V3).offset(i as isize)) = V3 {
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
                                let j: V3 = *(&raw mut box_ as *mut V3).offset((i ^ bit) as isize);
                                glVertex3d(
                                    (*(&raw mut box_ as *mut V3).offset(i as isize)).x,
                                    (*(&raw mut box_ as *mut V3).offset(i as isize)).y,
                                    (*(&raw mut box_ as *mut V3).offset(i as isize)).z,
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
        feature_edges(
            &raw mut (*d).edges,
            null_mut::<c_void>(),
            null_mut::<c_void>(),
        );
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
            let it: *mut Json = definition(app.lib, owner);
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

unsafe fn save_pane(
    d: *mut Display,
    a: V3,
    b: V3,
    c: V3,
    mut rgb: u32,
    map: *mut MaterialMap,
) -> bool {
    if (*d).n_panes >= 262144 {
        return false;
    }
    if (*d).n_panes == (*d).pane_cap {
        (*d).pane_cap = if (*d).pane_cap != 0 {
            (2 * (*d).pane_cap)
        } else {
            128
        };
        (*d).panes = (resize(
            (*d).panes as *mut c_void,
            (((*d).pane_cap as usize) * size_of::<Pane>()),
        ) as *mut Pane);
    }
    let mut alpha: f64 = 0.3f64;
    if app.mode == R_GLASS {
        rgb = (*d).glass;
        alpha = (*d).glass_opacity;
    } else if app.mode == R_HAND {
        rgb = 15660024u32;
        alpha = 0.25f64;
    } else if app.mode == LINE_MODE || app.mode == R_TECH {
        rgb = 14543090u32;
    } else if app.mode == CLAY {
        rgb = 15134451u32;
    } else if !map.is_null() {
        alpha = (*map).opacity * (1.0f64 - (*map).transmission * 0.7f64);
    }
    (*(*d).panes.offset({
        let place = &raw mut (*d).n_panes;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Pane {
        a: a,
        b: b,
        c: c,
        rgba: ((rgb & 16777215u32)
            | ((clamp(round(alpha * 255.0f64), 0.0f64, 255.0f64) as u32) << 24)),
    };
    return true;
}

unsafe fn record_panes(d: *mut Display) {
    if (*d).n_panes == 0 {
        return;
    }
    app.pane_list = glGenLists(1);
    if app.pane_list != 0 {
        glNewList(app.pane_list, 4864u32);
        glPushAttrib(1048575u32);
        glDisable(2896u32);
        glDisable(3553u32);
        glDisable(3008u32);
        glEnable(3042u32);
        glBlendFunc(770u32, 771u32);
        glDepthMask(0u8);
        glBegin(4u32);
        {
            let mut i: i32 = 0;
            while i < (*d).n_panes {
                {
                    let p: *mut Pane = (*d).panes.offset(i as isize);
                    let ink: u32 = (*p).rgba;
                    glColor4ub(
                        (ink >> 16) as u8,
                        (ink >> 8) as u8,
                        ink as u8,
                        (ink >> 24) as u8,
                    );
                    glVertex3d((*p).a.x, (*p).a.y, (*p).a.z);
                    glVertex3d((*p).b.x, (*p).b.y, (*p).b.z);
                    glVertex3d((*p).c.x, (*p).c.y, (*p).c.z);
                }
                i += 1;
            }
        }
        glEnd();
        glPopAttrib();
        glEndList();
    }
    free((*d).panes as *mut c_void);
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
        if app.mode != CLAY
            && app.mode != LINE_MODE
            && app.mode != R_GLASS
            && app.mode != R_TECH
            && app.mode != R_HAND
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
    let transparent: bool = (if app.mode == R_GLASS {
        ((((*d).shell as i32) != 0 || (glass as i32) != 0) as i32)
    } else {
        ((look == 0 && !(*d).opaque && (glass as i32) != 0) as i32)
    }) != 0;
    if (active as i32) != 0 && look != BORDER_LOOK {
        collect_edges(d, a, b, c);
    }
    if (transparent as i32) != 0
        && (*d).ghost.is_null()
        && (save_pane(d, a, b, c, rgb, original) as i32) != 0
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
    } else if (transparent as i32) != 0 && app.mode == CLAY {
        rgb = 15134451u32;
    } else if (transparent as i32) != 0 && app.mode == R_TECH {
        rgb = 14543090u32;
    } else if app.mode == CLAY {
        rgb = if ((*d).tinted as i32) != 0 {
            rgb
        } else {
            (*d).clay
        };
    } else if app.mode == R_HAND {
        rgb = 16645110u32;
    } else if app.mode == LINE_MODE || app.mode == R_TECH {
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
    } else if app.mode == R_GLASS {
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
                (if app.mode == R_GLASS {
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
    let mut vertices: [V3; 3] = [a, b, c];
    let q: *mut V3 = (if !map.is_null() && ((*map).flame as i32) != 0 {
        (&raw mut vertices as *mut V3)
    } else {
        null_mut::<V3>()
    });
    draw_vertex(map, a, normal, q);
    draw_vertex(map, b, normal, q);
    draw_vertex(map, c, normal, q);
}

#[no_mangle]
pub unsafe extern "C" fn clear_camera() {
    drop(app.lens);
    app.lens = null_mut::<Json>();
    app.camera_moved = false;
    app.focus_length = 0.0f64;
    app.fit_aspect = 0.0f64;
    app.fit_box = zeroed::<ViewBox>();
}

#[no_mangle]
pub unsafe extern "C" fn orthographic_view() -> bool {
    return app.view == ISO_VIEW
        || app.view == FRONT_VIEW
        || app.view == SIDE_VIEW
        || ((app.view == FRAME_VIEW || app.view == FLOOR_VIEW)
            && (is(
                app.lens,
                c"kind".as_ptr().cast_mut(),
                c"orthographic".as_ptr().cast_mut(),
            ) as i32)
                != 0);
}

#[no_mangle]
pub unsafe extern "C" fn current_camera() -> *mut Json {
    return (if (*id(app.lens) as i32) != 0 {
        find_id(get(plan(), c"cameras".as_ptr().cast_mut()), id(app.lens))
    } else {
        null_mut::<Json>()
    });
}

#[repr(C)]
#[derive(Copy, Clone)]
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
    let mut m: MeasureView = zeroed::<MeasureView>();
    m.current = &raw mut m.house;
    let floor0: bool = view == FLOOR_VIEW;
    let mut s: Scene = Scene {
        lib: app.lib,
        plan: plan(),
        triangle: measure_vertex_range as *mut c_void,
        user: &raw mut m as *mut c_void,
        framing: view == FRAME_VIEW,
        only_level: (if (floor0 as i32) != 0 {
            level_id()
        } else {
            null_mut::<i8>()
        }),
        omit_roofs: floor0,
        glass: measure_vertex_range as *mut c_void,
        skip_terrain: true,
        part: measure_part as *mut c_void,
        ..zeroed()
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
                target: zeroed::<V3>(),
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
            ..zeroed()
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
    let mut points: [V3; 8] = [zeroed::<V3>(); 8];
    {
        let mut i: i32 = 0;
        while i < 8 {
            (*(&raw mut points as *mut V3).offset(i as isize)) = V3 {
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
                let mut p: [V3; 8] = [zeroed::<V3>(); 8];
                pose.distance = 1.0f64;
                {
                    let mut i: i32 = 0;
                    while i < 8 {
                        {
                            let d: V3 = plus(
                                *(&raw mut points as *mut V3).offset(i as isize),
                                times(pose.target, -1i32 as f64),
                            );
                            (*(&raw mut p as *mut V3).offset(i as isize)) = V3 {
                                x: dot3(d, right),
                                y: dot3(d, up),
                                z: dot3(d, back),
                            };
                            let extent: f64 = fmax(
                                fabs((*(&raw mut p as *mut V3).offset(i as isize)).x) / aspect,
                                fabs((*(&raw mut p as *mut V3).offset(i as isize)).y),
                            );
                            let range: f64 = if (ortho as i32) != 0 {
                                ((extent * 1.08f64) / 0.52f64)
                            } else {
                                fmax(
                                    extent / span + (*(&raw mut p as *mut V3).offset(i as isize)).z,
                                    fmax(
                                        1.0f64 + (*(&raw mut p as *mut V3).offset(i as isize)).z,
                                        (*(&raw mut p as *mut V3).offset(i as isize)).z / 0.92f64,
                                    ),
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
                let mut projected: Bounds = zeroed::<Bounds>();
                {
                    let mut i: i32 = 0;
                    while i < 8 {
                        {
                            let depth: f64 =
                                pose.distance - (*(&raw mut p as *mut V3).offset(i as isize)).z;
                            if depth > 1e-06f64 {
                                include(
                                    &raw mut projected,
                                    v(
                                        (*(&raw mut p as *mut V3).offset(i as isize)).x / depth,
                                        (*(&raw mut p as *mut V3).offset(i as isize)).y / depth,
                                    ),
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
    return if app.width > 0 && app.height > 0 {
        ((app.width as f64) / (app.height as f64))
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
    static mut corners: [V3; 4] = unsafe {
        [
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
        ]
    };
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
                    (*(&raw mut corners as *mut V3).offset(isometric_corner(lens) as isize))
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
    app.fit_aspect = canvas_aspect();
    let pose: Overview = overview_pose(app.view, app.lens, app.fov, app.fit_box);
    app.target = v(pose.target.x, pose.target.z);
    app.eye = pose.target.y;
    app.distance = pose.distance;
    app.yaw = pose.yaw;
    app.pitch = pose.pitch;
    app.camera_moved = false;
}

#[no_mangle]
pub unsafe extern "C" fn fit_overview() {
    app.fit_box = overview_box(app.view);
    app.fit_revision = app.doc.revision;
    set_overview();
}

unsafe fn refit_overview() {
    if !app.fit_box.valid || app.fit_aspect <= 0.0f64 || app.doc.revision != app.fit_revision {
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
            app.lens,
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
            app.lens,
            c"kind".as_ptr().cast_mut(),
            c"orthographic".as_ptr().cast_mut(),
        );
        unset(app.lens, c"iso".as_ptr().cast_mut());
        camera_look(plan(), app.lens);
        refit_overview();
        nav_reset();
        app.rebuild = true;
        arrange_windows();
        update_ui();
        redraw();
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn resize_overview() {
    if (app.lens.is_null()
        || (app.camera_moved as i32) != 0
        || (app.printing as i32) != 0
        || app.view == PLAN_VIEW
        || app.view == WALK_VIEW
        || fabs(canvas_aspect() - app.fit_aspect) < 0.01f64)
    {
        return;
    }
    if !get(app.lens, c"section".as_ptr().cast_mut()).is_null() {
        if option(app.lens, c"fit".as_ptr().cast_mut(), true) {
            apply_camera(app.lens);
        }
    } else if (*id(app.lens)) == 0 {
        refit_overview();
    }
}

#[no_mangle]
pub unsafe extern "C" fn frame_view() {
    clear_camera();
    let d: *mut Json = camera_defaults(plan());
    app.lens = node(OBJECT);
    setstr(
        app.lens,
        c"kind".as_ptr().cast_mut(),
        if (orthographic_view() as i32) != 0 {
            c"orthographic".as_ptr().cast_mut()
        } else {
            c"perspective".as_ptr().cast_mut()
        },
    );
    let view: *mut i8 = if app.view == WALK_VIEW {
        c"camera".as_ptr().cast_mut()
    } else {
        (if app.view == FLOOR_VIEW {
            c"floor-overview".as_ptr().cast_mut()
        } else {
            (if app.view == ISO_VIEW {
                c"isometric".as_ptr().cast_mut()
            } else {
                (if (orthographic_view() as i32) != 0 {
                    c"ortho-overview".as_ptr().cast_mut()
                } else {
                    (if app.view == FRAME_VIEW {
                        c"framing".as_ptr().cast_mut()
                    } else {
                        c"overview".as_ptr().cast_mut()
                    })
                })
            })
        })
    };
    setstr(app.lens, c"view".as_ptr().cast_mut(), view);
    if app.view == ISO_VIEW {
        setnum(app.lens, c"iso".as_ptr().cast_mut(), 0.0f64);
    }
    if app.view == FLOOR_VIEW || app.view == WALK_VIEW {
        setstr(app.lens, c"levelId".as_ptr().cast_mut(), level_id());
    }
    camera_look(plan(), app.lens);
    app.fov = clamp(
        if app.view == WALK_VIEW {
            number(d, c"fov".as_ptr().cast_mut(), 55.0f64)
        } else {
            (if app.view == FLOOR_VIEW {
                number(d, c"floorFov".as_ptr().cast_mut(), 50.0f64)
            } else {
                49.0f64
            })
        },
        5.0f64,
        150.0f64,
    );
    if app.view != WALK_VIEW {
        fit_overview();
    } else {
        let b: Bounds = model_box(plan(), null_mut::<f64>(), null_mut::<f64>());
        app.target = mul(add(b.lo, b.hi), 0.5f64);
        app.distance = fmax(200.0f64, dist(b.lo, b.hi) * 1.22f64);
        app.pitch = clamp(
            ((-num(d, c"pitch".as_ptr().cast_mut())) * 3.141592653589793f64) / 180.0f64,
            -1.5f64,
            1.5f64,
        );
        app.focus_length = 100.0f64;
        app.yaw = 0.0f64;
        if app.faces.n != 0 {
            app.target = (*app.faces.room.offset(0isize)).label;
        }
        app.walk_base = walk_base_at(plan(), floor_data(), app.target);
        app.eye = app.walk_base + number(d, c"eyeHeight".as_ptr().cast_mut(), 60.0f64);
    }
    if !app.printing {
        nav_reset();
    }
}

const MAP_WIDTH: i32 = 300;
const MAP_HEIGHT: i32 = 220;
const MAP_INSET: i32 = 14;
#[repr(C)]
#[derive(Copy, Clone)]
struct WalkMap {
    pub width: i32,
    pub height: i32,
    pub level: i32,
    pub dpi: i32,
    pub ready: bool,
    pub center: V,
    pub pixels: *mut u32,
}
static mut floor_map: WalkMap = unsafe { zeroed::<WalkMap>() };
#[no_mangle]
pub unsafe extern "C" fn invalidate_walk_map() {
    free(floor_map.pixels as *mut c_void);
    floor_map = zeroed::<WalkMap>();
}

/* Use the regular plan renderer and keep just one small bitmap. Panning
this view never changes the user's zoom, origin or layer selection. */

unsafe fn map_image(w: i32, h: i32) -> bool {
    let dc: *mut c_void = CreateCompatibleDC(null_mut::<c_void>());
    if dc.is_null() {
        return false;
    }
    let mut bi: tagBITMAPINFO = tagBITMAPINFO {
        bmiHeader: tagBITMAPINFOHEADER {
            biSize: (size_of::<tagBITMAPINFOHEADER>() as u32),
            biWidth: w,
            biHeight: h,
            biPlanes: 1u16,
            biBitCount: 32u16,
            ..zeroed()
        },
        ..zeroed()
    };
    let mut bits: *mut c_void = null_mut::<c_void>();
    let bitmap: *mut c_void = CreateDIBSection(
        dc,
        &raw mut bi,
        0u32,
        &raw mut bits,
        null_mut::<c_void>(),
        0u32,
    );
    if bitmap.is_null() || bits.is_null() {
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        return false;
    }
    let old: *mut c_void = SelectObject(dc, bitmap);
    let state: PlanWindow = begin_plan_output(
        app.level,
        null_mut::<Json>(),
        app.target,
        (ui_dpi() as f64) / 192.0f64,
        w,
        h,
    );
    render_plan(dc);
    end_plan_output(state);
    let mut frame: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    SetDCBrushColor(dc, ui_palette.border);
    FrameRect(dc, &raw mut frame, GetStockObject(18));
    let mut label: tagRECT = tagRECT {
        left: 1,
        top: 1,
        right: ui_px(74),
        bottom: ui_px(19),
    };
    SetDCBrushColor(dc, ui_palette.chrome);
    FillRect(dc, &raw mut label, GetStockObject(18));
    SetTextColor(dc, ui_palette.muted);
    if !app.font.is_null() {
        SelectObject(dc, app.font);
    }
    DrawTextW(
        dc,
        wide_ptr!("Floor Plan"),
        -1i32,
        &raw mut label,
        (((32 | 1) | 4) | 2048) as u32,
    );
    GdiFlush();
    floor_map.pixels = (resize(
        floor_map.pixels as *mut c_void,
        ((w as usize) * (h as usize) * size_of::<u32>()),
    ) as *mut u32);
    let pixels: *mut u32 = bits as *mut u32;
    {
        let mut i: i32 = 0;
        while i < w * h {
            {
                let c: u32 = *pixels.offset(i as isize);
                (*floor_map.pixels.offset(i as isize)) = ((4278190080u32 | ((c >> 16) & 255u32))
                    | (c & 65280u32))
                    | ((c & 255u32) << 16);
            }
            i += 1;
        }
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    floor_map.level = app.level;
    floor_map.dpi = ui_dpi();
    floor_map.width = w;
    floor_map.height = h;
    floor_map.center = app.target;
    floor_map.ready = true;
    return true;
}

unsafe fn minimap() {
    let inset: i32 = ui_px(MAP_INSET);
    let factor: f64 = (ui_dpi() as f64) / 96.0f64;
    let w: i32 = fmin(
        ui_px(MAP_WIDTH) as f64,
        (app.width / 2 - inset - ui_px(6)) as f64,
    ) as i32;
    let h: i32 = fmin(
        ui_px(MAP_HEIGHT) as f64,
        (app.height / 2 - inset - ui_px(6)) as f64,
    ) as i32;
    let mut delta: V = mul(sub(app.target, floor_map.center), 0.5f64 * factor);
    let mut show: bool = !app.tiled && w >= ui_px(110) && h >= ui_px(80);
    if (show as i32) != 0
        && (!floor_map.ready
            || floor_map.dpi != ui_dpi()
            || floor_map.level != app.level
            || w != floor_map.width
            || h != floor_map.height
            || fabs(delta.x) > (w as f64) * 0.3f64
            || fabs(delta.y) > (h as f64) * 0.3f64)
    {
        show = map_image(w, h);
        delta = v(0.0f64, 0.0f64);
    }
    if !show && !walker_locked() {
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
        app.width as f64,
        app.height as f64,
        0.0f64,
        -1i32 as f64,
        1.0f64,
    );
    glMatrixMode(5888u32);
    glPushMatrix();
    glLoadIdentity();
    if show {
        glEnable(3089u32);
        glScissor(inset, inset, w, h);
        glRasterPos2i(inset, app.height - inset);
        glDrawPixels(w, h, 6408u32, 5121u32, floor_map.pixels as *mut c_void);
        glTranslated(
            (inset as f64) + (w as f64) * 0.5f64 + delta.x,
            (((app.height - inset) as f64) - (h as f64) * 0.5f64) + delta.y,
            0.0f64,
        );
        glScaled(factor, factor, 1.0f64);
        glRotated(
            ((-app.yaw) * 180.0f64) / 3.141592653589793f64,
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
            (app.width as f64) * 0.5f64,
            (app.height as f64) * 0.5f64,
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
    if app.width < 1 || app.height < 1 {
        return;
    }
    if (if !app.rc.is_null() {
        wglMakeCurrent(app.dc, app.rc)
    } else {
        (init_gl(GetDC(app.gl), false) as i32)
    }) == 0
    {
        release_gl();
        let dc: *mut c_void = GetDC(app.gl);
        let mut r: tagRECT = zeroed::<tagRECT>();
        GetClientRect(app.gl, &raw mut r);
        DrawTextW(
            dc,
            wide_ptr!("OpenGL could not initialize."),
            -1i32,
            &raw mut r,
            ((1 | 4) | 32) as u32,
        );
        ReleaseDC(app.gl, dc);
        return;
    }
    render_gl();
    SwapBuffers(app.dc);
}

#[no_mangle]
pub unsafe extern "C" fn render_gl() {
    render_head(null_mut::<HeadView>());
}

#[repr(C)]
#[derive(Copy, Clone)]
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
    lines: *mut RoomCaption,
    budget: *mut i32,
    half: *mut V,
) -> u32 {
    let mut text0: [u16; 1024] = [0; 1024];
    let oldfont: *mut c_void = SelectObject(dc, title);
    let mut w: i32 = 0;
    let h: i32 = 101 + ((*lines).n - 1) * 48;
    {
        let mut i: i32 = 0;
        while i < (*lines).n {
            {
                if i == 1 {
                    SelectObject(dc, subfont);
                }
                wide(
                    &raw mut text0 as *mut u16,
                    ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                    *(&raw mut (*lines).lines as *mut *mut i8).offset(i as isize),
                );
                let mut size: tagSIZE = zeroed::<tagSIZE>();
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
            i += 1;
        }
    }
    SelectObject(dc, oldfont);
    w = clamp((w + 44) as f64, 64.0f64, 1024.0f64) as i32;
    let mut cost: i32 = 1;
    while cost < w {
        cost *= 2;
    }
    let mut rows: i32 = 1;
    while rows < h {
        rows *= 2;
    }
    cost *= rows * 4;
    if cost > (*budget) {
        return 0u32;
    }
    let mut bi: tagBITMAPINFO = zeroed::<tagBITMAPINFO>();
    bi.bmiHeader.biSize = (size_of::<tagBITMAPINFOHEADER>() as u32);
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h;
    bi.bmiHeader.biPlanes = 1u16;
    bi.bmiHeader.biBitCount = 32u16;
    let mut data: *mut c_void = null_mut::<c_void>();
    let bitmap: *mut c_void = CreateDIBSection(
        dc,
        &raw mut bi,
        0u32,
        &raw mut data,
        null_mut::<c_void>(),
        0u32,
    );
    if bitmap.is_null() {
        return 0u32;
    }
    let old: *mut c_void = SelectObject(dc, bitmap);
    let pen: *mut c_void = CreatePen(
        0,
        2,
        ((((183u8 as i32) | (((180u8 as u16) as i32) << 8)) as u32) | ((175u8 as u32) << 16)),
    );
    let oldpen: *mut c_void = SelectObject(dc, pen);
    let oldbrush: *mut c_void = SelectObject(dc, GetStockObject(0));
    memset(data, 0, (w as usize) * (h as usize) * 4usize);
    RoundRect(dc, 1, 1, w - 1, h - 1, 28, 28);
    SetBkMode(dc, 1);
    {
        let mut i: i32 = 0;
        while i < (*lines).n {
            {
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
                    *(&raw mut (*lines).lines as *mut *mut i8).offset(i as isize),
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
            i += 1;
        }
    }
    GdiFlush();
    SelectObject(dc, oldfont);
    SelectObject(dc, oldbrush);
    SelectObject(dc, oldpen);
    DeleteObject(pen);
    let pixels: *mut u32 = data as *mut u32;
    {
        let mut i: i32 = 0;
        while i < w * h {
            {
                let c: u32 = (*pixels.offset(i as isize)) & 16777215u32;
                (*pixels.offset(i as isize)) = if c == 0 {
                    16777215u32
                } else {
                    (c | (if c == 16777215u32 {
                        3674210304u32
                    } else {
                        4278190080u32
                    }))
                };
            }
            i += 1;
        }
    }
    let texture: u32 = new_texture();
    if texture != 0 {
        let mut image: MaterialMap = MaterialMap {
            pixels: pixels,
            width: w,
            height: h,
            texture: texture,
            ..zeroed()
        };
        upload_texture(&raw mut image);
        *budget -= cost;
        (*half) = v((w as f64) / 11.0f64, (h as f64) / 11.0f64);
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    return texture;
}

unsafe fn build_room_cards(lens: *mut Json, headset: bool) {
    if !app.preview_hosts.is_null()
        || (!headset && app.view == FRAME_VIEW)
        || !visible(plan(), c"room-labels-3d".as_ptr().cast_mut(), true)
    {
        return;
    }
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
    let mut planes: [CutPlane; 9] = [zeroed::<CutPlane>(); 9];
    let n: i32 = camera_cuts(plan(), lens, &raw mut planes as *mut CutPlane);
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        'cycle1: while k < count(levels) {
            {
                let i: i32 = (app.level + k) % count(levels);
                let level: *mut Json = at(levels, i);
                if !get(lens, c"_topLevel".as_ptr().cast_mut()).is_null() && i > app.level {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                if !headset
                    && app.view == FLOOR_VIEW
                    && i != app.level
                    && (i > app.level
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
                    'cycle2: while j < f.n && budget > 0 && app.card_count < 512 {
                        {
                            let r: *mut Room = f.room.offset(j as isize);
                            let mut lines: RoomCaption = zeroed::<RoomCaption>();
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
                                    if (dot3(
                                        (*(&raw mut planes as *mut CutPlane).offset(m as isize)).n,
                                        pos,
                                    ) + (*(&raw mut planes as *mut CutPlane)
                                        .offset(m as isize))
                                    .k < 0.0f64)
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
                                ..zeroed()
                            };
                            card.texture = room_texture(
                                dc,
                                heading,
                                subfont,
                                &raw mut lines,
                                &raw mut budget,
                                &raw mut card.half,
                            );
                            if card.texture == 0 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            app.room_cards = (resize(
                                app.room_cards as *mut c_void,
                                (((app.card_count as usize) + 1usize) * size_of::<RoomCard>()),
                            ) as *mut RoomCard);
                            (*app.room_cards.offset({
                                let place = &raw mut app.card_count;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = card;
                        }
                        j += 1;
                    }
                }
                free_faces(&raw mut f);
                if budget <= 0 || app.card_count >= 512 {
                    break 'cycle1;
                }
            }
            k += 1;
        }
    }
    DeleteObject(heading);
    DeleteObject(subfont);
    DeleteDC(dc);
}

unsafe fn draw_room_cards(walk: bool) {
    if app.card_count == 0 {
        return;
    }
    let mut m: [f64; 16] = [0.0; 16];
    let mut p: [f64; 16] = [0.0; 16];
    let mut viewport: [i32; 4] = [0; 4];
    glGetDoublev(2982u32, &raw mut m as *mut f64);
    glGetDoublev(2983u32, &raw mut p as *mut f64);
    glGetIntegerv(2978u32, &raw mut viewport as *mut i32);
    let u: V3 = V3 {
        x: *(&raw mut m as *mut f64).offset(0isize),
        y: *(&raw mut m as *mut f64).offset(4isize),
        z: *(&raw mut m as *mut f64).offset(8isize),
    };
    let v0: V3 = V3 {
        x: *(&raw mut m as *mut f64).offset(1isize),
        y: *(&raw mut m as *mut f64).offset(5isize),
        z: *(&raw mut m as *mut f64).offset(9isize),
    };
    glPushAttrib(1048575u32);
    glDisable(2896u32);
    glDisable(2884u32);
    glDepthMask(0u8);
    glEnable(3553u32);
    glEnable(3042u32);
    glBlendFunc(770u32, 771u32);
    glColor4ub(255u8, 255u8, 255u8, 255u8);
    {
        let mut i: i32 = app.card_count - 1;
        while i >= 0 {
            {
                let card: *mut RoomCard = app.room_cards.offset(i as isize);
                (*card).screen = zeroed::<Bounds>();
                (*card).through = !walk && app.level == (*card).floor;
                if (*card).through {
                    glDisable(2929u32);
                } else {
                    glEnable(2929u32);
                }
                glBindTexture(3553u32, (*card).texture);
                let a: V3 = times(u, (*card).half.x);
                let b: V3 = times(v0, (*card).half.y);
                let c: V3 = (*card).center;
                let left: V3 = plus(c, times(a, -1i32 as f64));
                let right: V3 = plus(c, a);
                let mut q: [V3; 4] = [
                    plus(left, b),
                    plus(right, b),
                    plus(right, times(b, -1i32 as f64)),
                    plus(left, times(b, -1i32 as f64)),
                ];
                glBegin(7u32);
                {
                    let mut k: i32 = 0;
                    while k < 4 {
                        {
                            glTexCoord2i((k == 1 || k == 2) as i32, (k >= 2) as i32);
                            glVertex3d(
                                (*(&raw mut q as *mut V3).offset(k as isize)).x,
                                (*(&raw mut q as *mut V3).offset(k as isize)).y,
                                (*(&raw mut q as *mut V3).offset(k as isize)).z,
                            );
                        }
                        k += 1;
                    }
                }
                glEnd();
                {
                    let mut k: i32 = 0;
                    while k < 4 {
                        {
                            let mut x: f64 = 0.0;
                            let mut y: f64 = 0.0;
                            let mut z: f64 = 0.0;
                            if (gluProject(
                                (*(&raw mut q as *mut V3).offset(k as isize)).x,
                                (*(&raw mut q as *mut V3).offset(k as isize)).y,
                                (*(&raw mut q as *mut V3).offset(k as isize)).z,
                                &raw mut m as *mut f64,
                                &raw mut p as *mut f64,
                                &raw mut viewport as *mut i32,
                                &raw mut x,
                                &raw mut y,
                                &raw mut z,
                            ) != 0
                                && z >= 0.0f64
                                && z <= 1.0f64)
                            {
                                (*card).depth = z;
                                include(
                                    &raw mut (*card).screen,
                                    v(
                                        x,
                                        (*(&raw mut viewport as *mut i32).offset(3isize) as f64)
                                            - y,
                                    ),
                                );
                            }
                        }
                        k += 2;
                    }
                }
            }
            i -= 1;
        }
    }
    glPopAttrib();
}

#[no_mangle]
pub unsafe extern "C" fn room_card_hit(x: i32, y: i32) -> *mut Json {
    if (app.rebuild as i32) != 0 || !visible(plan(), c"room-labels-3d".as_ptr().cast_mut(), true) {
        return null_mut::<Json>();
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < app.card_count {
            {
                let c: *mut RoomCard = app.room_cards.offset(i as isize);
                let b: Bounds = (*c).screen;
                if (!b.valid
                    || (x as f64) < b.lo.x
                    || (x as f64) > b.hi.x
                    || (y as f64) < b.lo.y
                    || (y as f64) > b.hi.y)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !(*c).through && wglGetCurrentContext() == app.rc {
                    let mut depth: f32 = 1.0f32;
                    glReadPixels(
                        x,
                        app.height - 1 - y,
                        1,
                        1,
                        6402u32,
                        5126u32,
                        &raw mut depth as *mut c_void,
                    );
                    if ((depth as f64) + 0.0001f64 < (*c).depth) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                }
                if !(*c).tag.is_null()
                    && strcmp(
                        entity_group(plan(), (*c).tag),
                        c"roomTags".as_ptr().cast_mut(),
                    ) == 0
                    && !item_locked((*c).tag)
                {
                    return (*c).tag;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

// Upload a bottom-up GDI bitmap over the 3D viewport, preserving the caller's GL state.

#[no_mangle]
pub unsafe extern "C" fn overlay_pixels(pixels: *mut u32, w: i32, h: i32, left: i32, bottom: i32) {
    GdiFlush();
    {
        let mut i: i32 = 0;
        while i < w * h {
            if (*pixels.offset(i as isize)) != 0 {
                let c: u32 = *pixels.offset(i as isize);
                (*pixels.offset(i as isize)) = ((4278190080u32 | ((c & 255u32) << 16))
                    | (c & 65280u32))
                    | ((c >> 16) & 255u32);
            }
            i += 1;
        }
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
        (2.0f64 * (left as f64)) / (app.width as f64) - 1.0f64,
        (2.0f64 * (bottom as f64)) / (app.height as f64) - 1.0f64,
    );
    glDrawPixels(w, h, 6408u32, 5121u32, pixels as *mut c_void);
    glPopMatrix();
    glMatrixMode(5889u32);
    glPopMatrix();
    glPopAttrib();
}

unsafe fn compass_heading(degrees: f64) -> *mut u16 {
    static mut names: [*mut u16; 16] = unsafe {
        [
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
        ]
    };
    return (*(&raw mut names as *mut *mut u16).offset(
        ((round(degrees360(degrees) / 22.5f64) as i32)
            % ((size_of::<[*mut u16; 16]>() / size_of::<*mut u16>()) as i32)) as isize,
    ));
}

unsafe fn sky_indicator(options: *mut Json) {
    let moon: bool = app.mouse_nav == MOON_MOVE;
    if ((!moon && app.mouse_nav != SUN_MOVE)
        || (app.printing as i32) != 0
        || (recording_active() as i32) != 0
        || app.width < ui_px(160)
        || app.height < ui_px(156))
    {
        return;
    }
    let W: i32 = ui_px(124);
    let H: i32 = ui_px(116);
    let dc: *mut c_void = CreateCompatibleDC(null_mut::<c_void>());
    if dc.is_null() {
        return;
    }
    let mut bi: tagBITMAPINFO = tagBITMAPINFO {
        bmiHeader: tagBITMAPINFOHEADER {
            biSize: (size_of::<tagBITMAPINFOHEADER>() as u32),
            biWidth: W,
            biHeight: H,
            biPlanes: 1u16,
            biBitCount: 32u16,
            ..zeroed()
        },
        ..zeroed()
    };
    let mut bits: *mut c_void = null_mut::<c_void>();
    let bmp: *mut c_void = CreateDIBSection(
        dc,
        &raw mut bi,
        0u32,
        &raw mut bits,
        null_mut::<c_void>(),
        0u32,
    );
    if !bmp.is_null() && !bits.is_null() {
        let old: *mut c_void = SelectObject(dc, bmp);
        memset(bits, 0, (W * H * 4) as usize);
        let angle: V = sky_angles(options, app.mouse_nav);
        let north: f64 = num(settings(plan()), c"northAngle".as_ptr().cast_mut());
        let az: f64 = (angle.x * 3.141592653589793f64) / 180.0f64;
        let radius: f64 = (ui_px(4) as f64)
            + (ui_px(34) as f64) * (1.0f64 - clamp(angle.y, 0.0f64, 90.0f64) / 90.0f64);
        let x: i32 = W / 2 + (round(sin(az) * radius) as i32);
        let y: i32 = ui_px(44) - (round(cos(az) * radius) as i32);
        SelectObject(dc, GetStockObject(18));
        SelectObject(dc, GetStockObject(19));
        SetDCPenColor(dc, ui_palette.border);
        SetDCBrushColor(dc, ui_palette.raised);
        Ellipse(
            dc,
            W / 2 - ui_px(39),
            ui_px(5),
            W / 2 + ui_px(40),
            ui_px(84),
        );
        SetDCPenColor(dc, ui_palette.muted);
        SetDCBrushColor(dc, ui_palette.field);
        Ellipse(
            dc,
            W / 2 - ui_px(19),
            ui_px(25),
            W / 2 + ui_px(20),
            ui_px(64),
        );
        SetDCPenColor(dc, ui_palette.text);
        Rectangle(dc, W / 2 - ui_px(8), ui_px(38), W / 2 + ui_px(9), ui_px(51));
        SetDCPenColor(dc, ui_palette.accent);
        MoveToEx(dc, W / 2 - ui_px(5), ui_px(49), null_mut::<tagPOINT>());
        LineTo(dc, W / 2 + ui_px(6), ui_px(49));
        if !app.font.is_null() {
            SelectObject(dc, app.font);
        }
        SetTextColor(dc, ui_palette.text);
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
            SetDCPenColor(dc, ui_palette.raised);
            SetDCBrushColor(dc, ui_palette.raised);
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
        theme_fill(dc, &raw mut label, ui_palette.raised);
        SetDCBrushColor(dc, ui_palette.border);
        FrameRect(dc, &raw mut label, GetStockObject(18));
        DrawTextW(
            dc,
            &raw mut title as *mut u16,
            -1i32,
            &raw mut label,
            ((32 | 1) | 4) as u32,
        );
        overlay_pixels(
            bits as *mut u32,
            W,
            H,
            app.width - W - ui_px(12),
            app.height - H - ui_px(12),
        );
        SelectObject(dc, old);
    }
    if !bmp.is_null() {
        DeleteObject(bmp);
    }
    DeleteDC(dc);
}

unsafe fn coordinate_axes() {
    if ((app.printing as i32) != 0
        || app.width < ui_px(152)
        || app.height < ui_px(152)
        || !option(app.prefs, c"axesFloating".as_ptr().cast_mut(), true))
    {
        return;
    }
    let mut m: [f64; 16] = [0.0; 16];
    glGetDoublev(2982u32, &raw mut m as *mut f64);
    glPushAttrib(1048575u32);
    glDisable(2896u32);
    glDisable(3553u32);
    glDisable(2929u32);
    glMatrixMode(5889u32);
    glPushMatrix();
    glLoadIdentity();
    glOrtho(
        0.0f64,
        app.width as f64,
        0.0f64,
        app.height as f64,
        -1i32 as f64,
        1.0f64,
    );
    glMatrixMode(5888u32);
    glPushMatrix();
    glLoadIdentity();
    let mut axes: [V; 3] = [
        V {
            x: *(&raw mut m as *mut f64).offset(0isize),
            y: *(&raw mut m as *mut f64).offset(1isize),
        },
        V {
            x: -(*(&raw mut m as *mut f64).offset(8isize)),
            y: -(*(&raw mut m as *mut f64).offset(9isize)),
        },
        V {
            x: *(&raw mut m as *mut f64).offset(4isize),
            y: *(&raw mut m as *mut f64).offset(5isize),
        },
    ];
    static mut colors: [[u8; 3]; 3] = unsafe {
        [
            [224u8, 60u8, 49u8],
            [46u8, 157u8, 58u8],
            [47u8, 111u8, 224u8],
        ]
    };
    static mut glyphs: [[V; 6]; 3] = unsafe {
        [
            {
                let mut values = [zeroed::<V>(); 6];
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
                zeroed::<V>(),
                V {
                    x: 3.0f64,
                    y: 4.0f64,
                },
                zeroed::<V>(),
                zeroed::<V>(),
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
        ]
    };
    {
        let mut k: i32 = 0;
        while k < 3 {
            {
                let u: V = *(&raw mut axes as *mut V).offset(k as isize);
                let tip: V = mul(u, 27.0f64);
                let wing: V = mul(perp(unit(u)), 2.5f64);
                let a: V = add(mul(u, 21.0f64), wing);
                let b: V = sub(mul(u, 21.0f64), wing);
                glLoadIdentity();
                let factor: f32 = (ui_dpi() as f32) / 96.0f32;
                glScalef(factor, factor, 1.0f32);
                glTranslated(44.0f64, 44.0f64, 0.0f64);
                glColor3ubv((&raw mut colors as *mut [u8; 3]).offset(k as isize) as *mut u8);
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
                                glColor3ubv(
                                    (&raw mut colors as *mut [u8; 3]).offset(k as isize) as *mut u8
                                );
                            } else {
                                glColor3ub(255u8, 255u8, 255u8);
                            }
                            glBegin(1u32);
                            {
                                let mut i: i32 = 0;
                                while i < (if k != 0 { 6 } else { 4 }) {
                                    glVertex2d(
                                        (*((&raw mut glyphs as *mut [V; 6]).offset(k as isize)
                                            as *mut V)
                                            .offset(i as isize))
                                        .x,
                                        (*((&raw mut glyphs as *mut [V; 6]).offset(k as isize)
                                            as *mut V)
                                            .offset(i as isize))
                                        .y,
                                    );
                                    i += 1;
                                }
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
    let walk: bool = !head.is_null() || app.view == WALK_VIEW;
    let ortho: bool = head.is_null() && (orthographic_view() as i32) != 0;
    let width: i32 = if !head.is_null() {
        (*head).width
    } else {
        app.width
    };
    let height: i32 = if !head.is_null() {
        (*head).height
    } else {
        app.height
    };
    if width < 1 || height < 1 {
        return;
    }
    static mut last_head: bool = unsafe { false };
    if ((last_head as i32) != ((head != (null_mut::<c_void>() as *mut HeadView)) as i32)) {
        last_head = (head != (null_mut::<c_void>() as *mut HeadView));
        app.rebuild = true;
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
            app.lens
        },
    );
    if head.is_null() {
        display_slices(options, lens);
    }
    let xray: bool = (app.mep_xray as i32) != 0
        && (!head.is_null() || app.view != FRAME_VIEW)
        && app.preview_hosts.is_null();
    let mode: i32 = if !head.is_null() || (xray as i32) != 0 {
        SHADED
    } else {
        render_mode(options)
    };
    if mode != app.mode {
        app.rebuild = true;
        app.mode = mode;
    }
    let mut sky: Sky = zeroed::<Sky>();
    let forward: V3 = if !head.is_null() {
        (*head).forward
    } else {
        V3 {
            x: (-sin(app.yaw)) * cos(app.pitch),
            y: -sin(app.pitch),
            z: (-cos(app.yaw)) * cos(app.pitch),
        }
    };
    sky_build(&raw mut sky, plan(), options, lens, forward, head.is_null());
    let aspect: f64 = (width as f64) / (height as f64);
    let far_clip: f64 = fmax(1600.0f64, app.distance * 4.0f64);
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
        let half: f64 = app.distance * 0.52f64;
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
            if app.fov > 0.0f64 {
                app.fov
            } else {
                ((if (walk as i32) != 0 { 67 } else { 49 }) as f64)
            },
            aspect,
            near_plane(walk, app.distance, lens),
            far_clip,
        );
    }
    glMatrixMode(5888u32);
    glLoadIdentity();
    let dx: f64 = sin(app.yaw) * cos(app.pitch);
    let dy: f64 = sin(app.pitch);
    let dz: f64 = cos(app.yaw) * cos(app.pitch);
    let mut x: f64 = app.target.x;
    let mut y: f64 = app.eye;
    let mut z: f64 = app.target.y;
    let r: f64 = app.distance;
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
    glLightModelfv(2899u32, &raw mut fill as *mut f32);
    glLightfv(16384u32, 4609u32, &raw mut power as *mut f32);
    glLightfv(16384u32, 4610u32, &raw mut power as *mut f32);
    glLightfv(16384u32, 4611u32, &raw mut light as *mut f32);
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
    let selection: u64 = if head.is_null() && !app.printing && !walker_view() {
        selected_key()
    } else {
        0u64
    };
    if (app.rebuild as i32) != 0
        || app.list == 0
        || selection != app.outline_selection
        || (((app.turning_plants as i32) != 0
            || (flag(lens, c"hideFacing".as_ptr().cast_mut()) as i32) != 0)
            && dist(camera_xz, app.image_eye) > (if !head.is_null() { 18.0f64 } else { 0.01f64 }))
    {
        release_texture_names();
        mirrors_reset();
        rebuilt = true;
        let mut ghost: Display = zeroed::<Display>();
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
            ..zeroed()
        };
        if head.is_null() && !app.printing {
            section_mark_reset();
        }
        if app.list != 0 {
            glNewList(app.list, 4864u32);
        }
        glPushAttrib((((((((8192 | 64) | 262144) | 16384) | 1) | 256) | 8) | 4) as u32);
        if mode == R_GLASS || mode == LINE_MODE || mode == R_TECH || mode == R_HAND {
            glDisable(2896u32);
        }
        let mut s: Scene = Scene {
            lib: app.lib,
            plan: plan(),
            triangle: triangle as *mut c_void,
            user: &raw mut display as *mut c_void,
            framing: head.is_null() && app.view == FRAME_VIEW,
            ceilings: walk,
            only_level: if head.is_null() && app.view == FLOOR_VIEW {
                level_id()
            } else {
                null_mut::<i8>()
            },
            omit_roofs: head.is_null() && app.view == FLOOR_VIEW,
            glass: triangle as *mut c_void,
            book: &raw mut display.book,
            ..zeroed()
        };
        s.xray = xray;
        s.camera = camera_xz;
        display.outline = selection != 0u64;
        display.lines = head.is_null() && !xray && drawing_edges(mode, options).alpha > 0.0f64;
        if display.outline {
            s.drawing_member = &raw mut display.member;
            display.auto_member = (selected(app.preview_member) as i32) != 0
                && (read_timber(plan(), app.preview_member, &raw mut display.proxy) as i32) != 0;
        }
        s.opening_hosts = app.preview_hosts;
        s.camera_known = true;
        if (!app.printing || (app.image_output as i32) != 0) && app.preview_hosts.is_null() {
            draw_ground(
                &raw mut s,
                lens,
                app.level,
                ((walk as i32) != 0 || head != (null_mut::<c_void>() as *mut HeadView)),
            );
        }
        build_view(&raw mut s, lens);
        app.image_eye = camera_xz;
        app.turning_plants = s.turning_plants;
        if display.begun {
            glEnd();
        }
        if xray {
            ghost_edges(&raw mut ghost);
        }
        glPopAttrib();
        if app.list != 0 {
            glEndList();
        }
        record_panes(&raw mut display);
        record_outline(&raw mut display);
        record_features(&raw mut display, options);
        app.outline_selection = selection;
        {
            let mut i: i32 = 0;
            while i < display.book.n {
                upload_texture(display.book.maps.offset(i as isize));
                i += 1;
            }
        }
        build_room_cards(lens, (head != (null_mut::<c_void>() as *mut HeadView)));
        glBindTexture(3553u32, 0u32);
        free_material_book(&raw mut display.book);
        app.rebuild = false;
    }
    if head.is_null()
        && !ortho
        && (flag(options, c"reflections".as_ptr().cast_mut()) as i32) != 0
        && !app.mirrors.is_null()
    {
        draw_reflections(eye);
    } else if app.list != 0 {
        glCallList(app.list);
    }
    let trace: bool = head.is_null()
        && app.mode == R_PBR
        && !ortho
        && !study_running()
        && !walk_playing()
        && !recording_active();
    if head.is_null() && !trace && !app.printing {
        preview_stop();
    }
    let traced: bool =
        (trace as i32) != 0 && (preview_trace(options, lens, GetTickCount64()) as i32) != 0;
    if head.is_null() && !xray && !traced {
        render_effects(options, lens, &raw mut sky, rebuilt);
    }
    if app.pane_list != 0 && !traced {
        glCallList(app.pane_list);
    }
    if app.feature_list != 0 && head.is_null() && !xray {
        glCallList(app.feature_list);
    }
    draw_room_cards(walk);
    if head.is_null() && !app.printing && !recording_active() && app.view != FRAME_VIEW {
        draw_light_positions();
    }
    if selection != 0 && app.outline_list != 0 {
        glCallList(app.outline_list);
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
    if !app.printing
        && (app.model_hover as i32) != 0
        && app.drag == 0
        && (camera_placement(app.tool) as i32) != 0
    {
        model_place(app.model_pixel, true);
    }
    if !app.printing && app.drag == 5 {
        region_preview();
    }
    section_overlay();
    if !app.printing && (recording_active() as i32) != 0 {
        recording_draw();
    }
    if (walker_view() as i32) != 0 && !app.printing {
        minimap();
    }
}

#[no_mangle]
pub unsafe extern "C" fn capture_camera(camera: *mut Json) {
    let walk: bool = app.view == WALK_VIEW;
    let orthographic: bool = orthographic_view();
    let mut target: V = app.target;
    let mut eye: f64 = app.eye;
    let mut yaw: f64 = app.yaw;
    let mut pitch: f64 = app.pitch;
    let mut distance: f64 = app.distance;
    if app.view <= PLAN_VIEW {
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
    if app.view > PLAN_VIEW && !app.lens.is_null() && camera != app.lens {
        {
            let mut i: i32 = 0;
            while i < count(app.lens) {
                {
                    let v0: *mut Json = at(app.lens, i);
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
            if !stored.is_null() { stored } else { app.lens },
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
    if (walk as i32) != 0 || app.view == FLOOR_VIEW {
        setstr(camera, c"levelId".as_ptr().cast_mut(), level_id());
    }
    if walk {
        setnum(
            camera,
            c"eyeHeight".as_ptr().cast_mut(),
            eye - num(floor_data(), c"elevation".as_ptr().cast_mut()),
        );
    }
    if !get(camera, c"section".as_ptr().cast_mut()).is_null() && (app.camera_moved as i32) != 0 {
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
            (if app.view <= PLAN_VIEW {
                49.0f64
            } else {
                (if app.fov > 0.0f64 {
                    app.fov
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
                    ((-i as f64) * fmax(1.0f64, app.focus_length))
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
            if app.height > 0 {
                ((app.width as f64) / (app.height as f64))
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
    app.view = camera_view_kind(lens);
    let walk: bool = app.view == WALK_VIEW;
    clear_camera();
    app.lens = lens;
    if !get(lens, c"section".as_ptr().cast_mut()).is_null() {
        app.fit_aspect = canvas_aspect();
    }
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            if is(lens, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) {
                app.level = i;
                break 'cycle1;
            }
            i += 1;
        }
    }
    app.walk_base = if (walk as i32) != 0 {
        walk_base_at(plan(), floor_data(), q)
    } else {
        num(floor_data(), c"elevation".as_ptr().cast_mut())
    };
    app.eye = num(
        if (walk as i32) != 0 { a } else { b },
        c"y".as_ptr().cast_mut(),
    );
    app.target = if (walk as i32) != 0 { q } else { target };
    app.yaw = atan2(d.x, d.y);
    app.pitch = clamp(
        atan2(h, length(d)),
        (-3.141592653589793f64) / 2.0f64 + 1e-05f64,
        3.141592653589793f64 / 2.0f64 - 1e-05f64,
    );
    app.fov = clamp(
        number(
            lens,
            c"fov".as_ptr().cast_mut(),
            (if (walk as i32) != 0 { 55 } else { 49 }) as f64,
        ),
        5.0f64,
        150.0f64,
    );
    app.distance = if (ortho as i32) != 0 {
        clamp(
            number(lens, c"fov".as_ptr().cast_mut(), r * 1.04f64) / 1.04f64,
            1.0f64,
            100000000.0f64,
        )
    } else {
        fmax(1.0f64, r)
    };
    app.focus_length = r;
    if !app.printing {
        nav_reset();
    }
    app.rebuild = true;
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn open_camera(cam: *mut Json) -> bool {
    if !camera_usable(cam) {
        return false;
    }
    let snapshot: *mut Json = copy(cam);
    let old_level: i32 = app.level;
    set_tool(SELECT_TOOL);
    if view_count() != 0 {
        let accepted: bool = view_open(camera_view_kind(snapshot), snapshot, true);
        drop(snapshot);
        return accepted;
    }
    show_view(camera_view_kind(snapshot));
    let ok: bool = apply_camera(snapshot);
    drop(snapshot);
    if old_level != app.level {
        select_one(null_mut::<Json>());
        refresh();
    }
    update_ui();
    redraw();
    return ok;
}

/* The bitmap owns its own OpenGL context. Restore the window's display
list and current context even when a driver rejects bitmap rendering. */

#[no_mangle]
pub unsafe extern "C" fn camera_bitmap(
    w: i32,
    h: i32,
    camera: *mut Json,
    bits: *mut *mut u8,
    output: bool,
) -> *mut c_void {
    (*bits) = null_mut::<u8>();
    if w < 1 || h < 1 || w > 8192 || h > 8192 {
        return null_mut::<c_void>();
    }
    let dc: *mut c_void = CreateCompatibleDC(null_mut::<c_void>());
    if dc.is_null() {
        return null_mut::<c_void>();
    }
    let mut bi: tagBITMAPINFO = zeroed::<tagBITMAPINFO>();
    bi.bmiHeader.biSize = (size_of::<tagBITMAPINFOHEADER>() as u32);
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = h;
    bi.bmiHeader.biPlanes = 1u16;
    bi.bmiHeader.biBitCount = 32u16;
    let mut pixels: *mut c_void = null_mut::<c_void>();
    let bitmap: *mut c_void = CreateDIBSection(
        dc,
        &raw mut bi,
        0u32,
        &raw mut pixels,
        null_mut::<c_void>(),
        0u32,
    );
    if bitmap.is_null() {
        DeleteDC(dc);
        return null_mut::<c_void>();
    }
    let prev: *mut c_void = SelectObject(dc, bitmap);
    if prev.is_null() {
        DeleteObject(bitmap);
        DeleteDC(dc);
        return null_mut::<c_void>();
    }
    let rc: *mut c_void = wglGetCurrentContext();
    let prior: *mut c_void = wglGetCurrentDC();
    let saved: *mut App = (resize(null_mut::<c_void>(), size_of::<App>()) as *mut App);
    (*saved) = app;
    app.gl = null_mut::<c_void>();
    app.rc = null_mut::<c_void>();
    app.room_cards = null_mut::<RoomCard>();
    app.card_count = 0;
    app.texture_names = null_mut::<u32>();
    app.texture_count = 0;
    app.mirrors = null_mut::<MirrorBook>();
    app.lens = copy((*saved).lens);
    app.list = 0u32;
    app.outline_list = 0u32;
    app.feature_list = 0u32;
    app.pane_list = 0u32;
    app.feature_limited = false;
    app.outline_selection = 0u64;
    app.dc = null_mut::<c_void>();
    app.width = w;
    app.height = h;
    app.printing = true;
    app.image_output = output;
    app.image_failed = false;
    app.rebuild = true;
    let mut ok: bool = camera.is_null() || (apply_camera(camera) as i32) != 0;
    if !camera.is_null() {
        app.mode = SHADED;
        app.render_preview = null_mut::<Json>();
        let slot: i32 = view_slot(camera);
        if slot > 0 && (*id(camera)) == 0 {
            let mut key: [i8; 20] = [0; 20];
            snprintf(
                &raw mut key as *mut i8,
                size_of::<[i8; 20]>(),
                c"tab%d".as_ptr().cast_mut(),
                slot,
            );
            app.render_preview = get(app.render_tabs, &raw mut key as *mut i8);
        }
        app.render_tabs = null_mut::<Json>();
    }
    if (ok as i32) != 0 && (init_gl(dc, true) as i32) != 0 {
        let mut maximum: [i32; 2] = [0; 2];
        glGetIntegerv(3386u32, &raw mut maximum as *mut i32);
        ok = (w <= (*(&raw mut maximum as *mut i32).offset(0isize))
            && h <= (*(&raw mut maximum as *mut i32).offset(1isize)));
    } else {
        ok = false;
    }
    if ok {
        render_gl();
        glFinish();
        glReadPixels(0, 0, w, h, 6408u32, 5121u32, pixels);
        ok = glGetError() == 0u32 && !app.image_failed;
        if ok {
            let bytes: *mut u8 = pixels as *mut u8;
            {
                let mut i: i32 = 0;
                while i < w * h * 4 {
                    {
                        let b: u8 = *bytes.offset(i as isize);
                        (*bytes.offset(i as isize)) = *bytes.offset((i + 2) as isize);
                        (*bytes.offset((i + 2) as isize)) = b;
                        if app.monochrome {
                            let shade: u8 = (((*bytes.offset(i as isize) as i32) * 11
                                + (*bytes.offset((i + 1) as isize) as i32) * 59
                                + (*bytes.offset((i + 2) as isize) as i32) * 30)
                                / 100) as u8;
                            (*bytes.offset(i as isize)) = {
                                let value = {
                                    let value = shade;
                                    (*bytes.offset((i + 2) as isize)) = value;
                                    value
                                };
                                (*bytes.offset((i + 1) as isize)) = value;
                                value
                            };
                        }
                    }
                    i += 4;
                }
            }
        }
    }
    release_gl();
    clear_camera();
    app = *saved;
    free(saved as *mut c_void);
    if !rc.is_null() && wglMakeCurrent(prior, rc) == 0 {
        ok = false;
    }
    SelectObject(dc, prev);
    DeleteDC(dc);
    if !ok {
        DeleteObject(bitmap);
        return null_mut::<c_void>();
    }
    (*bits) = pixels as *mut u8;
    return bitmap;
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
    let width: i32 = (*(&raw mut corners as *mut tagPOINT).offset(1isize)).x
        - (*(&raw mut corners as *mut tagPOINT).offset(0isize)).x;
    let height: i32 = (*(&raw mut corners as *mut tagPOINT).offset(1isize)).y
        - (*(&raw mut corners as *mut tagPOINT).offset(0isize)).y;
    if width < 1 || height < 1 {
        return false;
    }
    let ratio: f64 = if !camera.is_null() || (app.printing as i32) != 0 {
        fmin(1.0f64, 2048.0f64 / fmax(width as f64, height as f64))
    } else {
        1.0f64
    };
    if camera.is_null()
        && !app.printing
        && (width > 8192 || height > 8192 || (width as usize) * (height as usize) > 16777216usize)
    {
        return false;
    }
    let w: i32 = fmax(1.0f64, round((width as f64) * ratio)) as i32;
    let h: i32 = fmax(1.0f64, round((height as f64) * ratio)) as i32;
    let mut pixels: *mut u8 = null_mut::<u8>();
    let bitmap: *mut c_void = camera_bitmap(w, h, camera, &raw mut pixels, false);
    if bitmap.is_null() {
        return false;
    }
    let mut bi: tagBITMAPINFO = tagBITMAPINFO {
        bmiHeader: tagBITMAPINFOHEADER {
            biSize: (size_of::<tagBITMAPINFOHEADER>() as u32),
            biWidth: w,
            biHeight: h,
            biPlanes: 1u16,
            biBitCount: 32u16,
            ..zeroed()
        },
        ..zeroed()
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
        pixels as *mut c_void,
        &raw mut bi,
        0u32,
        13369376u32,
    );
    SetStretchBltMode(dest, mode);
    DeleteObject(bitmap);
    return result > 0;
}
