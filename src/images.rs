use crate::*;
unsafe fn view_size(three: bool) -> tagSIZE {
    let mut r: tagRECT = tagRECT::default();
    let window: *mut c_void = if (three as i32) != 0 {
        app.gl
    } else {
        app.canvas
    };
    if !window.is_null() && GetClientRect(window, &raw mut r) != 0 && r.right > 0 && r.bottom > 0 {
        return tagSIZE {
            cx: r.right,
            cy: r.bottom,
        };
    }
    if app.width > 0 && app.height > 0 {
        return tagSIZE {
            cx: app.width,
            cy: app.height,
        };
    }
    return if (three as i32) != 0 {
        tagSIZE { cx: 1600, cy: 1000 }
    } else {
        tagSIZE { cx: 1200, cy: 800 }
    };
}

#[no_mangle]
pub unsafe extern "C" fn image_layout(o: *mut Json, three: bool, out: *mut ImageLayout) -> bool {
    (*out) = ImageLayout {
        level: app.level,
        ..Default::default()
    };
    let mut size: tagSIZE = view_size(three);
    if three {
        let factor: f64 =
            (if (is(o, c"size".as_ptr().cast_mut(), c"view4".as_ptr().cast_mut()) as i32) != 0 {
                4
            } else {
                (if (is(o, c"size".as_ptr().cast_mut(), c"view1".as_ptr().cast_mut()) as i32) != 0 {
                    1
                } else {
                    2
                })
            }) as f64;
        if is(o, c"size".as_ptr().cast_mut(), c"hd".as_ptr().cast_mut()) {
            size = tagSIZE { cx: 1920, cy: 1080 };
        } else if is(o, c"size".as_ptr().cast_mut(), c"4k".as_ptr().cast_mut()) {
            size = tagSIZE { cx: 3840, cy: 2160 };
        } else if is(
            o,
            c"size".as_ptr().cast_mut(),
            c"square".as_ptr().cast_mut(),
        ) {
            size = tagSIZE { cx: 2048, cy: 2048 };
        } else {
            size.cx = clamp((size.cx as f64) * factor, 16.0f64, 8192.0f64) as i32;
            size.cy = clamp((size.cy as f64) * factor, 16.0f64, 8192.0f64) as i32;
        }
        (*out).width = size.cx;
        (*out).height = size.cy;
        return true;
    }
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    if (*text(o, c"levelId".as_ptr().cast_mut())) != 0 {
        (*out).level = -1i32;
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(levels) {
                if is(o, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) {
                    (*out).level = i;
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
    if at(levels, (*out).level).is_null() {
        return false;
    }
    if is(o, c"area".as_ptr().cast_mut(), c"view".as_ptr().cast_mut()) {
        (*out).center = app.center;
        (*out).zoom = app.zoom;
        (*out).logical_width = size.cx;
        (*out).logical_height = size.cy;
    } else {
        let state: PlanWindow =
            begin_plan_output((*out).level, o, v(0.0f64, 0.0f64), 2.0f64, 4000, 4000);
        let b: Bounds = measure_output();
        end_plan_output(state);
        if !b.valid {
            return false;
        }
        let span: V = add(sub(b.hi, b.lo), v(72.0f64, 72.0f64));
        if (!(fpclassify(2, 1, -1i32, -2i32, 0, (span.x + span.y) as f64) <= 0)
            || span.x <= 0.0f64
            || span.y <= 0.0f64)
        {
            return false;
        }
        (*out).zoom = fmin(2.0f64, 4000.0f64 / fmax(span.x, span.y));
        (*out).center = mul(add(b.lo, b.hi), 0.5f64);
        (*out).logical_width = clamp(ceil(span.x * (*out).zoom), 1.0f64, 4000.0f64) as i32;
        (*out).logical_height = clamp(ceil(span.y * (*out).zoom), 1.0f64, 4000.0f64) as i32;
    }
    let mut factor: f64 =
        if (is(o, c"scale".as_ptr().cast_mut(), c"1".as_ptr().cast_mut()) as i32) != 0 {
            1.0f64
        } else {
            (if (is(o, c"scale".as_ptr().cast_mut(), c"4".as_ptr().cast_mut()) as i32) != 0 {
                4.0f64
            } else {
                clamp(
                    number(o, c"scale".as_ptr().cast_mut(), 2.0f64),
                    1.0f64,
                    4.0f64,
                )
            })
        };
    factor = fmin(
        factor,
        16000.0f64 / fmax((*out).logical_width as f64, (*out).logical_height as f64),
    );
    (*out).width = fmax(1.0f64, round(((*out).logical_width as f64) * factor)) as i32;
    (*out).height = fmax(1.0f64, round(((*out).logical_height as f64) * factor)) as i32;
    return (fpclassify(2, 1, -1i32, -2i32, 0, (*out).zoom as f64) <= 0 && (*out).zoom > 0.0f64);
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Picture {
    pub size: ImageLayout,
    pub saved: PlanWindow,
    pub dc: *mut c_void,
    pub bitmap: *mut c_void,
    pub prev: *mut c_void,
    pub pixels: *mut u8,
    pub first: i32,
    pub lines: i32,
    pub plan_output: bool,
}
unsafe fn close_picture(im: *mut Picture) {
    if (*im).plan_output {
        end_plan_output((*im).saved);
    }
    if !(*im).prev.is_null() {
        SelectObject((*im).dc, (*im).prev);
    }
    if !(*im).bitmap.is_null() {
        DeleteObject((*im).bitmap);
    }
    if !(*im).dc.is_null() {
        DeleteDC((*im).dc);
    }
}

unsafe fn top_down(pixels: *mut u8, w: i32, h: i32) {
    let stride: usize = (w as usize) * 4usize;
    let row: *mut u8 = (resize(null_mut::<c_void>(), stride) as *mut u8);
    {
        let mut y: i32 = 0;
        while y < h / 2 {
            {
                let a: *mut u8 = pixels.offset(((y as usize) * stride) as isize);
                let b: *mut u8 = pixels.offset((((h - y - 1) as usize) * stride) as isize);
                memcpy(row as *mut c_void, a as *mut c_void, stride);
                memcpy(a as *mut c_void, b as *mut c_void, stride);
                memcpy(b as *mut c_void, row as *mut c_void, stride);
            }
            y += 1;
        }
    }
    free(row as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn camera_picture(
    picture: *mut Json,
    camera: *mut Json,
    width: i32,
    height: i32,
) -> bool {
    let mut pixels: *mut u8 = null_mut::<u8>();
    let bitmap: *mut c_void = camera_bitmap(width, height, camera, &raw mut pixels, true);
    if bitmap.is_null() {
        return false;
    }
    top_down(pixels, width, height);
    let ok: bool = picture_jpeg(picture, pixels, width, height);
    DeleteObject(bitmap);
    return ok;
}

unsafe fn open_picture(
    im: *mut Picture,
    size: ImageLayout,
    o: *mut Json,
    three: bool,
    full: bool,
) -> bool {
    (*im) = Picture {
        size: size,
        first: -1i32,
        ..Default::default()
    };
    let w: i32 = size.width;
    let h: i32 = size.height;
    if three {
        let old: i32 = app.view;
        let mut automatic: *mut Json = null_mut::<Json>();
        let mut pose: *mut Json = null_mut::<Json>();
        if app.view == PLAN_VIEW {
            if (app.tiled as i32) != 0 && app.tiled_view > PLAN_VIEW && !app.lens.is_null() {
                app.view = app.tiled_view;
            } else if ({
                let value = recent_camera_pose();
                pose = value;
                value
            })
            .is_null()
            {
                automatic = {
                    let value = node(OBJECT);
                    pose = value;
                    value
                };
                capture_camera(pose);
                camera_look(plan(), pose);
            }
        }
        (*im).bitmap = camera_bitmap(w, h, pose, &raw mut (*im).pixels, true);
        app.view = old;
        drop(automatic);
        if (*im).bitmap.is_null() {
            return false;
        }
        top_down((*im).pixels, w, h);
        return true;
    }
    (*im).dc = CreateCompatibleDC(null_mut::<c_void>());
    if (*im).dc.is_null() {
        return false;
    }
    let lines: i32 = if (full as i32) != 0 {
        h
    } else {
        image_strip(w, h)
    };
    let mut bi: tagBITMAPINFO = tagBITMAPINFO {
        bmiHeader: tagBITMAPINFOHEADER {
            biSize: (size_of::<tagBITMAPINFOHEADER>() as u32),
            biWidth: w,
            biHeight: -lines,
            biPlanes: 1u16,
            biBitCount: 32u16,
            ..Default::default()
        },
        ..Default::default()
    };
    (*im).bitmap = CreateDIBSection(
        (*im).dc,
        &raw mut bi,
        0u32,
        &raw mut (*im).pixels as *mut *mut c_void,
        null_mut::<c_void>(),
        0u32,
    );
    if (*im).bitmap.is_null()
        || ({
            let value = SelectObject((*im).dc, (*im).bitmap);
            (*im).prev = value;
            value
        })
        .is_null()
        || SetMapMode((*im).dc, 8) == 0
        || SetWindowExtEx(
            (*im).dc,
            size.logical_width,
            size.logical_height,
            null_mut::<tagSIZE>(),
        ) == 0
        || SetViewportExtEx((*im).dc, w, h, null_mut::<tagSIZE>()) == 0
    {
        close_picture(im);
        return false;
    }
    (*im).saved = begin_plan_output(
        size.level,
        o,
        size.center,
        size.zoom,
        size.logical_width,
        size.logical_height,
    );
    (*im).plan_output = true;
    return true;
}

unsafe extern "C" fn picture_rows(source: *mut c_void, y: i32, lines: i32) -> *mut u8 {
    let im: *mut Picture = source as *mut Picture;
    if !(*im).plan_output {
        return (*im)
            .pixels
            .offset(((y as usize) * ((*im).size.width as usize) * 4usize) as isize);
    }
    if (*im).first != y || (*im).lines != lines {
        if SetViewportOrgEx((*im).dc, 0, -y, null_mut::<tagPOINT>()) == 0 {
            return null_mut::<u8>();
        }
        render_plan((*im).dc);
        if GdiFlush() == 0 {
            return null_mut::<u8>();
        }
        (*im).first = y;
        (*im).lines = lines;
    }
    return (*im).pixels;
}

unsafe fn save_layout(path: *mut u16, o: *mut Json, size: ImageLayout, three: bool) -> bool {
    let mut im: Picture = Picture::default();
    if !open_picture(&raw mut im, size, o, three, false) {
        return false;
    }
    let ok: bool = save_image_rows(
        path,
        size.width,
        size.height,
        o,
        picture_rows as *mut c_void,
        &raw mut im as *mut c_void,
        null_mut::<i32>(),
    );
    close_picture(&raw mut im);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn save_view_image(path: *mut u16, o: *mut Json, three: bool) -> bool {
    let mut size: ImageLayout = ImageLayout::default();
    return (image_layout(o, three, &raw mut size) as i32) != 0
        && (save_layout(path, o, size, three) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn capture_picture(
    path: *mut u16,
    w: i32,
    h: i32,
    options: *mut Json,
) -> bool {
    if (w < 1 || h < 1 || w > 8192 || h > 8192 || (w as usize) * (h as usize) > 16777216usize) {
        return false;
    }
    return save_layout(
        path,
        options,
        ImageLayout {
            width: w,
            height: h,
            level: app.level,
            ..Default::default()
        },
        true,
    );
}

/* Keep the fixed-size quick PNG entry point for direct file exports. */

#[no_mangle]
pub unsafe extern "C" fn write_current_png(f: *mut c_void) -> bool {
    let three: bool = app.view != PLAN_VIEW;
    let mut size: ImageLayout = ImageLayout {
        width: 3200,
        height: 2400,
        level: app.level,
        logical_width: 1600,
        logical_height: 1200,
        zoom: 1.0f64,
        ..Default::default()
    };
    if three {
        let current: tagSIZE = view_size(true);
        let ratio: f64 = 2048.0f64 / fmax(current.cx as f64, current.cy as f64);
        size.width = fmax(1.0f64, round((current.cx as f64) * ratio)) as i32;
        size.height = fmax(1.0f64, round((current.cy as f64) * ratio)) as i32;
    }
    let mut im: Picture = Picture::default();
    if !open_picture(&raw mut im, size, null_mut::<Json>(), three, true) {
        return false;
    }
    if !three {
        fit_plan();
    }
    let ok: bool = (picture_rows(&raw mut im as *mut c_void, 0, size.height)
        != (null_mut::<c_void>() as *mut u8)
        && (write_pixels(f, im.pixels, size.width, size.height) as i32) != 0);
    close_picture(&raw mut im);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn choose_picture_path(
    path: *mut u16,
    o: *mut Json,
    title: *mut i8,
    suffix: *mut i8,
) -> bool {
    let jpg: bool = is(o, c"format".as_ptr().cast_mut(), c"jpg".as_ptr().cast_mut());
    let webp: bool = is(
        o,
        c"format".as_ptr().cast_mut(),
        c"webp".as_ptr().cast_mut(),
    );
    let extension: *mut u16 = if (jpg as i32) != 0 {
        wide_ptr!(".jpg")
    } else {
        (if (webp as i32) != 0 {
            wide_ptr!(".webp")
        } else {
            wide_ptr!(".png")
        })
    };
    let filter: *mut u16 = if (jpg as i32) != 0 {
        wide_ptr!("JPEG image (*.jpg;*.jpeg)\0*.jpg;*.jpeg\0\0")
    } else {
        (if (webp as i32) != 0 {
            wide_ptr!("WebP image (*.webp)\0*.webp\0\0")
        } else {
            wide_ptr!("PNG image (*.png)\0*.png\0\0")
        })
    };
    if !title.is_null() {
        media_filename(path, title, extension);
    } else {
        export_filename(path, null_mut::<i8>(), suffix, extension);
    }
    return select_file(path, true, extension.offset(1isize), filter);
}

unsafe extern "C" fn image_edit(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let o: *mut Json = copy(context as *mut Json);
    merge_fields(o, edits);
    let mut size: ImageLayout = ImageLayout::default();
    let mut summary: [u16; 160] = [0; 160];
    let ok: bool = image_layout(o, false, &raw mut size);
    if ok {
        swprintf(
            &raw mut summary as *mut u16,
            (((size_of::<[u16; 160]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Output size   %d x %d pixels"),
            size.width,
            size.height,
        );
    } else {
        wcscpy(
            &raw mut summary as *mut u16,
            wide_ptr!("No visible items on this floor. Choose another floor or layer set."),
        );
    }
    SetDlgItemTextW(h, 13, &raw mut summary as *mut u16);
    EnableWindow(GetDlgItem(h, 1), ok as i32);
    drop(o);
}

#[no_mangle]
pub unsafe extern "C" fn export_plan_image() -> bool {
    static mut image_format: [i8; 8] = [112i8, 110, 103, 0, 0, 0, 0, 0];
    static mut area: [i8; 8] = [102i8, 108, 111, 111, 114, 0, 0, 0];
    static mut zoom_choice: [i8; 8] = [50i8, 0, 0, 0, 0, 0, 0, 0];
    let o: *mut Json = node(OBJECT);
    setstr(
        o,
        c"format".as_ptr().cast_mut(),
        &raw mut image_format as *mut i8,
    );
    setstr(o, c"area".as_ptr().cast_mut(), &raw mut area as *mut i8);
    setstr(o, c"levelId".as_ptr().cast_mut(), level_id());
    setstr(
        o,
        c"layerSetId".as_ptr().cast_mut(),
        text(plan(), c"activeLayerSet".as_ptr().cast_mut()),
    );
    setstr(
        o,
        c"scale".as_ptr().cast_mut(),
        &raw mut zoom_choice as *mut i8,
    );
    let format: Setting = Setting {
        page: wide_ptr!("Image"),
        path: c"format".as_ptr().cast_mut(),
        label: wide_ptr!("File format"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"png=PNG (lossless)|jpg=JPEG (smaller)|webp=WebP"
            .as_ptr()
            .cast_mut(),
        ..Default::default()
    };
    let mut floor_fields: [Setting; 5] = [
        Setting {
            page: wide_ptr!("Image"),
            path: c"levelId".as_ptr().cast_mut(),
            label: wide_ptr!("Floor"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: get(plan(), c"levels".as_ptr().cast_mut()),
        },
        Setting {
            page: wide_ptr!("Image"),
            path: c"area".as_ptr().cast_mut(),
            label: wide_ptr!("Area"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"floor=Entire floor|view=Current plan view"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Image"),
            path: c"layerSetId".as_ptr().cast_mut(),
            label: wide_ptr!("Layer set"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: get(plan(), c"layerSets".as_ptr().cast_mut()),
        },
        Setting {
            page: wide_ptr!("Image"),
            path: c"scale".as_ptr().cast_mut(),
            label: wide_ptr!("Resolution"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"1=1x|2=2x|4=4x".as_ptr().cast_mut(),
            ..Default::default()
        },
        format,
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Export Plan Image"),
        target: o,
        fields: &raw mut floor_fields as *mut Setting,
        count: ((size_of::<[Setting; 5]>() / size_of::<Setting>()) as i32),
        owner: app.main,
        ..Default::default()
    };
    ui.context = o as *mut c_void;
    ui.on_edit = image_edit as *mut c_void;
    let mut ok: bool = true;
    if inspect_settings(&raw mut ui) {
        snprintf(
            &raw mut image_format as *mut i8,
            size_of::<[i8; 8]>(),
            c"%s".as_ptr().cast_mut(),
            text(o, c"format".as_ptr().cast_mut()),
        );
        snprintf(
            &raw mut area as *mut i8,
            size_of::<[i8; 8]>(),
            c"%s".as_ptr().cast_mut(),
            text(o, c"area".as_ptr().cast_mut()),
        );
        snprintf(
            &raw mut zoom_choice as *mut i8,
            size_of::<[i8; 8]>(),
            c"%s".as_ptr().cast_mut(),
            text(o, c"scale".as_ptr().cast_mut()),
        );
        let path: *mut u16 = file_buffer();
        let level: *mut Json = find_id(
            get(plan(), c"levels".as_ptr().cast_mut()),
            text(o, c"levelId".as_ptr().cast_mut()),
        );
        if choose_picture_path(
            path,
            o,
            null_mut::<i8>(),
            text(level, c"name".as_ptr().cast_mut()),
        ) {
            let old: *mut c_void = SetCursor(LoadCursorW(
                null_mut::<c_void>(),
                (32514u16 as u64) as *mut u16,
            ));
            ok = save_view_image(path, o, false);
            SetCursor(old);
        }
        free(path as *mut c_void);
    }
    drop(o);
    return ok;
}
