use crate::*;
unsafe fn view_size(three: bool) -> tagSIZE {
    let mut r: tagRECT = tagRECT::default();
    let window: *mut c_void = if (three as i32) != 0 {
        app().gl.get()
    } else {
        app().canvas.get()
    };
    if !window.is_null() && GetClientRect(window, &raw mut r) != 0 && r.right > 0 && r.bottom > 0 {
        return tagSIZE {
            cx: r.right,
            cy: r.bottom,
        };
    }
    if app().width.get() > 0 && app().height.get() > 0 {
        return tagSIZE {
            cx: app().width.get(),
            cy: app().height.get(),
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
        level: app().level.get(),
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
        (*out).center = app().center.get();
        (*out).zoom = app().zoom.get();
        (*out).logical_width = size.cx;
        (*out).logical_height = size.cy;
    } else {
        let state = PlanOutput::begin(
            (*out).level,
            PlanOutputOptions::read(PlanRef::from_raw(o)),
            v(0.0f64, 0.0f64),
            2.0f64,
            4000,
            4000,
        );
        let b: Bounds = measure_output();
        std::mem::drop(state);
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

// Both paths keep the bitmap and its backing storage together. Plan images
// can be drawn in strips, with the encoder borrowing one strip at a time.
enum PictureSource {
    Camera(CameraImage),
    Plan {
        _output: PlanOutput,
        surface: MemorySurface,
        cached: Option<(i32, i32)>,
        capacity: i32,
    },
}

struct Picture {
    size: ImageLayout,
    source: PictureSource,
}

fn top_down(pixels: &mut [u32], width: i32, height: i32) -> bool {
    if gl::pixel_count(width, height) != Some(pixels.len()) {
        return false;
    }
    let stride = width as usize;
    let middle = (height as usize / 2) * stride;
    let (top, rest) = pixels.split_at_mut(middle);
    for (first, last) in top
        .chunks_exact_mut(stride)
        .zip(rest.rchunks_exact_mut(stride))
    {
        first.swap_with_slice(last);
    }
    true
}

#[test]
fn image_rows_flip_only_complete_rows_and_preserve_the_middle() {
    let mut pixels = [1, 2, 3, 4, 5, 6];
    assert!(!top_down(&mut pixels, 4, 2));
    assert!(!top_down(&mut pixels, 0, 1));
    assert!(top_down(&mut pixels, 2, 3));
    assert_eq!(pixels, [5, 6, 3, 4, 1, 2]);
    assert!(top_down(&mut pixels, 3, 2));
    assert_eq!(pixels, [4, 1, 2, 5, 6, 3]);
}

/// # Safety
/// Render the owned pose with the current editor's scene. The destination
/// must be a private picture draft independent of the active drawing.
pub(crate) unsafe fn encode_camera(
    picture: PlanEdit<'_>,
    request: CameraRequest,
    width: i32,
    height: i32,
) -> bool {
    let Some(mut image) = (unsafe { request.render(width, height, true) }) else {
        return false;
    };
    let Some(pixels) = image.pixels() else {
        return false;
    };
    top_down(pixels, width, height) && jpeg_pixels(picture, pixels, width, height)
}

/// # Safety
/// Run on the editor thread with a writable private picture and an
/// optional camera readable until its pose has been copied.
#[no_mangle]
pub unsafe extern "C" fn camera_picture(
    picture: *mut Json,
    camera: *mut Json,
    width: i32,
    height: i32,
) -> bool {
    if !on_editor_thread() || picture.is_null() {
        return false;
    }
    let Some(request) = CameraRequest::capture(unsafe { PlanRef::from_raw(camera) }) else {
        return false;
    };
    unsafe { encode_camera(PlanEdit::from_raw(picture), request, width, height) }
}

impl Picture {
    /// # Safety
    /// The editor owns its live drawing, camera tabs and graphics state.
    unsafe fn camera(size: ImageLayout) -> Option<Self> {
        let editor = app();
        let tiled = editor.view.get() == PLAN_VIEW
            && editor.tiled.get()
            && editor.tiled_view.get() > PLAN_VIEW
            && !editor.lens.get().is_null();
        let request = if editor.view.get() != PLAN_VIEW || tiled {
            CameraRequest::default()
        } else {
            let recent = recent_camera();
            if recent.view().is_null() {
                let mut camera = unsafe { captured_camera() };
                let defaults = unsafe { PlanRef::from_raw(plan()) }
                    .settings()
                    .field(c"cameraDefaults");
                let style = camera_style(defaults, camera.view());
                camera.edit().merge(style);
                CameraRequest::detached(camera)
            } else {
                CameraRequest::capture(recent.view())?
            }
        };
        let mut image = {
            let _tiled = tiled.then(|| TemporaryCell::new(&editor.view, editor.tiled_view.get()));
            unsafe { request.render(size.width, size.height, true) }?
        };
        if !top_down(image.pixels()?, size.width, size.height) {
            return None;
        }
        Some(Self {
            size,
            source: PictureSource::Camera(image),
        })
    }

    unsafe fn open(size: ImageLayout, options: *mut Json, three: bool, full: bool) -> Option<Self> {
        if three {
            return Self::camera(size);
        }
        let (w, h) = (size.width, size.height);
        if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) {
            return None;
        }
        let capacity = if full { h } else { image_strip(w, h) };
        let surface = MemorySurface::dib(w, -capacity)?;
        let dc = surface.dc();
        if SetMapMode(dc, 8) == 0
            || SetWindowExtEx(dc, size.logical_width, size.logical_height, null_mut()) == 0
            || SetViewportExtEx(dc, w, h, null_mut()) == 0
        {
            return None;
        }
        let output = PlanOutput::begin(
            size.level,
            PlanOutputOptions::read(PlanRef::from_raw(options)),
            size.center,
            size.zoom,
            size.logical_width,
            size.logical_height,
        );
        Some(Self {
            size,
            source: PictureSource::Plan {
                _output: output,
                surface,
                cached: None,
                capacity,
            },
        })
    }

    fn rows(&mut self, y: i32, lines: i32) -> Option<&mut [u32]> {
        let end = y.checked_add(lines)?;
        if y < 0 || lines <= 0 || end > self.size.height {
            return None;
        }
        let width = self.size.width as usize;
        match &mut self.source {
            PictureSource::Camera(bitmap) => bitmap
                .pixels()?
                .get_mut((y as usize).checked_mul(width)?..(end as usize).checked_mul(width)?),
            PictureSource::Plan {
                surface,
                cached,
                capacity,
                ..
            } => {
                if lines > *capacity {
                    return None;
                }
                if *cached != Some((y, lines)) {
                    // SAFETY: this private surface lives as long as its plan output.
                    // Only this owner issues draws, before lending out the pixels.
                    unsafe {
                        if SetViewportOrgEx(surface.dc(), 0, -y, null_mut()) == 0 {
                            return None;
                        }
                        render_plan(surface.dc());
                    }
                    *cached = Some((y, lines));
                }
                // SAFETY: pixels_mut synchronizes completed drawing. The returned
                // borrow prevents a second draw while the encoder reads the strip.
                unsafe { surface.pixels_mut()? }.get_mut(..lines as usize * width)
            }
        }
    }
}

impl crate::webp::RowSource for Picture {
    fn rows(&mut self, first: usize, count: usize) -> Option<&[u8]> {
        let pixels = Picture::rows(self, i32::try_from(first).ok()?, i32::try_from(count).ok()?)?;
        Some(bgra_bytes(pixels))
    }
}

unsafe fn save_layout(path: *mut u16, options: *mut Json, size: ImageLayout, three: bool) -> bool {
    let Some(spec) = ImageSpec::new(size.width, size.height, PlanRef::from_raw(options)) else {
        return false;
    };
    let Some(path) = DrawingPath::from_native(path) else {
        return false;
    };
    let Some(mut picture) = Picture::open(size, options, three, false) else {
        return false;
    };
    save_strips(&path, spec, &mut picture, || false)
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
            level: app().level.get(),
            ..Default::default()
        },
        true,
    );
}

/* Keep the fixed-size quick PNG entry point for direct file exports. */

#[no_mangle]
pub unsafe extern "C" fn write_current_png(f: *mut c_void) -> bool {
    let three: bool = app().view.get() != PLAN_VIEW;
    let mut size: ImageLayout = ImageLayout {
        width: 3200,
        height: 2400,
        level: app().level.get(),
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
    let Some(mut picture) = Picture::open(size, null_mut(), three, true) else {
        return false;
    };
    if !three {
        fit_plan();
    }
    let Some(rows) = picture.rows(0, size.height) else {
        return false;
    };
    let Some(spec) = ImageSpec::new(size.width, size.height, PlanRef::empty()) else {
        return false;
    };
    write_image(f, spec, rows)
}

/// Filename and format are detached from any plan or camera before the
/// dialog starts. The prompt can dispatch arbitrary editor messages.
pub(crate) struct PictureRequest {
    suggested: DrawingPath,
    extension: &'static str,
    filter: &'static str,
}

impl PictureRequest {
    pub(crate) fn new(
        current: &DrawingPath,
        opts: PlanRef<'_>,
        title: Option<&std::ffi::CStr>,
        suffix: &std::ffi::CStr,
    ) -> Option<Self> {
        let (extension, filter) = match opts.text(c"format").to_bytes() {
            b"jpg" => ("jpg", "JPEG image (*.jpg;*.jpeg)\0*.jpg;*.jpeg\0"),
            b"webp" => ("webp", "WebP image (*.webp)\0*.webp\0"),
            _ => ("png", "PNG image (*.png)\0*.png\0"),
        };
        let ext: Vec<_> = format!(".{extension}").encode_utf16().collect();
        let suggested = match title {
            Some(name) => media_name(name, &ext),
            None => export_name(current, c"", suffix, &ext),
        }?;
        Some(Self {
            suggested,
            extension,
            filter,
        })
    }

    /// # Safety
    /// Call on the initialized editor thread.
    pub(crate) unsafe fn choose(self) -> Option<DrawingPath> {
        // SAFETY: the request owns all inputs until the synchronous dialog ends.
        unsafe { choose_file(self.suggested.units(), true, self.extension, self.filter) }
    }
}

/// # Safety
/// Call on the editor thread with a writable native path buffer, readable
/// options and optional terminated title and suffix strings.
#[no_mangle]
pub unsafe extern "C" fn choose_picture_path(
    path: *mut u16,
    o: *mut Json,
    title: *mut i8,
    suffix: *mut i8,
) -> bool {
    if path.is_null() || !editor_available() {
        return false;
    }
    // SAFETY: build an independent suggestion while the inputs are live.
    let request = unsafe {
        PictureRequest::new(
            &DrawingPath::current(&app()),
            PlanRef::from_raw(o),
            (!title.is_null()).then(|| std::ffi::CStr::from_ptr(title)),
            if suffix.is_null() {
                c""
            } else {
                std::ffi::CStr::from_ptr(suffix)
            },
        )
    };
    let Some(request) = request else {
        return false;
    };
    // Preserve the native suggestion in the caller's buffer on cancel.
    unsafe {
        put_wide(path, DRAWING_PATH_UNITS, request.suggested.units());
    }
    let Some(result) = (unsafe { request.choose() }) else {
        return false;
    };
    unsafe { put_wide(path, DRAWING_PATH_UNITS, result.units()) }
}

#[test]
fn suggested_picture_path_survives_closing_the_draft() {
    let current =
        DrawingPath::new(&r"C:\Plans\Lake.house".encode_utf16().collect::<Vec<_>>()).unwrap();
    let mut opts = json::Owned::empty_object();
    opts.edit().set_text(c"format", c"jpg");
    let plan = PictureRequest::new(&current, opts.view(), None, c"Floor 1").unwrap();
    opts.edit().set_text(c"format", c"webp");
    let image = PictureRequest::new(&current, opts.view(), Some(c"CON.mp4"), c"").unwrap();
    std::mem::drop(opts);
    assert_eq!(
        String::from_utf16(plan.suggested.units()).unwrap(),
        "Lake - Floor 1.jpg"
    );
    assert_eq!(
        String::from_utf16(image.suggested.units()).unwrap(),
        "_CON.webp"
    );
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
    thread_local! {
        static CHOICES:std::cell::Cell<[[i8;8];3]>=std::cell::Cell::new([
            fixed_text(c"png"),fixed_text(c"floor"),fixed_text(c"2")
        ]);
    }
    let [mut image_format, mut area, mut zoom_choice] = CHOICES.get();
    let o: *mut Json = node(OBJECT);
    setstr(o, c"format".as_ptr().cast_mut(), image_format.as_mut_ptr());
    setstr(o, c"area".as_ptr().cast_mut(), area.as_mut_ptr());
    setstr(o, c"levelId".as_ptr().cast_mut(), level_id());
    setstr(
        o,
        c"layerSetId".as_ptr().cast_mut(),
        text(plan(), c"activeLayerSet".as_ptr().cast_mut()),
    );
    setstr(o, c"scale".as_ptr().cast_mut(), zoom_choice.as_mut_ptr());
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
        owner: app().main.get(),
        ..Default::default()
    };
    ui.context = o as *mut c_void;
    ui.on_edit = Some(image_edit);
    let mut ok: bool = true;
    if inspect_settings(&raw mut ui) {
        let settings = PlanRef::from_raw(o);
        CHOICES.set([c"format", c"area", c"scale"].map(|key| fixed_text(settings.text(key))));
        let level = PlanRef::from_raw(plan())
            .field(c"levels")
            .find_id(settings.text(c"levelId"));
        let request = PictureRequest::new(
            &DrawingPath::current(&app()),
            settings,
            None,
            level.text(c"name"),
        );
        if let Some(path) = request.and_then(|request| request.choose()) {
            let cursor_guard = WaitCursor::enter();
            ok = save_view_image(path.as_ptr(), o, false);
            std::mem::drop(cursor_guard);
        }
    }
    drop(o);
    return ok;
}
